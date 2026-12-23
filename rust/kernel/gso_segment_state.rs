// SPDX-License-Identifier: GPL-2.0-only

//! Native GSO dispatch, validation, segment-list conversion, and planning.
//!
//! Rust owns protocol selection, validation, feature admission, partial-segment
//! planning, fragment composition, accounting order, rollback, and completion.
//!
//! C retains packet and shared-info layouts, fragment storage, allocation and
//! release, packet copy, checksum, linearization, and protocol callback ABI.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::ptr;
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type Features = bindings::netdev_features_t;
type Gfp = bindings::gfp_t;
type SharedInfo = bindings::skb_shared_info;
type Skb = bindings::sk_buff;

const fn feature(bit: u32) -> Features {
    1 << bit
}

const F_SG: Features = feature(bindings::NETIF_F_SG_BIT);
const F_GSO_PARTIAL: Features = feature(bindings::NETIF_F_GSO_PARTIAL_BIT);
const F_GSO_ROBUST: Features = feature(bindings::NETIF_F_GSO_ROBUST_BIT);

const GSO_BY_FRAGS_VALUE: u32 = bindings::GSO_BY_FRAGS;
const GSO_MAX_SEGS_VALUE: u32 = bindings::GSO_MAX_SEGS;
const MAX_SKB_FRAGS_VALUE: u32 = bindings::MAX_SKB_FRAGS;
const SCTP_HEADER_LEN: u32 = 12;
const UDP_HEADER_LEN: u32 = 8;

const SKB_GSO_TCPV4_VALUE: u32 = bindings::SKB_GSO_TCPV4 as u32;
const SKB_GSO_TCPV6_VALUE: u32 = bindings::SKB_GSO_TCPV6 as u32;
const SKB_GSO_DODGY_VALUE: u32 = bindings::SKB_GSO_DODGY as u32;
const SKB_GSO_UDP_L4_VALUE: u32 = bindings::SKB_GSO_UDP_L4 as u32;
const SKB_GSO_PARTIAL_VALUE: u32 = bindings::SKB_GSO_PARTIAL as u32;
const SKB_GSO_FRAGLIST_VALUE: u32 = bindings::SKB_GSO_FRAGLIST as u32;

const SKBFL_SHARED_FRAG_VALUE: u8 = bindings::SKBFL_SHARED_FRAG as u8;

const CHECKSUM_NONE_VALUE: c_int = bindings::CHECKSUM_NONE as c_int;
const CHECKSUM_PARTIAL_VALUE: c_int = bindings::CHECKSUM_PARTIAL as c_int;
const CHECKSUM_UNNECESSARY_VALUE: c_int = bindings::CHECKSUM_UNNECESSARY as c_int;

const EINVAL_ERROR: c_int = -(bindings::EINVAL as c_int);
const ENOMEM_ERROR: c_int = -(bindings::ENOMEM as c_int);
const EPROTONOSUPPORT_ERROR: c_int = -(bindings::EPROTONOSUPPORT as c_int);

const GFP_ATOMIC_VALUE: Gfp = bindings::GFP_ATOMIC;

const ENTRY_ETH: u32 = bindings::RUST_GSO_TEST_ENTRY_ETH;
const ENTRY_MAC: u32 = bindings::RUST_GSO_TEST_ENTRY_MAC;
const ENTRY_SEGMENT: u32 = bindings::RUST_GSO_TEST_ENTRY_SEGMENT;
const ENTRY_NETWORK_LEN: u32 = bindings::RUST_GSO_TEST_ENTRY_NETWORK_LEN;
const ENTRY_MAC_LEN: u32 = bindings::RUST_GSO_TEST_ENTRY_MAC_LEN;
const ENTRY_SEGMENT_LIST: u32 = bindings::RUST_GSO_TEST_ENTRY_SEGMENT_LIST;
const ENTRY_PLAN: u32 = bindings::RUST_GSO_TEST_ENTRY_PLAN;

const STAGE_ENTRY: u32 = bindings::RUST_GSO_TEST_STAGE_ENTRY;
const STAGE_PLAN: u32 = bindings::RUST_GSO_TEST_STAGE_PLAN;
const STAGE_CREATE: u32 = bindings::RUST_GSO_TEST_STAGE_CREATE;
const STAGE_COMPLETE: u32 = bindings::RUST_GSO_TEST_STAGE_COMPLETE;

const POINT_ENTRY: u32 = bindings::RUST_GSO_TEST_POINT_ENTRY;
const POINT_PLAN: u32 = bindings::RUST_GSO_TEST_POINT_PLAN;
const POINT_CREATE: u32 = bindings::RUST_GSO_TEST_POINT_CREATE;
const POINT_COMMIT: u32 = bindings::RUST_GSO_TEST_POINT_COMMIT;

const TRACE_ENTRY: u32 = bindings::RUST_GSO_TEST_TRACE_ENTRY;
const TRACE_PLAN: u32 = bindings::RUST_GSO_TEST_TRACE_PLAN;
const TRACE_CREATE: u32 = bindings::RUST_GSO_TEST_TRACE_CREATE;
const TRACE_COMMIT: u32 = bindings::RUST_GSO_TEST_TRACE_COMMIT;

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_GSO_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_GSO_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
const POINT_COUNT: usize = bindings::RUST_GSO_TEST_POINT_COUNT as usize;

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static FAIL_POINT: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: get_current() returns the current task without taking a reference.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
fn fail_point(entry: u32, point: u32) -> bool {
    if !capture_matches()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry
        || FAIL_POINT
            .compare_exchange(point, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST))]
fn fail_point(_entry: u32, _point: u32) -> bool {
    false
}

fn begin(entry: u32) -> bool {
    record(entry, STAGE_ENTRY);
    trace(TRACE_ENTRY);
    !fail_point(entry, POINT_ENTRY)
}

fn plan_stage(entry: u32) -> bool {
    record(entry, STAGE_PLAN);
    trace(TRACE_PLAN);
    !fail_point(entry, POINT_PLAN)
}

fn create_stage(entry: u32) -> bool {
    record(entry, STAGE_CREATE);
    trace(TRACE_CREATE);
    !fail_point(entry, POINT_CREATE)
}

fn commit_stage(entry: u32) -> bool {
    trace(TRACE_COMMIT);
    !fail_point(entry, POINT_COMMIT)
}

fn complete_stage(entry: u32) {
    record(entry, STAGE_COMPLETE);
}

unsafe fn shinfo(skb: *const Skb) -> *mut SharedInfo {
    // SAFETY: The caller supplies a live packet and the helper computes its
    // shared-info location from the retained packet layout.
    unsafe { bindings::rust_helper_gso_shinfo(skb) }
}

