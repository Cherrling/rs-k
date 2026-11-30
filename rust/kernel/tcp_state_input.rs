// SPDX-License-Identifier: GPL-2.0-only

//! Native TCP state receive input.
//!
//! Rust owns state dispatch, validation order, ACK error classification,
//! listener and SYN-SENT admission, SYN-RECEIVED establishment, FIN-WAIT
//! transitions, closing-state completion, urgent-data ordering, and
//! receive-queue transfer. C retains socket and skb layouts, request and
//! child algorithms, ACK and PAWS processing, timers, time-wait creation,
//! metrics, congestion-control callbacks, MPTCP options, queues, and packet
//! transmission.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
};
use macros::export;

type DropReason = bindings::skb_drop_reason;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;
type StatePacket = bindings::rust_tcp_state_packet;

const DROP_NOT_SPECIFIED: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_NOT_SPECIFIED as DropReason;
const DROP_TCP_CLOSE: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_TCP_CLOSE as DropReason;
const DROP_TCP_FLAGS: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_TCP_FLAGS as DropReason;
const DROP_TCP_RESET: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_TCP_RESET as DropReason;
const DROP_TCP_OLD_ACK: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_TCP_OLD_ACK as DropReason;
const DROP_TCP_ABORT_ON_DATA: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_TCP_ABORT_ON_DATA as DropReason;

const STATE_ESTABLISHED: c_uint = bindings::TCP_ESTABLISHED as c_uint;
const STATE_SYN_SENT: c_uint = bindings::TCP_SYN_SENT as c_uint;
const STATE_SYN_RECV: c_uint = bindings::TCP_SYN_RECV as c_uint;
const STATE_FIN_WAIT1: c_uint = bindings::TCP_FIN_WAIT1 as c_uint;
const STATE_FIN_WAIT2: c_uint = bindings::TCP_FIN_WAIT2 as c_uint;
const STATE_CLOSE: c_uint = bindings::TCP_CLOSE as c_uint;
const STATE_CLOSE_WAIT: c_uint = bindings::TCP_CLOSE_WAIT as c_uint;
const STATE_LAST_ACK: c_uint = bindings::TCP_LAST_ACK as c_uint;
const STATE_LISTEN: c_uint = bindings::TCP_LISTEN as c_uint;
const STATE_CLOSING: c_uint = bindings::TCP_CLOSING as c_uint;
const STATE_TIME_WAIT: c_uint = bindings::TCP_TIME_WAIT as c_uint;

const RCV_SHUTDOWN: c_uint = bindings::RCV_SHUTDOWN;
const SEND_SHUTDOWN: c_uint = bindings::SEND_SHUTDOWN;
const TIMEWAIT_LEN: c_int = bindings::TCP_TIMEWAIT_LEN as c_int;

const EVENT_SNAPSHOT: c_uint = bindings::RUST_TCP_STATE_EVENT_SNAPSHOT;
const EVENT_CLOSE: c_uint = bindings::RUST_TCP_STATE_EVENT_CLOSE;
const EVENT_LISTEN: c_uint = bindings::RUST_TCP_STATE_EVENT_LISTEN;
const EVENT_SYN_SENT: c_uint = bindings::RUST_TCP_STATE_EVENT_SYN_SENT;
const EVENT_FASTOPEN: c_uint = bindings::RUST_TCP_STATE_EVENT_FASTOPEN;
const EVENT_VALIDATE: c_uint = bindings::RUST_TCP_STATE_EVENT_VALIDATE;
const EVENT_ACK: c_uint = bindings::RUST_TCP_STATE_EVENT_ACK;
const EVENT_SYN_RECV: c_uint = bindings::RUST_TCP_STATE_EVENT_SYN_RECV;
const EVENT_FIN_WAIT1: c_uint = bindings::RUST_TCP_STATE_EVENT_FIN_WAIT1;
const EVENT_CLOSING: c_uint = bindings::RUST_TCP_STATE_EVENT_CLOSING;
const EVENT_LAST_ACK: c_uint = bindings::RUST_TCP_STATE_EVENT_LAST_ACK;
const EVENT_URG: c_uint = bindings::RUST_TCP_STATE_EVENT_URG;
const EVENT_DATA: c_uint = bindings::RUST_TCP_STATE_EVENT_DATA;
const EVENT_QUEUED: c_uint = bindings::RUST_TCP_STATE_EVENT_QUEUED;
const EVENT_DROP: c_uint = bindings::RUST_TCP_STATE_EVENT_DROP;
const EVENT_CONSUME: c_uint = bindings::RUST_TCP_STATE_EVENT_CONSUME;
const EVENT_READY: c_uint = bindings::RUST_TCP_STATE_EVENT_READY;

