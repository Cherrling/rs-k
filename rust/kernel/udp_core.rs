// SPDX-License-Identifier: GPL-2.0-only

//! Native UDP socket and datagram flow control.
//!
//! Rust owns ephemeral port selection, IPv4 socket lookup fallback order,
//! receive-memory admission, producer publication, receive queue draining, and
//! packet validation and dispatch. C retains socket and protocol layouts,
//! hash chains, locks, allocators, statistics, callbacks, and transport
//! primitives.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint, c_ushort},
    ptr,
};
use macros::export;

type Net = bindings::net;
type Sock = bindings::sock;
type Skb = bindings::sk_buff;
type Dst = bindings::dst_entry;

const BITMAP_WORDS: usize = bindings::RUST_UDP_BITMAP_WORDS as usize;

const UDP_STAT_CSUMERRORS: c_uint = bindings::RUST_UDP_STAT_CSUMERRORS as c_uint;
const UDP_STAT_INERRORS: c_uint = bindings::RUST_UDP_STAT_INERRORS as c_uint;
const UDP_STAT_NOPORTS: c_uint = bindings::RUST_UDP_STAT_NOPORTS as c_uint;

const DROP_NOT_SPECIFIED: c_uint =
    bindings::skb_drop_reason_SKB_DROP_REASON_NOT_SPECIFIED as c_uint;
const DROP_PKT_TOO_SMALL: c_uint =
    bindings::skb_drop_reason_SKB_DROP_REASON_PKT_TOO_SMALL as c_uint;
const DROP_UDP_CSUM: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_UDP_CSUM as c_uint;
const DROP_NO_SOCKET: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_NO_SOCKET as c_uint;

#[cfg(CONFIG_UDP_CORE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_udp_test_failure(stage) }
}

#[cfg(not(CONFIG_UDP_CORE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_UDP_CORE_KUNIT_TEST)]
#[inline]
fn record_event(event: c_uint) {
    // SAFETY: The helper only updates task-scoped KUnit counters.
    unsafe { bindings::rust_helper_udp_test_event(event) };
}

#[cfg(not(CONFIG_UDP_CORE_KUNIT_TEST))]
#[inline]
fn record_event(_event: c_uint) {}

#[inline]
fn sock_is_error(sk: *const Sock) -> bool {
    // SAFETY: The caller passes a live or null socket pointer.
    !sk.is_null() && unsafe { bindings::rust_helper_udp_sock_is_error(sk) }
}

#[inline]
fn sock_is_null_or_error(sk: *const Sock) -> bool {
    sk.is_null() || sock_is_error(sk)
}

