// SPDX-License-Identifier: GPL-2.0-only

//! Native network receive backlog queueing, validation, and protocol dispatch.
//!
//! Rust owns RPS and backlog selection, PFMEMALLOC isolation, generic XDP
//! routing, VLAN and ingress retry decisions, receive-handler lifetime and
//! results, packet-type matching, list delivery, drop selection, and final skb
//! ownership. C retains the object layouts, skb and list primitives, RCU,
//! per-CPU queues, locks, callbacks, tracing, and statistics.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

type ListHead = bindings::list_head;
type NetDevice = bindings::net_device;
type PacketType = bindings::packet_type;
type Skb = bindings::sk_buff;

const NET_RX_SUCCESS: c_int = bindings::NET_RX_SUCCESS as c_int;
const NET_RX_DROP: c_int = bindings::NET_RX_DROP as c_int;
const XDP_PASS: c_int = bindings::xdp_action_XDP_PASS as c_int;
const XDP_DROP: c_int = bindings::xdp_action_XDP_DROP as c_int;

const RX_HANDLER_CONSUMED: c_uint = bindings::rx_handler_result_RX_HANDLER_CONSUMED as c_uint;
const RX_HANDLER_ANOTHER: c_uint = bindings::rx_handler_result_RX_HANDLER_ANOTHER as c_uint;
const RX_HANDLER_EXACT: c_uint = bindings::rx_handler_result_RX_HANDLER_EXACT as c_uint;
const RX_HANDLER_PASS: c_uint = bindings::rx_handler_result_RX_HANDLER_PASS as c_uint;

const DROP_UNHANDLED: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_UNHANDLED_PROTO as c_uint;
const DROP_PFMEMALLOC: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_PFMEMALLOC as c_uint;
const DROP_RECURSION: c_uint = bindings::skb_drop_reason_SKB_DROP_REASON_RECURSION_LIMIT as c_uint;

const ETH_P_ARP: u32 = bindings::ETH_P_ARP;
const ETH_P_IP: u32 = bindings::ETH_P_IP;
const ETH_P_IPV6: u32 = bindings::ETH_P_IPV6;
const ETH_P_8021Q: u32 = bindings::ETH_P_8021Q;
const ETH_P_8021AD: u32 = bindings::ETH_P_8021AD;
const VLAN_MAX_DEPTH: c_uint = bindings::VLAN_MAX_DEPTH;

const EBUSY: c_int = bindings::EBUSY as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;

#[cfg(CONFIG_NETWORK_RX_DISPATCH_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped test state.
    unsafe { bindings::rust_helper_rx_test_failure(stage) }
}

#[cfg(not(CONFIG_NETWORK_RX_DISPATCH_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_NETWORK_RX_DISPATCH_KUNIT_TEST)]
#[inline]
/// Simulates a generic-XDP drop for a focused failure test.
///
/// # Safety
///
/// `skb` must be a live receive buffer owned by the test.
unsafe fn injected_generic_xdp(skb: *mut Skb) {
    // SAFETY: The test injection owns the skb and uses the XDP drop reason.
    unsafe { bindings::rust_helper_rx_test_generic_xdp_drop(skb) };
}

#[cfg(not(CONFIG_NETWORK_RX_DISPATCH_KUNIT_TEST))]
#[inline]
/// Simulates a generic-XDP drop for a focused failure test.
///
/// # Safety
///
/// `_skb` must be a live receive buffer owned by the test.
unsafe fn injected_generic_xdp(_skb: *mut Skb) {}

#[inline]
fn pfmemalloc_protocol(protocol: u16) -> bool {
    matches!(
        u32::from(protocol),
        ETH_P_ARP | ETH_P_IP | ETH_P_IPV6 | ETH_P_8021Q | ETH_P_8021AD
    )
}

/// Drops one receive buffer after accounting for the selected reason.
///
/// # Safety
///
/// `pskb` must permit a write, and `skb` must be a live owned buffer.
unsafe fn finish_drop(
    pskb: *mut *mut Skb,
    skb: *mut Skb,
    deliver_exact: bool,
    reason: c_uint,
) -> c_int {
    // SAFETY: The caller supplies a live owned receive buffer.
    let dev = unsafe { bindings::rust_helper_rx_skb_dev(skb) };
    // SAFETY: The caller transfers the remaining skb ownership to the drop.
    unsafe {
        if deliver_exact {
            bindings::rust_helper_rx_nohandler_counter(dev);
        } else {
            bindings::rust_helper_rx_drop_counter(dev);
        }
        bindings::rust_helper_rx_free_skb(skb, reason);
        *pskb = skb;
    }
    NET_RX_DROP
}

