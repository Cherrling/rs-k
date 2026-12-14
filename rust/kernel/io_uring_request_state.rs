// SPDX-License-Identifier: GPL-2.0-only

//! Native io_uring request reference state.
//!
//! Rust owns request reference acquisition, release, finalization, optional
//! refcount initialization, and overflow admission. C retains the request
//! layout, flag and atomic primitives, warning sites, and complete fallback.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Request = bindings::io_kiocb;

#[repr(u32)]
enum Stage {
    IncNotZero,
    PutAtomic,
    Put,
    Get,
    RawPut,
    Set,
    SetOne,
}

#[cfg(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_IO_URING_REQUEST_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn has_refcount(req: *const Request) -> bool {
    // SAFETY: The caller passes the live request required by the selected
    // production entry.
    unsafe { bindings::rust_helper_io_req_ref_has_refcount(req) }
}

fn has_refcount_atomic(req: *const Request) -> bool {
    // SAFETY: Lockless readers use the retained data-race annotation.
    unsafe { bindings::rust_helper_io_req_ref_has_refcount_atomic(req) }
}

fn overflow(req: *const Request) -> bool {
    // SAFETY: The caller passes a live request with a readable raw count.
    unsafe { bindings::rust_helper_io_req_ref_is_overflow(req) }
}

fn warn_missing() {
    // SAFETY: The helper only emits the retained warning site.
    unsafe { bindings::rust_helper_io_req_ref_warn_missing() };
}

fn warn_overflow() {
    // SAFETY: The helper only emits the retained warning site.
    unsafe { bindings::rust_helper_io_req_ref_warn_overflow() };
}

fn validate_nonatomic(req: *const Request) {
    if !has_refcount(req) {
        warn_missing();
    }
}

fn validate_overflow(req: *const Request) {
    if overflow(req) {
        warn_overflow();
    }
}

/// Attempts to acquire a request reference from a nonzero count.
///
/// # Safety
///
/// `req` must be live and must have reference-counted lifetime tracking.
#[export]
unsafe extern "C" fn io_req_ref_inc_not_zero(req: *mut Request) -> bool {
    record(Stage::IncNotZero);
    validate_nonatomic(req);
    // SAFETY: The caller owns the live requester lifetime contract.
    unsafe { bindings::rust_helper_io_req_ref_inc_not_zero(req) }
}

/// Drops a request reference with an atomic overflow observation.
///
/// # Safety
///
/// The caller must own one live request reference.
#[export]
unsafe extern "C" fn io_req_ref_put_and_test_atomic(req: *mut Request) -> bool {
    record(Stage::PutAtomic);
    if !has_refcount_atomic(req) {
        warn_missing();
    }
    validate_overflow(req);
    // SAFETY: The caller transfers one live reference to this operation.
    unsafe { bindings::rust_helper_io_req_ref_dec_and_test(req) }
}

/// Drops an optional request reference and reports the final transition.
///
/// # Safety
///
/// A request without `REQ_F_REFCOUNT` carries no counted reference to drop.
#[export]
unsafe extern "C" fn io_req_ref_put_and_test(req: *mut Request) -> bool {
    record(Stage::Put);
    if !has_refcount(req) {
        return true;
    }
    validate_overflow(req);
    // SAFETY: The caller transfers one live reference to this operation.
    unsafe { bindings::rust_helper_io_req_ref_dec_and_test(req) }
}

/// Acquires one request reference.
///
/// # Safety
///
/// `req` must be live and reference-counted.
#[export]
unsafe extern "C" fn io_req_ref_get(req: *mut Request) {
    record(Stage::Get);
    validate_nonatomic(req);
    validate_overflow(req);
    // SAFETY: The caller holds a live reference.
    unsafe { bindings::rust_helper_io_req_ref_inc(req) };
}

/// Drops one request reference without testing for finality.
///
/// # Safety
///
/// The caller must own one live request reference.
#[export]
unsafe extern "C" fn io_req_ref_put(req: *mut Request) {
    record(Stage::RawPut);
    validate_nonatomic(req);
    validate_overflow(req);
    // SAFETY: The caller transfers one live reference to this operation.
    unsafe { bindings::rust_helper_io_req_ref_dec(req) };
}

/// Initializes optional reference counting once.
///
/// # Safety
///
/// `req` must be live and the caller must own its current lifetime.
unsafe fn set_refcount(req: *mut Request, count: c_int) {
    if !has_refcount(req) {
        // SAFETY: The caller owns the unpublished or unmarked request.
        unsafe { bindings::rust_helper_io_req_ref_set_flag(req) };
        // SAFETY: The flag publication and count initialization are retained
        // by the caller's request ownership.
        unsafe { bindings::rust_helper_io_req_ref_set_count(req, count) };
    }
}

/// Initializes optional request reference counting once.
///
/// # Safety
///
/// `req` must be live and the caller must own its current lifetime.
#[export]
unsafe extern "C" fn __io_req_set_refcount(req: *mut Request, count: c_int) {
    record(Stage::Set);
    // SAFETY: The caller owns the current request lifetime.
    unsafe { set_refcount(req, count) };
}

/// Initializes one optional request reference.
///
/// # Safety
///
/// `req` must be live and the caller must own its current lifetime.
#[export]
unsafe extern "C" fn io_req_set_refcount(req: *mut Request) {
    record(Stage::SetOne);
    // SAFETY: The caller owns the current request lifetime.
    unsafe { set_refcount(req, 1) };
}

#[cfg(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_io_uring_request_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_io_uring_request_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_IO_URING_REQUEST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_io_uring_request_test_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    record(match stage {
        bindings::RUST_IO_URING_REQUEST_TEST_INC_NOT_ZERO => Stage::IncNotZero,
        bindings::RUST_IO_URING_REQUEST_TEST_PUT_ATOMIC => Stage::PutAtomic,
        bindings::RUST_IO_URING_REQUEST_TEST_PUT => Stage::Put,
        bindings::RUST_IO_URING_REQUEST_TEST_GET => Stage::Get,
        bindings::RUST_IO_URING_REQUEST_TEST_RAW_PUT => Stage::RawPut,
        bindings::RUST_IO_URING_REQUEST_TEST_SET => Stage::Set,
        _ => Stage::SetOne,
    });
    true
}
