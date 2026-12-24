// SPDX-License-Identifier: GPL-2.0-only

//! Native block-mq scheduler state.
//!
//! Rust owns scheduler restart publication, dispatch selection, budget and
//! request-list ordering, merge admission, resource allocation, batch
//! rollback, scheduler initialization, teardown, and scheduler debugfs state.
//! C retains shared layouts and narrow list, lock, bit, tag, budget, callback,
//! allocator, XArray, and diagnostic primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr::{addr_of_mut, null_mut};
use macros::export;

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Bio = bindings::bio;
type ChangeCtx = bindings::elv_change_ctx;
type Ctx = bindings::blk_mq_ctx;
type Elevator = bindings::elevator_queue;
type ElevatorTags = bindings::elevator_tags;
type ElevatorType = bindings::elevator_type;
type Hctx = bindings::blk_mq_hw_ctx;
type ListHead = bindings::list_head;
type Queue = bindings::request_queue;
type Request = bindings::request;
type Resources = bindings::elevator_resources;
type Set = bindings::blk_mq_tag_set;
type XArray = bindings::xarray;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);

const HCTX_SCHED_RESTART: c_uint = bindings::BLK_MQ_S_SCHED_RESTART as c_uint;
const ELEVATOR_DYING: c_uint = bindings::ELEVATOR_FLAG_DYING as c_uint;
const NO_HCTX_INDEX: c_uint = bindings::BLK_MQ_NO_HCTX_IDX as c_uint;
const MAX_SCHED_REQUEST: c_uint = bindings::MAX_SCHED_RQ;
const BUDGET_DELAY_MS: c_ulong = 3;
const REQ_OP_MASK: c_uint = (1 << bindings::REQ_OP_BITS) - 1;
const REQ_OP_FLUSH: c_uint = bindings::req_op_REQ_OP_FLUSH as c_uint;
const REQ_OP_WRITE_ZEROES: c_uint = bindings::req_op_REQ_OP_WRITE_ZEROES as c_uint;
const REQ_OP_ZONE_APPEND: c_uint = bindings::req_op_REQ_OP_ZONE_APPEND as c_uint;
const REQ_OP_DRV_IN: c_uint = bindings::req_op_REQ_OP_DRV_IN as c_uint;
const REQ_OP_DRV_OUT: c_uint = bindings::req_op_REQ_OP_DRV_OUT as c_uint;
const REQ_NOMERGE_FLAGS: c_uint = (1 << bindings::req_flag_bits___REQ_NOMERGE)
    | (1 << bindings::req_flag_bits___REQ_PREFLUSH)
    | (1 << bindings::req_flag_bits___REQ_FUA);
const RQF_NOMERGE_FLAGS: c_uint = (1 << bindings::rqf_flags___RQF_STARTED)
    | (1 << bindings::rqf_flags___RQF_FLUSH_SEQ)
    | (1 << bindings::rqf_flags___RQF_SPECIAL_PAYLOAD);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    AllocCtx = 0,
    InsertCtx = 1,
    AllocTags = 2,
    ResData = 3,
    ResBatch = 4,
    InitSched = 5,
    InitHctx = 6,
    Budget = 7,
    Dispatch = 8,
    Merge = 9,
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 64;
#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

fn record(_stage: Stage) {
    #[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    let failed = fail_requested(stage);
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}

#[cfg(not(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST))]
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
fn test_hctx_state(hctx: *mut Hctx, state: c_uint) -> bool {
    // SAFETY: The caller supplies a live hardware queue and state bit.
    unsafe { bindings::rust_helper_blk_mq_scheduler_test_hctx_state(hctx, state) }
}

#[inline]
fn set_hctx_state(hctx: *mut Hctx, state: c_uint) {
    // SAFETY: The caller supplies a live hardware queue and state bit.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_set_hctx_state(hctx, state);
    }
}

#[inline]
fn clear_hctx_state(hctx: *mut Hctx, state: c_uint) {
    // SAFETY: The caller supplies a live hardware queue and state bit.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_clear_hctx_state(hctx, state);
    }
}

#[inline]
fn set_elevator_flag(elevator: *mut Elevator, flag: c_uint) {
    // SAFETY: The caller supplies a live elevator queue and flag.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_set_elevator_flag(elevator, flag);
    }
}

#[inline]
fn memory_barrier() {
    // SAFETY: The helper emits the retained full memory barrier primitive.
    unsafe { bindings::rust_helper_blk_mq_scheduler_memory_barrier() };
}

#[inline]
fn jiffies_now() -> c_ulong {
    // SAFETY: The helper reads the retained jiffies representation.
    unsafe { bindings::rust_helper_blk_mq_scheduler_jiffies_now() }
}

#[inline]
fn time_is_before_jiffies(when: c_ulong) -> bool {
    // SAFETY: The helper performs the retained wraparound comparison.
    unsafe { bindings::rust_helper_blk_mq_scheduler_time_is_before_jiffies(when) }
}

#[inline]
fn need_resched() -> bool {
    // SAFETY: The helper observes the retained reschedule flag.
    unsafe { bindings::rust_helper_blk_mq_scheduler_need_resched() }
}

#[inline]
fn list_init(list: *mut ListHead) {
    // SAFETY: The caller supplies uninitialized storage for a list head.
    unsafe { bindings::rust_helper_blk_mq_scheduler_list_init(list) };
}

#[inline]
fn list_empty(list: *const ListHead) -> bool {
    // SAFETY: The caller supplies a live initialized list head.
    unsafe { bindings::rust_helper_blk_mq_scheduler_list_empty(list) }
}

#[inline]
fn list_empty_careful(list: *const ListHead) -> bool {
    // SAFETY: The caller supplies a live initialized list head.
    unsafe { bindings::rust_helper_blk_mq_scheduler_list_empty_careful(list) }
}

#[inline]
fn list_first_request(list: *const ListHead) -> *mut Request {
    // SAFETY: The caller supplies a nonempty request list.
    unsafe { bindings::rust_helper_blk_mq_scheduler_list_first_request(list) }
}

#[inline]
/// Returns the request that owns a request-list node.
///
/// # Safety
///
/// `node` must point to the `queuelist` field of a live request.
unsafe fn request_from_queuelist(node: *const ListHead) -> *mut Request {
    // SAFETY: The list node belongs to a live request queue link.
    unsafe { bindings::rust_helper_blk_mq_scheduler_request_from_queuelist(node) }
}

#[inline]
fn queue_from_tag_list(node: *const ListHead) -> *mut Queue {
    // SAFETY: The list node belongs to a live queue's tag-set link.
    unsafe { bindings::rust_helper_blk_mq_scheduler_queue_from_tag_list(node) }
}

#[inline]
fn list_add_tail_request(list: *mut ListHead, request: *mut Request) {
    // SAFETY: The list is live and the request is not linked elsewhere.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_list_add_tail_request(list, request);
    }
}

#[inline]
fn list_add_head_request(list: *mut ListHead, request: *mut Request) {
    // SAFETY: The list is live and the request is not linked elsewhere.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_list_add_head_request(list, request);
    }
}

