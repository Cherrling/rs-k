// SPDX-License-Identifier: GPL-2.0-only

//! Native TCP connection and request state.
//!
//! Rust owns outbound connection validation and rollback, SYN request
//! admission, receive-window negotiation, connection receive dispatch, and
//! socket initialization and teardown ordering. C retains socket, request,
//! skb, route, and timer layouts plus protocol algorithms, locks, RCU,
//! statistics, tracing, path management, and packet transmission.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

type Dst = bindings::dst_entry;
type RequestSock = bindings::request_sock;
type Rtable = bindings::rtable;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;
type SockaddrUnsized = bindings::sockaddr_unsized;

const TCP_STATE_ESTABLISHED: c_int = bindings::TCP_ESTABLISHED as c_int;
const TCP_STATE_LISTEN: c_int = bindings::TCP_LISTEN as c_int;
const TCP_STATE_SYN_SENT: c_int = bindings::TCP_SYN_SENT as c_int;
const TCP_STATE_CLOSE: c_int = bindings::TCP_CLOSE as c_int;

const DROP_NOT_SPECIFIED: c_uint =
    bindings::skb_drop_reason_SKB_DROP_REASON_NOT_SPECIFIED as c_uint;
const DROP_TCP_CSUM: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_TCP_CSUM as c_uint;

const EVENT_CONNECT: c_uint = bindings::RUST_TCP_EVENT_CONNECT as c_uint;
const EVENT_CONNECT_ROLLBACK: c_uint = bindings::RUST_TCP_EVENT_CONNECT_ROLLBACK as c_uint;
const EVENT_REQUEST: c_uint = bindings::RUST_TCP_EVENT_REQUEST as c_uint;
const EVENT_REQUEST_DROP: c_uint = bindings::RUST_TCP_EVENT_REQUEST_DROP as c_uint;
const EVENT_REQUEST_WINDOW: c_uint = bindings::RUST_TCP_EVENT_REQUEST_WINDOW as c_uint;
const EVENT_RECEIVE_FAST: c_uint = bindings::RUST_TCP_EVENT_RECEIVE_FAST as c_uint;
const EVENT_RECEIVE_CHECKSUM: c_uint = bindings::RUST_TCP_EVENT_RECEIVE_CHECKSUM as c_uint;
const EVENT_RECEIVE_STATE: c_uint = bindings::RUST_TCP_EVENT_RECEIVE_STATE as c_uint;
const EVENT_RECEIVE_RESET: c_uint = bindings::RUST_TCP_EVENT_RECEIVE_RESET as c_uint;
const EVENT_INIT: c_uint = bindings::RUST_TCP_EVENT_INIT as c_uint;
const EVENT_DESTROY: c_uint = bindings::RUST_TCP_EVENT_DESTROY as c_uint;

const FAIL_CONNECT_ROUTE: c_uint = bindings::RUST_TCP_FAIL_CONNECT_ROUTE as c_uint;
const FAIL_CONNECT_HASH: c_uint = bindings::RUST_TCP_FAIL_CONNECT_HASH as c_uint;
const FAIL_CONNECT_REDIRECT: c_uint = bindings::RUST_TCP_FAIL_CONNECT_REDIRECT as c_uint;
const FAIL_CONNECT_FASTOPEN: c_uint = bindings::RUST_TCP_FAIL_CONNECT_FASTOPEN as c_uint;
const FAIL_REQUEST: c_uint = bindings::RUST_TCP_FAIL_REQUEST as c_uint;
const FAIL_REQUEST_WINDOW: c_uint = bindings::RUST_TCP_FAIL_REQUEST_WINDOW as c_uint;
const FAIL_RECEIVE: c_uint = bindings::RUST_TCP_FAIL_RECEIVE as c_uint;

#[cfg(CONFIG_TCP_CONNECTION_CORE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_test_failure(stage) }
}

