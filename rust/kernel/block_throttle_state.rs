// SPDX-License-Identifier: GPL-2.0-only

//! Native block-throttle state.
//!
//! Rust owns throttle-group lifecycle, bio admission, rate charging,
//! replenishment, service-tree dispatch, timer and workqueue progress,
//! cancellation, limit-change carryover, rollback, and final release.
//! C retains shared layouts and narrow list, tree, lock, timer, workqueue,
//! reference, allocator, bio, time, and diagnostic primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr::{addr_of, addr_of_mut, null_mut};
use macros::export;

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Bio = bindings::bio;
type BioList = bindings::bio_list;
type BlkPlug = bindings::blk_plug;
type Blkcg = bindings::blkcg;
type BlkcgGq = bindings::blkcg_gq;
type Disk = bindings::gendisk;
type ListHead = bindings::list_head;
type PolicyData = bindings::blkg_policy_data;
type Queue = bindings::request_queue;
type RcuHead = bindings::callback_head;
type Rwstat = bindings::blkg_rwstat;
type ThrotlData = bindings::throtl_data;
type ThrotlGroup = bindings::throtl_grp;
type ThrotlQnode = bindings::throtl_qnode;
type ThrotlSq = bindings::throtl_service_queue;
type Timer = bindings::timer_list;
type Work = bindings::work_struct;

const READ: usize = 0;
const WRITE: usize = 1;
const THROTL_GRP_QUANTUM: c_uint = 8;
const THROTL_QUANTUM: c_uint = 32;
const TG_PENDING: c_uint = bindings::tg_state_flags_THROTL_TG_PENDING;
const TG_WAS_EMPTY: c_uint = bindings::tg_state_flags_THROTL_TG_WAS_EMPTY;
const TG_IOPS_WAS_EMPTY: c_uint = bindings::tg_state_flags_THROTL_TG_IOPS_WAS_EMPTY;
const TG_CANCELING: c_uint = bindings::tg_state_flags_THROTL_TG_CANCELING;
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const U64_MAX: u64 = u64::MAX;
const U32_MAX: c_uint = u32::MAX;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    PdAlloc = 0,
    PdInit = 1,
    PdOnline = 2,
    PdOffline = 3,
    PdFree = 4,
    QueueInit = 5,
    QueueExit = 6,
    Carryover = 7,
    ConfUpdate = 8,
    BioAdmit = 9,
    PendingTimer = 10,
    DispatchWork = 11,
    CancelBios = 12,
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;
#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 64;
#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

fn record(_stage: Stage) {
    #[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
        let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE[index].store(_stage as u32, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage) -> bool {
    let failed = fail_requested(stage);
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}

#[cfg(not(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST))]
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
fn alloc_group(gfp: c_uint, node: c_int) -> *mut ThrotlGroup {
    // SAFETY: The helper allocates the retained throttle-group layout.
    unsafe { bindings::rust_helper_block_throttle_alloc_group(gfp, node) }
}

#[inline]
fn free_group(group: *mut ThrotlGroup) {
    // SAFETY: The caller releases one allocated throttle group.
    unsafe { bindings::rust_helper_block_throttle_free_group(group) };
}

#[inline]
fn rwstat_init(stat: *mut Rwstat, gfp: c_uint) -> c_int {
    // SAFETY: The caller supplies writable aggregated-stat storage.
    unsafe { bindings::rust_helper_block_throttle_rwstat_init(stat, gfp) }
}

#[inline]
fn rwstat_exit(stat: *mut Rwstat) {
    // SAFETY: The caller releases one initialized aggregate statistic.
    unsafe { bindings::rust_helper_block_throttle_rwstat_exit(stat) };
}

#[inline]
fn init_service_queue(sq: *mut ThrotlSq, timer_fn: Option<unsafe extern "C" fn(*mut Timer)>) {
    // SAFETY: The caller supplies zeroed service-queue storage and a timer callback.
    unsafe {
        bindings::rust_helper_block_throttle_service_queue_init(sq, timer_fn);
    }
}

#[inline]
fn init_qnode(qn: *mut ThrotlQnode, tg: *mut ThrotlGroup) {
    // SAFETY: The caller supplies storage embedded in a live throttle group.
    unsafe { bindings::rust_helper_block_throttle_qnode_init(qn, tg) };
}

#[inline]
fn rb_clear_node(tg: *mut ThrotlGroup) {
    // SAFETY: The caller supplies a live throttle group tree node.
    unsafe {
        bindings::rust_helper_block_throttle_rb_clear_node(tg);
    }
}

#[inline]
fn pd_to_tg(pd: *mut PolicyData) -> *mut ThrotlGroup {
    // SAFETY: The policy-data pointer is embedded at the group start.
    unsafe { bindings::rust_helper_block_throttle_pd_to_tg(pd) }
}

#[inline]
fn blkg_to_tg(blkg: *mut BlkcgGq) -> *mut ThrotlGroup {
    // SAFETY: The caller supplies a block-cgroup queue with the throttle policy.
    unsafe { bindings::rust_helper_block_throttle_blkg_to_tg(blkg) }
}

#[inline]
fn tg_to_blkg(tg: *mut ThrotlGroup) -> *mut BlkcgGq {
    // SAFETY: The caller supplies a live throttle group.
    unsafe { bindings::rust_helper_block_throttle_tg_to_blkg(tg) }
}

#[inline]
fn sq_to_tg(sq: *mut ThrotlSq) -> *mut ThrotlGroup {
    // SAFETY: The caller supplies a live service queue.
    unsafe { bindings::rust_helper_block_throttle_sq_to_tg(sq) }
}

#[inline]
fn sq_to_td(sq: *mut ThrotlSq) -> *mut ThrotlData {
    // SAFETY: The caller supplies a live service queue.
    unsafe { bindings::rust_helper_block_throttle_sq_to_td(sq) }
}

#[inline]
fn timer_to_sq(timer: *mut Timer) -> *mut ThrotlSq {
    // SAFETY: The timer is embedded in a live throttle service queue.
    unsafe { bindings::rust_helper_block_throttle_timer_to_sq(timer) }
}

#[inline]
fn work_to_td(work: *mut Work) -> *mut ThrotlData {
    // SAFETY: The work item is embedded in a live throttle-data object.
    unsafe { bindings::rust_helper_block_throttle_work_to_td(work) }
}

#[inline]
fn rcu_to_tg(rcu: *mut RcuHead) -> *mut ThrotlGroup {
    // SAFETY: The RCU callback was queued from a throttle-group policy object.
    unsafe { bindings::rust_helper_block_throttle_rcu_to_tg(rcu) }
}

#[inline]
fn dfl_enabled() -> bool {
    // SAFETY: The helper reads the retained cgroup hierarchy mode.
    unsafe { bindings::rust_helper_block_throttle_dfl_enabled() }
}

#[inline]
fn parent_service_queue(blkg: *mut BlkcgGq) -> *mut ThrotlSq {
    // SAFETY: The caller supplies a live block-cgroup queue association.
    unsafe { bindings::rust_helper_block_throttle_parent_service_queue(blkg) }
}

#[inline]
fn alloc_data(node: c_int) -> *mut ThrotlData {
    // SAFETY: The helper allocates the retained throttle-data layout.
    unsafe { bindings::rust_helper_block_throttle_alloc_data(node) }
}

#[inline]
fn free_data(td: *mut ThrotlData) {
    // SAFETY: The caller releases one allocated throttle-data object.
    unsafe { bindings::rust_helper_block_throttle_free_data(td) };
}

#[inline]
fn init_dispatch_work(td: *mut ThrotlData) {
    // SAFETY: The caller supplies embedded work storage in throttle data.
    unsafe {
        bindings::rust_helper_block_throttle_init_dispatch_work(td);
    }
}

#[inline]
fn cancel_dispatch_work(td: *mut ThrotlData) {
    // SAFETY: The caller owns a live initialized dispatch work item.
    unsafe {
        bindings::rust_helper_block_throttle_cancel_dispatch_work(td);
    }
}

#[inline]
fn queue_dispatch_work(td: *mut ThrotlData) {
    // SAFETY: The caller supplies a live top-level throttle-data work item.
    unsafe {
        bindings::rust_helper_block_throttle_queue_dispatch_work(td);
    }
}

#[inline]
fn freeze_queue(q: *mut Queue) -> c_uint {
    // SAFETY: The caller supplies a live block-mq request queue.
    unsafe { bindings::rust_helper_block_throttle_freeze_queue(q) }
}

#[inline]
fn quiesce_queue(q: *mut Queue) {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_block_throttle_quiesce_queue(q) };
}

#[inline]
fn unquiesce_queue(q: *mut Queue) {
    // SAFETY: The caller holds a frozen quiesced request queue.
    unsafe { bindings::rust_helper_block_throttle_unquiesce_queue(q) };
}

#[inline]
fn unfreeze_queue(q: *mut Queue, memflags: c_uint) {
    // SAFETY: The caller restores the matching retained freeze depth.
    unsafe { bindings::rust_helper_block_throttle_unfreeze_queue(q, memflags) };
}

#[inline]
fn activate_policy(disk: *mut Disk) -> c_int {
    // SAFETY: The caller supplies a live gendisk with an allocated queue.
    unsafe { bindings::rust_helper_block_throttle_activate_policy(disk) }
}

