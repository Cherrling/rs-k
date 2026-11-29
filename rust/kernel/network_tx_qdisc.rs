// SPDX-License-Identifier: GPL-2.0-only

//! Native network transmit queue selection and generic qdisc policy.
//!
//! Rust owns packet preparation, cgroup and egress sequencing, XPS and socket
//! queue selection, noqueue recursion handling, qdisc enqueue and bypass,
//! deferred-list draining, dequeue batching, transmit retry, queue-stop
//! handling, budget exhaustion, qdisc creation rollback, and reset ordering.
//! C retains object layouts, skb and queue primitives, locks, interrupts,
//! allocation, callbacks, tracing, statistics, and driver transmit.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

type NetDevice = bindings::net_device;
type NetdevQueue = bindings::netdev_queue;
type Qdisc = bindings::Qdisc;
type QdiscOps = bindings::Qdisc_ops;
type Skb = bindings::sk_buff;
type SkbHead = bindings::sk_buff_head;
type Sock = bindings::sock;
type SpinLock = bindings::spinlock_t;

const NET_XMIT_SUCCESS: c_int = bindings::NET_XMIT_SUCCESS as c_int;
const NET_XMIT_DROP: c_int = bindings::NET_XMIT_DROP as c_int;
const NETDEV_TX_OK: c_int = bindings::netdev_tx_NETDEV_TX_OK as c_int;
const NETDEV_TX_BUSY: c_int = bindings::netdev_tx_NETDEV_TX_BUSY as c_int;

const EINPROGRESS: c_int = bindings::EINPROGRESS as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;
const ENETDOWN: c_int = bindings::ENETDOWN as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;
const ENOBUFS: c_int = bindings::ENOBUFS as c_int;

const NO_QUEUE_MAPPING: u16 = u16::MAX;

const TCQ_F_CAN_BYPASS: c_uint = bindings::TCQ_F_CAN_BYPASS as c_uint;
const TCQ_F_ONETXQUEUE: c_uint = bindings::TCQ_F_ONETXQUEUE as c_uint;
const TCQ_F_CPUSTATS: c_uint = bindings::TCQ_F_CPUSTATS as c_uint;
const TCQ_F_NOLOCK: c_uint = bindings::TCQ_F_NOLOCK as c_uint;

const DEFER_FIRST: c_int = bindings::RUST_TX_QDISC_DEFER_FIRST as c_int;
const DEFER_PENDING: c_int = bindings::RUST_TX_QDISC_DEFER_PENDING as c_int;
const DEFER_DROP: c_int = bindings::RUST_TX_QDISC_DEFER_DROP as c_int;
const DROP_BURST: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_QDISC_BURST_DROP as c_uint;

const SKB_XOFF_MAGIC: *mut Skb = ptr::dangling_mut::<Skb>();

#[cfg(CONFIG_NETWORK_TX_QDISC_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped test state.
    unsafe { bindings::rust_helper_tx_test_failure(stage) }
}

#[cfg(not(CONFIG_NETWORK_TX_QDISC_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn qdisc_flags(q: *const Qdisc) -> c_uint {
    // SAFETY: The caller supplies a live qdisc.
    unsafe { (*q).flags }
}

#[inline]
fn qdisc_dequeue_cb(q: *mut Qdisc) -> *mut Skb {
    // SAFETY: The caller supplies a live qdisc.
    match unsafe { (*q).dequeue } {
        // SAFETY: The callback follows the qdisc dequeue contract.
        Some(dequeue) => unsafe { dequeue(q) },
        None => ptr::null_mut(),
    }
}

#[inline]
fn qdisc_run(q: *mut Qdisc) -> *mut Skb {
    // SAFETY: The caller supplies a live qdisc and holds the required lock
    // when the qdisc is not lockless.
    if unsafe { bindings::rust_helper_tx_qdisc_run_begin(q) } {
        // SAFETY: This thread owns the qdisc running state.
        unsafe { __qdisc_run(q) };
        // SAFETY: This pairs with the successful run-begin above.
        return unsafe { bindings::rust_helper_tx_qdisc_run_end(q) };
    }
    ptr::null_mut()
}

/// Applies the cgroup network priority to an unprioritized skb.
///
/// # Safety
///
/// `skb` must remain live for this call and its reads must be protected by the
/// caller's RCU bottom-half section.
unsafe fn update_priority(skb: *mut Skb) {
    // SAFETY: The caller supplies a live skb.
    if unsafe { bindings::rust_helper_tx_skb_priority(skb) } != 0 {
        return;
    }
    // SAFETY: The caller holds the receive-side RCU bottom-half contract.
    let map =
        unsafe { bindings::rust_helper_tx_read_priomap(bindings::rust_helper_tx_skb_dev(skb)) };
    if map.is_null() {
        return;
    }
    // SAFETY: The skb supplies an optional live full socket.
    let sk = unsafe { bindings::rust_helper_tx_full_sk(skb) };
    if sk.is_null() {
        return;
    }
    // SAFETY: The full socket supplies a live cgroup priority index.
    let index = unsafe { bindings::rust_helper_tx_sock_prioidx(sk) };
    // SAFETY: The RCU-protected map remains live for this comparison.
    if index < unsafe { bindings::rust_helper_tx_priomap_len(map) } {
        // SAFETY: The index was checked against the map length.
        let priority = unsafe { bindings::rust_helper_tx_priomap_read(map, index) };
        // SAFETY: The skb belongs to this transmit path.
        unsafe { bindings::rust_helper_tx_set_skb_priority(skb, priority) };
    }
}

