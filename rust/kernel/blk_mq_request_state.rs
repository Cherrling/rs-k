// SPDX-License-Identifier: GPL-2.0-only

//! Native block-mq request lifecycle state.
//!
//! Rust owns allocation admission, cached and batched allocation, tag retry
//! ordering, start publication, completion dispatch selection, request
//! accounting, end-I/O handling, reference release, and final tag return. C
//! retains shared layouts and queue, tag, reference, timer, IPI, softirq,
//! accounting, crypto, integrity, and callback primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use macros::export;

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type AllocData = bindings::blk_mq_alloc_data;
type Ctx = bindings::blk_mq_ctx;
type Hctx = bindings::blk_mq_hw_ctx;
type Plug = bindings::blk_plug;
type Queue = bindings::request_queue;
type Request = bindings::request;
type RqList = bindings::rq_list;
type Tags = bindings::blk_mq_tags;

const NO_TAG_U32: c_uint = bindings::RUST_BLK_MQ_REQUEST_NO_TAG as c_uint;
const NO_TAG_I32: c_int = -1;
const REQUEST_NOWAIT: c_uint = bindings::BLK_MQ_REQ_NOWAIT;
const REQUEST_RESERVED: c_uint = bindings::BLK_MQ_REQ_RESERVED;
const REQUEST_PM: c_uint = bindings::BLK_MQ_REQ_PM;

const OP_MASK: c_uint = 0xff;
const OP_READ: c_uint = bindings::req_op_REQ_OP_READ;
const OP_WRITE: c_uint = bindings::req_op_REQ_OP_WRITE;
const OP_FLUSH: c_uint = bindings::req_op_REQ_OP_FLUSH;
const OP_DRV_IN: c_uint = bindings::req_op_REQ_OP_DRV_IN;
const OP_DRV_OUT: c_uint = bindings::req_op_REQ_OP_DRV_OUT;
const REQUEST_POLLED: c_uint = 1 << bindings::req_flag_bits___REQ_POLLED;
const REQUEST_NOWAIT_FLAG: c_uint = 1 << bindings::req_flag_bits___REQ_NOWAIT;

const RQF_SCHED_TAGS: c_uint = 1 << bindings::rqf_flags___RQF_SCHED_TAGS;
const RQF_USE_SCHED: c_uint = 1 << bindings::rqf_flags___RQF_USE_SCHED;
const RQF_IO_STAT: c_uint = 1 << bindings::rqf_flags___RQF_IO_STAT;
const RQF_PM: c_uint = 1 << bindings::rqf_flags___RQF_PM;
const RQF_STATS: c_uint = 1 << bindings::rqf_flags___RQF_STATS;
const RQF_RESV: c_uint = 1 << bindings::rqf_flags___RQF_RESV;

const HCTX_DEFAULT: c_uint = bindings::hctx_type_HCTX_TYPE_DEFAULT;
const HCTX_READ: c_uint = bindings::hctx_type_HCTX_TYPE_READ;
const HCTX_POLL: c_uint = bindings::hctx_type_HCTX_TYPE_POLL;
const MQ_RQ_IDLE: c_uint = bindings::mq_rq_state_MQ_RQ_IDLE;
const MQ_RQ_IN_FLIGHT: c_uint = bindings::mq_rq_state_MQ_RQ_IN_FLIGHT;
const MQ_RQ_COMPLETE: c_uint = bindings::mq_rq_state_MQ_RQ_COMPLETE;
const RQ_END_IO_FREE: c_int = bindings::rq_end_io_ret_RQ_END_IO_FREE as c_int;

const TAG_QUEUE_SHARED: c_ulong = bindings::BLK_MQ_F_TAG_QUEUE_SHARED as c_ulong;
const QUEUE_FLAG_STATS: c_uint = bindings::QUEUE_FLAG_STATS;
const QUEUE_FLAG_SAME_COMP: c_uint = bindings::QUEUE_FLAG_SAME_COMP;
const QUEUE_FLAG_SAME_FORCE: c_uint = bindings::QUEUE_FLAG_SAME_FORCE;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Alloc = 0,
    Cache = 1,
    QueueEnter = 2,
    Batch = 3,
    Tag = 4,
    LateInit = 5,
    Start = 6,
    Remote = 7,
    End = 8,
    Free = 9,
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 64;
#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

fn record(_stage: Stage) {
    #[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    let failed = fail_requested(stage);
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}

#[cfg(not(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn current_plug() -> *mut Plug {
    // SAFETY: The helper reads the current task's retained plug pointer.
    unsafe { bindings::rust_helper_blk_mq_request_current_plug() }
}

#[inline]
fn list_empty(list: *const RqList) -> bool {
    // SAFETY: The caller supplies a live request-list head.
    unsafe { bindings::rust_helper_blk_mq_request_rq_list_empty(list) != 0 }
}

#[inline]
fn list_peek(list: *mut RqList) -> *mut Request {
    // SAFETY: The caller supplies a live request-list head.
    unsafe { bindings::rust_helper_blk_mq_request_rq_list_peek(list) }
}

#[inline]
fn list_pop(list: *mut RqList) -> *mut Request {
    // SAFETY: The caller supplies a live request-list head.
    unsafe { bindings::rust_helper_blk_mq_request_rq_list_pop(list) }
}

#[inline]
fn list_add_head(list: *mut RqList, request: *mut Request) {
    // SAFETY: The list and request are live and not linked elsewhere.
    unsafe { bindings::rust_helper_blk_mq_request_rq_list_add_head(list, request) };
}

#[inline]
fn list_init(request: *mut Request) {
    // SAFETY: The request is live and its queuelist is not linked elsewhere.
    unsafe { bindings::rust_helper_blk_mq_request_list_init(request) };
}

#[inline]
fn get_ctx(queue: *mut Queue) -> *mut Ctx {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_blk_mq_request_get_ctx(queue) }
}

