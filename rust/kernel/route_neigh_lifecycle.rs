// SPDX-License-Identifier: GPL-2.0-only

//! Native route-destination and neighbour lifecycle policy.
//!
//! Rust owns destination initialization, counting, release ordering, and
//! recursive destruction. It also owns neighbour hash lookup, reference
//! acquisition, destroy ordering, unresolved-event transitions, queue limits,
//! immediate probing, and resolve-output retry. C retains object layouts,
//! hash schemas, callbacks, locks, timers, queues, and allocation primitives.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint, c_ushort, c_void},
    ptr,
};
use macros::export;

type Dst = bindings::dst_entry;
type DstOps = bindings::dst_ops;
type Neigh = bindings::neighbour;
type NeighTable = bindings::neigh_table;
type NetDevice = bindings::net_device;
type Skb = bindings::sk_buff;

const DST_NOCOUNT: c_ushort = bindings::DST_NOCOUNT as c_ushort;
const DST_METADATA: c_ushort = bindings::DST_METADATA as c_ushort;
const DST_OBSOLETE_DEAD: i16 = 2;

const NUD_INCOMPLETE: u8 = bindings::NUD_INCOMPLETE as u8;
const NUD_NOARP: u8 = bindings::NUD_NOARP as u8;
const NUD_PERMANENT: u8 = bindings::NUD_PERMANENT as u8;
const NUD_REACHABLE: u8 = bindings::NUD_REACHABLE as u8;
const NUD_STALE: u8 = bindings::NUD_STALE as u8;
const NUD_DELAY: u8 = bindings::NUD_DELAY as u8;
const NUD_PROBE: u8 = bindings::NUD_PROBE as u8;
const NUD_FAILED: u8 = bindings::NUD_FAILED as u8;

const NUD_CONNECTED: u8 = NUD_PERMANENT | NUD_NOARP | NUD_REACHABLE;

const NEIGH_STAT_LOOKUP: c_uint = bindings::RUST_NEIGH_STAT_LOOKUP as c_uint;
const NEIGH_STAT_HIT: c_uint = bindings::RUST_NEIGH_STAT_HIT as c_uint;
const NEIGH_STAT_DESTROY: c_uint = bindings::RUST_NEIGH_STAT_DESTROY as c_uint;
const NEIGH_STAT_UNRES_DISCARD: c_uint = bindings::RUST_NEIGH_STAT_UNRES_DISCARD as c_uint;

const DROP_NEIGH_FAILED: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_NEIGH_FAILED as c_uint;
const DROP_NEIGH_QUEUEFULL: c_uint =
    bindings::skb_drop_reason_SKB_DROP_REASON_NEIGH_QUEUEFULL as c_uint;
const DROP_NEIGH_DEAD: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_NEIGH_DEAD as c_uint;
const DROP_NEIGH_HH_FILLFAIL: c_uint =
    bindings::skb_drop_reason_SKB_DROP_REASON_NEIGH_HH_FILLFAIL as c_uint;

#[cfg(CONFIG_ROUTE_NEIGH_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped test state.
    unsafe { bindings::rust_helper_route_neigh_test_failure(stage) }
}

#[cfg(not(CONFIG_ROUTE_NEIGH_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn dst_flags(dst: *const Dst) -> c_ushort {
    // SAFETY: The caller supplies a live destination.
    unsafe { (*dst).flags }
}

#[inline]
fn neigh_state(neigh: *const Neigh) -> u8 {
    // SAFETY: The caller supplies a live neighbour.
    unsafe { core::ptr::read_volatile(&(*neigh).nud_state) }
}

#[inline]
fn set_neigh_state(neigh: *mut Neigh, state: u8) {
    // SAFETY: The caller owns the required neighbour state transition.
    unsafe { core::ptr::write_volatile(&mut (*neigh).nud_state, state) }
}

#[inline]
fn neigh_parm(neigh: *const Neigh, index: c_uint) -> c_int {
    // SAFETY: The live neighbour owns parameter storage.
    unsafe { bindings::rust_helper_route_neigh_parm((*neigh).parms, index) }
}

