// SPDX-License-Identifier: GPL-2.0-only

//! Native UDP datagram receive state.
//!
//! Rust owns checksum validation, peek and truncation decisions, receive-memory
//! release, receive queue retry, encapsulation fallback, unicast and multicast
//! delivery, GSO retry, and receive error conversion. C retains socket, skb,
//! queue, hash, filter, checksum, copy, callback, and layout primitives.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint, c_void},
    ptr,
};
use macros::export;

type Msg = bindings::msghdr;
type Net = bindings::net;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;

const MSG_ERRQUEUE: c_int = bindings::MSG_ERRQUEUE as c_int;
const MSG_PEEK: c_int = bindings::MSG_PEEK as c_int;
const MSG_DONTWAIT: c_int = bindings::MSG_DONTWAIT as c_int;
const MSG_TRUNC: c_int = bindings::MSG_TRUNC as c_int;

const STAT_CSUMERRORS: c_uint = bindings::UDP_MIB_CSUMERRORS as c_uint;
const STAT_INERRORS: c_uint = bindings::UDP_MIB_INERRORS as c_uint;
const STAT_RCVBUFERRORS: c_uint = bindings::UDP_MIB_RCVBUFERRORS as c_uint;
const STAT_MEMERRORS: c_uint = bindings::UDP_MIB_MEMERRORS as c_uint;
const STAT_INDATAGRAMS: c_uint = bindings::UDP_MIB_INDATAGRAMS as c_uint;
const STAT_IGNOREDMULTI: c_uint = bindings::UDP_MIB_IGNOREDMULTI as c_uint;

const DROP_NOT_SPECIFIED: c_uint =
    bindings::skb_drop_reason_SKB_DROP_REASON_NOT_SPECIFIED as c_uint;
const DROP_UDP_CSUM: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_UDP_CSUM as c_uint;
const DROP_XFRM: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_XFRM_POLICY as c_uint;
const DROP_RCVBUF: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_SOCKET_RCVBUFF as c_uint;
const DROP_PROTO_MEM: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_PROTO_MEM as c_uint;

type ReadActor = Option<unsafe extern "C" fn(*mut Sock, *mut Skb) -> c_int>;

#[cfg(CONFIG_UDP_RECEIVE_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes suite-scoped KUnit state.
    unsafe { bindings::rust_helper_udp_receive_test_failure(stage) }
}

#[cfg(not(CONFIG_UDP_RECEIVE_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_UDP_RECEIVE_STATE_KUNIT_TEST)]
#[inline]
fn record_event(event: c_uint) {
    // SAFETY: The helper only updates a suite-scoped KUnit counter.
    unsafe { bindings::rust_helper_udp_receive_test_event(event) };
}

#[cfg(not(CONFIG_UDP_RECEIVE_STATE_KUNIT_TEST))]
#[inline]
fn record_event(_event: c_uint) {}

#[inline]
fn net(sk: *const Sock) -> *const Net {
    // SAFETY: Every caller supplies a live socket.
    unsafe { bindings::rust_helper_udp_receive_net(sk) }
}

#[inline]
fn inc_stat(sk: *const Sock, stat: c_uint) {
    // SAFETY: The live socket supplies its live network namespace.
    unsafe { bindings::rust_helper_udp_receive_inc_stat(net(sk), stat) };
}

#[inline]
fn drop_skb(skb: *mut Skb, reason: c_uint) {
    // SAFETY: The caller transfers packet ownership to this drop operation.
    unsafe { bindings::rust_helper_udp_receive_kfree_skb(skb, reason) };
}

#[inline]
fn drop_socket_skb(sk: *mut Sock, skb: *mut Skb, reason: c_uint) {
    // SAFETY: The live socket and caller-owned packet permit the drop trace.
    unsafe { bindings::rust_helper_udp_receive_drop_skb(sk, skb, reason) };
}

