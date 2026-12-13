// SPDX-License-Identifier: GPL-2.0

//! Native TCP loss detection and recovery state.
//!
//! Rust owns loss-bit transitions, RACK reordering windows and queue scans,
//! NewReno head selection, retransmission accounting, undo initialization,
//! recovery publication, and RACK timer decisions. C retains socket and skb
//! layouts, queue primitives, congestion-control callbacks, statistics arrays,
//! fragmentation, timers, and transport operations.

use crate::bindings;
use core::ffi::c_int;
use macros::export;

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Skb = bindings::sk_buff;
type Sock = bindings::sock;
type TcpSock = bindings::tcp_sock;

const TCP_CA_RECOVERY: u8 = bindings::tcp_ca_state_TCP_CA_Recovery as u8;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    ClearEntry = 0,
    MarkEntry,
    MarkAcked,
    MarkHint,
    MarkRetrans,
    MarkNew,
    MarkStat,
    RackTimeoutEntry,
    RackMarkEntry,
    RackMarkAdvanced,
    RackDetectEntry,
    RackDetectPacket,
    RackDetectLost,
    RackDetectTimer,
    RackReoEntry,
    RackReoPending,
    RackReoDetect,
    RackReoRecover,
    RackReoReduce,
    RackReoXmit,
    RackReoRearm,
    NewRenoEntry,
    NewRenoCondition,
    NewRenoHead,
    NewRenoFragment,
    NewRenoMark,
    RecoveryEntry,
    RecoveryCleanup,
    RecoveryStat,
    RecoveryUndo,
    RecoveryReduce,
    RecoveryState,
}

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::RecoveryState as usize + 1;

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

#[inline]
fn before(left: u32, right: u32) -> bool {
    (left.wrapping_sub(right) as i32) < 0
}

#[inline]
fn after(left: u32, right: u32) -> bool {
    before(right, left)
}

/// Returns the TCP socket paired with a live generic socket.
///
/// # Safety
///
/// `sk` must point to a live TCP socket.
#[inline]
unsafe fn tcp_sk(sk: *mut Sock) -> *mut TcpSock {
    // SAFETY: The caller supplies a live TCP socket.
    unsafe { bindings::rust_helper_tcp_loss_tp(sk) }
}

#[inline]
fn sent_after(t1: u64, t2: u64, seq1: u32, seq2: u32) -> bool {
    t1 > t2 || (t1 == t2 && after(seq1, seq2))
}

/// Computes the RACK reordering window.
///
/// # Safety
///
/// `sk` must point to a live locked TCP socket.
unsafe fn rack_reo_window(sk: *mut Sock) -> u32 {
    // SAFETY: The caller supplies a live TCP socket.
    let tp = unsafe { tcp_sk(sk) };

    // SAFETY: The socket remains live.
    if unsafe { bindings::rust_helper_tcp_loss_get_reord_seen(tp) } == 0 {
        // SAFETY: The socket remains live.
        if unsafe { bindings::rust_helper_tcp_loss_ca_state(sk) } >= TCP_CA_RECOVERY {
            return 0;
        }
        // SAFETY: The live socket owns the duplicate-ACK counter.
        let sacked_out = unsafe { bindings::rust_helper_tcp_loss_get_sacked_out(tp) };
        // SAFETY: The live socket owns the reordering threshold.
        let reordering = unsafe { bindings::rust_helper_tcp_loss_get_reordering(tp) };
        // SAFETY: The live socket supplies its network namespace.
        let dupthresh_disabled = unsafe { bindings::rust_helper_tcp_loss_dupthresh_disabled(sk) };
        if sacked_out >= reordering && !dupthresh_disabled {
            return 0;
        }
    }

    // SAFETY: The live TCP socket owns its minimum RTT sample.
    let min_rtt = unsafe { bindings::rust_helper_tcp_loss_min_rtt(tp) };
    // SAFETY: The live socket owns its reordering-window step count.
    let reo_wnd_steps =
        u32::from(unsafe { bindings::rust_helper_tcp_loss_get_rack_reo_wnd_steps(tp) });
    // SAFETY: The live socket owns its smoothed RTT sample.
    let srtt_us = unsafe { bindings::rust_helper_tcp_loss_get_srtt_us(tp) };
    (min_rtt >> 2).wrapping_mul(reo_wnd_steps).min(srtt_us >> 3)
}

