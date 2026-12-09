// SPDX-License-Identifier: GPL-2.0-only

//! Native user namespace lifecycle and ownership state.
//!
//! Rust directly defines user namespace creation, unshare credential
//! preparation, delayed work release, namespace-tree publication, and the
//! user namespace `proc_ns_operations` callbacks. Rust owns admission,
//! initialization order, failure unwind, recursive release, installation
//! validation, and owner ancestry selection.
//!
//! C retains the randomized user namespace and credential layouts, id-map
//! and ucount contents, locks, RCU, allocation, security and capability
//! callbacks, sysctl and key primitives, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Cred = bindings::cred;
type NsCommon = bindings::ns_common;
type Nsset = bindings::nsset;
type Parent = bindings::rust_userns_parent;
type Task = bindings::task_struct;
type Ucounts = bindings::ucounts;
type UserNamespace = bindings::user_namespace;
type Work = bindings::work_struct;

const LEVEL_MAX: c_int = 32;
const RLIM_INFINITY: c_ulong = c_ulong::MAX;
const CLONE_NEWUSER: c_ulong = bindings::CLONE_NEWUSER as c_ulong;

const RLIMIT_NPROC: c_uint = bindings::RLIMIT_NPROC as c_uint;
const RLIMIT_MSGQUEUE: c_uint = bindings::RLIMIT_MSGQUEUE as c_uint;
const RLIMIT_SIGPENDING: c_uint = bindings::RLIMIT_SIGPENDING as c_uint;
const RLIMIT_MEMLOCK: c_uint = bindings::RLIMIT_MEMLOCK as c_uint;

const UCOUNT_RLIMIT_NPROC: c_uint = bindings::UCOUNT_RLIMIT_NPROC as c_uint;
const UCOUNT_RLIMIT_MSGQUEUE: c_uint = bindings::UCOUNT_RLIMIT_MSGQUEUE as c_uint;
const UCOUNT_RLIMIT_SIGPENDING: c_uint = bindings::UCOUNT_RLIMIT_SIGPENDING as c_uint;
const UCOUNT_RLIMIT_MEMLOCK: c_uint = bindings::UCOUNT_RLIMIT_MEMLOCK as c_uint;

const SECUREBITS_DEFAULT: c_uint = bindings::SECUREBITS_DEFAULT as c_uint;
const SECURE_ALL_UNPRIVILEGED: c_uint = bindings::SECURE_ALL_UNPRIVILEGED as c_uint;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Entry = 0,
    Admission = 1,
    Quota = 2,
    Policy = 3,
    Allocate = 4,
    CommonInit = 5,
    Identity = 6,
    Limits = 7,
    Flags = 8,
    Keyrings = 9,
    Sysctls = 10,
    Credential = 11,
    Publish = 12,
    Complete = 13,
    ReleaseEntry = 14,
    ReleaseTree = 15,
    ReleaseMaps = 16,
    ReleaseOptional = 17,
    ReleaseCommon = 18,
    ReleaseRcu = 19,
    ReleaseQuota = 20,
    ReleaseParent = 21,
    Install = 22,
    Owner = 23,
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 24;
#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn injected_failure() -> c_int {
    #[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

fn snapshot(cred: *const Cred) -> Parent {
    let mut snapshot = MaybeUninit::<Parent>::uninit();
    // SAFETY: The credential is live and the helper initializes every field.
    unsafe { bindings::rust_helper_userns_parent_snapshot(cred, snapshot.as_mut_ptr()) };
    // SAFETY: The helper completed the output snapshot.
    unsafe { snapshot.assume_init() }
}

fn set_credential_namespace(cred: *mut Cred, ns: *mut UserNamespace) {
    // SAFETY: The credential is modifiable and the namespace reference is
    // transferred to it by the caller.
    let old_securebits = unsafe { bindings::rust_helper_userns_cred_securebits(cred) };
    let securebits = SECUREBITS_DEFAULT
        | old_securebits & (SECURE_ALL_UNPRIVILEGED | SECURE_ALL_UNPRIVILEGED << 1);

    // SAFETY: These helpers update consecutive credential layout fields. The
    // caller owns the uncommitted credential.
    unsafe {
        bindings::rust_helper_userns_set_cred_securebits(cred, securebits);
        bindings::rust_helper_userns_set_cred_capabilities(cred);
        bindings::rust_helper_userns_drop_request_key_auth(cred);
        bindings::rust_helper_userns_set_cred_user_ns(cred, ns);
    }
}