unsafe fn error(error: c_int) -> *mut Skb {
    // SAFETY: The helper constructs the standard kernel error pointer.
    unsafe { bindings::rust_helper_gso_error(error) }
}

unsafe fn is_error(pointer: *const Skb) -> bool {
    // SAFETY: The helper compares the pointer with the kernel error bounds.
    unsafe { bindings::rust_helper_gso_is_error(pointer.cast()) }
}

fn needs_check(skb: *const Skb, tx_path: bool) -> bool {
    // SAFETY: The caller supplies a live packet with a valid checksum state.
    let ip_summed = unsafe { bindings::rust_helper_gso_skb_ip_summed(skb) };
    if tx_path {
        ip_summed != CHECKSUM_PARTIAL_VALUE && ip_summed != CHECKSUM_UNNECESSARY_VALUE
    } else {
        ip_summed == CHECKSUM_NONE_VALUE
    }
}

unsafe fn transport_seglen(skb: *const Skb) -> u32 {
    // SAFETY: The caller supplies a live packet with a valid shared info.
    let info = unsafe { shinfo(skb) };
    let mut thlen = 0u32;

    // SAFETY: The packet and its shared info remain live during the read.
    let encapsulation = unsafe { bindings::rust_helper_gso_skb_encapsulation(skb) };
    // SAFETY: The packet and its shared info remain live during the read.
    let gso_type = unsafe { (*info).gso_type };
    if encapsulation {
        // SAFETY: Header offsets belong to the live packet.
        let outer = unsafe { bindings::rust_helper_gso_transport_header_offset(skb) };
        // SAFETY: Header offsets belong to the live packet.
        let inner = unsafe { bindings::rust_helper_gso_inner_transport_header_offset(skb) };
        thlen = inner.wrapping_sub(outer);
        if gso_type & (SKB_GSO_TCPV4_VALUE | SKB_GSO_TCPV6_VALUE) != 0 {
            // SAFETY: The inner TCP header belongs to the live packet.
            thlen =
                thlen.wrapping_add(unsafe { bindings::rust_helper_gso_inner_tcp_header_len(skb) });
        }
    } else if gso_type & (SKB_GSO_TCPV4_VALUE | SKB_GSO_TCPV6_VALUE) != 0 {
        // SAFETY: The TCP header belongs to the live packet.
        thlen = unsafe { bindings::rust_helper_gso_tcp_header_len(skb) };
    } else if unsafe { bindings::rust_helper_gso_skb_is_sctp(skb) } {
        thlen = SCTP_HEADER_LEN;
    } else if gso_type & SKB_GSO_UDP_L4_VALUE != 0 {
        thlen = UDP_HEADER_LEN;
    }

    // SAFETY: The shared info remains live during the read.
    thlen.wrapping_add(u32::from(unsafe { (*info).gso_size }))
}

unsafe fn network_seglen(skb: *const Skb) -> u32 {
    // SAFETY: Header offsets belong to the live packet.
    let transport = unsafe { bindings::rust_helper_gso_transport_header_offset(skb) };
    // SAFETY: Header offsets belong to the live packet.
    let network = unsafe { bindings::rust_helper_gso_network_header_offset(skb) };
    // SAFETY: The caller supplies a live packet.
    transport
        .wrapping_sub(network)
        .wrapping_add(unsafe { transport_seglen(skb) })
}

unsafe fn mac_seglen(skb: *const Skb) -> u32 {
    // SAFETY: Header offsets belong to the live packet.
    let transport = unsafe { bindings::rust_helper_gso_transport_header_offset(skb) };
    // SAFETY: Header offsets belong to the live packet.
    let mac = unsafe { bindings::rust_helper_gso_mac_header_offset(skb) };
    // SAFETY: The caller supplies a live packet.
    transport
        .wrapping_sub(mac)
        .wrapping_add(unsafe { transport_seglen(skb) })
}

unsafe fn size_check(skb: *const Skb, mut seg_len: u32, max_len: u32) -> bool {
    // SAFETY: The caller supplies a live packet whose shared info is valid.
    let info = unsafe { shinfo(skb) };
    // SAFETY: The shared info remains live during the read.
    if u32::from(unsafe { (*info).gso_size }) != GSO_BY_FRAGS_VALUE {
        return seg_len <= max_len;
    }

    seg_len = seg_len.wrapping_sub(GSO_BY_FRAGS_VALUE);
    // SAFETY: The fragment list belongs to the live packet.
    let mut iter = unsafe { (*info).frag_list };
    while !iter.is_null() {
        // SAFETY: The fragment list member remains live during traversal.
        let headlen = unsafe { bindings::rust_helper_gso_skb_headlen(iter) };
        if seg_len.wrapping_add(headlen) > max_len {
            return false;
        }
        // SAFETY: The fragment list member remains live during traversal.
        iter = unsafe { bindings::rust_helper_gso_skb_next(iter) };
    }
    true
}

/// Dispatches Ethernet-protocol GSO segmentation through a registered offload.
///
/// # Safety
///
/// `skb` must be live and caller-owned for the duration of the call.
#[export]
unsafe extern "C" fn skb_eth_gso_segment(
    skb: *mut Skb,
    features: Features,
    protocol: u16,
) -> *mut Skb {
    if !begin(ENTRY_ETH) || !plan_stage(ENTRY_ETH) {
        // SAFETY: The helper constructs the standard kernel error pointer.
        return unsafe { error(EPROTONOSUPPORT_ERROR) };
    }

    // SAFETY: The offload list and packet stay live during the RCU section.
    unsafe {
        bindings::rust_helper_gso_rcu_read_lock();
        let mut offload = bindings::rust_helper_gso_offload_first();
        let mut result = error(EPROTONOSUPPORT_ERROR);
        while !offload.is_null() {
            let kind = bindings::rust_helper_gso_offload_type(offload);
            if kind == protocol && bindings::rust_helper_gso_offload_has_gso(offload) {
                if !create_stage(ENTRY_ETH) {
                    bindings::rust_helper_gso_rcu_read_unlock();
                    return error(ENOMEM_ERROR);
                }
                result = bindings::rust_helper_gso_offload_call(offload, skb, features);
                break;
            }
            offload = bindings::rust_helper_gso_offload_next(offload);
        }
        bindings::rust_helper_gso_rcu_read_unlock();
        complete_stage(ENTRY_ETH);
        result
    }
}

