// SPDX-License-Identifier: GPL-2.0-only

//! Native netfilter connection-tracking state.
//!
//! Rust directly defines lookup, tuple-collision lookup, hash insertion,
//! confirmation, deletion, and accounting-assisted expiry entries. It owns
//! retry, expired-entry recovery, chain traversal, clash resolution, rollback,
//! reference transfer, and completion order.
//!
//! C retains conntrack, tuple, zone, hash, extension, packet, and event-cache
//! layouts and complete fallback implementations. It also provides narrow
//! locking, RCU-list, accounting, packet, reference, and event primitives.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::ptr;
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type Conn = bindings::nf_conn;
type CtInfo = bindings::ip_conntrack_info;
type HashHead = bindings::hlist_nulls_head;
type Net = bindings::net;
type Skb = bindings::sk_buff;
type Tuple = bindings::nf_conntrack_tuple;
type TupleHash = bindings::nf_conntrack_tuple_hash;
type Zone = bindings::nf_conntrack_zone;

const DIR_ORIGINAL: c_uint = bindings::ip_conntrack_dir_IP_CT_DIR_ORIGINAL as c_uint;
const DIR_REPLY: c_uint = bindings::ip_conntrack_dir_IP_CT_DIR_REPLY as c_uint;

const STATUS_CONFIRMED_BIT: c_uint = bindings::ip_conntrack_status_IPS_CONFIRMED_BIT as c_uint;
const STATUS_DYING_BIT: c_uint = bindings::ip_conntrack_status_IPS_DYING_BIT as c_uint;
const STATUS_FIXED_TIMEOUT: c_ulong = bindings::ip_conntrack_status_IPS_FIXED_TIMEOUT as c_ulong;
const STATUS_NAT_CLASH: c_ulong = bindings::ip_conntrack_status_IPS_NAT_CLASH as c_ulong;

const NF_ACCEPT: c_int = bindings::NF_ACCEPT as c_int;
const NF_DROP: c_int = bindings::NF_DROP as c_int;
const EEXIST_ERROR: c_int = -(bindings::EEXIST as c_int);
const ENOSPC_ERROR: c_int = -(bindings::ENOSPC as c_int);

const MIN_CHAINLEN: c_uint = bindings::RUST_NF_CT_MIN_CHAINLEN;
const RANDOM_CHAINLEN: c_uint = bindings::RUST_NF_CT_RANDOM_CHAINLEN;

const ENTRY_FIND: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_ENTRY_FIND;
const ENTRY_TAKEN: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_ENTRY_TAKEN;
const ENTRY_INSERT: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_ENTRY_INSERT;
const ENTRY_CONFIRM: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_ENTRY_CONFIRM;
const ENTRY_DELETE: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_ENTRY_DELETE;
const ENTRY_KILL: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_ENTRY_KILL;

const STAGE_ENTRY: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_STAGE_ENTRY;
const STAGE_RETRY: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_STAGE_RETRY;
const STAGE_DISPATCH: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_STAGE_DISPATCH;
const STAGE_TRANSITION: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_STAGE_TRANSITION;
const STAGE_CLEANUP: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_STAGE_CLEANUP;
const STAGE_COMPLETE: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_STAGE_COMPLETE;

const TRACE_ENTRY: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_TRACE_ENTRY;
const TRACE_RETRY: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_TRACE_RETRY;
const TRACE_DISPATCH: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_TRACE_DISPATCH;
const TRACE_TRANSITION: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_TRACE_TRANSITION;
const TRACE_CLEANUP: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_TRACE_CLEANUP;
const TRACE_COMPLETE: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_TRACE_COMPLETE;

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
const FORCE_NONE: u32 = bindings::RUST_NETFILTER_CONNTRACK_TEST_FORCE_NONE;

const STAT_SEARCH_RESTART: c_uint =
    bindings::rust_nf_conntrack_stat_RUST_NF_CT_STAT_SEARCH_RESTART as c_uint;
const STAT_FOUND: c_uint = bindings::rust_nf_conntrack_stat_RUST_NF_CT_STAT_FOUND as c_uint;
const STAT_INSERT: c_uint = bindings::rust_nf_conntrack_stat_RUST_NF_CT_STAT_INSERT as c_uint;
const STAT_CHAINTOOLONG: c_uint =
    bindings::rust_nf_conntrack_stat_RUST_NF_CT_STAT_CHAINTOOLONG as c_uint;
const STAT_INSERT_FAILED: c_uint =
    bindings::rust_nf_conntrack_stat_RUST_NF_CT_STAT_INSERT_FAILED as c_uint;
const STAT_CLASH_RESOLVE: c_uint =
    bindings::rust_nf_conntrack_stat_RUST_NF_CT_STAT_CLASH_RESOLVE as c_uint;
const STAT_DROP: c_uint = bindings::rust_nf_conntrack_stat_RUST_NF_CT_STAT_DROP as c_uint;

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_NETFILTER_CONNTRACK_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_NETFILTER_CONNTRACK_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static FORCE_CHAIN_LIMIT: AtomicU32 = AtomicU32::new(FORCE_NONE);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static FORCE_DELETE_FAILURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static SUPPRESS_WARN: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: `get_current()` returns the current task without a reference.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

fn begin(entry: u32) {
    record(entry, STAGE_ENTRY);
    trace(TRACE_ENTRY);
}

fn retry(entry: u32) {
    record(entry, STAGE_RETRY);
    trace(TRACE_RETRY);
}

fn dispatch(entry: u32) {
    record(entry, STAGE_DISPATCH);
    trace(TRACE_DISPATCH);
}

fn transition(entry: u32) {
    record(entry, STAGE_TRANSITION);
    trace(TRACE_TRANSITION);
}

fn cleanup(entry: u32) {
    record(entry, STAGE_CLEANUP);
    trace(TRACE_CLEANUP);
}

