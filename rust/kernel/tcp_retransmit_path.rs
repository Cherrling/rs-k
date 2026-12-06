// SPDX-License-Identifier: GPL-2.0

//! Native TCP retransmission state transitions.
//!
//! Rust owns retransmission validation, trimming, window admission, segment
//! sizing, fragmentation and collapse decisions, ECN fallback, transmit
//! ordering, accounting, queue traversal, and timer rearm decisions. C retains
//! socket and skb layouts, queue primitives, congestion-control state, route
//! rebuild, packet transmission, statistics, BPF callbacks, and timers.

use crate::bindings;
use core::ffi::c_int;
#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
use core::ffi::c_uint;
use macros::export;

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

type Skb = bindings::sk_buff;
type Sock = bindings::sock;

const EHOSTUNREACH: c_int = -(bindings::EHOSTUNREACH as c_int);
const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);

#[repr(u32)]
#[derive(Copy, Clone)]
enum Stage {
    InternalEntry = 0,
    ProbePending,
    ProbeClear,
    HostQueue,
    HostBusy,
    StartSeq,
    SynStrip,
    BadAckWarn,
    BadAck,
    TrimHead,
    TrimError,
    RebuildHeader,
    RebuildError,
    CurrentMss,
    WindowEnd,
    WindowStop,
    WindowProbe,
    Length,
    WindowCap,
    WindowRound,
    FragmentCheck,
    Fragment,
    FragmentError,
    Unclone,
    UncloneError,
    Resegment,
    CollapseCheck,
    Collapse,
    EcnPending,
    EcnFallback,
    EcnSynClear,
    PacketCount,
    Stats,
    NeedCopy,
    CopyTransmit,
    CopySent,
    DirectTransmit,
    BpfCheck,
    BpfCall,
    FailStats,
    EverRetrans,
    Trace,
    WrapperEntry,
    WrapperResult,
    MarkRetrans,
    RetransOut,
    RetransStamp,
    UndoRetrans,
    QueueEntry,
    QueueEmpty,
    QueueHead,
    QueueHint,
    QueueMaxSegs,
    QueueWalk,
    QueuePacing,
    QueueCwnd,
    QueueLimitSegs,
    QueueLostLimit,
    QueueNotLost,
    QueueHole,
    QueueCaState,
    QueueSacked,
    QueueSackedSkip,
    QueueSmall,
    QueueRetransmit,
    QueueStat,
    QueueReduction,
    QueuePrr,
    QueueHeadRearm,
    QueueTimer,
    QueueNext,
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::QueueNext as usize + 1;

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
static FORCE_COPY: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
static FORCE_HOST_BUSY: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
static TRANSPORT_RESULT: AtomicI32 = AtomicI32::new(i32::MIN);

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
fn test_transport_result() -> Option<c_int> {
    let result = TRANSPORT_RESULT.load(Ordering::Relaxed);
    (result != i32::MIN).then_some(result)
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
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

#[cfg(not(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

#[inline]
fn before(left: u32, right: u32) -> bool {
    (left.wrapping_sub(right) as i32) < 0
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Dispatches a private-head copy transmit.
///
/// # Safety
///
/// `sk` must own `skb`, and the caller must hold the TCP socket lock.
unsafe fn copy_transmit(sk: *mut Sock, skb: *mut Skb) -> c_int {
    if let Some(result) = test_transport_result() {
        return result;
    }
    // SAFETY: The caller supplies a live socket that owns the queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_copy_transmit(sk, skb) }
}

#[cfg(not(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST))]
/// Dispatches a private-head copy transmit.
///
/// # Safety
///
/// `sk` must own `skb`, and the caller must hold the TCP socket lock.
unsafe fn copy_transmit(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The caller supplies a live socket that owns the queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_copy_transmit(sk, skb) }
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Dispatches a direct skb transmit.
///
/// # Safety
///
/// `sk` must own `skb`, and the caller must hold the TCP socket lock.
unsafe fn direct_transmit(sk: *mut Sock, skb: *mut Skb) -> c_int {
    if let Some(result) = test_transport_result() {
        return result;
    }
    // SAFETY: The caller supplies a live socket that owns the queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_transmit(sk, skb) }
}

#[cfg(not(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST))]
/// Dispatches a direct skb transmit.
///
/// # Safety
///
/// `sk` must own `skb`, and the caller must hold the TCP socket lock.
unsafe fn direct_transmit(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The caller supplies a live socket that owns the queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_transmit(sk, skb) }
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Tests whether a queued skb remains in the host queue.
///
/// # Safety
///
/// `sk` must own `skb`, and the caller must hold the TCP socket lock.
unsafe fn in_host_queue(sk: *mut Sock, skb: *mut Skb) -> bool {
    if FORCE_HOST_BUSY.load(Ordering::Relaxed) {
        return true;
    }
    // SAFETY: The caller supplies a live socket that owns the queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_in_host_queue(sk, skb) }
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Tests whether private-head copying is required.
///
/// # Safety
///
/// `skb` must point to a live queued skb.
unsafe fn needs_copy(skb: *const Skb) -> bool {
    if FORCE_COPY.load(Ordering::Relaxed) {
        return true;
    }
    // SAFETY: The caller supplies a live queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_needs_copy(skb) }
}

#[cfg(not(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST))]
/// Tests whether private-head copying is required.
///
/// # Safety
///
/// `skb` must point to a live queued skb.
unsafe fn needs_copy(skb: *const Skb) -> bool {
    // SAFETY: The caller supplies a live queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_needs_copy(skb) }
}

#[cfg(not(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST))]
/// Tests whether a queued skb remains in the host queue.
///
/// # Safety
///
/// `sk` must own `skb`, and the caller must hold the TCP socket lock.
unsafe fn in_host_queue(sk: *mut Sock, skb: *mut Skb) -> bool {
    // SAFETY: The caller supplies a live socket that owns the queued skb.
    unsafe { bindings::rust_helper_tcp_retransmit_in_host_queue(sk, skb) }
}

/// Retransmits one skb after caller-side queue policy selection.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller. `skb` must belong
/// to the socket retransmit queue and remain live for the duration of the call.
#[export]
unsafe extern "C" fn __tcp_retransmit_skb(sk: *mut Sock, skb: *mut Skb, segs: c_int) -> c_int {
    let mut err = 0;
    let _ = reach(Stage::InternalEntry);

    // SAFETY: The caller supplies a live TCP socket.
    if unsafe { bindings::rust_helper_tcp_retransmit_probe_pending(sk) } {
        let _ = reach(Stage::ProbePending);
        // SAFETY: The socket remains live and locked.
        unsafe { bindings::rust_helper_tcp_retransmit_clear_probe(sk) };
        let _ = reach(Stage::ProbeClear);
    }

    // SAFETY: The queued skb remains live under the socket lock.
    let host_busy = unsafe { in_host_queue(sk, skb) };
    let _ = reach(Stage::HostQueue);
    if host_busy {
        err = EBUSY;
        let _ = reach(Stage::HostBusy);
    } else {
        loop {
            let _ = reach(Stage::StartSeq);
            // SAFETY: The queued skb and TCP socket remain live.
            let seq = unsafe { bindings::rust_helper_tcp_retransmit_skb_seq(skb) };
            // SAFETY: The TCP socket remains live.
            let snd_una = unsafe { bindings::rust_helper_tcp_retransmit_snd_una(sk) };
            if !before(seq, snd_una) {
                break;
            }

            // SAFETY: The queued skb remains live and its TCP control block is valid.
            if unsafe { bindings::rust_helper_tcp_retransmit_has_syn(skb) } {
                let _ = reach(Stage::SynStrip);
                // SAFETY: The queued skb remains live and locked.
                unsafe { bindings::rust_helper_tcp_retransmit_strip_syn(skb) };
                continue;
            }

            // SAFETY: The queued skb remains live.
            let end_seq = unsafe { bindings::rust_helper_tcp_retransmit_skb_end_seq(skb) };
            if before(end_seq, snd_una) {
                let _ = reach(Stage::BadAckWarn);
                // SAFETY: This preserves the original invariant warning.
                unsafe { bindings::rust_helper_tcp_retransmit_warn_bad_ack() };
                err = EINVAL;
                let _ = reach(Stage::BadAck);
                break;
            }

            let _ = reach(Stage::TrimHead);
            // SAFETY: The socket is locked and owns the queued skb.
            let trimmed = unsafe {
                bindings::rust_helper_tcp_retransmit_trim_head(sk, skb, snd_una.wrapping_sub(seq))
            };
            let _ = reach(Stage::TrimError);
            if trimmed != 0 {
                err = ENOMEM;
                break;
            }
            break;
        }

        if err == 0 {
            let _ = reach(Stage::RebuildHeader);
            // SAFETY: The caller holds the socket lock and the route remains live.
            let rebuild = unsafe { bindings::rust_helper_tcp_retransmit_rebuild_header(sk) };
            let _ = reach(Stage::RebuildError);
            if rebuild != 0 {
                err = EHOSTUNREACH;
            }
        }
    }

    if err == 0 {
        // SAFETY: The socket remains live and locked.
        let cur_mss = unsafe { bindings::rust_helper_tcp_retransmit_current_mss(sk) };
        let _ = reach(Stage::CurrentMss);
        // SAFETY: The TCP socket remains live and locked.
        let window_end = unsafe { bindings::rust_helper_tcp_retransmit_window_end(sk) };
        // SAFETY: The queued skb remains live.
        let seq = unsafe { bindings::rust_helper_tcp_retransmit_skb_seq(skb) };
        let mut avail_wnd = window_end.wrapping_sub(seq) as c_int;
        let _ = reach(Stage::WindowEnd);
        if avail_wnd <= 0 {
            let _ = reach(Stage::WindowStop);
            // SAFETY: The TCP socket remains live.
            let snd_una = unsafe { bindings::rust_helper_tcp_retransmit_snd_una(sk) };
            if seq != snd_una {
                err = EAGAIN;
            } else {
                let _ = reach(Stage::WindowProbe);
                avail_wnd = cur_mss as c_int;
            }
        }

        if err == 0 {
            let _ = reach(Stage::Length);
            // SAFETY: The socket remains live and locked.
            let urgent = unsafe { bindings::rust_helper_tcp_retransmit_urgent_mode(sk) };
            let packets = if urgent { 1 } else { segs as u32 };
            let mut len = cur_mss.wrapping_mul(packets) as c_int;
            if len > avail_wnd {
                let _ = reach(Stage::WindowCap);
                len = ((avail_wnd as u32 / cur_mss) * cur_mss) as c_int;
                let _ = reach(Stage::WindowRound);
                if len == 0 {
                    len = avail_wnd;
                }
            }

            // SAFETY: The queued skb remains live.
            let skb_len = unsafe { bindings::rust_helper_tcp_retransmit_skb_len(skb) };
            let _ = reach(Stage::FragmentCheck);
            if skb_len > len as u32 {
                let _ = reach(Stage::Fragment);
                // SAFETY: The socket is locked and owns the queued skb.
                let fragmented = unsafe {
                    bindings::rust_helper_tcp_retransmit_fragment(sk, skb, len as u32, cur_mss)
                };
                let _ = reach(Stage::FragmentError);
                if fragmented != 0 {
                    err = ENOMEM;
                }
            } else {
                let _ = reach(Stage::Unclone);
                // SAFETY: The queued skb remains live and owned by the socket.
                let cloned = unsafe { bindings::rust_helper_tcp_retransmit_unclone(skb) };
                let _ = reach(Stage::UncloneError);
                if cloned != 0 {
                    err = ENOMEM;
                } else {
                    // SAFETY: The socket and queued skb remain live and locked.
                    unsafe {
                        bindings::rust_helper_tcp_retransmit_resegment(sk, skb, cur_mss);
                    }
                    let _ = reach(Stage::Resegment);
                    avail_wnd = avail_wnd.min(cur_mss as c_int);
                    // SAFETY: The queued skb remains live.
                    let skb_len = unsafe { bindings::rust_helper_tcp_retransmit_skb_len(skb) };
                    if skb_len < avail_wnd as u32 {
                        let _ = reach(Stage::CollapseCheck);
                        let _ = reach(Stage::Collapse);
                        // SAFETY: The socket owns the skb and can mutate its successor.
                        unsafe {
                            bindings::rust_helper_tcp_retransmit_try_collapse(
                                sk,
                                skb,
                                avail_wnd as u32,
                            );
                        }
                    }
                }
            }
        }
    }

    if err == 0 {
        // SAFETY: The TCP socket and queued skb remain live.
        let pending = unsafe { bindings::rust_helper_tcp_retransmit_ecn_pending(sk) };
        let _ = reach(Stage::EcnPending);
        // SAFETY: The TCP socket remains live and locked.
        let should_clear =
            !pending || unsafe { bindings::rust_helper_tcp_retransmit_ecn_should_clear(sk) };
        let _ = reach(Stage::EcnFallback);
        if should_clear {
            let _ = reach(Stage::EcnSynClear);
            // SAFETY: The queued skb remains live.
            if unsafe { bindings::rust_helper_tcp_retransmit_syn_ecn(skb) } {
                // SAFETY: The socket owns the queued skb.
                unsafe {
                    bindings::rust_helper_tcp_retransmit_clear_syn_ecn(sk, skb);
                }
            }
        }

        // SAFETY: The queued skb remains live.
        let packets = unsafe { bindings::rust_helper_tcp_retransmit_pcount(skb) };
        let _ = reach(Stage::PacketCount);
        // SAFETY: The socket and queued skb remain live.
        unsafe { bindings::rust_helper_tcp_retransmit_account(sk, skb, packets) };
        let _ = reach(Stage::Stats);
        // SAFETY: The queued skb remains live.
        let copy = unsafe { needs_copy(skb) };
        let _ = reach(Stage::NeedCopy);
        if copy {
            let _ = reach(Stage::CopyTransmit);
            // SAFETY: The socket owns the queued skb and can copy its head.
            err = unsafe { copy_transmit(sk, skb) };
            if err == 0 {
                let _ = reach(Stage::CopySent);
            }
        } else {
            let _ = reach(Stage::DirectTransmit);
            // SAFETY: The socket owns the queued skb and can transmit directly.
            err = unsafe { direct_transmit(sk, skb) };
        }

        // SAFETY: The TCP socket remains live and locked.
        let bpf = unsafe { bindings::rust_helper_tcp_retransmit_bpf_enabled(sk) };
        let _ = reach(Stage::BpfCheck);
        let _ = reach(Stage::BpfCall);
        if bpf {
            // SAFETY: The socket and queued skb remain live and locked.
            unsafe { bindings::rust_helper_tcp_retransmit_bpf(sk, skb, packets, err) };
        }

        let _ = reach(Stage::FailStats);
        if err != 0 && err != EBUSY {
            // SAFETY: The TCP socket and network namespace remain live.
            unsafe { bindings::rust_helper_tcp_retransmit_fail_account(sk, packets) };
        }

        // SAFETY: The queued skb remains live.
        unsafe { bindings::rust_helper_tcp_retransmit_ever(skb) };
        let _ = reach(Stage::EverRetrans);
    }

    let _ = reach(Stage::Trace);
    // SAFETY: The socket and queued skb remain live for tracing.
    unsafe { bindings::rust_helper_tcp_retransmit_trace(sk, skb, err) };
    err
}

/// Retransmits one TCP skb and commits public retransmit accounting.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller. `skb` must belong
/// to its retransmit queue.
#[export]
unsafe extern "C" fn tcp_retransmit_skb(sk: *mut Sock, skb: *mut Skb, segs: c_int) -> c_int {
    let _ = reach(Stage::WrapperEntry);
    // SAFETY: The caller supplies a live socket and queued skb.
    let err = unsafe { __tcp_retransmit_skb(sk, skb, segs) };
    let _ = reach(Stage::WrapperResult);

    let _ = reach(Stage::MarkRetrans);
    if err == 0 {
        // SAFETY: The queued skb remains live.
        unsafe { bindings::rust_helper_tcp_retransmit_debug_leak(skb) };
        // SAFETY: The socket owns the queued skb.
        unsafe { bindings::rust_helper_tcp_retransmit_mark_retrans(skb) };
    }

    // SAFETY: The queued skb remains live.
    let packets = unsafe { bindings::rust_helper_tcp_retransmit_pcount(skb) };
    let _ = reach(Stage::RetransOut);
    if err == 0 {
        // SAFETY: The TCP socket remains live and locked.
        unsafe { bindings::rust_helper_tcp_retransmit_add_out(sk, packets) };
    }

    let _ = reach(Stage::RetransStamp);
    // SAFETY: The TCP socket remains live and locked.
    if unsafe { bindings::rust_helper_tcp_retransmit_retrans_stamp(sk) } == 0 {
        // SAFETY: The socket and queued skb remain live.
        let stamp = unsafe { bindings::rust_helper_tcp_retransmit_stamp(sk, skb) };
        // SAFETY: The TCP socket remains live and locked.
        unsafe { bindings::rust_helper_tcp_retransmit_set_retrans_stamp(sk, stamp) };
    }

    let _ = reach(Stage::UndoRetrans);
    // SAFETY: The TCP socket remains live and locked.
    let undo = unsafe { bindings::rust_helper_tcp_retransmit_undo(sk) };
    if undo < 0 {
        // SAFETY: The TCP socket remains live and locked.
        unsafe { bindings::rust_helper_tcp_retransmit_set_undo(sk, 0) };
    }
    // SAFETY: The TCP socket remains live and locked.
    unsafe { bindings::rust_helper_tcp_retransmit_add_undo(sk, packets) };
    err
}

/// Continues retransmission after a timeout within congestion-window limits.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn tcp_xmit_retransmit_queue(sk: *mut Sock) {
    let _ = reach(Stage::QueueEntry);
    // SAFETY: The caller supplies a live TCP socket.
    if unsafe { bindings::rust_helper_tcp_retransmit_queue_packets_out(sk) } == 0 {
        let _ = reach(Stage::QueueEmpty);
        return;
    }
    let _ = reach(Stage::QueueEmpty);

    // SAFETY: The socket remains live and locked.
    let head = unsafe { bindings::rust_helper_tcp_retransmit_queue_head(sk) };
    let _ = reach(Stage::QueueHead);
    // SAFETY: The socket remains live and locked.
    let mut skb = unsafe { bindings::rust_helper_tcp_retransmit_queue_initial(sk) };
    // SAFETY: The socket remains live and locked.
    let max_segs = unsafe { bindings::rust_helper_tcp_retransmit_queue_max_segs(sk) };
    let _ = reach(Stage::QueueMaxSegs);
    let mut hole = false;
    let mut rearm_timer = false;

    while !skb.is_null() {
        let _ = reach(Stage::QueueWalk);
        // SAFETY: The socket remains live and locked.
        let pacing = unsafe { bindings::rust_helper_tcp_retransmit_queue_pacing(sk) };
        let _ = reach(Stage::QueuePacing);
        if pacing {
            break;
        }

        if !hole {
            // SAFETY: The live skb becomes the queue traversal hint.
            unsafe { bindings::rust_helper_tcp_retransmit_queue_set_hint(sk, skb) };
            let _ = reach(Stage::QueueHint);
        }

        // SAFETY: The socket remains live and locked.
        let mut segs = unsafe { bindings::rust_helper_tcp_retransmit_queue_cwnd_quota(sk) };
        let _ = reach(Stage::QueueCwnd);
        if segs <= 0 {
            break;
        }
        segs = segs.min(max_segs as c_int);
        let _ = reach(Stage::QueueLimitSegs);

        // SAFETY: The socket remains live and locked.
        let lost_limit = unsafe { bindings::rust_helper_tcp_retransmit_queue_lost_limit(sk) };
        let _ = reach(Stage::QueueLostLimit);
        if lost_limit {
            break;
        }

        // SAFETY: The queued skb remains live.
        let lost = unsafe { bindings::rust_helper_tcp_retransmit_queue_is_lost(skb) };
        let _ = reach(Stage::QueueNotLost);
        if !lost {
            // SAFETY: The queued skb remains live.
            let sacked_retrans =
                unsafe { bindings::rust_helper_tcp_retransmit_queue_sacked_retrans(skb) };
            // SAFETY: The queued skb remains live.
            let sacked_acked =
                unsafe { bindings::rust_helper_tcp_retransmit_queue_sacked_acked(skb) };
            let _ = reach(Stage::QueueHole);
            if !hole && !sacked_retrans && !sacked_acked {
                hole = true;
            }
            // SAFETY: The socket remains live and locked.
            skb = unsafe { bindings::rust_helper_tcp_retransmit_queue_next(skb) };
            let _ = reach(Stage::QueueNext);
            continue;
        }

        // SAFETY: The socket remains live and locked.
        let loss = unsafe { bindings::rust_helper_tcp_retransmit_queue_ca_loss(sk) };
        let _ = reach(Stage::QueueCaState);
        // SAFETY: The queued skb remains live.
        let sacked_acked = unsafe { bindings::rust_helper_tcp_retransmit_queue_sacked_acked(skb) };
        // SAFETY: The queued skb remains live.
        let sacked_retrans =
            unsafe { bindings::rust_helper_tcp_retransmit_queue_sacked_retrans(skb) };
        let _ = reach(Stage::QueueSacked);
        let _ = reach(Stage::QueueSackedSkip);
        if sacked_acked || sacked_retrans {
            // SAFETY: The socket remains live and locked.
            skb = unsafe { bindings::rust_helper_tcp_retransmit_queue_next(skb) };
            let _ = reach(Stage::QueueNext);
            continue;
        }

        // SAFETY: The socket and queued skb remain live and locked.
        if unsafe { bindings::rust_helper_tcp_retransmit_queue_small(sk, skb) } {
            let _ = reach(Stage::QueueSmall);
            break;
        }
        let _ = reach(Stage::QueueSmall);

        let _ = reach(Stage::QueueRetransmit);
        // SAFETY: The socket owns the queued skb.
        if unsafe { tcp_retransmit_skb(sk, skb, segs) } != 0 {
            break;
        }

        // SAFETY: The socket and queued skb remain live.
        unsafe { bindings::rust_helper_tcp_retransmit_queue_add_stat(sk, skb, loss) };
        let _ = reach(Stage::QueueStat);
        // SAFETY: The socket remains live and locked.
        let reduction = unsafe { bindings::rust_helper_tcp_retransmit_queue_in_reduction(sk) };
        let _ = reach(Stage::QueueReduction);
        if reduction {
            // SAFETY: The queued skb remains live.
            let packets = unsafe { bindings::rust_helper_tcp_retransmit_pcount(skb) };
            // SAFETY: The socket remains live and locked.
            unsafe { bindings::rust_helper_tcp_retransmit_queue_add_prr(sk, packets) };
            let _ = reach(Stage::QueuePrr);
        }

        let _ = reach(Stage::QueueHeadRearm);
        // SAFETY: The socket, queue head, and current skb remain live.
        let is_head =
            unsafe { bindings::rust_helper_tcp_retransmit_queue_head_match(sk, head, skb) };
        // SAFETY: The socket remains live and locked.
        let reo = unsafe { bindings::rust_helper_tcp_retransmit_queue_reo_pending(sk) };
        if is_head && !reo {
            rearm_timer = true;
        }

        // SAFETY: The socket remains live and locked.
        skb = unsafe { bindings::rust_helper_tcp_retransmit_queue_next(skb) };
        let _ = reach(Stage::QueueNext);
    }

    if rearm_timer {
        let _ = reach(Stage::QueueTimer);
        // SAFETY: The socket remains live and locked.
        unsafe { bindings::rust_helper_tcp_retransmit_queue_rearm(sk) };
    }
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Resets native test counters.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_retransmit_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    FORCE_COPY.store(false, Ordering::Relaxed);
    FORCE_HOST_BUSY.store(false, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Arms one one-shot native failure checkpoint.
///
/// # Safety
///
/// `stage` must identify a valid native failure stage. The caller must serialize
/// with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_retransmit_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Forces private-head copy selection for deterministic stage coverage.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_retransmit_test_set_copy(copy: bool) {
    FORCE_COPY.store(copy, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Forces the host-queue observation for deterministic stage coverage.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_retransmit_test_set_host_busy(busy: bool) {
    FORCE_HOST_BUSY.store(busy, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Selects a deterministic result for the terminal transmit boundary.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_retransmit_test_set_transport(result: c_int) {
    TRANSPORT_RESULT.store(result, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Returns the observation count for one native stage.
///
/// # Safety
///
/// `stage` must identify a valid native failure stage.
#[export]
unsafe extern "C" fn rust_tcp_retransmit_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_TCP_RETRANSMIT_PATH_KUNIT_TEST)]
/// Returns the number of armed checkpoints that fired.
///
/// # Safety
///
/// The caller must serialize with native test-control reset calls.
#[export]
unsafe extern "C" fn rust_tcp_retransmit_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
