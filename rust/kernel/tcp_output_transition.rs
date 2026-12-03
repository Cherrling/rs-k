// SPDX-License-Identifier: GPL-2.0

//! Native TCP output queue and send transitions.
//!
//! Rust owns MSS and size-goal selection, write-queue publication, empty-tail
//! removal, cork and autocork decisions, pending-frame and single-head
//! dispatch, and the core transmission loop. C retains socket, TCP, skb, TSO,
//! congestion-control, pacing, route, and network-device primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Gfp = bindings::gfp_t;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;

const MSG_MORE: c_int = bindings::MSG_MORE as c_int;
const MSG_OOB: c_int = bindings::MSG_OOB as c_int;
const TCP_NAGLE_CORK: c_int = bindings::TCP_NAGLE_CORK as c_int;
const TCP_NAGLE_PUSH: c_int = bindings::TCP_NAGLE_PUSH as c_int;
const TCP_CLOSE: c_int = bindings::TCP_CLOSE as c_int;
const TCP_CHRONO_RWND_LIMITED: c_int = bindings::tcp_chrono_TCP_CHRONO_RWND_LIMITED as c_int;

#[repr(u32)]
#[derive(Copy, Clone)]
enum Stage {
    SendMssEntry = 0,
    SendMssCurrent,
    SendMssSizeGoal,
    QueueEntry,
    QueueEndSeq,
    QueueWriteSeq,
    QueueHeaderRelease,
    QueueDecrypted,
    QueueEnqueue,
    QueueWmemQueued,
    QueueWmemCharge,
    RemoveEntry,
    RemoveTail,
    RemoveEmpty,
    RemoveUnlink,
    RemoveChrono,
    RemoveFree,
    PushEntry,
    PushTail,
    PushForced,
    PushMark,
    PushUrgent,
    PushAutocork,
    PushThrottle,
    PushWait,
    PushCork,
    PushDispatch,
    PendingEntry,
    PendingClosed,
    PendingWrite,
    PendingProbe,
    PushOneEntry,
    PushOneHead,
    PushOneInvariant,
    PushOneWrite,
    XmitEntry,
    XmitRefresh,
    XmitAccecn,
    XmitMtuProbe,
    XmitMaxSegs,
    XmitHead,
    XmitRepair,
    XmitPacing,
    XmitCwnd,
    XmitGrow,
    XmitTsoSegs,
    XmitSendWindow,
    XmitNagle,
    XmitDefer,
    XmitSplit,
    XmitFragment,
    XmitSmallQueue,
    XmitEmpty,
    XmitTransmit,
    XmitNewData,
    XmitMinshall,
    XmitSent,
    XmitPushOne,
    XmitRwnd,
    XmitCwndValidate,
    XmitReduction,
    XmitLossProbe,
    XmitReturnSent,
    XmitReturnStalled,
}

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::XmitReturnStalled as usize + 1;

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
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

#[cfg(not(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

/// Selects the current MSS and the transmit size goal.
///
/// # Safety
///
/// `sk` must point to a live TCP socket. `size_goal` must be a writable
/// integer pointer for the duration of the call.
#[export]
unsafe extern "C" fn tcp_send_mss(sk: *mut Sock, size_goal: *mut c_int, flags: c_int) -> c_int {
    let _ = reach(Stage::SendMssEntry);
    // SAFETY: The caller supplies a live TCP socket.
    let mss_now = unsafe { bindings::rust_helper_tcp_output_current_mss(sk) };
    let _ = reach(Stage::SendMssCurrent);
    // SAFETY: The helper reads the live TCP socket; OOB disables large sends.
    let size =
        unsafe { bindings::rust_helper_tcp_output_size_goal(sk, mss_now, flags & MSG_OOB == 0) };
    let _ = reach(Stage::SendMssSizeGoal);
    // SAFETY: The caller guarantees that `size_goal` is writable.
    unsafe { *size_goal = size as c_int };
    mss_now as c_int
}

