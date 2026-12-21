// SPDX-License-Identifier: GPL-2.0-only

//! Native namespace unshare and setns state.
//!
//! Rust directly defines high-level unshare resource preparation and commit,
//! setns target validation, namespace installation ordering, the point of
//! no return, cleanup, and failure recovery. C retains the shared process
//! and namespace layouts, syscall and fd ABI shells, reference and allocation
//! primitives, task and RCU locking, capability and ptrace checks, namespace
//! copy and install callbacks, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Cred = bindings::cred;
type Files = bindings::files_struct;
type File = bindings::file;
type Fs = bindings::fs_struct;
type NsCommon = bindings::ns_common;
type NsProxy = bindings::nsproxy;
type Nsset = bindings::nsset;
type Pid = bindings::pid;
type PidNamespace = bindings::pid_namespace;
type UserNamespace = bindings::user_namespace;

const CLONE_NEWNS: u64 = bindings::CLONE_NEWNS as u64;
const CLONE_NEWUSER: u64 = bindings::CLONE_NEWUSER as u64;
const CLONE_SIGHAND: u64 = bindings::CLONE_SIGHAND as u64;
const CLONE_THREAD: u64 = bindings::CLONE_THREAD as u64;
const CLONE_VM: u64 = bindings::CLONE_VM as u64;
const CLONE_FS: u64 = bindings::CLONE_FS as u64;
const CLONE_SYSVSEM: u64 = bindings::CLONE_SYSVSEM as u64;
const CLONE_NEWIPC: u64 = bindings::CLONE_NEWIPC as u64;
const CLONE_NEWUTS: u64 = bindings::CLONE_NEWUTS as u64;
const CLONE_NEWPID: u64 = bindings::CLONE_NEWPID as u64;
const CLONE_NEWCGROUP: u64 = bindings::CLONE_NEWCGROUP as u64;
const CLONE_NEWNET: u64 = bindings::CLONE_NEWNET as u64;
const CLONE_NEWTIME: u64 = bindings::CLONE_NEWTIME as u64;
const UNSHARE_EMPTY_MNTNS: u64 = bindings::UNSHARE_EMPTY_MNTNS as u64;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    SetnsEntry = 0,
    SetnsFile = 1,
    SetnsFlags = 2,
    SetnsPrepareProxy = 3,
    SetnsPrepareCred = 4,
    SetnsPrepareFs = 5,
    SetnsValidateTarget = 6,
    SetnsValidateNs = 7,
    SetnsCommitCred = 8,
    SetnsCommitFs = 9,
    SetnsCommitIpc = 10,
    SetnsCommitTime = 11,
    SetnsCommitProxy = 12,
    SetnsCleanup = 13,
    UnshareEntry = 14,
    UnshareFlags = 15,
    UnshareFs = 16,
    UnshareFd = 17,
    UnshareUserNs = 18,
    UnshareNsproxy = 19,
    UnshareUcounts = 20,
    UnshareCommitSem = 21,
    UnshareCommitIpc = 22,
    UnshareCommitFs = 23,
    UnshareCommitProxy = 24,
    UnshareCommitFd = 25,
    UnshareCommitCred = 26,
    UnshareComplete = 27,
    UnshareCleanup = 28,
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 29;
#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn injected_failure() -> c_int {
    #[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

fn is_error<T>(value: *const T) -> bool {
    // SAFETY: The helper classifies only the pointer value.
    unsafe { bindings::rust_helper_nsproxy_is_err(value.cast()) }
}

fn ptr_error<T>(value: *const T) -> c_int {
    // SAFETY: This is called only after `is_error()` accepted the pointer.
    unsafe { bindings::rust_helper_nsproxy_ptr_err(value.cast()) as c_int }
}

/// Releases any unshare resources that still have an owner.
///
/// # Safety
///
/// Each non-NULL pointer must be an unpublished allocation owned by the
/// caller. The caller must not use the released pointers afterward.
unsafe fn cleanup_unshare(
    new_fs: *mut Fs,
    new_fd: *mut Files,
    new_cred: *mut Cred,
    new_nsproxy: *mut NsProxy,
) {
    // SAFETY: Each non-NULL pointer is an unpublished allocation owned by the
    // unshare operation. The reverse acquisition order is used for unwind.
    unsafe {
        if !new_nsproxy.is_null() {
            bindings::nsproxy_free(new_nsproxy);
        }
        if !new_cred.is_null() {
            bindings::rust_helper_unshare_put_cred(new_cred);
        }
        if !new_fd.is_null() {
            bindings::rust_helper_unshare_put_files(new_fd);
        }
        if !new_fs.is_null() {
            bindings::rust_helper_unshare_free_fs(new_fs);
        }
    }
}

