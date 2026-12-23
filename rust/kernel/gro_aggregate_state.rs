// SPDX-License-Identifier: GPL-2.0-only

//! Native GRO comparison, aggregation, completion, and NAPI receive state.
//!
//! Rust owns packet-flow comparison, merge admission and accounting, bucket
//! and bitmask state, completion order, normal-receive batching, callback
//! selection, and NAPI reuse decisions.
//!
//! C retains packet and shared-info layouts, page and fragment storage, RCU,
//! packet copy and release primitives, offload registration, callback ABI,
//! hardware boundaries, and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use core::ffi::c_int;
use core::ptr;
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type EthHdr = bindings::ethhdr;
type GroNode = bindings::gro_node;
type GroResult = bindings::gro_result_t;
type ListHead = bindings::list_head;
type Napi = bindings::napi_struct;
type PacketOffload = bindings::packet_offload;
type Skb = bindings::sk_buff;

const GRO_HASH_BUCKETS: usize = bindings::GRO_HASH_BUCKETS as usize;
const MAX_GRO_SKBS: c_int = 8;
const MAX_SKB_FRAGS: u32 = bindings::MAX_SKB_FRAGS;
const GRO_LEGACY_MAX_SIZE: u32 = bindings::GRO_LEGACY_MAX_SIZE;
const IPPROTO_TCP_VALUE: u16 = bindings::IPPROTO_TCP as u16;
const SKB_GSO_DODGY_VALUE: u32 = bindings::SKB_GSO_DODGY as u32;

const GRO_MERGED: GroResult = bindings::gro_result_GRO_MERGED;
const GRO_MERGED_FREE: GroResult = bindings::gro_result_GRO_MERGED_FREE;
const GRO_HELD: GroResult = bindings::gro_result_GRO_HELD;
const GRO_NORMAL: GroResult = bindings::gro_result_GRO_NORMAL;
const GRO_CONSUMED: GroResult = bindings::gro_result_GRO_CONSUMED;

const NAPI_GRO_FREE: u8 = bindings::RUST_GRO_NAPI_FREE as u8;
const NAPI_GRO_FREE_STOLEN_HEAD: u8 = bindings::RUST_GRO_NAPI_FREE_STOLEN_HEAD as u8;

const CHECKSUM_UNNECESSARY_VALUE: u32 = bindings::CHECKSUM_UNNECESSARY;
const CHECKSUM_COMPLETE_VALUE: u32 = bindings::CHECKSUM_COMPLETE;

const ETOOMANYREFS_ERROR: c_int = -(bindings::ETOOMANYREFS as c_int);
const E2BIG_ERROR: c_int = -(bindings::E2BIG as c_int);
const ENOMEM_ERROR: c_int = -(bindings::ENOMEM as c_int);
const ENOENT_ERROR: c_int = -(bindings::ENOENT as c_int);

const ENTRY_INIT: u32 = bindings::RUST_GRO_TEST_ENTRY_INIT;
const ENTRY_CLEANUP: u32 = bindings::RUST_GRO_TEST_ENTRY_CLEANUP;
const ENTRY_SKB_RECEIVE: u32 = bindings::RUST_GRO_TEST_ENTRY_SKB_RECEIVE;
const ENTRY_SKB_RECEIVE_LIST: u32 = bindings::RUST_GRO_TEST_ENTRY_SKB_RECEIVE_LIST;
const ENTRY_COMPLETE: u32 = bindings::RUST_GRO_TEST_ENTRY_COMPLETE;
const ENTRY_FLUSH_CHAIN: u32 = bindings::RUST_GRO_TEST_ENTRY_FLUSH_CHAIN;
const ENTRY_FLUSH: u32 = bindings::RUST_GRO_TEST_ENTRY_FLUSH;
const ENTRY_LIST_PREPARE: u32 = bindings::RUST_GRO_TEST_ENTRY_LIST_PREPARE;
const ENTRY_TRY_PULL: u32 = bindings::RUST_GRO_TEST_ENTRY_TRY_PULL;
const ENTRY_FLUSH_OLDEST: u32 = bindings::RUST_GRO_TEST_ENTRY_FLUSH_OLDEST;
const ENTRY_DEV_RECEIVE: u32 = bindings::RUST_GRO_TEST_ENTRY_DEV_RECEIVE;
const ENTRY_FIND_RECEIVE: u32 = bindings::RUST_GRO_TEST_ENTRY_FIND_RECEIVE;
const ENTRY_FIND_COMPLETE: u32 = bindings::RUST_GRO_TEST_ENTRY_FIND_COMPLETE;
const ENTRY_SKB_FINISH: u32 = bindings::RUST_GRO_TEST_ENTRY_SKB_FINISH;
const ENTRY_RECEIVE_SKB: u32 = bindings::RUST_GRO_TEST_ENTRY_RECEIVE_SKB;
const ENTRY_NAPI_REUSE: u32 = bindings::RUST_GRO_TEST_ENTRY_NAPI_REUSE;
const ENTRY_FRAGS_FINISH: u32 = bindings::RUST_GRO_TEST_ENTRY_FRAGS_FINISH;
const ENTRY_FRAGS_SKB: u32 = bindings::RUST_GRO_TEST_ENTRY_FRAGS_SKB;
const ENTRY_GRO_FRAGS: u32 = bindings::RUST_GRO_TEST_ENTRY_GRO_FRAGS;