/// Publishes a prepared skb on the TCP write queue.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller. `skb` must be a
/// live TCP write skb owned by the caller and not already queued.
#[export]
unsafe extern "C" fn tcp_queue_skb(sk: *mut Sock, skb: *mut Skb) {
    let _ = reach(Stage::QueueEntry);
    // SAFETY: The skb metadata is live and initialized by the caller.
    let end_seq = unsafe { bindings::rust_helper_tcp_output_skb_end_seq(skb) };
    let _ = reach(Stage::QueueEndSeq);
    // SAFETY: The caller holds the socket lock.
    unsafe { bindings::rust_helper_tcp_output_set_write_seq(sk, end_seq) };
    let _ = reach(Stage::QueueWriteSeq);
    // SAFETY: The caller transfers the skb to the write queue.
    unsafe { bindings::rust_helper_tcp_output_header_release(skb) };
    let _ = reach(Stage::QueueHeaderRelease);
    // SAFETY: The caller supplies a live skb prepared for TCP output.
    unsafe { bindings::rust_helper_tcp_output_psp_decrypted(sk, skb) };
    let _ = reach(Stage::QueueDecrypted);
    // SAFETY: The skb remains exclusively owned until this publication.
    unsafe { bindings::rust_helper_tcp_output_enqueue(sk, skb) };
    let _ = reach(Stage::QueueEnqueue);
    // SAFETY: The queued skb remains live and its true size is fixed here.
    let truesize = unsafe { bindings::rust_helper_tcp_output_skb_truesize(skb) };
    let _ = reach(Stage::QueueWmemQueued);
    // SAFETY: The socket is locked and the skb is now owned by its queue.
    unsafe { bindings::rust_helper_tcp_output_wmem_charge(sk, truesize) };
    let _ = reach(Stage::QueueWmemCharge);
}

/// Removes an empty skb from the tail of the TCP write queue.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn tcp_remove_empty_skb(sk: *mut Sock) {
    let _ = reach(Stage::RemoveEntry);
    // SAFETY: The caller holds the socket lock.
    let skb = unsafe { bindings::rust_helper_tcp_output_write_tail(sk) };
    let _ = reach(Stage::RemoveTail);
    if skb.is_null() {
        return;
    }
    // SAFETY: `skb` is the live write-queue tail.
    let empty = unsafe { bindings::rust_helper_tcp_output_skb_seq_equal(skb) };
    let _ = reach(Stage::RemoveEmpty);
    if !empty {
        return;
    }
    let _ = reach(Stage::RemoveUnlink);
    let _ = reach(Stage::RemoveChrono);
    let _ = reach(Stage::RemoveFree);
    // SAFETY: The empty skb is owned by the locked socket queue.
    unsafe {
        bindings::rust_helper_tcp_output_remove_empty(sk, skb);
    }
}

/// Pushes queued TCP data according to cork, urgent, and autocork state.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn tcp_push(
    sk: *mut Sock,
    flags: c_int,
    mss_now: c_int,
    nonagle: c_int,
    size_goal: c_int,
) {
    let _ = reach(Stage::PushEntry);
    // SAFETY: The caller holds the socket lock.
    let skb = unsafe { bindings::rust_helper_tcp_output_write_tail(sk) };
    let _ = reach(Stage::PushTail);
    if skb.is_null() {
        return;
    }
    // SAFETY: The socket and write skb remain live under the caller's lock.
    let forced = unsafe { bindings::rust_helper_tcp_output_forced_push(sk) };
    let _ = reach(Stage::PushForced);
    if flags & MSG_MORE == 0 || forced {
        // SAFETY: The skb is the live write-queue tail.
        unsafe { bindings::rust_helper_tcp_output_mark_push(sk, skb) };
    }
    let _ = reach(Stage::PushMark);
    // SAFETY: The caller holds the socket lock.
    unsafe { bindings::rust_helper_tcp_output_mark_urgent(sk, flags) };
    let _ = reach(Stage::PushUrgent);
    // SAFETY: The socket and write skb remain live.
    let autocork = unsafe { bindings::rust_helper_tcp_output_should_autocork(sk, skb, size_goal) };
    let _ = reach(Stage::PushAutocork);
    if autocork {
        // SAFETY: The caller holds the socket lock and may set the TSQ bit.
        unsafe { bindings::rust_helper_tcp_output_throttle_autocork(sk) };
        // SAFETY: This preserves the barrier after the optional atomic bit update.
        unsafe { bindings::rust_helper_tcp_output_autocork_barrier() };
    }
    let _ = reach(Stage::PushThrottle);
    // SAFETY: The socket and skb remain live, so the write-memory comparison is valid.
    let completed = unsafe { bindings::rust_helper_tcp_output_autocork_completed(sk, skb) };
    let _ = reach(Stage::PushWait);
    if autocork && completed {
        return;
    }
    let mut nonagle = nonagle;
    if flags & MSG_MORE != 0 {
        nonagle = TCP_NAGLE_CORK;
    }
    let _ = reach(Stage::PushCork);
    let _ = reach(Stage::PushDispatch);
    // SAFETY: The socket remains locked and all queued skbs remain live.
    unsafe {
        __tcp_push_pending_frames(sk, mss_now as c_uint, nonagle);
    }
}

