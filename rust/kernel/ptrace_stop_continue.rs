// SPDX-License-Identifier: GPL-2.0-only

//! Native ptrace stop, continue, and attach state machines.
//!
//! Rust owns attach validation, tracee freezing, stop publication, group-stop
//! participation, resume mode selection, detach cleanup, and final wake
//! decisions. C retains task-list and signal locks, credential checks, signal
//! predicates, cgroup hooks, scheduling, architecture hooks, and parent
//! notification primitives.

use crate::bindings;
use crate::ffi::{c_long, c_ulong};
use core::ffi::c_int;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Task = bindings::task_struct;

const CLD_STOPPED: c_int = bindings::CLD_STOPPED as c_int;
const CLD_TRAPPED: c_int = bindings::CLD_TRAPPED as c_int;
const EXIT_ZOMBIE: c_int = bindings::EXIT_ZOMBIE as c_int;
const JOBCTL_LISTENING: c_ulong = bindings::JOBCTL_LISTENING as c_ulong;
const JOBCTL_PTRACE_FROZEN: c_ulong = bindings::JOBCTL_PTRACE_FROZEN as c_ulong;
const JOBCTL_STOP_PENDING: c_ulong = bindings::JOBCTL_STOP_PENDING as c_ulong;
const JOBCTL_TRACED: c_ulong = bindings::JOBCTL_TRACED as c_ulong;
const JOBCTL_TRAP_MASK: c_ulong = bindings::JOBCTL_TRAP_MASK as c_ulong;
const JOBCTL_TRAP_NOTIFY: c_ulong = bindings::JOBCTL_TRAP_NOTIFY as c_ulong;
const JOBCTL_TRAP_STOP: c_ulong = bindings::JOBCTL_TRAP_STOP as c_ulong;
const PF_EXITING: u32 = bindings::PF_EXITING;
const SIGNAL_STOP_STOPPED: u32 = bindings::SIGNAL_STOP_STOPPED;

#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static ATTACH_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static TRACEME_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static CHECK_ATTACH_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static FREEZE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static UNLINK_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static STOP_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static GROUP_STOP_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static RESUME_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
static DETACH_COUNT: AtomicU32 = AtomicU32::new(0);

macro_rules! test_counter {
    ($name:ident, $counter:ident) => {
        /// Returns one native ptrace state counter.
        #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
        #[export]
        extern "C" fn $name() -> u32 {
            $counter.load(Ordering::Acquire)
        }
    };
}

test_counter!(rust_ptrace_stop_continue_test_attach_count, ATTACH_COUNT);
test_counter!(rust_ptrace_stop_continue_test_traceme_count, TRACEME_COUNT);
test_counter!(
    rust_ptrace_stop_continue_test_check_attach_count,
    CHECK_ATTACH_COUNT
);
test_counter!(rust_ptrace_stop_continue_test_freeze_count, FREEZE_COUNT);
test_counter!(rust_ptrace_stop_continue_test_unlink_count, UNLINK_COUNT);
test_counter!(rust_ptrace_stop_continue_test_stop_count, STOP_COUNT);
test_counter!(
    rust_ptrace_stop_continue_test_group_stop_count,
    GROUP_STOP_COUNT
);
test_counter!(rust_ptrace_stop_continue_test_resume_count, RESUME_COUNT);
test_counter!(rust_ptrace_stop_continue_test_detach_count, DETACH_COUNT);

/// Tests whether a tracee is frozen for a ptrace request.
///
/// # Safety
///
/// `task` must be a live task and the caller must hold a task reference.
unsafe fn freeze_traced(task: *mut Task) -> bool {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    FREEZE_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: The task remains live under the caller's reference.
    if unsafe { (*task).jobctl } & JOBCTL_LISTENING != 0 {
        return false;
    }

    let mut frozen = false;
    // SAFETY: The caller permits signal-lock acquisition.
    unsafe { bindings::rust_helper_ptrace_lock_sighand(task) };
    // SAFETY: The signal lock protects the job-control and signal state.
    if unsafe { bindings::rust_helper_ptrace_task_is_traced(task) }
        // SAFETY: The task remains live under the signal lock.
        && !unsafe { bindings::rust_helper_ptrace_looks_like_spurious_pid(task) }
        // SAFETY: The task remains live under the signal lock.
        && !unsafe { bindings::rust_helper_ptrace_fatal_signal_pending(task) }
    {
        // SAFETY: The signal lock protects the job-control state.
        unsafe { (*task).jobctl |= JOBCTL_PTRACE_FROZEN };
        frozen = true;
    }
    // SAFETY: This releases the matching signal lock.
    unsafe { bindings::rust_helper_ptrace_unlock_sighand(task) };

    frozen
}