const STAGE_ENTRY: u32 = bindings::RUST_GRO_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_GRO_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_GRO_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_GRO_TEST_STAGE_COMPLETE;

const TRACE_ENTRY: u32 = bindings::RUST_GRO_TEST_TRACE_ENTRY;
const TRACE_INIT: u32 = bindings::RUST_GRO_TEST_TRACE_INIT;
const TRACE_INIT_DONE: u32 = bindings::RUST_GRO_TEST_TRACE_INIT_DONE;
const TRACE_CLEANUP: u32 = bindings::RUST_GRO_TEST_TRACE_CLEANUP;
const TRACE_CLEANUP_DONE: u32 = bindings::RUST_GRO_TEST_TRACE_CLEANUP_DONE;
const TRACE_MERGE: u32 = bindings::RUST_GRO_TEST_TRACE_MERGE;
const TRACE_MERGE_DONE: u32 = bindings::RUST_GRO_TEST_TRACE_MERGE_DONE;
const TRACE_PREPARE: u32 = bindings::RUST_GRO_TEST_TRACE_PREPARE;
const TRACE_DEV_RECEIVE: u32 = bindings::RUST_GRO_TEST_TRACE_DEV_RECEIVE;
const TRACE_COMPLETE: u32 = bindings::RUST_GRO_TEST_TRACE_COMPLETE;
const TRACE_FINISH: u32 = bindings::RUST_GRO_TEST_TRACE_FINISH;
const TRACE_FLUSH: u32 = bindings::RUST_GRO_TEST_TRACE_FLUSH;

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_GRO_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_GRO_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: get_current() returns the current task without taking a reference.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
fn fail_point(entry: u32, stage: u32) -> bool {
    if !capture_matches()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry
        || FAIL_STAGE
            .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST))]
fn fail_point(_entry: u32, _stage: u32) -> bool {
    false
}

fn rollback(entry: u32) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: u32) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: u32) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: u32) {
    record(entry, STAGE_COMPLETE);
}

unsafe fn gro_normal_one(gro: *mut GroNode, skb: *mut Skb, segs: c_int) {
    // SAFETY: The caller owns the packet and the GRO normal receive list.
    unsafe { bindings::rust_helper_gro_rx_add_tail(gro, skb) };
    // SAFETY: The caller owns the GRO node and supplies a live packet count.
    unsafe {
        (*gro).rx_count += segs as u32;
        if (*gro).rx_count >= bindings::rust_helper_gro_normal_batch() {
            bindings::rust_helper_gro_rx_deliver(gro);
            bindings::rust_helper_gro_list_init(ptr::addr_of_mut!((*gro).rx_list));
            (*gro).rx_count = 0;
        }
    }
}

unsafe fn list_head_ptr(gro: *mut GroNode, index: usize) -> *mut ListHead {
    // SAFETY: Callers restrict index to the eight GRO hash buckets.
    unsafe { ptr::addr_of_mut!((*gro).hash[index].list) }
}

/// Initializes one GRO aggregate state node.
///
/// # Safety
///
/// `gro` must point to writable storage that is not concurrently active.
#[export]
unsafe extern "C" fn gro_init(gro: *mut GroNode) {
    if !admit(ENTRY_INIT) || !progress(ENTRY_INIT) {
        return;
    }

    trace(TRACE_INIT);
    for index in 0..GRO_HASH_BUCKETS {
        // SAFETY: The caller supplies writable GRO storage.
        unsafe {
            bindings::rust_helper_gro_list_init(list_head_ptr(gro, index));
            (*gro).hash[index].count = 0;
        }
    }
    // SAFETY: The caller supplies writable GRO storage.
    unsafe {
        (*gro).bitmask = 0;
        (*gro).cached_napi_id = 0;
        bindings::rust_helper_gro_list_init(ptr::addr_of_mut!((*gro).rx_list));
        (*gro).rx_count = 0;
    }
    trace(TRACE_INIT_DONE);
    complete(ENTRY_INIT);
}

/// Releases all packets retained by one GRO aggregate state node.
///
/// # Safety
///
/// `gro` must be inactive and own every packet on its lists.
#[export]
unsafe extern "C" fn gro_cleanup(gro: *mut GroNode) {
    if !admit(ENTRY_CLEANUP) || !progress(ENTRY_CLEANUP) {
        return;
    }

    trace(TRACE_CLEANUP);
    for index in 0..GRO_HASH_BUCKETS {
        // SAFETY: The caller owns the inactive GRO node and its packets.
        unsafe {
            let head = list_head_ptr(gro, index);
            let mut skb = bindings::rust_helper_gro_list_first(head);
            while !skb.is_null() {
                let next = bindings::rust_helper_gro_list_next(head, skb);
                bindings::rust_helper_gro_skb_free(skb);
                skb = next;
            }
            (*gro).hash[index].count = 0;
        }
    }

    // SAFETY: The caller owns the inactive GRO node and its normal packets.
    unsafe {
        (*gro).bitmask = 0;
        (*gro).cached_napi_id = 0;
        let head = ptr::addr_of_mut!((*gro).rx_list);
        let mut skb = bindings::rust_helper_gro_list_first(head);
        while !skb.is_null() {
            let next = bindings::rust_helper_gro_list_next(head, skb);
            bindings::rust_helper_gro_skb_free(skb);
            skb = next;
        }
        (*gro).rx_count = 0;
    }
    trace(TRACE_CLEANUP_DONE);
    complete(ENTRY_CLEANUP);
}