const FAIL_STATE: c_uint = bindings::RUST_TCP_STATE_FAIL_STATE;
const FAIL_DATA: c_uint = bindings::RUST_TCP_STATE_FAIL_DATA;

#[cfg(CONFIG_TCP_STATE_INPUT_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_state_test_failure(stage) }
}

#[cfg(not(CONFIG_TCP_STATE_INPUT_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_TCP_STATE_INPUT_KUNIT_TEST)]
#[inline]
fn record_event(event: c_uint) {
    // SAFETY: The helper only updates task-scoped KUnit counters.
    unsafe { bindings::rust_helper_tcp_state_test_event(event) };
}

#[cfg(not(CONFIG_TCP_STATE_INPUT_KUNIT_TEST))]
#[inline]
fn record_event(_event: c_uint) {}

#[cfg(CONFIG_TCP_STATE_INPUT_KUNIT_TEST)]
#[inline]
fn record_reason(reason: DropReason) {
    // SAFETY: The helper only updates task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_state_test_reason(reason) };
}

#[cfg(not(CONFIG_TCP_STATE_INPUT_KUNIT_TEST))]
#[inline]
fn record_reason(_reason: DropReason) {}

#[inline]
fn after(seq1: u32, seq2: u32) -> bool {
    (seq1.wrapping_sub(seq2) as i32) > 0
}

#[inline]
fn before(seq1: u32, seq2: u32) -> bool {
    (seq1.wrapping_sub(seq2) as i32) < 0
}

