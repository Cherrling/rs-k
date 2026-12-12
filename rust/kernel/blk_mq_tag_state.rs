// SPDX-License-Identifier: GPL-2.0-only

//! Native block-mq tag allocation and reservation state.
//!
//! Rust owns shared-queue active state, ordinary and reserved tag selection,
//! batch allocation, tag release, wait-loop ordering, resize transitions, and
//! unique-tag encoding. C retains sbitmap storage and allocation, locks, wait
//! queues, queue dispatch, request counts, tracing, tag-map iteration, and the
//! complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type AllocData = bindings::blk_mq_alloc_data;
type Ctx = bindings::blk_mq_ctx;
type Hctx = bindings::blk_mq_hw_ctx;
type Queue = bindings::request_queue;
type Request = bindings::request;
type SbitmapQueue = bindings::sbitmap_queue;
type Set = bindings::blk_mq_tag_set;
type Tags = bindings::blk_mq_tags;
type Wait = bindings::sbq_wait;
type WaitState = bindings::sbq_wait_state;

const NO_TAG: c_uint = bindings::RUST_BLK_MQ_NO_TAG as c_uint;
const TAG_QUEUE_SHARED: c_ulong = bindings::BLK_MQ_F_TAG_QUEUE_SHARED as c_ulong;
const REQUEST_RESERVED: c_uint = bindings::BLK_MQ_REQ_RESERVED;
const REQUEST_NOWAIT: c_uint = bindings::BLK_MQ_REQ_NOWAIT;
const UNIQUE_TAG_BITS: u32 = bindings::BLK_MQ_UNIQUE_TAG_BITS;
const UNIQUE_TAG_MASK: u32 = bindings::BLK_MQ_UNIQUE_TAG_MASK;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Busy = 0,
    Idle = 1,
    GetBatch = 2,
    GetTag = 3,
    PutTag = 4,
    PutTags = 5,
    Resize = 6,
    DriverTag = 7,
    Unique = 8,
    WakeUp = 9,
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
static WAIT_MODE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
static WAIT_COUNT: AtomicU32 = AtomicU32::new(0);

