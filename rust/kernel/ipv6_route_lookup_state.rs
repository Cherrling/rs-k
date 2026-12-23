// SPDX-License-Identifier: GPL-2.0-only

//! Native IPv6 route lookup, cache, PMTU exception, and input-flow state.
//!
//! Rust owns route allocation, FIB callback dispatch, cached and per-CPU
//! route selection, reference acquisition, input next-header flow setup,
//! output policy selection, PMTU exception decisions, and redirect flow
//! handling.
//!
//! C retains FIB tables and programming, route and nexthop layouts, locks,
//! RCU, allocation, reference helpers, packet storage, neighbour and
//! redirect policy, and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::ptr;
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type DstEntry = bindings::dst_entry;
type Fib6Info = bindings::fib6_info;
type Fib6Result = bindings::fib6_result;
type Fib6Table = bindings::fib6_table;
type Flow6 = bindings::flowi6;
type FlowKeys = bindings::flow_keys;
type In6Addr = bindings::in6_addr;
type Ipv6Hdr = bindings::ipv6hdr;
type Net = bindings::net;
type NetDevice = bindings::net_device;
type Rt6Info = bindings::rt6_info;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;

const LOOKUP_F_IFACE: c_int = bindings::RUST_IPV6_ROUTE_LOOKUP_FLAG_IFACE as c_int;
const LOOKUP_F_REACHABLE: c_int = bindings::RUST_IPV6_ROUTE_LOOKUP_FLAG_REACHABLE as c_int;
const LOOKUP_F_HAS_SADDR: c_int = bindings::RUST_IPV6_ROUTE_LOOKUP_FLAG_HAS_SADDR as c_int;
const LOOKUP_F_IGNORE_LINKSTATE: c_int =
    bindings::RUST_IPV6_ROUTE_LOOKUP_FLAG_IGNORE_LINKSTATE as c_int;
const LOOKUP_F_DST_NOREF: c_int = bindings::RUST_IPV6_ROUTE_LOOKUP_FLAG_DST_NOREF as c_int;

const LOOPBACK_IFINDEX: c_int = bindings::LOOPBACK_IFINDEX as c_int;
const ARPHRD_PIMREG: u16 = bindings::ARPHRD_PIMREG as u16;
const IPPROTO_ICMPV6: u8 = bindings::IPPROTO_ICMPV6 as u8;
const IPV6_MIN_MTU: u32 = bindings::IPV6_MIN_MTU;
const FLOWI_FLAG_KNOWN_NH: u8 = bindings::FLOWI_FLAG_KNOWN_NH as u8;
const TUNNEL_INFO_TX: c_uint = bindings::RUST_IPV6_ROUTE_TUNNEL_INFO_TX as c_uint;

const IPV6_ADDR_MULTICAST: c_uint = bindings::IPV6_ADDR_MULTICAST as c_uint;
const IPV6_ADDR_LINKLOCAL: c_uint = bindings::IPV6_ADDR_LINKLOCAL as c_uint;
const RTF_REJECT: u32 = bindings::RTF_REJECT;
const RTF_CACHE: u32 = bindings::RTF_CACHE;
const RTF_PCPU: u32 = bindings::RTF_PCPU;

const ENTRY_ALLOC: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_ALLOC;
const ENTRY_POL_LOOKUP: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_POL_LOOKUP;
const ENTRY_ROUTE_LOOKUP: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_ROUTE_LOOKUP;
const ENTRY_RT6_LOOKUP: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_RT6_LOOKUP;
const ENTRY_POL_ROUTE: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_POL_ROUTE;
const ENTRY_POL_INPUT: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_POL_INPUT;
const ENTRY_INPUT_LOOKUP: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_INPUT_LOOKUP;
const ENTRY_ROUTE_INPUT: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_ROUTE_INPUT;
const ENTRY_POL_OUTPUT: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_POL_OUTPUT;
const ENTRY_OUTPUT_FLAGS: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_OUTPUT_FLAGS;
const ENTRY_PMTU_INTERNAL: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_PMTU_INTERNAL;
const ENTRY_UPDATE_PMTU: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_UPDATE_PMTU;
const ENTRY_REDIRECT: u32 = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_REDIRECT;

const STAGE_ENTRY: u32 = bindings::RUST_IPV6_ROUTE_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_IPV6_ROUTE_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_IPV6_ROUTE_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_IPV6_ROUTE_TEST_STAGE_COMPLETE;

const TRACE_RCU_LOCK: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_RCU_LOCK;
const TRACE_RCU_UNLOCK: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_RCU_UNLOCK;
const TRACE_ALLOC: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_ALLOC;
const TRACE_ALLOC_DONE: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_ALLOC_DONE;
const TRACE_LOOKUP_NODE: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_LOOKUP_NODE;
const TRACE_LOOKUP_CACHE: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_LOOKUP_CACHE;
const TRACE_LOOKUP_CREATE: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_LOOKUP_CREATE;
const TRACE_ROUTE_POL: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_ROUTE_POL;
const TRACE_ROUTE_CACHE: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_ROUTE_CACHE;
const TRACE_ROUTE_PCPU: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_ROUTE_PCPU;
const TRACE_INPUT_LOOKUP: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_INPUT_LOOKUP;
const TRACE_INPUT_FLOW: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_INPUT_FLOW;
const TRACE_INPUT_DST: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_INPUT_DST;
const TRACE_OUTPUT_FLOW: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_OUTPUT_FLOW;
const TRACE_OUTPUT_HOLD: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_OUTPUT_HOLD;
const TRACE_PMTU: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_PMTU;
const TRACE_PMTU_CACHE: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_PMTU_CACHE;
const TRACE_REDIRECT: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_REDIRECT;
const TRACE_REDIRECT_WRITE: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_REDIRECT_WRITE;
const TRACE_SELECT: u32 = bindings::RUST_IPV6_ROUTE_TEST_TRACE_SELECT;

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_IPV6_ROUTE_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_IPV6_ROUTE_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: get_current() returns the current task without taking a reference.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn fail_point(entry: u32, stage: u32) -> bool {
    if !capture_matches()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry
        || FAIL_STAGE
            .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST))]
