// SPDX-License-Identifier: GPL-2.0

//! Native socket bind and connect state.
//!
//! Rust owns generic bind and connect callback ordering, IPv4 local-address
//! validation, port reservation rollback, UDP auto-binding and connect, and
//! TCP stream connect state transitions. C retains socket and protocol
//! layouts, security and BPF hooks, address and route helpers, capability
//! checks, locks, wait primitives, callbacks, and diagnostics.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
};
use macros::export;

type Proto = bindings::proto;
type Sock = bindings::sock;
type SockaddrIn = bindings::sockaddr_in;
type SockaddrUnsized = bindings::sockaddr_unsized;
type Socket = bindings::socket;
type Storage = bindings::__kernel_sockaddr_storage;

const EADDRNOTAVAIL: c_int = -(bindings::EADDRNOTAVAIL as c_int);
const EACCES: c_int = -(bindings::EACCES as c_int);
const EAFNOSUPPORT: c_int = -(bindings::EAFNOSUPPORT as c_int);
const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EALREADY: c_int = -(bindings::EALREADY as c_int);
const ECONNABORTED: c_int = -(bindings::ECONNABORTED as c_int);
const EINPROGRESS: c_int = -(bindings::EINPROGRESS as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const EISCONN: c_int = -(bindings::EISCONN as c_int);
const EPIPE: c_int = -(bindings::EPIPE as c_int);

const AF_INET: u16 = bindings::AF_INET as u16;
const AF_UNSPEC: u16 = bindings::AF_UNSPEC as u16;

const BIND_FORCE_ADDRESS_NO_PORT: c_uint = bindings::RUST_BIND_FORCE_ADDRESS_NO_PORT as c_uint;
const BIND_WITH_LOCK: c_uint = bindings::RUST_BIND_WITH_LOCK as c_uint;
const BIND_FROM_BPF: c_uint = bindings::RUST_BIND_FROM_BPF as c_uint;
const BIND_NO_CAP_NET_BIND_SERVICE: c_uint = bindings::RUST_BIND_NO_CAP_NET_BIND_SERVICE as c_uint;

const RTN_BROADCAST: c_uint = bindings::RTN_BROADCAST as c_uint;
const RTN_MULTICAST: c_uint = bindings::RTN_MULTICAST as c_uint;

const SS_UNCONNECTED: bindings::socket_state = bindings::socket_state_SS_UNCONNECTED;
const SS_CONNECTING: bindings::socket_state = bindings::socket_state_SS_CONNECTING;
const SS_CONNECTED: bindings::socket_state = bindings::socket_state_SS_CONNECTED;
const SS_DISCONNECTING: bindings::socket_state = bindings::socket_state_SS_DISCONNECTING;

const TCP_CLOSE: u8 = bindings::TCP_CLOSE as u8;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    GenericBindEntry = 0,
    GenericBindSecurity = 1,
    GenericBindOps = 2,
    GenericConnectEntry = 3,
    GenericConnectSecurity = 4,
    GenericConnectOps = 5,
    InetBindEntry = 6,
    InetBindProto = 7,
    InetBindLength = 8,
    InetBindBpf = 9,
    InetBindCore = 10,
    InetBindFamily = 11,
    InetBindRoute = 12,
    InetBindAddress = 13,
    InetBindCapability = 14,
    InetBindLock = 15,
    InetBindState = 16,
    InetBindPort = 17,
    InetBindPost = 18,
    InetBindPublish = 19,
    InetBindUnlock = 20,
    InetDgramEntry = 21,
    InetDgramLength = 22,
    InetDgramDisconnect = 23,
    InetDgramPreconnect = 24,
    InetDgramAutobind = 25,
    InetDgramConnect = 26,
    InetStreamEntry = 27,
    InetStreamLength = 28,
    InetStreamDisconnect = 29,
    InetStreamState = 30,
    InetStreamPreconnect = 31,
    InetStreamConnect = 32,
    InetStreamWait = 33,
    InetStreamSignal = 34,
    InetStreamDisconnects = 35,
    InetStreamClosed = 36,
    InetStreamError = 37,
    InetStreamUnlock = 38,
}

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::InetStreamUnlock as usize + 1;
#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
#[inline]
fn injected(stage: Stage) -> bool {
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST))]
#[inline]
fn injected(_stage: Stage) -> bool {
    false
}