/// Prepares and transmits one skb through the network device stack.
///
/// # Safety
///
/// `skb` must be a live transmit buffer. The call consumes its ownership.
#[export]
unsafe extern "C" fn __dev_queue_xmit(skb: *mut Skb, sb_dev: *mut NetDevice) -> c_int {
    let mut skb = skb;
    // SAFETY: The caller transfers an owned skb with a live device.
    let dev = unsafe { bindings::rust_helper_tx_skb_dev(skb) };
    let mut txq: *mut NetdevQueue = ptr::null_mut();
    let mut rc = -ENOMEM;
    // SAFETY: The caller supplies the original queue-transmit contract.
    unsafe { bindings::rust_helper_tx_prepare_queue_xmit(skb) };
    // SAFETY: The skb belongs to this transmit attempt.
    let mut reason: c_uint = unsafe { bindings::rust_helper_tx_pkt_len_segs_init(skb) } as c_uint;
    if reason != 0 {
        // SAFETY: The invalid skb remains owned by this path.
        unsafe {
            bindings::rust_helper_tx_drop_counter(dev);
            bindings::rust_helper_tx_free_skb_reason(skb, reason as c_uint);
        }
        return -EINVAL;
    }

    // SAFETY: The transmit path balances this RCU bottom-half section below.
    unsafe { bindings::rust_helper_tx_rcu_read_lock_bh() };
    // SAFETY: The skb and device remain live in the RCU section.
    unsafe { update_priority(skb) };
    // SAFETY: The skb belongs to this transmit path.
    unsafe { bindings::rust_helper_tx_mark_egress(skb) };

    #[cfg(CONFIG_NET_EGRESS)]
    // SAFETY: The transmit path runs with the egress static-key enabled.
    if unsafe { bindings::rust_helper_tx_egress_needed() } {
        // SAFETY: The netfilter egress hook state remains valid here.
        if unsafe { bindings::rust_helper_tx_nf_egress_active() } {
            // SAFETY: The egress hook consumes or returns the owned skb.
            skb = unsafe { bindings::rust_helper_tx_nf_egress(skb, &mut rc, dev) };
            if skb.is_null() {
                // SAFETY: This closes the RCU section opened above.
                unsafe { bindings::rust_helper_tx_rcu_read_unlock_bh() };
                return rc;
            }
        }

        // SAFETY: The task-scoped bypass state belongs to this transmit.
        let saved_skip = unsafe { bindings::rust_helper_tx_skip_txqueue(false) };
        // SAFETY: The skb remains live through the egress classifier.
        unsafe { bindings::rust_helper_tx_nf_skip_egress(skb, true) };
        // SAFETY: Traffic-control egress consumes or returns the owned skb.
        skb = unsafe { bindings::rust_helper_tx_sch_egress(skb, &mut rc, dev) };
        if skb.is_null() {
            // SAFETY: Restore the state saved immediately above.
            unsafe {
                bindings::rust_helper_tx_skip_txqueue(saved_skip);
                bindings::rust_helper_tx_rcu_read_unlock_bh();
            }
            return rc;
        }
        // SAFETY: The skb survived traffic-control egress.
        unsafe { bindings::rust_helper_tx_nf_skip_egress(skb, false) };
        // SAFETY: This restores the previous task-scoped state.
        if unsafe { bindings::rust_helper_tx_skip_txqueue(saved_skip) } {
            // SAFETY: The skb retains a valid queue mapping from egress.
            txq = unsafe { bindings::rust_helper_tx_queue_mapping(dev, skb) };
        }
    }

    // SAFETY: The live device supplies the transmit destination policy.
    if unsafe { bindings::rust_helper_tx_xmit_dst_release(dev) } {
        // SAFETY: The device does not need the destination during transmit.
        unsafe { bindings::rust_helper_tx_skb_dst_drop(skb) };
    } else {
        // SAFETY: The forced reference belongs to this skb.
        unsafe { bindings::rust_helper_tx_skb_dst_force(skb) };
    }

    if txq.is_null() {
        // SAFETY: The device and skb select one live transmit queue.
        txq = unsafe { netdev_core_pick_tx(dev, skb, sb_dev) };
    }
    // SAFETY: The selected queue remains live under RCU for this transmit.
    let q = unsafe { bindings::rust_helper_tx_read_qdisc(txq) };
    // SAFETY: The skb is still owned and ready for tracing.
    unsafe { bindings::rust_helper_tx_trace_queue(skb) };

    // SAFETY: The selected qdisc remains live under the RCU section.
    if unsafe { (*q).enqueue.is_some() } {
        // SAFETY: The qdisc path consumes skb ownership before returning.
        rc = unsafe { __dev_xmit_skb(skb, q, dev, txq) };
        // SAFETY: This closes the RCU section opened above.
        unsafe { bindings::rust_helper_tx_rcu_read_unlock_bh() };
        return rc;
    }

    // SAFETY: The live device supplies the noqueue readiness state.
    if !unsafe { bindings::rust_helper_tx_device_up(dev) } {
        reason = bindings::skb_drop_reason_SKB_DROP_REASON_DEV_READY as c_uint;
        // SAFETY: The noqueue drop path frees the remaining skb.
        unsafe {
            bindings::rust_helper_tx_rcu_read_unlock_bh();
            bindings::rust_helper_tx_drop_counter(dev);
            bindings::rust_helper_tx_free_skb_reason(skb, reason);
        }
        return rc;
    }

    // SAFETY: Bottom halves remain disabled by the RCU bottom-half section.
    let cpu = unsafe { bindings::rust_helper_tx_cpu() };
    let mut dropped = true;
    // SAFETY: The selected transmit queue remains live for this check.
    if !unsafe { bindings::rust_helper_tx_queue_owned(txq, cpu as c_uint) } {
        let mut is_list = false;
        // SAFETY: The current task owns its transmit recursion state.
        if unsafe { bindings::rust_helper_tx_recursion_limit() } {
            // SAFETY: This helper emits the retained fatal diagnostic.
            unsafe { bindings::rust_helper_tx_warn_recursion(dev) };
            rc = -ENETDOWN;
            reason = bindings::skb_drop_reason_SKB_DROP_REASON_RECURSION_LIMIT as c_uint;
        } else {
            let mut again = false;
            // SAFETY: Validation either returns the owned skb, an error
            // pointer, or a replacement skb list.
            skb = unsafe { bindings::rust_helper_tx_validate_skb(skb, dev, &mut again) };
            // SAFETY: Error-pointer classification does not dereference skb.
            if skb.is_null() || unsafe { bindings::rust_helper_tx_ptr_is_err(skb.cast()) } {
                // SAFETY: Extracting an error code does not dereference skb.
                if !skb.is_null()
                    // SAFETY: Extracting an error code does not dereference skb.
                    && unsafe { bindings::rust_helper_tx_ptr_err(skb.cast()) }
                        == EINPROGRESS as isize
                {
                    rc = NET_XMIT_SUCCESS;
                } else if skb.is_null() {
                    // SAFETY: A dropped skb is charged to the device.
                    unsafe { bindings::rust_helper_tx_drop_counter(dev) };
                }
                dropped = false;
            } else {
                // SAFETY: The selected queue is serialized by the hard lock.
                unsafe { bindings::rust_helper_tx_hard_lock(dev, txq, cpu as c_uint) };
                // SAFETY: The hard lock protects the queue state read.
                if !unsafe { bindings::rust_helper_tx_queue_stopped(txq) } {
                    // SAFETY: The validated skb belongs to this transmit.
                    is_list = unsafe { bindings::rust_helper_tx_qdisc_has_next(skb) };
                    // SAFETY: The recursion guard belongs to this transmit.
                    unsafe {
                        bindings::rust_helper_tx_recursion_inc();
                        skb = bindings::rust_helper_tx_hard_start_xmit(skb, dev, txq, &mut rc);
                        bindings::rust_helper_tx_recursion_dec();
                    }
                    if is_list {
                        rc = NETDEV_TX_OK;
                    }
                }
                // SAFETY: This releases the hard lock acquired above.
                unsafe { bindings::rust_helper_tx_hard_unlock(dev, txq) };
                if skb.is_null() {
                    dropped = false;
                } else {
                    // SAFETY: This helper emits the retained diagnostic.
                    unsafe { bindings::rust_helper_tx_warn_virtual_queue(dev) };
                    if !is_list {
                        rc = -ENETDOWN;
                    }
                }
            }
        }
    } else {
        // SAFETY: Recursive ownership of the same virtual queue is fatal.
        unsafe { bindings::rust_helper_tx_warn_recursion(dev) };
        rc = -ENETDOWN;
        reason = bindings::skb_drop_reason_SKB_DROP_REASON_RECURSION_LIMIT as c_uint;
    }

    // SAFETY: This closes the RCU section opened for this transmit.
    unsafe { bindings::rust_helper_tx_rcu_read_unlock_bh() };
    if dropped {
        if reason == 0 {
            reason = bindings::skb_drop_reason_SKB_DROP_REASON_RECURSION_LIMIT as c_uint;
        }
        // SAFETY: The noqueue path still owns the remaining skb list.
        unsafe {
            bindings::rust_helper_tx_drop_counter(dev);
            bindings::rust_helper_tx_free_skb_reason(skb, reason);
        }
    }
    rc
}