/// Pushes all pending TCP frames.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn __tcp_push_pending_frames(sk: *mut Sock, cur_mss: c_uint, nonagle: c_int) {
    let _ = reach(Stage::PendingEntry);
    // SAFETY: The caller holds the socket lock.
    let state = unsafe { bindings::rust_helper_tcp_output_sk_state(sk) };
    let _ = reach(Stage::PendingClosed);
    if state == TCP_CLOSE {
        return;
    }
    let _ = reach(Stage::PendingWrite);
    // SAFETY: The socket is live, locked, and not closed.
    let gfp = unsafe { bindings::rust_helper_tcp_output_pending_gfp(sk) };
    // SAFETY: The socket is live, locked, and not closed.
    let stalled = unsafe { tcp_write_xmit(sk, cur_mss, nonagle, 0, gfp) };
    let _ = reach(Stage::PendingProbe);
    if stalled {
        // SAFETY: The caller holds the socket lock.
        unsafe { bindings::rust_helper_tcp_output_check_probe(sk) };
    }
}

/// Sends the single skb at the TCP send head.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn tcp_push_one(sk: *mut Sock, mss_now: c_uint) {
    let _ = reach(Stage::PushOneEntry);
    // SAFETY: The caller holds the socket lock.
    let skb = unsafe { bindings::rust_helper_tcp_output_send_head(sk) };
    let _ = reach(Stage::PushOneHead);
    if skb.is_null() {
        // SAFETY: This preserves the original BUG_ON precondition.
        unsafe { bindings::BUG() };
    }
    // SAFETY: `skb` is non-null after the invariant check.
    let len = unsafe { bindings::rust_helper_tcp_output_skb_len(skb) };
    let _ = reach(Stage::PushOneInvariant);
    if len < mss_now {
        // SAFETY: This preserves the original BUG_ON precondition.
        unsafe { bindings::BUG() };
    }
    let _ = reach(Stage::PushOneWrite);
    // SAFETY: The socket is locked and the send head is non-empty.
    unsafe {
        tcp_write_xmit(
            sk,
            mss_now,
            TCP_NAGLE_PUSH,
            1,
            bindings::rust_helper_tcp_output_socket_gfp(sk),
        );
    }
}