#[inline]
fn list_cut_before(list: *mut ListHead, head: *mut ListHead, cut: *mut ListHead) {
    // SAFETY: All list links belong to live request-list heads.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_list_cut_before(list, head, cut);
    }
}

#[inline]
fn list_splice_tail_init(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: Both arguments are live request-list heads.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_list_splice_tail_init(list, head);
    }
}

#[inline]
fn list_splice_init(list: *mut ListHead, head: *mut ListHead) {
    // SAFETY: Both arguments are live request-list heads.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_list_splice_init(list, head);
    }
}

#[inline]
fn get_ctx(queue: *mut Queue) -> *mut Ctx {
    // SAFETY: The caller supplies a live queue with per-CPU context storage.
    unsafe { bindings::rust_helper_blk_mq_scheduler_get_ctx(queue) }
}

#[inline]
fn map_queue(opf: c_uint, ctx: *mut Ctx) -> *mut Hctx {
    // SAFETY: The caller supplies live command flags and a software queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_map_queue(opf, ctx) }
}

#[inline]
fn lock_ctx(ctx: *mut Ctx) {
    // SAFETY: The caller supplies a live software queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_lock_ctx(ctx) };
}

#[inline]
fn unlock_ctx(ctx: *mut Ctx) {
    // SAFETY: The caller holds the lock for the live software queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_unlock_ctx(ctx) };
}

#[inline]
fn lock_hctx(hctx: *mut Hctx) {
    // SAFETY: The caller supplies a live hardware queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_lock_hctx(hctx) };
}

#[inline]
fn unlock_hctx(hctx: *mut Hctx) {
    // SAFETY: The caller holds the lock for the live hardware queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_unlock_hctx(hctx) };
}

#[inline]
fn read_dispatch_from(hctx: *mut Hctx) -> *mut Ctx {
    // SAFETY: The caller supplies a live hardware queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_read_dispatch_from(hctx) }
}

#[inline]
fn write_dispatch_from(hctx: *mut Hctx, ctx: *mut Ctx) {
    // SAFETY: The caller owns the hardware queue's dispatch context update.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_write_dispatch_from(hctx, ctx);
    }
}

#[inline]
fn get_dispatch_budget(queue: *mut Queue) -> c_int {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_get_dispatch_budget(queue) }
}

#[inline]
fn put_dispatch_budget(queue: *mut Queue, token: c_int) {
    // SAFETY: The caller returns the budget acquired from this queue.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_put_dispatch_budget(queue, token);
    }
}

#[inline]
fn set_budget_token(request: *mut Request, token: c_int) {
    // SAFETY: The request owns the budget returned for this dispatch.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_set_rq_budget_token(request, token);
    }
}

#[inline]
fn get_driver_tag(request: *mut Request) -> bool {
    // SAFETY: The caller supplies a live scheduler-owned request.
    unsafe { bindings::rust_helper_blk_mq_scheduler_get_driver_tag(request) }
}

#[inline]
fn hctx_stopped(hctx: *mut Hctx) -> bool {
    // SAFETY: The caller supplies a live hardware queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_hctx_stopped(hctx) }
}

#[inline]
fn queue_quiesced(queue: *mut Queue) -> bool {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_queue_quiesced(queue) }
}

#[inline]
fn shared_tags(flags: c_uint) -> bool {
    // SAFETY: The helper evaluates the retained tag-set flag.
    unsafe { bindings::rust_helper_blk_mq_scheduler_shared_tags(flags) }
}

#[inline]
fn default_nr_requests(set: *mut Set) -> c_uint {
    // SAFETY: The caller supplies a live tag set.
    unsafe { bindings::rust_helper_blk_mq_scheduler_default_nr_requests(set) }
}

#[inline]
fn alloc_elevator_tags(nr_tags: c_uint) -> *mut ElevatorTags {
    // SAFETY: The helper performs the retained flexible allocation.
    unsafe { bindings::rust_helper_blk_mq_scheduler_alloc_elevator_tags(nr_tags) }
}

#[inline]
fn alloc_change_context() -> *mut ChangeCtx {
    // SAFETY: The helper performs the retained zeroed kernel allocation.
    unsafe { bindings::rust_helper_blk_mq_scheduler_alloc_elv_change_ctx() }
}

#[inline]
fn xarray_insert(xarray: *mut XArray, index: c_ulong, entry: *mut ChangeCtx) -> c_int {
    // SAFETY: The helper inserts the live context into the retained XArray.
    unsafe { bindings::rust_helper_blk_mq_scheduler_xa_insert(xarray, index, entry.cast()) }
}

#[inline]
fn xarray_find_present(xarray: *mut XArray, index: *mut c_ulong) -> *mut c_void {
    // SAFETY: The helper performs the retained XArray lookup.
    unsafe { bindings::rust_helper_blk_mq_scheduler_xa_find_present(xarray, index) }
}

#[inline]
fn assert_update_nr_hwq_lock(set: *mut Set) {
    // SAFETY: The helper performs the retained lockdep assertion.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_assert_update_nr_hwq_lock(set);
    }
}

#[inline]
fn warn_once(condition: bool) {
    // SAFETY: The helper emits the retained one-time diagnostic.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_warn_once(condition);
    }
}

#[inline]
/// Tests whether a live request accepts merge admission.
///
/// # Safety
///
/// `request` must point to a live request with valid operation and request
/// flags.
unsafe fn rq_mergeable(request: *const Request) -> bool {
    // SAFETY: The caller supplies a live request with valid command flags.
    let cmd_flags = unsafe { (*request).cmd_flags } as c_uint;
    // SAFETY: The caller supplies a live request with valid request flags.
    let request_flags = unsafe { (*request).rq_flags } as c_uint;
    let op = cmd_flags & REQ_OP_MASK;

    if op == REQ_OP_DRV_IN || op == REQ_OP_DRV_OUT {
        return false;
    }
    if op == REQ_OP_FLUSH || op == REQ_OP_WRITE_ZEROES || op == REQ_OP_ZONE_APPEND {
        return false;
    }
    if cmd_flags & REQ_NOMERGE_FLAGS != 0 {
        return false;
    }
    request_flags & RQF_NOMERGE_FLAGS == 0
}

#[inline]
fn debugfs_lock(queue: *mut Queue) -> c_uint {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_blk_mq_scheduler_debugfs_lock(queue) }
}

#[inline]
fn debugfs_unlock(queue: *mut Queue, memflags: c_uint) {
    // SAFETY: The caller supplies the lock class captured on entry.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_debugfs_unlock(queue, memflags);
    }
}

#[inline]
fn debugfs_lock_nomemsave(queue: *mut Queue) {
    // SAFETY: The caller supplies a live request queue.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_debugfs_lock_nomemsave(queue);
    }
}

#[inline]
fn debugfs_unlock_nomemrestore(queue: *mut Queue) {
    // SAFETY: The caller holds the retained debugfs lock.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_debugfs_unlock_nomemrestore(queue);
    }
}

#[inline]
fn debugfs_register_sched(queue: *mut Queue) {
    // SAFETY: The helper enters the retained scheduler debugfs registration.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_debugfs_register_sched(queue);
    }
}

