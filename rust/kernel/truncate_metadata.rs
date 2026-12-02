// SPDX-License-Identifier: GPL-2.0

//! Native truncate and metadata commit orchestration.
//!
//! Rust owns truncate attribute construction, privilege removal, inode lock
//! sequencing, attribute validation, timestamp normalization, set-id and
//! privilege cleanup, idmapping validation, security and delegation ordering,
//! filesystem setattr dispatch, and notification ordering.
//!
//! C retains inode, dentry, idmap, attribute, file, and delegated-inode
//! layouts. It also retains locking, LSM, idmapping, delegation, filesystem
//! callbacks, filesystem notification, and simple-filesystem primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type DelegatedInode = bindings::delegated_inode;
type Dentry = bindings::dentry;
type File = bindings::file;
type Iattr = bindings::iattr;
type Inode = bindings::inode;
type MntIdmap = bindings::mnt_idmap;

const EIO: c_int = -(bindings::EIO as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);
const EOVERFLOW: c_int = -(bindings::EOVERFLOW as c_int);

const ATTR_MODE: c_uint = bindings::ATTR_MODE;
const ATTR_UID: c_uint = bindings::ATTR_UID;
const ATTR_GID: c_uint = bindings::ATTR_GID;
const ATTR_SIZE: c_uint = bindings::ATTR_SIZE;
const ATTR_ATIME_SET: c_uint = bindings::ATTR_ATIME_SET;
const ATTR_MTIME_SET: c_uint = bindings::ATTR_MTIME_SET;
const ATTR_CTIME_SET: c_uint = bindings::ATTR_CTIME_SET;
const ATTR_FORCE: c_uint = bindings::ATTR_FORCE;
const ATTR_KILL_SUID: c_uint = bindings::ATTR_KILL_SUID;
const ATTR_KILL_SGID: c_uint = bindings::ATTR_KILL_SGID;
const ATTR_FILE: c_uint = bindings::ATTR_FILE;
const ATTR_KILL_PRIV: c_uint = bindings::ATTR_KILL_PRIV;
const ATTR_DELEG: c_uint = bindings::ATTR_DELEG;

const S_IFMT: u16 = bindings::S_IFMT as u16;
const S_IFLNK: u16 = bindings::S_IFLNK as u16;
const S_ISUID: u16 = bindings::S_ISUID as u16;
const S_ISGID: u16 = bindings::S_ISGID as u16;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    DoEntry = 0,
    DoValidate = 1,
    DoFile = 2,
    DoNeedsPrivs = 3,
    DoKillPrivs = 4,
    DoLock = 5,
    DoNotify = 6,
    DoUnlock = 7,
    NotifyEntry = 8,
    NotifyLock = 9,
    NotifyMaySetattr = 10,
    NotifySymlink = 11,
    NotifyNoSec = 12,
    NotifyTime = 13,
    NotifyAtime = 14,
    NotifyCtime = 15,
    NotifyMtime = 16,
    NotifyNeedKill = 17,
    NotifyKillSuid = 18,
    NotifyKillSgid = 19,
    NotifyNoop = 20,
    NotifyUidMap = 21,
    NotifyGidMap = 22,
    NotifyUidValid = 23,
    NotifyGidValid = 24,
    NotifySecurity = 25,
    NotifyDeleg = 26,
    NotifySetattr = 27,
    NotifyFsnotify = 28,
    NotifyPost = 29,
}

#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::NotifyPost as usize + 1;
#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_TRUNCATE_METADATA_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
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

#[cfg(not(CONFIG_TRUNCATE_METADATA_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn reach(stage: Stage) -> c_int {
    record(stage);
    if inject_failure(stage) { EIO } else { 0 }
}

struct InodeGuard(*mut Inode);

impl InodeGuard {
    fn acquire(inode: *mut Inode) -> Result<Self, c_int> {
        // SAFETY: The caller supplied a live inode and this guard owns the
        // matching unlock after the killable lock operation succeeds.
        let error = unsafe { bindings::rust_helper_truncate_inode_lock_killable(inode) };
        if error == 0 {
            Ok(Self(inode))
        } else {
            Err(error)
        }
    }
}

impl Drop for InodeGuard {
    fn drop(&mut self) {
        // SAFETY: This guard acquired the inode write lock above.
        unsafe { bindings::rust_helper_truncate_inode_unlock(self.0) };
    }
}

#[inline]
fn is_symlink(mode: u16) -> bool {
    mode & S_IFMT == S_IFLNK
}

#[inline]
fn is_sxid(mode: u16) -> bool {
    mode & (S_ISUID | S_ISGID) != 0
}

