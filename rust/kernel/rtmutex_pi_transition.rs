// SPDX-License-Identifier: GPL-2.0-only

//! Native RT-mutex PI acquisition and owner transition.
//!
//! Rust directly defines the shared `try_to_take_rt_mutex()` transition used
//! by regular RT mutexes, RT rwlocks, RT spinlocks, and wound-wait mutexes.
//! Rust owns waiter marking, owner checks, priority and deadline stealing,
//! waiter removal, blocked-task cleanup, top-waiter PI publication, and final
//! owner installation.

use crate::{bindings, ffi::c_int};
use macros::export;

#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type RtMutex = bindings::rt_mutex_base;
type Task = bindings::task_struct;
type Waiter = bindings::rt_mutex_waiter;

const MAX_RT_PRIO: c_int = bindings::MAX_RT_PRIO as c_int;
const DEFAULT_PRIO: c_int = bindings::DEFAULT_PRIO as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    MarkWaiters = 1,
    Owner = 2,
    Queued = 3,
    Trylock = 4,
    Dequeue = 5,
    TaskLock = 6,
    ClearBlocked = 7,
    EnqueuePi = 8,
    SetOwner = 9,
    Complete = 10,
}

#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
const STAGE_COUNT: usize = 11;
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
    {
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
            return true;
        }
    }
    #[cfg(not(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST))]
    let _ = stage;
    false
}

fn effective_priority(prio: c_int) -> c_int {
    if prio < MAX_RT_PRIO {
        prio
    } else {
        DEFAULT_PRIO
    }
}

fn deadline_before(left: u64, right: u64) -> bool {
    (left.wrapping_sub(right) as i64) < 0
}

fn node_less(left_prio: c_int, left_deadline: u64, right_prio: c_int, right_deadline: u64) -> bool {
    if left_prio < right_prio {
        return true;
    }
    left_prio < 0 && deadline_before(left_deadline, right_deadline)
}

fn node_equal(
    left_prio: c_int,
    left_deadline: u64,
    right_prio: c_int,
    right_deadline: u64,
) -> bool {
    if left_prio != right_prio {
        return false;
    }
    left_prio >= 0 || left_deadline == right_deadline
}

fn steal_node(
    waiter_prio: c_int,
    waiter_deadline: u64,
    top_prio: c_int,
    top_deadline: u64,
    allow_lateral_steal: bool,
) -> bool {
    if node_less(waiter_prio, waiter_deadline, top_prio, top_deadline) {
        return true;
    }
    if !allow_lateral_steal || waiter_prio < MAX_RT_PRIO {
        return false;
    }
    node_equal(waiter_prio, waiter_deadline, top_prio, top_deadline)
}

/// Compares a queued waiter with the current top waiter.
///
/// # Safety
///
/// Both waiters must be queued on the same lock, and the caller must hold
/// `lock->wait_lock`.
unsafe fn queued_waiter_can_steal(
    waiter: *mut Waiter,
    top: *mut Waiter,
    allow_lateral_steal: bool,
) -> bool {
    // SAFETY: Both waiters are queued under the caller's lock->wait_lock.
    let waiter_prio = unsafe { bindings::rust_helper_rtmutex_waiter_prio(waiter) };
    // SAFETY: The waiter remains stable under lock->wait_lock.
    let waiter_deadline = unsafe { bindings::rust_helper_rtmutex_waiter_deadline(waiter) };
    // SAFETY: The top waiter remains stable under lock->wait_lock.
    let top_prio = unsafe { bindings::rust_helper_rtmutex_waiter_prio(top) };
    // SAFETY: The top waiter remains stable under lock->wait_lock.
    let top_deadline = unsafe { bindings::rust_helper_rtmutex_waiter_deadline(top) };

    steal_node(
        waiter_prio,
        waiter_deadline,
        top_prio,
        top_deadline,
        allow_lateral_steal,
    )
}

/// Compares the acquisition task with the current top waiter.
///
/// # Safety
///
/// `task` must be the valid acquisition target. `top` must be queued on the
/// lock, and the caller must hold `lock->wait_lock`.
unsafe fn trylock_can_steal(task: *mut Task, top: *mut Waiter, allow_lateral_steal: bool) -> bool {
    // SAFETY: The task is the caller's valid acquisition target.
    let task_prio = effective_priority(unsafe { bindings::rust_helper_rtmutex_task_prio(task) });
    // SAFETY: The task remains valid for this acquisition attempt.
    let task_deadline = unsafe { bindings::rust_helper_rtmutex_task_deadline(task) };
    // SAFETY: The top waiter remains stable under lock->wait_lock.
    let top_prio = unsafe { bindings::rust_helper_rtmutex_waiter_prio(top) };
    // SAFETY: The top waiter remains stable under lock->wait_lock.
    let top_deadline = unsafe { bindings::rust_helper_rtmutex_waiter_deadline(top) };

    steal_node(
        task_prio,
        task_deadline,
        top_prio,
        top_deadline,
        allow_lateral_steal,
    )
}

