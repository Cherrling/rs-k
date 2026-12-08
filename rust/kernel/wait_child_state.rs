// SPDX-License-Identifier: GPL-2.0-only

//! Native child wait and reap state.
//!
//! Rust owns wait-option validation, PID target resolution, child and
//! ptracee selection, waitqueue retries, and wait result publication. C
//! retains task and PID layouts, task-list and signal locking, stopped and
//! zombie transitions, accounting, task release, and scheduling primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Pid = bindings::pid;
type Rusage = bindings::rusage;
type Task = bindings::task_struct;
type WaitOpts = bindings::wait_opts;
type WaitidInfo = bindings::waitid_info;

const PIDTYPE_MAX: c_int = bindings::pid_type_PIDTYPE_MAX as c_int;
const PIDTYPE_PID: c_int = bindings::pid_type_PIDTYPE_PID as c_int;
const PIDTYPE_TGID: c_int = bindings::pid_type_PIDTYPE_TGID as c_int;
const PIDTYPE_PGID: c_int = bindings::pid_type_PIDTYPE_PGID as c_int;

const P_ALL: c_int = 0;
const P_PID: c_int = 1;
const P_PGID: c_int = 2;
const P_PIDFD: c_int = 3;

const WNOHANG: c_int = 0x0000_0001;
const WUNTRACED: c_int = 0x0000_0002;
const WSTOPPED: c_int = WUNTRACED;
const WEXITED: c_int = 0x0000_0004;
const WCONTINUED: c_int = 0x0000_0008;
const WNOWAIT: c_int = 0x0100_0000;
const __WNOTHREAD: c_int = 0x2000_0000;
const __WCLONE: c_int = 0x8000_0000_u32 as c_int;
const __WALL: c_int = 0x4000_0000;

const SIGCHLD: c_int = bindings::SIGCHLD as c_int;
const EXIT_ZOMBIE: c_int = bindings::EXIT_ZOMBIE as c_int;
const EXIT_TRACE: c_int = bindings::EXIT_TRACE as c_int;
const EXIT_DEAD: c_int = bindings::EXIT_DEAD as c_int;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Stage {
    Prepare = 0,
    Wait = 1,
    Search = 2,
    Zombie = 3,
    Stopped = 4,
    Continued = 5,
    Queue = 6,
    Schedule = 7,
    Complete = 8,
}

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 9;
#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() -> c_int {
    #[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

fn ptr_error<T>(value: *mut T) -> c_int {
    // SAFETY: Only call this after `IS_ERR()` accepted the pointer.
    unsafe { bindings::PTR_ERR(value.cast()) as c_int }
}

/// Reads the PID selector of a live wait request.
///
/// # Safety
///
/// `wo` must point to a live wait request.
unsafe fn opts_type(wo: *mut WaitOpts) -> c_int {
    // SAFETY: The caller supplied a live wait request.
    unsafe { bindings::rust_helper_wait_opts_type(wo) }
}

/// Reads the options of a live wait request.
///
/// # Safety
///
/// `wo` must point to a live wait request.
unsafe fn opts_flags(wo: *mut WaitOpts) -> c_int {
    // SAFETY: The caller supplied a live wait request.
    unsafe { bindings::rust_helper_wait_opts_flags(wo) }
}

/// Reads the owned PID reference of a live wait request.
///
/// # Safety
///
/// `wo` must point to a live wait request.
unsafe fn opts_pid(wo: *mut WaitOpts) -> *mut Pid {
    // SAFETY: The caller supplied a live wait request.
    unsafe { bindings::rust_helper_wait_opts_pid(wo) }
}

/// Reads the published wait status.
///
/// # Safety
///
/// `wo` must point to a live wait request.
unsafe fn opts_stat(wo: *mut WaitOpts) -> c_int {
    // SAFETY: The caller supplied a live wait request.
    unsafe { bindings::rust_helper_wait_opts_stat(wo) }
}