/// Truncates a dentry and commits the resulting metadata changes.
///
/// # Safety
///
/// `idmap` and `dentry` must remain live for the operation. If `filp` is
/// non-null, it must remain live and refer to the same inode.
#[export]
unsafe extern "C" fn do_truncate(
    idmap: *mut MntIdmap,
    dentry: *mut Dentry,
    length: bindings::loff_t,
    time_attrs: c_uint,
    filp: *mut File,
) -> c_int {
    let error = reach(Stage::DoEntry);
    if error != 0 {
        return error;
    }
    if length < 0 {
        return EINVAL;
    }

    let error = reach(Stage::DoValidate);
    if error != 0 {
        return error;
    }
    let mut newattrs = Iattr {
        ia_size: length,
        ia_valid: ATTR_SIZE | time_attrs,
        ..Default::default()
    };

    let error = reach(Stage::DoFile);
    if error != 0 {
        return error;
    }
    if !filp.is_null() {
        newattrs.ia_file = filp;
        newattrs.ia_valid |= ATTR_FILE;
    }

    let error = reach(Stage::DoNeedsPrivs);
    if error != 0 {
        return error;
    }
    // SAFETY: The dentry and idmap remain live for this privilege query.
    let kill = unsafe { bindings::rust_helper_truncate_needs_remove_privs(idmap, dentry) };
    if kill < 0 {
        return kill;
    }

    let error = reach(Stage::DoKillPrivs);
    if error != 0 {
        return error;
    }
    if kill != 0 {
        newattrs.ia_valid |= kill as c_uint | ATTR_FORCE;
    }

    // SAFETY: The dentry remains live and points at the inode to lock.
    let inode = unsafe { bindings::rust_helper_truncate_dentry_inode(dentry) };
    let error = reach(Stage::DoLock);
    if error != 0 {
        return error;
    }
    let _inode = match InodeGuard::acquire(inode) {
        Ok(guard) => guard,
        Err(error) => return error,
    };

    let error = reach(Stage::DoNotify);
    if error != 0 {
        return error;
    }
    // SAFETY: The inode lock is held and all pointers remain live.
    let ret = unsafe { notify_change(idmap, dentry, &mut newattrs, core::ptr::null_mut()) };

    let error = reach(Stage::DoUnlock);
    if error != 0 { EIO } else { ret }
}