fn fail_point(_entry: u32, _stage: u32) -> bool {
    false
}

fn rollback(entry: u32) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: u32) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: u32) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: u32) {
    record(entry, STAGE_COMPLETE);
}

fn destination(rt: *mut Rt6Info) -> *mut DstEntry {
    // SAFETY: rt is non-null and its destination is the first member.
    unsafe { ptr::addr_of_mut!((*rt).dst) }
}

unsafe fn rcu_lock() {
    trace(TRACE_RCU_LOCK);
    // SAFETY: The caller establishes one matching read-side critical section.
    unsafe { bindings::rust_helper_ipv6_route_rcu_read_lock() };
}

unsafe fn rcu_unlock() {
    trace(TRACE_RCU_UNLOCK);
    // SAFETY: The caller established the matching read-side critical section.
    unsafe { bindings::rust_helper_ipv6_route_rcu_read_unlock() };
}

unsafe fn hold_route(dst: *mut DstEntry) -> bool {
    // SAFETY: The caller holds RCU protection for a live destination.
    unsafe { bindings::rust_helper_ipv6_route_dst_hold_safe(dst) }
}

unsafe fn hold_route_forced(dst: *mut DstEntry) {
    // SAFETY: The caller selected a live permanent null route.
    unsafe { bindings::rust_helper_ipv6_route_dst_hold(dst) };
}

unsafe fn null_route(net: *mut Net) -> *mut Rt6Info {
    // SAFETY: The live namespace owns the permanent null route.
    unsafe { bindings::rust_helper_ipv6_route_rt6_null(net) }
}

unsafe fn null_fib_route(net: *mut Net) -> *mut Fib6Info {
    // SAFETY: The live namespace owns the permanent null FIB entry.
    unsafe { bindings::rust_helper_ipv6_route_fib6_null(net) }
}

unsafe fn hold_or_null_route(net: *mut Net, route: &mut *mut Rt6Info) -> bool {
    // SAFETY: The caller holds RCU protection for the selected route.
    if unsafe { hold_route(destination(*route)) } {
        return true;
    }

    // SAFETY: The live namespace owns the permanent null route.
    *route = unsafe { null_route(net) };
    // SAFETY: The new null route is permanent and live.
    unsafe { hold_route_forced(destination(*route)) };
    false
}

/// Allocates one IPv6 route destination.
///
/// # Safety
///
/// `net` and `dev` must remain live for the call.
#[export]
unsafe extern "C" fn ip6_dst_alloc(
    net: *mut Net,
    dev: *mut NetDevice,
    flags: c_int,
) -> *mut Rt6Info {
    if !admit(ENTRY_ALLOC) {
        return ptr::null_mut();
    }

    trace(TRACE_ALLOC);
    // SAFETY: The caller supplies live namespace and device objects.
    let allocated = unsafe { bindings::rust_helper_ipv6_route_dst_alloc(net, dev, flags) };
    let rt = allocated.cast::<Rt6Info>();
    if rt.is_null() {
        rollback(ENTRY_ALLOC);
        return rt;
    }

    if !progress(ENTRY_ALLOC) {
        // SAFETY: dst_alloc returned one owned destination reference.
        unsafe { bindings::rust_helper_ipv6_route_dst_release(allocated) };
        return ptr::null_mut();
    }

    // SAFETY: The new route grants exclusive initialization access.
    unsafe {
        bindings::rust_helper_ipv6_route_rt6_info_init(rt);
        bindings::rust_helper_ipv6_route_rt6_stat_alloc(net);
    }
    trace(TRACE_ALLOC_DONE);
    complete(ENTRY_ALLOC);
    rt
}

/// Builds a route clone under RCU and falls back to the namespace null entry.
///
/// # Safety
///
/// `result` must reference a live FIB result under RCU protection.
unsafe fn create_route_rcu(result: *const Fib6Result) -> *mut Rt6Info {
    // SAFETY: The caller supplies a live FIB result.
    let f6i = unsafe { (*result).f6i };
    // SAFETY: The live result owns one live nexthop.
    let nh = unsafe { (*result).nh };
    // SAFETY: A live nexthop owns this device under RCU.
    let dev = unsafe { bindings::rust_helper_ipv6_route_fib6_nh_dev(nh) };

    // SAFETY: The caller holds RCU protection for the FIB entry.
    if unsafe { bindings::rust_helper_ipv6_route_fib6_info_hold_safe(f6i) } {
        // SAFETY: The caller supplies a live FIB entry.
        let flags = unsafe { bindings::rust_helper_ipv6_route_fib6_info_dst_flags(f6i) };
        // SAFETY: The device supplies its live network namespace.
        let net = unsafe { bindings::rust_helper_ipv6_route_dev_net(dev) };
        // SAFETY: The route allocator is the direct Rust entry.
        let nrt = unsafe { bindings::ip6_dst_alloc(net, dev, c_int::from(flags)) };
        if !nrt.is_null() {
            // SAFETY: The new route grants exclusive initialization access.
            unsafe {
                bindings::rust_helper_ipv6_route_rt6_copy_init(nrt, result);
            }
            return nrt;
        }

        // SAFETY: This balance releases the acquired FIB reference after
        // route allocation failed.
        unsafe { bindings::rust_helper_ipv6_route_fib6_info_release(f6i) };
    }

    // SAFETY: The device supplies its live network namespace.
    let net = unsafe { bindings::rust_helper_ipv6_route_dev_net(dev) };
    // SAFETY: The live namespace owns the permanent null route.
    let fallback = unsafe { null_route(net) };
    // SAFETY: The fallback is permanent and must carry its own reference.
    unsafe { hold_route_forced(destination(fallback)) };
    fallback
}

