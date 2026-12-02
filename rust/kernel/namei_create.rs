// SPDX-License-Identifier: GPL-2.0

//! Native named-object creation orchestration.
//!
//! Rust owns permission prevalidation, parent lock acquisition, creation
//! lookup, dentry validation, mode preparation, security and delegation
//! ordering, filesystem create callbacks, notification ordering, and all
//! error and unlock paths.
//!
//! C retains dentry, inode, qstr, idmap, and delegated-inode layouts. It also
//! retains inode locking, lookup primitives, dentry field access, LSM and
//! lease operations, filesystem callbacks, fsnotify delivery, and the complete
//! fallback.

use crate::bindings;
#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
use core::ffi::c_uint;
#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use core::{ffi::c_int, ptr};
use macros::export;

type DelegatedInode = bindings::delegated_inode;
type Dentry = bindings::dentry;
type MountIdmap = bindings::mnt_idmap;
type Qstr = bindings::qstr;
type Umode = bindings::umode_t;

const EACCES: c_int = -(bindings::EACCES as c_int);
const EEXIST: c_int = -(bindings::EEXIST as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    LookupPermission = 0,
    ParentLock = 1,
    LookupChild = 2,
    DentryState = 3,
    MayCreate = 4,
    PrepareMode = 5,
    Security = 6,
    Delegation = 7,
    FilesystemCreate = 8,
    Notify = 9,
}

#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::Notify as usize + 1;
#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_NAMEI_CREATE_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_NAMEI_CREATE_KUNIT_TEST))]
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

/// Prepares a name for creation after permission prevalidation.
///
/// # Safety
///
/// `parent` must be a live directory. `name` must be an initialized qstr with
/// a computed hash. The caller owns the returned dentry and parent lock.
unsafe fn create_lookup(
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
        let error = unsafe { bindings::rust_helper_namei_create_lookup_one(idmap, name, parent) };
        if error != 0 {
            return error_ptr(error);
        }
    } else {
        record(Stage::LookupPermission);
        // SAFETY: The caller supplies a live parent and initialized name.
        let error = unsafe { bindings::rust_helper_namei_create_lookup_noperm(name, parent) };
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
    let error = unsafe { bindings::rust_helper_namei_create_lock_parent(parent, killable) };
    if error != 0 {
        return error_ptr(error);
    }

    let error = reach(Stage::LookupChild);
    if error != 0 {
        // SAFETY: This path acquired the parent lock immediately above.
        unsafe { bindings::rust_helper_namei_create_unlock_parent(parent) };
        return error_ptr(error);
    }
    // SAFETY: The parent lock excludes conflicting directory operations.
    let child = unsafe { bindings::rust_helper_namei_create_lookup_child(parent, name) };
    if is_error(child) {
        // SAFETY: This path still owns the parent lock.
        unsafe { bindings::rust_helper_namei_create_unlock_parent(parent) };
    }
    child
}

/// Prepares a name for creation with permission checking.
///
/// # Safety
///
/// The namei contract for `parent` and `name` applies. On success, the caller
/// must eventually call `end_creating()` for the returned dentry.
#[export]
unsafe extern "C" fn start_creating(
    idmap: *mut MountIdmap,
    parent: *mut Dentry,
    name: *mut Qstr,
) -> *mut Dentry {
    // SAFETY: The production entry forwards the caller's namei contract.
    unsafe { create_lookup(idmap, parent, name, true, false) }
}

/// Prepares a name for creation with a killable parent lock.
///
/// # Safety
///
/// The contract matches [`start_creating`].
#[export]
unsafe extern "C" fn start_creating_killable(
    idmap: *mut MountIdmap,
    parent: *mut Dentry,
    name: *mut Qstr,
) -> *mut Dentry {
    // SAFETY: The production entry forwards the caller's namei contract.
    unsafe { create_lookup(idmap, parent, name, true, true) }
}

/// Prepares a name for creation without permission checking.
///
/// # Safety
///
/// The contract matches [`start_creating`].
#[export]
unsafe extern "C" fn start_creating_noperm(parent: *mut Dentry, name: *mut Qstr) -> *mut Dentry {
    // SAFETY: The production entry forwards the caller's namei contract.
    unsafe { create_lookup(ptr::null_mut(), parent, name, false, false) }
}

