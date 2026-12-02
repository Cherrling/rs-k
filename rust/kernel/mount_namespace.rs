// SPDX-License-Identifier: GPL-2.0

//! Native mount namespace clone and attach orchestration.
//!
//! Rust owns mount namespace copy selection, mount tree copy policy,
//! namespace and mount lock ordering, root and working-directory remapping,
//! namespace tree publication, setns validation and rollback, reference
//! replacement, and every cleanup path.
//!
//! C retains the mount namespace, mount, filesystem state, namespace proxy,
//! and path layouts. It also retains allocation, mount tree copy and traversal,
//! namespace and mount locks, capability checks, path lookup, filesystem path
//! updates, namespace tree insertion, and reference primitives.

use crate::bindings;
#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
use core::ffi::c_uint;
#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use core::{ffi::c_int, ptr};
use macros::export;

type FsStruct = bindings::fs_struct;
type Mount = bindings::mount;
type MntNamespace = bindings::mnt_namespace;
type NsCommon = bindings::ns_common;
type Nsset = bindings::nsset;
type Path = bindings::path;
type UserNamespace = bindings::user_namespace;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    CopyEntry = 0,
    CopyFastPath = 1,
    CopyAllocate = 2,
    CopyNamespaceLock = 3,
    CopyFlags = 4,
    CopyTree = 5,
    CopyCrossUserLock = 6,
    CopySetRoot = 7,
    CopyEmptyFsPaths = 8,
    CopyFullTraverse = 9,
    CopyNsTreeAdd = 10,
    InstallCapability = 11,
    InstallAnonymous = 12,
    InstallFsUsers = 13,
    InstallReference = 14,
    InstallProxySwap = 15,
    InstallRootLookup = 16,
    InstallCommit = 17,
}