/// Freezes a tracee for the duration of one ptrace operation.
///
/// # Safety
///
/// `task` must satisfy the requirements of [`freeze_traced`].
#[export]
unsafe extern "C" fn ptrace_freeze_traced(task: *mut Task) -> bool {
    // SAFETY: The caller upholds the function requirements.
    unsafe { freeze_traced(task) }
}

/// Clears a tracee's ptrace-operation freeze.
///
/// # Safety
///
/// `task` must be a live task and the caller must hold a task reference.
unsafe fn unfreeze_traced(task: *mut Task) {
    let mut flags: c_ulong = 0;
    // SAFETY: The task remains live under the caller's reference.
    if !unsafe { bindings::lock_task_sighand(task, &mut flags) }.is_null() {
        // SAFETY: The signal lock protects the job-control state.
        unsafe { (*task).jobctl &= !JOBCTL_PTRACE_FROZEN };
        // SAFETY: The signal lock protects fatal-signal state.
        if unsafe { bindings::rust_helper_ptrace_fatal_signal_pending(task) } {
            // SAFETY: The signal lock protects the trace state.
            unsafe { (*task).jobctl &= !JOBCTL_TRACED };
            // SAFETY: The signal lock protects the task wakeup.
            unsafe { bindings::wake_up_state(task, bindings::__TASK_TRACED) };
        }
        // SAFETY: This releases the lock returned by `lock_task_sighand`.
        unsafe { bindings::rust_helper_ptrace_unlock_task_sighand(task, flags) };
    }
}

/// Clears a tracee's ptrace-operation freeze.
///
/// # Safety
///
/// The requirements of [`unfreeze_traced`] apply.
#[export]
unsafe extern "C" fn ptrace_unfreeze_traced(task: *mut Task) {
    // SAFETY: The caller upholds the function requirements.
    unsafe { unfreeze_traced(task) };
}

/// Checks that a tracee is attached and ready for a ptrace operation.
///
/// # Safety
///
/// `child` must be a live task and the caller must hold a task reference.
unsafe fn check_attach(child: *mut Task, ignore_state: bool) -> c_int {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    CHECK_ATTACH_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: This function runs in task context.
    let current = unsafe { bindings::get_current() };
    let mut ret = -(bindings::ESRCH as c_int);

    // SAFETY: The caller permits task-list read locking.
    unsafe { bindings::rust_helper_ptrace_read_lock_tasklist() };
    // SAFETY: `tasklist_lock` protects the ptrace parent relationship.
    if unsafe { (*child).ptrace } != 0 && unsafe { (*child).parent } == current {
        // SAFETY: The task remains live under tasklist_lock.
        if ignore_state || unsafe { freeze_traced(child) } {
            ret = 0;
        }
    }
    // SAFETY: This releases the matching task-list read lock.
    unsafe { bindings::rust_helper_ptrace_read_unlock_tasklist() };

    if ret == 0
        && !ignore_state
        // SAFETY: The frozen tracee remains live under the caller's reference.
        && !unsafe { bindings::rust_helper_ptrace_wait_task_inactive(child) }
    {
        ret = -(bindings::ESRCH as c_int);
    }

    ret
}

/// Checks that a tracee is attached and ready for a ptrace operation.
///
/// # Safety
///
/// The requirements of [`check_attach`] apply.
#[export]
unsafe extern "C" fn ptrace_check_attach(child: *mut Task, ignore_state: bool) -> c_int {
    // SAFETY: The caller upholds the function requirements.
    unsafe { check_attach(child, ignore_state) }
}

