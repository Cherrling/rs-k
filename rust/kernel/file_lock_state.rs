// SPDX-License-Identifier: GPL-2.0-only

//! Native file-lock state.
//!
//! Rust directly defines POSIX lock testing and application, blocked-request
//! removal, VFS lock dispatch, and inode lock presence checks. C retains the
//! lock layouts, context and global locks, global lock lists, deadlock walk,
//! callback interfaces, allocation, wait and wake primitives, and fallback.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Context = bindings::file_lock_context;
type Core = bindings::file_lock_core;
type File = bindings::file;
type Inode = bindings::inode;
type Lock = bindings::file_lock;
type ListHead = bindings::list_head;
type Loff = bindings::loff_t;

const F_UNLCK: u8 = bindings::F_UNLCK as u8;
const F_GETLK: c_uint = bindings::F_GETLK;

const FL_ACCESS: c_uint = 1 << 3;
const FL_EXISTS: c_uint = 1 << 4;
const FL_SLEEP: c_uint = 1 << 7;
const FILE_LOCK_DEFERRED: c_int = bindings::FILE_LOCK_DEFERRED as c_int;
const OFFSET_MAX: Loff = Loff::MAX;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    PosixTestEntry = 0,
    PosixTestContext = 1,
    PosixTestLocked = 2,
    PosixTestExpire = 3,
    PosixTestConflict = 4,
    PosixTestCopy = 5,
    PosixTestEmpty = 6,
    DeleteBlockEntry = 7,
    DeleteBlockEmpty = 8,
    DeleteBlockLocked = 9,
    DeleteBlockStatus = 10,
    DeleteBlockWake = 11,
    DeleteBlockUnlink = 12,
    DeleteBlockUnlocked = 13,
    PosixLockEntry = 14,
    PosixLockContext = 15,
    PosixLockAlloc = 16,
    PosixLockConflict = 17,
    PosixLockDeferred = 18,
    PosixLockExpire = 19,
    PosixLockMerge = 20,
    PosixLockReplace = 21,
    PosixLockSplit = 22,
    PosixLockCleanup = 23,
    VfsTestEntry = 24,
    VfsLockEntry = 25,
    VfsCancelEntry = 26,
    InodeHasLocksEntry = 27,
}

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 28;
#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
    {
        // SAFETY: This test-only observation reads the current task pointer.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_FILE_LOCK_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    // SAFETY: This test-only control reads the current task pointer.
    let current = unsafe { bindings::get_current() } as usize;
    if TEST_TASK.load(Ordering::Acquire) != current {
        return false;
    }

    if NEXT_FAILURE
        .compare_exchange(
            stage as u32,
            NO_FAILURE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        )
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_FILE_LOCK_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

fn file_inode(file: *mut File) -> *mut Inode {
    // SAFETY: The caller supplies a live file.
    unsafe { bindings::rust_helper_file_lock_inode(file) }
}

fn context(inode: *mut Inode) -> *mut Context {
    // SAFETY: The caller supplies a live inode.
    unsafe { bindings::rust_helper_file_lock_context(inode) }
}

fn get_context(inode: *mut Inode, lock_type: u8) -> *mut Context {
    // SAFETY: The caller supplies a live inode.
    unsafe { bindings::rust_helper_file_lock_get_context(inode, c_uint::from(lock_type)) }
}

fn posix_first(ctx: *mut Context) -> *mut Lock {
    // SAFETY: The caller supplies a live lock context.
    unsafe { bindings::rust_helper_file_lock_posix_first(ctx) }
}

fn next(ctx: *mut Context, lock: *mut Lock) -> *mut Lock {
    // SAFETY: The caller supplies a live lock context and linked lock.
    unsafe { bindings::rust_helper_file_lock_next(ctx, lock) }
}

fn same_owner(first: *mut Lock, second: *mut Lock) -> bool {
    // SAFETY: The caller supplies live locks.
    unsafe { bindings::rust_helper_file_lock_same_owner(first, second) }
}

fn posix_conflict(first: *mut Lock, second: *mut Lock) -> bool {
    // SAFETY: The caller supplies live locks.
    unsafe { bindings::rust_helper_file_lock_posix_conflict(first, second) }
}

fn posix_test_conflict(first: *mut Lock, second: *mut Lock) -> bool {
    // SAFETY: The caller supplies live locks.
    unsafe { bindings::rust_helper_file_lock_posix_test_conflict(first, second) }
}

fn expirable(lock: *mut Lock) -> bool {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_expirable(lock) }
}