fn complete(entry: u32) {
    record(entry, STAGE_COMPLETE);
    trace(TRACE_COMPLETE);
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
fn forced_chain_limit() -> Option<u32> {
    let limit = FORCE_CHAIN_LIMIT.load(Ordering::Acquire);
    if limit == FORCE_NONE {
        None
    } else {
        Some(limit)
    }
}

#[cfg(not(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST))]
fn forced_chain_limit() -> Option<u32> {
    None
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
fn force_delete_failure() -> bool {
    FORCE_DELETE_FAILURE.load(Ordering::Acquire)
}

#[cfg(not(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST))]
fn force_delete_failure() -> bool {
    false
}

fn count_failure() {
    #[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
    FAILURES.fetch_add(1, Ordering::Relaxed);
}

fn scale_hash(hash: u32, size: c_uint) -> c_uint {
    ((u64::from(hash) * u64::from(size)) >> 32) as c_uint
}

fn chain_limit() -> c_uint {
    // SAFETY: Kernel random-number generation has no live-object contract.
    MIN_CHAINLEN + unsafe { bindings::rust_helper_nf_ct_random_below(RANDOM_CHAINLEN) }
}

/// Computes a conntrack tuple hash.
///
/// # Safety
///
/// The tuple and network must have retained layouts, and the zone id must
/// describe the live zone used by the tuple.
unsafe fn raw_hash(tuple: *const Tuple, zone_id: c_uint, net: *const Net) -> u32 {
    // SAFETY: The caller supplied live tuple, zone, and network state.
    unsafe { bindings::rust_helper_nf_ct_raw_hash(tuple, zone_id, net) }
}

/// Compares a live hash key with one lookup key.
///
/// # Safety
///
/// The hash entry, tuple, zone, and network must remain live under RCU or the
/// retained hash locks.
unsafe fn key_equal(
    hash: *const TupleHash,
    tuple: *const Tuple,
    zone: *const Zone,
    net: *const Net,
) -> bool {
    // SAFETY: The helper reads one live hash entry with retained layouts.
    unsafe { bindings::rust_helper_nf_ct_key_equal(hash, tuple, zone, net) }
}

/// Removes one conntrack from both retained hash chains.
///
/// # Safety
///
/// The caller must supply a live conntrack linked in both hash directions.
/// The retained resize protocol must permit list mutation.
unsafe fn remove_conn_lists(ct: *mut Conn) {
    // SAFETY: The caller supplies a live conntrack with retained network and
    // zone storage.
    let net = unsafe { bindings::rust_helper_nf_ct_net(ct) };
    // SAFETY: The conntrack layout retains its zone for the caller lifetime.
    let zone = unsafe { bindings::rust_helper_nf_ct_zone(ct) };

    loop {
        // SAFETY: The resize generation is a non-object kernel primitive.
        let sequence = unsafe { bindings::rust_helper_nf_ct_generation_begin() };
        let mut hash = ptr::null_mut();
        let mut size = 0;
        // SAFETY: The RCU and hash-table layout are live.
        unsafe { bindings::rust_helper_nf_ct_get_ht(&mut hash, &mut size) };

        // SAFETY: The conntrack is live and its tuple fields are immutable.
        let original = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_ORIGINAL) };
        // SAFETY: The conntrack is live and its tuple fields are immutable.
        let reply = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_REPLY) };
        let original_hash = scale_hash(
            // SAFETY: Both tuples belong to the live conntrack.
            unsafe {
                raw_hash(
                    original,
                    bindings::rust_helper_nf_ct_zone_id(zone, DIR_ORIGINAL),
                    net,
                )
            },
            size,
        );
        let reply_hash = scale_hash(
            // SAFETY: Both tuples belong to the live conntrack.
            unsafe {
                raw_hash(
                    reply,
                    bindings::rust_helper_nf_ct_zone_id(zone, DIR_REPLY),
                    net,
                )
            },
            size,
        );

        // SAFETY: Both buckets and the generation snapshot are live.
        if unsafe { bindings::rust_helper_nf_ct_double_lock(original_hash, reply_hash, sequence) } {
            retry(ENTRY_DELETE);
            continue;
        }

        // SAFETY: The caller holds both retained bucket locks.
        unsafe {
            bindings::rust_helper_nf_ct_hash_del(ct, DIR_ORIGINAL);
            bindings::rust_helper_nf_ct_hash_del(ct, DIR_REPLY);
            bindings::rust_helper_nf_ct_remove_expectations(ct);
            bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
        }
        return;
    }
}

/// Deletes a conntrack and transfers one caller-owned reference.
///
/// # Safety
///
/// The caller must own one live conntrack reference and provide retained
/// notification identity and report state.
unsafe fn delete_conn(ct: *mut Conn, portid: u32, report: c_int) -> bool {
    begin(ENTRY_DELETE);

    // A repeated delete does not transfer ownership or rollback published
    // state. The dying bit is the retained single-winner transition.
    // SAFETY: The caller owns a live conntrack and status updates use the
    // retained atomic bit primitive.
    let already_dying =
        unsafe { bindings::rust_helper_nf_ct_test_and_set_status_bit(ct, STATUS_DYING_BIT) };
    if already_dying {
        complete(ENTRY_DELETE);
        return false;
    }

    // SAFETY: The conntrack is live and the timestamp extension is retained.
    unsafe { bindings::rust_helper_nf_ct_tstamp_stop(ct) };

    let injected = force_delete_failure();
    let failed = if injected {
        count_failure();
        true
    } else {
        // SAFETY: The caller supplied valid notification identity and report
        // state for a live conntrack.
        unsafe { bindings::rust_helper_nf_ct_event_report(ct, portid, report) < 0 }
    };

    if failed {
        // Event redelivery owns the final put. Rust still removes both hash
        // directions and moves the dying entry through retained event state.
        // SAFETY: The retained helper destroys only helper-owned extensions.
        unsafe { bindings::rust_helper_nf_ct_helper_destroy(ct) };
        // SAFETY: Bottom-half exclusion protects the hash resize protocol.
        unsafe { bindings::rust_helper_nf_ct_bh_disable() };
        // SAFETY: The conntrack is currently linked in both retained lists.
        unsafe { remove_conn_lists(ct) };
        // SAFETY: The dying entry is still live and must enter event state.
        unsafe { bindings::rust_helper_nf_ct_add_dying_list(ct) };
        // SAFETY: This balances `rust_helper_nf_ct_bh_disable()`.
        unsafe { bindings::rust_helper_nf_ct_bh_enable() };

        // SAFETY: The dying conntrack still retains its network pointer.
        let net = unsafe { bindings::rust_helper_nf_ct_net(ct) };
        // SAFETY: The network namespace outlives the conntrack.
        unsafe { bindings::rust_helper_nf_ct_ecache_work_fail(net) };
        cleanup(ENTRY_DELETE);
        complete(ENTRY_DELETE);
        return false;
    }

    // SAFETY: The live conntrack retains its network pointer until release.
    let net = unsafe { bindings::rust_helper_nf_ct_net(ct) };
    // SAFETY: Pending work and network state belong to the live namespace.
    if unsafe { bindings::rust_helper_nf_ct_ecache_dwork_pending(net) } {
        // SAFETY: The retained event worker drains one pending destroy.
        unsafe { bindings::rust_helper_nf_ct_ecache_work_sent(net) };
    }

    // SAFETY: Normal delivery owns completion of the helper extension.
    unsafe { bindings::rust_helper_nf_ct_helper_destroy(ct) };
    // SAFETY: Bottom-half exclusion protects hash removal and resizing.
    unsafe { bindings::rust_helper_nf_ct_bh_disable() };
    // SAFETY: The conntrack is linked in both retained hash directions.
    unsafe { remove_conn_lists(ct) };
    // SAFETY: This balances `rust_helper_nf_ct_bh_disable()`.
    unsafe { bindings::rust_helper_nf_ct_bh_enable() };

    // The caller's reference is transferred to the final release path.
    // SAFETY: The caller supplied a reference owned by this delete operation.
    unsafe { bindings::rust_helper_nf_ct_put(ct) };
    cleanup(ENTRY_DELETE);
    complete(ENTRY_DELETE);
    true
}

