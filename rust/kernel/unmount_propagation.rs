// SPDX-License-Identifier: GPL-2.0

//! Native unmount and propagation orchestration.
//!
//! Rust owns path-level unmount validation, expiry, forced-unmount
//! notification, root remount selection, namespace and mount locking,
//! busy checks, mount tree collection, propagation expansion, cover
//! selection, namespace accounting, detached queueing, and notifications.
//!
//! C retains mount, path, namespace, propagation, and list layouts. It also
//! retains security, capability, superblock, mountpoint, propagation,
//! notification, reference, and locking primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type ListHead = bindings::list_head;
type Mount = bindings::mount;
type Path = bindings::path;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

const UMOUNT_SYNC: c_uint = 1;
const UMOUNT_PROPAGATE: c_uint = 2;
const UMOUNT_COVER: c_uint = 4;

const MNT_DETACH: c_int = bindings::MNT_DETACH as c_int;
const MNT_EXPIRE: c_int = bindings::MNT_EXPIRE as c_int;
const MNT_FORCE: c_int = bindings::MNT_FORCE as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    CanEntry = 0,
    CanPermission = 1,
    CanMounted = 2,
    CanNamespace = 3,
    CanLocked = 4,
    CanForceCapability = 5,
    DoSecurity = 6,
    DoExpireRootFlags = 7,
    DoExpireLock = 8,
    DoExpireChildren = 9,
    DoExpireCount = 10,
    DoExpireMark = 11,
    DoForceCallback = 12,
    DoRootCheck = 13,
    DoRootCapability = 14,
    DoRootRemount = 15,
    DoNamespaceLock = 16,
    DoNamespaceCheck = 17,
    DoLockedCheck = 18,
    DoParentCheck = 19,
    DoEvent = 20,
    DoDetach = 21,
    DoShrink = 22,
    DoBusy = 23,
    DoSync = 24,
    DoPathDrop = 25,
    TreeEntry = 26,
    TreePropagateUnlock = 27,
    TreeGather = 28,
    TreeHideChildren = 29,
    TreePropagateGather = 30,
    TreeBulkPrivate = 31,
    TreeDrainEntry = 32,
    TreeExpireList = 33,
    TreeNamespaceAccounting = 34,
    TreeClearNamespace = 35,
    TreeSyncFlag = 36,
    TreeCover = 37,
    TreeDetach = 38,
    TreeQueue = 39,
    TreeNotify = 40,
}

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::TreeNotify as usize + 1;
#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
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

#[cfg(not(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn reach(stage: Stage) -> c_int {
    record(stage);
    if inject_failure(stage) { EIO } else { 0 }
}

struct NamespaceGuard;

impl NamespaceGuard {
    fn acquire() -> Self {
        // SAFETY: The caller is in a sleepable unmount context and this guard
        // owns the matching namespace unlock.
        unsafe { bindings::rust_helper_unmount_namespace_lock() };
        Self
    }
}

impl Drop for NamespaceGuard {
    fn drop(&mut self) {
        // SAFETY: This guard acquired the namespace semaphore above.
        unsafe { bindings::rust_helper_unmount_namespace_unlock() };
    }
}

struct MountGuard;

impl MountGuard {
    fn acquire() -> Self {
        // SAFETY: The caller either holds the namespace lock or performs one
        // protected count check and this guard owns the matching unlock.
        unsafe { bindings::rust_helper_unmount_mount_lock() };
        Self
    }
}

impl Drop for MountGuard {
    fn drop(&mut self) {
        // SAFETY: This guard acquired the mount lock above.
        unsafe { bindings::rust_helper_unmount_mount_unlock() };
    }
}