/// Posts a receive buffer to the backlog after applying RPS selection.
///
/// # Safety
///
/// `skb` must be a live receive buffer. The caller transfers its ownership.
#[export]
unsafe extern "C" fn netif_rx_internal(skb: *mut Skb) -> c_int {
    // SAFETY: The caller supplies a live receive buffer.
    unsafe {
        bindings::rust_helper_rx_timestamp_prequeue(skb);
        bindings::rust_helper_rx_trace_netif_rx(skb);
    }

    if injected_failure(bindings::RUST_NETWORK_RX_TEST_FAIL_BACKLOG as c_uint) {
        // SAFETY: The injected backlog failure consumes the owned buffer.
        unsafe { bindings::rust_helper_rx_drop_backlog(skb) };
        return NET_RX_DROP;
    }

    // SAFETY: The helper reads a receive-path static key.
    if unsafe { bindings::rust_helper_rx_rps_needed() } {
        let mut rflow = ptr::null_mut();

        // SAFETY: The RPS lookup and queueing remain inside one RCU section.
        unsafe { bindings::rust_helper_rx_rcu_read_lock() };
        // SAFETY: The caller owns skb, and the RPS lookup runs under RCU.
        let mut cpu = unsafe {
            bindings::rust_helper_rx_get_rps_cpu(
                bindings::rust_helper_rx_skb_dev(skb),
                skb,
                &mut rflow,
            )
        };
        if cpu < 0 {
            // SAFETY: Current-CPU selection is valid in a receive path.
            cpu = unsafe { bindings::rust_helper_rx_smp_processor_id() };
            rflow = ptr::null_mut();
        }
        // SAFETY: The selected backlog owns the receive buffer on success.
        let ret = unsafe { bindings::rust_helper_rx_enqueue_backlog(skb, cpu, rflow) };
        // SAFETY: This closes the RPS lookup section opened above.
        unsafe { bindings::rust_helper_rx_rcu_read_unlock() };
        ret
    } else {
        // SAFETY: The current CPU owns its local backlog queue.
        let cpu = unsafe { bindings::rust_helper_rx_smp_processor_id() };
        // SAFETY: The local backlog owns the receive buffer on success.
        unsafe { bindings::rust_helper_rx_enqueue_backlog(skb, cpu, ptr::null_mut()) }
    }
}

/// Posts a receive buffer from hard or soft interrupt context.
///
/// # Safety
///
/// `skb` must be a live receive buffer. The caller transfers its ownership.
#[export]
unsafe extern "C" fn __netif_rx(skb: *mut Skb) -> c_int {
    // SAFETY: The helper retains the original one-time context assertion.
    unsafe { bindings::rust_helper_rx_assert_irq_context() };
    // SAFETY: The caller transfers the receive buffer.
    unsafe {
        bindings::rust_helper_rx_trace_netif_rx_entry(skb);
        let ret = netif_rx_internal(skb);
        bindings::rust_helper_rx_trace_netif_rx_exit(ret);
        ret
    }
}

/// Posts a receive buffer to the protocol backlog.
///
/// # Safety
///
/// `skb` must be a live receive buffer. The caller transfers its ownership.
#[export]
unsafe extern "C" fn netif_rx(skb: *mut Skb) -> c_int {
    // SAFETY: The helper reports the original hard or soft IRQ context.
    let need_bh_off = !unsafe { bindings::rust_helper_rx_irq_context() };

    if need_bh_off {
        // SAFETY: This pairs with the local bottom-half enable below.
        unsafe { bindings::rust_helper_rx_local_bh_disable() };
    }
    // SAFETY: The caller transfers the receive buffer.
    unsafe {
        bindings::rust_helper_rx_trace_netif_rx_entry(skb);
        let ret = netif_rx_internal(skb);
        bindings::rust_helper_rx_trace_netif_rx_exit(ret);
        if need_bh_off {
            bindings::rust_helper_rx_local_bh_enable();
        }
        ret
    }
}

/// Checks whether a network device already owns an RX handler.
///
/// # Safety
///
/// The caller must hold RTNL, and `dev` must stay live for this call.
#[export]
unsafe extern "C" fn netdev_is_rx_handler_busy(dev: *mut NetDevice) -> bool {
    // SAFETY: The caller holds RTNL and supplies the device lifetime.
    unsafe {
        bindings::rust_helper_rx_assert_rtnl();
        !dev.is_null() && bindings::rust_helper_rx_handler_busy(dev)
    }
}

/// Registers one receive handler on a network device.
///
/// # Safety
///
/// The caller must hold RTNL and keep all pointers live until unregistration.
#[export]
unsafe extern "C" fn netdev_rx_handler_register(
    dev: *mut NetDevice,
    rx_handler: bindings::rx_handler_func_t,
    rx_handler_data: *mut core::ffi::c_void,
) -> c_int {
    // SAFETY: The registration path retains the original RTNL contract.
    if unsafe { netdev_is_rx_handler_busy(dev) } {
        return -EBUSY;
    }
    // SAFETY: The caller holds RTNL and supplies a live device.
    if unsafe { bindings::rust_helper_rx_no_handler(dev) } {
        return -EINVAL;
    }

    // The data pointer must become visible before the callback pointer.
    // SAFETY: The caller holds RTNL and supplies the complete handler state.
    unsafe {
        bindings::rust_helper_rx_set_handler_data(dev, rx_handler_data);
        bindings::rust_helper_rx_set_handler(dev, rx_handler);
    }
    0
}