/// Attaches the current task as the tracer of `task`.
///
/// # Safety
///
/// `task` must be a live task with a caller-held task reference. The task
/// must not be concurrently freed.
unsafe fn attach(task: *mut Task, request: c_long, addr: c_ulong, options: c_ulong) -> c_int {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    ATTACH_COUNT.fetch_add(1, Ordering::Relaxed);

    let seize = request == bindings::PTRACE_SEIZE as c_long;
    // SAFETY: This function runs in task context.
    let current = unsafe { bindings::get_current() };
    let flags = if seize {
        if addr != 0 {
            return -(bindings::EIO as c_int);
        }
        // SAFETY: Attach options are copied by value from the caller.
        if !unsafe { bindings::rust_helper_ptrace_options_valid(options) } {
            return -(bindings::EIO as c_int);
        }
        // SAFETY: The option value comes from the caller.
        let ret = unsafe { bindings::rust_helper_ptrace_check_options(options) };
        if ret != 0 {
            return ret;
        }
        // SAFETY: The validated options are encoded with the attach flags.
        unsafe { bindings::rust_helper_ptrace_seize_flags(options) }
    } else {
        // SAFETY: This helper returns the original attach state flag.
        unsafe { bindings::rust_helper_ptrace_ptraced_flag() }
    };

    // SAFETY: The task remains live under the caller's reference.
    unsafe { bindings::rust_helper_ptrace_audit(task) };

    // SAFETY: The task remains live under the caller's reference.
    if unsafe { bindings::rust_helper_ptrace_is_kthread(task) }
        // SAFETY: Both tasks remain live under the caller's reference.
        || unsafe { bindings::rust_helper_ptrace_same_thread_group(task, current) }
    {
        return -(bindings::EPERM as c_int);
    }

    // SAFETY: The task signal structure remains live under the caller's
    // reference and the lock protects exec credential calculation.
    let ret = unsafe { bindings::rust_helper_ptrace_cred_guard_lock(task) };
    if ret != 0 {
        return -(bindings::ERESTARTNOINTR as c_int);
    }

    let mut ret;
    // SAFETY: The task remains live under the credential guard lock.
    unsafe { bindings::rust_helper_ptrace_task_lock(task) };
    // SAFETY: task_lock protects the task's address space and credentials.
    ret = unsafe { bindings::rust_helper_ptrace_access_check(task) };
    // SAFETY: This releases the matching task lock.
    unsafe { bindings::rust_helper_ptrace_task_unlock(task) };
    if ret != 0 {
        // SAFETY: This releases the matching credential guard lock.
        unsafe { bindings::rust_helper_ptrace_cred_guard_unlock(task) };
        return ret;
    }

    // SAFETY: The caller permits task-list write locking.
    unsafe { bindings::rust_helper_ptrace_write_lock_tasklist() };
    // SAFETY: tasklist_lock protects exit and ptrace attachment state.
    if unsafe { (*task).exit_state } != 0 || unsafe { (*task).ptrace } != 0 {
        ret = -(bindings::EPERM as c_int);
    } else {
        // SAFETY: tasklist_lock protects the ptrace state publication.
        unsafe { (*task).ptrace = flags };
        // SAFETY: The new parent is current and both tasks remain live.
        unsafe { bindings::rust_helper_ptrace_link(task, current) };
        // SAFETY: The task remains live under tasklist_lock.
        unsafe { bindings::rust_helper_ptrace_set_stopped(task, seize) };
        ret = 0;
    }
    // SAFETY: This releases the matching task-list write lock.
    unsafe { bindings::rust_helper_ptrace_write_unlock_tasklist() };
    // SAFETY: This releases the matching credential guard lock.
    unsafe { bindings::rust_helper_ptrace_cred_guard_unlock(task) };

    if ret != 0 {
        return ret;
    }

    // SAFETY: The task remains live under the caller's reference.
    unsafe { bindings::rust_helper_ptrace_wait_trapping(task) };
    // SAFETY: The task remains live under the caller's reference.
    unsafe {
        bindings::rust_helper_ptrace_connector(task, bindings::PTRACE_ATTACH as c_long);
    }

    0
}