/// Reads the current no-match result.
///
/// # Safety
///
/// `wo` must point to a live wait request.
unsafe fn opts_notask(wo: *mut WaitOpts) -> c_int {
    // SAFETY: The caller supplied a live wait request.
    unsafe { bindings::rust_helper_wait_opts_notask(wo) }
}

/// Publishes the current no-match result.
///
/// # Safety
///
/// `wo` must point to a live wait request.
unsafe fn set_notask(wo: *mut WaitOpts, error: c_int) {
    // SAFETY: The caller supplied a live wait request.
    unsafe { bindings::rust_helper_wait_opts_set_notask(wo, error) };
}

/// Tests whether a task matches the requested PID selector.
///
/// # Safety
///
/// `wo` and `task` must remain live for this call.
unsafe fn eligible_pid(wo: *mut WaitOpts, task: *mut Task) -> bool {
    // SAFETY: The caller supplied a live wait request.
    let pid_type = unsafe { opts_type(wo) };
    if pid_type == PIDTYPE_MAX {
        return true;
    }

    // SAFETY: The caller supplied a live wait request.
    let selected = unsafe { opts_pid(wo) };
    // SAFETY: The task belongs to the locked task list and the wait request is
    // live.
    let candidate = unsafe { bindings::rust_helper_wait_task_pid_type(task, pid_type) };
    !selected.is_null() && candidate == selected
}

/// Tests the clone and ptrace admission rules for an eligible child.
///
/// # Safety
///
/// `wo` and `task` must remain live for this call.
unsafe fn eligible_child(wo: *mut WaitOpts, ptrace: bool, task: *mut Task) -> bool {
    // SAFETY: The task and wait request are live under the task-list lock.
    if unsafe { !eligible_pid(wo, task) } {
        return false;
    }

    // SAFETY: The task and wait request are live under the task-list lock.
    let flags = unsafe { opts_flags(wo) };
    if ptrace || flags & __WALL != 0 {
        return true;
    }

    // SAFETY: The task is live under the task-list lock.
    let clone = unsafe { bindings::rust_helper_wait_task_exit_signal(task) } != SIGCHLD;
    clone == (flags & __WCLONE != 0)
}

/// Considers one child or tracee for the current wait request.
///
/// # Safety
///
/// `wo` and `task` must remain live under the task-list read lock. A nonzero
/// result transfers task-list unlock responsibility to the selected
/// transition.
unsafe fn wait_consider_task(wo: *mut WaitOpts, mut ptrace: bool, task: *mut Task) -> c_int {
    record(Stage::Search);

    // SAFETY: The task is live under the task-list lock.
    let exit_state = unsafe { bindings::rust_helper_wait_task_exit_state(task) };
    if exit_state == EXIT_DEAD {
        return 0;
    }

    // SAFETY: Eligibility uses only live task and wait request state.
    if unsafe { !eligible_child(wo, ptrace, task) } {
        return 0;
    }

    if exit_state == EXIT_TRACE {
        if !ptrace {
            // SAFETY: The wait request remains live under the task-list lock.
            unsafe { set_notask(wo, 0) };
        }
        return 0;
    }

    // SAFETY: The ptrace relationship is stable under the task-list lock.
    if !ptrace && unsafe { bindings::rust_helper_wait_task_ptraced(task) } {
        // SAFETY: The task is live under the task-list lock.
        if unsafe { !bindings::rust_helper_wait_task_ptrace_reparented(task) } {
            ptrace = true;
        }
    }

    // SAFETY: The wait request is live under the task-list lock.
    let flags = unsafe { opts_flags(wo) };
    if exit_state == EXIT_ZOMBIE {
        // SAFETY: The task is live under the task-list lock.
        if unsafe { !bindings::rust_helper_wait_delay_group_leader(task) }
            // SAFETY: The ptrace relationship is stable under the lock.
            && (ptrace || unsafe { !bindings::rust_helper_wait_task_ptraced(task) })
        {
            record(Stage::Zombie);
            // SAFETY: The selected transition owns task-list unlock on success.
            let ret = unsafe { bindings::rust_helper_wait_reap_zombie(wo, task) };
            if ret != 0 {
                return ret;
            }
        }

        if !ptrace || flags & (WCONTINUED | WEXITED) != 0 {
            // SAFETY: The wait request remains live under the task-list lock.
            unsafe { set_notask(wo, 0) };
        }
    } else {
        // SAFETY: The wait request remains live under the task-list lock.
        unsafe { set_notask(wo, 0) };
    }

    record(Stage::Stopped);
    // SAFETY: The selected transition owns task-list unlock on success.
    let ret = unsafe { bindings::rust_helper_wait_observe_stopped(wo, ptrace, task) };
    if ret != 0 {
        return ret;
    }

    record(Stage::Continued);
    // SAFETY: The selected transition owns task-list unlock on success.
    unsafe { bindings::rust_helper_wait_observe_continued(wo, task) }
}

