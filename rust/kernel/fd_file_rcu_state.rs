// SPDX-License-Identifier: GPL-2.0

//! Native file descriptor lookup and lightweight file state.
//!
//! Rust owns the nospec index selection, returned-pointer masking, locked
//! lookup ordering, close-on-exec classification, lightweight file flags,
//! and release and position-unlock decisions. C retains the shared layouts,
//! RCU and nospec primitives, lock checks, bitmap primitives, and final file
//! release and position-unlock operations.

use crate::bindings;
use crate::ffi::{c_uint, c_ulong};
use core::ptr;

type Fd = bindings::fd;
type File = bindings::file;
type Files = bindings::files_struct;

const FDPUT_FPUT: c_ulong = bindings::FDPUT_FPUT as c_ulong;
const FDPUT_POS_UNLOCK: c_ulong = bindings::FDPUT_POS_UNLOCK as c_ulong;
const FD_FLAGS: c_ulong = FDPUT_FPUT | FDPUT_POS_UNLOCK;

#[cfg(CONFIG_FD_FILE_RCU_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_fd_file_rcu_test_failure(stage) }
}

#[cfg(not(CONFIG_FD_FILE_RCU_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Looks up a descriptor without a lock or lockdep check.
///
/// # Safety
///
/// `files` must remain live and the caller must hold an RCU read-side section
/// or otherwise prevent fdtable replacement.
unsafe fn lookup_raw(files: *mut Files, fd: c_uint) -> *mut File {
    // SAFETY: The caller keeps the files structure and published table live.
    let fdt = unsafe { bindings::rust_helper_fd_file_rcu_raw_table(files) };
    // SAFETY: The caller keeps the table live.
    let max_fds = unsafe { bindings::rust_helper_fd_file_rcu_max_fds(fdt) };
    // SAFETY: The helper applies the original index-masking primitive.
    let mask = unsafe { bindings::rust_helper_fd_file_rcu_nospec_mask(fd, max_fds) };
    // SAFETY: The mask selects descriptor zero for an out-of-bounds lookup.
    let file = unsafe { bindings::rust_helper_fd_file_rcu_entry_raw(fdt, fd as c_ulong & mask) };

    if injected_failure(bindings::RUST_FD_FILE_RCU_TEST_FAIL_LOOKUP) {
        return ptr::null_mut();
    }

    (mask & file as c_ulong) as *mut File
}

/// Extracts the file pointer stored in a lightweight descriptor.
///
/// # Safety
///
/// `fd` must contain only the documented flag bits and either null or a live
/// file pointer in the remaining bits.
unsafe fn fd_file(fd: Fd) -> *mut File {
    (fd.word & !FD_FLAGS) as *mut File
}

fn make_fd(file: *mut File, flags: c_ulong) -> Fd {
    Fd {
        word: file as c_ulong | flags,
    }
}

/// Looks up a file descriptor without acquiring the files lock.
///
/// # Safety
///
/// `files` must remain live and the caller must hold an RCU read-side section
/// or otherwise prevent fdtable replacement.
#[no_mangle]
unsafe extern "C" fn files_lookup_fd_raw(files: *mut Files, fd: c_uint) -> *mut File {
    // SAFETY: The caller provides the lookup protection.
    unsafe { lookup_raw(files, fd) }
}

/// Looks up a file descriptor while the caller holds the files lock.
///
/// # Safety
///
/// `files` must remain live and its file lock must be held.
#[no_mangle]
unsafe extern "C" fn files_lookup_fd_locked(files: *mut Files, fd: c_uint) -> *mut File {
    // SAFETY: The caller supplies the locking contract.
    unsafe { bindings::rust_helper_fd_file_rcu_assert_locked(files) };
    // SAFETY: The helper check above confirms the lookup requirement.
    unsafe { lookup_raw(files, fd) }
}

/// Tests a descriptor's close-on-exec bit.
///
/// # Safety
///
/// `files` must remain live and the caller must hold the file lock or an RCU
/// read-side section.
#[no_mangle]
unsafe extern "C" fn close_on_exec(fd: c_uint, files: *const Files) -> bool {
    // SAFETY: The caller supplies the lookup protection.
    let fdt = unsafe { bindings::rust_helper_fd_file_rcu_checked_table(files) };
    // SAFETY: The caller keeps the selected table live.
    let bitmap = unsafe { (*fdt).close_on_exec };
    // SAFETY: The caller selects a live bitmap and valid descriptor.
    unsafe { bindings::rust_helper_fd_file_rcu_test_bit(bitmap, fd) }
}

/// Tests whether a lightweight descriptor is empty.
#[no_mangle]
extern "C" fn fd_empty(fd: Fd) -> bool {
    fd.word == 0
}

/// Constructs a borrowed lightweight descriptor.
///
/// # Safety
///
/// `file` must remain live while the caller uses the borrowed descriptor.
#[no_mangle]
unsafe extern "C" fn BORROWED_FD(file: *mut File) -> Fd {
    make_fd(file, 0)
}

/// Constructs a lightweight descriptor that owns one file reference.
///
/// # Safety
///
/// The caller must transfer one live file reference to the result.
#[no_mangle]
unsafe extern "C" fn CLONED_FD(file: *mut File) -> Fd {
    make_fd(file, FDPUT_FPUT)
}

/// Releases a lightweight descriptor when it owns a file reference.
///
/// # Safety
///
/// `fd` must be a live lightweight descriptor. If the file-reference flag is
/// set, the descriptor must own exactly one live file reference.
#[no_mangle]
unsafe extern "C" fn fdput(fd: Fd) {
    if fd.word & FDPUT_FPUT != 0 {
        // SAFETY: The flag means the descriptor owns one file reference.
        unsafe { bindings::rust_helper_fd_file_rcu_fput(fd_file(fd)) };
    }
}

/// Releases a position-locked lightweight descriptor.
///
/// # Safety
///
/// `fd` must be a live lightweight descriptor. The position-lock flag must
/// mean that the caller owns the file position lock, and the file-reference
/// flag must mean that the descriptor owns one live file reference.
#[no_mangle]
unsafe extern "C" fn fdput_pos(fd: Fd) {
    if fd.word & FDPUT_POS_UNLOCK != 0 {
        // SAFETY: The flag means the descriptor owns the position lock.
        unsafe { bindings::rust_helper_fd_file_rcu_unlock_pos(fd_file(fd)) };
    }
    // SAFETY: The position lock was released first if it was held.
    unsafe { fdput(fd) };
}