/// Removes the receive handler from a network device.
///
/// # Safety
///
/// The caller must hold RTNL and keep `dev` live for this call.
#[export]
unsafe extern "C" fn netdev_rx_handler_unregister(dev: *mut NetDevice) {
    // SAFETY: The caller holds RTNL and supplies the device lifetime.
    unsafe {
        bindings::rust_helper_rx_assert_rtnl();
        bindings::rust_helper_rx_clear_handler(dev);
        bindings::rust_helper_rx_synchronize_net();
        bindings::rust_helper_rx_clear_handler_data(dev);
    }
}

/// Processes one packet through taps, ingress, VLAN, RX handlers, and protocol
/// matching.
///
/// # Safety
///
/// The caller must hold RCU and transfer one receive buffer through `pskb`.
/// `ppt_prev` must permit a write.
#[export]
unsafe extern "C" fn __netif_receive_skb_core(
    pskb: *mut *mut Skb,
    pfmemalloc: bool,
    ppt_prev: *mut *mut PacketType,
) -> c_int {
    // SAFETY: The caller supplies a writable live skb pointer.
    let mut skb = unsafe { *pskb };
    // SAFETY: The caller supplies a live receive buffer.
    let orig_dev = unsafe { bindings::rust_helper_rx_skb_dev(skb) };
    let mut pt_prev: *mut PacketType = ptr::null_mut();
    let mut ret = NET_RX_DROP;
    let mut deliver_exact = false;

    // SAFETY: The caller supplies a live skb and holds receive-path RCU.
    unsafe {
        bindings::rust_helper_rx_timestamp_postqueue(skb);
        bindings::rust_helper_rx_trace_receive(skb);
        bindings::rust_helper_rx_skb_reset_network_header(skb);
        if !cfg!(CONFIG_DEBUG_NET) && !bindings::rust_helper_rx_transport_header_was_set(skb) {
            bindings::rust_helper_rx_skb_reset_transport_header(skb);
        }
        bindings::rust_helper_rx_skb_reset_mac_len(skb);
    }

    'another_round: loop {
        // SAFETY: Retrying handlers must leave a live packet pointer.
        skb = unsafe { *pskb };
        // SAFETY: The live skb identifies the current receive device.
        let current_dev = unsafe { bindings::rust_helper_rx_skb_dev(skb) };

        // SAFETY: The loop operates on the live packet currently in transit.
        unsafe {
            bindings::rust_helper_rx_skb_set_iif(skb);
            bindings::rust_helper_rx_processed_inc();
        }

        let injected_xdp =
            injected_failure(bindings::RUST_NETWORK_RX_TEST_FAIL_GENERIC_XDP as c_uint);
        // SAFETY: The helper reads the generic-XDP static key.
        if injected_xdp || unsafe { bindings::rust_helper_rx_generic_xdp_needed() } {
            let action = if injected_xdp {
                // SAFETY: The test injection consumes the selected skb.
                unsafe { injected_generic_xdp(skb) };
                XDP_DROP
            } else {
                // SAFETY: Generic XDP owns skb replacement and consumption.
                unsafe { bindings::rust_helper_rx_generic_xdp(current_dev, pskb) }
            };
            if action != XDP_PASS {
                ret = NET_RX_DROP;
                break 'another_round;
            }
            // SAFETY: Generic XDP passed or replaced the live packet.
            skb = unsafe { *pskb };
        }

        // SAFETY: The live receive buffer owns its protocol value.
        if unsafe {
            bindings::rust_helper_rx_eth_type_vlan(bindings::rust_helper_rx_skb_protocol(skb))
        } {
            // SAFETY: VLAN untagging may replace or consume the skb.
            skb = unsafe { bindings::rust_helper_rx_skb_vlan_untag(skb) };
            if skb.is_null() {
                break 'another_round;
            }
            // SAFETY: The caller permits replacement of the packet pointer.
            unsafe { *pskb = skb };
        }

        // SAFETY: The live receive buffer owns its classify state.
        let skip_classify = unsafe { bindings::rust_helper_rx_skip_tc_classify(skb) };
        if !skip_classify {
            if !pfmemalloc {
                // SAFETY: The live packet identifies its current device.
                let current_dev = unsafe { bindings::rust_helper_rx_skb_dev(skb) };
                // SAFETY: The current device remains live through protocol taps.
                let net_taps = unsafe { bindings::rust_helper_rx_net_ptype_all(current_dev) };
                // SAFETY: The current device remains live through protocol taps.
                let dev_taps = unsafe { ptr::addr_of_mut!((*current_dev).ptype_all) };

                // SAFETY: The caller holds RCU while traversing packet-type lists.
                unsafe {
                    pt_prev = walk_packet_types(skb, net_taps, pt_prev, orig_dev, None, &mut ret);
                    pt_prev = walk_packet_types(skb, dev_taps, pt_prev, orig_dev, None, &mut ret);
                }
            }

            // SAFETY: The helper reads the ingress static key.
            if unsafe { bindings::rust_helper_rx_ingress_needed() } {
                let mut another = false;

                // SAFETY: Traffic-control ingress may replace or consume skb.
                unsafe {
                    bindings::rust_helper_rx_nf_skip_egress(skb, true);
                    skb = bindings::rust_helper_rx_tc_ingress(
                        skb,
                        &mut pt_prev,
                        &mut ret,
                        orig_dev,
                        &mut another,
                    );
                }
                if another {
                    // SAFETY: Traffic-control may replace the live packet.
                    unsafe { *pskb = skb };
                    continue 'another_round;
                }
                if skb.is_null() {
                    break 'another_round;
                }
                // SAFETY: Ingress did not consume the live packet.
                unsafe { *pskb = skb };

                // SAFETY: The buffer survived traffic-control ingress.
                unsafe { bindings::rust_helper_rx_nf_skip_egress(skb, false) };
                // SAFETY: The live packet owns its netfilter ingress state.
                if unsafe { bindings::rust_helper_rx_nf_ingress_active(skb) } {
                    if !pt_prev.is_null() {
                        // SAFETY: The pending protocol owner consumes one ref.
                        let delivered =
                            unsafe { bindings::rust_helper_rx_deliver_skb(skb, pt_prev, orig_dev) };
                        ret = delivered;
                        pt_prev = ptr::null_mut();
                    }
                    // SAFETY: Netfilter ingress runs under its receive-path RCU.
                    unsafe {
                        bindings::rust_helper_rx_rcu_read_lock();
                        let ingress_ret = bindings::rust_helper_rx_nf_ingress(skb);
                        bindings::rust_helper_rx_rcu_read_unlock();
                        if ingress_ret < 0 {
                            break 'another_round;
                        }
                    }
                }

                // SAFETY: Ingress processing completed for this buffer.
                unsafe { bindings::rust_helper_rx_skb_reset_redirect(skb) };
            }
        }

        // SAFETY: The live receive buffer owns its protocol value.
        let protocol = unsafe { bindings::rust_helper_rx_skb_protocol(skb) };
        if pfmemalloc && !pfmemalloc_protocol(protocol) {
            // SAFETY: PFMEMALLOC isolation rejects this owned buffer.
            return unsafe { finish_drop(pskb, skb, deliver_exact, DROP_PFMEMALLOC) };
        }

        // SAFETY: The live receive buffer owns its VLAN tag state.
        if unsafe { bindings::rust_helper_rx_vlan_tag_present(skb) } {
            if !pt_prev.is_null() {
                // SAFETY: The pending protocol owner consumes one ref.
                ret = unsafe { bindings::rust_helper_rx_deliver_skb(skb, pt_prev, orig_dev) };
                pt_prev = ptr::null_mut();
            }

            // SAFETY: VLAN receive processing may replace or consume skb.
            let another = unsafe { bindings::rust_helper_rx_vlan_do_receive(pskb) };
            if another {
                continue 'another_round;
            }
            // SAFETY: VLAN receive processing leaves a live packet pointer.
            skb = unsafe { *pskb };
            if skb.is_null() {
                break 'another_round;
            }
        }

        // SAFETY: The live skb identifies the current receive device.
        let current_dev = unsafe { bindings::rust_helper_rx_skb_dev(skb) };
        // SAFETY: The handler lookup and callback share one RCU read side.
        let handler_result = unsafe { bindings::rust_helper_rx_call_handler(current_dev, pskb) };
        if handler_result >= 0 {
            if !pt_prev.is_null() {
                // SAFETY: The pending protocol owner consumes one ref.
                ret = unsafe { bindings::rust_helper_rx_deliver_skb(skb, pt_prev, orig_dev) };
                pt_prev = ptr::null_mut();
            }

            // SAFETY: The receive handler returns a live packet pointer.
            skb = unsafe { *pskb };
            match handler_result as c_uint {
                RX_HANDLER_CONSUMED => {
                    ret = NET_RX_SUCCESS;
                    break 'another_round;
                }
                RX_HANDLER_ANOTHER => continue 'another_round,
                RX_HANDLER_EXACT => deliver_exact = true,
                RX_HANDLER_PASS => {}
                _ => {
                    // SAFETY: The helper preserves the original fatal check.
                    unsafe { bindings::rust_helper_rx_bug() };
                }
            }
        }

        // SAFETY: The live receive buffer owns its VLAN tag state.
        let vlan_tag_present = unsafe { bindings::rust_helper_rx_vlan_tag_present(skb) };
        let uses_dsa = if vlan_tag_present {
            // SAFETY: The current device remains live through tag validation.
            unsafe {
                bindings::rust_helper_rx_netdev_uses_dsa(bindings::rust_helper_rx_skb_dev(skb))
            }
        } else {
            false
        };
        if vlan_tag_present && !uses_dsa {
            let mut priority_tag_depth = 1;

            loop {
                // SAFETY: The live receive buffer owns its VLAN identifier.
                if unsafe { bindings::rust_helper_rx_vlan_tag_id(skb) } != 0 {
                    // SAFETY: The live skb owns its packet-type state.
                    unsafe { bindings::rust_helper_rx_skb_set_otherhost(skb) };
                // SAFETY: The live receive buffer owns its protocol value.
                } else if unsafe {
                    bindings::rust_helper_rx_eth_type_vlan(bindings::rust_helper_rx_skb_protocol(
                        skb,
                    ))
                } {
                    if priority_tag_depth >= VLAN_MAX_DEPTH {
                        // SAFETY: VLAN nesting exceeded the supported limit.
                        return unsafe { finish_drop(pskb, skb, deliver_exact, DROP_RECURSION) };
                    }
                    priority_tag_depth += 1;
                    // SAFETY: The live skb owns its VLAN acceleration state.
                    unsafe {
                        bindings::rust_helper_rx_vlan_clear_tag(skb);
                        skb = bindings::rust_helper_rx_skb_vlan_untag(skb);
                    }
                    if skb.is_null() {
                        // SAFETY: The caller permits a null replacement.
                        unsafe { *pskb = skb };
                        break 'another_round;
                    }
                    // SAFETY: VLAN untagging replaced the live packet.
                    unsafe { *pskb = skb };

                    // SAFETY: The untagged buffer owns its VLAN metadata.
                    if unsafe { bindings::rust_helper_rx_vlan_do_receive(pskb) } {
                        continue 'another_round;
                    }
                    // SAFETY: VLAN lookup leaves a live packet pointer.
                    skb = unsafe { *pskb };
                    if skb.is_null() {
                        break 'another_round;
                    }
                    continue;
                }
                // Priority code points do not alter the packet type.
                // SAFETY: The buffer is live and owns its VLAN metadata.
                unsafe { bindings::rust_helper_rx_vlan_clear_tag(skb) };
                break;
            }
        }

        // SAFETY: The live receive buffer owns its protocol value.
        let type_ = unsafe { bindings::rust_helper_rx_skb_protocol(skb) };
        // SAFETY: The caller holds RCU while matching protocol handlers.
        unsafe {
            if !deliver_exact {
                let hash = bindings::rust_helper_rx_ptype_hash(type_);
                pt_prev = walk_packet_types(skb, hash, pt_prev, orig_dev, Some(type_), &mut ret);
                let specific = bindings::rust_helper_rx_net_ptype_specific(
                    bindings::rust_helper_rx_skb_dev(skb),
                );
                pt_prev =
                    walk_packet_types(skb, specific, pt_prev, orig_dev, Some(type_), &mut ret);
            }

            pt_prev = walk_packet_types(
                skb,
                ptr::addr_of_mut!((*orig_dev).ptype_specific),
                pt_prev,
                orig_dev,
                Some(type_),
                &mut ret,
            );
            let current_dev = bindings::rust_helper_rx_skb_dev(skb);
            if current_dev != orig_dev {
                pt_prev = walk_packet_types(
                    skb,
                    ptr::addr_of_mut!((*current_dev).ptype_specific),
                    pt_prev,
                    orig_dev,
                    Some(type_),
                    &mut ret,
                );
            }
        }

        if pt_prev.is_null() {
            // SAFETY: The missing-handler path owns the remaining skb.
            ret = unsafe { finish_drop(pskb, skb, deliver_exact, DROP_UNHANDLED) };
        } else {
            // SAFETY: The caller permits a writable protocol-owner result.
            unsafe { *ppt_prev = pt_prev };
        }
        break;
    }

    // The ownership invariant requires keeping the final skb pointer even when
    // generic XDP consumed the packet on a drop action.
    // SAFETY: The caller permits a writable skb pointer.
    unsafe { *pskb = skb };
    ret
}