/// Directly transmits one skb on a selected queue.
///
/// # Safety
///
/// `skb` must be a live transmit buffer. The call consumes its ownership.
#[export]
unsafe extern "C" fn __dev_direct_xmit(skb: *mut Skb, queue_id: u16) -> c_int {
    let orig_skb = skb;
    // SAFETY: The caller transfers an owned skb with a live device.
    let dev = unsafe { bindings::rust_helper_tx_skb_dev(skb) };

    // SAFETY: The caller transfers an skb with a live device.
    if !unsafe { bindings::rust_helper_tx_device_running(dev) }
        // SAFETY: The live device supplies the carrier state.
        || !unsafe { bindings::rust_helper_tx_device_carrier_ok(dev) }
    {
        // SAFETY: The unavailable device path owns the skb list.
        unsafe {
            bindings::rust_helper_tx_drop_counter(dev);
            bindings::rust_helper_tx_free_skb_list(skb);
        }
        return NET_XMIT_DROP;
    }

    let mut again = false;
    // SAFETY: Direct transmit validates and may segment the owned list.
    let validated = unsafe { validate_xmit_skb_list(skb, dev, &mut again) };
    if validated != orig_skb || validated.is_null() {
        if !validated.is_null() {
            // SAFETY: A replacement list is still owned by this path.
            unsafe { bindings::rust_helper_tx_free_skb_list(validated) };
        }
        return NET_XMIT_DROP;
    }

    // SAFETY: The caller supplied a queue index for this device.
    unsafe {
        bindings::rust_helper_tx_set_queue_mapping(skb, queue_id);
    }
    // SAFETY: The queue mapping addresses a live transmit queue.
    let txq = unsafe { bindings::rust_helper_tx_skb_tx_queue(dev, skb) };
    // SAFETY: Direct transmit keeps bottom halves disabled around the driver.
    unsafe { bindings::rust_helper_tx_local_bh_disable() };

    let mut ret = NETDEV_TX_BUSY;
    // SAFETY: The recursion guard belongs to this direct transmit.
    unsafe {
        bindings::rust_helper_tx_recursion_inc();
        bindings::rust_helper_tx_hard_lock(dev, txq, bindings::rust_helper_tx_cpu() as c_uint);
    }
    // SAFETY: The driver receives an owned skb and cannot race queue freeze.
    if !unsafe { bindings::rust_helper_tx_queue_frozen_or_drv_stopped(txq) } {
        // SAFETY: The hard lock serializes the driver callback.
        ret = unsafe { bindings::rust_helper_tx_start_xmit(skb, dev, txq) };
    }
    // SAFETY: This releases the hard lock and recursion guard acquired above.
    unsafe {
        bindings::rust_helper_tx_hard_unlock(dev, txq);
        bindings::rust_helper_tx_recursion_dec();
        bindings::rust_helper_tx_local_bh_enable();
    }
    ret
}

/// Validates and coalesces a transmit skb list.
///
/// # Safety
///
/// `skb` must be an owned transmit list. `again` must permit a write.
#[export]
unsafe extern "C" fn validate_xmit_skb_list(
    skb: *mut Skb,
    dev: *mut NetDevice,
    again: *mut bool,
) -> *mut Skb {
    let mut current = skb;
    let mut head: *mut Skb = ptr::null_mut();
    let mut tail: *mut Skb = ptr::null_mut();

    while !current.is_null() {
        // SAFETY: The chain remains owned by this validation pass.
        let next = unsafe { bindings::rust_helper_tx_skb_detach(current) };
        // SAFETY: The detached skb starts as its own one-element chain.
        unsafe { bindings::rust_helper_tx_skb_set_prev_self(current) };
        // SAFETY: Validation consumes, replaces, or drops the owned skb.
        let validated = unsafe { bindings::rust_helper_tx_validate_skb(current, dev, again) };
        if validated.is_null() {
            // SAFETY: A dropped skb is charged to the device.
            unsafe { bindings::rust_helper_tx_drop_counter(dev) };
        } else {
            // SAFETY: Error-pointer classification does not dereference skb.
            if unsafe { bindings::rust_helper_tx_ptr_is_err(validated.cast()) } {
                current = next;
                continue;
            }
            if head.is_null() {
                head = validated;
            } else {
                // SAFETY: Both pointers belong to the validated chain.
                unsafe { bindings::rust_helper_tx_skb_set_next(tail, validated) };
            }
            // SAFETY: `prev` identifies the last segment of this element.
            tail = unsafe { bindings::rust_helper_tx_skb_prev(validated) };
        }
        current = next;
    }
    head
}

/// Returns a cached transmit queue for a socket.
///
/// # Safety
///
/// `sk` must be null or point to a live socket.
#[export]
unsafe extern "C" fn sk_tx_queue_get(sk: *const Sock) -> c_int {
    if sk.is_null() {
        return -1;
    }
    // SAFETY: The caller supplies a live socket.
    let mapping = unsafe { bindings::rust_helper_tx_sk_queue_mapping(sk) };
    if mapping == NO_QUEUE_MAPPING {
        return -1;
    }
    // SAFETY: The caller supplies a live socket.
    if !unsafe { bindings::rust_helper_tx_sk_fullsock(sk) } {
        return c_int::from(mapping);
    }
    // SAFETY: The full socket supplies a live namespace configuration.
    let reselection = unsafe { bindings::rust_helper_tx_sk_reselection(sk) };
    if reselection != 0
        // SAFETY: The mapping age belongs to the live socket.
        && unsafe { bindings::rust_helper_tx_sk_mapping_expired(sk, reselection) }
    {
        return -1;
    }
    c_int::from(mapping)
}