/// Walks the ordinary children of one thread-group member.
///
/// # Safety
///
/// `wo` and `task` must remain live under the task-list read lock.
unsafe fn do_wait_thread(wo: *mut WaitOpts, task: *mut Task) -> c_int {
    let mut cursor: *mut bindings::list_head = ptr::null_mut();
    loop {
        // SAFETY: The cursor belongs to this locked child list.
        let child = unsafe { bindings::rust_helper_wait_next_child(task, &mut cursor) };
        if child.is_null() {
            return 0;
        }

        // SAFETY: Both tasks are live under the task-list lock.
        let ret = unsafe { wait_consider_task(wo, false, child) };
        if ret != 0 {
            return ret;
        }
    }
}

/// Walks the tracees attached to one thread-group member.
///
/// # Safety
///
/// `wo` and `task` must remain live under the task-list read lock.
unsafe fn ptrace_do_wait(wo: *mut WaitOpts, task: *mut Task) -> c_int {
    let mut cursor: *mut bindings::list_head = ptr::null_mut();
    loop {
        // SAFETY: The cursor belongs to this locked tracee list.
        let tracee = unsafe { bindings::rust_helper_wait_next_ptracee(task, &mut cursor) };
        if tracee.is_null() {
            return 0;
        }

        // SAFETY: Both tasks are live under the task-list lock.
        let ret = unsafe { wait_consider_task(wo, true, tracee) };
        if ret != 0 {
            return ret;
        }
    }
}

/// Publishes the child-wake predicate used by the shared waitqueue callback.
///
/// # Safety
///
/// `wo` and `task` must remain live for this callback.
#[export]
unsafe extern "C" fn pid_child_should_wake(wo: *mut WaitOpts, task: *mut Task) -> bool {
    // SAFETY: The callback receives a live wait request and task.
    if unsafe { !eligible_pid(wo, task) } {
        return false;
    }

    // SAFETY: The callback receives a live wait request.
    let flags = unsafe { opts_flags(wo) };
    if flags & __WNOTHREAD != 0 {
        // SAFETY: The wait request is live during the callback.
        let private = unsafe { bindings::rust_helper_wait_child_private(wo) };
        // SAFETY: The task is live during the callback.
        let parent = unsafe { bindings::rust_helper_wait_task_parent(task) };
        if private != parent.cast() {
            return false;
        }
    }

    true
}

/// Tests whether a waited task is visible through this thread group.
///
/// # Safety
///
/// `wo` and `target` must remain live.
unsafe fn is_effectively_child(wo: *mut WaitOpts, ptrace: bool, target: *mut Task) -> bool {
    // SAFETY: The selected parent pointer is stable for this inspection.
    let parent = unsafe {
        if ptrace {
            bindings::rust_helper_wait_task_parent(target)
        } else {
            bindings::rust_helper_wait_task_real_parent(target)
        }
    };
    // SAFETY: Current is valid and the target remains live.
    let current = unsafe { bindings::rust_helper_wait_current() };
    if current == parent {
        return true;
    }

    // SAFETY: The wait request and target remain live for this inspection.
    let flags = unsafe { opts_flags(wo) };
    if flags & __WNOTHREAD != 0 {
        return false;
    }

    // SAFETY: Current and the selected parent remain live.
    unsafe { bindings::rust_helper_wait_same_thread_group(current, parent) }
}