/// Merges one packet into an existing aggregated packet.
///
/// # Safety
///
/// Both packets must be live and owned by the GRO receive path.
#[export]
unsafe extern "C" fn skb_gro_receive(p: *mut Skb, skb: *mut Skb) -> c_int {
    if !admit(ENTRY_SKB_RECEIVE) {
        return ENOMEM_ERROR;
    }
    if !progress(ENTRY_SKB_RECEIVE) {
        return ENOMEM_ERROR;
    }

    trace(TRACE_MERGE);
    // SAFETY: The caller supplies two live packets in GRO layout.
    unsafe {
        let offset = bindings::rust_helper_gro_offset(skb);
        let headlen = bindings::rust_helper_gro_skb_headlen(skb);
        let len = bindings::rust_helper_gro_len(skb);
        let sum = bindings::rust_helper_gro_skb_len(p).wrapping_add(len);

        if bindings::rust_helper_gro_skb_pp_recycle(p)
            != bindings::rust_helper_gro_skb_pp_recycle(skb)
        {
            rollback(ENTRY_SKB_RECEIVE);
            return ETOOMANYREFS_ERROR;
        }
        if bindings::rust_helper_gro_skb_zcopy(p) || bindings::rust_helper_gro_skb_zcopy(skb) {
            rollback(ENTRY_SKB_RECEIVE);
            return ETOOMANYREFS_ERROR;
        }
        if sum >= bindings::rust_helper_gro_skb_max_size(p)
            || bindings::rust_helper_gro_cb_flush(skb) != 0
        {
            rollback(ENTRY_SKB_RECEIVE);
            return E2BIG_ERROR;
        }
        if sum >= GRO_LEGACY_MAX_SIZE
            && (bindings::rust_helper_gro_cb_proto(skb) != IPPROTO_TCP_VALUE
                || bindings::rust_helper_gro_skb_encapsulation(p))
        {
            rollback(ENTRY_SKB_RECEIVE);
            return E2BIG_ERROR;
        }

        let segs = bindings::rust_helper_gro_cb_count(skb);
        let mut last = bindings::rust_helper_gro_cb_last(p);
        let skb_frags = bindings::rust_helper_gro_shinfo_nr_frags(skb);
        let last_frags = bindings::rust_helper_gro_shinfo_nr_frags(last);
        let mut delta_truesize;
        let mut overflow_to_list = false;

        if headlen <= offset {
            if last_frags.wrapping_add(skb_frags) <= MAX_SKB_FRAGS {
                delta_truesize = bindings::rust_helper_gro_tail_merge(p, skb, last, offset);
                bindings::rust_helper_gro_cb_set_free(skb, NAPI_GRO_FREE);
            } else {
                overflow_to_list = true;
                delta_truesize = 0;
            }
        } else if bindings::rust_helper_gro_skb_head_frag(skb) {
            if last_frags.wrapping_add(1).wrapping_add(skb_frags) <= MAX_SKB_FRAGS {
                delta_truesize =
                    bindings::rust_helper_gro_stolen_head_merge(p, skb, last, headlen, offset);
                bindings::rust_helper_gro_cb_set_free(skb, NAPI_GRO_FREE_STOLEN_HEAD);
            } else {
                overflow_to_list = true;
                delta_truesize = 0;
            }
        } else {
            overflow_to_list = true;
            delta_truesize = 0;
        }

        if overflow_to_list {
            if headlen > offset.wrapping_add(bindings::rust_helper_gro_shinfo_gso_size(p)) {
                rollback(ENTRY_SKB_RECEIVE);
                return E2BIG_ERROR;
            }

            bindings::rust_helper_gro_skb_clear_owner(skb);
            delta_truesize = bindings::rust_helper_gro_skb_truesize(skb);
            let mut pull = offset;
            if pull > headlen {
                let eat = pull - headlen;
                bindings::rust_helper_gro_trim_frag_head(skb, eat);
                pull = headlen;
            }
            bindings::rust_helper_gro_skb_pull(skb, pull);
            if bindings::rust_helper_gro_cb_last_is_self(p) {
                bindings::rust_helper_gro_set_frag_list(p, skb);
            } else {
                bindings::rust_helper_gro_set_last_next(bindings::rust_helper_gro_cb_last(p), skb);
            }
            bindings::rust_helper_gro_cb_set_last(p, skb);
            bindings::rust_helper_gro_skb_header_release(skb);
            last = p;
        }

        bindings::rust_helper_gro_cb_set_count(
            p,
            bindings::rust_helper_gro_cb_count(p).wrapping_add(segs),
        );
        bindings::rust_helper_gro_charge(p, skb, len, delta_truesize);
        if last != p {
            bindings::rust_helper_gro_charge_tail(last, skb, len, delta_truesize);
        }
        bindings::rust_helper_gro_cb_set_same_flow(skb, true);
    }
    trace(TRACE_MERGE_DONE);
    complete(ENTRY_SKB_RECEIVE);
    0
}

