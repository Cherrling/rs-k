// SPDX-License-Identifier: GPL-2.0-only

//! Native UDP send and checksum state.
//!
//! Rust owns UDP header construction, GSO validation, checksum selection,
//! send error recovery, cork completion, and pending frame cleanup. C retains
//! socket, route, skb, and checksum primitives.

use crate::bindings;
use core::{
    cmp,
    ffi::{c_int, c_uint},
};
use macros::export;

type Cork = bindings::inet_cork;
type Flow = bindings::flowi4;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;
type Socket = bindings::socket;

const UDP_MAX_SEGMENTS: c_int = bindings::UDP_MAX_SEGMENTS as c_int;

#[cfg(CONFIG_UDP_SEND_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_udp_send_test_failure(stage) }
}

#[cfg(not(CONFIG_UDP_SEND_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_UDP_SEND_STATE_KUNIT_TEST)]
#[inline]
fn record_event(event: c_uint) {
    // SAFETY: The helper increments a task-scoped KUnit counter.
    unsafe { bindings::rust_helper_udp_send_test_event(event) };
}

#[cfg(not(CONFIG_UDP_SEND_STATE_KUNIT_TEST))]
#[inline]
fn record_event(_event: c_uint) {}

/// Drops one skb owned by the UDP send path.
///
/// # Safety
///
/// `skb` must be a live, exclusively owned packet.
#[inline]
unsafe fn drop_skb(skb: *mut Skb) {
    // SAFETY: The caller transfers ownership of the packet.
    unsafe { bindings::rust_helper_udp_send_drop(skb) };
}

/// Sends one constructed IPv4 UDP datagram.
///
/// # Safety
///
/// `skb` ownership transfers to this function. `fl4` and `cork` must be live
/// for the complete send operation.
#[export]
unsafe extern "C" fn udp_send_skb(skb: *mut Skb, fl4: *mut Flow, cork: *mut Cork) -> c_int {
    // SAFETY: The caller transfers an owned skb from a live UDP socket.
    let sk = unsafe { bindings::rust_helper_udp_send_skb_owner(skb) };
    // SAFETY: The live socket supplies its source port.
    let source = unsafe { bindings::rust_helper_udp_send_sport(sk) };
    // SAFETY: The live flow supplies its destination port.
    let dest = unsafe { bindings::rust_helper_udp_send_dport(fl4) };
    let mut len = 0;
    let mut datalen = 0;
    // SAFETY: The transport header is initialized by the caller.
    unsafe { bindings::rust_helper_udp_send_offsets(skb, &mut len, &mut datalen) };
    // SAFETY: The live UDP header is writable.
    unsafe { bindings::rust_helper_udp_send_set_header(skb, source, dest, len) };

    // SAFETY: The live cork supplies its GSO size.
    let gso_size = unsafe { bindings::rust_helper_udp_send_cork_gso_size(cork) };
    let mut partial_csum = false;
    if gso_size != 0 {
        // SAFETY: The live skb and cork expose one GSO transaction.
        let hlen = unsafe {
            bindings::rust_helper_udp_send_network_header_len(skb) as c_int
                + core::mem::size_of::<bindings::udphdr>() as c_int
        };
        // SAFETY: The live cork supplies its fragment size.
        let fragsize = unsafe { bindings::rust_helper_udp_send_cork_fragsize(cork) };
        if hlen + cmp::min(datalen, gso_size) > fragsize {
            // SAFETY: This validation failure consumes the owned skb.
            unsafe { drop_skb(skb) };
            return -(bindings::EMSGSIZE as c_int);
        }
        if datalen > gso_size * UDP_MAX_SEGMENTS {
            // SAFETY: This validation failure consumes the owned skb.
            unsafe { drop_skb(skb) };
            return -(bindings::EINVAL as c_int);
        }
        // SAFETY: The live socket supplies its transmit checksum policy.
        if unsafe { bindings::rust_helper_udp_send_no_check(sk) } {
            // SAFETY: This GSO validation failure consumes the owned skb.
            unsafe { drop_skb(skb) };
            return -(bindings::EINVAL as c_int);
        }
        // SAFETY: The live skb supplies its destination transform state.
        if unsafe { bindings::rust_helper_udp_send_dst_xfrm(skb) } {
            // SAFETY: This GSO validation failure consumes the owned skb.
            unsafe { drop_skb(skb) };
            return -(bindings::EIO as c_int);
        }
        if datalen > gso_size {
            let segs = (datalen as c_uint).div_ceil(gso_size as c_uint);
            // SAFETY: The live skb publishes one UDP GSO request.
            unsafe { bindings::rust_helper_udp_send_set_gso(skb, gso_size, segs) };
            partial_csum = true;
            record_event(bindings::RUST_UDP_SEND_EVENT_GSO as c_uint);
        }
    }

    // SAFETY: The live flow supplies the source and destination addresses.
    let (saddr, daddr) = unsafe { ((*fl4).saddr, (*fl4).daddr) };
    // SAFETY: The live socket supplies its transmit checksum policy.
    if unsafe { bindings::rust_helper_udp_send_no_check(sk) } {
        // SAFETY: The owned skb disables transmit checksumming.
        unsafe { bindings::rust_helper_udp_send_set_none(skb) };
        record_event(bindings::RUST_UDP_SEND_EVENT_NO_CHECK as c_uint);
    } else if partial_csum
        // SAFETY: The live skb supplies its checksum state.
        || unsafe { bindings::rust_helper_udp_send_partial(skb) }
    {
        // SAFETY: The live skb contains one complete UDP transport header.
        unsafe { udp4_hwcsum(skb, saddr, daddr) };
        record_event(bindings::RUST_UDP_SEND_EVENT_HW_CSUM as c_uint);
    } else {
        // SAFETY: The live skb has a complete UDP transport header.
        unsafe { bindings::rust_helper_udp_send_sw_csum(skb, saddr, daddr, len) };
        record_event(bindings::RUST_UDP_SEND_EVENT_SW_CSUM as c_uint);
    }

    if injected_failure(bindings::RUST_UDP_SEND_FAIL_EMIT as c_uint) {
        record_event(bindings::RUST_UDP_SEND_EVENT_FAILURE as c_uint);
        // SAFETY: The injected failure consumes the owned skb.
        unsafe { drop_skb(skb) };
        return -(bindings::EIO as c_int);
    }

    record_event(bindings::RUST_UDP_SEND_EVENT_SEND as c_uint);
    // SAFETY: The helper transfers skb ownership to IP output.
    let mut err = unsafe { bindings::rust_helper_udp_send_emit(sk, skb) };
    if err != 0 {
        record_event(bindings::RUST_UDP_SEND_EVENT_SEND_ERROR as c_uint);
        if err == -(bindings::ENOBUFS as c_int)
            // SAFETY: The live socket supplies its receive-error policy.
            && !unsafe { bindings::rust_helper_udp_send_recverr(sk) }
        {
            // SAFETY: The live socket owns its UDP send statistics.
            unsafe { bindings::rust_helper_udp_send_count_sndbuf(sk) };
            record_event(bindings::RUST_UDP_SEND_EVENT_SNDBUF_ERROR as c_uint);
            err = 0;
        }
    } else {
        // SAFETY: A successful IP send owns the datagram statistic.
        unsafe { bindings::rust_helper_udp_send_count_datagram(sk) };
        record_event(bindings::RUST_UDP_SEND_EVENT_OUT_DATAGRAM as c_uint);
    }
    err
}

