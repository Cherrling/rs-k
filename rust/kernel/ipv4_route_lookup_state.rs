// SPDX-License-Identifier: GPL-2.0-only

//! Native IPv4 output route lookup, cache, and PMTU exception state.
//!
//! Rust owns output flow admission, local and multicast route selection,
//! route-cache validation, cached-route reference acquisition, route
//! construction decisions, XFRM handoff, and PMTU exception decisions.
//!
//! C retains FIB tables and programming, routing and exception layouts,
//! locks, RCU, allocator operations, reference helpers, neighbour and
//! redirect policy, packet parsing, and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::ptr;
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type DstEntry = bindings::dst_entry;
type FibResult = bindings::fib_result;
type Flow4 = bindings::flowi4;
type Net = bindings::net;
type NetDevice = bindings::net_device;
type Rtable = bindings::rtable;
type Skb = bindings::sk_buff;

const RTCF_LOCAL: c_uint = bindings::RTCF_LOCAL as c_uint;
const RTCF_BROADCAST: c_uint = bindings::RTCF_BROADCAST as c_uint;
const RTCF_MULTICAST: c_uint = bindings::RTCF_MULTICAST as c_uint;

const RTN_UNICAST: u8 = bindings::RTN_UNICAST as u8;
const RTN_LOCAL: u8 = bindings::RTN_LOCAL as u8;
const RTN_BROADCAST: u8 = bindings::RTN_BROADCAST as u8;
const RTN_MULTICAST: u8 = bindings::RTN_MULTICAST as u8;

const RT_SCOPE_LINK: u8 = bindings::rt_scope_t_RT_SCOPE_LINK as u8;
const RT_SCOPE_HOST: u8 = bindings::rt_scope_t_RT_SCOPE_HOST as u8;

const LOOPBACK_IFINDEX: c_int = bindings::LOOPBACK_IFINDEX as c_int;
const IPPROTO_IGMP: u8 = bindings::IPPROTO_IGMP as u8;
const FLOWI_FLAG_ANYSRC: u8 = bindings::FLOWI_FLAG_ANYSRC as u8;
const FLOWI_FLAG_KNOWN_NH: u8 = bindings::FLOWI_FLAG_KNOWN_NH as u8;
const DST_OBSOLETE_FORCE_CHK: u32 = bindings::DST_OBSOLETE_FORCE_CHK as u32;

const ADDR_MULTICAST: c_uint = bindings::RUST_IPV4_ROUTE_ADDR_MULTICAST as c_uint;
const ADDR_LBCAST: c_uint = bindings::RUST_IPV4_ROUTE_ADDR_LBCAST as c_uint;
const ADDR_LOOPBACK: c_uint = bindings::RUST_IPV4_ROUTE_ADDR_LOOPBACK as c_uint;
const ADDR_ZERONET: c_uint = bindings::RUST_IPV4_ROUTE_ADDR_ZERONET as c_uint;
const ADDR_LOCAL_MULTICAST: c_uint = bindings::RUST_IPV4_ROUTE_ADDR_LOCAL_MULTICAST as c_uint;

const DEV_LOOPBACK: c_uint = bindings::RUST_IPV4_ROUTE_DEV_LOOPBACK as c_uint;
const DEV_UP: c_uint = bindings::RUST_IPV4_ROUTE_DEV_UP as c_uint;
const DEV_L3_MASTER: c_uint = bindings::RUST_IPV4_ROUTE_DEV_L3_MASTER as c_uint;

const INDEV_ROUTE_LOCALNET: c_uint = bindings::RUST_IPV4_ROUTE_INDEV_ROUTE_LOCALNET as c_uint;
const INDEV_NOXFRM: c_uint = bindings::RUST_IPV4_ROUTE_INDEV_NOXFRM as c_uint;
const INDEV_MFORWARD: c_uint = bindings::RUST_IPV4_ROUTE_INDEV_MFORWARD as c_uint;

const STAT_OUT_SLOW_TOT: u32 = bindings::RUST_IPV4_ROUTE_STAT_OUT_SLOW_TOT;
const STAT_OUT_SLOW_MC: u32 = bindings::RUST_IPV4_ROUTE_STAT_OUT_SLOW_MC;

const ENTRY_ALLOC: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_ALLOC;
const ENTRY_MKROUTE: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_MKROUTE;
const ENTRY_HASH_RCU: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_HASH_RCU;
const ENTRY_HASH: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_HASH;
const ENTRY_FLOW: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_FLOW;
const ENTRY_UPDATE_PMTU: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_UPDATE_PMTU;
const ENTRY_PMTU: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_PMTU;
const ENTRY_REDIRECT: u32 = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_REDIRECT;

const STAGE_ENTRY: u32 = bindings::RUST_IPV4_ROUTE_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_IPV4_ROUTE_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_IPV4_ROUTE_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_IPV4_ROUTE_TEST_STAGE_COMPLETE;

