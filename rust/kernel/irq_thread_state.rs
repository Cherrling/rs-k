// SPDX-License-Identifier: GPL-2.0-only

//! Native threaded IRQ lifecycle state.
//!
//! Rust directly defines threaded-IRQ creation, readiness, waiting, wake
//! policy, normal and forced execution, secondary-action dispatch, oneshot
//! completion, abnormal exit cleanup, and final stop. Rust owns every state
//! transition and ordering decision. C retains descriptor, action, task,
//! waitqueue, lock, allocator, scheduler, task-work, and callback primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use macros::export;

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Action = bindings::irqaction;
type Desc = bindings::irq_desc;
type Work = bindings::callback_head;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    WakePublic = 1,
    Thread = 2,
    Wait = 3,
    CheckAffinity = 4,
    ThreadFn = 5,
    ForcedFn = 6,
    FinalizeOneshot = 7,
    WakeSecondary = 8,
    Ready = 9,
    WakeWaitq = 10,
    WaitReady = 11,
    SetupForced = 12,
    SetupThread = 13,
    Dtor = 14,
    Stop = 15,
}

#[cfg_attr(not(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST), allow(dead_code))]
#[derive(Clone, Copy)]
enum Target {
    Action(*mut Action),
    Desc(*mut Desc),
}

const STAGE_ENTRY: u32 = bindings::RUST_IRQ_THREAD_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_IRQ_THREAD_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_IRQ_THREAD_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_IRQ_THREAD_STAGE_COMPLETE;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const IRQ_NONE: bindings::irqreturn = bindings::irqreturn::IRQ_NONE;
const IRQ_HANDLED: bindings::irqreturn = bindings::irqreturn::IRQ_HANDLED;
const IRQ_WAKE_THREAD: bindings::irqreturn = bindings::irqreturn::IRQ_WAKE_THREAD;

const IRQF_NO_FORCE: u32 =
    bindings::IRQF_NO_THREAD | bindings::IRQF_PERCPU | bindings::IRQF_ONESHOT;

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 15;
#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(not(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST), allow(dead_code))]
#[inline]
fn test_active(target: Target) -> bool {
    #[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
    {
        match target {
            Target::Action(action) => {
                // SAFETY: The control accepts a nullable, live action pointer.
                unsafe { bindings::irq_thread_state_test_active_action(action) }
            }
            Target::Desc(desc) => {
                // SAFETY: The control accepts a nullable, live descriptor pointer.
                unsafe { bindings::irq_thread_state_test_active_desc(desc) }
            }
        }
    }

    #[cfg(not(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST))]
    {
        let _ = target;
        false
    }
}

#[inline]
fn record(entry: Entry, stage: u32, target: Target) {
    #[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
    if test_active(target) {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST))]
    let _ = (entry, stage, target);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, target: Target) -> bool {
    #[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
    {
        if test_active(target)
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

    #[cfg(not(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage, target);
        false
    }
}

#[inline]
fn check_entry(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_ENTRY, target);
    fail_point(entry, STAGE_ENTRY, target)
}

#[inline]
fn check_progress(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_PROGRESS, target);
    fail_point(entry, STAGE_PROGRESS, target)
}

#[inline]
fn rollback(entry: Entry, target: Target) {
    record(entry, STAGE_ROLLBACK, target);
}

#[inline]
fn complete(entry: Entry, target: Target) {
    record(entry, STAGE_COMPLETE, target);
}

