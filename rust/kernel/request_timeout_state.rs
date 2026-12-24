// SPDX-License-Identifier: GPL-2.0-only

//! Native request timeout and requeue state.
//!
//! Rust owns requeue list selection and insertion order, rolling timeout scan
//! admission, callback results, earliest-deadline tracking, timer replacement
//! policy, queue cleanup, and abort ordering. C retains shared layouts and
//! narrow list, lock, queue, tag, workqueue, timer, reference, and diagnostic
//! primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr::addr_of_mut;
use macros::export;

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type ExpiredData = bindings::blk_expired_data;
type Hctx = bindings::blk_mq_hw_ctx;
type ListHead = bindings::list_head;
type Queue = bindings::request_queue;
type Request = bindings::request;
type Set = bindings::blk_mq_tag_set;
type Work = bindings::work_struct;

const MQ_RQ_IN_FLIGHT: c_uint = bindings::mq_rq_state_MQ_RQ_IN_FLIGHT;
const CALLBACK_ABSENT: c_int = -1;
const CALLBACK_DONE: c_int = bindings::blk_eh_timer_return_BLK_EH_DONE as c_int;
const CALLBACK_RESET: c_int = bindings::blk_eh_timer_return_BLK_EH_RESET_TIMER as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    RequeueReset = 0,
    RequeueEnqueue = 1,
    RequeueKick = 2,
    RequeueWork = 3,
    TimeoutCallback = 4,
    TimerReset = 5,
    Abort = 6,
    ExpiryCheck = 7,
    TimeoutScan = 8,
    TimeoutReschedule = 9,
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 64;
#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

fn record(_stage: Stage) {
    #[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    let failed = fail_requested(stage);
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}

#[cfg(not(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn check_stage(stage: Stage) -> bool {
    record(stage);
    stage_failure(stage)
}

#[inline]
fn set_rq_timed_out(request: *mut Request) {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_set_rq_timed_out(request) };
}

#[inline]
fn clear_rq_timed_out(request: *mut Request) {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_clear_rq_timed_out(request) };
}

#[inline]
fn rq_is_timed_out(request: *const Request) -> bool {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_test_rq_timed_out(request) }
}

#[inline]
fn read_rq_timeout(request: *const Request) -> c_uint {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_read_rq_timeout(request) }
}

#[inline]
fn set_rq_timeout_default(request: *mut Request) {
    // SAFETY: The live request owns its queue and default-timeout fields.
    unsafe { bindings::rust_helper_request_timeout_set_rq_timeout_default(request) };
}

#[inline]
fn write_deadline(request: *mut Request, deadline: c_ulong) {
    // SAFETY: The caller supplies a live request deadline.
    unsafe {
        bindings::rust_helper_request_timeout_write_deadline(request, deadline);
    }
}

#[inline]
fn read_deadline(request: *const Request) -> c_ulong {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_read_deadline(request) }
}

#[inline]
fn jiffies_now() -> c_ulong {
    // SAFETY: The helper reads the retained jiffies representation.
    unsafe { bindings::rust_helper_request_timeout_jiffies_now() }
}

#[inline]
fn time_after_eq(left: c_ulong, right: c_ulong) -> bool {
    // SAFETY: The helper performs the retained wraparound comparison.
    unsafe { bindings::rust_helper_request_timeout_time_after_eq(left, right) }
}

#[inline]
fn time_after(left: c_ulong, right: c_ulong) -> bool {
    // SAFETY: The helper performs the retained wraparound comparison.
    unsafe { bindings::rust_helper_request_timeout_time_after(left, right) }
}

#[inline]
fn time_before(left: c_ulong, right: c_ulong) -> bool {
    // SAFETY: The helper performs the retained wraparound comparison.
    unsafe { bindings::rust_helper_request_timeout_time_before(left, right) }
}

#[inline]
fn round_jiffies(jiffies: c_ulong) -> c_ulong {
    // SAFETY: The helper applies the retained timeout rounding policy.
    unsafe { bindings::rust_helper_request_timeout_round_jiffies(jiffies) }
}