fn enforced_nproc_rlimit() -> c_ulong {
    // SAFETY: The helpers read the current task credential and namespace.
    let root = unsafe { bindings::rust_helper_userns_current_uid() == 0 };
    // SAFETY: The current task is live for the operation.
    let init_namespace = unsafe {
        bindings::rust_helper_userns_current_user_ns()
            == bindings::rust_helper_userns_init_user_ns()
    };
    if root && init_namespace {
        RLIM_INFINITY
    } else {
        // SAFETY: The rlimit type is a stable process ABI value.
        unsafe { bindings::rust_helper_userns_rlimit(RLIMIT_NPROC as c_int) as c_ulong }
    }
}

fn abort_creation(
    ns: *mut UserNamespace,
    ucounts: *mut Ucounts,
    common_initialized: bool,
    sysctls_active: bool,
) -> c_int {
    abort_creation_with_error(
        ns,
        ucounts,
        common_initialized,
        sysctls_active,
        -(bindings::ENOMEM as c_int),
    )
}

fn abort_creation_with_error(
    ns: *mut UserNamespace,
    ucounts: *mut Ucounts,
    common_initialized: bool,
    sysctls_active: bool,
    error: c_int,
) -> c_int {
    if !ns.is_null() {
        // SAFETY: The namespace reached the selected initialization stage.
        unsafe {
            if sysctls_active {
                bindings::rust_helper_userns_retire_sysctls(ns);
                bindings::rust_helper_userns_key_free(ns);
            } else {
                bindings::rust_helper_userns_put_persistent_register(ns);
            }
            if common_initialized {
                bindings::rust_helper_userns_free_common(ns);
            }
            bindings::rust_helper_userns_free_cache(ns);
        }
    }
    if !ucounts.is_null() {
        // SAFETY: Creation acquired one user namespace ucount reference.
        unsafe { bindings::rust_helper_userns_dec_user_namespaces(ucounts) };
    }
    error
}

fn abort_injected(
    ns: *mut UserNamespace,
    ucounts: *mut Ucounts,
    common_initialized: bool,
    sysctls_active: bool,
) -> c_int {
    let error = injected_failure();
    abort_creation_with_error(ns, ucounts, common_initialized, sysctls_active, error)
}