/// Appends one packet to an existing packet's fragment list.
///
/// # Safety
///
/// Both packets must be live and owned by the GRO receive path.
#[export]
unsafe extern "C" fn skb_gro_receive_list(p: *mut Skb, skb: *mut Skb) -> c_int {
    if !admit(ENTRY_SKB_RECEIVE_LIST) {
        return ENOMEM_ERROR;
    }
    if !progress(ENTRY_SKB_RECEIVE_LIST) {
        return ENOMEM_ERROR;
    }

    trace(TRACE_MERGE);
    // SAFETY: The caller supplies two live packets in GRO layout.
    unsafe {
        let sum = bindings::rust_helper_gro_skb_len(p)
            .wrapping_add(bindings::rust_helper_gro_skb_len(skb));
        if sum >= 65536 || bindings::rust_helper_gro_cb_flush(skb) != 0 {
            rollback(ENTRY_SKB_RECEIVE_LIST);
            return E2BIG_ERROR;
        }

        let offset = bindings::rust_helper_gro_offset(skb);
        if !bindings::rust_helper_gro_pskb_may_pull(skb, offset) {
            bindings::rust_helper_gro_cb_set_flush(skb, 1);
            rollback(ENTRY_SKB_RECEIVE_LIST);
            return ENOMEM_ERROR;
        }

        if bindings::rust_helper_gro_cb_last_is_self(p) {
            bindings::rust_helper_gro_set_frag_list(p, skb);
        } else {
            bindings::rust_helper_gro_set_last_next(bindings::rust_helper_gro_cb_last(p), skb);
        }
        bindings::rust_helper_gro_skb_pull(skb, offset);
        bindings::rust_helper_gro_cb_set_last(p, skb);
        bindings::rust_helper_gro_cb_set_count(
            p,
            bindings::rust_helper_gro_cb_count(p).wrapping_add(1),
        );
        bindings::rust_helper_gro_list_charge(p, skb);
        bindings::rust_helper_gro_cb_set_same_flow(skb, true);
    }
    trace(TRACE_MERGE_DONE);
    complete(ENTRY_SKB_RECEIVE_LIST);
    0
}

/// Completes one aggregated or single packet and hands it to the receive stack.
///
/// # Safety
///
/// `gro` must be active and `skb` must be owned by the GRO receive path.
#[export]
unsafe extern "C" fn gro_complete(gro: *mut GroNode, skb: *mut Skb) {
    if !admit(ENTRY_COMPLETE) || !progress(ENTRY_COMPLETE) {
        return;
    }

    trace(TRACE_COMPLETE);
    // SAFETY: The caller supplies a live packet in GRO layout.
    let count = unsafe { bindings::rust_helper_gro_cb_count(skb) };
    if count == 1 {
        // SAFETY: The caller supplies a live packet in GRO layout.
        unsafe {
            bindings::rust_helper_gro_shinfo_set_gso_size(skb, 0);
            gro_normal_one(gro, skb, c_int::from(count));
        }
        complete(ENTRY_COMPLETE);
        return;
    }

    // SAFETY: The caller supplies a live packet in GRO layout.
    unsafe {
        bindings::rust_helper_gro_skb_clear_encapsulation(skb);
        bindings::rust_helper_gro_rcu_read_lock();
    }
    // SAFETY: A GRO packet owns the protocol and packet metadata read here.
    let skb_type = unsafe { bindings::rust_helper_gro_skb_protocol(skb) };
    let mut ptype: *mut PacketOffload = ptr::null_mut();
    let mut err = ENOENT_ERROR;
    // SAFETY: The packet is live and the offload list is RCU protected.
    unsafe {
        let mut iter = bindings::rust_helper_gro_offload_first();
        while !iter.is_null() {
            if (*iter).type_ == skb_type && bindings::rust_helper_gro_ptype_has_complete(iter) {
                ptype = iter;
                err = bindings::rust_helper_gro_call_complete(iter, skb);
                break;
            }
            iter = bindings::rust_helper_gro_offload_next(iter);
        }
        bindings::rust_helper_gro_rcu_read_unlock();
    }

    if err != 0 {
        // SAFETY: The completion callback rejected this live packet.
        unsafe {
            bindings::rust_helper_gro_warn_complete(ptype);
            bindings::rust_helper_gro_kfree_skb(skb);
        }
        rollback(ENTRY_COMPLETE);
        return;
    }

    // SAFETY: The completed aggregate remains live and count is its segment sum.
    unsafe { gro_normal_one(gro, skb, c_int::from(count)) };
    complete(ENTRY_COMPLETE);
}

/// Completes packets in one GRO bucket from oldest to youngest.
///
/// # Safety
///
/// `gro` must be active and `index` must identify one GRO hash bucket.
#[export]
unsafe extern "C" fn __gro_flush_chain(gro: *mut GroNode, index: u32, flush_old: bool) {
    if !admit(ENTRY_FLUSH_CHAIN) || !progress(ENTRY_FLUSH_CHAIN) {
        return;
    }

    trace(TRACE_FLUSH);
    // SAFETY: Callers restrict index to the eight GRO hash buckets.
    unsafe {
        let bucket = index as usize;
        let head = list_head_ptr(gro, bucket);
        let mut skb = bindings::rust_helper_gro_list_last(head);
        while !skb.is_null() {
            let previous = bindings::rust_helper_gro_list_prev(head, skb);
            if flush_old
                && bindings::rust_helper_gro_cb_age(skb) == bindings::rust_helper_gro_jiffies()
            {
                complete(ENTRY_FLUSH_CHAIN);
                return;
            }

            bindings::rust_helper_gro_skb_del_init(skb);
            gro_complete(gro, skb);
            (*gro).hash[bucket].count -= 1;
            skb = previous;
        }

        if (*gro).hash[bucket].count == 0 {
            bindings::rust_helper_gro_clear_bit(gro, index);
        }
    }
    complete(ENTRY_FLUSH_CHAIN);
}

