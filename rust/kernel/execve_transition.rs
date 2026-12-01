// SPDX-License-Identifier: GPL-2.0

//! Native exec transition.
//!
//! Rust owns the point-of-no-return sequence, commit order, error handling,
//! and rollback selection for `begin_new_exec()`. C retains credential,
//! namespace, address-space, signal, file-table, security, tracing, and
//! architecture primitives.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Binprm = bindings::linux_binprm;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Credentials = 1,
    PrepareTrace = 2,
    Point = 3,
    Thread = 4,
    Timers = 5,
    Fs = 6,
    Files = 7,
    CloseExec = 8,
    ExeFile = 9,
    Dump = 10,
    Account = 11,
    Map = 12,
    Namespaces = 13,
    Sighand = 14,
    Flags = 15,
    Personality = 16,
    Secure = 17,
    Dumpability = 18,
    Comm = 19,
    Signals = 20,
    Ucounts = 21,
    SecurityCommit = 22,
    CredCommit = 23,
    Monitor = 24,
    SecurityCommitted = 25,
    Execfd = 26,
    Complete = 27,
    OutUnlock = 28,
    Failure = 29,
}

#[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
const STAGE_COUNT: usize = 30;

#[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(0);

fn record(stage: Stage) {
    #[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(not(CONFIG_EXECVE_TRANSITION_KUNIT_TEST))]
    let _ = stage;
}

fn fail_requested(stage: Stage) -> bool {
    #[cfg(not(CONFIG_EXECVE_TRANSITION_KUNIT_TEST))]
    let _ = stage;

    #[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
    {
        NEXT_FAILURE
            .compare_exchange(stage as u32, 0, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
    }

    #[cfg(not(CONFIG_EXECVE_TRANSITION_KUNIT_TEST))]
    false
}

fn failure() -> c_int {
    record(Stage::Failure);
    -(bindings::ENOMEM as c_int)
}

/// Resets the native transition counters.
#[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_transition_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(0, Ordering::Relaxed);
}

/// Returns one native transition stage counter.
#[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_transition_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Requests one test-only failure after the selected transition stage.
#[cfg(CONFIG_EXECVE_TRANSITION_KUNIT_TEST)]
#[export]
extern "C" fn rust_execve_transition_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Releases the exec locks after a post-map failure.
///
/// # Safety
///
/// `bprm` must be live and the caller must hold `exec_update_lock`.
unsafe fn out_unlock(bprm: *mut Binprm, error: c_int) -> c_int {
    record(Stage::OutUnlock);
    // SAFETY: The transition reached the post-map lock boundary.
    let cred_present = unsafe { bindings::rust_helper_execve_transition_has_cred(bprm) };
    // SAFETY: The caller holds this write lock after a successful map.
    unsafe { bindings::rust_helper_execve_transition_unlock_exec_update() };
    if !cred_present {
        // SAFETY: Credentials were committed, so the caller owns the guard.
        unsafe { bindings::rust_helper_execve_transition_unlock_cred_guard() };
    }
    error
}