/// Initializes one destination object.
///
/// # Safety
///
/// `dst` must refer to newly allocated storage. `ops` must remain live.
#[export]
unsafe extern "C" fn dst_init(
    dst: *mut Dst,
    ops: *mut DstOps,
    dev: *mut NetDevice,
    initial_obsolete: c_int,
    flags: c_ushort,
) {
    // SAFETY: The destination is newly allocated and exclusively owned.
    unsafe {
        bindings::rust_helper_route_dst_set_dev(dst, dev);
        (*dst).ops = ops;
        bindings::rust_helper_route_dst_init_metrics(dst);
        (*dst).expires = 0;
        bindings::rust_helper_route_dst_init_variant(dst);
        bindings::rust_helper_route_dst_set_discard(dst);
        (*dst).error = 0;
        (*dst).obsolete = initial_obsolete as i16;
        (*dst).header_len = 0;
        (*dst).trailer_len = 0;
        bindings::rust_helper_route_dst_init_ref(dst);
        bindings::rust_helper_route_dst_init_lists(dst);
        (*dst).__use = 0;
        (*dst).lastuse = bindings::rust_helper_route_jiffies();
        (*dst).flags = flags;
    }
    if flags & DST_NOCOUNT == 0 {
        // SAFETY: The live destination operations table owns its counter.
        unsafe { bindings::rust_helper_route_dst_entries_add(ops, 1) };
    }
}

/// Allocates and initializes one destination object.
///
/// # Safety
///
/// `ops` must describe a live slab cache. `dev` must be null or live.
#[export]
unsafe extern "C" fn dst_alloc(
    ops: *mut DstOps,
    dev: *mut NetDevice,
    initial_obsolete: c_int,
    flags: c_ushort,
) -> *mut c_void {
    // SAFETY: The operations table describes a live destination source.
    if unsafe { bindings::rust_helper_route_dst_should_gc(ops, flags) } {
        // SAFETY: The operations table supplied a live GC callback.
        unsafe { bindings::rust_helper_route_dst_gc(ops) };
    }

    if injected_failure(bindings::RUST_ROUTE_NEIGH_TEST_FAIL_DST_ALLOC as c_uint) {
        return ptr::null_mut();
    }
    // SAFETY: The operations table supplies the destination slab cache.
    let dst = unsafe { bindings::rust_helper_route_dst_alloc(ops) };
    if dst.is_null() {
        return dst.cast();
    }
    // SAFETY: The new slab object is exclusively owned by this path.
    unsafe { dst_init(dst, ops, dev, initial_obsolete, flags) };
    dst.cast()
}

/// Destroys a destination after its reference count reaches zero.
///
/// # Safety
///
/// `dst` must not be visible to another reference holder.
unsafe fn dst_destroy(dst: *mut Dst) {
    // SAFETY: Destruction orders the final state against concurrent readers.
    unsafe { bindings::rust_helper_route_dst_memory_barrier() };
    // SAFETY: The destination owns its optional XFRM child reference.
    let child = unsafe { bindings::rust_helper_route_dst_child(dst) };
    // SAFETY: The live operations table supplies an optional destructor.
    if let Some(destroy) = unsafe { (*dst).ops.as_ref() }.and_then(|ops| ops.destroy) {
        // SAFETY: The callback receives its live destination.
        unsafe { destroy(dst) };
    }
    // SAFETY: The destination exclusively owns its device and lwt references.
    unsafe {
        bindings::rust_helper_route_dst_netdev_put(dst);
        bindings::rust_helper_route_dst_lwtstate_put(dst);
    }
    if dst_flags(dst) & DST_METADATA != 0 {
        // SAFETY: Metadata destinations use the matching allocator family.
        unsafe { bindings::rust_helper_route_dst_metadata_free(dst) };
    } else {
        // SAFETY: The slab destination returns to its own cache.
        unsafe { bindings::rust_helper_route_dst_free(dst) };
    }
    if !child.is_null() {
        // SAFETY: The XFRM child is released after its parent.
        unsafe { dst_release_immediate(child) };
    }
}