/// Performs the namespace-related portion of unshare after the syscall ABI
/// shell has entered the kernel.
///
/// # Safety
///
/// The entry point must run in the current task context.
#[export]
unsafe extern "C" fn ksys_unshare(unshare_flags: c_ulong) -> c_int {
    record(Stage::UnshareEntry);
    if fail_requested(Stage::UnshareEntry) {
        return injected_failure();
    }

    let mut flags = unshare_flags as u64;
    if flags & CLONE_NEWUSER != 0 {
        flags |= CLONE_THREAD | CLONE_FS;
    }
    if flags & CLONE_VM != 0 {
        flags |= CLONE_SIGHAND;
    }
    if flags & CLONE_SIGHAND != 0 {
        flags |= CLONE_THREAD;
    }
    if flags & UNSHARE_EMPTY_MNTNS != 0 {
        flags |= CLONE_NEWNS;
    }
    if flags & CLONE_NEWNS != 0 {
        flags |= CLONE_FS;
    }

    // SAFETY: The current task owns the filesystem state under review.
    unsafe { bindings::rust_helper_unshare_check_fs_state(flags as c_ulong) };

    record(Stage::UnshareFlags);
    if fail_requested(Stage::UnshareFlags) {
        return injected_failure();
    }
    // SAFETY: Flag validation uses only the requested value and current task.
    let mut error = unsafe { bindings::rust_helper_unshare_check_flags(flags as c_ulong) };
    if error != 0 {
        return error;
    }

    let mut new_fs: *mut Fs = ptr::null_mut();
    let mut new_fd: *mut Files = ptr::null_mut();
    let mut new_cred: *mut Cred = ptr::null_mut();
    let mut new_nsproxy: *mut NsProxy = ptr::null_mut();
    let do_sysvsem = flags & (CLONE_NEWIPC | CLONE_SYSVSEM) != 0;

    record(Stage::UnshareFs);
    if fail_requested(Stage::UnshareFs) {
        return injected_failure();
    }
    // SAFETY: The output starts NULL and the current filesystem state is live.
    error = unsafe { bindings::rust_helper_unshare_prepare_fs(flags as c_ulong, &mut new_fs) };
    if error != 0 {
        return error;
    }

    record(Stage::UnshareFd);
    if fail_requested(Stage::UnshareFd) {
        error = injected_failure();
        // SAFETY: The failed stage leaves only the filesystem copy owned here.
        unsafe { cleanup_unshare(new_fs, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) };
        return error;
    }
    // SAFETY: The output starts NULL and the current file table is live.
    error = unsafe { bindings::rust_helper_unshare_prepare_fd(flags as c_ulong, &mut new_fd) };
    if error != 0 {
        // SAFETY: The filesystem copy is the only acquired resource.
        unsafe { cleanup_unshare(new_fs, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) };
        return error;
    }

    record(Stage::UnshareUserNs);
    if fail_requested(Stage::UnshareUserNs) {
        error = injected_failure();
        // SAFETY: The failed stage leaves the filesystem and file table owned.
        unsafe { cleanup_unshare(new_fs, new_fd, ptr::null_mut(), ptr::null_mut()) };
        return error;
    }
    // SAFETY: The output starts NULL and the current task is live.
    error = unsafe { bindings::unshare_userns(flags as c_ulong, &mut new_cred) };
    if error != 0 {
        // SAFETY: The filesystem and file-table copies are owned here.
        unsafe { cleanup_unshare(new_fs, new_fd, ptr::null_mut(), ptr::null_mut()) };
        return error;
    }

    record(Stage::UnshareNsproxy);
    if fail_requested(Stage::UnshareNsproxy) {
        error = injected_failure();
        // SAFETY: The failed stage leaves the filesystem, file table, and
        // credential owned here.
        unsafe { cleanup_unshare(new_fs, new_fd, new_cred, ptr::null_mut()) };
        return error;
    }
    // SAFETY: The output starts NULL. The credential or current task supplies
    // the destination user namespace.
    error = unsafe {
        bindings::unshare_nsproxy_namespaces(flags as usize, &mut new_nsproxy, new_cred, new_fs)
    };
    if error != 0 {
        // SAFETY: The namespace proxy output is not owned on this error path.
        unsafe { cleanup_unshare(new_fs, new_fd, new_cred, ptr::null_mut()) };
        return error;
    }

    if !new_cred.is_null() {
        record(Stage::UnshareUcounts);
        if fail_requested(Stage::UnshareUcounts) {
            error = injected_failure();
            // SAFETY: Preparation succeeded and every resource has an owner.
            unsafe { cleanup_unshare(new_fs, new_fd, new_cred, new_nsproxy) };
            return error;
        }
        // SAFETY: The uncommitted credential owns the new user namespace.
        error = unsafe { bindings::rust_helper_unshare_set_cred_ucounts(new_cred) };
        if error != 0 {
            // SAFETY: Preparation succeeded and every resource has an owner.
            unsafe { cleanup_unshare(new_fs, new_fd, new_cred, new_nsproxy) };
            return error;
        }
    }

    // SAFETY: The current task is live for the complete commit sequence.
    let current = unsafe { bindings::rust_helper_unshare_current() };
    if do_sysvsem
        || !new_fs.is_null()
        || !new_fd.is_null()
        || !new_cred.is_null()
        || !new_nsproxy.is_null()
    {
        if do_sysvsem {
            record(Stage::UnshareCommitSem);
            // SAFETY: This mirrors the original CLONE_SYSVSEM exit operation.
            unsafe { bindings::rust_helper_unshare_exit_sem(current) };
        }
        if flags & CLONE_NEWIPC != 0 {
            record(Stage::UnshareCommitIpc);
            // SAFETY: The old IPC namespace state remains valid until switch.
            unsafe {
                bindings::rust_helper_unshare_exit_shm(current);
                bindings::rust_helper_unshare_init_shm(current);
            }
        }
        if !new_fs.is_null() {
            record(Stage::UnshareCommitFs);
            // SAFETY: The prepared filesystem becomes current and its old
            // value is returned for final release.
            new_fs = unsafe { bindings::rust_helper_unshare_switch_fs(new_fs) };
        }
        if !new_nsproxy.is_null() {
            record(Stage::UnshareCommitProxy);
            // SAFETY: The prepared proxy is complete and becomes task state.
            unsafe { bindings::switch_task_namespaces(current, new_nsproxy) };
            new_nsproxy = ptr::null_mut();
        }
        if !new_fd.is_null() {
            record(Stage::UnshareCommitFd);
            // SAFETY: The helper swaps under the task lock and returns the old
            // table through this Rust-owned pointer.
            unsafe { bindings::rust_helper_unshare_switch_files(current, &mut new_fd) };
        }
        if !new_cred.is_null() {
            record(Stage::UnshareCommitCred);
            // SAFETY: The credential becomes task state on commit.
            unsafe { bindings::rust_helper_unshare_commit_creds(new_cred) };
            new_cred = ptr::null_mut();
        }
    }

    record(Stage::UnshareComplete);
    // SAFETY: The task remains live through namespace notification.
    unsafe { bindings::rust_helper_unshare_perf_event_namespaces(current) };

    record(Stage::UnshareCleanup);
    // SAFETY: Namespace, credential, and file-table ownership moved to the
    // task. Filesystem and old file-table pointers now own detached objects.
    unsafe { cleanup_unshare(new_fs, new_fd, new_cred, new_nsproxy) };
    0
}

