// SPDX-License-Identifier: GPL-2.0-only

//! Native netlink port membership, lookup, acquisition, and retirement state.
//!
//! Rust directly defines automatic binding, explicit insertion, namespace and
//! port lookup, connected-destination validation, and removal. C retains
//! shared socket, table, listener, rhashtable, lock, RCU, and callback ABI
//! boundaries.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_long};
use core::ptr::null_mut;
use macros::export;

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Sock = bindings::sock;
type Net = bindings::net;
type Socket = bindings::socket;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    LookupEntry = 0,
    InsertEntry = 1,
    GetsockEntry = 2,
    AutobindEntry = 3,
    RemoveEntry = 4,
    LookupRcu = 5,
    LookupFound = 6,
    LookupHeld = 7,
    InsertLocked = 8,
    InsertHeld = 9,
    InsertHashed = 10,
    RemoveHashed = 11,
    AutobindProbe = 12,
    AutobindInsert = 13,
    GetsockFound = 14,
    GetsockChecked = 15,
}

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 16] = [
    Stage::LookupEntry,
    Stage::InsertEntry,
    Stage::GetsockEntry,
    Stage::AutobindEntry,
    Stage::RemoveEntry,
    Stage::LookupRcu,
    Stage::LookupFound,
    Stage::LookupHeld,
    Stage::InsertLocked,
    Stage::InsertHeld,
    Stage::InsertHashed,
    Stage::RemoveHashed,
    Stage::AutobindProbe,
    Stage::AutobindInsert,
    Stage::GetsockFound,
    Stage::GetsockChecked,
];

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 16;
#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
fn failure_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

#[cfg(not(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST))]
fn failure_requested(_stage: Stage) -> bool {
    false
}

