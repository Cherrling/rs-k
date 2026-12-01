// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-class enqueue state.
//!
//! Rust directly defines `enqueue_task_fair()`. It owns throttled-task
//! admission, delayed requeue selection, current-entity placement, hierarchy
//! traversal, counter propagation, root insertion, deferred-server activation,
//! overutilization admission, and final runqueue update order. C keeps the
//! EEVDF primitives, rbtree and accounting operations, clock updates, and
//! runqueue layout.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Rq = bindings::rq;
type Task = bindings::task_struct;

const ENQUEUE_WAKEUP: c_int = bindings::RUST_SCHED_FAIR_ENQUEUE_WAKEUP as c_int;
const ENQUEUE_DELAYED: c_int = bindings::RUST_SCHED_FAIR_ENQUEUE_DELAYED as c_int;
const ENQUEUE_QUEUED: c_int = bindings::RUST_SCHED_FAIR_ENQUEUE_QUEUED as c_int;

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const ACTION_CONTINUE: u32 = bindings::RUST_SCHED_FAIR_ENQUEUE_ACTION_CONTINUE;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const ACTION_THROTTLED: u32 = bindings::RUST_SCHED_FAIR_ENQUEUE_ACTION_THROTTLED;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const ACTION_DELAYED: u32 = bindings::RUST_SCHED_FAIR_ENQUEUE_ACTION_DELAYED;

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const ENTITY_ENQUEUE: u32 = bindings::RUST_SCHED_FAIR_ENTITY_ENQUEUE;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const ENTITY_UPDATE: u32 = bindings::RUST_SCHED_FAIR_ENTITY_UPDATE;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const ENTITY_REQUEUE: u32 = bindings::RUST_SCHED_FAIR_ENTITY_REQUEUE;

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const POST_REWEIGHT: u32 = bindings::RUST_SCHED_FAIR_POST_REWEIGHT;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const POST_PLACE: u32 = bindings::RUST_SCHED_FAIR_POST_PLACE;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const POST_ENQUEUE: u32 = bindings::RUST_SCHED_FAIR_POST_ENQUEUE;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const POST_DL_SERVER: u32 = bindings::RUST_SCHED_FAIR_POST_DL_SERVER;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const POST_OVERUTILIZED: u32 = bindings::RUST_SCHED_FAIR_POST_OVERUTILIZED;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const POST_ACCOUNT: u32 = bindings::RUST_SCHED_FAIR_POST_ACCOUNT;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const POST_FINALIZE: u32 = bindings::RUST_SCHED_FAIR_POST_FINALIZE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    ThrottleCheck = 1,
    ThrottleReturn = 2,
    UtilEst = 3,
    CurrUpdate = 4,
    DelayedReturn = 5,
    Iowait = 6,
    CurrPlace = 7,
    Requeue = 8,
    Hierarchy = 9,
    HierarchyEnqueue = 10,
    HierarchyUpdate = 11,
    Account = 12,
    Idle = 13,
    Weight = 14,
    PostReweight = 15,
    PostPlace = 16,
    PostEnqueue = 17,
    DlServer = 18,
    NrRunning = 19,
    Overutilized = 20,
    AssertList = 21,
    Hrtick = 22,
    Complete = 23,
}

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const STAGE_COUNT: usize = 24;
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
fn start_plan(throttled: bool, enqueue_result: bool, delayed: bool) -> u32 {
    if throttled && enqueue_result {
        ACTION_THROTTLED
    } else if delayed {
        ACTION_DELAYED
    } else {
        ACTION_CONTINUE
    }
}

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
fn entity_plan(on_rq: bool, delayed: bool) -> u32 {
    if !on_rq {
        ENTITY_ENQUEUE
    } else if delayed {
        ENTITY_REQUEUE
    } else {
        ENTITY_UPDATE
    }
}

#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
fn post_plan(curr: bool, old_count: c_int, new_count: c_int, task_new: bool) -> u32 {
    let mut plan = POST_ACCOUNT | POST_FINALIZE;

    if !curr {
        plan |= POST_REWEIGHT | POST_PLACE | POST_ENQUEUE;
    }
    if old_count == 0 && new_count != 0 {
        plan |= POST_DL_SERVER;
    }
    if !task_new {
        plan |= POST_OVERUTILIZED;
    }

    plan
}

fn needs_util_est(delayed: bool, enqueue_delayed: bool) -> bool {
    !delayed || enqueue_delayed
}

/// Resets native fair-enqueue counters and failure injection.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native fair-enqueue stage counter.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machine.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one fair-enqueue stage for the next injected plan failure.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure injection when its stage is reached.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Returns the top-level action for throttle and delayed-requeue inputs.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_start_plan(
    throttled: bool,
    enqueue_result: bool,
    delayed: bool,
) -> u32 {
    start_plan(throttled, enqueue_result, delayed)
}