/// Finds the first valid datagram in the UDP reader queue.
///
/// Invalid checksums are removed and charged to receive memory.
///
/// # Safety
///
/// `sk` must remain live for the complete queue walk.
#[export]
unsafe extern "C" fn rust_udp_first_packet_length(sk: *mut Sock) -> c_int {
    let mut total: c_uint = 0;
    // SAFETY: The reader queue lock serializes every queue transition below.
    unsafe { bindings::rust_helper_udp_receive_reader_lock(sk) };

    // SAFETY: The locked reader queue remains live.
    let mut skb = unsafe { first_valid_skb(sk, &mut total) };
    // SAFETY: The producer queue state is readable without its lock.
    if skb.is_null() && !unsafe { bindings::rust_helper_udp_receive_producer_empty(sk) } {
        // SAFETY: The producer queue lock protects the FIFO splice.
        unsafe {
            bindings::rust_helper_udp_receive_queue_lock(sk);
            bindings::rust_helper_udp_receive_splice(sk);
            bindings::rust_helper_udp_receive_queue_unlock(sk);
        }
        // SAFETY: The spliced reader queue was rescan for a valid datagram.
        skb = unsafe { first_valid_skb(sk, &mut total) };
    }

    let result = if skb.is_null() {
        -1
    } else {
        // SAFETY: The live datagram supplies its cached receive length.
        unsafe { bindings::rust_helper_udp_receive_skb_len(skb) as c_int }
    };
    if total != 0 {
        // SAFETY: The reader lock remains held during partial memory release.
        unsafe {
            bindings::rust_helper_udp_receive_rmem_release(sk, total, 1, false);
        }
    }
    // SAFETY: This balances the reader queue lock.
    unsafe { bindings::rust_helper_udp_receive_reader_unlock(sk) };
    result
}

/// Handles the UDP output-queue and input-queue ioctls.
///
/// # Safety
///
/// `sk` must be live and `karg` must be writable.
#[export]
unsafe extern "C" fn udp_ioctl(sk: *mut Sock, cmd: c_int, karg: *mut c_int) -> c_int {
    // SAFETY: The helper preserves the platform ioctl number contract.
    if unsafe { bindings::rust_helper_udp_receive_is_outq(cmd) } {
        // SAFETY: The live socket supplies its queued output bytes.
        unsafe {
            *karg = bindings::rust_helper_udp_receive_queued_output(sk);
        }
        0
    // SAFETY: The helper preserves the platform ioctl number contract.
    } else if unsafe { bindings::rust_helper_udp_receive_is_inq(cmd) } {
        // SAFETY: The live socket owns the reader queue transaction.
        let queued = unsafe { rust_udp_first_packet_length(sk) };
        // SAFETY: The caller supplied writable ioctl output.
        unsafe { *karg = queued.max(0) };
        0
    } else {
        -(bindings::ENOIOCTLCMD as c_int)
    }
}

/// Scans the locked reader queue and removes invalid checksum packets.
///
/// # Safety
///
/// The caller must hold the UDP reader queue lock.
unsafe fn first_valid_skb(sk: *mut Sock, total: *mut c_uint) -> *mut Skb {
    loop {
        // SAFETY: The reader queue lock is held by the caller.
        let skb = unsafe { bindings::rust_helper_udp_receive_reader_peek(sk) };
        if skb.is_null() {
            return skb;
        }
        // SAFETY: The peeked datagram remains live under the reader lock.
        if unsafe { bindings::rust_helper_udp_receive_checksum_complete(skb) } {
            inc_stat(sk, STAT_CSUMERRORS);
            inc_stat(sk, STAT_INERRORS);
            // SAFETY: The live socket owns its UDP drop counter.
            unsafe { bindings::rust_helper_udp_receive_drops_inc(sk) };
            // SAFETY: The locked reader queue owns the invalid datagram.
            unsafe {
                bindings::rust_helper_udp_receive_unlink(sk, skb);
                *total = (*total)
                    .wrapping_add(bindings::rust_helper_udp_receive_skb_truesize(skb) as c_uint);
            }
            drop_skb(skb, DROP_UDP_CSUM);
            record_event(bindings::RUST_UDP_RECEIVE_EVENT_CSUM_ERROR as c_uint);
        } else {
            // SAFETY: The valid datagram permits cached checksum publication.
            unsafe { bindings::rust_helper_udp_receive_csum_unnecessary_set(skb) };
            return skb;
        }
    }
}

