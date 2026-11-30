// SPDX-License-Identifier: GPL-2.0-only

//! Native TCP established-state receive input.
//!
//! Rust owns header prediction, the pure-ACK and data fast paths, slow-path
//! admission, timestamp recovery, checksum recovery, and transitions into
//! ACK, urgent-data, and receive-queue processing. C retains socket and skb
//! layouts, the ACK and data algorithms, PAWS validation, queues, locks,
//! statistics, tracing, timers, and packet transmission.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
};
use macros::export;

type DropReason = bindings::skb_drop_reason;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;

const DROP_NOT_SPECIFIED: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_NOT_SPECIFIED as DropReason;
const DROP_PKT_TOO_SMALL: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_PKT_TOO_SMALL as DropReason;
const DROP_TCP_CSUM: DropReason = bindings::skb_drop_reason_SKB_DROP_REASON_TCP_CSUM as DropReason;
const DROP_TCP_FLAGS: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_TCP_FLAGS as DropReason;

const FLAG_DATA: c_int = bindings::RUST_TCP_ESTABLISHED_FLAG_DATA as c_int;
const FLAG_SLOWPATH: c_int = bindings::RUST_TCP_ESTABLISHED_FLAG_SLOWPATH as c_int;
const FLAG_UPDATE_TS_RECENT: c_int = bindings::RUST_TCP_ESTABLISHED_FLAG_UPDATE_TS_RECENT as c_int;
const HP_BITS: u32 = !(bindings::TCP_RESERVED_BITS | bindings::TCP_FLAG_PSH);

const EVENT_PREDICTED: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_PREDICTED;
const EVENT_FAST_ACK: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_FAST_ACK;
const EVENT_FAST_DATA: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_FAST_DATA;
const EVENT_SLOW: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_SLOW;
const EVENT_VALIDATE: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_VALIDATE;
const EVENT_WINDOW: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_WINDOW;
const EVENT_MEMORY: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_MEMORY;
const EVENT_ACK: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_ACK;
const EVENT_DATA: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_DATA;
const EVENT_CHECKSUM: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_CHECKSUM;
const EVENT_DROP: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_DROP;
const EVENT_TS_RECENT: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_TS_RECENT;
const EVENT_RTT: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_RTT;
const EVENT_URG: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_URG;
const EVENT_READY: c_uint = bindings::RUST_TCP_ESTABLISHED_EVENT_READY;

const FAIL_FAST: c_uint = bindings::RUST_TCP_ESTABLISHED_FAIL_FAST;
const FAIL_DATA: c_uint = bindings::RUST_TCP_ESTABLISHED_FAIL_DATA;
const FAIL_SLOW: c_uint = bindings::RUST_TCP_ESTABLISHED_FAIL_SLOW;

#[cfg(CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_established_test_failure(stage) }
}

#[cfg(not(CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST)]
#[inline]
fn record_event(event: c_uint) {
    // SAFETY: The helper only updates task-scoped KUnit counters.
    unsafe { bindings::rust_helper_tcp_established_test_event(event) };
}

#[cfg(not(CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST))]
#[inline]
fn record_event(_event: c_uint) {}

#[cfg(CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST)]
#[inline]
fn record_reason(reason: DropReason) {
    // SAFETY: The helper only updates task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_established_test_reason(reason) };
}

#[cfg(not(CONFIG_TCP_ESTABLISHED_INPUT_KUNIT_TEST))]
#[inline]
fn record_reason(_reason: DropReason) {}

#[inline]
fn after(seq1: u32, seq2: u32) -> bool {
    (seq1.wrapping_sub(seq2) as i32) > 0
}

#[inline]
fn between(seq: u32, low: u32, high: u32) -> bool {
    high.wrapping_sub(low) >= seq.wrapping_sub(low)
}