/// Applies validated metadata changes to a dentry.
///
/// # Safety
///
/// The caller must hold the affected inode's write lock. `idmap`, `dentry`,
/// and `attr` must remain live. `delegated_inode` may be null.
#[export]
unsafe extern "C" fn notify_change(
    idmap: *mut MntIdmap,
    dentry: *mut Dentry,
    attr: *mut Iattr,
    delegated_inode: *mut DelegatedInode,
) -> c_int {
    let error = reach(Stage::NotifyEntry);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller supplied a live dentry protected by the inode lock.
    let inode = unsafe { bindings::rust_helper_truncate_dentry_inode(dentry) };
    // SAFETY: The caller supplied a live inode whose write lock is held.
    unsafe { bindings::rust_helper_truncate_warn_unlocked(inode) };

    let error = reach(Stage::NotifyLock);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller supplied a live mutable attribute structure.
    let attr = unsafe { &mut *attr };
    let mut ia_valid = attr.ia_valid;
    // SAFETY: The inode remains live and the caller holds its write lock.
    let mode = unsafe { bindings::rust_helper_truncate_inode_mode(inode) };

    let error = reach(Stage::NotifyMaySetattr);
    if error != 0 {
        return error;
    }
    // SAFETY: The inode lock protects the attribute-bearing inode.
    let error = unsafe { bindings::rust_helper_truncate_may_setattr(idmap, inode, ia_valid) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::NotifySymlink);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_MODE != 0 && is_symlink(mode) {
        return EOPNOTSUPP;
    }

    let error = reach(Stage::NotifyNoSec);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_MODE != 0 && is_sxid(attr.ia_mode) {
        // SAFETY: The inode write lock protects the security flag.
        unsafe { bindings::rust_helper_truncate_clear_nosec(inode) };
    }

    let error = reach(Stage::NotifyTime);
    if error != 0 {
        return error;
    }
    // SAFETY: The inode remains live while its lock is held.
    let now = unsafe { bindings::rust_helper_truncate_current_time(inode) };

    let error = reach(Stage::NotifyAtime);
    if error != 0 {
        return error;
    }
    attr.ia_atime = if ia_valid & ATTR_ATIME_SET != 0 {
        // SAFETY: The inode remains live while its lock is held.
        unsafe { bindings::rust_helper_truncate_timestamp(attr.ia_atime, inode) }
    } else {
        now
    };

    let error = reach(Stage::NotifyCtime);
    if error != 0 {
        return error;
    }
    attr.ia_ctime = if ia_valid & ATTR_CTIME_SET != 0 {
        // SAFETY: The inode remains live while its lock is held.
        unsafe { bindings::rust_helper_truncate_timestamp(attr.ia_ctime, inode) }
    } else {
        now
    };

    let error = reach(Stage::NotifyMtime);
    if error != 0 {
        return error;
    }
    attr.ia_mtime = if ia_valid & ATTR_MTIME_SET != 0 {
        // SAFETY: The inode remains live while its lock is held.
        unsafe { bindings::rust_helper_truncate_timestamp(attr.ia_mtime, inode) }
    } else {
        now
    };

    let error = reach(Stage::NotifyNeedKill);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_KILL_PRIV != 0 {
        // SAFETY: The dentry and inode remain live under the inode lock.
        let need = unsafe { bindings::rust_helper_truncate_security_need_killpriv(dentry) };
        if need < 0 {
            return need;
        }
        if need == 0 {
            ia_valid &= !ATTR_KILL_PRIV;
            attr.ia_valid = ia_valid;
        }
    }

    let error = reach(Stage::NotifyKillSuid);
    if error != 0 {
        return error;
    }
    if ia_valid & (ATTR_KILL_SUID | ATTR_KILL_SGID) != 0 && ia_valid & ATTR_MODE != 0 {
        // SAFETY: The caller must preserve the original BUG contract.
        unsafe { bindings::rust_helper_truncate_bug() };
    }

    if ia_valid & ATTR_KILL_SUID != 0 && mode & S_ISUID != 0 {
        ia_valid |= ATTR_MODE;
        attr.ia_valid = ia_valid;
        attr.ia_mode = mode & !S_ISUID;
    }

    let error = reach(Stage::NotifyKillSgid);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_KILL_SGID != 0 && mode & S_ISGID != 0 {
        if ia_valid & ATTR_MODE == 0 {
            ia_valid |= ATTR_MODE;
            attr.ia_valid = ia_valid;
            attr.ia_mode = mode;
        }
        attr.ia_mode &= !S_ISGID;
    }

    let error = reach(Stage::NotifyNoop);
    if error != 0 {
        return error;
    }
    if attr.ia_valid & !(ATTR_KILL_SUID | ATTR_KILL_SGID) == 0 {
        return 0;
    }

    let error = reach(Stage::NotifyUidMap);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_UID != 0 {
        // SAFETY: ATTR_UID guarantees that the uid union member is selected.
        let vfsuid = unsafe { attr.__bindgen_anon_1.ia_vfsuid };
        // SAFETY: The inode and idmap remain live under the inode lock.
        if !unsafe { bindings::rust_helper_truncate_uid_has_mapping(idmap, inode, vfsuid) } {
            return EOVERFLOW;
        }
    }

    let error = reach(Stage::NotifyGidMap);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_GID != 0 {
        // SAFETY: ATTR_GID guarantees that the gid union member is selected.
        let vfsgid = unsafe { attr.__bindgen_anon_2.ia_vfsgid };
        // SAFETY: The inode and idmap remain live under the inode lock.
        if !unsafe { bindings::rust_helper_truncate_gid_has_mapping(idmap, inode, vfsgid) } {
            return EOVERFLOW;
        }
    }

    let error = reach(Stage::NotifyUidValid);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_UID == 0 {
        // SAFETY: The inode and idmap remain live under the inode lock.
        if !unsafe { bindings::rust_helper_truncate_uid_valid(idmap, inode) } {
            return EOVERFLOW;
        }
    }

    let error = reach(Stage::NotifyGidValid);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_GID == 0 {
        // SAFETY: The inode and idmap remain live under the inode lock.
        if !unsafe { bindings::rust_helper_truncate_gid_valid(idmap, inode) } {
            return EOVERFLOW;
        }
    }

    let error = reach(Stage::NotifySecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The dentry and attributes remain live under the inode lock.
    let error = unsafe { bindings::rust_helper_truncate_security_setattr(idmap, dentry, attr) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::NotifyDeleg);
    if error != 0 {
        return error;
    }
    if ia_valid & ATTR_DELEG == 0 {
        // SAFETY: The inode remains live and the optional output pointer is
        // the caller-owned delegation slot.
        let error =
            unsafe { bindings::rust_helper_truncate_try_break_deleg(inode, delegated_inode) };
        if error != 0 {
            return error;
        }
    }

    let error = reach(Stage::NotifySetattr);
    if error != 0 {
        return error;
    }
    // SAFETY: The inode lock is held and all callback arguments remain live.
    let error = unsafe {
        if bindings::rust_helper_truncate_has_setattr(inode) {
            bindings::rust_helper_truncate_fs_setattr(idmap, dentry, attr)
        } else {
            bindings::rust_helper_truncate_simple_setattr(idmap, dentry, attr)
        }
    };

    if error == 0 {
        record(Stage::NotifyFsnotify);
        // SAFETY: The filesystem callback completed without error.
        unsafe { bindings::rust_helper_truncate_notify(dentry, ia_valid) };
        record(Stage::NotifyPost);
        // SAFETY: The successful callback leaves the dentry and idmap live.
        unsafe { bindings::rust_helper_truncate_post_setattr(idmap, dentry, ia_valid) };
    }
    error
}

#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
/// Clears truncate stage and failure counters.
#[export]
extern "C" fn rust_truncate_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
/// Arms one truncate failure stage.
#[export]
extern "C" fn rust_truncate_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
/// Returns the number of times one truncate stage was reached.
#[export]
extern "C" fn rust_truncate_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)]
/// Returns the number of consumed truncate failures.
#[export]
extern "C" fn rust_truncate_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}