#[inline]
fn max_timeout() -> c_ulong {
    // SAFETY: The helper reads the retained maximum timeout value.
    unsafe { bindings::rust_helper_request_timeout_max_timeout() }
}

#[inline]
fn timer_pending(queue: *const Queue) -> bool {
    // SAFETY: The caller supplies a live queue timer.
    unsafe { bindings::rust_helper_request_timeout_timer_pending(queue) }
}

#[inline]
fn timer_expires(queue: *const Queue) -> c_ulong {
    // SAFETY: The caller supplies a live queue timer.
    unsafe { bindings::rust_helper_request_timeout_timer_expires(queue) }
}

#[inline]
fn timer_tolerance() -> c_ulong {
    // SAFETY: The helper reads the retained timer tolerance.
    unsafe { bindings::rust_helper_request_timeout_timer_tolerance() }
}

#[inline]
fn mod_timer(queue: *mut Queue, expiry: c_ulong) {
    // SAFETY: The caller supplies a live queue timer.
    unsafe { bindings::rust_helper_request_timeout_mod_timer(queue, expiry) };
}

#[inline]
fn schedule_timeout_work(queue: *mut Queue) {
    // SAFETY: The caller supplies a live queue work item.
    unsafe { bindings::rust_helper_request_timeout_schedule_timeout_work(queue) };
}

#[inline]
fn put_driver_tag(request: *mut Request) {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_put_driver_tag(request) };
}

#[inline]
fn trace_requeue(request: *mut Request) {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_trace_requeue(request) };
}

#[inline]
fn rq_qos_requeue(queue: *mut Queue, request: *mut Request) {
    // SAFETY: The live queue and request participate in requeue accounting.
    unsafe {
        bindings::rust_helper_request_timeout_rq_qos_requeue(queue, request);
    }
}

#[inline]
fn rq_started(request: *const Request) -> bool {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_rq_started(request) }
}

#[inline]
fn write_rq_idle(request: *mut Request) {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_write_rq_idle(request) };
}

#[inline]
fn sched_requeue_request(request: *mut Request) {
    // SAFETY: The caller supplies a live request.
    unsafe {
        bindings::rust_helper_request_timeout_sched_requeue_request(request);
    }
}

#[inline]
fn lock_requeue(queue: *mut Queue) {
    // SAFETY: The caller supplies a live queue requeue lock.
    unsafe { bindings::rust_helper_request_timeout_lock_requeue(queue) };
}

#[inline]
fn unlock_requeue(queue: *mut Queue) {
    // SAFETY: The caller owns the live queue requeue lock.
    unsafe { bindings::rust_helper_request_timeout_unlock_requeue(queue) };
}

#[inline]
fn list_add_tail_request(list: *mut ListHead, request: *mut Request) {
    // SAFETY: The list is live and the request is not linked elsewhere.
    unsafe {
        bindings::rust_helper_request_timeout_list_add_tail_request(list, request);
    }
}

#[inline]
fn list_splice_init(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: Both arguments are live request-list heads.
    unsafe {
        bindings::rust_helper_request_timeout_list_splice_init(list, head);
    }
}

#[inline]
fn list_empty(list: *const ListHead) -> bool {
    // SAFETY: The caller supplies a live list head.
    unsafe { bindings::rust_helper_request_timeout_list_empty(list) }
}

#[inline]
fn first_request(list: *const ListHead) -> *mut Request {
    // SAFETY: The caller supplies a nonempty request list.
    unsafe { bindings::rust_helper_request_timeout_first_request(list) }
}

#[inline]
fn del_init_request(request: *mut Request) {
    // SAFETY: The request is linked into a live list.
    unsafe {
        bindings::rust_helper_request_timeout_del_init_request(request);
    }
}

#[inline]
fn rq_dontprep(request: *const Request) -> bool {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_rq_dontprep(request) }
}