/// Recovers one live expired conntrack.
///
/// # Safety
///
/// The caller must hold an RCU read lock and supply a live conntrack.
unsafe fn gc_expired(ct: *mut Conn) {
    // SAFETY: The lookup holds an RCU read lock over a live candidate.
    if !unsafe { bindings::rust_helper_nf_ct_ref_inc_not_zero(ct) } {
        return;
    }

    // SAFETY: The acquired reference orders status before timeout/state reads.
    unsafe { bindings::rust_helper_nf_ct_acquire_after_ctrl_dep() };
    // SAFETY: The acquired reference keeps the conntrack live for atomic
    // confirmation, timeout, and dying-state reads.
    let should_delete = unsafe {
        bindings::rust_helper_nf_ct_is_confirmed(ct)
            && bindings::rust_helper_nf_ct_is_expired(ct)
            && !bindings::rust_helper_nf_ct_is_dying(ct)
    };
    if should_delete {
        // SAFETY: The acquired reference makes deletion ownership valid.
        unsafe { delete_conn(ct, 0, 0) };
    }

    // SAFETY: This releases the temporary lookup reference.
    unsafe { bindings::rust_helper_nf_ct_put(ct) };
}

/// Recovers one expired conntrack for retained C GC callers.
///
/// # Safety
///
/// The caller must hold an RCU read lock and supply a live conntrack.
#[export]
unsafe extern "C" fn rust_nf_ct_state_gc_expired(ct: *mut Conn) {
    // SAFETY: The caller supplied the retained GC ownership contract.
    unsafe { gc_expired(ct) };
}

/// Finds one matching tuple-hash entry under RCU.
///
/// # Safety
///
/// The hash table, network, zone, and lookup tuple must remain live under an
/// active RCU read lock.
unsafe fn find_one(
    entry: u32,
    net: *mut Net,
    zone: *const Zone,
    tuple: *const Tuple,
    hash_value: u32,
) -> *mut TupleHash {
    loop {
        let mut hash = ptr::null_mut();
        let mut size = 0;
        // SAFETY: The caller holds RCU over the live hash table snapshot.
        unsafe { bindings::rust_helper_nf_ct_get_ht(&mut hash, &mut size) };
        let bucket = scale_hash(hash_value, size);
        // SAFETY: The RCU-held snapshot contains a complete bucket array.
        let head = unsafe { bindings::rust_helper_nf_ct_hash_at(hash, bucket) };
        // SAFETY: The bucket head is valid under the active RCU read lock.
        let mut node = unsafe { bindings::rust_helper_nf_ct_hash_first(head) };

        // SAFETY: Each RCU list ends in a retained nulls marker.
        while !unsafe { bindings::rust_helper_nf_ct_hash_is_nulls(node) } {
            dispatch(entry);
            // SAFETY: The non-nulls node belongs to the live RCU-protected
            // tuple-hash chain.
            let candidate = unsafe { bindings::rust_helper_nf_ct_hash_from_node(node) };
            // SAFETY: A tuple-hash node embeds its live conntrack.
            let ct = unsafe { bindings::rust_helper_nf_ct_from_hash(candidate) };

            // SAFETY: The candidate remains protected by this RCU traversal.
            if unsafe { bindings::rust_helper_nf_ct_is_expired(ct) } {
                // SAFETY: An expired candidate is live under RCU.
                unsafe { gc_expired(ct) };
            // SAFETY: The candidate, lookup tuple, zone, and network remain
            // live under the active RCU read lock.
            } else if unsafe { key_equal(candidate, tuple, zone, net) } {
                return candidate;
            }

            // SAFETY: The current node is part of the live RCU-protected
            // retained chain.
            node = unsafe { bindings::rust_helper_nf_ct_hash_next(node) };
        }

        // SAFETY: The terminal node is a valid retained nulls marker.
        let nulls_value = unsafe { bindings::rust_helper_nf_ct_hash_nulls_value(node) };
        if nulls_value != bucket as c_ulong {
            // SAFETY: The network state is valid and the lookup must restart.
            unsafe { bindings::rust_helper_nf_ct_stat_add(net, STAT_SEARCH_RESTART, 1) };
            retry(entry);
            continue;
        }

        return ptr::null_mut();
    }
}

/// Finds and acquires one tuple-hash entry under RCU.
///
/// # Safety
///
/// The hash snapshot, network, zone, and lookup tuple must remain live under
/// an active RCU read lock.
unsafe fn find_get_one(
    entry: u32,
    net: *mut Net,
    zone: *const Zone,
    tuple: *const Tuple,
    hash: u32,
) -> *mut TupleHash {
    // SAFETY: The caller holds RCU and supplies a live network, zone, tuple,
    // and hash snapshot for this traversal.
    let candidate = unsafe { find_one(entry, net, zone, tuple, hash) };
    if candidate.is_null() {
        return ptr::null_mut();
    }

    // SAFETY: The found tuple-hash node embeds a live conntrack while RCU
    // protects the candidate.
    let ct = unsafe { bindings::rust_helper_nf_ct_from_hash(candidate) };
    // SAFETY: RCU keeps the candidate storage live during the reference race.
    if !unsafe { bindings::rust_helper_nf_ct_ref_inc_not_zero(ct) } {
        return ptr::null_mut();
    }

    // SAFETY: The acquired reference orders the post-increment key recheck.
    unsafe { bindings::rust_helper_nf_ct_acquire_after_ctrl_dep() };
    // SAFETY: The acquired reference and active RCU read lock keep every
    // lookup object live through the post-increment key recheck.
    if unsafe { key_equal(candidate, tuple, zone, net) } {
        return candidate;
    }

    // The candidate was recycled after the reference race.
    // SAFETY: This releases the temporary acquired reference.
    unsafe { bindings::rust_helper_nf_ct_put(ct) };
    ptr::null_mut()
}

/// Looks up a tuple and acquires one reference on a matching entry.
///
/// # Safety
///
/// The network, zone, and tuple must remain live for the lookup. The caller
/// must release the returned reference with `nf_ct_put()`.
unsafe fn lookup(net: *mut Net, zone: *const Zone, tuple: *const Tuple) -> *mut TupleHash {
    begin(ENTRY_FIND);
    // SAFETY: Callers hold no reference to the returned object until acquired.
    unsafe { bindings::rust_helper_nf_ct_rcu_lock() };

    // SAFETY: The caller supplies a live conntrack zone.
    let original_id = unsafe { bindings::rust_helper_nf_ct_zone_id(zone, DIR_ORIGINAL) };
    // SAFETY: The lookup tuple, network, zone, and active RCU scope are live.
    let original_raw = unsafe { raw_hash(tuple, original_id, net) };
    // SAFETY: The active RCU scope protects this original-direction lookup.
    let mut result = unsafe { find_get_one(ENTRY_FIND, net, zone, tuple, original_raw) };

    if result.is_null() {
        // SAFETY: The caller supplies a live conntrack zone.
        let reply_id = unsafe { bindings::rust_helper_nf_ct_zone_id(zone, DIR_REPLY) };
        if reply_id != original_id {
            // SAFETY: The lookup tuple, network, zone, and active RCU scope
            // remain live for the reply-direction hash.
            let reply_raw = unsafe { raw_hash(tuple, reply_id, net) };
            // SAFETY: The outer RCU scope remains active for a new traversal.
            result = unsafe { find_get_one(ENTRY_FIND, net, zone, tuple, reply_raw) };
        }
    }

    // SAFETY: This balances the lookup RCU scope.
    unsafe { bindings::rust_helper_nf_ct_rcu_unlock() };
    complete(ENTRY_FIND);
    result
}