/// Destroys a destination after its RCU callback fires.
///
/// # Safety
///
/// `head` must point to the `rcu_head` embedded in a dst entry whose final
/// reference has already been released.
unsafe extern "C" fn dst_destroy_rcu(head: *mut bindings::callback_head) {
    // SAFETY: The callback receives the embedded destination RCU head.
    let dst = unsafe { bindings::rust_helper_route_dst_from_rcu(head) };
    // SAFETY: The RCU grace period has ended and this path owns the object.
    unsafe { dst_destroy(dst) };
}

/// Releases one destination reference.
///
/// # Safety
///
/// `dst` must be null or hold a live reference owned by the caller.
#[export]
unsafe extern "C" fn dst_release(dst: *mut Dst) {
    if dst.is_null() {
        return;
    }
    // SAFETY: The caller transfers one live reference.
    if !unsafe { bindings::rust_helper_route_dst_rcuref_put(dst) } {
        return;
    }
    if dst_flags(dst) & DST_METADATA != 0 {
        // SAFETY: The final metadata reference controls its embedded cache.
        unsafe { bindings::rust_helper_route_dst_metadata_cache_reset(dst) };
    }
    if dst_flags(dst) & DST_NOCOUNT == 0 {
        // SAFETY: Final release removes the destination from its counter.
        unsafe {
            let ops = (*dst).ops;
            bindings::rust_helper_route_dst_entries_add(ops, -1);
        }
    }
    // SAFETY: The final reference delays destruction until an RCU grace
    // period. The callback has the required C ABI.
    unsafe {
        bindings::rust_helper_route_dst_call_rcu(dst, Some(dst_destroy_rcu));
    }
}

/// Releases one destination reference and destroys it immediately.
///
/// # Safety
///
/// `dst` must be null or hold the final live reference.
#[export]
unsafe extern "C" fn dst_release_immediate(dst: *mut Dst) {
    if dst.is_null() {
        return;
    }
    // SAFETY: The caller transfers one live reference.
    if !unsafe { bindings::rust_helper_route_dst_rcuref_put(dst) } {
        return;
    }
    if dst_flags(dst) & DST_NOCOUNT == 0 {
        // SAFETY: Final release removes the destination from its counter.
        unsafe {
            let ops = (*dst).ops;
            bindings::rust_helper_route_dst_entries_add(ops, -1);
        }
    }
    // SAFETY: The caller supplied the final reference.
    unsafe { dst_destroy(dst) };
}

/// Marks a destination dead and moves it to the blackhole device.
///
/// # Safety
///
/// `dst` must remain live for this device-removal path.
#[export]
unsafe extern "C" fn dst_dev_put(dst: *mut Dst) {
    // SAFETY: The removal path owns the destination state transition.
    unsafe {
        core::ptr::write_volatile(&mut (*dst).obsolete, DST_OBSOLETE_DEAD);
    }
    // SAFETY: The live operations table supplies an optional callback.
    let dev = unsafe { bindings::rust_helper_route_dst_dev(dst) };
    // SAFETY: The live destination points to its initialized operations table.
    if let Some(ifdown) = unsafe { (*dst).ops.as_ref() }.and_then(|ops| ops.ifdown) {
        // SAFETY: The callback receives the live destination and old device.
        unsafe { ifdown(dst, dev) };
    }
    // SAFETY: The helper installs discard callbacks and replaces the device
    // reference with the global blackhole device.
    unsafe { bindings::rust_helper_route_dst_dev_blackhole(dst) };
}

