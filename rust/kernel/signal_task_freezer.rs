// SPDX-License-Identifier: GPL-2.0

//! Native signal task and freezer state.
//!
//! Rust owns notify-signal transitions, scheduler wake and kick decisions,
//! pending-signal filtering, fatal classification, and wait-state decisions.
//! C retains task layouts and atomic thread-flag and scheduler primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::ptr;

type Task = bindings::task_struct;

const TASK_INTERRUPTIBLE: u32 = bindings::TASK_INTERRUPTIBLE;
const TASK_WAKEKILL: u32 = bindings::TASK_WAKEKILL;
const PF_NO_NOTIFY_SIGNAL: u32 = bindings::PF_NO_NOTIFY_SIGNAL;
const SIGKILL: c_int = bindings::SIGKILL as c_int;

#[cfg(CONFIG_SIGNAL_TASK_FREEZER_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_signal_task_freezer_test_failure(stage) }
}

#[cfg(not(CONFIG_SIGNAL_TASK_FREEZER_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Clears the current task's notification signal.
///
/// # Safety
///
/// The caller must run on the task that owns the thread flags.
#[no_mangle]
unsafe extern "C" fn clear_notify_signal() {
    // SAFETY: The caller runs on the thread that owns the flags.
    unsafe { bindings::rust_helper_signal_task_freezer_clear_notify() };
    // SAFETY: The helper applies the required atomic-to-scheduler barrier.
    unsafe { bindings::rust_helper_signal_task_freezer_after_atomic() };
}

/// Sets notification state and reports whether a process kick is needed.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn __set_notify_signal(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that `task` is live.
    if unsafe { bindings::rust_helper_signal_task_freezer_test_and_set_notify(task) } {
        return false;
    }

    // SAFETY: The caller guarantees that `task` is live.
    !unsafe { bindings::rust_helper_signal_task_freezer_wake_interruptible(task) }
}

/// Sets notification state and kicks the task when the wakeup did not run it.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn set_notify_signal(task: *mut Task) {
    // SAFETY: The caller upholds the function requirements.
    if unsafe { __set_notify_signal(task) } {
        // SAFETY: The caller guarantees that `task` is live.
        unsafe { bindings::rust_helper_signal_task_freezer_kick(task) };
    }
}

/// Tests whether a task has a pending signal.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
pub(crate) unsafe extern "C" fn task_sigpending(task: *mut Task) -> c_int {
    // SAFETY: The caller guarantees that `task` is live.
    c_int::from(unsafe { bindings::rust_helper_signal_task_freezer_test_sigpending(task) })
}

/// Tests whether a task must leave a wait loop for signal processing.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn signal_pending(task: *mut Task) -> c_int {
    // SAFETY: The caller guarantees that `task` is live.
    if unsafe { bindings::rust_helper_signal_task_freezer_test_notify_signal(task) } {
        // SAFETY: The caller guarantees that `task` is live.
        let flags = unsafe { bindings::rust_helper_signal_task_freezer_read_flags(task) };
        if flags & PF_NO_NOTIFY_SIGNAL == 0 {
            return 1;
        }
    }

    // SAFETY: The caller guarantees that `task` is live.
    unsafe { task_sigpending(task) }
}

/// Tests whether a task has SIGKILL pending.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn __fatal_signal_pending(task: *mut Task) -> c_int {
    // SAFETY: The caller guarantees that the task and pending set are live.
    let pending = unsafe { ptr::addr_of_mut!((*task).pending.signal) };
    // SAFETY: `pending` points to the live signal set of `task`.
    let fatal = unsafe { crate::signal_queue_state::contains_signal(pending, SIGKILL) };
    c_int::from(fatal)
}

/// Tests whether a task has a pending signal and SIGKILL is pending.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
pub(crate) unsafe extern "C" fn fatal_signal_pending(task: *mut Task) -> c_int {
    // SAFETY: The caller upholds the function requirements.
    if unsafe { task_sigpending(task) } == 0 {
        return 0;
    }

    // SAFETY: The caller upholds the function requirements.
    unsafe { __fatal_signal_pending(task) }
}

/// Tests whether a wait state can be interrupted by a pending signal.
///
/// # Safety
///
/// `task` must be live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn signal_pending_state(state: c_uint, task: *mut Task) -> c_int {
    if state & (TASK_INTERRUPTIBLE | TASK_WAKEKILL) == 0 {
        return 0;
    }

    // SAFETY: The caller guarantees that `task` is live.
    if unsafe { signal_pending(task) } == 0 {
        return 0;
    }

    if injected_failure(bindings::RUST_SIGNAL_TASK_FREEZER_TEST_FAIL_PENDING_STATE) {
        return 0;
    }

    // SAFETY: The caller guarantees that `task` is live.
    let fatal = unsafe { __fatal_signal_pending(task) } != 0;
    c_int::from(state & TASK_INTERRUPTIBLE != 0 || fatal)
}