/// Tests whether another live conntrack owns a tuple.
///
/// # Safety
///
/// The tuple and ignored conntrack must remain live throughout the lookup.
unsafe fn tuple_taken(tuple: *const Tuple, ignored: *const Conn) -> c_int {
    begin(ENTRY_TAKEN);
    // SAFETY: The caller supplies a live ignored conntrack with retained
    // network and zone pointers.
    let net = unsafe { bindings::rust_helper_nf_ct_net(ignored) };
    // SAFETY: The ignored conntrack layout retains its zone.
    let zone = unsafe { bindings::rust_helper_nf_ct_zone(ignored) };
    // SAFETY: The ignored conntrack's network and zone remain live.
    unsafe { bindings::rust_helper_nf_ct_rcu_lock() };

    loop {
        let mut hash = ptr::null_mut();
        let mut size = 0;
        // SAFETY: The caller holds an RCU read lock for the hash snapshot.
        unsafe { bindings::rust_helper_nf_ct_get_ht(&mut hash, &mut size) };
        // SAFETY: The ignored conntrack's zone remains live during the lookup.
        let reply_id = unsafe { bindings::rust_helper_nf_ct_zone_id(zone, DIR_REPLY) };
        // SAFETY: The lookup tuple, network, zone, and RCU scope are live.
        let raw = unsafe { raw_hash(tuple, reply_id, net) };
        let bucket = scale_hash(raw, size);
        // SAFETY: The RCU-held hash snapshot contains the requested bucket.
        let head = unsafe { bindings::rust_helper_nf_ct_hash_at(hash, bucket) };
        // SAFETY: The bucket head is valid under the active RCU read lock.
        let mut node = unsafe { bindings::rust_helper_nf_ct_hash_first(head) };

        // SAFETY: Each RCU list ends in a retained nulls marker.
        while !unsafe { bindings::rust_helper_nf_ct_hash_is_nulls(node) } {
            dispatch(ENTRY_TAKEN);
            // SAFETY: The non-nulls node belongs to an RCU-protected retained
            // tuple-hash chain.
            let candidate = unsafe { bindings::rust_helper_nf_ct_hash_from_node(node) };
            // SAFETY: A tuple-hash node embeds its live conntrack.
            let ct = unsafe { bindings::rust_helper_nf_ct_from_hash(candidate) };

            if !ptr::eq(ct, ignored) {
                // SAFETY: Candidate storage remains live under RCU.
                if unsafe { bindings::rust_helper_nf_ct_is_expired(ct) } {
                    // SAFETY: An expired candidate is live under RCU.
                    unsafe { gc_expired(ct) };
                // SAFETY: The candidate, lookup tuple, zone, and network remain
                // live under the active RCU read lock.
                } else if unsafe { key_equal(candidate, tuple, zone, net) } {
                    // SAFETY: The ignored conntrack is live for the lookup.
                    let ignored_original =
                        unsafe { bindings::rust_helper_nf_ct_tuple(ignored, DIR_ORIGINAL) };
                    // SAFETY: The candidate conntrack is RCU-live.
                    let candidate_original =
                        unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_ORIGINAL) };
                    // SAFETY: Both original tuples belong to live conntracks.
                    let same_original = unsafe {
                        bindings::rust_helper_nf_ct_tuple_equal(
                            ignored_original,
                            candidate_original,
                        )
                    };
                    // SAFETY: The candidate, zone, and network are live under
                    // the active lookup scope.
                    let same_zone =
                        unsafe { bindings::rust_helper_nf_ct_zone_equal(ct, zone, DIR_ORIGINAL) };
                    if !(same_original && same_zone) {
                        // SAFETY: The matched, non-identical tuple is taken.
                        unsafe { bindings::rust_helper_nf_ct_stat_add(net, STAT_FOUND, 1) };
                        // SAFETY: This balances the lookup RCU scope.
                        unsafe { bindings::rust_helper_nf_ct_rcu_unlock() };
                        complete(ENTRY_TAKEN);
                        return 1;
                    }
                }
            }

            // SAFETY: The current node is part of the live RCU-protected
            // retained chain.
            node = unsafe { bindings::rust_helper_nf_ct_hash_next(node) };
        }

        // SAFETY: The terminal node is a valid retained nulls marker.
        let nulls_value = unsafe { bindings::rust_helper_nf_ct_hash_nulls_value(node) };
        if nulls_value != bucket as c_ulong {
            // SAFETY: The network state is valid and traversal must restart.
            unsafe { bindings::rust_helper_nf_ct_stat_add(net, STAT_SEARCH_RESTART, 1) };
            retry(ENTRY_TAKEN);
            continue;
        }

        // SAFETY: This balances the lookup RCU scope.
        unsafe { bindings::rust_helper_nf_ct_rcu_unlock() };
        complete(ENTRY_TAKEN);
        return 0;
    }
}

enum ChainResult {
    Clear,
    Found(*mut TupleHash),
    TooLong,
}

/// Scans one locked tuple-hash bucket.
///
/// # Safety
///
/// The bucket head, tuple, zone, and network must remain live, and the caller
/// must hold the retained bucket locks that protect the hash base.
unsafe fn scan_chain(
    entry: u32,
    head: *mut HashHead,
    tuple: *const Tuple,
    zone: *const Zone,
    net: *const Net,
    maximum: c_uint,
    injected: Option<u32>,
) -> ChainResult {
    let mut chain_len: c_uint = 0;
    // SAFETY: The caller supplies a live bucket head under RCU or both bucket
    // locks.
    let mut node = unsafe { bindings::rust_helper_nf_ct_hash_first(head) };

    // SAFETY: Each retained RCU list ends in a nulls marker.
    while !unsafe { bindings::rust_helper_nf_ct_hash_is_nulls(node) } {
        dispatch(entry);
        // SAFETY: The non-nulls node belongs to the live retained chain.
        let candidate = unsafe { bindings::rust_helper_nf_ct_hash_from_node(node) };

        // Test injection stops at the first retained chain member. Production
        // uses the exact retained chain limit and key comparison.
        if injected.is_some() {
            return ChainResult::TooLong;
        }
        // SAFETY: The candidate, tuple, zone, and network remain live during
        // this protected chain traversal.
        if unsafe { key_equal(candidate, tuple, zone, net) } {
            return ChainResult::Found(candidate);
        }
        if chain_len > maximum {
            return ChainResult::TooLong;
        }
        chain_len += 1;
        // SAFETY: The current node belongs to the live retained chain.
        node = unsafe { bindings::rust_helper_nf_ct_hash_next(node) };
    }

    ChainResult::Clear
}

