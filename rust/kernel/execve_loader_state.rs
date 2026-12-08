// SPDX-License-Identifier: GPL-2.0-only

//! Native executable-loader state.
//!
//! Rust directly defines the user and kernel executable entries, commit
//! admission, and the interpreter retry loop. C retains bprm allocation,
//! argument copying, credentials, security, address-space replacement,
//! binary-format callbacks, tracing, and scheduler primitives.

use crate::bindings;
use core::ffi::{c_int, c_void};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Binprm = bindings::linux_binprm;
type Filename = bindings::filename;

const MAX_ARG_STRINGS: c_int = bindings::MAX_ARG_STRINGS as c_int;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Stage {
    Entry = 0,
    Nproc = 1,
    AllocBprm = 2,
    CountArgs = 3,
    StackLimit = 4,
    CopyFilename = 5,
    CopyEnv = 6,
    CopyArgv = 7,
    EmptyArg = 8,
    KernelEntry = 9,
    KernelFilename = 10,
    KernelCount = 11,
    KernelCopy = 12,
    CommitEntry = 13,
    PrepareCreds = 14,
    Unsafe = 15,
    MmCidBefore = 16,
    Security = 17,
    CheckOnly = 18,
    BinaryEntry = 19,
    Success = 20,
    Failure = 21,
    LoaderEntry = 22,
    CapturePids = 23,
    Search = 24,
    Interpreter = 25,
    Rotate = 26,
    Execfd = 27,
    Audit = 28,
    Trace = 29,
    Ptrace = 30,
    Connector = 31,
    Complete = 32,
}

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 33;
#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() -> c_int {
    record(Stage::Failure);
    #[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

fn ptr_error<T>(value: *mut T) -> c_int {
    // SAFETY: Only call this after `IS_ERR()` accepted the pointer.
    unsafe { bindings::PTR_ERR(value.cast()) as c_int }
}

/// Fills a user executable request.
///
/// # Safety
///
/// `bprm` must be live and owned by this request. The argument vectors must
/// satisfy the native or compat user-pointer contract.
unsafe fn fill_user_bprm(
    bprm: *mut Binprm,
    argv: *const c_void,
    envp: *const c_void,
    is_compat: bool,
) -> c_int {
    record(Stage::CountArgs);
    if fail_requested(Stage::CountArgs) {
        return failure();
    }

    // SAFETY: User arg vectors belong to this exec request.
    let mut ret = unsafe {
        bindings::rust_helper_execve_loader_count_user_args(is_compat, argv, MAX_ARG_STRINGS)
    };
    if ret < 0 {
        return ret;
    }
    // SAFETY: The argument count is nonnegative and the bprm is live.
    unsafe { bindings::rust_helper_execve_loader_set_arg_count(bprm, ret) };

    // SAFETY: User arg vectors belong to this exec request.
    ret = unsafe {
        bindings::rust_helper_execve_loader_count_user_args(is_compat, envp, MAX_ARG_STRINGS)
    };
    if ret < 0 {
        return ret;
    }
    let envc = ret;
    // SAFETY: The argument count is nonnegative and the bprm is live.
    unsafe { bindings::rust_helper_execve_loader_set_env_count(bprm, ret) };

    record(Stage::StackLimit);
    // SAFETY: Counts and the staged executable are initialized.
    ret = unsafe { bindings::rust_helper_execve_loader_stack_limits(bprm) };
    if ret < 0 {
        return ret;
    }

    record(Stage::CopyFilename);
    // SAFETY: The bprm and its filename are live.
    ret = unsafe { bindings::rust_helper_execve_loader_copy_filename(bprm) };
    if ret < 0 {
        return ret;
    }
    // SAFETY: The filename occupies the first argument string.
    unsafe { bindings::rust_helper_execve_loader_mark_exec_start(bprm) };

    record(Stage::CopyEnv);
    // SAFETY: The user vector is null or valid for the counted entries.
    ret =
        unsafe { bindings::rust_helper_execve_loader_copy_user_args(is_compat, envc, envp, bprm) };
    if ret < 0 {
        return ret;
    }

    record(Stage::CopyArgv);
    // SAFETY: The user vector is null or valid for the counted entries.
    ret = unsafe {
        bindings::rust_helper_execve_loader_copy_user_args(
            is_compat,
            bindings::rust_helper_execve_loader_get_arg_count(bprm),
            argv,
            bprm,
        )
    };
    if ret < 0 {
        return ret;
    }

    // SAFETY: The bprm fields are initialized.
    if unsafe { bindings::rust_helper_execve_loader_get_arg_count(bprm) } == 0 {
        record(Stage::EmptyArg);
        // SAFETY: The empty string is copied into the existing argument area.
        ret = unsafe { bindings::rust_helper_execve_loader_copy_empty_arg(bprm) };
        if ret < 0 {
            return ret;
        }
        // SAFETY: One empty argument was added.
        unsafe { bindings::rust_helper_execve_loader_set_arg_count(bprm, 1) };
        // SAFETY: The diagnostic reads the live current task and bprm.
        unsafe { bindings::rust_helper_execve_loader_warn_null_argv(bprm) };
    }

    // SAFETY: The bprm is fully initialized for the commit transition.
    unsafe { bprm_execve(bprm) }
}