#[inline]
fn bypass_insert(request: *mut Request) {
    // SAFETY: The caller supplies a prepared live request.
    unsafe { bindings::rust_helper_request_timeout_bypass_insert(request) };
}

#[inline]
fn insert_head(request: *mut Request) {
    // SAFETY: The caller supplies a prepared live request.
    unsafe { bindings::rust_helper_request_timeout_insert_head(request) };
}

#[inline]
fn insert_tail(request: *mut Request) {
    // SAFETY: The caller supplies a prepared live request.
    unsafe { bindings::rust_helper_request_timeout_insert_tail(request) };
}

#[inline]
fn run_hw_queues(queue: *mut Queue) {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_request_timeout_run_hw_queues(queue) };
}

#[inline]
fn queue_from_requeue_work(work: *const Work) -> *mut Queue {
    // SAFETY: The work item is embedded in a live request queue.
    unsafe { bindings::rust_helper_request_timeout_queue_from_requeue_work(work) }
}

#[inline]
fn kick_requeue_work(queue: *mut Queue) {
    // SAFETY: The caller supplies a live queue delayed work item.
    unsafe {
        bindings::rust_helper_request_timeout_kick_requeue_work(queue);
    }
}

#[inline]
fn delay_kick_requeue_work(queue: *mut Queue, msecs: c_ulong) {
    // SAFETY: The caller supplies a live queue delayed work item.
    unsafe {
        bindings::rust_helper_request_timeout_delay_kick_requeue_work(queue, msecs);
    }
}

#[inline]
fn list_init(list: *mut ListHead) {
    // SAFETY: The caller supplies uninitialized list-head storage.
    unsafe { bindings::rust_helper_request_timeout_list_init(list) };
}

#[inline]
fn call_timeout_callback(request: *mut Request) -> c_int {
    // SAFETY: The caller supplies a live request with retained timeout ABI.
    unsafe { bindings::rust_helper_request_timeout_call_callback(request) }
}

#[inline]
fn warn_once(condition: bool) {
    // SAFETY: The helper emits the retained once-warning.
    unsafe {
        bindings::rust_helper_request_timeout_warn_once(condition);
    }
}

#[inline]
fn read_rq_state(request: *const Request) -> c_uint {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_request_timeout_read_rq_state(request) }
}

#[inline]
fn queue_from_timeout_work(work: *const Work) -> *mut Queue {
    // SAFETY: The work item is embedded in a live request queue.
    unsafe { bindings::rust_helper_request_timeout_queue_from_timeout_work(work) }
}

#[inline]
fn queue_usage_tryget(queue: *mut Queue) -> bool {
    // SAFETY: The caller supplies a live queue usage reference.
    unsafe { bindings::rust_helper_request_timeout_queue_usage_tryget(queue) }
}

#[inline]
fn queue_exit(queue: *mut Queue) {
    // SAFETY: The caller owns a queue usage reference.
    unsafe { bindings::rust_helper_request_timeout_queue_exit(queue) };
}

#[inline]
fn busy_iter(
    queue: *mut Queue,
    callback: Option<unsafe extern "C" fn(*mut Request, *mut c_void) -> bool>,
    private: *mut c_void,
) {
    // SAFETY: The queue is live and callback matches the retained ABI.
    unsafe {
        bindings::rust_helper_request_timeout_busy_iter(queue, callback, private);
    }
}

#[inline]
fn wait_quiesce(set: *mut Set) {
    // SAFETY: The caller supplies a live tag set for submit quiescence.
    unsafe {
        bindings::rust_helper_request_timeout_wait_quiesce(set);
    }
}

#[inline]
fn hw_queue_count(queue: *const Queue) -> c_uint {
    // SAFETY: The caller supplies a live queue.
    unsafe { bindings::rust_helper_request_timeout_hw_queue_count(queue) }
}

#[inline]
fn hw_queue_at(queue: *const Queue, index: c_uint) -> *mut Hctx {
    // SAFETY: The caller supplies a live queue and an in-range index.
    unsafe { bindings::rust_helper_request_timeout_hw_queue_at(queue, index) }
}

