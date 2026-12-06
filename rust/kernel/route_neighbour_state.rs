// SPDX-License-Identifier: GPL-2.0-only

//! Native route-direction and neighbour state classification.
//!
//! Rust owns route direction, key equality, confirmation, reference
//! transitions, clone decisions, and event-admission ordering. C retains
//! route and neighbour layouts, key storage, refcounts, timers, locks, RCU,
//! and the complete lifecycle implementation.

use crate::bindings;
use crate::ffi::c_int;
use crate::ffi::c_uint;
use core::ffi::c_void;
use core::ptr;

type Neigh = bindings::neighbour;
type Rtable = bindings::rtable;
type Skb = bindings::sk_buff;

const NUD_REACHABLE: u8 = bindings::NUD_REACHABLE as u8;
const NUD_DELAY: u8 = bindings::NUD_DELAY as u8;
const NUD_PROBE: u8 = bindings::NUD_PROBE as u8;
const NUD_NOARP: u8 = bindings::NUD_NOARP as u8;
const NUD_PERMANENT: u8 = bindings::NUD_PERMANENT as u8;
const NUD_CONNECTED: u8 = NUD_REACHABLE | NUD_NOARP | NUD_PERMANENT;
const NUD_EVENT_READY: u8 = NUD_CONNECTED | NUD_DELAY | NUD_PROBE;

#[cfg(CONFIG_ROUTE_NEIGHBOUR_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_route_neighbour_state_test_failure(stage) }
}

#[cfg(not(CONFIG_ROUTE_NEIGHBOUR_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Tests whether an IPv4 route was created for input.
///
/// # Safety
///
/// `rt` must point to a live IPv4 route.
#[no_mangle]
unsafe extern "C" fn rt_is_input_route(rt: *const Rtable) -> bool {
    if injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_INPUT) {
        return false;
    }

    // SAFETY: The caller supplies a live route.
    unsafe { bindings::rust_helper_route_neighbour_state_is_input(rt) }
}

/// Tests whether an IPv4 route was created for output.
///
/// # Safety
///
/// `rt` must point to a live IPv4 route.
#[no_mangle]
unsafe extern "C" fn rt_is_output_route(rt: *const Rtable) -> bool {
    if injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_OUTPUT) {
        return false;
    }

    // SAFETY: The caller supplies a live route.
    !unsafe { bindings::rust_helper_route_neighbour_state_is_input(rt) }
}

/// Compares a 32-bit neighbour key.
///
/// # Safety
///
/// `n` must contain a 32-bit primary key and `pkey` must address a live key.
#[no_mangle]
unsafe extern "C" fn neigh_key_eq32(n: *const Neigh, pkey: *const c_void) -> bool {
    if injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_KEY32) {
        return false;
    }

    // SAFETY: The caller supplies matching key storage.
    let key = unsafe { bindings::rust_helper_route_neigh_key_word(n, 0) };
    // SAFETY: The caller guarantees a live 32-bit key.
    key == unsafe { *pkey.cast::<u32>() }
}

/// Compares a 128-bit neighbour key.
///
/// # Safety
///
/// `n` must contain a 128-bit primary key and `pkey` must address a live key.
#[no_mangle]
unsafe extern "C" fn neigh_key_eq128(n: *const Neigh, pkey: *const c_void) -> bool {
    if injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_KEY128) {
        return false;
    }

    let mut difference = 0u32;
    let mut index = 0;
    while index < 4 {
        // SAFETY: The caller supplies a 128-bit key.
        difference |= unsafe { bindings::rust_helper_route_neigh_key_word(n, index) }
            ^ unsafe { *pkey.cast::<u32>().add(index as usize) };
        index += 1;
    }

    difference == 0
}

/// Updates the neighbour confirmation timestamp.
///
/// # Safety
///
/// A non-null `n` must point to a live neighbour.
#[no_mangle]
unsafe extern "C" fn neigh_confirm(n: *mut Neigh) {
    if n.is_null() || injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_CONFIRM) {
        return;
    }

    // SAFETY: The null check above confirms a live neighbour.
    let now = unsafe { bindings::rust_helper_route_neighbour_state_jiffies() };
    // SAFETY: The null check above confirms a live neighbour.
    let confirmed = unsafe { bindings::rust_helper_route_neighbour_state_confirmed_read(n) };
    if confirmed != now {
        // SAFETY: The null check above confirms writable neighbour state.
        unsafe { bindings::rust_helper_route_neighbour_state_confirmed_write(n, now) };
    }
}

/// Releases one neighbour reference.
///
/// # Safety
///
/// `n` must point to a live neighbour holding at least one reference.
#[no_mangle]
unsafe extern "C" fn neigh_release(n: *mut Neigh) {
    if injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_RELEASE) {
        return;
    }

    // SAFETY: The caller supplies a held reference.
    if unsafe { bindings::rust_helper_route_neighbour_state_ref_dec_and_test(n) } {
        // SAFETY: The final reference transfers destruction ownership to C.
        unsafe { bindings::rust_helper_route_neighbour_state_destroy(n) };
    }
}

/// Acquires one neighbour reference.
///
/// # Safety
///
/// A non-null `n` must point to a live neighbour.
#[no_mangle]
unsafe extern "C" fn neigh_clone(n: *mut Neigh) -> *mut Neigh {
    if n.is_null() {
        return ptr::null_mut();
    }
    if injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_CLONE) {
        return ptr::null_mut();
    }

    // SAFETY: The null check above confirms a live neighbour.
    unsafe { bindings::rust_helper_route_neighbour_state_ref_inc(n) };
    n
}

/// Sends a neighbour event when the entry is not already usable.
///
/// # Safety
///
/// `n` must point to a live neighbour and a non-null `skb` must be owned by
/// the caller according to the neighbour event contract.
#[no_mangle]
unsafe extern "C" fn neigh_event_send(n: *mut Neigh, skb: *mut Skb) -> c_int {
    if injected_failure(bindings::RUST_ROUTE_NEIGHBOUR_STATE_TEST_FAIL_EVENT_SEND) {
        return 1;
    }

    // SAFETY: The caller supplies a live neighbour.
    let now = unsafe { bindings::rust_helper_route_neighbour_state_jiffies() };
    // SAFETY: The caller supplies a live neighbour.
    let used = unsafe { bindings::rust_helper_route_neighbour_state_used_read(n) };
    if used != now {
        // SAFETY: The caller supplies writable neighbour state.
        unsafe { bindings::rust_helper_route_neighbour_state_used_write(n, now) };
    }

    // SAFETY: The caller supplies a live neighbour.
    let state = unsafe { bindings::rust_helper_route_neighbour_state_read(n) };
    if state & NUD_EVENT_READY == 0 {
        // SAFETY: The existing lifecycle owns all resolution transitions.
        unsafe { bindings::rust_helper_route_neighbour_state_event_core(n, skb) }
    } else {
        0
    }
}