/// Executes a user-space executable request.
///
/// # Safety
///
/// `filename` must belong to the current exec request. The argument vectors
/// must satisfy the native or compat user-pointer contract.
#[export]
unsafe extern "C" fn do_execveat_common(
    fd: c_int,
    filename: *mut Filename,
    argv: *const c_void,
    envp: *const c_void,
    is_compat: bool,
    flags: c_int,
) -> c_int {
    record(Stage::Entry);

    // SAFETY: This reads only current task state.
    if unsafe { bindings::rust_helper_execve_loader_has_nproc_exceeded() }
        // SAFETY: The limit query reads current credentials and rlimit.
        && unsafe { bindings::rust_helper_execve_loader_nproc_rlimit_exceeded() }
    {
        record(Stage::Nproc);
        return -(bindings::EAGAIN as c_int);
    }

    // SAFETY: The task is below or no longer bound by the NPROC check.
    unsafe { bindings::rust_helper_execve_loader_clear_nproc_exceeded() };

    record(Stage::AllocBprm);
    if fail_requested(Stage::AllocBprm) {
        return failure();
    }

    // SAFETY: The filename belongs to this call and fd/flags obey exec rules.
    let bprm = unsafe { bindings::rust_helper_execve_loader_bprm_alloc(fd, filename, flags) };
    // SAFETY: The allocator returns an encoded error or a live bprm.
    if unsafe { bindings::IS_ERR(bprm.cast()) } {
        return ptr_error(bprm);
    }

    // SAFETY: The bprm remains owned until the cleanup below.
    let ret = unsafe { fill_user_bprm(bprm, argv, envp, is_compat) };
    // SAFETY: The exec request released or transferred every nested resource.
    unsafe { bindings::rust_helper_execve_loader_bprm_free(bprm) };
    ret
}

/// Fills an in-kernel executable request.
///
/// # Safety
///
/// `bprm` must be live and owned by this request. The string arrays must be
/// live kernel pointers terminated by a null entry.
unsafe fn fill_kernel_bprm(
    bprm: *mut Binprm,
    argv: *const *const u8,
    envp: *const *const u8,
) -> c_int {
    record(Stage::KernelCount);

    // SAFETY: The kernel vector is null or terminated by a null pointer.
    let argc = unsafe { bindings::rust_helper_execve_loader_count_kernel_args(argv) };
    if argc == 0 {
        // SAFETY: The helper emits the original diagnostic.
        unsafe { bindings::rust_helper_execve_loader_warn_empty_kernel_argv() };
        return -(bindings::EINVAL as c_int);
    }
    if argc < 0 {
        return argc;
    }
    // SAFETY: The kernel argument count is positive and the bprm is live.
    unsafe { bindings::rust_helper_execve_loader_set_arg_count(bprm, argc) };

    // SAFETY: The kernel vector is null or terminated by a null pointer.
    let envc = unsafe { bindings::rust_helper_execve_loader_count_kernel_args(envp) };
    if envc < 0 {
        return envc;
    }
    // SAFETY: The environment count is nonnegative and the bprm is live.
    unsafe { bindings::rust_helper_execve_loader_set_env_count(bprm, envc) };

    record(Stage::StackLimit);
    // SAFETY: Counts and the staged executable are initialized.
    let mut ret = unsafe { bindings::rust_helper_execve_loader_stack_limits(bprm) };
    if ret < 0 {
        return ret;
    }

    record(Stage::CopyFilename);
    // SAFETY: The bprm and its filename are live.
    ret = unsafe { bindings::rust_helper_execve_loader_copy_filename(bprm) };
    if ret < 0 {
        return ret;
    }
    // SAFETY: The filename occupies the first argument string.
    unsafe { bindings::rust_helper_execve_loader_mark_exec_start(bprm) };

    record(Stage::KernelCopy);
    // SAFETY: Kernel environment strings match the counted entries.
    ret = unsafe { bindings::rust_helper_execve_loader_copy_kernel_args(envc, envp, bprm) };
    if ret < 0 {
        return ret;
    }
    // SAFETY: Kernel argument strings match the counted entries.
    ret = unsafe { bindings::rust_helper_execve_loader_copy_kernel_args(argc, argv, bprm) };
    if ret < 0 {
        return ret;
    }

    // SAFETY: The bprm is fully initialized for the commit transition.
    unsafe { bprm_execve(bprm) }
}

