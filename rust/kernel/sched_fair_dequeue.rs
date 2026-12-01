// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-class dequeue state.
//!
//! Rust directly defines `dequeue_task_fair()`. It owns throttled-task removal,
//! delayed-dequeue policy, entity eligibility and deferral, hierarchy removal,
//! counter propagation, relative-deadline preservation, idle-balance
//! admission, and the delayed-task block handoff. C keeps the EEVDF dequeue,
//! load and rbtree primitives, runqueue layout, throttle clock, task blocking,
//! and the complete fallback implementation.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Rq = bindings::rq;
type Task = bindings::task_struct;

const DEQUEUE_SLEEP: c_int = bindings::RUST_SCHED_FAIR_DEQUEUE_SLEEP as c_int;
const DEQUEUE_DELAYED: c_int = bindings::RUST_SCHED_FAIR_DEQUEUE_DELAYED as c_int;
const DEQUEUE_SPECIAL: c_int = bindings::RUST_SCHED_FAIR_DEQUEUE_SPECIAL as c_int;
const DEQUEUE_THROTTLE: c_int = bindings::RUST_SCHED_FAIR_DEQUEUE_THROTTLE as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    ThrottleCheck = 1,
    ThrottleReturn = 2,
    Entity = 3,
    Root = 4,
    Delayed = 5,
    UtilEst = 6,
    WasIdle = 7,
    ClearBuddies = 8,
    CurrUpdate = 9,
    Lag = 10,
    DelayedFlag = 11,
    DelayDecision = 12,
    Defer = 13,
    Hierarchy = 14,
    HierarchyDequeue = 15,
    HierarchyUpdate = 16,
    Account = 17,
    Idle = 18,
    ThrottleClock = 19,
    RelDeadline = 20,
    RemoveEntity = 21,
    NrRunning = 22,
    IdleBalance = 23,
    ClearDelayed = 24,
    Block = 25,
    Complete = 26,
    Return = 27,
}

#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
const STAGE_COUNT: usize = 28;
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST))]
    let _ = stage;
}

fn delay_candidate(task_sleep: bool, restricted: bool) -> bool {
    task_sleep && !restricted
}

fn should_delay(candidate: bool, feature: bool, eligible: bool) -> bool {
    candidate && feature && !eligible
}

fn hierarchy_continue(dequeue: bool, has_load: bool) -> bool {
    dequeue && !has_load
}

fn rel_deadline_plan(feature: bool, task_sleep: bool) -> bool {
    feature && !task_sleep
}

fn idle_balance_plan(was_idle: bool, now_idle: bool) -> bool {
    !was_idle && now_idle
}

/// Resets native fair-dequeue counters and failure injection.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native fair-dequeue stage counter.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machine.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one fair-dequeue stage for the next injected plan failure.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure injection when its stage is reached.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Returns whether the request is eligible for delayed dequeue.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_candidate(task_sleep: bool, restricted: bool) -> bool {
    delay_candidate(task_sleep, restricted)
}

/// Returns whether the candidate entity must be deferred.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_delay(
    candidate: bool,
    feature: bool,
    eligible: bool,
) -> bool {
    should_delay(candidate, feature, eligible)
}

/// Returns whether hierarchy removal continues above the current entity.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_hierarchy(dequeue: bool, has_load: bool) -> bool {
    hierarchy_continue(dequeue, has_load)
}

/// Returns whether the removed entity needs relative-deadline preservation.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_rel(feature: bool, task_sleep: bool) -> bool {
    rel_deadline_plan(feature, task_sleep)
}

/// Returns whether dequeue must bring the next balance forward.
#[cfg(CONFIG_SCHED_FAIR_DEQUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_dequeue_test_idle(was_idle: bool, now_idle: bool) -> bool {
    idle_balance_plan(was_idle, now_idle)
}