/// Returns the hierarchy action for one entity state.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_entity_plan(on_rq: bool, delayed: bool) -> u32 {
    entity_plan(on_rq, delayed)
}

/// Returns the post-hierarchy action set.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_post_plan(
    curr: bool,
    old_count: c_int,
    new_count: c_int,
    task_new: bool,
) -> u32 {
    post_plan(curr, old_count, new_count, task_new)
}

/// Returns whether estimated utilization must be published.
#[cfg(CONFIG_SCHED_FAIR_ENQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_enqueue_test_util_est(delayed: bool, enqueue_delayed: bool) -> bool {
    needs_util_est(delayed, enqueue_delayed)
}

/// Implements the production fair-class enqueue state machine.
///
/// # Safety
///
/// `rq` and `task` must remain live and the caller must hold the runqueue lock
/// across the complete call.
unsafe fn enqueue_fair_locked(rq: *mut Rq, task: *mut Task, flags: c_int) {
    record(Stage::Entry);

    // SAFETY: The caller holds the runqueue lock.
    let old_count = unsafe { bindings::rust_helper_sched_fair_enqueue_count(rq) };
    let task_new = flags & ENQUEUE_WAKEUP == 0;
    // SAFETY: The task belongs to this runqueue transaction.
    let se = unsafe { bindings::rust_helper_sched_fair_enqueue_task_entity(task) };
    // SAFETY: The caller holds the root fair runqueue.
    let root_cfs = unsafe { bindings::rust_helper_sched_fair_enqueue_rq_cfs(rq) };

    // SAFETY: The task throttle state remains stable under the runqueue lock.
    let throttled = unsafe { bindings::rust_helper_sched_fair_enqueue_task_throttled(task) };
    if throttled {
        record(Stage::ThrottleCheck);
        // SAFETY: A throttled task can be moved to the limbo list.
        if unsafe { bindings::rust_helper_sched_fair_enqueue_throttled_task(task) } {
            record(Stage::ThrottleReturn);
            return;
        }
    }

    // SAFETY: The entity belongs to this runqueue transaction.
    let delayed = unsafe { bindings::rust_helper_sched_fair_enqueue_delayed(se) };
    if needs_util_est(delayed, flags & ENQUEUE_DELAYED != 0) {
        // SAFETY: The root fair runqueue and task are live.
        unsafe { bindings::rust_helper_sched_fair_enqueue_util_est(rq, task) };
        record(Stage::UtilEst);
    }

    // SAFETY: The caller holds the root fair runqueue lock.
    unsafe { bindings::rust_helper_sched_fair_enqueue_update_curr_eevdf(root_cfs) };
    record(Stage::CurrUpdate);

    if flags & ENQUEUE_DELAYED != 0 {
        // SAFETY: The delayed entity is owned by this enqueue transaction.
        unsafe { bindings::rust_helper_sched_fair_enqueue_requeue_delayed(root_cfs, se) };
        record(Stage::DelayedReturn);
        return;
    }

    // SAFETY: The task remains live under the runqueue lock.
    if unsafe { bindings::rust_helper_sched_fair_enqueue_task_iowait(task) } {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_fair_enqueue_cpufreq_iowait(rq) };
        record(Stage::Iowait);
    }

    // SAFETY: The root current entity is stable under the runqueue lock.
    let curr = unsafe { bindings::rust_helper_sched_fair_enqueue_is_curr(root_cfs, se) };
    if curr {
        // SAFETY: The current entity is not stored in the root rbtree.
        unsafe { bindings::rust_helper_sched_fair_enqueue_place(root_cfs, se, flags) };
        record(Stage::CurrPlace);
    }

    // SAFETY: Entity membership is stable under the runqueue lock.
    let on_rq = unsafe { bindings::rust_helper_sched_fair_enqueue_entity_on_rq(se) };
    // SAFETY: Placement may modify the delayed state of this entity.
    if on_rq && unsafe { bindings::rust_helper_sched_fair_enqueue_delayed(se) } {
        // SAFETY: The delayed root entity is owned by this transaction.
        unsafe { bindings::rust_helper_sched_fair_enqueue_requeue_delayed(root_cfs, se) };
        record(Stage::Requeue);
    }

    // SAFETY: The weight and task policy remain live under the runqueue lock.
    let mut weight = unsafe { bindings::rust_helper_sched_fair_enqueue_initial_weight() };
    // SAFETY: The task remains live under the runqueue lock.
    let mut h_nr_idle = unsafe { bindings::rust_helper_sched_fair_enqueue_task_idle(task) };
    let mut h_nr_runnable = 1;
    // SAFETY: The delayed state belongs to this enqueue transaction.
    if task_new && unsafe { bindings::rust_helper_sched_fair_enqueue_delayed(se) } {
        h_nr_runnable = 0;
    }

    let mut cursor = se;
    let mut step_flags = flags;
    while !cursor.is_null() {
        record(Stage::Hierarchy);
        // SAFETY: The hierarchy entity is live under the runqueue lock.
        let cfs_rq = unsafe { bindings::rust_helper_sched_fair_enqueue_entity_cfs(cursor) };
        // SAFETY: The caller holds every fair runqueue in this hierarchy.
        unsafe { bindings::rust_helper_sched_fair_enqueue_update_cfs(cfs_rq) };

        // SAFETY: Entity membership is stable under the runqueue lock.
        if unsafe { bindings::rust_helper_sched_fair_enqueue_entity_on_rq(cursor) } {
            // SAFETY: The existing entity belongs to this fair runqueue.
            unsafe { bindings::rust_helper_sched_fair_enqueue_existing(cfs_rq, cursor) };
            record(Stage::HierarchyUpdate);
        } else {
            // SAFETY: The new entity belongs to this fair runqueue.
            unsafe { bindings::rust_helper_sched_fair_enqueue_entity(cfs_rq, cursor, step_flags) };
            record(Stage::HierarchyEnqueue);
        }

        // SAFETY: The fair runqueue counters are protected by the runqueue lock.
        unsafe {
            bindings::rust_helper_sched_fair_enqueue_account(cfs_rq, h_nr_runnable, h_nr_idle)
        };
        record(Stage::Account);

        // SAFETY: Idle-group state is stable under the runqueue lock.
        if unsafe { bindings::rust_helper_sched_fair_enqueue_cfs_idle(cfs_rq) } {
            h_nr_idle = 1;
            record(Stage::Idle);
        }

        // SAFETY: The propagated weight is valid for this hierarchy step.
        weight = unsafe { bindings::rust_helper_sched_fair_enqueue_weight(cfs_rq, cursor, weight) };
        record(Stage::Weight);

        // SAFETY: The parent belongs to the same bottom-up hierarchy traversal.
        cursor = unsafe { bindings::rust_helper_sched_fair_enqueue_entity_parent(cursor) };
        step_flags = ENQUEUE_WAKEUP;
    }

    if !curr {
        // SAFETY: The root entity uses the weight returned by the hierarchy walk.
        unsafe { bindings::rust_helper_sched_fair_enqueue_reweight(root_cfs, se, weight) };
        record(Stage::PostReweight);

        // SAFETY: The root entity is ready for queued placement.
        unsafe {
            bindings::rust_helper_sched_fair_enqueue_place(root_cfs, se, flags | ENQUEUE_QUEUED)
        };
        record(Stage::PostPlace);

        // SAFETY: The root entity is not current and belongs in the rbtree.
        unsafe { bindings::rust_helper_sched_fair_enqueue_entity_tree(root_cfs, se) };
        record(Stage::PostEnqueue);
    }

    // SAFETY: The fair runqueue count remains protected by the runqueue lock.
    let new_count = unsafe { bindings::rust_helper_sched_fair_enqueue_count(rq) };
    if old_count == 0 && new_count != 0 {
        // SAFETY: The fair class became non-empty for this runqueue.
        unsafe { bindings::rust_helper_sched_fair_enqueue_dl_start(rq) };
        record(Stage::DlServer);
    }

    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_fair_enqueue_add_nr(rq) };
    record(Stage::NrRunning);

    if !task_new {
        // SAFETY: The caller holds the runqueue lock.
        unsafe { bindings::rust_helper_sched_fair_enqueue_update_overutilized(rq) };
        record(Stage::Overutilized);
    }

    // SAFETY: The complete hierarchy is connected to the leaf list.
    unsafe { bindings::rust_helper_sched_fair_enqueue_assert_leaf(rq) };
    record(Stage::AssertList);
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_fair_enqueue_hrtick(rq) };
    record(Stage::Hrtick);
    record(Stage::Complete);
}

/// Defines the production fair-class enqueue entry.
///
/// # Safety
///
/// `rq` and `task` must remain live and the caller must hold the runqueue lock.
#[export]
unsafe extern "C" fn enqueue_task_fair(rq: *mut Rq, task: *mut Task, flags: c_int) {
    // SAFETY: The caller satisfies the direct scheduler entry contract.
    unsafe { enqueue_fair_locked(rq, task, flags) }
}