#[inline]
fn hw_queue_mapped(hctx: *const Hctx) -> bool {
    // SAFETY: The caller supplies a live hardware context.
    unsafe { bindings::rust_helper_request_timeout_hw_queue_mapped(hctx) }
}

#[inline]
fn tag_idle(hctx: *mut Hctx) {
    // SAFETY: The caller supplies a live mapped hardware context.
    unsafe {
        bindings::rust_helper_request_timeout_tag_idle(hctx);
    }
}

fn blk_rq_timeout_impl(timeout: c_ulong) -> c_ulong {
    let maxt = round_jiffies(jiffies_now().wrapping_add(max_timeout()));
    if time_after(timeout, maxt) {
        maxt
    } else {
        timeout
    }
}

fn blk_add_timer_impl(request: *mut Request) {
    if check_stage(Stage::TimerReset) {
        return;
    }

    // SAFETY: The caller supplies a live request and owning queue.
    let queue = unsafe { (*request).q };
    let mut timeout = read_rq_timeout(request);
    if timeout == 0 {
        set_rq_timeout_default(request);
        timeout = read_rq_timeout(request);
    }
    clear_rq_timed_out(request);

    let expiry = jiffies_now().wrapping_add(timeout as c_ulong);
    write_deadline(request, expiry);
    let rounded = round_jiffies(expiry);
    let expiry = blk_rq_timeout_impl(rounded);
    let pending = timer_pending(queue);
    let expires = if pending { timer_expires(queue) } else { 0 };

    if !pending || time_before(expiry, expires) {
        let diff = if pending {
            expires.wrapping_sub(expiry)
        } else {
            0
        };
        if !pending || diff >= timer_tolerance() {
            mod_timer(queue, expiry);
        }
    }
}

fn requeue_request_impl(request: *mut Request) -> bool {
    if check_stage(Stage::RequeueReset) {
        return false;
    }

    // SAFETY: The caller supplies a live request and owning queue.
    let queue = unsafe { (*request).q };
    put_driver_tag(request);
    trace_requeue(request);
    rq_qos_requeue(queue, request);
    if rq_started(request) {
        write_rq_idle(request);
        clear_rq_timed_out(request);
    }
    true
}

fn kick_requeue_list_impl(queue: *mut Queue) {
    kick_requeue_work(queue);
}

fn rq_timed_out_impl(request: *mut Request) {
    set_rq_timed_out(request);
    if check_stage(Stage::TimeoutCallback) {
        return;
    }

    let callback = call_timeout_callback(request);
    if callback == CALLBACK_ABSENT {
        blk_add_timer_impl(request);
        return;
    }
    if callback == CALLBACK_DONE {
        return;
    }
    warn_once(callback != CALLBACK_RESET);
    blk_add_timer_impl(request);
}

fn req_expired_impl(request: *mut Request, expired: *mut ExpiredData) -> bool {
    if check_stage(Stage::ExpiryCheck) {
        return false;
    }

    if read_rq_state(request) != MQ_RQ_IN_FLIGHT {
        return false;
    }
    if rq_is_timed_out(request) {
        return false;
    }

    // SAFETY: The caller supplies initialized expiration tracking.
    let timeout_start = unsafe { (*expired).timeout_start };
    let deadline = read_deadline(request);
    if time_after_eq(timeout_start, deadline) {
        return true;
    }

    // SAFETY: The caller supplies initialized expiration tracking.
    let next = unsafe { (*expired).next };
    if next == 0 || time_after(next, deadline) {
        // SAFETY: The caller supplies initialized expiration tracking.
        unsafe {
            (*expired).next = deadline;
        }
    }
    false
}

/// Resets a request for requeue and clears started-timeout state.
///
/// # Safety
///
/// `request` must point to a live block request.
#[export]
unsafe extern "C" fn __blk_mq_requeue_request(request: *mut Request) {
    let _ = requeue_request_impl(request);
}

