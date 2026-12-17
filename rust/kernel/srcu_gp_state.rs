// SPDX-License-Identifier: GPL-2.0-only

//! Native Tree SRCU grace-period state.
//!
//! Rust directly defines the ordinary and expedited SRCU synchronize,
//! snapshot, poll, expedited-current, and batch-query entries. Rust owns
//! reader and grace-period policy, sequence ordering, request publication,
//! rollback, and final results. C retains reader-index counters and scans,
//! sequence arithmetic, per-CPU and node layouts, locks, callback lists,
//! workqueues, timers, and the complete C implementations.

use crate::bindings;
use crate::ffi::c_ulong;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Srcu = bindings::srcu_struct;
type Sync = bindings::rcu_synchronize;
type StartContext = bindings::srcu_gp_start_ctx;
type ExpediteContext = bindings::srcu_ec_ctx;

const COMPLETED: c_ulong = bindings::RUST_SRCU_GP_COMPLETED as c_ulong;
const SIZE_WAIT_CALL: i32 = bindings::RUST_SRCU_GP_SIZE_WAIT_CALL as i32;
const EC_IDLE: i32 = bindings::RUST_SRCU_GP_EC_IDLE as i32;
const EC_PENDING: i32 = bindings::RUST_SRCU_GP_EC_PENDING as i32;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    SynchronizeExpedited = 1,
    Synchronize = 2,
    GetState = 3,
    StartPoll = 4,
    PollState = 5,
    ExpediteCurrent = 6,
    BatchesCompleted = 7,
}

#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 7;
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
const STAGE_ENTRY: u32 = bindings::RUST_SRCU_GP_STAGE_ENTRY;
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
const STAGE_COMPLETE: u32 = bindings::RUST_SRCU_GP_STAGE_COMPLETE;

