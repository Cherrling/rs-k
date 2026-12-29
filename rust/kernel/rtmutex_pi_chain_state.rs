// SPDX-License-Identifier: GPL-2.0-only

//! Native RT-mutex priority-inheritance chain state.
//!
//! Rust directly defines `rt_mutex_adjust_prio_chain()` and owns chain
//! stability checks, reverse-lock acquisition, requeue and deboost decisions,
//! owner PI publication, deadlock detection, task-reference transfer, and all
//! terminal rollback paths. C retains only individual layout, locking,
//! rbtree, task-reference, priority, scheduler-wake, and diagnostic operations.

use crate::{
    bindings,
    ffi::{c_int, c_uint},
};
use macros::export;

type Task = bindings::task_struct;
type Lock = bindings::rt_mutex_base;
type Waiter = bindings::rt_mutex_waiter;

const MAX_RT_PRIO: c_int = bindings::MAX_RT_PRIO as c_int;
const DEFAULT_PRIO: c_int = bindings::DEFAULT_PRIO as c_int;
const CHAIN_FULL: c_uint = bindings::RUST_RTMUTEX_PI_CHAIN_FULL;
const FAILURE_CHAIN_EXIT: u32 = 0;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Entry = 0,
    DepthLimit,
    TaskPiLock,
    WaiterLoad,
    ChainCheck,
    PriorityCheck,
    WaitLockTry,
    DeadlockCheck,
    WaitLockAcquired,
    RequeueDequeue,
    RequeueUpdate,
    RequeueEnqueue,
    TaskRelease,
    Ownerless,
    TopWake,
    OwnerAcquire,
    PiRepublish,
    NextCheck,
    Complete,
}

#[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 19;
#[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
    {
        STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn complete(ret: c_int) -> c_int {
    record(Stage::Complete);
    ret
}

fn take_failure(failure: u32) -> bool {
    #[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(failure, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST))]
    let _ = failure;
    false
}

fn effective_priority(prio: c_int) -> c_int {
    if prio < MAX_RT_PRIO {
        prio
    } else {
        DEFAULT_PRIO
    }
}

/// Reports whether the waiter's lock-tree key still matches the task.
///
/// # Safety
///
/// `waiter` must be queued on a valid lock and `task` must remain live for the
/// duration of the comparison.
unsafe fn waiter_matches_task(waiter: *mut Waiter, task: *mut Task) -> bool {
    // SAFETY: The caller guarantees valid live pointers.
    let waiter_prio = unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_prio(waiter) };
    // SAFETY: The caller guarantees valid live pointers.
    let waiter_deadline = unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_deadline(waiter) };
    // SAFETY: The caller guarantees valid live pointers.
    let task_prio =
        effective_priority(unsafe { bindings::rust_helper_rtmutex_pi_chain_task_prio(task) });
    // SAFETY: The caller guarantees valid live pointers.
    let task_deadline = unsafe { bindings::rust_helper_rtmutex_pi_chain_task_deadline(task) };

    if waiter_prio != task_prio {
        return false;
    }

    waiter_prio >= 0 || waiter_deadline == task_deadline
}

/// Looks up the lock on which a task is blocked.
///
/// # Safety
///
/// `task` must point to a live task structure and `task->pi_lock` must be held.
unsafe fn blocked_lock(task: *mut Task) -> *mut Lock {
    // SAFETY: The caller holds the task's pi_lock and supplies a live task.
    let waiter = unsafe { bindings::rust_helper_rtmutex_pi_chain_task_blocked_waiter(task) };
    if waiter.is_null() {
        return core::ptr::null_mut();
    }

    // SAFETY: A task's blocked waiter remains valid while pi_lock is held.
    unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_lock(waiter) }
}