/// Wakes the primary action selected by a device identifier.
///
/// # Safety
///
/// `irq` must be a valid IRQ number or one with no descriptor. `dev_id` may
/// be any opaque pointer value.
#[export]
unsafe extern "C" fn irq_wake_thread(irq: c_uint, dev_id: *mut c_void) {
    // SAFETY: The retained lookup accepts every IRQ number.
    let desc = unsafe { bindings::rust_helper_irq_thread_state_desc(irq) };
    let target = Target::Desc(desc);
    if check_entry(Entry::WakePublic, target) {
        rollback(Entry::WakePublic, target);
        return;
    }
    if desc.is_null() {
        complete(Entry::WakePublic, target);
        return;
    }
    if
    // SAFETY: The descriptor is live.
    unsafe { bindings::rust_helper_irq_thread_state_desc_per_cpu_devid(desc) } {
        // SAFETY: This matches the retained per-CPU rejection diagnostic.
        unsafe {
            bindings::rust_helper_irq_thread_state_warn_per_cpu_devid();
        }
        complete(Entry::WakePublic, target);
        return;
    }

    let mut flags: c_ulong = 0;
    // SAFETY: The live descriptor lock is acquired and flags records IRQ state.
    unsafe {
        bindings::rust_helper_irq_thread_state_lock_desc_irqsave(desc, &mut flags);
    }
    if check_progress(Entry::WakePublic, target) {
        // SAFETY: Release the lock acquired above.
        unsafe {
            bindings::rust_helper_irq_thread_state_unlock_desc_irqrestore(desc, flags);
        }
        rollback(Entry::WakePublic, target);
        return;
    }

    // SAFETY: The locked descriptor owns the live action list.
    let mut action = unsafe { bindings::rust_helper_irq_thread_state_desc_first_action(desc) };
    while !action.is_null() {
        // SAFETY: The locked list node is live.
        let action_dev_id = unsafe { bindings::rust_helper_irq_thread_state_action_dev_id(action) };
        if action_dev_id == dev_id {
            // SAFETY: The locked action node may own a live thread pointer.
            let thread = unsafe { bindings::rust_helper_irq_thread_state_action_thread(action) };
            if !thread.is_null() {
                // SAFETY: The live action owns a thread and the descriptor is locked.
                unsafe {
                    bindings::__irq_wake_thread(desc, action);
                }
            }
            break;
        }
        // SAFETY: The next node is part of the locked action list.
        action = unsafe { bindings::rust_helper_irq_thread_state_action_next(action) };
    }
    // SAFETY: Release the descriptor lock acquired above.
    unsafe {
        bindings::rust_helper_irq_thread_state_unlock_desc_irqrestore(desc, flags);
    }
    complete(Entry::WakePublic, target);
}

/// Runs the threaded-IRQ kthread lifecycle for one action.
///
/// # Safety
///
/// `data` must point to a live `irqaction` whose IRQ has a live descriptor.
/// The callback is invoked as a kthread function and must return before the
/// action is released.
#[export]
unsafe extern "C" fn irq_thread(data: *mut c_void) -> c_int {
    let action = data.cast::<Action>();
    let target = Target::Action(action);
    if check_entry(Entry::Thread, target) {
        rollback(Entry::Thread, target);
        return 0;
    }
    if check_progress(Entry::Thread, target) {
        rollback(Entry::Thread, target);
        return 0;
    }

    // SAFETY: The kthread receives an action bound to a live descriptor.
    let desc = unsafe { bindings::rust_helper_irq_thread_state_action_desc(action) };
    // SAFETY: The descriptor and action remain live for the thread lifetime.
    unsafe { irq_thread_set_ready(desc, action) };

    // SAFETY: The live action handler identifies the callback role.
    let secondary =
        unsafe { bindings::rust_helper_irq_thread_state_action_is_forced_secondary(action) };
    if secondary {
        // SAFETY: The scheduler primitive changes only the current kthread
        // policy.
        unsafe {
            bindings::rust_helper_irq_thread_state_sched_fifo_secondary();
        }
    } else {
        // SAFETY: The scheduler primitive changes only the current kthread
        // policy.
        unsafe {
            bindings::rust_helper_irq_thread_state_sched_fifo();
        }
    }

    // SAFETY: The static key and live thread flags are readable here.
    let force = unsafe {
        bindings::rust_helper_irq_thread_state_force_irqthreads()
            && bindings::rust_helper_irq_thread_state_action_test_forced_thread(action)
    };

    // SAFETY: The action is live and owns its task-work storage.
    unsafe {
        bindings::rust_helper_irq_thread_state_action_set_exit_work(action);
        bindings::rust_helper_irq_thread_state_init_dtor_work(action);
        bindings::rust_helper_irq_thread_state_task_work_add(action);
    }

    loop {
        // SAFETY: The action and descriptor live while this kthread runs.
        let stop = unsafe { irq_wait_for_interrupt(desc, action) };
        if stop != 0 {
            break;
        }

        // SAFETY: The action owns either a normal or forced thread handler.
        let ret = unsafe {
            if force {
                irq_forced_thread_fn(desc, action)
            } else {
                irq_thread_fn(desc, action)
            }
        };
        if ret == IRQ_WAKE_THREAD {
            // SAFETY: The action may own a secondary action; the helper checks it.
            unsafe { irq_wake_secondary(desc, action) };
        }
        // SAFETY: A RUNTHREAD wake incremented the descriptor active count.
        unsafe { wake_threads_waitq(desc) };
    }

    // SAFETY: The regular exit path cancels only this thread's task work.
    unsafe {
        bindings::rust_helper_irq_thread_state_task_work_cancel_dtor_current();
        bindings::rust_helper_irq_thread_state_action_clear_wake_exit_work(action);
    }
    complete(Entry::Thread, target);
    0
}