/// Removes the complete entity hierarchy for one fair task.
///
/// # Safety
///
/// `task` must be queued on `rq`, and `flags` must describe this dequeue
/// transaction. The caller must hold the runqueue lock.
unsafe fn dequeue_hierarchy(task: *mut Task, flags: c_int) {
    let task_sleep = flags & DEQUEUE_SLEEP != 0;
    let task_delayed = flags & DEQUEUE_DELAYED != 0;
    let task_throttled = flags & DEQUEUE_THROTTLE != 0;
    let mut dequeue = true;
    let mut step_flags = flags;
    // SAFETY: The task entity is live under the runqueue lock.
    let mut se = unsafe { bindings::rust_helper_sched_fair_dequeue_task_entity(task) };
    // SAFETY: The task idle policy remains live under the runqueue lock.
    let mut h_nr_idle = unsafe { bindings::rust_helper_sched_fair_dequeue_task_idle(task) };
    // SAFETY: The delayed state is stable before hierarchy removal starts.
    let delayed = unsafe { bindings::rust_helper_sched_fair_dequeue_delayed(se) };
    let h_nr_runnable = if task_sleep || task_delayed || !delayed {
        1
    } else {
        0
    };

    while !se.is_null() {
        record(Stage::Hierarchy);
        // SAFETY: The hierarchy entity is live under the runqueue lock.
        let cfs_rq = unsafe { bindings::rust_helper_sched_fair_dequeue_entity_cfs(se) };
        // SAFETY: The caller holds every fair runqueue in this hierarchy.
        unsafe { bindings::rust_helper_sched_fair_dequeue_update_cfs(cfs_rq) };

        if dequeue {
            // SAFETY: The entity belongs to this fair runqueue.
            unsafe { bindings::rust_helper_sched_fair_dequeue_entity(cfs_rq, se, step_flags) };
            record(Stage::HierarchyDequeue);
            // SAFETY: The fair runqueue load is stable under the runqueue lock.
            let has_load = unsafe { bindings::rust_helper_sched_fair_dequeue_cfs_has_load(cfs_rq) };
            dequeue = hierarchy_continue(dequeue, has_load);
        } else {
            // SAFETY: The lower hierarchy changed, so update this existing entity.
            unsafe { bindings::rust_helper_sched_fair_dequeue_existing(cfs_rq, se) };
            record(Stage::HierarchyUpdate);
        }

        // SAFETY: The counters are protected by the runqueue lock.
        unsafe {
            bindings::rust_helper_sched_fair_dequeue_account(cfs_rq, h_nr_runnable, h_nr_idle)
        };
        record(Stage::Account);

        // SAFETY: Idle-group state is stable under the runqueue lock.
        if unsafe { bindings::rust_helper_sched_fair_dequeue_cfs_idle(cfs_rq) } {
            h_nr_idle = 1;
            record(Stage::Idle);
        }

        let hierarchy_throttled = if task_throttled {
            // SAFETY: The hierarchy state belongs to this throttled dequeue.
            unsafe { bindings::rust_helper_sched_fair_dequeue_throttled_hierarchy(cfs_rq) }
        } else {
            false
        };
        if hierarchy_throttled {
            // SAFETY: The throttle clock belongs to this fair runqueue.
            unsafe { bindings::rust_helper_sched_fair_dequeue_record_throttle_clock(cfs_rq) };
            record(Stage::ThrottleClock);
        }

        // SAFETY: The parent belongs to the same bottom-up traversal.
        se = unsafe { bindings::rust_helper_sched_fair_dequeue_entity_parent(se) };
        step_flags |= DEQUEUE_SLEEP;
        step_flags &= !(DEQUEUE_DELAYED | DEQUEUE_SPECIAL);
    }
}