/// Dispatches MAC-layer GSO segmentation through a registered offload.
///
/// # Safety
///
/// `skb` must be live and caller-owned for the duration of the call.
#[export]
unsafe extern "C" fn skb_mac_gso_segment(skb: *mut Skb, features: Features) -> *mut Skb {
    if !begin(ENTRY_MAC) || !plan_stage(ENTRY_MAC) {
        // SAFETY: The helper constructs the standard kernel error pointer.
        return unsafe { error(EPROTONOSUPPORT_ERROR) };
    }

    // SAFETY: The caller supplies a live packet with a valid MAC header.
    let mut vlan_depth = c_int::from(unsafe { (*skb).mac_len });
    // SAFETY: The packet stays live while its network protocol is resolved.
    let protocol =
        unsafe { bindings::rust_helper_gso_network_protocol(skb, ptr::addr_of_mut!(vlan_depth)) };
    if protocol == 0 {
        // SAFETY: The helper constructs the standard kernel error pointer.
        return unsafe { error(EINVAL_ERROR) };
    }

    // SAFETY: The packet keeps one ownership reference for this entry.
    unsafe {
        bindings::rust_helper_gso_skb_pull(skb, vlan_depth as c_uint);
        bindings::rust_helper_gso_rcu_read_lock();
        let mut offload = bindings::rust_helper_gso_offload_first();
        let mut result = error(EPROTONOSUPPORT_ERROR);
        while !offload.is_null() {
            let kind = bindings::rust_helper_gso_offload_type(offload);
            if kind == protocol && bindings::rust_helper_gso_offload_has_gso(offload) {
                if !create_stage(ENTRY_MAC) {
                    bindings::rust_helper_gso_rcu_read_unlock();
                    bindings::rust_helper_gso_skb_restore_mac(skb);
                    return error(ENOMEM_ERROR);
                }
                result = bindings::rust_helper_gso_offload_call(offload, skb, features);
                break;
            }
            offload = bindings::rust_helper_gso_offload_next(offload);
        }
        bindings::rust_helper_gso_rcu_read_unlock();
        bindings::rust_helper_gso_skb_restore_mac(skb);
        complete_stage(ENTRY_MAC);
        result
    }
}

/// Performs complete GSO validation and invokes MAC-layer segmentation.
///
/// # Safety
///
/// `skb` must be live and caller-owned for the duration of the call.
#[export]
unsafe extern "C" fn __skb_gso_segment(
    skb: *mut Skb,
    mut features: Features,
    tx_path: bool,
) -> *mut Skb {
    if !begin(ENTRY_SEGMENT) || !plan_stage(ENTRY_SEGMENT) {
        // SAFETY: The helper constructs the standard kernel error pointer.
        return unsafe { error(ENOMEM_ERROR) };
    }

    if needs_check(skb, tx_path) {
        // SAFETY: The packet supplies a live header that can be copied.
        let error_code = unsafe { bindings::rust_helper_gso_skb_cow_head(skb, 0) };
        if error_code < 0 {
            // SAFETY: The helper constructs the standard kernel error pointer.
            return unsafe { error(error_code) };
        }
    }

    if features & F_GSO_PARTIAL != 0 {
        let mut partial = F_GSO_ROBUST;
        // SAFETY: The caller supplies a live packet and device.
        let dev = unsafe { bindings::rust_helper_gso_skb_dev(skb) };
        // SAFETY: The device retains its feature state during this call.
        partial |= unsafe { bindings::rust_helper_gso_dev_features(dev) }
            & unsafe { bindings::rust_helper_gso_dev_partial_features(dev) };
        // SAFETY: The packet remains live for the feature admission check.
        if !unsafe { bindings::rust_helper_gso_skb_gso_ok(skb, features | partial) } {
            features &= !F_GSO_PARTIAL;
        }
    }

    // SAFETY: The helper validates the callback layout and initializes it.
    unsafe {
        bindings::rust_helper_gso_cb_reset(skb);
        bindings::rust_helper_gso_reset_mac_header(skb);
        bindings::rust_helper_gso_reset_mac_len(skb);
    }

    // SAFETY: The packet is live and the direct MAC entry owns the callback.
    let segments = unsafe { skb_mac_gso_segment(skb, features) };
    if segments != skb && needs_check(skb, tx_path) && !unsafe { is_error(segments) } {
        // SAFETY: The packet remains live for the offload diagnostic.
        unsafe { bindings::rust_helper_gso_warn_bad_offload(skb) };
    }

    complete_stage(ENTRY_SEGMENT);
    segments
}

/// Validates a GSO packet against a network-layer MTU.
///
/// # Safety
///
/// `skb` must remain live for the duration of the validation.
#[export]
unsafe extern "C" fn skb_gso_validate_network_len(skb: *const Skb, mtu: c_uint) -> bool {
    if !begin(ENTRY_NETWORK_LEN) || !plan_stage(ENTRY_NETWORK_LEN) {
        return false;
    }

    // SAFETY: The caller supplies a live GSO packet.
    let result = unsafe { size_check(skb, network_seglen(skb), mtu) };
    complete_stage(ENTRY_NETWORK_LEN);
    result
}

/// Validates a GSO packet against a MAC-layer length.
///
/// # Safety
///
/// `skb` must remain live for the duration of the validation.
#[export]
unsafe extern "C" fn skb_gso_validate_mac_len(skb: *const Skb, len: c_uint) -> bool {
    if !begin(ENTRY_MAC_LEN) || !plan_stage(ENTRY_MAC_LEN) {
        return false;
    }

    // SAFETY: The caller supplies a live GSO packet.
    let result = unsafe { size_check(skb, mac_seglen(skb), len) };
    complete_stage(ENTRY_MAC_LEN);
    result
}

fn fail_segment_list(entry: u32, skb: *mut Skb) -> *mut Skb {
    let _ = entry;
    // SAFETY: The linked output chain is owned by this transition.
    unsafe {
        let next = bindings::rust_helper_gso_skb_next(skb);
        bindings::rust_helper_gso_skb_free_list(next);
        bindings::rust_helper_gso_skb_set_next(skb, ptr::null_mut());
        error(ENOMEM_ERROR)
    }
}

