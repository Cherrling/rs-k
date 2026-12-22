// SPDX-License-Identifier: GPL-2.0-only

//! Native socket receive-queue insertion, coalescing, and purge state.
//!
//! Rust owns receive-buffer admission, memory scheduling, receive-owner
//! publication, destination forcing, queue insertion, drop publication,
//! data-ready selection, filter-result translation, socket-lock selection,
//! backlog admission and rollback, socket-reference release, queue purge
//! order, and skb coalescing decisions and publication.
//!
//! C retains socket and skb layouts, locks and lockdep annotations, queue
//! insertion and dequeue primitives, socket flags and accounting counters,
//! callbacks, tracing, destination and owner mutation, page and fragment
//! primitives, linear copying, diagnostics, and complete fallback bodies.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::ptr;
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type DropReason = c_uint;
type Skb = bindings::sk_buff;
type SkbHead = bindings::sk_buff_head;
type Sock = bindings::sock;

const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOBUFS: c_int = -(bindings::ENOBUFS as c_int);
const NET_RX_SUCCESS: c_int = bindings::NET_RX_SUCCESS as c_int;
const MAX_SKB_FRAGS: u32 = bindings::MAX_SKB_FRAGS;
const SKBFL_SHARED_FRAG: u8 = bindings::SKBFL_SHARED_FRAG as u8;

const DROP_RCVBUF: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_SOCKET_RCVBUFF as DropReason;
const DROP_PROTO_MEM: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_PROTO_MEM as DropReason;
const DROP_PFMEMALLOC: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_PFMEMALLOC as DropReason;
const DROP_BACKLOG: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_SOCKET_BACKLOG as DropReason;
const DROP_NONE: DropReason = bindings::skb_drop_reason_SKB_NOT_DROPPED_YET as DropReason;

const ENTRY_RCV_SKB: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_SKB;
const ENTRY_RCV_REASON: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RCV_REASON;
const ENTRY_RECEIVE_SKB: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_RECEIVE_SKB;
const ENTRY_PURGE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_PURGE;
const ENTRY_HEAD: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_HEAD;
const ENTRY_TAIL: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_TAIL;
const ENTRY_COALESCE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_COALESCE;

const STAGE_ENTRY: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_COMPLETE;

const TRACE_RMEM_ACCOUNT: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_ACCOUNT;
const TRACE_RMEM_DELTA: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_DELTA;
const TRACE_RMEM_SCHEDULE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_SCHEDULE;
const TRACE_RMEM_PFMEMALLOC: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RMEM_PFMEMALLOC;
const TRACE_QUEUE_FULL: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_FULL;
const TRACE_DROP_INC: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROP_INC;
const TRACE_QUEUE_TRACE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_TRACE;
const TRACE_DEV_CLEAR: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DEV_CLEAR;
const TRACE_OWNER_SET: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_OWNER_SET;
const TRACE_DST_FORCE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DST_FORCE;
const TRACE_QUEUE_LOCK: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_LOCK;
const TRACE_DROPCOUNT: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROPCOUNT;
const TRACE_QUEUE_INSERT: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_INSERT;
const TRACE_QUEUE_UNLOCK: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_QUEUE_UNLOCK;
const TRACE_DATA_READY: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DATA_READY;
const TRACE_FILTER: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_FILTER;
const TRACE_FILTER_TRIM: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_FILTER_TRIM;
const TRACE_RESULT: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_RESULT;
const TRACE_LOCK: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_LOCK;
const TRACE_OWNED: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_OWNED;
const TRACE_BACKLOG_CALL: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_BACKLOG_CALL;
const TRACE_BACKLOG_ADD: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_BACKLOG_ADD;
const TRACE_BACKLOG_DROP: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_BACKLOG_DROP;
const TRACE_DROP: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_DROP;
const TRACE_REF_DROP: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_REF_DROP;
const TRACE_PURGE_EMPTY: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_EMPTY;
const TRACE_PURGE_INIT: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_INIT;
const TRACE_PURGE_SPLICE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_SPLICE;
const TRACE_PURGE_DEQUEUE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_DEQUEUE;
const TRACE_PURGE_FREE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_PURGE_FREE;
const TRACE_COALESCE_CLONE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_CLONE;
const TRACE_COALESCE_PP: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_PP;
const TRACE_COALESCE_READABLE: u32 =
    bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_READABLE;
const TRACE_COALESCE_LINEAR: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_LINEAR;
const TRACE_COALESCE_FRAG_LIST: u32 =
    bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_FRAG_LIST;