#[inline]
fn debugfs_register_sched_hctx(queue: *mut Queue, hctx: *mut Hctx) {
    // SAFETY: The helper enters the retained per-hctx registration.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_debugfs_register_sched_hctx(queue, hctx);
    }
}

#[inline]
fn debugfs_unregister_sched(queue: *mut Queue) {
    // SAFETY: The helper enters the retained scheduler unregister path.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_debugfs_unregister_sched(queue);
    }
}

#[inline]
fn debugfs_unregister_sched_hctx(hctx: *mut Hctx) {
    // SAFETY: The helper enters the retained per-hctx unregister path.
    unsafe {
        bindings::rust_helper_blk_mq_scheduler_debugfs_unregister_sched_hctx(hctx);
    }
}

#[inline]
/// Returns the dispatch-list head owned by a hardware queue.
///
/// # Safety
///
/// `hctx` must point to a live hardware queue with its dispatch union
/// initialized.
unsafe fn hctx_dispatch_list(hctx: *mut Hctx) -> *mut ListHead {
    // SAFETY: The caller supplies a live hardware queue.
    unsafe { addr_of_mut!((*hctx).__bindgen_anon_1.dispatch) }
}

#[inline]
/// Returns the tag-list head owned by a request queue.
///
/// # Safety
///
/// `queue` must point to a live request queue with its tag-set list link
/// initialized.
unsafe fn queue_tag_list(queue: *mut Queue) -> *mut ListHead {
    // SAFETY: The caller supplies a live request queue.
    unsafe { addr_of_mut!((*queue).tag_set_list) }
}

fn mark_restart_impl(hctx: *mut Hctx) {
    if test_hctx_state(hctx, HCTX_SCHED_RESTART) {
        return;
    }
    set_hctx_state(hctx, HCTX_SCHED_RESTART);
}

/// Marks a hardware queue as needing a scheduler restart.
///
/// # Safety
///
/// `hctx` must point to a live hardware queue.
#[export]
unsafe extern "C" fn blk_mq_sched_mark_restart_hctx(hctx: *mut Hctx) {
    mark_restart_impl(hctx);
}

fn restart_impl(hctx: *mut Hctx) {
    clear_hctx_state(hctx, HCTX_SCHED_RESTART);
    memory_barrier();
    // SAFETY: The live hardware queue remains owned by its caller.
    unsafe { bindings::blk_mq_run_hw_queue(hctx, true) };
}

/// Clears restart state and runs a live hardware queue.
///
/// # Safety
///
/// `hctx` must point to a live hardware queue.
#[export]
unsafe extern "C" fn __blk_mq_sched_restart(hctx: *mut Hctx) {
    restart_impl(hctx);
}

/// Orders requests by their hardware-context mapping.
///
/// # Safety
///
/// `a` and `b` must point to live request-list nodes whose requests have live
/// hardware-context mappings.
unsafe extern "C" fn request_order_cmp(
    _priv: *mut c_void,
    a: *const ListHead,
    b: *const ListHead,
) -> c_int {
    // SAFETY: The comparator receives live request list links.
    let first = unsafe { request_from_queuelist(a) };
    // SAFETY: The comparator receives live request list links.
    let second = unsafe { request_from_queuelist(b) };
    // SAFETY: Both requests carry live hardware-context mappings.
    let first_hctx = unsafe { (*first).mq_hctx };
    // SAFETY: Both requests carry live hardware-context mappings.
    let second_hctx = unsafe { (*second).mq_hctx };

    c_int::from((first_hctx as usize) > (second_hctx as usize))
}

/// Dispatches the leading homogeneous hardware-context batch.
///
/// # Safety
///
/// `rq_list` must point to a live nonempty list of live request-list nodes.
unsafe fn dispatch_hctx_list(rq_list: *mut ListHead) -> bool {
    let first = list_first_request(rq_list);
    // SAFETY: The first request carries a live hardware-context mapping.
    let hctx = unsafe { (*first).mq_hctx };
    let mut hctx_list = MaybeUninit::<ListHead>::uninit();
    list_init(hctx_list.as_mut_ptr());

    // SAFETY: The caller supplies a live list head.
    let mut node = unsafe { (*rq_list).next };
    let mut cut = false;
    while node != rq_list {
        // SAFETY: Each node is an embedded request queue link.
        let request = unsafe { request_from_queuelist(node) };
        // SAFETY: The request carries a live hardware-context mapping.
        if unsafe { (*request).mq_hctx } != hctx {
            list_cut_before(hctx_list.as_mut_ptr(), rq_list, node);
            cut = true;
            break;
        }
        // SAFETY: The list node remains live while traversing the head.
        node = unsafe { (*node).next };
    }
    if !cut {
        list_splice_tail_init(rq_list, hctx_list.as_mut_ptr());
    }
    // SAFETY: All requests in the local list belong to the selected hctx.
    unsafe { bindings::blk_mq_dispatch_rq_list(hctx, hctx_list.as_mut_ptr(), false) }
}

fn dispatch_sched_once(hctx: *mut Hctx) -> c_int {
    // SAFETY: The caller supplies a live hardware queue.
    let queue = unsafe { (*hctx).queue };
    // SAFETY: The queue supplies the live scheduler that entered this path.
    let elevator = unsafe { (*queue).elevator };
    // SAFETY: The live hardware queue owns its dispatch-busy counter.
    let dispatch_busy = unsafe { (*hctx).dispatch_busy };
    let max_dispatch = if dispatch_busy != 0 {
        1
    } else {
        // SAFETY: The queue is live and owns its request limit.
        unsafe { (*queue).nr_requests }
    };
    // SAFETY: The caller supplies a live hardware queue.
    let dispatch_head = unsafe { hctx_dispatch_list(hctx) };
    // SAFETY: The live scheduler queue supplies its retained type.
    let elevator_type = unsafe { (*elevator).type_ };
    let mut requests = MaybeUninit::<ListHead>::uninit();
    list_init(requests.as_mut_ptr());
    let mut multi_hctxs = false;
    let mut run_queue = false;
    let mut dispatched = false;
    let mut busy = false;
    let mut count: c_uint = 0;

    loop {
        // SAFETY: The scheduler type belongs to the live elevator queue.
        let has_work = unsafe { (*elevator_type).ops.has_work };
        if let Some(has_work) = has_work {
            // SAFETY: The callback observes the live hardware queue.
            if !unsafe { has_work(hctx) } {
                break;
            }
        }

        if !list_empty_careful(dispatch_head) {
            busy = true;
            break;
        }

        let token = get_dispatch_budget(queue);
        if token < 0 {
            break;
        }
        if check_stage(Stage::Budget) {
            put_dispatch_budget(queue, token);
            break;
        }
        if check_stage(Stage::Dispatch) {
            put_dispatch_budget(queue, token);
            run_queue = true;
            break;
        }

        // SAFETY: The live scheduler type supplies its dispatch callback.
        let dispatch = unsafe { (*elevator_type).ops.dispatch_request };
        let request = match dispatch {
            // SAFETY: The callback returns a live scheduler-owned request.
            Some(dispatch) => unsafe { dispatch(hctx) },
            None => null_mut(),
        };
        if request.is_null() {
            put_dispatch_budget(queue, token);
            run_queue = true;
            break;
        }

        set_budget_token(request, token);
        list_add_tail_request(requests.as_mut_ptr(), request);
        count += 1;
        // SAFETY: The dequeued request carries a live hardware mapping.
        if unsafe { (*request).mq_hctx } != hctx {
            multi_hctxs = true;
        }
        if !get_driver_tag(request) {
            break;
        }
        if count >= max_dispatch {
            break;
        }
    }

    if count == 0 {
        if run_queue {
            // SAFETY: The live queue schedules its own delayed run.
            unsafe {
                bindings::blk_mq_delay_run_hw_queues(queue, BUDGET_DELAY_MS);
            }
        }
    } else if multi_hctxs {
        // SAFETY: The request comparator and list are both valid for C sort.
        unsafe {
            bindings::list_sort(
                core::ptr::null_mut(),
                requests.as_mut_ptr(),
                Some(request_order_cmp),
            );
        }
        loop {
            // SAFETY: The local list remains live across dispatch.
            dispatched |= unsafe { dispatch_hctx_list(requests.as_mut_ptr()) };
            if list_empty(requests.as_ptr()) {
                break;
            }
        }
    } else {
        // SAFETY: The selected hctx owns all requests in the local list.
        dispatched =
            unsafe { bindings::blk_mq_dispatch_rq_list(hctx, requests.as_mut_ptr(), false) };
    }

    if busy {
        return EAGAIN;
    }
    c_int::from(dispatched)
}