/// Selects a transmit queue using the socket cache, XPS, and packet hash.
///
/// # Safety
///
/// `dev` and `skb` must be live. `sb_dev` must be null or live.
#[export]
unsafe extern "C" fn netdev_pick_tx(
    dev: *mut NetDevice,
    skb: *mut Skb,
    sb_dev: *mut NetDevice,
) -> u16 {
    // SAFETY: The skb supplies an optional live socket.
    let sk = unsafe { bindings::rust_helper_tx_skb_socket(skb) };
    // SAFETY: The socket may be null according to the original contract.
    let mut queue_index = unsafe { sk_tx_queue_get(sk) };
    let sb_dev = if sb_dev.is_null() { dev } else { sb_dev };

    // SAFETY: The device and skb remain live for selection.
    if queue_index < 0
        // SAFETY: The live skb supplies the out-of-order flag.
        || unsafe { bindings::rust_helper_tx_skb_ooo_okay(skb) }
        // SAFETY: The live device supplies the real queue count.
        || queue_index as c_uint >= unsafe { (*dev).real_num_tx_queues }
    {
        // SAFETY: XPS lookup is scoped to the device and skb.
        let mut new_index = unsafe { bindings::rust_helper_tx_get_xps_queue(dev, sb_dev, skb) };
        if new_index < 0 {
            // SAFETY: The device supplies valid real queue counts.
            new_index = c_int::from(unsafe { bindings::rust_helper_tx_skb_hash(dev, sb_dev, skb) });
        }
        // SAFETY: The socket cache is updated only for a full socket with a
        // live destination cache.
        if !sk.is_null()
            // SAFETY: The cached socket remains live for this transmit.
            && unsafe { bindings::rust_helper_tx_sk_fullsock(sk) }
            // SAFETY: Destination-cache access uses the socket RCU contract.
            && unsafe { bindings::rust_helper_tx_sk_has_dst(sk) }
        {
            // SAFETY: The full socket and destination cache remain live.
            unsafe { bindings::rust_helper_tx_sk_queue_set(sk, new_index) };
        }
        queue_index = new_index;
    }
    queue_index as u16
}

/// Selects queue zero for single-queue drivers.
///
/// # Safety
///
/// The arguments follow the `ndo_select_queue` callback contract.
#[export]
unsafe extern "C" fn dev_pick_tx_zero(
    _dev: *mut NetDevice,
    _skb: *mut Skb,
    _sb_dev: *mut NetDevice,
) -> u16 {
    0
}

/// Selects the final transmit queue and records its mapping in the skb.
///
/// # Safety
///
/// `dev` and `skb` must be live. `sb_dev` must be null or live.
#[export]
unsafe extern "C" fn netdev_core_pick_tx(
    dev: *mut NetDevice,
    skb: *mut Skb,
    sb_dev: *mut NetDevice,
) -> *mut NetdevQueue {
    let mut queue_index: u16 = 0;

    // SAFETY: The caller supplies the original transmit-selection contract.
    unsafe { bindings::rust_helper_tx_sanitize_sender_cpu(skb) };
    // SAFETY: The device supplies a stable real queue count.
    if unsafe { (*dev).real_num_tx_queues } != 1 {
        // SAFETY: Device operations remain live during transmit.
        let ops = unsafe { (*dev).netdev_ops };
        let selected = if ops.is_null() {
            None
        } else {
            // SAFETY: The live operations table supplies this callback.
            unsafe { (*ops).ndo_select_queue }
        };
        if let Some(select_queue) = selected {
            // SAFETY: The driver callback uses the standard selection ABI.
            queue_index = unsafe { select_queue(dev, skb, sb_dev) };
        } else {
            // SAFETY: The default hash and cache path uses live objects.
            queue_index = unsafe { netdev_pick_tx(dev, skb, sb_dev) };
        }
        // SAFETY: Device queue counts cap the driver result.
        queue_index = unsafe { bindings::rust_helper_tx_cap_queue(dev, queue_index) };
    }

    // SAFETY: Queue mapping and lookup operate on live objects.
    unsafe {
        bindings::rust_helper_tx_set_queue_mapping(skb, queue_index);
        bindings::rust_helper_tx_get_queue(dev, c_uint::from(queue_index))
    }
}