/// Resets native RT-mutex transition counters and failure selection.
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_rtmutex_pi_transition_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native RT-mutex transition stage counter.
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_rtmutex_pi_transition_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected native RT-mutex transition failures.
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_rtmutex_pi_transition_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one native RT-mutex transition stage for the next injected failure.
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_rtmutex_pi_transition_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Returns the priority and deadline steal decision for one waiter pair.
#[cfg(CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_rtmutex_pi_transition_test_steal_action(
    waiter_prio: c_int,
    waiter_deadline: u64,
    top_prio: c_int,
    top_deadline: u64,
    allow_lateral_steal: bool,
) -> bool {
    steal_node(
        waiter_prio,
        waiter_deadline,
        top_prio,
        top_deadline,
        allow_lateral_steal,
    )
}

/// Defines the production RT-mutex acquisition and owner transition.
///
/// # Safety
///
/// `lock` must be a valid RT mutex. The caller must hold `lock->wait_lock`
/// with interrupts disabled. `task` must remain valid for the transition.
/// `waiter` must be NULL for a trylock or queued on `lock` otherwise.
#[export]
unsafe extern "C" fn rust_rtmutex_try_to_take_transition(
    lock: *mut RtMutex,
    task: *mut Task,
    waiter: *mut Waiter,
    allow_lateral_steal: bool,
) -> c_int {
    record(Stage::Entry);
    if inject_failure(Stage::Entry) {
        return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
    }

    // SAFETY: The caller holds lock->wait_lock and interrupts are disabled.
    unsafe { bindings::rust_helper_rtmutex_mark_waiters(lock) };
    record(Stage::MarkWaiters);

    // SAFETY: The owner pointer is stable under the caller's wait lock.
    let owner = unsafe { bindings::rust_helper_rtmutex_owner(lock) };
    record(Stage::Owner);
    if inject_failure(Stage::Owner) {
        return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
    }
    if !owner.is_null() {
        return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
    }

    if !waiter.is_null() {
        record(Stage::Queued);
        // SAFETY: The queued waiter keeps the top waiter lookup valid.
        let top = unsafe { bindings::rust_helper_rtmutex_top_waiter(lock) };
        if top.is_null() {
            return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
        }
        if waiter != top {
            // SAFETY: Both waiters are stable under lock->wait_lock.
            if !unsafe { queued_waiter_can_steal(waiter, top, allow_lateral_steal) } {
                return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
            }
        }

        // SAFETY: The selected waiter is enqueued and the lock is held.
        unsafe { bindings::rust_helper_rtmutex_dequeue_waiter(lock, waiter) };
        record(Stage::Dequeue);
    } else {
        record(Stage::Trylock);
        // SAFETY: The waiter tree is stable under lock->wait_lock.
        if unsafe { bindings::rust_helper_rtmutex_has_waiters(lock) } {
            // SAFETY: A nonempty waiter tree has a stable top waiter.
            let top = unsafe { bindings::rust_helper_rtmutex_top_waiter(lock) };
            if top.is_null() {
                return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
            }
            // SAFETY: The task and top waiter remain valid under the wait lock.
            if !unsafe { trylock_can_steal(task, top, allow_lateral_steal) } {
                return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
            }
        } else {
            // SAFETY: The caller holds the wait lock and task is valid.
            unsafe { bindings::rust_helper_rtmutex_set_owner(lock, task) };
            record(Stage::SetOwner);
            record(Stage::Complete);
            return bindings::RUST_RTMUTEX_TAKE_ACQUIRED as c_int;
        }
    }

    // SAFETY: task remains valid and lock->wait_lock serializes acquisition.
    unsafe { bindings::rust_helper_rtmutex_task_pi_lock(task) };
    record(Stage::TaskLock);
    // SAFETY: task->pi_lock protects pi_blocked_on.
    unsafe { bindings::rust_helper_rtmutex_clear_blocked(task) };
    record(Stage::ClearBlocked);

    // SAFETY: The waiter tree remains stable under lock->wait_lock.
    if unsafe { bindings::rust_helper_rtmutex_has_waiters(lock) } {
        // SAFETY: A nonempty waiter tree has a stable top waiter.
        let top = unsafe { bindings::rust_helper_rtmutex_top_waiter(lock) };
        if top.is_null() {
            // SAFETY: Release the task priority lock before returning.
            unsafe { bindings::rust_helper_rtmutex_task_pi_unlock(task) };
            return bindings::RUST_RTMUTEX_TAKE_FAILED as c_int;
        }
        // SAFETY: task->pi_lock protects its PI waiter tree.
        unsafe { bindings::rust_helper_rtmutex_enqueue_pi(task, top) };
        record(Stage::EnqueuePi);
    }

    // SAFETY: Release the task priority lock acquired above.
    unsafe { bindings::rust_helper_rtmutex_task_pi_unlock(task) };

    // SAFETY: The caller holds lock->wait_lock and task is the new owner.
    unsafe { bindings::rust_helper_rtmutex_set_owner(lock, task) };
    record(Stage::SetOwner);
    record(Stage::Complete);
    bindings::RUST_RTMUTEX_TAKE_ACQUIRED as c_int
}