/// Pushes all pending UDP data as one datagram.
///
/// # Safety
///
/// The caller must hold the socket lock.
#[export]
unsafe extern "C" fn udp_push_pending_frames(sk: *mut Sock) -> c_int {
    // SAFETY: The locked socket owns its cork flow.
    let fl4 = unsafe { bindings::rust_helper_udp_send_cork_flow(sk) };
    // SAFETY: The locked socket owns its pending write queue.
    let skb = unsafe { bindings::rust_helper_udp_send_finish(sk, fl4) };
    let err = if skb.is_null() {
        0
    } else {
        // SAFETY: A finished skb transfers to UDP output.
        unsafe { udp_send_skb(skb, fl4, bindings::rust_helper_udp_send_skb_cork(sk)) }
    };
    // SAFETY: The locked socket resets pending publication after push.
    unsafe { bindings::rust_helper_udp_send_reset(sk) };
    record_event(bindings::RUST_UDP_SEND_EVENT_PUSH as c_uint);
    err
}

/// Flushes all pending UDP frames.
///
/// # Safety
///
/// The caller must hold the socket lock.
#[export]
unsafe extern "C" fn udp_flush_pending_frames(sk: *mut Sock) {
    // SAFETY: The locked socket owns its pending state.
    if unsafe { bindings::rust_helper_udp_send_pending(sk) } {
        // SAFETY: The locked socket owns its pending write queue.
        unsafe {
            bindings::rust_helper_udp_send_reset(sk);
            bindings::rust_helper_udp_send_ip_flush(sk);
        }
        record_event(bindings::RUST_UDP_SEND_EVENT_FLUSH as c_uint);
    }
}