/// Transmits one skb according to a qdisc's lock, bypass, and deferred policy.
///
/// # Safety
///
/// `skb` must be owned, and `q`, `dev`, and `txq` must remain live.
#[export]
unsafe extern "C" fn __dev_xmit_skb(
    skb: *mut Skb,
    q: *mut Qdisc,
    dev: *mut NetDevice,
    txq: *mut NetdevQueue,
) -> c_int {
    let mut to_free: *mut Skb = ptr::null_mut();
    let mut to_free2: *mut Skb = ptr::null_mut();
    let mut rc;

    // SAFETY: The skb belongs to this qdisc transmit attempt.
    unsafe {
        bindings::rust_helper_tx_qdisc_calculate_pkt_len(skb, q);
        bindings::rust_helper_tx_qdisc_set_drop_reason(skb);
    }

    let flags = qdisc_flags(q);
    if flags & TCQ_F_NOLOCK != 0 {
        // SAFETY: The live lockless qdisc supplies both run-state checks.
        if flags & TCQ_F_CAN_BYPASS != 0
            // SAFETY: The lockless qdisc remains live for this queue check.
            && unsafe { bindings::rust_helper_tx_nolock_qdisc_empty(q) }
            // SAFETY: The lockless qdisc remains live for this run attempt.
            && unsafe { bindings::rust_helper_tx_qdisc_run_begin(q) }
        {
            // SAFETY: The running sequence lock protects the retest.
            if !unsafe { bindings::rust_helper_tx_nolock_qdisc_empty(q) } {
                // SAFETY: The callback assumes ownership of the skb.
                rc = unsafe { bindings::rust_helper_tx_qdisc_enqueue(skb, q, &mut to_free, txq) };
                // SAFETY: This thread owns the lockless qdisc running state.
                unsafe { __qdisc_run(q) };
                // SAFETY: This releases the running state acquired above.
                to_free2 = unsafe { bindings::rust_helper_tx_qdisc_run_end(q) };
            } else {
                // SAFETY: The empty qdisc may transmit this skb directly.
                unsafe { bindings::rust_helper_tx_qdisc_bstats_cpu_update(q, skb) };
                // SAFETY: The qdisc owns the skb and queue while bypassing.
                if unsafe { sch_direct_xmit(skb, q, dev, txq, ptr::null_mut(), true) }
                    // SAFETY: The running state protects this qdisc state read.
                    && !unsafe { bindings::rust_helper_tx_nolock_qdisc_empty(q) }
                {
                    // SAFETY: Remaining qdisc work still belongs to this runner.
                    unsafe { __qdisc_run(q) };
                }
                // SAFETY: This releases the lockless qdisc running state.
                to_free2 = unsafe { bindings::rust_helper_tx_qdisc_run_end(q) };
                rc = NET_XMIT_SUCCESS;
            }
        } else {
            // SAFETY: The qdisc callback consumes skb ownership.
            rc = unsafe { bindings::rust_helper_tx_qdisc_enqueue(skb, q, &mut to_free, txq) };
            to_free2 = qdisc_run(q);
        }
        // SAFETY: Both drop lists are owned by this qdisc path.
        unsafe {
            bindings::rust_helper_tx_qdisc_free_list(to_free, q, txq, dev);
            bindings::rust_helper_tx_qdisc_free_list(to_free2, q, txq, dev);
        }
        return rc;
    }

    // SAFETY: The qdisc owns a lock-protected deferred list.
    let max_burst = unsafe { bindings::rust_helper_tx_qdisc_max_burst() };
    // SAFETY: The helper performs the lockless list publication.
    match unsafe { bindings::rust_helper_tx_qdisc_defer(q, skb, max_burst) } {
        DEFER_PENDING => return NET_XMIT_SUCCESS,
        DEFER_DROP => {
            // SAFETY: The over-budget skb remains owned by this function.
            unsafe { bindings::rust_helper_tx_free_skb_reason(skb, DROP_BURST) };
            return NET_XMIT_DROP;
        }
        DEFER_FIRST => {}
        _ => {
            // SAFETY: This helper emits a diagnostic for a violated invariant.
            unsafe { bindings::rust_helper_tx_warn_bad_xmit(dev, q, NET_XMIT_DROP) };
            return NET_XMIT_DROP;
        }
    }

    // SAFETY: The caller holds no qdisc lock yet.
    unsafe { bindings::rust_helper_tx_qdisc_lock(q) };
    // SAFETY: This thread owns the detached deferred chain.
    let current = unsafe { bindings::rust_helper_tx_qdisc_take_deferred(q) };
    // SAFETY: The detached llist node points to an skb owned by this qdisc.
    let mut current = unsafe { bindings::rust_helper_tx_llist_skb(current) };
    rc = NET_XMIT_SUCCESS;

    // SAFETY: The qdisc lock protects the deactivation state.
    if unsafe { bindings::rust_helper_tx_qdisc_deactivated(q) } {
        while !current.is_null() {
            // SAFETY: The detached deferred chain contains live skbs.
            let next = unsafe { bindings::rust_helper_tx_llist_next(current) };
            // SAFETY: The deactivated qdisc transfers this skb to the owned
            // traffic-control drop list.
            unsafe { bindings::rust_helper_tx_qdisc_drop(current, &mut to_free) };
            current = next;
        }
        rc = NET_XMIT_DROP;
    } else if qdisc_flags(q) & TCQ_F_CAN_BYPASS != 0
        // SAFETY: The deferred owner is the only qdisc consumer here.
        && unsafe { bindings::rust_helper_tx_qdisc_qlen(q) } == 0
        // SAFETY: The deferred chain belongs exclusively to this drainer.
        && !unsafe { bindings::rust_helper_tx_qdisc_has_next(current) }
        // SAFETY: The qdisc state is stable under the acquired qdisc lock.
        && unsafe { bindings::rust_helper_tx_qdisc_run_begin(q) }
    {
        // SAFETY: This bypass path exclusively owns the sole deferred skb.
        unsafe { bindings::rust_helper_tx_qdisc_bstats_update(q, current) };
        // SAFETY: The bypass owner transfers the skb to direct transmit.
        if unsafe {
            sch_direct_xmit(
                current,
                q,
                dev,
                txq,
                bindings::rust_helper_tx_qdisc_lock_ptr(q).cast(),
                true,
            )
        } {
            // SAFETY: This runner still owns the qdisc running state.
            unsafe { __qdisc_run(q) };
        }
        // SAFETY: This releases the running state acquired above.
        to_free2 = unsafe { bindings::rust_helper_tx_qdisc_run_end(q) };
        rc = NET_XMIT_SUCCESS;
    } else {
        let mut count = 0;
        while !current.is_null() {
            // SAFETY: The detached chain remains exclusively owned here.
            let next = unsafe { bindings::rust_helper_tx_llist_next(current) };
            if !next.is_null() {
                // SAFETY: The next accepted skb starts as a singleton.
                unsafe { bindings::rust_helper_tx_skb_detach(current) };
            }
            // SAFETY: The child qdisc consumes skb ownership.
            rc = unsafe { bindings::rust_helper_tx_qdisc_enqueue(current, q, &mut to_free, txq) };
            count += 1;
            current = next;
        }
        to_free2 = qdisc_run(q);
        if count != 1 {
            rc = NET_XMIT_SUCCESS;
        }
    }

    // SAFETY: This releases the qdisc lock acquired above.
    unsafe { bindings::rust_helper_tx_qdisc_unlock(q) };
    // SAFETY: Both drop lists are owned by this qdisc path.
    unsafe {
        bindings::rust_helper_tx_qdisc_free_list(to_free, q, txq, dev);
        bindings::rust_helper_tx_qdisc_free_list(to_free2, q, txq, dev);
    }
    rc
}

/// Requeues a transmitted skb chain at the head of the qdisc retry queue.
///
/// # Safety
///
/// `skb` must be an owned chain and `q` must remain live.
unsafe fn dev_requeue_skb(skb: *mut Skb, q: *mut Qdisc) {
    let mut requeue = MaybeUninit::<SkbHead>::uninit();
    // SAFETY: The local queue is initialized before use.
    unsafe { bindings::rust_helper_tx_skb_queue_head_init(requeue.as_mut_ptr()) };

    let nolock = qdisc_flags(q) & TCQ_F_NOLOCK != 0;
    if nolock {
        // SAFETY: Lockless qdisc retry state uses the qdisc lock.
        unsafe { bindings::rust_helper_tx_qdisc_lock(q) };
    }

    let mut current = skb;
    while !current.is_null() {
        // SAFETY: The chain is owned by this retry path.
        let next = unsafe { bindings::rust_helper_tx_skb_next(current) };
        // SAFETY: The local queue now owns this skb until the splice.
        unsafe {
            bindings::rust_helper_tx_skb_queue_tail(requeue.as_mut_ptr(), current);
            bindings::rust_helper_tx_qdisc_requeue_account(q, current);
        }
        current = next;
    }

    // SAFETY: Both queues are live and exclusively accessible in this scope.
    unsafe { bindings::rust_helper_tx_skb_queue_splice(requeue.as_mut_ptr(), &mut (*q).gso_skb) };
    if nolock {
        // SAFETY: This pairs with the lock acquired above.
        unsafe {
            bindings::rust_helper_tx_qdisc_unlock(q);
            bindings::rust_helper_tx_qdisc_set_missed(q);
        }
    } else {
        // SAFETY: The qdisc remains live when scheduled for retry.
        unsafe { bindings::rust_helper_tx_netif_schedule(q) };
    }
}