/// Resolves one IPv6 route through the general FIB callback.
///
/// # Safety
///
/// `net`, `table`, and `flow` must remain live under RCU. A non-null `skb`
/// must remain live for the call.
#[export]
unsafe extern "C" fn ip6_pol_route_lookup(
    net: *mut Net,
    table: *mut Fib6Table,
    flow: *mut Flow6,
    skb: *const Skb,
    flags: c_int,
) -> *mut Rt6Info {
    if !admit(ENTRY_POL_LOOKUP) {
        return ptr::null_mut();
    }

    unsafe { rcu_lock() };
    trace(TRACE_LOOKUP_NODE);
    // SAFETY: The caller supplies a live FIB table and flow.
    let mut node = unsafe {
        bindings::rust_helper_ipv6_route_fib6_node_lookup(
            table,
            ptr::addr_of!((*flow).daddr),
            ptr::addr_of!((*flow).saddr),
        )
    };
    let mut result = Fib6Result::default();
    let result_ptr = ptr::addr_of_mut!(result);
    let route = loop {
        // SAFETY: The FIB node and flow are live under RCU.
        result.f6i = unsafe { bindings::rust_helper_ipv6_route_fib6_node_leaf(node) };
        let null_fib = unsafe { null_fib_route(net) };
        if result.f6i.is_null() {
            result.f6i = null_fib;
        } else {
            // SAFETY: The result, flow, and network namespace are live.
            unsafe {
                bindings::rust_helper_ipv6_route_fib6_device_match(
                    net,
                    result_ptr,
                    ptr::addr_of!((*flow).saddr),
                    (*flow).__fl_common.flowic_oif,
                    flags,
                );
            }
        }

        if result.f6i == null_fib {
            // SAFETY: The node and source address are live under RCU.
            node = unsafe {
                bindings::rust_helper_ipv6_route_fib6_backtrack(
                    node,
                    ptr::addr_of_mut!((*flow).saddr),
                )
            };
            if !node.is_null() {
                continue;
            }

            // SAFETY: The namespace owns the permanent null route.
            let route = unsafe { null_route(net) };
            // SAFETY: The permanent null route needs one caller reference.
            unsafe { hold_route_forced(destination(route)) };
            break route;
        }

        if result.fib6_flags & RTF_REJECT != 0 {
            trace(TRACE_LOOKUP_CREATE);
            break unsafe { create_route_rcu(result_ptr) };
        }

        trace(TRACE_SELECT);
        // SAFETY: The result, flow, and optional skb are live under RCU.
        unsafe {
            bindings::rust_helper_ipv6_route_fib6_select_path(
                net,
                result_ptr,
                flow,
                (*flow).__fl_common.flowic_oif,
                (*flow).__fl_common.flowic_oif != 0,
                skb,
                flags,
            );
        }

        trace(TRACE_LOOKUP_CACHE);
        // SAFETY: The selected result and flow remain live under RCU.
        let mut route = unsafe {
            bindings::rust_helper_ipv6_route_fib6_find_cached_rt(
                result_ptr,
                ptr::addr_of!((*flow).daddr),
                ptr::addr_of!((*flow).saddr),
            )
        };
        if route.is_null() {
            trace(TRACE_LOOKUP_CREATE);
            route = unsafe { create_route_rcu(result_ptr) };
        } else {
            let mut held = route;
            // SAFETY: The cache pointer is protected by the RCU section.
            if unsafe { hold_or_null_route(net, &mut held) } {
                // SAFETY: The successful hold protects the destination use
                // update under RCU.
                let now = unsafe { bindings::rust_helper_ipv6_route_jiffies() };
                unsafe {
                    bindings::rust_helper_ipv6_route_dst_use_noref(destination(route), now);
                }
            }
            route = held;
        }
        break route;
    };

    // SAFETY: The result, table, and flow remain live under RCU.
    unsafe {
        bindings::rust_helper_ipv6_route_trace_fib6_table_lookup(net, result_ptr, table, flow);
    }
    unsafe { rcu_unlock() };

    if route.is_null() {
        rollback(ENTRY_POL_LOOKUP);
    } else {
        complete(ENTRY_POL_LOOKUP);
    }
    route
}

/// Resolves one IPv6 route through the configured rule table.
///
/// # Safety
///
/// `net` and `flow` must remain live for the call.
#[export]
unsafe extern "C" fn ip6_route_lookup(
    net: *mut Net,
    flow: *mut Flow6,
    skb: *const Skb,
    flags: c_int,
) -> *mut DstEntry {
    if !admit(ENTRY_ROUTE_LOOKUP) {
        return ptr::null_mut();
    }

    // SAFETY: The general rule helper invokes the direct Rust callback.
    let dst =
        unsafe { bindings::rust_helper_ipv6_route_fib6_rule_lookup_lookup(net, flow, skb, flags) };
    if dst.is_null() {
        rollback(ENTRY_ROUTE_LOOKUP);
    } else {
        complete(ENTRY_ROUTE_LOOKUP);
    }
    dst
}