#[inline]
fn gate(stage: Stage) -> bool {
    record(stage);
    if failure_requested(stage) {
        #[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

fn error_ptr(error: c_int) -> *mut Sock {
    unsafe { bindings::rust_helper_netlink_port_error_ptr(error as c_long).cast::<Sock>() }
}

fn lookup_hash(net: *mut Net, protocol: c_int, portid: u32) -> *mut Sock {
    unsafe { bindings::rust_helper_netlink_port_lookup(net, protocol, portid) }
}

fn probe(sk: *mut Sock, portid: u32) -> *mut Sock {
    unsafe { bindings::rust_helper_netlink_port_probe(sk, portid) }
}

fn sock_net(sk: *mut Sock) -> *mut Net {
    unsafe { bindings::rust_helper_netlink_port_sock_net(sk) }
}

fn insert_hash(sk: *mut Sock) -> c_int {
    unsafe { bindings::rust_helper_netlink_port_insert(sk) }
}

fn remove_hash(sk: *mut Sock) -> c_int {
    unsafe { bindings::rust_helper_netlink_port_remove_hash(sk) }
}

fn lock_sock(sk: *mut Sock) {
    unsafe { bindings::rust_helper_netlink_port_lock_sock(sk) };
}

fn release_sock(sk: *mut Sock) {
    unsafe { bindings::rust_helper_netlink_port_release_sock(sk) };
}

fn sock_hold(sk: *mut Sock) {
    unsafe { bindings::rust_helper_netlink_port_sock_hold(sk) };
}

fn sock_put(sk: *mut Sock) {
    unsafe { bindings::rust_helper_netlink_port_sock_put(sk) };
}

fn sock_unref(sk: *mut Sock) {
    unsafe { bindings::rust_helper_netlink_port_sock_unref(sk) };
}

fn portid_of(sk: *const Sock) -> u32 {
    unsafe { bindings::rust_helper_netlink_port_portid(sk) }
}

fn set_portid(sk: *mut Sock, value: u32) {
    unsafe { bindings::rust_helper_netlink_port_set_portid(sk, value) };
}

fn bound(sk: *const Sock) -> bool {
    unsafe { bindings::rust_helper_netlink_port_bound(sk) }
}

fn set_bound(sk: *mut Sock, value: bool) {
    unsafe { bindings::rust_helper_netlink_port_set_bound(sk, value) };
}

fn protocol(sk: *const Sock) -> u32 {
    unsafe { bindings::rust_helper_netlink_port_protocol(sk) }
}

fn subscriptions(sk: *const Sock) -> u32 {
    unsafe { bindings::rust_helper_netlink_port_subscriptions(sk) }
}

fn rcu_read_lock() {
    unsafe { bindings::rust_helper_netlink_port_rcu_read_lock() };
}

fn rcu_read_unlock() {
    unsafe { bindings::rust_helper_netlink_port_rcu_read_unlock() };
}

fn table_grab() {
    unsafe { bindings::rust_helper_netlink_port_table_grab() };
}

fn table_ungrab() {
    unsafe { bindings::rust_helper_netlink_port_table_ungrab() };
}

fn remove_bind(sk: *mut Sock) {
    unsafe { bindings::rust_helper_netlink_port_remove_bind(sk) };
}

fn generic_count_inc() {
    unsafe { bindings::rust_helper_netlink_port_generic_count_inc() };
}

fn current_portid() -> u32 {
    unsafe { bindings::rust_helper_netlink_port_current_portid() }
}

fn random_below(bound: u32) -> u32 {
    unsafe { bindings::rust_helper_netlink_port_random_below(bound) }
}

fn cond_resched() {
    unsafe { bindings::rust_helper_netlink_port_cond_resched() };
}

fn smp_wmb() {
    unsafe { bindings::rust_helper_netlink_port_smp_wmb() };
}

fn sock_state(sk: *const Sock) -> u8 {
    unsafe { bindings::rust_helper_netlink_port_sock_state(sk) }
}

fn dst_portid(sk: *const Sock) -> u32 {
    unsafe { bindings::rust_helper_netlink_port_dst_portid(sk) }
}

/// Looks up a netlink socket by network namespace, protocol, and port ID.
///
/// # Safety
///
/// `net` must remain valid for the duration of the lookup. A returned socket
/// has one caller-owned reference and must be released with `sock_put()`.
#[export]
unsafe extern "C" fn netlink_lookup(net: *mut Net, protocol: c_int, portid: u32) -> *mut Sock {
    record(Stage::LookupEntry);
    if gate(Stage::LookupEntry) {
        return null_mut();
    }

    rcu_read_lock();
    if gate(Stage::LookupRcu) {
        rcu_read_unlock();
        return null_mut();
    }

    let sk = lookup_hash(net, protocol, portid);
    if gate(Stage::LookupFound) {
        rcu_read_unlock();
        return null_mut();
    }
    if sk.is_null() {
        rcu_read_unlock();
        return null_mut();
    }

    sock_hold(sk);
    if gate(Stage::LookupHeld) {
        sock_put(sk);
        rcu_read_unlock();
        return null_mut();
    }
    rcu_read_unlock();
    sk
}

/// Inserts one socket into its protocol and namespace port table.
///
/// # Safety
///
/// `sk` must identify one live netlink socket. On success the socket is
/// published until `netlink_remove()` consumes the acquired reference.
#[export]
unsafe extern "C" fn netlink_insert(sk: *mut Sock, portid: u32) -> c_int {
    record(Stage::InsertEntry);
    if gate(Stage::InsertEntry) {
        return -(bindings::ENOMEM as c_int);
    }

    lock_sock(sk);
    if gate(Stage::InsertLocked) {
        release_sock(sk);
        return -(bindings::ENOMEM as c_int);
    }

    let err = if portid_of(sk) == portid {
        0
    } else {
        -(bindings::EBUSY as c_int)
    };
    if bound(sk) {
        release_sock(sk);
        return err;
    }

    // The port ID is read locklessly from netlink_getname().
    set_portid(sk, portid);
    sock_hold(sk);
    if gate(Stage::InsertHeld) {
        sock_put(sk);
        release_sock(sk);
        return -(bindings::ENOMEM as c_int);
    }

    let mut err = insert_hash(sk);
    if err != 0 {
        if err == -(bindings::EBUSY as c_int) {
            err = -(bindings::EOVERFLOW as c_int);
        }
        if err == -(bindings::EEXIST as c_int) {
            err = -(bindings::EADDRINUSE as c_int);
        }
        sock_put(sk);
        release_sock(sk);
        return err;
    }

    if gate(Stage::InsertHashed) {
        let _ = remove_hash(sk);
        sock_unref(sk);
        release_sock(sk);
        return -(bindings::ENOMEM as c_int);
    }

    // The socket becomes visible to lockless readers before bound publishes.
    smp_wmb();
    set_bound(sk, portid != 0);
    release_sock(sk);
    0
}

/// Acquires a destination socket by port ID and validates connected state.
///
/// # Safety
///
/// `ssk` must remain live for the call. Success returns one socket reference;
/// errors are `ERR_PTR()` values and never retain a reference.
#[export]
unsafe extern "C" fn netlink_getsockbyportid(ssk: *mut Sock, portid: u32) -> *mut Sock {
    record(Stage::GetsockEntry);
    if gate(Stage::GetsockEntry) {
        return error_ptr(-(bindings::ENOMEM as c_int));
    }

    let dest = unsafe { netlink_lookup(sock_net(ssk), protocol(ssk) as c_int, portid) };
    if dest.is_null() {
        return error_ptr(-(bindings::ECONNREFUSED as c_int));
    }
    if gate(Stage::GetsockFound) {
        sock_put(dest);
        return error_ptr(-(bindings::ENOMEM as c_int));
    }

    // Destination port and state may change concurrently in netlink_connect().
    if sock_state(dest) == bindings::NETLINK_CONNECTED as u8 && dst_portid(dest) != portid_of(ssk) {
        sock_put(dest);
        return error_ptr(-(bindings::ECONNREFUSED as c_int));
    }
    if gate(Stage::GetsockChecked) {
        sock_put(dest);
        return error_ptr(-(bindings::ENOMEM as c_int));
    }
    dest
}

/// Automatically selects and publishes a port ID for an unbound socket.
///
/// # Safety
///
/// `sock` must own a live netlink socket and remain valid during the call.
#[export]
unsafe extern "C" fn netlink_autobind(sock: *mut Socket) -> c_int {
    record(Stage::AutobindEntry);
    if gate(Stage::AutobindEntry) {
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The caller guarantees a live socket with a live owning sock.
    let sk = unsafe { (*sock).sk };
    let mut candidate = current_portid() as i32;
    let mut rover = -4096i32;

    loop {
        cond_resched();
        rcu_read_lock();
        let found = probe(sk, candidate as u32);
        rcu_read_unlock();
        if gate(Stage::AutobindProbe) {
            return -(bindings::ENOMEM as c_int);
        }

        if !found.is_null() {
            if rover == -4096 {
                let span = rover.wrapping_sub(i32::MIN) as u32;
                rover = i32::MIN.wrapping_add(random_below(span) as i32);
            } else if rover >= -4096 {
                rover = -4097;
            }
            candidate = rover;
            rover = rover.wrapping_sub(1);
            continue;
        }

        if gate(Stage::AutobindInsert) {
            return -(bindings::ENOMEM as c_int);
        }
        let err = unsafe { netlink_insert(sk, candidate as u32) };
        if err == -(bindings::EADDRINUSE as c_int) {
            continue;
        }
        return if err == -(bindings::EBUSY as c_int) {
            0
        } else {
            err
        };
    }
}

/// Removes a socket from its port table and completes listener accounting.
///
/// # Safety
///
/// `sk` must be a live netlink socket. Removal is idempotent for an unhashed
/// socket and consumes the reference acquired by successful insertion.
#[export]
unsafe extern "C" fn netlink_remove(sk: *mut Sock) {
    record(Stage::RemoveEntry);
    if gate(Stage::RemoveEntry) {
        return;
    }

    if remove_hash(sk) == 0 {
        sock_unref(sk);
    }
    if gate(Stage::RemoveHashed) {
        return;
    }

    table_grab();
    if subscriptions(sk) != 0 {
        remove_bind(sk);
    }
    if protocol(sk) == bindings::NETLINK_GENERIC {
        generic_count_inc();
    }
    table_ungrab();
}

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
/// Resets native netlink port stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_netlink_port_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Release);
}

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_netlink_port_state_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_netlink_port_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
/// Requests one failure at an operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_netlink_port_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_NETLINK_PORT_STATE_KUNIT_TEST)]
/// Observes or injects one declared stage without running a production entry.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_netlink_port_state_test_simulate_failure(stage: u32) -> c_int {
    if stage >= STAGE_COUNT as u32 {
        return -(bindings::EINVAL as c_int);
    }
    let selected = STAGE_VALUES[stage as usize];
    record(selected);
    if failure_requested(selected) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        -(bindings::ENOMEM as c_int)
    } else {
        -(bindings::EINVAL as c_int)
    }
}
