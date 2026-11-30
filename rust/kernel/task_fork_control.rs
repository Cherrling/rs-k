// SPDX-License-Identifier: GPL-2.0

//! Native task creation control flow.
//!
//! Rust owns validation, construction order, failure depth, publication
//! ordering, and rollback selection for `copy_process()`. C helpers retain
//! shared layouts, locks, allocators, architecture hooks, subsystem
//! constructors, PID and pidfd operations, cgroups, tracing, and callbacks.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::ptr;
use macros::export;

#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type File = bindings::file;
type KernelCloneArgs = bindings::kernel_clone_args;
type MultiprocessSignals = bindings::multiprocess_signals;
type Pid = bindings::pid;
type Task = bindings::task_struct;

const CLONE_VM: u64 = bindings::CLONE_VM as u64;
const CLONE_FS: u64 = bindings::CLONE_FS as u64;
const CLONE_SIGHAND: u64 = bindings::CLONE_SIGHAND as u64;
const CLONE_PIDFD: u64 = bindings::CLONE_PIDFD as u64;
const CLONE_PTRACE: u64 = bindings::CLONE_PTRACE as u64;
const CLONE_VFORK: u64 = bindings::CLONE_VFORK as u64;
const CLONE_PARENT: u64 = bindings::CLONE_PARENT as u64;
const CLONE_THREAD: u64 = bindings::CLONE_THREAD as u64;
const CLONE_NEWNS: u64 = bindings::CLONE_NEWNS as u64;
const CLONE_DETACHED: u64 = bindings::CLONE_DETACHED as u64;
const CLONE_CHILD_SETTID: u64 = bindings::CLONE_CHILD_SETTID as u64;
const CLONE_CHILD_CLEARTID: u64 = bindings::CLONE_CHILD_CLEARTID as u64;
const CLONE_NEWUSER: u64 = bindings::CLONE_NEWUSER as u64;
const CLONE_NEWPID: u64 = bindings::CLONE_NEWPID as u64;
const CLONE_AUTOREAP: u64 = bindings::CLONE_AUTOREAP;
const CLONE_NNP: u64 = bindings::CLONE_NNP;
const CLONE_PIDFD_AUTOKILL: u64 = bindings::CLONE_PIDFD_AUTOKILL;

const PIDFD_STALE: c_uint = bindings::CLONE_PIDFD;
const PIDFD_THREAD: c_uint = bindings::O_EXCL;
const PIDFD_AUTOKILL: c_uint = bindings::O_TRUNC;
const PIDTYPE_PID: c_uint = bindings::pid_type_PIDTYPE_PID as c_uint;
const PIDTYPE_TGID: c_uint = bindings::pid_type_PIDTYPE_TGID as c_uint;
const PIDTYPE_PGID: c_uint = bindings::pid_type_PIDTYPE_PGID as c_uint;
const PIDTYPE_SID: c_uint = bindings::pid_type_PIDTYPE_SID as c_uint;

const PF_KTHREAD: c_uint = bindings::PF_KTHREAD;
const PF_USER_WORKER: c_uint = bindings::PF_USER_WORKER;
const PF_IO_WORKER: c_uint = bindings::PF_IO_WORKER;

#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
static ENTRY_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
static COMPLETE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
static CLEANUP_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
static SEMUNDO_CLEANUP_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Task,
    Credentials,
    DelayAcct,
    Policy,
    Sched,
    Perf,
    Audit,
    Security,
    Semundo,
    Files,
    Fs,
    Sighand,
    Signal,
    Mm,
    Namespaces,
    Io,
    Thread,
    Pid,
    Pidfd,
    Cgroup,
    Core,
}

fn error_ptr(error: c_int) -> *mut Task {
    // SAFETY: The error pointer encoding is the kernel's pointer ABI.
    unsafe { bindings::ERR_PTR(error as crate::ffi::c_long).cast() }
}

fn errno(error: u32) -> c_int {
    -(error as c_int)
}

#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
fn requested_failure(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, 0, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST))]
fn requested_failure(_stage: u32) -> bool {
    false
}

fn record_cleanup() {
    #[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
    CLEANUP_COUNT.fetch_add(1, Ordering::Relaxed);
}