fn dispatch_sched(hctx: *mut Hctx) -> c_int {
    let end = jiffies_now().wrapping_add(bindings::HZ as c_ulong);
    loop {
        let result = dispatch_sched_once(hctx);
        if result != 1 {
            return result;
        }
        if need_resched() || time_is_before_jiffies(end) {
            // SAFETY: The live hardware queue requests its retained restart.
            unsafe { bindings::blk_mq_delay_run_hw_queue(hctx, 0) };
            return result;
        }
    }
}

fn next_ctx(hctx: *mut Hctx, ctx: *mut Ctx) -> *mut Ctx {
    // SAFETY: The caller supplies live hardware and software queues.
    let hctx_type = unsafe { (*hctx).type_ } as usize;
    // SAFETY: The live context owns the selected hardware index.
    let mut index = unsafe { (*ctx).index_hw[hctx_type] }.wrapping_add(1);
    // SAFETY: The hardware queue owns its context count.
    let nr_ctx = unsafe { (*hctx).nr_ctx };
    if index == nr_ctx {
        index = 0;
    }
    // SAFETY: The selected index belongs to the live context array.
    unsafe { *(*hctx).ctxs.add(index as usize) }
}

fn dispatch_ctx(hctx: *mut Hctx) -> c_int {
    // SAFETY: The caller supplies a live hardware queue.
    let queue = unsafe { (*hctx).queue };
    let mut requests = MaybeUninit::<ListHead>::uninit();
    list_init(requests.as_mut_ptr());
    let mut ctx = read_dispatch_from(hctx);
    let mut result: c_int = 0;

    loop {
        // SAFETY: The caller supplies a live hardware queue.
        let dispatch_head = unsafe { hctx_dispatch_list(hctx) };
        if !list_empty_careful(dispatch_head) {
            result = -EAGAIN;
            break;
        }
        // SAFETY: The live hardware queue owns its context activity map.
        if !unsafe { bindings::sbitmap_any_bit_set(addr_of_mut!((*hctx).ctx_map)) } {
            break;
        }

        let token = get_dispatch_budget(queue);
        if token < 0 {
            break;
        }
        if check_stage(Stage::Budget) {
            put_dispatch_budget(queue, token);
            break;
        }
        if check_stage(Stage::Dispatch) {
            put_dispatch_budget(queue, token);
            // SAFETY: The queue schedules its retained retry path.
            unsafe {
                bindings::blk_mq_delay_run_hw_queues(queue, BUDGET_DELAY_MS);
            }
            break;
        }

        // SAFETY: The live hctx and starting context own software queues.
        let request = unsafe { bindings::blk_mq_dequeue_from_ctx(hctx, ctx) };
        if request.is_null() {
            put_dispatch_budget(queue, token);
            // SAFETY: The queue schedules its retained retry path.
            unsafe {
                bindings::blk_mq_delay_run_hw_queues(queue, BUDGET_DELAY_MS);
            }
            break;
        }

        set_budget_token(request, token);
        list_add_head_request(requests.as_mut_ptr(), request);
        // SAFETY: The dequeued request carries a live software queue.
        ctx = next_ctx(hctx, unsafe { (*request).mq_ctx });

        // SAFETY: The selected request hardware queue owns the local list.
        let dispatched = unsafe {
            bindings::blk_mq_dispatch_rq_list((*request).mq_hctx, requests.as_mut_ptr(), false)
        };
        if !dispatched {
            break;
        }
    }

    write_dispatch_from(hctx, ctx);
    result
}

fn dispatch_internal(hctx: *mut Hctx) -> c_int {
    let mut requests = MaybeUninit::<ListHead>::uninit();
    list_init(requests.as_mut_ptr());
    // SAFETY: The caller supplies a live hardware queue.
    let dispatch_head = unsafe { hctx_dispatch_list(hctx) };

    if !list_empty_careful(dispatch_head) {
        lock_hctx(hctx);
        if !list_empty(dispatch_head) {
            list_splice_init(dispatch_head, requests.as_mut_ptr());
        }
        unlock_hctx(hctx);
    }

    let need_dispatch = if !list_empty(requests.as_ptr()) {
        mark_restart_impl(hctx);
        // SAFETY: The residual requests belong to this live hardware queue.
        if !unsafe { bindings::blk_mq_dispatch_rq_list(hctx, requests.as_mut_ptr(), true) } {
            return 0;
        }
        true
    } else {
        // SAFETY: The live hardware queue owns its dispatch-busy indicator.
        unsafe { (*hctx).dispatch_busy != 0 }
    };

    // SAFETY: The hardware queue carries a live request queue.
    let queue = unsafe { (*hctx).queue };
    // SAFETY: The live request queue owns its selected scheduler.
    if unsafe { !(*queue).elevator.is_null() } {
        return dispatch_sched(hctx);
    }

    if need_dispatch {
        return dispatch_ctx(hctx);
    }

    // SAFETY: The live hctx owns its software-queue bitmap and dispatch list.
    unsafe {
        bindings::blk_mq_flush_busy_ctxs(hctx, requests.as_mut_ptr());
        bindings::blk_mq_dispatch_rq_list(hctx, requests.as_mut_ptr(), true);
    }
    0
}

/// Dispatches requests from the selected scheduler or software queues.
///
/// # Safety
///
/// `hctx` must point to a live hardware queue with its retained dispatch
/// state initialized.
#[export]
unsafe extern "C" fn blk_mq_sched_dispatch_requests(hctx: *mut Hctx) {
    // SAFETY: The caller supplies a live hardware queue.
    let queue = unsafe { (*hctx).queue };

    if hctx_stopped(hctx) || queue_quiesced(queue) {
        return;
    }

    if dispatch_internal(hctx) == EAGAIN && dispatch_internal(hctx) == EAGAIN {
        // SAFETY: The live hardware queue requests its retained rerun.
        unsafe { bindings::blk_mq_run_hw_queue(hctx, true) };
    }
}