/// Releases one skb after a UDP datagram receive.
///
/// # Safety
///
/// `sk` must be live and `skb` ownership must transfer to this function.
#[export]
unsafe extern "C" fn skb_consume_udp(sk: *mut Sock, skb: *mut Skb, len: c_int) {
    // SAFETY: The live socket supplies its atomic peek-offset policy.
    if unsafe { bindings::rust_helper_udp_receive_peeking_with_offset(sk) } {
        // SAFETY: This reverses the forward peek offset.
        unsafe { bindings::rust_helper_udp_receive_peek_bwd(sk, len) };
    }

    // SAFETY: The packet remains live and exclusively owned by this call.
    if !unsafe { bindings::rust_helper_udp_receive_skb_shared(skb) } {
        // SAFETY: The exclusive packet transfers to deferred free.
        unsafe {
            bindings::rust_helper_udp_receive_skb_orphan(skb);
            bindings::rust_helper_udp_receive_skb_defer_free(skb);
        }
        record_event(bindings::RUST_UDP_RECEIVE_EVENT_CONSUME as c_uint);
        return;
    }

    // SAFETY: Shared skb release succeeds while one reference remains.
    if !unsafe { bindings::rust_helper_udp_receive_skb_unref(skb) } {
        return;
    }
    // SAFETY: The final shared reference must clear retained head state.
    if unsafe { bindings::rust_helper_udp_receive_skb_has_head_state(skb) } {
        // SAFETY: No other reference remains for head-state release.
        unsafe { bindings::rust_helper_udp_receive_skb_release_head_state(skb) };
    }
    // SAFETY: The packet is now stateless and solely owned by this call.
    unsafe { bindings::rust_helper_udp_receive_consume_stateless(skb) };
    record_event(bindings::RUST_UDP_RECEIVE_EVENT_CONSUME as c_uint);
}

/// Handles UDP receive requests that target the socket error queue.
///
/// # Safety
///
/// `sk`, `msg`, and `len` must match a live receive request.
#[export]
unsafe extern "C" fn udp_recvmsg(sk: *mut Sock, msg: *mut Msg, len: usize, flags: c_int) -> c_int {
    if flags & MSG_ERRQUEUE != 0 {
        // SAFETY: The socket error queue owns this receive operation.
        return unsafe { bindings::rust_helper_udp_receive_recv_error(sk, msg, len) };
    }

    let peeking = flags & MSG_PEEK != 0;
    loop {
        // SAFETY: The live socket supplies the current peek offset.
        let mut off = unsafe { bindings::rust_helper_udp_receive_peek_offset(sk, flags) };
        let mut error = 0;
        // SAFETY: The live socket owns the nonblocking receive transaction.
        let skb = unsafe {
            bindings::rust_helper_udp_receive_dequeue(sk, flags as c_uint, &mut off, &mut error)
        };
        if skb.is_null() {
            return error;
        }

        // SAFETY: The datagram was initialized by the UDP receive path.
        let ulen = unsafe { bindings::rust_helper_udp_receive_skb_len(skb) };
        let mut copied = len as c_uint;
        if copied > ulen.wrapping_sub(off as c_uint) {
            copied = ulen.wrapping_sub(off as c_uint);
        } else if copied < ulen {
            // SAFETY: The caller supplied writable message state.
            unsafe { (*msg).msg_flags |= MSG_TRUNC as bindings::__u32 };
            record_event(bindings::RUST_UDP_RECEIVE_EVENT_TRUNC as c_uint);
        }
        if peeking {
            record_event(bindings::RUST_UDP_RECEIVE_EVENT_PEEK as c_uint);
        }

        let mut checksum_valid = false;
        if copied < ulen || peeking {
            // SAFETY: The live datagram carries deferred checksum state.
            let unnecessary = unsafe { bindings::rust_helper_udp_receive_csum_unnecessary(skb) };
            checksum_valid = unnecessary
                // SAFETY: The helper completes the packet checksum.
                || !unsafe { bindings::rust_helper_udp_receive_checksum_complete(skb) };
            if !checksum_valid {
                // SAFETY: The live receive transaction owns the failed skb.
                unsafe { checksum_copy_error(sk, msg, skb, flags) };
                continue;
            }
        }

        if checksum_valid
            // SAFETY: A completed checksum remains valid for this packet.
            || unsafe { bindings::rust_helper_udp_receive_csum_unnecessary(skb) }
        {
            // SAFETY: The helper selects a copy primitive from immutable skb state.
            if unsafe { bindings::rust_helper_udp_receive_skb_is_linear(skb) } {
                // SAFETY: The live datagram and message own a linear copy.
                error = unsafe {
                    bindings::rust_helper_udp_receive_copy_linear(skb, copied as c_int, off, msg)
                };
            } else {
                // SAFETY: The live datagram and message own a datagram copy.
                error = unsafe {
                    bindings::rust_helper_udp_receive_copy_datagram(skb, off, msg, copied as c_int)
                };
            }
        } else {
            // SAFETY: The partial checksum is completed into the message copy.
            error = unsafe {
                bindings::rust_helper_udp_receive_copy_csum_datagram(skb, off, msg, copied as c_int)
            };
            if error == -(bindings::EINVAL as c_int) {
                // SAFETY: The live receive transaction owns the failed skb.
                unsafe { checksum_copy_error(sk, msg, skb, flags) };
                continue;
            }
        }

        if injected_failure(bindings::RUST_UDP_RECEIVE_FAIL_COPY as c_uint) {
            if !peeking {
                inc_stat(sk, STAT_INERRORS);
                // SAFETY: A failed non-peek copy charges the drop counter.
                unsafe { bindings::rust_helper_udp_receive_drops_inc(sk) };
            }
            drop_skb(skb, DROP_NOT_SPECIFIED);
            record_event(bindings::RUST_UDP_RECEIVE_EVENT_FAILURE as c_uint);
            return -(bindings::EIO as c_int);
        }

        if error != 0 {
            if !peeking {
                inc_stat(sk, STAT_INERRORS);
                // SAFETY: A failed non-peek copy charges the drop counter.
                unsafe { bindings::rust_helper_udp_receive_drops_inc(sk) };
            }
            drop_skb(skb, DROP_NOT_SPECIFIED);
            return error;
        }
        if !peeking {
            inc_stat(sk, STAT_INDATAGRAMS);
        }

        // SAFETY: The successful datagram supplies optional socket metadata.
        unsafe {
            bindings::rust_helper_udp_receive_cmsgs(msg, sk, skb);
            bindings::rust_helper_udp_receive_address(msg, sk, skb);
        }
        // SAFETY: The live socket selects optional GRO metadata.
        if unsafe { bindings::rust_helper_udp_receive_gro_enabled(sk) } {
            // SAFETY: The successful datagram supplies optional UDP metadata.
            unsafe { bindings::rust_helper_udp_receive_udp_cmsg(msg, sk, skb) };
        }
        // SAFETY: The live socket selects optional IPv4 control metadata.
        if unsafe { bindings::rust_helper_udp_receive_inet_cmsg(sk) } {
            // SAFETY: The successful datagram supplies optional IPv4 metadata.
            unsafe { bindings::rust_helper_udp_receive_ip_cmsg(msg, sk, skb, off) };
        }

        let mut result = copied as c_int;
        if flags & MSG_TRUNC != 0 {
            result = ulen as c_int;
        }
        // SAFETY: The completed receive transfers datagram ownership here.
        unsafe { skb_consume_udp(sk, skb, if peeking { -result } else { result }) };
        record_event(bindings::RUST_UDP_RECEIVE_EVENT_RECVMSG as c_uint);
        return result;
    }
}