/// Selects and publishes one UDP port.
///
/// # Safety
///
/// `sk` must be live and exclusively entering the bind path.
#[export]
unsafe extern "C" fn udp_lib_get_port(
    sk: *mut Sock,
    snum: c_ushort,
    hash2_nulladdr: c_uint,
) -> c_int {
    // SAFETY: The live socket owns a table in its current network namespace.
    let (table, net, mask, log) = unsafe {
        let table = bindings::rust_helper_udp_table(sk);
        (
            table,
            bindings::rust_helper_udp_net(sk),
            bindings::rust_helper_udp_table_mask(table),
            bindings::rust_helper_udp_table_log(table),
        )
    };
    let mut port = snum;
    let mut slot = ptr::null_mut();

    if port == 0 {
        let mut low = 0;
        let mut high = 0;
        // SAFETY: The socket and output range storage are live.
        unsafe { bindings::rust_helper_udp_local_port_range(sk, &mut low, &mut high) };
        let remaining = (high - low + 1) as u32;
        // SAFETY: The range is local to this bind attempt and uses live net state.
        let (mut random, mut first) = unsafe {
            let random = bindings::rust_helper_udp_random_u32();
            let offset = bindings::rust_helper_udp_reciprocal_scale(random, remaining);
            (random, (offset as c_ushort).wrapping_add(low as c_ushort))
        };
        let stride = (mask + 1) as c_ushort;
        random = (random | 1).wrapping_mul(mask + 1);
        let last = first.wrapping_add(stride);

        loop {
            let mut found = false;
            // SAFETY: The live table selects a primary hash bucket.
            let candidate_slot = unsafe { bindings::rust_helper_udp_hashslot(table, net, first) };
            let mut bitmap = [0; BITMAP_WORDS];
            // SAFETY: The hash lock protects the candidate port set.
            unsafe {
                bindings::rust_helper_udp_hslot_lock_bh(candidate_slot);
                bindings::rust_helper_udp_lport_bitmap(
                    net,
                    port,
                    candidate_slot,
                    sk,
                    bitmap.as_mut_ptr(),
                );
            }

            port = first;
            loop {
                let in_range = low as c_ushort <= port && port <= high as c_ushort;
                // SAFETY: The primary hash lock protects the initialized bitmap.
                let (bit, reserved) = unsafe {
                    (
                        bindings::rust_helper_udp_bitmap_test(
                            bitmap.as_ptr(),
                            u32::from(port) >> log,
                        ),
                        bindings::rust_helper_udp_local_reserved_port(net, port),
                    )
                };
                if in_range && !bit && !reserved {
                    slot = candidate_slot;
                    found = true;
                    break;
                }
                port = port.wrapping_add(random as c_ushort);
                if port == first {
                    break;
                }
            }

            if found {
                break;
            }
            // SAFETY: This balances the candidate port lock.
            unsafe { bindings::rust_helper_udp_hslot_unlock_bh(candidate_slot) };
            // SAFETY: Allocation may search the complete local range.
            unsafe { bindings::rust_helper_udp_cond_resched() };
            first = first.wrapping_add(1);
            if first == last {
                return -(bindings::EADDRINUSE as c_int);
            }
        }
    } else {
        // SAFETY: The live table selects a primary hash bucket.
        slot = unsafe { bindings::rust_helper_udp_hashslot(table, net, port) };
        // SAFETY: The primary lock serializes writers for this port.
        unsafe { bindings::rust_helper_udp_hslot_lock_bh(slot) };

        // SAFETY: The primary lock remains held while querying bind policy.
        if unsafe { bindings::rust_helper_udp_hash2_on_bind(sk) }
            // SAFETY: The locked bucket owns a stable socket count.
            && unsafe { bindings::rust_helper_udp_hslot_count(slot) } > 10
        {
            // SAFETY: The socket is locked for this bind operation.
            let portaddr = unsafe { bindings::rust_helper_udp_portaddr_hash(sk) };
            let slot2_index = (portaddr ^ u32::from(port)) & mask;
            let null_index = hash2_nulladdr & mask;
            // SAFETY: The table index selects a live secondary bucket.
            let slot2 = unsafe { bindings::rust_helper_udp_hashslot2(table, slot2_index) };

            // SAFETY: Both bucket counts remain stable under the primary lock.
            if unsafe { bindings::rust_helper_udp_hslot_count(slot) }
                // SAFETY: The secondary bucket belongs to this live table.
                < unsafe { bindings::rust_helper_udp_hslot_count(slot2) }
            {
                // SAFETY: The primary bucket is locked for conflict inspection.
                if unsafe { bindings::rust_helper_udp_lport_inuse(net, port, slot, sk) } {
                    // SAFETY: This balances the primary port lock.
                    unsafe { bindings::rust_helper_udp_hslot_unlock_bh(slot) };
                    return -(bindings::EADDRINUSE as c_int);
                }
            } else {
                // SAFETY: The locked primary port protects the secondary query.
                let mut exists =
                    unsafe { bindings::rust_helper_udp_lport_inuse2(net, port, slot2, sk) };
                if !exists && null_index != slot2_index {
                    // SAFETY: The table index selects a live secondary bucket.
                    let null_slot =
                        unsafe { bindings::rust_helper_udp_hashslot2(table, null_index) };
                    // SAFETY: The primary lock serializes the alternate query.
                    exists =
                        unsafe { bindings::rust_helper_udp_lport_inuse2(net, port, null_slot, sk) };
                }
                if exists {
                    // SAFETY: This balances the primary port lock.
                    unsafe { bindings::rust_helper_udp_hslot_unlock_bh(slot) };
                    return -(bindings::EADDRINUSE as c_int);
                }
            }
        } else {
            // SAFETY: The locked primary bucket can be scanned safely.
            let exists = unsafe { bindings::rust_helper_udp_lport_inuse(net, port, slot, sk) };
            if exists {
                // SAFETY: This balances the primary port lock.
                unsafe { bindings::rust_helper_udp_hslot_unlock_bh(slot) };
                return -(bindings::EADDRINUSE as c_int);
            }
        }
    }

    // SAFETY: The port lock is held and the helper performs publication or
    // restores every partially published field on failure.
    let rc = unsafe { bindings::rust_helper_udp_finish_port(sk, port, slot) };
    // SAFETY: This releases the selected primary port lock.
    unsafe { bindings::rust_helper_udp_hslot_unlock_bh(slot) };
    rc
}