#[inline]
fn get_ctx_cpu(queue: *mut Queue, cpu: c_uint) -> *mut Ctx {
    // SAFETY: The caller supplies a live queue and an online CPU index.
    unsafe { bindings::rust_helper_blk_mq_request_get_ctx_cpu(queue, cpu) }
}

#[inline]
fn map_queue(opf: c_uint, ctx: *mut Ctx) -> *mut Hctx {
    // SAFETY: The caller supplies live command flags and a software queue.
    unsafe { bindings::rust_helper_blk_mq_request_map_queue(opf, ctx) }
}

#[inline]
fn first_online_cpu(hctx: *mut Hctx) -> c_int {
    // SAFETY: The caller supplies a live hardware queue with a CPU mask.
    unsafe { bindings::rust_helper_blk_mq_request_first_online_cpu(hctx) }
}

#[inline]
fn queue_alloc_time(queue: *mut Queue) -> bool {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_blk_mq_request_queue_alloc_time(queue) }
}

#[inline]
fn limit_depth(queue: *mut Queue, opf: c_uint, data: *mut AllocData) {
    // SAFETY: The queue, command flags, and allocation data remain live.
    unsafe { bindings::rust_helper_blk_mq_request_limit_depth(queue, opf, data) };
}

#[inline]
fn error_ptr(error: c_int) -> *mut Request {
    // SAFETY: The C helper encodes the kernel error pointer representation.
    unsafe { bindings::rust_helper_blk_mq_request_error_ptr(error) }
}

#[inline]
fn rq_time_init(request: *mut Request, alloc_time_ns: u64) {
    // SAFETY: The live request may write its optional allocation time.
    unsafe { bindings::rust_helper_blk_mq_request_rq_time_init(request, alloc_time_ns) };
}

#[inline]
fn rq_hash_init(request: *mut Request) {
    // SAFETY: The request is live and its scheduler nodes are unused.
    unsafe { bindings::rust_helper_blk_mq_request_rq_hash_init(request) };
}

#[inline]
fn prepare_scheduler(request: *mut Request) {
    // SAFETY: The request belongs to a scheduler-enabled queue.
    unsafe { bindings::rust_helper_blk_mq_request_prepare_scheduler(request) };
}

#[inline]
fn crypto_defaults(request: *mut Request) {
    // SAFETY: The request is live and has no published crypto keyslot.
    unsafe { bindings::rust_helper_blk_mq_request_crypto_defaults(request) };
}

#[inline]
fn ref_set(request: *mut Request, value: c_int) {
    // SAFETY: The request is live and the caller owns initial publication.
    unsafe { bindings::rust_helper_blk_mq_request_ref_set(request, value) };
}

#[inline]
fn inc_active(hctx: *mut Hctx) {
    // SAFETY: The hardware queue and its shared request accounting are live.
    unsafe { bindings::rust_helper_blk_mq_request_inc_active(hctx) };
}

#[inline]
fn dec_active(hctx: *mut Hctx) {
    // SAFETY: The hardware queue and its shared request accounting are live.
    unsafe { bindings::rust_helper_blk_mq_request_dec_active(hctx) };
}

#[inline]
fn add_active(hctx: *mut Hctx, nr: c_int) {
    // SAFETY: The hardware queue and its shared request accounting are live.
    unsafe { bindings::rust_helper_blk_mq_request_add_active(hctx, nr) };
}

#[inline]
fn usage_get_many(queue: *mut Queue, nr: c_uint) {
    // SAFETY: The caller holds allocation ownership on the queue reference.
    unsafe { bindings::rust_helper_blk_mq_request_q_usage_get_many(queue, nr) };
}

#[inline]
fn msleep_short() {
    // SAFETY: The caller is in sleep-capable allocation context.
    unsafe { bindings::rust_helper_blk_mq_request_msleep_short() };
}

#[inline]
fn prefetch(request: *mut Request) {
    // SAFETY: The request is a live static request selected by a tag.
    unsafe { bindings::rust_helper_blk_mq_request_prefetch(request) };
}

#[inline]
fn time_ns() -> u64 {
    // SAFETY: The helper reads the retained block timestamp representation.
    unsafe { bindings::rust_helper_blk_mq_request_time_ns() }
}

#[inline]
fn trace_issue(request: *mut Request) {
    // SAFETY: The caller supplies a live request for the retained tracepoint.
    unsafe { bindings::rust_helper_blk_mq_request_trace_issue(request) };
}

#[inline]
fn rq_sectors(request: *mut Request) -> c_uint {
    // SAFETY: The request and its packet chain remain live.
    unsafe { bindings::rust_helper_blk_mq_request_rq_sectors(request) }
}

#[inline]
fn qos_issue(queue: *mut Queue, request: *mut Request) {
    // SAFETY: The request belongs to the live queue and its rq-qos chain.
    unsafe { bindings::rust_helper_blk_mq_request_qos_issue(queue, request) };
}

#[inline]
fn warn_once(condition: bool) {
    // SAFETY: The helper emits the retained one-time warning for the condition.
    unsafe { bindings::rust_helper_blk_mq_request_warn_once(condition) };
}

#[inline]
fn add_timer(request: *mut Request) {
    // SAFETY: The request is live and is entering in-flight state.
    unsafe { bindings::rust_helper_blk_mq_request_add_timer(request) };
}

#[inline]
fn has_integrity(request: *mut Request) -> bool {
    // SAFETY: The request and its queue and device state remain live.
    unsafe { bindings::rust_helper_blk_mq_request_has_integrity(request) }
}

#[inline]
fn integrity_prepare(request: *mut Request) {
    // SAFETY: The live write request has an integrity payload to prepare.
    unsafe { bindings::rust_helper_blk_mq_request_integrity_prepare(request) };
}

#[inline]
fn set_poll_cookie(request: *mut Request, queue_num: c_uint) {
    // SAFETY: The live request has a live polled bio.
    unsafe { bindings::rust_helper_blk_mq_request_set_poll_cookie(request, queue_num) };
}