/// Validates an existing negative dentry for creation.
///
/// # Safety
///
/// `parent` must be a live directory and `child` must remain alive for this
/// call. On success, the caller owns the returned reference and parent lock.
#[export]
unsafe extern "C" fn start_creating_dentry(parent: *mut Dentry, child: *mut Dentry) -> *mut Dentry {
    let error = reach(Stage::ParentLock);
    if error != 0 {
        return error_ptr(error);
    }
    // SAFETY: The caller supplies a live parent directory.
    unsafe { bindings::rust_helper_namei_create_lock_parent(parent, false) };

    let error = reach(Stage::DentryState);
    if error != 0 {
        // SAFETY: This path acquired the parent lock above.
        unsafe { bindings::rust_helper_namei_create_unlock_parent(parent) };
        return error_ptr(error);
    }
    // SAFETY: The caller keeps the parent and child alive and the parent lock
    // is held.
    let dir = unsafe { bindings::rust_helper_namei_create_parent_inode(parent) };
    // SAFETY: The parent lock protects the directory validity checks.
    let invalid = unsafe {
        bindings::rust_helper_namei_create_is_dead(dir)
            || !bindings::rust_helper_namei_create_same_parent(parent, child)
            || !bindings::rust_helper_namei_create_is_hashed(child)
    };
    if invalid {
        // SAFETY: This path owns the parent lock.
        unsafe { bindings::rust_helper_namei_create_unlock_parent(parent) };
        return error_ptr(EINVAL);
    }
    // SAFETY: The parent lock protects the positive transition.
    let positive = unsafe { bindings::rust_helper_namei_create_is_positive(child) };
    if positive {
        // SAFETY: This path owns the parent lock.
        unsafe { bindings::rust_helper_namei_create_unlock_parent(parent) };
        return error_ptr(EEXIST);
    }
    // SAFETY: The child is valid and negative, so creation may pin it.
    unsafe { bindings::rust_helper_namei_create_dget(child) }
}

/// Creates a regular file through the filesystem callback.
///
/// # Safety
///
/// `dentry` must be a valid negative child returned by a creating helper. The
/// caller holds the parent lock and supplies delegated-inode storage with the
/// lifetime required by the VFS contract.
#[export]
unsafe extern "C" fn vfs_create(
    idmap: *mut MountIdmap,
    dentry: *mut Dentry,
    mode: Umode,
    delegated: *mut DelegatedInode,
) -> c_int {
    // SAFETY: A creating dentry has a live parent inode.
    let dir = unsafe { bindings::rust_helper_namei_create_parent_inode(dentry) };

    let error = reach(Stage::MayCreate);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller holds the parent lock and supplies a creation dentry.
    let error = unsafe { bindings::rust_helper_namei_create_may_create(idmap, dir, dentry) };
    if error != 0 {
        return error;
    }
    // SAFETY: The parent inode and its operation table remain live.
    if !unsafe { bindings::rust_helper_namei_create_has_create(dir) } {
        return EACCES;
    }

    let error = reach(Stage::PrepareMode);
    if error != 0 {
        return error;
    }
    // SAFETY: The parent inode remains live under the caller's parent lock.
    let mode = unsafe { bindings::rust_helper_namei_create_prepare_mode(idmap, dir, mode) };

    let error = reach(Stage::Security);
    if error != 0 {
        return error;
    }
    // SAFETY: The LSM hook receives the live directory, dentry, and final mode.
    let error = unsafe { bindings::rust_helper_namei_create_security(dir, dentry, mode) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::Delegation);
    if error != 0 {
        return error;
    }
    // SAFETY: The delegated-inode storage follows the VFS create contract.
    let error = unsafe { bindings::rust_helper_namei_create_break_deleg(dir, delegated) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::FilesystemCreate);
    if error != 0 {
        return error;
    }
    // SAFETY: The filesystem owns the create callback contract for this dentry.
    let error = unsafe { bindings::rust_helper_namei_create_fs_create(idmap, dir, dentry, mode) };
    if error != 0 {
        return error;
    }

    record(Stage::Notify);
    if !inject_failure(Stage::Notify) {
        // SAFETY: The filesystem create callback succeeded.
        unsafe { bindings::rust_helper_namei_create_fsnotify(dir, dentry) };
    }
    0
}

#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
/// Clears all creation test counters and failure state.
#[export]
extern "C" fn rust_namei_create_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
/// Arms one single-stage creation failure.
#[export]
extern "C" fn rust_namei_create_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
/// Returns the number of times a creation stage was reached.
#[export]
extern "C" fn rust_namei_create_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_NAMEI_CREATE_KUNIT_TEST)]
/// Returns the number of consumed creation failures.
#[export]
extern "C" fn rust_namei_create_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}