/// Transmits a dequeued qdisc skb or retries it after driver backpressure.
///
/// # Safety
///
/// `skb` must be a live chain and `q`, `dev`, and `txq` must remain live.
#[export]
unsafe extern "C" fn sch_direct_xmit(
    skb: *mut Skb,
    q: *mut Qdisc,
    dev: *mut NetDevice,
    txq: *mut NetdevQueue,
    root_lock: *mut SpinLock,
    validate: bool,
) -> bool {
    let mut ret = NETDEV_TX_BUSY;
    let mut again = false;
    let mut skb = skb;

    if !root_lock.is_null() {
        // SAFETY: The caller transfers its qdisc lock ownership.
        unsafe { bindings::rust_helper_tx_spin_unlock(root_lock.cast()) };
    }

    if validate {
        // SAFETY: Validation owns and may replace the dequeued skb list.
        skb = unsafe { validate_xmit_skb_list(skb, dev, &mut again) };
    }
    if again {
        if !root_lock.is_null() {
            // SAFETY: The caller contract requires reacquiring its qdisc lock.
            unsafe { bindings::rust_helper_tx_spin_lock(root_lock.cast()) };
        }
        // SAFETY: Asynchronous XFRM still owns this retry chain.
        unsafe { dev_requeue_skb(skb, q) };
        return false;
    }

    if skb.is_null() {
        if !root_lock.is_null() {
            // SAFETY: Validation consumed the chain; restore the caller lock.
            unsafe { bindings::rust_helper_tx_spin_lock(root_lock.cast()) };
        }
        return true;
    }

    let injected_busy = injected_failure(bindings::RUST_TX_QDISC_TEST_FAIL_XMIT_BUSY as c_uint);
    // SAFETY: Driver transmit is serialized by the hard queue lock.
    unsafe {
        bindings::rust_helper_tx_hard_lock(dev, txq, bindings::rust_helper_tx_cpu() as c_uint)
    };
    if injected_busy {
        ret = NETDEV_TX_BUSY;
    // SAFETY: The hard lock protects the queue state check below.
    } else if !unsafe { bindings::rust_helper_tx_queue_frozen_or_stopped(txq) } {
        // SAFETY: The driver receives ownership of the remaining skb chain.
        skb = unsafe { bindings::rust_helper_tx_hard_start_xmit(skb, dev, txq, &mut ret) };
    } else {
        // SAFETY: A stopped queue leaves the dequeued chain owned here.
        unsafe { bindings::rust_helper_tx_qdisc_clear_missed(q, txq) };
    }
    // SAFETY: This releases the hard queue lock acquired above.
    unsafe { bindings::rust_helper_tx_hard_unlock(dev, txq) };

    if !root_lock.is_null() {
        // SAFETY: Restore the caller's qdisc lock before touching queue state.
        unsafe { bindings::rust_helper_tx_spin_lock(root_lock.cast()) };
    }
    // SAFETY: The driver result uses the retained transmit-result contract.
    if !unsafe { bindings::rust_helper_tx_xmit_complete(ret) } {
        if ret != NETDEV_TX_BUSY {
            // SAFETY: This helper emits the retained invalid-driver diagnostic.
            unsafe { bindings::rust_helper_tx_warn_bad_xmit(dev, q, ret) };
        }
        // SAFETY: The driver did not consume the remaining chain.
        unsafe { dev_requeue_skb(skb, q) };
        return false;
    }
    true
}