/// Looks up an IPv6 route from addresses and an optional interface.
///
/// # Safety
///
/// `net`, `daddr`, a non-null `saddr`, and an optional `skb` must remain live
/// for the call.
#[export]
unsafe extern "C" fn rt6_lookup(
    net: *mut Net,
    daddr: *const In6Addr,
    saddr: *const In6Addr,
    oif: c_int,
    skb: *const Skb,
    strict: c_int,
) -> *mut Rt6Info {
    if !admit(ENTRY_RT6_LOOKUP) {
        return ptr::null_mut();
    }

    let mut flags = if strict != 0 { LOOKUP_F_IFACE } else { 0 };
    let mut flow = Flow6::default();
    flow.__fl_common.flowic_oif = oif;
    // SAFETY: The caller supplies a live destination address.
    flow.daddr = unsafe { *daddr };
    if !saddr.is_null() {
        // SAFETY: A non-null source address remains live for the call.
        flow.saddr = unsafe { *saddr };
        flags |= LOOKUP_F_HAS_SADDR;
    }

    // SAFETY: The flow is initialized and the rule helper invokes the direct
    // Rust lookup callback.
    let dst = unsafe {
        bindings::rust_helper_ipv6_route_fib6_rule_lookup_lookup(net, &mut flow, skb, flags)
    };
    if dst.is_null() {
        rollback(ENTRY_RT6_LOOKUP);
        return ptr::null_mut();
    }

    // SAFETY: The returned destination remains live for the call.
    if unsafe { (*dst).error } == 0 {
        complete(ENTRY_RT6_LOOKUP);
        // SAFETY: The destination is a live IPv6 route.
        return unsafe { bindings::rust_helper_ipv6_route_dst_to_rt6(dst) };
    }

    // SAFETY: The lookup transferred one destination reference.
    unsafe { bindings::rust_helper_ipv6_route_dst_release(dst) };
    complete(ENTRY_RT6_LOOKUP);
    ptr::null_mut()
}

/// Resolves one IPv6 route from a FIB table and optional flow state.
///
/// # Safety
///
/// `net`, `table`, and `flow` must remain live for the call. A non-null `skb`
/// must remain live for the call.
#[export]
unsafe extern "C" fn ip6_pol_route(
    net: *mut Net,
    table: *mut Fib6Table,
    oif: c_int,
    flow: *mut Flow6,
    skb: *const Skb,
    flags: c_int,
) -> *mut Rt6Info {
    if !admit(ENTRY_POL_ROUTE) {
        return ptr::null_mut();
    }

    // SAFETY: The namespace policy and caller flags are readable here.
    unsafe {
        bindings::rust_helper_ipv6_route_validate_pol_noref(flags);
    }

    let mut strict = flags & (LOOKUP_F_IFACE | LOOKUP_F_IGNORE_LINKSTATE);
    // SAFETY: The network namespace remains live for the call.
    if unsafe { bindings::rust_helper_ipv6_route_net_forwarding(net) } == 0 {
        strict |= LOOKUP_F_REACHABLE;
    }

    trace(TRACE_ROUTE_POL);
    unsafe { rcu_lock() };
    let mut result = Fib6Result::default();
    let result_ptr = ptr::addr_of_mut!(result);
    // SAFETY: RCU protects the table, flow, and optional skb.
    unsafe {
        bindings::rust_helper_ipv6_route_fib6_table_lookup(
            net, table, oif, flow, result_ptr, strict,
        );
    }

    let null_fib = unsafe { null_fib_route(net) };
    let mut route = ptr::null_mut::<Rt6Info>();
    if result.f6i != null_fib {
        // SAFETY: The successful FIB result owns a live nexthop.
        let have_oif_match = unsafe {
            (*flow).__fl_common.flowic_iif == LOOPBACK_IFINDEX
                && oif == bindings::rust_helper_ipv6_route_fib6_nh_ifindex(result.nh)
        };

        trace(TRACE_SELECT);
        // SAFETY: The FIB result, flow, and optional skb remain live.
        unsafe {
            bindings::rust_helper_ipv6_route_fib6_select_path(
                net,
                result_ptr,
                flow,
                oif,
                have_oif_match,
                skb,
                strict,
            );
        }

        trace(TRACE_ROUTE_CACHE);
        // SAFETY: The selected result and flow remain live under RCU.
        route = unsafe {
            bindings::rust_helper_ipv6_route_fib6_find_cached_rt(
                result_ptr,
                ptr::addr_of!((*flow).daddr),
                ptr::addr_of!((*flow).saddr),
            )
        };

        if route.is_null() {
            // SAFETY: The flow flags are initialized and readable.
            let flow_flags = unsafe { (*flow).__fl_common.flowic_flags };
            // SAFETY: A selected multipath result owns a live nexthop.
            let gateway_family =
                unsafe { bindings::rust_helper_ipv6_route_fib6_nh_gw_family(result.nh) };
            if flow_flags & FLOWI_FLAG_KNOWN_NH != 0 && gateway_family == 0 {
                trace(TRACE_ROUTE_CACHE);
                // SAFETY: The result and destination address remain live.
                route = unsafe {
                    bindings::rust_helper_ipv6_route_rt6_cache_alloc(
                        result_ptr,
                        ptr::addr_of!((*flow).daddr),
                        ptr::null(),
                    )
                };
                if !route.is_null() {
                    // SAFETY: The clone owns one reference and this call
                    // publishes it on the retained uncached list.
                    unsafe {
                        bindings::rust_helper_ipv6_route_rt6_uncached_add(route);
                    }
                    unsafe { rcu_unlock() };
                    complete(ENTRY_POL_ROUTE);
                    return route;
                }
            } else {
                trace(TRACE_ROUTE_PCPU);
                // SAFETY: Per-CPU access is balanced around route selection.
                unsafe {
                    bindings::rust_helper_ipv6_route_local_bh_disable();
                }
                // SAFETY: The result owns this live per-CPU slot.
                route = unsafe { bindings::rust_helper_ipv6_route_rt6_get_pcpu_route(result_ptr) };
                if route.is_null() {
                    // SAFETY: The namespace and result remain live.
                    route = unsafe {
                        bindings::rust_helper_ipv6_route_rt6_make_pcpu_route(net, result_ptr)
                    };
                }
                // SAFETY: This balances the disable above.
                unsafe {
                    bindings::rust_helper_ipv6_route_local_bh_enable();
                }
            }
        }
    }

    if route.is_null() {
        // SAFETY: The live namespace owns the permanent null route.
        route = unsafe { null_route(net) };
    }
    if flags & LOOKUP_F_DST_NOREF == 0 {
        let mut held = route;
        // SAFETY: RCU protects the selected route while this tries to hold it.
        unsafe { hold_or_null_route(net, &mut held) };
        route = held;
    }

    unsafe { rcu_unlock() };
    if route.is_null() {
        rollback(ENTRY_POL_ROUTE);
    } else {
        complete(ENTRY_POL_ROUTE);
    }
    route
}

