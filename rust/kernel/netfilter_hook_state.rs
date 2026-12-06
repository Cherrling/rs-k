// SPDX-License-Identifier: GPL-2.0-only

//! Native netfilter hook registration state.
//!
//! Rust directly defines single-hook and hook-array registration and removal.
//! It owns INET dual-family fanout, failure rollback, batch ordering, and
//! partial-batch cleanup. C retains hook storage, insertion sorting, locking,
//! RCU publication, accounting, and per-protocol registration primitives.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Net = bindings::net;
type NfHookOps = bindings::nf_hook_ops;

const EIO: c_int = bindings::EIO as c_int;
const NFPROTO_INET: c_int = bindings::NFPROTO_INET as c_int;
const NFPROTO_IPV4: c_int = bindings::NFPROTO_IPV4 as c_int;
const NFPROTO_IPV6: c_int = bindings::NFPROTO_IPV6 as c_int;
const NF_INET_INGRESS: c_uint = bindings::nf_inet_hooks_NF_INET_INGRESS as c_uint;

#[cfg(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST)]
static TEST_FAIL_STAGE: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST)]
static TEST_FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST)]
fn test_should_fail(stage: u32) -> bool {
    let result = TEST_FAIL_STAGE.compare_exchange(stage, 0, Ordering::Relaxed, Ordering::Relaxed);
    if result.is_ok() {
        TEST_FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST))]
#[inline]
fn test_should_fail(_stage: u32) -> bool {
    false
}

/// Registers one hook with one packet family.
///
/// # Safety
///
/// `net` and `reg` must remain valid for the registration lifetime.
#[inline]
unsafe fn register_single(net: *mut Net, pf: c_int, reg: *const NfHookOps) -> c_int {
    // SAFETY: The caller supplied a valid network namespace and hook.
    unsafe { bindings::rust_nf_register_net_hook_single(net, pf, reg) }
}

/// Removes one hook from one packet family.
///
/// # Safety
///
/// `net` and `reg` must identify a live registration.
#[inline]
unsafe fn unregister_single(net: *mut Net, pf: c_int, reg: *const NfHookOps) {
    // SAFETY: The caller supplied a valid network namespace and hook.
    unsafe { bindings::rust_nf_unregister_net_hook_single(net, pf, reg) };
}

/// Registers one hook.
///
/// # Safety
///
/// `net` and `reg` must remain valid until removal completes.
unsafe fn register_hook(net: *mut Net, reg: *const NfHookOps) -> c_int {
    // SAFETY: The caller supplied a valid hook.
    let (pf, hooknum) = unsafe { (c_int::from((*reg).pf), (*reg).hooknum) };

    if pf != NFPROTO_INET {
        // SAFETY: The caller supplied a valid hook and packet family.
        return unsafe { register_single(net, pf, reg) };
    }

    if hooknum == NF_INET_INGRESS {
        // SAFETY: The caller supplied a valid hook and packet family.
        return unsafe { register_single(net, NFPROTO_INET, reg) };
    }

    // SAFETY: The caller supplied a valid hook and packet family.
    let error = unsafe { register_single(net, NFPROTO_IPV4, reg) };
    if error != 0 {
        return error;
    }

    let error = if test_should_fail(bindings::RUST_NETFILTER_HOOK_STATE_TEST_FAIL_INET_V6) {
        -EIO
    } else {
        // SAFETY: The caller supplied a valid hook and packet family.
        unsafe { register_single(net, NFPROTO_IPV6, reg) }
    };
    if error != 0 {
        // SAFETY: The IPv4 registration above succeeded.
        unsafe { unregister_single(net, NFPROTO_IPV4, reg) };
        return error;
    }

    0
}