/// Looks up a live neighbour and acquires a reference.
///
/// # Safety
///
/// `tbl`, `pkey`, and `dev` must remain live for the lookup.
#[export]
unsafe extern "C" fn neigh_lookup(
    tbl: *mut NeighTable,
    pkey: *const core::ffi::c_void,
    dev: *mut NetDevice,
) -> *mut Neigh {
    // SAFETY: The table owns the lookup statistics.
    unsafe { bindings::rust_helper_route_neigh_stat_inc(tbl, NEIGH_STAT_LOOKUP) };
    // SAFETY: This RCU section protects the hash table and bucket nodes.
    unsafe { bindings::rust_helper_route_neigh_rcu_read_lock() };
    // SAFETY: The table is live and its hash table is RCU-protected.
    let nht = unsafe { bindings::rust_helper_route_neigh_hash_table(tbl) };
    // SAFETY: The live hash table supplies its shift and hash seed.
    let shift = unsafe { bindings::rust_helper_route_neigh_hash_shift(nht) };
    // SAFETY: The live table invokes its protocol hash callback.
    let hash = unsafe { bindings::rust_helper_route_neigh_hash(tbl, pkey, dev, nht) };
    let index = (hash >> (32 - shift)) as usize;
    // SAFETY: The index is bounded by the hash table shift.
    let bucket = unsafe { bindings::rust_helper_route_neigh_bucket(nht, index as c_uint) };
    // SAFETY: The bucket head is owned by the live hash table.
    let mut neigh = unsafe { bindings::rust_helper_route_neigh_bucket_first(bucket) };
    let mut found: *mut Neigh = ptr::null_mut();
    while !neigh.is_null() {
        // SAFETY: Hash nodes remain live during this RCU section.
        let neigh_dev = unsafe { bindings::rust_helper_route_neigh_dev(neigh) };
        // SAFETY: The key callback compares a live neighbour and lookup key.
        if neigh_dev == dev && unsafe { bindings::rust_helper_route_neigh_key_eq(tbl, neigh, pkey) }
        {
            // SAFETY: A successful reference increment keeps the entry alive.
            if unsafe { bindings::rust_helper_route_neigh_hold(neigh) } {
                found = neigh;
                // SAFETY: The table owns hit statistics.
                unsafe {
                    bindings::rust_helper_route_neigh_stat_inc(tbl, NEIGH_STAT_HIT);
                }
            }
            break;
        }
        // SAFETY: The current node belongs to the live hash bucket.
        neigh = unsafe { bindings::rust_helper_route_neigh_hash_next(neigh) };
    }
    // SAFETY: This closes the lookup RCU section.
    unsafe { bindings::rust_helper_route_neigh_rcu_read_unlock() };
    found
}

/// Destroys one dead neighbour and releases all owned resources.
///
/// # Safety
///
/// `neigh` must be dead and out of every lookup table.
#[export]
unsafe extern "C" fn neigh_destroy(neigh: *mut Neigh) {
    // SAFETY: The live neighbour supplies its table statistics.
    unsafe {
        let tbl = (*neigh).tbl;
        bindings::rust_helper_route_neigh_stat_inc(tbl, NEIGH_STAT_DESTROY);
    }
    // SAFETY: The caller supplies a live neighbour object.
    if unsafe { (*neigh).dead } == 0 {
        // SAFETY: The helper preserves the fatal lifetime diagnostic.
        unsafe { bindings::rust_helper_route_neigh_warn_alive(neigh) };
        return;
    }
    // SAFETY: A dead entry must not retain a timer.
    if unsafe { bindings::rust_helper_route_neigh_del_timer(neigh) } {
        // SAFETY: This violates the neighbour timer lifecycle.
        unsafe { bindings::rust_helper_route_neigh_impossible_event() };
    }
    // SAFETY: The lock protects the resolution queue purge.
    unsafe {
        bindings::rust_helper_route_neigh_write_lock_bh(neigh);
        bindings::rust_helper_route_neigh_purge_queue(neigh);
        bindings::rust_helper_route_neigh_write_unlock_bh(neigh);
        bindings::rust_helper_route_neigh_arp_queue_len_set(neigh, 0);
        bindings::rust_helper_route_neigh_call_destroy(neigh);
        bindings::rust_helper_route_neigh_netdev_put(neigh);
        bindings::rust_helper_route_neigh_parms_put(neigh);
        bindings::rust_helper_route_neigh_entries_dec(neigh);
        bindings::rust_helper_route_neigh_free_rcu(neigh);
    }
}