/// Checks whether one path can enter the unmount state machine.
///
/// # Safety
///
/// `path` must contain live mount and dentry references.
unsafe fn can_umount(path: *const Path, flags: c_int) -> c_int {
    let error = reach(Stage::CanEntry);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller supplied a live mounted path.
    let mnt = unsafe { bindings::rust_helper_unmount_real_mount(path) };

    let error = reach(Stage::CanPermission);
    if error != 0 {
        return error;
    }
    // SAFETY: The helper checks the current mount namespace capability.
    if !unsafe { bindings::rust_helper_unmount_may_mount() } {
        return EPERM;
    }

    let error = reach(Stage::CanMounted);
    if error != 0 {
        return error;
    }
    // SAFETY: The path remains live through validation.
    if !unsafe { bindings::rust_helper_unmount_path_mounted(path) } {
        return EINVAL;
    }

    let error = reach(Stage::CanNamespace);
    if error != 0 {
        return error;
    }
    // SAFETY: The mount remains live through validation.
    if !unsafe { bindings::rust_helper_unmount_check_mnt(mnt) } {
        return EINVAL;
    }

    let error = reach(Stage::CanLocked);
    if error != 0 {
        return error;
    }
    // SAFETY: The mount remains live through validation.
    if unsafe { bindings::rust_helper_unmount_locked(mnt) } {
        return EINVAL;
    }

    if flags & MNT_FORCE != 0 {
        let error = reach(Stage::CanForceCapability);
        if error != 0 {
            return error;
        }
        // SAFETY: The superblock remains live through path validation.
        let sb = unsafe { bindings::rust_helper_unmount_super(mnt) };
        // SAFETY: The helper checks the target superblock user namespace.
        if !unsafe { bindings::rust_helper_unmount_force_capable(sb) } {
            return EPERM;
        }
    }

    0
}

