// SPDX-License-Identifier: GPL-2.0-only

//! Native IPv4 TCP receive admission and dispatch.
//!
//! Rust owns packet admission, IPv4 socket lookup dispatch, request-socket
//! processing, time-wait handling, receive filtering, backlog selection,
//! listener and established-socket routing, and skb and socket ownership
//! release. C retains packet and socket layouts, lookup and filter
//! primitives, locks, RCU, timers, request-socket protocol algorithms,
//! connection processing callbacks, statistics, tracing, and packet
//! transmission.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    ptr,
};
use macros::export;

type Net = bindings::net;
type RequestSock = bindings::request_sock;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;
type TcpHdr = bindings::tcphdr;
type DropReason = bindings::skb_drop_reason;

const TCP_STATE_ESTABLISHED: c_int = bindings::TCP_ESTABLISHED as c_int;
const TCP_STATE_LISTEN: c_int = bindings::TCP_LISTEN as c_int;
const TCP_STATE_NEW_SYN_RECV: c_int = bindings::TCP_NEW_SYN_RECV as c_int;
const TCP_STATE_TIME_WAIT: c_int = bindings::TCP_TIME_WAIT as c_int;

const TW_SUCCESS: c_int = bindings::tcp_tw_status_TCP_TW_SUCCESS as c_int;
const TW_RST: c_int = bindings::tcp_tw_status_TCP_TW_RST as c_int;
const TW_ACK: c_int = bindings::tcp_tw_status_TCP_TW_ACK as c_int;
const TW_SYN: c_int = bindings::tcp_tw_status_TCP_TW_SYN as c_int;
const TW_ACK_OOW: c_int = bindings::tcp_tw_status_TCP_TW_ACK_OOW as c_int;

const DROP_NOT_SPECIFIED: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_NOT_SPECIFIED as DropReason;
const NO_DROP: DropReason = bindings::skb_drop_reason_SKB_NOT_DROPPED_YET as DropReason;
const DROP_NO_SOCKET: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_NO_SOCKET as DropReason;
const DROP_PKT_TOO_SMALL: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_PKT_TOO_SMALL as DropReason;
const DROP_TCP_CSUM: DropReason = bindings::skb_drop_reason_SKB_DROP_REASON_TCP_CSUM as DropReason;
const DROP_XFRM_POLICY: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_XFRM_POLICY as DropReason;

const EVENT_PACKET_HOST: c_uint = bindings::RUST_TCP_V4_EVENT_PACKET_HOST;
const EVENT_LOOKUP: c_uint = bindings::RUST_TCP_V4_EVENT_LOOKUP;
const EVENT_REQUEST: c_uint = bindings::RUST_TCP_V4_EVENT_REQUEST;
const EVENT_TIME_WAIT: c_uint = bindings::RUST_TCP_V4_EVENT_TIME_WAIT;
const EVENT_PROCESS: c_uint = bindings::RUST_TCP_V4_EVENT_PROCESS;
const EVENT_LISTENER: c_uint = bindings::RUST_TCP_V4_EVENT_LISTENER;
const EVENT_ESTABLISHED: c_uint = bindings::RUST_TCP_V4_EVENT_ESTABLISHED;
const EVENT_BACKLOG: c_uint = bindings::RUST_TCP_V4_EVENT_BACKLOG;
const EVENT_NO_SOCKET: c_uint = bindings::RUST_TCP_V4_EVENT_NO_SOCKET;
const EVENT_FILTER: c_uint = bindings::RUST_TCP_V4_EVENT_FILTER;
const EVENT_CHECKSUM: c_uint = bindings::RUST_TCP_V4_EVENT_CHECKSUM;
const EVENT_DROP: c_uint = bindings::RUST_TCP_V4_EVENT_DROP;
const EVENT_POLICY: c_uint = bindings::RUST_TCP_V4_EVENT_POLICY;
const EVENT_HASH: c_uint = bindings::RUST_TCP_V4_EVENT_HASH;
const EVENT_FILL: c_uint = bindings::RUST_TCP_V4_EVENT_FILL;

const FAIL_PROCESS: c_uint = bindings::RUST_TCP_V4_FAIL_PROCESS;

#[cfg(CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_v4_test_failure(stage) }
}