const TRACE_RCU_LOCK: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_RCU_LOCK;
const TRACE_RCU_UNLOCK: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_RCU_UNLOCK;
const TRACE_ALLOC: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_ALLOC;
const TRACE_ALLOC_DONE: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_ALLOC_DONE;
const TRACE_ROUTE_CHECK: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_ROUTE_CHECK;
const TRACE_ROUTE_CACHE: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_ROUTE_CACHE;
const TRACE_ROUTE_SUCCESS: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_ROUTE_SUCCESS;
const TRACE_LOOKUP: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_LOOKUP;
const TRACE_FIB: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_FIB;
const TRACE_FLOW_OIF: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_FLOW_OIF;
const TRACE_XFRM: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_XFRM;
const TRACE_RELEASE: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_RELEASE;
const TRACE_PMTU: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_PMTU;
const TRACE_PMTU_WRITE: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_PMTU_WRITE;
const TRACE_REDIRECT: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_REDIRECT;
const TRACE_REDIRECT_WRITE: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_REDIRECT_WRITE;
const TRACE_SELECT: u32 = bindings::RUST_IPV4_ROUTE_TEST_TRACE_SELECT;

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_IPV4_ROUTE_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_IPV4_ROUTE_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: get_current() returns the current task without taking a reference.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST))]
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

fn error(error: c_int) -> *mut Rtable {
    // SAFETY: The helper constructs the standard kernel error pointer.
    unsafe { bindings::rust_helper_ipv4_route_error(error) }
}

fn is_error<T>(pointer: *const T) -> bool {
    // SAFETY: The helper only compares the pointer value with ERR_PTR bounds.
    unsafe { bindings::rust_helper_ipv4_route_is_error(pointer.cast()) }
}

fn address_class(address: u32) -> c_uint {
    // SAFETY: Address classification only reads the supplied value.
    unsafe { bindings::rust_helper_ipv4_route_addr_class(address) }
}

fn device_class(device: *mut NetDevice) -> c_uint {
    // SAFETY: A non-null device is live under the route caller's reference
    // or RCU protection.
    unsafe { bindings::rust_helper_ipv4_route_dev_class(device) }
}

fn in_device_class(in_dev: *mut bindings::in_device) -> c_uint {
    // SAFETY: A non-null in_device is live under the supplied RCU protection.
    unsafe { bindings::rust_helper_ipv4_route_in_dev_class(in_dev) }
}

unsafe fn rcu_lock() {
    trace(TRACE_RCU_LOCK);
    // SAFETY: The caller establishes one matching RCU read-side critical
    // section in the current task or interrupt context.
    unsafe { bindings::rust_helper_ipv4_route_rcu_read_lock() };
}

unsafe fn rcu_unlock() {
    trace(TRACE_RCU_UNLOCK);
    // SAFETY: The caller established the matching route RCU read-side
    // critical section.
    unsafe { bindings::rust_helper_ipv4_route_rcu_read_unlock() };
}

unsafe fn route_put(rt: *mut Rtable) {
    trace(TRACE_RELEASE);
    // SAFETY: The caller transfers one live IPv4 route reference.
    unsafe { bindings::rust_helper_ipv4_route_put(rt) };
}

fn route_cache_valid(rt: *mut Rtable) -> bool {
    if rt.is_null() {
        return false;
    }

    // SAFETY: The cache entry remains protected by the caller's RCU section.
    let obsolete = unsafe { bindings::rust_helper_ipv4_route_dst_obsolete_read(rt) };
    // SAFETY: The cache entry remains protected by the caller's RCU section.
    let current = unsafe { bindings::rust_helper_ipv4_route_current_genid(rt) };
    // SAFETY: The non-null route is protected by the caller's RCU section.
    let recorded = unsafe { (*rt).rt_genid };

    obsolete as u32 == DST_OBSOLETE_FORCE_CHK && recorded == current
}

/// Allocates and initializes one IPv4 route object.
///
/// # Safety
///
/// `dev` must reference a live network device for the duration of the call.
#[export]
unsafe extern "C" fn rt_dst_alloc(
    dev: *mut NetDevice,
    flags: c_uint,
    route_type: u16,
    noxfrm: bool,
) -> *mut Rtable {
    if !admit(ENTRY_ALLOC) {
        return core::ptr::null_mut();
    }

    trace(TRACE_ALLOC);
    // SAFETY: The caller supplies a live network device.
    let allocated = unsafe { bindings::rust_helper_ipv4_route_dst_alloc(dev, noxfrm) };
    let rt = allocated.cast::<Rtable>();
    if rt.is_null() {
        rollback(ENTRY_ALLOC);
        return rt;
    }

    if !progress(ENTRY_ALLOC) {
        // SAFETY: The allocation above created one owned route reference.
        unsafe { bindings::rust_helper_ipv4_route_put(rt) };
        return core::ptr::null_mut();
    }

    // SAFETY: The non-null route was created by dst_alloc with this rtable
    // destination type.
    let genid = unsafe { bindings::rust_helper_ipv4_route_rt_genid(dev) };
    // SAFETY: The route allocation returned exclusive construction access.
    unsafe {
        (*rt).rt_genid = genid;
        (*rt).rt_flags = flags;
        (*rt).rt_type = route_type;
        (*rt).rt_is_input = 0;
        (*rt).rt_iif = 0;
        (*rt).rt_uses_gateway = 0;
        (*rt).rt_gw_family = 0;
        (*rt).__bindgen_anon_1.rt_gw4 = 0;
        bindings::rust_helper_ipv4_route_rt_clear_pmtu(rt);
        bindings::rust_helper_ipv4_route_set_default_output(rt);
        if flags & RTCF_LOCAL != 0 {
            bindings::rust_helper_ipv4_route_set_local_input(rt);
        }
    }

    trace(TRACE_ALLOC_DONE);
    complete(ENTRY_ALLOC);
    rt
}