/// Routes one incoming IPv6 lookup through the input interface index.
///
/// # Safety
///
/// `net`, `table`, and `flow` must remain live under RCU. A non-null `skb`
/// must remain live for the call.
#[export]
unsafe extern "C" fn ip6_pol_route_input(
    net: *mut Net,
    table: *mut Fib6Table,
    flow: *mut Flow6,
    skb: *const Skb,
    flags: c_int,
) -> *mut Rt6Info {
    if !admit(ENTRY_POL_INPUT) || !progress(ENTRY_POL_INPUT) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live flow and FIB objects.
    let route =
        unsafe { ip6_pol_route(net, table, (*flow).__fl_common.flowic_iif, flow, skb, flags) };
    if route.is_null() {
        rollback(ENTRY_POL_INPUT);
    } else {
        complete(ENTRY_POL_INPUT);
    }
    route
}

/// Routes one outgoing IPv6 lookup through the output interface index.
///
/// # Safety
///
/// `net`, `table`, and `flow` must remain live under RCU. A non-null `skb`
/// must remain live for the call.
#[export]
unsafe extern "C" fn ip6_pol_route_output(
    net: *mut Net,
    table: *mut Fib6Table,
    flow: *mut Flow6,
    skb: *const Skb,
    flags: c_int,
) -> *mut Rt6Info {
    if !admit(ENTRY_POL_OUTPUT) || !progress(ENTRY_POL_OUTPUT) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live flow and FIB objects.
    let route =
        unsafe { ip6_pol_route(net, table, (*flow).__fl_common.flowic_oif, flow, skb, flags) };
    if route.is_null() {
        rollback(ENTRY_POL_OUTPUT);
    } else {
        complete(ENTRY_POL_OUTPUT);
    }
    route
}

/// Resolves one incoming IPv6 route from a device and flow.
///
/// # Safety
///
/// `net`, `dev`, and `flow` must remain live for the call. A non-null `skb`
/// must remain live for the call.
#[export]
unsafe extern "C" fn ip6_route_input_lookup(
    net: *mut Net,
    dev: *mut NetDevice,
    flow: *mut Flow6,
    skb: *const Skb,
    flags: c_int,
) -> *mut DstEntry {
    if !admit(ENTRY_INPUT_LOOKUP) {
        return ptr::null_mut();
    }

    let mut lookup_flags = flags;
    // SAFETY: The flow and device are live for this call.
    if unsafe { bindings::rust_helper_ipv6_route_rt6_need_strict(ptr::addr_of!((*flow).daddr)) }
        && unsafe { (*dev).type_ } != ARPHRD_PIMREG
    {
        lookup_flags |= LOOKUP_F_IFACE;
    }

    trace(TRACE_INPUT_LOOKUP);
    // SAFETY: The input rule helper invokes the direct Rust callback.
    let dst = unsafe {
        bindings::rust_helper_ipv6_route_fib6_rule_lookup_input(net, flow, skb, lookup_flags)
    };
    if dst.is_null() {
        rollback(ENTRY_INPUT_LOOKUP);
    } else {
        complete(ENTRY_INPUT_LOOKUP);
    }
    dst
}