/// Completes every packet in all occupied GRO buckets.
///
/// # Safety
///
/// `gro` must be active and all pending packets must be live.
#[export]
unsafe extern "C" fn __gro_flush(gro: *mut GroNode, flush_old: bool) {
    if !admit(ENTRY_FLUSH) || !progress(ENTRY_FLUSH) {
        return;
    }

    trace(TRACE_FLUSH);
    // SAFETY: The caller owns the active GRO node.
    unsafe {
        let mut bitmask = (*gro).bitmask;
        let mut base = u32::MAX;

        loop {
            let offset = bindings::rust_helper_gro_ffs(bitmask);
            if offset == 0 {
                break;
            }
            bitmask >>= offset as u32;
            base = base.wrapping_add(offset as u32);
            __gro_flush_chain(gro, base, flush_old);
        }
    }
    complete(ENTRY_FLUSH);
}

/// Marks which packets on a GRO bucket may share the incoming flow.
///
/// # Safety
///
/// `head` and `skb` must remain live for the call.
#[export]
unsafe extern "C" fn gro_list_prepare(head: *const ListHead, skb: *const Skb) {
    if !admit(ENTRY_LIST_PREPARE) || !progress(ENTRY_LIST_PREPARE) {
        return;
    }

    trace(TRACE_PREPARE);
    // SAFETY: The caller supplies a live GRO list and incoming packet.
    unsafe {
        let dev = bindings::rust_helper_gro_skb_dev(skb);
        let maclen = bindings::rust_helper_gro_dev_hard_header_len(dev);
        let hash = bindings::rust_helper_gro_skb_hash_raw(skb);
        let mut peer = bindings::rust_helper_gro_list_first(head);

        while !peer.is_null() {
            if hash != bindings::rust_helper_gro_skb_hash_raw(peer) {
                bindings::rust_helper_gro_cb_set_same_flow(peer, false);
            } else {
                let mut diffs = bindings::rust_helper_gro_skb_dev_diff(peer, skb);
                diffs |= bindings::rust_helper_gro_skb_vlan_diff(peer, skb);
                diffs |= bindings::rust_helper_gro_skb_metadata_differs(peer, skb);
                if diffs == 0 {
                    diffs |= bindings::rust_helper_gro_skb_mac_diff(peer, skb, maclen);
                }
                if diffs == 0
                    && (bindings::rust_helper_gro_skb_is_slow(peer)
                        || bindings::rust_helper_gro_skb_is_slow(skb))
                {
                    diffs |= bindings::rust_helper_gro_skb_slow_diff(peer, skb);
                }
                bindings::rust_helper_gro_cb_set_same_flow(peer, diffs == 0);
            }
            peer = bindings::rust_helper_gro_list_next(head, peer);
        }
    }
    complete(ENTRY_LIST_PREPARE);
}

/// Pulls the GRO network offset into linear storage when it is fragment-backed.
///
/// # Safety
///
/// `skb` must be live and configured for GRO.
#[export]
unsafe extern "C" fn gro_try_pull_from_frag0(skb: *mut Skb) {
    if !admit(ENTRY_TRY_PULL) || !progress(ENTRY_TRY_PULL) {
        return;
    }

    // SAFETY: The caller supplies a live packet whose GRO offset is valid.
    unsafe {
        let offset = bindings::rust_helper_gro_offset(skb);
        let headlen = bindings::rust_helper_gro_skb_headlen(skb);
        if offset > headlen {
            bindings::rust_helper_gro_pull_from_frag0(skb, (offset - headlen) as c_int);
        }
    }
    complete(ENTRY_TRY_PULL);
}

/// Completes and removes the oldest packet from one full GRO bucket.
///
/// # Safety
///
/// `gro` must be active and `head` must be one of its GRO bucket lists.
#[export]
unsafe extern "C" fn gro_flush_oldest(gro: *mut GroNode, head: *mut ListHead) {
    if !admit(ENTRY_FLUSH_OLDEST) || !progress(ENTRY_FLUSH_OLDEST) {
        return;
    }

    // SAFETY: The caller supplies one live GRO bucket list.
    unsafe {
        let oldest = bindings::rust_helper_gro_list_last(head);
        if oldest.is_null() {
            bindings::rust_helper_gro_warn_missing_oldest();
            rollback(ENTRY_FLUSH_OLDEST);
            return;
        }
        bindings::rust_helper_gro_skb_del_init(oldest);
        gro_complete(gro, oldest);
    }
    complete(ENTRY_FLUSH_OLDEST);
}