/// Builds a new IPv4 output route after FIB and flow classification.
///
/// # Safety
///
/// `res`, `fl4`, and `dev_out` must remain live for the call. The caller
/// holds an RCU read lock for route, device, and FIB result lifetime.
#[export]
unsafe extern "C" fn __mkroute_output(
    res: *const FibResult,
    fl4: *const Flow4,
    orig_oif: c_int,
    dev_out: *mut NetDevice,
    mut flags: c_uint,
) -> *mut Rtable {
    if !admit(ENTRY_MKROUTE) {
        return error(-(bindings::EAGAIN as c_int));
    }

    trace(TRACE_ROUTE_CHECK);
    // SAFETY: The caller supplies live output-device state under RCU.
    let in_dev = unsafe { bindings::rust_helper_ipv4_route_in_dev_get_rcu(dev_out) };
    if in_dev.is_null() {
        rollback(ENTRY_MKROUTE);
        return error(-(bindings::EINVAL as c_int));
    }

    let in_policy = in_device_class(in_dev);
    let dev_class = device_class(dev_out);
    // SAFETY: The caller supplies live res, flow, and output device state.
    let source_class = unsafe { address_class((*fl4).saddr) };
    if in_policy & INDEV_ROUTE_LOCALNET == 0
        && source_class & ADDR_LOOPBACK != 0
        && dev_class & DEV_LOOPBACK == 0
        && dev_class & DEV_L3_MASTER == 0
    {
        rollback(ENTRY_MKROUTE);
        return error(-(bindings::EINVAL as c_int));
    }

    // SAFETY: The caller supplies live FIB and flow state.
    let mut route_type = unsafe { (*res).type_ };
    // SAFETY: The caller supplies live FIB state.
    let mut fi = unsafe { (*res).fi };
    // SAFETY: The caller supplies live flow state.
    let destination_class = unsafe { address_class((*fl4).daddr) };

    if destination_class & ADDR_LBCAST != 0 {
        route_type = RTN_BROADCAST;
        fi = ptr::null_mut();
    } else if destination_class & ADDR_MULTICAST != 0 {
        route_type = RTN_MULTICAST;
    } else if destination_class & ADDR_ZERONET != 0 {
        rollback(ENTRY_MKROUTE);
        return error(-(bindings::EINVAL as c_int));
    }

    if dev_class & DEV_LOOPBACK != 0 {
        flags |= RTCF_LOCAL;
    }

    let mut do_cache = true;
    if route_type == RTN_BROADCAST {
        flags |= RTCF_BROADCAST | RTCF_LOCAL;
    } else if route_type == RTN_MULTICAST {
        flags |= RTCF_MULTICAST | RTCF_LOCAL;
        // SAFETY: The caller supplies live multicast and flow state.
        let local = unsafe {
            bindings::rust_helper_ipv4_route_ip_check_mc_rcu(
                in_dev,
                (*fl4).daddr,
                (*fl4).saddr,
                (*fl4).__fl_common.flowic_proto,
            )
        };
        if local {
            do_cache = false;
        } else {
            flags &= !RTCF_LOCAL;
        }

        // SAFETY: A non-null fi is an active FIB result; res is live.
        if !fi.is_null() && unsafe { (*res).prefixlen } < 4 {
            fi = ptr::null_mut();
        }
    } else if route_type == RTN_LOCAL
        && orig_oif != 0
        // SAFETY: dev_out is live under RCU.
        && orig_oif != unsafe { (*dev_out).ifindex }
    {
        do_cache = false;
    }

    let mut fnhe = ptr::null_mut();
    do_cache &= !fi.is_null();
    if !fi.is_null() {
        // SAFETY: The caller supplies a live FIB result.
        let nhc = unsafe { bindings::rust_helper_ipv4_route_fib_result_nhc(res) };
        // SAFETY: nc is live and the route contains RCU exception storage.
        fnhe = unsafe { bindings::rust_helper_ipv4_route_find_exception(nhc, (*fl4).daddr) };

        if do_cache {
            // SAFETY: The caller supplies live flow flags and FIB state.
            let known_nh = unsafe { (*fl4).__fl_common.flowic_flags & FLOWI_FLAG_KNOWN_NH != 0 };
            // SAFETY: The FIB nexthop is live under RCU.
            let gateway_link = unsafe { bindings::rust_helper_ipv4_route_nhc_gateway_link(nhc) };
            if fnhe.is_null() && known_nh && !gateway_link {
                do_cache = false;
            } else {
                trace(TRACE_ROUTE_CACHE);
                let cached = if fnhe.is_null() {
                    // SAFETY: The nexthop is live under RCU.
                    unsafe { bindings::rust_helper_ipv4_route_nhc_pcpu_output_rt(nhc) }
                } else {
                    // SAFETY: The exception is live under RCU.
                    unsafe { bindings::rust_helper_ipv4_route_exception_output_rt(fnhe) }
                };

                if route_cache_valid(cached) {
                    // SAFETY: A valid cache entry can acquire its reference
                    // only while RCU prevents final destruction.
                    let held = unsafe {
                        bindings::rust_helper_ipv4_route_dst_hold_safe(cached.cast::<DstEntry>())
                    };
                    if held {
                        trace(TRACE_ROUTE_SUCCESS);
                        complete(ENTRY_MKROUTE);
                        return cached;
                    }
                }
            }
        }
    }

    if !progress(ENTRY_MKROUTE) {
        return error(-(bindings::EAGAIN as c_int));
    }

    trace(TRACE_ROUTE_CHECK);
    let noxfrm = in_policy & INDEV_NOXFRM != 0;
    // SAFETY: rt_dst_alloc is the separately audited native Rust entry.
    let rt = unsafe { bindings::rt_dst_alloc(dev_out, flags, u16::from(route_type), noxfrm) };
    if rt.is_null() {
        rollback(ENTRY_MKROUTE);
        return error(-(bindings::ENOBUFS as c_int));
    }

    // SAFETY: The new route grants exclusive construction access.
    unsafe {
        (*rt).rt_iif = orig_oif;
        bindings::rust_helper_ipv4_route_stat_increment(STAT_OUT_SLOW_TOT);
    }

    if flags & (RTCF_BROADCAST | RTCF_MULTICAST) != 0 {
        if flags & RTCF_LOCAL != 0 && dev_class & DEV_LOOPBACK == 0 {
            // SAFETY: The new route is exclusively owned by this entry.
            unsafe {
                bindings::rust_helper_ipv4_route_set_multicast_output(rt);
                bindings::rust_helper_ipv4_route_stat_increment(STAT_OUT_SLOW_MC);
            }
        }

        #[cfg(CONFIG_IP_MROUTE)]
        if route_type == RTN_MULTICAST
            && in_policy & INDEV_MFORWARD != 0
            && destination_class & ADDR_LOCAL_MULTICAST == 0
        {
            // SAFETY: The new route is exclusively owned by this entry.
            unsafe {
                bindings::rust_helper_ipv4_route_set_mroute_callbacks(rt);
            }
        }
    }

    // SAFETY: The route, FIB result, and exception remain live for the
    // nexthop attachment operation.
    unsafe {
        bindings::rust_helper_ipv4_route_rt_set_nexthop(
            rt,
            (*fl4).daddr,
            res,
            fnhe,
            fi,
            u16::from(route_type),
            0,
            do_cache,
        );
        bindings::rust_helper_ipv4_route_lwtunnel_set_redirect(rt);
    }

    trace(TRACE_ROUTE_SUCCESS);
    complete(ENTRY_MKROUTE);
    rt
}

