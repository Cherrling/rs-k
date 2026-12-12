// SPDX-License-Identifier: GPL-2.0-only

//! Native request merge eligibility and transition state.
//!
//! Rust owns request and BIO eligibility, merge-type selection, elevator merge
//! order, plug and software-queue scans, and scheduler merge orchestration. C
//! retains the shared layouts, low-level compatibility checks, physical BIO
//! merge, request-list storage, elevator callbacks, tracing, statistics, and
//! the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::ptr;
use macros::export;

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Bio = bindings::bio;
type List = bindings::list_head;
type Request = bindings::request;
type Queue = bindings::request_queue;

const BIO_MERGE_OK: c_uint = bindings::RUST_BIO_MERGE_OK;
const BIO_MERGE_NONE: c_uint = bindings::RUST_BIO_MERGE_NONE;
const BIO_MERGE_FAILED: c_uint = bindings::RUST_BIO_MERGE_FAILED;
const ELEVATOR_NO_MERGE: c_int = bindings::RUST_ELEVATOR_NO_MERGE as c_int;
const ELEVATOR_FRONT_MERGE: c_int = bindings::RUST_ELEVATOR_FRONT_MERGE as c_int;
const ELEVATOR_BACK_MERGE: c_int = bindings::RUST_ELEVATOR_BACK_MERGE as c_int;
const ELEVATOR_DISCARD_MERGE: c_int = bindings::RUST_ELEVATOR_DISCARD_MERGE as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Eligibility = 0,
    Type = 1,
    ElevatorEligibility = 2,
    ElevatorSelect = 3,
    Plug = 4,
    List = 5,
    Sched = 6,
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 7] = [
    Stage::Eligibility,
    Stage::Type,
    Stage::ElevatorEligibility,
    Stage::ElevatorSelect,
    Stage::Plug,
    Stage::List,
    Stage::Sched,
];

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 7;
#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn rq_mergeable(rq: *const Request) -> bool {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_blk_rq_mergeable(rq) }
}

#[inline]
fn bio_mergeable(bio: *const Bio) -> bool {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_blk_bio_mergeable(bio) }
}

#[inline]
fn bio_op(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_blk_bio_op(bio) }
}

#[inline]
fn request_op(rq: *const Request) -> c_uint {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_blk_request_op(rq) }
}

#[inline]
fn request_pos(rq: *const Request) -> u64 {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_blk_request_pos(rq) }
}

#[inline]
fn request_sectors(rq: *const Request) -> c_uint {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_blk_request_sectors(rq) }
}

#[inline]
fn bio_sectors(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live BIO.
    unsafe { bindings::rust_helper_blk_bio_sectors(bio) }
}

#[inline]
fn discard_mergable(rq: *mut Request) -> bool {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_blk_discard_mergable(rq) }
}

#[inline]
fn attempt_bio_merge(
    q: *mut Queue,
    rq: *mut Request,
    bio: *mut Bio,
    nr_segs: c_uint,
    sched_allow_merge: bool,
) -> c_uint {
    // SAFETY: The caller supplies live request-merge objects.
    unsafe { bindings::rust_helper_blk_attempt_bio_merge(q, rq, bio, nr_segs, sched_allow_merge) }
}

/// Tests whether a BIO is eligible to merge into a request.
///
/// # Safety
///
/// The request, its attached BIO, and the candidate BIO must remain live.
#[export]
unsafe extern "C" fn blk_rq_merge_ok(rq: *mut Request, bio: *mut Bio) -> bool {
    record(Stage::Eligibility);
    if stage_failure(Stage::Eligibility) {
        return false;
    }
    if !rq_mergeable(rq) || !bio_mergeable(bio) {
        return false;
    }
    if request_op(rq) != bio_op(bio) {
        return false;
    }
    // SAFETY: The caller supplies a request and BIO with live cgroup state.
    if !unsafe { bindings::rust_helper_blk_cgroup_mergeable(rq, bio) } {
        return false;
    }
    // SAFETY: The caller supplies live queue and integrity state.
    if !unsafe { bindings::rust_helper_blk_integrity_merge_bio((*rq).q, rq, bio) } {
        return false;
    }
    // SAFETY: The caller supplies live crypto contexts.
    if !unsafe { bindings::rust_helper_bio_crypt_rq_ctx_compatible(rq, bio) } {
        return false;
    }
    // SAFETY: The caller supplies a request with an attached BIO.
    let request_bio = unsafe { (*rq).bio };
    // SAFETY: The attached BIO and candidate BIO remain live.
    if unsafe {
        (*request_bio).bi_write_hint != (*bio).bi_write_hint
            || (*request_bio).bi_write_stream != (*bio).bi_write_stream
            || (*request_bio).bi_ioprio != (*bio).bi_ioprio
    } {
        return false;
    }
    // SAFETY: The caller supplies live atomic-write state.
    unsafe { bindings::rust_helper_blk_atomic_write_mergeable_rq_bio(rq, bio) }
}