/// Walks one RCU packet-type list and retains the last match for batched
/// protocol delivery.
///
/// # Safety
///
/// The caller must hold RCU, and every returned packet-type entry must remain
/// live for the duration of the receive path.
unsafe fn walk_packet_types(
    skb: *mut Skb,
    head: *mut ListHead,
    mut pt_prev: *mut PacketType,
    orig_dev: *mut NetDevice,
    type_filter: Option<u16>,
    ret: &mut c_int,
) -> *mut PacketType {
    if head.is_null() || skb.is_null() {
        return pt_prev;
    }

    // SAFETY: The caller holds RCU over the packet-type list and its entries.
    let mut ptype = unsafe { bindings::rust_helper_rx_ptype_next(head, ptr::null_mut()) };
    while !ptype.is_null() {
        // SAFETY: The current packet-type entry remains live under RCU.
        let next = unsafe { bindings::rust_helper_rx_ptype_next(head, ptype) };
        // SAFETY: The current packet-type entry remains live under RCU.
        if type_filter.is_none() || type_filter == Some(unsafe { (*ptype).type_ }) {
            if !pt_prev.is_null() {
                // SAFETY: The pending protocol owner consumes one reference.
                *ret = unsafe { bindings::rust_helper_rx_deliver_skb(skb, pt_prev, orig_dev) };
            }
            pt_prev = ptype;
        }
        ptype = next;
    }
    pt_prev
}