/// Marks one loss account transition.
///
/// # Safety
///
/// `sk` and `skb` must remain live for the complete transition.
#[export]
unsafe extern "C" fn tcp_mark_skb_lost(sk: *mut Sock, skb: *mut Skb) {
    if reach(Stage::MarkEntry) {
        return;
    }
    // SAFETY: The caller supplies a live TCP socket and queued skb.
    let tp = unsafe { tcp_sk(sk) };
    // SAFETY: The caller supplies a live queued skb.
    let sacked_acked = unsafe { bindings::rust_helper_tcp_loss_skb_sacked_acked(skb) };
    if sacked_acked {
        let _ = reach(Stage::MarkAcked);
        return;
    }

    // SAFETY: The caller supplies a live queued skb.
    let skb_seq = unsafe { bindings::rust_helper_tcp_loss_skb_seq(skb) };
    let _ = reach(Stage::MarkHint);
    // SAFETY: The caller supplies a live TCP socket.
    let hint = unsafe { bindings::rust_helper_tcp_loss_get_retransmit_hint(tp) };
    // SAFETY: The live socket owns its retransmission counters.
    let retrans_out = unsafe { bindings::rust_helper_tcp_loss_get_retrans_out(tp) };
    // SAFETY: The live socket owns its loss counter.
    let lost_out = unsafe { bindings::rust_helper_tcp_loss_get_lost_out(tp) };
    let hint_needed = (hint.is_null() && retrans_out >= lost_out)
        || (!hint.is_null()
            && before(
                skb_seq,
                // SAFETY: A non-null retransmit hint is live under the socket lock.
                unsafe { bindings::rust_helper_tcp_loss_skb_seq(hint) },
            ));
    if hint_needed {
        // SAFETY: The live socket owns its retransmit hint.
        unsafe { bindings::rust_helper_tcp_loss_set_retransmit_hint(tp, skb) };
    }

    // SAFETY: The caller supplies a live queued skb.
    if unsafe { bindings::rust_helper_tcp_loss_skb_lost(skb) } {
        // SAFETY: The caller supplies a live queued skb.
        if unsafe { bindings::rust_helper_tcp_loss_skb_sacked_retrans(skb) } {
            if reach(Stage::MarkRetrans) {
                return;
            }
            // SAFETY: The caller supplies a live queued skb.
            let packets = unsafe { bindings::rust_helper_tcp_loss_skb_pcount(skb) };
            // SAFETY: The caller supplies a live queued skb.
            unsafe { bindings::rust_helper_tcp_loss_skb_clear_sacked_retrans(skb) };
            // SAFETY: The live socket owns its retransmission counters.
            unsafe {
                bindings::rust_helper_tcp_loss_set_retrans_out(
                    tp,
                    bindings::rust_helper_tcp_loss_get_retrans_out(tp).wrapping_sub(packets),
                )
            };
            // SAFETY: The live TCP socket supplies its network namespace.
            unsafe { bindings::rust_helper_tcp_loss_add_lostretrans_stat(sk, packets) };
            let _ = reach(Stage::MarkStat);
            // SAFETY: The live socket owns its loss counters.
            unsafe {
                bindings::rust_helper_tcp_loss_set_lost(
                    tp,
                    bindings::rust_helper_tcp_loss_get_lost(tp).wrapping_add(packets),
                )
            };
        }
    } else {
        if reach(Stage::MarkNew) {
            return;
        }
        // SAFETY: The caller supplies a live queued skb.
        let packets = unsafe { bindings::rust_helper_tcp_loss_skb_pcount(skb) };
        // SAFETY: The live socket owns its loss counters.
        unsafe {
            bindings::rust_helper_tcp_loss_set_lost_out(
                tp,
                bindings::rust_helper_tcp_loss_get_lost_out(tp).wrapping_add(packets),
            )
        };
        // SAFETY: The caller supplies a live queued skb.
        unsafe { bindings::rust_helper_tcp_loss_skb_set_lost(skb) };
        // SAFETY: The live socket owns its loss counters.
        unsafe {
            bindings::rust_helper_tcp_loss_set_lost(
                tp,
                bindings::rust_helper_tcp_loss_get_lost(tp).wrapping_add(packets),
            )
        };
        let _ = reach(Stage::MarkStat);
    }
}