/// Converts a GRO fragment-list packet into a linked segment list.
///
/// # Safety
///
/// `skb` must be live, caller-owned, and carry a fragment list.
#[export]
unsafe extern "C" fn skb_segment_list(
    skb: *mut Skb,
    features: Features,
    offset: c_uint,
) -> *mut Skb {
    if !begin(ENTRY_SEGMENT_LIST) || !plan_stage(ENTRY_SEGMENT_LIST) {
        // SAFETY: The helper constructs the standard kernel error pointer.
        return unsafe { error(ENOMEM_ERROR) };
    }

    // SAFETY: The packet and fragment list remain live during conversion.
    let mut result = unsafe {
        let info = shinfo(skb);
        if (*info).gso_type & SKB_GSO_FRAGLIST_VALUE == 0 {
            bindings::rust_helper_gso_debug_warn(true);
        }

        let tnl_hlen = bindings::rust_helper_gso_tnl_header_len(skb) as c_uint;
        let mut list_skb = (*info).frag_list;
        bindings::rust_helper_gso_skb_push_network_offset(skb, offset);

        if !create_stage(ENTRY_SEGMENT_LIST)
            || bindings::rust_helper_gso_skb_unclone(skb, GFP_ATOMIC_VALUE) != 0
        {
            error(ENOMEM_ERROR)
        } else {
            (*shinfo(skb)).frag_list = ptr::null_mut();
            let mut tail: *mut Skb = ptr::null_mut();
            let mut delta_len = 0u32;
            let mut committed = false;
            let mut failure = false;

            while !list_skb.is_null() {
                let mut next = list_skb;
                list_skb = bindings::rust_helper_gso_skb_next(list_skb);
                if !(*next).sk.is_null() {
                    bindings::rust_helper_gso_debug_warn(true);
                }

                let mut failed = false;
                if bindings::rust_helper_gso_skb_shared(next) {
                    let clone = bindings::rust_helper_gso_skb_clone(next, GFP_ATOMIC_VALUE);
                    if !clone.is_null() {
                        bindings::rust_helper_gso_skb_consume(next);
                        next = clone;
                        failed = bindings::rust_helper_gso_skb_unclone(next, GFP_ATOMIC_VALUE) != 0;
                    } else {
                        failed = true;
                    }
                }

                if tail.is_null() {
                    bindings::rust_helper_gso_skb_set_next(skb, next);
                } else {
                    bindings::rust_helper_gso_skb_set_next(tail, next);
                }

                if failed {
                    bindings::rust_helper_gso_skb_set_next(next, list_skb);
                    failure = true;
                    break;
                }

                if !committed {
                    committed = true;
                    if !commit_stage(ENTRY_SEGMENT_LIST) {
                        bindings::rust_helper_gso_skb_set_next(next, list_skb);
                        failure = true;
                        break;
                    }
                }

                tail = next;
                delta_len = delta_len.wrapping_add((*tail).len);
                bindings::rust_helper_gso_skb_push_network_offset(tail, offset);
                bindings::rust_helper_gso_skb_release_head_state(tail);
                let len_diff = bindings::rust_helper_gso_skb_network_header_len(tail) as c_int
                    - bindings::rust_helper_gso_skb_network_header_len(skb) as c_int;
                bindings::rust_helper_gso_skb_copy_header(tail, skb);
                let head_off = i64::from(bindings::rust_helper_gso_skb_headroom(tail))
                    - i64::from(bindings::rust_helper_gso_skb_headroom(skb));
                bindings::rust_helper_gso_skb_headers_offset_update(tail, head_off as c_int);
                let transport = bindings::rust_helper_gso_skb_transport_header(tail);
                let updated =
                    ((i64::from(transport) + i64::from(len_diff)) as u16).wrapping_sub(transport);
                bindings::rust_helper_gso_skb_add_transport_header(tail, c_int::from(updated));
                bindings::rust_helper_gso_skb_copy_linear_offset(
                    skb,
                    -(tnl_hlen as c_int),
                    (*tail).data.sub(tnl_hlen as usize).cast(),
                    offset.wrapping_add(tnl_hlen),
                );
                if bindings::rust_helper_gso_skb_needs_linearize(tail, features)
                    && bindings::rust_helper_gso_skb_linearize(tail) != 0
                {
                    failure = true;
                    break;
                }
            }

            if failure {
                error(ENOMEM_ERROR)
            } else {
                (*skb).data_len = (*skb).data_len.wrapping_sub(delta_len);
                (*skb).len = (*skb).len.wrapping_sub(delta_len);
                bindings::rust_helper_gso_reset_gso(skb);
                bindings::rust_helper_gso_skb_set_prev(skb, tail);
                if bindings::rust_helper_gso_skb_needs_linearize(skb, features)
                    && bindings::rust_helper_gso_skb_linearize(skb) != 0
                {
                    error(ENOMEM_ERROR)
                } else {
                    bindings::rust_helper_gso_skb_get(skb);
                    skb
                }
            }
        }
    };

    if unsafe { is_error(result) } {
        result = fail_segment_list(ENTRY_SEGMENT_LIST, skb);
    } else {
        complete_stage(ENTRY_SEGMENT_LIST);
    }
    result
}

struct SegmentPlan {
    head: *mut Skb,
    segments: *mut Skb,
    tail: *mut Skb,
    list_skb: *mut Skb,
    frag_skb: *mut Skb,
    mss: u32,
    doffset: u32,
    offset: u32,
    tnl_hlen: u32,
    partial_segs: u32,
    headroom: u32,
    pos: u32,
    seg_len: u32,
    num_frags: c_int,
    index: c_int,
    gso_by_frags: bool,
    sg: bool,
    csum: bool,
    created: bool,
    committed: bool,
    failure: c_int,
}