/// Processes one packet into the final protocol owner.
///
/// # Safety
///
/// The caller must hold RCU and transfer one receive buffer.
unsafe fn receive_one_core(skb: *mut Skb, pfmemalloc: bool) -> c_int {
    // SAFETY: The caller supplies a live receive buffer.
    let orig_dev = unsafe { bindings::rust_helper_rx_skb_dev(skb) };
    let mut skb = skb;
    let mut pt_prev = ptr::null_mut();

    // SAFETY: The caller holds RCU and supplies one owned receive buffer.
    let mut ret = unsafe { __netif_receive_skb_core(&mut skb, pfmemalloc, &mut pt_prev) };
    if !pt_prev.is_null() {
        // SAFETY: The selected protocol owner consumes the final reference.
        ret = unsafe { bindings::rust_helper_rx_dispatch_protocol(skb, pt_prev, orig_dev) };
    }
    ret
}

/// Processes a receive buffer without RPS or generic XDP.
///
/// # Safety
///
/// `skb` must be live and the caller must transfer its ownership.
#[export]
unsafe extern "C" fn netif_receive_skb_core(skb: *mut Skb) -> c_int {
    // SAFETY: The caller satisfies the original softirq ownership contract.
    unsafe {
        bindings::rust_helper_rx_rcu_read_lock();
        let ret = receive_one_core(skb, false);
        bindings::rust_helper_rx_rcu_read_unlock();
        ret
    }
}

