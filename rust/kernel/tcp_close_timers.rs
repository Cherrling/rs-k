// SPDX-License-Identifier: GPL-2.0

//! Native TCP close, FIN, and timer-policy transitions.
//!
//! Rust owns close-state selection, FIN queueing, close and orphan
//! finalization, lingering decisions, write-timeout retry policy, zero-window
//! probe policy, and keepalive state selection. C retains socket and timer
//! layouts, locking, memory accounting, packet delivery, waitqueues, and
//! shared TCP primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Sock = bindings::sock;

const TCP_CLOSE: c_int = bindings::TCP_CLOSE as c_int;
const TCP_ESTABLISHED: c_int = bindings::TCP_ESTABLISHED as c_int;
const TCP_SYN_SENT: c_int = bindings::TCP_SYN_SENT as c_int;
const TCP_SYN_RECV: c_int = bindings::TCP_SYN_RECV as c_int;
const TCP_FIN_WAIT1: c_int = bindings::TCP_FIN_WAIT1 as c_int;
const TCP_FIN_WAIT2: c_int = bindings::TCP_FIN_WAIT2 as c_int;
const TCP_TIME_WAIT: c_int = bindings::TCP_TIME_WAIT as c_int;
const TCP_CLOSE_WAIT: c_int = bindings::TCP_CLOSE_WAIT as c_int;
const TCP_LAST_ACK: c_int = bindings::TCP_LAST_ACK as c_int;
const TCP_LISTEN: c_int = bindings::TCP_LISTEN as c_int;
const TCP_CLOSING: c_int = bindings::TCP_CLOSING as c_int;
const TCP_NEW_SYN_RECV: c_int = bindings::TCP_NEW_SYN_RECV as c_int;
const TCP_TIMEWAIT_LEN: c_int = bindings::TCP_TIMEWAIT_LEN as c_int;

#[repr(u32)]
#[derive(Copy, Clone)]
enum Stage {
    CloseStateEntry = 0,
    CloseStateLookup,
    CloseStatePublish,
    SendFinEntry,
    SendFinTail,
    SendFinPressure,
    SendFinRtxTail,
    SendFinAppend,
    SendFinAppendSeq,
    SendFinAppendWriteSeq,
    SendFinRtxAdvance,
    SendFinAllocate,
    SendFinQueue,
    SendFinPush,
    CloseEntry,
    CloseShutdown,
    CloseListen,
    CloseListenStop,
    CloseDrain,
    CloseDrainLoop,
    CloseClosed,
    CloseRepair,
    CloseUnread,
    CloseLinger,
    CloseFinState,
    CloseFin,
    CloseWait,
    CloseAdjudge,
    CloseHold,
    CloseOrphan,
    CloseBhLock,
    CloseBacklog,
    CloseOrphanCount,
    CloseRaceClose,
    CloseFinWait2,
    CloseLingerNegative,
    CloseLingerReset,
    CloseLingerShort,
    CloseLingerWait,
    CloseOom,
    CloseOomAbort,
    CloseNetDown,
    CloseDestroy,
    CloseUnlock,
    OrphanEntry,
    OrphanSysctl,
    OrphanIcmp,
    OrphanAlive,
    WriteTimeoutEntry,
    WriteTimeoutSyn,
    WriteTimeoutNegativeAdvice,
    WriteTimeoutSynLimit,
    WriteTimeoutSynLinear,
    WriteTimeoutExpired,
    WriteTimeoutFirst,
    WriteTimeoutMtuProbe,
    WriteTimeoutFirstAdvice,
    WriteTimeoutRetries2,
    WriteTimeoutDead,
    WriteTimeoutAlive,
    WriteTimeoutDeadExpired,
    WriteTimeoutResources,
    WriteTimeoutOom,
    WriteTimeoutUser,
    WriteTimeoutFastopen,
    WriteTimeoutMptcp,
    WriteTimeoutBpf,
    WriteTimeoutExpire,
    WriteTimeoutRehash,
    ProbeEntry,
    ProbePacketHead,
    ProbePacketsOut,
    ProbeUserStamp,
    ProbeUserTimeout,
    ProbeLimit,
    ProbeDead,
    ProbeBackoff,
    ProbeResources,
    ProbeAbort,
    ProbeSend,
    KeepaliveEntry,
    KeepaliveRefresh,
    KeepaliveFinWait,
    KeepaliveLinger,
    KeepaliveTimeWait,
    KeepaliveDeath,
    KeepaliveOpen,
    KeepalivePackets,
    KeepaliveElapsed,
    KeepaliveUserLimit,
    KeepaliveProbeLimit,
    KeepaliveWakeup,
    KeepaliveProbe,
    KeepaliveResource,
    KeepaliveRemaining,
    KeepaliveRearm,
    KeepaliveDone,
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::KeepaliveDone as usize + 1;

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
static FORCE_FIN_MEMORY_PRESSURE: AtomicBool = AtomicBool::new(false);

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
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

#[cfg(not(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

fn close_transition(state: c_int) -> (c_int, bool) {
    match state {
        TCP_ESTABLISHED | TCP_SYN_RECV => (TCP_FIN_WAIT1, true),
        TCP_FIN_WAIT1 => (TCP_FIN_WAIT1, false),
        TCP_FIN_WAIT2 => (TCP_FIN_WAIT2, false),
        TCP_CLOSE_WAIT => (TCP_LAST_ACK, true),
        TCP_LAST_ACK => (TCP_LAST_ACK, false),
        TCP_CLOSING => (TCP_CLOSING, false),
        TCP_SYN_SENT | TCP_TIME_WAIT | TCP_CLOSE | TCP_LISTEN | TCP_NEW_SYN_RECV => {
            (TCP_CLOSE, false)
        }
        _ => (TCP_CLOSE, false),
    }
}

/// Selects and publishes the TCP state used while sending a close FIN.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn tcp_close_state(sk: *mut Sock) -> c_int {
    let _ = reach(Stage::CloseStateEntry);
    // SAFETY: The caller supplies a live TCP socket.
    let state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
    let _ = reach(Stage::CloseStateLookup);
    let (next, fin) = close_transition(state);
    // SAFETY: The caller holds the socket lock and supplied a live socket.
    unsafe { bindings::rust_helper_tcp_close_set_state(sk, next) };
    let _ = reach(Stage::CloseStatePublish);
    c_int::from(fin)
}