/// Clears retransmission and recovery accounting.
///
/// # Safety
///
/// `tp` must belong to a live locked TCP socket.
#[export]
unsafe extern "C" fn tcp_clear_retrans(tp: *mut TcpSock) {
    if reach(Stage::ClearEntry) {
        return;
    }
    // SAFETY: The caller supplies a live locked TCP socket.
    unsafe {
        bindings::rust_helper_tcp_loss_set_retrans_out(tp, 0);
        bindings::rust_helper_tcp_loss_set_lost_out(tp, 0);
        bindings::rust_helper_tcp_loss_set_undo_marker(tp, 0);
        bindings::rust_helper_tcp_loss_set_undo_retrans(tp, -1);
        bindings::rust_helper_tcp_loss_set_sacked_out(tp, 0);
        bindings::rust_helper_tcp_loss_set_rto_stamp(tp, 0);
        bindings::rust_helper_tcp_loss_set_total_rto(tp, 0);
        bindings::rust_helper_tcp_loss_set_total_rto_recoveries(tp, 0);
        bindings::rust_helper_tcp_loss_set_total_rto_time(tp, 0);
    }
}

/// Computes the remaining time before one RACK skb is declared lost.
///
/// # Safety
///
/// `tp` and `skb` must remain live for the complete calculation.
#[export]
unsafe extern "C" fn tcp_rack_skb_timeout(tp: *mut TcpSock, skb: *mut Skb, reo_wnd: u32) -> c_int {
    if reach(Stage::RackTimeoutEntry) {
        return 0;
    }
    // SAFETY: The caller supplies a live TCP socket and skb.
    let timestamp = unsafe { bindings::rust_helper_tcp_loss_skb_timestamp_us(skb) };
    // SAFETY: The caller supplies a live TCP socket.
    let now = unsafe { bindings::rust_helper_tcp_loss_get_tcp_mstamp(tp) };
    let delta = now.saturating_sub(timestamp) as u32;
    // SAFETY: The caller supplies a live TCP socket.
    let timeout = unsafe {
        bindings::rust_helper_tcp_loss_get_rack_rtt_us(tp)
            .wrapping_add(reo_wnd)
            .wrapping_sub(delta)
    };
    timeout as c_int
}

/// Scans the timestamp-sorted queue for RACK losses.
///
/// # Safety
///
/// `sk` must remain live and locked for the complete scan.
unsafe fn rack_detect_loss(sk: *mut Sock) -> u32 {
    if reach(Stage::RackDetectEntry) {
        return 0;
    }
    // SAFETY: The caller supplies a live locked TCP socket.
    let tp = unsafe { tcp_sk(sk) };
    let mut reo_timeout = 0;
    // SAFETY: The caller supplies a live locked TCP socket.
    let reo_wnd = unsafe { rack_reo_window(sk) };
    // SAFETY: The live TCP socket owns its timestamp-sorted queue.
    let mut skb = unsafe { bindings::rust_helper_tcp_loss_tsorted_first(tp) };

    while !skb.is_null() {
        let _ = reach(Stage::RackDetectPacket);
        // SAFETY: The current skb is live in the queue owned by the socket.
        let next = unsafe { bindings::rust_helper_tcp_loss_tsorted_next(tp, skb) };
        // SAFETY: The current skb is live in the queue.
        let lost = unsafe { bindings::rust_helper_tcp_loss_skb_lost(skb) };
        // SAFETY: The current skb is live in the queue.
        let retrans = unsafe { bindings::rust_helper_tcp_loss_skb_sacked_retrans(skb) };
        if lost && !retrans {
            skb = next;
            continue;
        }

        // SAFETY: The current skb is live in the queue.
        let skb_time = unsafe { bindings::rust_helper_tcp_loss_skb_timestamp_us(skb) };
        // SAFETY: The current skb is live in the queue.
        let end_seq = unsafe { bindings::rust_helper_tcp_loss_skb_end_seq(skb) };
        // SAFETY: The caller supplies a live locked TCP socket.
        let after = unsafe {
            sent_after(
                bindings::rust_helper_tcp_loss_get_rack_mstamp(tp),
                skb_time,
                bindings::rust_helper_tcp_loss_get_rack_end_seq(tp),
                end_seq,
            )
        };
        if !after {
            break;
        }

        // SAFETY: The caller supplies a live locked TCP socket and queued skb.
        let remaining = unsafe { tcp_rack_skb_timeout(tp, skb, reo_wnd) };
        if remaining <= 0 {
            if !reach(Stage::RackDetectLost) {
                // SAFETY: The current skb is live and owned by the socket.
                unsafe { tcp_mark_skb_lost(sk, skb) };
                // SAFETY: The current skb remains live while removed from the list.
                unsafe { bindings::rust_helper_tcp_loss_tsorted_remove(skb) };
            }
        } else {
            let _ = reach(Stage::RackDetectTimer);
            reo_timeout = reo_timeout.max(remaining as u32);
        }
        skb = next;
    }
    reo_timeout
}