#[inline]
fn raw_cpu() -> c_int {
    // SAFETY: The helper reads the current processor identity.
    unsafe { bindings::rust_helper_blk_mq_request_raw_cpu() }
}

#[inline]
fn force_irqthreads() -> bool {
    // SAFETY: The helper reads the retained IRQ-threading policy.
    unsafe { bindings::rust_helper_blk_mq_request_force_irqthreads() }
}

#[inline]
fn cpus_share_cache(cpu1: c_int, cpu2: c_int) -> bool {
    // SAFETY: Both indices identify CPUs known to the implementation.
    unsafe { bindings::rust_helper_blk_mq_request_cpus_share_cache(cpu1, cpu2) }
}

#[inline]
fn cpus_equal_capacity(cpu1: c_int, cpu2: c_int) -> bool {
    // SAFETY: Both indices identify CPUs known to the implementation.
    unsafe { bindings::rust_helper_blk_mq_request_cpus_equal_capacity(cpu1, cpu2) }
}

#[inline]
fn cpu_online(cpu: c_uint) -> bool {
    // SAFETY: The helper observes the retained online CPU mask.
    unsafe { bindings::rust_helper_blk_mq_request_cpu_online(cpu) }
}

#[inline]
fn complete_send_ipi(request: *mut Request) {
    // SAFETY: The request is live and owned by this completion path.
    unsafe { bindings::rust_helper_blk_mq_request_complete_send_ipi(request) };
}

#[inline]
fn complete_raise_softirq(request: *mut Request) {
    // SAFETY: The request is live and owned by this completion path.
    unsafe { bindings::rust_helper_blk_mq_request_complete_raise_softirq(request) };
}

#[inline]
fn complete_direct(request: *mut Request) {
    // SAFETY: The queue has a complete callback and the request is live.
    unsafe { bindings::rust_helper_blk_mq_request_complete_direct(request) };
}

#[inline]
fn zone_finish(request: *mut Request) {
    // SAFETY: The request still owns queue and zone state in finish context.
    unsafe { bindings::rust_helper_blk_mq_request_zone_finish(request) };
}

#[inline]
fn sched_finish(request: *mut Request) {
    // SAFETY: The request has RQF_USE_SCHED and a live scheduler queue.
    unsafe { bindings::rust_helper_blk_mq_request_sched_finish(request) };
}

#[inline]
fn qos_done(queue: *mut Queue, request: *mut Request) {
    // SAFETY: The request still belongs to the live queue in completion.
    unsafe { bindings::rust_helper_blk_mq_request_qos_done(queue, request) };
}

#[inline]
fn ref_put_and_test(request: *mut Request) -> bool {
    // SAFETY: The caller transfers one live request reference.
    unsafe { bindings::rust_helper_blk_mq_request_ref_put_and_test(request) }
}

#[inline]
fn crypto_free(request: *mut Request) {
    // SAFETY: The request is being released after its last reference.
    unsafe { bindings::rust_helper_blk_mq_request_crypto_free(request) };
}

#[inline]
fn pm_mark_last_busy(request: *mut Request) {
    // SAFETY: The request still owns its live queue during final release.
    unsafe { bindings::rust_helper_blk_mq_request_pm_mark_last_busy(request) };
}

#[inline]
fn sched_restart(hctx: *mut Hctx) {
    // SAFETY: The hardware queue remains live until the queue reference drops.
    unsafe { bindings::rust_helper_blk_mq_request_sched_restart(hctx) };
}

#[inline]
fn stat_add(request: *mut Request, now: u64) {
    // SAFETY: The request has RQF_STATS and live completion statistics.
    unsafe { bindings::rust_helper_blk_mq_request_stat_add(request, now) };
}

#[inline]
fn sched_completed(request: *mut Request, now: u64) {
    // SAFETY: The request has a live scheduler completion context.
    unsafe { bindings::rust_helper_blk_mq_request_sched_completed(request, now) };
}

#[inline]
fn account_io_done(request: *mut Request, now: u64) {
    // SAFETY: The request and its partition accounting state remain live.
    unsafe { bindings::rust_helper_blk_mq_request_account_io_done(request, now) };
}

#[inline]
fn end_io_call(request: *mut Request, error: bindings::blk_status_t) -> c_int {
    // SAFETY: The caller checked that the request has an end-I/O callback.
    unsafe { bindings::rust_helper_blk_mq_request_end_io_call(request, error) }
}

#[inline]
fn update_request(request: *mut Request, error: bindings::blk_status_t, bytes: c_uint) -> bool {
    // SAFETY: The request and bytes belong to the live completion state.
    unsafe { bindings::rust_helper_blk_mq_request_update(request, error, bytes) }
}

#[inline]
fn rq_bytes(request: *mut Request) -> c_uint {
    // SAFETY: The request and its packet chain remain live.
    unsafe { bindings::rust_helper_blk_mq_request_rq_bytes(request) }
}

#[inline]
fn warn_bug(condition: bool) {
    // SAFETY: The helper checks the completion invariant and raises BUG.
    unsafe { bindings::rust_helper_blk_mq_request_warn_bug(condition) };
}

#[inline]
fn write_state(request: *mut Request, state: c_uint) {
    // SAFETY: The caller owns or synchronizes the live request state.
    unsafe { bindings::rust_helper_blk_mq_request_write_state(request, state) };
}

#[inline]
fn read_state(request: *mut Request) -> c_uint {
    // SAFETY: The caller supplies a live request.
    unsafe { bindings::rust_helper_blk_mq_request_read_state(request) }
}

#[inline]
fn queue_flag(queue: *mut Queue, flag: c_uint) -> bool {
    // SAFETY: The helper atomically observes a live request queue's flags.
    unsafe { bindings::rust_helper_blk_mq_request_queue_flag(queue, flag) }
}