fn expire(lock: *mut Lock) {
    // SAFETY: The caller released the context and global locks.
    unsafe { bindings::rust_helper_file_lock_expire(lock) };
}

fn alloc() -> *mut Lock {
    // SAFETY: This helper has no caller preconditions.
    unsafe { bindings::rust_helper_file_lock_alloc() }
}

fn free(lock: *mut Lock) {
    // SAFETY: The caller owns one unreferenced lock.
    unsafe { bindings::rust_helper_file_lock_free(lock) };
}

fn copy(dst: *mut Lock, src: *mut Lock) {
    // SAFETY: The caller supplies a fresh destination and live source.
    unsafe { bindings::rust_helper_file_lock_copy(dst, src) };
}

fn copy_conflock(dst: *mut Lock, src: *mut Lock) {
    // SAFETY: The caller supplies a fresh destination and live source.
    unsafe { bindings::rust_helper_file_lock_copy_conflock(dst, src) };
}

fn move_blocks(dst: *mut Lock, src: *mut Lock) {
    // SAFETY: The caller holds the context lock and owns both locks.
    unsafe { bindings::rust_helper_file_lock_move_blocks(dst, src) };
}

fn dispose_init(dispose: *mut ListHead) {
    // SAFETY: The caller supplies writable storage for one list head.
    unsafe { bindings::rust_helper_file_lock_dispose_init(dispose) };
}

fn insert_before(lock: *mut Lock, before: *mut Lock) {
    // SAFETY: The caller holds the context lock and live adjacent locks.
    unsafe { bindings::rust_helper_file_lock_insert_before(lock, before) };
}

fn insert_tail(ctx: *mut Context, lock: *mut Lock) {
    // SAFETY: The caller holds the context lock and a live lock.
    unsafe { bindings::rust_helper_file_lock_insert_tail(ctx, lock) };
}

fn delete(lock: *mut Lock, dispose: *mut ListHead) {
    // SAFETY: The caller holds the context lock and owns the list head.
    unsafe { bindings::rust_helper_file_lock_delete(lock, dispose) };
}

fn dispose(dispose: *mut ListHead) {
    // SAFETY: The caller owns the private disposal list.
    unsafe { bindings::rust_helper_file_lock_dispose(dispose) };
}

fn wake_blocks(lock: *mut Lock) {
    // SAFETY: The caller holds the context lock.
    unsafe { bindings::rust_helper_file_lock_wake_blocks(lock) };
}

fn ctx_lock(ctx: *mut Context) {
    // SAFETY: The caller supplies a live lock context.
    unsafe { bindings::rust_helper_file_lock_ctx_lock(ctx) };
}

fn ctx_unlock(ctx: *mut Context) {
    // SAFETY: The caller holds the context lock.
    unsafe { bindings::rust_helper_file_lock_ctx_unlock(ctx) };
}

fn rwsem_down() {
    // SAFETY: This helper has no caller preconditions.
    unsafe { bindings::rust_helper_file_lock_rwsem_down() };
}

fn rwsem_up() {
    // SAFETY: The caller holds the global read lock.
    unsafe { bindings::rust_helper_file_lock_rwsem_up() };
}

fn posix_empty_careful(ctx: *mut Context) -> bool {
    // SAFETY: The caller supplies a live lock context.
    unsafe { bindings::rust_helper_file_lock_posix_empty_careful(ctx) }
}

fn has_locks(ctx: *mut Context) -> bool {
    // SAFETY: The caller holds the context lock.
    unsafe { bindings::rust_helper_file_lock_has_locks(ctx) }
}

fn blocker_acquire(lock: *mut Lock) -> *mut Core {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_blocker_acquire(lock) }
}

fn blocker_release(lock: *mut Lock, blocker: *mut Core) {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_blocker_release(lock, blocker) };
}

fn blocked_requests_empty(lock: *mut Lock) -> bool {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_blocked_requests_empty(lock) }
}

fn blocked_lock() {
    // SAFETY: This helper has no caller preconditions.
    unsafe { bindings::rust_helper_file_lock_blocked_lock() };
}

fn blocked_unlock() {
    // SAFETY: The caller holds the global blocked lock.
    unsafe { bindings::rust_helper_file_lock_blocked_unlock() };
}