fn bio_merge_impl(queue: *mut Queue, bio: *mut Bio, nr_segs: c_uint) -> bool {
    // SAFETY: The caller supplies a live request queue.
    let elevator = unsafe { (*queue).elevator };
    if !elevator.is_null() {
        // SAFETY: The scheduler belongs to the live request queue.
        let elevator_type = unsafe { (*elevator).type_ };
        // SAFETY: The scheduler type owns its merge callback.
        if let Some(merge) = unsafe { (*elevator_type).ops.bio_merge } {
            // SAFETY: The callback receives the live queue and bio.
            return unsafe { merge(queue, bio, nr_segs) };
        }
    }

    let ctx = get_ctx(queue);
    // SAFETY: The bio carries live command flags.
    let hctx = map_queue(unsafe { (*bio).bi_opf }, ctx);
    // SAFETY: The selected hardware queue supplies its live type.
    let hctx_type = unsafe { (*hctx).type_ } as usize;
    // SAFETY: The live software queue owns all per-type request lists.
    let list = unsafe { addr_of_mut!((*ctx).__bindgen_anon_1.rq_lists[hctx_type]) };
    if list_empty_careful(list) {
        return false;
    }

    lock_ctx(ctx);
    // SAFETY: The locked software queue and bio are live.
    let merged = unsafe { bindings::blk_bio_list_merge(queue, list, bio, nr_segs) };
    unlock_ctx(ctx);
    merged
}

/// Tries an elevator callback or software-queue bio merge as selected by
/// retained request state.
///
/// # Safety
///
/// `queue` and `bio` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn blk_mq_sched_bio_merge(
    queue: *mut Queue,
    bio: *mut Bio,
    nr_segs: c_uint,
) -> bool {
    bio_merge_impl(queue, bio, nr_segs)
}

/// Tries to merge a live request before it enters the scheduler.
///
/// # Safety
///
/// `queue`, `request`, and `free` must point to live scheduler objects.
#[export]
unsafe extern "C" fn blk_mq_sched_try_insert_merge(
    queue: *mut Queue,
    request: *mut Request,
    free: *mut ListHead,
) -> bool {
    record(Stage::Merge);
    if stage_failure(Stage::Merge) {
        return false;
    }
    // SAFETY: The caller supplies a live request.
    let mergeable = unsafe { rq_mergeable(request) };
    if !mergeable {
        return false;
    }
    // SAFETY: The request and free-list are live scheduler objects.
    unsafe { bindings::elv_attempt_insert_merge(queue, request, free) }
}

fn tags_teardown_impl(queue: *mut Queue, flags: c_uint) {
    // SAFETY: The caller supplies a live request queue.
    let nr_hw_queues = unsafe { (*queue).nr_hw_queues };
    // SAFETY: The live queue owns its hardware-context pointer array.
    let hctxs = unsafe { (*queue).queue_hw_ctx };
    for index in 0..nr_hw_queues as usize {
        // SAFETY: The loop index belongs to the live hardware-context array.
        let hctx = unsafe { *hctxs.add(index) };
        // SAFETY: The live hardware queue owns its scheduler tag pointer.
        unsafe {
            (*hctx).sched_tags = null_mut();
        }
    }
    if shared_tags(flags) {
        // SAFETY: The live queue owns its shared scheduler tag pointer.
        unsafe {
            (*queue).sched_shared_tags = null_mut();
        }
    }
}

/// Registers scheduler debugfs state while holding the retained debugfs lock.
///
/// # Safety
///
/// `queue` must point to a live request queue.
#[export]
unsafe extern "C" fn blk_mq_sched_reg_debugfs(queue: *mut Queue) {
    let memflags = debugfs_lock(queue);
    debugfs_register_sched(queue);
    // SAFETY: The queue owns its hardware-context pointer array.
    let nr_hw_queues = unsafe { (*queue).nr_hw_queues };
    // SAFETY: The live queue locates its hardware contexts.
    let hctxs = unsafe { (*queue).queue_hw_ctx };
    for index in 0..nr_hw_queues as usize {
        // SAFETY: The loop index belongs to the live hardware-context array.
        let hctx = unsafe { *hctxs.add(index) };
        debugfs_register_sched_hctx(queue, hctx);
    }
    debugfs_unlock(queue, memflags);
}

/// Unregisters scheduler debugfs state under its retained lock protocol.
///
/// # Safety
///
/// `queue` must point to a live request queue.
#[export]
unsafe extern "C" fn blk_mq_sched_unreg_debugfs(queue: *mut Queue) {
    debugfs_lock_nomemsave(queue);
    // SAFETY: The queue owns its hardware-context pointer array.
    let nr_hw_queues = unsafe { (*queue).nr_hw_queues };
    // SAFETY: The live queue locates its hardware contexts.
    let hctxs = unsafe { (*queue).queue_hw_ctx };
    for index in 0..nr_hw_queues as usize {
        // SAFETY: The loop index belongs to the live hardware-context array.
        let hctx = unsafe { *hctxs.add(index) };
        debugfs_unregister_sched_hctx(hctx);
    }
    debugfs_unregister_sched(queue);
    debugfs_unlock_nomemrestore(queue);
}

fn free_sched_tags_impl(tags: *mut ElevatorTags, set: *mut Set) {
    // SAFETY: The caller supplies live scheduler tags and their tag set.
    let shared = shared_tags(unsafe { (*set).flags });
    if shared {
        // SAFETY: The shared tag set stores its single map at index zero.
        let map = unsafe { *(*tags).tags.as_ptr() };
        // SAFETY: The retained tag-set owner releases the tag map and requests.
        unsafe {
            bindings::blk_mq_free_map_and_rqs(set, map, NO_HCTX_INDEX);
        }
    } else {
        // SAFETY: The scheduler tags record their allocated hardware count.
        let nr_hw_queues = unsafe { (*tags).nr_hw_queues };
        for index in 0..nr_hw_queues {
            // SAFETY: The flexible array owns one entry per hardware queue.
            let map = unsafe { *(*tags).tags.as_ptr().add(index as usize) };
            // SAFETY: The retained tag-set owner releases this tag map.
            unsafe {
                bindings::blk_mq_free_map_and_rqs(set, map, index);
            }
        }
    }
    // SAFETY: The flexible scheduler-tag allocation is no longer referenced.
    unsafe { bindings::kfree(tags.cast()) };
}

/// Frees scheduler tag maps and their flexible owner.
///
/// # Safety
///
/// `tags` must be a live scheduler-tag allocation owned by `set`.
#[export]
unsafe extern "C" fn blk_mq_free_sched_tags(tags: *mut ElevatorTags, set: *mut Set) {
    free_sched_tags_impl(tags, set);
}