#[inline(never)]
unsafe fn prepare_segment(head: *mut Skb, mut features: Features) -> (SegmentPlan, c_int) {
    // SAFETY: The caller supplies a live GSO packet.
    let info = unsafe { shinfo(head) };
    // SAFETY: The packet shared info remains live for the initial reads.
    let mss = u32::from(unsafe { (*info).gso_size });
    // SAFETY: The packet shared info remains live for the initial reads.
    let gso_type = unsafe { (*info).gso_type };
    let gso_by_frags = mss == GSO_BY_FRAGS_VALUE;
    // SAFETY: The packet fragment list remains live for this transition.
    let list_skb = unsafe { (*info).frag_list };
    // SAFETY: Header offsets belong to the live packet.
    let doffset = unsafe { bindings::rust_helper_gso_mac_offset_from_data(head) };
    // SAFETY: The packet owns a valid tunnel offset.
    let tnl_hlen = unsafe { bindings::rust_helper_gso_tnl_header_len(head) } as u32;
    // SAFETY: The packet owns a valid current length.
    let mut len = unsafe { (*head).len };

    if gso_type & SKB_GSO_DODGY_VALUE != 0
        && !gso_by_frags
        && mss != unsafe { bindings::rust_helper_gso_skb_headlen(head) }
    {
        let mut check_skb = list_skb;
        while !check_skb.is_null() {
            // SAFETY: Each fragment-list member is live during traversal.
            let headlen = unsafe { bindings::rust_helper_gso_skb_headlen(check_skb) };
            // SAFETY: Each fragment-list member is live during traversal.
            if headlen != 0 && unsafe { !bindings::rust_helper_gso_skb_head_frag(check_skb) } {
                features &= !F_SG;
                break;
            }
            // SAFETY: Each fragment-list member is live during traversal.
            check_skb = unsafe { bindings::rust_helper_gso_skb_next(check_skb) };
        }
    }

    // SAFETY: The input keeps one ownership reference through segmentation.
    unsafe {
        bindings::rust_helper_gso_skb_push(head, doffset);
    }
    // SAFETY: The live packet exposes its network protocol.
    let protocol = unsafe { bindings::rust_helper_gso_network_protocol(head, ptr::null_mut()) };
    if protocol == 0 {
        return (
            SegmentPlan {
                head,
                segments: ptr::null_mut(),
                tail: ptr::null_mut(),
                list_skb,
                frag_skb: head,
                mss,
                doffset,
                offset: doffset,
                tnl_hlen,
                partial_segs: 0,
                headroom: 0,
                pos: 0,
                seg_len: 0,
                num_frags: 0,
                index: 0,
                gso_by_frags,
                sg: false,
                csum: false,
                created: false,
                committed: false,
                failure: EINVAL_ERROR,
            },
            EINVAL_ERROR,
        );
    }

    let sg = features & F_SG != 0;
    // SAFETY: The helper only observes supported checksum features.
    let csum = unsafe { bindings::rust_helper_gso_skb_can_checksum(features, protocol) };
    let mut partial_segs = 0u32;

    if sg && csum && !gso_by_frags {
        let mut partial_ok = true;
        if features & F_GSO_PARTIAL == 0 {
            if list_skb.is_null()
                || !unsafe { bindings::rust_helper_gso_net_gso_ok(features, gso_type as c_int) }
            {
                partial_ok = false;
            } else {
                // SAFETY: The leading fragment-list member remains live.
                let frag_len = unsafe { (*list_skb).len };
                let mut iter = list_skb;
                while !iter.is_null() {
                    // SAFETY: The current fragment-list member is live.
                    let iter_len = unsafe { (*iter).len };
                    // SAFETY: The current fragment-list member is live.
                    let next = unsafe { bindings::rust_helper_gso_skb_next(iter) };
                    // SAFETY: The current fragment-list member is live.
                    let headlen = unsafe { bindings::rust_helper_gso_skb_headlen(iter) };
                    // SAFETY: The current fragment-list member is live.
                    let head_frag = unsafe { bindings::rust_helper_gso_skb_head_frag(iter) };
                    if frag_len != iter_len && !next.is_null() {
                        partial_ok = false;
                        break;
                    }
                    if headlen != 0 && !head_frag {
                        partial_ok = false;
                        break;
                    }
                    len = len.wrapping_sub(iter_len);
                    iter = next;
                }
                if partial_ok && len != frag_len {
                    partial_ok = false;
                }
            }
        }

        if partial_ok {
            let segments = len / mss;
            // SAFETY: The helper only emits the original oversized-GSO
            // diagnostic.
            unsafe {
                bindings::rust_helper_gso_debug_warn(segments > GSO_MAX_SEGS_VALUE);
            }
            partial_segs = segments.min(GSO_MAX_SEGS_VALUE);
            if partial_segs > 1 {
                // SAFETY: All packet and plan inputs are live and validated.
                return unsafe {
                    finish_prepare(
                        head,
                        list_skb,
                        gso_by_frags,
                        doffset,
                        tnl_hlen,
                        sg,
                        csum,
                        mss.wrapping_mul(partial_segs),
                        partial_segs,
                    )
                };
            }
            partial_segs = 0;
        }
    }

    // SAFETY: All packet and plan inputs are live and validated.
    unsafe {
        finish_prepare(
            head,
            list_skb,
            gso_by_frags,
            doffset,
            tnl_hlen,
            sg,
            csum,
            mss,
            partial_segs,
        )
    }
}

#[allow(clippy::too_many_arguments)]
#[inline(never)]
unsafe fn finish_prepare(
    head: *mut Skb,
    list_skb: *mut Skb,
    gso_by_frags: bool,
    doffset: u32,
    tnl_hlen: u32,
    sg: bool,
    csum: bool,
    planned_mss: u32,
    partial_segs: u32,
) -> (SegmentPlan, c_int) {
    // SAFETY: The caller supplies a live packet.
    let headroom = unsafe { bindings::rust_helper_gso_skb_headroom(head) };
    // SAFETY: The caller supplies a live packet.
    let pos = unsafe { bindings::rust_helper_gso_skb_headlen(head) };
    if unsafe { bindings::rust_helper_gso_skb_orphan_frags(head, GFP_ATOMIC_VALUE) } != 0 {
        return (
            SegmentPlan {
                head,
                segments: ptr::null_mut(),
                tail: ptr::null_mut(),
                list_skb,
                frag_skb: head,
                mss: planned_mss,
                doffset,
                offset: doffset,
                tnl_hlen,
                partial_segs,
                headroom,
                pos,
                seg_len: 0,
                num_frags: 0,
                index: 0,
                gso_by_frags,
                sg,
                csum,
                created: false,
                committed: false,
                failure: ENOMEM_ERROR,
            },
            ENOMEM_ERROR,
        );
    }

    // SAFETY: The packet shared info remains live for fragment planning.
    let info = unsafe { shinfo(head) };
    // SAFETY: The fragment count is valid for the live packet.
    let num_frags = c_int::from(unsafe { (*info).nr_frags });
    (
        SegmentPlan {
            head,
            segments: ptr::null_mut(),
            tail: ptr::null_mut(),
            list_skb,
            frag_skb: head,
            mss: planned_mss,
            doffset,
            offset: doffset,
            tnl_hlen,
            partial_segs,
            headroom,
            pos,
            seg_len: 0,
            num_frags,
            index: 0,
            gso_by_frags,
            sg,
            csum,
            created: false,
            committed: false,
            failure: 0,
        },
        0,
    )
}

unsafe fn gso_bug() {
    // SAFETY: The retained diagnostic is reached only after Rust proves an
    // invariant violation.
    unsafe { bindings::rust_helper_gso_bug() };
}