/// Returns the merge position for a BIO relative to a request.
///
/// # Safety
///
/// The request and BIO must remain live.
#[export]
unsafe extern "C" fn blk_try_merge(rq: *mut Request, bio: *mut Bio) -> c_int {
    record(Stage::Type);
    if stage_failure(Stage::Type) {
        return ELEVATOR_NO_MERGE;
    }
    if discard_mergable(rq) {
        return ELEVATOR_DISCARD_MERGE;
    }
    // SAFETY: The caller supplies a live BIO.
    let sector = unsafe { (*bio).bi_iter.bi_sector };
    if request_pos(rq).wrapping_add(u64::from(request_sectors(rq))) == sector {
        return ELEVATOR_BACK_MERGE;
    }
    if request_pos(rq).wrapping_sub(u64::from(bio_sectors(bio))) == sector {
        return ELEVATOR_FRONT_MERGE;
    }
    ELEVATOR_NO_MERGE
}

/// Tests request eligibility and the elevator merge callback.
///
/// # Safety
///
/// The request and BIO must remain live.
#[export]
unsafe extern "C" fn elv_bio_merge_ok(rq: *mut Request, bio: *mut Bio) -> bool {
    record(Stage::ElevatorEligibility);
    if stage_failure(Stage::ElevatorEligibility) {
        return false;
    }
    // SAFETY: The caller supplies a live request and BIO.
    if !unsafe { blk_rq_merge_ok(rq, bio) } {
        return false;
    }
    // SAFETY: The caller supplies a live request and BIO.
    unsafe { bindings::rust_helper_elv_iosched_allow_bio_merge(rq, bio) }
}

/// Selects a request and merge position through the elevator state.
///
/// # Safety
///
/// The queue and BIO must remain live, and the caller must hold the queue lock.
#[export]
unsafe extern "C" fn elv_merge(q: *mut Queue, rq_out: *mut *mut Request, bio: *mut Bio) -> c_int {
    record(Stage::ElevatorSelect);
    if stage_failure(Stage::ElevatorSelect) {
        return ELEVATOR_NO_MERGE;
    }
    // SAFETY: The caller supplies a live queue.
    if unsafe { bindings::rust_helper_blk_queue_nomerges(q) } || !bio_mergeable(bio) {
        return ELEVATOR_NO_MERGE;
    }
    // SAFETY: The caller supplies a live queue.
    let last_merge = unsafe { (*q).last_merge };
    // SAFETY: The last merge request and BIO remain live.
    if !last_merge.is_null() && unsafe { elv_bio_merge_ok(last_merge, bio) } {
        // SAFETY: The last merge request and BIO remain live.
        let merge = unsafe { blk_try_merge(last_merge, bio) };
        if merge != ELEVATOR_NO_MERGE {
            // SAFETY: The caller supplies an output pointer.
            unsafe { *rq_out = last_merge };
            return merge;
        }
    }
    // SAFETY: The caller supplies a live queue.
    if unsafe { bindings::rust_helper_blk_queue_noxmerges(q) } {
        return ELEVATOR_NO_MERGE;
    }
    // SAFETY: The caller supplies a live BIO.
    let sector = unsafe { (*bio).bi_iter.bi_sector };
    // SAFETY: The caller supplies a live queue and sector.
    let hash = unsafe { bindings::rust_helper_elv_rqhash_find(q, sector) };
    // SAFETY: The hash lookup returned a live request.
    if !hash.is_null() && unsafe { elv_bio_merge_ok(hash, bio) } {
        // SAFETY: The caller supplies an output pointer.
        unsafe { *rq_out = hash };
        if discard_mergable(hash) {
            return ELEVATOR_DISCARD_MERGE;
        }
        return ELEVATOR_BACK_MERGE;
    }
    // SAFETY: The caller supplies live elevator callback state.
    unsafe { bindings::rust_helper_elv_request_merge(q, rq_out, bio) as c_int }
}

/// Attempts a merge into the current task's plug list.
///
/// # Safety
///
/// The BIO must remain live. The caller must ensure merges are enabled.
#[export]
unsafe extern "C" fn blk_attempt_plug_merge(q: *mut Queue, bio: *mut Bio, nr_segs: c_uint) -> bool {
    record(Stage::Plug);
    if stage_failure(Stage::Plug) {
        return false;
    }
    // SAFETY: The current task owns the plug state.
    let plug = unsafe { bindings::rust_helper_blk_current_plug() };
    if plug.is_null() {
        return false;
    }
    // SAFETY: The current plug remains live on this task.
    let mut rq = unsafe { (*plug).mq_list.tail };
    if rq.is_null() {
        return false;
    }
    // SAFETY: The plug tail names a live request.
    if unsafe { (*rq).q == q } {
        return attempt_bio_merge(q, rq, bio, nr_segs, false) == BIO_MERGE_OK;
    }
    // SAFETY: The current plug remains live.
    if !unsafe { (*plug).multiple_queues } {
        return false;
    }
    // SAFETY: The plug head starts a live request list.
    rq = unsafe { (*plug).mq_list.head };
    while !rq.is_null() {
        // SAFETY: The current request is live.
        if unsafe { (*rq).q == q } {
            return attempt_bio_merge(q, rq, bio, nr_segs, false) == BIO_MERGE_OK;
        }
        // SAFETY: The request list remains live.
        rq = unsafe { (*rq).__bindgen_anon_1.rq_next };
    }
    false
}