/// Applies a deferred interrupt-thread affinity request.
///
/// # Safety
///
/// `desc` and `action` must remain live for the call. The caller runs in the
/// interrupt thread process context.
#[export]
unsafe extern "C" fn irq_thread_check_affinity(desc: *mut Desc, action: *mut Action) {
    let target = Target::Action(action);
    if check_entry(Entry::CheckAffinity, target) {
        rollback(Entry::CheckAffinity, target);
        return;
    }
    // SAFETY: The action is live and owns its thread flags.
    if !unsafe { bindings::rust_helper_irq_thread_state_action_test_and_clear_affinity(action) } {
        complete(Entry::CheckAffinity, target);
        return;
    }

    // SAFETY: The current task may update its state in process context.
    unsafe {
        bindings::rust_helper_irq_thread_state_set_current_running();
    }
    if check_progress(Entry::CheckAffinity, target) {
        // SAFETY: Restore the waiting state and retry bit after failed progress.
        unsafe {
            bindings::rust_helper_irq_thread_state_set_current_interruptible();
            bindings::rust_helper_irq_thread_state_action_set_affinity(action);
        }
        rollback(Entry::CheckAffinity, target);
        return;
    }

    // SAFETY: The live descriptor owns effective affinity and mask storage.
    if !unsafe { bindings::rust_helper_irq_thread_state_refresh_thread_affinity(desc) } {
        // SAFETY: Allocation failure leaves the retry bit set for the next wake.
        unsafe {
            bindings::rust_helper_irq_thread_state_action_set_affinity(action);
        }
    }
    complete(Entry::CheckAffinity, target);
}

/// Waits for a thread wake request or a stop request.
///
/// # Safety
///
/// `desc` and `action` must remain live while the caller is waiting. The
/// caller must be the interrupt-thread kthread task.
#[export]
unsafe extern "C" fn irq_wait_for_interrupt(desc: *mut Desc, action: *mut Action) -> c_int {
    let target = Target::Action(action);
    if check_entry(Entry::Wait, target) {
        rollback(Entry::Wait, target);
        return -1;
    }
    if check_progress(Entry::Wait, target) {
        rollback(Entry::Wait, target);
        return -1;
    }

    loop {
        // SAFETY: The kthread runs in process context and owns its state.
        unsafe {
            bindings::rust_helper_irq_thread_state_set_current_interruptible();
            irq_thread_check_affinity(desc, action);
        }

        // SAFETY: The kthread stop state and action wake bit are live.
        if unsafe { bindings::rust_helper_irq_thread_state_kthread_should_stop() } {
            // SAFETY: The action is live and may hold one final wake request.
            if unsafe {
                bindings::rust_helper_irq_thread_state_action_test_and_clear_runthread(action)
            } {
                // SAFETY: Restore the runnable state before invoking the handler.
                unsafe {
                    bindings::rust_helper_irq_thread_state_set_current_running();
                }
                complete(Entry::Wait, target);
                return 0;
            }
            // SAFETY: Restore the runnable state before thread exit.
            unsafe {
                bindings::rust_helper_irq_thread_state_set_current_running();
            }
            complete(Entry::Wait, target);
            return -1;
        }

        // SAFETY: The action is live and may hold a pending wake request.
        if unsafe { bindings::rust_helper_irq_thread_state_action_test_and_clear_runthread(action) }
        {
            // SAFETY: Restore the runnable state before invoking the handler.
            unsafe {
                bindings::rust_helper_irq_thread_state_set_current_running();
            }
            complete(Entry::Wait, target);
            return 0;
        }

        // SAFETY: The current kthread is in TASK_INTERRUPTIBLE state.
        unsafe {
            bindings::rust_helper_irq_thread_state_schedule();
        }
    }
}