/// Processes a receive buffer with PFMEMALLOC isolation.
///
/// # Safety
///
/// `skb` must be live and the caller must transfer its ownership.
#[export]
unsafe extern "C" fn __netif_receive_skb(skb: *mut Skb) -> c_int {
    // SAFETY: The helper checks the PFMEMALLOC static key and live skb.
    if unsafe {
        bindings::rust_helper_rx_sk_memalloc_socks() && bindings::rust_helper_rx_skb_pfmemalloc(skb)
    } {
        // SAFETY: PFMEMALLOC isolation only covers the owned receive buffer.
        unsafe {
            let flags = bindings::rust_helper_rx_memalloc_noreclaim_save();
            let ret = receive_one_core(skb, true);
            bindings::rust_helper_rx_memalloc_noreclaim_restore(flags);
            ret
        }
    } else {
        // SAFETY: The caller transfers an ordinary receive buffer.
        unsafe { receive_one_core(skb, false) }
    }
}

/// Dispatches the final protocol owner of one receive batch.
///
/// # Safety
///
/// `head` contains owned skb list entries, and `pt_prev` owns their dispatch.
unsafe fn receive_list_ptype(
    head: *mut ListHead,
    pt_prev: *mut PacketType,
    orig_dev: *mut NetDevice,
) {
    // SAFETY: The caller supplies an initialized owned skb list.
    if pt_prev.is_null() || head.is_null() || unsafe { bindings::rust_helper_rx_list_empty(head) } {
        return;
    }

    // SAFETY: The caller transfers list dispatch to the selected protocol.
    if unsafe { bindings::rust_helper_rx_dispatch_list_protocol(head, pt_prev, orig_dev) } {
        return;
    }

    // SAFETY: The caller supplies an initialized owned skb list.
    let mut skb = unsafe { bindings::rust_helper_rx_list_first(head) };
    while !skb.is_null() {
        // SAFETY: The current list entry remains live until it is detached.
        let next = unsafe { bindings::rust_helper_rx_list_next(head, skb) };
        // SAFETY: The protocol callback consumes this detached list entry.
        unsafe {
            bindings::rust_helper_rx_skb_list_del_init(skb);
            bindings::rust_helper_rx_dispatch_protocol(skb, pt_prev, orig_dev);
        }
        skb = next;
    }
}