/// Checks both tuple-hash directions and inserts one conntrack.
///
/// # Safety
///
/// The caller must own a live unconfirmed conntrack with initialized tuples.
unsafe fn insert_conn(ct: *mut Conn) -> c_int {
    begin(ENTRY_INSERT);
    // SAFETY: The caller supplies an unconfirmed live conntrack with retained
    // network and zone pointers.
    let net = unsafe { bindings::rust_helper_nf_ct_net(ct) };
    // SAFETY: The conntrack layout retains its zone for the call lifetime.
    let zone = unsafe { bindings::rust_helper_nf_ct_zone(ct) };

    // SAFETY: Bottom-half exclusion protects the retained resize protocol.
    unsafe { bindings::rust_helper_nf_ct_bh_disable() };

    let (base, original_hash, reply_hash) = loop {
        // SAFETY: The resize generation is a non-object kernel primitive.
        let sequence = unsafe { bindings::rust_helper_nf_ct_generation_begin() };
        let mut base = ptr::null_mut();
        let mut size = 0;
        // SAFETY: The resize generation serializes the hash snapshot.
        unsafe { bindings::rust_helper_nf_ct_get_ht(&mut base, &mut size) };

        // SAFETY: The live conntrack tuple fields are immutable.
        let original = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_ORIGINAL) };
        // SAFETY: The live conntrack tuple fields are immutable.
        let reply = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_REPLY) };
        // SAFETY: The conntrack zone is live while bottom halves are disabled.
        let original_id = unsafe { bindings::rust_helper_nf_ct_zone_id(zone, DIR_ORIGINAL) };
        // SAFETY: The conntrack zone is live while bottom halves are disabled.
        let reply_id = unsafe { bindings::rust_helper_nf_ct_zone_id(zone, DIR_REPLY) };
        // SAFETY: The conntrack tuple, namespace, zone, and hash snapshot are
        // live under the resize-generation protocol.
        let original_hash = scale_hash(unsafe { raw_hash(original, original_id, net) }, size);
        // SAFETY: The conntrack tuple, namespace, zone, and hash snapshot are
        // live under the resize-generation protocol.
        let reply_hash = scale_hash(unsafe { raw_hash(reply, reply_id, net) }, size);

        // SAFETY: Both bucket locks and the generation snapshot are retained.
        if unsafe { bindings::rust_helper_nf_ct_double_lock(original_hash, reply_hash, sequence) } {
            retry(ENTRY_INSERT);
            continue;
        }
        break (base, original_hash, reply_hash);
    };

    let injected = forced_chain_limit();
    let maximum = match injected {
        Some(limit) => limit,
        None => chain_limit(),
    };
    // SAFETY: The unconfirmed conntrack is live under both held bucket locks.
    let original_tuple = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_ORIGINAL) };
    // SAFETY: The sequence-checked hash base is live while both locks are held.
    let original_head = unsafe { bindings::rust_helper_nf_ct_hash_at(base, original_hash) };
    // SAFETY: The original bucket, conntrack tuples, zone, and namespace are
    // live under both retained bucket locks.
    let scan = unsafe {
        scan_chain(
            ENTRY_INSERT,
            original_head,
            original_tuple,
            zone,
            net,
            maximum,
            injected,
        )
    };
    let error = match scan {
        ChainResult::Clear => {
            // SAFETY: The unconfirmed conntrack is live under both held locks.
            let reply_tuple = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_REPLY) };
            // SAFETY: The checked hash base is live while both locks are held.
            let reply_head = unsafe { bindings::rust_helper_nf_ct_hash_at(base, reply_hash) };
            // SAFETY: The reply bucket, conntrack tuples, zone, and namespace
            // are live under both retained bucket locks.
            match unsafe {
                scan_chain(
                    ENTRY_INSERT,
                    reply_head,
                    reply_tuple,
                    zone,
                    net,
                    maximum,
                    injected,
                )
            } {
                ChainResult::Clear => 0,
                ChainResult::Found(_) => EEXIST_ERROR,
                ChainResult::TooLong => {
                    if injected.is_some() {
                        count_failure();
                    }
                    // SAFETY: The network conntrack statistics are live.
                    unsafe { bindings::rust_helper_nf_ct_stat_add(net, STAT_CHAINTOOLONG, 1) };
                    ENOSPC_ERROR
                }
            }
        }
        ChainResult::Found(_) => EEXIST_ERROR,
        ChainResult::TooLong => {
            if injected.is_some() {
                count_failure();
            }
            // SAFETY: The network conntrack statistics are live.
            unsafe { bindings::rust_helper_nf_ct_stat_add(net, STAT_CHAINTOOLONG, 1) };
            ENOSPC_ERROR
        }
    };

    if error == 0 {
        // SAFETY: This publishes the reference count after prior work.
        unsafe { bindings::rust_helper_nf_ct_smp_wmb() };
        // SAFETY: Insertion owns the retained two-reference contract.
        unsafe { bindings::rust_helper_nf_ct_ref_set(ct, 2) };
        // SAFETY: The checked hash base is live while both locks are held.
        let reply_head = unsafe { bindings::rust_helper_nf_ct_hash_at(base, reply_hash) };
        // SAFETY: Both bucket locks protect publication in retained order.
        unsafe {
            bindings::rust_helper_nf_ct_hash_add_head(ct, DIR_ORIGINAL, original_head);
            bindings::rust_helper_nf_ct_hash_add_head(ct, DIR_REPLY, reply_head);
            bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
            bindings::rust_helper_nf_ct_stat_add(net, STAT_INSERT, 1);
        }
        // SAFETY: This balances the retained bottom-half exclusion.
        unsafe { bindings::rust_helper_nf_ct_bh_enable() };
        transition(ENTRY_INSERT);
        complete(ENTRY_INSERT);
        return 0;
    }

    // SAFETY: This releases both bucket locks on every rejection path.
    unsafe {
        bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
        bindings::rust_helper_nf_ct_bh_enable();
    }
    cleanup(ENTRY_INSERT);
    complete(ENTRY_INSERT);
    error
}

/// Transfers one packet reference to a matching winner.
///
/// # Safety
///
/// The packet, winner, and loser must remain live under both retained bucket
/// locks, and the packet must own one loser reference.
unsafe fn try_merge(
    skb: *mut Skb,
    winner: *mut Conn,
    loser: *mut Conn,
    ctinfo: CtInfo,
    net: *mut Net,
) -> c_int {
    // SAFETY: The caller holds both hash locks and supplies live winner and loser
    // conntracks.
    let matches = unsafe {
        bindings::rust_helper_nf_ct_match(winner, loser)
            || bindings::rust_helper_nf_ct_match_reverse(winner, loser)
    };
    if !matches {
        return NF_DROP;
    }

    // Acquire the winner before transferring the packet reference.
    // SAFETY: The caller holds both hash locks and the winner reference.
    unsafe { bindings::rust_helper_nf_ct_ref_inc(winner) };
    // SAFETY: Accounting merges only retained accounting extensions.
    unsafe { bindings::rust_helper_nf_ct_acct_merge(winner, ctinfo, loser) };
    // This releases the unconfirmed loser reference.
    // SAFETY: The packet owns one loser reference and remains live.
    unsafe { bindings::rust_helper_nf_ct_skb_reset(skb) };
    // SAFETY: The winner now owns the transferred packet reference.
    unsafe { bindings::rust_helper_nf_ct_skb_set(skb, winner, ctinfo) };
    // SAFETY: The network conntrack statistics are live.
    unsafe { bindings::rust_helper_nf_ct_stat_add(net, STAT_CLASH_RESOLVE, 1) };
    NF_ACCEPT
}

