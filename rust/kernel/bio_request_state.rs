// SPDX-License-Identifier: GPL-2.0-only

//! Native BIO request flags, references, and list transitions.
//!
//! Rust owns flag selection, data-bearing classification, reference
//! acquisition ordering, and intrusive list insertion and removal. C retains
//! the BIO and list layouts, atomics, memory barriers, and the complete
//! fallback used by loadable modules.

use crate::bindings;
use crate::ffi::c_uint;
use core::ptr;

type Bio = bindings::bio;
type BioList = bindings::bio_list;

const BIO_REFFED: c_uint = bindings::BIO_REFFED;
const REQ_OP_MASK: c_uint = (1u32 << bindings::REQ_OP_BITS) - 1;
const REQ_OP_DISCARD: c_uint = bindings::req_op_REQ_OP_DISCARD;
const REQ_OP_SECURE_ERASE: c_uint = bindings::req_op_REQ_OP_SECURE_ERASE;
const REQ_OP_WRITE_ZEROES: c_uint = bindings::req_op_REQ_OP_WRITE_ZEROES;

#[cfg(CONFIG_BIO_REQUEST_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_bio_request_state_test_failure(stage) }
}

#[cfg(not(CONFIG_BIO_REQUEST_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn should_stop(stage: c_uint) -> bool {
    injected_failure(stage)
}

/// Tests a BIO state flag.
///
/// # Safety
///
/// `bio` must point to a live BIO, and `bit` must name a valid BIO flag.
#[no_mangle]
unsafe extern "C" fn bio_flagged(bio: *const Bio, bit: c_uint) -> bool {
    if should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_FLAGGED) {
        return false;
    }

    // SAFETY: The caller supplies a live BIO and a valid flag.
    unsafe { (*bio).bi_flags & (1u16 << bit) != 0 }
}

/// Sets a BIO state flag.
///
/// # Safety
///
/// `bio` must point to a live, writable BIO, and `bit` must name a valid BIO
/// flag.
#[no_mangle]
unsafe extern "C" fn bio_set_flag(bio: *mut Bio, bit: c_uint) {
    if should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_SET_FLAG) {
        return;
    }

    // SAFETY: The caller supplies writable BIO storage and a valid flag.
    unsafe {
        (*bio).bi_flags |= 1u16 << bit;
    }
}

/// Clears a BIO state flag.
///
/// # Safety
///
/// `bio` must point to a live, writable BIO, and `bit` must name a valid BIO
/// flag.
#[no_mangle]
unsafe extern "C" fn bio_clear_flag(bio: *mut Bio, bit: c_uint) {
    if should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_CLEAR_FLAG) {
        return;
    }

    // SAFETY: The caller supplies writable BIO storage and a valid flag.
    unsafe {
        (*bio).bi_flags &= !(1u16 << bit);
    }
}

/// Tests whether a BIO carries ordinary data.
///
/// # Safety
///
/// A non-null `bio` must point to a live BIO.
#[no_mangle]
unsafe extern "C" fn bio_has_data(bio: *mut Bio) -> bool {
    if bio.is_null() || should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_HAS_DATA) {
        return false;
    }

    // SAFETY: The null check above confirms a live BIO.
    let size = unsafe { (*bio).bi_iter.bi_size };
    if size == 0 {
        return false;
    }

    // SAFETY: The null check above confirms a live BIO.
    let op = unsafe { (*bio).bi_opf & REQ_OP_MASK };
    op != REQ_OP_DISCARD && op != REQ_OP_SECURE_ERASE && op != REQ_OP_WRITE_ZEROES
}

/// Acquires one BIO reference.
///
/// # Safety
///
/// `bio` must point to a live BIO whose reference count has been initialized.
#[no_mangle]
unsafe extern "C" fn bio_get(bio: *mut Bio) {
    if should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_GET) {
        return;
    }

    // SAFETY: The caller supplies initialized BIO storage.
    unsafe {
        (*bio).bi_flags |= 1u16 << BIO_REFFED;
        bindings::rust_helper_bio_request_state_smp_mb_before_atomic();
        bindings::rust_helper_bio_request_state_count_inc(bio);
    }
}

/// Appends a BIO to an intrusive BIO list.
///
/// # Safety
///
/// `list` and `bio` must point to live objects, and the BIO must be unlinked.
#[no_mangle]
unsafe extern "C" fn bio_list_add(list: *mut BioList, bio: *mut Bio) {
    if should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_ADD) {
        return;
    }

    // SAFETY: The caller supplies a live list and an unlinked BIO.
    unsafe {
        (*bio).bi_next = ptr::null_mut();
        if (*list).tail.is_null() {
            (*list).head = bio;
        } else {
            (*(*list).tail).bi_next = bio;
        }
        (*list).tail = bio;
    }
}

/// Prepends a BIO to an intrusive BIO list.
///
/// # Safety
///
/// `list` and `bio` must point to live objects, and the BIO must be unlinked.
#[no_mangle]
unsafe extern "C" fn bio_list_add_head(list: *mut BioList, bio: *mut Bio) {
    if should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_ADD_HEAD) {
        return;
    }

    // SAFETY: The caller supplies a live list and an unlinked BIO.
    unsafe {
        (*bio).bi_next = (*list).head;
        (*list).head = bio;
        if (*list).tail.is_null() {
            (*list).tail = bio;
        }
    }
}

/// Removes and returns the first BIO in an intrusive BIO list.
///
/// # Safety
///
/// `list` must point to a live BIO list.
#[no_mangle]
unsafe extern "C" fn bio_list_pop(list: *mut BioList) -> *mut Bio {
    if should_stop(bindings::RUST_BIO_REQUEST_STATE_TEST_FAIL_LIST_POP) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live list and owns its head linkage.
    let bio = unsafe { (*list).head };
    if !bio.is_null() {
        // SAFETY: A linked BIO has a live next link and list metadata.
        unsafe {
            (*list).head = (*bio).bi_next;
            if (*list).head.is_null() {
                (*list).tail = ptr::null_mut();
            }
            (*bio).bi_next = ptr::null_mut();
        }
    }

    bio
}