/// Removes one fair task or records that it remains delayed.
///
/// This internal entry preserves the C throttle-unthrottle reconciliation call
/// while all removal state remains in Rust.
///
/// # Safety
///
/// `task` must be queued on `rq`, and the caller must hold the runqueue lock.
#[export]
unsafe extern "C" fn __dequeue_task(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool {
    // SAFETY: The task and root runqueue are live under the runqueue lock.
    let se = unsafe { bindings::rust_helper_sched_fair_dequeue_task_entity(task) };
    // SAFETY: The caller holds the root fair runqueue lock.
    let root_cfs = unsafe { bindings::rust_helper_sched_fair_dequeue_rq_cfs(rq) };
    // SAFETY: The runqueue state is observed before any dequeue operation.
    let was_sched_idle = unsafe { bindings::rust_helper_sched_fair_dequeue_sched_idle_rq(rq) };
    record(Stage::WasIdle);
    let task_sleep = flags & DEQUEUE_SLEEP != 0;
    let task_delayed = flags & DEQUEUE_DELAYED != 0;

    // SAFETY: Root buddies are removed before current-entity accounting.
    unsafe { bindings::rust_helper_sched_fair_dequeue_clear_buddies(root_cfs, se) };
    record(Stage::ClearBuddies);

    // SAFETY: The root current entity is updated before lag accounting.
    unsafe { bindings::rust_helper_sched_fair_dequeue_update_curr_eevdf(root_cfs) };
    record(Stage::CurrUpdate);
    // SAFETY: The root entity lag is updated before dequeue policy.
    unsafe { bindings::rust_helper_sched_fair_dequeue_update_entity_lag(root_cfs, se) };
    record(Stage::Lag);

    // SAFETY: The entity delayed state is stable under the runqueue lock.
    let delayed = unsafe { bindings::rust_helper_sched_fair_dequeue_delayed(se) };
    record(Stage::DelayedFlag);
    if task_delayed {
        if !delayed {
            // SAFETY: A delayed dequeue must observe delayed entity state.
            unsafe { bindings::rust_helper_sched_fair_dequeue_warn_delayed_missing() };
        }
    } else {
        let restricted = flags & (DEQUEUE_SPECIAL | DEQUEUE_THROTTLE) != 0;
        let candidate = delay_candidate(task_sleep, restricted);
        record(Stage::DelayDecision);
        if candidate && delayed {
            // SAFETY: A sleeping entity must not already be delayed.
            unsafe { bindings::rust_helper_sched_fair_dequeue_warn_delayed_present() };
        }

        let mut defer = false;
        if candidate {
            // SAFETY: The scheduler feature state is stable for this transaction.
            let feature = unsafe { bindings::rust_helper_sched_fair_dequeue_delay_feature() };
            if feature {
                // SAFETY: The eligible entity belongs to this fair runqueue.
                let eligible = unsafe {
                    bindings::rust_helper_sched_fair_dequeue_entity_eligible(root_cfs, se)
                };
                defer = should_delay(true, feature, eligible);
            }
        }
        if defer {
            // SAFETY: The delayed entity remains owned by this transaction.
            unsafe { bindings::rust_helper_sched_fair_dequeue_update_util_est(root_cfs, se) };
            // SAFETY: The entity remains queued with delayed state.
            unsafe { bindings::rust_helper_sched_fair_dequeue_set_delayed(se) };
            record(Stage::Defer);
            return false;
        }
    }

    // SAFETY: The caller holds the complete entity hierarchy lock set.
    unsafe { dequeue_hierarchy(task, flags) };

    // SAFETY: The feature state is stable for this transaction.
    let place_rel_deadline =
        unsafe { bindings::rust_helper_sched_fair_dequeue_place_rel_deadline() };
    if rel_deadline_plan(place_rel_deadline, task_sleep) {
        // SAFETY: The removed entity remains live until the call returns.
        unsafe { bindings::rust_helper_sched_fair_dequeue_update_rel_deadline(se) };
        record(Stage::RelDeadline);
    }

    // SAFETY: The root current and removed entities are stable under the lock.
    if !unsafe { bindings::rust_helper_sched_fair_dequeue_is_curr(root_cfs, se) } {
        // SAFETY: The non-current entity belongs to the root rbtree.
        unsafe { bindings::rust_helper_sched_fair_dequeue_remove_entity(root_cfs, se) };
        record(Stage::RemoveEntity);
    }

    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_sched_fair_dequeue_sub_nr(rq) };
    record(Stage::NrRunning);

    // SAFETY: The new scheduler-idle state is observed after count removal.
    let now_sched_idle = unsafe { bindings::rust_helper_sched_fair_dequeue_sched_idle_rq(rq) };
    if idle_balance_plan(was_sched_idle, now_sched_idle) {
        // SAFETY: Early balancing is requested on this runqueue.
        unsafe { bindings::rust_helper_sched_fair_dequeue_set_next_balance_now(rq) };
        record(Stage::IdleBalance);
    }

    if task_delayed {
        // SAFETY: The delayed entity remains live until block publication.
        unsafe { bindings::rust_helper_sched_fair_dequeue_clear_delayed(se) };
        record(Stage::ClearDelayed);
        if !task_sleep {
            // SAFETY: A delayed dequeue must be a sleep transition.
            unsafe { bindings::rust_helper_sched_fair_dequeue_warn_delayed_not_sleep() };
        }
        // SAFETY: The task state is stable before the final block transition.
        let on_rq = unsafe { bindings::rust_helper_sched_fair_dequeue_task_on_rq(task) };
        if on_rq != 1 {
            // SAFETY: A delayed task must remain queued until block publication.
            unsafe { bindings::rust_helper_sched_fair_dequeue_warn_delayed_on_rq() };
        }

        // SAFETY: Blocking is the final operation that may release the task.
        unsafe { bindings::rust_helper_sched_fair_dequeue_block_task(rq, task) };
        record(Stage::Block);
    }

    record(Stage::Complete);
    true
}

