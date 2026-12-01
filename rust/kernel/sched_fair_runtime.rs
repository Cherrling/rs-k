// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-class runtime accounting.
//!
//! Rust directly defines `update_curr()` and `update_curr_fair()`. It owns
//! runtime-clock delta admission, current-entity update order, root runqueue
//! transition, EEVDF vruntime and deadline advancement, fair-server runtime
//! propagation, and deferred-reschedule admission. C keeps task runtime,
//! tracepoint, group, mm and cgroup accounting, bandwidth accounting, EEVDF
//! primitives, runqueue notification, buddy cleanup, and layout access.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type CfsRq = bindings::cfs_rq;
type Rq = bindings::rq;

const ACTION_ACCOUNT_RUNTIME: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_ACCOUNT_RUNTIME;
const ACTION_ROOT: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_ROOT;
const ACTION_VRUNTIME: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_VRUNTIME;
const ACTION_DEADLINE: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_DEADLINE;
const ACTION_DL_SERVER: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_DL_SERVER;
const ACTION_QUEUE_CHECK: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_QUEUE_CHECK;
const ACTION_RESCHED: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_RESCHED;
const ACTION_BUDDIES: u32 = bindings::RUST_SCHED_FAIR_RUNTIME_ACTION_BUDDIES;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Current = 1,
    Delta = 2,
    Runtime = 3,
    GroupReturn = 4,
    Root = 5,
    Vruntime = 6,
    Deadline = 7,
    DlServer = 8,
    QueueCheck = 9,
    QueueReturn = 10,
    Resched = 11,
    Buddies = 12,
    Complete = 13,
    Hierarchy = 14,
    HierarchyReturn = 15,
}

#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
const STAGE_COUNT: usize = 16;
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[cfg(not(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST))]
    let _ = stage;
}

fn has_runtime_delta(delta_exec: i64) -> bool {
    delta_exec > 0
}

fn runtime_plan(entity_is_task: bool, nr_queued: c_int, resched: bool, protected: bool) -> u32 {
    let mut plan = ACTION_ACCOUNT_RUNTIME;

    if !entity_is_task {
        return plan;
    }

    plan |= ACTION_ROOT | ACTION_VRUNTIME | ACTION_DEADLINE | ACTION_DL_SERVER | ACTION_QUEUE_CHECK;
    if nr_queued > 1 && (resched || !protected) {
        plan |= ACTION_RESCHED | ACTION_BUDDIES;
    }

    plan
}

/// Resets native fair-runtime counters and failure injection.
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_runtime_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native fair-runtime stage counter.
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_runtime_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machine.
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_runtime_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one fair-runtime stage for the next injected plan failure.
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_runtime_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure injection when its stage is reached.
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_runtime_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Returns the post-accounting fair-runtime action set.
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_runtime_test_plan(
    entity_is_task: bool,
    nr_queued: c_int,
    resched: bool,
    protected: bool,
) -> u32 {
    runtime_plan(entity_is_task, nr_queued, resched, protected)
}

/// Returns whether a positive task-runtime delta is available.
#[cfg(CONFIG_SCHED_FAIR_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_runtime_test_delta(delta_exec: i64) -> bool {
    has_runtime_delta(delta_exec)
}