/// Drops a conflicting packet and records retained drop counters.
///
/// # Safety
///
/// The caller must supply a live network namespace with initialized
/// conntrack statistics.
unsafe fn clash_drop(net: *mut Net) -> c_int {
    // SAFETY: The network conntrack statistics are live.
    unsafe {
        bindings::rust_helper_nf_ct_stat_add(net, STAT_DROP, 1);
        bindings::rust_helper_nf_ct_stat_add(net, STAT_INSERT_FAILED, 1);
    }
    NF_DROP
}

/// Resolves one confirmed-entry clash under both hash locks.
///
/// # Safety
///
/// The packet, winner hash, and reply bucket head must remain live while both
/// retained bucket locks are held. The packet must own one loser reference.
unsafe fn resolve_clash(
    skb: *mut Skb,
    winner_hash: *mut TupleHash,
    reply_head: *mut HashHead,
) -> c_int {
    let mut ctinfo: CtInfo = 0;
    // SAFETY: The packet remains live while both retained locks are held.
    let loser = unsafe { bindings::rust_helper_nf_ct_skb_get(skb, &mut ctinfo) };
    // SAFETY: The packet-owned loser is live while both hash locks are held.
    let net = unsafe { bindings::rust_helper_nf_ct_net(loser) };
    // SAFETY: The found winner hash belongs to a live conntrack while both
    // hash locks are held.
    let winner = unsafe { bindings::rust_helper_nf_ct_from_hash(winner_hash) };
    // SAFETY: The live winner carries the retained clash status bits.
    let allow_clash = unsafe { bindings::rust_helper_nf_ct_allow_clash(winner) };
    if !allow_clash {
        // SAFETY: The live loser retains its network namespace statistics.
        return unsafe { clash_drop(net) };
    }

    // SAFETY: The winner and loser are live under both retained locks.
    let merged = unsafe { try_merge(skb, winner, loser, ctinfo, net) };
    if merged == NF_ACCEPT {
        transition(ENTRY_CONFIRM);
        return NF_ACCEPT;
    }

    // SAFETY: The live unconfirmed loser retains its zone.
    let zone = unsafe { bindings::rust_helper_nf_ct_zone(loser) };
    // SAFETY: The live loser's reply tuple is immutable.
    let reply_tuple = unsafe { bindings::rust_helper_nf_ct_tuple(loser, DIR_REPLY) };
    // SAFETY: The reply bucket head is live under both held hash locks.
    let mut node = unsafe { bindings::rust_helper_nf_ct_hash_first(reply_head) };

    // SAFETY: Each reply bucket ends in a retained nulls marker.
    while !unsafe { bindings::rust_helper_nf_ct_hash_is_nulls(node) } {
        // SAFETY: The non-nulls node belongs to the live locked reply bucket.
        let candidate = unsafe { bindings::rust_helper_nf_ct_hash_from_node(node) };
        // SAFETY: The candidate, reply tuple, zone, namespace, and locked
        // bucket remain live during clash resolution.
        if unsafe { key_equal(candidate, reply_tuple, zone, net) } {
            // SAFETY: The candidate tuple-hash node embeds a live conntrack.
            let candidate_ct = unsafe { bindings::rust_helper_nf_ct_from_hash(candidate) };
            // SAFETY: Both candidate and loser conntracks remain live while
            // both reply-bucket locks are held.
            let ret = unsafe { try_merge(skb, candidate_ct, loser, ctinfo, net) };
            if ret == NF_ACCEPT {
                transition(ENTRY_CONFIRM);
                return ret;
            }
            // SAFETY: The live loser retains its network namespace statistics.
            return unsafe { clash_drop(net) };
        }
        // SAFETY: The current node belongs to the live locked reply bucket.
        node = unsafe { bindings::rust_helper_nf_ct_hash_next(node) };
    }

    // No reply-direction clash exists. Retain the loser for reply traffic
    // only, with a fixed one-second timeout and the NAT-clash marker.
    // SAFETY: The kernel timestamp primitive has no object precondition.
    let now = unsafe { bindings::rust_helper_nf_ct_time_stamp() };
    // SAFETY: The kernel HZ primitive has no object precondition.
    let hz = unsafe { bindings::rust_helper_nf_ct_hz() };
    // SAFETY: The loser remains unconfirmed and owned by this resolver.
    unsafe {
        bindings::rust_helper_nf_ct_timeout_set(loser, now.wrapping_add(hz));
        bindings::rust_helper_nf_ct_or_status_bits(loser, STATUS_FIXED_TIMEOUT | STATUS_NAT_CLASH);
        bindings::rust_helper_nf_ct_ref_inc(loser);
        bindings::rust_helper_nf_ct_tstamp_start(loser);
        bindings::rust_helper_nf_ct_hash_add_fake(loser, DIR_ORIGINAL);
        bindings::rust_helper_nf_ct_hash_add_head(loser, DIR_REPLY, reply_head);
        bindings::rust_helper_nf_ct_mb_before_atomic();
        bindings::rust_helper_nf_ct_test_and_set_status_bit(loser, STATUS_CONFIRMED_BIT);
        bindings::rust_helper_nf_ct_stat_add(net, STAT_CLASH_RESOLVE, 1);
    }
    transition(ENTRY_CONFIRM);
    NF_ACCEPT
}

fn warn_confirmed() {
    #[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
    if SUPPRESS_WARN.load(Ordering::Acquire) {
        return;
    }

    // SAFETY: The helper emits one retained warning.
    unsafe { bindings::rust_helper_nf_ct_warn_confirmed() };
}