/// Executes an in-kernel executable request.
///
/// # Safety
///
/// The string arrays must be live kernel pointers terminated by a null entry.
#[export]
unsafe extern "C" fn kernel_execve(
    kernel_filename: *const u8,
    argv: *const *const u8,
    envp: *const *const u8,
) -> c_int {
    record(Stage::KernelEntry);
    // SAFETY: This reads only current task state.
    if unsafe { bindings::rust_helper_execve_loader_has_kthread_flag() } {
        // SAFETY: The helper emits the original warning.
        unsafe { bindings::rust_helper_execve_loader_warn_kthread_exec() };
        return -(bindings::EINVAL as c_int);
    }

    record(Stage::KernelFilename);
    // SAFETY: The kernel-filename string is live and terminated.
    let filename = unsafe { bindings::rust_helper_execve_loader_filename_alloc(kernel_filename) };
    // SAFETY: The allocator returns an encoded error or a live filename.
    if unsafe { bindings::IS_ERR(filename.cast()) } {
        return ptr_error(filename);
    }

    // SAFETY: The filename belongs to this call.
    let bprm =
        unsafe { bindings::rust_helper_execve_loader_bprm_alloc(bindings::AT_FDCWD, filename, 0) };
    // SAFETY: The allocator returns an encoded error or a live bprm.
    if unsafe { bindings::IS_ERR(bprm.cast()) } {
        let ret = ptr_error(bprm);
        // SAFETY: No bprm owns the filename on this path.
        unsafe { bindings::rust_helper_execve_loader_filename_free(filename) };
        return ret;
    }

    // SAFETY: The bprm and filename remain owned until cleanup below.
    let ret = unsafe { fill_kernel_bprm(bprm, argv, envp) };
    // SAFETY: The exec request released or transferred every nested resource.
    unsafe { bindings::rust_helper_execve_loader_bprm_free(bprm) };
    // SAFETY: The filename belongs to this entry and is no longer needed.
    unsafe { bindings::rust_helper_execve_loader_filename_free(filename) };
    ret
}

/// Completes a failed or check-only commit transition.
///
/// # Safety
///
/// `bprm` must remain live and the before-execve section must have run for
/// the current task.
unsafe fn commit_out(bprm: *mut Binprm, retval: c_int) -> c_int {
    // SAFETY: The bprm remains live through the failure path.
    if unsafe { bindings::rust_helper_execve_loader_point_of_no_return(bprm) }
        // SAFETY: This reads only current signal state.
        && unsafe { !bindings::rust_helper_execve_loader_fatal_signal_pending() }
    {
        // SAFETY: A failed post-commit exec must never return to user mode.
        unsafe { bindings::rust_helper_execve_loader_force_sigsegv() };
    }

    // SAFETY: The before-execve section always reaches the matching completion.
    unsafe { bindings::rust_helper_execve_loader_mm_cid_after() };
    // SAFETY: Any pending restartable sequence state must be refreshed.
    unsafe { bindings::rust_helper_execve_loader_rseq_force_update() };
    // SAFETY: This clears the exec-in-progress marker.
    unsafe { bindings::rust_helper_execve_loader_set_in_execve(false) };
    record(Stage::Failure);
    retval
}