/// Finalizes the oneshot mask after a threaded handler returns.
///
/// # Safety
///
/// `desc` and `action` must remain live for the call. The caller must not hold
/// the descriptor lock or chip bus lock.
#[export]
unsafe extern "C" fn irq_finalize_oneshot(desc: *mut Desc, action: *mut Action) {
    let target = Target::Action(action);
    if check_entry(Entry::FinalizeOneshot, target) {
        rollback(Entry::FinalizeOneshot, target);
        return;
    }
    if check_progress(Entry::FinalizeOneshot, target) {
        rollback(Entry::FinalizeOneshot, target);
        return;
    }

    // SAFETY: The descriptor and action expose live oneshot and role state.
    let oneshot = unsafe { bindings::rust_helper_irq_thread_state_desc_has_oneshot(desc) };
    // SAFETY: The action handler is stable while the thread runs.
    let secondary =
        unsafe { bindings::rust_helper_irq_thread_state_action_is_forced_secondary(action) };
    if !oneshot || secondary {
        complete(Entry::FinalizeOneshot, target);
        return;
    }

    loop {
        // SAFETY: The retained primitives acquire the chip bus and then the
        // descriptor lock in the required order.
        unsafe {
            bindings::rust_helper_irq_thread_state_chip_bus_lock(desc);
            bindings::rust_helper_irq_thread_state_lock_desc_irq(desc);
        }
        // SAFETY: The locked descriptor owns the in-progress bit.
        if unsafe { bindings::rust_helper_irq_thread_state_desc_inprogress(desc) } {
            // SAFETY: Release the acquired locks before waiting for progress.
            unsafe {
                bindings::rust_helper_irq_thread_state_unlock_desc_irq(desc);
                bindings::rust_helper_irq_thread_state_chip_bus_sync_unlock(desc);
                bindings::rust_helper_irq_thread_state_cpu_relax();
            }
            continue;
        }

        // SAFETY: The locked action records whether another run is pending.
        if unsafe { bindings::rust_helper_irq_thread_state_action_test_runthread(action) } {
            // SAFETY: Preserve the pending bit and release both locks.
            unsafe {
                bindings::rust_helper_irq_thread_state_unlock_desc_irq(desc);
                bindings::rust_helper_irq_thread_state_chip_bus_sync_unlock(desc);
            }
            complete(Entry::FinalizeOneshot, target);
            return;
        }

        // SAFETY: The descriptor and action are locked and own their masks.
        let mask = unsafe { bindings::rust_helper_irq_thread_state_action_thread_mask(action) };
        // SAFETY: The mask belongs only to this action.
        unsafe {
            bindings::rust_helper_irq_thread_state_desc_clear_oneshot(desc, mask);
        }
        // SAFETY: The locked descriptor exposes finalized mask and IRQ state.
        let empty = unsafe { bindings::rust_helper_irq_thread_state_desc_oneshot_empty(desc) };
        // SAFETY: The locked descriptor exposes the disabled state.
        let disabled = unsafe { bindings::rust_helper_irq_thread_state_desc_irq_disabled(desc) };
        // SAFETY: The locked descriptor exposes the masked state.
        let masked = unsafe { bindings::rust_helper_irq_thread_state_desc_irq_masked(desc) };
        if empty && !disabled && masked {
            // SAFETY: The callback executes under the retained descriptor locks.
            unsafe {
                bindings::rust_helper_irq_thread_state_desc_unmask_threaded(desc);
            }
        }
        // SAFETY: Release the acquired locks after the final state change.
        unsafe {
            bindings::rust_helper_irq_thread_state_unlock_desc_irq(desc);
            bindings::rust_helper_irq_thread_state_chip_bus_sync_unlock(desc);
        }
        complete(Entry::FinalizeOneshot, target);
        return;
    }
}