/// Resolves one IPv4 output route while RCU protection is held.
///
/// # Safety
///
/// `net`, `fl4`, and `res` must remain live for the call. The caller holds
/// an RCU read lock and a non-null `skb` must remain live for the scan.
#[export]
unsafe extern "C" fn ip_route_output_key_hash_rcu(
    net: *mut Net,
    fl4: *mut Flow4,
    res: *mut FibResult,
    skb: *const Skb,
) -> *mut Rtable {
    if !admit(ENTRY_HASH_RCU) {
        return error(-(bindings::EAGAIN as c_int));
    }

    // SAFETY: The caller supplies a live mutable flow object.
    let mut original_oif = unsafe { (*fl4).__fl_common.flowic_oif };
    // SAFETY: The caller supplies a live flow object.
    let mut source = unsafe { (*fl4).saddr };
    // SAFETY: The caller supplies a live flow object.
    let mut destination = unsafe { (*fl4).daddr };
    let mut dev_out = ptr::null_mut();
    let mut flags = 0;

    if source != 0 {
        let source_class = address_class(source);
        if source_class & (ADDR_MULTICAST | ADDR_LBCAST) != 0 {
            rollback(ENTRY_HASH_RCU);
            return error(-(bindings::EINVAL as c_int));
        }

        if original_oif == 0 {
            let destination_class = address_class(destination);
            if destination_class & (ADDR_MULTICAST | ADDR_LBCAST) != 0 {
                // SAFETY: The network namespace is live for the call.
                dev_out = unsafe { bindings::rust_helper_ipv4_route_ip_dev_find(net, source) };
                if dev_out.is_null() {
                    rollback(ENTRY_HASH_RCU);
                    return error(-(bindings::ENETUNREACH as c_int));
                }
                // SAFETY: dev_out is live under RCU.
                let selected_ifindex = unsafe { (*dev_out).ifindex };
                // SAFETY: The caller supplies a mutable flow object.
                unsafe {
                    (*fl4).__fl_common.flowic_oif = selected_ifindex;
                }
                trace(TRACE_ROUTE_CHECK);
                // SAFETY: The selected device and flow remain live under RCU.
                let rt =
                    unsafe { bindings::__mkroute_output(res, fl4, original_oif, dev_out, flags) };
                if is_error(rt) {
                    rollback(ENTRY_HASH_RCU);
                } else {
                    complete(ENTRY_HASH_RCU);
                }
                return rt;
            }
        }

        // SAFETY: The flow is live and was initialized by the caller.
        let flags_common = unsafe { (*fl4).__fl_common.flowic_flags };
        if flags_common & FLOWI_FLAG_ANYSRC == 0 {
            // SAFETY: The network namespace is live for the call.
            let source_dev = unsafe { bindings::rust_helper_ipv4_route_ip_dev_find(net, source) };
            if source_dev.is_null() {
                rollback(ENTRY_HASH_RCU);
                return error(-(bindings::ENETUNREACH as c_int));
            }
        }
    }

    // SAFETY: The caller supplies a live mutable flow object.
    let current_oif = unsafe { (*fl4).__fl_common.flowic_oif };
    if current_oif != 0 {
        // SAFETY: The network namespace is live for the call.
        dev_out = unsafe { bindings::rust_helper_ipv4_route_dev_by_index_rcu(net, current_oif) };
        if dev_out.is_null() {
            rollback(ENTRY_HASH_RCU);
            return error(-(bindings::ENODEV as c_int));
        }

        let dev_class = device_class(dev_out);
        // SAFETY: dev_out is live under RCU.
        let in_dev = unsafe { bindings::rust_helper_ipv4_route_in_dev_get_rcu(dev_out) };
        if dev_class & DEV_UP == 0 || in_dev.is_null() {
            rollback(ENTRY_HASH_RCU);
            return error(-(bindings::ENETUNREACH as c_int));
        }

        let destination_class = address_class(destination);
        // SAFETY: The flow is live and caller-owned.
        let protocol = unsafe { (*fl4).__fl_common.flowic_proto };
        if destination_class & ADDR_LOCAL_MULTICAST != 0
            || destination_class & ADDR_LBCAST != 0
            || protocol == IPPROTO_IGMP
        {
            if source == 0 {
                // SAFETY: dev_out is live under RCU; device address selection
                // uses the retained address-store layout.
                source = unsafe {
                    bindings::rust_helper_ipv4_route_inet_select_addr(dev_out, 0, RT_SCOPE_LINK)
                };
                // SAFETY: The caller supplies a mutable flow object.
                unsafe { (*fl4).saddr = source };
            }
            trace(TRACE_ROUTE_CHECK);
            // SAFETY: dev_out and flow remain live under RCU.
            let rt = unsafe { bindings::__mkroute_output(res, fl4, original_oif, dev_out, flags) };
            if is_error(rt) {
                rollback(ENTRY_HASH_RCU);
            } else {
                complete(ENTRY_HASH_RCU);
            }
            return rt;
        }

        if source == 0 {
            if destination_class & ADDR_MULTICAST != 0 {
                // SAFETY: dev_out is live under RCU.
                let flow_scope = unsafe { (*fl4).__fl_common.flowic_scope };
                source = unsafe {
                    bindings::rust_helper_ipv4_route_inet_select_addr(dev_out, 0, flow_scope)
                };
                // SAFETY: The caller supplies a mutable flow object.
                unsafe { (*fl4).saddr = source };
            } else if destination == 0 {
                // SAFETY: dev_out is live under RCU.
                source = unsafe {
                    bindings::rust_helper_ipv4_route_inet_select_addr(dev_out, 0, RT_SCOPE_HOST)
                };
                // SAFETY: The caller supplies a mutable flow object.
                unsafe { (*fl4).saddr = source };
            }
        }
    }

    if destination == 0 {
        destination = source;
        if destination == 0 {
            destination = u32::to_be(0x7f00_0001);
            source = destination;
        }
        // SAFETY: The caller supplies a mutable flow object.
        unsafe {
            (*fl4).saddr = source;
            (*fl4).daddr = destination;
            (*fl4).__fl_common.flowic_oif = LOOPBACK_IFINDEX;
        }
        // SAFETY: The network namespace is live for the call.
        dev_out = unsafe { bindings::rust_helper_ipv4_route_loopback_dev(net) };
        // SAFETY: res is live and mutable for the call.
        unsafe { (*res).type_ = RTN_LOCAL };
        flags |= RTCF_LOCAL;
        trace(TRACE_ROUTE_CHECK);
        // SAFETY: dev_out and flow remain live.
        let rt = unsafe { bindings::__mkroute_output(res, fl4, original_oif, dev_out, flags) };
        if is_error(rt) {
            rollback(ENTRY_HASH_RCU);
        } else {
            complete(ENTRY_HASH_RCU);
        }
        return rt;
    }

    trace(TRACE_FIB);
    // SAFETY: FIB owns the routing tables and returns a borrowed result under
    // the caller's RCU protection.
    let result = unsafe { bindings::rust_helper_ipv4_route_fib_lookup(net, fl4, res) };
    if result != 0 {
        // SAFETY: The caller supplies a mutable FIB result.
        unsafe {
            (*res).fi = ptr::null_mut();
            (*res).table = ptr::null_mut();
        }

        // SAFETY: The flow and output device remain live.
        let route_oif = unsafe { (*fl4).__fl_common.flowic_oif };
        let l3mdev = unsafe { (*fl4).__fl_common.flowic_l3mdev };
        let destination_class = address_class(destination);
        if route_oif != 0 && (destination_class & ADDR_MULTICAST != 0 || l3mdev == 0) {
            if source == 0 {
                // SAFETY: dev_out is live under RCU.
                source = unsafe {
                    bindings::rust_helper_ipv4_route_inet_select_addr(dev_out, 0, RT_SCOPE_LINK)
                };
                // SAFETY: The caller supplies a mutable flow object.
                unsafe { (*fl4).saddr = source };
            }
            // SAFETY: The caller supplies a mutable FIB result.
            unsafe { (*res).type_ = RTN_UNICAST };
            trace(TRACE_ROUTE_CHECK);
            // SAFETY: dev_out and flow remain live.
            let rt = unsafe { bindings::__mkroute_output(res, fl4, original_oif, dev_out, flags) };
            if is_error(rt) {
                rollback(ENTRY_HASH_RCU);
            } else {
                complete(ENTRY_HASH_RCU);
            }
            return rt;
        }

        rollback(ENTRY_HASH_RCU);
        return error(result);
    }

    // SAFETY: fib_lookup above populated this live result.
    let result_type = unsafe { (*res).type_ };
    if result_type == RTN_LOCAL {
        if source == 0 {
            // SAFETY: A local FIB result owns a live fib_info.
            let preferred = unsafe { bindings::rust_helper_ipv4_route_fib_result_prefsrc(res) };
            source = if preferred != 0 {
                preferred
            } else {
                destination
            };
            // SAFETY: The caller supplies a mutable flow object.
            unsafe { (*fl4).saddr = source };
        }

        // SAFETY: A local FIB result has a live result device under RCU.
        let result_dev = unsafe { bindings::rust_helper_ipv4_route_fib_result_dev(res) };
        // SAFETY: The result device is live under RCU.
        let master = unsafe { bindings::rust_helper_ipv4_route_l3mdev_master_dev_rcu(result_dev) };
        dev_out = if master.is_null() {
            // SAFETY: The network namespace is live for the call.
            unsafe { bindings::rust_helper_ipv4_route_loopback_dev(net) }
        } else {
            master
        };

        // SAFETY: The local FIB result is live for the call.
        original_oif = unsafe { bindings::rust_helper_ipv4_route_fib_result_oif(res) };
        // SAFETY: dev_out is live under RCU.
        let selected_ifindex = unsafe { (*dev_out).ifindex };
        // SAFETY: The caller supplies a mutable flow object.
        unsafe { (*fl4).__fl_common.flowic_oif = selected_ifindex };
        flags |= RTCF_LOCAL;
    } else {
        trace(TRACE_SELECT);
        // SAFETY: The FIB result remains live under RCU.
        unsafe {
            bindings::rust_helper_ipv4_route_fib_select_path(net, res, fl4, skb);
        }
        // SAFETY: The selected FIB result owns a live output device.
        dev_out = unsafe { bindings::rust_helper_ipv4_route_fib_result_dev(res) };
    }

    trace(TRACE_ROUTE_CHECK);
    // SAFETY: The selected device, FIB result, and flow remain live.
    let rt = unsafe { bindings::__mkroute_output(res, fl4, original_oif, dev_out, flags) };
    if is_error(rt) {
        rollback(ENTRY_HASH_RCU);
    } else {
        complete(ENTRY_HASH_RCU);
    }
    rt
}