#[inline]
fn throtl_activated(q: *mut Queue) -> bool {
    // SAFETY: The caller supplies a live request queue.
    unsafe { bindings::rust_helper_block_throttle_activated(q) }
}

#[inline]
fn delete_pending_timer(sq: *mut ThrotlSq) {
    // SAFETY: The caller supplies a live pending timer.
    unsafe {
        bindings::rust_helper_block_throttle_delete_pending_timer(sq);
    }
}

#[inline]
fn mod_pending_timer(sq: *mut ThrotlSq, expires: c_ulong) {
    // SAFETY: The caller supplies a live pending timer.
    unsafe {
        bindings::rust_helper_block_throttle_mod_pending_timer(sq, expires);
    }
}

#[inline]
fn call_rcu(pd: *mut PolicyData, callback: Option<unsafe extern "C" fn(*mut RcuHead)>) {
    // SAFETY: The caller owns one policy object and supplies a release callback.
    unsafe { bindings::rust_helper_block_throttle_call_rcu(pd, callback) };
}

#[inline]
fn rb_insert_pending(tg: *mut ThrotlGroup, parent_sq: *mut ThrotlSq) {
    // SAFETY: The group node is detached and the parent tree is live.
    unsafe {
        bindings::rust_helper_block_throttle_rb_insert_pending(tg, parent_sq);
    }
}

#[inline]
fn rb_first_tg(parent_sq: *mut ThrotlSq) -> *mut ThrotlGroup {
    // SAFETY: The caller supplies a live pending tree.
    unsafe { bindings::rust_helper_block_throttle_rb_first_tg(parent_sq) }
}

#[inline]
fn rb_erase_pending(tg: *mut ThrotlGroup, parent_sq: *mut ThrotlSq) {
    // SAFETY: The group is linked into the supplied live pending tree.
    unsafe {
        bindings::rust_helper_block_throttle_rb_erase_pending(tg, parent_sq);
    }
}

#[inline]
fn spin_lock_irq(q: *mut Queue) {
    // SAFETY: The caller acquires the live queue lock on this CPU.
    unsafe { bindings::rust_helper_block_throttle_spin_lock_irq(q) };
}

#[inline]
fn spin_unlock_irq(q: *mut Queue) {
    // SAFETY: The caller owns the live queue lock on this CPU.
    unsafe { bindings::rust_helper_block_throttle_spin_unlock_irq(q) };
}

#[inline]
fn rcu_read_lock() {
    // SAFETY: The caller establishes a retained RCU read-side section.
    unsafe { bindings::rust_helper_block_throttle_rcu_read_lock() };
}

#[inline]
fn rcu_read_unlock() {
    // SAFETY: The caller closes its retained RCU read-side section.
    unsafe { bindings::rust_helper_block_throttle_rcu_read_unlock() };
}

#[inline]
fn cpu_relax() {
    // SAFETY: The helper executes the retained CPU relax primitive.
    unsafe { bindings::rust_helper_block_throttle_cpu_relax() };
}

#[inline]
fn for_each_descendant_pre(
    root: *mut BlkcgGq,
    callback: Option<unsafe extern "C" fn(*mut ThrotlGroup, *mut c_void)>,
    private: *mut c_void,
) {
    // SAFETY: The caller supplies a live root and matching callback ABI.
    unsafe {
        bindings::rust_helper_block_throttle_walk_descendant_pre(root, callback, private);
    }
}

#[inline]
fn for_each_descendant_post(
    root: *mut BlkcgGq,
    callback: Option<unsafe extern "C" fn(*mut ThrotlGroup, *mut c_void)>,
    private: *mut c_void,
) {
    // SAFETY: The caller supplies a live root and matching callback ABI.
    unsafe {
        bindings::rust_helper_block_throttle_walk_descendant_post(root, callback, private);
    }
}

#[inline]
fn list_empty(list: *const bindings::list_head) -> bool {
    // SAFETY: The caller supplies an initialized live list head.
    unsafe { bindings::rust_helper_block_throttle_list_empty(list) }
}

#[inline]
fn list_first_qnode(list: *const bindings::list_head) -> *mut ThrotlQnode {
    // SAFETY: The caller supplies a nonempty initialized qnode list.
    unsafe { bindings::rust_helper_block_throttle_list_first_qnode(list) }
}

#[inline]
fn list_add_tail_qnode(list: *mut bindings::list_head, qn: *mut ThrotlQnode) {
    // SAFETY: The queue-list head is live and the qnode is detached.
    unsafe {
        bindings::rust_helper_block_throttle_list_add_tail_qnode(list, qn);
    }
}

#[inline]
fn list_del_init_qnode(qn: *mut ThrotlQnode) {
    // SAFETY: The qnode is linked into a live service_queue list.
    unsafe {
        bindings::rust_helper_block_throttle_list_del_init_qnode(qn);
    }
}

#[inline]
fn list_move_tail_qnode(qn: *mut ThrotlQnode, list: *mut bindings::list_head) {
    // SAFETY: The qnode is linked and the destination list is live.
    unsafe {
        bindings::rust_helper_block_throttle_list_move_tail_qnode(qn, list);
    }
}

#[inline]
fn bio_list_init(list: *mut BioList) {
    // SAFETY: The caller supplies uninitialized bio-list storage.
    unsafe { bindings::rust_helper_block_throttle_bio_list_init(list) };
}

#[inline]
fn bio_list_empty(list: *const BioList) -> bool {
    // SAFETY: The caller supplies an initialized live bio list.
    unsafe { bindings::rust_helper_block_throttle_bio_list_empty(list) }
}

#[inline]
fn bio_list_peek(list: *mut BioList) -> *mut Bio {
    // SAFETY: The caller supplies an initialized live bio list.
    unsafe { bindings::rust_helper_block_throttle_bio_list_peek(list) }
}

#[inline]
fn bio_list_pop(list: *mut BioList) -> *mut Bio {
    // SAFETY: The caller supplies an initialized live bio list.
    unsafe { bindings::rust_helper_block_throttle_bio_list_pop(list) }
}

#[inline]
fn bio_list_add(list: *mut BioList, bio: *mut Bio) {
    // SAFETY: The bio is unqueued and the destination list is initialized.
    unsafe { bindings::rust_helper_block_throttle_bio_list_add(list, bio) };
}

#[inline]
fn blkg_get_tg(tg: *mut ThrotlGroup) {
    // SAFETY: The caller owns a live queue entry associated with this group.
    unsafe { bindings::rust_helper_block_throttle_blkg_get_tg(tg) };
}

#[inline]
fn blkg_put_tg(tg: *mut ThrotlGroup) {
    // SAFETY: The caller releases one retained queue-entry reference.
    unsafe { bindings::rust_helper_block_throttle_blkg_put_tg(tg) };
}

#[inline]
fn bio_rw(bio: *const Bio) -> c_int {
    // SAFETY: The caller supplies a live bio.
    unsafe { bindings::rust_helper_block_throttle_bio_rw(bio) }
}

#[inline]
fn bio_data_size(bio: *const Bio) -> c_uint {
    // SAFETY: The caller supplies a live bio.
    unsafe { bindings::rust_helper_block_throttle_bio_data_size(bio) }
}

#[inline]
fn bio_queue(bio: *const Bio) -> *mut Queue {
    // SAFETY: The caller supplies a live bio attached to a block device.
    unsafe { bindings::rust_helper_block_throttle_bio_queue(bio) }
}

#[inline]
fn bio_test_tg_bps(bio: *const Bio) -> bool {
    // SAFETY: The caller supplies a live bio.
    unsafe { bindings::rust_helper_block_throttle_bio_test_tg_bps_throttled(bio) }
}

#[inline]
fn bio_test_bps(bio: *const Bio) -> bool {
    // SAFETY: The caller supplies a live bio.
    unsafe { bindings::rust_helper_block_throttle_bio_test_bps_throttled(bio) }
}

#[inline]
fn bio_set_tg_bps(bio: *mut Bio) {
    // SAFETY: The caller supplies a live bio.
    unsafe {
        bindings::rust_helper_block_throttle_bio_set_tg_bps_throttled(bio);
    }
}

#[inline]
fn bio_set_bps(bio: *mut Bio) {
    // SAFETY: The caller supplies a live bio.
    unsafe {
        bindings::rust_helper_block_throttle_bio_set_bps_throttled(bio);
    }
}

#[inline]
fn bio_clear_tg_bps(bio: *mut Bio) {
    // SAFETY: The caller supplies a live bio.
    unsafe {
        bindings::rust_helper_block_throttle_bio_clear_tg_bps_throttled(bio);
    }
}

#[inline]
fn bio_issue_as_root(bio: *mut Bio) -> bool {
    // SAFETY: The caller supplies a live bio with block-cgroup data.
    unsafe { bindings::rust_helper_block_throttle_bio_issue_as_root(bio) }
}

#[inline]
fn bio_io_error(bio: *mut Bio) {
    // SAFETY: The caller owns one live bio and ends it with an error.
    unsafe { bindings::rust_helper_block_throttle_bio_io_error(bio) };
}

#[inline]
fn submit_bio(bio: *mut Bio) {
    // SAFETY: The caller owns one prepared bio for top-level dispatch.
    unsafe { bindings::rust_helper_block_throttle_submit_bio(bio) };
}

#[inline]
fn plug_start(plug: *mut BlkPlug) {
    // SAFETY: The caller supplies writable block-plug storage.
    unsafe { bindings::rust_helper_block_throttle_plug_start(plug) };
}