/// Runs one explicitly threaded action callback.
///
/// # Safety
///
/// `desc` and `action` must remain live and the action must own a thread
/// function. The caller runs in the interrupt-thread process context.
#[export]
unsafe extern "C" fn irq_thread_fn(desc: *mut Desc, action: *mut Action) -> bindings::irqreturn {
    let target = Target::Action(action);
    if check_entry(Entry::ThreadFn, target) {
        rollback(Entry::ThreadFn, target);
        return IRQ_NONE;
    }
    if check_progress(Entry::ThreadFn, target) {
        rollback(Entry::ThreadFn, target);
        return IRQ_NONE;
    }

    // SAFETY: The action owns a stable, valid thread callback.
    let ret = unsafe { bindings::rust_helper_irq_thread_state_call_thread_fn(action) };
    if ret == IRQ_HANDLED {
        // SAFETY: The live descriptor owns its handled counter.
        unsafe {
            bindings::rust_helper_irq_thread_state_desc_inc_threads_handled(desc);
        }
    }
    // SAFETY: Finalize the same live action after its callback returned.
    unsafe { irq_finalize_oneshot(desc, action) };
    complete(Entry::ThreadFn, target);
    ret
}

/// Runs a forced-threaded action with the retained hardirq-equivalent context.
///
/// # Safety
///
/// `desc` and `action` must remain live and the action must own a thread
/// function. The caller runs in the interrupt-thread process context.
#[export]
unsafe extern "C" fn irq_forced_thread_fn(
    desc: *mut Desc,
    action: *mut Action,
) -> bindings::irqreturn {
    let target = Target::Action(action);
    if check_entry(Entry::ForcedFn, target) {
        rollback(Entry::ForcedFn, target);
        return IRQ_NONE;
    }

    // SAFETY: The retained context primitive disables bottom halves on the
    // current task.
    unsafe {
        bindings::rust_helper_irq_thread_state_local_bh_disable();
    }
    if !cfg!(CONFIG_PREEMPT_RT) {
        // SAFETY: Non-RT forced handlers also disable local interrupts.
        unsafe {
            bindings::rust_helper_irq_thread_state_local_irq_disable();
        }
    }

    if check_progress(Entry::ForcedFn, target) {
        if !cfg!(CONFIG_PREEMPT_RT) {
            // SAFETY: Restore local interrupts before returning.
            unsafe {
                bindings::rust_helper_irq_thread_state_local_irq_enable();
            }
        }
        // SAFETY: Restore bottom halves before returning.
        unsafe {
            bindings::rust_helper_irq_thread_state_local_bh_enable();
        }
        rollback(Entry::ForcedFn, target);
        return IRQ_NONE;
    }

    // SAFETY: The same live thread action executes under the forced context.
    let ret = unsafe { irq_thread_fn(desc, action) };
    if !cfg!(CONFIG_PREEMPT_RT) {
        // SAFETY: Restore local interrupts after the callback returns.
        unsafe {
            bindings::rust_helper_irq_thread_state_local_irq_enable();
        }
    }
    // SAFETY: Restore bottom halves after the callback returns.
    unsafe {
        bindings::rust_helper_irq_thread_state_local_bh_enable();
    }
    complete(Entry::ForcedFn, target);
    ret
}

/// Completes one active threaded-IRQ run and wakes waiters when it is last.
///
/// # Safety
///
/// `desc` must point to a live descriptor whose active count represents an
/// outstanding thread wake.
#[export]
unsafe extern "C" fn wake_threads_waitq(desc: *mut Desc) {
    let target = Target::Desc(desc);
    if check_entry(Entry::WakeWaitq, target) {
        rollback(Entry::WakeWaitq, target);
        return;
    }
    if check_progress(Entry::WakeWaitq, target) {
        rollback(Entry::WakeWaitq, target);
        return;
    }

    // SAFETY: The caller owns one decrement for an active thread.
    if unsafe { bindings::rust_helper_irq_thread_state_desc_dec_threads_active(desc) } {
        // SAFETY: The waitqueue is live after the final active decrement.
        unsafe {
            bindings::rust_helper_irq_thread_state_desc_wake_thread_waiters(desc);
        }
    }
    complete(Entry::WakeWaitq, target);
}