/// Requeues a request to the scheduler and queue work lists.
///
/// # Safety
///
/// `request` must point to a live block request.
#[export]
unsafe extern "C" fn blk_mq_requeue_request(request: *mut Request, kick_requeue_list: bool) {
    if !requeue_request_impl(request) {
        return;
    }
    if check_stage(Stage::RequeueEnqueue) {
        return;
    }

    // SAFETY: The caller supplies a live request and owning queue.
    let queue = unsafe { (*request).q };
    sched_requeue_request(request);
    lock_requeue(queue);
    // SAFETY: The live queue owns the requeue list and lock.
    list_add_tail_request(unsafe { addr_of_mut!((*queue).requeue_list) }, request);
    unlock_requeue(queue);

    if kick_requeue_list && !check_stage(Stage::RequeueKick) {
        kick_requeue_list_impl(queue);
    }
}

/// Dispatches queued and flush requests back to the block queue.
///
/// # Safety
///
/// `work` must be the embedded requeue work of a live request queue.
#[export]
unsafe extern "C" fn blk_mq_requeue_work(work: *mut Work) {
    if check_stage(Stage::RequeueWork) {
        return;
    }

    let queue = queue_from_requeue_work(work);
    let mut request_list = MaybeUninit::<ListHead>::uninit();
    let mut flush_list = MaybeUninit::<ListHead>::uninit();
    let request_list_ptr = request_list.as_mut_ptr();
    let flush_list_ptr = flush_list.as_mut_ptr();
    list_init(request_list_ptr);
    list_init(flush_list_ptr);

    lock_requeue(queue);
    list_splice_init(
        // SAFETY: The live queue owns its requeue and flush lists.
        unsafe { addr_of_mut!((*queue).requeue_list) },
        request_list_ptr,
    );
    // SAFETY: The live queue owns its flush list.
    list_splice_init(unsafe { addr_of_mut!((*queue).flush_list) }, flush_list_ptr);
    unlock_requeue(queue);

    while !list_empty(request_list_ptr) {
        let request = first_request(request_list_ptr);
        del_init_request(request);
        if rq_dontprep(request) {
            bypass_insert(request);
        } else {
            insert_head(request);
        }
    }
    while !list_empty(flush_list_ptr) {
        let request = first_request(flush_list_ptr);
        del_init_request(request);
        insert_tail(request);
    }

    run_hw_queues(queue);
}

/// Schedules immediate requeue work for a live queue.
///
/// # Safety
///
/// `queue` must point to a live request queue.
#[export]
unsafe extern "C" fn blk_mq_kick_requeue_list(queue: *mut Queue) {
    kick_requeue_list_impl(queue);
}

/// Schedules delayed requeue work for a live queue.
///
/// # Safety
///
/// `queue` must point to a live request queue.
#[export]
unsafe extern "C" fn blk_mq_delay_kick_requeue_list(queue: *mut Queue, msecs: c_ulong) {
    delay_kick_requeue_work(queue, msecs);
}

/// Runs the retained timeout handler for one expired request.
///
/// # Safety
///
/// `request` must point to a live in-flight request.
#[export]
unsafe extern "C" fn blk_mq_rq_timed_out(request: *mut Request) {
    rq_timed_out_impl(request);
}

/// Computes whether one request expired and updates the next deadline.
///
/// # Safety
///
/// `request` and `expired` must point to live state.
#[export]
unsafe extern "C" fn blk_mq_req_expired(request: *mut Request, expired: *mut ExpiredData) -> bool {
    req_expired_impl(request, expired)
}

/// Finds one expired request during the first rolling scan.
///
/// # Safety
///
/// `request` is live and `priv_data` points to expiration tracking.
#[export]
unsafe extern "C" fn blk_mq_check_expired(request: *mut Request, priv_data: *mut c_void) -> bool {
    let expired = priv_data.cast::<ExpiredData>();
    if req_expired_impl(request, expired) {
        // SAFETY: The retained tag iterator supplies live tracking storage.
        unsafe {
            (*expired).has_timedout_rq = true;
        }
        return false;
    }
    true
}