/// Resolves an IPv4 output route under an internal RCU read lock.
///
/// # Safety
///
/// `net`, `fl4`, and a non-null `skb` must remain live for the call.
#[export]
unsafe extern "C" fn ip_route_output_key_hash(
    net: *mut Net,
    fl4: *mut Flow4,
    skb: *const Skb,
) -> *mut Rtable {
    if !admit(ENTRY_HASH) || !progress(ENTRY_HASH) {
        return error(-(bindings::EAGAIN as c_int));
    }

    trace(TRACE_LOOKUP);
    // SAFETY: The caller supplies a mutable flow object.
    unsafe { (*fl4).__fl_common.flowic_iif = LOOPBACK_IFINDEX };
    let mut result = FibResult::default();
    unsafe { rcu_lock() };
    // SAFETY: RCU is held, and all supplied objects remain live.
    let rt = unsafe { bindings::ip_route_output_key_hash_rcu(net, fl4, &mut result, skb) };
    unsafe { rcu_unlock() };

    if is_error(rt) {
        rollback(ENTRY_HASH);
    } else {
        complete(ENTRY_HASH);
    }
    rt
}

/// Resolves an IPv4 output flow and transfers a protocol route through XFRM.
///
/// # Safety
///
/// `net` and `fl4` must remain live for the call. A non-null `sk` must remain
/// live and must not require an unmatched reference transfer.
#[export]
unsafe extern "C" fn ip_route_output_flow(
    net: *mut Net,
    fl4: *mut Flow4,
    sk: *const bindings::sock,
) -> *mut Rtable {
    if !admit(ENTRY_FLOW) {
        return error(-(bindings::EAGAIN as c_int));
    }

    trace(TRACE_LOOKUP);
    // SAFETY: The caller supplies live namespace and flow objects.
    let mut rt = unsafe { bindings::ip_route_output_key_hash(net, fl4, ptr::null()) };
    if is_error(rt) {
        rollback(ENTRY_FLOW);
        return rt;
    }

    if !progress(ENTRY_FLOW) {
        // SAFETY: The lookup above transferred one route reference.
        unsafe { route_put(rt) };
        return error(-(bindings::EAGAIN as c_int));
    }

    // SAFETY: The caller supplies a live flow object.
    let protocol = unsafe { (*fl4).__fl_common.flowic_proto };
    if protocol != 0 {
        // SAFETY: A successful route contains a live output device.
        // SAFETY: A successful route contains a live output device.
        let ifindex = unsafe { (*(*rt).dst.__bindgen_anon_1.dev).ifindex };
        // SAFETY: The caller supplies a mutable flow object.
        unsafe { (*fl4).__fl_common.flowic_oif = ifindex };

        trace(TRACE_FLOW_OIF);
        trace(TRACE_XFRM);
        // SAFETY: The route reference and flow remain live for XFRM. The
        // retained XFRM operation transfers the destination reference.
        let dst = unsafe {
            bindings::rust_helper_ipv4_route_xfrm_lookup_route(
                net,
                ptr::addr_of_mut!((*rt).dst),
                fl4,
                sk,
            )
        };
        // SAFETY: dst_rtable applies the original C container helper to the
        // XFRM result, including its established error-pointer convention.
        rt = unsafe { bindings::rust_helper_ipv4_route_dst_to_rtable(dst) };
    }

    complete(ENTRY_FLOW);
    rt
}