/// Receives a TCP segment for every state except established and time-wait.
///
/// # Safety
///
/// `sk` and `skb` must remain live for the complete receive operation. The
/// caller must satisfy the original socket lock, bottom-half, checksum, and
/// protocol state rules.
#[export]
unsafe extern "C" fn tcp_rcv_state_process(sk: *mut Sock, skb: *mut Skb) -> DropReason {
    let mut snapshot = MaybeUninit::<StatePacket>::uninit();
    // SAFETY: The caller owns a live socket and skb, and the helper initializes
    // every field in the state-packet snapshot.
    unsafe { bindings::rust_helper_tcp_state_snapshot(sk, skb, snapshot.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete snapshot.
    let packet = unsafe { snapshot.assume_init() };
    record_event(EVENT_SNAPSHOT);

    match packet.state {
        STATE_CLOSE => {
            record_event(EVENT_CLOSE);
            // SAFETY: A close-state segment owns one skb reference.
            unsafe { drop_packet(sk, skb, DROP_TCP_CLOSE) };
            return 0;
        }
        STATE_LISTEN => {
            // SAFETY: The listener branch owns a live socket and skb.
            return unsafe { listen_path(sk, skb, &packet) };
        }
        STATE_SYN_SENT => {
            record_event(EVENT_SYN_SENT);
            // SAFETY: The SYN-SENT path owns live protocol state and skb.
            return unsafe { syn_sent_path(sk, skb) };
        }
        _ => {}
    }

    // SAFETY: The selected receive state permits timestamp reset and refresh.
    unsafe { bindings::rust_helper_tcp_state_prepare(sk) };

    if packet.has_fastopen_req {
        record_event(EVENT_FASTOPEN);
        let mut reason = DROP_NOT_SPECIFIED;
        // SAFETY: The snapshot established that a Fast Open request exists.
        if unsafe { !bindings::rust_helper_tcp_state_fastopen(sk, skb, &mut reason) } {
            // SAFETY: Fast Open rejection leaves the skb owned by this path.
            unsafe { drop_packet(sk, skb, reason) };
            return 0;
        }
    }

    if !packet.ack && !packet.rst && !packet.syn {
        // SAFETY: Invalid control flags leave the skb owned by this path.
        unsafe { drop_packet(sk, skb, DROP_TCP_FLAGS) };
        return 0;
    }

    record_event(EVENT_VALIDATE);
    // SAFETY: Slow-path validation owns skb release on failure.
    if unsafe { !bindings::rust_helper_tcp_state_validate(sk, skb) } {
        return 0;
    }

    if injected_failure(FAIL_STATE) {
        // SAFETY: Validation success leaves the skb owned by this path.
        unsafe { drop_packet(sk, skb, DROP_NOT_SPECIFIED) };
        return 0;
    }

    record_event(EVENT_ACK);
    let mut reason =
        // SAFETY: The validated live segment enters ACK processing.
        unsafe { bindings::rust_helper_tcp_state_ack(sk, skb) };
    let ack_state =
        // SAFETY: ACK processing leaves a live socket for state inspection.
        unsafe { bindings::rust_helper_tcp_state_current_state(sk) };
    let signed_reason = reason as i32;
    if signed_reason <= 0 {
        if ack_state == STATE_SYN_RECV {
            if signed_reason == 0 {
                return DROP_TCP_OLD_ACK;
            }
            return reason.wrapping_neg();
        }
        if signed_reason < 0 {
            // SAFETY: A closing state can report an old ACK and continue.
            unsafe { bindings::rust_helper_tcp_state_challenge_ack(sk) };
            reason = reason.wrapping_neg();
            // SAFETY: The old ACK path still owns the skb for final drop.
            unsafe { drop_packet(sk, skb, reason) };
            return 0;
        }
    }

    reason = DROP_NOT_SPECIFIED;
    // SAFETY: ACK processing leaves the live receive state available.
    let mut current = unsafe { refresh(sk, skb) };
    match current.state {
        STATE_SYN_RECV => {
            record_event(EVENT_SYN_RECV);
            // SAFETY: ACK processing left a live SYN-RECEIVED socket.
            unsafe { bindings::rust_helper_tcp_state_delivered(sk) };
            if current.srtt_zero {
                // SAFETY: A live SYN-RECEIVED request can measure SYN-ACK RTT.
                unsafe { bindings::rust_helper_tcp_state_synack_rtt(sk) };
            }
            if current.timestamp_ok {
                // SAFETY: Timestamp negotiation requires this MSS adjustment.
                unsafe { bindings::rust_helper_tcp_state_adjust_advmss(sk) };
            }
            if current.has_fastopen_req {
                // SAFETY: The Fast Open request still owns transfer cleanup.
                unsafe { bindings::rust_helper_tcp_state_fastopen_synrecv(sk) };
            } else {
                // SAFETY: Passive establishment consumes the live skb state.
                unsafe { bindings::rust_helper_tcp_state_init_passive(sk, skb) };
            }
            // SAFETY: Authentication transitions on the live socket.
            unsafe { bindings::rust_helper_tcp_state_ao_established(sk) };
            // SAFETY: The state publication requires the original barrier.
            unsafe { bindings::rust_helper_tcp_state_barrier() };
            // SAFETY: Rust owns the SYN-RECEIVED to ESTABLISHED transition.
            unsafe {
                bindings::rust_helper_tcp_state_set_state(sk, STATE_ESTABLISHED);
                bindings::rust_helper_tcp_state_changed(sk);
            }
            // SAFETY: State publication leaves a live established socket.
            let established = unsafe { refresh(sk, skb) };
            if established.has_socket {
                // SAFETY: A live socket permits the crossed-SYN wakeup.
                unsafe { bindings::rust_helper_tcp_state_wake_async(sk) };
            }
            // SAFETY: ACK processing left a live skb and established state.
            unsafe { bindings::rust_helper_tcp_state_init_established(sk, skb) };
            if !established.has_cong_control {
                // SAFETY: The congestion-control boundary permits pacing update.
                unsafe { bindings::rust_helper_tcp_state_update_pacing(sk) };
            }
            // SAFETY: These steps complete the first established segment.
            unsafe {
                bindings::rust_helper_tcp_state_set_lsndtime(sk);
                bindings::rust_helper_tcp_state_init_rcv_mss(sk);
            }
            if established.accecn {
                // SAFETY: AccECN negotiation requires third-ACK accounting.
                unsafe { bindings::rust_helper_tcp_state_accecn_third_ack(sk, skb) };
            }
            // SAFETY: The established receive state can enable prediction.
            unsafe { bindings::rust_helper_tcp_state_fast_path_on(sk) };
            if established.shutdown & SEND_SHUTDOWN != 0 {
                // SAFETY: A pending send shutdown remains active after connect.
                unsafe { bindings::rust_helper_tcp_state_shutdown_send(sk) };
            }
        }
        STATE_FIN_WAIT1 => {
            record_event(EVENT_FIN_WAIT1);
            if current.has_fastopen_req {
                // SAFETY: Fast Open transfer cleanup precedes FIN transition.
                unsafe { bindings::rust_helper_tcp_state_fastopen_synrecv(sk) };
            }
            if current.snd_una == current.write_seq {
                // SAFETY: Rust owns the FIN-WAIT-1 state transition.
                unsafe {
                    bindings::rust_helper_tcp_state_set_state(sk, STATE_FIN_WAIT2);
                    bindings::rust_helper_tcp_state_shutdown_send(sk);
                    bindings::rust_helper_tcp_state_dst_confirm(sk);
                }
                if !current.sock_dead {
                    // SAFETY: A live closing socket permits a state callback.
                    unsafe { bindings::rust_helper_tcp_state_changed(sk) };
                } else if current.linger2 < 0 {
                    // SAFETY: Negative linger aborts the dead socket.
                    unsafe {
                        bindings::rust_helper_tcp_state_done(sk);
                        bindings::rust_helper_tcp_state_abort_data(sk);
                    }
                    return DROP_TCP_ABORT_ON_DATA;
                } else if current.end_seq != current.seq
                    && after(
                        current
                            .end_seq
                            .wrapping_sub(if current.fin { 1 } else { 0 }),
                        current.rcv_nxt,
                    )
                {
                    if current.syn_fastopen && current.fin {
                        // SAFETY: Out-of-order FIN disables active Fast Open.
                        unsafe { bindings::rust_helper_tcp_state_fastopen_disable(sk) };
                    }
                    // SAFETY: The out-of-order FIN aborts the dead socket.
                    unsafe {
                        bindings::rust_helper_tcp_state_done(sk);
                        bindings::rust_helper_tcp_state_abort_data(sk);
                    }
                    return DROP_TCP_ABORT_ON_DATA;
                } else {
                    // SAFETY: The live FIN-WAIT socket can expose its timer.
                    let timeout = unsafe { bindings::rust_helper_tcp_state_fin_time(sk) };
                    if timeout > TIMEWAIT_LEN {
                        // SAFETY: The remaining wait belongs to the keepalive timer.
                        unsafe {
                            bindings::rust_helper_tcp_state_reset_keepalive(
                                sk,
                                (timeout - TIMEWAIT_LEN) as usize,
                            );
                        }
                    } else if current.fin
                        // SAFETY: The original lock exclusion test is a primitive.
                        || unsafe { bindings::rust_helper_tcp_state_owned_by_user(sk) }
                    {
                        // SAFETY: A FIN or owned socket retains a live timer.
                        unsafe {
                            bindings::rust_helper_tcp_state_reset_keepalive(sk, timeout as usize);
                        }
                    } else {
                        // SAFETY: The socket can move to FIN-WAIT-2 time-wait.
                        unsafe {
                            bindings::rust_helper_tcp_state_time_wait(sk, STATE_FIN_WAIT2, timeout);
                            bindings::rust_helper_tcp_state_consume(skb);
                        }
                        record_event(EVENT_CONSUME);
                        return 0;
                    }
                }
            }
        }
        STATE_CLOSING => {
            record_event(EVENT_CLOSING);
            if current.snd_una == current.write_seq {
                // SAFETY: Closing completion moves the live socket to time-wait.
                unsafe {
                    bindings::rust_helper_tcp_state_time_wait(sk, STATE_TIME_WAIT, 0);
                    bindings::rust_helper_tcp_state_consume(skb);
                }
                record_event(EVENT_CONSUME);
                return 0;
            }
        }
        STATE_LAST_ACK => {
            record_event(EVENT_LAST_ACK);
            if current.snd_una == current.write_seq {
                // SAFETY: Last-ACK completion finalizes metrics and socket state.
                unsafe {
                    bindings::rust_helper_tcp_state_update_metrics(sk);
                    bindings::rust_helper_tcp_state_done(sk);
                    bindings::rust_helper_tcp_state_consume(skb);
                }
                record_event(EVENT_CONSUME);
                return 0;
            }
        }
        _ => {}
    }

    record_event(EVENT_URG);
    // SAFETY: The validated live segment permits urgent-data processing.
    unsafe { bindings::rust_helper_tcp_state_urg(sk, skb) };

    if injected_failure(FAIL_DATA) {
        // SAFETY: Urgent processing did not consume the skb.
        unsafe { drop_packet(sk, skb, DROP_NOT_SPECIFIED) };
        return 0;
    }

    // SAFETY: Urgent processing leaves the live receive state available.
    current = unsafe { refresh(sk, skb) };
    let mut queued = false;
    match current.state {
        STATE_CLOSE_WAIT | STATE_CLOSING | STATE_LAST_ACK
            if !before(current.seq, current.rcv_nxt) =>
        {
            if current.is_mptcp
                // SAFETY: MPTCP subflow policy validates the live options.
                && unsafe { !bindings::rust_helper_tcp_state_mptcp_options(sk, skb) }
            {
                // SAFETY: A rejected subflow still owns the skb for drop.
                unsafe { drop_packet(sk, skb, DROP_NOT_SPECIFIED) };
                return 0;
            }
        }
        STATE_CLOSE_WAIT | STATE_CLOSING | STATE_LAST_ACK | STATE_FIN_WAIT1 | STATE_FIN_WAIT2 => {
            if current.shutdown & RCV_SHUTDOWN != 0
                && current.end_seq != current.seq
                && after(
                    current
                        .end_seq
                        .wrapping_sub(if current.fin { 1 } else { 0 }),
                    current.rcv_nxt,
                )
            {
                // SAFETY: A reset aborts the closed receive path.
                unsafe {
                    bindings::rust_helper_tcp_state_abort_data(sk);
                    bindings::rust_helper_tcp_state_reset(sk, skb);
                }
                return DROP_TCP_ABORT_ON_DATA;
            }
            // SAFETY: The live segment enters the retained receive queue.
            unsafe { bindings::rust_helper_tcp_state_data_queue(sk, skb) };
            queued = true;
            record_event(EVENT_DATA);
            record_event(EVENT_QUEUED);
        }
        STATE_ESTABLISHED => {
            // SAFETY: The live segment enters the retained receive queue.
            unsafe { bindings::rust_helper_tcp_state_data_queue(sk, skb) };
            queued = true;
            record_event(EVENT_DATA);
            record_event(EVENT_QUEUED);
        }
        _ => {}
    }

    // SAFETY: The receive queue may have changed the closing state.
    let final_state =
        // SAFETY: The receive queue leaves a live socket for state inspection.
        unsafe { bindings::rust_helper_tcp_state_current_state(sk) };
    if final_state != STATE_CLOSE {
        // SAFETY: A live receive queue permits its send checks.
        unsafe {
            bindings::rust_helper_tcp_state_data_snd_check(sk);
            bindings::rust_helper_tcp_state_ack_snd_check(sk);
        }
    }

    if !queued {
        // SAFETY: No queue operation consumed the final skb.
        unsafe { drop_packet(sk, skb, reason) };
    }
    record_event(EVENT_READY);
    0
}

/// Handles input for a listening socket.
///
/// # Safety
///
/// `sk` and `skb` must remain live for the complete listener operation.
unsafe fn listen_path(sk: *mut Sock, skb: *mut Skb, packet: &StatePacket) -> DropReason {
    record_event(EVENT_LISTEN);
    if packet.ack {
        return DROP_TCP_FLAGS;
    }
    if packet.rst {
        // SAFETY: A reset listener packet owns one skb reference.
        unsafe { drop_packet(sk, skb, DROP_TCP_RESET) };
        return 0;
    }
    if packet.syn {
        if packet.fin {
            // SAFETY: A SYN with FIN owns the skb for final drop.
            unsafe { drop_packet(sk, skb, DROP_TCP_FLAGS) };
        } else {
            // SAFETY: The listener conn_request callback consumes the skb.
            unsafe { bindings::rust_helper_tcp_state_listen_syn(sk, skb) };
            record_event(EVENT_CONSUME);
        }
        return 0;
    }

    // SAFETY: An invalid listener control packet owns the skb for final drop.
    unsafe { drop_packet(sk, skb, DROP_TCP_FLAGS) };
    0
}

/// Handles input for a SYN-SENT socket.
///
/// # Safety
///
/// `sk` and `skb` must remain live for the complete SYN-SENT operation.
unsafe fn syn_sent_path(sk: *mut Sock, skb: *mut Skb) -> DropReason {
    // SAFETY: The SYN-SENT branch permits timestamp reset and refresh.
    unsafe { bindings::rust_helper_tcp_state_prepare(sk) };
    // SAFETY: The retained SYN-SENT algorithm handles the live segment.
    let queued = unsafe { bindings::rust_helper_tcp_state_synsent(sk, skb) };
    if queued >= 0 {
        return queued as DropReason;
    }

    // SAFETY: Fast Open failure leaves urgent data and the original skb.
    unsafe {
        bindings::rust_helper_tcp_state_urg(sk, skb);
        bindings::rust_helper_tcp_state_consume(skb);
        bindings::rust_helper_tcp_state_data_snd_check(sk);
    }
    record_event(EVENT_CONSUME);
    0
}

/// Refreshes mutable socket state after a C protocol transition.
///
/// # Safety
///
/// `sk` and `skb` must remain live under the original receive-state rules.
unsafe fn refresh(sk: *mut Sock, skb: *mut Skb) -> StatePacket {
    let mut snapshot = MaybeUninit::<StatePacket>::uninit();
    // SAFETY: The live receive state satisfies the snapshot helper contract.
    unsafe { bindings::rust_helper_tcp_state_snapshot(sk, skb, snapshot.as_mut_ptr()) };
    // SAFETY: The snapshot helper initialized every field.
    unsafe { snapshot.assume_init() }
}

/// Drops one state-input skb.
///
/// # Safety
///
/// `sk` and `skb` must remain live and `skb` must not have been consumed.
unsafe fn drop_packet(sk: *mut Sock, skb: *mut Skb, reason: DropReason) {
    record_event(EVENT_DROP);
    record_reason(reason);
    // SAFETY: The caller retains the only receive-path skb ownership.
    unsafe { bindings::rust_helper_tcp_state_drop(sk, skb, reason) };
}