/// Confirms the conntrack carried by one live packet.
///
/// # Safety
///
/// The packet must remain live and own one reference to its unconfirmed
/// conntrack while this operation runs.
unsafe fn confirm_packet(skb: *mut Skb) -> c_int {
    begin(ENTRY_CONFIRM);
    let mut ctinfo: CtInfo = 0;
    // SAFETY: The caller supplies a live packet with its retained info mask.
    let ct = unsafe { bindings::rust_helper_nf_ct_skb_get(skb, &mut ctinfo) };
    // SAFETY: `ctinfo` is an opaque enum returned for this live packet.
    let direction = unsafe { bindings::rust_helper_nf_ct_ctinfo_dir(ctinfo) };
    if direction != DIR_ORIGINAL {
        complete(ENTRY_CONFIRM);
        return NF_ACCEPT;
    }

    // SAFETY: The packet-owned conntrack is live until this operation
    // completes.
    let net = unsafe { bindings::rust_helper_nf_ct_net(ct) };
    // SAFETY: The packet-owned conntrack retains its zone.
    let zone = unsafe { bindings::rust_helper_nf_ct_zone(ct) };
    // SAFETY: Bottom-half exclusion protects hash locking and resize waits.
    unsafe { bindings::rust_helper_nf_ct_bh_disable() };

    let (base, original_hash, reply_hash) = loop {
        // SAFETY: The resize generation is a non-object kernel primitive.
        let sequence = unsafe { bindings::rust_helper_nf_ct_generation_begin() };
        let mut base = ptr::null_mut();
        let mut size = 0;
        // SAFETY: The generation and resize protocol order this snapshot.
        unsafe { bindings::rust_helper_nf_ct_get_ht(&mut base, &mut size) };

        // SAFETY: The unconfirmed conntrack retains its saved raw hash until
        // publication.
        let saved = unsafe { bindings::rust_helper_nf_ct_saved_raw_hash(ct) };
        let original_hash = scale_hash(saved, size);
        // SAFETY: The live conntrack's reply tuple is immutable.
        let reply_tuple = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_REPLY) };
        // SAFETY: The live conntrack zone is retained during confirmation.
        let reply_id = unsafe { bindings::rust_helper_nf_ct_zone_id(zone, DIR_REPLY) };
        // SAFETY: The conntrack, network, zone, and hash snapshot remain live
        // under bottom-half exclusion and the resize-generation protocol.
        let reply_hash = scale_hash(unsafe { raw_hash(reply_tuple, reply_id, net) }, size);

        // SAFETY: Both retained bucket locks and the snapshot are valid.
        if unsafe { bindings::rust_helper_nf_ct_double_lock(original_hash, reply_hash, sequence) } {
            retry(ENTRY_CONFIRM);
            continue;
        }
        break (base, original_hash, reply_hash);
    };

    // SAFETY: The object remains live under both retained locks and caller ref.
    if unsafe { bindings::rust_helper_nf_ct_is_confirmed(ct) } {
        warn_confirmed();
        // SAFETY: This releases both retained bucket locks.
        unsafe {
            bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
            bindings::rust_helper_nf_ct_bh_enable();
        }
        cleanup(ENTRY_CONFIRM);
        complete(ENTRY_CONFIRM);
        return NF_DROP;
    }

    // SAFETY: Dying state is an atomic retained status transition.
    if unsafe { bindings::rust_helper_nf_ct_is_dying(ct) } {
        // SAFETY: The conntrack network statistics are live.
        unsafe {
            bindings::rust_helper_nf_ct_stat_add(net, STAT_INSERT_FAILED, 1);
            bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
            bindings::rust_helper_nf_ct_bh_enable();
        }
        cleanup(ENTRY_CONFIRM);
        complete(ENTRY_CONFIRM);
        return NF_DROP;
    }

    let injected = forced_chain_limit();
    let maximum = match injected {
        Some(limit) => limit,
        None => chain_limit(),
    };
    // SAFETY: The packet-owned conntrack is live under both held hash locks.
    let original_tuple = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_ORIGINAL) };
    // SAFETY: The checked hash base and original bucket are live while both
    // bucket locks are held.
    let original_head = unsafe { bindings::rust_helper_nf_ct_hash_at(base, original_hash) };
    // SAFETY: The original bucket, conntrack tuples, zone, namespace, and
    // locked hash snapshot remain live during the scan.
    let original_scan = unsafe {
        scan_chain(
            ENTRY_CONFIRM,
            original_head,
            original_tuple,
            zone,
            net,
            maximum,
            injected,
        )
    };

    let clash = match original_scan {
        ChainResult::Clear => {
            // SAFETY: The packet-owned conntrack's reply tuple is immutable.
            let reply_tuple = unsafe { bindings::rust_helper_nf_ct_tuple(ct, DIR_REPLY) };
            // SAFETY: The hash base and reply bucket are live while both bucket
            // locks are held.
            let reply_head = unsafe { bindings::rust_helper_nf_ct_hash_at(base, reply_hash) };
            // SAFETY: The reply bucket, conntrack tuples, zone, namespace, and
            // locked hash snapshot remain live during the scan.
            match unsafe {
                scan_chain(
                    ENTRY_CONFIRM,
                    reply_head,
                    reply_tuple,
                    zone,
                    net,
                    maximum,
                    injected,
                )
            } {
                ChainResult::Clear => None,
                ChainResult::Found(hash) => Some((hash, reply_head)),
                ChainResult::TooLong => {
                    if injected.is_some() {
                        count_failure();
                    }
                    // SAFETY: Chain exhaustion rejects without publication.
                    unsafe {
                        bindings::rust_helper_nf_ct_stat_add(net, STAT_CHAINTOOLONG, 1);
                        bindings::rust_helper_nf_ct_stat_add(net, STAT_INSERT_FAILED, 1);
                        bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
                        bindings::rust_helper_nf_ct_bh_enable();
                    }
                    cleanup(ENTRY_CONFIRM);
                    complete(ENTRY_CONFIRM);
                    return NF_DROP;
                }
            }
        }
        ChainResult::Found(hash) => {
            // SAFETY: The hash base and reply bucket are live under both locks.
            let reply_head = unsafe { bindings::rust_helper_nf_ct_hash_at(base, reply_hash) };
            Some((hash, reply_head))
        }
        ChainResult::TooLong => {
            if injected.is_some() {
                count_failure();
            }
            // SAFETY: Chain exhaustion rejects without publication.
            unsafe {
                bindings::rust_helper_nf_ct_stat_add(net, STAT_CHAINTOOLONG, 1);
                bindings::rust_helper_nf_ct_stat_add(net, STAT_INSERT_FAILED, 1);
                bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
                bindings::rust_helper_nf_ct_bh_enable();
            }
            cleanup(ENTRY_CONFIRM);
            complete(ENTRY_CONFIRM);
            return NF_DROP;
        }
    };

    if let Some((winner_hash, reply_head)) = clash {
        // Resolution runs with both retained locks held because it may publish
        // a reply-only loser entry or transfer the packet reference.
        // SAFETY: The packet, winner hash, reply bucket, hash locks, and
        // conntracks remain live for clash resolution.
        let result = unsafe { resolve_clash(skb, winner_hash, reply_head) };
        // SAFETY: This releases both retained bucket locks.
        unsafe {
            bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
            bindings::rust_helper_nf_ct_bh_enable();
        }
        if result != NF_ACCEPT {
            cleanup(ENTRY_CONFIRM);
        }
        complete(ENTRY_CONFIRM);
        return result;
    }

    // Confirmation publishes timeout, reference, hash nodes, and status in
    // the retained observer-safe order.
    // SAFETY: The kernel timestamp primitive has no object precondition.
    let now = unsafe { bindings::rust_helper_nf_ct_time_stamp() };
    // SAFETY: The live conntrack owns an initialized timeout field.
    let timeout = unsafe { bindings::rust_helper_nf_ct_timeout_get(ct) };
    // SAFETY: Both bucket locks protect the conntrack publication.
    unsafe {
        bindings::rust_helper_nf_ct_timeout_set(ct, timeout.wrapping_add(now));
        bindings::rust_helper_nf_ct_ref_inc(ct);
        bindings::rust_helper_nf_ct_tstamp_start(ct);
    }
    // SAFETY: The hash base and reply bucket are live while both bucket locks
    // are held.
    let reply_head = unsafe { bindings::rust_helper_nf_ct_hash_at(base, reply_hash) };
    // SAFETY: Publication happens only after timeout and reference setup.
    unsafe {
        bindings::rust_helper_nf_ct_hash_add_head(ct, DIR_ORIGINAL, original_head);
        bindings::rust_helper_nf_ct_hash_add_head(ct, DIR_REPLY, reply_head);
        bindings::rust_helper_nf_ct_mb_before_atomic();
        bindings::rust_helper_nf_ct_test_and_set_status_bit(ct, STATUS_CONFIRMED_BIT);
        bindings::rust_helper_nf_ct_double_unlock(original_hash, reply_hash);
    }
    // SAFETY: This balances the retained bottom-half exclusion.
    unsafe { bindings::rust_helper_nf_ct_bh_enable() };

    // SAFETY: Helper and master ownership are stable after publication.
    if unsafe { bindings::rust_helper_nf_ct_has_helper(ct) } {
        // SAFETY: The confirmed conntrack can cache a helper event.
        unsafe { bindings::rust_helper_nf_ct_event_cache_helper(ct) };
    }
    // SAFETY: The confirmed live conntrack has stable master ownership.
    let related = unsafe { bindings::rust_helper_nf_ct_has_master(ct) };
    // SAFETY: The confirmed conntrack can cache its creation event.
    unsafe { bindings::rust_helper_nf_ct_event_cache_new(ct, related) };
    transition(ENTRY_CONFIRM);
    complete(ENTRY_CONFIRM);
    NF_ACCEPT
}