/// Updates a PMTU exception attached to one IPv4 route.
///
/// # Safety
///
/// `rt` and `fl4` must remain live for the call. The caller holds the route
/// reference and the flow key describes that route.
#[export]
unsafe extern "C" fn __ip_rt_update_pmtu(rt: *mut Rtable, fl4: *mut Flow4, mtu: u32) {
    if !admit(ENTRY_PMTU) || !progress(ENTRY_PMTU) {
        return;
    }

    trace(TRACE_PMTU);
    // SAFETY: The caller supplies a live route destination.
    let dst = unsafe { &mut (*rt).dst };
    // SAFETY: The destination remains live with the route reference.
    if unsafe { bindings::rust_helper_ipv4_route_ip_mtu_locked(dst) } {
        complete(ENTRY_PMTU);
        return;
    }

    // SAFETY: The destination remains live with the route reference.
    let old_mtu = unsafe { bindings::rust_helper_ipv4_route_ipv4_mtu(dst) };
    if old_mtu < mtu {
        complete(ENTRY_PMTU);
        return;
    }

    unsafe { rcu_lock() };
    // SAFETY: RCU keeps the destination device network namespace alive.
    let net = unsafe { bindings::rust_helper_ipv4_route_dst_dev_net_rcu(dst) };
    // SAFETY: The network namespace is live under RCU.
    let minimum = unsafe { bindings::rust_helper_ipv4_route_net_min_pmtu(net) };
    // SAFETY: The network namespace is live under RCU.
    let expires = unsafe { bindings::rust_helper_ipv4_route_net_mtu_expires(net) } as usize;
    let mut wait = false;
    let mut new_mtu = mtu;
    if mtu < minimum {
        wait = true;
        new_mtu = old_mtu.min(minimum);
    }

    // SAFETY: The route remains live for the call.
    let route_pmtu = unsafe { bindings::rust_helper_ipv4_route_rt_pmtu(rt) };
    // SAFETY: The route destination remains live for the call.
    let destination_expires = unsafe { bindings::rust_helper_ipv4_route_dst_expires_read(dst) };
    // SAFETY: The jiffies read has no lifetime dependency.
    let now = unsafe { bindings::rust_helper_ipv4_route_jiffies() };
    // SAFETY: time_before handles jiffies wraparound in C.
    let fresh = unsafe {
        bindings::rust_helper_ipv4_route_time_before(now, destination_expires - expires / 2)
    };
    if route_pmtu == new_mtu && !wait && fresh {
        unsafe { rcu_unlock() };
        complete(ENTRY_PMTU);
        return;
    }

    let mut result = FibResult::default();
    // SAFETY: FIB owns lookup state and res is writable for the call.
    if unsafe { bindings::rust_helper_ipv4_route_fib_lookup(net, fl4, &mut result) } == 0 {
        // SAFETY: The successful FIB result remains live under RCU.
        unsafe {
            bindings::rust_helper_ipv4_route_fib_select_path(net, &mut result, fl4, ptr::null());
        }

        #[cfg(CONFIG_IP_ROUTE_MULTIPATH)]
        {
            // SAFETY: The successful result contains a live fib_info.
            let paths = unsafe { bindings::rust_helper_ipv4_route_fib_info_num_path(result.fi) };
            if paths > 1 {
                let mut index = 0;
                while index < paths {
                    // SAFETY: The fib_info contains this live nexthop.
                    let nhc =
                        unsafe { bindings::rust_helper_ipv4_route_fib_info_nhc(result.fi, index) };
                    if nhc.is_null() {
                        break;
                    }
                    // SAFETY: The nexthop and exception store remain live
                    // under RCU. The retained operation owns its lock.
                    unsafe {
                        bindings::rust_helper_ipv4_route_update_or_create_fnhe(
                            nhc,
                            (*fl4).daddr,
                            0,
                            new_mtu,
                            wait,
                            now + expires,
                        );
                    }
                    index += 1;
                }
                unsafe { rcu_unlock() };
                complete(ENTRY_PMTU);
                return;
            }
        }

        // SAFETY: The successful FIB result owns a live nexthop.
        let nhc = unsafe { bindings::rust_helper_ipv4_route_fib_result_nhc(&result) };
        trace(TRACE_PMTU_WRITE);
        // SAFETY: The nexthop and exception store remain live under RCU. The
        // retained operation owns its lock and final publication.
        unsafe {
            bindings::rust_helper_ipv4_route_update_or_create_fnhe(
                nhc,
                (*fl4).daddr,
                0,
                new_mtu,
                wait,
                now + expires,
            );
        }
    }

    unsafe { rcu_unlock() };
    complete(ENTRY_PMTU);
}