/// Commits an initialized executable request.
///
/// # Safety
///
/// `bprm` must describe the current task's live exec request and the caller
/// must satisfy the original `bprm_execve()` contract.
#[export]
unsafe extern "C" fn bprm_execve(bprm: *mut Binprm) -> c_int {
    record(Stage::CommitEntry);
    if fail_requested(Stage::CommitEntry) {
        return failure();
    }

    // SAFETY: The bprm is live and not yet committed.
    let mut retval = unsafe { bindings::rust_helper_execve_loader_prepare_creds(bprm) };
    if retval != 0 {
        return retval;
    }
    record(Stage::PrepareCreds);

    // SAFETY: Credentials now belong to the staged exec.
    unsafe { bindings::rust_helper_execve_loader_check_unsafe(bprm) };
    record(Stage::Unsafe);
    // SAFETY: The exec-in-progress marker belongs to the current task.
    unsafe { bindings::rust_helper_execve_loader_set_in_execve(true) };
    // SAFETY: This updates current task's MM CID state.
    unsafe { bindings::rust_helper_execve_loader_mm_cid_before() };
    record(Stage::MmCidBefore);
    // SAFETY: Scheduler exec accounting applies to the current task.
    unsafe { bindings::rust_helper_execve_loader_sched_exec() };

    // SAFETY: The staged credentials are ready for the final binary security
    // decision.
    retval = unsafe { bindings::rust_helper_execve_loader_security_creds(bprm) };
    record(Stage::Security);
    if retval != 0 {
        // SAFETY: The security decision follows the before-execve section.
        return unsafe { commit_out(bprm, retval) };
    }
    if fail_requested(Stage::Security) {
        // SAFETY: The security decision follows the before-execve section.
        return unsafe { commit_out(bprm, failure()) };
    }
    // SAFETY: The request mode is stable after the security decision.
    if unsafe { bindings::rust_helper_execve_loader_is_check(bprm) } {
        record(Stage::CheckOnly);
        // SAFETY: Check-only mode follows the before-execve section.
        return unsafe { commit_out(bprm, retval) };
    }

    record(Stage::BinaryEntry);
    // SAFETY: The loader loop owns the initialized bprm.
    retval = unsafe { exec_binprm(bprm) };
    if retval < 0 {
        // SAFETY: Binary dispatch follows the before-execve section.
        return unsafe { commit_out(bprm, retval) };
    }

    record(Stage::Success);
    // SAFETY: The exec transition completed and the current task is stable.
    unsafe { bindings::rust_helper_execve_loader_mm_cid_after() };
    // SAFETY: Restartable-sequence state belongs to the current task.
    unsafe { bindings::rust_helper_execve_loader_rseq_execve() };
    // SAFETY: This clears the exec-in-progress marker.
    unsafe { bindings::rust_helper_execve_loader_set_in_execve(false) };
    // SAFETY: User events observe the completed exec.
    unsafe { bindings::rust_helper_execve_loader_user_events_execve() };
    // SAFETY: Accounting applies to the current task.
    unsafe { bindings::rust_helper_execve_loader_acct_update_integrals() };
    // SAFETY: NUMA policy belongs to the replaced address space.
    unsafe { bindings::rust_helper_execve_loader_task_numa_free() };
    record(Stage::Complete);
    0
}