fn record_failure() {
    #[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

fn record_complete() {
    #[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
    COMPLETE_COUNT.fetch_add(1, Ordering::Relaxed);
}

/// Returns the number of production entry calls observed.
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_fork_control_test_entry_count() -> u32 {
    ENTRY_COUNT.load(Ordering::Relaxed)
}

/// Returns the number of successful task constructions observed.
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_fork_control_test_complete_count() -> u32 {
    COMPLETE_COUNT.load(Ordering::Relaxed)
}

/// Returns the number of failed task constructions observed.
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_fork_control_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

/// Returns the number of partial tasks unwound by the test.
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_fork_control_test_cleanup_count() -> u32 {
    CLEANUP_COUNT.load(Ordering::Relaxed)
}

/// Returns the number of semaphore-undo states released by the test.
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_fork_control_test_semundo_cleanup_count() -> u32 {
    SEMUNDO_CLEANUP_COUNT.load(Ordering::Relaxed)
}

/// Requests one test-only failure after the selected stage.
#[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_fork_control_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Releases every resource acquired through `stage`.
///
/// # Safety
///
/// `task` must be an unpublished task owned by this construction. `pidfile`
/// and `pidfd` must describe a reserved pidfd when `stage` is `Pidfd` or
/// later. `pid` must be owned when `owns_pid` is true.
// This boundary keeps every ownership token explicit for reverse-order unwind.
#[allow(clippy::too_many_arguments)]
unsafe fn cleanup(
    task: *mut Task,
    stage: Stage,
    clone_flags: u64,
    args: *mut KernelCloneArgs,
    pid: *mut Pid,
    owns_pid: bool,
    pidfile: *mut File,
    pidfd: c_int,
) {
    record_cleanup();

    if stage >= Stage::Core {
        // SAFETY: Core scheduler state was acquired for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_core(task) };
    }
    if stage >= Stage::Cgroup {
        // SAFETY: The cgroup fork hook completed successfully.
        unsafe { bindings::rust_helper_task_fork_cleanup_cgroup(task, args) };
    }
    if stage >= Stage::Pidfd && !pidfile.is_null() {
        // SAFETY: pidfd_prepare() returned this reserved file and descriptor.
        unsafe { bindings::rust_helper_task_fork_cleanup_pidfd(pidfile, pidfd) };
    }
    if stage >= Stage::Pid && owns_pid {
        // SAFETY: The PID was allocated for this task and is not published.
        unsafe { bindings::rust_helper_task_fork_cleanup_pid(pid) };
    }
    if stage >= Stage::Thread {
        // SAFETY: Architecture thread state was installed into this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_thread(task) };
    }
    if stage >= Stage::Io {
        // SAFETY: The task owns or shares an I/O context at this stage.
        unsafe { bindings::rust_helper_task_fork_cleanup_io(task) };
    }
    if stage >= Stage::Namespaces {
        // SAFETY: Namespace state was copied for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_namespaces(task) };
    }
    if stage >= Stage::Mm {
        // SAFETY: Address-space state was copied or shared for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_mm(task) };
    }
    if stage >= Stage::Signal {
        // SAFETY: The signal state belongs to this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_signal(task, clone_flags) };
    }
    if stage >= Stage::Sighand {
        // SAFETY: The signal-handler state belongs to this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_sighand(task) };
    }
    if stage >= Stage::Fs {
        // SAFETY: Filesystem state was copied for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_fs(task) };
    }
    if stage >= Stage::Semundo {
        #[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
        SEMUNDO_CLEANUP_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Semaphore undo state was copied for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_semundo(task) };
    }
    if stage >= Stage::Security {
        // SAFETY: Security state was allocated for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_security(task) };
    }
    if stage >= Stage::Audit {
        // SAFETY: Audit state was allocated for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_audit(task) };
    }
    if stage >= Stage::Perf {
        // SAFETY: Performance-event state was allocated for this task.
        unsafe { bindings::rust_helper_task_fork_cleanup_perf(task) };
    }
    if stage >= Stage::Sched {
        // SAFETY: Scheduler fork state completed, so cancel it and drop files.
        unsafe { bindings::rust_helper_task_fork_cleanup_sched(task) };
    }
    if stage >= Stage::Policy {
        // SAFETY: Scheduler policy and memory policy state were initialized.
        unsafe { bindings::rust_helper_task_fork_cleanup_policy(task) };
    }
    if stage >= Stage::DelayAcct {
        // SAFETY: Delay accounting and io_uring setup were initialized.
        unsafe { bindings::rust_helper_task_fork_cleanup_delayacct(task) };
    }
    if stage >= Stage::Credentials {
        // SAFETY: Credentials and the NPROC user count were acquired.
        unsafe { bindings::rust_helper_task_fork_cleanup_credentials(task) };
    }

    // SAFETY: This is the final partial-task release and consumes the task.
    unsafe { bindings::rust_helper_task_fork_cleanup_task(task) };
}