/// Runs the complete GRO policy for one incoming packet.
///
/// # Safety
///
/// `gro` and `skb` must be live and owned by the NAPI receive path.
#[export]
unsafe extern "C" fn dev_gro_receive(gro: *mut GroNode, skb: *mut Skb) -> GroResult {
    if !admit(ENTRY_DEV_RECEIVE) || !progress(ENTRY_DEV_RECEIVE) {
        return GRO_CONSUMED;
    }

    trace(TRACE_DEV_RECEIVE);
    // SAFETY: The caller supplies one live NAPI GRO node and packet.
    let result = unsafe {
        let bucket = bindings::rust_helper_gro_skb_hash_raw(skb) & (bindings::GRO_HASH_BUCKETS - 1);
        let gro_list = ptr::addr_of_mut!((*gro).hash[bucket as usize]);
        let dev = bindings::rust_helper_gro_skb_dev(skb);
        let mut ret = GRO_NORMAL;

        if bindings::rust_helper_gro_netif_elide(dev) {
            gro_try_pull_from_frag0(skb);
        } else {
            gro_list_prepare(ptr::addr_of!((*gro_list).list), skb);
            bindings::rust_helper_gro_rcu_read_lock();
            let mut ptype: *mut PacketOffload = ptr::null_mut();
            let skb_type = bindings::rust_helper_gro_skb_protocol(skb);
            let mut iter = bindings::rust_helper_gro_offload_first();

            while !iter.is_null() {
                if (*iter).type_ == skb_type && bindings::rust_helper_gro_ptype_has_receive(iter) {
                    ptype = iter;
                    break;
                }
                iter = bindings::rust_helper_gro_offload_next(iter);
            }

            if ptype.is_null() {
                bindings::rust_helper_gro_rcu_read_unlock();
                gro_try_pull_from_frag0(skb);
            } else {
                let offset = bindings::rust_helper_gro_offset(skb);
                bindings::rust_helper_gro_skb_set_network_header(skb, offset as c_int);
                bindings::rust_helper_gro_skb_reset_mac_len(skb);
                bindings::rust_helper_gro_cb_reset_zeroed(skb);
                bindings::rust_helper_gro_cb_set_flush(
                    skb,
                    c_int::from(bindings::rust_helper_gro_skb_has_frag_list(skb)),
                );
                bindings::rust_helper_gro_cb_set_count(skb, 1);

                if bindings::rust_helper_gro_skb_is_gso(skb) {
                    bindings::rust_helper_gro_cb_set_count(
                        skb,
                        bindings::rust_helper_gro_shinfo_gso_segs(skb) as u16,
                    );
                    if !bindings::rust_helper_gro_skb_is_gso_tcp(skb)
                        || (bindings::rust_helper_gro_shinfo_gso_type(skb) & SKB_GSO_DODGY_VALUE)
                            != 0
                    {
                        bindings::rust_helper_gro_cb_set_flush(skb, 1);
                    }
                }

                match bindings::rust_helper_gro_skb_ip_summed(skb) {
                    CHECKSUM_COMPLETE_VALUE => {
                        bindings::rust_helper_gro_cb_set_csum(
                            skb,
                            bindings::rust_helper_gro_skb_csum(skb),
                        );
                        bindings::rust_helper_gro_cb_set_csum_valid(skb, true);
                    }
                    CHECKSUM_UNNECESSARY_VALUE => {
                        bindings::rust_helper_gro_cb_set_csum_cnt(
                            skb,
                            bindings::rust_helper_gro_skb_csum_level(skb).wrapping_add(1) as u8,
                        );
                    }
                    _ => {}
                }

                let pp = bindings::rust_helper_gro_call_receive(
                    ptype,
                    ptr::addr_of_mut!((*gro_list).list),
                    skb,
                );

                bindings::rust_helper_gro_rcu_read_unlock();

                if bindings::rust_helper_gro_ptr_error(pp.cast()) as isize
                    == -(bindings::EINPROGRESS as isize)
                {
                    ret = GRO_CONSUMED;
                } else {
                    let same_flow = bindings::rust_helper_gro_cb_same_flow(skb) != 0;
                    ret = if bindings::rust_helper_gro_cb_free(skb) != 0 {
                        GRO_MERGED_FREE
                    } else {
                        GRO_MERGED
                    };

                    if !pp.is_null() {
                        bindings::rust_helper_gro_skb_del_init(pp);
                        gro_complete(gro, pp);
                        (*gro_list).count -= 1;
                    }

                    if !same_flow {
                        if bindings::rust_helper_gro_cb_flush(skb) != 0 {
                            gro_try_pull_from_frag0(skb);
                            ret = GRO_NORMAL;
                        } else {
                            if (*gro_list).count >= MAX_GRO_SKBS {
                                gro_flush_oldest(gro, ptr::addr_of_mut!((*gro_list).list));
                            } else {
                                (*gro_list).count += 1;
                            }

                            gro_try_pull_from_frag0(skb);
                            bindings::rust_helper_gro_cb_set_age(
                                skb,
                                bindings::rust_helper_gro_jiffies(),
                            );
                            bindings::rust_helper_gro_cb_set_last(skb, skb);
                            if !bindings::rust_helper_gro_skb_is_gso(skb) {
                                bindings::rust_helper_gro_shinfo_set_gso_size(
                                    skb,
                                    bindings::rust_helper_gro_len(skb),
                                );
                            }
                            bindings::rust_helper_gro_skb_add_head(
                                skb,
                                ptr::addr_of_mut!((*gro_list).list),
                            );
                            ret = GRO_HELD;
                        }
                    }
                }
            }
        }

        if (*gro_list).count != 0 {
            if !bindings::rust_helper_gro_test_bit(gro, bucket) {
                bindings::rust_helper_gro_set_bit(gro, bucket);
            }
        } else if bindings::rust_helper_gro_test_bit(gro, bucket) {
            bindings::rust_helper_gro_clear_bit(gro, bucket);
        }
        ret
    };

    complete(ENTRY_DEV_RECEIVE);
    result
}