/// Selects and activates one binary-format handler chain.
///
/// # Safety
///
/// `bprm` must be live and ready for binary-format dispatch.
#[export]
unsafe extern "C" fn exec_binprm(bprm: *mut Binprm) -> c_int {
    record(Stage::LoaderEntry);
    if fail_requested(Stage::LoaderEntry) {
        return failure();
    }

    let mut old_pid = MaybeUninit::<bindings::pid_t>::uninit();
    let mut old_vpid = MaybeUninit::<bindings::pid_t>::uninit();
    // SAFETY: Both output slots remain live for this call.
    unsafe {
        bindings::rust_helper_execve_loader_capture_old_pids(
            old_pid.as_mut_ptr(),
            old_vpid.as_mut_ptr(),
        )
    };
    // SAFETY: The helper initialized both PID values.
    let (old_pid, old_vpid) = unsafe { (old_pid.assume_init(), old_vpid.assume_init()) };
    record(Stage::CapturePids);

    let mut depth = 0;
    loop {
        if depth > 5 {
            record(Stage::Failure);
            return -(bindings::ELOOP as c_int);
        }

        record(Stage::Search);
        // SAFETY: The bprm is live and the handler owns its temporary state.
        let ret = unsafe { bindings::rust_helper_execve_loader_search_handler(bprm) };
        if ret < 0 {
            record(Stage::Failure);
            return ret;
        }

        // SAFETY: The handler may have selected an interpreter.
        if unsafe { !bindings::rust_helper_execve_loader_has_interpreter(bprm) } {
            break;
        }
        record(Stage::Interpreter);

        // SAFETY: A substituted loader belongs to the replaced file.
        unsafe { bindings::rust_helper_execve_loader_drop_loader(bprm) };
        // SAFETY: The current file is live and ownership moves to `exec`.
        let exec = unsafe { bindings::rust_helper_execve_loader_take_file(bprm) };
        // SAFETY: The interpreter is live and ownership moves to the bprm.
        let interpreter = unsafe { bindings::rust_helper_execve_loader_take_interpreter(bprm) };
        // SAFETY: The selected interpreter becomes the next input file.
        unsafe { bindings::rust_helper_execve_loader_set_file(bprm, interpreter) };
        record(Stage::Rotate);

        // SAFETY: Execfd mode and the executable slot are stable here.
        if unsafe { bindings::rust_helper_execve_loader_have_execfd(bprm) } {
            record(Stage::Execfd);
            // SAFETY: The executable slot is stable during interpreter rotation.
            if unsafe { !bindings::rust_helper_execve_loader_get_executable(bprm).is_null() } {
                // SAFETY: The replaced file still owns its open-exec reference.
                unsafe { bindings::rust_helper_execve_loader_close_execat(exec) };
                record(Stage::Failure);
                return -(bindings::ENOEXEC as c_int);
            }
            // SAFETY: Execfd keeps the replaced file for handover.
            unsafe { bindings::rust_helper_execve_loader_set_executable(bprm, exec) };
        } else {
            // SAFETY: No execfd handover retains the replaced file.
            unsafe { bindings::rust_helper_execve_loader_close_execat(exec) };
        }

        depth += 1;
    }

    record(Stage::Audit);
    // SAFETY: The final binary is ready for audit.
    unsafe { bindings::rust_helper_execve_loader_audit_bprm(bprm) };
    record(Stage::Trace);
    // SAFETY: The final binary and captured PID are live.
    unsafe { bindings::rust_helper_execve_loader_trace_process_exec(old_pid, bprm) };
    record(Stage::Ptrace);
    // SAFETY: The captured parent-visible PID remains valid.
    unsafe { bindings::rust_helper_execve_loader_ptrace_exec(old_vpid) };
    record(Stage::Connector);
    // SAFETY: The process connector observes the current completed exec.
    unsafe { bindings::rust_helper_execve_loader_proc_exec_connector() };
    0
}

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_loader_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_loader_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Acquire))
}

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_loader_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_loader_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_loader_state_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        0 => Stage::Entry,
        1 => Stage::Nproc,
        2 => Stage::AllocBprm,
        3 => Stage::CountArgs,
        13 => Stage::CommitEntry,
        17 => Stage::Security,
        22 => Stage::LoaderEntry,
        24 => Stage::Search,
        25 => Stage::Interpreter,
        27 => Stage::Execfd,
        28 => Stage::Audit,
        32 => Stage::Complete,
        _ => Stage::Failure,
    };

    record(stage);
    if !fail_requested(stage) {
        return 0;
    }

    record(Stage::Failure);
    #[cfg(CONFIG_EXECVE_LOADER_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    match stage {
        Stage::Entry | Stage::AllocBprm | Stage::CountArgs | Stage::CommitEntry => {
            -(bindings::ENOMEM as c_int)
        }
        Stage::Nproc => -(bindings::EAGAIN as c_int),
        _ => -(bindings::EIO as c_int),
    }
}

const _: () = {
    assert!(Stage::Complete as u32 + 1 == 33);
};