/// Runs the irreversible exec transition.
///
/// # Safety
///
/// `bprm` must describe the current task's live exec request. The caller must
/// hold `cred_guard_mutex` and satisfy the `begin_new_exec()` contract.
unsafe fn transition(bprm: *mut Binprm) -> c_int {
    record(Stage::Entry);

    // SAFETY: The loader status is immutable before the point of no return.
    if unsafe { bindings::rust_helper_execve_transition_has_loader(bprm) } {
        return -(bindings::ENOEXEC as c_int);
    }

    // SAFETY: The caller owns the staged credentials in this bprm.
    let mut error = unsafe { bindings::rust_helper_execve_transition_bprm_creds_from_file(bprm) };
    if error != 0 {
        record(Stage::Failure);
        return error;
    }
    record(Stage::Credentials);
    if fail_requested(Stage::Credentials) {
        return failure();
    }

    // SAFETY: The current task is still unchanged before the tracepoint.
    unsafe { bindings::rust_helper_execve_transition_trace_prepare_exec(bprm) };
    record(Stage::PrepareTrace);

    // SAFETY: Later transition errors are now fatal to the caller.
    unsafe { bindings::rust_helper_execve_transition_mark_point_of_no_return(bprm) };
    record(Stage::Point);

    // SAFETY: io_uring task work belongs to the current task.
    unsafe { bindings::rust_helper_execve_transition_cancel_io_uring() };

    // SAFETY: The caller is the current execing thread.
    error = unsafe { bindings::rust_helper_execve_transition_de_thread() };
    if error != 0 {
        record(Stage::Failure);
        return error;
    }
    record(Stage::Thread);

    // SAFETY: The current task owns its POSIX CPU timers.
    unsafe { bindings::rust_helper_execve_transition_posix_timers() };
    record(Stage::Timers);

    // SAFETY: This clears the current task's exec-in-progress marker.
    unsafe { bindings::rust_helper_execve_transition_clear_fs_in_exec() };
    record(Stage::Fs);

    // SAFETY: The current task can replace its file table.
    error = unsafe { bindings::rust_helper_execve_transition_unshare_files() };
    if error != 0 {
        record(Stage::Failure);
        return error;
    }
    record(Stage::Files);
    if fail_requested(Stage::Files) {
        return failure();
    }

    // SAFETY: The file table is private and owned by the current task.
    unsafe { bindings::rust_helper_execve_transition_close_on_exec() };
    record(Stage::CloseExec);

    // SAFETY: The staged mm and exec file are live before mm publication.
    let identity = unsafe { bindings::rust_helper_execve_transition_identity_file(bprm) };
    // SAFETY: The identity file belongs to this bprm.
    let mm = unsafe { bindings::rust_helper_execve_transition_bprm_mm(bprm) };
    // SAFETY: The staged mm is unpublished and the identity file is live.
    error = unsafe { bindings::rust_helper_execve_transition_set_mm_exe_file(mm, identity) };
    if error != 0 {
        record(Stage::Failure);
        return error;
    }
    record(Stage::ExeFile);
    if fail_requested(Stage::ExeFile) {
        return failure();
    }

    // SAFETY: The main executable is live for this bprm.
    let file = unsafe { bindings::rust_helper_execve_transition_bprm_file(bprm) };
    // SAFETY: would_dump updates the staged exec policy.
    unsafe { bindings::rust_helper_execve_transition_would_dump(bprm, file) };
    // SAFETY: The execfd bit and executable are stable before publication.
    if unsafe { bindings::rust_helper_execve_transition_have_execfd(bprm) } {
        // SAFETY: An execfd request keeps bprm->executable live.
        let executable = unsafe { bindings::rust_helper_execve_transition_bprm_executable(bprm) };
        // SAFETY: would_dump updates the staged exec policy.
        unsafe { bindings::rust_helper_execve_transition_would_dump(bprm, executable) };
    }
    record(Stage::Dump);

    // SAFETY: Argument accounting belongs to the staged mm.
    unsafe { bindings::rust_helper_execve_transition_account_args(bprm) };
    record(Stage::Account);

    // SAFETY: The staged mm is installed by this transition.
    error = unsafe { bindings::rust_helper_execve_transition_exec_mmap(bprm) };
    if error != 0 {
        record(Stage::Failure);
        return error;
    }
    // SAFETY: exec_mmap consumes the staged mm ownership.
    unsafe { bindings::rust_helper_execve_transition_clear_bprm_mm(bprm) };
    record(Stage::Map);
    if fail_requested(Stage::Map) {
        // SAFETY: The staged mm is published and the exec locks are held.
        return unsafe { out_unlock(bprm, failure()) };
    }

    // SAFETY: Namespace publication operates on the current task.
    error = unsafe { bindings::rust_helper_execve_transition_exec_task_namespaces() };
    if error != 0 {
        record(Stage::Failure);
        // SAFETY: The staged mm is published and the exec locks are held.
        return unsafe { out_unlock(bprm, error) };
    }
    record(Stage::Namespaces);

    // SAFETY: Signal-handler state can now become private.
    error = unsafe { bindings::rust_helper_execve_transition_unshare_sighand() };
    if error != 0 {
        record(Stage::Failure);
        // SAFETY: The staged mm is published and the exec locks are held.
        return unsafe { out_unlock(bprm, error) };
    }
    record(Stage::Sighand);

    // SAFETY: The current task owns these transition flags.
    unsafe { bindings::rust_helper_execve_transition_clear_task_flags() };
    record(Stage::Flags);

    // SAFETY: Architecture thread state belongs to the current task.
    unsafe { bindings::rust_helper_execve_transition_flush_thread() };
    // SAFETY: The personality mask is staged in this bprm.
    let per_clear = unsafe { bindings::rust_helper_execve_transition_per_clear(bprm) };
    // SAFETY: The current task owns its personality.
    unsafe { bindings::rust_helper_execve_transition_clear_personality(per_clear) };
    record(Stage::Personality);

    // SAFETY: This clears thread-local syscall dispatch state.
    unsafe { bindings::rust_helper_execve_transition_clear_syscall_dispatch() };

    // SAFETY: Secure-exec status is immutable before credentials commit.
    if unsafe { bindings::rust_helper_execve_transition_secureexec(bprm) } {
        // SAFETY: A secure exec hides the previous parent-death signal.
        unsafe { bindings::rust_helper_execve_transition_clear_pdeath_signal() };
        // SAFETY: Stack rlimit policy is staged in this bprm.
        let limit = unsafe { bindings::rust_helper_execve_transition_rlim_stack(bprm) };
        // SAFETY: Signal-stack state belongs to the current task.
        let maximum = unsafe { bindings::rust_helper_execve_transition_stack_limit() };
        if limit > maximum {
            // SAFETY: The staged rlimit is private to this exec request.
            unsafe { bindings::rust_helper_execve_transition_set_rlim_stack(bprm, maximum) };
        }
        record(Stage::Secure);
    }

    // SAFETY: Alternate signal-stack state belongs to the current task.
    unsafe { bindings::rust_helper_execve_transition_clear_sas() };

    // SAFETY: The interp flags are immutable before credentials commit.
    let force_nondump = unsafe { bindings::rust_helper_execve_transition_enforce_nondump(bprm) };
    // SAFETY: Credential ids are stable through the commit below.
    let ids_match = unsafe { bindings::rust_helper_execve_transition_ids_match() };
    let dumpable = if force_nondump || !ids_match {
        // SAFETY: The global sysctl supplies the configured secure value.
        unsafe { bindings::rust_helper_execve_transition_suid_dumpable() }
    } else {
        bindings::task_dumpable_TASK_DUMPABLE_OWNER as c_int
    };
    // SAFETY: The dumpability value is one of the task exec states.
    unsafe { bindings::rust_helper_execve_transition_set_dumpable(dumpable) };
    record(Stage::Dumpability);

    // SAFETY: Perf-event exec accounting belongs to the current task.
    unsafe { bindings::rust_helper_execve_transition_perf_event_exec() };

    // SAFETY: The dentry-based comm policy is immutable before commit.
    if unsafe { bindings::rust_helper_execve_transition_comm_from_dentry(bprm) } {
        // SAFETY: The identity file is live through this transition.
        let comm_file = unsafe { bindings::rust_helper_execve_transition_comm_file(bprm) };
        // SAFETY: The identity file supplies a live dentry name.
        unsafe { bindings::rust_helper_execve_transition_set_comm_from_dentry(comm_file) };
    } else {
        // SAFETY: The bprm filename is live through this transition.
        unsafe { bindings::rust_helper_execve_transition_set_comm_from_filename(bprm) };
    }
    record(Stage::Comm);

    // SAFETY: The task publishes a new exec identity.
    unsafe { bindings::rust_helper_execve_transition_increment_self_exec_id() };
    // SAFETY: The current task owns its signal-handler table.
    unsafe { bindings::rust_helper_execve_transition_flush_signal_handlers() };
    record(Stage::Signals);

    // SAFETY: The staged credentials belong to this bprm.
    error = unsafe { bindings::rust_helper_execve_transition_set_cred_ucounts(bprm) };
    if error < 0 {
        record(Stage::Failure);
        // SAFETY: The staged mm is published and the exec locks are held.
        return unsafe { out_unlock(bprm, error) };
    }
    record(Stage::Ucounts);

    // SAFETY: Security consumes the committed credential decision.
    unsafe { bindings::rust_helper_execve_transition_security_committing(bprm) };
    record(Stage::SecurityCommit);

    // SAFETY: This commits the staged credentials and clears bprm ownership.
    unsafe { bindings::rust_helper_execve_transition_commit_creds(bprm) };
    record(Stage::CredCommit);

    // SAFETY: The committed exec state belongs to the current task.
    let dumpable = unsafe { bindings::rust_helper_execve_transition_task_dumpable() };
    if dumpable != bindings::task_dumpable_TASK_DUMPABLE_OWNER as c_int {
        // SAFETY: Monitoring is disabled after a privilege-changing exec.
        unsafe { bindings::rust_helper_execve_transition_perf_event_exit() };
        record(Stage::Monitor);
    }

    // SAFETY: Security observes only committed credentials here.
    unsafe { bindings::rust_helper_execve_transition_security_committed(bprm) };
    record(Stage::SecurityCommitted);

    // SAFETY: The execfd bit and executable ownership are stable.
    if unsafe { bindings::rust_helper_execve_transition_have_execfd(bprm) } {
        // SAFETY: The transition takes ownership of the executable file.
        let executable = unsafe { bindings::rust_helper_execve_transition_take_executable(bprm) };
        // SAFETY: The mm exe-file now owns the write-denial reference.
        unsafe { bindings::rust_helper_execve_transition_allow_write_access(executable) };
        // SAFETY: FD_ADD takes the file reference on success.
        error = unsafe { bindings::rust_helper_execve_transition_install_execfd(executable) };
        if error < 0 {
            // SAFETY: A failed FD_ADD does not consume the file reference.
            unsafe { bindings::rust_helper_execve_transition_fput(executable) };
            // SAFETY: The staged mm is published and the exec locks are held.
            return unsafe { out_unlock(bprm, error) };
        }
        // SAFETY: The new descriptor belongs to this exec result.
        unsafe { bindings::rust_helper_execve_transition_set_execfd(bprm, error) };
        record(Stage::Execfd);
    }

    record(Stage::Complete);
    if fail_requested(Stage::Complete) {
        // SAFETY: The staged mm is published and the exec locks are held.
        return unsafe { out_unlock(bprm, failure()) };
    }
    0
}

/// Defines the production exec transition entry.
///
/// # Safety
///
/// `bprm` must satisfy the kernel `begin_new_exec()` contract.
#[export]
unsafe extern "C" fn begin_new_exec(bprm: *mut Binprm) -> c_int {
    // SAFETY: The caller upholds the entry contract.
    unsafe { transition(bprm) }
}