#[cfg(not(CONFIG_TCP_CONNECTION_CORE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_TCP_CONNECTION_CORE_KUNIT_TEST)]
#[inline]
fn record_event(event: c_uint) {
    // SAFETY: The helper only updates task-scoped KUnit counters.
    unsafe { bindings::rust_helper_tcp_test_event(event) };
}

#[cfg(not(CONFIG_TCP_CONNECTION_CORE_KUNIT_TEST))]
#[inline]
fn record_event(_event: c_uint) {}

#[inline]
/// Rolls back a partially established connection.
///
/// # Safety
///
/// `sk` must be live and must have entered connect preparation. `route` must
/// be null or own one unreleased route reference.
unsafe fn connect_failure(sk: *mut Sock, route: *mut Rtable, error: c_int) -> c_int {
    // SAFETY: The live socket has passed connect preparation.
    unsafe {
        bindings::rust_helper_tcp_set_state(sk, TCP_STATE_CLOSE);
        bindings::rust_helper_tcp_connect_rollback(sk);
        if !route.is_null() {
            bindings::rust_helper_tcp_connect_route_put(route);
        }
    }
    record_event(EVENT_CONNECT_ROLLBACK);
    error
}

/// Starts an outgoing IPv4 TCP connection.
///
/// # Safety
///
/// `sk` must be a live TCP socket owned by the caller. `uaddr` must describe
/// at least `addr_len` readable bytes.
#[export]
unsafe extern "C" fn tcp_v4_connect(
    sk: *mut Sock,
    uaddr: *mut SockaddrUnsized,
    addr_len: c_int,
) -> c_int {
    if addr_len < core::mem::size_of::<bindings::sockaddr_in>() as c_int {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The size check above covers the sockaddr_in prefix.
    let usin = unsafe { &*uaddr.cast::<bindings::sockaddr_in>() };
    if u32::from(usin.sin_family) != bindings::AF_INET {
        return -(bindings::EAFNOSUPPORT as c_int);
    }

    let mut daddr = 0;
    let mut orig_sport = 0;
    let mut orig_dport = 0;
    // SAFETY: The socket and address are live for the complete connect path.
    let mut route = unsafe {
        bindings::rust_helper_tcp_connect_route(
            sk,
            uaddr,
            &mut daddr,
            &mut orig_sport,
            &mut orig_dport,
        )
    };

    // SAFETY: The helper reports whether the route pointer carries an error.
    if unsafe { bindings::rust_helper_tcp_connect_route_error(route) } {
        // SAFETY: A failed route pointer can be decoded by the helper.
        let error = unsafe { bindings::rust_helper_tcp_connect_route_errno(route) };
        // SAFETY: The live socket owns namespace accounting state.
        unsafe { bindings::rust_helper_tcp_connect_route_error_stats(sk, error) };
        return error;
    }

    // SAFETY: A successful route has readable multicast and broadcast flags.
    if unsafe { !bindings::rust_helper_tcp_connect_route_unicast(route) } {
        // SAFETY: The route reference belongs to this connect attempt.
        unsafe { bindings::rust_helper_tcp_connect_route_put(route) };
        return -(bindings::ENETUNREACH as c_int);
    }

    if injected_failure(FAIL_CONNECT_ROUTE) {
        // SAFETY: The route reference belongs to this connect attempt.
        unsafe { bindings::rust_helper_tcp_connect_route_put(route) };
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The route is live and the socket lock is held.
    let error = unsafe { bindings::rust_helper_tcp_connect_prepare(sk, daddr, usin.sin_port) };
    if error != 0 {
        // SAFETY: The route reference remains owned by this failure path.
        unsafe { bindings::rust_helper_tcp_connect_route_put(route) };
        return error;
    }

    // SAFETY: connect preparation completed for this socket.
    unsafe { bindings::rust_helper_tcp_set_state(sk, TCP_STATE_SYN_SENT) };

    // SAFETY: The socket is exclusively entering the hash path.
    let error = unsafe { bindings::rust_helper_tcp_connect_hash(sk) };
    if error != 0 {
        // SAFETY: The uncommitted route still belongs to this path.
        return unsafe { connect_failure(sk, route, error) };
    }
    if injected_failure(FAIL_CONNECT_HASH) {
        // SAFETY: The uncommitted route still belongs to this path.
        return unsafe { connect_failure(sk, route, -(bindings::ENOMEM as c_int)) };
    }

    // SAFETY: The socket is hashed and ready to publish its selected ports.
    unsafe { bindings::rust_helper_tcp_connect_txhash(sk) };

    // SAFETY: The helper consumes the original route and publishes socket caps.
    let error =
        unsafe { bindings::rust_helper_tcp_connect_commit(sk, &mut route, orig_sport, orig_dport) };
    if error != 0 || injected_failure(FAIL_CONNECT_REDIRECT) {
        let error = if error != 0 {
            error
        } else {
            -(bindings::ENOMEM as c_int)
        };
        // SAFETY: A successful commit moved the route into socket state.
        return unsafe { connect_failure(sk, route, error) };
    }

    // SAFETY: Source and destination ports are now stable.
    unsafe {
        bindings::rust_helper_tcp_connect_secure_seq(sk, usin.sin_port);
        bindings::rust_helper_tcp_connect_random_id(sk);
    }

    let mut error = 0;
    // SAFETY: The connected socket state and deferred Fast Open state are live.
    if unsafe { bindings::rust_helper_tcp_connect_fastopen(sk, &mut error) } {
        record_event(EVENT_CONNECT);
        return error;
    }
    if error != 0 || injected_failure(FAIL_CONNECT_FASTOPEN) {
        let error = if error != 0 {
            error
        } else {
            -(bindings::EINPROGRESS as c_int)
        };
        // SAFETY: The committed route remains owned by socket state.
        return unsafe { connect_failure(sk, route, error) };
    }

    // SAFETY: The socket has a selected route, ports, sequence, and identifier.
    let error = unsafe { bindings::rust_helper_tcp_connect_finish(sk) };
    if error != 0 {
        // SAFETY: The committed route remains owned by socket state.
        return unsafe { connect_failure(sk, route, error) };
    }

    record_event(EVENT_CONNECT);
    0
}

/// Applies IPv4 SYN admission policy and creates request state.
///
/// # Safety
///
/// `sk` must be a live listener and `skb` must remain valid for the call.
#[export]
unsafe extern "C" fn tcp_v4_conn_request(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The receive path supplied a routed listener packet.
    let allowed = unsafe { bindings::rust_helper_tcp_conn_request_route_allowed(skb) };
    if injected_failure(FAIL_REQUEST) || !allowed {
        // SAFETY: The listener owns its drop accounting state.
        unsafe { bindings::rust_helper_tcp_listendrop(sk) };
        record_event(EVENT_REQUEST_DROP);
        return 0;
    }

    record_event(EVENT_REQUEST);
    // SAFETY: Route admission passed and the protocol helper owns request setup.
    unsafe { bindings::rust_helper_tcp_conn_request_core(sk, skb) }
}

/// Selects and publishes the initial receive window for a SYN request.
///
/// # Safety
///
/// `req`, `sk_listener`, and `dst` must be live for the complete call.
#[export]
unsafe extern "C" fn tcp_openreq_init_rwin(
    req: *mut RequestSock,
    sk_listener: *const Sock,
    dst: *const Dst,
) {
    if injected_failure(FAIL_REQUEST_WINDOW) {
        return;
    }

    // SAFETY: The listener and destination provide stable window inputs.
    let (mut full_space, mss, mut window_clamp) = unsafe {
        (
            bindings::rust_helper_tcp_rwin_full_space(sk_listener),
            bindings::rust_helper_tcp_rwin_mss(sk_listener, dst),
            bindings::rust_helper_tcp_rwin_window_clamp(sk_listener),
        )
    };

    if window_clamp == 0 {
        // SAFETY: The destination carries its route window metric.
        window_clamp = unsafe { bindings::rust_helper_tcp_rwin_dst_window(dst) };
    }

    // SAFETY: The listener lock state is stable through request creation.
    if unsafe { bindings::rust_helper_tcp_rwin_user_locked(sk_listener) }
        && (window_clamp > full_space as u32 || window_clamp == 0)
    {
        window_clamp = full_space as u32;
    }

    // SAFETY: The request owns the socket callback state queried by BPF.
    let mut initial = unsafe { bindings::rust_helper_tcp_rwin_bpf(req) };
    if initial == 0 {
        // SAFETY: The destination carries the requested initial window.
        initial = unsafe { bindings::rust_helper_tcp_rwin_dst_initial(dst) };
    } else {
        let requested = u64::from(initial) * u64::from(mss);
        if requested > full_space as u64 {
            full_space = core::cmp::min(requested, i32::MAX as u64) as c_int;
        }
    }

    // SAFETY: Request option flags are initialized before route selection.
    let tstamp_len = unsafe {
        if bindings::rust_helper_tcp_rwin_tstamp_ok(req) {
            bindings::RUST_TCPOLEN_TSTAMP_ALIGNED
        } else {
            0
        }
    };
    let tstamp_space = mss.saturating_sub(tstamp_len);

    let mut rcv_wnd = 0;
    let mut rcv_wscale = 0;
    // SAFETY: Request option state remains live and every output is local.
    let wscale_ok = unsafe { bindings::rust_helper_tcp_rwin_wscale_ok(req) };
    // SAFETY: The listener and request remain live and every output is local.
    unsafe {
        bindings::rust_helper_tcp_rwin_select(
            sk_listener,
            full_space,
            tstamp_space,
            &mut rcv_wnd,
            &mut window_clamp,
            wscale_ok,
            &mut rcv_wscale,
            initial,
        );
        bindings::rust_helper_tcp_rwin_store(req, rcv_wnd, window_clamp, rcv_wscale);
    }
    record_event(EVENT_REQUEST_WINDOW);
}

/// Dispatches an IPv4 TCP skb through connection receive state.
///
/// # Safety
///
/// `sk` and `skb` must be live. The caller must satisfy the original socket
/// lock and listener context rules.
#[export]
unsafe extern "C" fn tcp_v4_do_rcv(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The platform receive policy reads live socket and skb state.
    let mut reason = unsafe { bindings::rust_helper_tcp_rx_policy(sk, skb) };
    if reason != 0 || injected_failure(FAIL_RECEIVE) {
        reason = DROP_NOT_SPECIFIED;
        // SAFETY: The live socket owns error statistics.
        unsafe { bindings::rust_helper_tcp_rx_input_error(sk) };
        // SAFETY: The receive path transfers the skb to the drop helper.
        unsafe { bindings::rust_helper_tcp_rx_drop(sk, skb, reason) };
        return 0;
    }

    // SAFETY: The socket state is stable under the caller's lock contract.
    let state = unsafe { bindings::rust_helper_tcp_state(sk) };
    if state == TCP_STATE_ESTABLISHED {
        record_event(EVENT_RECEIVE_FAST);
        // SAFETY: The established socket owns the complete receive fast path.
        unsafe { bindings::rust_helper_tcp_rx_established(sk, skb) };
        return 0;
    }

    // SAFETY: The packet owns valid headers after network-layer validation.
    if unsafe { bindings::rust_helper_tcp_rx_checksum(skb) } {
        record_event(EVENT_RECEIVE_CHECKSUM);
        // SAFETY: The socket owns checksum statistics and the skb remains live.
        unsafe {
            bindings::rust_helper_tcp_rx_checksum_error(sk, skb);
            bindings::rust_helper_tcp_rx_input_error(sk);
            bindings::rust_helper_tcp_rx_drop(sk, skb, DROP_TCP_CSUM);
        }
        return 0;
    }

    if state == TCP_STATE_LISTEN {
        // SAFETY: SYN cookies can replace the listener with a child socket.
        let child = unsafe { bindings::rust_helper_tcp_rx_cookie(sk, skb) };
        if child.is_null() {
            return 0;
        }
        if child != sk {
            // SAFETY: The listener and child remain live during backlog handoff.
            reason = unsafe { bindings::rust_helper_tcp_rx_child(sk, child, skb) };
            // SAFETY: The lookup reference is released after child processing.
            unsafe { bindings::rust_helper_tcp_sock_put(child) };
            if reason != 0 {
                record_event(EVENT_RECEIVE_RESET);
                // SAFETY: Error processing owns reset transmission and skb drop.
                unsafe {
                    bindings::rust_helper_tcp_rx_reset(sk, skb, reason);
                    bindings::rust_helper_tcp_rx_drop(sk, skb, reason);
                }
            }
            return 0;
        }
    } else {
        // SAFETY: The live socket stores the receive hash for future scheduling.
        unsafe { bindings::rust_helper_tcp_rx_save_rps(sk, skb) };
    }

    // SAFETY: The socket state machine owns the current skb on success.
    reason = unsafe { bindings::rust_helper_tcp_rx_state(sk, skb) };
    if reason != 0 {
        record_event(EVENT_RECEIVE_RESET);
        // SAFETY: Error processing owns reset transmission and skb drop.
        unsafe {
            bindings::rust_helper_tcp_rx_reset(sk, skb, reason);
            bindings::rust_helper_tcp_rx_drop(sk, skb, reason);
        }
        return 0;
    }

    record_event(EVENT_RECEIVE_STATE);
    0
}

/// Initializes one IPv4 TCP socket.
///
/// # Safety
///
/// `sk` must be a newly allocated exclusive TCP socket.
#[export]
unsafe extern "C" fn tcp_v4_init_sock(sk: *mut Sock) -> c_int {
    // SAFETY: The socket allocator supplied exclusive initialization ownership.
    unsafe {
        bindings::rust_helper_tcp_init_sock(sk);
        bindings::rust_helper_tcp_init_ipv4_ops(sk);
    }
    record_event(EVENT_INIT);
    0
}

/// Destroys one IPv4 TCP socket in protocol-defined order.
///
/// # Safety
///
/// `sk` must be a live TCP socket entering the final protocol destroy path.
#[export]
unsafe extern "C" fn tcp_v4_destroy_sock(sk: *mut Sock) {
    // SAFETY: The final socket destroy context owns each cleanup stage.
    unsafe {
        bindings::rust_helper_tcp_destroy_release_frags(sk);
        bindings::rust_helper_tcp_destroy_user_frags(sk);
        bindings::rust_helper_tcp_destroy_trace(sk);
        bindings::rust_helper_tcp_destroy_xmit_timers(sk);
        bindings::rust_helper_tcp_destroy_congestion(sk);
        bindings::rust_helper_tcp_destroy_ulp(sk);
        bindings::rust_helper_tcp_destroy_write_queue(sk);
        bindings::rust_helper_tcp_destroy_fastopen_check(sk);
        bindings::rust_helper_tcp_destroy_ofo_queue(sk);
    }

    // SAFETY: The final destroy path owns any remaining bind bucket reference.
    if unsafe { bindings::rust_helper_tcp_destroy_has_bind_hash(sk) } {
        // SAFETY: The reference exists and must be released once.
        unsafe { bindings::rust_helper_tcp_destroy_put_port(sk) };
    }

    // SAFETY: Fast Open state must be empty before request and cipher cleanup.
    unsafe {
        bindings::rust_helper_tcp_destroy_check_fastopen_req(sk);
        bindings::rust_helper_tcp_destroy_fastopen_req(sk);
        bindings::rust_helper_tcp_destroy_fastopen_cipher(sk);
        bindings::rust_helper_tcp_destroy_saved_syn(sk);
        bindings::rust_helper_tcp_destroy_socket_accounting(sk);
    }
    record_event(EVENT_DESTROY);
}