unsafe fn finish_segment(plan: &mut SegmentPlan, features: Features) -> *mut Skb {
    // SAFETY: A successful loop produced at least one segment.
    unsafe {
        bindings::rust_helper_gso_skb_set_prev(plan.segments, plan.tail);
    }

    if plan.partial_segs != 0 {
        // SAFETY: The head packet remains live until segment completion.
        let head_info = unsafe { shinfo(plan.head) };
        // SAFETY: The head shared info remains live.
        let mut gso_type = unsafe { (*head_info).gso_type };
        // SAFETY: The head shared info remains live.
        let gso_size = unsafe { (*head_info).gso_size };
        if features & F_GSO_PARTIAL != 0 {
            gso_type |= SKB_GSO_PARTIAL_VALUE;
        }
        gso_type &= !SKB_GSO_DODGY_VALUE;

        let mut iter = plan.segments;
        while !iter.is_null() {
            // SAFETY: Every completed segment has live shared info.
            let info = unsafe { shinfo(iter) };
            // SAFETY: The segment shared info is exclusive to this transition.
            unsafe {
                (*info).gso_size = gso_size;
                (*info).gso_segs = plan.partial_segs as u16;
                (*info).gso_type = gso_type;
                let headroom = bindings::rust_helper_gso_skb_headroom(iter);
                bindings::rust_helper_gso_cb_set_data_offset(
                    iter,
                    headroom.wrapping_add(plan.doffset) as c_int,
                );
                iter = bindings::rust_helper_gso_skb_next(iter);
            }
        }

        // SAFETY: The tail segment and its shared info remain live.
        unsafe {
            let payload = (*plan.tail).len.wrapping_sub(plan.doffset);
            let planned_size = u32::from(gso_size);
            if payload <= planned_size {
                (*shinfo(plan.tail)).gso_size = 0;
            } else if plan.tail != plan.segments {
                let segs = payload.div_ceil(planned_size);
                (*shinfo(plan.tail)).gso_segs = segs as u16;
            }
        }
    }

    // SAFETY: Head and tail remain live and exclusive for ownership transfer.
    if unsafe { bindings::rust_helper_gso_destructor_is_sock_wfree(plan.head) } {
        // SAFETY: Socket ownership moves from the head to the final segment.
        unsafe {
            bindings::rust_helper_gso_swap_sock_ownership(plan.tail, plan.head);
        }
    }
    plan.segments
}