fn op_is_passthrough(opf: c_uint) -> bool {
    let op = opf & OP_MASK;
    op == OP_DRV_IN || op == OP_DRV_OUT
}

fn op_bypasses_scheduler(opf: c_uint) -> bool {
    let op = opf & OP_MASK;
    op == OP_FLUSH || op_is_passthrough(opf)
}

fn hctx_type(opf: c_uint) -> c_uint {
    if opf & REQUEST_POLLED != 0 {
        HCTX_POLL
    } else if opf & OP_MASK == OP_READ {
        HCTX_READ
    } else {
        HCTX_DEFAULT
    }
}

fn tags_from_data(data: *mut AllocData) -> *mut Tags {
    // SAFETY: The caller supplies live allocation data and maps a live hctx.
    let hctx = unsafe { (*data).hctx };
    // SAFETY: The allocation data selects one live tag set.
    if unsafe { (*data).rq_flags & RQF_SCHED_TAGS != 0 } {
        // SAFETY: Scheduler tags remain live for allocation.
        unsafe { (*hctx).sched_tags }
    } else {
        // SAFETY: Driver tags remain live for allocation.
        unsafe { (*hctx).tags }
    }
}

fn tag_busy(hctx: *mut Hctx) {
    // SAFETY: The caller supplies a live hardware queue.
    if unsafe { (*hctx).flags } & TAG_QUEUE_SHARED != 0 {
        // SAFETY: The shared hardware queue is live and can publish activity.
        unsafe { bindings::__blk_mq_tag_busy(hctx) };
    }
}

fn rq_ctx_init(data: *mut AllocData, tags: *mut Tags, tag: c_uint) -> *mut Request {
    // SAFETY: The caller selected a live static request for this tag.
    let rq = unsafe { *(*tags).static_rqs.add(tag as usize) };
    // SAFETY: Allocation data and the selected request remain live.
    unsafe {
        (*rq).q = (*data).q;
        (*rq).mq_ctx = (*data).ctx;
        (*rq).mq_hctx = (*data).hctx;
        (*rq).cmd_flags = (*data).cmd_flags;

        if (*data).flags & REQUEST_PM != 0 {
            (*data).rq_flags |= RQF_PM;
        }
        (*rq).rq_flags = (*data).rq_flags;

        if (*data).rq_flags & RQF_SCHED_TAGS != 0 {
            (*rq).tag = NO_TAG_I32;
            (*rq).internal_tag = tag as c_int;
        } else {
            (*rq).tag = tag as c_int;
            (*rq).internal_tag = NO_TAG_I32;
        }

        (*rq).timeout = 0;
        (*rq).part = core::ptr::null_mut();
        (*rq).io_start_time_ns = 0;
        (*rq).stats_sectors = 0;
        (*rq).nr_phys_segments = 0;
        (*rq).nr_integrity_segments = 0;
        (*rq).end_io = None;
        (*rq).end_io_data = core::ptr::null_mut();
        (*rq).deadline = 0;
    }

    crypto_defaults(rq);
    list_init(rq);
    ref_set(rq, 1);
    rq
}

fn rq_late_init(request: *mut Request, alloc_time_ns: u64, allow_failure: bool) -> bool {
    if allow_failure {
        record(Stage::LateInit);
        if stage_failure(Stage::LateInit) {
            return false;
        }
    }

    rq_time_init(request, alloc_time_ns);

    // SAFETY: The request was initialized from live allocation data.
    let rq_flags = unsafe { (*request).rq_flags };
    // SAFETY: The request still owns its live command flags.
    let cmd_flags = unsafe { (*request).cmd_flags };
    if rq_flags & RQF_SCHED_TAGS == 0
        || rq_flags & RQF_RESV != 0
        || op_bypasses_scheduler(cmd_flags)
    {
        return true;
    }

    // SAFETY: The request is exclusively owned during allocation.
    unsafe {
        (*request).rq_flags |= RQF_USE_SCHED;
    }
    rq_hash_init(request);
    prepare_scheduler(request);
    true
}

fn limit_request_depth(data: *mut AllocData) {
    // SAFETY: The allocation data contains live queue and hardware queue state.
    let queue = unsafe { (*data).q };
    // SAFETY: The queue remains live while the caller holds its usage reference.
    if unsafe { (*queue).elevator.is_null() } {
        // SAFETY: The allocation data contains a live hctx mapping.
        tag_busy(unsafe { (*data).hctx });
        return;
    }

    // SAFETY: The allocation data owns the scheduler-tag transition.
    unsafe {
        (*data).rq_flags |= RQF_SCHED_TAGS;
    }
    // SAFETY: The command flags remain live in the allocation data.
    let cmd_flags = unsafe { (*data).cmd_flags };
    if op_bypasses_scheduler(cmd_flags) {
        return;
    }
    // SAFETY: The flags remain live and reserved scheduler tags are invalid.
    warn_once(unsafe { (*data).flags & REQUEST_RESERVED != 0 });
    limit_depth(queue, cmd_flags, data);
}

fn get_tag(data: *mut AllocData) -> c_uint {
    record(Stage::Tag);
    if stage_failure(Stage::Tag) {
        return NO_TAG_U32;
    }
    // SAFETY: The allocation data remains live.
    unsafe { bindings::blk_mq_get_tag(data) }
}