/// Attaches the current task as the tracer of `task`.
///
/// # Safety
///
/// The requirements of [`attach`] apply.
#[export]
unsafe extern "C" fn ptrace_attach(
    task: *mut Task,
    request: c_long,
    addr: c_ulong,
    options: c_ulong,
) -> c_int {
    // SAFETY: The caller upholds the function requirements.
    unsafe { attach(task, request, addr, options) }
}

/// Requests tracing by the current task's real parent.
///
/// # Safety
///
/// The current task and its parent must remain live for the call.
unsafe fn traceme() -> c_int {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    TRACEME_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: This function runs in task context.
    let current = unsafe { bindings::get_current() };
    let mut ret = -(bindings::EPERM as c_int);

    // SAFETY: The caller permits task-list write locking.
    unsafe { bindings::rust_helper_ptrace_write_lock_tasklist() };
    // SAFETY: tasklist_lock protects the ptrace parent relationship.
    if unsafe { (*current).ptrace } == 0 {
        // SAFETY: The parent remains live under tasklist_lock.
        ret = unsafe { bindings::security_ptrace_traceme((*current).parent) };
        // SAFETY: tasklist_lock protects both tasks and their exit flags.
        if ret == 0 && unsafe { (*(*current).real_parent).flags } & bindings::PF_EXITING == 0 {
            // SAFETY: tasklist_lock protects ptrace publication.
            unsafe { (*current).ptrace = bindings::rust_helper_ptrace_ptraced_flag() };
            // SAFETY: The current task and real parent remain live.
            unsafe { bindings::rust_helper_ptrace_link(current, (*current).real_parent) };
        }
    }
    // SAFETY: This releases the matching task-list write lock.
    unsafe { bindings::rust_helper_ptrace_write_unlock_tasklist() };

    ret
}

/// Requests tracing by the current task's real parent.
///
/// # Safety
///
/// The requirements of [`traceme`] apply.
#[export]
unsafe extern "C" fn ptrace_traceme() -> c_int {
    // SAFETY: The caller upholds the function requirements.
    unsafe { traceme() }
}

/// Removes a task from its tracer and restores stop state.
///
/// # Safety
///
/// `child` must be a live task. The caller must hold `tasklist_lock` for
/// writing.
unsafe fn unlink(child: *mut Task) {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    UNLINK_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: The helper only reads the task ptrace state.
    if unsafe { bindings::rust_helper_ptrace_unlink_check(child) } {
        return;
    }
    // SAFETY: The task remains live under tasklist_lock.
    unsafe { bindings::rust_helper_ptrace_clear_syscall_work(child) };

    // SAFETY: tasklist_lock protects both parent pointers.
    unsafe { (*child).parent = (*child).real_parent };
    // SAFETY: tasklist_lock protects the ptrace list.
    unsafe { bindings::rust_helper_ptrace_del_entry(child) };
    // SAFETY: tasklist_lock protects the tracer credential pointer.
    let old_cred = unsafe { (*child).ptracer_cred };
    // SAFETY: tasklist_lock protects the tracer credential pointer.
    unsafe { (*child).ptracer_cred = ptr::null() };
    // SAFETY: This releases the tracer credential reference.
    unsafe { bindings::rust_helper_ptrace_put_cred(old_cred) };

    // SAFETY: tasklist_lock keeps the signal handler and task live.
    unsafe { bindings::rust_helper_ptrace_lock_sighand_noirq(child) };
    // SAFETY: The signal lock protects ptrace and job-control state.
    unsafe { (*child).ptrace = 0 };
    // SAFETY: The signal lock protects all pending trap state.
    unsafe { bindings::task_clear_jobctl_pending(child, JOBCTL_TRAP_MASK) };
    // SAFETY: The signal lock protects the trapping state.
    unsafe { bindings::task_clear_jobctl_trapping(child) };

    // SAFETY: The signal structure remains live under the signal lock.
    if unsafe { (*child).flags } & PF_EXITING == 0
        // SAFETY: The signal lock protects group-stop state.
        && (unsafe { (*(*child).signal).flags } & SIGNAL_STOP_STOPPED != 0
            // SAFETY: The signal lock protects the group-stop count.
            || unsafe { (*(*child).signal).group_stop_count } != 0)
    {
        // SAFETY: The signal lock protects the job-control state.
        unsafe { (*child).jobctl |= JOBCTL_STOP_PENDING };
    }

    // SAFETY: The signal lock keeps the job-control and wake state stable.
    if unsafe { (*child).jobctl } & JOBCTL_STOP_PENDING != 0
        // SAFETY: The signal lock keeps the trace state stable.
        || unsafe { bindings::rust_helper_ptrace_task_is_traced(child) }
    {
        // SAFETY: The signal lock is held and the task remains live.
        unsafe { bindings::rust_ptrace_signal_wake_up(child, true) };
    }
    // SAFETY: This releases the matching signal lock without changing IRQs.
    unsafe { bindings::rust_helper_ptrace_unlock_sighand_noirq(child) };
}