fn free_sched_resources_impl(
    resources: *mut Resources,
    elevator_type: *mut ElevatorType,
    set: *mut Set,
) {
    // SAFETY: The caller supplies live scheduler resources.
    let tags = unsafe { (*resources).et };
    if !tags.is_null() {
        free_sched_tags_impl(tags, set);
        // SAFETY: The resource owner clears its released scheduler tags.
        unsafe {
            (*resources).et = null_mut();
        }
    }
    // SAFETY: The caller supplies live scheduler resources.
    let data = unsafe { (*resources).data };
    if !data.is_null() {
        if !elevator_type.is_null() {
            // SAFETY: The live scheduler type owns its release callback.
            if let Some(free) = unsafe { (*elevator_type).ops.free_sched_data } {
                // SAFETY: The callback receives the live scheduler data.
                unsafe { free(data) };
            }
        }
        // SAFETY: The resource owner clears its released scheduler data.
        unsafe {
            (*resources).data = null_mut();
        }
    }
}

/// Frees scheduler data and tag resources for one queue.
///
/// # Safety
///
/// `resources` must point to a live scheduler resource record.
#[export]
unsafe extern "C" fn blk_mq_free_sched_res(
    resources: *mut Resources,
    elevator_type: *mut ElevatorType,
    set: *mut Set,
) {
    free_sched_resources_impl(resources, elevator_type, set);
}

/// Frees scheduler resources for every scheduler-enabled queue in a tag set.
///
/// # Safety
///
/// The caller must hold `set->update_nr_hwq_lock` for write and pass a live
/// XArray with one live context entry for each scheduler-enabled queue.
#[export]
unsafe extern "C" fn blk_mq_free_sched_res_batch(xarray: *mut XArray, set: *mut Set) {
    assert_update_nr_hwq_lock(set);
    // SAFETY: The live tag set owns its queue list head.
    let head = unsafe { addr_of_mut!((*set).tag_list) };
    // SAFETY: The tag-set list head is initialized and live.
    let mut node = unsafe { (*head).next };
    while node != head {
        let queue = queue_from_tag_list(node);
        // SAFETY: The live queue owns its selected scheduler.
        if unsafe { !(*queue).elevator.is_null() } {
            // SAFETY: The queue identifier selects a live batch context.
            let index = unsafe { (*queue).id } as c_ulong;
            // SAFETY: The retained XArray lookup returns a nullable context.
            let context = unsafe { bindings::xa_load(xarray, index).cast::<ChangeCtx>() };
            if context.is_null() {
                warn_once(true);
            } else {
                // SAFETY: The batch context owns scheduler resources.
                unsafe {
                    free_sched_resources_impl(addr_of_mut!((*context).res), (*context).type_, set);
                }
            }
        }
        // SAFETY: The tag-set list remains live during the scan.
        node = unsafe { (*node).next };
    }
}

/// Removes and releases every scheduler batch context from an XArray.
///
/// # Safety
///
/// `xarray` must be a live XArray containing batch context allocations.
#[export]
unsafe extern "C" fn blk_mq_free_sched_ctx_batch(xarray: *mut XArray) {
    let mut index: c_ulong = 0;
    loop {
        let context = xarray_find_present(xarray, &mut index);
        if context.is_null() {
            break;
        }
        // SAFETY: The found entry owns one live batch context.
        let erased = unsafe { bindings::xa_erase(xarray, index) };
        // SAFETY: The XArray no longer references the context allocation.
        unsafe { bindings::kfree(erased) };
        index = index.wrapping_add(1);
    }
}

/// Allocates one batch context for every queue in a tag set.
///
/// # Safety
///
/// The caller must hold `set->update_nr_hwq_lock` for write and pass a live
/// empty XArray for the new batch contexts.
#[export]
unsafe extern "C" fn blk_mq_alloc_sched_ctx_batch(xarray: *mut XArray, set: *mut Set) -> c_int {
    assert_update_nr_hwq_lock(set);
    // SAFETY: The live tag set owns its queue list head.
    let head = unsafe { addr_of_mut!((*set).tag_list) };
    // SAFETY: The tag-set list head is initialized and live.
    let mut node = unsafe { (*head).next };
    while node != head {
        let queue = queue_from_tag_list(node);
        if check_stage(Stage::AllocCtx) {
            return ENOMEM;
        }
        let context = alloc_change_context();
        if context.is_null() {
            return ENOMEM;
        }
        if check_stage(Stage::InsertCtx) {
            // SAFETY: The new context has not been published.
            unsafe { bindings::kfree(context.cast()) };
            return ENOMEM;
        }
        // SAFETY: The queue identifier and context are live batch state.
        let index = unsafe { (*queue).id } as c_ulong;
        if xarray_insert(xarray, index, context) != 0 {
            // SAFETY: The failed insertion did not publish the context.
            unsafe { bindings::kfree(context.cast()) };
            return ENOMEM;
        }
        // SAFETY: The tag-set list remains live during the scan.
        node = unsafe { (*node).next };
    }
    0
}

/// Allocates scheduler tags and one tag map per queue or shared map.
///
/// # Safety
///
/// `set` must point to a live tag set with valid allocation limits.
#[export]
unsafe extern "C" fn blk_mq_alloc_sched_tags(
    set: *mut Set,
    nr_hw_queues: c_uint,
    nr_requests: c_uint,
) -> *mut ElevatorTags {
    if check_stage(Stage::AllocTags) {
        return null_mut();
    }
    // SAFETY: The caller supplies a live tag set.
    let shared = shared_tags(unsafe { (*set).flags });
    let nr_tags = if shared { 1 } else { nr_hw_queues };
    let tags = alloc_elevator_tags(nr_tags);
    if tags.is_null() {
        return null_mut();
    }
    // SAFETY: The new flexible allocation owns both header fields.
    unsafe {
        (*tags).nr_requests = nr_requests;
        (*tags).nr_hw_queues = nr_hw_queues;
    }

    if shared {
        // SAFETY: The live tag set owns the shared request map allocation.
        let map =
            unsafe { bindings::blk_mq_alloc_map_and_rqs(set, NO_HCTX_INDEX, MAX_SCHED_REQUEST) };
        if map.is_null() {
            // SAFETY: The unpublished flexible allocation is releasable.
            unsafe { bindings::kfree(tags.cast()) };
            return null_mut();
        }
        // SAFETY: Shared tags occupy index zero in the flexible array.
        unsafe {
            *(*tags).tags.as_mut_ptr() = map;
        }
        return tags;
    }

    for index in 0..nr_hw_queues {
        // SAFETY: The live tag set owns one request map for this index.
        let map = unsafe { bindings::blk_mq_alloc_map_and_rqs(set, index, nr_requests) };
        if map.is_null() {
            for unwind in (0..index).rev() {
                // SAFETY: This earlier map was allocated and owned here.
                let old = unsafe { *(*tags).tags.as_ptr().add(unwind as usize) };
                // SAFETY: The retained tag-set owner releases the old map.
                unsafe {
                    bindings::blk_mq_free_map_and_rqs(set, old, unwind);
                }
            }
            // SAFETY: The unpublished flexible allocation is releasable.
            unsafe { bindings::kfree(tags.cast()) };
            return null_mut();
        }
        // SAFETY: The flexible tag array has capacity for this index.
        unsafe {
            *(*tags).tags.as_mut_ptr().add(index as usize) = map;
        }
    }
    tags
}

