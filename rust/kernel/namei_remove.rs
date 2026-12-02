// SPDX-License-Identifier: GPL-2.0

//! Native named-object removal orchestration.
//!
//! Rust owns removal lookup, parent and target lock timing, deletion
//! validation, swapfile and mountpoint rejection, security and delegation
//! ordering, filesystem unlink callbacks, mount detachment, notification
//! selection, and every error and rollback path.
//!
//! C retains dentry, inode, qstr, idmap, and delegated-inode layouts. It also
//! retains lookup, locking, dentry state, LSM, lease, filesystem callback,
//! mount, and notification primitives plus the complete fallback.

use crate::bindings;
#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
use core::ffi::c_uint;
#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use core::{ffi::c_int, ptr};
use macros::export;

type DelegatedInode = bindings::delegated_inode;
type Dentry = bindings::dentry;
type Inode = bindings::inode;
type MountIdmap = bindings::mnt_idmap;
type Qstr = bindings::qstr;

const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    LookupPermission = 0,
    ParentLock = 1,
    LookupChild = 2,
    DentryState = 3,
    MayDelete = 4,
    CallbackCheck = 5,
    TargetLock = 6,
    Swapfile = 7,
    Mountpoint = 8,
    Security = 9,
    ParentDelegation = 10,
    TargetDelegation = 11,
    FilesystemUnlink = 12,
    Detach = 13,
    Notify = 14,
}

#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::Notify as usize + 1;
#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_NAMEI_REMOVE_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_NAMEI_REMOVE_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn reach(stage: Stage) -> c_int {
    record(stage);
    if inject_failure(stage) { EIO } else { 0 }
}

fn is_error<T>(value: *const T) -> bool {
    // SAFETY: The helper only classifies the pointer value.
    unsafe { bindings::rust_helper_path_is_err(value.cast()) }
}

fn error_ptr<T>(error: c_int) -> *mut T {
    // SAFETY: The helper preserves the standard kernel error-pointer encoding.
    unsafe { bindings::rust_helper_path_err_ptr(error as isize).cast() }
}

/// Prepares a removal lookup after optional permission prevalidation.
///
/// # Safety
///
/// `parent` must be a live directory. `name` must be an initialized qstr with
/// a computed hash. On success, the caller owns the returned dentry and parent
/// lock.
unsafe fn remove_lookup(
    idmap: *mut MountIdmap,
    parent: *mut Dentry,
    name: *mut Qstr,
    check_permission: bool,
    killable: bool,
) -> *mut Dentry {
    if check_permission {
        let error = reach(Stage::LookupPermission);
        if error != 0 {
            return error_ptr(error);
        }
        // SAFETY: The caller supplies a live parent and initialized name.
        let error = unsafe { bindings::rust_helper_namei_remove_lookup_one(idmap, name, parent) };
        if error != 0 {
            return error_ptr(error);
        }
    } else {
        record(Stage::LookupPermission);
        // SAFETY: The caller supplies a live parent and initialized name.
        let error = unsafe { bindings::rust_helper_namei_remove_lookup_noperm(name, parent) };
        if error != 0 {
            return error_ptr(error);
        }
    }

    let error = reach(Stage::ParentLock);
    if error != 0 {
        return error_ptr(if killable {
            -(bindings::EINTR as c_int)
        } else {
            error
        });
    }
    // SAFETY: The caller supplies a live parent and permits a nested parent lock.
    let error = unsafe { bindings::rust_helper_namei_remove_lock_parent(parent, killable) };
    if error != 0 {
        return error_ptr(error);
    }

    let error = reach(Stage::LookupChild);
    if error != 0 {
        // SAFETY: This path acquired the parent lock immediately above.
        unsafe { bindings::rust_helper_namei_remove_unlock_parent(parent) };
        return error_ptr(error);
    }
    // SAFETY: The parent lock excludes conflicting directory operations.
    let child = unsafe { bindings::rust_helper_namei_remove_lookup_child(parent, name) };
    if is_error(child) {
        // SAFETY: This path still owns the parent lock.
        unsafe { bindings::rust_helper_namei_remove_unlock_parent(parent) };
    }
    child
}