/// Builds the input flow and attaches its no-reference IPv6 route to a packet.
///
/// # Safety
///
/// `skb` must remain live for the call. Its network header must contain one
/// complete IPv6 header.
#[export]
unsafe extern "C" fn ip6_route_input(skb: *mut Skb) {
    if !admit(ENTRY_ROUTE_INPUT) {
        return;
    }

    trace(TRACE_INPUT_FLOW);
    // SAFETY: The caller guarantees a complete IPv6 network header.
    let iph = unsafe { bindings::rust_helper_ipv6_route_skb_ipv6_header(skb) };
    // SAFETY: The packet owns a live ingress device.
    let dev = unsafe { bindings::rust_helper_ipv6_route_skb_dev(skb) };
    // SAFETY: The ingress device owns its live network namespace.
    let net = unsafe { bindings::rust_helper_ipv6_route_skb_dev_net(skb) };
    let addresses = unsafe { (*iph).__bindgen_anon_1.__bindgen_anon_1 };
    let mut flow = Flow6::default();
    flow.__fl_common.flowic_iif = unsafe { (*dev).ifindex };
    flow.daddr = addresses.daddr;
    flow.saddr = addresses.saddr;
    flow.flowlabel = unsafe { bindings::rust_helper_ipv6_route_ip6_flowinfo(iph) };
    flow.__fl_common.flowic_mark = unsafe { bindings::rust_helper_ipv6_route_skb_mark(skb) };
    flow.__fl_common.flowic_proto = unsafe { (*iph).nexthdr };

    // SAFETY: The packet metadata remains live for this call.
    let tunnel = unsafe { bindings::rust_helper_ipv6_route_skb_tunnel_info(skb) };
    if !tunnel.is_null() {
        // SAFETY: The tunnel metadata belongs to the live packet.
        let mode = unsafe { bindings::rust_helper_ipv6_route_skb_tunnel_mode(tunnel) };
        if mode as c_uint & TUNNEL_INFO_TX == 0 {
            // SAFETY: The tunnel metadata remains live.
            flow.__fl_common.flowic_tun_key.tun_id =
                unsafe { bindings::rust_helper_ipv6_route_skb_tunnel_tun_id(tunnel) };
        }
    }

    let mut keys = FlowKeys::default();
    // SAFETY: The packet, namespace, flow, and key storage remain live.
    let dissected = unsafe {
        bindings::rust_helper_ipv6_route_fib6_rules_early_flow_dissect(
            net,
            skb,
            &mut flow,
            ptr::addr_of_mut!(keys),
        )
    };
    let keys_ptr = if dissected {
        ptr::addr_of_mut!(keys)
    } else {
        ptr::null_mut()
    };

    if flow.__fl_common.flowic_proto == IPPROTO_ICMPV6 {
        // SAFETY: The initialized flow and optional dissector result remain
        // live for multipath hashing.
        flow.mp_hash = unsafe {
            bindings::rust_helper_ipv6_route_rt6_multipath_hash(net, &flow, skb, keys_ptr)
        };
    }

    // SAFETY: The packet owns the destination reference being replaced.
    unsafe {
        bindings::rust_helper_ipv6_route_skb_dst_drop(skb);
    }
    // SAFETY: The namespace, device, flow, and packet remain live.
    let dst = unsafe {
        ip6_route_input_lookup(
            net,
            dev,
            &mut flow,
            skb,
            LOOKUP_F_HAS_SADDR | LOOKUP_F_DST_NOREF,
        )
    };
    if !dst.is_null() {
        // SAFETY: The selected destination is attached without a new
        // reference, matching the confirmed input flags.
        unsafe {
            bindings::rust_helper_ipv6_route_skb_dst_set_noref(skb, dst);
        }
    }
    trace(TRACE_INPUT_DST);
    complete(ENTRY_ROUTE_INPUT);
}

/// Resolves an output route without taking its destination reference.
///
/// # Safety
///
/// The caller holds RCU protection. `net`, `flow`, and a non-null `sk` must
/// remain live for the call.
unsafe fn route_output_flags_noref(
    net: *mut Net,
    sk: *const Sock,
    flow: *mut Flow6,
    flags: c_int,
) -> *mut DstEntry {
    let address_type =
        unsafe { bindings::rust_helper_ipv6_route_ipv6_addr_type(ptr::addr_of!((*flow).daddr)) };
    if address_type & (IPV6_ADDR_MULTICAST | IPV6_ADDR_LINKLOCAL) != 0 {
        // SAFETY: The link-scope lookup retains its no-reference contract.
        let dst = unsafe { bindings::rust_helper_ipv6_route_l3mdev_link_scope(net, flow) };
        if !dst.is_null() {
            return dst;
        }
    }

    unsafe {
        (*flow).__fl_common.flowic_iif = LOOPBACK_IFINDEX;
    }
    let mut lookup_flags = flags | LOOKUP_F_DST_NOREF;
    let any_src =
        unsafe { bindings::rust_helper_ipv6_route_ipv6_addr_any(ptr::addr_of!((*flow).saddr)) };
    let bound_if = if sk.is_null() {
        0
    } else {
        // SAFETY: The socket is non-null and remains live for this call.
        unsafe { bindings::rust_helper_ipv6_route_sk_bound_dev_if(sk) }
    };
    let needs_iface =
        unsafe { bindings::rust_helper_ipv6_route_rt6_need_strict(ptr::addr_of!((*flow).daddr)) };
    if bound_if != 0 || needs_iface || unsafe { (*flow).__fl_common.flowic_oif != 0 && any_src } {
        lookup_flags |= LOOKUP_F_IFACE;
    }

    if !any_src {
        lookup_flags |= LOOKUP_F_HAS_SADDR;
    } else if !sk.is_null() {
        // SAFETY: The socket remains live for this call.
        lookup_flags |= unsafe { bindings::rust_helper_ipv6_route_sk_srcprefs(sk) } as c_int;
    }

    trace(TRACE_OUTPUT_FLOW);
    // SAFETY: The output rule helper invokes the direct Rust callback.
    unsafe {
        bindings::rust_helper_ipv6_route_fib6_rule_lookup_output(
            net,
            flow,
            ptr::null(),
            lookup_flags,
        )
    }
}

/// Resolves an outgoing IPv6 route and takes or transfers its reference.
///
/// # Safety
///
/// `net` and `flow` must remain live for the call. A non-null `sk` must
/// remain live for the call.
#[export]
unsafe extern "C" fn ip6_route_output_flags(
    net: *mut Net,
    sk: *const Sock,
    flow: *mut Flow6,
    flags: c_int,
) -> *mut DstEntry {
    if !admit(ENTRY_OUTPUT_FLAGS) {
        return ptr::null_mut();
    }

    unsafe { rcu_lock() };
    // SAFETY: RCU protects the namespace, socket, and flow selection.
    let mut dst = unsafe { route_output_flags_noref(net, sk, flow, flags) };
    if dst.is_null() {
        unsafe { rcu_unlock() };
        rollback(ENTRY_OUTPUT_FLAGS);
        return ptr::null_mut();
    }

    // SAFETY: The selected destination remains live under RCU.
    let uncached = unsafe { bindings::rust_helper_ipv6_route_dst_is_uncached(dst) };
    if !uncached && !unsafe { hold_route(dst) } {
        // SAFETY: The namespace owns the permanent fallback destination.
        let fallback = unsafe { null_route(net) };
        // SAFETY: The fallback is permanent and needs its caller reference.
        unsafe { hold_route_forced(destination(fallback)) };
        dst = destination(fallback);
    }
    trace(TRACE_OUTPUT_HOLD);
    unsafe { rcu_unlock() };
    complete(ENTRY_OUTPUT_FLAGS);
    dst
}

