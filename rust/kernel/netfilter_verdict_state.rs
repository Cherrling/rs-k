// SPDX-License-Identifier: GPL-2.0-only

//! Native netfilter verdict evaluation state.
//!
//! Rust directly defines rule traversal for one packet and packet lists.
//! It owns verdict dispatch, drop and error mapping, queue continuation,
//! list ownership movement, failure cleanup, and completion order.
//!
//! C retains hook-entry and hook-state layouts, callback invocation, packet
//! release, queue integration, list primitives, diagnostics, and complete
//! fallback implementations.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type ListHead = bindings::list_head;
type NfHookEntries = bindings::nf_hook_entries;
type NfHookState = bindings::nf_hook_state;
type Skb = bindings::sk_buff;

const VERDICT_MASK: c_uint = 0xff;
const VERDICT_QBITS: c_int = 16;

const VERDICT_DROP: c_uint = bindings::rust_nf_verdict_kind_RUST_NF_VERDICT_KIND_DROP as c_uint;
const VERDICT_ACCEPT: c_uint = bindings::rust_nf_verdict_kind_RUST_NF_VERDICT_KIND_ACCEPT as c_uint;
const VERDICT_QUEUE: c_uint = bindings::rust_nf_verdict_kind_RUST_NF_VERDICT_KIND_QUEUE as c_uint;
const VERDICT_STOLEN: c_uint = bindings::rust_nf_verdict_kind_RUST_NF_VERDICT_KIND_STOLEN as c_uint;

const EIO_ERROR: c_int = -(bindings::EIO as c_int);
const EPERM_ERROR: c_int = -(bindings::EPERM as c_int);

const ENTRY_SLOW: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_ENTRY_SLOW;
const ENTRY_LIST: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_ENTRY_LIST;

const STAGE_ENTRY: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_ENTRY;
const STAGE_DISPATCH: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_DISPATCH;
const STAGE_COMPLETE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_COMPLETE;
const STAGE_TAKE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_TAKE;
const STAGE_RETURN: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_RETURN;
const STAGE_RETAIN: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_RETAIN;
const STAGE_DISCARD: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_DISCARD;
const STAGE_SPLICE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_SPLICE;

const TRACE_SLOW_ENTRY: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_ENTRY;
const TRACE_DISPATCH: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_DISPATCH;
const TRACE_ACCEPT: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_ACCEPT;
const TRACE_DROP: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_DROP;
const TRACE_QUEUE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_QUEUE;
const TRACE_QUEUE_TERMINAL: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_QUEUE_TERMINAL;
const TRACE_QUEUE_BYPASS: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_QUEUE_BYPASS;
const TRACE_STOLEN: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_STOLEN;
const TRACE_INVALID: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_INVALID;
const TRACE_SLOW_COMPLETE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_SLOW_COMPLETE;
const TRACE_LIST_ENTRY: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_ENTRY;
const TRACE_LIST_TAKE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_TAKE;
const TRACE_LIST_RETURN: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_RETURN;
const TRACE_LIST_RETAIN: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_RETAIN;
const TRACE_LIST_DISCARD: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_DISCARD;
const TRACE_LIST_SPLICE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_SPLICE;
const TRACE_LIST_COMPLETE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_TRACE_LIST_COMPLETE;

const QUEUE_NONE: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_QUEUE_NONE;
const QUEUE_TERMINAL: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_QUEUE_TERMINAL;
const QUEUE_BYPASS: u32 = bindings::RUST_NETFILTER_VERDICT_TEST_QUEUE_BYPASS;

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_NETFILTER_VERDICT_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_NETFILTER_VERDICT_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static QUEUE_ACTION: AtomicU32 = AtomicU32::new(QUEUE_NONE);
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static SUPPRESS_WARN: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: `get_current()` returns the current task without a reference.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
fn test_queue_action() -> u32 {
    if !capture_matches() {
        return QUEUE_NONE;
    }

    let action = QUEUE_ACTION.load(Ordering::Acquire);
    if action == QUEUE_NONE {
        return QUEUE_NONE;
    }

    if QUEUE_ACTION
        .compare_exchange(action, QUEUE_NONE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        action
    } else {
        QUEUE_NONE
    }
}

#[cfg(not(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST))]
fn test_queue_action() -> u32 {
    QUEUE_NONE
}

fn drop_error(verdict: c_uint) -> c_int {
    let encoded = (verdict as c_int) >> VERDICT_QBITS;
    encoded.wrapping_neg()
}

/// Returns the number of retained hook entries.
///
/// # Safety
///
/// `entries` must point to a live hook-entry array.
#[inline]
unsafe fn entry_count(entries: *const NfHookEntries) -> c_uint {
    // SAFETY: The caller supplied a live hook-entry array.
    unsafe { bindings::rust_helper_nf_verdict_entry_count(entries) }
}