fn wake_blocked(lock: *mut Lock) {
    // SAFETY: The caller holds the global blocked lock.
    unsafe { bindings::rust_helper_file_lock_wake_blocked(lock) };
}

fn unlink_block(lock: *mut Lock) {
    // SAFETY: The caller holds the global blocked lock.
    unsafe { bindings::rust_helper_file_lock_unlink_block(lock) };
}

fn deadlock(request: *mut Lock, blocker: *mut Lock) -> bool {
    // SAFETY: The caller holds the global blocked lock.
    unsafe { bindings::rust_helper_file_lock_deadlock(request, blocker) }
}

fn insert_block(blocker: *mut Lock, waiter: *mut Lock) {
    // SAFETY: The caller holds the context and global blocked locks.
    unsafe { bindings::rust_helper_file_lock_insert_block(blocker, waiter) };
}

fn lock_type(lock: *mut Lock) -> u8 {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_type(lock) as u8 }
}

fn set_type(lock: *mut Lock, lock_type: u8) {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_set_type(lock, c_uint::from(lock_type)) };
}

fn flags(lock: *mut Lock) -> c_uint {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_flags(lock) }
}

fn start(lock: *mut Lock) -> Loff {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_start(lock) }
}

fn set_start(lock: *mut Lock, value: Loff) {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_set_start(lock, value) };
}

fn end(lock: *mut Lock) -> Loff {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_end(lock) }
}

fn set_end(lock: *mut Lock, value: Loff) {
    // SAFETY: The caller supplies a live lock.
    unsafe { bindings::rust_helper_file_lock_set_end(lock, value) };
}

fn has_op(file: *mut File) -> bool {
    // SAFETY: The caller supplies a live file.
    unsafe { bindings::rust_helper_file_lock_has_op(file) }
}

fn call_op(file: *mut File, cmd: c_uint, lock: *mut Lock) -> c_int {
    // SAFETY: The caller verified that the callback exists.
    unsafe { bindings::rust_helper_file_lock_call(file, cmd, lock) }
}

fn warn_test(file: *mut File, lock: *mut Lock) {
    // SAFETY: The caller supplies live file and lock objects.
    unsafe { bindings::rust_helper_file_lock_warn_test(file, lock) };
}

fn warn_mismatch(file: *mut File, lock: *mut Lock) {
    // SAFETY: The caller supplies live file and lock objects.
    unsafe { bindings::rust_helper_file_lock_warn_mismatch(file, lock) };
}

fn warn_deferred(error: c_int) {
    // SAFETY: This helper only emits a diagnostic.
    unsafe { bindings::rust_helper_file_lock_warn_deferred(error) };
}

fn trace_posix(inode: *mut Inode, lock: *mut Lock, error: c_int) {
    // SAFETY: The caller supplies live inode and request objects.
    unsafe { bindings::rust_helper_file_lock_trace_posix(inode, lock, error) };
}

/// Removes a POSIX lock-test conflict.
///
/// # Safety
///
/// `file` and `lock` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn posix_test_lock(file: *mut File, lock: *mut Lock) {
    record(Stage::PosixTestEntry);
    if injected_failure(Stage::PosixTestEntry) {
        set_type(lock, F_UNLCK);
        return;
    }

    let inode = file_inode(file);
    let ctx = context(inode);
    if ctx.is_null() {
        record(Stage::PosixTestEmpty);
        set_type(lock, F_UNLCK);
        return;
    }

    record(Stage::PosixTestContext);
    if posix_empty_careful(ctx) {
        record(Stage::PosixTestEmpty);
        set_type(lock, F_UNLCK);
        return;
    }

    'retry: loop {
        record(Stage::PosixTestLocked);
        ctx_lock(ctx);
        let mut cfl = posix_first(ctx);
        while !cfl.is_null() {
            let next_cfl = next(ctx, cfl);
            if posix_test_conflict(lock, cfl) {
                record(Stage::PosixTestConflict);
                if expirable(cfl) {
                    ctx_unlock(ctx);
                    record(Stage::PosixTestExpire);
                    expire(cfl);
                    continue 'retry;
                }
                copy_conflock(lock, cfl);
                record(Stage::PosixTestCopy);
                ctx_unlock(ctx);
                return;
            }
            cfl = next_cfl;
        }

        set_type(lock, F_UNLCK);
        record(Stage::PosixTestEmpty);
        ctx_unlock(ctx);
        return;
    }
}