#[cfg(not(CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST)]
#[inline]
fn record_event(event: c_uint) {
    // SAFETY: The helper only updates task-scoped KUnit counters.
    unsafe { bindings::rust_helper_tcp_v4_test_event(event) };
}

#[cfg(not(CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST))]
#[inline]
fn record_event(_event: c_uint) {}

#[cfg(CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST)]
#[inline]
fn record_reason(reason: DropReason) {
    // SAFETY: The helper only updates task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_v4_test_reason(reason) };
}

#[cfg(not(CONFIG_TCP_V4_RECEIVE_ENTRY_KUNIT_TEST))]
#[inline]
fn record_reason(_reason: DropReason) {}

#[inline]
fn net(skb: *const Skb) -> *mut Net {
    // SAFETY: The caller supplies a live skb with an attached device.
    unsafe { bindings::rust_helper_tcp_v4_net(skb) }
}

#[inline]
fn inc_inseg(net: *mut Net) {
    // SAFETY: The namespace remains live for the receive operation.
    unsafe { bindings::rust_helper_tcp_v4_inc_inseg(net) };
}

#[inline]
fn packet_host(skb: *const Skb) -> bool {
    // SAFETY: The caller supplies a live receive skb.
    unsafe { bindings::rust_helper_tcp_v4_packet_host(skb) }
}

#[inline]
fn pull(skb: *mut Skb, len: u32) -> bool {
    // SAFETY: The caller owns the receive skb.
    unsafe { bindings::rust_helper_tcp_v4_pull(skb, len) }
}

#[inline]
fn tcp_header(skb: *const Skb) -> *const TcpHdr {
    // SAFETY: The caller validated the TCP header length.
    unsafe { bindings::rust_helper_tcp_v4_tcp_header(skb) }
}

#[inline]
fn hdrlen(th: *const TcpHdr) -> c_int {
    // SAFETY: The caller supplies a validated TCP header.
    unsafe { bindings::rust_helper_tcp_v4_hdrlen(th) }
}

#[inline]
fn checksum_init(skb: *mut Skb) -> bool {
    // SAFETY: The caller owns the receive skb.
    unsafe { bindings::rust_helper_tcp_v4_checksum_init(skb) }
}

#[inline]
fn checksum_complete(skb: *mut Skb) -> bool {
    // SAFETY: The caller owns the receive skb.
    unsafe { bindings::rust_helper_tcp_v4_checksum_complete(skb) }
}

#[inline]
/// Looks up the socket for a receive skb.
///
/// # Safety
///
/// The skb must have valid IPv4 and TCP headers. The caller must hold the
/// network receive context. `refcounted` receives the lookup reference class.
unsafe fn lookup(
    skb: *mut Skb,
    doff: c_int,
    sport: u16,
    dport: u16,
    sdif: c_int,
    refcounted: &mut bool,
) -> *mut Sock {
    // SAFETY: The receive skb has valid headers and socket state.
    unsafe { bindings::rust_helper_tcp_v4_lookup(skb, doff, sport, dport, sdif, refcounted) }
}

#[inline]
fn state(sk: *const Sock) -> c_int {
    // SAFETY: The caller supplies a live socket.
    unsafe { bindings::rust_helper_tcp_v4_state(sk) }
}

#[inline]
fn request(sk: *const Sock) -> *mut RequestSock {
    // SAFETY: The caller verified the request receive state.
    unsafe { bindings::rust_helper_tcp_v4_request(sk) }
}

#[inline]
fn request_listener(req: *const RequestSock) -> *mut Sock {
    // SAFETY: The caller supplies a live request socket.
    unsafe { bindings::rust_helper_tcp_v4_request_listener(req) }
}

#[inline]
fn reqsk_put(req: *mut RequestSock) {
    // SAFETY: The caller owns the lookup reference.
    unsafe { bindings::rust_helper_tcp_v4_reqsk_put(req) };
}

#[inline]
fn reqsk_queue_drop_and_put(sk: *mut Sock, req: *mut RequestSock) {
    // SAFETY: The listener and request remain live during migration failure.
    unsafe { bindings::rust_helper_tcp_v4_reqsk_queue_drop_and_put(sk, req) };
}