/// Marks RACK losses after a newer packet has been delivered.
///
/// # Safety
///
/// `sk` must remain live and locked for the complete transition.
#[export]
unsafe extern "C" fn tcp_rack_mark_lost(sk: *mut Sock) -> bool {
    if reach(Stage::RackMarkEntry) {
        return false;
    }
    // SAFETY: The caller supplies a live locked TCP socket.
    let tp = unsafe { tcp_sk(sk) };
    // SAFETY: The caller supplies a live locked TCP socket.
    if !unsafe { bindings::rust_helper_tcp_loss_rack_advanced(tp) } {
        let _ = reach(Stage::RackMarkAdvanced);
        return false;
    }
    // SAFETY: The live socket owns the RACK scan flag.
    unsafe { bindings::rust_helper_tcp_loss_set_rack_advanced(tp, false) };
    let _ = reach(Stage::RackMarkAdvanced);

    // SAFETY: The caller supplies a live locked TCP socket.
    let timeout = unsafe { rack_detect_loss(sk) };
    if timeout != 0 {
        if !reach(Stage::RackDetectTimer) {
            // SAFETY: The caller supplies a live locked TCP socket.
            unsafe { bindings::rust_helper_tcp_loss_reset_reo_timer(sk, timeout) };
        }
        return true;
    }
    false
}

/// Processes an expired RACK reordering timer.
///
/// # Safety
///
/// `sk` must remain live and locked for the complete transition.
#[export]
unsafe extern "C" fn tcp_rack_reo_timeout(sk: *mut Sock) {
    if reach(Stage::RackReoEntry) {
        return;
    }
    // SAFETY: The caller supplies a live locked TCP socket.
    let tp = unsafe { tcp_sk(sk) };
    // SAFETY: The caller supplies a live locked TCP socket.
    let prior_inflight = unsafe { bindings::rust_helper_tcp_loss_packets_in_flight(tp) };
    // SAFETY: The live socket owns its lifetime loss counter.
    let prior_lost = unsafe { bindings::rust_helper_tcp_loss_get_lost(tp) };
    let _ = reach(Stage::RackReoPending);

    let _ = reach(Stage::RackReoDetect);
    // SAFETY: The caller supplies a live locked TCP socket.
    let _ = unsafe { rack_detect_loss(sk) };
    // SAFETY: The caller supplies a live locked TCP socket.
    if prior_inflight != unsafe { bindings::rust_helper_tcp_loss_packets_in_flight(tp) } {
        let _ = reach(Stage::RackReoRecover);
        // SAFETY: The caller supplies a live locked TCP socket.
        if unsafe { bindings::rust_helper_tcp_loss_ca_state(sk) } != TCP_CA_RECOVERY {
            if !reach(Stage::RackReoRecover) {
                // SAFETY: The caller supplies a live locked TCP socket.
                unsafe { tcp_enter_recovery(sk, false) };
            }
            // SAFETY: The caller supplies a live locked TCP socket.
            if !unsafe { bindings::rust_helper_tcp_loss_ca_cong_control(sk) } {
                let _ = reach(Stage::RackReoReduce);
                // SAFETY: The live socket owns its loss counter.
                let newly_lost =
                    unsafe { bindings::rust_helper_tcp_loss_get_lost(tp).wrapping_sub(prior_lost) }
                        as c_int;
                // SAFETY: The caller supplies a live locked TCP socket.
                unsafe { bindings::rust_helper_tcp_loss_cwnd_reduction(sk, 1, newly_lost, 0) };
            }
        }
        if !reach(Stage::RackReoXmit) {
            // SAFETY: The caller supplies a live locked TCP socket.
            unsafe { bindings::tcp_xmit_retransmit_queue(sk) };
        }
    }

    // SAFETY: The caller supplies a live locked TCP socket.
    if unsafe { bindings::rust_helper_tcp_loss_reo_timer_pending(sk) } {
        let _ = reach(Stage::RackReoRearm);
        // SAFETY: The caller supplies a live locked TCP socket.
        unsafe { bindings::rust_helper_tcp_loss_rearm_rto(sk) };
    }
}