/// Drops the current datagram after checksum completion or copy failure.
///
/// # Safety
///
/// `sk`, `msg`, and `skb` must describe a live receive transaction.
unsafe fn checksum_copy_error(sk: *mut Sock, msg: *mut Msg, skb: *mut Skb, flags: c_int) {
    // SAFETY: The locked reader queue owns an optional checksum-drop transition.
    if !unsafe { bindings::rust_helper_udp_receive_queue_drop(sk, skb, flags) } {
        inc_stat(sk, STAT_CSUMERRORS);
        inc_stat(sk, STAT_INERRORS);
    }
    drop_skb(skb, DROP_UDP_CSUM);
    // SAFETY: The retry yields after a checksum failure.
    unsafe { bindings::rust_helper_udp_receive_cond_resched() };
    // SAFETY: The retry must clear stale truncation state.
    unsafe { (*msg).msg_flags &= !(MSG_TRUNC as bindings::__u32) };
    record_event(bindings::RUST_UDP_RECEIVE_EVENT_RETRY as c_uint);
}

/// Delivers one queued UDP datagram to a socket read actor.
///
/// # Safety
///
/// `sk` must be live and `recv_actor` must accept a live datagram.
#[export]
unsafe extern "C" fn udp_read_skb(sk: *mut Sock, recv_actor: ReadActor) -> c_int {
    loop {
        let mut off = 0;
        let mut error = 0;
        // SAFETY: The live socket owns a nonblocking receive attempt.
        let skb = unsafe {
            bindings::rust_helper_udp_receive_dequeue(
                sk,
                MSG_DONTWAIT as c_uint,
                &mut off,
                &mut error,
            )
        };
        if skb.is_null() {
            return error;
        }
        // SAFETY: The live datagram carries deferred checksum state.
        if unsafe { bindings::rust_helper_udp_receive_checksum_complete(skb) } {
            inc_stat(sk, STAT_CSUMERRORS);
            inc_stat(sk, STAT_INERRORS);
            // SAFETY: A checksum failure charges the receive drop counter.
            unsafe { bindings::rust_helper_udp_receive_drops_inc(sk) };
            drop_skb(skb, DROP_UDP_CSUM);
            record_event(bindings::RUST_UDP_RECEIVE_EVENT_CSUM_ERROR as c_uint);
            continue;
        }
        // SAFETY: The actor receives a live packet after ownership publication.
        unsafe { bindings::rust_helper_udp_receive_owner(sk, skb) };
        record_event(bindings::RUST_UDP_RECEIVE_EVENT_READ_SKB as c_uint);
        return match recv_actor {
            Some(actor) => {
                // SAFETY: The read actor owns the live packet after this callback.
                unsafe { actor(sk, skb) }
            }
            None => -(bindings::EINVAL as c_int),
        };
    }
}

