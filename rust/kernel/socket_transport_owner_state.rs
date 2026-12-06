// SPDX-License-Identifier: GPL-2.0-only

//! Native socket transport and ownership state.
//!
//! Rust owns message-peek classification, peek-offset adjustment and
//! clamping, socket ownership decisions, and ownership release ordering. C
//! retains the sock layout, accessed fields, lockdep checks, diagnostics,
//! socket locks, and lockdep release primitive.

use crate::bindings;
use crate::ffi::c_int;
use crate::ffi::c_uint;

type Sock = bindings::sock;

const MSG_PEEK: c_int = bindings::MSG_PEEK as c_int;

#[cfg(CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_socket_transport_test_failure(stage) }
}

#[cfg(not(CONFIG_SOCKET_TRANSPORT_OWNER_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Reads the current transport peek offset.
///
/// # Safety
///
/// `sk` must point to a live socket.
#[inline]
unsafe fn peek_offset_read(sk: *const Sock) -> c_int {
    // SAFETY: The caller supplies a live socket.
    unsafe { bindings::rust_helper_socket_transport_peek_read(sk) }
}

/// Writes the transport peek offset.
///
/// # Safety
///
/// `sk` must point to a live writable socket.
#[inline]
unsafe fn peek_offset_write(sk: *mut Sock, value: c_int) {
    // SAFETY: The caller supplies a live writable socket.
    unsafe { bindings::rust_helper_socket_transport_peek_write(sk, value) }
}

/// Reads the socket ownership flag.
///
/// # Safety
///
/// `sk` must point to a live socket.
#[inline]
unsafe fn owned_read(sk: *const Sock) -> bool {
    // SAFETY: The caller supplies a live socket.
    unsafe { bindings::rust_helper_socket_transport_owned_read(sk) }
}

/// Writes the socket ownership flag.
///
/// # Safety
///
/// `sk` must point to a live writable socket and the ownership transition
/// must follow the socket locking protocol.
#[inline]
unsafe fn owned_write(sk: *mut Sock, owned: bool) {
    // SAFETY: The caller supplies the ownership transition contract.
    unsafe { bindings::rust_helper_socket_transport_owned_write(sk, owned) }
}

/// Moves an active peek offset backward without crossing zero.
///
/// # Safety
///
/// `sk` must point to a live writable socket.
#[inline]
unsafe fn offset_adjust(sk: *mut Sock, value: c_int) {
    // SAFETY: The caller supplies a live writable socket.
    let offset = unsafe { peek_offset_read(sk) };

    if offset >= 0 {
        // SAFETY: The caller supplies a live writable socket.
        unsafe { peek_offset_write(sk, offset.wrapping_sub(value).max(0)) };
    }
}

/// Returns the requested peek offset.
///
/// # Safety
///
/// `sk` must point to a live socket.
#[no_mangle]
unsafe extern "C" fn sk_peek_offset(sk: *const Sock, flags: c_int) -> c_int {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_OFFSET) {
        return 0;
    }
    if flags & MSG_PEEK == 0 {
        return 0;
    }

    // SAFETY: The caller supplies a live socket.
    unsafe { peek_offset_read(sk) }
}

/// Moves an active peek offset backward without crossing zero.
///
/// # Safety
///
/// `sk` must point to a live writable socket.
#[no_mangle]
unsafe extern "C" fn sk_peek_offset_bwd(sk: *mut Sock, value: c_int) {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_BWD) {
        return;
    }

    // SAFETY: The caller supplies a live writable socket.
    unsafe { offset_adjust(sk, value) };
}

/// Moves an active peek offset forward.
///
/// # Safety
///
/// `sk` must point to a live writable socket.
#[no_mangle]
unsafe extern "C" fn sk_peek_offset_fwd(sk: *mut Sock, value: c_int) {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_PEEK_FWD) {
        return;
    }

    // SAFETY: The caller supplies a live writable socket.
    unsafe { offset_adjust(sk, value.wrapping_neg()) };
}

/// Verifies that the caller holds the socket lock for lockdep.
///
/// # Safety
///
/// `sk` must point to a live socket.
#[no_mangle]
unsafe extern "C" fn sock_owned_by_me(sk: *const Sock) {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_BY_ME) {
        return;
    }

    // SAFETY: The caller supplies a live socket and the socket lock contract.
    unsafe { bindings::rust_helper_socket_transport_owned_by_me(sk) };
}

/// Verifies that the caller does not hold the socket lock for lockdep.
///
/// # Safety
///
/// `sk` must point to a live socket.
#[no_mangle]
unsafe extern "C" fn sock_not_owned_by_me(sk: *const Sock) {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_NOT_OWNED_BY_ME) {
        return;
    }

    // SAFETY: The caller supplies a live socket and the socket lock contract.
    unsafe { bindings::rust_helper_socket_transport_not_owned_by_me(sk) };
}

/// Tests whether a user context owns the socket.
///
/// # Safety
///
/// `sk` must point to a live socket.
#[no_mangle]
unsafe extern "C" fn sock_owned_by_user(sk: *const Sock) -> bool {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_BY_USER) {
        return false;
    }

    // SAFETY: The caller supplies a live socket and the socket lock contract.
    unsafe { bindings::rust_helper_socket_transport_owned_by_me(sk) };
    // SAFETY: The caller supplies a live socket.
    unsafe { owned_read(sk) }
}

/// Tests whether a user context owns the socket without a lockdep check.
///
/// # Safety
///
/// `sk` must point to a live socket.
#[no_mangle]
unsafe extern "C" fn sock_owned_by_user_nocheck(sk: *const Sock) -> bool {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_OWNED_NOCHECK) {
        return false;
    }

    // SAFETY: The caller supplies a live socket.
    unsafe { owned_read(sk) }
}

/// Releases user ownership of a socket lock.
///
/// # Safety
///
/// `sk` must point to a live socket whose user ownership transition follows
/// the socket locking protocol.
#[no_mangle]
unsafe extern "C" fn sock_release_ownership(sk: *mut Sock) {
    if injected_failure(bindings::RUST_SOCKET_TRANSPORT_OWNER_STATE_TEST_FAIL_RELEASE) {
        return;
    }

    // SAFETY: The caller supplies the socket ownership transition contract.
    unsafe { bindings::rust_helper_socket_transport_check_release(sk) };
    // SAFETY: The caller supplies the socket ownership transition contract.
    unsafe { owned_write(sk, false) };
    // SAFETY: The caller supplies the lockdep release contract.
    unsafe { bindings::rust_helper_socket_transport_release(sk) };
}