/// Walks and requeues a live RT-mutex priority-inheritance chain.
///
/// # Safety
///
/// `task` must own one task reference that this function consumes. `orig_lock`,
/// `orig_waiter`, and `top_task` must follow the calling RT-mutex contract and
/// remain valid while protected by their documented locks. The caller must not
/// hold either `pi_lock` or a waiter's `wait_lock`.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn rt_mutex_adjust_prio_chain(
    task: *mut Task,
    chwalk: c_uint,
    orig_lock: *mut Lock,
    next_lock: *mut Lock,
    orig_waiter: *mut Waiter,
    top_task: *mut Task,
    use_ww: bool,
) -> c_int {
    record(Stage::Entry);

    let mut task = task;
    let mut top_waiter = orig_waiter;
    let mut ret = 0;
    let mut depth = 0;
    let mut detect_deadlock = if cfg!(CONFIG_DEBUG_RT_MUTEXES) {
        !orig_waiter.is_null()
    } else {
        chwalk == CHAIN_FULL
    };
    let mut requeue = true;

    'again: loop {
        depth += 1;
        // SAFETY: The helper only reads the shared sysctl value.
        let max_depth = unsafe { bindings::rust_helper_rtmutex_pi_chain_max_depth() };
        if depth > max_depth {
            record(Stage::DepthLimit);
            // SAFETY: `top_task` remains live under the caller's contract.
            unsafe {
                bindings::rust_helper_rtmutex_pi_chain_report_depth_limit(top_task);
            }
            // SAFETY: This path consumes the caller's task reference.
            unsafe { bindings::rust_helper_rtmutex_pi_chain_put_task(task) };
            return complete(-(bindings::EDEADLK as c_int));
        }

        loop {
            record(Stage::TaskPiLock);
            // SAFETY: No RT-mutex wait lock is held at the top of a chain step.
            unsafe { bindings::rust_helper_rtmutex_pi_chain_task_pi_lock(task) };
            record(Stage::WaiterLoad);
            // SAFETY: `task` is live and its pi_lock is held.
            let mut waiter =
                unsafe { bindings::rust_helper_rtmutex_pi_chain_task_blocked_waiter(task) };

            record(Stage::ChainCheck);
            let injected = take_failure(FAILURE_CHAIN_EXIT);
            if injected || waiter.is_null() {
                ret = 0;
                break;
            }

            if !orig_waiter.is_null() {
                // SAFETY: A non-NULL original waiter requires the original
                // lock and its wait_lock protection from the caller.
                let orig_owner = unsafe { bindings::rust_helper_rtmutex_pi_chain_owner(orig_lock) };
                if orig_owner.is_null() {
                    break;
                }
            }

            // SAFETY: The live waiter snapshot was read under pi_lock.
            let waiter_lock = unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_lock(waiter) };
            if next_lock != waiter_lock {
                break;
            }

            // SAFETY: The waiter is a live kernel object.
            let waiter_ww = unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_ww_ctx(waiter) };
            if cfg!(CONFIG_PREEMPT_RT) && waiter_ww && detect_deadlock {
                detect_deadlock = false;
            }

            if !top_waiter.is_null() {
                // SAFETY: The task and its pi_lock are held; the task's PI
                // waiters rbtree is valid C-managed layout.
                let top_pi_waiter =
                    unsafe { bindings::rust_helper_rtmutex_pi_chain_top_pi_waiter(task) };
                if top_pi_waiter.is_null() {
                    break;
                }
                if top_waiter != top_pi_waiter {
                    if !detect_deadlock {
                        break;
                    }
                    requeue = false;
                }
            }

            record(Stage::PriorityCheck);
            // SAFETY: Both pointers are valid and pi_lock serializes the
            // current waiter key.
            if unsafe { waiter_matches_task(waiter, task) } {
                if !detect_deadlock {
                    break;
                }
                requeue = false;
            }

            // SAFETY: The waiter remains protected by task->pi_lock.
            let lock = unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_lock(waiter) };
            record(Stage::WaitLockTry);
            // SAFETY: Reversing the documented lock order requires a
            // nonblocking acquisition while task->pi_lock is held.
            let acquired =
                unsafe { bindings::rust_helper_rtmutex_pi_chain_wait_lock_trylock(lock) };
            if !acquired {
                // SAFETY: This path acquired pi_lock with interrupts disabled
                // and did not acquire the RT-mutex wait lock.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_task_pi_unlock_irq(task);
                }
                // SAFETY: The helper only emits the architecture relaxation.
                unsafe { bindings::rust_helper_rtmutex_pi_chain_relax() };
                continue;
            }
            record(Stage::WaitLockAcquired);

            // SAFETY: The wait_lock is held and protects the complete waiter
            // tree from which this pre-requeue top is selected.
            let prerequeue_top_waiter =
                unsafe { bindings::rust_helper_rtmutex_pi_chain_top_waiter(lock) };
            // SAFETY: The lock's wait_lock is held and encodes its owner.
            let owner = unsafe { bindings::rust_helper_rtmutex_pi_chain_owner(lock) };
            record(Stage::DeadlockCheck);
            if lock == orig_lock || owner == top_task {
                let ww_deadlock = if cfg!(CONFIG_PREEMPT_RT) && !orig_waiter.is_null() {
                    // SAFETY: A non-NULL original waiter is live and protected
                    // by the caller's original RT-mutex state.
                    unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_ww_ctx(orig_waiter) }
                } else {
                    false
                };
                ret = if ww_deadlock {
                    0
                } else {
                    -(bindings::EDEADLK as c_int)
                };
                // SAFETY: Keep interrupts disabled until pi_lock is released
                // by the common early-exit path below.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_wait_lock_unlock(lock);
                }
                break;
            }

            if !requeue {
                // SAFETY: The wait lock remains held, so task cannot unblock;
                // dropping pi_lock and the task reference is safe in this
                // detection-only step.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_task_pi_unlock(task);
                    bindings::rust_helper_rtmutex_pi_chain_put_task(task);
                }
                record(Stage::TaskRelease);

                // SAFETY: The wait_lock is held and protects the owner field.
                let next_owner = unsafe { bindings::rust_helper_rtmutex_pi_chain_owner(lock) };
                if next_owner.is_null() {
                    // SAFETY: Re-enable interrupts and release wait_lock.
                    unsafe {
                        bindings::rust_helper_rtmutex_pi_chain_wait_unlock_irq(lock);
                    }
                    return complete(0);
                }

                // SAFETY: The owner cannot disappear while wait_lock is held.
                task = unsafe { bindings::rust_helper_rtmutex_pi_chain_get_task(next_owner) };
                record(Stage::OwnerAcquire);
                // SAFETY: The task reference is now owned by this walk.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_task_pi_lock(task);
                }
                // SAFETY: The owner task is live and its pi_lock is held.
                let next = unsafe { blocked_lock(task) };
                // SAFETY: The wait_lock protects the waiter tree and this
                // owner's priority tree is protected by pi_lock.
                top_waiter = unsafe { bindings::rust_helper_rtmutex_pi_chain_top_waiter(lock) };
                // SAFETY: Both locks are still held and both tasks remain
                // referenced at this point.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_task_pi_unlock(task);
                    bindings::rust_helper_rtmutex_pi_chain_wait_unlock_irq(lock);
                }
                record(Stage::NextCheck);
                if next.is_null() {
                    // SAFETY: This path consumes the new owner task reference.
                    unsafe {
                        bindings::rust_helper_rtmutex_pi_chain_put_task(task);
                    }
                    return complete(ret);
                }
                continue 'again;
            }

            record(Stage::RequeueDequeue);
            // SAFETY: The lock and waiter are protected by wait_lock.
            unsafe {
                bindings::rust_helper_rtmutex_pi_chain_waiter_deq(lock, waiter);
            }
            record(Stage::RequeueUpdate);
            // SAFETY: task->pi_lock is held and the waiter is now unqueued.
            unsafe {
                bindings::rust_helper_rtmutex_pi_chain_waiter_update(waiter, task);
            }
            record(Stage::RequeueEnqueue);
            // SAFETY: The refreshed waiter key is inserted while wait_lock is
            // held; the helper preserves RT ww-context tie ordering.
            unsafe {
                bindings::rust_helper_rtmutex_pi_chain_waiter_enqueue(lock, waiter, use_ww);
            }
            // SAFETY: Wait_lock holds the waiter on the lock, and wait_lock is
            // released only after the current task reference is transferred.
            unsafe {
                bindings::rust_helper_rtmutex_pi_chain_task_pi_unlock(task);
                bindings::rust_helper_rtmutex_pi_chain_put_task(task);
            }
            record(Stage::TaskRelease);

            record(Stage::Ownerless);
            // SAFETY: The wait_lock is held and protects the owner field.
            let owner = unsafe { bindings::rust_helper_rtmutex_pi_chain_owner(lock) };
            if owner.is_null() {
                // SAFETY: The wait_lock protects the requeued waiter tree.
                top_waiter = unsafe { bindings::rust_helper_rtmutex_pi_chain_top_waiter(lock) };
                if top_waiter != prerequeue_top_waiter && !top_waiter.is_null() {
                    record(Stage::TopWake);
                    // SAFETY: The selected top waiter is live and protected by
                    // the held wait_lock; its task reference remains owned by
                    // the lock until the waiter leaves.
                    let wake_task =
                        unsafe { bindings::rust_helper_rtmutex_pi_chain_waiter_task(top_waiter) };
                    // SAFETY: The selected live waiter carries its wake state.
                    let wake_state = unsafe {
                        bindings::rust_helper_rtmutex_pi_chain_waiter_wake_state(top_waiter)
                    };
                    // SAFETY: The caller selected the live top waiter and its
                    // recorded state for this scheduler publication.
                    unsafe {
                        bindings::rust_helper_rtmutex_pi_chain_wake_up_state(wake_task, wake_state);
                    }
                }
                // SAFETY: The waiter remains queued; release wait_lock and
                // re-enable interrupts secured by the original pi_lock.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_wait_unlock_irq(lock);
                }
                return complete(0);
            }

            // SAFETY: The owner cannot disappear while wait_lock is held.
            task = unsafe { bindings::rust_helper_rtmutex_pi_chain_get_task(owner) };
            record(Stage::OwnerAcquire);
            // SAFETY: The task reference is now owned by this walk.
            unsafe {
                bindings::rust_helper_rtmutex_pi_chain_task_pi_lock(task);
            }

            record(Stage::PiRepublish);
            // SAFETY: Both wait_lock and the owner's pi_lock are held.
            let current_top = unsafe { bindings::rust_helper_rtmutex_pi_chain_top_waiter(lock) };
            if waiter == current_top {
                // SAFETY: `prerequeue_top_waiter` was the prior top waiter
                // and remains a live object referenced by the lock.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_pi_deq(task, prerequeue_top_waiter);
                    bindings::rust_helper_rtmutex_pi_chain_waiter_clone(waiter, task);
                    bindings::rust_helper_rtmutex_pi_chain_pi_enq(task, waiter);
                    bindings::rust_helper_rtmutex_pi_chain_adjust_owner_prio(lock, task);
                }
            } else if prerequeue_top_waiter == waiter {
                // SAFETY: The old top waiter remains live and is still the
                // object in the owner's PI tree.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_pi_deq(task, prerequeue_top_waiter);
                }
                // SAFETY: The requeued waiter remains on the lock, so
                // selecting the new top returns a live non-NULL waiter.
                waiter = unsafe { bindings::rust_helper_rtmutex_pi_chain_top_waiter(lock) };
                // SAFETY: Both locks remain held and the new top waiter is
                // live throughout these owner-tree publication operations.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_waiter_clone(waiter, task);
                    bindings::rust_helper_rtmutex_pi_chain_pi_enq(task, waiter);
                    bindings::rust_helper_rtmutex_pi_chain_adjust_owner_prio(lock, task);
                }
            }

            // SAFETY: The owner's pi_lock is held while the blocked waiter is
            // snapshotted.
            let next = unsafe { blocked_lock(task) };
            // SAFETY: The wait_lock protects the lock's waiter tree.
            top_waiter = unsafe { bindings::rust_helper_rtmutex_pi_chain_top_waiter(lock) };
            // SAFETY: All chain snapshots are complete; drop pi_lock before
            // wait_lock, then re-enable interrupts through the wait_lock unlock.
            unsafe {
                bindings::rust_helper_rtmutex_pi_chain_task_pi_unlock(task);
                bindings::rust_helper_rtmutex_pi_chain_wait_unlock_irq(lock);
            }
            record(Stage::NextCheck);

            if next.is_null() || (!detect_deadlock && waiter != top_waiter) {
                // SAFETY: This path owns and consumes the new task reference.
                unsafe {
                    bindings::rust_helper_rtmutex_pi_chain_put_task(task);
                }
                return complete(ret);
            }

            continue 'again;
        }

        // Every `break` from the retry loop reaches here with no RT-mutex
        // wait_lock held and with task->pi_lock plus the current task reference
        // still owned by the walk.
        // SAFETY: This common rollback releases both the lock and reference.
        unsafe {
            bindings::rust_helper_rtmutex_pi_chain_task_pi_unlock_irq(task);
            bindings::rust_helper_rtmutex_pi_chain_put_task(task);
        }
        return complete(ret);
    }
}

#[cfg(CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native PI-chain test observations.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_rtmutex_pi_chain_state_test_reset() {
        for counter in &STAGE_COUNTS {
            counter.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    }

    /// Reads one native PI-chain transition stage count.
    ///
    /// # Safety
    ///
    /// `stage` is bounds-checked before use.
    #[export]
    pub(crate) unsafe extern "C" fn rust_rtmutex_pi_chain_state_test_count(stage: u32) -> u32 {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed native PI-chain failures.
    ///
    /// # Safety
    ///
    /// This function has no pointer arguments.
    #[export]
    pub(crate) unsafe extern "C" fn rust_rtmutex_pi_chain_state_test_failure_count() -> u32 {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native PI-chain failure point.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_rtmutex_pi_chain_state_test_fail_next(failure: u32) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