/// Validates a setns flag set against the namespace types built in this
/// kernel.
///
/// # Safety
///
/// This entry point has no additional preconditions.
#[export]
unsafe extern "C" fn check_setns_flags(flags: c_ulong) -> c_int {
    let requested = flags as u64;
    // SAFETY: The helper returns the complete namespace flag mask.
    let all = unsafe { bindings::rust_helper_setns_all_flags() } as u64;
    // SAFETY: The helper returns the compile-time supported namespace mask.
    let supported = unsafe { bindings::rust_helper_setns_supported_flags() } as u64;

    if requested == 0 || requested & !all != 0 || requested & !supported != 0 {
        -(bindings::EINVAL as c_int)
    } else {
        0
    }
}

/// Releases all prepared setns resources that still have an owner in the
/// namespace set.
///
/// # Safety
///
/// `nsset` must be initialized by `prepare_nsset()` or the C ABI shell.
#[export]
unsafe extern "C" fn put_nsset(nsset: *mut Nsset) {
    record(Stage::SetnsCleanup);
    // SAFETY: The set is initialized for this transaction.
    let flags = u64::from(unsafe { bindings::rust_helper_setns_flags(nsset) });
    // SAFETY: Fields are read only for the duration of this owned transaction.
    unsafe {
        if flags & CLONE_NEWUSER != 0 {
            let cred = bindings::rust_helper_setns_cred(nsset);
            if !cred.is_null() {
                bindings::rust_helper_setns_put_cred(cred);
            }
            bindings::rust_helper_setns_set_cred(nsset, ptr::null());
        }

        let fs = bindings::rust_helper_setns_fs(nsset);
        if !fs.is_null() && flags & CLONE_NEWNS != 0 && flags != CLONE_NEWNS {
            bindings::rust_helper_setns_free_fs(fs);
            bindings::rust_helper_setns_set_fs(nsset, ptr::null_mut());
        }

        let proxy = bindings::rust_helper_setns_proxy(nsset);
        if !proxy.is_null() {
            bindings::nsproxy_free(proxy);
            bindings::rust_helper_setns_set_proxy(nsset, ptr::null_mut());
        }
    }
}