/// Creates a user namespace for an uncommitted credential.
///
/// # Safety
///
/// `cred` must be a live, uncommitted credential owned by the caller.
#[export]
unsafe extern "C" fn create_user_ns(cred: *mut Cred) -> c_int {
    record(Stage::Entry);
    if fail_requested(Stage::Entry) {
        return injected_failure();
    }

    record(Stage::Admission);
    if fail_requested(Stage::Admission) {
        return injected_failure();
    }
    let parent = snapshot(cred);
    if parent.level > LEVEL_MAX {
        return -(bindings::ENOSPC as c_int);
    }

    record(Stage::Quota);
    if fail_requested(Stage::Quota) {
        return injected_failure();
    }
    // SAFETY: The snapshot identifies the parent namespace and creator.
    let ucounts =
        unsafe { bindings::rust_helper_userns_inc_user_namespaces(parent.parent, parent.owner) };
    if ucounts.is_null() {
        return -(bindings::ENOSPC as c_int);
    }

    record(Stage::Policy);
    if fail_requested(Stage::Policy) {
        return abort_injected(ptr::null_mut(), ucounts, false, false);
    }
    // SAFETY: These checks use the live parent namespace and credential IDs.
    unsafe {
        if bindings::rust_helper_userns_current_chrooted() {
            return abort_creation_with_error(
                ptr::null_mut(),
                ucounts,
                false,
                false,
                -(bindings::EPERM as c_int),
            );
        }
        if !bindings::rust_helper_userns_kuid_has_mapping(parent.parent, parent.owner)
            || !bindings::rust_helper_userns_kgid_has_mapping(parent.parent, parent.group)
        {
            return abort_creation_with_error(
                ptr::null_mut(),
                ucounts,
                false,
                false,
                -(bindings::EPERM as c_int),
            );
        }
    }
    // SAFETY: The credential is the proposed child credential.
    let security = unsafe { bindings::rust_helper_userns_security_create(cred) };
    if security < 0 {
        let _ = abort_creation(ptr::null_mut(), ucounts, false, false);
        return security;
    }

    record(Stage::Allocate);
    if fail_requested(Stage::Allocate) {
        return abort_injected(ptr::null_mut(), ucounts, false, false);
    }
    // SAFETY: Allocation uses the initialized user namespace cache.
    let ns = unsafe { bindings::rust_helper_userns_alloc() };
    if ns.is_null() {
        return abort_creation(ptr::null_mut(), ucounts, false, false);
    }
    // SAFETY: The credential is live and the namespace was just allocated.
    let parent_could_setfcap = unsafe { bindings::rust_helper_userns_cred_has_setfcap(cred) };
    // SAFETY: The namespace is exclusively owned by this creation operation.
    unsafe { bindings::rust_helper_userns_set_parent_could_setfcap(ns, parent_could_setfcap) };

    record(Stage::CommonInit);
    if fail_requested(Stage::CommonInit) {
        return abort_injected(ns, ucounts, false, false);
    }
    // SAFETY: The allocated namespace is zeroed and owned by this operation.
    let common_init = unsafe { bindings::rust_helper_userns_common_init(ns) };
    if common_init != 0 {
        return abort_creation_with_error(ns, ucounts, false, false, common_init);
    }

    record(Stage::Identity);
    if fail_requested(Stage::Identity) {
        return abort_injected(ns, ucounts, true, false);
    }
    // SAFETY: The namespace and snapshot remain live and owned by this path.
    unsafe { bindings::rust_helper_userns_set_identity(ns, &parent) };

    record(Stage::Limits);
    if fail_requested(Stage::Limits) {
        return abort_injected(ns, ucounts, true, false);
    }
    let nproc = enforced_nproc_rlimit();
    // SAFETY: The namespace is exclusively owned and the helper values are
    // process rlimits or the original fixed values.
    unsafe {
        bindings::rust_helper_userns_init_work(ns, Some(user_namespace_release));
        bindings::rust_helper_userns_init_ucount_max(ns);
        bindings::rust_helper_userns_set_rlimit_max(ns, UCOUNT_RLIMIT_NPROC, nproc);
        bindings::rust_helper_userns_set_rlimit_max(
            ns,
            UCOUNT_RLIMIT_MSGQUEUE,
            bindings::rust_helper_userns_rlimit(RLIMIT_MSGQUEUE as c_int) as c_ulong,
        );
        bindings::rust_helper_userns_set_rlimit_max(
            ns,
            UCOUNT_RLIMIT_SIGPENDING,
            bindings::rust_helper_userns_rlimit(RLIMIT_SIGPENDING as c_int) as c_ulong,
        );
        bindings::rust_helper_userns_set_rlimit_max(
            ns,
            UCOUNT_RLIMIT_MEMLOCK,
            bindings::rust_helper_userns_rlimit(RLIMIT_MEMLOCK as c_int) as c_ulong,
        );
        bindings::rust_helper_userns_set_ucounts(ns, ucounts);
    }

    record(Stage::Flags);
    if fail_requested(Stage::Flags) {
        return abort_injected(ns, ucounts, true, false);
    }
    // SAFETY: The parent remains live through the child creation path.
    let flags = unsafe { bindings::rust_helper_userns_inherit_flags(parent.parent) };
    // SAFETY: The namespace is exclusively owned.
    unsafe { bindings::rust_helper_userns_set_flags(ns, flags) };

    record(Stage::Keyrings);
    if fail_requested(Stage::Keyrings) {
        return abort_injected(ns, ucounts, true, false);
    }
    // SAFETY: The namespace is exclusively owned and all key layouts are
    // initialized by this helper.
    unsafe { bindings::rust_helper_userns_init_keyrings(ns) };

    record(Stage::Sysctls);
    if fail_requested(Stage::Sysctls) {
        return abort_injected(ns, ucounts, true, false);
    }
    // SAFETY: The namespace identity and limits are initialized before sysctl
    // registration.
    let sysctls = unsafe { bindings::rust_helper_userns_setup_sysctls(ns) };
    if !sysctls {
        return abort_creation(ns, ucounts, true, false);
    }

    record(Stage::Credential);
    if fail_requested(Stage::Credential) {
        return abort_injected(ns, ucounts, true, true);
    }
    set_credential_namespace(cred, ns);

    record(Stage::Publish);
    // SAFETY: The namespace has completed initialization and is ready for
    // namespace-tree publication.
    unsafe { bindings::rust_helper_userns_tree_add(ns) };
    record(Stage::Complete);
    0
}