/// Runs the core TCP transmission loop.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller. The caller must
/// provide a valid MSS and allocation mask for the current execution context.
#[export]
unsafe extern "C" fn tcp_write_xmit(
    sk: *mut Sock,
    mut mss_now: c_uint,
    nonagle: c_int,
    push_one: c_int,
    gfp: Gfp,
) -> bool {
    let _ = reach(Stage::XmitEntry);
    // SAFETY: The caller holds the socket lock and supplies a live TCP socket.
    unsafe { bindings::rust_helper_tcp_output_refresh_mstamp(sk) };
    let _ = reach(Stage::XmitRefresh);
    // SAFETY: The helper only reads live TCP and socket state.
    let accecn = unsafe { bindings::rust_helper_tcp_output_accecn_beacon(sk) };
    let _ = reach(Stage::XmitAccecn);
    if accecn {
        // SAFETY: The caller holds the socket lock.
        mss_now = unsafe { bindings::rust_helper_tcp_output_current_mss(sk) };
    }

    let mut sent_pkts = 0u32;
    if push_one == 0 {
        let _ = reach(Stage::XmitMtuProbe);
        // SAFETY: The caller holds the socket lock.
        let result = unsafe { bindings::rust_helper_tcp_output_mtu_probe(sk) };
        if result == 0 {
            return false;
        }
        if result > 0 {
            sent_pkts = 1;
        }
    } else {
        let _ = reach(Stage::XmitMtuProbe);
    }

    // SAFETY: The caller holds the socket lock.
    let max_segs = unsafe { bindings::rust_helper_tcp_output_tso_segs(sk, mss_now) };
    let _ = reach(Stage::XmitMaxSegs);
    // SAFETY: The caller holds the socket lock.
    let mut skb = unsafe { bindings::rust_helper_tcp_output_send_head(sk) };
    let _ = reach(Stage::XmitHead);
    let mut is_cwnd_limited = false;
    let mut is_rwnd_limited = false;

    while !skb.is_null() {
        // SAFETY: The send head remains live under the socket lock.
        let repair = unsafe { bindings::rust_helper_tcp_output_repair_send(sk, skb, mss_now) };
        let _ = reach(Stage::XmitRepair);
        if !repair {
            // SAFETY: The caller holds the socket lock.
            let pacing = unsafe { bindings::rust_helper_tcp_output_pacing_check(sk) };
            let _ = reach(Stage::XmitPacing);
            if pacing {
                break;
            }

            // SAFETY: The caller holds the socket lock.
            let mut cwnd_quota = unsafe { bindings::rust_helper_tcp_output_cwnd_test(sk) };
            let _ = reach(Stage::XmitCwnd);
            if cwnd_quota == 0 {
                if push_one == 2 {
                    cwnd_quota = 1;
                } else {
                    break;
                }
            }
            cwnd_quota = cwnd_quota.min(max_segs);
            // SAFETY: The skb is the live send head.
            let missing = unsafe {
                bindings::rust_helper_tcp_output_missing_bytes(sk, skb, cwnd_quota, mss_now)
            };
            let _ = reach(Stage::XmitGrow);
            if missing > 0 {
                // SAFETY: The socket is locked and both skbs are live.
                unsafe { bindings::rust_helper_tcp_output_grow_skb(sk, skb, missing) };
            }

            // SAFETY: The send head is live and the MSS is valid.
            let tso_segs = unsafe { bindings::rust_helper_tcp_output_set_tso_segs(skb, mss_now) };
            let _ = reach(Stage::XmitTsoSegs);
            // SAFETY: The socket lock protects the send head and window state.
            let window_allowed =
                unsafe { bindings::rust_helper_tcp_output_send_window_test(sk, skb, mss_now) };
            let _ = reach(Stage::XmitSendWindow);
            if !window_allowed {
                is_rwnd_limited = true;
                break;
            }

            let _ = reach(Stage::XmitNagle);
            if tso_segs == 1 {
                // SAFETY: The socket and send-head skb remain live and locked.
                let last = unsafe { bindings::rust_helper_tcp_output_skb_is_last(sk, skb) };
                let nagle = if last { nonagle } else { TCP_NAGLE_PUSH };
                // SAFETY: The socket and send-head skb remain live and locked.
                let allowed =
                    unsafe { bindings::rust_helper_tcp_output_nagle_test(sk, skb, mss_now, nagle) };
                if !allowed {
                    break;
                }
            } else {
                let mut cwnd_limited = false;
                let mut rwnd_limited = false;
                let defer = if push_one == 0 {
                    // SAFETY: Output booleans are local and writable. The skb
                    // and socket remain live under the caller's lock.
                    unsafe {
                        bindings::rust_helper_tcp_output_should_defer(
                            sk,
                            skb,
                            &mut cwnd_limited,
                            &mut rwnd_limited,
                            max_segs,
                        )
                    }
                } else {
                    false
                };
                is_cwnd_limited |= cwnd_limited;
                is_rwnd_limited |= rwnd_limited;
                let _ = reach(Stage::XmitDefer);
                if defer {
                    break;
                }
            }
            if tso_segs == 1 {
                let _ = reach(Stage::XmitDefer);
            }

            let mut limit = mss_now;
            // SAFETY: The caller holds the socket lock.
            let urgent = unsafe { bindings::rust_helper_tcp_output_urgent_mode(sk) };
            if tso_segs > 1 && !urgent {
                // SAFETY: The send head and congestion window state are live.
                limit = unsafe {
                    bindings::rust_helper_tcp_output_mss_split_point(
                        sk, skb, mss_now, cwnd_quota, nonagle,
                    )
                };
            }
            let _ = reach(Stage::XmitSplit);
            // SAFETY: The skb remains the live send head.
            let len = unsafe { bindings::rust_helper_tcp_output_skb_len(skb) };
            let _ = reach(Stage::XmitFragment);
            if len > limit {
                // SAFETY: The caller holds the socket lock and the skb is live.
                let fragmented = unsafe {
                    bindings::rust_helper_tcp_output_fragment(sk, skb, limit, mss_now, gfp)
                };
                if fragmented != 0 {
                    break;
                }
            }

            // SAFETY: The skb remains the live send head.
            let small_queue =
                unsafe { bindings::rust_helper_tcp_output_small_queue_check(sk, skb) };
            let _ = reach(Stage::XmitSmallQueue);
            if small_queue {
                break;
            }
            // SAFETY: The skb remains the live send head.
            let empty = unsafe { bindings::rust_helper_tcp_output_skb_empty(skb) };
            let _ = reach(Stage::XmitEmpty);
            if empty {
                break;
            }
            // SAFETY: The skb remains live and exclusively owned by the write queue.
            let error = unsafe { bindings::rust_helper_tcp_output_transmit(sk, skb, 1, gfp) };
            let _ = reach(Stage::XmitTransmit);
            if error != 0 {
                break;
            }
        } else {
            let _ = reach(Stage::XmitPacing);
            let _ = reach(Stage::XmitCwnd);
            let _ = reach(Stage::XmitGrow);
            let _ = reach(Stage::XmitTsoSegs);
            let _ = reach(Stage::XmitSendWindow);
            let _ = reach(Stage::XmitNagle);
            let _ = reach(Stage::XmitDefer);
            let _ = reach(Stage::XmitSplit);
            let _ = reach(Stage::XmitFragment);
            let _ = reach(Stage::XmitSmallQueue);
            let _ = reach(Stage::XmitEmpty);
            let _ = reach(Stage::XmitTransmit);
        }

        // SAFETY: The sent skb is live and still owned by the socket.
        unsafe { bindings::rust_helper_tcp_output_new_data_sent(sk, skb) };
        let _ = reach(Stage::XmitNewData);
        // SAFETY: The caller holds the socket lock.
        unsafe { bindings::rust_helper_tcp_output_minshall_update(sk, mss_now, skb) };
        let _ = reach(Stage::XmitMinshall);
        // SAFETY: The sent skb remains live until queue publication completes.
        let packets = unsafe { bindings::rust_helper_tcp_output_pcount(skb) };
        sent_pkts = sent_pkts.wrapping_add(packets as u32);
        let _ = reach(Stage::XmitSent);
        if push_one != 0 {
            let _ = reach(Stage::XmitPushOne);
            break;
        }
        // SAFETY: The caller holds the socket lock and can fetch the next head.
        skb = unsafe { bindings::rust_helper_tcp_output_send_head(sk) };
    }

    let _ = reach(Stage::XmitPushOne);
    let _ = reach(Stage::XmitRwnd);
    if is_rwnd_limited {
        // SAFETY: The caller holds the socket lock.
        unsafe {
            bindings::rust_helper_tcp_output_chrono_start(sk, TCP_CHRONO_RWND_LIMITED);
        }
    } else {
        // SAFETY: The caller holds the socket lock.
        unsafe { bindings::rust_helper_tcp_output_chrono_stop(sk, TCP_CHRONO_RWND_LIMITED) };
    }

    // SAFETY: The caller holds the socket lock.
    let in_flight = unsafe { bindings::rust_helper_tcp_output_in_flight(sk) };
    // SAFETY: The caller holds the socket lock.
    let snd_cwnd = unsafe { bindings::rust_helper_tcp_output_snd_cwnd(sk) };
    is_cwnd_limited |= in_flight >= snd_cwnd;
    let _ = reach(Stage::XmitCwndValidate);
    if sent_pkts != 0 || is_cwnd_limited {
        // SAFETY: The caller holds the socket lock.
        unsafe { bindings::rust_helper_tcp_output_cwnd_validate(sk, is_cwnd_limited) };
    }

    let _ = reach(Stage::XmitReduction);
    // SAFETY: The caller holds the socket lock.
    let in_reduction = unsafe { bindings::rust_helper_tcp_output_in_reduction(sk) };
    if sent_pkts != 0 && in_reduction {
        // SAFETY: The caller holds the socket lock.
        unsafe { bindings::rust_helper_tcp_output_reduction_out(sk, sent_pkts) };
    }
    let _ = reach(Stage::XmitLossProbe);
    if sent_pkts != 0 {
        if push_one != 2 {
            // SAFETY: The caller holds the socket lock.
            unsafe { bindings::rust_helper_tcp_output_schedule_loss_probe(sk) };
        }
        let _ = reach(Stage::XmitReturnSent);
        return false;
    }

    let _ = reach(Stage::XmitReturnStalled);
    // SAFETY: The caller holds the socket lock.
    let packets_out = unsafe { bindings::rust_helper_tcp_output_packets_out(sk) };
    // SAFETY: The caller holds the socket lock.
    let write_queue_empty = unsafe { bindings::rust_helper_tcp_output_write_queue_empty(sk) };
    packets_out == 0 && !write_queue_empty
}

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
/// Resets native test counters.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_output_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
/// Arms the next native failure stage.
///
/// # Safety
///
/// `stage` must identify a valid native failure stage. The caller must
/// serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_output_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
/// Returns one native stage counter.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_output_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_TCP_OUTPUT_TRANSITION_KUNIT_TEST)]
/// Returns the native injected-failure count.
///
/// # Safety
///
/// The caller must serialize with native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_output_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