/// Prepares the temporary namespace set used by setns.
///
/// # Safety
///
/// `nsset` must point to writable storage for one namespace-set transaction.
#[export]
unsafe extern "C" fn prepare_nsset(flags: c_uint, nsset: *mut Nsset) -> c_int {
    let flags64 = u64::from(flags);
    // SAFETY: The caller supplied writable transaction storage.
    unsafe { bindings::rust_helper_setns_init_nsset(nsset) };
    // SAFETY: Set flags before the first allocation so every unwind can
    // identify the credential ownership rule.
    unsafe { bindings::rust_helper_setns_set_flags(nsset, flags) };

    record(Stage::SetnsPrepareProxy);
    if fail_requested(Stage::SetnsPrepareProxy) {
        return injected_failure();
    }
    // SAFETY: Current task and namespace owners are live for this operation.
    let proxy = unsafe {
        bindings::create_new_namespaces(
            0,
            bindings::rust_helper_nsproxy_current(),
            bindings::rust_helper_nsproxy_current_user_ns(),
            bindings::rust_helper_nsproxy_current_fs(),
        )
    };
    if proxy.is_null() || is_error(proxy) {
        return if proxy.is_null() {
            -(bindings::ENOMEM as c_int)
        } else {
            ptr_error(proxy)
        };
    }
    // SAFETY: The proxy is complete and owned by the namespace set.
    unsafe { bindings::rust_helper_setns_set_proxy(nsset, proxy) };

    record(Stage::SetnsPrepareCred);
    if fail_requested(Stage::SetnsPrepareCred) {
        // SAFETY: Only the prepared proxy is owned at this stage.
        unsafe { put_nsset(nsset) };
        return injected_failure();
    }
    // SAFETY: A new user namespace requires an uncommitted credential;
    // otherwise the current credential is borrowed until commit.
    let cred = unsafe {
        if flags64 & CLONE_NEWUSER != 0 {
            bindings::rust_helper_setns_prepare_creds()
        } else {
            bindings::rust_helper_setns_current_cred()
        }
    };
    if cred.is_null() {
        // SAFETY: Only the proxy has an owned reference.
        unsafe { put_nsset(nsset) };
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The credential is live for the transaction.
    unsafe { bindings::rust_helper_setns_set_cred(nsset, cred) };

    record(Stage::SetnsPrepareFs);
    if fail_requested(Stage::SetnsPrepareFs) {
        // SAFETY: The prepared proxy and credential are owned by the set.
        unsafe { put_nsset(nsset) };
        return injected_failure();
    }
    if flags64 == CLONE_NEWNS {
        // SAFETY: A mount-only setns borrows the current filesystem state.
        unsafe {
            bindings::rust_helper_setns_set_fs(nsset, bindings::rust_helper_setns_current_fs())
        };
    } else if flags64 & CLONE_NEWNS != 0 {
        // SAFETY: The current filesystem state remains live through the copy.
        let fs = unsafe {
            bindings::rust_helper_setns_copy_fs(bindings::rust_helper_setns_current_fs())
        };
        if fs.is_null() {
            // SAFETY: The credential and proxy are owned by the set.
            unsafe { put_nsset(nsset) };
            return -(bindings::ENOMEM as c_int);
        }
        // SAFETY: The copied filesystem is owned by the namespace set.
        unsafe { bindings::rust_helper_setns_set_fs(nsset, fs) };
    }

    0
}

fn install_namespace(nsset: *mut Nsset, ns: *mut NsCommon) -> c_int {
    if ns.is_null() {
        return -(bindings::EINVAL as c_int);
    }
    record(Stage::SetnsValidateNs);
    if fail_requested(Stage::SetnsValidateNs) {
        return injected_failure();
    }
    // SAFETY: The common namespace and transaction remain live.
    unsafe { bindings::rust_helper_setns_install(nsset, ns) }
}

/// Validates all requested namespace installations against a target PID.
///
/// # Safety
///
/// `pid` must remain live for the complete target snapshot.
#[export]
unsafe extern "C" fn validate_nsset(nsset: *mut Nsset, pid: *mut Pid) -> c_int {
    record(Stage::SetnsValidateTarget);
    if fail_requested(Stage::SetnsValidateTarget) {
        return injected_failure();
    }
    // SAFETY: The set contains the transaction flags and prepared objects.
    let flags = u64::from(unsafe { bindings::rust_helper_setns_flags(nsset) });
    let mut pid_ns: *mut PidNamespace = ptr::null_mut();
    let mut user_ns: *mut UserNamespace = ptr::null_mut();
    let mut result = 0;

    // SAFETY: The target PID is RCU-protected by these helpers.
    unsafe { bindings::rust_helper_setns_rcu_read_lock() };
    // SAFETY: The PID reference remains live for the lookup.
    let target = unsafe { bindings::rust_helper_setns_pid_task(pid) };
    if target.is_null() {
        result = -(bindings::ESRCH as c_int);
        // SAFETY: The RCU read section remains active on this return path.
        unsafe { bindings::rust_helper_setns_rcu_read_unlock() };
        return result;
    }
    // SAFETY: The target task remains RCU-stable through the access check.
    if !unsafe { bindings::rust_helper_setns_ptrace_may_access(target) } {
        result = -(bindings::EPERM as c_int);
        // SAFETY: The RCU read section remains active on this return path.
        unsafe { bindings::rust_helper_setns_rcu_read_unlock() };
        return result;
    }
    // SAFETY: The helper takes the task lock and returns a held proxy.
    let proxy = unsafe { bindings::rust_helper_setns_get_target_proxy(target) };
    if proxy.is_null() {
        result = -(bindings::ESRCH as c_int);
        // SAFETY: The RCU read section remains active on this return path.
        unsafe { bindings::rust_helper_setns_rcu_read_unlock() };
        return result;
    }
    if flags & CLONE_NEWPID != 0 {
        // SAFETY: The target remains RCU-stable and the helper holds the PID
        // namespace reference it returns.
        pid_ns = unsafe { bindings::rust_helper_setns_get_target_pid_ns(target) };
        if pid_ns.is_null() {
            result = -(bindings::ESRCH as c_int);
        }
    }
    if result == 0 && flags & CLONE_NEWUSER != 0 {
        // SAFETY: The target credential remains RCU-stable.
        user_ns = unsafe { bindings::rust_helper_setns_get_target_user_ns(target) };
    }
    // SAFETY: All target references that outlive RCU were acquired above.
    unsafe { bindings::rust_helper_setns_rcu_read_unlock() };

    if result == 0 && flags & CLONE_NEWUSER != 0 {
        // SAFETY: The target user namespace reference was acquired under RCU.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_user_common(user_ns)
        });
    }
    if result == 0 && flags & CLONE_NEWNS != 0 {
        // SAFETY: The target proxy remains live until validation cleanup.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_mnt_common(bindings::rust_helper_nsproxy_mnt(proxy))
        });
    }
    if result == 0 && flags & CLONE_NEWUTS != 0 {
        // SAFETY: The target proxy remains live until validation cleanup.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_uts_common(bindings::rust_helper_nsproxy_uts(proxy))
        });
    }
    if result == 0 && flags & CLONE_NEWIPC != 0 {
        // SAFETY: The target proxy remains live until validation cleanup.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_ipc_common(bindings::rust_helper_nsproxy_ipc(proxy))
        });
    }
    if result == 0 && flags & CLONE_NEWPID != 0 {
        // SAFETY: The target PID namespace reference remains live here.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_pid_common(pid_ns)
        });
    }
    if result == 0 && flags & CLONE_NEWCGROUP != 0 {
        // SAFETY: The target proxy remains live until validation cleanup.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_cgroup_common(bindings::rust_helper_nsproxy_cgroup(proxy))
        });
    }
    if result == 0 && flags & CLONE_NEWNET != 0 {
        // SAFETY: The target proxy remains live until validation cleanup.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_net_common(bindings::rust_helper_nsproxy_net(proxy))
        });
    }
    if result == 0 && flags & CLONE_NEWTIME != 0 {
        // SAFETY: The target proxy remains live until validation cleanup.
        result = install_namespace(nsset, unsafe {
            bindings::rust_helper_setns_time_common(bindings::rust_helper_nsproxy_time(proxy))
        });
    }

    // SAFETY: All validation references are held until this common cleanup.
    unsafe {
        if !pid_ns.is_null() {
            #[cfg(CONFIG_PID_NS)]
            bindings::put_pid_ns(pid_ns);
            #[cfg(not(CONFIG_PID_NS))]
            let _ = pid_ns;
        }
        if !proxy.is_null() {
            bindings::rust_helper_nsproxy_put(proxy);
        }
        if !user_ns.is_null() {
            bindings::rust_helper_setns_put_user_ns(user_ns);
        }
    }
    result
}