/// Searches a known PID without walking the complete child list.
///
/// # Safety
///
/// `wo` must remain live under the task-list read lock.
unsafe fn do_wait_pid(wo: *mut WaitOpts) -> c_int {
    // SAFETY: The wait request holds a live PID reference.
    let pid = unsafe { opts_pid(wo) };

    // SAFETY: The PID is live for the wait request.
    let target = unsafe { bindings::rust_helper_wait_pid_task(pid, PIDTYPE_TGID) };
    if !target.is_null()
        // SAFETY: The target is live under the task-list lock.
        && unsafe { is_effectively_child(wo, false, target) }
    {
        // SAFETY: The target is live under the task-list lock.
        let ret = unsafe { wait_consider_task(wo, false, target) };
        if ret != 0 {
            return ret;
        }
    }

    // SAFETY: The same live PID identifies the thread-group leader.
    let target = unsafe { bindings::rust_helper_wait_pid_task(pid, PIDTYPE_PID) };
    if !target.is_null()
        // SAFETY: The target is live under the task-list lock.
        && unsafe { bindings::rust_helper_wait_task_ptraced(target) }
        // SAFETY: The traced target is live under the task-list lock.
        && unsafe { is_effectively_child(wo, true, target) }
    {
        // SAFETY: The traced target is live under the task-list lock.
        return unsafe { wait_consider_task(wo, true, target) };
    }

    0
}

/// Performs one non-sleeping child wait search.
///
/// # Safety
///
/// `wo` must describe a live wait request.
#[export]
unsafe extern "C" fn __do_wait(wo: *mut WaitOpts) -> isize {
    record(Stage::Wait);
    if fail_requested(Stage::Wait) {
        return failure() as isize;
    }

    // SAFETY: The wait request is live.
    unsafe { set_notask(wo, -(bindings::ECHILD as c_int)) };

    // SAFETY: The wait request is live.
    let pid_type = unsafe { opts_type(wo) };
    // SAFETY: The wait request is live.
    let pid = unsafe { opts_pid(wo) };
    if pid_type < PIDTYPE_MAX
        // SAFETY: The PID reference belongs to the wait request.
        && (pid.is_null() || unsafe { !bindings::rust_helper_wait_pid_has_task(pid, pid_type) })
    {
        // SAFETY: The wait request is live.
        return unsafe { report_notask(wo) };
    }

    // SAFETY: This section performs the original task-list protected search.
    unsafe { bindings::rust_helper_wait_tasklist_read_lock() };

    if pid_type == PIDTYPE_PID {
        // SAFETY: The task-list lock is held and the wait request is live.
        let ret = unsafe { do_wait_pid(wo) };
        if ret != 0 {
            return ret as isize;
        }
    } else {
        // SAFETY: Current is valid and the wait request is live.
        let current = unsafe { bindings::rust_helper_wait_current() };
        let mut task = current;
        loop {
            // SAFETY: The task is live under the task-list lock.
            let ret = unsafe { do_wait_thread(wo, task) };
            if ret != 0 {
                return ret as isize;
            }

            // SAFETY: The task is live under the task-list lock.
            let ret = unsafe { ptrace_do_wait(wo, task) };
            if ret != 0 {
                return ret as isize;
            }

            // SAFETY: The wait request is live under the task-list lock.
            let flags = unsafe { opts_flags(wo) };
            if flags & __WNOTHREAD != 0 {
                break;
            }

            // SAFETY: The task is live under the task-list lock.
            let next = unsafe { bindings::rust_helper_wait_next_thread(task) };
            if next == current {
                break;
            }
            task = next;
        }
    }

    // SAFETY: Every search path that retained the lock returned zero.
    unsafe { bindings::rust_helper_wait_tasklist_read_unlock() };
    // SAFETY: The wait request is live.
    unsafe { report_notask(wo) }
}