/// Pushes uncorked pending data before socket splice completion.
///
/// # Safety
///
/// The socket must remain live for the complete splice operation.
#[export]
unsafe extern "C" fn udp_splice_eof(sock: *mut Socket) {
    // SAFETY: The live socket owns a live UDP socket.
    let sk = unsafe { bindings::rust_helper_udp_send_socket_sk(sock) };
    // SAFETY: The live socket supplies its pending state.
    if !unsafe { bindings::rust_helper_udp_send_pending(sk) }
        // SAFETY: The live socket supplies its cork state.
        || unsafe { bindings::rust_helper_udp_send_corked(sk) }
    {
        return;
    }
    // SAFETY: The splice path serializes pending state with the socket lock.
    unsafe { bindings::rust_helper_udp_send_lock(sk) };
    // SAFETY: The locked socket supplies its pending state.
    if unsafe { bindings::rust_helper_udp_send_pending(sk) }
        // SAFETY: The locked socket supplies its cork state.
        && !unsafe { bindings::rust_helper_udp_send_corked(sk) }
    {
        // SAFETY: The socket lock is held for pending publication.
        unsafe { udp_push_pending_frames(sk) };
        record_event(bindings::RUST_UDP_SEND_EVENT_SPLICE as c_uint);
    }
    // SAFETY: This balances the socket lock.
    unsafe { bindings::rust_helper_udp_send_unlock(sk) };
}

/// Fills the hardware checksum fields for an IPv4 UDP datagram.
///
/// # Safety
///
/// `skb` must contain a complete UDP header.
#[export]
unsafe extern "C" fn udp4_hwcsum(skb: *mut Skb, src: u32, dst: u32) {
    let mut offset = 0;
    let mut len = 0;
    let mut fragmented = false;
    // SAFETY: The live skb owns its transport and fragment metadata.
    unsafe {
        bindings::rust_helper_udp_hwcsum_offsets(skb, &mut offset, &mut len, &mut fragmented);
    }
    if !fragmented {
        // SAFETY: A single skb supports direct hardware checksumming.
        unsafe { bindings::rust_helper_udp_hwcsum_direct(skb, src, dst, len) };
        record_event(bindings::RUST_UDP_SEND_EVENT_HWCSUM_LINEAR as c_uint);
        return;
    }

    // SAFETY: The live skb owns a readable fragment list.
    let mut frags = unsafe { bindings::rust_helper_udp_skb_frag_list(skb) };
    let mut csum = 0;
    let mut hlen = len;
    while !frags.is_null() {
        // SAFETY: The current fragment remains live in the owned chain.
        unsafe {
            csum = bindings::rust_helper_udp_csum_add(
                csum,
                bindings::rust_helper_udp_skb_frag_csum(frags),
            );
            hlen -= bindings::rust_helper_udp_skb_frag_len(frags);
            frags = bindings::rust_helper_udp_skb_next(frags);
        }
    }
    // SAFETY: The checksum covers the remaining linear transport bytes.
    csum = unsafe { bindings::rust_helper_udp_skb_checksum(skb, offset, hlen, csum) };
    // SAFETY: The live skb receives its completed checksum state.
    unsafe { bindings::rust_helper_udp_hwcsum_frags(skb, src, dst, len, csum) };
    record_event(bindings::RUST_UDP_SEND_EVENT_HWCSUM_FRAGS as c_uint);
}

/// Sets the checksum policy for a simple IPv4 UDP packet.
///
/// # Safety
///
/// `skb` must contain a complete UDP header.
#[export]
unsafe extern "C" fn udp_set_csum(
    nocheck: bool,
    skb: *mut Skb,
    saddr: u32,
    daddr: u32,
    len: c_int,
) {
    if nocheck {
        // SAFETY: The live header disables the checksum.
        unsafe { bindings::rust_helper_udp_set_csum_zero(skb) };
    // SAFETY: The live skb supplies its GSO state.
    } else if unsafe { bindings::rust_helper_udp_skb_is_gso(skb) } {
        // SAFETY: The live skb uses its UDP GSO checksum policy.
        unsafe { bindings::rust_helper_udp_set_csum_gso(skb, saddr, daddr, len) };
    // SAFETY: The live skb supplies its checksum state.
    } else if unsafe { bindings::rust_helper_udp_send_partial(skb) } {
        // SAFETY: The live skb uses its existing partial checksum.
        unsafe { bindings::rust_helper_udp_set_csum_partial(skb, saddr, daddr, len) };
    } else {
        // SAFETY: The live skb publishes a new partial checksum request.
        unsafe { bindings::rust_helper_udp_set_csum_prepare(skb, saddr, daddr, len) };
    }
    record_event(bindings::RUST_UDP_SEND_EVENT_SET_CSUM as c_uint);
}