/// Scans a software request list for a merge candidate.
///
/// # Safety
///
/// The queue, list, and BIO must remain live, and the caller must hold the
/// list lock.
#[export]
unsafe extern "C" fn blk_bio_list_merge(
    q: *mut Queue,
    list: *mut List,
    bio: *mut Bio,
    nr_segs: c_uint,
) -> bool {
    record(Stage::List);
    if stage_failure(Stage::List) {
        return false;
    }
    // SAFETY: The caller supplies a live list head.
    let mut node = unsafe { (*list).prev };
    let mut checked = 8;
    while node != list && checked != 0 {
        checked -= 1;
        // SAFETY: A linked request node embeds the list node.
        let rq = unsafe { bindings::rust_helper_blk_queuelist_entry(node) };
        match attempt_bio_merge(q, rq, bio, nr_segs, true) {
            BIO_MERGE_NONE => {}
            BIO_MERGE_OK => return true,
            BIO_MERGE_FAILED => return false,
            _ => return false,
        }
        // SAFETY: The list remains live while the caller holds its lock.
        node = unsafe { (*node).prev };
    }
    false
}

/// Attempts a scheduler merge after elevator selection.
///
/// # Safety
///
/// The queue, BIO, and output request pointer must remain live.
#[export]
unsafe extern "C" fn blk_mq_sched_try_merge(
    q: *mut Queue,
    bio: *mut Bio,
    nr_segs: c_uint,
    merged_request: *mut *mut Request,
) -> bool {
    record(Stage::Sched);
    if stage_failure(Stage::Sched) {
        return false;
    }
    let mut rq = ptr::null_mut();
    // SAFETY: The queue, BIO, and selected request remain live.
    match unsafe { elv_merge(q, &mut rq, bio) } {
        ELEVATOR_BACK_MERGE => {
            // SAFETY: The selected request and BIO remain live.
            if !unsafe { bindings::rust_helper_blk_mq_sched_allow_merge(q, rq, bio) } {
                return false;
            }
            // SAFETY: The selected request and BIO remain live.
            if unsafe { bindings::rust_helper_bio_attempt_back_merge(rq, bio, nr_segs) }
                != BIO_MERGE_OK
            {
                return false;
            }
            // SAFETY: The output pointer and selected request remain live.
            unsafe { *merged_request = bindings::rust_helper_attempt_back_merge(q, rq) };
            // SAFETY: The output pointer and selected request remain live.
            if unsafe { (*merged_request).is_null() } {
                // SAFETY: The queue and merged request remain live.
                unsafe {
                    bindings::rust_helper_elv_merged_request(q, rq, ELEVATOR_BACK_MERGE as c_uint)
                };
            }
            true
        }
        ELEVATOR_FRONT_MERGE => {
            // SAFETY: The selected request and BIO remain live.
            if !unsafe { bindings::rust_helper_blk_mq_sched_allow_merge(q, rq, bio) } {
                return false;
            }
            // SAFETY: The selected request and BIO remain live.
            if unsafe { bindings::rust_helper_bio_attempt_front_merge(rq, bio, nr_segs) }
                != BIO_MERGE_OK
            {
                return false;
            }
            // SAFETY: The output pointer and selected request remain live.
            unsafe { *merged_request = bindings::rust_helper_attempt_front_merge(q, rq) };
            // SAFETY: The output pointer and selected request remain live.
            if unsafe { (*merged_request).is_null() } {
                // SAFETY: The queue and merged request remain live.
                unsafe {
                    bindings::rust_helper_elv_merged_request(q, rq, ELEVATOR_FRONT_MERGE as c_uint)
                };
            }
            true
        }
        ELEVATOR_DISCARD_MERGE => {
            // SAFETY: The selected request and BIO remain live.
            unsafe { bindings::rust_helper_bio_attempt_discard_merge(q, rq, bio) == BIO_MERGE_OK }
        }
        _ => false,
    }
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
/// Resets all request merge test counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_request_merge_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
/// Returns the observation count for one merge stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_request_merge_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
/// Returns the number of injected merge failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_request_merge_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
/// Requests one failure at a merge stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_request_merge_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BLOCK_REQUEST_MERGE_STATE_KUNIT_TEST)]
/// Simulates one merge-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_request_merge_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return -(bindings::EINVAL as c_int);
    };
    record(stage);
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        0
    } else {
        -(bindings::EINVAL as c_int)
    }
}
