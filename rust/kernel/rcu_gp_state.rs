// SPDX-License-Identifier: GPL-2.0-only

//! Native Tree RCU grace-period state.
//!
//! Rust directly defines all normal and expedited Tree RCU grace-period
//! synchronize, snapshot, start, poll, and conditionally synchronize entries.
//! Rust owns grace-period classification, request order, ordinary synchronous
//! chain selection, completion decisions, rollback, and final results. C
//! retains sequence arithmetic, RCU node and state layouts, locks, IRQ state,
//! wait primitives, expedited funneling, worker handoff, wakeups, tracepoints,
//! and the complete C implementations.

use crate::bindings;
use crate::ffi::c_ulong;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type GpSeq = bindings::rcu_gp_seq;
type Sync = bindings::rcu_synchronize;
type ExpPollContext = bindings::rust_rcu_gp_poll_ctx;
type StartContext = bindings::rust_rcu_gp_start_context;

const COMPLETED: c_ulong = bindings::RUST_RCU_GP_STATE_COMPLETED as c_ulong;
const NOT_TRACKED: c_ulong = bindings::RUST_RCU_GP_STATE_NOT_TRACKED as c_ulong;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Synchronize = 1,
    GetCompletedFull = 2,
    GetState = 3,
    GetStateFull = 4,
    StartPoll = 5,
    StartPollFull = 6,
    PollState = 7,
    PollStateFull = 8,
    CondSynchronize = 9,
    CondSynchronizeFull = 10,
    SynchronizeExpedited = 11,
    StartPollExpedited = 12,
    StartPollExpeditedFull = 13,
    CondSynchronizeExpedited = 14,
    CondSynchronizeExpeditedFull = 15,
}

#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 15;
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
const STAGE_ENTRY: u32 = bindings::RUST_RCU_GP_STAGE_ENTRY;
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
const STAGE_COMPLETE: u32 = bindings::RUST_RCU_GP_STAGE_COMPLETE;