/// Executes one validated unmount request.
///
/// # Safety
///
/// `mnt` must remain live and belong to the current task's mount namespace.
/// The caller must not hold `namespace_sem` or the mount write lock.
unsafe fn do_umount(mnt: *mut Mount, flags: c_int) -> c_int {
    // SAFETY: The mount remains live through the operation.
    let sb = unsafe { bindings::rust_helper_unmount_super(mnt) };

    let error = reach(Stage::DoSecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The mount and superblock remain live for the security call.
    let ret = unsafe { bindings::rust_helper_unmount_security(mnt, flags) };
    if ret != 0 {
        return ret;
    }

    if flags & MNT_EXPIRE != 0 {
        let error = reach(Stage::DoExpireRootFlags);
        if error != 0 {
            return error;
        }
        // SAFETY: The mount remains live for the root comparison.
        if unsafe { bindings::rust_helper_unmount_current_root(mnt) }
            || flags & (MNT_FORCE | MNT_DETACH) != 0
        {
            return EINVAL;
        }

        let error = reach(Stage::DoExpireLock);
        if error != 0 {
            return error;
        }
        {
            let _mounts = MountGuard::acquire();

            let error = reach(Stage::DoExpireChildren);
            if error != 0 {
                return error;
            }
            // SAFETY: The mount lock protects child membership.
            if unsafe { bindings::rust_helper_unmount_has_children(mnt) } {
                return EBUSY;
            }

            let error = reach(Stage::DoExpireCount);
            if error != 0 {
                return error;
            }
            // SAFETY: The mount lock protects the reference count collection.
            if unsafe { bindings::rust_helper_unmount_count(mnt) } != 2 {
                return EBUSY;
            }
        }

        let error = reach(Stage::DoExpireMark);
        if error != 0 {
            return error;
        }
        // SAFETY: The mount remains live and owns its expiry mark. The helper
        // returns true when this request installed the mark.
        if unsafe { bindings::rust_helper_unmount_expiry_exchange(mnt) } {
            return EAGAIN;
        }
    }

    let error = reach(Stage::DoForceCallback);
    if error != 0 {
        return error;
    }
    if flags & MNT_FORCE != 0 {
        // SAFETY: The helper calls the optional superblock callback.
        unsafe { bindings::rust_helper_unmount_umount_begin(mnt) };
    }

    let error = reach(Stage::DoRootCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The mount remains live for the root comparison.
    if unsafe { bindings::rust_helper_unmount_current_root(mnt) } {
        if flags & MNT_DETACH == 0 {
            let error = reach(Stage::DoRootCapability);
            if error != 0 {
                return error;
            }
            // SAFETY: The superblock remains live for the capability check.
            if !unsafe { bindings::rust_helper_unmount_root_capable(sb) } {
                return EPERM;
            }
            let error = reach(Stage::DoRootRemount);
            if error != 0 {
                return error;
            }
            // SAFETY: The superblock remains live and the helper performs the
            // complete read-only remount sequence.
            return unsafe { bindings::rust_helper_unmount_root_remount(sb) };
        }
    }

    let error = reach(Stage::DoNamespaceLock);
    if error != 0 {
        return error;
    }
    let _namespace = NamespaceGuard::acquire();
    let _mounts = MountGuard::acquire();

    let error = reach(Stage::DoNamespaceCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The namespace lock protects namespace membership.
    if !unsafe { bindings::rust_helper_unmount_check_mnt(mnt) } {
        return EINVAL;
    }

    let error = reach(Stage::DoLockedCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The mount lock protects the locked flag transition.
    if unsafe { bindings::rust_helper_unmount_locked(mnt) } {
        return EINVAL;
    }

    let error = reach(Stage::DoParentCheck);
    if error != 0 {
        return error;
    }
    // SAFETY: The mount lock protects parent membership.
    if !unsafe { bindings::rust_helper_unmount_has_parent(mnt) } {
        return EINVAL;
    }

    // SAFETY: The caller holds the namespace and mount locks.
    unsafe { bindings::rust_helper_unmount_inc_event() };
    let error = reach(Stage::DoEvent);
    if error != 0 {
        return error;
    }

    if flags & MNT_DETACH != 0 {
        let error = reach(Stage::DoDetach);
        if error != 0 {
            return error;
        }
        // SAFETY: The locks remain held and the descriptor was validated.
        unsafe { umount_tree(mnt, UMOUNT_PROPAGATE) };
        return 0;
    }

    let error = reach(Stage::DoShrink);
    if error != 0 {
        return error;
    }
    // SAFETY: The locks remain held and the mount is still attached.
    unsafe { bindings::rust_helper_unmount_shrink_submounts(mnt) };

    let error = reach(Stage::DoBusy);
    if error != 0 {
        return error;
    }
    // SAFETY: The locks remain held for the propagation busy check.
    if unsafe { bindings::rust_helper_unmount_busy(mnt, 2) } {
        return EBUSY;
    }

    let error = reach(Stage::DoSync);
    if error != 0 {
        return error;
    }
    // SAFETY: The locks remain held and the descriptor was validated.
    unsafe { umount_tree(mnt, UMOUNT_PROPAGATE | UMOUNT_SYNC) };
    0
}

/// Unmounts a path and consumes its dentry and mount references.
///
/// # Safety
///
/// `path` must contain live references. The caller must transfer those
/// references to this function.
#[export]
unsafe extern "C" fn path_umount(path: *const Path, flags: c_int) -> c_int {
    // SAFETY: The caller supplied a live mounted path.
    let mnt = unsafe { bindings::rust_helper_unmount_real_mount(path) };
    // SAFETY: The caller transferred a live path and its references.
    let mut ret = unsafe { can_umount(path, flags) };
    if ret == 0 {
        // SAFETY: Validation succeeded and the mount remains live.
        ret = unsafe { do_umount(mnt, flags) };
    }

    let error = reach(Stage::DoPathDrop);
    // SAFETY: The caller transferred both path references and the original C
    // path deliberately avoids `path_put()` to preserve the expiry mark.
    unsafe {
        bindings::rust_helper_unmount_dput(path);
        bindings::rust_helper_unmount_mntput_no_expire(mnt);
    }
    if ret == 0 { error } else { ret }
}

/// Removes one mount tree and all propagation peers selected for teardown.
///
/// # Safety
///
/// The mount write lock and exclusive namespace lock must be held. `mnt` must
/// be a live attached mount from the current namespace.
#[export]
unsafe extern "C" fn umount_tree(mnt: *mut Mount, how: c_uint) {
    record(Stage::TreeEntry);
    let mut tmp_list = ListHead {
        next: core::ptr::null_mut(),
        prev: core::ptr::null_mut(),
    };
    // SAFETY: The temporary list is local stack storage.
    unsafe { bindings::rust_helper_unmount_init_list(&mut tmp_list) };

    if how & UMOUNT_PROPAGATE != 0 {
        record(Stage::TreePropagateUnlock);
        // SAFETY: The caller holds both mount and namespace locks.
        unsafe { bindings::rust_helper_unmount_propagate_unlock(mnt) };
    }

    let mut p = mnt;
    while !p.is_null() {
        record(Stage::TreeGather);
        // SAFETY: `p` is a live node in the requested tree.
        unsafe { bindings::rust_helper_unmount_warn_marked(p) };
        // SAFETY: The mount lock protects the unmount flag.
        unsafe { bindings::rust_helper_unmount_mark(p) };
        // SAFETY: The mount lock protects namespace membership.
        if unsafe { bindings::rust_helper_unmount_ns_attached(p) } {
            // SAFETY: The mount lock protects namespace membership.
            unsafe { bindings::rust_helper_unmount_move_from_ns(p) };
        }
        // SAFETY: The local list owns temporary membership until drain.
        unsafe { bindings::rust_helper_unmount_add_tail(&mut tmp_list, p) };
        // SAFETY: `p` remains live and `mnt` is the traversal root.
        p = unsafe { bindings::rust_helper_unmount_next(p, mnt) };
    }

    record(Stage::TreeHideChildren);
    // SAFETY: The temporary list is nonempty and holds live mounts.
    p = unsafe { bindings::rust_helper_unmount_first(&mut tmp_list) };
    while !p.is_null() {
        // SAFETY: The mount lock protects child membership.
        unsafe { bindings::rust_helper_unmount_hide(p) };
        // SAFETY: `p` remains live in the temporary list.
        p = unsafe { bindings::rust_helper_unmount_next_in_list(p, &mut tmp_list) };
    }

    if how & UMOUNT_PROPAGATE != 0 {
        record(Stage::TreePropagateGather);
        // SAFETY: The propagation primitive extends the temporary set under
        // both required locks.
        unsafe { bindings::rust_helper_unmount_propagate(&mut tmp_list) };
    }

    record(Stage::TreeBulkPrivate);
    // SAFETY: The temporary list contains the complete detached set.
    unsafe { bindings::rust_helper_unmount_bulk_make_private(&mut tmp_list) };

    // SAFETY: The list remains protected by the caller's locks.
    while !unsafe { bindings::rust_helper_unmount_list_empty(&mut tmp_list) } {
        record(Stage::TreeDrainEntry);
        // SAFETY: The nonempty list contains one live first mount.
        p = unsafe { bindings::rust_helper_unmount_first(&mut tmp_list) };

        record(Stage::TreeExpireList);
        // SAFETY: The mount lock protects expiry and temporary list fields.
        unsafe {
            bindings::rust_helper_unmount_del_expire(p);
            bindings::rust_helper_unmount_del_list(p);
        }

        // SAFETY: The mount lock protects the namespace pointer.
        let ns = unsafe { bindings::rust_helper_unmount_ns(p) };
        if !ns.is_null() {
            record(Stage::TreeNamespaceAccounting);
            // SAFETY: The namespace remains live while listed by the mount.
            unsafe {
                bindings::rust_helper_unmount_dec_nr_mounts(ns);
                bindings::rust_helper_unmount_touch_ns(ns);
            }
        }

        record(Stage::TreeClearNamespace);
        // SAFETY: The mount lock protects this namespace publication.
        unsafe { bindings::rust_helper_unmount_clear_ns(p) };

        if how & UMOUNT_SYNC != 0 {
            record(Stage::TreeSyncFlag);
            // SAFETY: The mount lock protects the mount flags.
            unsafe { bindings::rust_helper_unmount_set_sync(p) };
        }

        // SAFETY: The mount lock protects parent membership.
        if unsafe { bindings::rust_helper_unmount_has_parent(p) } {
            let mut cover = false;
            if how & UMOUNT_SYNC == 0 {
                // SAFETY: The mount lock protects the parent and its flags.
                if unsafe { bindings::rust_helper_unmount_parent_umount(p) } {
                    // SAFETY: The mount lock protects the locked flag.
                    cover = how & UMOUNT_COVER != 0
                        || unsafe { bindings::rust_helper_unmount_locked(p) };
                }
            }
            if cover {
                record(Stage::TreeCover);
                // SAFETY: The mount lock protects cover publication.
                unsafe { bindings::rust_helper_unmount_leave_cover(p) };
            }
            record(Stage::TreeDetach);
            // SAFETY: The mount lock protects detachment fields.
            unsafe { bindings::rust_helper_unmount_detach(p) };
        }

        record(Stage::TreeQueue);
        // SAFETY: The detached mount is ready for namespace unlock cleanup.
        unsafe { bindings::rust_helper_unmount_queue(p) };
        record(Stage::TreeNotify);
        // SAFETY: The namespace pointer was cleared before notification.
        unsafe { bindings::rust_helper_unmount_notify(p) };
    }
}

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
/// Clears unmount stage and failure counters.
#[export]
extern "C" fn rust_unmount_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
/// Arms one unmount failure stage.
#[export]
extern "C" fn rust_unmount_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
/// Returns the number of times one unmount stage was reached.
#[export]
extern "C" fn rust_unmount_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
/// Returns the number of consumed unmount failures.
#[export]
extern "C" fn rust_unmount_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)]
/// Runs the production tree teardown under the required locks.
///
/// # Safety
///
/// `mnt` must be a live attached mount from the current namespace.
#[export]
unsafe extern "C" fn rust_unmount_test_tree(mnt: *mut Mount, how: c_uint) {
    let _namespace = NamespaceGuard::acquire();
    let _mounts = MountGuard::acquire();
    // SAFETY: The test supplied a live attached mount and this function holds
    // the same locks as the production callers.
    unsafe { umount_tree(mnt, how) };
}