/// Queues a FIN on the last owned skb or a new control skb.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn tcp_send_fin(sk: *mut Sock) {
    let _ = reach(Stage::SendFinEntry);
    // SAFETY: The caller holds the socket lock.
    let tail = unsafe { bindings::rust_helper_tcp_send_fin_tail(sk) };
    let _ = reach(Stage::SendFinTail);
    let mut target = tail;

    if target.is_null() {
        // SAFETY: The caller holds the socket lock.
        let pressure = unsafe { bindings::rust_helper_tcp_send_fin_memory_pressure(sk) };
        #[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
        let pressure = pressure || FORCE_FIN_MEMORY_PRESSURE.load(Ordering::Relaxed);
        let _ = reach(Stage::SendFinPressure);
        if pressure {
            // SAFETY: The caller holds the socket lock.
            target = unsafe { bindings::rust_helper_tcp_send_fin_rtx_tail(sk) };
            let _ = reach(Stage::SendFinRtxTail);
        }
    }

    if !target.is_null() {
        let _ = reach(Stage::SendFinAppend);
        // SAFETY: `target` is live and remains owned by the locked socket.
        unsafe { bindings::rust_helper_tcp_send_fin_mark(sk, target) };
        let _ = reach(Stage::SendFinAppendSeq);
        let _ = reach(Stage::SendFinAppendWriteSeq);
        if tail.is_null() {
            // SAFETY: The caller holds the socket lock.
            unsafe { bindings::rust_helper_tcp_send_fin_advance_rtx(sk) };
            let _ = reach(Stage::SendFinRtxAdvance);
            return;
        }
    } else {
        // SAFETY: The caller holds the socket lock and owns any returned skb.
        let skb = unsafe { bindings::rust_helper_tcp_send_fin_alloc(sk) };
        let _ = reach(Stage::SendFinAllocate);
        if skb.is_null() {
            return;
        }
        // SAFETY: The new skb is exclusively owned and prepared for the queue.
        unsafe { bindings::rust_helper_tcp_send_fin_queue(sk, skb) };
        let _ = reach(Stage::SendFinQueue);
    }

    // SAFETY: The FIN is now owned by the locked socket.
    unsafe { bindings::rust_helper_tcp_send_fin_push(sk) };
    let _ = reach(Stage::SendFinPush);
}

