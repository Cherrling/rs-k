// SPDX-License-Identifier: GPL-2.0-only

//! Native dentry and inode-lock state.
//!
//! Rust directly defines the dentry inode accessors, dentry type tests, and
//! exclusive inode-lock wrappers. C retains the dentry and inode layouts,
//! read-once and RCU primitives, and the inode `i_rwsem` implementation.

use crate::bindings;
use crate::ffi::{c_int, c_uint};

type Dentry = bindings::dentry;
type Inode = bindings::inode;

const DCACHE_ENTRY_TYPE: c_uint = bindings::dentry_flags_DCACHE_ENTRY_TYPE;
const DCACHE_MISS_TYPE: c_uint = bindings::dentry_flags_DCACHE_MISS_TYPE;

#[cfg(CONFIG_DENTRY_INODE_LOCK_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_dentry_inode_lock_test_failure(stage) }
}

#[cfg(not(CONFIG_DENTRY_INODE_LOCK_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Returns the inode attached to a dentry.
///
/// # Safety
///
/// `dentry` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn d_inode(dentry: *const Dentry) -> *mut Inode {
    // SAFETY: The caller guarantees a live dentry.
    unsafe { (*dentry).d_inode }
}

/// Returns the inode attached to a dentry with read-once semantics.
///
/// # Safety
///
/// `dentry` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn d_inode_rcu(dentry: *const Dentry) -> *mut Inode {
    // SAFETY: The helper performs the retained read-once field access.
    unsafe { bindings::rust_helper_dentry_inode_lock_inode_rcu(dentry) }
}

/// Returns whether a dentry has the miss entry type.
///
/// # Safety
///
/// `dentry` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn d_is_negative(dentry: *const Dentry) -> bool {
    // SAFETY: The helper performs the retained read-once field access.
    let flags = unsafe { bindings::rust_helper_dentry_inode_lock_flags(dentry) };
    flags & DCACHE_ENTRY_TYPE == DCACHE_MISS_TYPE
}

/// Returns whether a dentry does not have the miss entry type.
///
/// # Safety
///
/// `dentry` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn d_is_positive(dentry: *const Dentry) -> bool {
    // SAFETY: The helper performs the retained read-once field access.
    let flags = unsafe { bindings::rust_helper_dentry_inode_lock_flags(dentry) };
    flags & DCACHE_ENTRY_TYPE != DCACHE_MISS_TYPE
}

/// Acquires the exclusive inode lock.
///
/// # Safety
///
/// `inode` must remain live and the caller must preserve lock ordering.
#[no_mangle]
unsafe extern "C" fn inode_lock(inode: *mut Inode) {
    // SAFETY: The caller guarantees the inode and lock-ordering contract.
    unsafe { bindings::rust_helper_dentry_inode_lock_rwsem_down_write(inode) };
}

/// Releases the exclusive inode lock.
///
/// # Safety
///
/// The caller must hold the exclusive inode lock.
#[no_mangle]
unsafe extern "C" fn inode_unlock(inode: *mut Inode) {
    // SAFETY: The caller guarantees ownership of the exclusive lock.
    unsafe { bindings::rust_helper_dentry_inode_lock_rwsem_up_write(inode) };
}

/// Tries to acquire the exclusive inode lock.
///
/// # Safety
///
/// `inode` must remain live and the caller must preserve lock ordering.
#[no_mangle]
unsafe extern "C" fn inode_trylock(inode: *mut Inode) -> c_int {
    if injected_failure(bindings::RUST_DENTRY_INODE_LOCK_TEST_FAIL_TRY) {
        return 0;
    }

    // SAFETY: The caller guarantees the inode and lock-ordering contract.
    unsafe { bindings::rust_helper_dentry_inode_lock_rwsem_trylock(inode) }
}

/// Returns whether the exclusive or shared inode lock is held.
///
/// # Safety
///
/// `inode` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn inode_is_locked(inode: *mut Inode) -> c_int {
    // SAFETY: The caller guarantees a live inode.
    unsafe { bindings::rust_helper_dentry_inode_lock_rwsem_is_locked(inode) }
}