#[inline]
fn reuseport_migrate(sk: *mut Sock, req: *mut RequestSock, skb: *mut Skb) -> *mut Sock {
    // SAFETY: The listener, request, and skb remain live during migration.
    unsafe { bindings::rust_helper_tcp_v4_reuseport_migrate(sk, req, skb) }
}

#[inline]
fn sock_hold(sk: *mut Sock) {
    // SAFETY: The caller owns a stable socket reference.
    unsafe { bindings::rust_helper_tcp_v4_sock_hold(sk) };
}

#[inline]
fn sock_put(sk: *mut Sock) {
    // SAFETY: The caller owns one socket reference.
    unsafe { bindings::rust_helper_tcp_v4_sock_put(sk) };
}

#[inline]
fn xfrm_policy(sk: *const Sock, skb: *mut Skb) -> bool {
    // SAFETY: The caller supplies live socket and skb state.
    unsafe { bindings::rust_helper_tcp_v4_xfrm_policy(sk, skb) }
}

#[inline]
fn inbound_hash(
    sk: *mut Sock,
    req: *const RequestSock,
    skb: *const Skb,
    dif: c_int,
    sdif: c_int,
) -> DropReason {
    // SAFETY: The caller supplies live socket, request, and skb state.
    unsafe { bindings::rust_helper_tcp_v4_inbound_hash(sk, req, skb, dif, sdif) as DropReason }
}

#[inline]
fn filter(sk: *mut Sock, skb: *mut Skb) -> DropReason {
    // SAFETY: The caller supplies live socket and skb state.
    unsafe { bindings::rust_helper_tcp_v4_filter(sk, skb) as DropReason }
}

#[inline]
fn fill_cb(skb: *mut Skb) {
    // SAFETY: The caller validated both IPv4 and TCP headers.
    unsafe { bindings::rust_helper_tcp_v4_fill_cb(skb) };
}

#[inline]
fn restore_cb(skb: *mut Skb) {
    // SAFETY: The caller filled the TCP control block before restoration.
    unsafe { bindings::rust_helper_tcp_v4_restore_cb(skb) };
}

#[inline]
fn set_tw_isn(skb: *mut Skb, isn: u32) {
    // SAFETY: The caller owns the receive skb control block.
    unsafe { bindings::rust_helper_tcp_v4_set_tw_isn(skb, isn) };
}

#[inline]
fn nf_reset(skb: *mut Skb) {
    // SAFETY: The caller owns the receive skb metadata.
    unsafe { bindings::rust_helper_tcp_v4_nf_reset(skb) };
}

#[inline]
fn clear_dev(skb: *mut Skb) {
    // SAFETY: The receive path no longer needs the input device.
    unsafe { bindings::rust_helper_tcp_v4_clear_dev(skb) };
}

#[inline]
/// Checks a packet against a request socket.
///
/// # Safety
///
/// The listener, skb, and request must remain live. The caller must hold the
/// request lookup reference and satisfy the original request-check contract.
unsafe fn check_req(
    sk: *mut Sock,
    skb: *mut Skb,
    req: *mut RequestSock,
    req_stolen: &mut bool,
    reason: &mut DropReason,
) -> *mut Sock {
    // SAFETY: The caller supplies live listener, request, and skb state.
    unsafe { bindings::rust_helper_tcp_v4_check_req(sk, skb, req, req_stolen, reason) }
}

#[inline]
fn child_process(sk: *mut Sock, child: *mut Sock, skb: *mut Skb) -> DropReason {
    // SAFETY: The caller owns listener and child references.
    unsafe { bindings::rust_helper_tcp_v4_child_process(sk, child, skb) as DropReason }
}

#[inline]
fn send_reset(sk: *mut Sock, skb: *mut Skb, reason: DropReason) {
    // SAFETY: The caller owns the skb and any socket reference used here.
    unsafe { bindings::rust_helper_tcp_v4_send_reset_from_reason(sk, skb, reason) };
}

#[inline]
fn send_timewait_reset(sk: *mut Sock, skb: *mut Skb) {
    // SAFETY: The caller owns the time-wait and skb references.
    unsafe { bindings::rust_helper_tcp_v4_send_timewait_reset(sk, skb) };
}