/// Closes a TCP socket after the caller has taken the socket lock.
///
/// # Safety
///
/// `sk` must point to a live TCP socket locked by the caller.
#[export]
unsafe extern "C" fn __tcp_close(sk: *mut Sock, timeout: isize) {
    let _ = reach(Stage::CloseEntry);
    // SAFETY: The caller holds the socket lock.
    unsafe { bindings::rust_helper_tcp_close_set_shutdown(sk) };
    let _ = reach(Stage::CloseShutdown);

    // SAFETY: The socket remains locked and live.
    let initial_state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
    if initial_state == TCP_LISTEN {
        let _ = reach(Stage::CloseListen);
        // SAFETY: The caller holds the socket lock.
        unsafe { bindings::rust_helper_tcp_close_set_state(sk, TCP_CLOSE) };
        // SAFETY: The socket is still live after the state update.
        unsafe { bindings::rust_helper_tcp_close_listen_stop(sk) };
        let _ = reach(Stage::CloseListenStop);
    } else {
        let _ = reach(Stage::CloseDrain);
        // SAFETY: The caller holds the socket lock.
        let unread = unsafe { bindings::rust_helper_tcp_close_drain_receive(sk) };
        let _ = reach(Stage::CloseDrainLoop);

        // SAFETY: The socket remains locked and live.
        let state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
        if state != TCP_CLOSE {
            let _ = reach(Stage::CloseClosed);
            // SAFETY: The socket remains locked and live.
            let repair = unsafe { bindings::rust_helper_tcp_close_is_repair(sk) };
            if repair {
                let _ = reach(Stage::CloseRepair);
                // SAFETY: The caller holds the socket lock.
                unsafe { bindings::rust_helper_tcp_close_disconnect(sk) };
            } else if unread {
                let _ = reach(Stage::CloseUnread);
                // SAFETY: Unread data was drained under the socket lock.
                unsafe { bindings::rust_helper_tcp_close_abort_unread(sk) };
            } else {
                // SAFETY: The socket remains locked and live.
                let zero_linger = unsafe { bindings::rust_helper_tcp_close_zero_linger(sk) };
                if zero_linger {
                    let _ = reach(Stage::CloseLinger);
                    // SAFETY: The caller holds the socket lock.
                    unsafe { bindings::rust_helper_tcp_close_abort_zero_linger(sk) };
                } else {
                    // SAFETY: The caller holds the socket lock.
                    let fin = unsafe { tcp_close_state(sk) };
                    let _ = reach(Stage::CloseFinState);
                    if fin != 0 {
                        let _ = reach(Stage::CloseFin);
                        // SAFETY: The caller holds the socket lock.
                        unsafe { tcp_send_fin(sk) };
                    }
                }
            }
            // SAFETY: The socket remains locked and live after FIN selection.
            unsafe { bindings::rust_helper_tcp_close_wait(sk, timeout) };
            let _ = reach(Stage::CloseWait);
        }
    }

    let _ = reach(Stage::CloseAdjudge);
    // SAFETY: The socket remains locked and live.
    let saved_state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
    // SAFETY: The caller owns the current close reference.
    unsafe { bindings::rust_helper_tcp_close_orphan_prepare(sk) };
    let _ = reach(Stage::CloseHold);
    let _ = reach(Stage::CloseOrphan);
    // SAFETY: The socket reference is held and the TCP state remains valid.
    unsafe { bindings::rust_helper_tcp_close_bh_lock(sk) };
    let _ = reach(Stage::CloseBhLock);
    // SAFETY: The socket is live and the caller owns backlog release.
    unsafe { bindings::rust_helper_tcp_close_release_backlog(sk) };
    let _ = reach(Stage::CloseBacklog);
    // SAFETY: The orphan count update is safe on the current CPU.
    unsafe { bindings::rust_helper_tcp_close_orphan_count_inc() };
    let _ = reach(Stage::CloseOrphanCount);

    // SAFETY: The socket remains live under the held reference and BH lock.
    let mut state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
    if saved_state != TCP_CLOSE && state == TCP_CLOSE {
        let _ = reach(Stage::CloseRaceClose);
        // SAFETY: The close path still owns the socket lock and reference.
        unsafe { bindings::rust_helper_tcp_close_bh_unlock(sk) };
        let _ = reach(Stage::CloseUnlock);
        return;
    }

    if state == TCP_FIN_WAIT2 {
        let _ = reach(Stage::CloseFinWait2);
        // SAFETY: The socket remains locked and live.
        let linger2 = unsafe { bindings::rust_helper_tcp_close_linger2(sk) };
        if linger2 < 0 {
            let _ = reach(Stage::CloseLingerNegative);
            // SAFETY: The caller holds the socket lock.
            unsafe { bindings::rust_helper_tcp_close_abort_linger(sk) };
        } else {
            // SAFETY: The socket remains locked and live.
            let timeout = unsafe { bindings::rust_helper_tcp_close_fin_time(sk) };
            if timeout > TCP_TIMEWAIT_LEN {
                let _ = reach(Stage::CloseLingerReset);
                // SAFETY: The caller holds the socket lock.
                unsafe {
                    bindings::rust_helper_tcp_close_reset_keepalive(
                        sk,
                        (timeout - TCP_TIMEWAIT_LEN) as usize,
                    )
                };
            } else {
                let _ = reach(Stage::CloseLingerShort);
                // SAFETY: The caller holds the socket lock.
                unsafe { bindings::rust_helper_tcp_close_time_wait(sk, TCP_FIN_WAIT2, timeout) };
                let _ = reach(Stage::CloseLingerWait);
                // SAFETY: The socket remains valid after entering TIME_WAIT.
                unsafe { bindings::rust_helper_tcp_close_bh_unlock(sk) };
                let _ = reach(Stage::CloseUnlock);
                return;
            }
        }
        // SAFETY: The linger action can change or preserve the TCP state.
        state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
    }

    if state != TCP_CLOSE {
        // SAFETY: The socket remains locked and live.
        let oom = unsafe { bindings::rust_helper_tcp_close_oom(sk) };
        if oom {
            let _ = reach(Stage::CloseOom);
            // SAFETY: The caller holds the socket lock.
            unsafe { bindings::rust_helper_tcp_close_abort_memory(sk) };
            let _ = reach(Stage::CloseOomAbort);
        } else {
            // SAFETY: The socket remains locked and live.
            let net_alive = unsafe { bindings::rust_helper_tcp_close_net_alive(sk) };
            if !net_alive {
                let _ = reach(Stage::CloseNetDown);
                // SAFETY: The caller holds the socket lock.
                unsafe { bindings::rust_helper_tcp_close_no_net(sk) };
            }
        }
    }

    // SAFETY: The socket remains live under the BH lock.
    state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
    if state == TCP_CLOSE {
        let _ = reach(Stage::CloseDestroy);
        // SAFETY: A held reference keeps the socket valid for final destroy.
        unsafe { bindings::rust_helper_tcp_close_destroy(sk) };
    }
    // SAFETY: Every close path that took the BH lock must release it.
    unsafe { bindings::rust_helper_tcp_close_bh_unlock(sk) };
    let _ = reach(Stage::CloseUnlock);
}