#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::InstallCommit as usize + 1;
#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
#[inline]
fn inject_failure(stage: Stage) -> bool {
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn reach(stage: Stage) -> c_int {
    record(stage);
    if inject_failure(stage) {
        EIO
    } else {
        0
    }
}

fn is_error<T>(value: *const T) -> bool {
    // SAFETY: The helper only classifies the pointer value.
    unsafe { bindings::rust_helper_mount_ns_is_err(value.cast()) }
}

fn ptr_error<T>(value: *const T) -> c_int {
    // SAFETY: This is called only after `is_error()` found an error pointer.
    unsafe { bindings::rust_helper_mount_ns_ptr_err(value.cast()) as c_int }
}

fn error_ptr<T>(error: c_int) -> *mut T {
    // SAFETY: The helper encodes a small negative errno in pointer form.
    unsafe { bindings::rust_helper_mount_ns_err_ptr(error as isize).cast() }
}

struct NamespaceGuard;

impl NamespaceGuard {
    fn acquire() -> Self {
        // SAFETY: The caller holds the original sleepable clone or setns
        // context and this guard owns the matching unlock.
        unsafe { bindings::rust_helper_mount_ns_lock() };
        Self
    }
}

impl Drop for NamespaceGuard {
    fn drop(&mut self) {
        // SAFETY: This guard acquired the namespace semaphore above.
        unsafe { bindings::rust_helper_mount_ns_unlock() };
    }
}

struct MountWriterGuard;

impl MountWriterGuard {
    fn acquire() -> Self {
        // SAFETY: The caller holds the namespace semaphore and this guard owns
        // the matching mount lock release.
        unsafe { bindings::rust_helper_mount_ns_lock_mounts() };
        Self
    }
}

impl Drop for MountWriterGuard {
    fn drop(&mut self) {
        // SAFETY: This guard acquired the mount writer lock above.
        unsafe { bindings::rust_helper_mount_ns_unlock_mounts() };
    }
}

fn empty_path() -> Path {
    Path {
        mnt: ptr::null_mut(),
        dentry: ptr::null_mut(),
    }
}

/// Remaps the caller's private filesystem root and working directory from the
/// old mount tree to the matching mounts in the new tree.
///
/// # Safety
///
/// `fs` must remain live and private to the caller. `old_root` and `old_pwd`
/// must be writable path storage owned by this copy operation.
unsafe fn remap_fs_mounts(
    fs: *mut FsStruct,
    new: *mut Mount,
    old_root_mount: *mut Mount,
    old_pwd_mount: *mut Mount,
    old_root: *mut Path,
    old_pwd: *mut Path,
) {
    // SAFETY: The helper compares the private fs root path with `old_root_mount`
    // and transfers the replaced mount reference into `old_root`.
    unsafe { bindings::rust_helper_mount_ns_replace_root_mount(fs, old_root_mount, new, old_root) };
    // SAFETY: The helper compares the private fs working directory with
    // `old_pwd_mount` and transfers the replaced mount reference into `old_pwd`.
    unsafe { bindings::rust_helper_mount_ns_replace_pwd_mount(fs, old_pwd_mount, new, old_pwd) };
}

/// Copies or creates a mount namespace for clone, fork, and unshare.
///
/// # Safety
///
/// `ns` must be the live source mount namespace. `user_ns` must remain live.
/// `new_fs` must be a private filesystem state when non-NULL.
#[export]
unsafe extern "C" fn copy_mnt_ns(
    flags: u64,
    ns: *mut MntNamespace,
    user_ns: *mut UserNamespace,
    new_fs: *mut FsStruct,
) -> *mut MntNamespace {
    record(Stage::CopyEntry);
    if ns.is_null() {
        return error_ptr(EINVAL);
    }

    if flags & u64::from(bindings::CLONE_NEWNS) == 0 {
        record(Stage::CopyFastPath);
        // SAFETY: The caller transfers one additional live namespace reference.
        unsafe { bindings::rust_helper_mount_ns_get(ns) };
        return ns;
    }

    let error = reach(Stage::CopyAllocate);
    if error != 0 {
        return error_ptr(error);
    }
    // SAFETY: The target user namespace remains live through the allocation.
    let new_ns = unsafe { bindings::rust_helper_mount_ns_alloc(user_ns) };
    if is_error(new_ns) {
        return error_ptr(ptr_error(new_ns));
    }

    let error = reach(Stage::CopyNamespaceLock);
    let _namespace = NamespaceGuard::acquire();
    if error != 0 {
        // SAFETY: The namespace is unpublished and the namespace unlock path
        // consumes namespaces recorded in `emptied_ns`.
        unsafe { bindings::rust_helper_mount_ns_set_emptied(new_ns) };
        return error_ptr(error);
    }

    let error = reach(Stage::CopyFlags);
    if error != 0 {
        // SAFETY: The namespace is unpublished and no mount tree was created.
        unsafe { bindings::rust_helper_mount_ns_set_emptied(new_ns) };
        return error_ptr(error);
    }
    let empty = flags & bindings::CLONE_EMPTY_MNTNS != 0;
    let mut copy_flags = if empty {
        0
    } else {
        // SAFETY: The helper exposes mount-copy policy bits without choosing
        // whether to copy or clone the tree.
        unsafe { bindings::rust_helper_mount_ns_default_copy_flags() }
    };
    // SAFETY: The helper performs a pointer equality layout query.
    if !unsafe { bindings::rust_helper_mount_ns_same_user(ns, user_ns) } {
        // SAFETY: The helper exposes the slave mount-copy flag.
        copy_flags |= unsafe { bindings::rust_helper_mount_ns_slave_flag() };
    }

    // SAFETY: The source namespace remains live under the caller's reference.
    let old = unsafe { bindings::rust_helper_mount_ns_root(ns) };
    let error = reach(Stage::CopyTree);
    if error != 0 {
        // SAFETY: The namespace is unpublished and no mount tree was created.
        unsafe { bindings::rust_helper_mount_ns_set_emptied(new_ns) };
        return error_ptr(error);
    }
    let new = if empty {
        // SAFETY: The source mount tree remains stable under the namespace
        // lock and the helper owns the clone callback contract.
        unsafe { bindings::rust_helper_mount_ns_clone_tree(old, copy_flags) }
    } else {
        // SAFETY: The source mount tree remains stable under the namespace
        // lock and the helper owns the complete-tree copy contract.
        unsafe { bindings::rust_helper_mount_ns_copy_tree(old, copy_flags) }
    };
    if is_error(new) {
        let error = ptr_error(new);
        // SAFETY: The namespace unlock path owns cleanup of `emptied_ns`.
        unsafe { bindings::rust_helper_mount_ns_set_emptied(new_ns) };
        return error_ptr(error);
    }

    // SAFETY: This compares namespace ownership and exposes no state decision.
    if !unsafe { bindings::rust_helper_mount_ns_same_user(ns, user_ns) } {
        record(Stage::CopyCrossUserLock);
        let _mounts = MountWriterGuard::acquire();
        // SAFETY: The new tree is private and not published.
        unsafe { bindings::rust_helper_mount_ns_lock_tree(new) };
    }

    // SAFETY: The new namespace and copied tree are owned by this path.
    unsafe { bindings::rust_helper_mount_ns_set_root(new_ns, new) };
    record(Stage::CopySetRoot);

    let mut old_root = empty_path();
    let mut old_pwd = empty_path();
    if empty {
        if !new_fs.is_null() {
            // SAFETY: The private filesystem state and new root mount remain
            // live. The helper transfers old path references to this path.
            unsafe {
                bindings::rust_helper_mount_ns_set_empty_fs_paths(
                    new_fs,
                    new,
                    &mut old_root,
                    &mut old_pwd,
                )
            };
        }
        record(Stage::CopyEmptyFsPaths);
        // SAFETY: The new namespace and cloned root mount are unpublished.
        unsafe { bindings::rust_helper_mount_ns_add_mount(new_ns, new) };
        // SAFETY: The namespace owns the newly attached root mount.
        unsafe { bindings::rust_helper_mount_ns_inc_nr_mounts(new_ns) };
    } else {
        let mut p = old;
        let mut q = new;
        while !p.is_null() {
            // SAFETY: `q` is the parallel node in the complete copied tree.
            unsafe { bindings::rust_helper_mount_ns_add_mount(new_ns, q) };
            // SAFETY: The namespace owns each newly attached mount.
            unsafe { bindings::rust_helper_mount_ns_inc_nr_mounts(new_ns) };

            if !new_fs.is_null() {
                // SAFETY: The private filesystem state remains live during the
                // complete parallel traversal.
                unsafe { remap_fs_mounts(new_fs, q, p, p, &mut old_root, &mut old_pwd) };
            }

            // SAFETY: `p` and `q` are live nodes in parallel copied trees.
            p = unsafe { bindings::rust_helper_mount_ns_next(p, old) };
            // SAFETY: `q` is live in the complete copied tree.
            q = unsafe { bindings::rust_helper_mount_ns_next(q, new) };
            if q.is_null() {
                break;
            }
            while !p.is_null()
                // SAFETY: Both mounts expose their root dentry for the
                // namespace-binding skip rule.
                && unsafe { bindings::rust_helper_mount_ns_root_dentry(p) }
                    // SAFETY: `q` is live in the complete copied tree.
                    != unsafe { bindings::rust_helper_mount_ns_root_dentry(q) }
            {
                // SAFETY: `p` is a live old-tree node selected for traversal.
                p = unsafe { bindings::rust_helper_mount_ns_skip_tree(p) };
                // SAFETY: `p` remains a live old-tree node.
                p = unsafe { bindings::rust_helper_mount_ns_next(p, old) };
            }
        }
        record(Stage::CopyFullTraverse);
    }

    // SAFETY: The completely initialized namespace is ready for publication.
    unsafe { bindings::rust_helper_mount_ns_add_tree(new_ns) };
    record(Stage::CopyNsTreeAdd);

    // SAFETY: These paths contain references transferred by the remapping
    // helpers and NULL entries are handled by `path_put()`.
    unsafe {
        bindings::rust_helper_mount_ns_path_put(&old_root);
        bindings::rust_helper_mount_ns_path_put(&old_pwd);
    }
    new_ns
}

/// Reverts an unpublished setns mount namespace replacement.
///
/// # Safety
///
/// `nsset` must contain a live namespace proxy. The caller must own the new
/// namespace reference.
unsafe fn rollback_install(
    nsset: *mut Nsset,
    old_mnt_ns: *mut MntNamespace,
    new_mnt_ns: *mut MntNamespace,
) {
    // SAFETY: `nsset` contains the proxy replaced by this installation path.
    let nsproxy = unsafe { bindings::rust_helper_mount_ns_nsset_proxy(nsset) };
    // SAFETY: Restore the proxy before releasing the attempted namespace.
    unsafe {
        bindings::rust_helper_mount_ns_nsproxy_set_mnt(nsproxy, old_mnt_ns);
        bindings::rust_helper_mount_ns_put(new_mnt_ns);
    }
}

/// Installs one mount namespace into an already prepared namespace set.
///
/// # Safety
///
/// `nsset` must satisfy the setns preparation and commit contract. `ns` must
/// contain a live reference during validation.
#[export]
unsafe extern "C" fn mntns_install(nsset: *mut Nsset, ns: *mut NsCommon) -> c_int {
    // SAFETY: The caller supplies a live ns_common embedded in a mount
    // namespace.
    let mnt_ns = unsafe { bindings::rust_helper_mount_ns_from_common(ns) };
    // SAFETY: The prepared namespace set contains a live credential.
    let user_ns = unsafe { bindings::rust_helper_mount_ns_nsset_user_ns(nsset) };

    let error = reach(Stage::InstallCapability);
    if error != 0 {
        return error;
    }
    // SAFETY: Both namespaces remain live through the capability checks.
    if !unsafe { bindings::rust_helper_mount_ns_install_capable(mnt_ns, user_ns) } {
        return EPERM;
    }

    let error = reach(Stage::InstallAnonymous);
    if error != 0 {
        return error;
    }
    // SAFETY: The target namespace remains live.
    if unsafe { bindings::rust_helper_mount_ns_is_anon(mnt_ns) } {
        return EINVAL;
    }

    let error = reach(Stage::InstallFsUsers);
    if error != 0 {
        return error;
    }
    // SAFETY: The helper checks the current filesystem sharing state.
    if !unsafe { bindings::rust_helper_mount_ns_current_fs_exclusive() } {
        return EINVAL;
    }

    let error = reach(Stage::InstallReference);
    if error != 0 {
        return error;
    }
    // SAFETY: The target namespace remains live through setns validation.
    unsafe { bindings::rust_helper_mount_ns_get(mnt_ns) };
    // SAFETY: The prepared namespace set contains a live proxy.
    let nsproxy = unsafe { bindings::rust_helper_mount_ns_nsset_proxy(nsset) };
    // SAFETY: The proxy owns the old mount namespace reference.
    let old_mnt_ns = unsafe { bindings::rust_helper_mount_ns_nsproxy_mnt(nsproxy) };
    // SAFETY: The proxy is private to this setns operation.
    unsafe { bindings::rust_helper_mount_ns_nsproxy_set_mnt(nsproxy, mnt_ns) };

    let error = reach(Stage::InstallProxySwap);
    if error != 0 {
        // SAFETY: The attempted new reference and old proxy state are live.
        unsafe { rollback_install(nsset, old_mnt_ns, mnt_ns) };
        return error;
    }

    let mut root = empty_path();
    let error = reach(Stage::InstallRootLookup);
    if error != 0 {
        // SAFETY: No root path reference was acquired.
        unsafe { rollback_install(nsset, old_mnt_ns, mnt_ns) };
        return error;
    }
    // SAFETY: The target mount namespace remains live and owns its root.
    let error = unsafe { bindings::rust_helper_mount_ns_lookup_root(mnt_ns, &mut root) };
    if error != 0 {
        // SAFETY: No root path reference was acquired.
        unsafe { rollback_install(nsset, old_mnt_ns, mnt_ns) };
        return error;
    }

    let error = reach(Stage::InstallCommit);
    if error != 0 {
        // SAFETY: The successful lookup transferred one path reference.
        unsafe { bindings::rust_helper_mount_ns_path_put(&root) };
        // SAFETY: The attempted namespace replacement is still unpublished.
        unsafe { rollback_install(nsset, old_mnt_ns, mnt_ns) };
        return error;
    }

    // SAFETY: The proxy replacement is now committed.
    unsafe { bindings::rust_helper_mount_ns_put(old_mnt_ns) };
    // SAFETY: The private filesystem state and looked-up root path are live.
    unsafe {
        bindings::rust_helper_mount_ns_set_fs_paths(
            bindings::rust_helper_mount_ns_nsset_fs(nsset),
            &root,
        )
    };
    // SAFETY: The filesystem state now owns its own references to the root.
    unsafe { bindings::rust_helper_mount_ns_path_put(&root) };
    0
}

#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
/// Clears mount namespace stage counters and failure state.
#[export]
extern "C" fn rust_mount_ns_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
/// Arms one mount namespace failure stage.
#[export]
extern "C" fn rust_mount_ns_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
/// Returns the number of times one mount namespace stage was reached.
#[export]
extern "C" fn rust_mount_ns_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)]
/// Returns the number of consumed mount namespace failures.
#[export]
extern "C" fn rust_mount_ns_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}