#[inline]
fn drop(sk: *mut Sock, skb: *mut Skb, reason: DropReason) {
    // SAFETY: The caller transfers the skb to the drop path.
    unsafe { bindings::rust_helper_tcp_v4_drop(sk, skb, reason) };
}

#[inline]
fn drops_skbadd(sk: *mut Sock, skb: *mut Skb) {
    // SAFETY: The caller owns the socket reference and skb.
    unsafe { bindings::rust_helper_tcp_v4_drops_skbadd(sk, skb) };
}

#[inline]
fn input_error(net: *mut Net) {
    // SAFETY: The namespace remains live for receive accounting.
    unsafe { bindings::rust_helper_tcp_v4_input_error(net) };
}

#[inline]
fn checksum_error(net: *mut Net, skb: *mut Skb) {
    // SAFETY: The namespace and skb remain live for receive accounting.
    unsafe { bindings::rust_helper_tcp_v4_checksum_error(net, skb) };
}

#[inline]
fn min_ttl_drop(sk: *const Sock, skb: *const Skb) -> bool {
    // SAFETY: The caller supplies live socket and skb state.
    unsafe { bindings::rust_helper_tcp_v4_min_ttl_drop(sk, skb) }
}

#[inline]
fn incoming_cpu_update(sk: *mut Sock) {
    // SAFETY: The caller owns a stable socket reference.
    unsafe { bindings::rust_helper_tcp_v4_incoming_cpu_update(sk) };
}

#[inline]
fn bh_lock_sock(sk: *mut Sock) {
    // SAFETY: The caller follows the original bottom-half lock contract.
    unsafe { bindings::rust_helper_tcp_v4_bh_lock_sock(sk) };
}

#[inline]
fn bh_unlock_sock(sk: *mut Sock) {
    // SAFETY: The caller holds the matching bottom-half socket lock.
    unsafe { bindings::rust_helper_tcp_v4_bh_unlock_sock(sk) };
}

#[inline]
fn segs_in(sk: *mut Sock, skb: *const Skb) {
    // SAFETY: The caller holds the socket lock and owns the skb.
    unsafe { bindings::rust_helper_tcp_v4_segs_in(sk, skb) };
}

#[inline]
fn owned_by_user(sk: *const Sock) -> bool {
    // SAFETY: The caller holds the socket lock.
    unsafe { bindings::rust_helper_tcp_v4_owned_by_user(sk) }
}

#[inline]
fn add_backlog(sk: *mut Sock, skb: *mut Skb) -> DropReason {
    // SAFETY: The caller holds the socket lock and transfers skb ownership.
    unsafe { bindings::rust_helper_tcp_v4_add_backlog(sk, skb) as DropReason }
}

#[inline]
fn tw_process(sk: *mut Sock, skb: *mut Skb, isn: &mut u32, reason: &mut DropReason) -> c_int {
    // SAFETY: The caller owns the time-wait and skb references.
    unsafe { bindings::rust_helper_tcp_v4_tw_process(sk, skb, isn, reason) }
}

#[inline]
fn lookup_listener(net: *mut Net, skb: *mut Skb, doff: c_int, sdif: c_int) -> *mut Sock {
    // SAFETY: The receive skb has valid headers and lookup state.
    unsafe { bindings::rust_helper_tcp_v4_lookup_listener(net, skb, doff, sdif) }
}

#[inline]
fn tw_deschedule_put(sk: *mut Sock) {
    // SAFETY: The caller owns the time-wait lookup reference.
    unsafe { bindings::rust_helper_tcp_v4_tw_deschedule_put(sk) };
}

#[inline]
fn tw_put(sk: *mut Sock) {
    // SAFETY: The caller owns the time-wait lookup reference.
    unsafe { bindings::rust_helper_tcp_v4_tw_put(sk) };
}

#[inline]
fn tw_policy(sk: *mut Sock, skb: *mut Skb) -> DropReason {
    // SAFETY: The caller owns the time-wait and skb references.
    unsafe { bindings::rust_helper_tcp_v4_tw_policy(sk, skb) as DropReason }
}

#[inline]
fn timewait_ack(sk: *mut Sock, skb: *mut Skb, status: c_int) {
    // SAFETY: The caller owns the time-wait and skb references.
    unsafe { bindings::rust_helper_tcp_v4_timewait_ack(sk, skb, status) };
}