/// Dequeues the next qdisc skb and builds a bounded transmit batch.
///
/// # Safety
///
/// `q` must remain locked as required by its lock mode.
#[export]
unsafe extern "C" fn dequeue_skb(
    q: *mut Qdisc,
    validate: *mut bool,
    packets: *mut c_int,
    budget: c_int,
) -> *mut Skb {
    // SAFETY: The caller supplies the live qdisc and its lock contract.
    let mut txq = unsafe { (*q).dev_queue };
    let mut skb: *mut Skb = ptr::null_mut();
    // SAFETY: The caller supplies writable result storage.
    unsafe { *packets = 1 };

    // SAFETY: The retry queue is part of the live qdisc.
    if !unsafe { bindings::rust_helper_tx_skb_queue_empty(&(*q).gso_skb) } {
        let nolock = qdisc_flags(q) & TCQ_F_NOLOCK != 0;
        if nolock {
            // SAFETY: The lockless retry queue uses the qdisc lock.
            unsafe { bindings::rust_helper_tx_qdisc_lock(q) };
        }
        // SAFETY: The retry queue remains live under the selected lock.
        skb = unsafe { bindings::rust_helper_tx_skb_queue_peek(&(*q).gso_skb) };
        if skb.is_null() {
            if nolock {
                // SAFETY: This pairs with the lock acquired above.
                unsafe { bindings::rust_helper_tx_qdisc_unlock(q) };
            }
        } else {
            // SAFETY: A requeued skb is already validated.
            unsafe { *validate = false };
            // SAFETY: XFRM offload requires another validation pass.
            if unsafe { bindings::rust_helper_tx_xfrm_offload(skb) } {
                // SAFETY: The caller supplies writable validation state.
                unsafe { *validate = true };
            }
            // SAFETY: The skb retains a live queue mapping.
            txq = unsafe { bindings::rust_helper_tx_skb_queue((*txq).dev, skb) };
            // SAFETY: The retry queue lock protects this target queue state.
            if !unsafe { bindings::rust_helper_tx_queue_frozen_or_stopped(txq) } {
                // SAFETY: The retry head is removed under the qdisc lock.
                skb = unsafe { bindings::rust_helper_tx_skb_queue_dequeue(&mut (*q).gso_skb) };
                // SAFETY: Retry accounting matches the original queue owner.
                unsafe { bindings::rust_helper_tx_qdisc_dequeue_account(q, skb) };
            } else {
                skb = ptr::null_mut();
                // SAFETY: The stopped queue needs the missed-state transition.
                unsafe { bindings::rust_helper_tx_qdisc_clear_missed(q, txq) };
            }
            if nolock {
                // SAFETY: This pairs with the lock acquired above.
                unsafe { bindings::rust_helper_tx_qdisc_unlock(q) };
            }
            // SAFETY: The trace sees the final dequeue result.
            unsafe {
                bindings::rust_helper_tx_qdisc_trace_dequeue(q, txq, *packets, skb);
            }
            return skb;
        }
    }

    // SAFETY: The caller supplies writable validation state.
    unsafe { *validate = true };
    if qdisc_flags(q) & TCQ_F_ONETXQUEUE != 0
        // SAFETY: The caller holds the qdisc lock required for this check.
        && unsafe { bindings::rust_helper_tx_queue_frozen_or_stopped(txq) }
    {
        // SAFETY: A single-queue qdisc can stop before dequeuing.
        unsafe { bindings::rust_helper_tx_qdisc_clear_missed(q, txq) };
        return ptr::null_mut();
    }

    // SAFETY: The bad-txq list is part of the live qdisc.
    if !unsafe { bindings::rust_helper_tx_skb_queue_empty(&(*q).skb_bad_txq) } {
        let nolock = qdisc_flags(q) & TCQ_F_NOLOCK != 0;
        if nolock {
            // SAFETY: The bad-txq list uses the qdisc lock for lockless qdiscs.
            unsafe { bindings::rust_helper_tx_qdisc_lock(q) };
        }
        // SAFETY: The bad-txq queue lock protects this peek.
        skb = unsafe { bindings::rust_helper_tx_skb_queue_peek(&(*q).skb_bad_txq) };
        if !skb.is_null() {
            // SAFETY: The skb retains a live transmit queue mapping.
            txq = unsafe { bindings::rust_helper_tx_skb_queue((*txq).dev, skb) };
            // SAFETY: The bad-txq queue lock protects this target state.
            if !unsafe { bindings::rust_helper_tx_queue_frozen_or_stopped(txq) } {
                // SAFETY: The bad-txq head is removed under the qdisc lock.
                skb = unsafe { bindings::rust_helper_tx_skb_queue_dequeue(&mut (*q).skb_bad_txq) };
                // SAFETY: Dequeue accounting belongs to the removing path.
                unsafe { bindings::rust_helper_tx_qdisc_dequeue_account(q, skb) };
            } else {
                skb = SKB_XOFF_MAGIC;
                // SAFETY: A stopped target queue needs the missed transition.
                unsafe { bindings::rust_helper_tx_qdisc_clear_missed(q, txq) };
            }
        }
        if nolock {
            // SAFETY: This pairs with the lock acquired above.
            unsafe { bindings::rust_helper_tx_qdisc_unlock(q) };
        }
        if skb == SKB_XOFF_MAGIC {
            return ptr::null_mut();
        }
    }

    if skb.is_null() {
        skb = qdisc_dequeue_cb(q);
    }
    if !skb.is_null() {
        // SAFETY: The live qdisc supplies its batching mode.
        if unsafe { bindings::rust_helper_tx_qdisc_may_bulk(q) } {
            let mut tail = skb;
            // SAFETY: The bulk limit is supplied by the selected txq.
            let mut byte_limit = unsafe { bindings::rust_helper_tx_qdisc_bulk_limit(txq) }
                - unsafe { (*skb).len } as c_int;
            let mut count = 0;
            while byte_limit > 0 {
                let next_skb = qdisc_dequeue_cb(q);
                if next_skb.is_null() {
                    break;
                }
                // SAFETY: The child qdisc returned a live owned skb.
                byte_limit -= unsafe { (*next_skb).len } as c_int;
                // SAFETY: The dequeued skb belongs to the current batch.
                unsafe {
                    bindings::rust_helper_tx_skb_set_next(tail, next_skb);
                }
                tail = next_skb;
                count += 1;
                if count >= budget {
                    break;
                }
            }
            // SAFETY: This updates the batch count and terminates the chain.
            unsafe {
                *packets += count;
                bindings::rust_helper_tx_skb_detach(tail);
            }
        } else {
            // SAFETY: Queue-mapped qdiscs require same-target batches.
            let mapping = unsafe { bindings::rust_helper_tx_get_queue_mapping(skb) };
            let mut tail = skb;
            let mut count = 0;
            loop {
                let next_skb = qdisc_dequeue_cb(q);
                if next_skb.is_null() {
                    break;
                }
                // SAFETY: The dequeued skb belongs to the current batch.
                if unsafe { bindings::rust_helper_tx_get_queue_mapping(next_skb) } != mapping {
                    // SAFETY: The mismatched skb moves to the bad-txq list.
                    unsafe { bindings::rust_helper_tx_qdisc_enqueue_bad(q, next_skb) };
                    break;
                }
                // SAFETY: The matching skb belongs to the current batch.
                unsafe {
                    bindings::rust_helper_tx_skb_set_next(tail, next_skb);
                }
                tail = next_skb;
                count += 1;
                if count >= 8 {
                    break;
                }
            }
            // SAFETY: This updates the batch count and terminates the chain.
            unsafe {
                *packets += count;
                bindings::rust_helper_tx_skb_detach(tail);
            }
        }
    }

    // SAFETY: The trace sees the final dequeue and batch size.
    unsafe {
        bindings::rust_helper_tx_qdisc_trace_dequeue(q, txq, *packets, skb);
    }
    skb
}

/// Removes one qdisc batch and sends it to the driver.
///
/// # Safety
///
/// `q` must be live and owned by the current qdisc runner.
#[export]
unsafe extern "C" fn qdisc_restart(q: *mut Qdisc, packets: *mut c_int, budget: c_int) -> bool {
    let mut validate = false;
    // SAFETY: The caller owns the qdisc running state.
    let skb = unsafe { dequeue_skb(q, &mut validate, packets, budget) };
    if skb.is_null() {
        return false;
    }

    let root_lock = if qdisc_flags(q) & TCQ_F_NOLOCK == 0 {
        // SAFETY: Locked qdiscs are owned under their root lock.
        unsafe { bindings::rust_helper_tx_qdisc_lock_ptr(q) }.cast()
    } else {
        ptr::null_mut()
    };
    // SAFETY: The qdisc supplies its live device and skb mapping.
    let dev = unsafe { bindings::rust_helper_tx_qdisc_dev(q) };
    // SAFETY: The dequeued skb retains its live transmit queue mapping.
    let txq = unsafe { bindings::rust_helper_tx_skb_queue(dev, skb) };
    // SAFETY: All transmit objects remain live for the direct transmit.
    unsafe { sch_direct_xmit(skb, q, dev, txq, root_lock, validate) }
}

/// Runs one qdisc transmit budget.
///
/// # Safety
///
/// `q` must remain live and the caller must own the qdisc running state.
#[export]
unsafe extern "C" fn __qdisc_run(q: *mut Qdisc) {
    // SAFETY: The transmit weight is global immutable hot data.
    let mut quota = unsafe { bindings::rust_helper_tx_dev_tx_weight() };
    loop {
        let mut packets = 0;
        // SAFETY: The qdisc running state remains owned by this loop.
        if !unsafe { qdisc_restart(q, &mut packets, quota) } {
            break;
        }
        quota -= packets;
        if quota <= 0 {
            if qdisc_flags(q) & TCQ_F_NOLOCK != 0 {
                // SAFETY: The runner marks remaining lockless work as missed.
                unsafe { bindings::rust_helper_tx_qdisc_set_missed(q) };
            } else {
                // SAFETY: The qdisc remains live when rescheduled.
                unsafe { bindings::rust_helper_tx_qdisc_schedule(q) };
            }
            break;
        }
    }
}