fn alloc_batch(data: *mut AllocData) -> *mut Request {
    record(Stage::Batch);
    if stage_failure(Stage::Batch) {
        return core::ptr::null_mut();
    }

    let mut allocated: c_uint = 0;
    let mut request: Option<*mut Request> = None;
    loop {
        let mut tag_offset: c_uint = 0;
        // SAFETY: The caller owns the remaining batch allocation count.
        let wanted = unsafe { (*data).nr_tags } - allocated;
        // SAFETY: The tag allocator receives live allocation data and a valid
        // remaining count. A nonzero result transfers those tags.
        let mut tag_mask =
            unsafe { bindings::blk_mq_get_tags(data, wanted as c_int, &mut tag_offset) };
        if tag_mask == 0 {
            if allocated == 0 {
                return core::ptr::null_mut();
            }
            break;
        }

        let tags = tags_from_data(data);
        let mut bit: c_uint = 0;
        while tag_mask != 0 {
            if tag_mask & 1 != 0 {
                let tag = tag_offset + bit;
                // SAFETY: The tag was returned by the live tag map.
                let selected = unsafe { *(*tags).static_rqs.add(tag as usize) };
                prefetch(selected);
                request = Some(rq_ctx_init(data, tags, tag));
                // SAFETY: Batched allocation always provides a cached list.
                list_add_head(
                    unsafe { (*data).cached_rqs },
                    match request {
                        Some(request) => request,
                        None => core::ptr::null_mut(),
                    },
                );
                allocated += 1;
            }
            tag_mask >>= 1;
            bit += 1;
        }

        // SAFETY: The allocation count is live owned scratch state.
        if unsafe { (*data).nr_tags } <= allocated {
            break;
        }
    }

    // SAFETY: Allocation data remains live and owns the hctx mapping.
    let rq_flags = unsafe { (*data).rq_flags };
    if rq_flags & RQF_SCHED_TAGS == 0 {
        // SAFETY: The hardware queue remains live while usage is held.
        add_active(unsafe { (*data).hctx }, allocated as c_int);
    }
    if allocated > 1 {
        // SAFETY: The caller owns one usage reference and the batch adds the
        // remaining references before returning any request.
        usage_get_many(unsafe { (*data).q }, allocated - 1);
    }
    // SAFETY: The allocation data owns its remaining count.
    unsafe {
        (*data).nr_tags -= allocated;
    }
    if request.is_none() {
        return core::ptr::null_mut();
    }
    // SAFETY: Batched allocation always provides a cached list.
    list_pop(unsafe { (*data).cached_rqs })
}

fn alloc_internal(data: *mut AllocData) -> *mut Request {
    record(Stage::Alloc);
    if stage_failure(Stage::Alloc) {
        return core::ptr::null_mut();
    }

    // SAFETY: The caller supplies live allocation data and holds a usage ref.
    let queue = unsafe { (*data).q };
    let mut alloc_time_ns = 0;
    if queue_alloc_time(queue) {
        alloc_time_ns = time_ns();
    }

    // SAFETY: The caller supplies live command flags and mutable input flags.
    unsafe {
        if (*data).cmd_flags & REQUEST_NOWAIT_FLAG != 0 {
            (*data).flags |= REQUEST_NOWAIT;
        }
    }

    loop {
        let ctx = get_ctx(queue);
        // SAFETY: The live command flags select a software queue hardware type.
        let cmd_flags = unsafe { (*data).cmd_flags };
        let hctx = map_queue(cmd_flags, ctx);
        // SAFETY: The allocation data owns the retry mapping.
        unsafe {
            (*data).ctx = ctx;
            (*data).hctx = hctx;
        }
        limit_request_depth(data);

        // SAFETY: The live allocation flags decide reserved admission.
        unsafe {
            if (*data).flags & REQUEST_RESERVED != 0 {
                (*data).rq_flags |= RQF_RESV;
            }
        }

        // SAFETY: The batch count and cached list belong to this allocation.
        if unsafe { (*data).nr_tags } > 1 {
            let request = alloc_batch(data);
            if !request.is_null() {
                if rq_late_init(request, alloc_time_ns, false) {
                    return request;
                }
                return core::ptr::null_mut();
            }
            // SAFETY: A failed batch allocation collapses to one retry.
            unsafe {
                (*data).nr_tags = 1;
            }
        }

        let tag = get_tag(data);
        if tag == NO_TAG_U32 {
            // SAFETY: The live input flags decide whether to retry.
            if unsafe { (*data).flags & REQUEST_NOWAIT != 0 } {
                return core::ptr::null_mut();
            }
            msleep_short();
            continue;
        }

        // SAFETY: The allocation data retains the selected mapping and flags.
        let sched_tags = unsafe { (*data).rq_flags & RQF_SCHED_TAGS != 0 };
        if !sched_tags {
            // SAFETY: The selected hardware queue remains live.
            inc_active(unsafe { (*data).hctx });
        }

        let tags = tags_from_data(data);
        let request = rq_ctx_init(data, tags, tag);
        if rq_late_init(request, alloc_time_ns, true) {
            return request;
        }

        // Late initialization failed after the tag and active count were
        // acquired. Restore both before the caller releases its queue ref.
        if !sched_tags {
            // SAFETY: The selected hardware queue remains live.
            dec_active(unsafe { (*data).hctx });
        }
        // SAFETY: The tag and software queue remain live and transferred here.
        unsafe {
            bindings::blk_mq_put_tag(tags, (*data).ctx, tag);
        }
        return core::ptr::null_mut();
    }
}