fn record(_stage: Stage) {
    #[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    if fail_requested(stage) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
#[inline]
fn wait_mode() -> bool {
    WAIT_MODE.load(Ordering::Acquire)
}

#[cfg(not(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST))]
#[inline]
fn wait_mode() -> bool {
    false
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
#[inline]
fn record_wait() {
    WAIT_COUNT.fetch_add(1, Ordering::Release);
}

#[cfg(not(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST))]
#[inline]
fn record_wait() {}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
#[inline]
fn record_wait_resume() {
    WAIT_COUNT.fetch_add(1, Ordering::Release);
}

#[cfg(not(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST))]
#[inline]
fn record_wait_resume() {}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
#[inline]
fn record_wait_acquired() {
    WAIT_COUNT.fetch_add(1, Ordering::Release);
}

#[cfg(not(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST))]
#[inline]
fn record_wait_acquired() {}

#[inline]
fn tags_from_data(data: *mut AllocData) -> *mut Tags {
    // SAFETY: The caller supplies live allocation data.
    unsafe { bindings::rust_helper_blk_mq_tags_from_data(data) }
}

#[inline]
fn bitmap_queue(tags: *mut Tags) -> *mut SbitmapQueue {
    // SAFETY: The caller supplies a live tag map.
    unsafe { core::ptr::from_mut(&mut (*tags).bitmap_tags) }
}

#[inline]
fn reserved_queue(tags: *mut Tags) -> *mut SbitmapQueue {
    // SAFETY: The caller supplies a live tag map.
    unsafe { core::ptr::from_mut(&mut (*tags).breserved_tags) }
}

#[inline]
fn try_get(bt: *mut SbitmapQueue, shallow_depth: c_uint) -> c_int {
    // SAFETY: The caller supplies a live sbitmap queue.
    unsafe { bindings::rust_helper_blk_mq_tag_try_get(bt, shallow_depth) }
}

#[inline]
fn wait_ptr(bt: *mut SbitmapQueue, hctx: *mut Hctx) -> *mut WaitState {
    // SAFETY: The caller supplies a live sbitmap queue and hardware queue.
    unsafe { bindings::rust_helper_blk_mq_tag_bt_wait_ptr(bt, hctx) }
}

#[inline]
fn run_hw_queue(hctx: *mut Hctx) {
    if wait_mode() {
        return;
    }
    // SAFETY: The caller supplies a live hardware queue.
    unsafe { bindings::rust_helper_blk_mq_tag_run_hw_queue(hctx) };
}

/// Starts the active-user transition for a shared tag map.
///
/// # Safety
///
/// The hardware queue and its tag map must remain live.
#[export]
unsafe extern "C" fn __blk_mq_tag_busy(hctx: *mut Hctx) {
    record(Stage::Busy);
    if stage_failure(Stage::Busy) {
        return;
    }
    // SAFETY: The caller supplies a live hardware queue.
    if !unsafe { bindings::rust_helper_blk_mq_tag_mark_active(hctx) } {
        return;
    }
    // SAFETY: The caller supplies a live tag map.
    let tags = unsafe { (*hctx).tags };
    // SAFETY: The tag map remains live while the queue is active.
    // SAFETY: The tag map remains live.
    unsafe { bindings::rust_helper_blk_mq_tag_add_user(tags) };
}

/// Wakes tag waiters for ordinary and optional reserved maps.
///
/// # Safety
///
/// The tag map must remain live.
#[export]
unsafe extern "C" fn blk_mq_tag_wakeup_all(tags: *mut Tags, include_reserve: bool) {
    record(Stage::WakeUp);
    // SAFETY: The caller supplies a live tag map.
    unsafe { bindings::sbitmap_queue_wake_all(&mut (*tags).bitmap_tags) };
    if include_reserve {
        // SAFETY: The caller supplies a live tag map.
        unsafe { bindings::sbitmap_queue_wake_all(&mut (*tags).breserved_tags) };
    }
}

/// Ends the active-user transition for a shared tag map.
///
/// # Safety
///
/// The hardware queue and its tag map must remain live.
#[export]
unsafe extern "C" fn __blk_mq_tag_idle(hctx: *mut Hctx) {
    record(Stage::Idle);
    if stage_failure(Stage::Idle) {
        return;
    }
    // SAFETY: The caller supplies a live hardware queue.
    if !unsafe { bindings::rust_helper_blk_mq_tag_clear_active(hctx) } {
        return;
    }
    // SAFETY: The caller supplies a live tag map.
    let tags = unsafe { (*hctx).tags };
    // SAFETY: The tag map remains live while the queue is active.
    // SAFETY: The tag map remains live while the queue is active.
    unsafe { bindings::rust_helper_blk_mq_tag_del_user(tags) };
    // SAFETY: The tag map remains live.
    unsafe { blk_mq_tag_wakeup_all(tags, false) };
}

/// Allocates a batch of ordinary tags.
///
/// # Safety
///
/// The allocation data must remain live. A successful return transfers the
/// returned tags to the caller.
#[export]
unsafe extern "C" fn blk_mq_get_tags(
    data: *mut AllocData,
    nr_tags: c_int,
    offset: *mut c_uint,
) -> c_ulong {
    record(Stage::GetBatch);
    if stage_failure(Stage::GetBatch) {
        return 0;
    }
    let tags = tags_from_data(data);
    // SAFETY: The caller supplies live allocation data and tag map.
    if unsafe {
        (*data).shallow_depth != 0
            || (*data).flags & REQUEST_RESERVED != 0
            || (*(*data).hctx).flags & TAG_QUEUE_SHARED != 0
    } {
        return 0;
    }
    // SAFETY: The tag map and output offset remain live.
    let ret = unsafe {
        bindings::rust_helper_blk_mq_tag_try_get_batch(&mut (*tags).bitmap_tags, nr_tags, offset)
    };
    // SAFETY: The output offset remains live.
    unsafe { *offset += (*tags).nr_reserved_tags };
    ret
}

/// Allocates one ordinary or reserved tag.
///
/// # Safety
///
/// The allocation data must remain live. A successful return transfers the
/// returned tag to the caller.
#[export]
unsafe extern "C" fn blk_mq_get_tag(data: *mut AllocData) -> c_uint {
    record(Stage::GetTag);
    if stage_failure(Stage::GetTag) {
        return NO_TAG;
    }
    let mut tags = tags_from_data(data);
    // SAFETY: The caller supplies live allocation data.
    let reserved = unsafe { (*data).flags & REQUEST_RESERVED != 0 };
    let mut bt;
    let tag_offset;
    if reserved {
        // SAFETY: The caller supplies a live tag map.
        if unsafe { (*tags).nr_reserved_tags == 0 } {
            // SAFETY: This state is a caller contract violation.
            unsafe { bindings::rust_helper_blk_mq_tag_warn_once() };
            return NO_TAG;
        }
        bt = reserved_queue(tags);
        tag_offset = 0;
    } else {
        bt = bitmap_queue(tags);
        // SAFETY: The tag map remains live.
        tag_offset = unsafe { (*tags).nr_reserved_tags };
    }

    // SAFETY: The caller supplies a live sbitmap queue.
    let mut tag = try_get(bt, unsafe { (*data).shallow_depth });
    if tag == NO_TAG as c_int {
        // SAFETY: The caller supplies live allocation data.
        if unsafe { (*data).flags & REQUEST_NOWAIT != 0 } {
            return NO_TAG;
        }

        // SAFETY: The caller supplies a live hardware queue.
        let hctx = unsafe { (*data).hctx };
        let mut ws = wait_ptr(bt, hctx);
        let mut wait = MaybeUninit::<Wait>::uninit();
        // SAFETY: The wait object is uninitialized scratch space.
        unsafe { bindings::rust_helper_blk_mq_tag_sbq_wait_init(wait.as_mut_ptr()) };

        loop {
            run_hw_queue(hctx);
            // SAFETY: The sbitmap queue remains live.
            tag = try_get(bt, unsafe { (*data).shallow_depth });
            if tag != NO_TAG as c_int {
                record_wait_acquired();
                break;
            }

            // SAFETY: The allocation data remains live.
            unsafe {
                bindings::rust_helper_blk_mq_tag_trace_wait(
                    (*data).q,
                    hctx,
                    bindings::rust_helper_blk_mq_tag_sched(data),
                    (*data).flags as c_uint,
                );
                bindings::rust_helper_blk_mq_tag_prepare_wait(bt, ws, wait.as_mut_ptr());
            }
            // SAFETY: The sbitmap queue remains live.
            tag = try_get(bt, unsafe { (*data).shallow_depth });
            if tag != NO_TAG as c_int {
                break;
            }

            let bt_prev = bt;
            record_wait();
            // SAFETY: The task is prepared to sleep on the sbitmap queue.
            unsafe { bindings::io_schedule() };
            record_wait_resume();
            // SAFETY: The wait was prepared on this sbitmap queue.
            unsafe { bindings::sbitmap_finish_wait(bt, ws, wait.as_mut_ptr()) };

            if !wait_mode() {
                // SAFETY: The request queue remains live.
                let ctx = unsafe { bindings::rust_helper_blk_mq_tag_get_ctx((*data).q) };
                // SAFETY: The software queue and command flags remain live.
                let mapped =
                    unsafe { bindings::rust_helper_blk_mq_tag_map_queue((*data).cmd_flags, ctx) };
                // SAFETY: The allocation data remains live.
                unsafe {
                    (*data).ctx = ctx;
                    (*data).hctx = mapped;
                }
                tags = tags_from_data(data);
                bt = {
                    if reserved {
                        reserved_queue(tags)
                    } else {
                        bitmap_queue(tags)
                    }
                };
            }

            if bt != bt_prev {
                // SAFETY: The previous sbitmap queue remains live.
                unsafe { bindings::sbitmap_queue_wake_up(bt_prev, 1) };
            }
            // SAFETY: The allocation data remains live.
            ws = wait_ptr(bt, unsafe { (*data).hctx });
        }

        // SAFETY: The wait was prepared on this sbitmap queue.
        unsafe { bindings::sbitmap_finish_wait(bt, ws, wait.as_mut_ptr()) };
    }

    // SAFETY: The allocation data and tag map remain live.
    if unsafe { bindings::rust_helper_blk_mq_tag_inactive((*data).hctx) } {
        // SAFETY: The allocation transferred this tag.
        unsafe {
            blk_mq_put_tag(tags, (*data).ctx, tag as c_uint + tag_offset);
        }
        return NO_TAG;
    }

    tag as c_uint + tag_offset
}

/// Releases one ordinary or reserved tag.
///
/// # Safety
///
/// The caller must transfer a tag acquired from this tag map.
#[export]
unsafe extern "C" fn blk_mq_put_tag(tags: *mut Tags, ctx: *mut Ctx, tag: c_uint) {
    record(Stage::PutTag);
    // SAFETY: The caller supplies a live tag map.
    if !unsafe { bindings::rust_helper_blk_mq_tag_is_reserved(tags, tag) } {
        // SAFETY: The tag map remains live.
        let real_tag = tag - unsafe { (*tags).nr_reserved_tags };
        // SAFETY: The tag map remains live.
        if unsafe { bindings::rust_helper_blk_mq_tag_invalid_tag(real_tag >= (*tags).nr_tags) } {
            return;
        }
        // SAFETY: The tag map remains live.
        unsafe {
            bindings::sbitmap_queue_clear(&mut (*tags).bitmap_tags, real_tag, (*ctx).cpu);
        }
    } else {
        // SAFETY: The tag map and software queue remain live.
        unsafe {
            bindings::sbitmap_queue_clear(&mut (*tags).breserved_tags, tag, (*ctx).cpu);
        }
    }
}

/// Releases an ordinary tag batch.
///
/// # Safety
///
/// The caller must transfer tags acquired from this tag map.
#[export]
unsafe extern "C" fn blk_mq_put_tags(tags: *mut Tags, tag_array: *mut c_int, nr_tags: c_int) {
    record(Stage::PutTags);
    // SAFETY: The tag map and tag array remain live.
    unsafe {
        bindings::sbitmap_queue_clear_batch(
            &mut (*tags).bitmap_tags,
            (*tags).nr_reserved_tags as c_int,
            tag_array,
            nr_tags,
        );
    }
}

/// Resizes the shared tag map.
///
/// # Safety
///
/// The tag set and its shared tag map must remain live.
#[export]
unsafe extern "C" fn blk_mq_tag_resize_shared_tags(set: *mut Set, size: c_uint) {
    record(Stage::Resize);
    if stage_failure(Stage::Resize) {
        return;
    }
    // SAFETY: The caller supplies a live tag set.
    unsafe {
        bindings::sbitmap_queue_resize(
            &mut (*(*set).shared_tags).bitmap_tags,
            size - (*set).reserved_tags,
        );
    }
}

/// Resizes scheduler-owned shared tags.
///
/// # Safety
///
/// The request queue and its scheduler tag map must remain live.
#[export]
unsafe extern "C" fn blk_mq_tag_update_sched_shared_tags(q: *mut Queue, nr: c_uint) {
    record(Stage::Resize);
    if stage_failure(Stage::Resize) {
        return;
    }
    // SAFETY: The caller supplies a live request queue.
    unsafe {
        bindings::sbitmap_queue_resize(
            &mut (*((*q).sched_shared_tags)).bitmap_tags,
            nr - (*(*q).tag_set).reserved_tags,
        );
    }
}

/// Encodes a hardware-queue number and request tag as one value.
///
/// # Safety
///
/// The request and its hardware queue must remain live.
#[export]
unsafe extern "C" fn blk_mq_unique_tag(rq: *mut Request) -> u32 {
    record(Stage::Unique);
    if stage_failure(Stage::Unique) {
        return 0;
    }
    // SAFETY: The caller supplies a live request.
    unsafe {
        ((*((*rq).mq_hctx)).queue_num << UNIQUE_TAG_BITS) | ((*rq).tag as u32 & UNIQUE_TAG_MASK)
    }
}

/// Allocates a driver tag for a request.
///
/// # Safety
///
/// The request and its hardware queue must remain live. A successful return
/// transfers one tag to the request.
#[export]
unsafe extern "C" fn __blk_mq_alloc_driver_tag(rq: *mut Request) -> bool {
    record(Stage::DriverTag);
    if stage_failure(Stage::DriverTag) {
        return false;
    }
    // SAFETY: The caller supplies a live request.
    let hctx = unsafe { (*rq).mq_hctx };
    // SAFETY: The hardware queue owns a live tag map.
    let tags = unsafe { (*hctx).tags };
    let mut bt = bitmap_queue(tags);
    // SAFETY: The tag map remains live.
    let mut tag_offset = unsafe { (*tags).nr_reserved_tags };

    // SAFETY: The hardware queue remains live.
    if unsafe { (*hctx).flags & TAG_QUEUE_SHARED != 0 } {
        // SAFETY: The hardware queue remains live.
        unsafe { __blk_mq_tag_busy(hctx) };
    }

    // SAFETY: The hardware queue and tag maps remain live.
    if unsafe {
        bindings::rust_helper_blk_mq_tag_is_reserved(
            (*hctx).sched_tags,
            (*rq).internal_tag as c_uint,
        )
    } {
        bt = reserved_queue(tags);
        tag_offset = 0;
    } else {
        // SAFETY: The hardware queue and tag map remain live.
        if !unsafe { bindings::rust_helper_blk_mq_hctx_may_queue(hctx, bt) } {
            return false;
        }
    }

    let tag = try_get(bt, 0);
    if tag == NO_TAG as c_int {
        return false;
    }
    // SAFETY: The request remains live.
    unsafe {
        (*rq).tag = tag + tag_offset as c_int;
        bindings::rust_helper_blk_mq_tag_inc_active_requests(hctx);
    }
    true
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
/// Resets block-mq tag state test controls.
#[export]
extern "C" fn rust_blk_mq_tag_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    WAIT_MODE.store(false, Ordering::Release);
    WAIT_COUNT.store(0, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
/// Returns the observation count for one tag stage.
#[export]
extern "C" fn rust_blk_mq_tag_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
/// Returns the number of injected tag-state failures.
#[export]
extern "C" fn rust_blk_mq_tag_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
/// Requests one failure at a tag stage.
#[export]
extern "C" fn rust_blk_mq_tag_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
/// Enables or disables the deterministic tag wait test mode.
#[export]
extern "C" fn rust_blk_mq_tag_state_test_wait_mode(enable: bool) {
    WAIT_MODE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_TAG_STATE_KUNIT_TEST)]
/// Returns the number of tag allocations that entered the wait path.
#[export]
extern "C" fn rust_blk_mq_tag_state_test_wait_count() -> c_uint {
    WAIT_COUNT.load(Ordering::Acquire)
}