#[inline]
fn plug_finish(plug: *mut BlkPlug) {
    // SAFETY: The caller closes its matching retained block plug.
    unsafe { bindings::rust_helper_block_throttle_plug_finish(plug) };
}

#[inline]
fn jiffies_now() -> c_ulong {
    // SAFETY: The helper reads the retained jiffies representation.
    unsafe { bindings::rust_helper_block_throttle_jiffies_now() }
}

#[inline]
fn time_after(left: c_ulong, right: c_ulong) -> bool {
    // SAFETY: The helper performs the retained wraparound comparison.
    unsafe { bindings::rust_helper_block_throttle_time_after(left, right) }
}

#[inline]
fn time_before(left: c_ulong, right: c_ulong) -> bool {
    // SAFETY: The helper performs the retained wraparound comparison.
    unsafe { bindings::rust_helper_block_throttle_time_before(left, right) }
}

#[inline]
fn time_in_range(now: c_ulong, start: c_ulong, end: c_ulong) -> bool {
    // SAFETY: The helper performs the retained range comparison.
    unsafe { bindings::rust_helper_block_throttle_time_in_range(now, start, end) }
}

#[inline]
fn roundup(value: c_ulong, slice: c_ulong) -> c_ulong {
    // SAFETY: The helper applies the retained integer rounding primitive.
    unsafe { bindings::rust_helper_block_throttle_roundup(value, slice) }
}

#[inline]
fn rounddown(value: c_ulong, slice: c_ulong) -> c_ulong {
    // SAFETY: The helper applies the retained integer rounding primitive.
    unsafe { bindings::rust_helper_block_throttle_rounddown(value, slice) }
}

#[inline]
fn ilog2_u64(value: u64) -> c_uint {
    // SAFETY: The helper evaluates the retained integer log primitive.
    unsafe { bindings::rust_helper_block_throttle_ilog2_u64(value) }
}

#[inline]
fn mul_div_u64(left: u64, right: u64, divisor: u64) -> u64 {
    // SAFETY: The helper evaluates the retained multiply-divide primitive.
    unsafe { bindings::rust_helper_block_throttle_mul_div_u64(left, right, divisor) }
}

#[inline]
fn warn_once(condition: bool) {
    // SAFETY: The helper emits the retained once-warning primitive.
    unsafe { bindings::rust_helper_block_throttle_warn_once(condition) };
}

#[inline]
fn bug_if(condition: bool) {
    // SAFETY: The caller enforces its retained invariant with BUG_ON.
    unsafe { bindings::rust_helper_block_throttle_bug_if(condition) };
}

#[inline]
fn log_schedule_timer(sq: *mut ThrotlSq, expires: c_ulong) {
    // SAFETY: The caller supplies live queue state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_schedule_timer(sq, expires);
    }
}

#[inline]
fn log_slice_new_credit(tg: *mut ThrotlGroup, rw: bool, start: c_ulong) {
    // SAFETY: The caller supplies live group state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_slice_new_credit(tg, rw, start);
    }
}

#[inline]
fn log_slice_new(tg: *mut ThrotlGroup, rw: bool) {
    // SAFETY: The caller supplies live group state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_slice_new(tg, rw);
    }
}

#[inline]
fn log_slice_extend(tg: *mut ThrotlGroup, rw: bool) {
    // SAFETY: The caller supplies live group state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_slice_extend(tg, rw);
    }
}

#[inline]
fn log_slice_trim(tg: *mut ThrotlGroup, rw: bool, elapsed: c_ulong, bytes: i64, ios: c_int) {
    // SAFETY: The caller supplies live group state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_slice_trim(tg, rw, elapsed, bytes, ios);
    }
}

#[inline]
fn log_carryover(
    tg: *mut ThrotlGroup,
    read_bytes: i64,
    write_bytes: i64,
    read_ios: c_int,
    write_ios: c_int,
) {
    // SAFETY: The caller supplies live group state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_carryover(
            tg,
            read_bytes,
            write_bytes,
            read_ios,
            write_ios,
        );
    }
}

#[inline]
fn log_limit_change(tg: *mut ThrotlGroup) {
    // SAFETY: The caller supplies live group state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_limit_change(tg);
    }
}

#[inline]
fn log_bio_limited(sq: *mut ThrotlSq, tg: *mut ThrotlGroup, rw: bool, bio: *mut Bio) {
    // SAFETY: The caller supplies live queue, group, and bio state.
    unsafe {
        bindings::rust_helper_block_throttle_log_bio_limited(sq, tg, rw, bio);
    }
}

#[inline]
fn log_dispatch(sq: *mut ThrotlSq) {
    // SAFETY: The caller supplies live queue state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_dispatch(sq);
    }
}

#[inline]
fn log_dispatched(sq: *mut ThrotlSq, count: c_int) {
    // SAFETY: The caller supplies live queue state for trace formatting.
    unsafe {
        bindings::rust_helper_block_throttle_log_dispatched(sq, count);
    }
}

#[inline]
fn slice_jiffies() -> c_ulong {
    (bindings::HZ as c_ulong) / 10
}

#[inline]
fn group_flags(tg: *const ThrotlGroup) -> c_uint {
    // SAFETY: The caller supplies a live throttle group.
    unsafe { (*tg).flags }
}

#[inline]
fn set_group_flags(tg: *mut ThrotlGroup, flags: c_uint) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).flags = flags };
}

#[inline]
fn group_disptime(tg: *const ThrotlGroup) -> c_ulong {
    // SAFETY: The caller supplies a live throttle group.
    unsafe { (*tg).disptime }
}

#[inline]
fn set_group_disptime(tg: *mut ThrotlGroup, disptime: c_ulong) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).disptime = disptime };
}

#[inline]
fn group_bytes_disp(tg: *const ThrotlGroup, rw: usize) -> i64 {
    // SAFETY: The caller supplies a live throttle group and valid direction.
    unsafe { (*tg).bytes_disp[rw] }
}

#[inline]
fn set_group_bytes_disp(tg: *mut ThrotlGroup, rw: usize, value: i64) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).bytes_disp[rw] = value };
}

#[inline]
fn group_io_disp(tg: *const ThrotlGroup, rw: usize) -> c_int {
    // SAFETY: The caller supplies a live throttle group and valid direction.
    unsafe { (*tg).io_disp[rw] }
}

#[inline]
fn set_group_io_disp(tg: *mut ThrotlGroup, rw: usize, value: c_int) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).io_disp[rw] = value };
}

#[inline]
fn group_slice_start(tg: *const ThrotlGroup, rw: usize) -> c_ulong {
    // SAFETY: The caller supplies a live throttle group and valid direction.
    unsafe { (*tg).slice_start[rw] }
}

#[inline]
fn set_group_slice_start(tg: *mut ThrotlGroup, rw: usize, value: c_ulong) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).slice_start[rw] = value };
}

#[inline]
fn group_slice_end(tg: *const ThrotlGroup, rw: usize) -> c_ulong {
    // SAFETY: The caller supplies a live throttle group and valid direction.
    unsafe { (*tg).slice_end[rw] }
}

#[inline]
fn set_group_slice_end(tg: *mut ThrotlGroup, rw: usize, value: c_ulong) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).slice_end[rw] = value };
}

#[inline]
fn group_bps(tg: *const ThrotlGroup, rw: usize) -> u64 {
    // SAFETY: The caller supplies a live throttle group and valid direction.
    unsafe { (*tg).bps[rw] }
}

#[inline]
fn set_group_bps(tg: *mut ThrotlGroup, rw: usize, value: u64) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).bps[rw] = value };
}

#[inline]
fn group_iops(tg: *const ThrotlGroup, rw: usize) -> c_uint {
    // SAFETY: The caller supplies a live throttle group and valid direction.
    unsafe { (*tg).iops[rw] }
}

#[inline]
fn set_group_iops(tg: *mut ThrotlGroup, rw: usize, value: c_uint) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe { (*tg).iops[rw] = value };
}

#[inline]
fn effective_bps_limit(tg: *const ThrotlGroup, rw: usize) -> u64 {
    let blkg = tg_to_blkg(tg.cast_mut());
    // SAFETY: The caller supplies a group associated with a block-cgroup queue.
    let no_parent = blkg.is_null() || unsafe { (*blkg).parent }.is_null();
    if dfl_enabled() && no_parent {
        U64_MAX
    } else {
        group_bps(tg, rw)
    }
}

#[inline]
fn effective_iops_limit(tg: *const ThrotlGroup, rw: usize) -> c_uint {
    let blkg = tg_to_blkg(tg.cast_mut());
    // SAFETY: The caller supplies a group associated with a block-cgroup queue.
    let no_parent = blkg.is_null() || unsafe { (*blkg).parent }.is_null();
    if dfl_enabled() && no_parent {
        U32_MAX
    } else {
        group_iops(tg, rw)
    }
}

#[inline]
fn group_has_rules(tg: *const ThrotlGroup, rw: usize, bps: bool) -> bool {
    // SAFETY: The caller supplies a live throttle group and valid direction.
    unsafe {
        if bps {
            (*tg).has_rules_bps[rw]
        } else {
            (*tg).has_rules_iops[rw]
        }
    }
}

#[inline]
fn set_group_has_rules(tg: *mut ThrotlGroup, rw: usize, bps: bool, value: bool) {
    // SAFETY: The caller owns mutable access to the live group state.
    unsafe {
        if bps {
            (*tg).has_rules_bps[rw] = value;
        } else {
            (*tg).has_rules_iops[rw] = value;
        }
    }
}