/// Commits a validated namespace set at the point of no return.
///
/// # Safety
///
/// All requested namespace installations must have succeeded and `nsset`
/// must remain owned by the caller.
#[export]
unsafe extern "C" fn commit_nsset(nsset: *mut Nsset) {
    // SAFETY: The set completed validation and the current task is live.
    let flags = u64::from(unsafe { bindings::rust_helper_setns_flags(nsset) });
    // SAFETY: The current task is live through the complete commit sequence.
    let current = unsafe { bindings::rust_helper_setns_current() };

    if flags & CLONE_NEWUSER != 0 {
        record(Stage::SetnsCommitCred);
        // SAFETY: The set owns the prepared credential until it is committed.
        let cred = unsafe { bindings::rust_helper_setns_cred(nsset) };
        // SAFETY: Credential ownership transfers to the task on commit.
        unsafe {
            bindings::rust_helper_setns_commit_creds(cred);
            bindings::rust_helper_setns_set_cred(nsset, ptr::null());
        }
    }

    if flags & CLONE_NEWNS != 0 && flags != CLONE_NEWNS {
        record(Stage::SetnsCommitFs);
        // SAFETY: The set owns the prepared filesystem copy until cleanup.
        let fs = unsafe { bindings::rust_helper_setns_fs(nsset) };
        // SAFETY: The current filesystem state is live and the temporary copy
        // owns the selected root and working directory.
        unsafe {
            bindings::rust_helper_setns_set_fs_root(bindings::rust_helper_nsproxy_current_fs(), fs);
            bindings::rust_helper_setns_set_fs_pwd(bindings::rust_helper_nsproxy_current_fs(), fs);
        }
    }

    if flags & CLONE_NEWIPC != 0 {
        record(Stage::SetnsCommitIpc);
        // SAFETY: The old IPC namespace is active until the proxy switch.
        unsafe { bindings::rust_helper_setns_exit_sem(current) };
    }

    if flags & CLONE_NEWTIME != 0 {
        record(Stage::SetnsCommitTime);
        // SAFETY: The set owns the prepared proxy until the final switch.
        let proxy = unsafe { bindings::rust_helper_setns_proxy(nsset) };
        // SAFETY: The prepared proxy owns a live time namespace.
        unsafe {
            bindings::rust_helper_setns_timens_commit(
                current,
                bindings::rust_helper_nsproxy_time(proxy),
            )
        };
    }

    record(Stage::SetnsCommitProxy);
    // SAFETY: The set owns the validated proxy until the final switch.
    let proxy = unsafe { bindings::rust_helper_setns_proxy(nsset) };
    // SAFETY: The proxy becomes task state and the set no longer owns it.
    unsafe {
        bindings::switch_task_namespaces(current, proxy);
        bindings::rust_helper_setns_set_proxy(nsset, ptr::null_mut());
    }
}