/// Prepares a name for removal with permission checking.
///
/// # Safety
///
/// The namei contract for `parent` and `name` applies. On success, the caller
/// must eventually call `end_removing()` for the returned dentry.
#[export]
unsafe extern "C" fn start_removing(
    idmap: *mut MountIdmap,
    parent: *mut Dentry,
    name: *mut Qstr,
) -> *mut Dentry {
    // SAFETY: The production entry forwards the caller's namei contract.
    unsafe { remove_lookup(idmap, parent, name, true, false) }
}

/// Prepares a name for removal with a killable parent lock.
///
/// # Safety
///
/// The contract matches [`start_removing`].
#[export]
unsafe extern "C" fn start_removing_killable(
    idmap: *mut MountIdmap,
    parent: *mut Dentry,
    name: *mut Qstr,
) -> *mut Dentry {
    // SAFETY: The production entry forwards the caller's namei contract.
    unsafe { remove_lookup(idmap, parent, name, true, true) }
}

/// Prepares a name for removal without permission checking.
///
/// # Safety
///
/// The contract matches [`start_removing`].
#[export]
unsafe extern "C" fn start_removing_noperm(parent: *mut Dentry, name: *mut Qstr) -> *mut Dentry {
    // SAFETY: The production entry forwards the caller's namei contract.
    unsafe { remove_lookup(ptr::null_mut(), parent, name, false, false) }
}

/// Validates an existing positive dentry for removal.
///
/// # Safety
///
/// `parent` must be a live directory and `child` must remain alive for this
/// call. On success, the caller owns the returned reference and parent lock.
#[export]
unsafe extern "C" fn start_removing_dentry(parent: *mut Dentry, child: *mut Dentry) -> *mut Dentry {
    let error = reach(Stage::ParentLock);
    if error != 0 {
        return error_ptr(error);
    }
    // SAFETY: The caller supplies a live parent directory.
    unsafe { bindings::rust_helper_namei_remove_lock_parent(parent, false) };

    let error = reach(Stage::DentryState);
    if error != 0 {
        // SAFETY: This path acquired the parent lock above.
        unsafe { bindings::rust_helper_namei_remove_unlock_parent(parent) };
        return error_ptr(error);
    }
    // SAFETY: The caller keeps the parent and child alive and the parent lock
    // is held.
    let dir = unsafe { bindings::rust_helper_namei_remove_parent_inode(parent) };
    // SAFETY: The parent lock protects the directory validity checks.
    let invalid = unsafe {
        bindings::rust_helper_namei_remove_is_dead(dir)
            || !bindings::rust_helper_namei_remove_same_parent(parent, child)
            || !bindings::rust_helper_namei_remove_is_hashed(child)
    };
    if invalid {
        // SAFETY: This path owns the parent lock.
        unsafe { bindings::rust_helper_namei_remove_unlock_parent(parent) };
        return error_ptr(EINVAL);
    }
    // SAFETY: The parent lock protects the positive state.
    let negative = unsafe { bindings::rust_helper_namei_remove_is_negative(child) };
    if negative {
        // SAFETY: This path owns the parent lock.
        unsafe { bindings::rust_helper_namei_remove_unlock_parent(parent) };
        return error_ptr(ENOENT);
    }
    // SAFETY: The child is valid and positive, so removal may pin it.
    unsafe { bindings::rust_helper_namei_remove_dget(child) }
}