/// Allocates scheduler tags and scheduler-specific data for one queue.
///
/// # Safety
///
/// `queue`, `elevator_type`, and `resources` must remain live.
#[export]
unsafe extern "C" fn blk_mq_alloc_sched_res(
    queue: *mut Queue,
    elevator_type: *mut ElevatorType,
    resources: *mut Resources,
    nr_hw_queues: c_uint,
) -> c_int {
    // SAFETY: The live queue owns its tag set.
    let set = unsafe { (*queue).tag_set };
    let nr_requests = default_nr_requests(set);
    // SAFETY: All scheduler tags allocated here are owned by the tag set.
    let tags = unsafe { blk_mq_alloc_sched_tags(set, nr_hw_queues, nr_requests) };
    if tags.is_null() {
        return ENOMEM;
    }
    // SAFETY: The resources record owns the newly allocated tags.
    unsafe {
        (*resources).et = tags;
    }

    if check_stage(Stage::ResData) {
        free_sched_tags_impl(tags, set);
        // SAFETY: The failed allocation unpublishes its tags.
        unsafe {
            (*resources).et = null_mut();
        }
        return ENOMEM;
    }

    let mut data = null_mut();
    if !elevator_type.is_null() {
        // SAFETY: The live scheduler type owns its data callback.
        if let Some(allocate) = unsafe { (*elevator_type).ops.alloc_sched_data } {
            // SAFETY: The callback receives a live request queue.
            let allocated = unsafe { allocate(queue) };
            if allocated.is_null() || crate::error::from_err_ptr(allocated).is_err() {
                free_sched_tags_impl(tags, set);
                // SAFETY: The failed allocation unpublishes its tags.
                unsafe {
                    (*resources).et = null_mut();
                }
                return ENOMEM;
            }
            data = allocated;
        }
    }
    // SAFETY: The resources record owns nullable scheduler data.
    unsafe {
        (*resources).data = data;
    }
    0
}

fn unwind_resource_batch(
    head: *mut ListHead,
    current_queue: *mut Queue,
    xarray: *mut XArray,
    set: *mut Set,
) {
    // SAFETY: The current queue belongs to the live tag-set list.
    let mut node = unsafe { (*queue_tag_list(current_queue)).prev };
    while node != head {
        let queue = queue_from_tag_list(node);
        // SAFETY: The live queue owns its scheduler and batch context mapping.
        if unsafe { !(*queue).elevator.is_null() } {
            // SAFETY: The live queue is selected from the tag-set list.
            let index = unsafe { (*queue).id } as c_ulong;
            // SAFETY: The retained XArray lookup returns a nullable context.
            let context = unsafe { bindings::xa_load(xarray, index).cast::<ChangeCtx>() };
            if !context.is_null() {
                // SAFETY: The batch context owns live scheduler resources.
                unsafe {
                    free_sched_resources_impl(addr_of_mut!((*context).res), (*context).type_, set);
                }
            }
        }
        // SAFETY: The tag-set list remains live during reverse rollback.
        node = unsafe { (*node).prev };
    }
}

/// Allocates scheduler resources for every scheduler-enabled queue in a set.
///
/// # Safety
///
/// The caller must hold `set->update_nr_hwq_lock` for write and pass a live
/// XArray with contexts for the queues.
#[export]
unsafe extern "C" fn blk_mq_alloc_sched_res_batch(
    xarray: *mut XArray,
    set: *mut Set,
    nr_hw_queues: c_uint,
) -> c_int {
    assert_update_nr_hwq_lock(set);
    // SAFETY: The live tag set owns its queue list head.
    let head = unsafe { addr_of_mut!((*set).tag_list) };
    // SAFETY: The tag-set list head is initialized and live.
    let mut node = unsafe { (*head).next };
    let mut current_queue = null_mut();
    let mut result = 0;

    while node != head {
        let queue = queue_from_tag_list(node);
        current_queue = queue;
        // SAFETY: The live queue is selected from the tag-set list.
        if unsafe { !(*queue).elevator.is_null() } {
            // SAFETY: The live queue is selected from the tag-set list.
            let index = unsafe { (*queue).id } as c_ulong;
            // SAFETY: The retained XArray lookup returns a nullable context.
            let context = unsafe { bindings::xa_load(xarray, index).cast::<ChangeCtx>() };
            if context.is_null() {
                warn_once(true);
                result = ENOENT;
                break;
            }
            if check_stage(Stage::ResBatch) {
                result = ENOMEM;
                break;
            }
            // SAFETY: The context and queue scheduler are live during update.
            let elevator = unsafe { (*queue).elevator };
            // SAFETY: The queue owns its live elevator queue.
            let elevator_type = unsafe { (*elevator).type_ };
            // SAFETY: The live batch context records the resource owner.
            unsafe {
                (*context).type_ = elevator_type;
            }
            // SAFETY: The live queue, type, and context own their resources.
            result = unsafe {
                blk_mq_alloc_sched_res(
                    queue,
                    elevator_type,
                    addr_of_mut!((*context).res),
                    nr_hw_queues,
                )
            };
            if result != 0 {
                break;
            }
        }
        // SAFETY: The tag-set list remains live during the scan.
        node = unsafe { (*node).next };
    }

    if result == 0 {
        return 0;
    }
    if !current_queue.is_null() {
        unwind_resource_batch(head, current_queue, xarray, set);
    }
    result
}

fn exit_sched_impl(queue: *mut Queue, elevator: *mut Elevator) {
    let mut flags: c_uint = 0;
    // SAFETY: The caller supplies a live request queue.
    let nr_hw_queues = unsafe { (*queue).nr_hw_queues };
    // SAFETY: The live queue owns its hardware-context pointer array.
    let hctxs = unsafe { (*queue).queue_hw_ctx };
    // SAFETY: The caller supplies a live elevator queue.
    let elevator_type = unsafe { (*elevator).type_ };

    for index in 0..nr_hw_queues {
        // SAFETY: The loop index belongs to the live hardware-context array.
        let hctx = unsafe { *hctxs.add(index as usize) };
        // SAFETY: The scheduler type owns its hardware cleanup callback.
        let exit_hctx = unsafe { (*elevator_type).ops.exit_hctx };
        // SAFETY: The live hardware context owns its scheduler data pointer.
        let scheduler_data = unsafe { (*hctx).sched_data };
        if let Some(exit_hctx) = exit_hctx {
            if !scheduler_data.is_null() {
                // SAFETY: The callback receives the live hardware context.
                unsafe { exit_hctx(hctx, index) };
                // SAFETY: The callback released and detached this data.
                unsafe {
                    (*hctx).sched_data = null_mut();
                }
            }
        }
        // SAFETY: The live hardware queue owns its tag-sharing flags.
        flags = unsafe { (*hctx).flags as c_uint };
    }

    // SAFETY: The scheduler type owns its queue cleanup callback.
    if let Some(exit_sched) = unsafe { (*elevator_type).ops.exit_sched } {
        // SAFETY: The callback receives the live elevator queue.
        unsafe { exit_sched(elevator) };
    }
    tags_teardown_impl(queue, flags);
    // SAFETY: The live queue still owns the elevator being retired.
    let current = unsafe { (*queue).elevator };
    if !current.is_null() {
        set_elevator_flag(current, ELEVATOR_DYING);
    }
    // SAFETY: The queue clears its retired scheduler pointer.
    unsafe {
        (*queue).elevator = null_mut();
    }
}