#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
    {
        // SAFETY: The test helper only reads the current task's retained
        // command name.
        if unsafe { bindings::rust_rcu_gp_state_test_active() } {
            let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
            COUNTS[index].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_RCU_GP_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
    {
        // SAFETY: The test helper only reads the current task's retained
        // command name. This prevents unrelated RCU callers from consuming
        // an injected failure.
        if unsafe { bindings::rust_rcu_gp_state_test_active() }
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

    #[cfg(not(CONFIG_RCU_GP_STATE_KUNIT_TEST))]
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
    record(entry, bindings::RUST_RCU_GP_STAGE_ROLLBACK);
}

#[inline]
fn complete(entry: Entry) {
    record(entry, bindings::RUST_RCU_GP_STAGE_COMPLETE);
}

#[inline]
fn read_side_check(expedited: bool) {
    // SAFETY: The helper reads the static RCU lockdep maps and emits only
    // the established diagnostic.
    unsafe { bindings::rust_helper_rcu_gp_check_read_side(expedited) };
}

#[inline]
fn memory_barrier() {
    // SAFETY: The helper emits one RCU-required full memory barrier.
    unsafe { bindings::rust_helper_rcu_gp_mb() };
}

/// Tests whether an ordinary or expedited policy requires an expedited wait.
///
/// # Safety
///
/// The helper reads static RCU policy state. The method is valid before,
/// during, and after RCU initialization.
unsafe fn policy_is_expedited() -> bool {
    // SAFETY: The helper reads static RCU policy state.
    unsafe { bindings::rust_helper_rcu_gp_is_expedited() }
}

/// Tests whether an expedited request must fall back to an ordinary wait.
///
/// # Safety
///
/// The helper reads static RCU policy state. The method is valid before,
/// during, and after RCU initialization.
unsafe fn policy_is_normal() -> bool {
    // SAFETY: The helper reads static RCU policy state.
    unsafe { bindings::rust_helper_rcu_gp_is_normal() }
}

/// Snapshots the single normal polled-grace-period sequence.
///
/// # Safety
///
/// The caller must publish all preceding RCU-protected updates before this
/// call. The helper supplies the required ordering and reads RCU state.
unsafe fn normal_state_cookie() -> c_ulong {
    memory_barrier();
    // SAFETY: The helper reads the retained RCU sequence under its required
    // ordering after the barrier above.
    unsafe { bindings::rust_helper_rcu_gp_polled_snapshot() }
}

/// Snapshots both ordinary and expedited sequence components.
///
/// # Safety
///
/// `gsp` must point to live caller-owned storage for one `rcu_gp_seq`.
unsafe fn full_state_snapshot(gsp: *mut GpSeq) {
    memory_barrier();
    // SAFETY: The helper reads the retained ordinary RCU sequence.
    let norm = unsafe { bindings::rust_helper_rcu_gp_state_snapshot() };
    // SAFETY: The helper reads the retained expedited RCU sequence.
    let exp = unsafe { bindings::rust_helper_rcu_gp_exp_sequence_snapshot() };
    // SAFETY: `gsp` points to initialized caller-owned storage.
    unsafe { bindings::rust_helper_rcu_gp_seq_set(gsp, norm, exp) };
}

/// Writes the established completed cookie into both sequence components.
///
/// # Safety
///
/// `gsp` must point to live caller-owned storage for one `rcu_gp_seq`.
unsafe fn write_completed_full(gsp: *mut GpSeq) {
    // SAFETY: `gsp` points to live caller-owned storage.
    unsafe { bindings::rust_helper_rcu_gp_seq_set(gsp, COMPLETED, COMPLETED) };
}

/// Saves or restores both caller-owned sequence components.
///
/// # Safety
///
/// `gsp` must point to live caller-owned storage for one `rcu_gp_seq`.
unsafe fn read_full(gsp: *mut GpSeq) -> (c_ulong, c_ulong) {
    // SAFETY: `gsp` points to live caller-owned storage.
    let norm = unsafe { bindings::rust_helper_rcu_gp_seq_norm(gsp) };
    // SAFETY: `gsp` points to live caller-owned storage.
    let exp = unsafe { bindings::rust_helper_rcu_gp_seq_exp(gsp) };
    (norm, exp)
}

/// Stores both caller-owned sequence components.
///
/// # Safety
///
/// `gsp` must point to live caller-owned storage for one `rcu_gp_seq`.
unsafe fn write_full(gsp: *mut GpSeq, norm: c_ulong, exp: c_ulong) {
    // SAFETY: `gsp` points to live caller-owned storage.
    unsafe { bindings::rust_helper_rcu_gp_seq_set(gsp, norm, exp) };
}

/// Tests whether a single normal polled cookie has completed.
///
/// # Safety
///
/// The cookie must come from a completed-state constructor or a prior RCU
/// snapshot operation.
unsafe fn poll_normal(oldstate: c_ulong) -> bool {
    if oldstate == COMPLETED
        // SAFETY: The helper compares the cookie with the retained polled
        // RCU sequence.
        || unsafe { bindings::rust_helper_rcu_gp_polled_done(oldstate) }
    {
        memory_barrier();
        return true;
    }
    false
}

/// Tests both full sequence components without ordering.
///
/// # Safety
///
/// `gsp` must point to live caller-owned storage that remains stable during
/// this call. The caller supplies any ordering required before and after it.
unsafe fn poll_full_unordered(gsp: *mut GpSeq) -> bool {
    // SAFETY: `gsp` points to live caller-owned storage.
    let (norm, exp) = unsafe { read_full(gsp) };
    if norm == COMPLETED {
        return true;
    }
    // SAFETY: The helper reads the retained root RCU node sequence.
    if unsafe { bindings::rust_helper_rcu_gp_root_done(norm) } {
        return true;
    }
    if exp == COMPLETED {
        return true;
    }
    if exp != NOT_TRACKED {
        // SAFETY: The helper reads the retained expedited RCU sequence.
        if unsafe { bindings::rust_helper_rcu_gp_exp_done(exp) } {
            return true;
        }
    }
    false
}

/// Tests whether a full sequence snapshot has completed with ordering.
///
/// # Safety
///
/// `gsp` must point to live caller-owned storage that remains stable during
/// this call.
unsafe fn poll_full(gsp: *mut GpSeq) -> bool {
    memory_barrier();
    // SAFETY: `gsp` points to live caller-owned storage.
    if unsafe { poll_full_unordered(gsp) } {
        memory_barrier();
        return true;
    }
    false
}

/// Starts a polled ordinary grace period with test rollback around the lock.
///
/// # Safety
///
/// This may be called only in a context accepted by Tree RCU request code.
unsafe fn start_gp_entry(entry: Entry) {
    let mut context = MaybeUninit::<StartContext>::uninit();
    // SAFETY: The helper initializes the locked request context.
    unsafe {
        bindings::rust_helper_rcu_gp_start_begin(context.as_mut_ptr());
    }
    if check(entry, bindings::RUST_RCU_GP_STAGE_PROGRESS) {
        // SAFETY: The pending request was initialized by the helper above.
        unsafe {
            bindings::rust_helper_rcu_gp_start_abort(context.as_mut_ptr());
        }
        rollback(entry);
        return;
    }
    // SAFETY: The helper commits the request and releases the node lock and
    // saved IRQ state before returning whether a wakeup is needed.
    let needwake = unsafe { bindings::rust_helper_rcu_gp_start_commit(context.as_mut_ptr()) };
    if needwake {
        // SAFETY: The completed request is publishable in current context.
        unsafe { bindings::rust_helper_rcu_gp_kthread_wake() };
    }
    complete(entry);
}

/// Performs the ordinary synchronous grace-period chain.
///
/// # Safety
///
/// The caller must be outside an RCU read-side critical section and in a
/// context in which blocking is permitted when a real grace period is needed.
unsafe fn synchronize_normal_core() {
    let mut rs = MaybeUninit::<Sync>::uninit();
    // SAFETY: The helper initializes the stack RCU head and request trace.
    unsafe {
        bindings::rust_helper_rcu_gp_sync_begin(rs.as_mut_ptr());
    }
    // SAFETY: The helper samples the retained direct-wait policy.
    if unsafe { bindings::rust_helper_rcu_gp_sync_direct() } {
        // SAFETY: The helper queues and waits for the retained callback ABI.
        unsafe { bindings::rust_helper_rcu_gp_wait_callback() };
        // SAFETY: The initialized stack head is no longer outstanding.
        unsafe {
            bindings::rust_helper_rcu_gp_sync_end(rs.as_mut_ptr());
        }
        return;
    }

    // SAFETY: The helper initializes the completion owned by `rs`.
    unsafe {
        bindings::rust_helper_rcu_gp_sync_wait_init(rs.as_mut_ptr());
    }
    #[cfg(CONFIG_PROVE_RCU)]
    {
        // SAFETY: The helper captures both grace-period sequences into the
        // caller-owned `rcu_synchronize` layout.
        unsafe {
            bindings::rust_helper_rcu_gp_sync_capture_oldstate(rs.as_mut_ptr());
        }
    }
    // SAFETY: The helper publishes the initialized request in the retained
    // ordinary synchronous list.
    unsafe {
        bindings::rust_helper_rcu_gp_sync_publish(rs.as_mut_ptr());
    }
    // SAFETY: The public entry supplies the established snapshot ordering
    // before it starts the already-published request.
    unsafe {
        let _ = start_poll_synchronize_rcu();
    }
    // SAFETY: The helper waits for the published request completion.
    unsafe {
        bindings::rust_helper_rcu_gp_sync_wait(rs.as_mut_ptr());
    }
    // SAFETY: The completed stack head is no longer outstanding.
    unsafe {
        bindings::rust_helper_rcu_gp_sync_end(rs.as_mut_ptr());
    }
}

/// Performs an expedited grace-period request after the funnel is free.
///
/// # Safety
///
/// The caller must be in a context accepted by Tree RCU expedited processing.
unsafe fn synchronize_expedited_core() {
    // SAFETY: The helper snapshots the retained expedited sequence and emits
    // the established tracepoint.
    let oldstate = unsafe { bindings::rust_helper_rcu_gp_exp_snapshot() };
    // SAFETY: The helper either waits for an existing expedited grace period
    // or returns with the retained expedited mutex held.
    if unsafe { bindings::rust_helper_rcu_gp_exp_funnel(oldstate) } {
        return;
    }
    // SAFETY: The helper checks retained scheduler and worker state.
    if unsafe { bindings::rust_helper_rcu_gp_exp_direct_needed() } {
        // SAFETY: The retained direct path selects CPUs, waits, wakes, and
        // leaves the mutex to the caller below.
        unsafe { bindings::rust_helper_rcu_gp_exp_direct_run(oldstate) };
    } else {
        // SAFETY: The helper queues work with its own stable stack request
        // and waits for the retained expedited completion condition.
        unsafe {
            bindings::rust_helper_rcu_gp_exp_queue_wait(oldstate);
        }
    }
    // SAFETY: The helper returned with the retained expedited mutex held.
    unsafe { bindings::rust_helper_rcu_gp_exp_unlock() };
}

/// Starts an expedited polled request after common entry checks.
///
/// # Safety
///
/// The cookie must be from a current RCU snapshot or completed constructor.
unsafe fn start_expedited_poll_for_entry(entry: Entry, oldstate: c_ulong) {
    let mut context = MaybeUninit::<ExpPollContext>::uninit();
    // SAFETY: The helper initializes per-CPU request context and, once RCU is
    // initialized, acquires the retained poll lock.
    unsafe {
        bindings::rust_helper_rcu_gp_exp_poll_prepare(context.as_mut_ptr());
    }
    if check(entry, bindings::RUST_RCU_GP_STAGE_PROGRESS) {
        // SAFETY: The helper releases the optional lock initialized above.
        unsafe {
            bindings::rust_helper_rcu_gp_exp_poll_unlock(context.as_mut_ptr());
        }
        rollback(entry);
        return;
    }
    // SAFETY: `oldstate` came from a current snapshot. A completed request
    // does not need the retained deferred expedited GP work.
    if !unsafe { poll_normal(oldstate) } {
        // SAFETY: The helper publishes and queues the request only after RCU
        // initialization.
        unsafe {
            bindings::rust_helper_rcu_gp_exp_poll_arm(context.as_mut_ptr(), oldstate);
        }
    }
    // SAFETY: The helper releases the optional lock initialized above.
    unsafe {
        bindings::rust_helper_rcu_gp_exp_poll_unlock(context.as_mut_ptr());
    }
    complete(entry);
}

/// Implements `synchronize_rcu()`.
///
/// # Safety
///
/// All callers must follow the public `synchronize_rcu()` context contract.
#[export]
unsafe extern "C" fn synchronize_rcu() {
    if check(Entry::Synchronize, bindings::RUST_RCU_GP_STAGE_ENTRY) {
        rollback(Entry::Synchronize);
        return;
    }
    read_side_check(false);
    if check(Entry::Synchronize, bindings::RUST_RCU_GP_STAGE_PROGRESS) {
        rollback(Entry::Synchronize);
        return;
    }
    // SAFETY: This is the established early-boot/blocking classification.
    if unsafe { bindings::rust_helper_rcu_gp_blocking() } {
        // SAFETY: The helper records the polled beginning and ending of the
        // vacuous grace period selected by Rust.
        unsafe { bindings::rust_helper_rcu_gp_vacuous_polled(false) };
        // SAFETY: The helper advances the retained boot-CPU sequence state.
        unsafe { bindings::rust_helper_rcu_gp_vacuous_advance(false) };
    } else {
        // SAFETY: The helper classifies retained global expedited policy.
        if unsafe { policy_is_expedited() } {
            // SAFETY: The caller is not in an RCU read-side section.
            unsafe { synchronize_rcu_expedited() };
        } else {
            // SAFETY: A real ordinary wait is permitted in this context.
            unsafe { synchronize_normal_core() };
        }
    }
    complete(Entry::Synchronize);
}

/// Implements `get_completed_synchronize_rcu_full()`.
///
/// # Safety
///
/// `gsp` must point to writable caller-owned `rcu_gp_seq` storage.
#[export]
unsafe extern "C" fn get_completed_synchronize_rcu_full(gsp: *mut GpSeq) {
    if check(Entry::GetCompletedFull, bindings::RUST_RCU_GP_STAGE_ENTRY)
        || check(
            Entry::GetCompletedFull,
            bindings::RUST_RCU_GP_STAGE_PROGRESS,
        )
    {
        rollback(Entry::GetCompletedFull);
        return;
    }
    // SAFETY: The public caller supplied stable writable storage.
    unsafe { write_completed_full(gsp) };
    complete(Entry::GetCompletedFull);
}

/// Implements `get_state_synchronize_rcu()`.
///
/// # Safety
///
/// All callers must publish preceding RCU-protected updates before the call.
#[export]
unsafe extern "C" fn get_state_synchronize_rcu() -> c_ulong {
    if check(Entry::GetState, bindings::RUST_RCU_GP_STAGE_ENTRY)
        || check(Entry::GetState, bindings::RUST_RCU_GP_STAGE_PROGRESS)
    {
        rollback(Entry::GetState);
        return 0;
    }
    // SAFETY: The public ordering contract is supplied by Rust's helper
    // sequence.
    let state = unsafe { normal_state_cookie() };
    complete(Entry::GetState);
    state
}

/// Implements `get_state_synchronize_rcu_full()`.
///
/// # Safety
///
/// `gsp` must point to writable caller-owned storage, and preceding updates
/// must be published before this call.
#[export]
unsafe extern "C" fn get_state_synchronize_rcu_full(gsp: *mut GpSeq) {
    if check(Entry::GetStateFull, bindings::RUST_RCU_GP_STAGE_ENTRY)
        || check(Entry::GetStateFull, bindings::RUST_RCU_GP_STAGE_PROGRESS)
    {
        rollback(Entry::GetStateFull);
        return;
    }
    // SAFETY: The public caller supplied stable writable storage.
    unsafe { full_state_snapshot(gsp) };
    complete(Entry::GetStateFull);
}

/// Implements `start_poll_synchronize_rcu()`.
///
/// # Safety
///
/// Callers must follow the public RCU update ordering contract.
#[export]
unsafe extern "C" fn start_poll_synchronize_rcu() -> c_ulong {
    if check(Entry::StartPoll, bindings::RUST_RCU_GP_STAGE_ENTRY) {
        rollback(Entry::StartPoll);
        return 0;
    }
    // SAFETY: This is the established snapshot order before starting a GP.
    let state = unsafe { normal_state_cookie() };
    // SAFETY: The helper and Rust state machine contain test rollback around
    // the retained node lock.
    unsafe { start_gp_entry(Entry::StartPoll) };
    state
}

/// Implements `start_poll_synchronize_rcu_full()`.
///
/// # Safety
///
/// `gsp` must point to writable caller-owned storage, and callers must follow
/// the public RCU update ordering contract.
#[export]
unsafe extern "C" fn start_poll_synchronize_rcu_full(gsp: *mut GpSeq) {
    if check(Entry::StartPollFull, bindings::RUST_RCU_GP_STAGE_ENTRY) {
        rollback(Entry::StartPollFull);
        return;
    }
    // SAFETY: The helper and Rust state machine contain test rollback around
    // the retained node lock. Callers supplied stable storage.
    unsafe {
        let previous = read_full(gsp);
        full_state_snapshot(gsp);
        let mut context = MaybeUninit::<StartContext>::uninit();
        bindings::rust_helper_rcu_gp_start_begin(context.as_mut_ptr());
        if check(Entry::StartPollFull, bindings::RUST_RCU_GP_STAGE_PROGRESS) {
            bindings::rust_helper_rcu_gp_start_abort(context.as_mut_ptr());
            write_full(gsp, previous.0, previous.1);
            rollback(Entry::StartPollFull);
            return;
        }
        let needwake = bindings::rust_helper_rcu_gp_start_commit(context.as_mut_ptr());
        if needwake {
            bindings::rust_helper_rcu_gp_kthread_wake();
        }
    }
    complete(Entry::StartPollFull);
}

/// Implements `poll_state_synchronize_rcu()`.
///
/// # Safety
///
/// `oldstate` must originate from a completed-state constructor or an RCU
/// snapshot operation.
#[export]
unsafe extern "C" fn poll_state_synchronize_rcu(oldstate: c_ulong) -> bool {
    if check(Entry::PollState, bindings::RUST_RCU_GP_STAGE_ENTRY)
        || check(Entry::PollState, bindings::RUST_RCU_GP_STAGE_PROGRESS)
    {
        rollback(Entry::PollState);
        return false;
    }
    // SAFETY: The retained sequence comparison validates the supplied cookie.
    let done = unsafe { poll_normal(oldstate) };
    complete(Entry::PollState);
    done
}

/// Implements `poll_state_synchronize_rcu_full()`.
///
/// # Safety
///
/// `gsp` must point to live caller-owned storage from an RCU snapshot or a
/// completed-state constructor.
#[export]
unsafe extern "C" fn poll_state_synchronize_rcu_full(gsp: *mut GpSeq) -> bool {
    if check(Entry::PollStateFull, bindings::RUST_RCU_GP_STAGE_ENTRY)
        || check(Entry::PollStateFull, bindings::RUST_RCU_GP_STAGE_PROGRESS)
    {
        rollback(Entry::PollStateFull);
        return false;
    }
    // SAFETY: The helper sequence preserves the established ordering around
    // the retained root and expedited sequence comparisons.
    let done = unsafe { poll_full(gsp) };
    complete(Entry::PollStateFull);
    done
}

/// Implements `cond_synchronize_rcu()`.
///
/// # Safety
///
/// `oldstate` must originate from a completed-state constructor or an RCU
/// snapshot, and the caller must accept a blocking wait when incomplete.
#[export]
unsafe extern "C" fn cond_synchronize_rcu(oldstate: c_ulong) {
    if check(Entry::CondSynchronize, bindings::RUST_RCU_GP_STAGE_ENTRY)
        || check(Entry::CondSynchronize, bindings::RUST_RCU_GP_STAGE_PROGRESS)
    {
        rollback(Entry::CondSynchronize);
        return;
    }
    // SAFETY: The cookie is valid under the public contract.
    if !unsafe { poll_normal(oldstate) } {
        // SAFETY: The public entry preserves the policy and expedited
        // selection of a blocking grace-period wait.
        unsafe { synchronize_rcu() };
    }
    complete(Entry::CondSynchronize);
}

/// Implements `cond_synchronize_rcu_full()`.
///
/// # Safety
///
/// `gsp` must be live caller-owned snapshot storage, and the caller must
/// accept a blocking wait when either component is incomplete.
#[export]
unsafe extern "C" fn cond_synchronize_rcu_full(gsp: *mut GpSeq) {
    if check(
        Entry::CondSynchronizeFull,
        bindings::RUST_RCU_GP_STAGE_ENTRY,
    ) || check(
        Entry::CondSynchronizeFull,
        bindings::RUST_RCU_GP_STAGE_PROGRESS,
    ) {
        rollback(Entry::CondSynchronizeFull);
        return;
    }
    // SAFETY: The snapshot storage remains valid at the call site.
    if !unsafe { poll_full(gsp) } {
        // SAFETY: The public entry preserves the policy and expedited
        // selection of a blocking grace-period wait.
        unsafe { synchronize_rcu() };
    }
    complete(Entry::CondSynchronizeFull);
}

/// Implements `synchronize_rcu_expedited()`.
///
/// # Safety
///
/// All callers must follow the public expedited grace-period contract.
#[export]
unsafe extern "C" fn synchronize_rcu_expedited() {
    if check(
        Entry::SynchronizeExpedited,
        bindings::RUST_RCU_GP_STAGE_ENTRY,
    ) {
        rollback(Entry::SynchronizeExpedited);
        return;
    }
    read_side_check(true);
    if check(
        Entry::SynchronizeExpedited,
        bindings::RUST_RCU_GP_STAGE_PROGRESS,
    ) {
        rollback(Entry::SynchronizeExpedited);
        return;
    }
    // SAFETY: The helper supplies the established early-boot classification.
    if unsafe { bindings::rust_helper_rcu_gp_blocking() } {
        // SAFETY: Rust selects the vacuous expedited grace-period path.
        unsafe { bindings::rust_helper_rcu_gp_vacuous_polled(true) };
        // SAFETY: The helper advances the retained expedited sequence.
        unsafe { bindings::rust_helper_rcu_gp_vacuous_advance(true) };
    } else {
        // SAFETY: The helper classifies retained expedited prohibition.
        if unsafe { policy_is_normal() } {
            // SAFETY: Falling back to an ordinary wait is permitted here.
            unsafe { synchronize_normal_core() };
        } else {
            // SAFETY: An expedited wait is permitted in this context.
            unsafe { synchronize_expedited_core() };
        }
    }
    complete(Entry::SynchronizeExpedited);
}

/// Implements `start_poll_synchronize_rcu_expedited()`.
///
/// # Safety
///
/// Callers must follow the public RCU update ordering contract.
#[export]
unsafe extern "C" fn start_poll_synchronize_rcu_expedited() -> c_ulong {
    if check(Entry::StartPollExpedited, bindings::RUST_RCU_GP_STAGE_ENTRY) {
        rollback(Entry::StartPollExpedited);
        return 0;
    }
    // SAFETY: This is the established snapshot order before expedited start.
    let oldstate = unsafe { normal_state_cookie() };
    // SAFETY: The state machine retains the rollback-safe expedited poll
    // request context around the optional C lock.
    unsafe {
        start_expedited_poll_for_entry(Entry::StartPollExpedited, oldstate);
    }
    oldstate
}

/// Implements `start_poll_synchronize_rcu_expedited_full()`.
///
/// # Safety
///
/// `gsp` must point to writable caller-owned storage, and callers must follow
/// the public RCU update ordering contract.
#[export]
unsafe extern "C" fn start_poll_synchronize_rcu_expedited_full(gsp: *mut GpSeq) {
    if check(
        Entry::StartPollExpeditedFull,
        bindings::RUST_RCU_GP_STAGE_ENTRY,
    ) {
        rollback(Entry::StartPollExpeditedFull);
        return;
    }
    // SAFETY: `gsp` is caller-owned and remains live during the whole call.
    unsafe {
        let previous = read_full(gsp);
        full_state_snapshot(gsp);
        let oldstate = normal_state_cookie();
        let mut context = MaybeUninit::<ExpPollContext>::uninit();
        bindings::rust_helper_rcu_gp_exp_poll_prepare(context.as_mut_ptr());
        if check(
            Entry::StartPollExpeditedFull,
            bindings::RUST_RCU_GP_STAGE_PROGRESS,
        ) {
            bindings::rust_helper_rcu_gp_exp_poll_unlock(context.as_mut_ptr());
            write_full(gsp, previous.0, previous.1);
            rollback(Entry::StartPollExpeditedFull);
            return;
        }
        if !poll_normal(oldstate) {
            bindings::rust_helper_rcu_gp_exp_poll_arm(context.as_mut_ptr(), oldstate);
        }
        bindings::rust_helper_rcu_gp_exp_poll_unlock(context.as_mut_ptr());
    }
    complete(Entry::StartPollExpeditedFull);
}

/// Implements `cond_synchronize_rcu_expedited()`.
///
/// # Safety
///
/// `oldstate` must originate from a completed constructor or snapshot, and
/// the caller must accept a blocking wait when incomplete.
#[export]
unsafe extern "C" fn cond_synchronize_rcu_expedited(oldstate: c_ulong) {
    if check(
        Entry::CondSynchronizeExpedited,
        bindings::RUST_RCU_GP_STAGE_ENTRY,
    ) || check(
        Entry::CondSynchronizeExpedited,
        bindings::RUST_RCU_GP_STAGE_PROGRESS,
    ) {
        rollback(Entry::CondSynchronizeExpedited);
        return;
    }
    // SAFETY: The cookie is valid under the public contract.
    if !unsafe { poll_normal(oldstate) } {
        // SAFETY: The public entry preserves early-boot and normal-policy
        // handling of an expedited blocking wait.
        unsafe { synchronize_rcu_expedited() };
    }
    complete(Entry::CondSynchronizeExpedited);
}

/// Implements `cond_synchronize_rcu_expedited_full()`.
///
/// # Safety
///
/// `gsp` must be live caller-owned snapshot storage, and the caller must
/// accept a blocking wait when either component is incomplete.
#[export]
unsafe extern "C" fn cond_synchronize_rcu_expedited_full(gsp: *mut GpSeq) {
    if check(
        Entry::CondSynchronizeExpeditedFull,
        bindings::RUST_RCU_GP_STAGE_ENTRY,
    ) || check(
        Entry::CondSynchronizeExpeditedFull,
        bindings::RUST_RCU_GP_STAGE_PROGRESS,
    ) {
        rollback(Entry::CondSynchronizeExpeditedFull);
        return;
    }
    // SAFETY: The snapshot storage remains valid at the call site.
    if !unsafe { poll_full(gsp) } {
        // SAFETY: The public entry preserves early-boot and normal-policy
        // handling of an expedited blocking wait.
        unsafe { synchronize_rcu_expedited() };
    }
    complete(Entry::CondSynchronizeExpeditedFull);
}

/// Resets native RCU grace-period counters and failure selection.
///
/// # Safety
///
/// The test runner must call this function before selecting a failure.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_reset() {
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
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

/// Selects an entry and stage for the next injected failure.
///
/// # Safety
///
/// The stage must identify one of the four exported test stages.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

/// Returns the number of injected failures observed since reset.
///
/// # Safety
///
/// The test runner owns serialization of test transitions.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry-stage counter.
///
/// # Safety
///
/// Entry and stage indices must be interpreted as documented enum values.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

/// Dispatches one production entry for controlled failure testing.
///
/// # Safety
///
/// The test runner must have reset counters before calling this function.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_run(entry: u32) -> i64 {
    let before = FAILURES.load(Ordering::Relaxed);
    let mut unknown = false;

    // SAFETY: This dispatches only public RCU APIs under their normal calling
    // contract. All temporary sequence storage is initialized by a helper.
    unsafe {
        match entry {
            1 => synchronize_rcu(),
            2 => {
                let mut gsp = MaybeUninit::<GpSeq>::uninit();
                get_completed_synchronize_rcu_full(gsp.as_mut_ptr());
            }
            3 => {
                let _ = get_state_synchronize_rcu();
            }
            4 => {
                let mut gsp = MaybeUninit::<GpSeq>::uninit();
                get_state_synchronize_rcu_full(gsp.as_mut_ptr());
            }
            5 => {
                let _ = start_poll_synchronize_rcu();
            }
            6 => {
                let mut gsp = MaybeUninit::<GpSeq>::uninit();
                start_poll_synchronize_rcu_full(gsp.as_mut_ptr());
            }
            7 => {
                let state = normal_state_cookie();
                let _ = poll_state_synchronize_rcu(state);
            }
            8 => {
                let mut gsp = MaybeUninit::<GpSeq>::uninit();
                full_state_snapshot(gsp.as_mut_ptr());
                let _ = poll_state_synchronize_rcu_full(gsp.as_mut_ptr());
            }
            9 => {
                let state = normal_state_cookie();
                cond_synchronize_rcu(state);
            }
            10 => {
                let mut gsp = MaybeUninit::<GpSeq>::uninit();
                full_state_snapshot(gsp.as_mut_ptr());
                cond_synchronize_rcu_full(gsp.as_mut_ptr());
            }
            11 => synchronize_rcu_expedited(),
            12 => {
                let _ = start_poll_synchronize_rcu_expedited();
            }
            13 => {
                let mut gsp = MaybeUninit::<GpSeq>::uninit();
                start_poll_synchronize_rcu_expedited_full(gsp.as_mut_ptr());
            }
            14 => {
                let state = normal_state_cookie();
                cond_synchronize_rcu_expedited(state);
            }
            15 => {
                let mut gsp = MaybeUninit::<GpSeq>::uninit();
                full_state_snapshot(gsp.as_mut_ptr());
                cond_synchronize_rcu_expedited_full(gsp.as_mut_ptr());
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

/// Checks the retained completed-cookie and not-tracked policy.
///
/// # Safety
///
/// The test runner must call this after resetting its state.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_policy() -> bool {
    let mut gsp = MaybeUninit::<GpSeq>::uninit();
    // SAFETY: The helper and test state machine initialize owned storage.
    unsafe {
        write_completed_full(gsp.as_mut_ptr());
        if read_full(gsp.as_mut_ptr()) != (COMPLETED, COMPLETED) {
            return false;
        }
        if !poll_normal(COMPLETED) || !poll_full(gsp.as_mut_ptr()) {
            return false;
        }
        write_full(gsp.as_mut_ptr(), COMPLETED, NOT_TRACKED);
        if !poll_full(gsp.as_mut_ptr()) {
            return false;
        }
    }
    true
}

/// Checks that no test failure or request selection remains pending.
///
/// # Safety
///
/// The test runner must serialize reads and injection selections.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

/// Checks that every production entry recorded one complete transition.
///
/// # Safety
///
/// The test runner must have invoked all public entries since the last reset.
#[cfg(CONFIG_RCU_GP_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_gp_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