/// Finds the offload handler that owns GRO receive for one protocol.
///
/// # Safety
///
/// The caller must hold an RCU read lock while it uses the returned pointer.
#[export]
unsafe extern "C" fn gro_find_receive_by_type(skb_type: bindings::__be16) -> *mut PacketOffload {
    if !admit(ENTRY_FIND_RECEIVE) || !progress(ENTRY_FIND_RECEIVE) {
        return ptr::null_mut();
    }

    // SAFETY: The caller holds RCU protection over the offload list.
    let found = unsafe {
        let mut iter = bindings::rust_helper_gro_offload_first();
        while !iter.is_null() {
            if (*iter).type_ == skb_type && bindings::rust_helper_gro_ptype_has_receive(iter) {
                break;
            }
            iter = bindings::rust_helper_gro_offload_next(iter);
        }
        iter
    };
    complete(ENTRY_FIND_RECEIVE);
    found
}

/// Finds the offload handler that owns GRO completion for one protocol.
///
/// # Safety
///
/// The caller must hold an RCU read lock while it uses the returned pointer.
#[export]
unsafe extern "C" fn gro_find_complete_by_type(skb_type: bindings::__be16) -> *mut PacketOffload {
    if !admit(ENTRY_FIND_COMPLETE) || !progress(ENTRY_FIND_COMPLETE) {
        return ptr::null_mut();
    }

    // SAFETY: The caller holds RCU protection over the offload list.
    let found = unsafe {
        let mut iter = bindings::rust_helper_gro_offload_first();
        while !iter.is_null() {
            if (*iter).type_ == skb_type && bindings::rust_helper_gro_ptype_has_complete(iter) {
                break;
            }
            iter = bindings::rust_helper_gro_offload_next(iter);
        }
        iter
    };
    complete(ENTRY_FIND_COMPLETE);
    found
}

/// Applies final receive or release policy after `dev_gro_receive()`.
///
/// # Safety
///
/// `gro` must be active and `skb` must be the packet classified as `ret`.
#[export]
unsafe extern "C" fn gro_skb_finish(gro: *mut GroNode, skb: *mut Skb, ret: GroResult) -> GroResult {
    if !admit(ENTRY_SKB_FINISH) || !progress(ENTRY_SKB_FINISH) {
        return ret;
    }

    trace(TRACE_FINISH);
    match ret {
        GRO_NORMAL => {
            // SAFETY: The caller transfers one normal packet to the GRO node.
            unsafe { gro_normal_one(gro, skb, 1) };
        }
        GRO_MERGED_FREE => {
            // SAFETY: The merge path transferred final release ownership here.
            unsafe {
                if bindings::rust_helper_gro_cb_free(skb) == NAPI_GRO_FREE_STOLEN_HEAD {
                    bindings::rust_helper_gro_free_stolen_head(skb);
                } else if !bindings::rust_helper_gro_skb_fclone_unavailable(skb) {
                    bindings::rust_helper_gro_unref_skb(skb);
                } else {
                    bindings::rust_helper_gro_napi_kfree_skb(skb);
                }
            }
        }
        GRO_HELD | GRO_MERGED | GRO_CONSUMED => {}
        _ => {}
    }
    complete(ENTRY_SKB_FINISH);
    ret
}

/// Runs GRO receive for one packet and applies its final disposition.
///
/// # Safety
///
/// `gro` must be active and `skb` must be live and owned by the caller.
#[export]
unsafe extern "C" fn gro_receive_skb(gro: *mut GroNode, skb: *mut Skb) -> GroResult {
    if !admit(ENTRY_RECEIVE_SKB) || !progress(ENTRY_RECEIVE_SKB) {
        return GRO_CONSUMED;
    }

    trace(TRACE_ENTRY);
    // SAFETY: The caller owns the live packet and the NAPI GRO node.
    unsafe {
        bindings::rust_helper_gro_mark_napi_id(skb, gro);
        bindings::rust_helper_gro_trace_receive_entry(skb);
        bindings::rust_helper_gro_skb_reset_offset(skb, 0);
        let ret = dev_gro_receive(gro, skb);
        let ret = gro_skb_finish(gro, skb, ret);
        bindings::rust_helper_gro_trace_receive_exit(ret);
        complete(ENTRY_RECEIVE_SKB);
        ret
    }
}

/// Resets one NAPI packet for reuse or consumes an un-reusable allocation.
///
/// # Safety
///
/// `napi` and `skb` must be live and owned by the NAPI receive path.
#[export]
unsafe extern "C" fn napi_reuse_skb(napi: *mut Napi, skb: *mut Skb) {
    if !admit(ENTRY_NAPI_REUSE) || !progress(ENTRY_NAPI_REUSE) {
        return;
    }

    // SAFETY: The caller assigns the live packet to this NAPI context.
    unsafe {
        if bindings::rust_helper_gro_skb_pfmemalloc(skb) {
            bindings::rust_helper_gro_skb_consume(skb);
        } else {
            bindings::rust_helper_gro_reuse_common(napi, skb);
            if bindings::rust_helper_gro_skb_is_slow(skb) {
                bindings::rust_helper_gro_skb_reset_slow(skb);
            }
            bindings::rust_helper_gro_napi_set_skb(napi, skb);
        }
    }
    complete(ENTRY_NAPI_REUSE);
}