/// Removes one hook.
///
/// # Safety
///
/// `net` and `reg` must identify a live registration.
unsafe fn unregister_hook(net: *mut Net, reg: *const NfHookOps) {
    // SAFETY: The caller supplied a valid hook.
    let (pf, hooknum) = unsafe { (c_int::from((*reg).pf), (*reg).hooknum) };

    if pf != NFPROTO_INET {
        // SAFETY: The caller supplied a live registration.
        unsafe { unregister_single(net, pf, reg) };
        return;
    }

    if hooknum == NF_INET_INGRESS {
        // SAFETY: The caller supplied a live registration.
        unsafe { unregister_single(net, NFPROTO_INET, reg) };
    } else {
        // SAFETY: The caller supplied live IPv4 and IPv6 registrations.
        unsafe {
            unregister_single(net, NFPROTO_IPV4, reg);
            unregister_single(net, NFPROTO_IPV6, reg);
        }
    }
}

/// Removes a hook array in forward order.
///
/// # Safety
///
/// `reg` must contain `count` live registrations.
unsafe fn unregister_hooks(net: *mut Net, reg: *const NfHookOps, count: c_uint) {
    let mut index = 0;

    while index < count {
        // SAFETY: The caller guarantees `count` valid array elements.
        unsafe { unregister_hook(net, reg.add(index as usize)) };
        index += 1;
    }
}

/// Registers a netfilter hook.
///
/// # Safety
///
/// `net` and `reg` must remain valid until removal completes.
#[export]
unsafe extern "C" fn nf_register_net_hook(net: *mut Net, reg: *const NfHookOps) -> c_int {
    // SAFETY: The caller supplied a valid network namespace and hook.
    unsafe { register_hook(net, reg) }
}

/// Removes a netfilter hook.
///
/// # Safety
///
/// `net` and `reg` must identify a live registration.
#[export]
unsafe extern "C" fn nf_unregister_net_hook(net: *mut Net, reg: *const NfHookOps) {
    // SAFETY: The caller supplied a live registration.
    unsafe { unregister_hook(net, reg) };
}

/// Registers an array of netfilter hooks.
///
/// # Safety
///
/// `reg` must contain `count` valid hooks. Each hook must remain valid until
/// removal completes.
#[export]
unsafe extern "C" fn nf_register_net_hooks(
    net: *mut Net,
    reg: *const NfHookOps,
    count: c_uint,
) -> c_int {
    let mut index = 0;

    while index < count {
        // SAFETY: The caller guarantees `count` valid array elements.
        let error = unsafe { register_hook(net, reg.add(index as usize)) };
        if error != 0 {
            if index > 0 {
                // SAFETY: The preceding array elements are live registrations.
                unsafe { unregister_hooks(net, reg, index) };
            }
            return error;
        }

        if test_should_fail(bindings::RUST_NETFILTER_HOOK_STATE_TEST_FAIL_BATCH) {
            // SAFETY: The array elements through `index` are live.
            unsafe { unregister_hooks(net, reg, index + 1) };
            return -EIO;
        }
        index += 1;
    }

    0
}

/// Removes an array of netfilter hooks.
///
/// # Safety
///
/// `reg` must contain `count` live registrations.
#[export]
unsafe extern "C" fn nf_unregister_net_hooks(net: *mut Net, reg: *const NfHookOps, count: c_uint) {
    // SAFETY: The caller guarantees `count` live registrations.
    unsafe { unregister_hooks(net, reg, count) };
}

#[cfg(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST)]
/// Resets netfilter hook state test controls.
#[export]
extern "C" fn rust_netfilter_hook_state_test_reset() {
    TEST_FAIL_STAGE.store(0, Ordering::Relaxed);
    TEST_FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST)]
/// Arms one netfilter hook state failure injection.
#[export]
extern "C" fn rust_netfilter_hook_state_test_fail_next(stage: u32) {
    TEST_FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_NETFILTER_HOOK_STATE_KUNIT_TEST)]
/// Returns the number of consumed netfilter hook failure injections.
#[export]
extern "C" fn rust_netfilter_hook_state_test_failure_count() -> u32 {
    TEST_FAILURE_COUNT.load(Ordering::Relaxed)
}