/// Removes a task from its tracer and restores stop state.
///
/// # Safety
///
/// The requirements of [`unlink`] apply.
#[export]
unsafe extern "C" fn __ptrace_unlink(child: *mut Task) {
    // SAFETY: The caller upholds the function requirements.
    unsafe { unlink(child) };
}

/// Detaches a tracee from a tracer and performs zombie cleanup.
///
/// # Safety
///
/// `tracer` and `task` must remain live and the caller must hold
/// `tasklist_lock` for writing.
unsafe fn detach_inner(tracer: *mut Task, task: *mut Task) -> bool {
    // SAFETY: The caller holds tasklist_lock for writing.
    unsafe { unlink(task) };

    // SAFETY: The caller holds tasklist_lock and the task remains live.
    if unsafe { (*task).exit_state } != EXIT_ZOMBIE {
        return false;
    }
    // SAFETY: The caller holds tasklist_lock and the task remains live.
    let mut dead = !unsafe { bindings::rust_helper_ptrace_thread_group_leader(task) };

    // SAFETY: The caller holds tasklist_lock and the thread group is stable.
    if !dead && unsafe { bindings::rust_helper_ptrace_thread_group_empty(task) } {
        // SAFETY: The caller holds tasklist_lock and all tasks remain live.
        if !unsafe { bindings::rust_helper_ptrace_same_thread_group_parent(task, tracer) } {
            // SAFETY: The caller holds tasklist_lock and the task remains live.
            dead = unsafe { bindings::do_notify_parent(task, (*task).exit_signal as c_int) };
        // SAFETY: The tracer remains live under tasklist_lock.
        } else if unsafe { bindings::rust_helper_ptrace_ignoring_children((*tracer).sighand) }
            // SAFETY: The task signal remains live under tasklist_lock.
            || unsafe { (*(*task).signal).autoreap() } != 0
        {
            // SAFETY: Both tasks remain live under tasklist_lock.
            unsafe { bindings::__wake_up_parent(task, tracer) };
            dead = true;
        }
    }

    if dead {
        // SAFETY: The caller holds tasklist_lock and the task remains live.
        unsafe { bindings::rust_helper_ptrace_set_exit_dead(task) };
    }
    dead
}

/// Detaches a tracee from a tracer and performs zombie cleanup.
///
/// # Safety
///
/// The requirements of [`detach_inner`] apply.
#[export]
unsafe extern "C" fn __ptrace_detach(tracer: *mut Task, task: *mut Task) -> bool {
    // SAFETY: The caller upholds the function requirements.
    unsafe { detach_inner(tracer, task) }
}