const TRACE_COALESCE_ZCOPY: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_ZCOPY;
const TRACE_COALESCE_HEAD: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_HEAD;
const TRACE_COALESCE_FRAGS: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_FRAGS;
const TRACE_COALESCE_SHARED: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_SHARED;
const TRACE_COALESCE_REFS: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_REFS;
const TRACE_COALESCE_UPDATE: u32 = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_TRACE_COALESCE_UPDATE;

#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SOCKET_RECEIVE_QUEUE_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 1024;
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST))]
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

unsafe fn receive_queue_full(sk: *const Sock, limit: c_uint) -> bool {
    trace(TRACE_QUEUE_FULL);
    let backlog = unsafe { bindings::rust_helper_socket_receive_queue_backlog_len(sk) } as u32;
    let rmem = unsafe { bindings::rust_helper_socket_receive_queue_rmem_alloc(sk) } as u32;
    backlog.wrapping_add(rmem) > limit
}

unsafe fn rmem_schedule(sk: *mut Sock, skb: *const Skb, size: c_int) -> bool {
    if !unsafe { bindings::rust_helper_socket_receive_queue_has_account(sk) } {
        return true;
    }

    trace(TRACE_RMEM_ACCOUNT);
    let forward = unsafe { bindings::rust_helper_socket_receive_queue_forward_alloc(sk) };
    trace(TRACE_RMEM_DELTA);
    let delta = size.wrapping_sub(forward);
    if delta <= 0 {
        return true;
    }

    trace(TRACE_RMEM_SCHEDULE);
    if unsafe {
        bindings::__sk_mem_schedule(
            sk,
            delta,
            bindings::RUST_SOCKET_RECEIVE_QUEUE_SK_MEM_RECV as c_int,
        )
    } != 0
    {
        return true;
    }

    trace(TRACE_RMEM_PFMEMALLOC);
    unsafe { bindings::rust_helper_socket_receive_queue_skb_pfmemalloc(skb) }
}

unsafe fn add_backlog(sk: *mut Sock, skb: *mut Skb, limit: c_uint) -> c_int {
    if unsafe { receive_queue_full(sk, limit) } {
        return ENOBUFS;
    }

    if unsafe { bindings::rust_helper_socket_receive_queue_skb_pfmemalloc(skb) }
        && !unsafe { bindings::rust_helper_socket_receive_queue_sock_memalloc(sk) }
    {
        return ENOMEM;
    }

    trace(TRACE_DST_FORCE);
    unsafe { bindings::rust_helper_socket_receive_queue_force_dst(skb) };
    trace(TRACE_BACKLOG_ADD);
    unsafe { bindings::rust_helper_socket_receive_queue_backlog_insert(sk, skb) };
    unsafe {
        bindings::rust_helper_socket_receive_queue_backlog_len_add(sk, (*skb).truesize as c_int);
    }
    0
}

unsafe fn queue_rcv_skb_inner(sk: *mut Sock, skb: *mut Skb) -> c_int {
    let rmem = unsafe { bindings::rust_helper_socket_receive_queue_rmem_alloc(sk) };
    let rcvbuf = unsafe { bindings::rust_helper_socket_receive_queue_rcvbuf(sk) };
    if rmem >= rcvbuf {
        trace(TRACE_DROP_INC);
        unsafe { bindings::rust_helper_socket_receive_queue_drops_inc(sk) };
        trace(TRACE_QUEUE_TRACE);
        unsafe { bindings::rust_helper_socket_receive_queue_trace_full(sk, skb) };
        return ENOMEM;
    }

    if !unsafe { rmem_schedule(sk, skb, (*skb).truesize as c_int) } {
        trace(TRACE_DROP_INC);
        unsafe { bindings::rust_helper_socket_receive_queue_drops_inc(sk) };
        return ENOBUFS;
    }

    trace(TRACE_DEV_CLEAR);
    unsafe { bindings::rust_helper_socket_receive_queue_clear_dev(skb) };
    trace(TRACE_OWNER_SET);
    unsafe { bindings::rust_helper_socket_receive_queue_set_owner_r(skb, sk) };
    trace(TRACE_DST_FORCE);
    unsafe { bindings::rust_helper_socket_receive_queue_force_dst(skb) };

    let list = unsafe { ptr::addr_of_mut!((*sk).sk_receive_queue) };
    trace(TRACE_QUEUE_LOCK);
    let flags: c_ulong = unsafe { bindings::rust_helper_socket_receive_queue_lock_irqsave(list) };
    trace(TRACE_DROPCOUNT);
    unsafe { bindings::rust_helper_socket_receive_queue_set_dropcount(sk, skb) };
    trace(TRACE_QUEUE_INSERT);
    unsafe { bindings::rust_helper_socket_receive_queue_insert_tail(list, skb) };
    trace(TRACE_QUEUE_UNLOCK);
    unsafe { bindings::rust_helper_socket_receive_queue_unlock_irqrestore(list, flags) };

    if !unsafe { bindings::rust_helper_socket_receive_queue_sock_dead(sk) } {
        trace(TRACE_DATA_READY);
        unsafe { bindings::rust_helper_socket_receive_queue_data_ready(sk) };
    }
    0
}