/// Hubs one connected UDP socket into the four-tuple hash.
///
/// # Safety
///
/// The caller must hold the socket lock and supply a live socket.
#[cfg(not(CONFIG_BASE_SMALL))]
#[export]
unsafe extern "C" fn udp4_hash4(sk: *mut Sock) {
    // SAFETY: The socket lock keeps its hash-state fields stable.
    if unsafe { bindings::rust_helper_udp4_hash4_required(sk) } {
        return;
    }
    // SAFETY: The socket lock keeps its live tuple stable.
    let hash = unsafe { bindings::rust_helper_udp4_hash4_value(sk) };
    // SAFETY: The live socket publishes its secondary and four-tuple nodes.
    unsafe { bindings::rust_helper_udp_lib_hash4(sk, hash as u16) };
}

/// Looks up one IPv4 UDP socket without acquiring a reference.
///
/// # Safety
///
/// The caller must hold `rcu_read_lock()` and keep all lookup keys live.
#[export]
unsafe extern "C" fn __udp4_lib_lookup(
    net: *const Net,
    saddr: u32,
    sport: u16,
    daddr: u32,
    dport: u16,
    dif: c_int,
    sdif: c_int,
    skb: *mut Skb,
) -> *mut Sock {
    // SAFETY: The caller keeps the live network namespace under RCU protection.
    let table = unsafe { (*net).ipv4.udp_table };
    let hnum = u32::from(u16::from_be(dport));
    // SAFETY: The live table and address select a secondary bucket.
    let mut slot2 =
        unsafe { bindings::rust_helper_udp_hashslot_for_port(net, table, daddr, hnum as c_ushort) };
    // SAFETY: The selected secondary bucket belongs to the live table.
    let mut result = if unsafe { bindings::rust_helper_udp_has_hash4(slot2) } {
        // SAFETY: The locked bucket state permits a four-tuple lookup.
        unsafe {
            bindings::rust_helper_udp_lookup4_raw(net, saddr, sport, daddr, hnum, dif, sdif, table)
        }
    } else {
        ptr::null_mut()
    };
    if !result.is_null() {
        return result;
    }

    // SAFETY: The secondary bucket and tuple remain live under RCU.
    result = unsafe {
        bindings::rust_helper_udp_lookup2_raw(net, saddr, sport, daddr, hnum, dif, sdif, slot2, skb)
    };
    // SAFETY: A non-error result is a live socket under RCU.
    if !sock_is_null_or_error(result)
        // SAFETY: The live socket state is readable under the current RCU lock.
        && unsafe { bindings::rust_helper_udp_sock_is_established(result) }
    {
        return result;
    }

    // SAFETY: The live skb and tuple are valid for reuseport BPF selection.
    let bpf =
        unsafe { bindings::rust_helper_udp_lookup_bpf(net, skb, saddr, sport, daddr, hnum, dif) };
    if !bpf.is_null() {
        return bpf;
    }
    if !result.is_null() {
        return if sock_is_error(result) {
            ptr::null_mut()
        } else {
            result
        };
    }

    // SAFETY: The live table selects the null-address fallback bucket.
    slot2 = unsafe { bindings::rust_helper_udp_hashslot_for_port(net, table, 0, hnum as c_ushort) };
    // SAFETY: The fallback bucket remains live under RCU.
    result = unsafe {
        bindings::rust_helper_udp_lookup2_raw(net, saddr, sport, 0, hnum, dif, sdif, slot2, skb)
    };
    if !sock_is_null_or_error(result) {
        return result;
    }

    // SAFETY: The primary bucket scans the same live RCU table.
    result = unsafe {
        bindings::rust_helper_udp_lookup1_raw(net, saddr, sport, daddr, hnum, dif, sdif, table)
    };
    if sock_is_error(result) {
        ptr::null_mut()
    } else {
        result
    }
}

/// Looks up a UDP socket from a receive skb.
///
/// # Safety
///
/// The skb must contain a live IPv4 and UDP header.
#[export]
unsafe extern "C" fn udp4_lib_lookup_skb(skb: *const Skb, sport: u16, dport: u16) -> *mut Sock {
    let mut net: *const Net = ptr::null();
    let mut saddr = 0;
    let mut daddr = 0;
    let mut dif = 0;
    let mut sdif = 0;
    // SAFETY: The receive skb carries the IPv4 tuple and interface metadata.
    unsafe {
        bindings::rust_helper_udp_lookup_skb_tuple(
            skb, sport, dport, &mut net, &mut saddr, &mut daddr, &mut dif, &mut sdif,
        );
        __udp4_lib_lookup(net, saddr, sport, daddr, dport, dif, sdif, ptr::null_mut())
    }
}