#[inline(never)]
unsafe fn segment_one(plan: &mut SegmentPlan, entry: u32) -> bool {
    if plan.gso_by_frags {
        if plan.list_skb.is_null() {
            plan.failure = EINVAL_ERROR;
            return false;
        }
        // SAFETY: The fragment list head is live.
        plan.seg_len = unsafe { (*plan.list_skb).len };
    } else {
        // SAFETY: The head packet remains live.
        let remaining = unsafe { (*plan.head).len.wrapping_sub(plan.offset) };
        plan.seg_len = remaining.min(plan.mss);
    }

    if !plan.created {
        plan.created = true;
        if !create_stage(entry) {
            plan.failure = ENOMEM_ERROR;
            return false;
        }
    }

    // SAFETY: The caller supplied a live packet and valid current offset.
    let hsize_raw =
        unsafe { bindings::rust_helper_gso_skb_headlen(plan.head).wrapping_sub(plan.offset) };
    let mut hsize = hsize_raw as c_int;
    let special = hsize <= 0
        && plan.index >= plan.num_frags
        && !plan.list_skb.is_null()
        && unsafe { bindings::rust_helper_gso_skb_headlen(plan.list_skb) } != 0
        && (unsafe { (*plan.list_skb).len } == plan.seg_len || plan.sg);

    let nskb: *mut Skb;
    if special {
        // SAFETY: The retained diagnostic is reached only after Rust checks.
        let listed_len = unsafe { bindings::rust_helper_gso_skb_headlen(plan.list_skb) };
        if listed_len > plan.seg_len {
            unsafe { gso_bug() };
            plan.failure = EINVAL_ERROR;
            return false;
        }
        // SAFETY: The fragment-list head is live and caller-owned.
        nskb = unsafe { bindings::rust_helper_gso_skb_clone(plan.list_skb, GFP_ATOMIC_VALUE) };
        if nskb.is_null() {
            plan.failure = ENOMEM_ERROR;
            return false;
        }

        plan.index = 0;
        // SAFETY: The fragment-list head remains live.
        let info = unsafe { shinfo(plan.list_skb) };
        // SAFETY: Its fragment count is valid.
        plan.num_frags = c_int::from(unsafe { (*info).nr_frags });
        plan.frag_skb = plan.list_skb;
        plan.pos = plan.pos.wrapping_add(listed_len);
        let target = plan.offset.wrapping_add(plan.seg_len);

        while plan.pos < target {
            if plan.index >= plan.num_frags {
                unsafe { gso_bug() };
                plan.failure = EINVAL_ERROR;
                // SAFETY: The clone was not linked into the output list.
                unsafe { bindings::rust_helper_gso_skb_free(nskb) };
                return false;
            }
            // SAFETY: The index is within the source fragment array.
            let size = unsafe { bindings::rust_helper_gso_frag_size_at(plan.frag_skb, plan.index) };
            if plan.pos.wrapping_add(size) > target {
                break;
            }
            plan.index += 1;
            plan.pos = plan.pos.wrapping_add(size);
        }
        // SAFETY: The fragment-list member is live.
        plan.list_skb = unsafe { bindings::rust_helper_gso_skb_next(plan.list_skb) };

        // SAFETY: The clone is exclusively owned before linking.
        if unsafe { bindings::rust_helper_gso_skb_trim(nskb, plan.seg_len) } != 0 {
            // SAFETY: The trim failed and this clone is not linked.
            unsafe { bindings::rust_helper_gso_skb_free(nskb) };
            plan.failure = ENOMEM_ERROR;
            return false;
        }
        // SAFETY: The clone remains live after trimming.
        hsize = unsafe { bindings::rust_helper_gso_skb_end_offset(nskb) as c_int };
        if unsafe {
            bindings::rust_helper_gso_skb_cow_head(nskb, plan.doffset.wrapping_add(plan.headroom))
        } != 0
        {
            // SAFETY: The failed header copy did not link this clone.
            unsafe { bindings::rust_helper_gso_skb_free(nskb) };
            plan.failure = ENOMEM_ERROR;
            return false;
        }
        // SAFETY: The clone remains owned and has updated allocation state.
        unsafe {
            let end = bindings::rust_helper_gso_skb_end_offset(nskb);
            (*nskb).truesize = (*nskb)
                .truesize
                .wrapping_add(end.wrapping_sub(hsize as u32));
            bindings::rust_helper_gso_skb_release_head_state(nskb);
            bindings::rust_helper_gso_skb_push(nskb, plan.doffset);
        }
    } else {
        if hsize < 0 {
            hsize = 0;
        }
        if hsize > plan.seg_len as c_int || !plan.sg {
            hsize = plan.seg_len as c_int;
        }

        // SAFETY: The packet remains live for its receive-allocation class.
        let flags = unsafe { bindings::rust_helper_gso_skb_alloc_rx_flag(plan.head) };
        // The allocation size covers headers, payload, and headroom.
        let alloc_len = (hsize as u32)
            .wrapping_add(plan.doffset)
            .wrapping_add(plan.headroom);
        nskb = unsafe { bindings::rust_helper_gso_skb_alloc(alloc_len, flags, GFP_ATOMIC_VALUE) };
        if nskb.is_null() {
            plan.failure = ENOMEM_ERROR;
            return false;
        }
        // SAFETY: The newly allocated packet owns its storage.
        unsafe {
            bindings::rust_helper_gso_skb_reserve(nskb, plan.headroom);
            bindings::rust_helper_gso_skb_put_raw(nskb, plan.doffset);
        }
    }

    if !plan.segments.is_null() {
        // SAFETY: The existing output tail is live and this segment is new.
        unsafe { bindings::rust_helper_gso_skb_set_next(plan.tail, nskb) };
    } else {
        plan.segments = nskb;
    }
    plan.tail = nskb;

    if !plan.committed {
        plan.committed = true;
        if !commit_stage(entry) {
            plan.failure = ENOMEM_ERROR;
            return false;
        }
    }

    // SAFETY: The header donor and new segment remain live.
    unsafe {
        bindings::rust_helper_gso_skb_copy_header(nskb, plan.head);
        let new_headroom = i64::from(bindings::rust_helper_gso_skb_headroom(nskb));
        let off = new_headroom - i64::from(plan.headroom);
        bindings::rust_helper_gso_skb_headers_offset_update(nskb, off as c_int);
        bindings::rust_helper_gso_reset_mac_len(nskb);
        bindings::rust_helper_gso_skb_copy_linear_offset(
            plan.head,
            -(plan.tnl_hlen as c_int),
            (*nskb).data.sub(plan.tnl_hlen as usize).cast(),
            plan.doffset.wrapping_add(plan.tnl_hlen),
        );
    }

    // SAFETY: The new segment length now includes its pushed headers.
    if unsafe { (*nskb).len } == plan.seg_len.wrapping_add(plan.doffset) {
        // SAFETY: The completed segment and its plan remain live.
        return unsafe { finish_csum(plan, nskb) };
    }

    if !plan.sg {
        if !plan.csum {
            // SAFETY: The new segment remains live and mutable.
            unsafe {
                if !bindings::rust_helper_gso_skb_remcsum_offload(nskb) {
                    bindings::rust_helper_gso_skb_set_ip_summed(nskb, CHECKSUM_NONE_VALUE);
                }
                let destination = bindings::rust_helper_gso_skb_put(nskb, plan.seg_len);
                let csum = bindings::rust_helper_gso_skb_copy_and_csum_bits(
                    plan.head,
                    plan.offset as c_int,
                    destination.cast(),
                    plan.seg_len as c_int,
                );
                let start = bindings::rust_helper_gso_skb_headroom(nskb).wrapping_add(plan.doffset);
                bindings::rust_helper_gso_cb_set_csum(nskb, csum, start);
            }
        } else {
            // SAFETY: The new segment remains live and mutable.
            unsafe {
                let destination = bindings::rust_helper_gso_skb_put(nskb, plan.seg_len);
                if bindings::rust_helper_gso_skb_copy_bits(
                    plan.head,
                    plan.offset as c_int,
                    destination.cast(),
                    plan.seg_len as c_int,
                ) != 0
                {
                    plan.failure = ENOMEM_ERROR;
                    return false;
                }
            }
        }
        return true;
    }

    // SAFETY: The new segment and the current source fragment owner are live.
    unsafe {
        let destination = bindings::rust_helper_gso_skb_put(nskb, hsize as u32);
        bindings::rust_helper_gso_skb_copy_linear_offset(
            plan.head,
            plan.offset as c_int,
            destination,
            hsize as u32,
        );
        let shared =
            ((*shinfo(plan.head)).flags | (*shinfo(plan.frag_skb)).flags) & SKBFL_SHARED_FRAG_VALUE;
        (*shinfo(nskb)).flags |= shared;
        if bindings::rust_helper_gso_skb_zerocopy_clone(nskb, plan.frag_skb, GFP_ATOMIC_VALUE) != 0
        {
            plan.failure = ENOMEM_ERROR;
            return false;
        }
    }

    let target = plan.offset.wrapping_add(plan.seg_len);
    while plan.pos < target {
        if plan.index >= plan.num_frags {
            if plan.list_skb.is_null() {
                unsafe { gso_bug() };
                plan.failure = EINVAL_ERROR;
                return false;
            }
            // SAFETY: The next fragment-list member is live.
            unsafe {
                if bindings::rust_helper_gso_skb_orphan_frags(plan.list_skb, GFP_ATOMIC_VALUE) != 0
                    || bindings::rust_helper_gso_skb_zerocopy_clone(
                        nskb,
                        plan.list_skb,
                        GFP_ATOMIC_VALUE,
                    ) != 0
                {
                    plan.failure = ENOMEM_ERROR;
                    return false;
                }
            }

            plan.index = 0;
            // SAFETY: The newly selected fragment owner is live.
            let info = unsafe { shinfo(plan.list_skb) };
            // SAFETY: Its fragment count is valid.
            plan.num_frags = c_int::from(unsafe { (*info).nr_frags });
            plan.frag_skb = plan.list_skb;
            // SAFETY: Both packets remain live for shared-fragment flags.
            unsafe {
                (*shinfo(nskb)).flags |= (*info).flags & SKBFL_SHARED_FRAG_VALUE;
            }

            // SAFETY: The fragment-list member remains live.
            let headlen = unsafe { bindings::rust_helper_gso_skb_headlen(plan.list_skb) };
            if headlen == 0 {
                if plan.num_frags == 0 {
                    unsafe { gso_bug() };
                    plan.failure = EINVAL_ERROR;
                    return false;
                }
            } else {
                // SAFETY: A linear fragment-list member exposes its flag.
                if unsafe { !bindings::rust_helper_gso_skb_head_frag(plan.list_skb) } {
                    unsafe { gso_bug() };
                    plan.failure = EINVAL_ERROR;
                    return false;
                }
                plan.index = -1;
            }
            // SAFETY: The fragment-list pointer advances to its live successor.
            plan.list_skb = unsafe { bindings::rust_helper_gso_skb_next(plan.list_skb) };
        }

        // SAFETY: The destination packet is live and part of the output list.
        let used = u32::from(unsafe { (*shinfo(nskb)).nr_frags });
        if used >= MAX_SKB_FRAGS_VALUE {
            // SAFETY: The retained diagnostic uses caller-owned progress data.
            unsafe {
                bindings::rust_helper_gso_warn_too_many_frags(plan.pos, plan.mss);
            }
            plan.failure = EINVAL_ERROR;
            return false;
        }

        // SAFETY: The selected source and destination fragment owners are live.
        unsafe {
            if plan.index < 0 {
                bindings::rust_helper_gso_head_frag_copy(nskb, used as c_int, plan.frag_skb);
            } else {
                bindings::rust_helper_gso_frag_copy(nskb, used as c_int, plan.frag_skb, plan.index);
            }
            bindings::rust_helper_gso_frag_ref_at(nskb, used as c_int);
        }
        // SAFETY: The destination fragment descriptor is live.
        let mut size = unsafe { bindings::rust_helper_gso_frag_size_at(nskb, used as c_int) };

        if plan.pos < plan.offset {
            // SAFETY: The descriptor and its trim amount are valid.
            unsafe {
                let trim = plan.offset.wrapping_sub(plan.pos);
                bindings::rust_helper_gso_frag_off_add(nskb, used as c_int, trim);
                bindings::rust_helper_gso_frag_size_sub(nskb, used as c_int, trim);
            }
        }
        // SAFETY: The new descriptor has been published into the fixed array.
        unsafe {
            bindings::rust_helper_gso_add_frag(nskb);
        }

        if plan.pos.wrapping_add(size) <= target {
            plan.index += 1;
            plan.pos = plan.pos.wrapping_add(size);
        } else {
            // SAFETY: The final descriptor extends past this segment boundary.
            unsafe {
                let trim = plan.pos.wrapping_add(size).wrapping_sub(target);
                bindings::rust_helper_gso_frag_size_sub(nskb, used as c_int, trim);
            }
            size = 0;
            let _ = size;
            break;
        }
    }

    // SAFETY: The output segment remains live and owns its fragment references.
    unsafe {
        let data_len = plan.seg_len.wrapping_sub(hsize as u32);
        (*nskb).data_len = data_len;
        (*nskb).len = (*nskb).len.wrapping_add(data_len);
        (*nskb).truesize = (*nskb).truesize.wrapping_add(data_len);
    }
    // SAFETY: The completed segment and its plan remain live.
    unsafe { finish_csum(plan, nskb) }
}