unsafe fn receive_skb_inner(
    sk: *mut Sock,
    skb: *mut Skb,
    nested: c_int,
    trim_cap: c_uint,
    refcounted: bool,
) -> c_int {
    let mut rc = NET_RX_SUCCESS;
    trace(TRACE_FILTER_TRIM);
    let mut reason =
        unsafe { bindings::rust_helper_socket_receive_queue_filter_trim(sk, skb, trim_cap) }
            as DropReason;
    if reason != DROP_NONE {
        trace(TRACE_DROP);
        unsafe { bindings::rust_helper_socket_receive_queue_drop(sk, skb, reason) };
        if refcounted {
            trace(TRACE_REF_DROP);
            unsafe { bindings::rust_helper_socket_receive_queue_ref_drop(sk) };
        }
        return rc;
    }

    trace(TRACE_DEV_CLEAR);
    unsafe { bindings::rust_helper_socket_receive_queue_clear_dev(skb) };
    let rcvbuf = unsafe { bindings::rust_helper_socket_receive_queue_rcvbuf(sk) } as c_uint;
    if unsafe { receive_queue_full(sk, rcvbuf) } {
        trace(TRACE_DROP_INC);
        unsafe { bindings::rust_helper_socket_receive_queue_drops_inc(sk) };
        trace(TRACE_DROP);
        unsafe {
            bindings::rust_helper_socket_receive_queue_drop(sk, skb, DROP_RCVBUF);
        };
        if refcounted {
            trace(TRACE_REF_DROP);
            unsafe { bindings::rust_helper_socket_receive_queue_ref_drop(sk) };
        }
        return rc;
    }

    trace(TRACE_LOCK);
    if nested != 0 {
        unsafe { bindings::rust_helper_socket_receive_queue_bh_lock_nested(sk) };
    } else {
        unsafe { bindings::rust_helper_socket_receive_queue_bh_lock(sk) };
    }

    trace(TRACE_OWNED);
    if !unsafe { bindings::rust_helper_socket_receive_queue_owned_by_user(sk) } {
        trace(TRACE_BACKLOG_CALL);
        unsafe { bindings::rust_helper_socket_receive_queue_lockdep_acquire(sk) };
        rc = unsafe { bindings::rust_helper_socket_receive_queue_backlog_rcv(sk, skb) };
        unsafe { bindings::rust_helper_socket_receive_queue_lockdep_release(sk) };
    } else {
        trace(TRACE_BACKLOG_ADD);
        let err = unsafe { add_backlog(sk, skb, rcvbuf) };
        if err != 0 {
            trace(TRACE_BACKLOG_DROP);
            unsafe { bindings::rust_helper_socket_receive_queue_bh_unlock(sk) };
            if err == ENOMEM {
                reason = DROP_PFMEMALLOC;
            }
            if err == ENOBUFS {
                reason = DROP_BACKLOG;
            }
            trace(TRACE_DROP_INC);
            unsafe { bindings::rust_helper_socket_receive_queue_drops_inc(sk) };
            trace(TRACE_DROP);
            unsafe { bindings::rust_helper_socket_receive_queue_drop(sk, skb, reason) };
            if refcounted {
                trace(TRACE_REF_DROP);
                unsafe { bindings::rust_helper_socket_receive_queue_ref_drop(sk) };
            }
            return rc;
        }
    }

    unsafe { bindings::rust_helper_socket_receive_queue_bh_unlock(sk) };
    if refcounted {
        trace(TRACE_REF_DROP);
        unsafe { bindings::rust_helper_socket_receive_queue_ref_drop(sk) };
    }
    rc
}