#[inline]
fn sq_queued(sq: *const ThrotlSq, rw: usize) -> c_uint {
    // SAFETY: The caller supplies a live service queue and valid direction.
    unsafe { (*sq).nr_queued_bps[rw].wrapping_add((*sq).nr_queued_iops[rw]) }
}

#[inline]
fn sq_nr_pending(sq: *const ThrotlSq) -> c_uint {
    // SAFETY: The caller supplies a live service queue.
    unsafe { (*sq).nr_pending }
}

#[inline]
fn set_sq_nr_pending(sq: *mut ThrotlSq, value: c_uint) {
    // SAFETY: The caller owns mutable access to the live service queue.
    unsafe { (*sq).nr_pending = value };
}

#[inline]
fn sq_first_pending(sq: *const ThrotlSq) -> c_ulong {
    // SAFETY: The caller supplies a live service queue.
    unsafe { (*sq).first_pending_disptime }
}

#[inline]
fn set_sq_first_pending(sq: *mut ThrotlSq, value: c_ulong) {
    // SAFETY: The caller owns mutable access to the live service queue.
    unsafe { (*sq).first_pending_disptime = value };
}

#[inline]
fn sq_parent(sq: *const ThrotlSq) -> *mut ThrotlSq {
    // SAFETY: The caller supplies a live service queue.
    unsafe { (*sq).parent_sq }
}

#[inline]
fn group_td(tg: *const ThrotlGroup) -> *mut ThrotlData {
    // SAFETY: The caller supplies a live throttle group.
    unsafe { (*tg).td }
}

#[inline]
fn group_queue(tg: *const ThrotlGroup) -> *mut Queue {
    let blkg = tg_to_blkg(tg.cast_mut());
    if blkg.is_null() {
        null_mut()
    } else {
        // SAFETY: A live throttle group always belongs to a block-cgroup gq.
        unsafe { (*blkg).q }
    }
}

#[inline]
fn data_queue(td: *const ThrotlData) -> *mut Queue {
    // SAFETY: The caller supplies a live top-level throttle-data object.
    unsafe { (*td).queue }
}

#[inline]
fn data_nr_queued(td: *const ThrotlData, rw: usize) -> c_uint {
    // SAFETY: The caller supplies a live throttle-data object and direction.
    unsafe { (*td).nr_queued[rw] }
}

#[inline]
fn set_data_nr_queued(td: *mut ThrotlData, rw: usize, value: c_uint) {
    // SAFETY: The caller owns mutable access to the live throttle data.
    unsafe { (*td).nr_queued[rw] = value };
}

#[inline]
fn queue_td(q: *const Queue) -> *mut ThrotlData {
    // SAFETY: The caller supplies a live request queue.
    unsafe { (*q).td }
}

#[inline]
fn set_queue_td(q: *mut Queue, td: *mut ThrotlData) {
    // SAFETY: The caller owns mutable access to the live request queue.
    unsafe { (*q).td = td };
}

#[inline]
fn set_data_queue(td: *mut ThrotlData, q: *mut Queue) {
    // SAFETY: The caller owns mutable access to the live throttle data.
    unsafe { (*td).queue = q };
}

#[inline]
fn queue_root_blkg(q: *const Queue) -> *mut BlkcgGq {
    // SAFETY: The caller supplies a live request queue.
    unsafe { (*q).root_blkg }
}

#[inline]
fn qnode_tg(qn: *const ThrotlQnode) -> *mut ThrotlGroup {
    // SAFETY: The caller supplies an initialized qnode.
    unsafe { (*qn).tg }
}

fn calculate_io_allowed(iops_limit: c_uint, elapsed: c_ulong) -> c_uint {
    let allowed = u64::from(iops_limit).wrapping_mul(elapsed as u64) / u64::from(bindings::HZ);
    if allowed > u64::from(U32_MAX) {
        U32_MAX
    } else {
        allowed as c_uint
    }
}

fn calculate_bytes_allowed(bps_limit: u64, elapsed: c_ulong) -> u64 {
    if bps_limit == 0 || elapsed == 0 {
        return 0;
    }
    let scale = i64::from(ilog2_u64(bps_limit)) + i64::from(ilog2_u64(elapsed as u64))
        - i64::from(ilog2_u64(u64::from(bindings::HZ)));
    if scale > 62 {
        U64_MAX
    } else {
        mul_div_u64(bps_limit, elapsed as u64, u64::from(bindings::HZ))
    }
}

fn throtl_slice_used(tg: *mut ThrotlGroup, rw: usize) -> bool {
    let now = jiffies_now();
    !time_in_range(now, group_slice_start(tg, rw), group_slice_end(tg, rw))
}

fn start_new_slice_with_credit(tg: *mut ThrotlGroup, rw: usize, start: c_ulong) {
    let now = jiffies_now();
    set_group_bytes_disp(tg, rw, 0);
    set_group_io_disp(tg, rw, 0);
    if time_after(start, group_slice_start(tg, rw)) {
        set_group_slice_start(tg, rw, start);
    }
    set_group_slice_end(tg, rw, now.wrapping_add(slice_jiffies()));
    log_slice_new_credit(tg, rw == READ, start);
}

fn start_new_slice(tg: *mut ThrotlGroup, rw: usize, clear: bool) {
    if clear {
        set_group_bytes_disp(tg, rw, 0);
        set_group_io_disp(tg, rw, 0);
    }
    let now = jiffies_now();
    set_group_slice_start(tg, rw, now);
    set_group_slice_end(tg, rw, now.wrapping_add(slice_jiffies()));
    log_slice_new(tg, rw == READ);
}

fn set_slice_end(tg: *mut ThrotlGroup, rw: usize, end: c_ulong) {
    set_group_slice_end(tg, rw, roundup(end, slice_jiffies()));
}

fn extend_slice(tg: *mut ThrotlGroup, rw: usize, end: c_ulong) {
    if !time_before(group_slice_end(tg, rw), end) {
        return;
    }
    set_slice_end(tg, rw, end);
    log_slice_extend(tg, rw == READ);
}

fn trim_bps(tg: *mut ThrotlGroup, rw: usize, elapsed: c_ulong) -> i64 {
    let limit = effective_bps_limit(tg.cast_const(), rw);
    if limit == U64_MAX {
        return 0;
    }
    let mut trim = calculate_bytes_allowed(limit, elapsed) as i64;
    let disp = group_bytes_disp(tg, rw);
    if trim <= 0 || disp < trim {
        trim = disp;
        set_group_bytes_disp(tg, rw, 0);
    } else {
        set_group_bytes_disp(tg, rw, disp - trim);
    }
    trim
}

fn trim_iops(tg: *mut ThrotlGroup, rw: usize, elapsed: c_ulong) -> c_int {
    let limit = effective_iops_limit(tg.cast_const(), rw);
    if limit == U32_MAX {
        return 0;
    }
    let mut trim = calculate_io_allowed(limit, elapsed) as c_int;
    let disp = group_io_disp(tg, rw);
    if trim <= 0 || disp < trim {
        trim = disp;
        set_group_io_disp(tg, rw, 0);
    } else {
        set_group_io_disp(tg, rw, disp - trim);
    }
    trim
}

fn trim_slice(tg: *mut ThrotlGroup, rw: usize) {
    let slice = slice_jiffies();
    bug_if(time_before(
        group_slice_end(tg, rw),
        group_slice_start(tg, rw),
    ));
    if throtl_slice_used(tg, rw) {
        return;
    }

    let now = jiffies_now();
    set_slice_end(tg, rw, now.wrapping_add(slice));
    let elapsed = rounddown(now.wrapping_sub(group_slice_start(tg, rw)), slice);
    if elapsed < slice.wrapping_mul(2) {
        return;
    }

    let elapsed = elapsed - slice;
    let bytes = trim_bps(tg, rw, elapsed);
    let ios = trim_iops(tg, rw, elapsed);
    if bytes == 0 && ios == 0 {
        return;
    }

    set_group_slice_start(tg, rw, group_slice_start(tg, rw).wrapping_add(elapsed));
    log_slice_trim(tg, rw == READ, elapsed, bytes, ios);
}

fn update_slice(tg: *mut ThrotlGroup, rw: usize) {
    let now = jiffies_now();
    if throtl_slice_used(tg, rw) && sq_queued(group_service_queue(tg), rw) == 0 {
        start_new_slice(tg, rw, true);
    } else {
        extend_slice(tg, rw, now.wrapping_add(slice_jiffies()));
    }
}

fn within_iops_limit(tg: *mut ThrotlGroup, bio: *mut Bio, limit: c_uint) -> c_ulong {
    let rw = bio_rw(bio) as usize;
    let elapsed = jiffies_now().wrapping_sub(group_slice_start(tg, rw));
    let rounded = roundup(elapsed.wrapping_add(1), slice_jiffies());
    let allowed = calculate_io_allowed(limit, rounded) as c_int;
    let disp = group_io_disp(tg, rw);
    if allowed > 0 && disp.wrapping_add(1) <= allowed {
        return 0;
    }

    let wait = rounded.wrapping_sub(elapsed);
    let minimum = (bindings::HZ as c_ulong) / limit as c_ulong + 1;
    wait.max(minimum)
}