/// Removes one blocked lock request.
///
/// # Safety
///
/// `waiter` must remain live and must only be removed through the blocked-lock
/// protocol.
#[export]
unsafe extern "C" fn locks_delete_block(waiter: *mut Lock) -> c_int {
    record(Stage::DeleteBlockEntry);
    if injected_failure(Stage::DeleteBlockEntry) {
        return -(bindings::ENOENT as c_int);
    }

    let mut status = -(bindings::ENOENT as c_int);
    if blocker_acquire(waiter).is_null() && blocked_requests_empty(waiter) {
        record(Stage::DeleteBlockEmpty);
        return status;
    }

    blocked_lock();
    record(Stage::DeleteBlockLocked);
    if !blocker_acquire(waiter).is_null() {
        status = 0;
    }
    record(Stage::DeleteBlockStatus);

    wake_blocked(waiter);
    record(Stage::DeleteBlockWake);
    unlink_block(waiter);
    record(Stage::DeleteBlockUnlink);
    blocker_release(waiter, ptr::null_mut());
    blocked_unlock();
    record(Stage::DeleteBlockUnlocked);
    status
}

/// Applies one POSIX lock request to an inode.
///
/// # Safety
///
/// `inode` and `request` must remain live. `conflock`, when non-NULL, must
/// point to writable lock storage.
unsafe fn posix_lock_inode(inode: *mut Inode, request: *mut Lock, conflock: *mut Lock) -> c_int {
    let ctx = get_context(inode, lock_type(request));
    if ctx.is_null() {
        return if lock_type(request) == F_UNLCK {
            0
        } else {
            -(bindings::ENOMEM as c_int)
        };
    }
    record(Stage::PosixLockContext);

    let mut request = request;
    let mut new_lock = ptr::null_mut();
    let mut new_lock2 = ptr::null_mut();
    if flags(request) & FL_ACCESS == 0
        && (lock_type(request) != F_UNLCK || start(request) != 0 || end(request) != OFFSET_MAX)
    {
        new_lock = alloc();
        new_lock2 = alloc();
    }
    record(Stage::PosixLockAlloc);

    let mut dispose_list = MaybeUninit::<ListHead>::uninit();
    dispose_init(dispose_list.as_mut_ptr());

    let error = 'retry: loop {
        rwsem_down();
        ctx_lock(ctx);

        if lock_type(request) != F_UNLCK {
            let mut fl = posix_first(ctx);
            while !fl.is_null() {
                let next_fl = next(ctx, fl);
                if posix_conflict(request, fl) {
                    record(Stage::PosixLockConflict);
                    if expirable(fl) {
                        ctx_unlock(ctx);
                        rwsem_up();
                        record(Stage::PosixLockExpire);
                        expire(fl);
                        continue 'retry;
                    }
                    if !conflock.is_null() {
                        copy_conflock(conflock, fl);
                    }

                    let mut error = -(bindings::EAGAIN as c_int);
                    if flags(request) & FL_SLEEP == 0 {
                        break 'retry error;
                    }

                    error = -(bindings::EDEADLK as c_int);
                    blocked_lock();
                    wake_blocks(request);
                    if !deadlock(request, fl) {
                        error = FILE_LOCK_DEFERRED;
                        insert_block(fl, request);
                    }
                    blocked_unlock();
                    record(Stage::PosixLockDeferred);
                    break 'retry error;
                }
                fl = next_fl;
            }
        }

        let mut error = 0;
        if flags(request) & FL_ACCESS != 0 {
            break 'retry error;
        }

        let mut fl = posix_first(ctx);
        while !fl.is_null() && !same_owner(request, fl) {
            fl = next(ctx, fl);
        }

        let mut added = false;
        let mut left = ptr::null_mut();
        let mut right = ptr::null_mut();
        loop {
            if fl.is_null() || !same_owner(request, fl) {
                break;
            }

            let next_fl = next(ctx, fl);
            if lock_type(request) == lock_type(fl) {
                if end(fl) < start(request) - 1 {
                    fl = next_fl;
                    continue;
                }
                if start(fl) - 1 > end(request) {
                    break;
                }

                if start(fl) > start(request) {
                    set_start(fl, start(request));
                } else {
                    set_start(request, start(fl));
                }
                if end(fl) < end(request) {
                    set_end(fl, end(request));
                } else {
                    set_end(request, end(fl));
                }

                if added {
                    delete(fl, dispose_list.as_mut_ptr());
                    record(Stage::PosixLockMerge);
                    fl = next_fl;
                    continue;
                }
                request = fl;
                added = true;
                record(Stage::PosixLockMerge);
            } else {
                if end(fl) < start(request) {
                    fl = next_fl;
                    continue;
                }
                if start(fl) > end(request) {
                    break;
                }

                if lock_type(request) == F_UNLCK {
                    added = true;
                }
                if start(fl) < start(request) {
                    left = fl;
                }
                if end(fl) > end(request) {
                    right = fl;
                    break;
                }
                if start(fl) >= start(request) {
                    if added {
                        delete(fl, dispose_list.as_mut_ptr());
                        record(Stage::PosixLockReplace);
                        fl = next_fl;
                        continue;
                    }
                    if new_lock.is_null() {
                        break 'retry -(bindings::ENOLCK as c_int);
                    }
                    copy(new_lock, request);
                    move_blocks(new_lock, request);
                    request = new_lock;
                    new_lock = ptr::null_mut();
                    insert_before(request, fl);
                    delete(fl, dispose_list.as_mut_ptr());
                    added = true;
                    record(Stage::PosixLockReplace);
                }
            }
            fl = next_fl;
        }

        if !right.is_null() && left == right && new_lock2.is_null() {
            break 'retry -(bindings::ENOLCK as c_int);
        }

        error = 0;
        if !added {
            if lock_type(request) == F_UNLCK {
                if flags(request) & FL_EXISTS != 0 {
                    error = -(bindings::ENOENT as c_int);
                    break 'retry error;
                }
            }
            if new_lock.is_null() {
                error = -(bindings::ENOLCK as c_int);
                break 'retry error;
            }

            copy(new_lock, request);
            move_blocks(new_lock, request);
            if fl.is_null() {
                insert_tail(ctx, new_lock);
            } else {
                insert_before(new_lock, fl);
            }
            fl = new_lock;
            new_lock = ptr::null_mut();
        }

        if !right.is_null() {
            if left == right {
                left = new_lock2;
                new_lock2 = ptr::null_mut();
                copy(left, right);
                insert_before(left, fl);
                record(Stage::PosixLockSplit);
            }
            set_start(right, end(request) + 1);
            wake_blocks(right);
        }
        if !left.is_null() {
            set_end(left, start(request) - 1);
            wake_blocks(left);
            record(Stage::PosixLockSplit);
        }

        break 'retry error;
    };

    trace_posix(inode, request, error);
    ctx_unlock(ctx);
    rwsem_up();
    if !new_lock.is_null() {
        free(new_lock);
    }
    if !new_lock2.is_null() {
        free(new_lock2);
    }
    dispose(dispose_list.as_mut_ptr());
    record(Stage::PosixLockCleanup);
    error
}