/// Applies final receive or reuse policy for one fragmented NAPI packet.
///
/// # Safety
///
/// `napi` must be active and `skb` must be owned by its frag receive path.
#[export]
unsafe extern "C" fn napi_frags_finish(
    napi: *mut Napi,
    skb: *mut Skb,
    ret: GroResult,
) -> GroResult {
    if !admit(ENTRY_FRAGS_FINISH) || !progress(ENTRY_FRAGS_FINISH) {
        return ret;
    }

    trace(TRACE_FINISH);
    match ret {
        GRO_NORMAL | GRO_HELD => {
            // SAFETY: This packet still owns its Ethernet header in linear data.
            unsafe {
                bindings::rust_helper_gro_skb_push_eth(skb);
                let protocol = bindings::rust_helper_gro_eth_type_trans(skb);
                bindings::rust_helper_gro_skb_set_protocol(skb, protocol);
                if ret == GRO_NORMAL {
                    gro_normal_one(ptr::addr_of_mut!((*napi).gro), skb, 1);
                }
            }
        }
        GRO_MERGED_FREE => {
            // SAFETY: The merge path transferred final release ownership here.
            unsafe {
                if bindings::rust_helper_gro_cb_free(skb) == NAPI_GRO_FREE_STOLEN_HEAD {
                    bindings::rust_helper_gro_free_stolen_head(skb);
                } else {
                    napi_reuse_skb(napi, skb);
                }
            }
        }
        GRO_MERGED | GRO_CONSUMED => {}
        _ => {}
    }
    complete(ENTRY_FRAGS_FINISH);
    ret
}

/// Extracts one fragmented NAPI packet and publishes its Ethernet protocol.
///
/// # Safety
///
/// `napi` must hold a live packet and be owned by its receive path.
#[export]
unsafe extern "C" fn napi_frags_skb(napi: *mut Napi) -> *mut Skb {
    if !admit(ENTRY_FRAGS_SKB) || !progress(ENTRY_FRAGS_SKB) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies one live NAPI packet.
    unsafe {
        let skb = bindings::rust_helper_gro_napi_get_skb(napi);
        bindings::rust_helper_gro_napi_set_skb(napi, ptr::null_mut());
        let hlen = core::mem::size_of::<EthHdr>() as u32;

        bindings::rust_helper_gro_reset_mac_and_offset(skb, hlen);
        let eth = if !bindings::rust_helper_gro_skb_may_pull(skb, hlen) {
            let eth = bindings::rust_helper_gro_eth_header_slow(skb, hlen, 0);
            if eth.is_null() {
                bindings::rust_helper_gro_warn_impossible_skb(napi);
                napi_reuse_skb(napi, skb);
                rollback(ENTRY_FRAGS_SKB);
                return ptr::null_mut();
            }
            eth
        } else {
            let eth = bindings::rust_helper_gro_eth_from_data(skb);
            if !bindings::rust_helper_gro_frag0_is_data(skb) {
                bindings::rust_helper_gro_pull_from_frag0(skb, hlen as c_int);
            }
            bindings::rust_helper_gro_frag0_advance(skb, hlen);
            eth
        };

        bindings::rust_helper_gro_skb_pull(skb, hlen);
        bindings::rust_helper_gro_skb_set_protocol(skb, (*eth).h_proto);
        complete(ENTRY_FRAGS_SKB);
        skb
    }
}

/// Runs GRO receive for the packet held by one NAPI fragment context.
///
/// # Safety
///
/// `napi` must hold a live packet and be owned by its receive path.
#[export]
unsafe extern "C" fn napi_gro_frags(napi: *mut Napi) -> GroResult {
    if !admit(ENTRY_GRO_FRAGS) || !progress(ENTRY_GRO_FRAGS) {
        return GRO_CONSUMED;
    }

    // SAFETY: The caller supplies one live NAPI fragment context.
    unsafe {
        let skb = napi_frags_skb(napi);
        if skb.is_null() {
            rollback(ENTRY_GRO_FRAGS);
            return GRO_CONSUMED;
        }

        bindings::rust_helper_gro_trace_frags_entry(skb);
        let ret = dev_gro_receive(ptr::addr_of_mut!((*napi).gro), skb);
        let ret = napi_frags_finish(napi, skb, ret);
        bindings::rust_helper_gro_trace_frags_exit(ret);
        complete(ENTRY_GRO_FRAGS);
        ret
    }
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Clears package-local stage, failure, and trace controls.
#[export]
extern "C" fn rust_gro_aggregate_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Release);
    FAIL_STAGE.store(u32::MAX, Ordering::Release);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Release);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    TRACE_LEN.store(0, Ordering::Relaxed);
    for record in &TRACE_LOG {
        record.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Selects whether records are visible outside an active task capture.
#[export]
extern "C" fn rust_gro_aggregate_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Activates or clears observation of the current KUnit task.
#[export]
extern "C" fn rust_gro_aggregate_test_capture(active: bool) {
    if active {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    }
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Arms one failure at the requested direct entry and state-machine stage.
#[export]
extern "C" fn rust_gro_aggregate_test_fail_next(entry: u32, stage: u32) {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return;
    }
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Returns the number of consumed failure selectors.
#[export]
extern "C" fn rust_gro_aggregate_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Returns one entry-and-stage record count.
#[export]
extern "C" fn rust_gro_aggregate_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Returns the number of retained operation trace records.
#[export]
extern "C" fn rust_gro_aggregate_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

#[cfg(CONFIG_GRO_AGGREGATE_STATE_KUNIT_TEST)]
/// Returns one retained operation trace record.
#[export]
extern "C" fn rust_gro_aggregate_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