/// Detaches the current tracer from one stopped tracee.
///
/// # Safety
///
/// `child` must satisfy the checked attach and freeze requirements.
unsafe fn detach(child: *mut Task, data: u32) -> c_int {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    DETACH_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: `valid_signal` only inspects the scalar value.
    if !unsafe { bindings::rust_helper_ptrace_valid_signal(data) } {
        return -(bindings::EIO as c_int);
    }

    // SAFETY: The checked tracee remains live under the caller's reference.
    unsafe { bindings::rust_helper_ptrace_disable(child) };
    // SAFETY: The caller permits task-list write locking.
    unsafe { bindings::rust_helper_ptrace_write_lock_tasklist() };
    // SAFETY: The attached tracee remains live under tasklist_lock.
    unsafe { bindings::rust_helper_ptrace_warn_detach(child) };
    // SAFETY: tasklist_lock serializes exit-code publication.
    unsafe { (*child).exit_code = data as c_int };
    // SAFETY: This function runs in task context.
    let current = unsafe { bindings::get_current() };
    // SAFETY: tasklist_lock is held for the detach transition.
    unsafe { detach_inner(current, child) };
    // SAFETY: This releases the matching task-list write lock.
    unsafe { bindings::rust_helper_ptrace_write_unlock_tasklist() };

    // SAFETY: The child remains live under the caller's reference.
    unsafe { bindings::rust_helper_ptrace_connector(child, bindings::PTRACE_DETACH as c_long) };

    0
}

/// Detaches the current tracer from one stopped tracee.
///
/// # Safety
///
/// The requirements of [`detach`] apply.
#[export]
unsafe extern "C" fn ptrace_detach(child: *mut Task, data: u32) -> c_int {
    // SAFETY: The caller upholds the function requirements.
    unsafe { detach(child, data) }
}

/// Resumes one frozen tracee with the requested stop mode and signal.
///
/// # Safety
///
/// `child` must satisfy the checked attach and freeze requirements.
unsafe fn resume(child: *mut Task, request: c_long, data: c_ulong) -> c_int {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    RESUME_COUNT.fetch_add(1, Ordering::Relaxed);

    if data > u32::MAX as c_ulong
        // SAFETY: The signal predicate only inspects the scalar value.
        || !unsafe { bindings::rust_helper_ptrace_valid_signal(data as u32) }
    {
        return -(bindings::EIO as c_int);
    }

    // SAFETY: The checked tracee remains live under the caller's reference.
    unsafe { bindings::rust_helper_ptrace_set_syscall_mode(child, request) };

    // SAFETY: Request predicates are architecture-conditional constants.
    if unsafe { bindings::rust_helper_ptrace_is_singleblock(request) } {
        // SAFETY: The request predicate is true only when the request exists.
        if !unsafe { bindings::rust_helper_ptrace_arch_has_block_step() } {
            return -(bindings::EIO as c_int);
        }
        // SAFETY: The checked tracee remains live under the caller's reference.
        unsafe { bindings::user_enable_block_step(child) };
    // SAFETY: Request predicates are architecture-conditional constants.
    } else if unsafe { bindings::rust_helper_ptrace_is_singlestep(request) }
        // SAFETY: Request predicates are architecture-conditional constants.
        || unsafe { bindings::rust_helper_ptrace_is_sysemu_singlestep(request) }
    {
        // SAFETY: The checked tracee remains live under the caller's reference.
        if !unsafe { bindings::rust_helper_ptrace_arch_has_single_step() } {
            return -(bindings::EIO as c_int);
        }
        // SAFETY: The checked tracee remains live under the caller's reference.
        unsafe { bindings::user_enable_single_step(child) };
    } else {
        // SAFETY: The checked tracee remains live under the caller's reference.
        unsafe { bindings::user_disable_single_step(child) };
    }

    // SAFETY: The caller permits signal-lock acquisition.
    unsafe { bindings::rust_helper_ptrace_lock_sighand(child) };
    // SAFETY: The signal lock protects exit code and wake state.
    unsafe { (*child).exit_code = data as c_int };
    // SAFETY: The signal lock protects the job-control state.
    unsafe { (*child).jobctl &= !JOBCTL_TRACED };
    // SAFETY: The signal lock protects the trace wakeup.
    unsafe { bindings::wake_up_state(child, bindings::__TASK_TRACED) };
    // SAFETY: This releases the matching signal lock.
    unsafe { bindings::rust_helper_ptrace_unlock_sighand(child) };

    0
}

