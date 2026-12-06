// SPDX-License-Identifier: GPL-2.0-only

//! Native IPv6 transport dispatcher state.
//!
//! Rust directly defines IPv6 protocol and offload registration and removal.
//! It owns duplicate detection, owner-checked removal, failure rollback, and
//! read-copy-update quiescence ordering. C retains dispatcher arrays, protocol
//! and offload layouts, atomic compare-exchange, and network quiescence.

use crate::bindings;
use core::ffi::{c_int, c_uchar};
use core::ptr;
use macros::export;

#[cfg(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Inet6Protocol = bindings::inet6_protocol;
type NetOffload = bindings::net_offload;

const EIO: c_int = bindings::EIO as c_int;

#[cfg(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST)]
static TEST_FAIL_STAGE: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST)]
static TEST_FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST)]
fn test_should_fail(stage: u32) -> bool {
    let result = TEST_FAIL_STAGE.compare_exchange(stage, 0, Ordering::Relaxed, Ordering::Relaxed);
    if result.is_ok() {
        TEST_FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST))]
#[inline]
fn test_should_fail(_stage: u32) -> bool {
    false
}

/// Performs one protocol dispatcher compare-exchange.
///
/// # Safety
///
/// `protocol` must identify a valid dispatcher slot. Pointer arguments must be
/// valid for the lifetime required by the dispatcher.
unsafe fn protocol_cmpxchg(
    protocol: c_uchar,
    old: *const Inet6Protocol,
    new: *const Inet6Protocol,
) -> *const Inet6Protocol {
    // SAFETY: The caller supplied valid dispatcher slot values.
    unsafe { bindings::rust_inet6_protocol_cmpxchg(protocol, old, new) }
}

/// Performs one offload dispatcher compare-exchange.
///
/// # Safety
///
/// `protocol` must identify a valid dispatcher slot. Pointer arguments must be
/// valid for the lifetime required by the dispatcher.
unsafe fn offload_cmpxchg(
    protocol: c_uchar,
    old: *const NetOffload,
    new: *const NetOffload,
) -> *const NetOffload {
    // SAFETY: The caller supplied valid dispatcher slot values.
    unsafe { bindings::rust_inet6_offload_cmpxchg(protocol, old, new) }
}

/// Waits for existing network dispatcher readers to leave.
///
/// # Safety
///
/// The caller must have unpublished all state that readers can reach.
#[inline]
unsafe fn synchronize_net() {
    // SAFETY: This waits for existing dispatcher readers before reclamation.
    unsafe { bindings::rust_inet6_transport_synchronize_net() };
}

/// Registers an IPv6 protocol handler.
///
/// # Safety
///
/// `protocol` must identify an empty dispatcher slot. `prot` must remain valid
/// until removal completes.
#[export]
unsafe extern "C" fn inet6_add_protocol(prot: *const Inet6Protocol, protocol: c_uchar) -> c_int {
    // SAFETY: The caller supplied valid dispatcher slot values.
    if !unsafe { protocol_cmpxchg(protocol, ptr::null(), prot) }.is_null() {
        return -1;
    }

    if test_should_fail(bindings::RUST_IPV6_TRANSPORT_STATE_TEST_FAIL_ADD_PROTOCOL) {
        // SAFETY: This removes the handler installed by the successful
        // compare-exchange above.
        let removed = unsafe { protocol_cmpxchg(protocol, prot, ptr::null()) };
        // SAFETY: Readers can observe the failed registration.
        unsafe { synchronize_net() };
        return if removed == prot { -EIO } else { -1 };
    }

    0
}

/// Removes an IPv6 protocol handler.
///
/// # Safety
///
/// `protocol` must identify the dispatcher slot owned by `prot`.
#[export]
unsafe extern "C" fn inet6_del_protocol(prot: *const Inet6Protocol, protocol: c_uchar) -> c_int {
    // SAFETY: The caller supplied valid dispatcher slot values.
    let removed = unsafe { protocol_cmpxchg(protocol, prot, ptr::null()) };
    let result = if removed == prot { 0 } else { -1 };

    // SAFETY: This waits for existing readers after removal.
    unsafe { synchronize_net() };
    result
}

/// Registers an IPv6 offload handler.
///
/// # Safety
///
/// `protocol` must identify an empty dispatcher slot. `prot` must remain valid
/// until removal completes.
#[export]
unsafe extern "C" fn inet6_add_offload(prot: *const NetOffload, protocol: c_uchar) -> c_int {
    // SAFETY: The caller supplied valid dispatcher slot values.
    if !unsafe { offload_cmpxchg(protocol, ptr::null(), prot) }.is_null() {
        return -1;
    }

    if test_should_fail(bindings::RUST_IPV6_TRANSPORT_STATE_TEST_FAIL_ADD_OFFLOAD) {
        // SAFETY: This removes the handler installed by the successful
        // compare-exchange above.
        let removed = unsafe { offload_cmpxchg(protocol, prot, ptr::null()) };
        // SAFETY: Readers can observe the failed registration.
        unsafe { synchronize_net() };
        return if removed == prot { -EIO } else { -1 };
    }

    0
}

/// Removes an IPv6 offload handler.
///
/// # Safety
///
/// `protocol` must identify the dispatcher slot owned by `prot`.
#[export]
unsafe extern "C" fn inet6_del_offload(prot: *const NetOffload, protocol: c_uchar) -> c_int {
    // SAFETY: The caller supplied valid dispatcher slot values.
    let removed = unsafe { offload_cmpxchg(protocol, prot, ptr::null()) };
    let result = if removed == prot { 0 } else { -1 };

    // SAFETY: This waits for existing readers after removal.
    unsafe { synchronize_net() };
    result
}

#[cfg(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST)]
/// Resets IPv6 transport state test controls.
#[export]
extern "C" fn rust_ipv6_transport_state_test_reset() {
    TEST_FAIL_STAGE.store(0, Ordering::Relaxed);
    TEST_FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST)]
/// Arms one IPv6 transport state failure injection.
#[export]
extern "C" fn rust_ipv6_transport_state_test_fail_next(stage: u32) {
    TEST_FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_IPV6_TRANSPORT_STATE_KUNIT_TEST)]
/// Returns the number of consumed IPv6 transport failure injections.
#[export]
extern "C" fn rust_ipv6_transport_state_test_failure_count() -> u32 {
    TEST_FAILURE_COUNT.load(Ordering::Relaxed)
}