/// Initializes the UDP checksum state from the IPv4 pseudo-header.
///
/// # Safety
///
/// `skb` must contain a complete UDP header.
#[export]
unsafe extern "C" fn rust_udp_csum_init(skb: *mut Skb) -> c_int {
    // SAFETY: The helper performs the zero-check checksum initialization.
    if unsafe { bindings::rust_helper_udp_receive_csum_zero_check(skb) } != 0 {
        return 1;
    }
    // SAFETY: The live datagram exposes completed hardware checksum state.
    if unsafe { bindings::rust_helper_udp_receive_ip_summed_complete(skb) }
        // SAFETY: The live datagram exposes validation state.
        && !unsafe { bindings::rust_helper_udp_receive_csum_valid(skb) }
    {
        // SAFETY: Software-completed invalid checksums need no more work.
        if unsafe { bindings::rust_helper_udp_receive_csum_complete_sw(skb) } {
            return 1;
        }
        // SAFETY: Hardware values can be revalidated from packet data.
        unsafe { bindings::rust_helper_udp_receive_csum_complete_unset(skb) };
    }
    0
}

/// Delivers one packet to one matching unicast socket.
///
/// # Safety
///
/// `sk` must be live and `skb` ownership must transfer to this function.
#[export]
unsafe extern "C" fn rust_udp_unicast_deliver(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The helper retains checksum conversion policy and primitive.
    unsafe { bindings::rust_helper_udp_receive_convert_csum(sk, skb) };
    // SAFETY: The selected socket consumes the owned datagram.
    let ret = unsafe { queue_rcv_skb(sk, skb) };
    record_event(bindings::RUST_UDP_RECEIVE_EVENT_UNICAST as c_uint);
    if ret > 0 {
        -ret
    } else {
        0
    }
}

struct McastContext {
    net: *const Net,
    skb: *mut Skb,
    first: *mut Sock,
}

/// Clones and queues one additional matching multicast datagram.
///
/// # Safety
///
/// The C multicast walker supplies a live socket and context.
unsafe extern "C" fn mcast_visit(ctx: *mut c_void, sk: *mut Sock) -> bool {
    // SAFETY: The caller passes a live McastContext for the complete walk.
    let context = unsafe { &mut *(ctx.cast::<McastContext>()) };
    if context.first.is_null() {
        context.first = sk;
        return true;
    }

    // SAFETY: Each additional socket receives a private packet clone.
    let clone = unsafe { bindings::rust_helper_udp_receive_clone(context.skb) };
    if clone.is_null() {
        // SAFETY: The live socket and network namespace own drop statistics.
        unsafe {
            bindings::rust_helper_udp_receive_drops_inc(sk);
            bindings::rust_helper_udp_receive_inc_stat(context.net, STAT_RCVBUFERRORS);
            bindings::rust_helper_udp_receive_inc_stat(context.net, STAT_INERRORS);
        }
        return true;
    }

    // SAFETY: The clone transfers to the matching socket.
    if unsafe { queue_rcv_skb(sk, clone) } > 0 {
        // SAFETY: A resubmission result leaves the clone unqueued.
        unsafe { bindings::rust_helper_udp_receive_consume_skb(clone) };
    }
    true
}