#[inline]
fn reach(stage: Stage) -> c_int {
    record(stage);
    if injected(stage) {
        EIO
    } else {
        0
    }
}

struct SockLock(*mut Sock);

impl SockLock {
    fn acquire(sk: *mut Sock) -> Self {
        // SAFETY: The caller supplied a live socket for the bind operation.
        unsafe { bindings::rust_helper_inet_lock_sock(sk) };
        Self(sk)
    }
}

impl Drop for SockLock {
    fn drop(&mut self) {
        // SAFETY: This guard acquired the socket lock above.
        unsafe { bindings::rust_helper_inet_release_sock(self.0) };
    }
}

/// Dispatches a bind through security and protocol callbacks.
///
/// # Safety
///
/// `sock` and `address` must remain live for the complete operation.
#[export]
unsafe extern "C" fn __sys_bind_socket(
    sock: *mut Socket,
    address: *mut Storage,
    addrlen: c_int,
) -> c_int {
    let error = reach(Stage::GenericBindEntry);
    if error != 0 {
        return error;
    }
    let error = reach(Stage::GenericBindSecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket and address are retained by the caller.
    let error = unsafe { bindings::rust_helper_socket_bind_security(sock, address, addrlen) };
    if error != 0 {
        return error;
    }
    let error = reach(Stage::GenericBindOps);
    if error != 0 {
        return error;
    }
    // SAFETY: The security hook accepted the same live callback arguments.
    unsafe { bindings::rust_helper_socket_bind_ops(sock, address, addrlen) }
}

/// Dispatches a connect through security and protocol callbacks.
///
/// # Safety
///
/// `sock` and `address` must remain live for the complete operation.
#[export]
unsafe extern "C" fn connect_socket(
    sock: *mut Socket,
    address: *mut Storage,
    addrlen: c_int,
    flags: c_int,
) -> c_int {
    let error = reach(Stage::GenericConnectEntry);
    if error != 0 {
        return error;
    }
    let error = reach(Stage::GenericConnectSecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket and address are retained by the caller.
    let error = unsafe { bindings::rust_helper_socket_connect_sec(sock, address, addrlen) };
    if error != 0 {
        return error;
    }
    let error = reach(Stage::GenericConnectOps);
    if error != 0 {
        return error;
    }
    // SAFETY: The security hook accepted the same live callback arguments.
    unsafe { bindings::rust_helper_socket_connect_ops(sock, address, addrlen, flags) }
}

/// Binds a kernel-space address to a socket.
///
/// # Safety
///
/// `sock` must be live and `addr` must describe at least `addrlen` readable
/// bytes.
#[export]
unsafe extern "C" fn kernel_bind(
    sock: *mut Socket,
    addr: *mut SockaddrUnsized,
    addrlen: c_int,
) -> c_int {
    let mut address = MaybeUninit::<Storage>::uninit();
    // SAFETY: The helper retains the original fixed-copy contract and the
    // caller guarantees the source extent.
    unsafe {
        bindings::rust_helper_socket_copy_addr(address.as_mut_ptr(), addr, addrlen);
        bindings::rust_helper_socket_bind_ops(sock, address.as_mut_ptr(), addrlen)
    }
}

/// Connects a kernel-space address to a socket.
///
/// # Safety
///
/// `sock` must be live and `addr` must describe at least `addrlen` readable
/// bytes.
#[export]
unsafe extern "C" fn kernel_connect(
    sock: *mut Socket,
    addr: *mut SockaddrUnsized,
    addrlen: c_int,
    flags: c_int,
) -> c_int {
    let mut address = MaybeUninit::<Storage>::uninit();
    // SAFETY: The helper retains the original fixed-copy contract and the
    // caller guarantees the source extent.
    unsafe {
        bindings::rust_helper_socket_copy_addr(address.as_mut_ptr(), addr, addrlen);
        bindings::rust_helper_socket_connect_ops(sock, address.as_mut_ptr(), addrlen, flags)
    }
}

/// Selects and applies the IPv4 bind path.
///
/// # Safety
///
/// `sk` must be live and `uaddr` must describe at least `addr_len` readable
/// bytes.
#[export]
unsafe extern "C" fn inet_bind_sk(
    sk: *mut Sock,
    uaddr: *mut SockaddrUnsized,
    addr_len: c_int,
) -> c_int {
    let error = reach(Stage::InetBindEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The caller supplies a live socket with a stable protocol table.
    let prot = unsafe { bindings::rust_helper_inet_proto_read(sk) };
    let error = reach(Stage::InetBindProto);
    if error != 0 {
        return error;
    }
    let bind = if prot.is_null() {
        None
    } else {
        // SAFETY: The protocol pointer remains live for the bind operation.
        unsafe { (*prot).bind }
    };
    if let Some(bind) = bind {
        // SAFETY: The protocol callback owns the bind transition.
        return unsafe { bind(sk, uaddr, addr_len) };
    }

    let error = reach(Stage::InetBindLength);
    if error != 0 {
        return error;
    }
    if addr_len < core::mem::size_of::<SockaddrIn>() as c_int {
        return EINVAL;
    }

    let mut addr_len = addr_len;
    let mut flags = BIND_WITH_LOCK;
    let error = reach(Stage::InetBindBpf);
    if error != 0 {
        return error;
    }
    // SAFETY: A live socket and address permit the original pre-bind hook.
    let error =
        unsafe { bindings::rust_helper_inet_bind_bpf(sk, uaddr, &mut addr_len, &mut flags) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::InetBindCore);
    if error != 0 {
        return error;
    }
    // SAFETY: The retained hook may update length and flags but keeps both
    // pointers live.
    unsafe { __inet_bind(sk, uaddr, addr_len, flags) }
}

/// Binds a socket address through the IPv4 socket operation.
///
/// # Safety
///
/// `sock` and `uaddr` must remain live for the complete operation.
#[export]
unsafe extern "C" fn inet_bind(
    sock: *mut Socket,
    uaddr: *mut SockaddrUnsized,
    addr_len: c_int,
) -> c_int {
    // SAFETY: An IPv4 socket owns a live sock for the bind operation.
    unsafe { inet_bind_sk((*sock).sk, uaddr, addr_len) }
}

/// Validates and publishes an IPv4 local address and port.
///
/// # Safety
///
/// `sk` must be live and `uaddr` must describe at least `addr_len` readable
/// bytes.
#[export]
unsafe extern "C" fn __inet_bind(
    sk: *mut Sock,
    uaddr: *mut SockaddrUnsized,
    _addr_len: c_int,
    flags: c_uint,
) -> c_int {
    // SAFETY: The caller checked the IPv4 address extent.
    let addr = unsafe { &*uaddr.cast::<SockaddrIn>() };

    let error = reach(Stage::InetBindFamily);
    if error != 0 {
        return error;
    }
    if addr.sin_family != AF_INET && (addr.sin_family != AF_UNSPEC || addr.sin_addr.s_addr != 0) {
        return EAFNOSUPPORT;
    }

    let error = reach(Stage::InetBindRoute);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket supplies its namespace and bound device.
    let address_type = unsafe { bindings::rust_helper_inet_addr_type(sk, addr.sin_addr.s_addr) };

    let error = reach(Stage::InetBindAddress);
    if error != 0 {
        return error;
    }
    // SAFETY: Address validation reads the live socket and address policy.
    if unsafe {
        !bindings::rust_helper_inet_addr_valid_or_nonlocal(sk, addr.sin_addr.s_addr, address_type)
    } {
        return EADDRNOTAVAIL;
    }

    let snum = u16::from_be(addr.sin_port);
    let error = reach(Stage::InetBindCapability);
    if error != 0 {
        return error;
    }
    if flags & BIND_NO_CAP_NET_BIND_SERVICE == 0 && snum != 0 {
        // SAFETY: The capability query reads the live socket port policy.
        if unsafe { bindings::rust_helper_inet_port_needs_bind_service(sk, snum) } {
            // SAFETY: The capability query reads the socket network namespace.
            if unsafe { !bindings::rust_helper_inet_ns_capable(sk) } {
                return EACCES;
            }
        }
    }

    let error = reach(Stage::InetBindLock);
    if error != 0 {
        return error;
    }
    let _guard = if flags & BIND_WITH_LOCK != 0 {
        Some(SockLock::acquire(sk))
    } else {
        None
    };

    let error = reach(Stage::InetBindState);
    if error != 0 {
        return error;
    }
    // SAFETY: The socket lock protects the active-state and port fields.
    let (state, num) = unsafe {
        (
            bindings::rust_helper_inet_sk_state(sk),
            bindings::rust_helper_inet_num(sk),
        )
    };
    if state != TCP_CLOSE || num != 0 {
        return EINVAL;
    }

    let use_device = address_type == RTN_MULTICAST || address_type == RTN_BROADCAST;
    // SAFETY: The socket lock protects both local-address fields.
    unsafe { bindings::rust_helper_inet_set_bind_addr(sk, addr.sin_addr.s_addr, use_device) };

    let address_no_port = if snum == 0 {
        // SAFETY: The live socket supplies its local bind policy.
        unsafe { bindings::rust_helper_inet_bind_address_no_port(sk) }
    } else {
        false
    };
    let reserve_port = snum != 0 || !(address_no_port || flags & BIND_FORCE_ADDRESS_NO_PORT != 0);
    if reserve_port {
        let error = reach(Stage::InetBindPort);
        if error != 0 {
            // SAFETY: This path published the candidate local address.
            unsafe { bindings::rust_helper_inet_clear_bind_addr(sk) };
            return error;
        }

        // SAFETY: The protocol table remains live under the socket lock.
        let prot = unsafe { bindings::rust_helper_inet_proto_read(sk) };
        // SAFETY: The live protocol owns the port reservation callback.
        let error = unsafe { bindings::rust_helper_inet_proto_get_port(prot, sk, snum) };
        if error != 0 {
            // SAFETY: The failed reservation leaves the candidate address.
            unsafe { bindings::rust_helper_inet_clear_bind_addr(sk) };
            return error;
        }

        if flags & BIND_FROM_BPF == 0 {
            let error = reach(Stage::InetBindPost);
            if error != 0 {
                // SAFETY: The reserved port and candidate address belong to
                // this failed bind.
                unsafe {
                    bindings::rust_helper_inet_clear_bind_addr(sk);
                    bindings::rust_helper_inet_proto_put_port(prot, sk);
                }
                return error;
            }
            // SAFETY: The post-bind hook inspects the reserved socket.
            let error = unsafe { bindings::rust_helper_inet_post_bind_bpf(sk) };
            if error != 0 {
                // SAFETY: A failed post-bind hook releases the reservation.
                unsafe {
                    bindings::rust_helper_inet_clear_bind_addr(sk);
                    bindings::rust_helper_inet_proto_put_port(prot, sk);
                }
                return error;
            }
        }
    }

    let error = reach(Stage::InetBindPublish);
    if error != 0 {
        if reserve_port {
            // SAFETY: The reserved port belongs to this failed bind.
            unsafe {
                let prot = bindings::rust_helper_inet_proto_read(sk);
                bindings::rust_helper_inet_clear_bind_addr(sk);
                bindings::rust_helper_inet_proto_put_port(prot, sk);
            }
        } else {
            // SAFETY: The candidate address belongs to this failed bind.
            unsafe { bindings::rust_helper_inet_clear_bind_addr(sk) };
        }
        return error;
    }

    // SAFETY: The socket lock protects the bind publication fields.
    unsafe { bindings::rust_helper_inet_finish_bind(sk, snum) };
    reach(Stage::InetBindUnlock)
}

/// Connects an IPv4 datagram socket or removes its peer.
///
/// # Safety
///
/// `sock` and `uaddr` must remain live for the complete operation.
#[export]
unsafe extern "C" fn inet_dgram_connect(
    sock: *mut Socket,
    uaddr: *mut SockaddrUnsized,
    addr_len: c_int,
    flags: c_int,
) -> c_int {
    let error = reach(Stage::InetDgramEntry);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller supplied a live socket.
    let sk = unsafe { (*sock).sk };

    let error = reach(Stage::InetDgramLength);
    if error != 0 {
        return error;
    }
    if addr_len < core::mem::size_of::<u16>() as c_int {
        return EINVAL;
    }

    // SAFETY: The caller guarantees at least the family prefix.
    let prot = unsafe { bindings::rust_helper_inet_proto_read(sk) };
    // SAFETY: The family prefix is live for the complete call.
    let family = unsafe { (*uaddr).sa_family };
    if family == AF_UNSPEC {
        let error = reach(Stage::InetDgramDisconnect);
        if error != 0 {
            return error;
        }
        // SAFETY: The captured protocol owns disconnect state.
        return unsafe { bindings::rust_helper_inet_proto_disconnect(prot, sk, flags) };
    }

    let error = reach(Stage::InetDgramPreconnect);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket supplies BPF pre-connect policy.
    if unsafe { bindings::rust_helper_inet_pre_connect_enabled(sk) } {
        // SAFETY: The captured protocol owns the pre-connect callback.
        let error =
            unsafe { bindings::rust_helper_inet_proto_pre_connect(prot, sk, uaddr, addr_len) };
        if error != 0 {
            return error;
        }
    }

    let error = reach(Stage::InetDgramAutobind);
    if error != 0 {
        return error;
    }
    // SAFETY: The socket lock inside autobind protects the local port.
    if unsafe {
        bindings::rust_helper_inet_num(sk) == 0 && bindings::rust_helper_inet_autobind(sk) != 0
    } {
        return EAGAIN;
    }

    let error = reach(Stage::InetDgramConnect);
    if error != 0 {
        return error;
    }
    // SAFETY: The captured protocol owns the final datagram connect callback.
    unsafe { bindings::rust_helper_inet_proto_connect(prot, sk, uaddr, addr_len) }
}

/// Converts a closed stream state into the original connect error result.
///
/// # Safety
///
/// The caller must hold the socket lock. `sock`, `sk`, and `prot` must remain
/// live for the complete recovery transition.
unsafe fn stream_connect_error(
    sock: *mut Socket,
    sk: *mut Sock,
    prot: *const Proto,
    flags: c_int,
) -> c_int {
    // SAFETY: The caller holds the socket lock and reached the close state.
    let error = unsafe {
        let error = bindings::rust_helper_inet_sock_error(sk);
        if error != 0 {
            error
        } else {
            ECONNABORTED
        }
    };
    // SAFETY: The socket lock protects the connect state.
    unsafe {
        (*sock).state = SS_UNCONNECTED;
        bindings::rust_helper_inet_connect_disconnects_inc(sk);
    }
    // SAFETY: The captured protocol owns disconnect recovery.
    let error_disconnect = unsafe { bindings::rust_helper_inet_proto_disconnect(prot, sk, flags) };

    if error_disconnect != 0 {
        // SAFETY: The socket lock protects the recovered connect state.
        unsafe { (*sock).state = SS_DISCONNECTING };
    }
    error
}

/// Applies the IPv4 stream connect state machine.
///
/// # Safety
///
/// The caller must hold the socket lock. `sock` must be live. `uaddr` must be
/// null or describe at least `addr_len` readable bytes.
#[export]
unsafe extern "C" fn __inet_stream_connect(
    sock: *mut Socket,
    uaddr: *mut SockaddrUnsized,
    addr_len: c_int,
    flags: c_int,
    is_sendmsg: c_int,
) -> c_int {
    let error = reach(Stage::InetStreamEntry);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller owns the socket lock and a live socket.
    let sk = unsafe { (*sock).sk };

    if !uaddr.is_null() {
        let error = reach(Stage::InetStreamLength);
        if error != 0 {
            return error;
        }
        if addr_len < core::mem::size_of::<u16>() as c_int {
            return EINVAL;
        }

        // SAFETY: The caller guarantees at least the family prefix.
        if unsafe { (*uaddr).sa_family } == AF_UNSPEC {
            let error = reach(Stage::InetStreamDisconnect);
            if error != 0 {
                return error;
            }
            // SAFETY: The socket lock protects the disconnect counter.
            unsafe { bindings::rust_helper_inet_connect_disconnects_inc(sk) };
            // SAFETY: The live socket supplies the current protocol.
            let prot = unsafe { bindings::rust_helper_inet_proto_read(sk) };
            // SAFETY: The protocol owns the disconnect transition.
            let error = unsafe { bindings::rust_helper_inet_proto_disconnect(prot, sk, flags) };
            // SAFETY: The socket lock protects the connect state.
            unsafe {
                (*sock).state = if error != 0 {
                    SS_DISCONNECTING
                } else {
                    SS_UNCONNECTED
                };
            }
            return error;
        }
    }

    let error = reach(Stage::InetStreamState);
    if error != 0 {
        return error;
    }
    // SAFETY: The socket lock protects the connect state.
    let mut error = match unsafe { (*sock).state } {
        SS_CONNECTED => return EISCONN,
        SS_CONNECTING => {
            // SAFETY: The socket lock protects the delayed-connect policy.
            let defer_connect = unsafe { bindings::rust_helper_inet_defer_connect(sk) };
            if defer_connect {
                if is_sendmsg != 0 {
                    EINPROGRESS
                } else {
                    EISCONN
                }
            } else {
                EALREADY
            }
        }
        SS_UNCONNECTED => {
            // SAFETY: The socket lock protects the TCP state.
            if unsafe { bindings::rust_helper_inet_sk_state(sk) } != TCP_CLOSE {
                return EISCONN;
            }

            let error = reach(Stage::InetStreamPreconnect);
            if error != 0 {
                return error;
            }
            // SAFETY: The socket lock protects the current protocol.
            let prot = unsafe { bindings::rust_helper_inet_proto_read(sk) };
            // SAFETY: The current policy enables the pre-connect hook.
            if unsafe { bindings::rust_helper_inet_pre_connect_enabled(sk) } {
                // SAFETY: The protocol owns the pre-connect callback.
                let error = unsafe {
                    bindings::rust_helper_inet_proto_pre_connect(prot, sk, uaddr, addr_len)
                };
                if error != 0 {
                    return error;
                }
            }

            let error = reach(Stage::InetStreamConnect);
            if error != 0 {
                return error;
            }
            // SAFETY: The protocol owns the connect transition.
            let error =
                unsafe { bindings::rust_helper_inet_proto_connect(prot, sk, uaddr, addr_len) };
            if error < 0 {
                return error;
            }

            // SAFETY: The socket lock protects the connect state.
            unsafe { (*sock).state = SS_CONNECTING };
            // SAFETY: The socket lock protects the delayed-connect policy.
            let defer_connect = unsafe { bindings::rust_helper_inet_defer_connect(sk) };
            if error == 0 && defer_connect {
                return 0;
            }
            EINPROGRESS
        }
        _ => return EINVAL,
    };

    // SAFETY: The live socket supplies its send timeout.
    let timeo = unsafe { bindings::rust_helper_inet_connect_sndtimeo(sk, flags) };
    let error_injection = reach(Stage::InetStreamWait);
    if error_injection != 0 {
        return error_injection;
    }

    // SAFETY: The socket lock keeps connect state stable between checks.
    if unsafe { bindings::rust_helper_inet_connect_wait_needed(sk) } {
        // SAFETY: The live TCP socket supplies Fast Open write bias.
        let writebias = unsafe { bindings::rust_helper_inet_connect_writebias(sk) };
        // SAFETY: The socket lock protects the disconnect counter.
        let disconnects = unsafe { bindings::rust_helper_inet_connect_disconnects(sk) };

        if timeo == 0 {
            return error;
        }
        // SAFETY: The wait helper retains the original socket lock handoff.
        let timeo = unsafe { bindings::rust_helper_inet_wait_for_connect(sk, timeo, writebias) };
        if timeo == 0 {
            return error;
        }

        // SAFETY: The wait helper returned remaining time in the same format.
        error = unsafe { bindings::rust_helper_inet_sock_intr_errno(timeo) as c_int };
        let error_injection = reach(Stage::InetStreamSignal);
        if error_injection != 0 {
            return error_injection;
        }
        // SAFETY: The wait helper restored the socket lock.
        if unsafe { bindings::rust_helper_inet_connect_signal_pending() } {
            return error;
        }
        let error_injection = reach(Stage::InetStreamDisconnects);
        if error_injection != 0 {
            return error_injection;
        }
        // SAFETY: The wait helper restored the socket lock.
        let current_disconnects = unsafe { bindings::rust_helper_inet_connect_disconnects(sk) };
        if disconnects != current_disconnects {
            return EPIPE;
        }
    }

    let error_injection = reach(Stage::InetStreamClosed);
    if error_injection != 0 {
        return error_injection;
    }
    let error_injection = reach(Stage::InetStreamError);
    if error_injection != 0 {
        return error_injection;
    }
    // SAFETY: The socket lock protects the final protocol state.
    if unsafe { bindings::rust_helper_inet_sk_state(sk) } == TCP_CLOSE {
        // SAFETY: The socket lock is held and the protocol remains live.
        let prot = unsafe { bindings::rust_helper_inet_proto_read(sk) };
        // SAFETY: The close state requires the original recovery transition.
        return unsafe { stream_connect_error(sock, sk, prot, flags) };
    }

    // SAFETY: The socket lock protects the completed connect state.
    unsafe { (*sock).state = SS_CONNECTED };
    0
}

/// Connects an IPv4 stream socket while holding its lock.
///
/// # Safety
///
/// `sock` and `uaddr` must remain live for the complete operation.
#[export]
unsafe extern "C" fn inet_stream_connect(
    sock: *mut Socket,
    uaddr: *mut SockaddrUnsized,
    addr_len: c_int,
    flags: c_int,
) -> c_int {
    // SAFETY: The caller transfers exclusive stream-connect ownership.
    let sk = unsafe { (*sock).sk };
    let guard = SockLock::acquire(sk);
    // SAFETY: The socket lock is held for the complete state machine.
    let error = unsafe { __inet_stream_connect(sock, uaddr, addr_len, flags, 0) };
    let error_injection = reach(Stage::InetStreamUnlock);
    drop(guard);
    if error_injection != 0 {
        error_injection
    } else {
        error
    }
}

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
/// Clears bind and connect test state.
#[export]
extern "C" fn rust_bind_connect_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
/// Arms one bind or connect failure stage.
#[export]
extern "C" fn rust_bind_connect_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
/// Returns the number of times one stage was reached.
#[export]
extern "C" fn rust_bind_connect_test_count(stage: c_uint) -> c_int {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
}

#[cfg(CONFIG_SOCKET_BIND_CONNECT_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_bind_connect_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Acquire) as c_int
}