/// Removes the delayed-signal entry and returns an error pointer.
///
/// # Safety
///
/// The delayed-signal node must be initialized. `task` must be null before
/// task duplication or satisfy [`cleanup`] afterwards.
// This boundary carries the same ownership tokens as `cleanup` plus the error.
#[allow(clippy::too_many_arguments)]
unsafe fn fail(
    task: *mut Task,
    stage: Option<Stage>,
    clone_flags: u64,
    args: *mut KernelCloneArgs,
    delayed: *mut MultiprocessSignals,
    pid: *mut Pid,
    owns_pid: bool,
    pidfile: *mut File,
    pidfd: c_int,
    error: c_int,
) -> *mut Task {
    record_failure();
    // SAFETY: The delayed node was initialized before this failure path.
    unsafe { bindings::rust_helper_task_fork_remove_delayed(delayed) };
    if let Some(stage) = stage {
        // SAFETY: The caller supplies the complete unpublished task state.
        unsafe {
            cleanup(
                task,
                stage,
                clone_flags,
                args,
                pid,
                owns_pid,
                pidfile,
                pidfd,
            )
        };
    }
    error_ptr(error)
}

fn pidfd_flags(clone_flags: u64) -> c_uint {
    let mut flags = PIDFD_STALE;
    if clone_flags & CLONE_THREAD != 0 {
        flags |= PIDFD_THREAD;
    }
    if clone_flags & CLONE_PIDFD_AUTOKILL != 0 {
        flags |= PIDFD_AUTOKILL;
    }
    flags
}