/// Delivers one packet to every matching multicast socket.
///
/// # Safety
///
/// `net` must be live and `skb` ownership must transfer to this function.
#[export]
unsafe extern "C" fn rust_udp_multicast_deliver(
    net: *const Net,
    skb: *mut Skb,
    saddr: u32,
    daddr: u32,
) -> c_int {
    let mut context = McastContext {
        net,
        skb,
        first: ptr::null_mut(),
    };
    // SAFETY: The helper owns RCU hash traversal and supplies live sockets.
    unsafe {
        bindings::rust_helper_udp_receive_mcast_walk(
            net,
            skb,
            saddr,
            daddr,
            Some(mcast_visit),
            ptr::addr_of_mut!(context).cast(),
        );
    }

    let ret = if !context.first.is_null() {
        // SAFETY: The first socket consumes the original owned datagram.
        unsafe { queue_rcv_skb(context.first, skb) }
    } else {
        // SAFETY: No socket owns an unmatched original datagram.
        unsafe { bindings::rust_helper_udp_receive_consume_skb(skb) };
        // SAFETY: The live network namespace owns multicast drop statistics.
        unsafe {
            bindings::rust_helper_udp_receive_inc_stat(net, STAT_IGNOREDMULTI);
        }
        0
    };
    record_event(bindings::RUST_UDP_RECEIVE_EVENT_MCAST as c_uint);
    if ret > 0 {
        -ret
    } else {
        0
    }
}

/// Queues one datagram, retrying GSO packets one segment at a time.
///
/// # Safety
///
/// `sk` must be live and `skb` ownership must transfer to this function.
unsafe fn queue_rcv_skb(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The live socket decides whether GSO retry is required.
    if !unsafe { bindings::rust_helper_udp_receive_unexpected_gso(sk, skb) } {
        // SAFETY: The live socket owns queue admission of the transferred skb.
        return unsafe { queue_rcv_one_skb(sk, skb) };
    }

    record_event(bindings::RUST_UDP_RECEIVE_EVENT_GSO as c_uint);
    // SAFETY: The helper restores the network header before segmentation.
    unsafe { bindings::rust_helper_udp_receive_gso_prepare(skb) };
    // SAFETY: The live socket owns UDP segmentation of the transfer.
    let mut segments = unsafe { bindings::rust_helper_udp_receive_gso_segment(sk, skb) };
    while !segments.is_null() {
        let current = segments;
        // SAFETY: The cached next segment remains live until detachment.
        segments = unsafe { bindings::rust_helper_udp_receive_skb_next(current) };
        // SAFETY: The current segment leaves the temporary list.
        unsafe { bindings::rust_helper_udp_receive_segment_detach(current) };
        // SAFETY: The helper restores the UDP payload offset.
        unsafe { bindings::rust_helper_udp_receive_segment_pull(current) };
        // SAFETY: The segmented packet retains a validated checksum.
        unsafe { bindings::rust_helper_udp_receive_segment_csum(current) };
        // SAFETY: The segment transfers to one socket queue.
        let ret = unsafe { queue_rcv_one_skb(sk, current) };
        if ret > 0 {
            // SAFETY: A resubmission result transfers the segment to IP input.
            unsafe { bindings::rust_helper_udp_receive_protocol_deliver(current, ret) };
        }
    }
    0
}