/// Prepares credentials that enter a new user namespace.
///
/// # Safety
///
/// The output pointer must be valid when `CLONE_NEWUSER` is selected.
#[export]
unsafe extern "C" fn unshare_userns(unshare_flags: c_ulong, new_cred: *mut *mut Cred) -> c_int {
    if unshare_flags & CLONE_NEWUSER == 0 {
        return 0;
    }

    // SAFETY: `prepare_creds()` returns an exclusively owned uncommitted
    // credential or NULL.
    let cred = unsafe { bindings::prepare_creds() };
    if cred.is_null() {
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The credential is exclusively owned by this call.
    let ret = unsafe { create_user_ns(cred) };
    if ret != 0 {
        // SAFETY: The failed credential was never committed.
        unsafe { bindings::abort_creds(cred) };
        return ret;
    }

    // SAFETY: The caller supplied the original output location.
    unsafe { *new_cred = cred };
    0
}

/// Schedules delayed user namespace release.
///
/// # Safety
///
/// `ns` must have reached its final reference and have an initialized work
/// item.
#[export]
unsafe extern "C" fn __put_user_ns(ns: *mut UserNamespace) {
    // SAFETY: The caller reached the final namespace reference.
    unsafe { bindings::rust_helper_userns_schedule_release(ns) };
}

/// Releases a user namespace and any parent namespaces that also reached
/// their final reference during the same delayed pass.
///
/// # Safety
///
/// `work` must be the initialized release work item embedded in a live user
/// namespace.
#[export]
unsafe extern "C" fn user_namespace_release(work: *mut Work) {
    record(Stage::ReleaseEntry);
    // SAFETY: The work callback receives its embedded work item.
    let mut ns = unsafe { bindings::rust_helper_userns_from_work(work) };

    loop {
        // SAFETY: The current namespace owns this work item and its links.
        let parent = unsafe { bindings::rust_helper_userns_parent(ns) };
        // SAFETY: The current namespace owns one user namespace ucount.
        let ucounts = unsafe { bindings::rust_helper_userns_ucounts(ns) };

        record(Stage::ReleaseTree);
        // SAFETY: The namespace is inactive and ready to leave the namespace
        // tree.
        unsafe { bindings::rust_helper_userns_tree_remove(ns) };

        record(Stage::ReleaseMaps);
        // SAFETY: The namespace owns all allocated id-map storage.
        unsafe { bindings::rust_helper_userns_free_maps(ns) };

        record(Stage::ReleaseOptional);
        // SAFETY: The namespace owns its optional subsystem state.
        unsafe {
            bindings::rust_helper_userns_free_binfmt_misc(ns);
            bindings::rust_helper_userns_retire_sysctls(ns);
            bindings::rust_helper_userns_key_free(ns);
        }

        record(Stage::ReleaseCommon);
        // SAFETY: All namespace-specific resources are released.
        unsafe { bindings::rust_helper_userns_free_common(ns) };

        record(Stage::ReleaseRcu);
        // SAFETY: Namespace-tree readers may still hold an RCU reference.
        unsafe { bindings::rust_helper_userns_free_rcu(ns) };

        record(Stage::ReleaseQuota);
        // SAFETY: This namespace owns one user namespace quota reference.
        unsafe { bindings::rust_helper_userns_dec_user_namespaces(ucounts) };

        record(Stage::ReleaseParent);
        // SAFETY: The child owned one reference to its live parent.
        if unsafe { !bindings::rust_helper_userns_put_parent(parent) } {
            break;
        }
        ns = parent;
    }
}

/// Returns a referenced proc-namespace view of the task's user namespace.
///
/// # Safety
///
/// `task` must remain live for the credential lookup.
#[export]
unsafe extern "C" fn userns_get(task: *mut Task) -> *mut NsCommon {
    // SAFETY: The helper performs the RCU-protected task credential lookup.
    let ns = unsafe { bindings::rust_helper_userns_task_get(task) };
    if ns.is_null() {
        ptr::null_mut()
    } else {
        // SAFETY: The returned namespace owns a proc-namespace view.
        unsafe { bindings::rust_helper_userns_to_common(ns) }
    }
}

/// Drops a referenced proc-namespace view of a user namespace.
///
/// # Safety
///
/// `ns` must be a user namespace proc-namespace view returned by `userns_get`.
#[export]
unsafe extern "C" fn userns_put(ns: *mut NsCommon) {
    // SAFETY: The callback contract supplies a user namespace view.
    let user_ns = unsafe { bindings::rust_helper_userns_from_common(ns) };
    // SAFETY: The namespace was referenced by the matching get operation.
    unsafe { bindings::rust_helper_userns_put(user_ns) };
}

/// Validates and installs a user namespace into prepared credentials.
///
/// # Safety
///
/// The namespace and name-space set must obey the proc-namespace install ABI.
#[export]
unsafe extern "C" fn userns_install(nsset: *mut Nsset, ns: *mut NsCommon) -> c_int {
    record(Stage::Install);
    // SAFETY: The install callback supplies a user namespace view.
    let user_ns = unsafe { bindings::rust_helper_userns_from_common(ns) };
    // SAFETY: The current task is live for namespace installation.
    let current_ns = unsafe { bindings::rust_helper_userns_current_user_ns() };
    if user_ns == current_ns {
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: These are current-task namespace transition predicates.
    unsafe {
        if !bindings::rust_helper_userns_thread_group_empty()
            || !bindings::rust_helper_userns_current_fs_single_user()
        {
            return -(bindings::EINVAL as c_int);
        }
        if !bindings::rust_helper_userns_ns_capable_admin(user_ns) {
            return -(bindings::EPERM as c_int);
        }
    }

    // SAFETY: The set owns modifiable credentials for the user namespace flag.
    let cred = unsafe { bindings::rust_helper_userns_nsset_cred(nsset) };
    if cred.is_null() {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: `nsset_cred()` returned the set's owned modifiable credential.
    // The helper obtains a new namespace reference before replacing the old
    // pointer, matching the original install order.
    unsafe {
        bindings::rust_helper_userns_put(bindings::rust_helper_userns_cred_user_ns(cred));
        set_credential_namespace(cred, bindings::rust_helper_userns_get(user_ns));
    }

    // SAFETY: The credential is modifiable and all namespace fields were
    // published before ucount accounting is changed.
    if unsafe { bindings::rust_helper_userns_set_cred_ucounts(cred) < 0 } {
        return -(bindings::EINVAL as c_int);
    }
    0
}

/// Returns the immediate parent user namespace of a user namespace.
///
/// # Safety
///
/// `ns` must be a user namespace proc-namespace view.
#[export]
unsafe extern "C" fn userns_owner(ns: *mut NsCommon) -> *mut UserNamespace {
    // SAFETY: The callback contract supplies a user namespace view.
    let user_ns = unsafe { bindings::rust_helper_userns_from_common(ns) };
    // SAFETY: The namespace remains live during owner lookup.
    unsafe { bindings::rust_helper_userns_parent(user_ns) }
}

/// Returns a referenced owner namespace visible from the current hierarchy.
///
/// # Safety
///
/// `ns` must obey the proc-namespace parent lookup ABI.
#[export]
unsafe extern "C" fn ns_get_owner(ns: *mut NsCommon) -> *mut NsCommon {
    record(Stage::Owner);
    // SAFETY: The current task is live for the owner comparison.
    let current_ns = unsafe { bindings::rust_helper_userns_current_user_ns() };
    // SAFETY: The namespace callback remains valid for this lookup.
    let owner = unsafe { bindings::rust_helper_userns_owner_callback(ns) };
    let mut candidate = owner;

    loop {
        if candidate.is_null() {
            // SAFETY: The helper returns the original negative error pointer.
            return unsafe { bindings::rust_helper_userns_error_permission() };
        }
        if candidate == current_ns {
            break;
        }
        // SAFETY: The parent chain is stable while the namespace is active.
        candidate = unsafe { bindings::rust_helper_userns_parent(candidate) };
    }

    // SAFETY: Owner was found in the current hierarchy. Acquire one reference
    // before returning its proc-namespace view.
    let owner = unsafe { bindings::rust_helper_userns_get(owner) };
    // SAFETY: The referenced owner owns a proc-namespace view.
    unsafe { bindings::rust_helper_userns_to_common(owner) }
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_user_namespace_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_user_namespace_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Acquire))
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_user_namespace_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_user_namespace_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_user_namespace_test_simulate_failure(stage: u32) -> c_int {
    let stage = match stage {
        0 => Stage::Entry,
        1 => Stage::Admission,
        2 => Stage::Quota,
        3 => Stage::Policy,
        4 => Stage::Allocate,
        5 => Stage::CommonInit,
        6 => Stage::Identity,
        7 => Stage::Limits,
        8 => Stage::Flags,
        9 => Stage::Keyrings,
        10 => Stage::Sysctls,
        11 => Stage::Credential,
        12 => Stage::Publish,
        13 => Stage::Complete,
        14 => Stage::ReleaseEntry,
        15 => Stage::ReleaseTree,
        16 => Stage::ReleaseMaps,
        17 => Stage::ReleaseOptional,
        18 => Stage::ReleaseCommon,
        19 => Stage::ReleaseRcu,
        20 => Stage::ReleaseQuota,
        21 => Stage::ReleaseParent,
        22 => Stage::Install,
        23 => Stage::Owner,
        _ => return -(bindings::EINVAL as c_int),
    };

    record(stage);
    if fail_requested(stage) {
        injected_failure()
    } else {
        0
    }
}

#[cfg(CONFIG_USER_NAMESPACE_STATE_KUNIT_TEST)]
const _: () = {
    assert!(Stage::Owner as u32 + 1 == STAGE_COUNT as u32);
};