fn within_bps_limit(tg: *mut ThrotlGroup, bio: *mut Bio, limit: u64) -> c_ulong {
    let rw = bio_rw(bio) as usize;
    let now = jiffies_now();
    let elapsed = now.wrapping_sub(group_slice_start(tg, rw));
    let rounded = if elapsed == 0 {
        roundup(slice_jiffies(), slice_jiffies())
    } else {
        roundup(elapsed, slice_jiffies())
    };
    let allowed = calculate_bytes_allowed(limit, rounded) as i64;
    let size = i64::from(bio_data_size(bio));
    let disp = group_bytes_disp(tg, rw);
    if (allowed > 0 && disp.wrapping_add(size) <= allowed) || allowed < 0 {
        return 0;
    }

    let extra = disp.wrapping_add(size).wrapping_sub(allowed) as u64;
    let mut wait = extra.wrapping_mul(u64::from(bindings::HZ)) / limit;
    if wait == 0 {
        wait = 1;
    }
    wait.wrapping_add(rounded.wrapping_sub(elapsed) as u64) as c_ulong
}

fn charge_bps_bio(tg: *mut ThrotlGroup, bio: *mut Bio) {
    if !bio_test_bps(bio) && !bio_test_tg_bps(bio) {
        bio_set_tg_bps(bio);
        let rw = bio_rw(bio) as usize;
        let size = i64::from(bio_data_size(bio));
        let disp = group_bytes_disp(tg, rw);
        set_group_bytes_disp(tg, rw, disp.wrapping_add(size));
    }
}

fn charge_iops_bio(tg: *mut ThrotlGroup, bio: *mut Bio) {
    bio_clear_tg_bps(bio);
    let rw = bio_rw(bio) as usize;
    set_group_io_disp(tg, rw, group_io_disp(tg, rw).wrapping_add(1));
}

fn dispatch_bps_time(tg: *mut ThrotlGroup, bio: *mut Bio) -> c_ulong {
    let rw = bio_rw(bio) as usize;
    let limit = effective_bps_limit(tg.cast_const(), rw);
    if limit == U64_MAX
        || group_flags(tg) & TG_CANCELING != 0
        || bio_test_bps(bio)
        || bio_test_tg_bps(bio)
    {
        return 0;
    }

    update_slice(tg, rw);
    let wait = within_bps_limit(tg, bio, limit);
    extend_slice(tg, rw, jiffies_now().wrapping_add(wait));
    wait
}

fn dispatch_iops_time(tg: *mut ThrotlGroup, bio: *mut Bio) -> c_ulong {
    let rw = bio_rw(bio) as usize;
    let limit = effective_iops_limit(tg.cast_const(), rw);
    if limit == U32_MAX || group_flags(tg) & TG_CANCELING != 0 {
        return 0;
    }

    update_slice(tg, rw);
    let wait = within_iops_limit(tg, bio, limit);
    extend_slice(tg, rw, jiffies_now().wrapping_add(wait));
    wait
}

#[inline]
fn group_policy_data(tg: *mut ThrotlGroup) -> *mut PolicyData {
    // SAFETY: The policy data is the first member of every throttle group.
    unsafe { addr_of_mut!((*tg).pd) }
}

#[inline]
fn group_service_queue(tg: *mut ThrotlGroup) -> *mut ThrotlSq {
    // SAFETY: The caller supplies a live throttle group.
    unsafe { addr_of_mut!((*tg).service_queue) }
}

#[inline]
fn group_self_qnode(tg: *mut ThrotlGroup, rw: usize) -> *mut ThrotlQnode {
    // SAFETY: The caller supplies a live group and a valid direction.
    unsafe { addr_of_mut!((*tg).qnode_on_self[rw]) }
}

#[inline]
fn group_parent_qnode(tg: *mut ThrotlGroup, rw: usize) -> *mut ThrotlQnode {
    // SAFETY: The caller supplies a live group and a valid direction.
    unsafe { addr_of_mut!((*tg).qnode_on_parent[rw]) }
}

#[inline]
fn data_service_queue(td: *mut ThrotlData) -> *mut ThrotlSq {
    // SAFETY: The caller supplies live throttle data.
    unsafe { addr_of_mut!((*td).service_queue) }
}

#[inline]
fn sq_queued_head(sq: *mut ThrotlSq, rw: usize) -> *mut ListHead {
    // SAFETY: The caller supplies a live service queue and valid direction.
    unsafe { addr_of_mut!((*sq).queued[rw]) }
}

#[inline]
fn sq_nr_queued_bps(sq: *const ThrotlSq, rw: usize) -> c_uint {
    // SAFETY: The caller supplies a live service queue and valid direction.
    unsafe { (*sq).nr_queued_bps[rw] }
}

#[inline]
fn set_sq_nr_queued_bps(sq: *mut ThrotlSq, rw: usize, value: c_uint) {
    // SAFETY: The caller owns mutable access to a live service queue.
    unsafe { (*sq).nr_queued_bps[rw] = value };
}

#[inline]
fn sq_nr_queued_iops(sq: *const ThrotlSq, rw: usize) -> c_uint {
    // SAFETY: The caller supplies a live service queue and valid direction.
    unsafe { (*sq).nr_queued_iops[rw] }
}

#[inline]
fn set_sq_nr_queued_iops(sq: *mut ThrotlSq, rw: usize, value: c_uint) {
    // SAFETY: The caller owns mutable access to a live service queue.
    unsafe { (*sq).nr_queued_iops[rw] = value };
}

#[inline]
fn qnode_list(qn: *mut ThrotlQnode) -> *mut ListHead {
    // SAFETY: The caller supplies an initialized qnode.
    unsafe { addr_of_mut!((*qn).node) }
}

fn qnode_add_bio(bio: *mut Bio, qn: *mut ThrotlQnode, sq: *mut ThrotlSq) {
    let rw = bio_rw(bio) as usize;

    if bio_test_tg_bps(bio) || bio_test_bps(bio) {
        // SAFETY: The caller supplies live qnode and service-queue storage.
        unsafe {
            bio_list_add(addr_of_mut!((*qn).bios_iops), bio);
        }
        let count = sq_nr_queued_iops(sq, rw);
        set_sq_nr_queued_iops(sq, rw, count.wrapping_add(1));
    } else {
        // SAFETY: The caller supplies live qnode and service-queue storage.
        unsafe {
            bio_list_add(addr_of_mut!((*qn).bios_bps), bio);
        }
        let count = sq_nr_queued_bps(sq, rw);
        set_sq_nr_queued_bps(sq, rw, count.wrapping_add(1));
    }

    if list_empty(qnode_list(qn)) {
        list_add_tail_qnode(sq_queued_head(sq, rw), qn);
        blkg_get_tg(qnode_tg(qn));
    }
}

fn throtl_peek_queued(queued: *const ListHead) -> *mut Bio {
    if list_empty(queued) {
        return null_mut();
    }

    let qn = list_first_qnode(queued);
    // SAFETY: A queued qnode owns both initialized bio lists.
    let mut bio = bio_list_peek(unsafe { addr_of_mut!((*qn).bios_iops) });
    if bio.is_null() {
        // SAFETY: A queued qnode owns both initialized bio lists.
        bio = bio_list_peek(unsafe { addr_of_mut!((*qn).bios_bps) });
    }
    warn_once(bio.is_null());
    bio
}

struct PoppedBio {
    bio: *mut Bio,
    tg_to_put: *mut ThrotlGroup,
}

fn throtl_pop_queued(sq: *mut ThrotlSq, rw: usize, defer_put: bool) -> Option<PoppedBio> {
    let queued = sq_queued_head(sq, rw);
    if list_empty(queued) {
        return None;
    }

    let qn = list_first_qnode(queued);
    // SAFETY: A queued qnode owns both initialized bio lists.
    let mut bio = bio_list_pop(unsafe { addr_of_mut!((*qn).bios_iops) });
    if !bio.is_null() {
        let count = sq_nr_queued_iops(sq, rw);
        set_sq_nr_queued_iops(sq, rw, count.wrapping_sub(1));
    } else {
        // SAFETY: A queued qnode owns both initialized bio lists.
        bio = bio_list_pop(unsafe { addr_of_mut!((*qn).bios_bps) });
        if !bio.is_null() {
            let count = sq_nr_queued_bps(sq, rw);
            set_sq_nr_queued_bps(sq, rw, count.wrapping_sub(1));
        }
    }
    warn_once(bio.is_null());

    let mut tg_to_put = null_mut();
    // SAFETY: The qnode and its bio lists are live under the caller's lock.
    let empty_iops = bio_list_empty(unsafe { addr_of!((*qn).bios_iops) });
    // SAFETY: The qnode and its bio lists are live under the caller's lock.
    let empty_bps = bio_list_empty(unsafe { addr_of!((*qn).bios_bps) });
    if empty_iops && empty_bps {
        list_del_init_qnode(qn);
        if defer_put {
            tg_to_put = qnode_tg(qn);
        } else {
            blkg_put_tg(qnode_tg(qn));
        }
    } else {
        list_move_tail_qnode(qn, queued);
    }

    if bio.is_null() {
        None
    } else {
        Some(PoppedBio { bio, tg_to_put })
    }
}

fn update_min_dispatch_time(parent_sq: *mut ThrotlSq) {
    let tg = rb_first_tg(parent_sq);
    if tg.is_null() {
        return;
    }
    set_sq_first_pending(parent_sq, group_disptime(tg));
}