/// Converts a completed task-list search into the public wait result.
///
/// # Safety
///
/// `wo` must remain live.
unsafe fn report_notask(wo: *mut WaitOpts) -> isize {
    // SAFETY: The wait request is live.
    let ret = unsafe { opts_notask(wo) };
    // SAFETY: The wait request is live.
    if ret == 0 && unsafe { opts_flags(wo) } & WNOHANG == 0 {
        -(bindings::ERESTARTSYS as isize)
    } else {
        ret as isize
    }
}

/// Waits for one eligible result, including waitqueue sleep and retry.
///
/// # Safety
///
/// `wo` must remain live and must not already be queued.
unsafe fn do_wait(wo: *mut WaitOpts) -> isize {
    // SAFETY: The wait request is live.
    let pid = unsafe { opts_pid(wo) };
    // SAFETY: The PID belongs to the wait request.
    unsafe { bindings::rust_helper_wait_trace(pid) };

    record(Stage::Queue);
    if fail_requested(Stage::Queue) {
        return failure() as isize;
    }

    // SAFETY: This call owns the waitqueue lifecycle for the request.
    unsafe { bindings::rust_helper_wait_prepare_queue(wo) };

    let ret = loop {
        // SAFETY: This is the original interruptible wait state.
        unsafe { bindings::rust_helper_wait_set_interruptible() };
        // SAFETY: The queue and wait request are live.
        let ret = unsafe { __do_wait(wo) };
        if ret != -(bindings::ERESTARTSYS as isize) {
            break ret;
        }

        // SAFETY: Signal state belongs to the current task.
        if unsafe { bindings::rust_helper_wait_signal_pending() } {
            break ret;
        }

        record(Stage::Schedule);
        if fail_requested(Stage::Schedule) {
            // SAFETY: The current wait state and queue must be released.
            unsafe { bindings::rust_helper_wait_set_running() };
            // SAFETY: This call owns the queued wait entry.
            unsafe { bindings::rust_helper_wait_remove_queue(wo) };
            return failure() as isize;
        }

        // SAFETY: The current task is interruptibly queued.
        unsafe { bindings::rust_helper_wait_schedule() };
    };

    // SAFETY: Every loop exit reaches the matching state and queue cleanup.
    unsafe { bindings::rust_helper_wait_set_running() };
    // SAFETY: This call owns the queued wait entry.
    unsafe { bindings::rust_helper_wait_remove_queue(wo) };
    record(Stage::Complete);
    ret
}