/// Resumes one frozen tracee with the requested stop mode and signal.
///
/// # Safety
///
/// The requirements of [`resume`] apply.
#[export]
unsafe extern "C" fn ptrace_resume(child: *mut Task, request: c_long, data: c_ulong) -> c_int {
    // SAFETY: The caller upholds the function requirements.
    unsafe { resume(child, request, data) }
}

/// Stops the current task and waits for its tracer.
///
/// # Safety
///
/// The caller must hold `current->sighand->siglock`. `info`, when non-null,
/// must point to a live signal-information object for the duration of the
/// stop.
unsafe fn stop(
    mut exit_code: c_int,
    why: c_int,
    message: c_ulong,
    info: *mut bindings::kernel_siginfo,
) -> c_int {
    #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
    STOP_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: This function runs in task context.
    let current = unsafe { bindings::get_current() };
    let mut group_stop_done = false;

    // SAFETY: The architecture stop predicate has no task arguments.
    if unsafe { bindings::rust_helper_ptrace_arch_stop_needed() } {
        // SAFETY: The caller holds the original signal lock.
        unsafe { bindings::rust_helper_ptrace_unlock_current_sighand() };
        // SAFETY: The architecture hook runs without the signal lock.
        unsafe { bindings::rust_helper_ptrace_arch_stop() };
        // SAFETY: Reacquire the lock expected by the remaining stop sequence.
        unsafe { bindings::rust_helper_ptrace_lock_current_sighand() };
    }

    // SAFETY: The signal lock protects ptrace and fatal-signal state.
    if !unsafe { bindings::rust_helper_ptrace_can_stop_current() } {
        return exit_code;
    }

    // SAFETY: The task is current and commits to the traced state here.
    unsafe { bindings::rust_helper_ptrace_set_current_traced() };
    // SAFETY: The signal lock protects the job-control state.
    unsafe { (*current).jobctl |= JOBCTL_TRACED };
    // SAFETY: The traced state and job-control update must publish before
    // the tracer observes TRAPPING clear.
    unsafe { bindings::rust_helper_ptrace_wmb() };

    // SAFETY: The signal lock protects the stop report fields.
    unsafe {
        (*current).ptrace_message = message;
        (*current).last_siginfo = info;
        (*current).exit_code = exit_code;
    }

    // SAFETY: The signal lock protects the current task job-control state.
    if why == CLD_STOPPED && unsafe { (*current).jobctl } & JOBCTL_STOP_PENDING != 0 {
        // SAFETY: The signal lock protects group-stop accounting.
        group_stop_done = unsafe { bindings::rust_helper_ptrace_participate_group_stop(current) };
        #[cfg(CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST)]
        if group_stop_done {
            GROUP_STOP_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }

    // SAFETY: The signal lock protects trap state.
    unsafe { bindings::task_clear_jobctl_pending(current, JOBCTL_TRAP_STOP) };
    // SAFETY: The signal lock protects the live info object.
    if !info.is_null() && unsafe { bindings::rust_helper_ptrace_info_is_stop(info) } {
        // SAFETY: The signal lock protects the trap-notify state.
        unsafe { bindings::task_clear_jobctl_pending(current, JOBCTL_TRAP_NOTIFY) };
    }
    // SAFETY: The signal lock protects the trapping state.
    unsafe { bindings::task_clear_jobctl_trapping(current) };

    // SAFETY: This releases the original signal lock before notification.
    unsafe { bindings::rust_helper_ptrace_unlock_current_sighand() };
    // SAFETY: The caller permits task-list read locking.
    unsafe { bindings::rust_helper_ptrace_read_lock_tasklist() };

    // SAFETY: tasklist_lock protects the tracer parent relationship.
    if unsafe { (*current).ptrace } != 0 {
        // SAFETY: The current task remains live under tasklist_lock.
        unsafe { bindings::rust_helper_ptrace_notify_parent_stop(current, true, why) };
    }
    if group_stop_done
        // SAFETY: tasklist_lock protects ptrace parent relationships.
        && (unsafe { (*current).ptrace } == 0
            // SAFETY: The task remains live under tasklist_lock.
            || unsafe { bindings::rust_helper_ptrace_reparented(current) })
    {
        // SAFETY: The real parent notification uses the same live task.
        unsafe { bindings::rust_helper_ptrace_notify_parent_stop(current, false, why) };
    }

    #[cfg(not(CONFIG_PREEMPT_RT))]
    // SAFETY: The original non-RT path closes the preemption window.
    unsafe {
        bindings::rust_helper_ptrace_preempt_disable()
    };
    // SAFETY: This releases the matching task-list read lock.
    unsafe { bindings::rust_helper_ptrace_read_unlock_tasklist() };
    // SAFETY: The current task is entering the traced frozen accounting.
    unsafe { bindings::rust_helper_ptrace_cgroup_enter_frozen() };
    #[cfg(not(CONFIG_PREEMPT_RT))]
    // SAFETY: The original non-RT path re-enables preemption without resched.
    unsafe {
        bindings::rust_helper_ptrace_preempt_enable_no_resched()
    };
    // SAFETY: The current task commits to sleeping in the traced state.
    unsafe { bindings::rust_helper_ptrace_schedule() };
    // SAFETY: The traced sleep completed and frozen accounting is retired.
    unsafe { bindings::rust_helper_ptrace_cgroup_leave_frozen() };

    // SAFETY: Reacquire the signal lock before reading stop fields.
    unsafe { bindings::rust_helper_ptrace_lock_current_sighand() };
    // SAFETY: The signal lock protects the resume code and stop fields.
    exit_code = unsafe { (*current).exit_code };
    // SAFETY: The signal lock protects the stop report fields.
    unsafe {
        (*current).last_siginfo = ptr::null_mut();
        (*current).ptrace_message = 0;
        (*current).exit_code = 0;
        (*current).jobctl &= !(JOBCTL_LISTENING | JOBCTL_PTRACE_FROZEN);
    }
    // SAFETY: The signal lock protects pending-signal recalculation.
    unsafe { bindings::rust_helper_ptrace_recalc_sigpending() };

    exit_code
}

/// Stops the current task and waits for its tracer.
///
/// # Safety
///
/// The requirements of [`stop`] apply. The lock remains held on return.
#[export]
unsafe extern "C" fn ptrace_stop(
    exit_code: c_int,
    why: c_int,
    message: c_ulong,
    info: *mut bindings::kernel_siginfo,
) -> c_int {
    // SAFETY: The caller upholds the function requirements.
    unsafe { stop(exit_code, why, message, info) }
}

/// Reports a ptrace trap for the current task.
///
/// # Safety
///
/// The current task must be live and must be permitted to enter a ptrace stop.
#[export]
unsafe extern "C" fn ptrace_notify(exit_code: c_int, message: c_ulong) -> c_int {
    // SAFETY: The helper only inspects the scalar stop code.
    if unsafe { bindings::rust_helper_ptrace_notify_code_check(exit_code) } {
        return bindings::SIGTRAP as c_int;
    }
    // SAFETY: The current task owns any pending task work.
    if unsafe { bindings::rust_helper_ptrace_task_work_pending() } {
        // SAFETY: The current task owns and runs its pending task work.
        unsafe { bindings::rust_helper_ptrace_task_work_run() };
    }

    let mut info = MaybeUninit::<bindings::kernel_siginfo>::uninit();
    let info = info.as_mut_ptr();
    // SAFETY: The uninitialized output object is writable.
    unsafe { bindings::rust_helper_ptrace_fill_notify_info(info, exit_code) };
    // SAFETY: The caller permits signal-lock acquisition.
    unsafe { bindings::rust_helper_ptrace_lock_current_sighand() };
    // SAFETY: The signal lock is held for the complete stop setup.
    let signal = unsafe { stop(exit_code, CLD_TRAPPED, message, info) };
    // SAFETY: This releases the matching signal lock.
    unsafe { bindings::rust_helper_ptrace_unlock_current_sighand() };

    signal
}