/// Applies a POSIX lock request to an inode through the C wait loop.
///
/// # Safety
///
/// `inode` and `request` must remain live. `conflock`, when non-NULL, must
/// point to writable lock storage.
#[export]
unsafe extern "C" fn rust_helper_file_lock_posix_lock_inode(
    inode: *mut Inode,
    request: *mut Lock,
    conflock: *mut Lock,
) -> c_int {
    record(Stage::PosixLockEntry);
    if injected_failure(Stage::PosixLockEntry) {
        return -(bindings::ENOLCK as c_int);
    }

    // SAFETY: The caller supplies live inode and request objects.
    unsafe { posix_lock_inode(inode, request, conflock) }
}

/// Applies a POSIX lock request to a file.
///
/// # Safety
///
/// `file` and `lock` must remain live. `conflock`, when non-NULL, must point
/// to writable lock storage.
#[export]
unsafe extern "C" fn posix_lock_file(
    file: *mut File,
    lock: *mut Lock,
    conflock: *mut Lock,
) -> c_int {
    // SAFETY: The caller supplies a live file and request.
    unsafe { rust_helper_file_lock_posix_lock_inode(file_inode(file), lock, conflock) }
}

/// Tests a lock through the file-operation callback or POSIX state machine.
///
/// # Safety
///
/// `file` and `lock` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn vfs_test_lock(file: *mut File, lock: *mut Lock) -> c_int {
    record(Stage::VfsTestEntry);
    if injected_failure(Stage::VfsTestEntry) {
        return -(bindings::EIO as c_int);
    }

    warn_test(file, lock);
    let mut error = 0;
    if has_op(file) {
        error = call_op(file, F_GETLK, lock);
    } else {
        // SAFETY: The caller supplied a live POSIX test request.
        unsafe { posix_test_lock(file, lock) };
    }

    if error == FILE_LOCK_DEFERRED {
        warn_deferred(error);
        error = -(bindings::EIO as c_int);
    }
    error
}