/// Allocates and initializes one qdisc object.
///
/// # Safety
///
/// `dev_queue` and `ops` must remain live for the returned qdisc.
#[export]
unsafe extern "C" fn qdisc_alloc(
    dev_queue: *mut NetdevQueue,
    ops: *const QdiscOps,
    extack: *mut bindings::netlink_ext_ack,
) -> *mut Qdisc {
    if dev_queue.is_null() {
        // SAFETY: The helper preserves the missing-queue diagnostic.
        unsafe { bindings::rust_helper_tx_qdisc_invalid_queue(extack) };
        // SAFETY: This constructs the original EINVAL error pointer.
        return unsafe { bindings::rust_helper_tx_err_ptr(-EINVAL) };
    }

    if injected_failure(bindings::RUST_TX_QDISC_TEST_FAIL_ALLOC as c_uint) {
        // SAFETY: This constructs the original allocation error pointer.
        return unsafe { bindings::rust_helper_tx_err_ptr(-ENOBUFS) };
    }
    // SAFETY: The helper performs the qdisc-sized node allocation.
    let q = unsafe { bindings::rust_helper_tx_qdisc_object_alloc(dev_queue, ops) };
    if q.is_null() {
        // SAFETY: This constructs the original allocation error pointer.
        return unsafe { bindings::rust_helper_tx_err_ptr(-ENOBUFS) };
    }

    // SAFETY: The new object owns all queue and statistics initialization.
    unsafe {
        bindings::rust_helper_tx_qdisc_init_queues(q);
        bindings::rust_helper_tx_qdisc_init_lock(q, ops);
    }
    // SAFETY: The caller supplies a live qdisc operations table.
    if unsafe { (*ops).static_flags } & TCQ_F_CPUSTATS != 0 {
        let fail_bstats = injected_failure(bindings::RUST_TX_QDISC_TEST_FAIL_CPU_BSTATS as c_uint);
        // SAFETY: The new qdisc owns its per-CPU statistics allocation.
        if fail_bstats || unsafe { bindings::rust_helper_tx_qdisc_alloc_cpu_bstats(q) } != 0 {
            // SAFETY: No per-CPU statistics object was retained.
            unsafe {
                bindings::rust_helper_tx_qdisc_uninit_lock(q, ops);
                bindings::rust_helper_tx_qdisc_free_object(q);
            }
            // SAFETY: This constructs the original allocation error pointer.
            return unsafe { bindings::rust_helper_tx_err_ptr(-ENOBUFS) };
        }

        let fail_qstats = injected_failure(bindings::RUST_TX_QDISC_TEST_FAIL_CPU_QSTATS as c_uint);
        // SAFETY: The new qdisc owns its queue statistics allocation.
        if fail_qstats || unsafe { bindings::rust_helper_tx_qdisc_alloc_cpu_qstats(q) } != 0 {
            // SAFETY: The basic-statistics allocation precedes this rollback.
            unsafe {
                bindings::rust_helper_tx_qdisc_free_cpu_bstats(q);
                bindings::rust_helper_tx_qdisc_uninit_lock(q, ops);
                bindings::rust_helper_tx_qdisc_free_object(q);
            }
            // SAFETY: This constructs the original allocation error pointer.
            return unsafe { bindings::rust_helper_tx_err_ptr(-ENOBUFS) };
        }
    }

    // SAFETY: All optional storage exists before publication fields are set.
    unsafe {
        bindings::rust_helper_tx_qdisc_init_seqlock(q, (*dev_queue).dev);
        bindings::rust_helper_tx_qdisc_setup(q, dev_queue, ops);
        bindings::rust_helper_tx_qdisc_hold_device((*dev_queue).dev, q);
        bindings::rust_helper_tx_qdisc_set_refcount(q);
    }
    q
}

/// Creates, initializes, and publishes a default qdisc.
///
/// # Safety
///
/// `dev_queue` and `ops` must remain live for the returned qdisc.
#[export]
unsafe extern "C" fn qdisc_create_dflt(
    dev_queue: *mut NetdevQueue,
    ops: *const QdiscOps,
    parentid: u32,
    extack: *mut bindings::netlink_ext_ack,
) -> *mut Qdisc {
    // SAFETY: The module reference protects the qdisc operations table.
    if !unsafe { bindings::rust_helper_tx_qdisc_module_get(ops) } {
        // SAFETY: The helper preserves the module-reference diagnostic.
        unsafe { bindings::rust_helper_tx_qdisc_module_failure(extack) };
        return ptr::null_mut();
    }

    // SAFETY: Allocation retains the module reference on success.
    let q = unsafe { qdisc_alloc(dev_queue, ops, extack) };
    // SAFETY: Error-pointer classification does not dereference the qdisc.
    if unsafe { bindings::rust_helper_tx_ptr_is_err(q.cast()) } {
        // SAFETY: Allocation failed after taking the module reference.
        unsafe { bindings::rust_helper_tx_qdisc_module_put(ops) };
        return ptr::null_mut();
    }
    // SAFETY: The new qdisc exclusively owns this parent identifier.
    unsafe { (*q).parent = parentid };

    // SAFETY: The module reference protects the live operations table.
    let init = unsafe { (*ops).init };
    let ret = if injected_failure(bindings::RUST_TX_QDISC_TEST_FAIL_INIT as c_uint) {
        -EINVAL
    } else {
        match init {
            // SAFETY: Initialization receives the newly allocated qdisc.
            Some(init) => unsafe { init(q, ptr::null_mut(), extack) },
            None => 0,
        }
    };
    if ret != 0 {
        // SAFETY: qdisc_put releases the failed initialization and module.
        unsafe { bindings::qdisc_put(q) };
        return ptr::null_mut();
    }

    // SAFETY: The successfully initialized qdisc is ready for tracing.
    unsafe { bindings::rust_helper_tx_qdisc_trace_create(ops, (*dev_queue).dev, parentid) };
    q
}

/// Resets one qdisc and purges all retained retry state.
///
/// # Safety
///
/// `qdisc` must be live and locked as required by its operations table.
#[export]
unsafe extern "C" fn qdisc_reset(qdisc: *mut Qdisc) {
    // SAFETY: The caller supplies a live qdisc and its operations table.
    let ops = unsafe { (*qdisc).ops };
    // SAFETY: The qdisc remains live through reset and tracing.
    unsafe { bindings::rust_helper_tx_qdisc_trace_reset(qdisc) };
    if !ops.is_null() {
        // SAFETY: The operations table remains live through qdisc reset.
        if let Some(reset) = unsafe { (*ops).reset } {
            // SAFETY: The qdisc-specific reset receives its live qdisc.
            unsafe { reset(qdisc) };
        }
    }
    // SAFETY: The generic retry queues and counters are owned here.
    unsafe {
        bindings::rust_helper_tx_qdisc_purge(qdisc);
        bindings::rust_helper_tx_qdisc_reset_counts(qdisc);
    }
}