/// Queues one non-GSO datagram after all socket policy checks.
///
/// # Safety
///
/// `sk` must be live and `skb` ownership must transfer to this function.
unsafe fn queue_rcv_one_skb(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The live socket and datagram enter IPv4 input policy.
    if !unsafe { bindings::rust_helper_udp_receive_xfrm(sk, skb) } {
        // SAFETY: The failed policy check consumes the transferred datagram.
        return unsafe { finish_queue_drop(sk, skb, DROP_XFRM) };
    }
    // SAFETY: The packet now enters the UDP socket owner.
    unsafe { bindings::rust_helper_udp_receive_netfilter_reset(skb) };

    // SAFETY: The socket owns its encapsulation callback state.
    if unsafe { bindings::rust_helper_udp_receive_encap_callable(sk) } {
        // SAFETY: Encapsulation receives only validated datagrams.
        if unsafe { bindings::rust_helper_udp_receive_checksum_complete(skb) } {
            // SAFETY: The failed checksum consumes the transferred datagram.
            return unsafe { finish_queue_csum_drop(sk, skb) };
        }
        // SAFETY: The live socket owns its protocol callback.
        let ret = unsafe { bindings::rust_helper_udp_receive_encap_call(sk, skb) };
        record_event(bindings::RUST_UDP_RECEIVE_EVENT_ENCAP as c_uint);
        if ret <= 0 {
            inc_stat(sk, STAT_INDATAGRAMS);
            return -ret;
        }
    }

    // SAFETY: A filter requires checksum completion before inspection.
    if unsafe { bindings::rust_helper_udp_receive_filter_present(sk) }
        // SAFETY: The live datagram carries deferred checksum state.
        && unsafe { bindings::rust_helper_udp_receive_checksum_complete(skb) }
    {
        // SAFETY: The failed checksum consumes the transferred datagram.
        return unsafe { finish_queue_csum_drop(sk, skb) };
    }
    // SAFETY: The helper applies the socket filter trim policy.
    let drop_reason = unsafe { bindings::rust_helper_udp_receive_filter(sk, skb) };
    if drop_reason != 0 {
        record_event(bindings::RUST_UDP_RECEIVE_EVENT_FILTER as c_uint);
        // SAFETY: The filter result consumes the transferred datagram.
        return unsafe { finish_queue_drop(sk, skb, drop_reason) };
    }

    // SAFETY: The accepted datagram publishes payload metadata.
    unsafe {
        bindings::rust_helper_udp_receive_pull_header(skb);
        bindings::rust_helper_udp_receive_pktinfo(sk, skb);
        bindings::rust_helper_udp_receive_queue_prepare(sk, skb);
    }
    let accepted = !injected_failure(bindings::RUST_UDP_RECEIVE_FAIL_ENQUEUE as c_uint);
    let rc = if accepted {
        // SAFETY: The socket charges and publishes the accepted datagram.
        unsafe { bindings::rust_helper_udp_receive_enqueue(sk, skb) }
    } else {
        -(bindings::ENOMEM as c_int)
    };
    if rc < 0 {
        let reason = if rc == -(bindings::ENOMEM as c_int) {
            inc_stat(sk, STAT_RCVBUFERRORS);
            DROP_RCVBUF
        } else {
            inc_stat(sk, STAT_MEMERRORS);
            DROP_PROTO_MEM
        };
        inc_stat(sk, STAT_INERRORS);
        // SAFETY: The trace observes the same failed enqueue transaction.
        unsafe { bindings::rust_helper_udp_receive_trace_fail(rc, sk, skb) };
        if !accepted {
            record_event(bindings::RUST_UDP_RECEIVE_EVENT_FAILURE as c_uint);
        }
        drop_socket_skb(sk, skb, reason);
        record_event(bindings::RUST_UDP_RECEIVE_EVENT_DROP as c_uint);
        return -1;
    }
    record_event(bindings::RUST_UDP_RECEIVE_EVENT_ENQUEUE as c_uint);
    0
}

/// Consumes one packet after a socket queue drop.
///
/// # Safety
///
/// `sk` must be live and `skb` ownership must transfer to this function.
unsafe fn finish_queue_drop(sk: *mut Sock, skb: *mut Skb, reason: c_uint) -> c_int {
    inc_stat(sk, STAT_INERRORS);
    // SAFETY: A socket queue drop charges the receive drop counter.
    unsafe { bindings::rust_helper_udp_receive_drops_inc(sk) };
    drop_socket_skb(sk, skb, reason);
    record_event(bindings::RUST_UDP_RECEIVE_EVENT_DROP as c_uint);
    -1
}

/// Consumes one packet after a socket queue checksum drop.
///
/// # Safety
///
/// `sk` must be live and `skb` ownership must transfer to this function.
unsafe fn finish_queue_csum_drop(sk: *mut Sock, skb: *mut Skb) -> c_int {
    inc_stat(sk, STAT_CSUMERRORS);
    record_event(bindings::RUST_UDP_RECEIVE_EVENT_CSUM_ERROR as c_uint);
    // SAFETY: The checksum failure consumes the transferred datagram.
    unsafe { finish_queue_drop(sk, skb, DROP_UDP_CSUM) }
}