/// Applies a lock through the file-operation callback or POSIX state machine.
///
/// # Safety
///
/// `file` and `lock` must remain live. `conflock`, when non-NULL, must point
/// to writable lock storage.
#[export]
unsafe extern "C" fn vfs_lock_file(
    file: *mut File,
    cmd: c_uint,
    lock: *mut Lock,
    conflock: *mut Lock,
) -> c_int {
    record(Stage::VfsLockEntry);
    if injected_failure(Stage::VfsLockEntry) {
        return -(bindings::ENOLCK as c_int);
    }

    warn_mismatch(file, lock);
    if has_op(file) {
        call_op(file, cmd, lock)
    } else {
        // SAFETY: The caller supplied a live POSIX lock request.
        unsafe { posix_lock_file(file, lock, conflock) }
    }
}

/// Cancels a lock through the file-operation callback.
///
/// # Safety
///
/// `file` and `lock` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn vfs_cancel_lock(file: *mut File, lock: *mut Lock) -> c_int {
    record(Stage::VfsCancelEntry);
    if injected_failure(Stage::VfsCancelEntry) {
        return 0;
    }

    warn_mismatch(file, lock);
    if has_op(file) {
        call_op(file, bindings::F_CANCELLK, lock)
    } else {
        0
    }
}

/// Checks whether an inode has POSIX or flock locks.
///
/// # Safety
///
/// `inode` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn vfs_inode_has_locks(inode: *mut Inode) -> bool {
    record(Stage::InodeHasLocksEntry);
    if injected_failure(Stage::InodeHasLocksEntry) {
        return false;
    }

    let ctx = context(inode);
    if ctx.is_null() {
        return false;
    }

    ctx_lock(ctx);
    let ret = has_locks(ctx);
    ctx_unlock(ctx);
    ret
}

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
fn stage_from_index(stage: u32) -> Option<Stage> {
    if stage >= STAGE_COUNT as u32 {
        return None;
    }
    Some(match stage {
        0 => Stage::PosixTestEntry,
        1 => Stage::PosixTestContext,
        2 => Stage::PosixTestLocked,
        3 => Stage::PosixTestExpire,
        4 => Stage::PosixTestConflict,
        5 => Stage::PosixTestCopy,
        6 => Stage::PosixTestEmpty,
        7 => Stage::DeleteBlockEntry,
        8 => Stage::DeleteBlockEmpty,
        9 => Stage::DeleteBlockLocked,
        10 => Stage::DeleteBlockStatus,
        11 => Stage::DeleteBlockWake,
        12 => Stage::DeleteBlockUnlink,
        13 => Stage::DeleteBlockUnlocked,
        14 => Stage::PosixLockEntry,
        15 => Stage::PosixLockContext,
        16 => Stage::PosixLockAlloc,
        17 => Stage::PosixLockConflict,
        18 => Stage::PosixLockDeferred,
        19 => Stage::PosixLockExpire,
        20 => Stage::PosixLockMerge,
        21 => Stage::PosixLockReplace,
        22 => Stage::PosixLockSplit,
        23 => Stage::PosixLockCleanup,
        24 => Stage::VfsTestEntry,
        25 => Stage::VfsLockEntry,
        26 => Stage::VfsCancelEntry,
        27 => Stage::InodeHasLocksEntry,
        _ => return None,
    })
}

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_file_lock_state_test_reset() {
    // SAFETY: This test-only control reads the current task pointer.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_file_lock_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |counter| counter.load(Ordering::Acquire))
}

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_file_lock_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_FILE_LOCK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_file_lock_state_test_fail_next(stage: u32) {
    if stage_from_index(stage).is_some() {
        NEXT_FAILURE.store(stage, Ordering::Release);
    }
}