fn queue_enter(queue: *mut Queue, flags: c_uint) -> c_int {
    record(Stage::QueueEnter);
    if stage_failure(Stage::QueueEnter) {
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The caller supplies a live request queue and admission flags.
    unsafe { bindings::blk_queue_enter(queue, flags) }
}

fn alloc_cached_request(queue: *mut Queue, opf: c_uint, flags: c_uint) -> *mut Request {
    record(Stage::Cache);
    if stage_failure(Stage::Cache) {
        return core::ptr::null_mut();
    }

    let plug = current_plug();
    if plug.is_null() {
        return core::ptr::null_mut();
    }

    // SAFETY: The plug belongs to the current task and remains live.
    let cached_list = unsafe { core::ptr::from_mut(&mut (*plug).cached_rqs) };
    if list_empty(cached_list) {
        // SAFETY: The plug's batching state remains live.
        if unsafe { (*plug).nr_ios } == 1 {
            return core::ptr::null_mut();
        }

        // SAFETY: Zeroed C allocation data is valid before fields are written.
        let mut data: AllocData = unsafe { core::mem::zeroed() };
        // SAFETY: The live plug and queue provide batch allocation inputs.
        unsafe {
            data.q = queue;
            data.flags = flags;
            data.shallow_depth = 0;
            data.cmd_flags = opf;
            data.rq_flags = 0;
            data.nr_tags = c_uint::from((*plug).nr_ios);
            data.cached_rqs = cached_list;
            data.ctx = core::ptr::null_mut();
            data.hctx = core::ptr::null_mut();
        }

        let ret = queue_enter(queue, flags);
        if ret != 0 {
            return core::ptr::null_mut();
        }
        // SAFETY: The plug's remaining allocation count is reset on entry.
        unsafe {
            (*plug).nr_ios = 1;
        }
        let request = alloc_internal(&mut data);
        if request.is_null() {
            // SAFETY: The cache fill owns the newly acquired queue reference.
            unsafe { bindings::blk_queue_exit(queue) };
            return core::ptr::null_mut();
        }
        return request;
    }

    let request = list_peek(cached_list);
    if request.is_null() {
        return core::ptr::null_mut();
    }

    // SAFETY: The cached request and selected queue remain live.
    unsafe {
        if (*request).q != queue {
            return core::ptr::null_mut();
        }
        let request_type = c_uint::from((*((*request).mq_hctx)).type_);
        let wanted_type = hctx_type(opf);
        if wanted_type != request_type {
            return core::ptr::null_mut();
        }
    }

    list_pop(cached_list);
    // SAFETY: The popped request is owned exclusively by the current call.
    unsafe {
        (*request).cmd_flags = opf;
    }
    list_init(request);
    rq_late_init(request, time_ns(), false);
    request
}

fn init_allocated_request(request: *mut Request) {
    // SAFETY: Allocation returned an exclusively owned live request.
    unsafe {
        (*request).__data_len = 0;
        (*request).phys_gap_bit = 0;
        (*request).__sector = !0u64 as bindings::sector_t;
        (*request).bio = core::ptr::null_mut();
        (*request).biotail = core::ptr::null_mut();
    }
}

/// Allocates a block-mq request with the supplied operation and flags.
///
/// # Safety
///
/// `queue` must point to a live request queue for the duration of the call.
#[export]
unsafe extern "C" fn blk_mq_alloc_request(
    queue: *mut Queue,
    opf: c_uint,
    flags: c_uint,
) -> *mut Request {
    let request = alloc_cached_request(queue, opf, flags);
    if !request.is_null() {
        init_allocated_request(request);
        return request;
    }

    // SAFETY: Zeroed C allocation data is valid before fields are written.
    let mut data: AllocData = unsafe { core::mem::zeroed() };
    // The local allocation descriptor is populated before publication.
    data.q = queue;
    data.flags = flags;
    data.shallow_depth = 0;
    data.cmd_flags = opf;
    data.rq_flags = 0;
    data.nr_tags = 1;
    data.cached_rqs = core::ptr::null_mut();
    data.ctx = core::ptr::null_mut();
    data.hctx = core::ptr::null_mut();

    let ret = queue_enter(queue, flags);
    if ret != 0 {
        return error_ptr(ret);
    }

    let request = alloc_internal(&mut data);
    if request.is_null() {
        // SAFETY: The entry path owns the queue reference after admission.
        unsafe { bindings::blk_queue_exit(queue) };
        return error_ptr(-(bindings::EWOULDBLOCK as c_int));
    }
    init_allocated_request(request);
    request
}

/// Allocates a reserved request on the selected hardware context.
///
/// # Safety
///
/// `queue` must point to a live request queue for the duration of the call.
#[export]
unsafe extern "C" fn blk_mq_alloc_request_hctx(
    queue: *mut Queue,
    opf: c_uint,
    flags: c_uint,
    hctx_idx: c_uint,
) -> *mut Request {
    let mut alloc_time_ns = 0;
    if queue_alloc_time(queue) {
        alloc_time_ns = time_ns();
    }

    record(Stage::Alloc);
    if stage_failure(Stage::Alloc) {
        return error_ptr(-(bindings::EIO as c_int));
    }

    let invalid_flags = flags & REQUEST_NOWAIT == 0 || flags & REQUEST_RESERVED == 0;
    warn_once(invalid_flags);
    if invalid_flags {
        return error_ptr(-(bindings::EINVAL as c_int));
    }

    // SAFETY: The caller supplies a live queue.
    if hctx_idx >= unsafe { (*queue).nr_hw_queues } {
        return error_ptr(-(bindings::EIO as c_int));
    }

    let ret = queue_enter(queue, flags);
    if ret != 0 {
        return error_ptr(ret);
    }

    // SAFETY: The validated index selects a live hardware queue.
    let hctx = unsafe { *(*queue).queue_hw_ctx.add(hctx_idx as usize) };
    // SAFETY: The selected hardware queue remains live while usage is held.
    if unsafe { (*hctx).nr_ctx == 0 || (*hctx).tags.is_null() } {
        // SAFETY: The entry path owns the queue reference after admission.
        unsafe { bindings::blk_queue_exit(queue) };
        return error_ptr(-(bindings::EXDEV as c_int));
    }

    let cpu = first_online_cpu(hctx);
    if cpu < 0 {
        // SAFETY: The entry path owns the queue reference after admission.
        unsafe { bindings::blk_queue_exit(queue) };
        return error_ptr(-(bindings::EXDEV as c_int));
    }

    // SAFETY: Zeroed C allocation data is valid before fields are written.
    let mut data: AllocData = unsafe { core::mem::zeroed() };
    // The validated hctx and CPU select a live software queue.
    data.q = queue;
    data.flags = flags;
    data.shallow_depth = 0;
    data.cmd_flags = opf;
    data.rq_flags = 0;
    data.nr_tags = 1;
    data.cached_rqs = core::ptr::null_mut();
    data.hctx = hctx;
    data.ctx = get_ctx_cpu(queue, cpu as c_uint);

    // SAFETY: The live queue decides scheduler admission.
    if unsafe { (*queue).elevator.is_null() } {
        tag_busy(hctx);
    } else {
        data.rq_flags |= RQF_SCHED_TAGS;
    }
    if flags & REQUEST_RESERVED != 0 {
        data.rq_flags |= RQF_RESV;
    }

    let tag = get_tag(&mut data);
    if tag == NO_TAG_U32 {
        // SAFETY: The entry path owns the queue reference after admission.
        unsafe { bindings::blk_queue_exit(queue) };
        return error_ptr(-(bindings::EWOULDBLOCK as c_int));
    }
    if data.rq_flags & RQF_SCHED_TAGS == 0 {
        inc_active(hctx);
    }

    let tags = tags_from_data(&mut data);
    let request = rq_ctx_init(&mut data, tags, tag);
    if !rq_late_init(request, alloc_time_ns, true) {
        if data.rq_flags & RQF_SCHED_TAGS == 0 {
            dec_active(hctx);
        }
        // SAFETY: Late-init failure returns the acquired tag before exit.
        unsafe {
            bindings::blk_mq_put_tag(tags, data.ctx, tag);
            bindings::blk_queue_exit(queue);
        }
        return error_ptr(-(bindings::EWOULDBLOCK as c_int));
    }

    init_allocated_request(request);
    request
}

fn finish_request(request: *mut Request) {
    zone_finish(request);
    // SAFETY: The live request records whether scheduler finish is required.
    if unsafe { (*request).rq_flags & RQF_USE_SCHED != 0 } {
        sched_finish(request);
        // SAFETY: The request is exclusively owned by the finish transition.
        unsafe {
            (*request).rq_flags &= !RQF_USE_SCHED;
        }
    }
}

fn free_final(request: *mut Request) {
    // SAFETY: The last request reference transferred release ownership.
    let queue = unsafe { (*request).q };
    // SAFETY: The request still owns live context and hardware queue state.
    let ctx = unsafe { (*request).mq_ctx };
    // SAFETY: The request still owns a live hardware queue before clearing it.
    let hctx = unsafe { (*request).mq_hctx };
    // SAFETY: The driver and scheduler tags remain owned until return.
    let tag = unsafe { (*request).tag };
    // SAFETY: The scheduler tag remains owned until return.
    let internal_tag = unsafe { (*request).internal_tag };

    crypto_free(request);
    pm_mark_last_busy(request);
    // SAFETY: This release removes the hardware mapping before tag return.
    unsafe {
        (*request).mq_hctx = core::ptr::null_mut();
    }

    if tag != NO_TAG_I32 {
        dec_active(hctx);
        // SAFETY: The live hardware tag map and context own this returned tag.
        unsafe {
            bindings::blk_mq_put_tag((*hctx).tags, ctx, tag as c_uint);
        }
    }
    if internal_tag != NO_TAG_I32 {
        // SAFETY: The scheduler tag map owns this returned internal tag.
        unsafe {
            bindings::blk_mq_put_tag((*hctx).sched_tags, ctx, internal_tag as c_uint);
        }
    }
    sched_restart(hctx);
    // SAFETY: The caller owns the final queue reference for this request.
    unsafe { bindings::blk_queue_exit(queue) };
}

/// Releases one reference held by the caller on a live request.
///
/// # Safety
///
/// `request` must be live, and the caller must transfer one request reference.
#[export]
unsafe extern "C" fn blk_mq_free_request(request: *mut Request) {
    record(Stage::Free);
    if stage_failure(Stage::Free) {
        return;
    }

    // SAFETY: The caller transfers one live request reference.
    let queue = unsafe { (*request).q };
    finish_request(request);
    qos_done(queue, request);
    write_state(request, MQ_RQ_IDLE);
    if ref_put_and_test(request) {
        free_final(request);
    }
}

fn end_account(request: *mut Request, now: u64) {
    // SAFETY: Completion owns the live request and its statistic flags.
    if unsafe { (*request).rq_flags & RQF_STATS != 0 } {
        stat_add(request, now);
    }
    sched_completed(request, now);
    account_io_done(request, now);
}

fn end_request_internal(request: *mut Request, error: bindings::blk_status_t) {
    record(Stage::End);
    if stage_failure(Stage::End) {
        return;
    }

    // SAFETY: Completion owns the live request and all retained state.
    let flags = unsafe { (*request).rq_flags };
    if flags & (RQF_IO_STAT | RQF_STATS | RQF_USE_SCHED) != 0 {
        end_account(request, time_ns());
    }
    finish_request(request);

    // SAFETY: The callback field and request remain live during completion.
    if unsafe { (*request).end_io.is_some() } {
        // SAFETY: The request still belongs to its live queue.
        qos_done(unsafe { (*request).q }, request);
        if end_io_call(request, error) == RQ_END_IO_FREE {
            // SAFETY: The callback returned final-free ownership.
            unsafe { blk_mq_free_request(request) };
        }
    } else {
        // SAFETY: The request has no retained end-I/O owner.
        unsafe { blk_mq_free_request(request) };
    }
}

/// Completes a request without advancing its packet chain.
///
/// # Safety
///
/// `request` must be live and owned by the completion caller.
#[export]
unsafe extern "C" fn __blk_mq_end_request(request: *mut Request, error: bindings::blk_status_t) {
    end_request_internal(request, error);
}

/// Advances the packet chain and completes the request.
///
/// # Safety
///
/// `request` must be live and owned by the completion caller.
#[export]
unsafe extern "C" fn blk_mq_end_request(request: *mut Request, error: bindings::blk_status_t) {
    let bytes = rq_bytes(request);
    if update_request(request, error, bytes) {
        warn_bug(true);
        return;
    }
    end_request_internal(request, error);
}

fn completion_need_ipi(request: *mut Request) -> bool {
    #[cfg(not(CONFIG_SMP))]
    {
        let _ = request;
        return false;
    }

    #[cfg(CONFIG_SMP)]
    {
        // SAFETY: The request still owns its live queue and hardware mapping.
        let queue = unsafe { (*request).q };
        if !queue_flag(queue, QUEUE_FLAG_SAME_COMP) {
            return false;
        }
        if force_irqthreads() {
            return false;
        }

        // SAFETY: The request still owns its software queue mapping.
        let target = unsafe { (*(*request).mq_ctx).cpu as c_int };
        let current = raw_cpu();
        if current == target {
            return false;
        }
        if !queue_flag(queue, QUEUE_FLAG_SAME_FORCE)
            && cpus_share_cache(current, target)
            && cpus_equal_capacity(current, target)
        {
            return false;
        }
        cpu_online(target as c_uint)
    }
}

/// Selects remote completion when the retained queue policy requires it.
///
/// # Safety
///
/// `request` must be live, started, and owned by the completion caller.
#[export]
unsafe extern "C" fn blk_mq_complete_request_remote(request: *mut Request) -> bool {
    record(Stage::Remote);
    if stage_failure(Stage::Remote) {
        return false;
    }

    write_state(request, MQ_RQ_COMPLETE);

    // SAFETY: Completion owns the live request mappings and queue state.
    unsafe {
        let hctx = (*request).mq_hctx;
        let ctx = (*request).mq_ctx;
        if ((*hctx).nr_ctx == 1 && (*ctx).cpu as c_int == raw_cpu())
            || (*request).cmd_flags & REQUEST_POLLED != 0
        {
            return false;
        }
    }

    if completion_need_ipi(request) {
        complete_send_ipi(request);
        return true;
    }

    // SAFETY: The queue remains live and its hardware queue count is stable.
    if unsafe { (*(*request).q).nr_hw_queues } == 1 {
        complete_raise_softirq(request);
        return true;
    }
    false
}

/// Dispatches local or remote completion for a started request.
///
/// # Safety
///
/// `request` must be live, started, and owned by the completion caller.
#[export]
unsafe extern "C" fn blk_mq_complete_request(request: *mut Request) {
    // SAFETY: The entry path owns a live request and either schedules or
    // directly dispatches its completion.
    unsafe {
        if !blk_mq_complete_request_remote(request) {
            complete_direct(request);
        }
    }
}

/// Publishes a request into the in-flight state and arms its timer.
///
/// # Safety
///
/// `request` must be a live allocated request owned by the caller.
#[export]
unsafe extern "C" fn blk_mq_start_request(request: *mut Request) {
    record(Stage::Start);
    if stage_failure(Stage::Start) {
        return;
    }

    trace_issue(request);
    // SAFETY: The request still owns its live queue and command flags.
    let queue = unsafe { (*request).q };
    // SAFETY: The live request supplies command and completion flags.
    let cmd_flags = unsafe { (*request).cmd_flags };
    if queue_flag(queue, QUEUE_FLAG_STATS) && !op_is_passthrough(cmd_flags) {
        let now = time_ns();
        // SAFETY: Start owns the idle request and records submission state.
        unsafe {
            (*request).io_start_time_ns = now;
            (*request).stats_sectors = rq_sectors(request) as u16;
            (*request).rq_flags |= RQF_STATS;
        }
        qos_issue(queue, request);
    }

    warn_once(read_state(request) != MQ_RQ_IDLE);
    add_timer(request);
    write_state(request, MQ_RQ_IN_FLIGHT);

    // SAFETY: The in-flight request has a valid driver tag and live tags.
    unsafe {
        let tags = (*(*request).mq_hctx).tags;
        *(*tags).rqs.add((*request).tag as usize) = request;
    }

    if has_integrity(request) && cmd_flags & OP_MASK == OP_WRITE {
        integrity_prepare(request);
    }

    // SAFETY: The request may own a polled packet and hardware queue.
    unsafe {
        if !(*request).bio.is_null() && (*(*request).bio).bi_opf & REQUEST_POLLED != 0 {
            set_poll_cookie(request, (*(*request).mq_hctx).queue_num);
        }
    }
}

#[export]
extern "C" fn rust_blk_mq_request_alloc(data: *mut AllocData) -> *mut Request {
    alloc_internal(data)
}

#[export]
extern "C" fn rust_blk_mq_request_late_init(request: *mut Request, alloc_time_ns: u64) -> bool {
    rq_late_init(request, alloc_time_ns, false)
}

#[export]
extern "C" fn rust_blk_mq_request_finish(request: *mut Request) {
    finish_request(request);
}

#[export]
extern "C" fn rust_blk_mq_request_free_final(request: *mut Request) {
    free_final(request);
}

#[export]
extern "C" fn rust_blk_mq_request_end_acct(request: *mut Request, now: u64) {
    end_account(request, now);
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
/// Resets block-mq request-state observation controls.
#[export]
extern "C" fn rust_blk_mq_request_state_test_reset() {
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

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
/// Enables or disables request-state trace capture.
#[export]
extern "C" fn rust_blk_mq_request_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
/// Returns the observation count for one request-state stage.
#[export]
extern "C" fn rust_blk_mq_request_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
/// Returns the number of consumed request-state failures.
#[export]
extern "C" fn rust_blk_mq_request_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
/// Requests one failure at a request-state stage.
#[export]
extern "C" fn rust_blk_mq_request_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
/// Returns the number of captured trace entries.
#[export]
extern "C" fn rust_blk_mq_request_state_test_trace_count() -> c_uint {
    let count = TRACE_COUNT.load(Ordering::Acquire);
    core::cmp::min(count, TRACE_LIMIT as u32)
}

#[cfg(CONFIG_BLK_MQ_REQUEST_STATE_KUNIT_TEST)]
/// Returns one captured request-state trace entry.
#[export]
extern "C" fn rust_blk_mq_request_state_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