/// Validates and resolves one waitid request.
///
/// # Safety
///
/// `wo` must provide writable storage and `infop` and `ru` must obey their
/// original kernel pointer contracts.
#[export]
unsafe extern "C" fn kernel_waitid_prepare(
    wo: *mut WaitOpts,
    which: c_int,
    upid: bindings::pid_t,
    infop: *mut WaitidInfo,
    mut options: c_int,
    ru: *mut Rusage,
) -> c_int {
    record(Stage::Prepare);
    if fail_requested(Stage::Prepare) {
        return failure();
    }

    if options
        & !(WNOHANG | WNOWAIT | WEXITED | WSTOPPED | WCONTINUED | __WNOTHREAD | __WCLONE | __WALL)
        != 0
    {
        return -(bindings::EINVAL as c_int);
    }
    if options & (WEXITED | WSTOPPED | WCONTINUED) == 0 {
        return -(bindings::EINVAL as c_int);
    }

    let mut flags: c_uint = 0;
    let (pid_type, pid) = match which {
        P_ALL => (PIDTYPE_MAX, ptr::null_mut()),
        P_PID => {
            if upid <= 0 {
                return -(bindings::EINVAL as c_int);
            }
            // SAFETY: The numeric PID is a valid lookup key.
            (PIDTYPE_PID, unsafe {
                bindings::rust_helper_wait_find_get_pid(upid)
            })
        }
        P_PGID => {
            if upid < 0 {
                return -(bindings::EINVAL as c_int);
            }
            // SAFETY: The current task is live and the PID lookup follows the
            // original process-group selector.
            let pid = unsafe {
                if upid == 0 {
                    let current = bindings::rust_helper_wait_current();
                    bindings::rust_helper_wait_get_task_pid(current, PIDTYPE_PGID)
                } else {
                    bindings::rust_helper_wait_find_get_pid(upid)
                }
            };
            (PIDTYPE_PGID, pid)
        }
        P_PIDFD => {
            if upid < 0 {
                return -(bindings::EINVAL as c_int);
            }
            // SAFETY: The pidfd lookup owns any returned PID reference.
            let pid = unsafe { bindings::rust_helper_wait_pidfd_get_pid(upid, &mut flags) };
            // SAFETY: The allocator returns an encoded error or a live PID.
            if unsafe { bindings::IS_ERR(pid.cast()) } {
                return ptr_error(pid);
            }
            (PIDTYPE_PID, pid)
        }
        _ => return -(bindings::EINVAL as c_int),
    };

    if flags & bindings::O_NONBLOCK != 0 {
        options |= WNOHANG;
    }

    // SAFETY: All selected values are valid for the live wait request.
    unsafe { bindings::rust_helper_wait_init_opts(wo, pid_type, options, pid, infop, 0, ru) };
    0
}

/// Performs one complete waitid request.
///
/// # Safety
///
/// `infop` and `ru` must obey their original kernel pointer contracts.
#[export]
unsafe extern "C" fn kernel_waitid(
    which: c_int,
    upid: bindings::pid_t,
    infop: *mut WaitidInfo,
    options: c_int,
    ru: *mut Rusage,
) -> isize {
    let mut wo = MaybeUninit::<WaitOpts>::uninit();
    let wo = wo.as_mut_ptr();

    // SAFETY: The output storage and wait request remain live.
    let ret = unsafe { kernel_waitid_prepare(wo, which, upid, infop, options, ru) };
    if ret != 0 {
        return ret as isize;
    }

    // SAFETY: Preparation initialized every wait field used below.
    let mut ret = unsafe { do_wait(wo) };
    if ret == 0
        && options & WNOHANG == 0
        // SAFETY: The wait request is live.
        && unsafe { opts_flags(wo) } & WNOHANG != 0
    {
        ret = -(bindings::EAGAIN as isize);
    }

    // SAFETY: Preparation transferred one PID reference to the request.
    let pid = unsafe { opts_pid(wo) };
    // SAFETY: The PID reference belongs to this request.
    unsafe { bindings::rust_helper_wait_put_pid(pid) };
    ret
}