/// Creates a new process without starting it.
///
/// # Safety
///
/// The caller must provide the same context and argument requirements as the
/// C `copy_process()` entry.
unsafe fn copy_task(
    mut pid: *mut Pid,
    trace: c_int,
    node: c_int,
    args: *mut KernelCloneArgs,
) -> *mut Task {
    #[cfg(CONFIG_TASK_FORK_CONTROL_KUNIT_TEST)]
    ENTRY_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: The caller guarantees task-creation context.
    let current = unsafe { bindings::rust_helper_task_fork_current() };
    // SAFETY: The caller guarantees a valid argument structure.
    let clone_flags = unsafe { (*args).flags };

    if clone_flags & (CLONE_NEWNS | CLONE_FS) == CLONE_NEWNS | CLONE_FS {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & (CLONE_NEWUSER | CLONE_FS) == CLONE_NEWUSER | CLONE_FS {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_THREAD != 0 && clone_flags & CLONE_SIGHAND == 0 {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_SIGHAND != 0 && clone_flags & CLONE_VM == 0 {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_PARENT != 0
        // SAFETY: The current task signal state is live.
        && unsafe { bindings::rust_helper_task_fork_signal_unkillable() }
    {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_THREAD != 0
        && (clone_flags & (CLONE_NEWUSER | CLONE_NEWPID) != 0
            // SAFETY: Namespace state is stable in task-creation context.
            || unsafe {
                !bindings::rust_helper_task_fork_active_pid_ns_matches_children()
            })
    {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_PIDFD != 0 && clone_flags & CLONE_DETACHED != 0 {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_AUTOREAP != 0 {
        if clone_flags & (CLONE_THREAD | CLONE_PARENT) != 0
            // SAFETY: The caller supplies an immutable argument structure.
            || unsafe { (*args).exit_signal != 0 }
        {
            return error_ptr(errno(bindings::EINVAL));
        }
    }
    if clone_flags & CLONE_PARENT != 0
        // SAFETY: The current signal state is live.
        && unsafe { bindings::rust_helper_task_fork_signal_autoreap() }
    {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_NNP != 0 && clone_flags & CLONE_THREAD != 0 {
        return error_ptr(errno(bindings::EINVAL));
    }
    if clone_flags & CLONE_PIDFD_AUTOKILL != 0 {
        if clone_flags & (CLONE_PIDFD | CLONE_AUTOREAP | CLONE_THREAD)
            != CLONE_PIDFD | CLONE_AUTOREAP
        {
            return error_ptr(errno(bindings::EINVAL));
        }
        if clone_flags & CLONE_NNP == 0
            // SAFETY: Capability checks use the current task namespace.
            && unsafe { !bindings::rust_helper_task_fork_ns_capable_admin() }
        {
            return error_ptr(errno(bindings::EPERM));
        }
    }

    let mut delayed = MultiprocessSignals::default();
    // SAFETY: The delayed entry remains on this stack for the complete call.
    unsafe {
        bindings::rust_helper_task_fork_prepare_delayed(
            &mut delayed,
            clone_flags & CLONE_THREAD == 0,
        )
    };

    // SAFETY: The caller guarantees valid task-creation context.
    if unsafe { bindings::rust_helper_task_fork_task_sigpending() } {
        // SAFETY: The delayed node is initialized and no task is owned yet.
        return unsafe {
            fail(
                ptr::null_mut(),
                None,
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::ERESTARTNOINTR),
            )
        };
    }

    // SAFETY: The current task remains live for task duplication.
    let task = unsafe { bindings::dup_task_struct(current, node) };
    if task.is_null() {
        // SAFETY: The delayed node is initialized and no task is owned.
        return unsafe {
            fail(
                task,
                None,
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::ENOMEM),
            )
        };
    }
    let mut stage = Stage::Task;

    if requested_failure(1) {
        // SAFETY: Only the unpublished duplicated task is live.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: The new task is unpublished and remains live until failure or
    // successful return.
    unsafe { bindings::rust_helper_task_fork_ftrace_graph(task) };
    // SAFETY: Task memory and the execution-state constructor are ready.
    let error = unsafe { bindings::rust_helper_task_fork_copy_exec_state(clone_flags, task) };
    if error != 0 {
        // SAFETY: The task stage records the only live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }

    // SAFETY: The task is unpublished and exclusively owned.
    unsafe {
        (*task).flags &= !PF_KTHREAD;
        if (*args).kthread() != 0 {
            (*task).flags |= PF_KTHREAD;
        }
        if (*args).user_worker() != 0 {
            (*task).flags |= PF_USER_WORKER;
            bindings::rust_helper_task_fork_set_user_worker_blocked(task);
        }
        if (*args).io_thread() != 0 {
            (*task).flags |= PF_IO_WORKER;
        }
        if !(*args).name.is_null() {
            bindings::rust_helper_task_fork_set_name(task, (*args).name);
        }
        (*task).set_child_tid = if clone_flags & CLONE_CHILD_SETTID != 0 {
            (*args).child_tid
        } else {
            ptr::null_mut()
        };
        (*task).clear_child_tid = if clone_flags & CLONE_CHILD_CLEARTID != 0 {
            (*args).child_tid
        } else {
            ptr::null_mut()
        };
        bindings::rust_helper_task_fork_init_early(task);
    }

    // SAFETY: The task is unpublished and ready for credential copying.
    let error = unsafe { bindings::copy_creds(task, clone_flags) };
    if error < 0 {
        // SAFETY: The task stage records the only live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Credentials;

    if requested_failure(2) {
        // SAFETY: The stage records task and credential ownership.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: Credentials belong to the unpublished task.
    if unsafe { bindings::rust_helper_task_fork_nproc_overlimit(task) }
        // SAFETY: Capability checks are valid in the caller's context.
        && unsafe { !bindings::rust_helper_task_fork_can_override_nproc(task) }
    {
        // SAFETY: The stage records task and credential ownership.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }
    // SAFETY: The checks above completed for the current task.
    unsafe { bindings::rust_helper_task_fork_clear_nproc_exceeded() };
    // SAFETY: Thread accounting uses the live current-task context.
    if unsafe { bindings::rust_helper_task_fork_thread_limit_reached() } {
        // SAFETY: The stage records task and credential ownership.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: The task is unpublished and credential acquisition succeeded.
    unsafe { bindings::rust_helper_task_fork_init_task_pre_io(task) };
    stage = Stage::DelayAcct;

    // SAFETY: The task is ready for optional io_uring state.
    let error = unsafe { bindings::rust_helper_task_fork_init_io_uring(task) };
    if error != 0 {
        // SAFETY: The stage records delay-accounting ownership.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    // SAFETY: The task remains unpublished and exclusively owned.
    unsafe { bindings::rust_helper_task_fork_init_task_post_io(task) };
    // SAFETY: The caller supplies an immutable argument structure.
    if unsafe { (*args).kthread() != 0 }
        // SAFETY: The task is ready for kthread-private state.
        && unsafe { !bindings::rust_helper_task_fork_set_kthread_struct(task) }
    {
        // SAFETY: The stage records delay-accounting ownership.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: Memory policy and scheduler policy belong to this task.
    let error = unsafe { bindings::rust_helper_task_fork_init_mempolicy(task) };
    if error != 0 {
        // SAFETY: The stage records delay-accounting ownership.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    // SAFETY: The task is unpublished and policy initialization is ready.
    unsafe { bindings::rust_helper_task_fork_init_policy(task) };
    stage = Stage::Policy;

    // SAFETY: The task is unpublished and owns initialized policy state.
    let error = unsafe { bindings::sched_fork(clone_flags, task) };
    if error != 0 {
        // SAFETY: The policy stage records every resource owned so far.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Sched;
    if requested_failure(3) {
        // SAFETY: The scheduler stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: Scheduler state has been installed for this task.
    let error = unsafe { bindings::rust_helper_task_fork_perf_event_init(task, clone_flags) };
    if error != 0 {
        // SAFETY: The scheduler stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Perf;

    // SAFETY: The task is ready for audit allocation.
    let error = unsafe { bindings::audit_alloc(task) };
    if error != 0 {
        // SAFETY: The performance stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Audit;
    // SAFETY: Audit state and the task are ready for shared-memory context.
    unsafe { bindings::rust_helper_task_fork_shm_init(task) };

    // SAFETY: The task is unpublished and ready for security allocation.
    let error = unsafe { bindings::security_task_alloc(task, clone_flags) };
    if error != 0 {
        // SAFETY: The audit stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Security;
    if requested_failure(4) {
        // SAFETY: The security stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: Security state belongs to the unpublished task.
    let error = unsafe { bindings::copy_semundo(clone_flags, task) };
    if error != 0 {
        // SAFETY: The security stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Semundo;

    // SAFETY: The task is ready for file-table copying.
    let error = unsafe {
        bindings::rust_helper_task_fork_copy_files(clone_flags, task, (*args).no_files() != 0)
    };
    if error != 0 {
        // SAFETY: The semaphore-undo stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Files;

    // SAFETY: The task is ready for filesystem-state copying.
    let error = unsafe {
        bindings::rust_helper_task_fork_copy_fs(
            clone_flags,
            task,
            (*args).umh() != 0,
            (*args).idle != 0,
        )
    };
    if error != 0 {
        // SAFETY: The file-table stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Fs;

    // SAFETY: Filesystem state belongs to the task.
    let error = unsafe { bindings::rust_helper_task_fork_copy_sighand(clone_flags, task) };
    if error != 0 {
        // SAFETY: The filesystem stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Sighand;

    // SAFETY: The task is ready for signal-state copying.
    let error = unsafe { bindings::copy_signal(clone_flags, task) };
    if error != 0 {
        // SAFETY: The signal-handler stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Signal;
    if requested_failure(5) {
        // SAFETY: The signal stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: Signal state belongs to the task.
    let error = unsafe { bindings::copy_mm(clone_flags, task) };
    if error != 0 {
        // SAFETY: The signal stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Mm;
    if requested_failure(6) {
        // SAFETY: The address-space stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    // SAFETY: Address-space state belongs to the task.
    let error = unsafe { bindings::copy_namespaces(clone_flags, task) };
    if error != 0 {
        // SAFETY: The address-space stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Namespaces;

    // SAFETY: Namespace state belongs to the task.
    let error = unsafe { bindings::rust_helper_task_fork_copy_io(clone_flags, task) };
    if error != 0 {
        // SAFETY: The namespace stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Io;

    // SAFETY: The task owns all prior state and is ready for thread setup.
    let error = unsafe { bindings::copy_thread(task, args) };
    if error != 0 {
        // SAFETY: The I/O stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                false,
                ptr::null_mut(),
                -1,
                error,
            )
        };
    }
    stage = Stage::Thread;

    // SAFETY: The architecture thread state is installed.
    unsafe { bindings::rust_helper_task_fork_stackleak_init(task) };
    // SAFETY: The init PID sentinel has static lifetime.
    let init_pid = unsafe { bindings::rust_helper_task_fork_init_struct_pid() };
    let mut owns_pid = false;
    if pid != init_pid {
        // SAFETY: The child PID namespace remains live for PID allocation.
        pid = unsafe {
            bindings::alloc_pid(
                (*(*task).nsproxy).pid_ns_for_children,
                (*args).set_tid,
                (*args).set_tid_size,
            )
        };
        // SAFETY: alloc_pid() returns either a valid PID or an error pointer.
        if unsafe { bindings::IS_ERR(pid.cast()) } {
            // SAFETY: IS_ERR() confirmed the error-pointer encoding.
            let error = unsafe { bindings::PTR_ERR(pid.cast()) as c_int };
            // SAFETY: The PID allocation failed, so only the thread stage is
            // live.
            return unsafe {
                fail(
                    task,
                    Some(stage),
                    clone_flags,
                    args,
                    &mut delayed,
                    pid,
                    false,
                    ptr::null_mut(),
                    -1,
                    error,
                )
            };
        }
        owns_pid = true;
    }
    stage = Stage::Pid;
    if requested_failure(7) {
        // SAFETY: The PID stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                owns_pid,
                ptr::null_mut(),
                -1,
                errno(bindings::EAGAIN),
            )
        };
    }

    let mut pidfd = -1;
    let mut pidfile: *mut File = ptr::null_mut();
    if clone_flags & CLONE_PIDFD != 0 {
        // SAFETY: The PID is live and the caller supplies a valid output.
        let ret = unsafe { bindings::pidfd_prepare(pid, pidfd_flags(clone_flags), &mut pidfile) };
        if ret < 0 {
            // SAFETY: pidfd_prepare() did not reserve a file or descriptor.
            return unsafe {
                fail(
                    task,
                    Some(stage),
                    clone_flags,
                    args,
                    &mut delayed,
                    pid,
                    owns_pid,
                    ptr::null_mut(),
                    -1,
                    ret,
                )
            };
        }
        pidfd = ret;
        stage = Stage::Pidfd;
        // SAFETY: The pidfd was reserved and the caller supplied its output.
        let error = unsafe { bindings::rust_helper_task_fork_put_user_pidfd(pidfd, (*args).pidfd) };
        if error != 0 {
            // SAFETY: The pidfd stage records the reserved file and descriptor.
            return unsafe {
                fail(
                    task,
                    Some(stage),
                    clone_flags,
                    args,
                    &mut delayed,
                    pid,
                    owns_pid,
                    pidfile,
                    pidfd,
                    error,
                )
            };
        }
    }

    // SAFETY: The task has all process identity state required by this step.
    unsafe {
        bindings::rust_helper_task_fork_init_post_pid(
            task,
            clone_flags & (CLONE_VM | CLONE_VFORK) == CLONE_VM,
        );
        (*task).pid = bindings::rust_helper_task_fork_pid_nr(pid);
        if clone_flags & CLONE_THREAD != 0 {
            (*task).group_leader = (*current).group_leader;
            (*task).tgid = (*current).tgid;
        } else {
            (*task).group_leader = task;
            (*task).tgid = (*task).pid;
        }
        bindings::rust_helper_task_fork_init_post_cgroup(task);
    }

    // SAFETY: The task is unpublished and ready for the cgroup fork hooks.
    let error = unsafe { bindings::cgroup_can_fork(task, args) };
    if error != 0 {
        // SAFETY: The PID stage records every live owned resource.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                owns_pid,
                pidfile,
                pidfd,
                error,
            )
        };
    }
    stage = Stage::Cgroup;

    // SAFETY: Cgroup admission completed and the task remains unpublished.
    let error = unsafe { bindings::sched_cgroup_fork(task, args) };
    if error != 0 {
        // SAFETY: The cgroup stage records admitted cgroup state and all
        // earlier resources.
        return unsafe {
            fail(
                task,
                Some(stage),
                clone_flags,
                args,
                &mut delayed,
                pid,
                owns_pid,
                pidfile,
                pidfd,
                error,
            )
        };
    }
    if clone_flags & CLONE_VM != 0 {
        // SAFETY: A VM-sharing child consumes the default futex hash.
        let error = unsafe { bindings::rust_helper_task_fork_futex_hash_allocate_default() };
        if error != 0 {
            // SAFETY: The cgroup stage records admitted cgroup state and all
            // earlier resources.
            return unsafe {
                fail(
                    task,
                    Some(stage),
                    clone_flags,
                    args,
                    &mut delayed,
                    pid,
                    owns_pid,
                    pidfile,
                    pidfd,
                    error,
                )
            };
        }
    }

    // SAFETY: Time sampling and publication locks use task-creation context.
    unsafe {
        (*task).start_time = bindings::rust_helper_task_fork_start_time();
        (*task).start_boottime = bindings::rust_helper_task_fork_start_boottime();
        bindings::rust_helper_task_fork_lock_tasklist();
    }

    // SAFETY: tasklist_lock is write-held for parent publication.
    unsafe {
        if clone_flags & (CLONE_PARENT | CLONE_THREAD) != 0 {
            (*task).real_parent = (*current).real_parent;
            (*task).parent_exec_id = (*current).parent_exec_id;
            (*task).exit_signal = if clone_flags & CLONE_THREAD != 0 {
                -1
            } else {
                (*(*current).group_leader).exit_signal
            };
        } else {
            (*task).real_parent = current;
            (*task).parent_exec_id = (*current).self_exec_id;
            (*task).exit_signal = (*args).exit_signal;
        }
        bindings::rust_helper_task_fork_klp_copy(task);
        bindings::rust_helper_task_fork_sched_core_fork(task);
        bindings::rust_helper_task_fork_lock_sighand(current);
        bindings::rust_helper_task_fork_rv_task(task);
        bindings::rust_helper_task_fork_rseq(task, clone_flags);
    }
    let mut error = 0;
    // SAFETY: The PID namespace state is protected by tasklist_lock.
    if unsafe { !bindings::rust_helper_task_fork_pid_namespace_active(pid) } {
        error = errno(bindings::ENOMEM);
    } else if
    // SAFETY: The current task remains live while both locks are held.
    unsafe { bindings::rust_helper_task_fork_fatal_signal_pending() } {
        error = errno(bindings::EINTR);
    }
    if error != 0 {
        // SAFETY: Both publication locks are held and no task is visible.
        unsafe {
            bindings::rust_helper_task_fork_cleanup_core(task);
            bindings::rust_helper_task_fork_unlock_sighand(current);
            bindings::rust_helper_task_fork_unlock_tasklist();
        }
        // SAFETY: Core scheduler state was released and both locks are
        // dropped, so cgroup and lower state remain to unwind.
        return unsafe {
            fail(
                task,
                Some(Stage::Cgroup),
                clone_flags,
                args,
                &mut delayed,
                pid,
                owns_pid,
                pidfile,
                pidfd,
                error,
            )
        };
    }

    // SAFETY: No later operation can fail. Both publication locks are held.
    unsafe {
        bindings::rust_helper_task_fork_copy_seccomp(task);
        if clone_flags & CLONE_NNP != 0 {
            bindings::rust_helper_task_fork_set_no_new_privs(task);
        }
        bindings::rust_helper_task_fork_init_pid_links(task);

        if (*task).pid != 0 {
            bindings::rust_helper_task_fork_ptrace_init(
                task,
                clone_flags & CLONE_PTRACE != 0 || trace != 0,
            );
            bindings::rust_helper_task_fork_init_task_pid(task, PIDTYPE_PID, pid);

            if bindings::rust_helper_task_fork_thread_group_leader(task) {
                bindings::rust_helper_task_fork_init_task_pid(task, PIDTYPE_TGID, pid);
                bindings::rust_helper_task_fork_init_task_pid(
                    task,
                    PIDTYPE_PGID,
                    bindings::rust_helper_task_fork_task_pgrp(current),
                );
                bindings::rust_helper_task_fork_init_task_pid(
                    task,
                    PIDTYPE_SID,
                    bindings::rust_helper_task_fork_task_session(current),
                );

                if bindings::rust_helper_task_fork_is_child_reaper(pid) {
                    bindings::rust_helper_task_fork_set_child_reaper(pid, task);
                }
                (*(*task).signal).shared_pending.signal = delayed.signal;
                (*(*task).signal).tty = bindings::rust_helper_task_fork_get_parent_tty();
                let parent_signal = bindings::rust_helper_task_fork_real_parent_signal(task);
                (*(*task).signal).has_child_subreaper =
                    (*parent_signal).has_child_subreaper || (*parent_signal).is_child_subreaper;
                if clone_flags & CLONE_AUTOREAP != 0 {
                    (*(*task).signal).set_autoreap(1);
                }

                bindings::rust_helper_task_fork_add_child(task);
                bindings::rust_helper_task_fork_add_task(task);
                bindings::rust_helper_task_fork_attach_pid(task, PIDTYPE_TGID);
                bindings::rust_helper_task_fork_attach_pid(task, PIDTYPE_PGID);
                bindings::rust_helper_task_fork_attach_pid(task, PIDTYPE_SID);
                bindings::rust_helper_task_fork_inc_process_count();
            } else {
                bindings::rust_helper_task_fork_inc_thread_counts((*current).signal);
                bindings::rust_helper_task_fork_join_group_stop(task);
                bindings::rust_helper_task_fork_add_thread(task);
            }
            bindings::rust_helper_task_fork_attach_pid(task, PIDTYPE_PID);
            bindings::rust_helper_task_fork_inc_nr_threads();
        }

        bindings::rust_helper_task_fork_inc_total_forks();
        bindings::rust_helper_task_fork_del_delayed_locked(&mut delayed);
        bindings::rust_helper_task_fork_unlock_sighand(current);
        bindings::rust_helper_task_fork_update_syscall_tracepoint(task);
        bindings::rust_helper_task_fork_unlock_tasklist();
    }

    if !pidfile.is_null() {
        // SAFETY: The reserved pidfd now publishes the prepared file.
        unsafe { bindings::rust_helper_task_fork_fd_install(pidfd, pidfile) };
    }

    // SAFETY: The task is published and belongs to the caller.
    unsafe {
        bindings::rust_helper_task_fork_proc_connector(task);
        bindings::cgroup_post_fork(task, args);
        bindings::sched_post_fork(task);
        bindings::rust_helper_task_fork_perf_fork(task);
        bindings::rust_helper_task_fork_trace_newtask(task, clone_flags);
        bindings::rust_helper_task_fork_uprobe_copy(task, clone_flags);
        bindings::rust_helper_task_fork_user_events(task, clone_flags);
        bindings::rust_helper_task_fork_copy_oom_score_adj(clone_flags, task);
    }

    record_complete();
    task
}

/// Creates a new process without starting it.
///
/// # Safety
///
/// The caller must uphold the requirements of the C `copy_process()` entry.
#[export]
unsafe extern "C" fn copy_process(
    pid: *mut Pid,
    trace: c_int,
    node: c_int,
    args: *mut KernelCloneArgs,
) -> *mut Task {
    // SAFETY: The caller upholds the function requirements.
    unsafe { copy_task(pid, trace, node, args) }
}