/// Applies a PMTU update through a freshly resolved IPv4 output flow.
///
/// # Safety
///
/// `skb` and `net` must remain live for the call. `skb->data` must address
/// one complete IPv4 header for the duration of the call.
#[export]
unsafe extern "C" fn ipv4_update_pmtu(
    skb: *mut Skb,
    net: *mut Net,
    mtu: u32,
    oif: c_int,
    protocol: u8,
) {
    if !admit(ENTRY_UPDATE_PMTU) || !progress(ENTRY_UPDATE_PMTU) {
        return;
    }

    let mut fl4 = Flow4::default();
    // SAFETY: The packet and namespace remain live for flow construction.
    unsafe {
        bindings::rust_helper_ipv4_route_build_pmtu_flow(net, &mut fl4, skb, oif, protocol);
    }

    trace(TRACE_LOOKUP);
    // SAFETY: The namespace and initialized flow remain live for lookup.
    let rt = unsafe { bindings::ip_route_output_key_hash(net, &mut fl4, ptr::null()) };
    if !is_error(rt) {
        // SAFETY: The lookup returned one live route reference and the flow
        // describes that route.
        unsafe { bindings::__ip_rt_update_pmtu(rt, &mut fl4, mtu) };
        // SAFETY: The lookup transferred one route reference.
        unsafe { route_put(rt) };
    }

    complete(ENTRY_UPDATE_PMTU);
}