/// Looks up a UDP socket and acquires a reference.
///
/// # Safety
///
/// The caller must hold `rcu_read_lock()`.
#[cfg(any(
    CONFIG_NF_TPROXY_IPV4,
    CONFIG_NF_TPROXY_IPV4_MODULE,
    CONFIG_NF_SOCKET_IPV4,
    CONFIG_NF_SOCKET_IPV4_MODULE
))]
#[export]
unsafe extern "C" fn udp4_lib_lookup(
    net: *const Net,
    saddr: u32,
    sport: u16,
    daddr: u32,
    dport: u16,
    dif: c_int,
) -> *mut Sock {
    // SAFETY: The lookup remains inside the caller's RCU section.
    let sk = unsafe { __udp4_lib_lookup(net, saddr, sport, daddr, dport, dif, 0, ptr::null_mut()) };
    // SAFETY: A returned live socket can acquire one reference.
    unsafe { bindings::rust_helper_udp_lookup_acquire(sk) }
}

/// Replaces the cached receive destination for a UDP socket.
///
/// # Safety
///
/// `sk` must be live and `dst` must be valid for the packet path.
#[export]
unsafe extern "C" fn udp_sk_rx_dst_set(sk: *mut Sock, dst: *mut Dst) -> bool {
    // SAFETY: The helper only succeeds when the destination reference exists.
    if !unsafe { bindings::rust_helper_udp_dst_hold_safe(dst) } {
        return false;
    }
    // SAFETY: The atomic exchange owns the previous cached reference.
    let old = unsafe { bindings::rust_helper_udp_rx_dst_swap(sk, dst) };
    // SAFETY: The exchange transferred the old cached reference to this path.
    unsafe { bindings::dst_release(old) };
    old != dst
}