unsafe fn purge_queue_inner(list: *mut SkbHead, reason: DropReason) {
    trace(TRACE_PURGE_EMPTY);
    if unsafe { bindings::rust_helper_socket_receive_queue_empty_lockless(list) } {
        return;
    }

    let mut temporary: SkbHead = unsafe { core::mem::zeroed() };
    trace(TRACE_PURGE_INIT);
    unsafe { bindings::rust_helper_socket_receive_queue_init(&mut temporary) };

    trace(TRACE_QUEUE_LOCK);
    let flags: c_ulong = unsafe { bindings::rust_helper_socket_receive_queue_lock_irqsave(list) };
    trace(TRACE_PURGE_SPLICE);
    unsafe { bindings::rust_helper_socket_receive_queue_splice_init(list, &mut temporary) };
    trace(TRACE_QUEUE_UNLOCK);
    unsafe { bindings::rust_helper_socket_receive_queue_unlock_irqrestore(list, flags) };

    loop {
        trace(TRACE_PURGE_DEQUEUE);
        let skb =
            unsafe { bindings::rust_helper_socket_receive_queue_dequeue_private(&mut temporary) };
        if skb.is_null() {
            break;
        }
        trace(TRACE_PURGE_FREE);
        unsafe { bindings::rust_helper_socket_receive_queue_free(skb, reason) };
    }
}

unsafe fn insert_inner(list: *mut SkbHead, skb: *mut Skb, tail: bool) {
    trace(TRACE_QUEUE_LOCK);
    let flags: c_ulong = unsafe { bindings::rust_helper_socket_receive_queue_lock_irqsave(list) };
    trace(TRACE_QUEUE_INSERT);
    if tail {
        unsafe { bindings::rust_helper_socket_receive_queue_insert_tail(list, skb) };
    } else {
        unsafe { bindings::rust_helper_socket_receive_queue_insert_head(list, skb) };
    }
    trace(TRACE_QUEUE_UNLOCK);
    unsafe { bindings::rust_helper_socket_receive_queue_unlock_irqrestore(list, flags) };
}