fn enqueue_group(tg: *mut ThrotlGroup) {
    if group_flags(tg) & TG_PENDING != 0 {
        return;
    }

    let sq = group_service_queue(tg);
    let parent_sq = sq_parent(sq);
    rb_insert_pending(tg, parent_sq);
    set_group_flags(tg, group_flags(tg) | TG_PENDING);
    let count = sq_nr_pending(parent_sq);
    set_sq_nr_pending(parent_sq, count.wrapping_add(1));
}

fn dequeue_group(tg: *mut ThrotlGroup) {
    if group_flags(tg) & TG_PENDING == 0 {
        return;
    }

    let sq = group_service_queue(tg);
    let parent_sq = sq_parent(sq);
    rb_erase_pending(tg, parent_sq);
    let count = sq_nr_pending(parent_sq);
    set_sq_nr_pending(parent_sq, count.wrapping_sub(1));
    set_group_flags(tg, group_flags(tg) & !TG_PENDING);
}

fn schedule_pending_timer(sq: *mut ThrotlSq, expires: c_ulong) {
    let now = jiffies_now();
    let max_expire = now.wrapping_add(slice_jiffies().wrapping_mul(8));
    let expires = if time_after(expires, max_expire) {
        max_expire
    } else {
        expires
    };
    mod_pending_timer(sq, expires);
    log_schedule_timer(sq, expires);
}

fn schedule_next_dispatch(sq: *mut ThrotlSq, force: bool) -> bool {
    if sq_nr_pending(sq) == 0 {
        return true;
    }

    update_min_dispatch_time(sq);
    if force || time_after(sq_first_pending(sq), jiffies_now()) {
        schedule_pending_timer(sq, sq_first_pending(sq));
        true
    } else {
        false
    }
}

fn update_carryover_direction(tg: *mut ThrotlGroup, rw: usize, bytes: &mut i64, ios: &mut c_int) {
    let elapsed = jiffies_now().wrapping_sub(group_slice_start(tg, rw));
    let bps_limit = effective_bps_limit(tg.cast_const(), rw);
    let iops_limit = effective_iops_limit(tg.cast_const(), rw);
    let sq = group_service_queue(tg);

    if sq_queued(sq, rw) == 0 {
        set_group_bytes_disp(tg, rw, 0);
        set_group_io_disp(tg, rw, 0);
        return;
    }

    if bps_limit != U64_MAX {
        let allowed = calculate_bytes_allowed(bps_limit, elapsed) as i64;
        if allowed > 0 {
            *bytes = allowed.wrapping_sub(group_bytes_disp(tg, rw));
        }
    }
    if iops_limit != U32_MAX {
        let allowed = calculate_io_allowed(iops_limit, elapsed) as c_int;
        if allowed > 0 {
            *ios = allowed.wrapping_sub(group_io_disp(tg, rw));
        }
    }

    set_group_bytes_disp(tg, rw, bytes.wrapping_neg());
    set_group_io_disp(tg, rw, ios.wrapping_neg());
}

fn update_carryover(tg: *mut ThrotlGroup) {
    let mut bytes = [0_i64; 2];
    let mut ios = [0_i32; 2];

    update_carryover_direction(tg, READ, &mut bytes[READ], &mut ios[READ]);
    update_carryover_direction(tg, WRITE, &mut bytes[WRITE], &mut ios[WRITE]);
    log_carryover(tg, bytes[READ], bytes[WRITE], ios[READ], ios[WRITE]);
}

fn dispatch_time(tg: *mut ThrotlGroup, bio: *mut Bio) -> c_ulong {
    let rw = bio_rw(bio) as usize;
    let sq = group_service_queue(tg);
    let queued = sq_queued_head(sq, rw);
    let first = throtl_peek_queued(queued);
    bug_if(sq_queued(sq, rw) != 0 && bio != first);

    let wait = dispatch_bps_time(tg, bio);
    if wait != 0 {
        return wait;
    }

    charge_bps_bio(tg, bio);
    dispatch_iops_time(tg, bio)
}

fn add_bio_to_group(bio: *mut Bio, qn: *mut ThrotlQnode, tg: *mut ThrotlGroup) {
    let rw = bio_rw(bio) as usize;
    let sq = group_service_queue(tg);
    let qn = if qn.is_null() {
        group_self_qnode(tg, rw)
    } else {
        qn
    };

    if sq_queued(sq, rw) == 0 {
        set_group_flags(tg, group_flags(tg) | TG_WAS_EMPTY);
    }

    qnode_add_bio(bio, qn, sq);

    if bio_test_bps(bio) && bio == throtl_peek_queued(sq_queued_head(sq, rw)) {
        set_group_flags(tg, group_flags(tg) | TG_IOPS_WAS_EMPTY);
    }
    enqueue_group(tg);
}

fn update_disptime(tg: *mut ThrotlGroup) {
    let sq = group_service_queue(tg);
    let mut read_wait = c_ulong::MAX;
    let mut write_wait = c_ulong::MAX;

    let read_bio = throtl_peek_queued(sq_queued_head(sq, READ));
    if !read_bio.is_null() {
        read_wait = dispatch_time(tg, read_bio);
    }
    let write_bio = throtl_peek_queued(sq_queued_head(sq, WRITE));
    if !write_bio.is_null() {
        write_wait = dispatch_time(tg, write_bio);
    }

    let parent_sq = sq_parent(sq);
    rb_erase_pending(tg, parent_sq);
    set_group_disptime(tg, jiffies_now().wrapping_add(read_wait.min(write_wait)));
    rb_insert_pending(tg, parent_sq);
    set_group_flags(tg, group_flags(tg) & !(TG_WAS_EMPTY | TG_IOPS_WAS_EMPTY));
}

fn start_parent_slice_with_credit(
    child_tg: *mut ThrotlGroup,
    parent_tg: *mut ThrotlGroup,
    rw: usize,
) {
    if throtl_slice_used(parent_tg, rw) {
        start_new_slice_with_credit(parent_tg, rw, group_slice_start(child_tg, rw));
    }
}

fn dispatch_one_bio(tg: *mut ThrotlGroup, rw: usize) {
    let sq = group_service_queue(tg);
    let parent_sq = sq_parent(sq);
    let parent_tg = sq_to_tg(parent_sq);
    let popped = match throtl_pop_queued(sq, rw, true) {
        Some(popped) => popped,
        None => return,
    };

    let bio = popped.bio;
    charge_iops_bio(tg, bio);

    if !parent_tg.is_null() {
        add_bio_to_group(bio, group_parent_qnode(tg, rw), parent_tg);
        start_parent_slice_with_credit(tg, parent_tg, rw);
    } else {
        bio_set_bps(bio);
        qnode_add_bio(bio, group_parent_qnode(tg, rw), parent_sq);
        let td = group_td(tg);
        bug_if(data_nr_queued(td, rw) == 0);
        let count = data_nr_queued(td, rw);
        set_data_nr_queued(td, rw, count.wrapping_sub(1));
    }

    trim_slice(tg, rw);
    if !popped.tg_to_put.is_null() {
        blkg_put_tg(popped.tg_to_put);
    }
}

fn dispatch_group(tg: *mut ThrotlGroup) -> c_int {
    let sq = group_service_queue(tg);
    let max_reads = THROTL_GRP_QUANTUM * 3 / 4;
    let max_writes = THROTL_GRP_QUANTUM - max_reads;
    let mut reads = 0;
    let mut writes = 0;

    loop {
        let bio = throtl_peek_queued(sq_queued_head(sq, READ));
        if bio.is_null() || dispatch_time(tg, bio) != 0 {
            break;
        }
        dispatch_one_bio(tg, READ);
        reads += 1;
        if reads >= max_reads {
            break;
        }
    }

    loop {
        let bio = throtl_peek_queued(sq_queued_head(sq, WRITE));
        if bio.is_null() || dispatch_time(tg, bio) != 0 {
            break;
        }
        dispatch_one_bio(tg, WRITE);
        writes += 1;
        if writes >= max_writes {
            break;
        }
    }

    (reads + writes) as c_int
}

fn select_dispatch(parent_sq: *mut ThrotlSq) -> c_int {
    let mut dispatched = 0_u32;

    loop {
        if sq_nr_pending(parent_sq) == 0 {
            break;
        }
        let tg = rb_first_tg(parent_sq);
        if tg.is_null() || time_before(jiffies_now(), group_disptime(tg)) {
            break;
        }

        dispatched += dispatch_group(tg) as u32;
        let sq = group_service_queue(tg);
        if sq_queued(sq, READ) != 0 || sq_queued(sq, WRITE) != 0 {
            update_disptime(tg);
        } else {
            dequeue_group(tg);
        }
        if dispatched >= THROTL_QUANTUM {
            break;
        }
    }

    dispatched as c_int
}

fn update_has_rules(tg: *mut ThrotlGroup) {
    let sq = group_service_queue(tg);
    let parent_tg = sq_to_tg(sq_parent(sq));
    for rw in 0..2 {
        let parent_iops = !parent_tg.is_null() && group_has_rules(parent_tg, rw, false);
        let parent_bps = !parent_tg.is_null() && group_has_rules(parent_tg, rw, true);
        set_group_has_rules(
            tg,
            rw,
            false,
            parent_iops || effective_iops_limit(tg.cast_const(), rw) != U32_MAX,
        );
        set_group_has_rules(
            tg,
            rw,
            true,
            parent_bps || effective_bps_limit(tg.cast_const(), rw) != U64_MAX,
        );
    }
}