/// Runs unlink work while the target inode is locked.
///
/// # Safety
///
/// The caller must hold the parent directory lock and the target inode lock.
/// The inode and dentry must remain live for the complete call.
unsafe fn unlink_locked(
    dir: *mut Inode,
    dentry: *mut Dentry,
    target: *mut Inode,
    delegated: *mut DelegatedInode,
) -> c_int {
    let error = reach(Stage::Swapfile);
    if error != 0 {
        return error;
    }
    // SAFETY: The target inode remains live under the target lock.
    if unsafe { bindings::rust_helper_namei_remove_is_swapfile(target) } {
        return EPERM;
    }

    let error = reach(Stage::Mountpoint);
    if error != 0 {
        return error;
    }
    // SAFETY: The dentry remains pinned for the complete unlink operation.
    if unsafe { bindings::rust_helper_namei_remove_is_mountpoint(dentry) } {
        return EBUSY;
    }

    let error = reach(Stage::Security);
    if error != 0 {
        return error;
    }
    // SAFETY: The LSM hook receives the live directory and pinned dentry.
    let error = unsafe { bindings::rust_helper_namei_remove_security(dir, dentry) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::ParentDelegation);
    if error != 0 {
        return error;
    }
    // SAFETY: The delegated-inode storage follows the VFS unlink contract.
    let error = unsafe { bindings::rust_helper_namei_remove_parent_deleg(dir, delegated) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::TargetDelegation);
    if error != 0 {
        return error;
    }
    // SAFETY: The delegated-inode storage follows the VFS unlink contract.
    let error = unsafe { bindings::rust_helper_namei_remove_target_deleg(target, delegated) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::FilesystemUnlink);
    if error != 0 {
        return error;
    }
    // SAFETY: The filesystem owns the unlink callback contract for this dentry.
    let error = unsafe { bindings::rust_helper_namei_remove_fs_unlink(dir, dentry) };
    if error != 0 {
        return error;
    }

    record(Stage::Detach);
    if !inject_failure(Stage::Detach) {
        // SAFETY: The filesystem unlink callback succeeded.
        unsafe { bindings::rust_helper_namei_remove_detach_mounts(dentry) };
    }
    0
}

/// Unlinks a filesystem object.
///
/// # Safety
///
/// The caller holds `dir->i_rwsem` exclusively and supplies a positive dentry
/// whose parent is `dir`. The delegated-inode storage must meet the VFS
/// unlink contract.
#[export]
unsafe extern "C" fn vfs_unlink(
    idmap: *mut MountIdmap,
    dir: *mut Inode,
    dentry: *mut Dentry,
    delegated: *mut DelegatedInode,
) -> c_int {
    let error = reach(Stage::MayDelete);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller holds the parent lock and supplies a positive dentry.
    let error = unsafe { bindings::rust_helper_namei_remove_may_delete(idmap, dir, dentry) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::CallbackCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The parent inode and operation table remain live under the
    // caller's parent lock.
    if !unsafe { bindings::rust_helper_namei_remove_has_unlink(dir) } {
        return EPERM;
    }

    let error = reach(Stage::TargetLock);
    if error != 0 {
        return error;
    }
    // SAFETY: A validated positive dentry has a live target inode.
    let target = unsafe { bindings::rust_helper_namei_remove_inode(dentry) };
    // SAFETY: The caller's parent lock keeps the dentry and target live.
    unsafe { bindings::rust_helper_namei_remove_lock_target(target) };

    // SAFETY: This path owns both the parent and target locks.
    let error = unsafe { unlink_locked(dir, dentry, target, delegated) };
    // SAFETY: This path acquired the target lock immediately above.
    unsafe { bindings::rust_helper_namei_remove_unlock_target(target) };
    if error != 0 {
        return error;
    }

    record(Stage::Notify);
    if !inject_failure(Stage::Notify) {
        // SAFETY: The filesystem unlink callback succeeded and the target
        // remains live through the dentry.
        if unsafe { bindings::rust_helper_namei_remove_is_nfsfs_renamed(dentry) } {
            // SAFETY: NFS sillyrenamed files remain and receive unlink
            // notification without dentry deletion.
            unsafe { bindings::rust_helper_namei_remove_fsnotify_unlink(dir, dentry) };
        } else {
            // SAFETY: The unlink callback succeeded and the dentry is pinned.
            unsafe { bindings::rust_helper_namei_remove_fsnotify_link_count(target) };
            // SAFETY: The unlink callback succeeded and the parent lock is held.
            unsafe { bindings::rust_helper_namei_remove_delete_notify(dir, dentry) };
        }
    }
    0
}

#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
/// Clears all removal test counters and failure state.
#[export]
extern "C" fn rust_namei_remove_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
/// Arms one single-stage removal failure.
#[export]
extern "C" fn rust_namei_remove_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
/// Returns the number of times a removal stage was reached.
#[export]
extern "C" fn rust_namei_remove_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_NAMEI_REMOVE_KUNIT_TEST)]
/// Returns the number of consumed removal failures.
#[export]
extern "C" fn rust_namei_remove_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}