/// Invokes one retained hook callback.
///
/// # Safety
///
/// `entries`, `index`, `skb`, and `state` must satisfy the callback contract.
#[inline]
unsafe fn call_entry(
    entries: *const NfHookEntries,
    index: c_uint,
    skb: *mut Skb,
    state: *mut NfHookState,
) -> c_uint {
    // SAFETY: The caller supplied a live entry, packet, and hook state.
    unsafe { bindings::rust_helper_nf_verdict_call(entries, index, skb, state) }
}

/// Releases one packet reference with the netfilter-drop reason.
///
/// # Safety
///
/// The caller must own a packet reference that can be released.
#[inline]
unsafe fn drop_packet(skb: *mut Skb) {
    // SAFETY: The caller owns the consumed packet reference.
    unsafe { bindings::rust_helper_nf_verdict_drop(skb) };
}

/// Dispatches a queued verdict through the retained queue boundary.
///
/// # Safety
///
/// `skb` and `state` must be valid for a queue transition. On a non-continue
/// result, the queue boundary has consumed the packet.
unsafe fn queue_transition(
    skb: *mut Skb,
    state: *mut NfHookState,
    index: c_uint,
    verdict: c_uint,
) -> c_int {
    trace(TRACE_QUEUE);

    let action = test_queue_action();
    if action == QUEUE_TERMINAL {
        // SAFETY: A terminal queue failure consumes the packet reference.
        unsafe { drop_packet(skb) };
        #[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
        FAILURES.fetch_add(1, Ordering::Relaxed);
        trace(TRACE_QUEUE_TERMINAL);
        return EIO_ERROR;
    }
    if action == QUEUE_BYPASS {
        trace(TRACE_QUEUE_BYPASS);
        return 1;
    }

    // SAFETY: The caller supplied a live packet, state, and entry index.
    let result = unsafe { bindings::rust_helper_nf_verdict_queue(skb, state, index, verdict) };
    if result == 1 {
        trace(TRACE_QUEUE_BYPASS);
    }
    result
}

fn warn_invalid() {
    #[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
    if SUPPRESS_WARN.load(Ordering::Acquire) {
        return;
    }

    // SAFETY: The helper only emits a kernel warning.
    unsafe { bindings::rust_helper_nf_verdict_warn_invalid() };
}

fn finish_slow() {
    record(ENTRY_SLOW, STAGE_COMPLETE);
    trace(TRACE_SLOW_COMPLETE);
}

/// Evaluates one packet through the retained hook-entry array.
///
/// # Safety
///
/// The caller must hold an RCU read lock and supply a live hook-entry array,
/// packet, and hook state. The packet must have one reference owned by this
/// traversal.
unsafe fn slow(
    skb: *mut Skb,
    state: *mut NfHookState,
    entries: *const NfHookEntries,
    start: c_uint,
) -> c_int {
    record(ENTRY_SLOW, STAGE_ENTRY);
    trace(TRACE_SLOW_ENTRY);

    // SAFETY: The caller supplied a live hook-entry array.
    let count = unsafe { entry_count(entries) };
    let mut index = start;

    while index < count {
        // SAFETY: The loop bounds index below the retained entry count.
        let verdict = unsafe { call_entry(entries, index, skb, state) };
        record(ENTRY_SLOW, STAGE_DISPATCH);
        trace(TRACE_DISPATCH);

        match verdict & VERDICT_MASK {
            VERDICT_ACCEPT => {
                trace(TRACE_ACCEPT);
                index += 1;
            }
            VERDICT_DROP => {
                // SAFETY: A drop verdict consumes this traversal's reference.
                unsafe { drop_packet(skb) };
                trace(TRACE_DROP);
                let mut error = drop_error(verdict);
                if error == 0 {
                    error = EPERM_ERROR;
                }
                finish_slow();
                return error;
            }
            VERDICT_QUEUE => {
                // SAFETY: The caller supplied a live packet, state, and index.
                let result = unsafe { queue_transition(skb, state, index, verdict) };
                if result == 1 {
                    index += 1;
                    continue;
                }
                finish_slow();
                return result;
            }
            VERDICT_STOLEN => {
                trace(TRACE_STOLEN);
                let error = drop_error(verdict);
                finish_slow();
                return error;
            }
            _ => {
                warn_invalid();
                trace(TRACE_INVALID);
                finish_slow();
                return 0;
            }
        }
    }

    finish_slow();
    1
}