/// Runs timeout callbacks during the second rolling scan.
///
/// # Safety
///
/// `request` is live and `priv_data` points to expiration tracking.
#[export]
unsafe extern "C" fn blk_mq_handle_expired(request: *mut Request, priv_data: *mut c_void) -> bool {
    if req_expired_impl(request, priv_data.cast::<ExpiredData>()) {
        rq_timed_out_impl(request);
    }
    true
}

/// Processes one rolling timeout scan for a request queue.
///
/// # Safety
///
/// `work` must be the embedded timeout work of a live request queue.
#[export]
unsafe extern "C" fn blk_mq_timeout_work(work: *mut Work) {
    if check_stage(Stage::TimeoutScan) {
        return;
    }

    let queue = queue_from_timeout_work(work);
    // SAFETY: ExpiredData is a plain C layout where all-zero is valid.
    let mut expired: ExpiredData = unsafe { core::mem::zeroed() };
    expired.timeout_start = jiffies_now();
    let expired_ptr = addr_of_mut!(expired).cast::<c_void>();

    if !queue_usage_tryget(queue) {
        return;
    }

    busy_iter(queue, Some(blk_mq_check_expired), expired_ptr);
    if expired.has_timedout_rq {
        // SAFETY: The live queue owns its tag set.
        wait_quiesce(unsafe { (*queue).tag_set });
        expired.next = 0;
        busy_iter(queue, Some(blk_mq_handle_expired), expired_ptr);
    }

    if !check_stage(Stage::TimeoutReschedule) {
        if expired.next != 0 {
            mod_timer(queue, expired.next);
        } else {
            let count = hw_queue_count(queue);
            for index in 0..count {
                let hctx = hw_queue_at(queue, index);
                if hw_queue_mapped(hctx) {
                    tag_idle(hctx);
                }
            }
        }
    }
    queue_exit(queue);
}

/// Requests immediate timeout recovery for one request.
///
/// # Safety
///
/// `request` must point to a live in-flight request.
#[export]
unsafe extern "C" fn blk_abort_request(request: *mut Request) {
    if check_stage(Stage::Abort) {
        return;
    }

    write_deadline(request, jiffies_now());
    // SAFETY: The live request owns its request queue.
    schedule_timeout_work(unsafe { (*request).q });
}

/// Clamps one request timeout to the rolling maximum.
///
/// # Safety
///
/// This entry only performs integer timeout arithmetic.
#[export]
unsafe extern "C" fn blk_rq_timeout(timeout: c_ulong) -> c_ulong {
    blk_rq_timeout_impl(timeout)
}

/// Starts or resets the rolling timeout timer for one request.
///
/// # Safety
///
/// `request` must point to a live block request.
#[export]
unsafe extern "C" fn blk_add_timer(request: *mut Request) {
    blk_add_timer_impl(request);
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
/// Resets request-timeout observation controls.
#[export]
extern "C" fn rust_request_timeout_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    for item in &TRACE {
        item.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Release);
    CAPTURE.store(false, Ordering::Release);
    TRACE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
/// Enables or disables request-timeout trace capture.
#[export]
extern "C" fn rust_request_timeout_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
/// Returns the observation count for one request-timeout stage.
#[export]
extern "C" fn rust_request_timeout_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
/// Returns the number of consumed request-timeout failures.
#[export]
extern "C" fn rust_request_timeout_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
/// Requests one failure at a request-timeout stage.
#[export]
extern "C" fn rust_request_timeout_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
/// Returns the number of captured trace entries.
#[export]
extern "C" fn rust_request_timeout_state_test_trace_count() -> c_uint {
    core::cmp::min(TRACE_COUNT.load(Ordering::Acquire), TRACE_LIMIT as u32)
}

#[cfg(CONFIG_BLK_MQ_REQUEST_TIMEOUT_STATE_KUNIT_TEST)]
/// Returns one captured request-timeout trace entry.
#[export]
extern "C" fn rust_request_timeout_state_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