/// Updates one IPv6 PMTU exception from packet, socket, or direct input.
///
/// # Safety
///
/// `dst` must reference one live IPv6 destination. A non-null `sk` or `iph`
/// must remain live for the call.
#[export]
unsafe extern "C" fn __ip6_rt_update_pmtu(
    dst: *mut DstEntry,
    sk: *const Sock,
    iph: *const Ipv6Hdr,
    mtu: u32,
    confirm_neigh: bool,
) {
    if !admit(ENTRY_PMTU_INTERNAL) || !progress(ENTRY_PMTU_INTERNAL) {
        return;
    }

    trace(TRACE_PMTU);
    // SAFETY: The caller supplies a live IPv6 destination.
    let rt = unsafe { bindings::rust_helper_ipv6_route_dst_to_rt6(dst) };
    let mut daddr = In6Addr::default();
    let mut saddr = In6Addr::default();
    let mut has_address = false;
    if !iph.is_null() {
        // SAFETY: A non-null IP header remains live for the call.
        let addresses = unsafe { (*iph).__bindgen_anon_1.__bindgen_anon_1 };
        daddr = addresses.daddr;
        saddr = addresses.saddr;
        has_address = true;
    } else if !sk.is_null() {
        // SAFETY: The socket and output address storage remain live.
        unsafe {
            bindings::rust_helper_ipv6_route_sk_pmtu_addresses(sk, &mut daddr, &mut saddr);
        }
        has_address = true;
    }

    if confirm_neigh {
        let daddr_ptr = if has_address {
            ptr::addr_of!(daddr)
        } else {
            ptr::null()
        };
        // SAFETY: The destination and optional address remain live.
        unsafe {
            bindings::rust_helper_ipv6_route_dst_confirm_neigh(dst, daddr_ptr);
        }
    }

    if mtu < IPV6_MIN_MTU {
        complete(ENTRY_PMTU_INTERNAL);
        return;
    }
    // SAFETY: The destination remains live for the call.
    if mtu >= unsafe { bindings::rust_helper_ipv6_route_dst6_mtu(dst) } {
        complete(ENTRY_PMTU_INTERNAL);
        return;
    }

    // SAFETY: The live IPv6 route exposes its current flags.
    let route_flags = unsafe { (*rt).rt6i_flags };
    // SAFETY: This retained pointer read preserves the RCU access contract.
    let from = unsafe { bindings::rust_helper_ipv6_route_rt6_from_rcu(rt) };
    let cache_allowed =
        route_flags & RTF_CACHE == 0 && (route_flags & RTF_PCPU != 0 || !from.is_null());

    if !cache_allowed {
        // SAFETY: The route remains live and the retained operation owns
        // its metric and expiry updates.
        unsafe {
            bindings::rust_helper_ipv6_route_rt6_do_update_pmtu(rt, mtu);
        }
        if route_flags & RTF_CACHE != 0 {
            // SAFETY: The route is a live exception cache entry.
            unsafe {
                bindings::rust_helper_ipv6_route_rt6_update_exception_stamp(rt);
            }
        }
        complete(ENTRY_PMTU_INTERNAL);
        return;
    }

    if has_address {
        unsafe { rcu_lock() };
        let mut result = Fib6Result::default();
        let result_ptr = ptr::addr_of_mut!(result);
        // SAFETY: RCU protects the source FIB entry pointer.
        result.f6i = unsafe { bindings::rust_helper_ipv6_route_rt6_from_rcu(rt) };
        if result.f6i.is_null() {
            unsafe { rcu_unlock() };
            complete(ENTRY_PMTU_INTERNAL);
            return;
        }

        // SAFETY: The source FIB entry is live under RCU.
        unsafe {
            result.fib6_flags = (*result.f6i).fib6_flags;
            result.fib6_type = (*result.f6i).fib6_type;
        }
        // SAFETY: The source FIB entry is live under RCU.
        let source_nh = unsafe { (*result.f6i).nh };
        if !source_nh.is_null() {
            // SAFETY: RCU keeps the nexthop list and route device live.
            let matched = unsafe {
                bindings::rust_helper_ipv6_route_nexthop_fib6_nh_match(
                    result.f6i, dst, rt, result_ptr,
                )
            };
            if !matched {
                unsafe { rcu_unlock() };
                complete(ENTRY_PMTU_INTERNAL);
                return;
            }
        } else {
            // SAFETY: The FIB entry owns its live inline nexthop.
            result.nh = unsafe { bindings::rust_helper_ipv6_route_fib6_info_nh(result.f6i) };
        }
        if result.nh.is_null() {
            // SAFETY: The current path still holds the read-side lock.
            unsafe { rcu_unlock() };
            complete(ENTRY_PMTU_INTERNAL);
            return;
        }

        trace(TRACE_PMTU_CACHE);
        // SAFETY: The result and both exception key addresses are live.
        let exception = unsafe {
            bindings::rust_helper_ipv6_route_rt6_cache_alloc(
                result_ptr,
                ptr::addr_of!(daddr),
                ptr::addr_of!(saddr),
            )
        };
        if !exception.is_null() {
            // SAFETY: The exception clone owns one route reference.
            unsafe {
                bindings::rust_helper_ipv6_route_rt6_do_update_pmtu(exception, mtu);
            }
            // SAFETY: The live result and clone remain valid under RCU.
            if unsafe {
                bindings::rust_helper_ipv6_route_rt6_insert_exception(exception, result_ptr)
            } != 0
            {
                // SAFETY: The failed insertion did not consume the clone.
                unsafe {
                    bindings::rust_helper_ipv6_route_dst_release_immediate(destination(exception));
                }
            }
        }
        unsafe { rcu_unlock() };
    }

    complete(ENTRY_PMTU_INTERNAL);
}