/// Charges and publishes one datagram to a UDP receive queue.
///
/// # Safety
///
/// `sk` must be live and `skb` ownership transfers to this function.
#[export]
unsafe extern "C" fn __udp_enqueue_schedule_skb(sk: *mut Sock, skb: *mut Skb) -> c_int {
    // SAFETY: The producer pins this queue for the complete ownership
    // transaction. The socket and skb are live for initial accounting.
    let (queue, socket_rmem, prod_rmem, rcvbuf, mut size) = unsafe {
        let queue = bindings::rust_helper_udp_prod_queue(sk);
        (
            queue,
            bindings::rust_helper_udp_socket_rmem(sk),
            bindings::rust_helper_udp_prod_rmem(queue),
            bindings::rust_helper_udp_receive_limit(sk),
            bindings::rust_helper_udp_skb_raw_truesize(skb),
        )
    };
    let rmem = socket_rmem.wrapping_add(prod_rmem);
    let mut overflow = rmem.wrapping_add(size as c_uint) > rcvbuf;

    if overflow && rcvbuf <= (c_int::MAX as c_uint) >> 1 && rmem == 0 {
        overflow = false;
    }
    if overflow {
        record_event(bindings::RUST_UDP_EVENT_ENQUEUE_DROP as c_uint);
        // SAFETY: This is the socket's immediate drop path.
        unsafe { bindings::rust_helper_udp_drops_inc(sk) };
        return -(bindings::ENOMEM as c_int);
    }

    if rmem > (rcvbuf >> 1) {
        // SAFETY: Condensing preserves the owned skb.
        unsafe { bindings::rust_helper_udp_condense_skb(skb) };
        // SAFETY: The scratch contains the condensed owned-skb size.
        size = unsafe { bindings::rust_helper_udp_skb_truesize(skb) };
    }
    // SAFETY: The skb scratch records the receive-size metadata.
    unsafe { bindings::rust_helper_udp_set_skb_scratch(skb) };

    if injected_failure(bindings::RUST_UDP_TEST_FAIL_ENQUEUE as c_uint) {
        record_event(bindings::RUST_UDP_EVENT_ENQUEUE_DROP as c_uint);
        // SAFETY: The injected failure follows a successful charge decision.
        unsafe {
            bindings::rust_helper_udp_drops_inc(sk);
        }
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The size has entered the producer owner's accounting.
    unsafe { bindings::rust_helper_udp_receive_rmem_add(queue, size as c_uint) };
    // SAFETY: The first producer drains and publishes the complete batch.
    if !unsafe { bindings::rust_helper_udp_prod_add(queue, skb) } {
        return 0;
    }

    // SAFETY: The live socket owns its drop counter.
    let dropcount = unsafe { bindings::rust_helper_udp_receive_dropcount(sk) };
    // SAFETY: The receive queue lock protects forwarding allocation.
    unsafe { bindings::rust_helper_udp_receive_lock(sk) };
    // SAFETY: This producer now owns the detached and reversed batch.
    let mut batch = unsafe { bindings::rust_helper_udp_llist_detach(queue) };
    let mut to_drop: *mut Skb = ptr::null_mut();
    let mut total_size: c_int = 0;
    let mut queue_size: c_int = 0;
    let mut queued = 0;

    while !batch.is_null() {
        let current = batch;
        // SAFETY: The current llist node remains owned by this producer.
        batch = unsafe { bindings::rust_helper_udp_llist_next(current) };
        // SAFETY: The current node owns a recorded receive-size scratch.
        size = unsafe { bindings::rust_helper_udp_skb_truesize(current) };
        total_size = total_size.wrapping_add(size);
        // SAFETY: Forward allocation may fail independently for each skb.
        if unsafe { bindings::rust_helper_udp_rmem_schedule(sk, size) } != 0 {
            // SAFETY: The failed skb joins the local drop chain.
            unsafe { bindings::rust_helper_udp_skb_set_next(current, to_drop) };
            to_drop = current;
            continue;
        }
        queue_size = queue_size.wrapping_add(size);
        // SAFETY: The successful schedule transferred this skb ownership.
        unsafe {
            bindings::rust_helper_udp_forward_alloc_add(sk, -size);
            bindings::rust_helper_udp_queue_tail(sk, current, dropcount);
        }
        queued += 1;
    }

    // SAFETY: Publish the aggregate receive-memory charge.
    unsafe { bindings::rust_helper_udp_socket_rmem_add(sk, queue_size as c_uint) };
    // SAFETY: This balances the receive queue lock.
    unsafe { bindings::rust_helper_udp_receive_unlock(sk) };
    // SAFETY: Wake each newly queued datagram's exclusive reader.
    unsafe { bindings::rust_helper_udp_receive_wake(sk, queued) };
    // SAFETY: The producer owns the detached drop chain.
    unsafe { bindings::rust_helper_udp_drop_batch(sk, to_drop) };
    // SAFETY: The complete detached batch leaves producer accounting.
    unsafe { bindings::rust_helper_udp_prod_rmem_sub(queue, total_size as c_uint) };
    record_event(bindings::RUST_UDP_EVENT_QUEUED as c_uint);
    0
}

/// Releases one datagram's receive memory.
///
/// # Safety
///
/// The caller owns `skb` and its receive-memory charge.
#[export]
unsafe extern "C" fn udp_skb_destructor(sk: *mut Sock, skb: *mut Skb) {
    // SAFETY: The skb is live, belongs to this socket, and has scratch state.
    let size = unsafe {
        bindings::rust_helper_udp_skb_prefetch(skb);
        bindings::rust_helper_udp_skb_truesize(skb)
    } as c_uint;
    // SAFETY: A partial release preserves the forwarding deficit.
    unsafe { bindings::rust_helper_udp_rmem_release(sk, size, 1, false) };
}

/// Purges every queued datagram during final UDP socket destruction.
///
/// # Safety
///
/// No other receive operation may access `sk`.
#[export]
unsafe extern "C" fn udp_destruct_common(sk: *mut Sock) {
    // SAFETY: Destruction owns both queues.
    unsafe { bindings::rust_helper_udp_splice_reader(sk) };
    let mut total: c_uint = 0;
    loop {
        // SAFETY: The reader queue is owned by this destruction path.
        let skb = unsafe { bindings::rust_helper_udp_dequeue_reader(sk) };
        if skb.is_null() {
            break;
        }
        // SAFETY: The dequeued skb remains live until explicitly freed.
        let size = unsafe { bindings::rust_helper_udp_skb_truesize(skb) } as c_uint;
        total = total.wrapping_add(size);
        // SAFETY: The destruction path owns the dequeued skb.
        unsafe { bindings::rust_helper_udp_free_receive_skb(skb) };
    }
    // SAFETY: Destruction holds the receive queue lock.
    unsafe { bindings::rust_helper_udp_rmem_release(sk, total, 0, true) };
    // SAFETY: No producer can reach the per-node queue after socket removal.
    unsafe { bindings::rust_helper_udp_free_prod_queue(sk) };
}

/// Receives one datagram and drains any pending producer batch.
///
/// # Safety
///
/// `sk` must be live. `off` and `err` must be writable.
#[export]
unsafe extern "C" fn __skb_recv_udp(
    sk: *mut Sock,
    flags: c_uint,
    off: *mut c_int,
    err: *mut c_int,
) -> *mut Skb {
    // SAFETY: The live socket supplies its receive timeout and flags.
    let mut timeo = unsafe { bindings::rust_helper_udp_receive_timeo(sk, flags) };
    let nonblock = flags & bindings::MSG_DONTWAIT != 0;
    let peeking = flags & bindings::MSG_PEEK != 0;

    'outer: loop {
        // SAFETY: The socket remains live through receive.
        let mut error = unsafe { bindings::rust_helper_udp_sock_error(sk) };
        if error != 0 {
            // SAFETY: The caller supplied writable error storage.
            unsafe { *err = error };
            return ptr::null_mut();
        }
        error = -(bindings::EAGAIN as c_int);

        loop {
            // SAFETY: The reader queue lock protects dequeue and memory release.
            unsafe { bindings::rust_helper_udp_reader_lock_bh(sk) };
            // SAFETY: The helper receives from the locked reader queue.
            let skb = unsafe { bindings::rust_helper_udp_try_recv(sk, flags, off, err) };
            if !skb.is_null() {
                if !peeking {
                    // SAFETY: The dequeued skb transfers to the caller.
                    unsafe { udp_skb_destructor(sk, skb) };
                }
                // SAFETY: This balances the reader queue lock.
                unsafe { bindings::rust_helper_udp_reader_unlock_bh(sk) };
                return skb;
            }

            // SAFETY: The receive queue remains reachable through the live socket.
            let busy = if unsafe { bindings::rust_helper_udp_receive_queue_empty(sk) } {
                // SAFETY: This balances the reader queue lock.
                unsafe { bindings::rust_helper_udp_reader_unlock_bh(sk) };
                true
            } else {
                // SAFETY: The plain lock serializes the producer queue splice.
                unsafe { bindings::rust_helper_udp_receive_lock_plain(sk) };
                // SAFETY: Moving the producer queue preserves FIFO order.
                unsafe { bindings::rust_helper_udp_splice_receive_reader(sk) };
                // SAFETY: The reader lock is still held while retrying receive.
                let skb = unsafe { bindings::rust_helper_udp_try_recv(sk, flags, off, err) };
                if !skb.is_null() && !peeking {
                    // SAFETY: The locked reader queue performs partial release.
                    unsafe { bindings::rust_helper_udp_skb_dtor_locked(sk, skb) };
                }
                // SAFETY: Release both queue locks in producer order.
                unsafe {
                    bindings::rust_helper_udp_receive_unlock_plain(sk);
                    bindings::rust_helper_udp_reader_unlock_bh(sk);
                }
                if !skb.is_null() {
                    return skb;
                }
                true
            };

            if busy {
                // SAFETY: Busy polling is optional for this socket mode.
                if !unsafe { bindings::rust_helper_udp_can_busy_loop(sk) } {
                    break;
                }
                // SAFETY: A nonblocking receive also uses nonblocking polling.
                unsafe { bindings::rust_helper_udp_busy_loop(sk, nonblock) };
            }
            // SAFETY: The live socket owns the producer queue lockless state.
            if unsafe { bindings::rust_helper_udp_receive_queue_empty(sk) } {
                break;
            }
        }

        // SAFETY: A positive timeout admits a wait; zero timeout exits.
        // SAFETY: A positive timeout permits a socket wait with writable state.
        if timeo == 0 || !unsafe { bindings::rust_helper_udp_wait_more(sk, &mut error, &mut timeo) }
        {
            // SAFETY: The caller supplied writable error storage.
            unsafe { *err = error };
            break 'outer;
        }
    }
    // SAFETY: The caller supplied writable error storage.
    unsafe { *err = -(bindings::EAGAIN as c_int) };
    ptr::null_mut()
}