/// Applies a setns request to a namespace or pidfd file.
///
/// # Safety
///
/// The caller must hold one live file reference for the duration of the call.
#[export]
unsafe extern "C" fn ksys_setns(file: *mut File, requested_flags: c_int) -> c_int {
    record(Stage::SetnsEntry);
    if fail_requested(Stage::SetnsEntry) {
        return injected_failure();
    }

    let mut nsset = MaybeUninit::<Nsset>::uninit();
    let nsset = nsset.as_mut_ptr();
    let mut ns: *mut NsCommon = ptr::null_mut();
    let mut pid: *mut Pid = ptr::null_mut();
    let mut flags = requested_flags;

    record(Stage::SetnsFile);
    if fail_requested(Stage::SetnsFile) {
        return injected_failure();
    }
    // SAFETY: The caller supplied a live file and output storage.
    let kind = unsafe { bindings::rust_helper_setns_file_kind(file, &mut ns, &mut pid) };
    if kind == bindings::RUST_SETNS_FILE_PROC_NS as c_int {
        // SAFETY: A proc namespace file supplied its common namespace.
        if flags != 0 && unsafe { bindings::rust_helper_setns_ns_type(ns) } != flags as u32 {
            return -(bindings::EINVAL as c_int);
        }
        // SAFETY: The common namespace remains live through the file reference.
        flags = unsafe { bindings::rust_helper_setns_ns_type(ns) } as c_int;
    } else if kind == bindings::RUST_SETNS_FILE_PIDFD as c_int {
        record(Stage::SetnsFlags);
        if fail_requested(Stage::SetnsFlags) {
            return injected_failure();
        }
        // SAFETY: The flag validator has no pointer preconditions.
        let error = unsafe { check_setns_flags(flags as c_ulong) };
        if error != 0 {
            return error;
        }
    } else {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The namespace set uses caller-owned stack storage.
    let error = unsafe { prepare_nsset(flags as c_uint, nsset) };
    if error != 0 {
        return error;
    }

    let error = if kind == bindings::RUST_SETNS_FILE_PROC_NS as c_int {
        install_namespace(nsset, ns)
    } else {
        // SAFETY: The pidfd supplied a live PID reference.
        unsafe { validate_nsset(nsset, pid) }
    };
    if error == 0 {
        // SAFETY: Validation succeeded, so this is the normal commit path.
        unsafe { commit_nsset(nsset) };
        // SAFETY: The current task remains live through notification.
        unsafe {
            bindings::rust_helper_setns_perf_event_namespaces(bindings::rust_helper_setns_current())
        };
    }

    // SAFETY: Remaining members are either borrowed or still transaction-owned.
    unsafe { put_nsset(nsset) };
    error
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_unshare_setns_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_unshare_setns_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Acquire))
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_unshare_setns_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_unshare_setns_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_unshare_setns_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        0 => Stage::SetnsEntry,
        1 => Stage::SetnsFile,
        2 => Stage::SetnsFlags,
        3 => Stage::SetnsPrepareProxy,
        4 => Stage::SetnsPrepareCred,
        5 => Stage::SetnsPrepareFs,
        6 => Stage::SetnsValidateTarget,
        7 => Stage::SetnsValidateNs,
        8 => Stage::SetnsCommitCred,
        9 => Stage::SetnsCommitFs,
        10 => Stage::SetnsCommitIpc,
        11 => Stage::SetnsCommitTime,
        12 => Stage::SetnsCommitProxy,
        13 => Stage::SetnsCleanup,
        14 => Stage::UnshareEntry,
        15 => Stage::UnshareFlags,
        16 => Stage::UnshareFs,
        17 => Stage::UnshareFd,
        18 => Stage::UnshareUserNs,
        19 => Stage::UnshareNsproxy,
        20 => Stage::UnshareUcounts,
        21 => Stage::UnshareCommitSem,
        22 => Stage::UnshareCommitIpc,
        23 => Stage::UnshareCommitFs,
        24 => Stage::UnshareCommitProxy,
        25 => Stage::UnshareCommitFd,
        26 => Stage::UnshareCommitCred,
        27 => Stage::UnshareComplete,
        28 => Stage::UnshareCleanup,
        _ => return -(bindings::EINVAL as c_int),
    };

    record(stage);
    if fail_requested(stage) {
        injected_failure()
    } else {
        0
    }
}

#[cfg(CONFIG_UNSHARE_SETNS_STATE_KUNIT_TEST)]
const _: () = {
    assert!(Stage::UnshareCleanup as u32 + 1 == STAGE_COUNT as u32);
};