/// Evaluates every packet in a list and restores accepted packets in order.
///
/// # Safety
///
/// The caller must hold an RCU read lock and supply a live hook-entry array,
/// hook state, and packet list. Every packet must be linked through `list`.
unsafe fn slow_list(head: *mut ListHead, state: *mut NfHookState, entries: *const NfHookEntries) {
    record(ENTRY_LIST, STAGE_ENTRY);
    trace(TRACE_LIST_ENTRY);

    let mut sublist = MaybeUninit::<ListHead>::uninit();
    // SAFETY: The helper initializes the list head before it is used.
    unsafe { bindings::rust_helper_nf_verdict_list_init(sublist.as_mut_ptr()) };

    loop {
        // SAFETY: The caller supplied a live packet list.
        let skb = unsafe { bindings::rust_helper_nf_verdict_list_take_first(head) };
        if skb.is_null() {
            break;
        }

        record(ENTRY_LIST, STAGE_TAKE);
        trace(TRACE_LIST_TAKE);
        // SAFETY: The removed packet is live and has one list-owned reference.
        let result = unsafe { slow(skb, state, entries, 0) };
        record(ENTRY_LIST, STAGE_RETURN);
        trace(TRACE_LIST_RETURN);

        if result == 1 {
            // SAFETY: The packet remains owned and the sublist is initialized.
            unsafe { bindings::rust_helper_nf_verdict_list_append(sublist.as_mut_ptr(), skb) };
            record(ENTRY_LIST, STAGE_RETAIN);
            trace(TRACE_LIST_RETAIN);
        } else {
            record(ENTRY_LIST, STAGE_DISCARD);
            trace(TRACE_LIST_DISCARD);
        }
    }

    // SAFETY: The sublist and caller list are live and initialized.
    unsafe { bindings::rust_helper_nf_verdict_list_splice(head, sublist.as_mut_ptr()) };
    record(ENTRY_LIST, STAGE_SPLICE);
    trace(TRACE_LIST_SPLICE);
    record(ENTRY_LIST, STAGE_COMPLETE);
    trace(TRACE_LIST_COMPLETE);
}

/// Evaluates one packet through a netfilter hook-entry array.
///
/// # Safety
///
/// The caller must hold an RCU read lock and supply a live hook-entry array,
/// packet, and hook state.
#[export]
unsafe extern "C" fn nf_hook_slow(
    skb: *mut Skb,
    state: *mut NfHookState,
    entries: *const NfHookEntries,
    start: c_uint,
) -> c_int {
    // SAFETY: The caller supplied the preconditions of `slow`.
    unsafe { slow(skb, state, entries, start) }
}

/// Evaluates a packet list through a netfilter hook-entry array.
///
/// # Safety
///
/// The caller must hold an RCU read lock and supply a live hook-entry array,
/// hook state, and packet list.
#[export]
unsafe extern "C" fn nf_hook_slow_list(
    head: *mut ListHead,
    state: *mut NfHookState,
    entries: *const NfHookEntries,
) {
    // SAFETY: The caller supplied the preconditions of `slow_list`.
    unsafe { slow_list(head, state, entries) };
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Resets netfilter verdict state test controls.
#[export]
extern "C" fn rust_nf_verdict_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    QUEUE_ACTION.store(QUEUE_NONE, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    SUPPRESS_WARN.store(false, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Selects task-isolated or global netfilter verdict observation.
#[export]
extern "C" fn rust_nf_verdict_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Enables or disables netfilter verdict capture in the current task.
#[export]
extern "C" fn rust_nf_verdict_test_capture(active: bool) {
    if active {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    }
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Suppresses the retained invalid-verdict warning during a focused test.
#[export]
extern "C" fn rust_nf_verdict_test_suppress_warn(active: bool) {
    SUPPRESS_WARN.store(active, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Arms one queue-result injection for a later verdict transition.
#[export]
extern "C" fn rust_nf_verdict_test_queue_next(action: c_uint) {
    QUEUE_ACTION.store(action, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Returns the number of consumed terminal queue failures.
#[export]
extern "C" fn rust_nf_verdict_test_failure_count() -> c_uint {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Returns the observation count for one entry and stage.
#[export]
extern "C" fn rust_nf_verdict_test_count(entry: c_uint, stage: c_uint) -> c_uint {
    let entry = entry as usize;
    let stage = stage as usize;
    if entry == 0 || entry > ENTRY_COUNT || stage >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry - 1) * STAGE_COUNT + stage].load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Returns the number of recorded netfilter verdict trace events.
#[export]
extern "C" fn rust_nf_verdict_test_trace_count() -> c_uint {
    TRACE_LEN.load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETFILTER_VERDICT_STATE_KUNIT_TEST)]
/// Returns one recorded netfilter verdict trace event.
#[export]
extern "C" fn rust_nf_verdict_test_trace_at(index: c_uint) -> c_uint {
    let index = index as usize;
    if index >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index].load(Ordering::Relaxed)
}