/// Wakes the secondary action carried by a forced primary action.
///
/// # Safety
///
/// `desc` and `action` must remain live. `desc->lock` must not be held by the
/// caller.
#[export]
unsafe extern "C" fn irq_wake_secondary(desc: *mut Desc, action: *mut Action) {
    let target = Target::Action(action);
    if check_entry(Entry::WakeSecondary, target) {
        rollback(Entry::WakeSecondary, target);
        return;
    }

    // SAFETY: The primary action may carry a secondary action pointer.
    let secondary = unsafe { bindings::rust_helper_irq_thread_state_action_secondary(action) };
    if secondary.is_null() {
        // SAFETY: This records the existing unexpected-secondary warning.
        unsafe {
            bindings::rust_helper_irq_thread_state_warn_no_secondary();
        }
        complete(Entry::WakeSecondary, target);
        return;
    }
    if check_progress(Entry::WakeSecondary, target) {
        rollback(Entry::WakeSecondary, target);
        return;
    }

    // SAFETY: Acquire the descriptor lock expected by the wake callback.
    unsafe {
        bindings::rust_helper_irq_thread_state_lock_desc_irq(desc);
    }
    // SAFETY: The secondary action is live under the descriptor lock.
    unsafe {
        bindings::__irq_wake_thread(desc, secondary);
    }
    // SAFETY: Release the descriptor lock acquired above.
    unsafe {
        bindings::rust_helper_irq_thread_state_unlock_desc_irq(desc);
    }
    complete(Entry::WakeSecondary, target);
}

/// Publishes that an interrupt thread has entered its run loop.
///
/// # Safety
///
/// `desc` and `action` must remain live for the call.
#[export]
unsafe extern "C" fn irq_thread_set_ready(desc: *mut Desc, action: *mut Action) {
    let target = Target::Action(action);
    if check_entry(Entry::Ready, target) {
        rollback(Entry::Ready, target);
        return;
    }
    if check_progress(Entry::Ready, target) {
        rollback(Entry::Ready, target);
        return;
    }

    // SAFETY: The action and descriptor are live.
    unsafe {
        bindings::rust_helper_irq_thread_state_action_set_ready(action);
        bindings::rust_helper_irq_thread_state_desc_wake_thread_waiters(desc);
    }
    complete(Entry::Ready, target);
}

/// Wakes a live interrupt thread and waits for its readiness bit.
///
/// # Safety
///
/// `action` may be NULL or point to a live IRQ action. `desc` identifies the
/// waitqueue used by that action. The caller must be in process context.
#[export]
unsafe extern "C" fn wake_up_and_wait_for_irq_thread_ready(desc: *mut Desc, action: *mut Action) {
    let target = Target::Action(action);
    if check_entry(Entry::WaitReady, target) {
        rollback(Entry::WaitReady, target);
        return;
    }
    if action.is_null() {
        complete(Entry::WaitReady, target);
        return;
    }
    // SAFETY: A checked action may have no thread.
    let thread = unsafe { bindings::rust_helper_irq_thread_state_action_thread(action) };
    if thread.is_null() {
        complete(Entry::WaitReady, target);
        return;
    }
    if check_progress(Entry::WaitReady, target) {
        rollback(Entry::WaitReady, target);
        return;
    }

    // SAFETY: The action owns a live thread and the descriptor owns its waitqueue.
    unsafe {
        bindings::rust_helper_irq_thread_state_wake_task(thread);
        bindings::rust_helper_irq_thread_state_desc_wait_thread_ready(desc, action);
    }
    complete(Entry::WaitReady, target);
}