/// Applies an IPv6 PMTU update through a newly resolved output flow.
///
/// # Safety
///
/// `skb` and `net` must remain live for the call. `skb->data` must contain
/// one complete IPv6 header.
#[export]
unsafe extern "C" fn ip6_update_pmtu(
    skb: *mut Skb,
    net: *mut Net,
    mtu: u32,
    oif: c_int,
    mark: u32,
    uid: bindings::kuid_t,
) {
    if !admit(ENTRY_UPDATE_PMTU) || !progress(ENTRY_UPDATE_PMTU) {
        return;
    }

    // SAFETY: The packet contains one live IPv6 header.
    let iph = unsafe { bindings::rust_helper_ipv6_route_skb_ipv6_header(skb) };
    let addresses = unsafe { (*iph).__bindgen_anon_1.__bindgen_anon_1 };
    let mut flow = Flow6::default();
    flow.__fl_common.flowic_oif = oif;
    // SAFETY: The packet and namespace remain live for mark selection.
    let packet_mark = unsafe { bindings::rust_helper_ipv6_route_skb_mark(skb) };
    let reflect_mark = unsafe { bindings::rust_helper_ipv6_route_net_fwmark_reflect(net) };
    flow.__fl_common.flowic_mark = if mark != 0 {
        mark
    } else if reflect_mark {
        packet_mark
    } else {
        0
    };
    flow.daddr = addresses.daddr;
    flow.saddr = addresses.saddr;
    // SAFETY: The packet contains a live IPv6 header.
    flow.flowlabel = unsafe { bindings::rust_helper_ipv6_route_ip6_flowinfo(iph) };
    flow.__fl_common.flowic_uid = uid;

    trace(TRACE_PMTU);
    // SAFETY: The initialized flow and live namespace select an output route.
    let dst = unsafe { ip6_route_output_flags(net, ptr::null(), &mut flow, 0) };
    if !dst.is_null() {
        // SAFETY: The destination belongs to the resolved route.
        if unsafe { (*dst).error } == 0 {
            // SAFETY: The route, packet header, and namespace remain live.
            unsafe {
                __ip6_rt_update_pmtu(dst, ptr::null(), iph, u32::from_be(mtu), true);
            }
        }
        // SAFETY: Route lookup transferred one destination reference.
        unsafe {
            bindings::rust_helper_ipv6_route_dst_release(dst);
        }
    }
    complete(ENTRY_UPDATE_PMTU);
}

/// Applies an IPv6 ICMP redirect through a freshly resolved route.
///
/// # Safety
///
/// `skb` and `net` must remain live for the call. `skb->data` and the active
/// transport header must describe complete IPv6 and redirect headers.
#[export]
unsafe extern "C" fn ip6_redirect(
    skb: *mut Skb,
    net: *mut Net,
    oif: c_int,
    mark: u32,
    uid: bindings::kuid_t,
) {
    if !admit(ENTRY_REDIRECT) || !progress(ENTRY_REDIRECT) {
        return;
    }

    // SAFETY: The packet contains one live IPv6 header.
    let iph = unsafe { bindings::rust_helper_ipv6_route_skb_ipv6_header(skb) };
    let addresses = unsafe { (*iph).__bindgen_anon_1.__bindgen_anon_1 };
    let mut flow = Flow6::default();
    flow.__fl_common.flowic_iif = LOOPBACK_IFINDEX;
    flow.__fl_common.flowic_oif = oif;
    flow.__fl_common.flowic_mark = mark;
    flow.daddr = addresses.daddr;
    flow.saddr = addresses.saddr;
    // SAFETY: The packet contains a live IPv6 header.
    flow.flowlabel = unsafe { bindings::rust_helper_ipv6_route_ip6_flowinfo(iph) };
    flow.__fl_common.flowic_uid = uid;

    trace(TRACE_REDIRECT);
    // SAFETY: The initialized flow, packet, and namespace remain live.
    let dst = unsafe {
        bindings::rust_helper_ipv6_route_route_redirect_lookup(
            net,
            &flow,
            skb,
            ptr::addr_of!(addresses.saddr),
        )
    };
    if !dst.is_null() {
        // SAFETY: The resolved destination, packet, and flow remain live.
        unsafe {
            bindings::rust_helper_ipv6_route_rt6_do_redirect(dst, ptr::null_mut(), skb);
        }
        trace(TRACE_REDIRECT_WRITE);
        // SAFETY: Route lookup transferred one destination reference.
        unsafe {
            bindings::rust_helper_ipv6_route_dst_release(dst);
        }
    }
    complete(ENTRY_REDIRECT);
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Resets every Rust route-state KUnit counter and failure selector.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    for trace_entry in &TRACE_LOG {
        trace_entry.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Selects whether route records are visible outside an active task capture.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Activates or clears observation of the current KUnit task.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_capture(active: bool) {
    if active {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    }
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Arms one failure at the requested direct entry and state-machine stage.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_fail_next(entry: u32, stage: u32) {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return;
    }
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns the number of consumed failure selectors.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns one entry-and-stage record count.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns the number of retained operation trace records.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

#[cfg(CONFIG_IPV6_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns one retained operation trace record.
#[export]
extern "C" fn rust_ipv6_route_lookup_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