/// Processes one PFMEMALLOC-compatible batch through protocol matching.
///
/// # Safety
///
/// `head` contains owned skb list entries.
unsafe fn receive_list_core(head: *mut ListHead, pfmemalloc: bool) {
    let mut pt_curr: *mut PacketType = ptr::null_mut();
    let mut od_curr: *mut NetDevice = ptr::null_mut();
    let mut sublist = MaybeUninit::<ListHead>::uninit();
    // SAFETY: The helper initializes both list links before traversal.
    unsafe { bindings::rust_helper_rx_list_init(sublist.as_mut_ptr()) };

    // SAFETY: The caller supplies an initialized owned skb list.
    let mut skb = unsafe { bindings::rust_helper_rx_list_first(head) };
    while !skb.is_null() {
        // SAFETY: The current list entry remains live until it is detached.
        let next = unsafe { bindings::rust_helper_rx_list_next(head, skb) };
        // SAFETY: The list owns a live receive buffer.
        let orig_dev = unsafe { bindings::rust_helper_rx_skb_dev(skb) };
        let mut pt_prev = ptr::null_mut();

        // SAFETY: The list owns this skb, and the core may replace its pointer.
        unsafe {
            bindings::rust_helper_rx_skb_list_del_init(skb);
            __netif_receive_skb_core(&mut skb, pfmemalloc, &mut pt_prev);
        }
        if !pt_prev.is_null() {
            if pt_curr != pt_prev || od_curr != orig_dev {
                // SAFETY: The previous sublist owns all of its list entries.
                unsafe {
                    receive_list_ptype(sublist.as_mut_ptr(), pt_curr, od_curr);
                    bindings::rust_helper_rx_list_init(sublist.as_mut_ptr());
                }
                pt_curr = pt_prev;
                od_curr = orig_dev;
            }
            // SAFETY: The current sublist accepts this live protocol-owned skb.
            unsafe { bindings::rust_helper_rx_list_add_tail(sublist.as_mut_ptr(), skb) };
        }
        skb = next;
    }

    // SAFETY: The final sublist owns all entries added above.
    unsafe { receive_list_ptype(sublist.as_mut_ptr(), pt_curr, od_curr) };
}

/// Processes a receive batch with PFMEMALLOC sublist isolation.
///
/// # Safety
///
/// `head` contains owned skb list entries.
unsafe fn receive_list(head: *mut ListHead) {
    let mut noreclaim_flags = 0;
    let mut pfmemalloc = false;

    // SAFETY: The caller supplies an initialized owned skb list.
    let mut skb = unsafe { bindings::rust_helper_rx_list_first(head) };
    while !skb.is_null() {
        // SAFETY: The current list entry remains live until a list cut.
        let next = unsafe { bindings::rust_helper_rx_list_next(head, skb) };
        // SAFETY: The helper tests the live skb.
        let this_pfmemalloc = unsafe {
            bindings::rust_helper_rx_sk_memalloc_socks()
                && bindings::rust_helper_rx_skb_pfmemalloc(skb)
        };
        if this_pfmemalloc != pfmemalloc {
            let mut sublist = MaybeUninit::<ListHead>::uninit();
            // SAFETY: The helper initializes the temporary list.
            unsafe { bindings::rust_helper_rx_list_init(sublist.as_mut_ptr()) };
            // SAFETY: The current boundary skb stays live in the outer list.
            unsafe {
                bindings::rust_helper_rx_list_cut_before(sublist.as_mut_ptr(), head, skb);
            }
            // SAFETY: The temporary list was initialized above.
            if unsafe { !bindings::rust_helper_rx_list_empty(sublist.as_mut_ptr()) } {
                // SAFETY: The temporary sublist owns every entry it contains.
                unsafe { receive_list_core(sublist.as_mut_ptr(), pfmemalloc) };
            }
            pfmemalloc = !pfmemalloc;
            // SAFETY: The PFMEMALLOC scope covers the following sublist.
            unsafe {
                if pfmemalloc {
                    noreclaim_flags = bindings::rust_helper_rx_memalloc_noreclaim_save();
                } else {
                    bindings::rust_helper_rx_memalloc_noreclaim_restore(noreclaim_flags);
                }
            }
        }
        skb = next;
    }

    // SAFETY: The caller supplies an initialized owned skb list.
    if unsafe { !bindings::rust_helper_rx_list_empty(head) } {
        // SAFETY: The remaining outer list owns all of its entries.
        unsafe { receive_list_core(head, pfmemalloc) };
    }
    if pfmemalloc {
        // SAFETY: This closes the final PFMEMALLOC scope opened above.
        unsafe { bindings::rust_helper_rx_memalloc_noreclaim_restore(noreclaim_flags) };
    }
}