/// Starts or advances neighbour resolution for one transmit attempt.
///
/// # Safety
///
/// `neigh` must hold a live reference. `skb` must be null or owned.
#[export]
unsafe extern "C" fn __neigh_event_send(
    neigh: *mut Neigh,
    skb: *mut Skb,
    immediate_ok: bool,
) -> c_int {
    // SAFETY: The kernel tick frequency is a global immutable value.
    let hz = unsafe { bindings::rust_helper_route_hz() };
    let mut immediate_probe = false;
    let mut rc = 0;

    // SAFETY: The caller holds a reference and this path owns the state lock.
    unsafe { bindings::rust_helper_route_neigh_write_lock_bh(neigh) };
    let mcast_probes = neigh_parm(neigh, bindings::NEIGH_VAR_MCAST_PROBES);
    let app_probes = neigh_parm(neigh, bindings::NEIGH_VAR_APP_PROBES);
    let ucast_probes = neigh_parm(neigh, bindings::NEIGH_VAR_UCAST_PROBES);
    let retrans_time = neigh_parm(neigh, bindings::NEIGH_VAR_RETRANS_TIME);
    let delay_probe_time = neigh_parm(neigh, bindings::NEIGH_VAR_DELAY_PROBE_TIME);
    let queue_len_bytes = neigh_parm(neigh, bindings::NEIGH_VAR_QUEUE_LEN_BYTES);
    let mut state = neigh_state(neigh);
    if state & (NUD_CONNECTED | NUD_DELAY | NUD_PROBE) != 0 {
        // SAFETY: The normal unlock path balances the write lock.
        unsafe {
            bindings::rust_helper_route_neigh_write_unlock(neigh);
            bindings::rust_helper_route_neigh_local_bh_enable();
        }
        return rc;
    }
    // SAFETY: The caller holds a live neighbour reference through this path.
    if unsafe { (*neigh).dead } != 0 {
        if state & NUD_STALE != 0 {
            // SAFETY: The stale entry needs no resolution and remains usable.
            unsafe {
                bindings::rust_helper_route_neigh_write_unlock(neigh);
                bindings::rust_helper_route_neigh_local_bh_enable();
            }
            return rc;
        }
        // SAFETY: This unlock path enables bottom halves itself.
        unsafe {
            bindings::rust_helper_route_neigh_write_unlock_bh(neigh);
            bindings::rust_helper_route_neigh_drop(skb, DROP_NEIGH_DEAD);
            bindings::rust_helper_route_neigh_trace_event_dead(neigh, 1);
        }
        return 1;
    }

    if state & (NUD_STALE | NUD_INCOMPLETE) == 0 {
        if mcast_probes + app_probes != 0 {
            // SAFETY: The helper reads the global kernel tick count.
            let now = unsafe { bindings::rust_helper_route_jiffies() };
            // SAFETY: The entry begins a fresh incomplete-resolution cycle.
            unsafe {
                bindings::rust_helper_route_neigh_set_probes(neigh, ucast_probes);
                bindings::rust_helper_route_neigh_del_timer(neigh);
                set_neigh_state(neigh, NUD_INCOMPLETE);
                bindings::rust_helper_route_neigh_set_updated(neigh, now);
            }
            let next = if !immediate_ok {
                now + 1
            } else {
                immediate_probe = true;
                now + core::cmp::max(retrans_time as usize, hz / 100)
            };
            // SAFETY: The incomplete entry retains a timer reference.
            unsafe { bindings::rust_helper_route_neigh_add_timer(neigh, next) };
            state = NUD_INCOMPLETE;
        } else {
            // SAFETY: Resolution cannot proceed without probe sources.
            unsafe {
                set_neigh_state(neigh, NUD_FAILED);
                bindings::rust_helper_route_neigh_set_updated(
                    neigh,
                    bindings::rust_helper_route_jiffies(),
                );
                bindings::rust_helper_route_neigh_write_unlock_bh(neigh);
                bindings::rust_helper_route_neigh_drop(skb, DROP_NEIGH_FAILED);
            }
            return 1;
        }
    } else if state & NUD_STALE != 0 {
        // SAFETY: A stale entry starts delayed resolution.
        unsafe {
            bindings::rust_helper_route_neigh_del_timer(neigh);
            set_neigh_state(neigh, NUD_DELAY);
            bindings::rust_helper_route_neigh_set_updated(
                neigh,
                bindings::rust_helper_route_jiffies(),
            );
            bindings::rust_helper_route_neigh_add_timer(
                neigh,
                bindings::rust_helper_route_jiffies() + delay_probe_time as usize,
            );
        }
        state = NUD_DELAY;
    }

    if state == NUD_INCOMPLETE {
        if !skb.is_null() {
            loop {
                // SAFETY: Queue length and skb size belong to live objects.
                let queued = unsafe { bindings::rust_helper_route_neigh_arp_queue_len(neigh) };
                // SAFETY: The unresolved skb remains live while queued.
                let truesize = unsafe { bindings::rust_helper_route_neigh_skb_truesize(skb) };
                if queued + truesize <= queue_len_bytes as c_uint {
                    break;
                }
                // SAFETY: The queue is protected by the held neighbour lock.
                let buff = unsafe { bindings::rust_helper_route_neigh_arp_queue_dequeue(neigh) };
                if buff.is_null() {
                    break;
                }
                // SAFETY: The dequeued buffer owns this size charge.
                let buff_size = unsafe { bindings::rust_helper_route_neigh_skb_truesize(buff) };
                // SAFETY: The queue length and statistics remain under the lock.
                unsafe {
                    bindings::rust_helper_route_neigh_arp_queue_len_set(neigh, queued - buff_size);
                    bindings::rust_helper_route_neigh_drop(buff, DROP_NEIGH_QUEUEFULL);
                    bindings::rust_helper_route_neigh_stat_inc(
                        (*neigh).tbl,
                        NEIGH_STAT_UNRES_DISCARD,
                    );
                }
            }
            // SAFETY: The unresolved skb now belongs to the neighbour queue.
            unsafe {
                bindings::rust_helper_route_neigh_skb_dst_force(skb);
                bindings::rust_helper_route_neigh_arp_queue_tail(neigh, skb);
                let queued = bindings::rust_helper_route_neigh_arp_queue_len(neigh);
                let truesize = bindings::rust_helper_route_neigh_skb_truesize(skb);
                bindings::rust_helper_route_neigh_arp_queue_len_set(neigh, queued + truesize);
            }
        }
        rc = 1;
    }

    if immediate_probe {
        // SAFETY: This helper releases the write lock before probing.
        unsafe { bindings::rust_helper_route_neigh_probe(neigh) };
    } else {
        // SAFETY: This balances the write-lock section.
        unsafe { bindings::rust_helper_route_neigh_write_unlock(neigh) };
    }
    // SAFETY: This matches the bottom-half disabling write lock.
    unsafe { bindings::rust_helper_route_neigh_local_bh_enable() };
    // SAFETY: The trace observes the final event result.
    unsafe { bindings::rust_helper_route_neigh_trace_event_done(neigh, rc) };
    rc
}