/// Applies forced threading to a newly requested action.
///
/// # Safety
///
/// `action` must point to a live, not-yet-published IRQ action. The caller
/// must serialize setup for the target IRQ.
#[export]
unsafe extern "C" fn irq_setup_forced_threading(action: *mut Action) -> c_int {
    let target = Target::Action(action);
    if check_entry(Entry::SetupForced, target) {
        rollback(Entry::SetupForced, target);
        return EINVAL;
    }
    // SAFETY: The retained static key reports current forcing policy.
    if !unsafe { bindings::rust_helper_irq_thread_state_force_irqthreads() } {
        complete(Entry::SetupForced, target);
        return 0;
    }
    // SAFETY: The unpublished action is live and owns its flags.
    let flags = unsafe { bindings::rust_helper_irq_thread_state_action_flags(action) };
    if flags & IRQF_NO_FORCE != 0 {
        complete(Entry::SetupForced, target);
        return 0;
    }
    // SAFETY: The action handler identifies an already threaded request.
    if unsafe { bindings::rust_helper_irq_thread_state_action_is_default_primary(action) } {
        complete(Entry::SetupForced, target);
        return 0;
    }
    if check_progress(Entry::SetupForced, target) {
        rollback(Entry::SetupForced, target);
        return EINVAL;
    }

    // SAFETY: The action is unpublished and accepts the oneshot flag.
    unsafe {
        bindings::rust_helper_irq_thread_state_action_add_oneshot(action);
    }
    // SAFETY: Handler and thread callback layout is live.
    let has_handler = unsafe { bindings::rust_helper_irq_thread_state_action_has_handler(action) };
    // SAFETY: The action exposes its thread callback storage.
    let has_thread = unsafe { bindings::rust_helper_irq_thread_state_action_has_thread_fn(action) };
    if has_handler && has_thread {
        // SAFETY: The retained allocator returns a zeroed action or NULL.
        let secondary = unsafe { bindings::rust_helper_irq_thread_state_alloc_secondary_action() };
        if secondary.is_null() {
            complete(Entry::SetupForced, target);
            return ENOMEM;
        }
        // SAFETY: Both actions are live and the secondary is unpublished.
        unsafe {
            bindings::rust_helper_irq_thread_state_init_secondary_action(secondary, action);
            bindings::rust_helper_irq_thread_state_set_action_secondary(action, secondary);
        }
    }

    // SAFETY: Finish the same state publication as the original C path.
    unsafe {
        bindings::rust_helper_irq_thread_state_action_set_forced_thread(action);
        bindings::rust_helper_irq_thread_state_move_handler_to_thread_fn(action);
        bindings::rust_helper_irq_thread_state_set_default_primary_handler(action);
    }
    complete(Entry::SetupForced, target);
    0
}

/// Creates, references, binds, and schedules affinity reconciliation for a
/// new interrupt thread.
///
/// # Safety
///
/// `action` must point to a live, unpublished action. The target IRQ must
/// have a live descriptor before the spawned thread runs.
#[export]
unsafe extern "C" fn setup_irq_thread(action: *mut Action, irq: c_uint, secondary: bool) -> c_int {
    let target = Target::Action(action);
    if check_entry(Entry::SetupThread, target) {
        rollback(Entry::SetupThread, target);
        return EINVAL;
    }
    if check_progress(Entry::SetupThread, target) {
        rollback(Entry::SetupThread, target);
        return EINVAL;
    }

    let mut err: c_int = 0;
    let thread = if secondary {
        // SAFETY: The retained creation primitive uses the live action name and
        // captures its error code.
        unsafe {
            bindings::rust_helper_irq_thread_state_create_thread_secondary(action, irq, &mut err)
        }
    } else {
        // SAFETY: The retained creation primitive uses the live action name and
        // captures its error code.
        unsafe {
            bindings::rust_helper_irq_thread_state_create_thread_primary(action, irq, &mut err)
        }
    };
    if thread.is_null() {
        complete(Entry::SetupThread, target);
        return err;
    }

    // SAFETY: The created task has a stable reference and action thread slot.
    unsafe {
        bindings::rust_helper_irq_thread_state_get_task_ref(thread);
        bindings::rust_helper_irq_thread_state_set_action_thread(action, thread);
        bindings::rust_helper_irq_thread_state_bind_thread(thread);
        bindings::rust_helper_irq_thread_state_action_set_affinity(action);
    }
    complete(Entry::SetupThread, target);
    0
}