unsafe fn coalesce_inner(
    to: *mut Skb,
    from: *mut Skb,
    fragstolen: *mut bool,
    delta_truesize: *mut c_int,
) -> bool {
    let len = unsafe { (*from).len } as c_int;

    trace(TRACE_COALESCE_CLONE);
    if unsafe { bindings::rust_helper_socket_receive_queue_cloned(to) } {
        return false;
    }

    trace(TRACE_COALESCE_PP);
    if unsafe { bindings::rust_helper_socket_receive_queue_pp_recycle(to) }
        != unsafe { bindings::rust_helper_socket_receive_queue_pp_recycle(from) }
    {
        return false;
    }

    trace(TRACE_COALESCE_READABLE);
    if unsafe { bindings::rust_helper_socket_receive_queue_frags_readable(from) }
        != unsafe { bindings::rust_helper_socket_receive_queue_frags_readable(to) }
    {
        return false;
    }

    let tailroom = unsafe { bindings::rust_helper_socket_receive_queue_tailroom(to) };
    if len <= tailroom {
        trace(TRACE_COALESCE_READABLE);
        if unsafe { bindings::rust_helper_socket_receive_queue_frags_readable(from) } {
            trace(TRACE_COALESCE_LINEAR);
            if len != 0 {
                let destination =
                    unsafe { bindings::rust_helper_socket_receive_queue_put(to, len) };
                if unsafe {
                    bindings::rust_helper_socket_receive_queue_copy_bits(
                        from,
                        0,
                        destination.cast(),
                        len,
                    )
                } != 0
                {
                    unsafe { bindings::BUG() };
                }
            }
            unsafe { *delta_truesize = 0 };
            trace(TRACE_RESULT);
            return true;
        }
    }

    let to_shinfo = unsafe { bindings::rust_helper_socket_receive_queue_shinfo(to) };
    let from_shinfo = unsafe { bindings::rust_helper_socket_receive_queue_shinfo(from) };
    trace(TRACE_COALESCE_FRAG_LIST);
    if !unsafe { (*to_shinfo).frag_list }.is_null()
        || !unsafe { (*from_shinfo).frag_list }.is_null()
    {
        return false;
    }
    trace(TRACE_COALESCE_ZCOPY);
    if unsafe { bindings::rust_helper_socket_receive_queue_zcopy(to) }
        || unsafe { bindings::rust_helper_socket_receive_queue_zcopy(from) }
    {
        return false;
    }

    let headlen = unsafe { bindings::rust_helper_socket_receive_queue_headlen(from) };
    let delta = if headlen != 0 {
        trace(TRACE_COALESCE_HEAD);
        let total = u32::from(unsafe { (*to_shinfo).nr_frags })
            + u32::from(unsafe { (*from_shinfo).nr_frags });
        if total >= MAX_SKB_FRAGS {
            return false;
        }
        if unsafe { bindings::rust_helper_socket_receive_queue_head_locked(from) } {
            return false;
        }

        let aligned =
            unsafe { bindings::rust_helper_socket_receive_queue_skb_aligned_size() } as u32;
        let delta = unsafe { (*from).truesize }.wrapping_sub(aligned) as c_int;
        let page =
            unsafe { bindings::rust_helper_socket_receive_queue_head_page((*from).head.cast()) };
        let address = unsafe { bindings::rust_helper_socket_receive_queue_page_address(page) };
        let offset = unsafe {
            let data: *const u8 = (*from).data.cast_const();
            let start: *const u8 = address.cast_const();
            data.offset_from(start)
        };
        unsafe {
            bindings::rust_helper_socket_receive_queue_fill_page_desc(
                to,
                c_int::from((*to_shinfo).nr_frags),
                page,
                offset as c_int,
                headlen as c_int,
            );
        }
        unsafe { *fragstolen = true };
        delta
    } else {
        trace(TRACE_COALESCE_FRAGS);
        let total = u32::from(unsafe { (*to_shinfo).nr_frags })
            + u32::from(unsafe { (*from_shinfo).nr_frags });
        if total > MAX_SKB_FRAGS {
            return false;
        }

        let end = unsafe { bindings::rust_helper_socket_receive_queue_end_offset(from) };
        let aligned_skb =
            unsafe { bindings::rust_helper_socket_receive_queue_skb_aligned_size() } as u32;
        let aligned_shinfo =
            unsafe { bindings::rust_helper_socket_receive_queue_shinfo_aligned_size() } as u32;
        let allocation = end.wrapping_add(aligned_skb).wrapping_add(aligned_shinfo);
        unsafe { (*from).truesize }.wrapping_sub(allocation) as c_int
    };

    unsafe { bindings::rust_helper_socket_receive_queue_warn_delta(delta, len) };
    trace(TRACE_COALESCE_FRAGS);
    let to_index = c_int::from(unsafe { (*to_shinfo).nr_frags });
    let from_count = c_int::from(unsafe { (*from_shinfo).nr_frags });
    unsafe {
        bindings::rust_helper_socket_receive_queue_copy_frags(
            to_shinfo,
            to_index,
            from_shinfo,
            from_count,
        );
    };
    unsafe {
        (*to_shinfo).nr_frags = (*to_shinfo).nr_frags.wrapping_add((*from_shinfo).nr_frags);
    };
    trace(TRACE_COALESCE_SHARED);
    if unsafe { (*from_shinfo).nr_frags } != 0 {
        unsafe {
            (*to_shinfo).flags |= (*from_shinfo).flags & SKBFL_SHARED_FRAG;
        };
    }

    if !unsafe { bindings::rust_helper_socket_receive_queue_cloned(from) } {
        unsafe { (*from_shinfo).nr_frags = 0 };
    }

    trace(TRACE_COALESCE_REFS);
    if unsafe { bindings::rust_helper_socket_receive_queue_pp_frag_ref(from) } {
        let count = c_int::from(unsafe { (*from_shinfo).nr_frags });
        let mut index = 0;
        while index < count {
            unsafe {
                bindings::rust_helper_socket_receive_queue_frag_ref(from_shinfo, index);
            };
            index += 1;
        }
    }

    trace(TRACE_COALESCE_UPDATE);
    unsafe {
        (*to).truesize = (*to).truesize.wrapping_add(delta as u32);
        (*to).len = (*to).len.wrapping_add(len as u32);
        (*to).data_len = (*to).data_len.wrapping_add(len as u32);
        *delta_truesize = delta;
    };
    trace(TRACE_RESULT);
    true
}

/// Queues an skb on a socket receive queue.
///
/// # Safety
///
/// `sk` must point to a live socket and `skb` must be a live packet whose
/// ownership is transferred when the call succeeds.
#[export]
unsafe extern "C" fn __sock_queue_rcv_skb(sk: *mut Sock, skb: *mut Skb) -> c_int {
    if !admit(ENTRY_RCV_SKB) || !progress(ENTRY_RCV_SKB) {
        return ENOMEM;
    }
    let ret = unsafe { queue_rcv_skb_inner(sk, skb) };
    complete(ENTRY_RCV_SKB);
    ret
}