/// Processes a receive batch after timestamp and RPS handling.
///
/// # Safety
///
/// `head` contains owned skb list entries.
#[export]
unsafe extern "C" fn netif_receive_skb_list_internal(head: *mut ListHead) {
    let mut sublist = MaybeUninit::<ListHead>::uninit();
    // SAFETY: The helper initializes the temporary sublist.
    unsafe { bindings::rust_helper_rx_list_init(sublist.as_mut_ptr()) };

    // SAFETY: The caller supplies an initialized owned skb list.
    let mut skb = unsafe { bindings::rust_helper_rx_list_first(head) };
    while !skb.is_null() {
        // SAFETY: The current list entry remains live until it is detached.
        let next = unsafe { bindings::rust_helper_rx_list_next(head, skb) };
        // SAFETY: Timestamp policy and detachment operate on the owned list.
        unsafe {
            bindings::rust_helper_rx_timestamp_prequeue(skb);
            bindings::rust_helper_rx_skb_list_del_init(skb);
            if !bindings::rust_helper_rx_skb_defer_timestamp(skb) {
                bindings::rust_helper_rx_list_add_tail(sublist.as_mut_ptr(), skb);
            }
        }
        skb = next;
    }
    // SAFETY: The temporary list owns all remaining timestamped packets.
    unsafe { bindings::rust_helper_rx_list_splice_init(sublist.as_mut_ptr(), head) };

    // SAFETY: RPS lookup and list dispatch remain inside one RCU section.
    unsafe {
        bindings::rust_helper_rx_rcu_read_lock();
        if bindings::rust_helper_rx_rps_needed() {
            let mut skb = bindings::rust_helper_rx_list_first(head);
            while !skb.is_null() {
                let next = bindings::rust_helper_rx_list_next(head, skb);
                let mut rflow = ptr::null_mut();
                let cpu = bindings::rust_helper_rx_get_rps_cpu(
                    bindings::rust_helper_rx_skb_dev(skb),
                    skb,
                    &mut rflow,
                );
                if cpu >= 0 {
                    bindings::rust_helper_rx_skb_list_del_init(skb);
                    bindings::rust_helper_rx_enqueue_backlog(skb, cpu, rflow);
                }
                skb = next;
            }
        }
        receive_list(head);
        bindings::rust_helper_rx_rcu_read_unlock();
    }
}

/// Dispatches one receive buffer after RPS and PFMEMALLOC policy.
///
/// # Safety
///
/// `skb` must be live and the caller must transfer its ownership.
#[export]
unsafe extern "C" fn netif_receive_skb(skb: *mut Skb) -> c_int {
    // SAFETY: The caller transfers the receive buffer.
    unsafe {
        bindings::rust_helper_rx_trace_receive_entry(skb);
        bindings::rust_helper_rx_timestamp_prequeue(skb);
        let deferred = bindings::rust_helper_rx_skb_defer_timestamp(skb);
        if deferred {
            bindings::rust_helper_rx_trace_receive_exit(NET_RX_SUCCESS);
            return NET_RX_SUCCESS;
        }

        bindings::rust_helper_rx_rcu_read_lock();
        let ret = if bindings::rust_helper_rx_rps_needed() {
            let mut rflow = ptr::null_mut();
            let cpu = bindings::rust_helper_rx_get_rps_cpu(
                bindings::rust_helper_rx_skb_dev(skb),
                skb,
                &mut rflow,
            );
            if cpu >= 0 {
                bindings::rust_helper_rx_enqueue_backlog(skb, cpu, rflow)
            } else {
                __netif_receive_skb(skb)
            }
        } else {
            __netif_receive_skb(skb)
        };
        bindings::rust_helper_rx_rcu_read_unlock();
        bindings::rust_helper_rx_trace_receive_exit(ret);
        ret
    }
}

/// Dispatches a batch of receive buffers after timestamp and RPS policy.
///
/// # Safety
///
/// `head` contains live, owned skb list entries.
#[export]
unsafe extern "C" fn netif_receive_skb_list(head: *mut ListHead) {
    // SAFETY: The caller supplies an initialized owned skb list.
    if unsafe { bindings::rust_helper_rx_list_empty(head) } {
        return;
    }

    // SAFETY: The helper reads list tracepoint enablement.
    if unsafe { bindings::rust_helper_rx_trace_list_entry_enabled() } {
        // SAFETY: The caller supplies an initialized owned skb list.
        let mut skb = unsafe { bindings::rust_helper_rx_list_first(head) };
        while !skb.is_null() {
            // SAFETY: The current list entry remains live for this iteration.
            let next = unsafe { bindings::rust_helper_rx_list_next(head, skb) };
            // SAFETY: Tracepoint formatting reads the live owned skb.
            unsafe { bindings::rust_helper_rx_trace_list_entry(skb) };
            skb = next;
        }
    }

    // SAFETY: The caller transfers the complete owned list.
    unsafe {
        netif_receive_skb_list_internal(head);
        bindings::rust_helper_rx_trace_list_exit(0);
    }
}