/// Runs abnormal task exit cleanup for an active interrupt thread.
///
/// # Safety
///
/// `work` must be the `thread_dtor` work embedded in a live IRQ action whose
/// descriptor remains present.
#[export]
unsafe extern "C" fn irq_thread_dtor(work: *mut Work) {
    // SAFETY: The callback receives the embedded task-work pointer.
    let action = unsafe { bindings::rust_helper_irq_thread_state_task_work_action(work) };
    let target = Target::Action(action);
    if check_entry(Entry::Dtor, target) {
        rollback(Entry::Dtor, target);
        return;
    }
    if check_progress(Entry::Dtor, target) {
        rollback(Entry::Dtor, target);
        return;
    }

    // SAFETY: The callback runs on the exiting or malformed task context.
    if !unsafe { bindings::rust_helper_irq_thread_state_current_exiting() } {
        // SAFETY: This records the unexpected-dtor warning.
        unsafe {
            bindings::rust_helper_irq_thread_state_warn_unexpected_dtor();
            bindings::rust_helper_irq_thread_state_action_clear_wake_exit_work(action);
        }
        complete(Entry::Dtor, target);
        return;
    }

    // SAFETY: The live action and current task can report abnormal exit.
    unsafe {
        bindings::rust_helper_irq_thread_state_report_dying_action(action);
    }
    // SAFETY: The action is bound to a live descriptor.
    let desc = unsafe { bindings::rust_helper_irq_thread_state_action_desc(action) };
    // SAFETY: A pending run bit owns one active-count decrement.
    if unsafe { bindings::rust_helper_irq_thread_state_action_test_and_clear_runthread(action) } {
        // SAFETY: The descriptor active count belongs to this wake.
        unsafe { wake_threads_waitq(desc) };
    }
    // SAFETY: Clear stale oneshot state for this action before exit work ends.
    unsafe {
        irq_finalize_oneshot(desc, action);
        bindings::rust_helper_irq_thread_state_action_clear_wake_exit_work(action);
    }
    complete(Entry::Dtor, target);
}

/// Stops an interrupt thread and waits for its exit cleanup.
///
/// # Safety
///
/// `action` must point to a live action with a live thread reference. The
/// caller must have removed the action from interrupt dispatch.
#[export]
unsafe extern "C" fn irq_stop_thread(action: *mut Action) {
    let target = Target::Action(action);
    if check_entry(Entry::Stop, target) {
        rollback(Entry::Stop, target);
        return;
    }
    if check_progress(Entry::Stop, target) {
        rollback(Entry::Stop, target);
        return;
    }

    // SAFETY: The action owns the task reference that must be stopped and put.
    let thread = unsafe { bindings::rust_helper_irq_thread_state_action_thread(action) };
    // SAFETY: The stop primitive stops and releases the live task reference.
    unsafe {
        bindings::rust_helper_irq_thread_state_stop_thread_put(thread);
    }
    // SAFETY: The thread's exit-work bit is live after kthread stop returns.
    unsafe {
        bindings::rust_helper_irq_thread_state_wait_exit_work(action);
    }
    complete(Entry::Stop, target);
}

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
/// Resets native threaded-IRQ state-test observations.
///
/// # Safety
///
/// KUnit must call this only while no observed threaded-IRQ operation is active.
#[export]
unsafe extern "C" fn rust_irq_thread_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
/// Selects one entry-stage failure.
///
/// # Safety
///
/// `entry` must use a documented entry value.
#[export]
unsafe extern "C" fn rust_irq_thread_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
/// Selects one injected stage failure.
///
/// # Safety
///
/// `entry` and `stage` must use documented enum values.
#[export]
unsafe extern "C" fn rust_irq_thread_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
/// Returns the injected-failure count.
///
/// # Safety
///
/// KUnit serializes reads with test setup and observation.
#[export]
unsafe extern "C" fn rust_irq_thread_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
/// Returns one entry-stage counter.
///
/// # Safety
///
/// `entry` and `stage` must use documented enum values.
#[export]
unsafe extern "C" fn rust_irq_thread_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
/// Checks that no injected failure remains pending.
///
/// # Safety
///
/// KUnit serializes reads and injections.
#[export]
unsafe extern "C" fn rust_irq_thread_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

#[cfg(CONFIG_IRQ_THREAD_STATE_KUNIT_TEST)]
/// Checks that every direct entry recorded one completion.
///
/// # Safety
///
/// KUnit invokes every entry before the observation.
#[export]
unsafe extern "C" fn rust_irq_thread_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
