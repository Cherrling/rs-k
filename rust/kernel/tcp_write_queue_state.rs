// SPDX-License-Identifier: GPL-2.0

//! Native TCP write-queue metadata and memory state.
//!
//! Rust owns memory-pressure publication, stream-memory admission, write-budget
//! fallback, skb queue metadata, push marking, and write-queue purge ordering.
//! C retains socket, TCP, skb, page-fragment, transport, statistics, and
//! allocation primitives.

use crate::bindings;
use core::ffi::c_int;
use macros::export;

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Skb = bindings::sk_buff;
type Sock = bindings::sock;
type TcpSock = bindings::tcp_sock;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    PressureRead = 0,
    PressureNow,
    PressureTry,
    LeaveRead,
    LeaveExchange,
    LeaveAccount,
    StreamSeq,
    StreamWake,
    StreamLowat,
    WmemTry,
    WmemMin,
    WmemQueued,
    WmemForce,
    WmemForward,
    PushFlags,
    PushSeq,
    EntailEntry,
    EntailSeq,
    EntailInit,
    EntailRelease,
    EntailDecrypted,
    EntailEnqueue,
    EntailCharge,
    EntailNagle,
    EntailIdle,
    PurgeEntry,
    PurgeChrono,
    PurgeDequeue,
    PurgeAnchor,
    PurgeFree,
    PurgeRtx,
    PurgeTsorted,
    PurgeHints,
    PurgeCounters,
}

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::PurgeCounters as usize + 1;

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
fn reach(stage: Stage) -> bool {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

/// Publishes TCP memory pressure after a non-atomic collision check.
///
/// # Safety
///
/// `sk` must remain live for the accounting transition.
#[export]
unsafe extern "C" fn tcp_enter_memory_pressure(sk: *mut Sock) {
    if reach(Stage::PressureRead) {
        return;
    }
    // SAFETY: The process-wide pressure value uses atomic publication.
    let pressure = unsafe { bindings::rust_helper_tcp_write_queue_pressure() };
    if pressure != 0 {
        return;
    }
    let _ = reach(Stage::PressureNow);
    // SAFETY: The helper reads the current kernel timestamp.
    let mut value = unsafe { bindings::rust_helper_tcp_write_queue_pressure_now() };
    if value == 0 {
        value = value.wrapping_sub(1);
    }
    if reach(Stage::PressureTry) {
        return;
    }
    // SAFETY: The live socket supplies accounting context.
    unsafe { bindings::rust_helper_tcp_write_queue_try_pressure(sk, value) };
}

/// Clears TCP memory pressure and accounts its duration.
///
/// # Safety
///
/// `sk` must remain live for the accounting transition.
#[export]
unsafe extern "C" fn tcp_leave_memory_pressure(sk: *mut Sock) {
    if reach(Stage::LeaveRead) {
        return;
    }
    // SAFETY: The process-wide pressure value uses atomic publication.
    let pressure = unsafe { bindings::rust_helper_tcp_write_queue_pressure() };
    if pressure == 0 {
        return;
    }
    if reach(Stage::LeaveExchange) {
        return;
    }
    // SAFETY: The process-wide pressure value uses atomic publication.
    let start = unsafe { bindings::rust_helper_tcp_write_queue_clear_pressure() };
    if start == 0 {
        return;
    }
    let _ = reach(Stage::LeaveAccount);
    // SAFETY: The live socket supplies accounting context.
    unsafe { bindings::rust_helper_tcp_write_queue_account_pressure(sk, start) };
}

/// Reports whether unsent TCP bytes are below the writable low-water mark.
///
/// # Safety
///
/// `sk` must remain live for the complete query.
#[export]
unsafe extern "C" fn tcp_stream_memory_free(sk: *const Sock, wake: c_int) -> bool {
    if reach(Stage::StreamSeq) {
        return false;
    }
    // SAFETY: The live socket supplies its published sequence values.
    let write_seq = unsafe { bindings::rust_helper_tcp_write_queue_write_seq(sk) };
    // SAFETY: The live socket supplies its published send sequence.
    let snd_nxt = unsafe { bindings::rust_helper_tcp_write_queue_snd_nxt(sk) };
    let mut notsent = write_seq.wrapping_sub(snd_nxt);
    let _ = reach(Stage::StreamWake);
    if wake != 0 {
        notsent = notsent.wrapping_mul(2);
    }
    let _ = reach(Stage::StreamLowat);
    // SAFETY: The live socket supplies its notsent low-water mark.
    notsent < unsafe { bindings::rust_helper_tcp_write_queue_notsent_lowat(sk) }
}

/// Schedules stream write memory, with bounded fallback under pressure.
///
/// # Safety
///
/// `sk` must remain live for the complete accounting transition.
#[export]
unsafe extern "C" fn tcp_wmem_schedule(sk: *mut Sock, copy: c_int) -> c_int {
    if reach(Stage::WmemTry) {
        return 0;
    }
    // SAFETY: The live socket owns its stream-memory accounting state.
    if unsafe { bindings::rust_helper_tcp_write_queue_wmem_schedule(sk, copy) } {
        return copy;
    }
    let _ = reach(Stage::WmemMin);
    // SAFETY: The live socket supplies the minimum write-buffer limit.
    let minimum = unsafe { bindings::rust_helper_tcp_write_queue_wmem_min(sk) };
    let _ = reach(Stage::WmemQueued);
    // SAFETY: The live socket supplies its queued write memory.
    let queued = unsafe { bindings::rust_helper_tcp_write_queue_wmem_queued(sk) };
    let left = minimum - queued;
    if left > 0 {
        let _ = reach(Stage::WmemForce);
        // SAFETY: The live socket owns one forced-memory transition.
        unsafe { bindings::rust_helper_tcp_write_queue_force_schedule(sk, left.min(copy)) };
    }
    let _ = reach(Stage::WmemForward);
    // SAFETY: The live socket supplies its remaining forward allocation.
    copy.min(unsafe { bindings::rust_helper_tcp_write_queue_forward_alloc(sk) })
}

/// Marks a write skb for push and records the pushed sequence.
///
/// # Safety
///
/// `tp` and `skb` must belong to one live send transaction.
#[export]
unsafe extern "C" fn tcp_mark_push(tp: *mut TcpSock, skb: *mut Skb) {
    if reach(Stage::PushFlags) {
        return;
    }
    // SAFETY: The caller transfers the live skb into push state.
    unsafe { bindings::rust_helper_tcp_write_queue_mark_push(skb) };
    let _ = reach(Stage::PushSeq);
    // SAFETY: The live TCP socket owns the pushed sequence.
    unsafe { bindings::rust_helper_tcp_write_queue_set_pushed_seq(tp) };
}

/// Initializes and publishes a new TCP write skb.
///
/// # Safety
///
/// `sk` must be live and locked. `skb` must be unqueued and owned by the
/// caller for the complete publication transition.
#[export]
unsafe extern "C" fn tcp_skb_entail(sk: *mut Sock, skb: *mut Skb) {
    if reach(Stage::EntailEntry) {
        return;
    }
    let _ = reach(Stage::EntailSeq);
    // SAFETY: The locked socket supplies the current write sequence.
    let write_seq = unsafe { bindings::rust_helper_tcp_write_queue_write_seq(sk) };
    let _ = reach(Stage::EntailInit);
    // SAFETY: The caller owns the unqueued skb.
    unsafe { bindings::rust_helper_tcp_write_queue_init_skb(skb, write_seq) };
    let _ = reach(Stage::EntailRelease);
    // SAFETY: The caller transfers skb ownership into the write queue.
    unsafe { bindings::rust_helper_tcp_output_header_release(skb) };
    let _ = reach(Stage::EntailDecrypted);
    // SAFETY: The caller owns the live socket and unqueued skb.
    unsafe { bindings::rust_helper_tcp_output_psp_decrypted(sk, skb) };
    let _ = reach(Stage::EntailEnqueue);
    // SAFETY: The skb remains exclusively owned until this queue publication.
    unsafe { bindings::rust_helper_tcp_output_enqueue(sk, skb) };
    let _ = reach(Stage::EntailCharge);
    // SAFETY: The skb is now owned by the live write queue.
    let truesize = unsafe { bindings::rust_helper_tcp_output_skb_truesize(skb) };
    // SAFETY: The locked socket owns the newly queued skb.
    unsafe { bindings::rust_helper_tcp_output_wmem_charge(sk, truesize) };
    let _ = reach(Stage::EntailNagle);
    // SAFETY: The locked socket owns its Nagle policy.
    unsafe { bindings::rust_helper_tcp_write_queue_clear_nagle_push(sk) };
    let _ = reach(Stage::EntailIdle);
    // SAFETY: The locked socket owns idle-start policy.
    unsafe { bindings::rust_helper_tcp_write_queue_slow_start(sk) };
}

/// Purges TCP write and retransmit queues in ownership order.
///
/// # Safety
///
/// `sk` must be live and must not publish new queue entries concurrently.
#[export]
unsafe extern "C" fn tcp_write_queue_purge(sk: *mut Sock) {
    if reach(Stage::PurgeEntry) {
        return;
    }
    let _ = reach(Stage::PurgeChrono);
    // SAFETY: The live socket owns its busy chronograph.
    unsafe { bindings::rust_helper_tcp_write_queue_stop_chrono(sk) };
    loop {
        let _ = reach(Stage::PurgeDequeue);
        // SAFETY: The live socket exclusively owns its write queue here.
        let skb = unsafe { bindings::rust_helper_tcp_write_queue_dequeue(sk) };
        if skb.is_null() {
            break;
        }
        let _ = reach(Stage::PurgeAnchor);
        // SAFETY: The dequeued skb remains live and exclusively owned.
        unsafe { bindings::rust_helper_tcp_write_queue_anchor_cleanup(skb) };
        let _ = reach(Stage::PurgeFree);
        // SAFETY: The live socket and dequeued skb share ownership accounting.
        unsafe { bindings::rust_helper_tcp_write_queue_free_skb(sk, skb) };
    }
    let _ = reach(Stage::PurgeRtx);
    // SAFETY: The live socket owns its retransmit queue.
    unsafe { bindings::rust_helper_tcp_write_queue_purge_rtx(sk) };
    let _ = reach(Stage::PurgeTsorted);
    // SAFETY: The live socket owns its timestamp-sorted queue anchor.
    unsafe { bindings::rust_helper_tcp_write_queue_reset_tsorted(sk) };
    let _ = reach(Stage::PurgeHints);
    // SAFETY: The live socket owns all retransmit hints.
    unsafe { bindings::rust_helper_tcp_write_queue_clear_hints(sk) };
    let _ = reach(Stage::PurgeCounters);
    // SAFETY: The live socket owns packet and backoff counters.
    unsafe { bindings::rust_helper_tcp_write_queue_reset_counters(sk) };
}

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
/// Resets native write-queue test counters.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_write_queue_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
/// Arms the next native write-queue failure stage.
///
/// # Safety
///
/// `stage` must identify a valid native write-queue stage.
#[export]
unsafe extern "C" fn rust_tcp_write_queue_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
/// Returns one native write-queue stage counter.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_write_queue_test_count(stage: u32) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_TCP_WRITE_QUEUE_STATE_KUNIT_TEST)]
/// Returns the native write-queue failure count.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_write_queue_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