#[inline]
/// Drops an skb with the supplied reason.
///
/// # Safety
///
/// The caller transfers skb ownership. Any non-null socket pointer must remain
/// valid for the drop callback.
unsafe fn discard(sk: *mut Sock, skb: *mut Skb, reason: DropReason) -> c_int {
    record_event(EVENT_DROP);
    drop(sk, skb, reason);
    0
}

#[inline]
/// Releases a socket lookup reference and drops an skb.
///
/// # Safety
///
/// The socket and skb must remain live. `refcounted` must accurately describe
/// whether the caller owns one socket lookup reference.
unsafe fn discard_and_release(
    sk: *mut Sock,
    skb: *mut Skb,
    refcounted: bool,
    reason: DropReason,
) -> c_int {
    // SAFETY: The socket and skb remain live until the lookup reference is
    // released and the skb transfers to the drop path.
    unsafe {
        drops_skbadd(sk, skb);
        if refcounted {
            sock_put(sk);
        }
        discard(sk, skb, reason)
    }
}

enum TimeWaitAction {
    Process(*mut Sock, c_int),
    Return(c_int),
}

/// Processes a received packet for a time-wait socket.
///
/// # Safety
///
/// The time-wait socket and skb must remain live. The caller owns the lookup
/// reference and must hold the network receive context.
unsafe fn handle_time_wait(
    net: *mut Net,
    sk: *mut Sock,
    skb: *mut Skb,
    mut reason: DropReason,
    sdif: c_int,
) -> TimeWaitAction {
    record_event(EVENT_TIME_WAIT);
    if !xfrm_policy(ptr::null(), skb) {
        tw_put(sk);
        // SAFETY: The time-wait reference is released and the skb drops here.
        return TimeWaitAction::Return(unsafe { discard(sk, skb, DROP_XFRM_POLICY) });
    }

    fill_cb(skb);
    if checksum_complete(skb) {
        record_event(EVENT_CHECKSUM);
        tw_put(sk);
        checksum_error(net, skb);
        input_error(net);
        // SAFETY: The time-wait reference is released and the skb drops here.
        return TimeWaitAction::Return(unsafe { discard(sk, skb, DROP_TCP_CSUM) });
    }

    let mut isn = 0;
    let status = tw_process(sk, skb, &mut isn, &mut reason);
    match status {
        TW_SYN => {
            let th = tcp_header(skb);
            let listener = lookup_listener(net, skb, hdrlen(th), sdif);
            if !listener.is_null() {
                tw_deschedule_put(sk);
                restore_cb(skb);
                return TimeWaitAction::Process(listener, isn as c_int);
            }

            reason = tw_policy(sk, skb);
            if reason != NO_DROP {
                tw_put(sk);
                // SAFETY: The time-wait reference is released and the skb
                // drops here.
                return TimeWaitAction::Return(unsafe { discard(sk, skb, reason) });
            }
            timewait_ack(sk, skb, status);
        }
        TW_ACK | TW_ACK_OOW => timewait_ack(sk, skb, status),
        TW_RST => {
            send_timewait_reset(sk, skb);
            tw_deschedule_put(sk);
        }
        TW_SUCCESS => {}
        _ => {}
    }

    // SAFETY: Time-wait processing consumed the skb and socket reference.
    TimeWaitAction::Return(unsafe { discard(sk, skb, reason) })
}