#[inline]
fn drop_skb(sk: *mut Sock, skb: *mut Skb, reason: c_uint) {
    // SAFETY: The caller owns the packet and a possibly-null socket.
    unsafe {
        bindings::sk_skb_reason_drop(sk, skb, reason as bindings::skb_drop_reason);
    }
}

/// Validates and dispatches one received IPv4 UDP packet.
///
/// # Safety
///
/// The network stack transfers ownership of `skb` to this function.
#[export]
unsafe extern "C" fn udp_rcv(skb: *mut Skb) -> c_int {
    let mut drop_reason = DROP_NOT_SPECIFIED;
    record_event(bindings::RUST_UDP_EVENT_RCV as c_uint);
    // SAFETY: The network stack transferred a live skb to this handler.
    if !unsafe {
        bindings::rust_helper_udp_may_pull(skb, core::mem::size_of::<bindings::udphdr>() as c_uint)
    } {
        record_event(bindings::RUST_UDP_EVENT_NO_HEADER as c_uint);
        // SAFETY: This drop path owns the unchanged packet.
        return unsafe { finish_udp_drop(ptr::null_mut(), skb, drop_reason) };
    }

    let mut saddr = 0;
    let mut daddr = 0;
    let mut sport = 0;
    let mut dport = 0;
    // SAFETY: The header was pulled and header pointers remain valid.
    let ulen = unsafe {
        bindings::rust_helper_udp_header_info(skb, &mut saddr, &mut daddr, &mut sport, &mut dport)
    };
    // SAFETY: The pulled packet remains live and readable.
    let skb_len = unsafe { bindings::rust_helper_udp_skb_len(skb) };
    if ulen > skb_len || ulen < core::mem::size_of::<bindings::udphdr>() as c_uint {
        record_event(bindings::RUST_UDP_EVENT_SHORT as c_uint);
        // SAFETY: The log helper observes the owned malformed packet.
        unsafe {
            bindings::rust_helper_udp_log_short_packet(skb, saddr, sport, ulen, daddr, dport);
        }
        drop_reason = DROP_PKT_TOO_SMALL;
        // SAFETY: This path still owns the malformed packet.
        return unsafe { finish_udp_drop(ptr::null_mut(), skb, drop_reason) };
    }
    if ulen < skb_len {
        // SAFETY: Trimming preserves the calculated transport length.
        if unsafe { bindings::rust_helper_udp_trim(skb, ulen) } != 0 {
            record_event(bindings::RUST_UDP_EVENT_SHORT as c_uint);
            drop_reason = DROP_PKT_TOO_SMALL;
            // SAFETY: Failed trimming leaves this path as the packet owner.
            return unsafe { finish_udp_drop(ptr::null_mut(), skb, drop_reason) };
        }
    }
    // SAFETY: The packet now has one complete UDP header.
    if unsafe { bindings::rust_helper_udp_csum_init(skb) } != 0 {
        record_event(bindings::RUST_UDP_EVENT_CSUM as c_uint);
        drop_reason = DROP_UDP_CSUM;
        // SAFETY: The log helper observes the owned packet and parsed tuple.
        unsafe {
            bindings::rust_helper_udp_log_checksum(skb, saddr, sport, daddr, dport, ulen);
        }
        // SAFETY: Checksum failure consumes this owned packet.
        return unsafe { finish_udp_csum_drop(skb, drop_reason) };
    }

    // SAFETY: The live packet device selects its network namespace.
    let net = unsafe { bindings::rust_helper_udp_skb_net(skb) };
    let mut refcounted = false;
    // SAFETY: Socket stealing may return a referenced socket or an error.
    let stolen = unsafe {
        bindings::rust_helper_udp_steal_sock(net, skb, saddr, sport, daddr, dport, &mut refcounted)
    };
    if !sock_is_error(stolen) && !stolen.is_null() {
        record_event(bindings::RUST_UDP_EVENT_STOLEN as c_uint);
        let sk = stolen;
        // SAFETY: The stolen socket and packet are live under receive RCU.
        let dst = unsafe { bindings::rust_helper_udp_skb_dst(skb) };
        // SAFETY: This path is already under the receive RCU section.
        let cached = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*sk).sk_rx_dst)) };
        if cached != dst {
            // SAFETY: The socket owns its cached destination transition.
            unsafe { udp_sk_rx_dst_set(sk, dst) };
        }
        // SAFETY: The helper performs the C encap and queue callbacks.
        let ret = unsafe { bindings::rust_helper_udp_unicast_deliver(sk, skb) };
        if refcounted {
            // SAFETY: The steal path transferred one socket reference.
            unsafe { bindings::rust_helper_udp_sock_put(sk) };
        }
        return ret;
    }

    // SAFETY: The receive packet carries a live route destination.
    if unsafe { bindings::rust_helper_udp_rt_multicast(skb) } {
        record_event(bindings::RUST_UDP_EVENT_MCAST as c_uint);
        // SAFETY: Multicast delivery consumes or clones the owned packet.
        return unsafe { bindings::rust_helper_udp_multicast_deliver(net, skb, saddr, daddr) };
    }

    let mut dif = 0;
    let mut sdif = 0;
    // SAFETY: The live receive skb owns the interface metadata.
    unsafe { bindings::rust_helper_udp_skb_iif_sdif(skb, &mut dif, &mut sdif) };
    // SAFETY: The lookup runs under the current receive RCU section.
    let sk = unsafe { __udp4_lib_lookup(net, saddr, sport, daddr, dport, dif, sdif, skb) };
    if !sk.is_null() {
        record_event(bindings::RUST_UDP_EVENT_LOOKUP as c_uint);
        // SAFETY: The selected socket consumes this packet.
        return unsafe { bindings::rust_helper_udp_unicast_deliver(sk, skb) };
    }

    // SAFETY: The owned packet can enter the XFRM input policy check.
    if !unsafe { bindings::rust_helper_udp_no_socket_policy(skb) } {
        // SAFETY: A policy rejection consumes the owned packet.
        return unsafe { finish_udp_drop(ptr::null_mut(), skb, drop_reason) };
    }
    // SAFETY: No protocol callback owns the conntrack state now.
    unsafe { bindings::rust_helper_udp_netfilter_reset(skb) };
    // SAFETY: The owned packet remains live for checksum completion.
    if unsafe { bindings::rust_helper_udp_checksum_complete(skb) } {
        record_event(bindings::RUST_UDP_EVENT_CSUM as c_uint);
        drop_reason = DROP_UDP_CSUM;
        // SAFETY: The log helper observes the owned packet and parsed tuple.
        unsafe {
            bindings::rust_helper_udp_log_checksum(skb, saddr, sport, daddr, dport, ulen);
        }
        // SAFETY: Checksum failure consumes this owned packet.
        return unsafe { finish_udp_csum_drop(skb, drop_reason) };
    }

    drop_reason = DROP_NO_SOCKET;
    record_event(bindings::RUST_UDP_EVENT_NO_SOCKET as c_uint);
    // SAFETY: No-socket handling reports the unreachable port once.
    unsafe {
        bindings::rust_helper_udp_inc_stats(net, UDP_STAT_NOPORTS);
        bindings::rust_helper_udp_no_port(net, skb);
    }
    // SAFETY: The missing socket path drops the packet with no socket owner.
    unsafe {
        bindings::sk_skb_reason_drop(
            ptr::null_mut(),
            skb,
            drop_reason as bindings::skb_drop_reason,
        );
    }
    0
}