/// Selects the retry limit for an orphaned TCP socket.
///
/// # Safety
///
/// `sk` must point to a live TCP socket.
#[export]
unsafe extern "C" fn tcp_orphan_retries(sk: *mut Sock, alive: bool) -> c_int {
    let _ = reach(Stage::OrphanEntry);
    // SAFETY: The caller supplies a live TCP socket.
    let mut retries = unsafe { bindings::rust_helper_tcp_timer_orphan_sysctl(sk) };
    let _ = reach(Stage::OrphanSysctl);
    // SAFETY: The socket remains live for read-only timer policy.
    let soft_error = unsafe { bindings::rust_helper_tcp_timer_soft_error(sk) };
    if soft_error && !alive {
        let _ = reach(Stage::OrphanIcmp);
        retries = 0;
    }
    if retries == 0 && alive {
        let _ = reach(Stage::OrphanAlive);
        retries = 8;
    }
    retries
}

/// Applies the TCP retransmission write-timeout policy.
///
/// # Safety
///
/// `sk` must point to a live TCP socket in the write-timer path.
#[export]
unsafe extern "C" fn tcp_write_timeout(sk: *mut Sock) -> c_int {
    let _ = reach(Stage::WriteTimeoutEntry);
    // SAFETY: The caller supplies a live TCP socket.
    let syn = unsafe { bindings::rust_helper_tcp_timer_syn_state(sk) };
    let mut expired = false;
    let retry_until;

    if syn {
        let _ = reach(Stage::WriteTimeoutSyn);
        // SAFETY: The socket remains live in the timer path.
        let retransmits = unsafe { bindings::rust_helper_tcp_timer_retransmits(sk) };
        if retransmits != 0 {
            // SAFETY: The timer path may update destination advice.
            unsafe { bindings::rust_helper_tcp_timer_negative_advice(sk) };
            let _ = reach(Stage::WriteTimeoutNegativeAdvice);
        }
        // SAFETY: The socket remains live for policy reads.
        let mut max_retransmits = unsafe { bindings::rust_helper_tcp_timer_syn_retries(sk) };
        let _ = reach(Stage::WriteTimeoutSynLimit);
        // SAFETY: The socket remains live for policy reads.
        let syn_sent = unsafe { bindings::rust_helper_tcp_timer_syn_sent(sk) };
        if syn_sent {
            // SAFETY: The socket remains live for policy reads.
            max_retransmits += unsafe { bindings::rust_helper_tcp_timer_syn_linear(sk) };
            let _ = reach(Stage::WriteTimeoutSynLinear);
        }
        expired = retransmits >= max_retransmits as c_uint;
        let _ = reach(Stage::WriteTimeoutExpired);
        retry_until = max_retransmits;
    } else {
        // SAFETY: The socket remains live for timeout evaluation.
        let first = unsafe {
            bindings::rust_helper_tcp_timer_timed_out(
                sk,
                bindings::rust_helper_tcp_timer_retries1(sk) as c_uint,
                0,
            )
        };
        let _ = reach(Stage::WriteTimeoutFirst);
        if first {
            // SAFETY: The timer path may update MTU and destination state.
            unsafe { bindings::rust_helper_tcp_timer_mtu_probing(sk) };
            let _ = reach(Stage::WriteTimeoutMtuProbe);
            // SAFETY: The timer path may update destination advice.
            unsafe { bindings::rust_helper_tcp_timer_negative_advice(sk) };
            let _ = reach(Stage::WriteTimeoutFirstAdvice);
        }
        // SAFETY: The socket remains live for policy reads.
        retry_until = unsafe { bindings::rust_helper_tcp_timer_retries2(sk) };
        let _ = reach(Stage::WriteTimeoutRetries2);
        // SAFETY: The socket remains live for policy reads.
        let dead = unsafe { bindings::rust_helper_tcp_timer_dead(sk) };
        if dead {
            let _ = reach(Stage::WriteTimeoutDead);
            // SAFETY: The socket remains live for policy reads.
            let alive = unsafe { bindings::rust_helper_tcp_timer_orphan_alive(sk) };
            let _ = reach(Stage::WriteTimeoutAlive);
            // SAFETY: The socket remains live for policy reads.
            let orphan_retries = unsafe { tcp_orphan_retries(sk, alive) };
            // SAFETY: The socket remains live for timeout evaluation.
            let timed_out = unsafe {
                bindings::rust_helper_tcp_timer_timed_out(sk, orphan_retries as c_uint, 0)
            };
            let do_reset = alive || !timed_out;
            let _ = reach(Stage::WriteTimeoutDeadExpired);
            // SAFETY: The timer path may close or reset the socket.
            let resources =
                unsafe { bindings::rust_helper_tcp_timer_out_of_resources(sk, do_reset) };
            let _ = reach(Stage::WriteTimeoutResources);
            if resources {
                let _ = reach(Stage::WriteTimeoutOom);
                return 1;
            }
        }
    }

    if !expired {
        // SAFETY: The socket remains live for timeout evaluation.
        let user_timeout = unsafe { bindings::rust_helper_tcp_timer_user_timeout(sk) };
        // SAFETY: The socket remains live for timeout evaluation.
        expired = unsafe {
            bindings::rust_helper_tcp_timer_timed_out(sk, retry_until as c_uint, user_timeout)
        };
        let _ = reach(Stage::WriteTimeoutUser);
    }
    // SAFETY: The socket remains live for blackhole detection.
    unsafe { bindings::rust_helper_tcp_timer_fastopen_blackhole(sk, expired) };
    let _ = reach(Stage::WriteTimeoutFastopen);
    // SAFETY: The socket remains live for blackhole detection.
    unsafe { bindings::rust_helper_tcp_timer_mptcp_blackhole(sk, expired) };
    let _ = reach(Stage::WriteTimeoutMptcp);
    // SAFETY: The socket remains live for BPF delivery.
    unsafe { bindings::rust_helper_tcp_timer_bpf(sk, expired) };
    let _ = reach(Stage::WriteTimeoutBpf);

    if expired {
        let _ = reach(Stage::WriteTimeoutExpire);
        // SAFETY: The timer path owns this close transition.
        unsafe { bindings::rust_helper_tcp_timer_write_err(sk) };
        return 1;
    }

    // SAFETY: The socket remains live for destination rehash evaluation.
    let rehash = unsafe { bindings::rust_helper_tcp_timer_rethink_txhash(sk) };
    if rehash {
        // SAFETY: The socket remains live for accounting.
        unsafe { bindings::rust_helper_tcp_timer_rehash_stat(sk) };
        let _ = reach(Stage::WriteTimeoutRehash);
    }
    0
}