/// Receives one IPv4 TCP packet.
///
/// # Safety
///
/// `skb` must be a live IPv4 TCP receive skb. The caller must hold the network
/// receive context and provide consistent namespace, device, and route state.
/// Ownership of `skb` transfers to this receive path.
#[export]
unsafe extern "C" fn tcp_v4_rcv(skb: *mut Skb) -> c_int {
    let net = net(skb);
    let mut reason = DROP_NOT_SPECIFIED;
    let mut sk: *mut Sock;
    let mut refcounted = false;
    let mut isn = 0;

    if !packet_host(skb) {
        // SAFETY: The skb has no socket owner.
        return unsafe { discard(ptr::null_mut(), skb, reason) };
    }
    record_event(EVENT_PACKET_HOST);
    inc_inseg(net);

    if !pull(skb, core::mem::size_of::<TcpHdr>() as u32) {
        // SAFETY: The skb has no socket owner.
        return unsafe { discard(ptr::null_mut(), skb, reason) };
    }

    let th = tcp_header(skb);
    // SAFETY: The first pull validated the fixed TCP header.
    let doff = unsafe { (*th).doff() };
    if doff < (core::mem::size_of::<TcpHdr>() / 4) as u16 {
        reason = DROP_PKT_TOO_SMALL;
        input_error(net);
        // SAFETY: The skb has no socket owner.
        return unsafe { discard(ptr::null_mut(), skb, reason) };
    }
    if !pull(skb, u32::from(doff) * 4) {
        // SAFETY: The skb has no socket owner.
        return unsafe { discard(ptr::null_mut(), skb, reason) };
    }
    if checksum_init(skb) {
        record_event(EVENT_CHECKSUM);
        checksum_error(net, skb);
        input_error(net);
        // SAFETY: The skb has no socket owner.
        return unsafe { discard(ptr::null_mut(), skb, DROP_TCP_CSUM) };
    }

    // SAFETY: The receive skb has valid network and transport metadata.
    let sdif = unsafe { bindings::rust_helper_tcp_v4_sdif(skb) };
    // SAFETY: The receive skb has valid network and transport metadata.
    let dif = unsafe { bindings::rust_helper_tcp_v4_dif(skb) };

    'lookup: loop {
        let th = tcp_header(skb);
        // SAFETY: The caller validated and pulled the complete TCP header.
        let sport = unsafe { (*th).source };
        // SAFETY: The caller validated and pulled the complete TCP header.
        let dport = unsafe { (*th).dest };
        // SAFETY: The skb has valid headers and lookup state.
        sk = unsafe { lookup(skb, hdrlen(th), sport, dport, sdif, &mut refcounted) };
        if sk.is_null() {
            record_event(EVENT_NO_SOCKET);
            reason = DROP_NO_SOCKET;
            if !xfrm_policy(ptr::null(), skb) {
                // SAFETY: The skb has no socket owner.
                return unsafe { discard(ptr::null_mut(), skb, reason) };
            }
            fill_cb(skb);
            if checksum_complete(skb) {
                record_event(EVENT_CHECKSUM);
                checksum_error(net, skb);
                input_error(net);
                // SAFETY: The skb has no socket owner.
                return unsafe { discard(ptr::null_mut(), skb, DROP_TCP_CSUM) };
            }
            send_reset(ptr::null_mut(), skb, reason);
            // SAFETY: The skb has no socket owner.
            return unsafe { discard(ptr::null_mut(), skb, reason) };
        }
        record_event(EVENT_LOOKUP);

        let current_state = state(sk);
        if current_state == TCP_STATE_TIME_WAIT {
            // SAFETY: Lookup supplied a live time-wait socket and skb owner.
            match unsafe { handle_time_wait(net, sk, skb, reason, sdif) } {
                TimeWaitAction::Process(listener, tw_isn) => {
                    sk = listener;
                    refcounted = false;
                    isn = tw_isn as u32;
                    break 'lookup;
                }
                TimeWaitAction::Return(ret) => return ret,
            }
        }

        if current_state == TCP_STATE_NEW_SYN_RECV {
            record_event(EVENT_REQUEST);
            let req = request(sk);
            let mut req_stolen = false;
            sk = request_listener(req);
            if !xfrm_policy(sk, skb) {
                reason = DROP_XFRM_POLICY;
            } else {
                reason = inbound_hash(sk, req, skb, dif, sdif);
            }
            if reason != NO_DROP {
                drops_skbadd(sk, skb);
                reqsk_put(req);
                // SAFETY: The listener and request references are released.
                return unsafe { discard(sk, skb, reason) };
            }
            if checksum_complete(skb) {
                record_event(EVENT_CHECKSUM);
                reqsk_put(req);
                checksum_error(net, skb);
                input_error(net);
                // SAFETY: The request reference is released and the skb drops.
                return unsafe { discard(sk, skb, DROP_TCP_CSUM) };
            }

            if state(sk) != TCP_STATE_LISTEN {
                let migrated = reuseport_migrate(sk, req, skb);
                if migrated.is_null() {
                    reqsk_queue_drop_and_put(sk, req);
                    continue 'lookup;
                }
                sk = migrated;
            } else {
                sock_hold(sk);
            }
            refcounted = true;

            reason = filter(sk, skb);
            if reason != NO_DROP {
                record_event(EVENT_FILTER);
            }
            let mut child: *mut Sock = ptr::null_mut();
            if reason == NO_DROP {
                fill_cb(skb);
                // SAFETY: The listener, request, and skb remain live.
                child = unsafe { check_req(sk, skb, req, &mut req_stolen, &mut reason) };
            }
            if child.is_null() {
                reqsk_put(req);
                if req_stolen {
                    restore_cb(skb);
                    sock_put(sk);
                    continue 'lookup;
                }
                // SAFETY: The request reference is released and receive
                // references are still held.
                return unsafe { discard_and_release(sk, skb, refcounted, reason) };
            }

            nf_reset(skb);
            if child == sk {
                reqsk_put(req);
                restore_cb(skb);
            } else {
                reason = child_process(sk, child, skb);
                if reason != NO_DROP {
                    send_reset(child, skb, reason);
                    sock_put(child);
                    // SAFETY: The child and listener references are live.
                    return unsafe { discard_and_release(sk, skb, refcounted, reason) };
                }
                sock_put(child);
                sock_put(sk);
                return 0;
            }
        }
        break;
    }

    record_event(EVENT_PROCESS);
    if min_ttl_drop(sk, skb) {
        reason = bindings::skb_drop_reason_SKB_DROP_REASON_TCP_MINTTL as DropReason;
        // SAFETY: The lookup reference and skb remain live.
        return unsafe { discard_and_release(sk, skb, refcounted, reason) };
    }
    if !xfrm_policy(sk, skb) {
        reason = DROP_XFRM_POLICY;
        // SAFETY: The lookup reference and skb remain live.
        return unsafe { discard_and_release(sk, skb, refcounted, reason) };
    }
    record_event(EVENT_POLICY);

    reason = inbound_hash(sk, ptr::null(), skb, dif, sdif);
    record_reason(reason);
    if reason != NO_DROP {
        // SAFETY: The lookup reference and skb remain live.
        return unsafe { discard_and_release(sk, skb, refcounted, reason) };
    }
    record_event(EVENT_HASH);

    nf_reset(skb);
    reason = filter(sk, skb);
    if reason != NO_DROP {
        record_event(EVENT_FILTER);
        // SAFETY: The lookup reference and skb remain live.
        return unsafe { discard_and_release(sk, skb, refcounted, reason) };
    }

    fill_cb(skb);
    record_event(EVENT_FILL);
    set_tw_isn(skb, isn);
    clear_dev(skb);

    if injected_failure(FAIL_PROCESS) {
        // SAFETY: The lookup reference and skb remain live.
        return unsafe { discard_and_release(sk, skb, refcounted, DROP_NOT_SPECIFIED) };
    }

    if state(sk) == TCP_STATE_LISTEN {
        record_event(EVENT_LISTENER);
        // SAFETY: The listener receive callback owns the skb on return.
        let ret = unsafe { bindings::tcp_v4_do_rcv(sk, skb) };
        if refcounted {
            sock_put(sk);
        }
        return ret;
    }

    if state(sk) == TCP_STATE_ESTABLISHED {
        record_event(EVENT_ESTABLISHED);
    }
    incoming_cpu_update(sk);
    bh_lock_sock(sk);
    segs_in(sk, skb);
    let mut ret = 0;
    if !owned_by_user(sk) {
        // SAFETY: The socket lock and receive callback own the skb.
        ret = unsafe { bindings::tcp_v4_do_rcv(sk, skb) };
    } else {
        record_event(EVENT_BACKLOG);
        reason = add_backlog(sk, skb);
        if reason != NO_DROP {
            // The backlog helper released the socket lock on failure.
            // SAFETY: The lookup reference and skb remain live.
            return unsafe { discard_and_release(sk, skb, refcounted, reason) };
        }
    }
    bh_unlock_sock(sk);

    if refcounted {
        sock_put(sk);
    }
    ret
}