/// Consumes one packet after a UDP receive failure.
///
/// # Safety
///
/// `skb` ownership must transfer to this function. `sk` must be live or null.
#[inline]
unsafe fn finish_udp_drop(sk: *mut Sock, skb: *mut Skb, reason: c_uint) -> c_int {
    // SAFETY: The transfer of skb ownership guarantees a live device.
    let net = unsafe { bindings::rust_helper_udp_skb_net(skb) };
    // SAFETY: Every protocol-handler drop updates the input error counter.
    unsafe { bindings::rust_helper_udp_inc_stats(net, UDP_STAT_INERRORS) };
    drop_skb(sk, skb, reason);
    record_event(bindings::RUST_UDP_EVENT_DROPPED as c_uint);
    0
}

/// Consumes one packet after a UDP checksum failure.
///
/// # Safety
///
/// `skb` ownership must transfer to this function.
#[inline]
unsafe fn finish_udp_csum_drop(skb: *mut Skb, reason: c_uint) -> c_int {
    // SAFETY: The transfer of skb ownership guarantees a live device.
    let net = unsafe { bindings::rust_helper_udp_skb_net(skb) };
    // SAFETY: The live network namespace owns checksum counters.
    unsafe { bindings::rust_helper_udp_inc_stats(net, UDP_STAT_CSUMERRORS) };
    // SAFETY: This helper forwards the same packet ownership.
    unsafe { finish_udp_drop(ptr::null_mut(), skb, reason) }
}