/// Refreshes inherited rule flags during a retained subtree walk.
///
/// # Safety
///
/// `tg` must reference a live throttle group during the walk.
unsafe extern "C" fn update_has_rules_callback(tg: *mut ThrotlGroup, _private: *mut c_void) {
    update_has_rules(tg);
}

fn config_updated(tg: *mut ThrotlGroup, global: bool) {
    log_limit_change(tg);
    rcu_read_lock();
    let td = group_td(tg);
    let root = if global {
        queue_root_blkg(data_queue(td))
    } else {
        tg_to_blkg(tg)
    };
    for_each_descendant_pre(root, Some(update_has_rules_callback), null_mut());
    rcu_read_unlock();

    start_new_slice(tg, READ, false);
    start_new_slice(tg, WRITE, false);

    if group_flags(tg) & TG_PENDING != 0 {
        update_disptime(tg);
        let sq = group_service_queue(tg);
        schedule_next_dispatch(sq_parent(sq), true);
    }
}

fn flush_bios(tg: *mut ThrotlGroup) {
    if group_flags(tg) & TG_CANCELING != 0 {
        return;
    }

    set_group_flags(tg, group_flags(tg) | TG_CANCELING);
    if group_flags(tg) & TG_PENDING == 0 {
        return;
    }

    update_disptime(tg);
    let sq = group_service_queue(tg);
    schedule_next_dispatch(sq_parent(sq), true);
}

fn cancel_writeback_bios(tg: *mut ThrotlGroup, cancel_bios: *mut [BioList; 2]) {
    if group_flags(tg) & TG_CANCELING != 0 {
        return;
    }

    set_group_flags(tg, group_flags(tg) | TG_CANCELING);
    let sq = group_service_queue(tg);
    let td = sq_to_td(sq);

    for rw in 0..2 {
        let mut nr_bios = 0_u32;
        while !list_empty(sq_queued_head(sq, rw)) {
            let qn = list_first_qnode(sq_queued_head(sq, rw));
            loop {
                // SAFETY: The live qnode owns this initialized IOPS bio list.
                let bio = unsafe { bio_list_pop(addr_of_mut!((*qn).bios_iops)) };
                if bio.is_null() {
                    break;
                }
                let count = sq_nr_queued_iops(sq, rw);
                set_sq_nr_queued_iops(sq, rw, count.wrapping_sub(1));
                // SAFETY: The caller initialized both cancellation lists.
                unsafe {
                    bio_list_add(addr_of_mut!((*cancel_bios)[rw]), bio);
                }
                nr_bios += 1;
            }
            loop {
                // SAFETY: The live qnode owns this initialized BPS bio list.
                let bio = unsafe { bio_list_pop(addr_of_mut!((*qn).bios_bps)) };
                if bio.is_null() {
                    break;
                }
                let count = sq_nr_queued_bps(sq, rw);
                set_sq_nr_queued_bps(sq, rw, count.wrapping_sub(1));
                // SAFETY: The caller initialized both cancellation lists.
                unsafe {
                    bio_list_add(addr_of_mut!((*cancel_bios)[rw]), bio);
                }
                nr_bios += 1;
            }
            list_del_init_qnode(qn);
            blkg_put_tg(qnode_tg(qn));
        }
        let count = data_nr_queued(td, rw);
        set_data_nr_queued(td, rw, count.wrapping_sub(nr_bios));
    }
    dequeue_group(tg);
}

/// Collects queued bios for final cancellation.
///
/// # Safety
///
/// `tg` must reference a live throttle group and `private` must reference two
/// initialized cancellation lists.
unsafe extern "C" fn cancel_writeback_callback(tg: *mut ThrotlGroup, private: *mut c_void) {
    cancel_writeback_bios(tg, private.cast::<[BioList; 2]>());
}

fn within_limit(tg: *mut ThrotlGroup, bio: *mut Bio, rw: usize) -> bool {
    let sq = group_service_queue(tg);
    if bio_test_bps(bio) {
        return sq_nr_queued_iops(sq, rw) == 0 && dispatch_iops_time(tg, bio) == 0;
    }

    if sq_queued(sq, rw) != 0 {
        if sq_nr_queued_bps(sq, rw) == 0 && dispatch_bps_time(tg, bio) == 0 {
            charge_bps_bio(tg, bio);
        }
        return false;
    }

    dispatch_time(tg, bio) == 0
}

fn admit_bio(bio: *mut Bio) -> bool {
    let q = bio_queue(bio.cast_const());
    // SAFETY: A submitted bio carries its block-cgroup association.
    let blkg = unsafe { (*bio).bi_blkg };
    let mut tg = blkg_to_tg(blkg);
    let rw = bio_rw(bio) as usize;
    let mut throttled = false;
    let td = group_td(tg);
    let mut qn = null_mut();

    rcu_read_lock();
    spin_lock_irq(q);
    let mut sq = group_service_queue(tg);

    loop {
        if within_limit(tg, bio, rw) {
            charge_iops_bio(tg, bio);
            trim_slice(tg, rw);
        } else if bio_issue_as_root(bio) {
            charge_bps_bio(tg, bio);
            charge_iops_bio(tg, bio);
        } else {
            break;
        }

        qn = group_parent_qnode(tg, rw);
        sq = sq_parent(sq);
        tg = sq_to_tg(sq);
        if tg.is_null() {
            bio_set_bps(bio);
            spin_unlock_irq(q);
            rcu_read_unlock();
            return throttled;
        }
    }

    log_bio_limited(sq, tg, rw == WRITE, bio);
    let count = data_nr_queued(td, rw);
    set_data_nr_queued(td, rw, count.wrapping_add(1));
    add_bio_to_group(bio, qn, tg);
    throttled = true;

    if group_flags(tg) & (TG_WAS_EMPTY | TG_IOPS_WAS_EMPTY) != 0 {
        update_disptime(tg);
        let sq = group_service_queue(tg);
        schedule_next_dispatch(sq_parent(sq), true);
    }

    spin_unlock_irq(q);
    rcu_read_unlock();
    throttled
}

/// Allocates and initializes one throttle-group policy object.
///
/// # Safety
///
/// `disk` and `blkcg` must reference live block-cgroup policy state.
#[export]
unsafe extern "C" fn throtl_pd_alloc(
    disk: *mut Disk,
    _blkcg: *mut Blkcg,
    gfp: c_uint,
) -> *mut PolicyData {
    if check_stage(Stage::PdAlloc) {
        return null_mut();
    }

    // SAFETY: The caller supplies a live gendisk.
    let tg = alloc_group(gfp, unsafe { (*disk).node_id });
    if tg.is_null() {
        return null_mut();
    }

    // SAFETY: The newly allocated group contains uninitialized stats.
    if rwstat_init(unsafe { addr_of_mut!((*tg).stat_bytes) }, gfp) != 0 {
        free_group(tg);
        return null_mut();
    }
    // SAFETY: The newly allocated group contains uninitialized stats.
    if rwstat_init(unsafe { addr_of_mut!((*tg).stat_ios) }, gfp) != 0 {
        // SAFETY: The first statistic was initialized successfully.
        rwstat_exit(unsafe { addr_of_mut!((*tg).stat_bytes) });
        free_group(tg);
        return null_mut();
    }

    init_service_queue(group_service_queue(tg), Some(throtl_pending_timer_fn));
    for rw in 0..2 {
        init_qnode(group_self_qnode(tg, rw), tg);
        init_qnode(group_parent_qnode(tg, rw), tg);
    }
    rb_clear_node(tg);
    set_group_bps(tg, READ, U64_MAX);
    set_group_bps(tg, WRITE, U64_MAX);
    set_group_iops(tg, READ, U32_MAX);
    set_group_iops(tg, WRITE, U32_MAX);

    // SAFETY: Policy data is the first member of the allocated group.
    unsafe { addr_of_mut!((*tg).pd) }
}

/// Initializes one throttle-group policy object.
///
/// # Safety
///
/// `pd` must point to a live policy object allocated by `throtl_pd_alloc`.
#[export]
unsafe extern "C" fn throtl_pd_init(pd: *mut PolicyData) {
    if check_stage(Stage::PdInit) {
        return;
    }

    let tg = pd_to_tg(pd);
    let blkg = tg_to_blkg(tg);
    // SAFETY: A live group belongs to a request queue with throttle data.
    let td = unsafe { (*(*blkg).q).td };
    let sq = group_service_queue(tg);
    let parent = parent_service_queue(blkg);
    let parent_sq = if parent.is_null() {
        data_service_queue(td)
    } else {
        parent
    };
    // SAFETY: The caller owns mutable initialization of the live service queue.
    unsafe {
        (*sq).parent_sq = parent_sq;
        (*tg).td = td;
    }
}

/// Refreshes inherited rule flags when a throttle group comes online.
///
/// # Safety
///
/// `pd` must point to a live online throttle-group policy object.
#[export]
unsafe extern "C" fn throtl_pd_online(pd: *mut PolicyData) {
    if check_stage(Stage::PdOnline) {
        return;
    }
    update_has_rules(pd_to_tg(pd));
}

/// Starts draining queued bios when a throttle group goes offline.
///
/// # Safety
///
/// `pd` must point to a live throttle-group policy object.
#[export]
unsafe extern "C" fn throtl_pd_offline(pd: *mut PolicyData) {
    if check_stage(Stage::PdOffline) {
        return;
    }
    flush_bios(pd_to_tg(pd));
}

