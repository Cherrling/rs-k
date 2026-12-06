// SPDX-License-Identifier: GPL-2.0-only

//! Native TCP option, congestion, window, and retransmission state.
//!
//! Rust owns ECN mode classification, half-window packet sizing, and RTO
//! selection order. C retains TCP layouts, field and destination-metric
//! reads, timers, options, congestion callbacks, and packet paths.

use crate::bindings;
use crate::ffi::c_int;
use crate::ffi::c_uint;

type Sock = bindings::sock;
type TcpSock = bindings::tcp_sock;

const TCP_ECN_MODE_RFC3168: u32 = 1;
const TCP_ECN_MODE_ACCECN: u32 = 1 << 4;
const TCP_ECN_MODE_PENDING: u32 = TCP_ECN_MODE_RFC3168 | TCP_ECN_MODE_ACCECN;
const TCP_ECN_MODE_ANY: u32 = TCP_ECN_MODE_RFC3168 | TCP_ECN_MODE_ACCECN;
const TCP_MSS_DEFAULT: u32 = bindings::TCP_MSS_DEFAULT;

#[cfg(CONFIG_TCP_OPTION_CONGESTION_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_tcp_option_congestion_test_failure(stage) }
}

#[cfg(not(CONFIG_TCP_OPTION_CONGESTION_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Reads the TCP ECN state flags.
///
/// # Safety
///
/// `tp` must point to a live TCP socket.
#[inline]
unsafe fn ecn_flags(tp: *const TcpSock) -> u32 {
    // SAFETY: The caller supplies a live TCP socket.
    u32::from(unsafe { bindings::rust_helper_tcp_option_congestion_ecn_flags(tp) })
}

/// Tests whether any ECN mode is active.
///
/// # Safety
///
/// `tp` must point to a live TCP socket.
#[no_mangle]
unsafe extern "C" fn tcp_ecn_mode_any(tp: *const TcpSock) -> bool {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_ANY) {
        return false;
    }

    // SAFETY: The caller supplies a live TCP socket.
    unsafe { ecn_flags(tp) & TCP_ECN_MODE_ANY != 0 }
}

/// Tests whether RFC 3168 ECN is the selected mode.
///
/// # Safety
///
/// `tp` must point to a live TCP socket.
#[no_mangle]
unsafe extern "C" fn tcp_ecn_mode_rfc3168(tp: *const TcpSock) -> bool {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_RFC3168) {
        return false;
    }

    // SAFETY: The caller supplies a live TCP socket.
    unsafe { ecn_flags(tp) & TCP_ECN_MODE_ANY == TCP_ECN_MODE_RFC3168 }
}

/// Tests whether Accurate ECN is the selected mode.
///
/// # Safety
///
/// `tp` must point to a live TCP socket.
#[no_mangle]
unsafe extern "C" fn tcp_ecn_mode_accecn(tp: *const TcpSock) -> bool {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_ACCECN) {
        return false;
    }

    // SAFETY: The caller supplies a live TCP socket.
    unsafe { ecn_flags(tp) & TCP_ECN_MODE_ANY == TCP_ECN_MODE_ACCECN }
}

/// Tests whether ECN is disabled.
///
/// # Safety
///
/// `tp` must point to a live TCP socket.
#[no_mangle]
unsafe extern "C" fn tcp_ecn_disabled(tp: *const TcpSock) -> bool {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_DISABLED) {
        return true;
    }

    // SAFETY: The caller supplies a live TCP socket.
    unsafe { ecn_flags(tp) & TCP_ECN_MODE_ANY == 0 }
}

/// Tests whether ECN mode negotiation is pending.
///
/// # Safety
///
/// `tp` must point to a live TCP socket.
#[no_mangle]
unsafe extern "C" fn tcp_ecn_mode_pending(tp: *const TcpSock) -> bool {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_MODE_PENDING) {
        return false;
    }

    // SAFETY: The caller supplies a live TCP socket.
    unsafe { ecn_flags(tp) & TCP_ECN_MODE_PENDING == TCP_ECN_MODE_PENDING }
}

/// Bounds a packet size to half of the peer's largest advertised window.
///
/// # Safety
///
/// `tp` must point to a live TCP socket.
#[no_mangle]
unsafe extern "C" fn tcp_bound_to_half_wnd(tp: *mut TcpSock, pktsize: c_int) -> c_int {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_HALF_WND) {
        return pktsize;
    }

    // SAFETY: The caller supplies a live TCP socket.
    let max_window = unsafe { bindings::rust_helper_tcp_option_congestion_max_window(tp) };
    let cutoff = if max_window > TCP_MSS_DEFAULT {
        (max_window >> 1) as c_int
    } else {
        max_window as c_int
    };

    if cutoff == 0 || pktsize <= cutoff {
        return pktsize;
    }

    // SAFETY: The caller supplies a live TCP socket.
    let header_len = unsafe { bindings::rust_helper_tcp_option_congestion_header_len(tp) };
    let minimum = 68u32.wrapping_sub(u32::from(header_len)) as c_int;
    cutoff.max(minimum)
}

/// Reads the maximum retransmission timeout.
///
/// # Safety
///
/// `sk` must point to a live TCP socket.
#[no_mangle]
unsafe extern "C" fn tcp_rto_max(sk: *const Sock) -> c_uint {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_RTO_MAX) {
        return 0;
    }

    // SAFETY: The caller supplies a live TCP socket.
    unsafe { bindings::rust_helper_tcp_option_congestion_rto_max(sk) }
}

/// Computes the effective minimum retransmission timeout.
///
/// # Safety
///
/// `sk` must point to a live TCP socket with a stable destination cache entry.
#[no_mangle]
unsafe extern "C" fn tcp_rto_min(sk: *const Sock) -> u32 {
    if injected_failure(bindings::RUST_TCP_OPTION_CONGESTION_STATE_TEST_FAIL_RTO_MIN) {
        return 0;
    }

    // SAFETY: The caller supplies a live TCP socket.
    let stored = unsafe { bindings::rust_helper_tcp_option_congestion_rto_min(sk) };
    // SAFETY: The caller supplies a stable destination cache contract.
    let destination = unsafe { bindings::rust_helper_tcp_option_congestion_dst_rto_min(sk) };

    if destination.rto_min_locked {
        destination.rto_min
    } else {
        stored
    }
}
