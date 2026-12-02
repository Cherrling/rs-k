// SPDX-License-Identifier: GPL-2.0

//! Native hard-link and symbolic-link mutation orchestration.
//!
//! Rust owns creation validation, hard-link eligibility, source inode locking,
//! link-count and tmpfile state transitions, security and delegation ordering,
//! filesystem callback dispatch, notification ordering, and every unlock and
//! rollback path.
//!
//! C retains dentry, inode, idmap, and delegated-inode layouts. It also retains
//! permission, LSM, lease, inode locking, filesystem callback, and fsnotify
//! primitives plus the complete fallback.

use crate::bindings;
use core::ffi::c_int;
#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
use core::ffi::c_uint;
#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type DelegatedInode = bindings::delegated_inode;
type Dentry = bindings::dentry;
type Inode = bindings::inode;
type MountIdmap = bindings::mnt_idmap;

const EIO: c_int = -(bindings::EIO as c_int);
const EMLINK: c_int = -(bindings::EMLINK as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);
const EXDEV: c_int = -(bindings::EXDEV as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    LinkSourceInode = 0,
    LinkMayCreate = 1,
    LinkSameSuperblock = 2,
    LinkInodeFlags = 3,
    LinkIdmap = 4,
    LinkCallbackCheck = 5,
    LinkDirectory = 6,
    LinkSecurity = 7,
    LinkTargetLock = 8,
    LinkCount = 9,
    LinkLimit = 10,
    LinkDirDelegation = 11,
    LinkInodeDelegation = 12,
    LinkFilesystem = 13,
    LinkableClear = 14,
    LinkNotify = 15,
    SymlinkMayCreate = 16,
    SymlinkCallbackCheck = 17,
    SymlinkSecurity = 18,
    SymlinkDelegation = 19,
    SymlinkFilesystem = 20,
    SymlinkNotify = 21,
}

#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::SymlinkNotify as usize + 1;
#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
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

#[cfg(not(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn reach(stage: Stage) -> c_int {
    record(stage);
    if inject_failure(stage) { EIO } else { 0 }
}

/// Runs hard-link policy while the source inode is locked.
///
/// # Safety
///
/// The caller holds `dir->i_rwsem` exclusively, holds `inode->i_rwsem`
/// exclusively, and keeps all dentries and delegated-inode storage live.
unsafe fn link_locked(
    old_dentry: *mut Dentry,
    dir: *mut Inode,
    new_dentry: *mut Dentry,
    inode: *mut Inode,
    max_links: u32,
    delegated: *mut DelegatedInode,
) -> c_int {
    let error = reach(Stage::LinkCount);
    if error != 0 {
        return error;
    }
    // SAFETY: The source inode lock keeps link count and state stable.
    let nlink = unsafe { bindings::rust_helper_namei_link_nlink(inode) };
    // SAFETY: The source inode lock keeps I_LINKABLE stable.
    let linkable = unsafe { bindings::rust_helper_namei_link_is_linkable(inode) };
    if nlink == 0 && !linkable {
        return ENOENT;
    }

    let error = reach(Stage::LinkLimit);
    if error != 0 {
        return error;
    }
    if max_links != 0 && nlink >= max_links {
        return EMLINK;
    }

    let error = reach(Stage::LinkDirDelegation);
    if error != 0 {
        return error;
    }
    // SAFETY: The delegated-inode storage follows the VFS link contract.
    let error = unsafe { bindings::rust_helper_namei_link_dir_deleg(dir, delegated) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::LinkInodeDelegation);
    if error != 0 {
        return error;
    }
    // SAFETY: The source inode lock keeps the delegation target stable.
    let error = unsafe { bindings::rust_helper_namei_link_inode_deleg(inode, delegated) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::LinkFilesystem);
    if error != 0 {
        return error;
    }
    // SAFETY: The filesystem owns the link callback contract for both dentries.
    let error = unsafe { bindings::rust_helper_namei_link_fs_link(old_dentry, dir, new_dentry) };
    if error != 0 {
        return error;
    }

    record(Stage::LinkableClear);
    if linkable {
        // SAFETY: The source inode lock and the filesystem callback make the
        // successful tmpfile-link transition stable.
        unsafe { bindings::rust_helper_namei_link_clear_linkable(inode) };
    }
    0
}

