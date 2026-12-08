// SPDX-License-Identifier: GPL-2.0-only

//! Native process-clone orchestration.
//!
//! Rust directly defines `kernel_clone()` and `clone3_args_valid()`. Rust owns
//! clone-flag promotion, conflict and signal validation, clone3 stack
//! normalization, ptrace event selection, task-construction admission, PID and
//! parent-TID publication, vfork setup and waiting, optional LRU registration,
//! and scheduler publication order.
//!
//! C retains the task and PID layouts, task construction, user-copy and
//! address-check operations, ptrace and tracepoint hooks, task locking, vfork
//! completion mechanics, scheduler publication, and the complete fallback.

use crate::bindings;
use core::ffi::c_int;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Completion = bindings::completion;
type KernelCloneArgs = bindings::kernel_clone_args;
type PidT = bindings::pid_t;

const CLONE_VM: u64 = bindings::CLONE_VM as u64;
const CLONE_SIGHAND: u64 = bindings::CLONE_SIGHAND as u64;
const CLONE_PIDFD: u64 = bindings::CLONE_PIDFD as u64;
const CLONE_VFORK: u64 = bindings::CLONE_VFORK as u64;
const CLONE_PARENT: u64 = bindings::CLONE_PARENT as u64;
const CLONE_THREAD: u64 = bindings::CLONE_THREAD as u64;
const CLONE_PARENT_SETTID: u64 = bindings::CLONE_PARENT_SETTID as u64;
const CLONE_DETACHED: u64 = bindings::CLONE_DETACHED as u64;
const CLONE_UNTRACED: u64 = bindings::CLONE_UNTRACED as u64;
const CLONE_NEWTIME: u64 = bindings::CLONE_NEWTIME as u64;
const CLONE_EMPTY_MNTNS: u64 = bindings::CLONE_EMPTY_MNTNS;
const CLONE_NEWNS: u64 = bindings::CLONE_NEWNS as u64;
const CLONE_LEGACY_FLAGS: u64 = bindings::CLONE_LEGACY_FLAGS as u64;
const CLONE_CLEAR_SIGHAND: u64 = bindings::CLONE_CLEAR_SIGHAND;
const CLONE_INTO_CGROUP: u64 = bindings::CLONE_INTO_CGROUP;
const CLONE_AUTOREAP: u64 = bindings::CLONE_AUTOREAP;
const CLONE_NNP: u64 = bindings::CLONE_NNP;
const CLONE_PIDFD_AUTOKILL: u64 = bindings::CLONE_PIDFD_AUTOKILL;
const CSIGNAL: u64 = bindings::CSIGNAL as u64;
const SIGCHLD: c_int = bindings::SIGCHLD as c_int;
const PTRACE_EVENT_FORK: c_int = bindings::PTRACE_EVENT_FORK as c_int;
const PTRACE_EVENT_VFORK: c_int = bindings::PTRACE_EVENT_VFORK as c_int;
const PTRACE_EVENT_CLONE: c_int = bindings::PTRACE_EVENT_CLONE as c_int;
const PTRACE_EVENT_VFORK_DONE: c_int = bindings::PTRACE_EVENT_VFORK_DONE as c_int;

