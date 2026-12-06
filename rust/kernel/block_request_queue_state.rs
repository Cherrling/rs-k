// SPDX-License-Identifier: GPL-2.0-only

//! Native request-queue entry state.
//!
//! Rust directly defines queue drain start, entry admission, and usage-reference
//! release. It owns freeze result propagation, wait-loop state, NOWAIT and
//! dying error order, usage-reference rollback, and lockdep publication.
//! C retains request-queue layouts, per-CPU references, waitqueues, PM state,
//! lockdep maps, hardware-queue wakeups, and dispatch primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Queue = bindings::request_queue;
type RequestFlags = bindings::blk_mq_req_flags_t;

const NOWAIT: RequestFlags = bindings::BLK_MQ_REQ_NOWAIT;
const PM: RequestFlags = bindings::BLK_MQ_REQ_PM;
const EAGAIN: c_int = bindings::EAGAIN as c_int;
const EIO: c_int = bindings::EIO as c_int;
const ENODEV: c_int = bindings::ENODEV as c_int;

#[cfg(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST)]
static TEST_FAIL_STAGE: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST)]
static TEST_FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST)]
fn test_should_fail(stage: c_uint) -> bool {
    let result = TEST_FAIL_STAGE.compare_exchange(stage, 0, Ordering::Relaxed, Ordering::Relaxed);
    if result.is_ok() {
        TEST_FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST))]
#[inline]
fn test_should_fail(_stage: c_uint) -> bool {
    false
}

/// Starts request-queue drain admission.
///
/// # Safety
///
/// `q` must identify a live request queue.
#[export]
unsafe extern "C" fn blk_queue_start_drain(q: *mut Queue) -> bool {
    // SAFETY: The caller supplied a live request queue.
    let freeze = unsafe { bindings::rust_blk_queue_freeze_current(q) };
    // SAFETY: The caller supplied a live request queue.
    if unsafe { bindings::rust_blk_queue_is_mq(q) } {
        // SAFETY: The caller supplied a live request queue.
        unsafe { bindings::rust_blk_queue_mq_wake_waiters(q) };
    }
    // SAFETY: The caller supplied a live request queue.
    unsafe { bindings::rust_blk_queue_wake_enter(q) };
    freeze
}

/// Enters a request queue and acquires one usage reference.
///
/// # Safety
///
/// `q` must identify a live request queue. A successful return transfers one
/// usage reference to the caller.
#[export]
unsafe extern "C" fn blk_queue_enter(q: *mut Queue, flags: RequestFlags) -> c_int {
    let pm = flags & PM != 0;
    let nowait = flags & NOWAIT != 0;

    loop {
        // SAFETY: The caller supplied a live request queue.
        if unsafe { bindings::rust_blk_queue_try_enter(q, pm) } {
            if test_should_fail(bindings::RUST_BLOCK_REQUEST_QUEUE_STATE_TEST_FAIL_ENTER) {
                // SAFETY: Admission acquired one usage reference.
                unsafe { bindings::rust_blk_queue_put(q) };
                return -EIO;
            }

            // SAFETY: Admission acquired one usage reference.
            unsafe { bindings::rust_blk_queue_lockdep_enter(q) };
            return 0;
        }

        if nowait {
            return -EAGAIN;
        }

        // SAFETY: This barrier orders the failed admission with the wait.
        unsafe { bindings::rust_blk_queue_smp_rmb() };
        // SAFETY: The caller supplied a live request queue and wait mode.
        unsafe { bindings::rust_blk_queue_wait_enter(q, pm) };
        // SAFETY: The caller supplied a live request queue.
        if unsafe { bindings::rust_blk_queue_dying(q) } {
            return -ENODEV;
        }
    }
}

/// Releases one request-queue usage reference.
///
/// # Safety
///
/// `q` must remain live until the release callback runs.
#[export]
unsafe extern "C" fn blk_queue_exit(q: *mut Queue) {
    // SAFETY: The caller transfers one live usage reference.
    unsafe { bindings::rust_blk_queue_put(q) };
}

#[cfg(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST)]
/// Resets request-queue state test controls.
#[export]
extern "C" fn rust_block_request_queue_state_test_reset() {
    TEST_FAIL_STAGE.store(0, Ordering::Relaxed);
    TEST_FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST)]
/// Arms one request-queue state failure injection.
#[export]
extern "C" fn rust_block_request_queue_state_test_fail_next(stage: c_uint) {
    TEST_FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_BLOCK_REQUEST_QUEUE_STATE_KUNIT_TEST)]
/// Returns the number of consumed request-queue failure injections.
#[export]
extern "C" fn rust_block_request_queue_state_test_failure_count() -> c_uint {
    TEST_FAILURE_COUNT.load(Ordering::Relaxed)
}