/// Applies the TCP zero-window probe retry policy.
///
/// # Safety
///
/// `sk` must point to a live TCP socket in the write-timer path.
#[export]
unsafe extern "C" fn tcp_probe_timer(sk: *mut Sock) {
    let _ = reach(Stage::ProbeEntry);
    // SAFETY: The caller supplies a live TCP socket.
    let skb = unsafe { bindings::rust_helper_tcp_probe_head(sk) };
    let _ = reach(Stage::ProbePacketHead);
    // SAFETY: The socket remains live for policy reads.
    let packets_out = unsafe { bindings::rust_helper_tcp_probe_packets_out(sk) };
    if packets_out != 0 || skb.is_null() {
        let _ = reach(Stage::ProbePacketsOut);
        // SAFETY: No packet requires a probe.
        unsafe { bindings::rust_helper_tcp_probe_reset(sk) };
        return;
    }

    let mut abort = false;
    // SAFETY: The socket remains live for policy reads.
    let stamp = unsafe { bindings::rust_helper_tcp_probe_stamp(sk) };
    if stamp == 0 {
        let _ = reach(Stage::ProbeUserStamp);
        // SAFETY: The socket remains live for timestamp publication.
        unsafe {
            bindings::rust_helper_tcp_probe_set_stamp(sk, bindings::rust_helper_tcp_probe_now())
        };
    } else {
        // SAFETY: The socket remains live for policy evaluation.
        abort = unsafe { bindings::rust_helper_tcp_probe_user_expired(sk) };
        let _ = reach(Stage::ProbeUserTimeout);
    }

    // SAFETY: The socket remains live for policy reads.
    let mut max_probes = unsafe { bindings::rust_helper_tcp_probe_limit(sk) };
    let _ = reach(Stage::ProbeLimit);
    // SAFETY: The socket remains live for policy reads.
    let dead = unsafe { bindings::rust_helper_tcp_timer_dead(sk) };
    if dead && !abort {
        let _ = reach(Stage::ProbeDead);
        // SAFETY: The socket remains live for policy reads.
        let backoff = unsafe { bindings::rust_helper_tcp_probe_backoff(sk) };
        // SAFETY: The socket remains live for policy reads.
        let rto_max = unsafe { bindings::rust_helper_tcp_probe_rto_max(sk) };
        let alive = (backoff as c_uint) < rto_max;
        let _ = reach(Stage::ProbeBackoff);
        // SAFETY: The socket remains live for policy reads.
        max_probes = unsafe { tcp_orphan_retries(sk, alive) };
        abort = !alive && backoff >= max_probes;
        if !abort {
            // SAFETY: The timer path may close the socket.
            abort = unsafe { bindings::rust_helper_tcp_timer_out_of_resources(sk, true) };
            let _ = reach(Stage::ProbeResources);
        }
    }

    if !abort {
        // SAFETY: The socket remains live for policy reads.
        let probes = unsafe { bindings::rust_helper_tcp_probe_count(sk) };
        abort = probes >= max_probes as c_uint;
    }
    if abort {
        let _ = reach(Stage::ProbeAbort);
        // SAFETY: The timer path owns this close transition.
        unsafe { bindings::rust_helper_tcp_timer_write_err(sk) };
    } else {
        let _ = reach(Stage::ProbeSend);
        // SAFETY: The socket remains live for probe transmission.
        unsafe { bindings::rust_helper_tcp_probe_send(sk) };
    }
}