/// Marks the NewReno retransmit head lost.
///
/// # Safety
///
/// `sk` must remain live and locked for the complete transition.
#[export]
unsafe extern "C" fn tcp_newreno_mark_lost(sk: *mut Sock, snd_una_advanced: bool) {
    if reach(Stage::NewRenoEntry) {
        return;
    }
    // SAFETY: The caller supplies a live locked TCP socket.
    let tp = unsafe { tcp_sk(sk) };
    // SAFETY: The caller supplies a live locked TCP socket.
    let state = unsafe { bindings::rust_helper_tcp_loss_ca_state(sk) };
    // SAFETY: The live socket owns its duplicate-ACK counter.
    let sacked_out = unsafe { bindings::rust_helper_tcp_loss_get_sacked_out(tp) };
    // SAFETY: The live socket owns the reordering threshold.
    let reordering = unsafe { bindings::rust_helper_tcp_loss_get_reordering(tp) };
    if !((state < TCP_CA_RECOVERY && sacked_out >= reordering)
        || (state == TCP_CA_RECOVERY && snd_una_advanced))
    {
        let _ = reach(Stage::NewRenoCondition);
        return;
    }
    let _ = reach(Stage::NewRenoCondition);

    // SAFETY: The caller supplies a live locked TCP socket.
    let skb = unsafe { bindings::rust_helper_tcp_loss_rtx_head(sk) };
    if skb.is_null() {
        let _ = reach(Stage::NewRenoHead);
        return;
    }
    let _ = reach(Stage::NewRenoHead);
    // SAFETY: The live socket owns its retransmit queue head.
    if unsafe { bindings::rust_helper_tcp_loss_skb_lost(skb) } {
        return;
    }

    // SAFETY: The retransmit queue head remains live.
    let pcount = unsafe { bindings::rust_helper_tcp_loss_skb_pcount(skb) };
    // SAFETY: The retransmit queue head remains live.
    let mss = unsafe { bindings::rust_helper_tcp_loss_skb_mss(skb) };
    // SAFETY: The retransmit queue head remains live.
    let len = unsafe { bindings::rust_helper_tcp_loss_skb_len(skb) };
    let _ = reach(Stage::NewRenoFragment);
    if pcount > 1 && len > mss {
        // SAFETY: The caller holds the socket lock and owns the queued skb.
        unsafe { bindings::rust_helper_tcp_loss_fragment_newreno(sk, skb, mss) };
    }
    let _ = reach(Stage::NewRenoMark);
    // SAFETY: The socket still owns the queued head after optional fragmentation.
    unsafe { tcp_mark_skb_lost(sk, skb) };
}

/// Initializes undo accounting for a recovery transition.
///
/// # Safety
///
/// `tp` must belong to a live locked TCP socket.
unsafe fn init_undo(tp: *mut TcpSock) {
    // SAFETY: The caller supplies a live TCP socket.
    unsafe {
        bindings::rust_helper_tcp_loss_set_undo_marker(
            tp,
            bindings::rust_helper_tcp_loss_get_snd_una(tp),
        )
    };
    // SAFETY: The live socket owns its retransmission counters.
    let mut undo = unsafe { bindings::rust_helper_tcp_loss_get_retrans_out(tp) };
    // SAFETY: The live socket owns its TLP sequence marker.
    let tlp_high_seq = unsafe { bindings::rust_helper_tcp_loss_get_tlp_high_seq(tp) };
    // SAFETY: The live socket owns its TLP retransmission flag.
    let tlp_pending = unsafe { bindings::rust_helper_tcp_loss_tlp_pending(tp) };
    if tlp_high_seq != 0 && tlp_pending {
        undo = undo.wrapping_add(1);
    }
    // SAFETY: The live socket owns its undo counter.
    unsafe {
        bindings::rust_helper_tcp_loss_set_undo_retrans(
            tp,
            if undo == 0 { -1 } else { undo as c_int },
        )
    };
}