/// Resolves a neighbour address and transmits the packet.
///
/// # Safety
///
/// `neigh` must hold a live reference. The call consumes `skb`.
#[export]
unsafe extern "C" fn neigh_resolve_output(neigh: *mut Neigh, skb: *mut Skb) -> c_int {
    // SAFETY: The helper reads the global kernel tick count.
    let now = unsafe { bindings::rust_helper_route_jiffies() };
    // SAFETY: The live entry records recent use before resolution.
    if unsafe { (*neigh).used } != now {
        // SAFETY: This path exclusively updates the live entry's recent-use
        // stamp before any resolution lock is acquired.
        unsafe {
            core::ptr::write_volatile(&mut (*neigh).used, now);
        }
    }
    let state = neigh_state(neigh);
    if state & (NUD_CONNECTED | NUD_DELAY | NUD_PROBE) == 0 {
        // SAFETY: The caller transfers the skb to the resolution path.
        let rc = unsafe { __neigh_event_send(neigh, skb, true) };
        if rc != 0 {
            return rc;
        }
    }

    // SAFETY: Header-cache checks use the live neighbour and device.
    if unsafe { bindings::rust_helper_route_neigh_hh_init_needed(neigh) } {
        // SAFETY: The helper serializes cache initialization through the lock.
        unsafe { bindings::rust_helper_route_neigh_hh_init(neigh) };
    }
    // SAFETY: The helper fills the hardware header under the address lock.
    let err = unsafe { bindings::rust_helper_route_neigh_fill_header(neigh, skb) };
    if err < 0 {
        // SAFETY: Header construction failure consumes the skb.
        unsafe { bindings::rust_helper_route_neigh_drop(skb, DROP_NEIGH_HH_FILLFAIL) };
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The caller transfers skb ownership to device transmit.
    unsafe { bindings::rust_helper_route_neigh_queue_xmit(neigh, skb) }
}