/// Applies an ICMP redirect through a freshly resolved IPv4 output flow.
///
/// # Safety
///
/// `skb` and `net` must remain live for the call. `skb->data` and the active
/// transport header must describe complete IPv4 and ICMP headers.
#[export]
unsafe extern "C" fn ipv4_redirect(skb: *mut Skb, net: *mut Net, oif: c_int, protocol: u8) {
    if !admit(ENTRY_REDIRECT) || !progress(ENTRY_REDIRECT) {
        return;
    }

    let mut fl4 = Flow4::default();
    // SAFETY: The packet and namespace remain live for flow construction.
    unsafe {
        bindings::rust_helper_ipv4_route_build_redirect_flow(net, &mut fl4, skb, oif, protocol);
    }

    trace(TRACE_LOOKUP);
    // SAFETY: The namespace and initialized flow remain live for lookup.
    let rt = unsafe { bindings::ip_route_output_key_hash(net, &mut fl4, ptr::null()) };
    if !is_error(rt) {
        trace(TRACE_REDIRECT);
        // SAFETY: The route, packet, and flow remain live for redirect.
        unsafe {
            bindings::rust_helper_ipv4_route_do_redirect(rt, skb, &mut fl4);
        }
        trace(TRACE_REDIRECT_WRITE);
        // SAFETY: The lookup transferred one route reference.
        unsafe { route_put(rt) };
    }

    complete(ENTRY_REDIRECT);
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Resets every Rust route-state KUnit counter and failure selector.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_reset() {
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

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Selects whether route records are visible outside an active task capture.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Activates or clears observation of the current KUnit task.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_capture(active: bool) {
    if active {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    }
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Arms one failure at the requested direct entry and state-machine stage.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_fail_next(entry: u32, stage: u32) {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return;
    }
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns the number of consumed failure selectors.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns one entry-and-stage record count.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns the number of retained operation trace records.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

#[cfg(CONFIG_IPV4_ROUTE_LOOKUP_STATE_KUNIT_TEST)]
/// Returns one retained operation trace record.
#[export]
extern "C" fn rust_ipv4_route_lookup_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