#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
    {
        // SAFETY: The test helper only reads the current task command name.
        if unsafe { bindings::rust_srcu_gp_state_test_active() } {
            let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
            COUNTS[index].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_SRCU_GP_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
    {
        // SAFETY: The helper reads only the current task command name. This
        // prevents unrelated SRCU callers from consuming a failure.
        if unsafe { bindings::rust_srcu_gp_state_test_active() }
            && FAIL_STAGE.load(Ordering::Relaxed) == stage
            && FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    #[cfg(not(CONFIG_SRCU_GP_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
        false
    }
}

#[inline]
fn check(entry: Entry, stage: u32) -> bool {
    record(entry, stage);
    fail_point(entry, stage)
}

#[inline]
fn rollback(entry: Entry) {
    record(entry, bindings::RUST_SRCU_GP_STAGE_ROLLBACK);
}

#[inline]
fn complete(entry: Entry) {
    record(entry, bindings::RUST_SRCU_GP_STAGE_COMPLETE);
}

#[inline]
fn memory_barrier() {
    // SAFETY: The helper emits one SRCU-required full memory barrier.
    unsafe { bindings::rust_helper_srcu_gp_mb() };
}

#[inline]
fn ulong_cmp_lt(left: c_ulong, right: c_ulong) -> bool {
    (c_ulong::MAX / 2) < left.wrapping_sub(right)
}

/// Runs the retained SRCU read-side diagnostic operations.
///
/// # Safety
///
/// `ssp` must contain a valid SRCU layout for its lifetime.
unsafe fn check_read_side(ssp: *mut Srcu) {
    // SAFETY: The helper reads the retained lockdep map and static RCU maps.
    unsafe { bindings::rust_helper_srcu_gp_check_read_side(ssp) };
}

/// Tests retained global expedited policy.
///
/// # Safety
///
/// The helper reads static RCU policy state.
unsafe fn policy_is_expedited() -> bool {
    // SAFETY: The helper reads static RCU policy state.
    unsafe { bindings::rust_helper_srcu_gp_is_expedited() }
}

/// Tests retained normal-policy fallback.
///
/// # Safety
///
/// The helper reads static RCU policy state.
unsafe fn policy_is_normal() -> bool {
    // SAFETY: The helper reads static RCU policy state.
    unsafe { bindings::rust_helper_srcu_gp_is_normal() }
}

/// Tests the retained SRCU idle heuristic.
///
/// # Safety
///
/// `ssp` must contain a valid SRCU layout for its lifetime.
unsafe fn should_expedite(ssp: *mut Srcu) -> bool {
    // SAFETY: The helper initializes and probes retained SRCU state.
    unsafe { bindings::rust_helper_srcu_gp_should_expedite(ssp) }
}

/// Tests whether RCU has entered scheduler-active operation.
///
/// # Safety
///
/// The helper reads static scheduler state.
unsafe fn scheduler_inactive() -> bool {
    // SAFETY: The helper reads the retained scheduler state.
    unsafe { bindings::rust_helper_srcu_gp_scheduler_inactive() }
}

/// Runs the retained SRCU initialization check.
///
/// # Safety
///
/// `ssp` must point to a compile-time or dynamically initialized SRCU
/// structure.
unsafe fn check_init(ssp: *mut Srcu) {
    // SAFETY: The helper initializes or validates the retained SRCU layout.
    unsafe { bindings::rust_helper_srcu_gp_check_init(ssp) };
}

/// Snapshots the current SRCU grace-period sequence.
///
/// # Safety
///
/// `ssp` must contain a valid SRCU layout for its lifetime.
unsafe fn sequence_snapshot(ssp: *mut Srcu) -> c_ulong {
    // SAFETY: The helper reads the retained SRCU sequence.
    unsafe { bindings::rust_helper_srcu_gp_snapshot(ssp) }
}

/// Tests whether a cookie has completed.
///
/// # Safety
///
/// `ssp` must contain a valid SRCU layout and `cookie` must originate from an
/// SRCU snapshot or completed-state constructor.
unsafe fn sequence_done(ssp: *mut Srcu, cookie: c_ulong) -> bool {
    // SAFETY: The helper compares the cookie with the retained SRCU sequence.
    unsafe { bindings::rust_helper_srcu_gp_done(ssp, cookie) }
}

/// Executes the retained synchronous SRCU callback lifecycle.
///
/// # Safety
///
/// `ssp` must remain live, and `entry` selects the progress-failure
/// accounting for the caller.
unsafe fn synchronize_core(ssp: *mut Srcu, do_norm: bool, entry: Option<Entry>) -> bool {
    // SAFETY: `ssp` remains live through the retained read-side check.
    unsafe { check_read_side(ssp) };
    // SAFETY: The helper reads retained scheduler state.
    if unsafe { scheduler_inactive() } {
        return true;
    }
    // SAFETY: The public synchronize contract permits sleeping.
    unsafe { bindings::rust_helper_srcu_gp_might_sleep() };
    // SAFETY: The helper initializes and validates the retained SRCU layout.
    unsafe { check_init(ssp) };

    let mut sync = MaybeUninit::<Sync>::uninit();
    // SAFETY: The helper initializes the stack completion and RCU head.
    unsafe {
        bindings::rust_helper_srcu_gp_sync_init(sync.as_mut_ptr());
    }
    if let Some(entry) = entry {
        if check(entry, bindings::RUST_SRCU_GP_STAGE_PROGRESS) {
            // SAFETY: The initialized stack head is not yet published.
            unsafe {
                bindings::rust_helper_srcu_gp_sync_end(sync.as_mut_ptr());
            }
            rollback(entry);
            return false;
        }
    }

    // SAFETY: The initialized stack request remains live through completion.
    unsafe {
        bindings::rust_helper_srcu_gp_sync_enqueue(ssp, sync.as_mut_ptr(), do_norm);
    }
    // SAFETY: The retained callback has initialized the completion.
    unsafe {
        bindings::rust_helper_srcu_gp_sync_wait(sync.as_mut_ptr());
    }
    // SAFETY: The completed stack head is no longer outstanding.
    unsafe {
        bindings::rust_helper_srcu_gp_sync_end(sync.as_mut_ptr());
    }
    memory_barrier();
    true
}

/// Starts an SRCU grace period when the per-CPU request is behind.
///
/// # Safety
///
/// `ssp` must remain live, and `entry` supplies the rollback accounting.
unsafe fn start_gp_if_needed(entry: Entry, ssp: *mut Srcu) -> Option<c_ulong> {
    // SAFETY: The helper initializes and validates the retained SRCU layout.
    unsafe { check_init(ssp) };
    // SAFETY: The helper enters the retained NMI-safe reader context.
    let idx = unsafe { bindings::rust_helper_srcu_gp_start_lock_begin(ssp) };
    // SAFETY: The helper reads the retained SRCU size state.
    let size_state = unsafe { bindings::rust_helper_srcu_gp_size_state(ssp) };
    // SAFETY: CPU readiness is queried only after the size state permits a
    // local per-CPU grace-period request.
    let use_local =
        size_state >= SIZE_WAIT_CALL && unsafe { bindings::rust_helper_srcu_gp_cpu_online() };

    let mut context = MaybeUninit::<StartContext>::uninit();
    // SAFETY: The helper initializes the selected per-CPU data and node lock.
    unsafe {
        bindings::rust_helper_srcu_gp_start_data_begin(ssp, context.as_mut_ptr(), use_local);
    }
    // SAFETY: The retained per-CPU data remains locked through snapshotting.
    let seq = unsafe { sequence_snapshot(ssp) };
    // SAFETY: The context remains locked while its request sequence is read.
    let previous = unsafe { bindings::rust_helper_srcu_gp_needed(context.as_ptr()) };
    let updated = ulong_cmp_lt(previous, seq);
    if updated {
        // SAFETY: The context remains locked while its requested sequence is
        // advanced.
        unsafe {
            bindings::rust_helper_srcu_gp_set_needed(context.as_mut_ptr(), seq);
        }
    }

    if check(entry, bindings::RUST_SRCU_GP_STAGE_PROGRESS) {
        if updated {
            // SAFETY: The retained per-CPU data is still locked, so restoring
            // the prior request cannot race with another writer.
            unsafe {
                bindings::rust_helper_srcu_gp_set_needed(context.as_mut_ptr(), previous);
            }
        }
        // SAFETY: The helper releases the retained per-CPU lock and IRQ state.
        unsafe {
            bindings::rust_helper_srcu_gp_start_unlock(context.as_mut_ptr());
        }
        // SAFETY: The retained NMI-safe reader is still active.
        unsafe { bindings::rust_helper_srcu_gp_start_lock_end(ssp, idx) };
        rollback(entry);
        return None;
    }

    // SAFETY: The helper releases the retained per-CPU lock and IRQ state.
    unsafe {
        bindings::rust_helper_srcu_gp_start_unlock(context.as_mut_ptr());
    }
    if updated {
        // SAFETY: The context records the unlocked per-CPU data selected
        // above, and the helper owns retained funneling state.
        unsafe {
            bindings::rust_helper_srcu_gp_funnel_start(ssp, context.as_ptr(), seq);
        }
    }
    // SAFETY: The retained NMI-safe reader is still active.
    unsafe { bindings::rust_helper_srcu_gp_start_lock_end(ssp, idx) };
    Some(seq)
}

/// Implements `synchronize_srcu_expedited()`.
///
/// # Safety
///
/// All callers must follow the public expedited SRCU contract.
#[export]
unsafe extern "C" fn synchronize_srcu_expedited(ssp: *mut Srcu) {
    if check(
        Entry::SynchronizeExpedited,
        bindings::RUST_SRCU_GP_STAGE_ENTRY,
    ) {
        rollback(Entry::SynchronizeExpedited);
        return;
    }
    // SAFETY: The helper reads retained global normal-policy state.
    let do_norm = unsafe { policy_is_normal() };
    // SAFETY: `ssp` remains live through the synchronous callback wait.
    if unsafe { synchronize_core(ssp, do_norm, Some(Entry::SynchronizeExpedited)) } {
        complete(Entry::SynchronizeExpedited);
    }
}

/// Implements `synchronize_srcu()`.
///
/// # Safety
///
/// All callers must follow the public ordinary SRCU contract.
#[export]
unsafe extern "C" fn synchronize_srcu(ssp: *mut Srcu) {
    if check(Entry::Synchronize, bindings::RUST_SRCU_GP_STAGE_ENTRY) {
        rollback(Entry::Synchronize);
        return;
    }
    if check(Entry::Synchronize, bindings::RUST_SRCU_GP_STAGE_PROGRESS) {
        rollback(Entry::Synchronize);
        return;
    }
    // SAFETY: The retained idle heuristic initializes and probes SRCU state.
    let expedite = unsafe { should_expedite(ssp) }
        // SAFETY: The helper reads retained global expedited-policy state.
        || unsafe { policy_is_expedited() };
    if expedite {
        // SAFETY: This invokes the public Rust expedited entry with the same
        // SRCU object and calling contract.
        unsafe { synchronize_srcu_expedited(ssp) };
    } else {
        // SAFETY: The ordinary path uses one retained synchronous callback.
        unsafe {
            synchronize_core(ssp, true, None);
        }
    }
    complete(Entry::Synchronize);
}

/// Implements `get_state_synchronize_srcu()`.
///
/// # Safety
///
/// `ssp` must remain live, and callers must order prior SRCU-protected
/// updates before this call.
#[export]
unsafe extern "C" fn get_state_synchronize_srcu(ssp: *mut Srcu) -> c_ulong {
    if check(Entry::GetState, bindings::RUST_SRCU_GP_STAGE_ENTRY)
        || check(Entry::GetState, bindings::RUST_SRCU_GP_STAGE_PROGRESS)
    {
        rollback(Entry::GetState);
        return 0;
    }
    memory_barrier();
    // SAFETY: `ssp` remains live through the sequence snapshot.
    let state = unsafe { sequence_snapshot(ssp) };
    complete(Entry::GetState);
    state
}

/// Implements `start_poll_synchronize_srcu()`.
///
/// # Safety
///
/// `ssp` must remain live, and callers must order prior SRCU-protected
/// updates before this call.
#[export]
unsafe extern "C" fn start_poll_synchronize_srcu(ssp: *mut Srcu) -> c_ulong {
    if check(Entry::StartPoll, bindings::RUST_SRCU_GP_STAGE_ENTRY) {
        rollback(Entry::StartPoll);
        return 0;
    }
    // SAFETY: The retained state helpers preserve request and lock order.
    if let Some(state) = unsafe { start_gp_if_needed(Entry::StartPoll, ssp) } {
        complete(Entry::StartPoll);
        state
    } else {
        0
    }
}

/// Implements `poll_state_synchronize_srcu()`.
///
/// # Safety
///
/// `ssp` must remain live, and `cookie` must come from an SRCU snapshot or
/// completed-state constructor.
#[export]
unsafe extern "C" fn poll_state_synchronize_srcu(ssp: *mut Srcu, cookie: c_ulong) -> bool {
    if check(Entry::PollState, bindings::RUST_SRCU_GP_STAGE_ENTRY)
        || check(Entry::PollState, bindings::RUST_SRCU_GP_STAGE_PROGRESS)
    {
        rollback(Entry::PollState);
        return false;
    }
    let done = cookie == COMPLETED
        // SAFETY: The helper compares a valid cookie with the retained SRCU
        // sequence.
        || unsafe { sequence_done(ssp, cookie) };
    if done {
        memory_barrier();
    }
    complete(Entry::PollState);
    done
}

/// Implements `srcu_expedite_current()`.
///
/// # Safety
///
/// `ssp` must remain live, and callers may invoke this entry from any context
/// accepted by the retained callback and migration primitives.
#[export]
unsafe extern "C" fn srcu_expedite_current(ssp: *mut Srcu) {
    if check(Entry::ExpediteCurrent, bindings::RUST_SRCU_GP_STAGE_ENTRY) {
        rollback(Entry::ExpediteCurrent);
        return;
    }

    // SAFETY: The retained migration guard remains active through publication.
    unsafe { bindings::rust_helper_srcu_gp_migrate_disable() };
    let mut context = MaybeUninit::<ExpediteContext>::uninit();
    // SAFETY: The helper selects and locks the current per-CPU SRCU data.
    unsafe {
        bindings::rust_helper_srcu_gp_ec_begin(ssp, context.as_mut_ptr());
    }
    // SAFETY: The context remains locked while its state is read.
    let state = unsafe { bindings::rust_helper_srcu_gp_ec_state(context.as_ptr()) };
    let mut changed = false;
    let needcb = if state == EC_IDLE {
        changed = true;
        // SAFETY: The context remains locked while its state is published.
        unsafe {
            bindings::rust_helper_srcu_gp_ec_state_set(
                context.as_mut_ptr(),
                bindings::RUST_SRCU_GP_EC_PENDING as i32,
            );
        }
        true
    } else if state == EC_PENDING {
        changed = true;
        // SAFETY: The context remains locked while its state is published.
        unsafe {
            bindings::rust_helper_srcu_gp_ec_state_set(
                context.as_mut_ptr(),
                bindings::RUST_SRCU_GP_EC_REPOST as i32,
            );
        }
        false
    } else {
        // SAFETY: The helper emits the established diagnostic for a state
        // other than the valid REPOST state.
        unsafe {
            bindings::rust_helper_srcu_gp_ec_warn_unexpected(context.as_ptr());
        }
        false
    };

    if check(
        Entry::ExpediteCurrent,
        bindings::RUST_SRCU_GP_STAGE_PROGRESS,
    ) {
        if changed {
            // SAFETY: The retained per-CPU lock still protects the state.
            unsafe {
                bindings::rust_helper_srcu_gp_ec_state_set(context.as_mut_ptr(), state);
            }
        }
        // SAFETY: The helper releases the retained per-CPU lock and IRQ state.
        unsafe {
            bindings::rust_helper_srcu_gp_ec_unlock(context.as_mut_ptr());
        }
        // SAFETY: The matching migration guard is active.
        unsafe { bindings::rust_helper_srcu_gp_migrate_enable() };
        rollback(Entry::ExpediteCurrent);
        return;
    }

    // SAFETY: The helper releases the retained per-CPU lock and IRQ state.
    unsafe {
        bindings::rust_helper_srcu_gp_ec_unlock(context.as_mut_ptr());
    }
    if needcb {
        // SAFETY: The context records the selected per-CPU data, and the
        // helper publishes the retained expedited callback.
        unsafe {
            bindings::rust_helper_srcu_gp_ec_enqueue(ssp, context.as_ptr());
        }
    }
    // SAFETY: The matching migration guard is active.
    unsafe { bindings::rust_helper_srcu_gp_migrate_enable() };
    complete(Entry::ExpediteCurrent);
}

/// Implements `srcu_batches_completed()`.
///
/// # Safety
///
/// `ssp` must remain live through the retained sequence read.
#[export]
unsafe extern "C" fn srcu_batches_completed(ssp: *mut Srcu) -> c_ulong {
    if check(Entry::BatchesCompleted, bindings::RUST_SRCU_GP_STAGE_ENTRY)
        || check(
            Entry::BatchesCompleted,
            bindings::RUST_SRCU_GP_STAGE_PROGRESS,
        )
    {
        rollback(Entry::BatchesCompleted);
        return 0;
    }
    // SAFETY: The helper reads the retained SRCU grace-period sequence.
    let batches = unsafe { bindings::rust_helper_srcu_gp_batches(ssp) };
    complete(Entry::BatchesCompleted);
    batches
}

/// Resets native SRCU grace-period counters and failure selection.
///
/// # Safety
///
/// The test runner must call this function before selecting a failure.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

/// Selects an entry for a stage-0 failure.
///
/// # Safety
///
/// The test runner must call this function before invoking the selected entry.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

/// Selects an entry and stage for the next injected failure.
///
/// # Safety
///
/// The stage must identify one of the four exported test stages.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

/// Returns the number of injected failures observed since reset.
///
/// # Safety
///
/// The test runner owns serialization of test transitions.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry-stage counter.
///
/// # Safety
///
/// Entry and stage indices must be interpreted as documented enum values.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

/// Dispatches one production entry for controlled failure testing.
///
/// # Safety
///
/// The test runner must reset counters, and `ssp` must remain live.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_run(entry: u32, ssp: *mut Srcu) -> i64 {
    let before = FAILURES.load(Ordering::Relaxed);
    let mut unknown = false;

    // SAFETY: The test dispatches only public SRCU APIs against a live SRCU
    // object under their normal calling contracts.
    unsafe {
        match entry {
            1 => synchronize_srcu_expedited(ssp),
            2 => synchronize_srcu(ssp),
            3 => {
                let _ = get_state_synchronize_srcu(ssp);
            }
            4 => {
                let _ = start_poll_synchronize_srcu(ssp);
            }
            5 => {
                let cookie = sequence_snapshot(ssp);
                let _ = poll_state_synchronize_srcu(ssp, cookie);
            }
            6 => srcu_expedite_current(ssp),
            7 => {
                let _ = srcu_batches_completed(ssp);
            }
            _ => unknown = true,
        }
    }

    if unknown {
        return -i64::from(bindings::EINVAL);
    }
    if FAILURES.load(Ordering::Relaxed) != before {
        -i64::from(bindings::EIO)
    } else {
        0
    }
}

/// Checks the completed-cookie policy.
///
/// # Safety
///
/// `ssp` must remain live and its sequence storage must be initialized.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_policy(ssp: *mut Srcu) -> bool {
    // SAFETY: This invokes one public SRCU poll against a completed cookie.
    unsafe { poll_state_synchronize_srcu(ssp, COMPLETED) }
}

/// Checks that no test failure or request selection remains pending.
///
/// # Safety
///
/// The test runner must serialize reads and injection selections.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

/// Checks that every production entry recorded one complete transition.
///
/// # Safety
///
/// The test runner must have invoked all public entries since the last reset.
#[cfg(CONFIG_SRCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_srcu_gp_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