/// Finds a live tuple and acquires one reference for the returned entry.
///
/// # Safety
///
/// All arguments must refer to live conntrack data. The caller must release
/// the returned reference with `nf_ct_put()`.
#[export]
unsafe extern "C" fn nf_conntrack_find_get(
    net: *mut Net,
    zone: *const Zone,
    tuple: *const Tuple,
) -> *mut TupleHash {
    // SAFETY: The caller supplied the retained lookup contract.
    unsafe { lookup(net, zone, tuple) }
}

/// Tests whether another live connection owns a tuple.
///
/// # Safety
///
/// The tuple and ignored conntrack must remain live throughout the lookup.
#[export]
unsafe extern "C" fn nf_conntrack_tuple_taken(tuple: *const Tuple, ignored: *const Conn) -> c_int {
    // SAFETY: The caller supplied the retained tuple and conntrack contract.
    unsafe { tuple_taken(tuple, ignored) }
}

/// Checks both hash directions before inserting one conntrack.
///
/// # Safety
///
/// The conntrack must be live, unconfirmed, and owned by the caller.
#[export]
unsafe extern "C" fn nf_conntrack_hash_check_insert(ct: *mut Conn) -> c_int {
    // SAFETY: The caller supplied an unconfirmed live conntrack.
    unsafe { insert_conn(ct) }
}

/// Confirms a new conntrack carried by one packet.
///
/// # Safety
///
/// The packet must own one reference to an unconfirmed conntrack.
#[export]
unsafe extern "C" fn __nf_conntrack_confirm(skb: *mut Skb) -> c_int {
    // SAFETY: The caller supplied a live packet and conntrack reference.
    unsafe { confirm_packet(skb) }
}

/// Deletes a conntrack and transfers one caller reference to final release.
///
/// # Safety
///
/// The caller must own one live conntrack reference for this delete.
#[export]
unsafe extern "C" fn nf_ct_delete(ct: *mut Conn, portid: u32, report: c_int) -> bool {
    // SAFETY: The caller supplied the retained delete ownership contract.
    unsafe { delete_conn(ct, portid, report) }
}

/// Accounts one packet and kills its conntrack.
///
/// # Safety
///
/// The conntrack and packet must remain live and the caller must own one
/// conntrack reference for destruction.
#[export]
unsafe extern "C" fn nf_ct_kill_acct(ct: *mut Conn, ctinfo: CtInfo, skb: *const Skb) -> bool {
    begin(ENTRY_KILL);
    // SAFETY: The caller supplies a valid retained conntrack-info value.
    let direction = unsafe { bindings::rust_helper_nf_ct_ctinfo_dir(ctinfo) };
    // SAFETY: The caller supplies a live packet to the kill entry.
    let bytes = unsafe { bindings::rust_helper_nf_ct_skb_len(skb) };
    // SAFETY: Both objects are live and accounting uses retained extensions.
    unsafe { bindings::rust_helper_nf_ct_acct_update(ct, direction, bytes) };
    // SAFETY: The caller supplied one reference for final deletion.
    let result = unsafe { delete_conn(ct, 0, 0) };
    complete(ENTRY_KILL);
    result
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Resets netfilter connection-tracking observation and injection state.
#[export]
extern "C" fn rust_nf_ct_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURES.store(0, Ordering::Relaxed);
    FORCE_CHAIN_LIMIT.store(FORCE_NONE, Ordering::Relaxed);
    FORCE_DELETE_FAILURE.store(false, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    SUPPRESS_WARN.store(false, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Selects task-isolated or global conntrack observation.
#[export]
extern "C" fn rust_nf_ct_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Enables or disables conntrack capture in the current task.
#[export]
extern "C" fn rust_nf_ct_test_capture(active: bool) {
    if active {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    }
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Suppresses the retained already-confirmed warning during a focused test.
#[export]
extern "C" fn rust_nf_ct_test_suppress_warn(active: bool) {
    SUPPRESS_WARN.store(active, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Forces the next chain scan to reject with an injected limit.
#[export]
extern "C" fn rust_nf_ct_test_force_chain_limit(limit: c_uint) {
    FORCE_CHAIN_LIMIT.store(limit, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Forces the next delete notification transition to fail.
#[export]
extern "C" fn rust_nf_ct_test_force_delete_failure(active: bool) {
    FORCE_DELETE_FAILURE.store(active, Ordering::Release);
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Returns the number of injected failure transitions.
#[export]
extern "C" fn rust_nf_ct_test_failure_count() -> c_uint {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Returns one entry and stage observation count.
#[export]
extern "C" fn rust_nf_ct_test_count(entry: c_uint, stage: c_uint) -> c_uint {
    let entry = entry as usize;
    let stage = stage as usize;
    if entry == 0 || entry > ENTRY_COUNT || stage >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry - 1) * STAGE_COUNT + stage].load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Returns the number of recorded conntrack trace events.
#[export]
extern "C" fn rust_nf_ct_test_trace_count() -> c_uint {
    TRACE_LEN.load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETFILTER_CONNTRACK_STATE_KUNIT_TEST)]
/// Returns one recorded conntrack trace event.
#[export]
extern "C" fn rust_nf_ct_test_trace_at(index: c_uint) -> c_uint {
    let index = index as usize;
    if index >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index].load(Ordering::Relaxed)
}