/// Implements the production fair-class dequeue state machine.
///
/// # Safety
///
/// `rq` and `task` must remain live and the caller must hold the runqueue lock.
unsafe fn dequeue_fair_locked(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool {
    record(Stage::Entry);

    // SAFETY: The task throttle state remains stable under the runqueue lock.
    if unsafe { bindings::rust_helper_sched_fair_dequeue_task_throttled(task) } {
        record(Stage::ThrottleCheck);
        // SAFETY: A throttled task can leave through the existing removal path.
        unsafe { bindings::rust_helper_sched_fair_dequeue_throttled_task(task, flags) };
        record(Stage::ThrottleReturn);
        record(Stage::Return);
        return true;
    }

    // SAFETY: The task entity is live under the runqueue lock.
    let se = unsafe { bindings::rust_helper_sched_fair_dequeue_task_entity(task) };
    record(Stage::Entity);
    // SAFETY: The caller holds the root fair runqueue lock.
    let _root_cfs = unsafe { bindings::rust_helper_sched_fair_dequeue_rq_cfs(rq) };
    record(Stage::Root);
    // SAFETY: The entity delayed state is stable under the runqueue lock.
    let delayed = unsafe { bindings::rust_helper_sched_fair_dequeue_delayed(se) };
    record(Stage::Delayed);

    if !delayed {
        // SAFETY: The task and root fair runqueue are live.
        unsafe { bindings::rust_helper_sched_fair_dequeue_util_est(rq, task) };
        record(Stage::UtilEst);
    }

    // SAFETY: The task is queued on the caller's runqueue.
    let result = unsafe { __dequeue_task(rq, task, flags) };
    record(Stage::Return);
    result
}

/// Defines the production fair-class dequeue entry.
///
/// # Safety
///
/// `rq` and `task` must remain live and the caller must hold the runqueue lock.
#[export]
unsafe extern "C" fn dequeue_task_fair(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool {
    // SAFETY: The caller satisfies the direct scheduler entry contract.
    unsafe { dequeue_fair_locked(rq, task, flags) }
}