/// Creates a hard link to an existing filesystem object.
///
/// # Safety
///
/// The caller holds `dir->i_rwsem` exclusively. `old_dentry` must be positive,
/// `new_dentry` must be a live child of `dir`, and both dentries must remain
/// live for this call. The delegated-inode storage follows the VFS contract.
#[export]
unsafe extern "C" fn vfs_link(
    old_dentry: *mut Dentry,
    idmap: *mut MountIdmap,
    dir: *mut Inode,
    new_dentry: *mut Dentry,
    delegated: *mut DelegatedInode,
) -> c_int {
    // SAFETY: The caller supplies a positive source dentry.
    let inode = unsafe { bindings::rust_helper_namei_link_source_inode(old_dentry) };
    let error = reach(Stage::LinkSourceInode);
    if error != 0 {
        return error;
    }
    if inode.is_null() {
        return ENOENT;
    }
    // SAFETY: The destination directory remains live under the caller's lock.
    let max_links = unsafe { bindings::rust_helper_namei_link_max_links(dir) };

    let error = reach(Stage::LinkMayCreate);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller holds the destination parent lock and supplies a
    // negative destination dentry.
    let error = unsafe { bindings::rust_helper_namei_link_may_create(idmap, dir, new_dentry) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::LinkSameSuperblock);
    if error != 0 {
        return error;
    }
    // SAFETY: Both inodes remain live for this call.
    if !unsafe { bindings::rust_helper_namei_link_same_superblock(dir, inode) } {
        return EXDEV;
    }

    let error = reach(Stage::LinkInodeFlags);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller pins the source dentry and its inode.
    if unsafe { bindings::rust_helper_namei_link_has_ineligible_flags(inode) } {
        return EPERM;
    }

    let error = reach(Stage::LinkIdmap);
    if error != 0 {
        return error;
    }
    // SAFETY: The idmap and source inode remain live for this call.
    if unsafe { bindings::rust_helper_namei_link_has_unmapped_id(idmap, inode) } {
        return EPERM;
    }

    let error = reach(Stage::LinkCallbackCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The destination parent lock keeps its operation table stable.
    if !unsafe { bindings::rust_helper_namei_link_has_link(dir) } {
        return EPERM;
    }

    let error = reach(Stage::LinkDirectory);
    if error != 0 {
        return error;
    }
    // SAFETY: The source dentry remains live and positive.
    if unsafe { bindings::rust_helper_namei_link_is_dir(inode) } {
        return EPERM;
    }

    let error = reach(Stage::LinkSecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The LSM hook receives the live source and destination objects.
    let error = unsafe { bindings::rust_helper_namei_link_security(old_dentry, dir, new_dentry) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::LinkTargetLock);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller pins the source inode for the complete VFS link call.
    unsafe { bindings::rust_helper_namei_link_lock_inode(inode) };
    // SAFETY: This path acquired the source inode lock immediately above.
    let error = unsafe { link_locked(old_dentry, dir, new_dentry, inode, max_links, delegated) };
    // SAFETY: This path owns the source inode lock.
    unsafe { bindings::rust_helper_namei_link_unlock_inode(inode) };
    if error != 0 {
        return error;
    }

    record(Stage::LinkNotify);
    if !inject_failure(Stage::LinkNotify) {
        // SAFETY: The filesystem link callback succeeded and all dentries
        // remain live for notification.
        unsafe { bindings::rust_helper_namei_link_fsnotify(dir, inode, new_dentry) };
    }
    0
}

/// Creates a symbolic link in a locked parent directory.
///
/// # Safety
///
/// The caller holds `dir->i_rwsem` exclusively. `dentry` must be a live child
/// of `dir`, `oldname` must remain valid for this call, and the delegated-inode
/// storage follows the VFS contract.
#[export]
unsafe extern "C" fn vfs_symlink(
    idmap: *mut MountIdmap,
    dir: *mut Inode,
    dentry: *mut Dentry,
    oldname: *const u8,
    delegated: *mut DelegatedInode,
) -> c_int {
    let error = reach(Stage::SymlinkMayCreate);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller holds the destination parent lock and supplies a
    // negative destination dentry.
    let error = unsafe { bindings::rust_helper_namei_symlink_may_create(idmap, dir, dentry) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::SymlinkCallbackCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The destination parent lock keeps its operation table stable.
    if !unsafe { bindings::rust_helper_namei_symlink_has_callback(dir) } {
        return EPERM;
    }

    let error = reach(Stage::SymlinkSecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The LSM hook receives the live directory, dentry, and target.
    let error = unsafe { bindings::rust_helper_namei_symlink_security(dir, dentry, oldname) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::SymlinkDelegation);
    if error != 0 {
        return error;
    }
    // SAFETY: The delegated-inode storage follows the VFS symlink contract.
    let error = unsafe { bindings::rust_helper_namei_symlink_dir_deleg(dir, delegated) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::SymlinkFilesystem);
    if error != 0 {
        return error;
    }
    // SAFETY: The filesystem owns the symlink callback contract.
    let error =
        unsafe { bindings::rust_helper_namei_symlink_fs_symlink(idmap, dir, dentry, oldname) };
    if error != 0 {
        return error;
    }

    record(Stage::SymlinkNotify);
    if !inject_failure(Stage::SymlinkNotify) {
        // SAFETY: The filesystem symlink callback succeeded and the dentry
        // remains live for notification.
        unsafe { bindings::rust_helper_namei_symlink_fsnotify(dir, dentry) };
    }
    0
}

#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
/// Clears all link and symlink test counters and failure state.
#[export]
extern "C" fn rust_namei_link_symlink_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
/// Arms one single-stage link or symlink failure.
#[export]
extern "C" fn rust_namei_link_symlink_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
/// Returns the number of times a link or symlink stage was reached.
#[export]
extern "C" fn rust_namei_link_symlink_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)]
/// Returns the number of consumed link and symlink failures.
#[export]
extern "C" fn rust_namei_link_symlink_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}