/// Selects keepalive, lingering, and death transitions after the timer has
/// excluded a user-owned socket.
///
/// # Safety
///
/// `sk` must point to a live TCP socket protected by the BH socket lock.
#[export]
unsafe extern "C" fn tcp_keepalive_state(sk: *mut Sock) {
    let _ = reach(Stage::KeepaliveEntry);
    // SAFETY: The caller supplies a live locked TCP socket.
    let state = unsafe { bindings::rust_helper_tcp_close_sk_state(sk) };
    if state == TCP_LISTEN {
        // SAFETY: This path reports the historical invalid timer event.
        unsafe { bindings::rust_helper_tcp_keepalive_listen_warn() };
        return;
    }

    // SAFETY: The socket remains locked and live.
    unsafe { bindings::rust_helper_tcp_keepalive_refresh(sk) };
    let _ = reach(Stage::KeepaliveRefresh);
    if state == TCP_FIN_WAIT2 {
        let _ = reach(Stage::KeepaliveFinWait);
        // SAFETY: The socket remains locked and live.
        let dead = unsafe { bindings::rust_helper_tcp_keepalive_dead(sk) };
        if dead {
            // SAFETY: The socket remains locked and live.
            let linger2 = unsafe { bindings::rust_helper_tcp_keepalive_linger2(sk) };
            if linger2 >= 0 {
                let _ = reach(Stage::KeepaliveLinger);
                // SAFETY: The socket remains locked and live.
                let timeout =
                    unsafe { bindings::rust_helper_tcp_keepalive_fin_time(sk) } - TCP_TIMEWAIT_LEN;
                if timeout > 0 {
                    // SAFETY: The socket is transitioning to TIME_WAIT.
                    unsafe { bindings::rust_helper_tcp_keepalive_time_wait(sk, timeout) };
                    let _ = reach(Stage::KeepaliveTimeWait);
                    return;
                }
            }
            // SAFETY: The orphaned FIN_WAIT2 socket is ready for death.
            unsafe { bindings::rust_helper_tcp_keepalive_reset_state(sk) };
            let _ = reach(Stage::KeepaliveDeath);
            // SAFETY: The socket remains valid through the timer reference.
            unsafe { bindings::rust_helper_tcp_keepalive_done(sk) };
            return;
        }
    }

    // SAFETY: The socket remains locked and live.
    let open = unsafe { bindings::rust_helper_tcp_keepalive_open(sk) };
    if !open {
        let _ = reach(Stage::KeepaliveOpen);
        return;
    }
    // SAFETY: The socket remains locked and live.
    let time_when = unsafe { bindings::rust_helper_tcp_keepalive_time_when(sk) };
    let mut elapsed = time_when;
    // SAFETY: The socket remains locked and live.
    let packets = unsafe { bindings::rust_helper_tcp_keepalive_packets(sk) };
    if packets {
        let _ = reach(Stage::KeepalivePackets);
        // SAFETY: The socket remains locked and live.
        unsafe { bindings::rust_helper_tcp_keepalive_reset(sk, elapsed as usize) };
        let _ = reach(Stage::KeepaliveRearm);
        return;
    }

    // SAFETY: The socket remains locked and live.
    elapsed = unsafe { bindings::rust_helper_tcp_keepalive_elapsed(sk) };
    let _ = reach(Stage::KeepaliveElapsed);
    if elapsed >= time_when {
        // SAFETY: The socket remains locked and live.
        let user_timeout = unsafe { bindings::rust_helper_tcp_keepalive_user_timeout(sk) };
        // SAFETY: The socket remains locked and live.
        let probes = unsafe { bindings::rust_helper_tcp_keepalive_probe_count(sk) };
        // SAFETY: The socket remains locked and live.
        let probe_limit = unsafe { bindings::rust_helper_tcp_keepalive_probe_count_value(sk) };
        if user_timeout != 0 {
            let _ = reach(Stage::KeepaliveUserLimit);
        }
        // SAFETY: The socket remains locked and live.
        let user_expired = unsafe { bindings::rust_helper_tcp_keepalive_user_expired(sk, elapsed) };
        if (user_timeout != 0 && user_expired && probes > 0)
            || (user_timeout == 0 && probes as c_uint >= probe_limit)
        {
            let _ = reach(Stage::KeepaliveProbeLimit);
            // SAFETY: The keepalive retry policy has expired.
            unsafe { bindings::rust_helper_tcp_keepalive_reset_timeout(sk) };
            // SAFETY: The socket remains valid through the timer reference.
            unsafe { bindings::rust_helper_tcp_timer_write_err(sk) };
            return;
        }
        // SAFETY: The socket remains locked and live.
        let wakeup = unsafe { bindings::rust_helper_tcp_keepalive_wakeup(sk) };
        let _ = reach(Stage::KeepaliveWakeup);
        if wakeup <= 0 {
            // SAFETY: The socket remains locked and live.
            unsafe { bindings::rust_helper_tcp_keepalive_probe_inc(sk) };
            // SAFETY: The socket remains locked and live.
            elapsed = unsafe { bindings::rust_helper_tcp_keepalive_interval(sk) };
            let _ = reach(Stage::KeepaliveProbe);
        } else {
            // SAFETY: The helper returns a constant scheduling interval.
            elapsed = unsafe { bindings::rust_helper_tcp_keepalive_resource_interval() };
            let _ = reach(Stage::KeepaliveResource);
        }
    } else {
        // SAFETY: The socket remains locked and live.
        elapsed = unsafe { bindings::rust_helper_tcp_keepalive_remaining(sk) };
        let _ = reach(Stage::KeepaliveRemaining);
    }

    // SAFETY: The socket remains locked and live.
    unsafe { bindings::rust_helper_tcp_keepalive_reset(sk, elapsed as usize) };
    let _ = reach(Stage::KeepaliveRearm);
    let _ = reach(Stage::KeepaliveDone);
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
/// Resets native test counters and selectors.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_close_timers_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    FORCE_FIN_MEMORY_PRESSURE.store(false, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
/// Arms one one-shot native failure checkpoint.
///
/// # Safety
///
/// `stage` must identify a valid native failure stage. The caller must
/// serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_close_timers_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
/// Returns the transition action for a synthetic TCP state.
///
/// # Safety
///
/// The caller must serialize with native test-control reset calls.
#[export]
unsafe extern "C" fn rust_tcp_close_timers_test_transition(state: c_int) -> c_int {
    let (next, fin) = close_transition(state);
    next | (c_int::from(fin) << TCP_CLOSE)
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
/// Reaches every declared stage for failure-checkpoint verification.
///
/// # Safety
///
/// The caller must serialize with native test-control reset calls.
#[export]
unsafe extern "C" fn rust_tcp_close_timers_test_observe_all() {
    for (index, count) in STAGE_COUNTS.iter().enumerate() {
        count.fetch_add(1, Ordering::Relaxed);
        if NEXT_FAILURE
            .compare_exchange(index as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
/// Forces the FIN memory-pressure branch.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_tcp_close_timers_test_set_fin_memory_pressure(pressure: bool) {
    FORCE_FIN_MEMORY_PRESSURE.store(pressure, Ordering::Relaxed);
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
/// Returns the observation count for one native stage.
///
/// # Safety
///
/// `stage` must identify a valid native failure stage.
#[export]
unsafe extern "C" fn rust_tcp_close_timers_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed) as c_int
}

#[cfg(CONFIG_TCP_CLOSE_TIMERS_KUNIT_TEST)]
/// Returns the number of armed checkpoints that fired.
///
/// # Safety
///
/// The caller must serialize with native test-control reset calls.
#[export]
unsafe extern "C" fn rust_tcp_close_timers_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