const CLONE3_ALLOWED: u64 = CLONE_LEGACY_FLAGS
    | CLONE_CLEAR_SIGHAND
    | CLONE_INTO_CGROUP
    | CLONE_AUTOREAP
    | CLONE_NNP
    | CLONE_PIDFD_AUTOKILL
    | CLONE_EMPTY_MNTNS;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Stage {
    Entry = 0,
    Validate = 1,
    Construct = 2,
    TraceFork = 3,
    Pid = 4,
    ParentTid = 5,
    VforkSetup = 6,
    LruRegister = 7,
    Publish = 8,
    VforkWait = 9,
    Complete = 10,
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 11;
#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
static VALID_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
static INVALID_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record_stage(_stage: Stage) {
    #[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
    if let Some(count) = STAGE_COUNTS.get(_stage as usize) {
        count.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
fn requested_failure(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, 0, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST))]
fn requested_failure(_stage: Stage) -> bool {
    false
}

fn record_failure() {
    #[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

fn error(errno: u32) -> PidT {
    -(errno as c_int)
}

fn select_trace(clone_flags: u64, exit_signal: c_int) -> c_int {
    if clone_flags & CLONE_UNTRACED != 0 {
        return 0;
    }

    let trace = if clone_flags & CLONE_VFORK != 0 {
        PTRACE_EVENT_VFORK
    } else if exit_signal != SIGCHLD {
        PTRACE_EVENT_CLONE
    } else {
        PTRACE_EVENT_FORK
    };

    // SAFETY: `trace` is one of the valid ptrace event identifiers selected
    // above, and the current task has a stable ptrace state at this boundary.
    if unsafe { bindings::rust_helper_kernel_clone_ptrace_event_enabled(trace) } {
        trace
    } else {
        0
    }
}

fn stack_valid(args: *mut KernelCloneArgs) -> bool {
    // SAFETY: The production caller supplies a live argument structure.
    let (mut stack, stack_size) = unsafe { ((*args).stack, (*args).stack_size) };

    if stack == 0 {
        return stack_size == 0;
    }
    if stack_size == 0 {
        return false;
    }

    // SAFETY: This checks the user address range and does not access it.
    if unsafe { !bindings::rust_helper_kernel_clone_access_ok(stack, stack_size) } {
        return false;
    }

    // SAFETY: The caller supplies the live clone argument structure.
    if unsafe { !bindings::rust_helper_kernel_clone_stack_grows_up() } {
        stack = stack.wrapping_add(stack_size);
        // SAFETY: The caller supplies the live clone argument structure.
        unsafe { (*args).stack = stack };
    }
    true
}

/// Validates the extensible `clone3()` argument state.
///
/// # Safety
///
/// `args` must point to a live kernel clone-argument structure.
#[export]
unsafe extern "C" fn clone3_args_valid(args: *mut KernelCloneArgs) -> bool {
    if args.is_null() {
        #[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
        INVALID_COUNT.fetch_add(1, Ordering::Relaxed);
        return false;
    }

    // SAFETY: The caller supplies a live argument structure.
    let (flags, exit_signal) = unsafe { ((*args).flags, (*args).exit_signal) };
    let valid = flags & !CLONE3_ALLOWED == 0
        && flags & (CLONE_DETACHED | (CSIGNAL & !CLONE_NEWTIME)) == 0
        && flags & (CLONE_SIGHAND | CLONE_CLEAR_SIGHAND) != CLONE_SIGHAND | CLONE_CLEAR_SIGHAND
        && !(flags & (CLONE_THREAD | CLONE_PARENT) != 0 && exit_signal != 0)
        && stack_valid(args);

    #[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
    if valid {
        VALID_COUNT.fetch_add(1, Ordering::Relaxed);
    } else {
        INVALID_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    valid
}

/// Creates a new task and starts it.
///
/// # Safety
///
/// The caller must provide the same context and argument requirements as the
/// C `kernel_clone()` entry.
#[export]
unsafe extern "C" fn kernel_clone(args: *mut KernelCloneArgs) -> PidT {
    record_stage(Stage::Entry);
    record_stage(Stage::Validate);
    if args.is_null() {
        record_failure();
        return error(bindings::EINVAL);
    }
    if requested_failure(Stage::Validate) {
        record_failure();
        return error(bindings::EINVAL);
    }

    // SAFETY: The caller supplies a live argument structure.
    let mut clone_flags = unsafe { (*args).flags };
    if clone_flags & CLONE_EMPTY_MNTNS != 0 {
        clone_flags |= CLONE_NEWNS;
        // SAFETY: The argument structure remains owned by this call.
        unsafe { (*args).flags = clone_flags };
    }

    // SAFETY: The argument structure remains live for the complete call.
    if unsafe {
        clone_flags & CLONE_PIDFD != 0
            && clone_flags & CLONE_PARENT_SETTID != 0
            && (*args).pidfd == (*args).parent_tid
    } {
        record_failure();
        return error(bindings::EINVAL);
    }
    // SAFETY: The argument structure remains live for the complete call.
    if unsafe { !bindings::rust_helper_kernel_clone_valid_signal((*args).exit_signal) } {
        record_failure();
        return error(bindings::EINVAL);
    }

    // SAFETY: The argument structure remains live for the complete call.
    let exit_signal = unsafe { (*args).exit_signal };
    let trace = select_trace(clone_flags, exit_signal);

    record_stage(Stage::Construct);
    if requested_failure(Stage::Construct) {
        record_failure();
        return error(bindings::ENOMEM);
    }

    // SAFETY: The caller guarantees task-creation context and a valid
    // argument structure.
    let task = unsafe { bindings::rust_helper_kernel_clone_copy_process(trace, args) };
    // SAFETY: This preserves the original entropy hook placement after the
    // construction attempt.
    unsafe { bindings::rust_helper_kernel_clone_add_latent_entropy() };

    // SAFETY: `copy_process()` returns a task pointer or an encoded error.
    if unsafe { bindings::IS_ERR(task.cast()) } {
        record_failure();
        // SAFETY: IS_ERR() confirmed that the pointer is an encoded error.
        return unsafe { bindings::PTR_ERR(task.cast()) as PidT };
    }

    record_stage(Stage::TraceFork);
    // SAFETY: The task is fully constructed and not yet published.
    unsafe { bindings::rust_helper_kernel_clone_trace_process_fork(task) };

    record_stage(Stage::Pid);
    // SAFETY: The unpublished task owns a live PID link.
    let pid = unsafe { bindings::rust_helper_kernel_clone_get_task_pid(task) };
    // SAFETY: The PID was obtained with a reference for this unpublished task.
    let nr = unsafe { bindings::pid_vnr(pid) };

    if clone_flags & CLONE_PARENT_SETTID != 0 {
        record_stage(Stage::ParentTid);
        // SAFETY: The argument structure remains live. The original clone
        // contract ignores a failed parent-TID write.
        let _ = unsafe {
            bindings::rust_helper_kernel_clone_publish_parent_tid(nr, (*args).parent_tid)
        };
    }

    let mut vfork = MaybeUninit::<Completion>::uninit();
    let has_vfork = clone_flags & CLONE_VFORK != 0;
    if has_vfork {
        record_stage(Stage::VforkSetup);
        // SAFETY: `task` is unpublished, and `vfork` remains live until the
        // matching wait or task release below.
        unsafe { bindings::rust_helper_kernel_clone_prepare_vfork(task, vfork.as_mut_ptr()) };
    }

    if clone_flags & CLONE_VM == 0
        // SAFETY: This is a compile-time configuration query.
        && unsafe { bindings::rust_helper_kernel_clone_lru_gen_walks_mmu() }
    {
        record_stage(Stage::LruRegister);
        // SAFETY: The task is unpublished and owns its address space.
        unsafe { bindings::rust_helper_kernel_clone_lru_add_mm(task) };
    }

    record_stage(Stage::Publish);
    // SAFETY: `task` is fully constructed and has not been published.
    unsafe { bindings::wake_up_new_task(task) };

    if trace != 0 {
        // SAFETY: The PID remains referenced for this complete call.
        unsafe { bindings::rust_helper_kernel_clone_ptrace_event_pid(trace, pid) };
    }

    if has_vfork {
        record_stage(Stage::VforkWait);
        // SAFETY: The helper takes the task reference acquired during setup and
        // waits for the initialized on-stack completion.
        let killed = unsafe {
            bindings::rust_helper_kernel_clone_wait_for_vfork_done(task, vfork.as_mut_ptr())
        };
        if !killed {
            // SAFETY: The PID remains referenced for this complete call.
            unsafe {
                bindings::rust_helper_kernel_clone_ptrace_event_pid(PTRACE_EVENT_VFORK_DONE, pid)
            };
        }
    }

    // SAFETY: The PID reference acquired above is released here.
    unsafe { bindings::put_pid(pid) };
    record_stage(Stage::Complete);
    nr
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kernel_clone_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::SeqCst);
    }
    FAILURE_COUNT.store(0, Ordering::SeqCst);
    VALID_COUNT.store(0, Ordering::SeqCst);
    INVALID_COUNT.store(0, Ordering::SeqCst);
    NEXT_FAILURE.store(0, Ordering::SeqCst);
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kernel_clone_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::SeqCst))
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kernel_clone_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::SeqCst)
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kernel_clone_state_test_valid_count() -> u32 {
    VALID_COUNT.load(Ordering::SeqCst)
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kernel_clone_state_test_invalid_count() -> u32 {
    INVALID_COUNT.load(Ordering::SeqCst)
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kernel_clone_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kernel_clone_state_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        1 => Stage::Validate,
        2 => Stage::Construct,
        3 => Stage::TraceFork,
        4 => Stage::Pid,
        5 => Stage::ParentTid,
        6 => Stage::VforkSetup,
        7 => Stage::LruRegister,
        8 => Stage::Publish,
        9 => Stage::VforkWait,
        10 => Stage::Complete,
        _ => return error(bindings::EINVAL),
    };

    if !requested_failure(stage) {
        return 0;
    }

    record_stage(stage);
    record_failure();
    if stage == Stage::Validate {
        error(bindings::EINVAL)
    } else if stage == Stage::Construct {
        error(bindings::ENOMEM)
    } else {
        error(bindings::EIO)
    }
}

const _: () = {
    assert!(Stage::Complete as u32 + 1 == 11);
    assert!(CLONE_LEGACY_FLAGS == u32::MAX as u64);
};