/// Receives an established TCP segment.
///
/// # Safety
///
/// `sk` and `skb` must remain live for the complete receive operation. The
/// caller must satisfy the original socket lock, bottom-half, and protocol
/// state rules.
#[export]
unsafe extern "C" fn tcp_rcv_established(sk: *mut Sock, skb: *mut Skb) {
    let mut packet = MaybeUninit::<bindings::rust_tcp_established_packet>::uninit();
    // SAFETY: The live socket and skb satisfy the helper contract, and the
    // helper initializes every output field.
    unsafe { bindings::rust_helper_tcp_est_prepare(sk, skb, packet.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete packet snapshot.
    let packet = unsafe { packet.assume_init() };

    if !packet.cached_rx_dst {
        // SAFETY: The packet snapshot established that the cached route is absent.
        unsafe { bindings::rust_helper_tcp_established_rx_dst_set(sk, skb) };
    }

    // SAFETY: The caller owns the live established receive state.
    let outcome = unsafe { try_fast_path(sk, skb, &packet) };
    match outcome {
        FastOutcome::Complete => {}
        FastOutcome::SlowPath => {
            // SAFETY: Slow-path admission owns the live receive state.
            unsafe { slow_path(sk, skb, &packet, SlowStart::Admission) }
        }
        FastOutcome::Validate => {
            // SAFETY: Validation owns the live receive state.
            unsafe { slow_path(sk, skb, &packet, SlowStart::Validate) }
        }
        FastOutcome::Step5 => {
            // SAFETY: ACK and data processing own the live receive state.
            unsafe { slow_path(sk, skb, &packet, SlowStart::Process) }
        }
        FastOutcome::Checksum => {
            // SAFETY: The live socket and skb permit checksum recovery.
            unsafe { checksum_error(sk, skb) }
        }
        FastOutcome::Drop(reason) => {
            // SAFETY: No helper consumed the skb on this failure path.
            unsafe { drop_packet(sk, skb, reason) }
        }
    }
}

enum FastOutcome {
    Complete,
    SlowPath,
    Validate,
    Step5,
    Checksum,
    Drop(DropReason),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SlowStart {
    Admission,
    Validate,
    Process,
}

/// Tries the header-prediction fast path.
///
/// # Safety
///
/// `sk` and `skb` must be live and exclusively owned by the current receive
/// operation.
unsafe fn try_fast_path(
    sk: *mut Sock,
    skb: *mut Skb,
    packet: &bindings::rust_tcp_established_packet,
) -> FastOutcome {
    if (packet.flag_word & HP_BITS) != packet.pred_flags
        || packet.seq != packet.rcv_nxt
        || !between(packet.ack_seq, packet.snd_una, packet.snd_nxt)
    {
        return FastOutcome::SlowPath;
    }

    record_event(EVENT_PREDICTED);
    if injected_failure(FAIL_FAST) {
        return FastOutcome::Drop(DROP_NOT_SPECIFIED);
    }

    let timestamp_header = packet.tcp_header_len == packet.timestamp_header_len;
    let mut delta = 0;
    if timestamp_header {
        // SAFETY: Header prediction established an aligned timestamp option.
        if unsafe { !bindings::rust_helper_tcp_established_parse_timestamp(sk, skb, &mut delta) } {
            return FastOutcome::SlowPath;
        }
        if delta < 0 {
            return FastOutcome::SlowPath;
        }
    }

    let header_len = packet.tcp_header_len as u32;
    if packet.len <= header_len {
        record_event(EVENT_FAST_ACK);
        if packet.len != header_len {
            // SAFETY: The live socket owns the input error counter.
            unsafe { bindings::rust_helper_tcp_established_input_error(sk) };
            return FastOutcome::Drop(DROP_PKT_TOO_SMALL);
        }

        let mut flag = 0;
        if timestamp_header && packet.rcv_nxt == packet.rcv_wup {
            // SAFETY: The predicted timestamp is valid for this receive state.
            flag |= unsafe { bindings::rust_helper_tcp_established_replace_timestamp(sk, delta) };
            record_event(EVENT_TS_RECENT);
        }

        // SAFETY: A predicted pure ACK has already passed checksum validation.
        unsafe {
            bindings::rust_helper_tcp_established_ecn(sk, skb, 0);
            let _ = bindings::rust_helper_tcp_established_ack(sk, skb, flag);
            bindings::rust_helper_tcp_established_free(skb);
            bindings::rust_helper_tcp_established_data_snd_check(sk);
            bindings::rust_helper_tcp_established_save_rtt_tsecr(sk);
        }
        return FastOutcome::Complete;
    }

    record_event(EVENT_FAST_DATA);
    // SAFETY: The live data segment can be checksummed.
    if unsafe { bindings::rust_helper_tcp_established_checksum(skb) } {
        return FastOutcome::Checksum;
    }

    if after(
        packet.end_seq,
        packet.rcv_nxt.wrapping_add(packet.receive_window),
    ) {
        record_event(EVENT_WINDOW);
        return FastOutcome::Validate;
    }
    if packet.truesize > packet.forward_alloc {
        record_event(EVENT_MEMORY);
        return FastOutcome::Step5;
    }
    if injected_failure(FAIL_DATA) {
        return FastOutcome::Drop(DROP_NOT_SPECIFIED);
    }

    let mut flag = 0;
    if timestamp_header && packet.rcv_nxt == packet.rcv_wup {
        // SAFETY: The predicted timestamp is valid for this receive state.
        flag |= unsafe { bindings::rust_helper_tcp_established_replace_timestamp(sk, delta) };
        record_event(EVENT_TS_RECENT);
    }

    // SAFETY: The packet and receive state permit fast-path data admission.
    unsafe {
        bindings::rust_helper_tcp_established_rtt(sk, skb);
        bindings::rust_helper_tcp_established_hit_stat(sk);
        bindings::rust_helper_tcp_established_cleanup(skb);
        let _ = bindings::rust_helper_tcp_established_pull(skb, header_len);
        bindings::rust_helper_tcp_established_ecn(sk, skb, packet.len - header_len);
    }

    let mut fragstolen = false;
    // SAFETY: The skb now contains only the TCP payload and is owned by this path.
    let eaten = unsafe { bindings::rust_helper_tcp_established_queue(sk, skb, &mut fragstolen) };
    // SAFETY: Queue admission retained the receive state and current skb.
    unsafe { bindings::rust_helper_tcp_established_event_data(sk, skb) };

    let mut send_ack = true;
    if packet.ack_seq != packet.snd_una {
        record_event(EVENT_ACK);
        // SAFETY: The live socket and queued skb permit ACK processing.
        unsafe {
            let _ = bindings::rust_helper_tcp_established_ack(sk, skb, flag | FLAG_DATA);
            bindings::rust_helper_tcp_established_data_snd_check(sk);
            if !bindings::rust_helper_tcp_established_ack_scheduled(sk) {
                send_ack = false;
            }
        }
    } else {
        // SAFETY: The ordered sequence has entered the receive queue.
        unsafe { bindings::rust_helper_tcp_established_update_wl(sk, packet.seq) };
    }

    if send_ack {
        // SAFETY: Fast-path ACK selection uses the current live socket.
        unsafe { bindings::rust_helper_tcp_established_fast_ack_snd_check(sk) };
    }
    if eaten {
        // SAFETY: The consumed skb remains valid for partial free after coalescing.
        unsafe { bindings::rust_helper_tcp_established_partial_free(skb, fragstolen) };
    }
    // SAFETY: The receive queue is stable under the original socket lock.
    unsafe { bindings::rust_helper_tcp_established_data_ready(sk) };
    record_event(EVENT_READY);
    FastOutcome::Complete
}

/// Runs the established-state slow path from the selected recovery point.
///
/// # Safety
///
/// `sk` and `skb` must be live and owned by the current receive operation.
unsafe fn slow_path(
    sk: *mut Sock,
    skb: *mut Skb,
    packet: &bindings::rust_tcp_established_packet,
    start: SlowStart,
) {
    record_event(EVENT_SLOW);
    if start == SlowStart::Admission {
        if packet.len < packet.doff {
            // SAFETY: The live segment has an invalid shortened header.
            unsafe { checksum_error(sk, skb) };
            return;
        }
        // SAFETY: The live segment can be checksummed before state validation.
        if unsafe { bindings::rust_helper_tcp_established_checksum(skb) } {
            // SAFETY: The live segment failed TCP checksum validation.
            unsafe { checksum_error(sk, skb) };
            return;
        }
        if !packet.acceptable_flags {
            // SAFETY: The invalid control segment owns one skb reference.
            unsafe { drop_packet(sk, skb, DROP_TCP_FLAGS) };
            return;
        }
    }

    if start <= SlowStart::Validate {
        record_event(EVENT_VALIDATE);
        // SAFETY: Slow-path validation owns skb release on failure.
        if unsafe { !bindings::rust_helper_tcp_established_validate(sk, skb) } {
            record_event(EVENT_DROP);
            record_reason(DROP_NOT_SPECIFIED);
            return;
        }
    }
    if injected_failure(FAIL_SLOW) {
        // SAFETY: Validation success leaves the skb owned by this path.
        unsafe { drop_packet(sk, skb, DROP_NOT_SPECIFIED) };
        return;
    }

    // SAFETY: The validated live segment enters ACK and data processing.
    unsafe { bindings::rust_helper_tcp_established_ecn_payload(sk, skb) };

    record_event(EVENT_ACK);
    // SAFETY: The live socket and validated skb permit slow-path ACK processing.
    let reason = unsafe {
        bindings::rust_helper_tcp_established_ack(sk, skb, FLAG_SLOWPATH | FLAG_UPDATE_TS_RECENT)
    };
    if reason < 0 {
        // SAFETY: The ACK error requires skb drop with its encoded reason.
        unsafe {
            drop_packet(sk, skb, reason.wrapping_neg() as DropReason);
        }
        return;
    }

    // SAFETY: ACK processing left the socket and skb usable for data delivery.
    unsafe {
        bindings::rust_helper_tcp_established_rtt(sk, skb);
        bindings::rust_helper_tcp_established_urg(sk, skb);
    }
    record_event(EVENT_RTT);
    record_event(EVENT_URG);

    // SAFETY: Data-queue processing consumes the skb on every outcome.
    unsafe {
        bindings::rust_helper_tcp_established_data_queue(sk, skb);
        bindings::rust_helper_tcp_established_data_snd_check(sk);
        bindings::rust_helper_tcp_established_ack_snd_check(sk);
    }
    record_event(EVENT_DATA);
    record_event(EVENT_READY);
}

/// Handles a TCP checksum failure.
///
/// # Safety
///
/// `sk` and `skb` must be live and owned by the current receive operation.
unsafe fn checksum_error(sk: *mut Sock, skb: *mut Skb) {
    record_event(EVENT_CHECKSUM);
    // SAFETY: The live socket and skb own checksum error accounting and release.
    unsafe {
        bindings::rust_helper_tcp_established_checksum_error(sk, skb);
    }
    // SAFETY: The checksum failure leaves the skb owned by this path.
    unsafe { drop_packet(sk, skb, DROP_TCP_CSUM) };
}

/// Drops one established receive skb.
///
/// # Safety
///
/// `sk` and `skb` must be live and `skb` must not have been consumed.
unsafe fn drop_packet(sk: *mut Sock, skb: *mut Skb, reason: DropReason) {
    record_event(EVENT_DROP);
    record_reason(reason);
    // SAFETY: The caller retains the only receive-path skb ownership.
    unsafe {
        bindings::rust_helper_tcp_established_drop(sk, skb, reason);
    }
}