/// Updates one current fair entity and admits a deferred reschedule.
///
/// # Safety
///
/// `cfs_rq` and every entity reached by the update must remain live. The
/// caller must hold the matching runqueue lock.
unsafe fn update_curr_locked(cfs_rq: *mut CfsRq) {
    record(Stage::Entry);

    // SAFETY: The fair runqueue and its current entity are protected by the
    // caller's runqueue lock.
    let curr = unsafe { bindings::rust_helper_sched_fair_runtime_h_curr(cfs_rq) };
    if curr.is_null() {
        return;
    }
    record(Stage::Current);

    // SAFETY: The current entity remains live under the runqueue lock.
    let rq = unsafe { bindings::rust_helper_sched_fair_runtime_rq_of(cfs_rq) };
    // SAFETY: The C primitive updates task runtime and accounting boundaries
    // before returning the admitted execution delta.
    let delta_exec = unsafe { bindings::rust_helper_sched_fair_runtime_update_se(rq, curr) };
    if !has_runtime_delta(delta_exec) {
        return;
    }
    record(Stage::Delta);

    // SAFETY: The fair runqueue remains live under the runqueue lock.
    unsafe { bindings::rust_helper_sched_fair_runtime_account(cfs_rq, delta_exec) };
    record(Stage::Runtime);

    // SAFETY: The entity type determines whether the hierarchy update stops
    // at this fair runqueue.
    if !unsafe { bindings::rust_helper_sched_fair_runtime_entity_is_task(curr) } {
        record(Stage::GroupReturn);
        return;
    }

    // SAFETY: The root fair runqueue belongs to the runqueue that owns the
    // current task entity.
    let root_cfs = unsafe { bindings::rust_helper_sched_fair_runtime_rq_cfs(rq) };
    record(Stage::Root);

    // SAFETY: The current entity belongs to the root runqueue update.
    unsafe { bindings::rust_helper_sched_fair_runtime_add_vruntime(curr, delta_exec) };
    record(Stage::Vruntime);

    // SAFETY: The current root entity remains live under the runqueue lock.
    let resched =
        unsafe { bindings::rust_helper_sched_fair_runtime_update_deadline(root_cfs, curr) };
    record(Stage::Deadline);

    // SAFETY: The fair server belongs to this runqueue.
    unsafe { bindings::rust_helper_sched_fair_runtime_dl_server(rq, delta_exec) };
    record(Stage::DlServer);

    // SAFETY: The root fair runqueue counters are stable under the lock.
    let nr_queued = unsafe { bindings::rust_helper_sched_fair_runtime_nr_queued(root_cfs) };
    // SAFETY: The current entity remains live until this call returns.
    let protected = unsafe { bindings::rust_helper_sched_fair_runtime_protect_slice(curr) };
    record(Stage::QueueCheck);

    let plan = runtime_plan(true, nr_queued, resched, protected);
    if plan & ACTION_QUEUE_CHECK == 0 || nr_queued <= 1 {
        record(Stage::QueueReturn);
        return;
    }

    if plan & ACTION_RESCHED != 0 {
        // SAFETY: Deferred rescheduling is requested on this runqueue.
        unsafe { bindings::rust_helper_sched_fair_runtime_resched(rq) };
        record(Stage::Resched);
    }
    if plan & ACTION_BUDDIES != 0 {
        // SAFETY: The current entity and root fair runqueue remain live.
        unsafe { bindings::rust_helper_sched_fair_runtime_clear_buddies(root_cfs, curr) };
        record(Stage::Buddies);
    }

    record(Stage::Complete);
}

/// Defines the production current fair-entity runtime update.
///
/// # Safety
///
/// `cfs_rq` must remain live and the caller must hold the matching runqueue
/// lock.
#[export]
unsafe extern "C" fn update_curr(cfs_rq: *mut CfsRq) {
    // SAFETY: The caller satisfies the direct fair-runtime entry contract.
    unsafe { update_curr_locked(cfs_rq) }
}

/// Defines the production fair-class current-task update.
///
/// # Safety
///
/// `rq`, its donor task, and every parent entity must remain live. The caller
/// must hold the runqueue lock.
#[export]
unsafe extern "C" fn update_curr_fair(rq: *mut Rq) {
    // SAFETY: The caller holds the runqueue lock.
    let mut se = unsafe { bindings::rust_helper_sched_fair_runtime_donor(rq) };

    while !se.is_null() {
        record(Stage::Hierarchy);
        // SAFETY: The donor hierarchy is live under the runqueue lock.
        let cfs_rq = unsafe { bindings::rust_helper_sched_fair_runtime_entity_cfs(se) };
        // SAFETY: The hierarchy runqueue belongs to the same lock set.
        unsafe { update_curr_locked(cfs_rq) };
        // SAFETY: The parent belongs to the same live donor hierarchy.
        se = unsafe { bindings::rust_helper_sched_fair_runtime_entity_parent(se) };
    }

    record(Stage::HierarchyReturn);
}
