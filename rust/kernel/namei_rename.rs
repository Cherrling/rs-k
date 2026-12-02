// SPDX-License-Identifier: GPL-2.0

//! Native rename orchestration.
//!
//! Rust owns rename lookup, rename-domain and dentry locking order, ancestor
//! trap detection, replacement and exchange validation, deletion and creation
//! checks, cross-directory permissions, child inode lock order, delegation
//! ordering, filesystem rename dispatch, dentry movement, notifications, and
//! every rollback and unlock path.
//!
//! C retains dentry, inode, qstr, idmap, delegated-inode, snapshot, and rename
//! data layouts. It also retains lookup, inode and rename-domain locking,
//! dentry state, LSM, lease, filesystem callback, relocation, mount, and
//! notification primitives plus the complete fallback.

use crate::bindings;
#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
use core::ffi::c_uint;
#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use core::{ffi::c_int, mem::MaybeUninit, ptr};
use macros::export;

type Dentry = bindings::dentry;
type Inode = bindings::inode;
type NameSnapshot = bindings::name_snapshot;
type Qstr = bindings::qstr;
type RenameData = bindings::renamedata;

const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EEXIST: c_int = -(bindings::EEXIST as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const EMLINK: c_int = -(bindings::EMLINK as c_int);
const ENOTEMPTY: c_int = -(bindings::ENOTEMPTY as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

const MAY_WRITE: c_int = bindings::MAY_WRITE as c_int;
const RENAME_EXCHANGE: u32 = bindings::RENAME_EXCHANGE;
const RENAME_NOREPLACE: u32 = bindings::RENAME_NOREPLACE;

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    LookupPermissionOld = 0,
    LookupPermissionNew = 1,
    RenameLock = 2,
    LookupOld = 3,
    LookupNew = 4,
    TrapCheck = 5,
    DentryState = 6,
    SourceTarget = 7,
    MayDeleteOld = 8,
    MayCreateOrDeleteNew = 9,
    CallbackCheck = 10,
    CrossDirPermission = 11,
    Security = 12,
    Snapshot = 13,
    ChildLock = 14,
    Swapfile = 15,
    Mountpoint = 16,
    LinkLimit = 17,
    SourceDirDelegation = 18,
    DestDirDelegation = 19,
    SourceDelegation = 20,
    TargetDelegation = 21,
    FilesystemRename = 22,
    Detach = 23,
    DentryMove = 24,
    Notify = 25,
}

#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::Notify as usize + 1;
#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_NAMEI_RENAME_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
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

#[cfg(not(CONFIG_NAMEI_RENAME_KUNIT_TEST))]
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

fn ptr_error<T>(value: *const T) -> c_int {
    // SAFETY: The helper only decodes an error pointer.
    unsafe { bindings::rust_helper_path_ptr_err(value.cast()) as c_int }
}

#[inline]
/// Returns the rename flags stored in the shared rename data.
///
/// # Safety
///
/// `rd` must point to a live, initialized `struct renamedata`.
unsafe fn flags(rd: *mut RenameData) -> u32 {
    // SAFETY: The caller supplies a live renamedata object.
    unsafe { bindings::rust_helper_namei_rename_flags(rd) }
}

#[inline]
/// Computes target lookup intent for replace and exchange operations.
///
/// # Safety
///
/// `rd` must point to a live, initialized `struct renamedata`.
unsafe fn target_lookup_flags(rd: *mut RenameData) -> c_int {
    // SAFETY: The caller supplies a live renamedata object.
    let flags = unsafe { flags(rd) };
    if flags & RENAME_EXCHANGE != 0 {
        return 0;
    }

    // SAFETY: These helpers expose the lookup intent ABI values.
    let mut target = unsafe {
        bindings::rust_helper_namei_rename_lookup_target()
            | bindings::rust_helper_namei_rename_lookup_create()
    };
    if flags & RENAME_NOREPLACE != 0 {
        // SAFETY: This helper exposes the exclusive lookup ABI value.
        target |= unsafe { bindings::rust_helper_namei_rename_lookup_excl_flag() };
    }
    target
}

/// Releases both rename-domain and parent inode locks.
///
/// # Safety
///
/// The caller must own the rename locks for both parent dentries.
unsafe fn unlock_names(old_parent: *mut Dentry, new_parent: *mut Dentry) {
    // SAFETY: The caller holds the rename locks for these parents.
    unsafe { bindings::rust_helper_namei_rename_unlock(old_parent, new_parent) };
}

/// Looks up both names and acquires their parent and rename-domain locks.
///
/// # Safety
///
/// `rd` must contain live parents and output fields. Both qstr objects must
/// meet the `start_renaming()` lookup contract.
unsafe fn lookup_and_lock_names(
    rd: *mut RenameData,
    lookup_flags: c_int,
    old_last: *mut Qstr,
    new_last: *mut Qstr,
) -> c_int {
    // SAFETY: The caller supplies live parent dentries.
    let old_parent = unsafe { bindings::rust_helper_namei_rename_old_parent(rd) };
    // SAFETY: The caller supplies live parent dentries.
    let new_parent = unsafe { bindings::rust_helper_namei_rename_new_parent(rd) };

    let error = reach(Stage::RenameLock);
    if error != 0 {
        return error;
    }
    // SAFETY: The renamedata parents follow the lock_rename() contract.
    let trap = unsafe { bindings::rust_helper_namei_rename_lock(old_parent, new_parent) };
    if is_error(trap) {
        return ptr_error(trap);
    }

    let error = reach(Stage::LookupOld);
    if error != 0 {
        // SAFETY: The path acquired the rename locks immediately above.
        unsafe { unlock_names(old_parent, new_parent) };
        return error;
    }
    // SAFETY: The rename locks protect both parent directories.
    let old_dentry = unsafe {
        bindings::rust_helper_namei_rename_lookup_excl(old_last, old_parent, lookup_flags)
    };
    if is_error(old_dentry) {
        // SAFETY: The path owns the rename locks.
        unsafe { unlock_names(old_parent, new_parent) };
        return ptr_error(old_dentry);
    }

    let error = reach(Stage::LookupNew);
    if error != 0 {
        // SAFETY: The old lookup returned a referenced dentry.
        unsafe { bindings::rust_helper_namei_rename_dput(old_dentry) };
        // SAFETY: The path owns the rename locks.
        unsafe { unlock_names(old_parent, new_parent) };
        return error;
    }
    // SAFETY: The rename locks protect both parent directories.
    let target_flags = unsafe { target_lookup_flags(rd) };
    // SAFETY: The rename locks protect both parent directories.
    let new_dentry = unsafe {
        bindings::rust_helper_namei_rename_lookup_excl(
            new_last,
            new_parent,
            lookup_flags | target_flags,
        )
    };
    if is_error(new_dentry) {
        // SAFETY: The lookups returned referenced dentries.
        unsafe {
            bindings::rust_helper_namei_rename_dput(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return ptr_error(new_dentry);
    }

    let error = reach(Stage::TrapCheck);
    if error != 0 {
        // SAFETY: The lookups returned referenced dentries.
        unsafe {
            bindings::rust_helper_namei_rename_dput(new_dentry);
            bindings::rust_helper_namei_rename_dput(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return error;
    }
    if old_dentry == trap {
        // SAFETY: The lookups returned referenced dentries.
        unsafe {
            bindings::rust_helper_namei_rename_dput(new_dentry);
            bindings::rust_helper_namei_rename_dput(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return EINVAL;
    }
    if new_dentry == trap {
        // SAFETY: The lookups returned referenced dentries.
        unsafe {
            bindings::rust_helper_namei_rename_dput(new_dentry);
            bindings::rust_helper_namei_rename_dput(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        // SAFETY: The caller supplies a live renamedata object.
        let exchange = unsafe { flags(rd) } & RENAME_EXCHANGE != 0;
        return if exchange { EINVAL } else { ENOTEMPTY };
    }

    // SAFETY: The caller supplies live renamedata storage.
    unsafe {
        bindings::rust_helper_namei_rename_set_old_dentry(rd, old_dentry);
        bindings::rust_helper_namei_rename_set_new_dentry(rd, new_dentry);
    }
    // SAFETY: end_renaming() consumes this stable parent reference.
    unsafe { bindings::rust_helper_namei_rename_dget(old_parent) };
    0
}

/// Looks up and locks both names for rename with permission checking.
///
/// # Safety
///
/// `rd` must contain live parent dentries and stable output storage. The final
/// qstrs must remain valid for this call. On success, the caller must pass
/// `rd` to [`end_renaming()`] after `vfs_rename()`.
#[export]
unsafe extern "C" fn start_renaming(
    rd: *mut RenameData,
    lookup_flags: c_int,
    old_last: *mut Qstr,
    new_last: *mut Qstr,
) -> c_int {
    // SAFETY: The caller supplies a live mount idmap.
    let idmap = unsafe { bindings::rust_helper_namei_rename_idmap(rd) };
    // SAFETY: The caller supplies live parent and qstr objects.
    let old_parent = unsafe { bindings::rust_helper_namei_rename_old_parent(rd) };
    // SAFETY: The caller supplies live parent and qstr objects.
    let new_parent = unsafe { bindings::rust_helper_namei_rename_new_parent(rd) };

    let error = reach(Stage::LookupPermissionOld);
    if error != 0 {
        return error;
    }
    // SAFETY: The default namei lookup contract applies to the old name.
    let error = unsafe { bindings::rust_helper_namei_rename_lookup(idmap, old_last, old_parent) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::LookupPermissionNew);
    if error != 0 {
        return error;
    }
    // SAFETY: The default namei lookup contract applies to the new name.
    let error = unsafe { bindings::rust_helper_namei_rename_lookup(idmap, new_last, new_parent) };
    if error != 0 {
        return error;
    }

    // SAFETY: The production entry forwards the caller's lock and lookup
    // contract.
    unsafe { lookup_and_lock_names(rd, lookup_flags, old_last, new_last) }
}

/// Looks up and locks both names when path resolution already checked
/// permissions.
///
/// # Safety
///
/// The contract matches `__start_renaming()` in the fallback implementation.
#[export]
unsafe extern "C" fn rust_namei_rename_start_no_permission(
    rd: *mut RenameData,
    lookup_flags: c_int,
    old_last: *mut Qstr,
    new_last: *mut Qstr,
) -> c_int {
    // SAFETY: The production caller forwards its prepared namei contract.
    unsafe { lookup_and_lock_names(rd, lookup_flags, old_last, new_last) }
}

/// Looks up a rename target and locks its parent with an existing source.
///
/// # Safety
///
/// `rd`, `old_dentry`, and `new_last` must meet the
/// `start_renaming_dentry()` contract.
unsafe fn lookup_and_lock_dentry(
    rd: *mut RenameData,
    lookup_flags: c_int,
    old_dentry: *mut Dentry,
    new_last: *mut Qstr,
) -> c_int {
    // SAFETY: The caller supplies a live target parent.
    let new_parent = unsafe { bindings::rust_helper_namei_rename_new_parent(rd) };
    let error = reach(Stage::RenameLock);
    if error != 0 {
        return error;
    }
    // SAFETY: The source dentry and target parent follow lock_rename_child().
    let trap = unsafe { bindings::rust_helper_namei_rename_lock_child(old_dentry, new_parent) };
    if is_error(trap) {
        return ptr_error(trap);
    }

    let error = reach(Stage::DentryState);
    if error != 0 {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return error;
    }
    // SAFETY: The rename locks protect source dentry state and parentage.
    let expected_old_parent = unsafe { bindings::rust_helper_namei_rename_old_parent(rd) };
    // SAFETY: The rename locks protect source dentry state and parentage.
    let invalid = unsafe {
        bindings::rust_helper_namei_rename_is_unhashed(old_dentry)
            || (!expected_old_parent.is_null()
                && !bindings::rust_helper_namei_rename_same_parent(expected_old_parent, old_dentry))
    };
    if invalid {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return EINVAL;
    }

    let error = reach(Stage::LookupNew);
    if error != 0 {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return error;
    }
    // SAFETY: The rename locks protect both parent directories.
    let target_flags = unsafe { target_lookup_flags(rd) };
    // SAFETY: The rename locks protect both parent directories.
    let new_dentry = unsafe {
        bindings::rust_helper_namei_rename_lookup_excl(
            new_last,
            new_parent,
            lookup_flags | target_flags,
        )
    };
    if is_error(new_dentry) {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return ptr_error(new_dentry);
    }

    let error = reach(Stage::TrapCheck);
    if error != 0 {
        // SAFETY: The target lookup returned a referenced dentry.
        unsafe {
            bindings::rust_helper_namei_rename_dput(new_dentry);
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return error;
    }
    if old_dentry == trap || new_dentry == trap {
        // SAFETY: The target lookup returned a referenced dentry.
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            bindings::rust_helper_namei_rename_dput(new_dentry);
            unlock_names(old_parent, new_parent);
        }
        if old_dentry == trap {
            return EINVAL;
        }
        // SAFETY: The caller supplies a live renamedata object.
        let exchange = unsafe { flags(rd) } & RENAME_EXCHANGE != 0;
        return if exchange { EINVAL } else { ENOTEMPTY };
    }

    // SAFETY: The source dentry remains live for this call.
    let old_parent = unsafe { bindings::rust_helper_namei_rename_parent_of(old_dentry) };
    // SAFETY: The caller supplies live renamedata storage.
    unsafe {
        bindings::rust_helper_namei_rename_set_old_dentry(
            rd,
            bindings::rust_helper_namei_rename_dget(old_dentry),
        );
        bindings::rust_helper_namei_rename_set_new_dentry(rd, new_dentry);
        bindings::rust_helper_namei_rename_set_old_parent(
            rd,
            bindings::rust_helper_namei_rename_dget(old_parent),
        );
    }
    0
}

/// Looks up the target and locks rename parents for an existing source.
///
/// # Safety
///
/// `rd`, `old_dentry`, and `new_last` follow the `start_renaming_dentry()`
/// contract. On success, the caller must eventually call [`end_renaming()`].
#[export]
unsafe extern "C" fn start_renaming_dentry(
    rd: *mut RenameData,
    lookup_flags: c_int,
    old_dentry: *mut Dentry,
    new_last: *mut Qstr,
) -> c_int {
    // SAFETY: The caller supplies a live mount idmap.
    let idmap = unsafe { bindings::rust_helper_namei_rename_idmap(rd) };
    // SAFETY: The caller supplies a live target parent.
    let new_parent = unsafe { bindings::rust_helper_namei_rename_new_parent(rd) };

    let error = reach(Stage::LookupPermissionNew);
    if error != 0 {
        return error;
    }
    // SAFETY: The default namei lookup contract applies to the target name.
    let error = unsafe { bindings::rust_helper_namei_rename_lookup(idmap, new_last, new_parent) };
    if error != 0 {
        return error;
    }

    // SAFETY: The production entry forwards the caller's lock and lookup
    // contract.
    unsafe { lookup_and_lock_dentry(rd, lookup_flags, old_dentry, new_last) }
}

/// Locks and validates two existing dentries for rename.
///
/// # Safety
///
/// `rd`, `old_dentry`, and `new_dentry` follow the
/// `start_renaming_two_dentries()` contract. On success, the caller must
/// eventually call [`end_renaming()`].
#[export]
unsafe extern "C" fn start_renaming_two_dentries(
    rd: *mut RenameData,
    old_dentry: *mut Dentry,
    new_dentry: *mut Dentry,
) -> c_int {
    // SAFETY: The caller supplies a live target parent.
    let new_parent = unsafe { bindings::rust_helper_namei_rename_new_parent(rd) };
    let error = reach(Stage::RenameLock);
    if error != 0 {
        return error;
    }
    // SAFETY: The source dentry and target parent follow lock_rename_child().
    let trap = unsafe { bindings::rust_helper_namei_rename_lock_child(old_dentry, new_parent) };
    if is_error(trap) {
        return ptr_error(trap);
    }

    let error = reach(Stage::DentryState);
    if error != 0 {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return error;
    }
    // SAFETY: The rename locks protect dentry state and parentage.
    let expected_old_parent = unsafe { bindings::rust_helper_namei_rename_old_parent(rd) };
    // SAFETY: The rename locks protect dentry state and parentage.
    let invalid = unsafe {
        bindings::rust_helper_namei_rename_is_unhashed(old_dentry)
            || (!expected_old_parent.is_null()
                && !bindings::rust_helper_namei_rename_same_parent(expected_old_parent, old_dentry))
            || bindings::rust_helper_namei_rename_is_unhashed(new_dentry)
            || !bindings::rust_helper_namei_rename_same_parent(new_parent, new_dentry)
    };
    if invalid {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return EINVAL;
    }

    let error = reach(Stage::TrapCheck);
    if error != 0 {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return error;
    }
    if old_dentry == trap {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return EINVAL;
    }
    if new_dentry == trap {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        // SAFETY: The caller supplies a live renamedata object.
        let exchange = unsafe { flags(rd) } & RENAME_EXCHANGE != 0;
        return if exchange { EINVAL } else { ENOTEMPTY };
    }

    // SAFETY: The validated target dentry remains live for this call.
    let positive = unsafe { bindings::rust_helper_namei_rename_is_positive(new_dentry) };
    // SAFETY: The caller supplies a live renamedata object.
    let noreplace = unsafe { flags(rd) } & RENAME_NOREPLACE != 0;
    if positive && noreplace {
        // SAFETY: The current source parent is locked by lock_rename_child().
        unsafe {
            let old_parent = bindings::rust_helper_namei_rename_parent_of(old_dentry);
            unlock_names(old_parent, new_parent);
        }
        return EEXIST;
    }

    // SAFETY: The source and target dentries remain live for this call.
    let old_parent = unsafe { bindings::rust_helper_namei_rename_parent_of(old_dentry) };
    // SAFETY: The caller supplies live renamedata storage.
    unsafe {
        bindings::rust_helper_namei_rename_set_old_dentry(
            rd,
            bindings::rust_helper_namei_rename_dget(old_dentry),
        );
        bindings::rust_helper_namei_rename_set_new_dentry(
            rd,
            bindings::rust_helper_namei_rename_dget(new_dentry),
        );
        bindings::rust_helper_namei_rename_set_old_parent(
            rd,
            bindings::rust_helper_namei_rename_dget(old_parent),
        );
    }
    0
}

/// Releases references and locks held by a successful rename preparation.
///
/// # Safety
///
/// `rd` must be the result of one successful rename preparation call and must
/// not be passed to this function more than once.
#[export]
unsafe extern "C" fn end_renaming(rd: *mut RenameData) {
    // SAFETY: The caller supplies a successfully prepared renamedata object.
    let old_parent = unsafe { bindings::rust_helper_namei_rename_old_parent(rd) };
    // SAFETY: The caller supplies a successfully prepared renamedata object.
    let new_parent = unsafe { bindings::rust_helper_namei_rename_new_parent(rd) };
    // SAFETY: The caller supplies a successfully prepared renamedata object.
    let old_dentry = unsafe { bindings::rust_helper_namei_rename_old_dentry(rd) };
    // SAFETY: The caller supplies a successfully prepared renamedata object.
    let new_dentry = unsafe { bindings::rust_helper_namei_rename_new_dentry(rd) };

    // SAFETY: The prepared rename owns both directory locks.
    unsafe { unlock_names(old_parent, new_parent) };
    // SAFETY: end_renaming() consumes the three preparation references.
    unsafe {
        bindings::rust_helper_namei_rename_dput(old_dentry);
        bindings::rust_helper_namei_rename_dput(new_dentry);
        bindings::rust_helper_namei_rename_dput(old_parent);
    }
}

struct RenameContext {
    rd: *mut RenameData,
    old_dir: *mut Inode,
    new_dir: *mut Inode,
    old_dentry: *mut Dentry,
    new_dentry: *mut Dentry,
    source: *mut Inode,
    target: *mut Inode,
    delegated: *mut bindings::delegated_inode,
    flags: u32,
    is_dir: bool,
    new_is_dir: bool,
    max_links: u32,
}

struct DentryReference(*mut Dentry);

impl Drop for DentryReference {
    fn drop(&mut self) {
        // SAFETY: This guard owns the additional dentry reference.
        unsafe { bindings::rust_helper_namei_rename_dput(self.0) };
    }
}

struct ChildLocks {
    source: *mut Inode,
    target: *mut Inode,
    unlock_source: bool,
    unlock_target: bool,
}

impl ChildLocks {
    /// Acquires all child inode locks selected by the caller.
    ///
    /// # Safety
    ///
    /// The source and optional target inodes must remain live while this guard
    /// exists. The caller must hold the rename-domain and parent locks.
    unsafe fn acquire(
        source: *mut Inode,
        target: *mut Inode,
        is_dir: bool,
        new_is_dir: bool,
        lock_old_subdir: bool,
        lock_new_subdir: bool,
    ) -> Self {
        let unlock_source = !is_dir || lock_old_subdir;
        let unlock_target = !target.is_null() && (!new_is_dir || lock_new_subdir);
        let locks = Self {
            source,
            target,
            unlock_source,
            unlock_target,
        };

        if is_dir {
            if lock_old_subdir {
                // SAFETY: The renamedata contract gives the source child lock.
                unsafe { bindings::rust_helper_namei_rename_lock_source_child(source) };
            }
            if !target.is_null() && (!new_is_dir || lock_new_subdir) {
                // SAFETY: The renamedata contract gives the target lock.
                unsafe { bindings::rust_helper_namei_rename_lock_target(target) };
            }
        } else if new_is_dir {
            if lock_new_subdir {
                // SAFETY: The renamedata contract gives the target child lock.
                unsafe { bindings::rust_helper_namei_rename_lock_target_child(target) };
            }
            // SAFETY: The renamedata contract gives the source lock.
            unsafe { bindings::rust_helper_namei_rename_lock_source(source) };
        } else {
            // SAFETY: The renamedata contract supplies both non-directories.
            unsafe { bindings::rust_helper_namei_rename_lock_two_nondirectories(source, target) };
        }
        locks
    }

    fn unlock_all(&mut self) {
        if self.unlock_source {
            // SAFETY: This guard owns the source child lock.
            unsafe { bindings::rust_helper_namei_rename_unlock_source(self.source) };
            self.unlock_source = false;
        }
        if self.unlock_target {
            // SAFETY: This guard owns the target child lock.
            unsafe { bindings::rust_helper_namei_rename_unlock_target(self.target) };
            self.unlock_target = false;
        }
    }
}

impl Drop for ChildLocks {
    fn drop(&mut self) {
        self.unlock_all();
    }
}

/// Completes rename work after taking the source name snapshot.
///
/// # Safety
///
/// Every pointer in `context` must remain live under the rename locks.
/// `snapshot` must refer to initialized snapshot storage.
unsafe fn rename_with_snapshot(context: &RenameContext, snapshot: *mut NameSnapshot) -> c_int {
    let rd = context.rd;
    let old_dir = context.old_dir;
    let new_dir = context.new_dir;
    let old_dentry = context.old_dentry;
    let new_dentry = context.new_dentry;
    let source = context.source;
    let target = context.target;
    let delegated = context.delegated;
    let flags = context.flags;
    let is_dir = context.is_dir;
    let new_is_dir = context.new_is_dir;
    let max_links = context.max_links;

    // SAFETY: This temporary reference keeps the target dentry live through
    // callback and notification cleanup.
    let new_reference =
        DentryReference(unsafe { bindings::rust_helper_namei_rename_dget(new_dentry) });

    let error = reach(Stage::ChildLock);
    if error != 0 {
        return error;
    }
    let lock_old_subdir = new_dir != old_dir;
    let lock_new_subdir = new_dir != old_dir || flags & RENAME_EXCHANGE == 0;
    // SAFETY: The rename locks keep both child inodes live.
    let mut child_locks = unsafe {
        ChildLocks::acquire(
            source,
            target,
            is_dir,
            new_is_dir,
            lock_old_subdir,
            lock_new_subdir,
        )
    };

    let error = reach(Stage::Swapfile);
    if error != 0 {
        return error;
    }
    // SAFETY: The source inode remains live under its lock.
    let source_is_swapfile = unsafe { bindings::rust_helper_namei_rename_is_swapfile(source) };
    // SAFETY: The target inode remains live under its lock when present.
    let target_is_swapfile =
        !target.is_null() && unsafe { bindings::rust_helper_namei_rename_is_swapfile(target) };
    if source_is_swapfile || target_is_swapfile {
        return EPERM;
    }

    let error = reach(Stage::Mountpoint);
    if error != 0 {
        return error;
    }
    // SAFETY: The parent locks keep both dentries stable.
    if unsafe {
        bindings::rust_helper_namei_rename_is_mountpoint(old_dentry)
            || bindings::rust_helper_namei_rename_is_mountpoint(new_dentry)
    } {
        return EBUSY;
    }

    if max_links != 0 && new_dir != old_dir {
        let error = reach(Stage::LinkLimit);
        if error != 0 {
            return error;
        }
        if is_dir && !new_is_dir {
            // SAFETY: The destination directory remains live under rename
            // locks.
            let links = unsafe { bindings::rust_helper_namei_rename_nlink(new_dir) };
            if links >= max_links {
                return EMLINK;
            }
        }
        if flags & RENAME_EXCHANGE != 0 && !is_dir && new_is_dir {
            // SAFETY: The source directory remains live under rename locks.
            let links = unsafe { bindings::rust_helper_namei_rename_nlink(old_dir) };
            if links >= max_links {
                return EMLINK;
            }
        }
    }

    let error = reach(Stage::SourceDirDelegation);
    if error != 0 {
        return error;
    }
    // SAFETY: The delegated-inode storage follows the VFS rename contract.
    let error = unsafe {
        bindings::rust_helper_namei_rename_source_dir_deleg(old_dir, old_dir == new_dir, delegated)
    };
    if error != 0 {
        return error;
    }

    if new_dir != old_dir {
        let error = reach(Stage::DestDirDelegation);
        if error != 0 {
            return error;
        }
        // SAFETY: The delegated-inode storage follows the VFS rename contract.
        let error =
            unsafe { bindings::rust_helper_namei_rename_dest_dir_deleg(new_dir, delegated) };
        if error != 0 {
            return error;
        }
    }

    if !is_dir {
        let error = reach(Stage::SourceDelegation);
        if error != 0 {
            return error;
        }
        // SAFETY: The delegated-inode storage follows the VFS rename contract.
        let error = unsafe { bindings::rust_helper_namei_rename_source_deleg(source, delegated) };
        if error != 0 {
            return error;
        }
    }

    if !target.is_null() && !new_is_dir {
        let error = reach(Stage::TargetDelegation);
        if error != 0 {
            return error;
        }
        // SAFETY: The delegated-inode storage follows the VFS rename contract.
        let error = unsafe { bindings::rust_helper_namei_rename_target_deleg(target, delegated) };
        if error != 0 {
            return error;
        }
    }

    let error = reach(Stage::FilesystemRename);
    if error != 0 {
        return error;
    }
    // SAFETY: The filesystem owns the rename callback contract for these
    // locked objects.
    let error = unsafe {
        bindings::rust_helper_namei_rename_fs_rename(rd, old_dir, new_dir, old_dentry, new_dentry)
    };
    if error != 0 {
        return error;
    }

    if flags & RENAME_EXCHANGE == 0 && !target.is_null() {
        record(Stage::Detach);
        if !inject_failure(Stage::Detach) {
            if is_dir {
                // SAFETY: The target inode remains live through new_reference.
                unsafe {
                    bindings::rust_helper_namei_rename_retire_directory_target(new_dentry, target)
                };
            }
            // SAFETY: The target dentry remains live through new_reference.
            unsafe { bindings::rust_helper_namei_rename_detach_mounts(new_dentry) };
        }
    }

    // SAFETY: The old directory remains live under its rename lock.
    if !unsafe { bindings::rust_helper_namei_rename_fs_does_d_move(old_dir) } {
        record(Stage::DentryMove);
        if !inject_failure(Stage::DentryMove) {
            if flags & RENAME_EXCHANGE == 0 {
                // SAFETY: Both dentries remain live and the callback
                // succeeded.
                unsafe { bindings::rust_helper_namei_rename_d_move(old_dentry, new_dentry) };
            } else {
                // SAFETY: Both dentries remain live and the callback
                // succeeded.
                unsafe { bindings::rust_helper_namei_rename_d_exchange(old_dentry, new_dentry) };
            }
        }
    }

    child_locks.unlock_all();
    drop(child_locks);
    drop(new_reference);

    record(Stage::Notify);
    if !inject_failure(Stage::Notify) {
        // SAFETY: The callback succeeded and the snapshot remains live.
        unsafe {
            bindings::rust_helper_namei_rename_notify(
                old_dir,
                new_dir,
                snapshot,
                is_dir,
                if flags & RENAME_EXCHANGE == 0 {
                    target
                } else {
                    ptr::null_mut()
                },
                old_dentry,
            )
        };
        if flags & RENAME_EXCHANGE != 0 {
            // SAFETY: The callback succeeded and both relocated dentries
            // remain live.
            unsafe {
                bindings::rust_helper_namei_rename_notify_exchange(
                    new_dir, old_dir, old_dentry, new_is_dir, new_dentry,
                )
            };
        }
    }

    0
}

/// Executes a prepared rename or exchange operation.
///
/// # Safety
///
/// `rd` must contain the live objects and held parent locks required by the
/// `vfs_rename()` contract.
unsafe fn rename_locked(rd: *mut RenameData) -> c_int {
    // SAFETY: The caller supplies a prepared renamedata object.
    let old_parent = unsafe { bindings::rust_helper_namei_rename_old_parent(rd) };
    // SAFETY: The caller supplies a prepared renamedata object.
    let new_parent = unsafe { bindings::rust_helper_namei_rename_new_parent(rd) };
    // SAFETY: The caller supplies a prepared renamedata object.
    let old_dentry = unsafe { bindings::rust_helper_namei_rename_old_dentry(rd) };
    // SAFETY: The caller supplies a prepared renamedata object.
    let new_dentry = unsafe { bindings::rust_helper_namei_rename_new_dentry(rd) };
    // SAFETY: The caller supplies a prepared renamedata object.
    let idmap = unsafe { bindings::rust_helper_namei_rename_idmap(rd) };
    // SAFETY: The caller supplies a prepared renamedata object.
    let delegated = unsafe { bindings::rust_helper_namei_rename_delegated(rd) };
    // SAFETY: The caller supplies a prepared renamedata object.
    let flags = unsafe { flags(rd) };

    // SAFETY: The prepared parent dentries remain live under rename locks.
    let old_dir = unsafe { bindings::rust_helper_namei_rename_parent_inode(old_parent) };
    // SAFETY: The prepared parent dentries remain live under rename locks.
    let new_dir = unsafe { bindings::rust_helper_namei_rename_parent_inode(new_parent) };
    // SAFETY: The prepared source dentry remains live under rename locks.
    let source = unsafe { bindings::rust_helper_namei_rename_dentry_inode(old_dentry) };
    // SAFETY: The prepared target dentry remains live under rename locks.
    let target = unsafe { bindings::rust_helper_namei_rename_dentry_inode(new_dentry) };
    // SAFETY: The prepared source dentry remains live under rename locks.
    let is_dir = unsafe { bindings::rust_helper_namei_rename_is_dir(old_dentry) };
    let mut new_is_dir = false;
    // SAFETY: The source inode remains live under rename locks.
    let max_links = unsafe { bindings::rust_helper_namei_rename_max_links(new_dir) };

    let error = reach(Stage::SourceTarget);
    if error != 0 {
        return error;
    }
    if source == target {
        return 0;
    }

    let error = reach(Stage::MayDeleteOld);
    if error != 0 {
        return error;
    }
    // SAFETY: The rename locks keep the source directory state stable.
    let error = unsafe {
        bindings::rust_helper_namei_rename_may_delete(idmap, old_dir, old_dentry, is_dir)
    };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::MayCreateOrDeleteNew);
    if error != 0 {
        return error;
    }
    let error = if target.is_null() {
        // SAFETY: The negative target is protected by the rename locks.
        unsafe { bindings::rust_helper_namei_rename_may_create(idmap, new_dir, new_dentry) }
    } else {
        // SAFETY: The positive target remains live under rename locks.
        new_is_dir = unsafe { bindings::rust_helper_namei_rename_is_dir(new_dentry) };
        let victim_is_dir = if flags & RENAME_EXCHANGE != 0 {
            new_is_dir
        } else {
            is_dir
        };
        // SAFETY: The target and destination directory remain live.
        unsafe {
            bindings::rust_helper_namei_rename_may_delete(idmap, new_dir, new_dentry, victim_is_dir)
        }
    };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::CallbackCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The source parent operation table remains live under rename
    // locks.
    if !unsafe { bindings::rust_helper_namei_rename_has_rename(old_dir) } {
        return EPERM;
    }

    let cross_dir_permission = new_dir != old_dir;
    if cross_dir_permission {
        let error = reach(Stage::CrossDirPermission);
        if error != 0 {
            return error;
        }
        if is_dir {
            // SAFETY: The source inode remains live under rename locks.
            let error =
                unsafe { bindings::rust_helper_namei_rename_permission(idmap, source, MAY_WRITE) };
            if error != 0 {
                return error;
            }
        }
        if flags & RENAME_EXCHANGE != 0 && new_is_dir {
            // SAFETY: The target inode remains live under rename locks.
            let error =
                unsafe { bindings::rust_helper_namei_rename_permission(idmap, target, MAY_WRITE) };
            if error != 0 {
                return error;
            }
        }
    }

    let error = reach(Stage::Security);
    if error != 0 {
        return error;
    }
    // SAFETY: The rename locks keep all four objects live.
    let error = unsafe {
        bindings::rust_helper_namei_rename_security(old_dir, old_dentry, new_dir, new_dentry, flags)
    };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::Snapshot);
    if error != 0 {
        return error;
    }
    let context = RenameContext {
        rd,
        old_dir,
        new_dir,
        old_dentry,
        new_dentry,
        source,
        target,
        delegated,
        flags,
        is_dir,
        new_is_dir,
        max_links,
    };
    let mut snapshot = MaybeUninit::<NameSnapshot>::uninit();
    // SAFETY: The helper initializes the complete snapshot storage.
    unsafe {
        bindings::rust_helper_namei_rename_snapshot(snapshot.as_mut_ptr(), old_dentry);
    }
    // SAFETY: The rename locks keep every object in the context live.
    let error = unsafe { rename_with_snapshot(&context, snapshot.as_mut_ptr()) };
    // SAFETY: The helper initialized the snapshot above and the caller owns it.
    unsafe {
        bindings::rust_helper_namei_rename_release_snapshot(snapshot.as_mut_ptr());
    }
    error
}

/// Renames or exchanges two filesystem objects.
///
/// # Safety
///
/// `rd` must contain two live parent dentries, live source and target
/// dentries, and all state required by the `vfs_rename()` contract. The caller
/// must hold the rename locks obtained by a rename preparation entry.
#[export]
unsafe extern "C" fn vfs_rename(rd: *mut RenameData) -> c_int {
    // SAFETY: The caller forwards the complete VFS rename contract.
    unsafe { rename_locked(rd) }
}

#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
/// Clears all rename test counters and failure state.
#[export]
extern "C" fn rust_namei_rename_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
/// Arms one single-stage rename failure.
#[export]
extern "C" fn rust_namei_rename_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
/// Returns the number of times a rename stage was reached.
#[export]
extern "C" fn rust_namei_rename_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_NAMEI_RENAME_KUNIT_TEST)]
/// Returns the number of consumed rename failures.
#[export]
extern "C" fn rust_namei_rename_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}