/// Runs the socket filter and queues an accepted skb with a drop reason.
///
/// # Safety
///
/// `sk` and `skb` must remain valid for the operation. A queued skb transfers
/// its ownership to the socket. A rejected skb remains owned by the caller.
#[export]
unsafe extern "C" fn sock_queue_rcv_skb_reason(sk: *mut Sock, skb: *mut Skb) -> DropReason {
    if !admit(ENTRY_RCV_REASON) || !progress(ENTRY_RCV_REASON) {
        return DROP_NONE;
    }

    trace(TRACE_FILTER);
    let reason =
        unsafe { bindings::rust_helper_socket_receive_queue_filter_reason(sk, skb) } as DropReason;
    if reason != DROP_NONE {
        trace(TRACE_RESULT);
        complete(ENTRY_RCV_REASON);
        return reason;
    }

    let err = unsafe { __sock_queue_rcv_skb(sk, skb) };
    let result = if err == ENOMEM {
        DROP_RCVBUF
    } else if err == ENOBUFS {
        DROP_PROTO_MEM
    } else {
        DROP_NONE
    };
    trace(TRACE_RESULT);
    complete(ENTRY_RCV_REASON);
    result
}

/// Receives an skb through the socket filter, immediate callback, or backlog.
///
/// # Safety
///
/// `sk` and `skb` must remain valid for the call. The callback or rejection
/// path consumes `skb`. When `refcounted` is true, the call consumes one
/// socket reference.
#[export]
unsafe extern "C" fn __sk_receive_skb(
    sk: *mut Sock,
    skb: *mut Skb,
    nested: c_int,
    trim_cap: c_uint,
    refcounted: bool,
) -> c_int {
    if !admit(ENTRY_RECEIVE_SKB) || !progress(ENTRY_RECEIVE_SKB) {
        return ENOMEM;
    }
    let ret = unsafe { receive_skb_inner(sk, skb, nested, trim_cap, refcounted) };
    complete(ENTRY_RECEIVE_SKB);
    ret
}

/// Splices and purges all skbs on a queue with the supplied reason.
///
/// # Safety
///
/// `list` must point to a live initialized skb queue.
#[export]
unsafe extern "C" fn skb_queue_purge_reason(list: *mut SkbHead, reason: DropReason) {
    if !admit(ENTRY_PURGE) || !progress(ENTRY_PURGE) {
        return;
    }
    unsafe { purge_queue_inner(list, reason) };
    complete(ENTRY_PURGE);
}

/// Inserts an owned skb at the head of a locked queue.
///
/// # Safety
///
/// `list` must be initialized and `newsk` must not belong to another queue.
#[export]
unsafe extern "C" fn skb_queue_head(list: *mut SkbHead, newsk: *mut Skb) {
    if !admit(ENTRY_HEAD) || !progress(ENTRY_HEAD) {
        return;
    }
    unsafe { insert_inner(list, newsk, false) };
    complete(ENTRY_HEAD);
}

/// Inserts an owned skb at the tail of a locked queue.
///
/// # Safety
///
/// `list` must be initialized and `newsk` must not belong to another queue.
#[export]
unsafe extern "C" fn skb_queue_tail(list: *mut SkbHead, newsk: *mut Skb) {
    if !admit(ENTRY_TAIL) || !progress(ENTRY_TAIL) {
        return;
    }
    unsafe { insert_inner(list, newsk, true) };
    complete(ENTRY_TAIL);
}

/// Coalesces one skb into another while preserving ownership and accounting.
///
/// # Safety
///
/// `to`, `from`, `fragstolen`, and `delta_truesize` must be valid. Ownership
/// of a stolen head or transferred fragments follows the original contract.
#[export]
unsafe extern "C" fn skb_try_coalesce(
    to: *mut Skb,
    from: *mut Skb,
    fragstolen: *mut bool,
    delta_truesize: *mut c_int,
) -> bool {
    unsafe { *fragstolen = false };
    if !admit(ENTRY_COALESCE) || !progress(ENTRY_COALESCE) {
        return false;
    }
    let ret = unsafe { coalesce_inner(to, from, fragstolen, delta_truesize) };
    complete(ENTRY_COALESCE);
    ret
}

/// Resets all native KUnit observations and controls.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    for trace_entry in &TRACE_LOG {
        trace_entry.store(0, Ordering::Relaxed);
    }
}

/// Selects task isolation for the native KUnit harness.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops operation observations for the current KUnit task.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_SOCKET_RECEIVE_QUEUE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_receive_queue_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