/// Performs one complete wait4 request without copying user rusage.
///
/// # Safety
///
/// `stat_addr` and `ru` must obey their original kernel pointer contracts.
#[export]
unsafe extern "C" fn kernel_wait4(
    upid: bindings::pid_t,
    stat_addr: *mut c_int,
    options: c_int,
    ru: *mut Rusage,
) -> isize {
    if options & !(WNOHANG | WUNTRACED | WCONTINUED | __WNOTHREAD | __WCLONE | __WALL) != 0 {
        return -(bindings::EINVAL as isize);
    }
    if upid == c_int::MIN {
        return -(bindings::ESRCH as isize);
    }

    let (pid_type, pid) = if upid == -1 {
        (PIDTYPE_MAX, ptr::null_mut())
    } else if upid < 0 {
        // SAFETY: Negation is valid after the `INT_MIN` rejection.
        (PIDTYPE_PGID, unsafe {
            bindings::rust_helper_wait_find_get_pid(-upid)
        })
    } else if upid == 0 {
        // SAFETY: Current is valid and owns the selected process group.
        let current = unsafe { bindings::rust_helper_wait_current() };
        // SAFETY: The current task remains live for this lookup.
        (PIDTYPE_PGID, unsafe {
            bindings::rust_helper_wait_get_task_pid(current, PIDTYPE_PGID)
        })
    } else {
        // SAFETY: The positive numeric PID is a valid lookup key.
        (PIDTYPE_PID, unsafe {
            bindings::rust_helper_wait_find_get_pid(upid)
        })
    };

    let mut wo = MaybeUninit::<WaitOpts>::uninit();
    let wo = wo.as_mut_ptr();
    // SAFETY: All selected values are valid for the live wait request.
    unsafe {
        bindings::rust_helper_wait_init_opts(
            wo,
            pid_type,
            options | WEXITED,
            pid,
            ptr::null_mut(),
            0,
            ru,
        )
    };

    // SAFETY: The initialized wait request owns the selected PID reference.
    let mut ret = unsafe { do_wait(wo) };
    // SAFETY: The PID reference belongs to this request.
    unsafe { bindings::rust_helper_wait_put_pid(pid) };

    if ret > 0 && !stat_addr.is_null() {
        // SAFETY: The wait request is complete and its status is stable.
        let status = unsafe { opts_stat(wo) };
        // SAFETY: The user pointer follows the original wait4 contract.
        if unsafe { bindings::rust_helper_wait_put_user_status(stat_addr, status) } != 0 {
            ret = -(bindings::EFAULT as isize);
        }
    }
    ret
}

/// Performs one complete PID-specific kernel wait.
///
/// # Safety
///
/// `stat` must remain writable when non-null and `pid` is a live lookup key.
#[export]
unsafe extern "C" fn kernel_wait(pid: bindings::pid_t, stat: *mut c_int) -> c_int {
    // SAFETY: The numeric PID is a valid lookup key.
    let pid_ref = unsafe { bindings::rust_helper_wait_find_get_pid(pid) };
    let mut wo = MaybeUninit::<WaitOpts>::uninit();
    let wo = wo.as_mut_ptr();
    // SAFETY: All selected values are valid for the live wait request.
    unsafe {
        bindings::rust_helper_wait_init_opts(
            wo,
            PIDTYPE_PID,
            WEXITED,
            pid_ref,
            ptr::null_mut(),
            0,
            ptr::null_mut(),
        )
    };

    // SAFETY: The initialized wait request owns the selected PID reference.
    let ret = unsafe { do_wait(wo) };
    if ret > 0 && !stat.is_null() {
        // SAFETY: The wait request is complete and its status is stable.
        let status = unsafe { opts_stat(wo) };
        if status != 0 {
            // SAFETY: The kernel output pointer remains writable.
            unsafe { bindings::rust_helper_wait_store_status(stat, status) };
        }
    }
    // SAFETY: The PID reference belongs to this request.
    unsafe { bindings::rust_helper_wait_put_pid(pid_ref) };
    ret as c_int
}

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_wait_child_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_wait_child_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Acquire))
}

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_wait_child_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_wait_child_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_WAIT_CHILD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_wait_child_state_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        0 => Stage::Prepare,
        1 => Stage::Wait,
        2 => Stage::Search,
        3 => Stage::Zombie,
        4 => Stage::Stopped,
        5 => Stage::Continued,
        6 => Stage::Queue,
        7 => Stage::Schedule,
        8 => Stage::Complete,
        _ => return -(bindings::EINVAL as c_int),
    };

    record(stage);
    if !fail_requested(stage) {
        return 0;
    }

    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    if stage == Stage::Search
        || stage == Stage::Zombie
        || stage == Stage::Stopped
        || stage == Stage::Continued
    {
        -(bindings::EIO as c_int)
    } else {
        -(bindings::ENOMEM as c_int)
    }
}

const _: () = {
    assert!(Stage::Complete as u32 + 1 == 9);
};