unsafe fn finish_csum(plan: &mut SegmentPlan, nskb: *mut Skb) -> bool {
    if plan.csum {
        return true;
    }

    // SAFETY: The completed segment remains live while checksum state settles.
    unsafe {
        if bindings::rust_helper_gso_skb_has_shared_frag(nskb)
            && bindings::rust_helper_gso_skb_linearize(nskb) != 0
        {
            plan.failure = ENOMEM_ERROR;
            return false;
        }
        if !bindings::rust_helper_gso_skb_remcsum_offload(nskb) {
            bindings::rust_helper_gso_skb_set_ip_summed(nskb, CHECKSUM_NONE_VALUE);
        }
        let csum = bindings::rust_helper_gso_skb_checksum(
            nskb,
            plan.doffset as c_int,
            (*nskb).len.wrapping_sub(plan.doffset) as c_int,
            0,
        );
        let start = bindings::rust_helper_gso_skb_headroom(nskb).wrapping_add(plan.doffset);
        bindings::rust_helper_gso_cb_set_csum(nskb, csum, start);
    }
    true
}

/// Plans, allocates, composes, and completes a GSO segment list.
///
/// # Safety
///
/// `head_skb` must be live and caller-owned for the duration of the call.
#[export]
unsafe extern "C" fn skb_segment(head_skb: *mut Skb, features: Features) -> *mut Skb {
    if !begin(ENTRY_PLAN) || !plan_stage(ENTRY_PLAN) {
        // SAFETY: The helper constructs the standard kernel error pointer.
        return unsafe { error(ENOMEM_ERROR) };
    }

    // SAFETY: The caller supplies a live GSO packet.
    let (mut plan, prepare_error) = unsafe { prepare_segment(head_skb, features) };
    if prepare_error != 0 {
        // SAFETY: The helper constructs the standard kernel error pointer.
        return unsafe { error(prepare_error) };
    }

    loop {
        // SAFETY: Every plan member remains live through its output transition.
        if !unsafe { segment_one(&mut plan, ENTRY_PLAN) } {
            // SAFETY: Every completed output segment is owned by this plan.
            unsafe {
                bindings::rust_helper_gso_skb_free_list(plan.segments);
            }
            plan.segments = ptr::null_mut();
            // SAFETY: The helper constructs the standard kernel error pointer.
            return unsafe { error(plan.failure) };
        }

        plan.offset = plan.offset.wrapping_add(plan.seg_len);
        // SAFETY: The head packet length remains stable after push.
        if plan.offset >= unsafe { (*head_skb).len } {
            break;
        }
    }

    // SAFETY: The completed segment list remains live for final publication.
    let result = unsafe { finish_segment(&mut plan, features) };
    complete_stage(ENTRY_PLAN);
    result
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Resets every Rust GSO-state KUnit counter and failure selector.
#[export]
extern "C" fn rust_gso_segment_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Release);
    FAIL_POINT.store(u32::MAX, Ordering::Release);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Release);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    TRACE_LEN.store(0, Ordering::Relaxed);
    for record in &TRACE_LOG {
        record.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Selects whether records are visible outside an active task capture.
#[export]
extern "C" fn rust_gso_segment_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Activates or clears observation of the current KUnit task.
#[export]
extern "C" fn rust_gso_segment_test_capture(active: bool) {
    if active {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    }
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Arms one failure at the requested direct entry and transition point.
#[export]
extern "C" fn rust_gso_segment_test_fail_next(entry: u32, point: u32) {
    if entry == 0 || entry as usize > ENTRY_COUNT || point as usize >= POINT_COUNT {
        return;
    }
    FAIL_POINT.store(point, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Returns the number of consumed failure selectors.
#[export]
extern "C" fn rust_gso_segment_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Returns one entry-and-stage record count.
#[export]
extern "C" fn rust_gso_segment_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Returns the number of retained operation trace records.
#[export]
extern "C" fn rust_gso_segment_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

#[cfg(CONFIG_GSO_SEGMENT_STATE_KUNIT_TEST)]
/// Returns one retained operation trace record.
#[export]
extern "C" fn rust_gso_segment_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