/// Initializes scheduler state, tags, and callbacks for one request queue.
///
/// # Safety
///
/// The queue, scheduler type, and prepared resources must remain live.
#[export]
unsafe extern "C" fn blk_mq_init_sched(
    queue: *mut Queue,
    elevator_type: *mut ElevatorType,
    resources: *mut Resources,
) -> c_int {
    // SAFETY: The live queue owns its tag set.
    let flags = unsafe { (*(*queue).tag_set).flags };
    // SAFETY: Prepared resources own the scheduler tags being installed.
    let tags = unsafe { (*resources).et };
    // SAFETY: The retained elevator allocator initializes the queue scheduler.
    let elevator = unsafe { bindings::elevator_alloc(queue, elevator_type, resources) };
    if elevator.is_null() {
        return ENOMEM;
    }

    // SAFETY: Prepared tags and the live queue own these depth fields.
    unsafe {
        (*queue).nr_requests = (*tags).nr_requests;
    }
    let shared = shared_tags(flags);
    if shared {
        // SAFETY: Shared tags occupy index zero in the prepared allocation.
        let map = unsafe { *(*tags).tags.as_ptr() };
        // SAFETY: The live queue owns the installed shared map.
        unsafe {
            (*queue).sched_shared_tags = map;
        }
        // SAFETY: The scheduler tag map is installed and live.
        unsafe {
            bindings::blk_mq_tag_update_sched_shared_tags(queue, (*tags).nr_requests);
        }
    }

    // SAFETY: The live queue owns its hardware-context pointer array.
    let nr_hw_queues = unsafe { (*queue).nr_hw_queues };
    // SAFETY: The live queue owns its hardware-context pointer array.
    let hctxs = unsafe { (*queue).queue_hw_ctx };
    for index in 0..nr_hw_queues {
        // SAFETY: The loop index belongs to the live hardware-context array.
        let hctx = unsafe { *hctxs.add(index as usize) };
        let map = if shared {
            // SAFETY: The live queue owns its installed shared scheduler map.
            unsafe { (*queue).sched_shared_tags }
        } else {
            // SAFETY: Non-shared tags store one map for this index.
            unsafe { *(*tags).tags.as_ptr().add(index as usize) }
        };
        // SAFETY: The hardware context owns its installed scheduler map.
        unsafe {
            (*hctx).sched_tags = map;
        }
    }

    let mut result = 0;
    // SAFETY: The live scheduler type owns its queue initialization callback.
    if let Some(init_sched) = unsafe { (*elevator_type).ops.init_sched } {
        // SAFETY: The callback receives the live queue and elevator.
        result = unsafe { init_sched(queue, elevator) };
    }
    if check_stage(Stage::InitSched) {
        result = EIO;
    }
    if result != 0 {
        tags_teardown_impl(queue, flags);
        // SAFETY: The newly allocated elevator is no longer published.
        unsafe { bindings::kobject_put(addr_of_mut!((*elevator).kobj)) };
        // SAFETY: The failed initialization clears the queue scheduler.
        unsafe {
            (*queue).elevator = null_mut();
        }
        return result;
    }

    for index in 0..nr_hw_queues {
        // SAFETY: The loop index belongs to the live hardware-context array.
        let hctx = unsafe { *hctxs.add(index as usize) };
        // SAFETY: The scheduler type owns its per-hardware initialization.
        if let Some(init_hctx) = unsafe { (*elevator_type).ops.init_hctx } {
            // SAFETY: The callback receives the live hardware context.
            result = unsafe { init_hctx(hctx, index) };
            if check_stage(Stage::InitHctx) {
                result = EIO;
            }
            if result != 0 {
                exit_sched_impl(queue, elevator);
                // SAFETY: The callback returned failure for the live elevator.
                unsafe {
                    bindings::kobject_put(addr_of_mut!((*elevator).kobj));
                }
                return result;
            }
        }
    }
    0
}

/// Frees the request maps owned by installed scheduler tags.
///
/// # Safety
///
/// `queue` must point to a live queue with installed scheduler tags.
#[export]
unsafe extern "C" fn blk_mq_sched_free_rqs(queue: *mut Queue) {
    // SAFETY: The live queue owns its tag set.
    let set = unsafe { (*queue).tag_set };
    // SAFETY: The tag set owns its sharing flags.
    let shared = shared_tags(unsafe { (*set).flags });
    if shared {
        // SAFETY: The shared scheduler map is installed on this queue.
        unsafe {
            bindings::blk_mq_free_rqs(set, (*queue).sched_shared_tags, NO_HCTX_INDEX);
        }
        return;
    }

    // SAFETY: The live queue owns its hardware-context pointer array.
    let nr_hw_queues = unsafe { (*queue).nr_hw_queues };
    // SAFETY: The live queue owns its hardware-context pointer array.
    let hctxs = unsafe { (*queue).queue_hw_ctx };
    for index in 0..nr_hw_queues {
        // SAFETY: The loop index belongs to the live hardware-context array.
        let hctx = unsafe { *hctxs.add(index as usize) };
        // SAFETY: Each mapped hardware context owns an optional scheduler map.
        let map = unsafe { (*hctx).sched_tags };
        if !map.is_null() {
            // SAFETY: The retained tag owner frees this installed map.
            unsafe {
                bindings::blk_mq_free_rqs(set, map, index);
            }
        }
    }
}

/// Completes scheduler teardown for a request queue.
///
/// # Safety
///
/// `queue` and `elevator` must point to the live scheduler being retired.
#[export]
unsafe extern "C" fn blk_mq_exit_sched(queue: *mut Queue, elevator: *mut Elevator) {
    exit_sched_impl(queue, elevator);
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
/// Resets block-mq scheduler-state observation controls.
#[export]
extern "C" fn rust_blk_mq_scheduler_state_test_reset() {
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

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
/// Enables or disables scheduler-state trace capture.
#[export]
extern "C" fn rust_blk_mq_scheduler_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
/// Returns the observation count for one scheduler-state stage.
#[export]
extern "C" fn rust_blk_mq_scheduler_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
/// Returns the number of consumed scheduler-state failures.
#[export]
extern "C" fn rust_blk_mq_scheduler_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
/// Requests one failure at a scheduler-state stage.
#[export]
extern "C" fn rust_blk_mq_scheduler_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
/// Returns the number of captured trace entries.
#[export]
extern "C" fn rust_blk_mq_scheduler_state_test_trace_count() -> c_uint {
    core::cmp::min(TRACE_COUNT.load(Ordering::Acquire), TRACE_LIMIT as u32)
}

#[cfg(CONFIG_BLK_MQ_SCHEDULER_STATE_KUNIT_TEST)]
/// Returns one captured scheduler-state trace entry.
#[export]
extern "C" fn rust_blk_mq_scheduler_state_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