/// Initializes congestion-window reduction state.
///
/// # Safety
///
/// `sk` must remain live and locked for the complete transition.
unsafe fn init_cwnd_reduction(sk: *mut Sock) {
    // SAFETY: The caller supplies a live locked TCP socket.
    let tp = unsafe { tcp_sk(sk) };
    // SAFETY: The live socket owns its recovery counters.
    unsafe {
        bindings::rust_helper_tcp_loss_set_high_seq(
            tp,
            bindings::rust_helper_tcp_loss_get_snd_nxt(tp),
        );
        bindings::rust_helper_tcp_loss_set_tlp_high_seq(tp, 0);
        bindings::rust_helper_tcp_loss_set_snd_cwnd_cnt(tp, 0);
        bindings::rust_helper_tcp_loss_set_prior_cwnd(
            tp,
            bindings::rust_helper_tcp_loss_get_snd_cwnd(tp),
        );
        bindings::rust_helper_tcp_loss_set_prr_delivered(tp, 0);
        bindings::rust_helper_tcp_loss_set_prr_out(tp, 0);
    }
    // SAFETY: The live socket supplies its congestion-control callback.
    unsafe {
        bindings::rust_helper_tcp_loss_set_snd_ssthresh(
            tp,
            bindings::rust_helper_tcp_loss_ca_ssthresh(sk),
        )
    };
    // SAFETY: The live socket owns its ECN queue state.
    unsafe { bindings::rust_helper_tcp_loss_queue_cwr(tp) };
}

/// Enters TCP recovery and initializes congestion response.
///
/// # Safety
///
/// `sk` must remain live and locked for the complete transition.
#[export]
unsafe extern "C" fn tcp_enter_recovery(sk: *mut Sock, ece_ack: bool) {
    if reach(Stage::RecoveryEntry) {
        return;
    }
    // SAFETY: The caller supplies a live locked TCP socket.
    let tp = unsafe { tcp_sk(sk) };

    let _ = reach(Stage::RecoveryCleanup);
    // SAFETY: The caller supplies a live locked TCP socket.
    if unsafe { bindings::rust_helper_tcp_loss_get_retrans_out(tp) } == 0 {
        // SAFETY: The caller supplies a live locked TCP socket.
        let head = unsafe { bindings::rust_helper_tcp_loss_rtx_head(sk) };
        if head.is_null()
            // SAFETY: A non-null queue head remains live under the socket lock.
            || !unsafe { bindings::rust_helper_tcp_loss_skb_ever_retrans(head) }
        {
            // SAFETY: The live socket owns its retransmission stamp.
            unsafe { bindings::rust_helper_tcp_loss_set_retrans_stamp(tp, 0) };
        }
    }

    let _ = reach(Stage::RecoveryStat);
    // SAFETY: The caller supplies a live locked TCP socket.
    if unsafe { bindings::rust_helper_tcp_loss_is_reno(tp) } {
        // SAFETY: The live socket supplies its network namespace.
        unsafe { bindings::rust_helper_tcp_loss_stat_reno_recovery(sk) };
    } else {
        // SAFETY: The live socket supplies its network namespace.
        unsafe { bindings::rust_helper_tcp_loss_stat_sack_recovery(sk) };
    }

    // SAFETY: The live socket owns its recovery state.
    unsafe { bindings::rust_helper_tcp_loss_set_prior_ssthresh(tp, 0) };
    let _ = reach(Stage::RecoveryUndo);
    // SAFETY: The caller supplies a live locked TCP socket.
    unsafe { init_undo(tp) };

    // SAFETY: The caller supplies a live locked TCP socket.
    if !unsafe { bindings::rust_helper_tcp_loss_in_cwnd_reduction(sk) } {
        if !ece_ack {
            // SAFETY: The live socket supplies its current congestion state.
            unsafe {
                bindings::rust_helper_tcp_loss_set_prior_ssthresh(
                    tp,
                    bindings::rust_helper_tcp_loss_current_ssthresh(sk),
                )
            };
        }
        let _ = reach(Stage::RecoveryReduce);
        // SAFETY: The caller supplies a live locked TCP socket.
        unsafe { init_cwnd_reduction(sk) };
    }
    if reach(Stage::RecoveryState) {
        return;
    }
    // SAFETY: The live socket owns its congestion state.
    unsafe { bindings::rust_helper_tcp_loss_set_ca_state(sk, TCP_CA_RECOVERY) };
}

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
/// Resets native test counters.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_loss_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
/// Arms one one-shot native failure checkpoint.
///
/// # Safety
///
/// `stage` must identify a valid native loss stage.
#[export]
unsafe extern "C" fn rust_tcp_loss_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
/// Returns one native loss stage counter.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_loss_test_count(stage: u32) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_TCP_LOSS_RECOVERY_STATE_KUNIT_TEST)]
/// Returns the native loss failure count.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_loss_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