/// Releases throttle-group statistics after the policy RCU grace period.
///
/// # Safety
///
/// `rcu` must be the release callback queued from a live throttle group.
#[export]
unsafe extern "C" fn tg_release(rcu: *mut RcuHead) {
    let tg = rcu_to_tg(rcu);
    // SAFETY: Both aggregated statistics were initialized by policy allocation.
    rwstat_exit(unsafe { addr_of_mut!((*tg).stat_bytes) });
    // SAFETY: Both aggregated statistics were initialized by policy allocation.
    rwstat_exit(unsafe { addr_of_mut!((*tg).stat_ios) });
    free_group(tg);
}

/// Stops the group timer and schedules its final RCU release.
///
/// # Safety
///
/// `pd` must point to a live throttle-group policy object.
#[export]
unsafe extern "C" fn throtl_pd_free(pd: *mut PolicyData) {
    if check_stage(Stage::PdFree) {
        return;
    }

    let tg = pd_to_tg(pd);
    delete_pending_timer(group_service_queue(tg));
    call_rcu(group_policy_data(tg), Some(tg_release));
}

/// Advances carryover accounting after a live throttle-limit change.
///
/// # Safety
///
/// `tg` must point to a live throttle group under the queue lock.
#[export]
unsafe extern "C" fn tg_update_carryover(tg: *mut ThrotlGroup) {
    if check_stage(Stage::Carryover) {
        return;
    }
    update_carryover(tg);
}

/// Applies a throttle-limit change to a live group and its subtree.
///
/// # Safety
///
/// `tg` must point to a live throttle group under the queue lock.
#[export]
unsafe extern "C" fn tg_conf_updated(tg: *mut ThrotlGroup, global: bool) {
    if check_stage(Stage::ConfUpdate) {
        return;
    }
    config_updated(tg, global);
}

/// Allocates and activates throttle state for a gendisk.
///
/// # Safety
///
/// `disk` must reference a live gendisk with an initialized request queue.
#[export]
unsafe extern "C" fn blk_throtl_init(disk: *mut Disk) -> c_int {
    if check_stage(Stage::QueueInit) {
        return ENOMEM;
    }

    // SAFETY: The caller supplies a live gendisk.
    let q = unsafe { (*disk).queue };
    // SAFETY: The live request queue identifies its NUMA node.
    let td = alloc_data(unsafe { (*q).node });
    if td.is_null() {
        return ENOMEM;
    }

    init_dispatch_work(td);
    init_service_queue(data_service_queue(td), Some(throtl_pending_timer_fn));
    let memflags = freeze_queue(q);
    quiesce_queue(q);
    set_queue_td(q, td);
    set_data_queue(td, q);
    let ret = activate_policy(disk);
    if ret != 0 {
        set_queue_td(q, null_mut());
        free_data(td);
    }
    unquiesce_queue(q);
    unfreeze_queue(q, memflags);
    ret
}

/// Dispatches ready child bios and propagates pending timer progress.
///
/// # Safety
///
/// `timer` must be a pending-timer embedded in a live service queue.
#[export]
unsafe extern "C" fn throtl_pending_timer_fn(timer: *mut Timer) {
    if check_stage(Stage::PendingTimer) {
        return;
    }

    let mut sq = timer_to_sq(timer);
    let mut tg = sq_to_tg(sq);
    let td = sq_to_td(sq);
    let q = if tg.is_null() {
        data_queue(td)
    } else {
        group_queue(tg)
    };

    spin_lock_irq(q);
    if queue_root_blkg(q).is_null() {
        spin_unlock_irq(q);
        return;
    }

    'again: loop {
        let parent_sq = sq_parent(sq);
        let mut dispatched = false;

        loop {
            log_dispatch(sq);
            let ret = select_dispatch(sq);
            if ret != 0 {
                log_dispatched(sq, ret);
                dispatched = true;
            }
            if schedule_next_dispatch(sq, false) {
                break;
            }
            spin_unlock_irq(q);
            cpu_relax();
            spin_lock_irq(q);
        }

        if !dispatched {
            break;
        }

        if !parent_sq.is_null() {
            if group_flags(tg) & (TG_WAS_EMPTY | TG_IOPS_WAS_EMPTY) != 0 {
                update_disptime(tg);
                if !schedule_next_dispatch(parent_sq, false) {
                    sq = parent_sq;
                    tg = sq_to_tg(sq);
                    continue 'again;
                }
            }
        } else {
            queue_dispatch_work(td);
        }
        break;
    }

    spin_unlock_irq(q);
}

/// Submits bios that reached the top-level throttle service queue.
///
/// # Safety
///
/// `work` must be dispatch work embedded in live throttle data.
#[export]
unsafe extern "C" fn blk_throtl_dispatch_work_fn(work: *mut Work) {
    if check_stage(Stage::DispatchWork) {
        return;
    }

    let td = work_to_td(work);
    let td_sq = data_service_queue(td);
    let q = data_queue(td);
    let mut bio_list_on_stack = MaybeUninit::<BioList>::uninit();
    let bio_list_ptr = bio_list_on_stack.as_mut_ptr();
    bio_list_init(bio_list_ptr);

    spin_lock_irq(q);
    for rw in 0..2 {
        while let Some(popped) = throtl_pop_queued(td_sq, rw, false) {
            bio_list_add(bio_list_ptr, popped.bio);
        }
    }
    spin_unlock_irq(q);

    if !bio_list_empty(bio_list_ptr) {
        let mut plug = MaybeUninit::<BlkPlug>::uninit();
        let plug_ptr = plug.as_mut_ptr();
        plug_start(plug_ptr);
        loop {
            let bio = bio_list_pop(bio_list_ptr);
            if bio.is_null() {
                break;
            }
            submit_bio(bio);
        }
        plug_finish(plug_ptr);
    }
}

/// Cancels every throttled bio associated with a gendisk.
///
/// # Safety
///
/// `disk` must reference a live gendisk.
#[export]
unsafe extern "C" fn blk_throtl_cancel_bios(disk: *mut Disk) {
    if check_stage(Stage::CancelBios) {
        return;
    }

    // SAFETY: The caller supplies a live gendisk.
    let q = unsafe { (*disk).queue };
    if !throtl_activated(q) {
        return;
    }

    let mut cancel_bios = MaybeUninit::<[BioList; 2]>::uninit();
    let cancel_ptr = cancel_bios.as_mut_ptr();
    for rw in 0..2 {
        // SAFETY: Each cancellation list is initialized before use.
        unsafe {
            bio_list_init(addr_of_mut!((*cancel_ptr)[rw]));
        }
    }

    spin_lock_irq(q);
    rcu_read_lock();
    for_each_descendant_post(
        queue_root_blkg(q),
        Some(cancel_writeback_callback),
        cancel_ptr.cast::<c_void>(),
    );
    rcu_read_unlock();
    spin_unlock_irq(q);

    for rw in 0..2 {
        loop {
            // SAFETY: Each cancellation list was initialized above.
            let bio = unsafe { bio_list_pop(addr_of_mut!((*cancel_ptr)[rw])) };
            if bio.is_null() {
                break;
            }
            bio_io_error(bio);
        }
    }
}

/// Admits one bio through the hierarchical throttle state machine.
///
/// # Safety
///
/// `bio` must reference a live submitted bio with block-cgroup state.
#[export]
unsafe extern "C" fn __blk_throtl_bio(bio: *mut Bio) -> bool {
    if check_stage(Stage::BioAdmit) {
        return false;
    }
    admit_bio(bio)
}

/// Stops throttle work and releases the queue's throttle data.
///
/// # Safety
///
/// `disk` must reference a live gendisk.
#[export]
unsafe extern "C" fn blk_throtl_exit(disk: *mut Disk) {
    if check_stage(Stage::QueueExit) {
        return;
    }

    // SAFETY: The caller supplies a live gendisk.
    let q = unsafe { (*disk).queue };
    let td = queue_td(q);
    if td.is_null() {
        return;
    }

    delete_pending_timer(data_service_queue(td));
    cancel_dispatch_work(td);
    free_data(td);
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
/// Resets throttle-state observation controls.
#[export]
extern "C" fn rust_block_throttle_state_test_reset() {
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

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
/// Enables or disables throttle-state trace capture.
#[export]
extern "C" fn rust_block_throttle_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Release);
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
/// Returns the observation count for one throttle-state stage.
#[export]
extern "C" fn rust_block_throttle_state_test_count(stage: c_uint) -> c_uint {
    if stage >= STAGE_COUNT as c_uint {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
/// Returns the number of consumed throttle-state failures.
#[export]
extern "C" fn rust_block_throttle_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
/// Requests one failure at a throttle-state stage.
#[export]
extern "C" fn rust_block_throttle_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
/// Returns the number of captured trace entries.
#[export]
extern "C" fn rust_block_throttle_state_test_trace_count() -> c_uint {
    core::cmp::min(TRACE_COUNT.load(Ordering::Acquire), TRACE_LIMIT as u32)
}

#[cfg(CONFIG_BLOCK_THROTTLE_STATE_KUNIT_TEST)]
/// Returns one captured throttle-state trace entry.
#[export]
extern "C" fn rust_block_throttle_state_test_trace_at(index: c_uint) -> c_uint {
    if index >= TRACE_LIMIT as c_uint {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
