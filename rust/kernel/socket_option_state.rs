// SPDX-License-Identifier: GPL-2.0

//! Native generic socket option state.
//!
//! Rust owns option dispatch, argument validation, permission and ordering
//! decisions, lock and error sequencing, and result publication. C retains
//! socket and protocol layouts, sockptr copies, protocol callbacks, device and
//! security operations, BPF boundaries, and memory accounting primitives.

// This is a narrow C FFI boundary over validated socket and sockptr layouts.
#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::ref_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::{self, MaybeUninit};
use macros::export;

#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Sock = bindings::sock;
type SockPtr = bindings::sockptr_t;

const EACCES: c_int = -(bindings::EACCES as c_int);
const EDOM: c_int = -(bindings::EDOM as c_int);
const EFAULT: c_int = -(bindings::EFAULT as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const ENOPROTOOPT: c_int = -(bindings::ENOPROTOOPT as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

const SO_DEBUG: c_int = bindings::SO_DEBUG as c_int;
const SO_REUSEADDR: c_int = bindings::SO_REUSEADDR as c_int;
const SO_TYPE: c_int = bindings::SO_TYPE as c_int;
const SO_ERROR: c_int = bindings::SO_ERROR as c_int;
const SO_DONTROUTE: c_int = bindings::SO_DONTROUTE as c_int;
const SO_BROADCAST: c_int = bindings::SO_BROADCAST as c_int;
const SO_SNDBUF: c_int = bindings::SO_SNDBUF as c_int;
const SO_RCVBUF: c_int = bindings::SO_RCVBUF as c_int;
const SO_SNDBUFFORCE: c_int = bindings::SO_SNDBUFFORCE as c_int;
const SO_RCVBUFFORCE: c_int = bindings::SO_RCVBUFFORCE as c_int;
const SO_KEEPALIVE: c_int = bindings::SO_KEEPALIVE as c_int;
const SO_OOBINLINE: c_int = bindings::SO_OOBINLINE as c_int;
const SO_NO_CHECK: c_int = bindings::SO_NO_CHECK as c_int;
const SO_PRIORITY: c_int = bindings::SO_PRIORITY as c_int;
const SO_LINGER: c_int = bindings::SO_LINGER as c_int;
const SO_BSDCOMPAT: c_int = bindings::SO_BSDCOMPAT as c_int;
const SO_REUSEPORT: c_int = bindings::SO_REUSEPORT as c_int;
const SO_PASSCRED: c_int = bindings::SO_PASSCRED as c_int;
const SO_PEERCRED: c_int = bindings::SO_PEERCRED as c_int;
const SO_RCVLOWAT: c_int = bindings::SO_RCVLOWAT as c_int;
const SO_SNDLOWAT: c_int = bindings::SO_SNDLOWAT as c_int;
const SO_RCVTIMEO_OLD: c_int = bindings::SO_RCVTIMEO_OLD as c_int;
const SO_SNDTIMEO_OLD: c_int = bindings::SO_SNDTIMEO_OLD as c_int;
const SO_BINDTODEVICE: c_int = bindings::SO_BINDTODEVICE as c_int;
const SO_ATTACH_FILTER: c_int = bindings::SO_ATTACH_FILTER as c_int;
const SO_DETACH_FILTER: c_int = bindings::SO_DETACH_FILTER as c_int;
const SO_GET_FILTER: c_int = bindings::SO_GET_FILTER as c_int;
const SO_PEERNAME: c_int = bindings::SO_PEERNAME as c_int;
const SO_TIMESTAMP_OLD: c_int = bindings::SO_TIMESTAMP_OLD as c_int;
const SO_ACCEPTCONN: c_int = bindings::SO_ACCEPTCONN as c_int;
const SO_PEERSEC: c_int = bindings::SO_PEERSEC as c_int;
const SO_PASSSEC: c_int = bindings::SO_PASSSEC as c_int;
const SO_TIMESTAMPNS_OLD: c_int = bindings::SO_TIMESTAMPNS_OLD as c_int;
const SO_MARK: c_int = bindings::SO_MARK as c_int;
const SO_TIMESTAMPING_OLD: c_int = bindings::SO_TIMESTAMPING_OLD as c_int;
const SO_PROTOCOL: c_int = bindings::SO_PROTOCOL as c_int;
const SO_DOMAIN: c_int = bindings::SO_DOMAIN as c_int;
const SO_RXQ_OVFL: c_int = bindings::SO_RXQ_OVFL as c_int;
const SO_WIFI_STATUS: c_int = bindings::SO_WIFI_STATUS as c_int;
const SO_PEEK_OFF: c_int = bindings::SO_PEEK_OFF as c_int;
const SO_NOFCS: c_int = bindings::SO_NOFCS as c_int;
const SO_LOCK_FILTER: c_int = bindings::SO_LOCK_FILTER as c_int;
const SO_SELECT_ERR_QUEUE: c_int = bindings::SO_SELECT_ERR_QUEUE as c_int;
const SO_BUSY_POLL: c_int = bindings::SO_BUSY_POLL as c_int;
const SO_MAX_PACING_RATE: c_int = bindings::SO_MAX_PACING_RATE as c_int;
const SO_BPF_EXTENSIONS: c_int = bindings::SO_BPF_EXTENSIONS as c_int;
const SO_INCOMING_CPU: c_int = bindings::SO_INCOMING_CPU as c_int;
const SO_ATTACH_BPF: c_int = bindings::SO_ATTACH_BPF as c_int;
const SO_ATTACH_REUSEPORT_CBPF: c_int = bindings::SO_ATTACH_REUSEPORT_CBPF as c_int;
const SO_ATTACH_REUSEPORT_EBPF: c_int = bindings::SO_ATTACH_REUSEPORT_EBPF as c_int;
const SO_CNX_ADVICE: c_int = bindings::SO_CNX_ADVICE as c_int;
const SO_MEMINFO: c_int = bindings::SO_MEMINFO as c_int;
const SO_INCOMING_NAPI_ID: c_int = bindings::SO_INCOMING_NAPI_ID as c_int;
const SO_COOKIE: c_int = bindings::SO_COOKIE as c_int;
const SO_PEERGROUPS: c_int = bindings::SO_PEERGROUPS as c_int;
const SO_ZEROCOPY: c_int = bindings::SO_ZEROCOPY as c_int;
const SO_TXTIME: c_int = bindings::SO_TXTIME as c_int;
const SO_BINDTOIFINDEX: c_int = bindings::SO_BINDTOIFINDEX as c_int;
const SO_TIMESTAMP_NEW: c_int = bindings::SO_TIMESTAMP_NEW as c_int;
const SO_TIMESTAMPNS_NEW: c_int = bindings::SO_TIMESTAMPNS_NEW as c_int;
const SO_TIMESTAMPING_NEW: c_int = bindings::SO_TIMESTAMPING_NEW as c_int;
const SO_RCVTIMEO_NEW: c_int = bindings::SO_RCVTIMEO_NEW as c_int;
const SO_SNDTIMEO_NEW: c_int = bindings::SO_SNDTIMEO_NEW as c_int;
const SO_DETACH_REUSEPORT_BPF: c_int = bindings::SO_DETACH_REUSEPORT_BPF as c_int;
const SO_PREFER_BUSY_POLL: c_int = bindings::SO_PREFER_BUSY_POLL as c_int;
const SO_BUSY_POLL_BUDGET: c_int = bindings::SO_BUSY_POLL_BUDGET as c_int;
const SO_NETNS_COOKIE: c_int = bindings::SO_NETNS_COOKIE as c_int;
const SO_BUF_LOCK: c_int = bindings::SO_BUF_LOCK as c_int;
const SO_RESERVE_MEM: c_int = bindings::SO_RESERVE_MEM as c_int;
const SO_TXREHASH: c_int = bindings::SO_TXREHASH as c_int;
const SO_RCVMARK: c_int = bindings::SO_RCVMARK as c_int;
const SO_PASSPIDFD: c_int = bindings::SO_PASSPIDFD as c_int;
const SO_PEERPIDFD: c_int = bindings::SO_PEERPIDFD as c_int;
const SO_DEVMEM_DONTNEED: c_int = bindings::SO_DEVMEM_DONTNEED as c_int;
const SO_RCVPRIORITY: c_int = bindings::SO_RCVPRIORITY as c_int;
const SO_PASSRIGHTS: c_int = bindings::SO_PASSRIGHTS as c_int;

const SOCK_DBG: c_int = bindings::sock_flags_SOCK_DBG as c_int;
const SOCK_KEEPOPEN: c_int = bindings::sock_flags_SOCK_KEEPOPEN as c_int;
const SOCK_LINGER: c_int = bindings::sock_flags_SOCK_LINGER as c_int;
const SOCK_BROADCAST: c_int = bindings::sock_flags_SOCK_BROADCAST as c_int;
const SOCK_RCVTSTAMP: c_int = bindings::sock_flags_SOCK_RCVTSTAMP as c_int;
const SOCK_RCVTSTAMPNS: c_int = bindings::sock_flags_SOCK_RCVTSTAMPNS as c_int;
const SOCK_LOCALROUTE: c_int = bindings::sock_flags_SOCK_LOCALROUTE as c_int;
const SOCK_URGINLINE: c_int = bindings::sock_flags_SOCK_URGINLINE as c_int;
const SOCK_RXQ_OVFL: c_int = bindings::sock_flags_SOCK_RXQ_OVFL as c_int;
const SOCK_ZEROCOPY: c_int = bindings::sock_flags_SOCK_ZEROCOPY as c_int;
const SOCK_WIFI_STATUS: c_int = bindings::sock_flags_SOCK_WIFI_STATUS as c_int;
const SOCK_NOFCS: c_int = bindings::sock_flags_SOCK_NOFCS as c_int;
const SOCK_FILTER_LOCKED: c_int = bindings::sock_flags_SOCK_FILTER_LOCKED as c_int;
const SOCK_SELECT_ERR_QUEUE: c_int = bindings::sock_flags_SOCK_SELECT_ERR_QUEUE as c_int;
const SOCK_TXTIME: c_int = bindings::sock_flags_SOCK_TXTIME as c_int;
const SOCK_TSTAMP_NEW: c_int = bindings::sock_flags_SOCK_TSTAMP_NEW as c_int;
const SOCK_RCVMARK: c_int = bindings::sock_flags_SOCK_RCVMARK as c_int;
const SOCK_RCVPRIORITY: c_int = bindings::sock_flags_SOCK_RCVPRIORITY as c_int;
const SOCK_TIMESTAMPING_ANY: c_int = bindings::sock_flags_SOCK_TIMESTAMPING_ANY as c_int;

const RUST_SOCKET_OPTION_SNDBUF: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_SNDBUF;
const RUST_SOCKET_OPTION_RCVBUF: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_RCVBUF;
const RUST_SOCKET_OPTION_REUSE: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_REUSE;
const RUST_SOCKET_OPTION_REUSEPORT: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_REUSEPORT;
const RUST_SOCKET_OPTION_NO_CHECK_TX: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_NO_CHECK_TX;
const RUST_SOCKET_OPTION_PRIORITY: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_PRIORITY;
const RUST_SOCKET_OPTION_LINGER_TIME: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_LINGER_TIME;
const RUST_SOCKET_OPTION_RCV_LOWAT: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_RCV_LOWAT;
const RUST_SOCKET_OPTION_TYPE: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_TYPE;
const RUST_SOCKET_OPTION_PROTOCOL: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_PROTOCOL;
const RUST_SOCKET_OPTION_FAMILY: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_FAMILY;
const RUST_SOCKET_OPTION_STATE: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_STATE;
const RUST_SOCKET_OPTION_ERR: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_ERR;
const RUST_SOCKET_OPTION_ERR_SOFT: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_ERR_SOFT;
const RUST_SOCKET_OPTION_MARK: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_MARK;
const RUST_SOCKET_OPTION_PEEK_OFF: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_PEEK_OFF;
const RUST_SOCKET_OPTION_INCOMING_CPU: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_INCOMING_CPU;
const RUST_SOCKET_OPTION_USER_LOCKS: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_USER_LOCKS;
const RUST_SOCKET_OPTION_RESERVED_MEM: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_RESERVED_MEM;
const RUST_SOCKET_OPTION_BOUND_DEV_IF: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_BOUND_DEV_IF;
const RUST_SOCKET_OPTION_TXREHASH: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_TXREHASH;
const RUST_SOCKET_OPTION_MAX_PACING_RATE: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_MAX_PACING_RATE;
const RUST_SOCKET_OPTION_PACING_RATE: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_PACING_RATE;
#[cfg(CONFIG_NET_RX_BUSY_POLL)]
const RUST_SOCKET_OPTION_LL_USEC: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_LL_USEC;
#[cfg(CONFIG_NET_RX_BUSY_POLL)]
const RUST_SOCKET_OPTION_PREFER_BUSY_POLL: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_PREFER_BUSY_POLL;
#[cfg(CONFIG_NET_RX_BUSY_POLL)]
const RUST_SOCKET_OPTION_BUSY_POLL_BUDGET: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_BUSY_POLL_BUDGET;
const RUST_SOCKET_OPTION_SCM_CREDENTIALS: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_SCM_CREDENTIALS;
const RUST_SOCKET_OPTION_SCM_SECURITY: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_SCM_SECURITY;
const RUST_SOCKET_OPTION_SCM_PIDFD: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_SCM_PIDFD;
const RUST_SOCKET_OPTION_SCM_RIGHTS: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_SCM_RIGHTS;
const RUST_SOCKET_OPTION_CLOCKID: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_CLOCKID;
const RUST_SOCKET_OPTION_TXTIME_DEADLINE_MODE: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_TXTIME_DEADLINE_MODE;
const RUST_SOCKET_OPTION_TXTIME_REPORT_ERRORS: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_TXTIME_REPORT_ERRORS;
const RUST_SOCKET_OPTION_TS_FLAGS: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_TS_FLAGS;
const RUST_SOCKET_OPTION_TS_BIND_PHC: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_TS_BIND_PHC;
const RUST_SOCKET_OPTION_SNDTIMEO: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_SNDTIMEO;
const RUST_SOCKET_OPTION_RCVTIMEO: bindings::rust_socket_option_value =
    bindings::rust_socket_option_value_RUST_SOCKET_OPTION_RCVTIMEO;

const VALUE_BYTES: usize = 64;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    SetEntry = 0,
    SetCopy,
    SetLocked,
    SetBuffer,
    SetTimestamp,
    SetRelease,
    GetEntry,
    GetLookup,
    GetPublish,
}

#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::GetPublish as usize + 1;

#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
fn reach(stage: Stage) -> bool {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST))]
#[inline]
fn reach(_stage: Stage) -> bool {
    false
}

#[repr(C, align(8))]
struct Value {
    bytes: [u8; VALUE_BYTES],
}

impl Value {
    fn zeroed() -> Self {
        Self {
            bytes: [0; VALUE_BYTES],
        }
    }

    fn put_i32(&mut self, offset: usize, value: c_int) {
        self.bytes[offset..offset + mem::size_of::<c_int>()].copy_from_slice(&value.to_ne_bytes());
    }

    fn put_u32(&mut self, offset: usize, value: u32) {
        self.bytes[offset..offset + mem::size_of::<u32>()].copy_from_slice(&value.to_ne_bytes());
    }

    fn put_u64(&mut self, offset: usize, value: u64) {
        self.bytes[offset..offset + mem::size_of::<u64>()].copy_from_slice(&value.to_ne_bytes());
    }

    fn put_ulong(&mut self, offset: usize, value: usize) {
        self.bytes[offset..offset + mem::size_of::<usize>()].copy_from_slice(&value.to_ne_bytes());
    }
}

#[inline]
unsafe fn get_value(sk: *const Sock, value: bindings::rust_socket_option_value) -> u64 {
    // SAFETY: The caller supplies a live socket and a valid field selector.
    unsafe { bindings::rust_helper_socket_option_get_value(sk, value) }
}

#[inline]
unsafe fn set_value(sk: *mut Sock, value: bindings::rust_socket_option_value, input: u64) {
    // SAFETY: The caller supplies a live locked socket and a valid field selector.
    unsafe { bindings::rust_helper_socket_option_set_value(sk, value, input) }
}

#[inline]
unsafe fn get_flag(sk: *const Sock, flag: c_int) -> bool {
    // SAFETY: The caller supplies a live socket and a valid flag.
    unsafe { bindings::rust_helper_socket_option_get_flag(sk, flag) }
}

#[inline]
unsafe fn set_flag(sk: *mut Sock, flag: c_int, value: bool) {
    // SAFETY: The caller supplies a live locked socket and a valid flag.
    unsafe { bindings::rust_helper_socket_option_set_flag(sk, flag, value) }
}

#[inline]
unsafe fn copy_from(optval: SockPtr, dest: *mut core::ffi::c_void, len: usize) -> c_int {
    // SAFETY: The caller supplies a valid sockptr destination and writable buffer.
    unsafe { bindings::rust_helper_socket_option_copy_from(optval, dest, len) }
}

#[inline]
unsafe fn copy_to(optval: SockPtr, source: *const core::ffi::c_void, len: usize) -> c_int {
    // SAFETY: The caller supplies a valid sockptr destination and readable buffer.
    unsafe { bindings::rust_helper_socket_option_copy_to(optval, source, len) }
}

#[inline]
unsafe fn capability(cap: c_int) -> bool {
    // SAFETY: The capability number is a kernel constant.
    unsafe { bindings::sockopt_capable(cap) }
}

#[inline]
unsafe fn namespace_capability(namespace: *mut bindings::user_namespace, cap: c_int) -> bool {
    // SAFETY: The caller supplies a live user namespace and a kernel constant.
    unsafe { bindings::sockopt_ns_capable(namespace, cap) }
}

unsafe fn set_timeout(
    sk: *mut Sock,
    field: bindings::rust_socket_option_value,
    optval: SockPtr,
    optlen: c_uint,
    old: bool,
) -> c_int {
    let mut tv = MaybeUninit::<bindings::__kernel_sock_timeval>::zeroed();
    // SAFETY: The caller supplies a valid sockptr and this local output storage.
    let ret =
        unsafe { bindings::sock_copy_user_timeval(tv.as_mut_ptr(), optval, optlen as c_int, old) };
    if ret != 0 {
        return ret;
    }
    // SAFETY: The helper initialized the complete timeval on success.
    let tv = unsafe { tv.assume_init() };
    if tv.tv_usec < 0 || tv.tv_usec >= bindings::USEC_PER_SEC as i64 {
        return EDOM;
    }
    if tv.tv_sec < 0 {
        // SAFETY: The helper only updates a rate-limited diagnostic.
        unsafe { bindings::rust_helper_socket_option_warn_negative_timeout() };
        // SAFETY: The caller supplies a live locked socket.
        unsafe { set_value(sk, field, 0) };
        return 0;
    }

    // SAFETY: The helper only reads a compile-time limit.
    let timeout = unsafe { bindings::rust_helper_socket_option_max_schedule_timeout() } as i64;
    // SAFETY: The helper only reads HZ.
    let hz = unsafe { bindings::rust_helper_socket_option_hz() } as i64;
    let mut value = timeout;
    if (tv.tv_sec != 0 || tv.tv_usec != 0) && tv.tv_sec < timeout / hz - 1 {
        let usec_step = bindings::USEC_PER_SEC as i64 / hz;
        value = tv.tv_sec * hz + (tv.tv_usec + usec_step - 1) / usec_step;
    }
    // SAFETY: The caller supplies a live locked socket.
    unsafe { set_value(sk, field, value as u64) };
    0
}

unsafe fn set_buffer(sk: *mut Sock, value: c_int, receive: bool, force: bool) -> c_int {
    if force && !unsafe { capability(bindings::CAP_NET_ADMIN as c_int) } {
        return EPERM;
    }

    let mut input = if force {
        value.max(0) as u32
    } else if receive {
        // SAFETY: The helper only reads the receive limit.
        (value as u32).min(unsafe { bindings::rust_helper_socket_option_rmem_max() })
    } else {
        // SAFETY: The helper only reads the send limit.
        (value as u32).min(unsafe { bindings::rust_helper_socket_option_wmem_max() })
    };
    input = input.min(c_int::MAX as u32 / 2);

    // SAFETY: The caller supplies a live locked socket.
    let locks = unsafe { get_value(sk, RUST_SOCKET_OPTION_USER_LOCKS) };
    let lock_bit = if receive {
        bindings::SOCK_RCVBUF_LOCK
    } else {
        bindings::SOCK_SNDBUF_LOCK
    } as u64;
    // SAFETY: The caller supplies a live locked socket.
    unsafe { set_value(sk, RUST_SOCKET_OPTION_USER_LOCKS, locks | lock_bit) };

    // SAFETY: The helper only reads the minimum buffer size.
    let minimum = if receive {
        unsafe { bindings::rust_helper_socket_option_min_rcvbuf() }
    } else {
        unsafe { bindings::rust_helper_socket_option_min_sndbuf() }
    };
    let size = (input * 2).max(minimum);
    if receive {
        // SAFETY: The caller supplies a live locked socket.
        unsafe { set_value(sk, RUST_SOCKET_OPTION_RCVBUF, size as u64) };
        // SAFETY: The caller supplies a live locked socket.
        unsafe { bindings::rust_helper_socket_option_set_rcvbuf_callback(sk) };
    } else {
        // SAFETY: The caller supplies a live locked socket.
        unsafe { set_value(sk, RUST_SOCKET_OPTION_SNDBUF, size as u64) };
        // SAFETY: The caller supplies a live locked socket.
        unsafe { bindings::rust_helper_socket_option_write_space(sk) };
    }
    0
}

unsafe fn set_timestamps(sk: *mut Sock, optname: c_int, value: bool) {
    let new = optname == SO_TIMESTAMP_NEW || optname == SO_TIMESTAMPNS_NEW;
    let ns = optname == SO_TIMESTAMPNS_OLD || optname == SO_TIMESTAMPNS_NEW;

    // SAFETY: The caller supplies a live locked socket.
    unsafe {
        set_flag(sk, SOCK_RCVTSTAMP, value);
        set_flag(sk, SOCK_RCVTSTAMPNS, value && ns);
        if value {
            set_flag(sk, SOCK_TSTAMP_NEW, new);
            bindings::sock_enable_timestamp(sk, bindings::sock_flags_SOCK_TIMESTAMP);
        }
    }
}

unsafe fn set_timestamping(
    sk: *mut Sock,
    optname: c_int,
    timestamping: bindings::so_timestamping,
) -> c_int {
    let value = timestamping.flags;
    // SAFETY: The helper only reads the timestamping mask.
    if value & !(bindings::SOF_TIMESTAMPING_MASK as c_int) != 0 {
        return EINVAL;
    }
    if value & bindings::SOF_TIMESTAMPING_OPT_ID_TCP as c_int != 0
        && value & bindings::SOF_TIMESTAMPING_OPT_ID as c_int == 0
    {
        return EINVAL;
    }

    if value & bindings::SOF_TIMESTAMPING_OPT_ID as c_int != 0
        // SAFETY: The caller supplies a live locked socket.
        && unsafe { get_value(sk, RUST_SOCKET_OPTION_TS_FLAGS) } as c_int
            & bindings::SOF_TIMESTAMPING_OPT_ID as c_int
            == 0
    {
        // SAFETY: The caller supplies a live locked socket.
        if unsafe { bindings::rust_helper_socket_option_is_tcp(sk) } {
            // SAFETY: The caller supplies a live locked socket.
            if !unsafe { bindings::rust_helper_socket_option_tcp_timestamp_allowed(sk) } {
                return EINVAL;
            }
            // SAFETY: The caller supplies a live TCP socket.
            let key = unsafe {
                bindings::rust_helper_socket_option_tcp_timestamp_key(
                    sk,
                    value & bindings::SOF_TIMESTAMPING_OPT_ID_TCP as c_int != 0,
                )
            };
            // SAFETY: The caller supplies a live locked socket.
            unsafe { bindings::rust_helper_socket_option_set_tskey(sk, key) };
        } else {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { bindings::rust_helper_socket_option_set_tskey(sk, 0) };
        }
    }

    if value & bindings::SOF_TIMESTAMPING_OPT_STATS as c_int != 0
        && value & bindings::SOF_TIMESTAMPING_OPT_TSONLY as c_int == 0
    {
        return EINVAL;
    }
    if value & bindings::SOF_TIMESTAMPING_BIND_PHC as c_int != 0 {
        // SAFETY: The caller supplies a live locked socket.
        let ret =
            unsafe { bindings::rust_helper_socket_option_bind_phc(sk, timestamping.bind_phc) };
        if ret != 0 {
            return ret;
        }
    }

    // SAFETY: The caller supplies a live locked socket.
    unsafe {
        set_value(sk, RUST_SOCKET_OPTION_TS_FLAGS, value as u64);
        set_flag(sk, SOCK_TSTAMP_NEW, optname == SO_TIMESTAMPING_NEW);
        let any = value as u32 & bindings::rust_helper_socket_option_tsflags_any();
        set_flag(sk, SOCK_TIMESTAMPING_ANY, any != 0);
        if value & bindings::SOF_TIMESTAMPING_RX_SOFTWARE as c_int != 0 {
            bindings::sock_enable_timestamp(sk, bindings::sock_flags_SOCK_TIMESTAMPING_RX_SOFTWARE);
        } else {
            bindings::rust_helper_socket_option_disable_timestamp(
                sk,
                1 << bindings::sock_flags_SOCK_TIMESTAMPING_RX_SOFTWARE,
            );
        }
    }
    0
}

/// Sets one generic socket option.
///
/// # Safety
///
/// `sk` must point to a live socket. `optval` must contain `optlen` readable
/// bytes for the selected option.
#[export]
unsafe extern "C" fn sk_setsockopt(
    sk: *mut Sock,
    _level: c_int,
    optname: c_int,
    optval: SockPtr,
    optlen: c_uint,
) -> c_int {
    if reach(Stage::SetEntry) {
        return EIO;
    }
    if optname == SO_BINDTODEVICE {
        // SAFETY: The caller supplies the option value and a live socket.
        return unsafe {
            bindings::rust_helper_socket_option_setbindtodevice(sk, optval, optlen as c_int)
        };
    }
    if optlen < mem::size_of::<c_int>() as c_uint {
        return EINVAL;
    }

    let mut value = 0;
    // SAFETY: The length check above guarantees one readable integer.
    if unsafe {
        copy_from(
            optval,
            &mut value as *mut c_int as *mut core::ffi::c_void,
            mem::size_of::<c_int>(),
        )
    } != 0
    {
        return EFAULT;
    }
    if reach(Stage::SetCopy) {
        return EIO;
    }
    let valbool = value != 0;

    match optname {
        SO_PRIORITY => {
            let allowed = (bindings::TC_PRIO_BESTEFFORT as c_int..=
                bindings::TC_PRIO_INTERACTIVE as c_int)
                .contains(&value)
                // SAFETY: The socket supplies its user namespace.
                || unsafe {
                    namespace_capability(
                        bindings::rust_helper_socket_option_user_ns(sk),
                        bindings::CAP_NET_RAW as c_int,
                    ) || namespace_capability(
                        bindings::rust_helper_socket_option_user_ns(sk),
                        bindings::CAP_NET_ADMIN as c_int,
                    )
                };
            if !allowed {
                return EPERM;
            }
            // SAFETY: The caller supplies a live socket.
            unsafe { set_value(sk, RUST_SOCKET_OPTION_PRIORITY, value as u32 as u64) };
            return 0;
        }
        SO_TYPE | SO_PROTOCOL | SO_DOMAIN | SO_ERROR => return ENOPROTOOPT,
        SO_BUSY_POLL => {
            #[cfg(CONFIG_NET_RX_BUSY_POLL)]
            {
                if value < 0 {
                    return EINVAL;
                }
                // SAFETY: The caller supplies a live socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_LL_USEC, value as u32 as u64) };
                return 0;
            }
            #[cfg(not(CONFIG_NET_RX_BUSY_POLL))]
            return ENOPROTOOPT;
        }
        SO_PREFER_BUSY_POLL => {
            #[cfg(CONFIG_NET_RX_BUSY_POLL)]
            {
                if valbool && !unsafe { capability(bindings::CAP_NET_ADMIN as c_int) } {
                    return EPERM;
                }
                // SAFETY: The caller supplies a live socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_PREFER_BUSY_POLL, valbool as u64) };
                return 0;
            }
            #[cfg(not(CONFIG_NET_RX_BUSY_POLL))]
            return ENOPROTOOPT;
        }
        SO_BUSY_POLL_BUDGET => {
            #[cfg(CONFIG_NET_RX_BUSY_POLL)]
            {
                // SAFETY: The caller supplies a live socket.
                let current =
                    unsafe { get_value(sk, RUST_SOCKET_OPTION_BUSY_POLL_BUDGET) } as c_int;
                if value > current && !unsafe { capability(bindings::CAP_NET_ADMIN as c_int) } {
                    return EPERM;
                }
                if value < 0 || value > u16::MAX as c_int {
                    return EINVAL;
                }
                // SAFETY: The caller supplies a live socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_BUSY_POLL_BUDGET, value as u16 as u64) };
                return 0;
            }
            #[cfg(not(CONFIG_NET_RX_BUSY_POLL))]
            return ENOPROTOOPT;
        }
        SO_MAX_PACING_RATE => {
            let mut pacing = if value == u32::MAX as c_int {
                usize::MAX
            } else {
                value as u32 as usize
            };
            if mem::size_of::<usize>() != mem::size_of::<c_int>()
                && optlen >= mem::size_of::<usize>() as c_uint
                // SAFETY: The option length covers one unsigned long.
                && unsafe {
                    copy_from(
                        optval,
                        &mut pacing as *mut usize as *mut core::ffi::c_void,
                        mem::size_of::<usize>(),
                    )
                } != 0
            {
                return EFAULT;
            }
            if pacing != usize::MAX {
                // SAFETY: The caller supplies a live socket.
                unsafe { bindings::rust_helper_socket_option_pacing_needed(sk) };
            }
            // SAFETY: The caller supplies a live socket.
            unsafe { set_value(sk, RUST_SOCKET_OPTION_MAX_PACING_RATE, pacing as u64) };
            // SAFETY: The caller supplies a live socket.
            let current = unsafe { get_value(sk, RUST_SOCKET_OPTION_PACING_RATE) } as usize;
            if pacing < current {
                // SAFETY: The caller supplies a live socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_PACING_RATE, pacing as u64) };
            }
            return 0;
        }
        SO_TXREHASH => {
            // SAFETY: The caller supplies a live socket.
            if !unsafe { bindings::rust_helper_socket_option_is_tcp(sk) } {
                return EOPNOTSUPP;
            }
            if !(-1..=1).contains(&value) {
                return EINVAL;
            }
            let input = if value as u8 == bindings::SOCK_TXREHASH_DEFAULT as u8 {
                // SAFETY: The caller supplies a live socket.
                (unsafe { bindings::rust_helper_socket_option_txrehash_default(sk) }) as c_int
            } else {
                value
            };
            // SAFETY: The caller supplies a live socket.
            unsafe { set_value(sk, RUST_SOCKET_OPTION_TXREHASH, input as u8 as u64) };
            return 0;
        }
        SO_PEEK_OFF => {
            // SAFETY: The caller supplies a live socket.
            let sock = unsafe { bindings::rust_helper_socket_option_socket(sk) };
            if sock.is_null() {
                return EOPNOTSUPP;
            }
            // SAFETY: The helper checks and calls the protocol callback.
            return unsafe { bindings::rust_helper_socket_option_set_peek_off(sock, sk, value) };
        }
        SO_DEVMEM_DONTNEED => {
            #[cfg(CONFIG_PAGE_POOL)]
            {
                // SAFETY: The caller supplies readable option data and a live socket.
                return unsafe {
                    bindings::rust_helper_socket_option_devmem_dontneed(sk, optval, optlen)
                };
            }
            #[cfg(not(CONFIG_PAGE_POOL))]
            return ENOPROTOOPT;
        }
        SO_SNDTIMEO_OLD | SO_SNDTIMEO_NEW => {
            // SAFETY: The caller supplies a valid option value and live socket.
            return unsafe {
                set_timeout(
                    sk,
                    RUST_SOCKET_OPTION_SNDTIMEO,
                    optval,
                    optlen,
                    optname == SO_SNDTIMEO_OLD,
                )
            };
        }
        SO_RCVTIMEO_OLD | SO_RCVTIMEO_NEW => {
            // SAFETY: The caller supplies a valid option value and live socket.
            return unsafe {
                set_timeout(
                    sk,
                    RUST_SOCKET_OPTION_RCVTIMEO,
                    optval,
                    optlen,
                    optname == SO_RCVTIMEO_OLD,
                )
            };
        }
        _ => {}
    }

    if reach(Stage::SetLocked) {
        return EIO;
    }
    // SAFETY: The caller supplies a live socket.
    unsafe { bindings::sockopt_lock_sock(sk) };

    let ret = match optname {
        SO_DEBUG => {
            if value != 0 && !unsafe { capability(bindings::CAP_NET_ADMIN as c_int) } {
                EACCES
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_flag(sk, SOCK_DBG, valbool) };
                0
            }
        }
        SO_REUSEADDR => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe {
                set_value(
                    sk,
                    RUST_SOCKET_OPTION_REUSE,
                    if valbool {
                        bindings::SK_CAN_REUSE
                    } else {
                        bindings::SK_NO_REUSE
                    } as u64,
                )
            };
            0
        }
        SO_REUSEPORT => {
            // SAFETY: The caller supplies a live locked socket.
            if valbool && !unsafe { bindings::rust_helper_socket_option_is_inet(sk) } {
                EOPNOTSUPP
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_REUSEPORT, valbool as u64) };
                0
            }
        }
        SO_DONTROUTE => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe {
                set_flag(sk, SOCK_LOCALROUTE, valbool);
                bindings::rust_helper_socket_option_reset_route(sk);
            }
            0
        }
        SO_BROADCAST => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_BROADCAST, valbool) };
            0
        }
        SO_SNDBUF => {
            if reach(Stage::SetBuffer) {
                EIO
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_buffer(sk, value, false, false) }
            }
        }
        SO_SNDBUFFORCE => {
            if reach(Stage::SetBuffer) {
                EIO
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_buffer(sk, value, false, true) }
            }
        }
        SO_RCVBUF => {
            if reach(Stage::SetBuffer) {
                EIO
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_buffer(sk, value, true, false) }
            }
        }
        SO_RCVBUFFORCE => {
            if reach(Stage::SetBuffer) {
                EIO
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_buffer(sk, value, true, true) }
            }
        }
        SO_KEEPALIVE => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe {
                bindings::rust_helper_socket_option_keepalive(sk, valbool);
                set_flag(sk, SOCK_KEEPOPEN, valbool);
            }
            0
        }
        SO_OOBINLINE => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_URGINLINE, valbool) };
            0
        }
        SO_NO_CHECK => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_value(sk, RUST_SOCKET_OPTION_NO_CHECK_TX, valbool as u64) };
            0
        }
        SO_LINGER => {
            if optlen < mem::size_of::<bindings::linger>() as c_uint {
                EINVAL
            } else {
                let mut linger = MaybeUninit::<bindings::linger>::zeroed();
                // SAFETY: The option length check covers the complete linger structure.
                if unsafe {
                    copy_from(
                        optval,
                        linger.as_mut_ptr() as *mut core::ffi::c_void,
                        mem::size_of::<bindings::linger>(),
                    )
                } != 0
                {
                    EFAULT
                } else {
                    // SAFETY: The helper initialized the complete structure.
                    let linger = unsafe { linger.assume_init() };
                    if linger.l_onoff == 0 {
                        // SAFETY: The caller supplies a live locked socket.
                        unsafe { set_flag(sk, SOCK_LINGER, false) };
                    } else {
                        // SAFETY: The helper only reads the timeout limit and HZ.
                        let timeout =
                            unsafe { bindings::rust_helper_socket_option_max_schedule_timeout() }
                                as usize;
                        // SAFETY: The helper only reads HZ.
                        let hz = unsafe { bindings::rust_helper_socket_option_hz() } as usize;
                        let seconds = linger.l_linger as usize;
                        let value = if seconds >= timeout / hz {
                            timeout
                        } else {
                            seconds * hz
                        };
                        // SAFETY: The caller supplies a live locked socket.
                        unsafe {
                            set_value(sk, RUST_SOCKET_OPTION_LINGER_TIME, value as u64);
                            set_flag(sk, SOCK_LINGER, true);
                        }
                    }
                    0
                }
            }
        }
        SO_BSDCOMPAT => 0,
        SO_TIMESTAMP_OLD | SO_TIMESTAMP_NEW | SO_TIMESTAMPNS_OLD | SO_TIMESTAMPNS_NEW => {
            if reach(Stage::SetTimestamp) {
                EIO
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_timestamps(sk, optname, valbool) };
                0
            }
        }
        SO_TIMESTAMPING_OLD | SO_TIMESTAMPING_NEW => {
            if reach(Stage::SetTimestamp) {
                EIO
            } else {
                let mut timestamping = MaybeUninit::<bindings::so_timestamping>::zeroed();
                if optlen as usize == mem::size_of::<bindings::so_timestamping>() {
                    // SAFETY: The option length covers the complete structure.
                    if unsafe {
                        copy_from(
                            optval,
                            timestamping.as_mut_ptr() as *mut core::ffi::c_void,
                            mem::size_of::<bindings::so_timestamping>(),
                        )
                    } != 0
                    {
                        unsafe { bindings::sockopt_release_sock(sk) };
                        return EFAULT;
                    }
                } else {
                    // SAFETY: The destination is a zero-initialized local structure.
                    unsafe { (*timestamping.as_mut_ptr()).flags = value };
                }
                // SAFETY: The local structure is fully initialized.
                unsafe { set_timestamping(sk, optname, timestamping.assume_init()) }
            }
        }
        SO_RCVLOWAT => {
            let value = if value < 0 { c_int::MAX } else { value };
            // SAFETY: The caller supplies a live locked socket.
            let sock = unsafe { bindings::rust_helper_socket_option_socket(sk) };
            if sock.is_null() {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_RCV_LOWAT, value.max(1) as u64) };
                0
            } else {
                // SAFETY: The helper checks and calls the protocol callback.
                unsafe { bindings::rust_helper_socket_option_set_rcvlowat(sock, sk, value) }
            }
        }
        SO_ATTACH_FILTER => {
            // SAFETY: The caller supplies a live locked socket.
            if unsafe { bindings::rust_helper_socket_option_is_tcp(sk) }
                && !unsafe {
                    namespace_capability(
                        bindings::rust_helper_socket_option_user_ns(sk),
                        bindings::CAP_NET_ADMIN as c_int,
                    )
                }
            {
                EPERM
            } else {
                let mut fprog = MaybeUninit::<bindings::sock_fprog>::zeroed();
                // SAFETY: The helper validates and copies the user filter.
                let ret = unsafe {
                    bindings::copy_bpf_fprog_from_user(fprog.as_mut_ptr(), optval, optlen as c_int)
                };
                if ret != 0 {
                    ret
                } else {
                    // SAFETY: The helper initialized the filter on success.
                    unsafe { bindings::sk_attach_filter(fprog.as_mut_ptr(), sk) }
                }
            }
        }
        SO_ATTACH_BPF => {
            if optlen as usize != mem::size_of::<u32>() {
                EINVAL
            } else {
                let mut ufd = 0u32;
                // SAFETY: The length check covers one u32.
                if unsafe {
                    copy_from(
                        optval,
                        &mut ufd as *mut u32 as *mut core::ffi::c_void,
                        mem::size_of::<u32>(),
                    )
                } != 0
                {
                    EFAULT
                } else {
                    // SAFETY: The caller supplies a live locked socket.
                    unsafe { bindings::sk_attach_bpf(ufd, sk) }
                }
            }
        }
        SO_ATTACH_REUSEPORT_CBPF => {
            let mut fprog = MaybeUninit::<bindings::sock_fprog>::zeroed();
            // SAFETY: The helper validates and copies the user filter.
            let ret = unsafe {
                bindings::copy_bpf_fprog_from_user(fprog.as_mut_ptr(), optval, optlen as c_int)
            };
            if ret != 0 {
                ret
            } else {
                // SAFETY: The helper initialized the filter on success.
                unsafe { bindings::sk_reuseport_attach_filter(fprog.as_mut_ptr(), sk) }
            }
        }
        SO_ATTACH_REUSEPORT_EBPF => {
            if optlen as usize != mem::size_of::<u32>() {
                EINVAL
            } else {
                let mut ufd = 0u32;
                // SAFETY: The length check covers one u32.
                if unsafe {
                    copy_from(
                        optval,
                        &mut ufd as *mut u32 as *mut core::ffi::c_void,
                        mem::size_of::<u32>(),
                    )
                } != 0
                {
                    EFAULT
                } else {
                    // SAFETY: The caller supplies a live locked socket.
                    unsafe { bindings::sk_reuseport_attach_bpf(ufd, sk) }
                }
            }
        }
        SO_DETACH_REUSEPORT_BPF => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { bindings::reuseport_detach_prog(sk) }
        }
        SO_DETACH_FILTER => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { bindings::sk_detach_filter(sk) }
        }
        SO_LOCK_FILTER => {
            // SAFETY: The caller supplies a live locked socket.
            if unsafe { get_flag(sk, SOCK_FILTER_LOCKED) } && !valbool {
                EPERM
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_flag(sk, SOCK_FILTER_LOCKED, valbool) };
                0
            }
        }
        SO_MARK => {
            // SAFETY: The socket supplies its user namespace.
            let namespace = unsafe { bindings::rust_helper_socket_option_user_ns(sk) };
            if !unsafe { namespace_capability(namespace, bindings::CAP_NET_RAW as c_int) }
                && !unsafe { namespace_capability(namespace, bindings::CAP_NET_ADMIN as c_int) }
            {
                EPERM
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { bindings::rust_helper_socket_option_set_mark(sk, value as u32) };
                0
            }
        }
        SO_RCVMARK => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_RCVMARK, valbool) };
            0
        }
        SO_RCVPRIORITY => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_RCVPRIORITY, valbool) };
            0
        }
        SO_RXQ_OVFL => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_RXQ_OVFL, valbool) };
            0
        }
        SO_WIFI_STATUS => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_WIFI_STATUS, valbool) };
            0
        }
        SO_NOFCS => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_NOFCS, valbool) };
            0
        }
        SO_SELECT_ERR_QUEUE => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { set_flag(sk, SOCK_SELECT_ERR_QUEUE, valbool) };
            0
        }
        SO_PASSCRED => {
            // SAFETY: The caller supplies a live locked socket.
            if !unsafe { bindings::rust_helper_socket_option_may_scm_recv(sk) } {
                EOPNOTSUPP
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_SCM_CREDENTIALS, valbool as u64) };
                0
            }
        }
        SO_PASSSEC => {
            #[cfg(CONFIG_SECURITY_NETWORK)]
            {
                // SAFETY: The caller supplies a live locked socket.
                if !unsafe { bindings::rust_helper_socket_option_may_scm_recv(sk) } {
                    EOPNOTSUPP
                } else {
                    // SAFETY: The caller supplies a live locked socket.
                    unsafe { set_value(sk, RUST_SOCKET_OPTION_SCM_SECURITY, valbool as u64) };
                    0
                }
            }
            #[cfg(not(CONFIG_SECURITY_NETWORK))]
            EOPNOTSUPP
        }
        SO_PASSPIDFD => {
            // SAFETY: The caller supplies a live locked socket.
            if !unsafe { bindings::rust_helper_socket_option_is_unix(sk) } {
                EOPNOTSUPP
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_SCM_PIDFD, valbool as u64) };
                0
            }
        }
        SO_PASSRIGHTS => {
            // SAFETY: The caller supplies a live locked socket.
            if !unsafe { bindings::rust_helper_socket_option_is_unix(sk) } {
                EOPNOTSUPP
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_value(sk, RUST_SOCKET_OPTION_SCM_RIGHTS, valbool as u64) };
                0
            }
        }
        SO_INCOMING_CPU => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { bindings::reuseport_update_incoming_cpu(sk, value) };
            0
        }
        SO_CNX_ADVICE => {
            if value == 1 {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { bindings::rust_helper_socket_option_negative_advice(sk) };
            }
            0
        }
        SO_ZEROCOPY => {
            // SAFETY: The caller supplies a live locked socket.
            let family = unsafe { get_value(sk, RUST_SOCKET_OPTION_FAMILY) } as u16;
            if family == bindings::AF_INET as u16 || family == bindings::AF_INET6 as u16 {
                if !unsafe { bindings::rust_helper_socket_option_is_tcp(sk) }
                    && !unsafe { bindings::rust_helper_socket_option_is_udp(sk) }
                {
                    EOPNOTSUPP
                } else if !(0..=1).contains(&value) {
                    EINVAL
                } else {
                    // SAFETY: The caller supplies a live locked socket.
                    unsafe { set_flag(sk, SOCK_ZEROCOPY, valbool) };
                    0
                }
            } else if family != bindings::AF_RDS as u16 {
                EOPNOTSUPP
            } else if !(0..=1).contains(&value) {
                EINVAL
            } else {
                // SAFETY: The caller supplies a live locked socket.
                unsafe { set_flag(sk, SOCK_ZEROCOPY, valbool) };
                0
            }
        }
        SO_TXTIME => {
            if optlen as usize != mem::size_of::<bindings::sock_txtime>() {
                EINVAL
            } else {
                let mut txtime = MaybeUninit::<bindings::sock_txtime>::zeroed();
                // SAFETY: The option length covers the complete structure.
                if unsafe {
                    copy_from(
                        optval,
                        txtime.as_mut_ptr() as *mut core::ffi::c_void,
                        mem::size_of::<bindings::sock_txtime>(),
                    )
                } != 0
                {
                    EFAULT
                } else {
                    // SAFETY: The helper initialized the complete structure.
                    let txtime = unsafe { txtime.assume_init() };
                    if txtime.flags & !bindings::txtime_flags_SOF_TXTIME_FLAGS_MASK != 0 {
                        EINVAL
                    } else if txtime.clockid != bindings::CLOCK_MONOTONIC as c_int
                        && !unsafe {
                            namespace_capability(
                                bindings::rust_helper_socket_option_user_ns(sk),
                                bindings::CAP_NET_ADMIN as c_int,
                            )
                        }
                    {
                        EPERM
                    } else if txtime.clockid != bindings::CLOCK_REALTIME as c_int
                        && txtime.clockid != bindings::CLOCK_MONOTONIC as c_int
                        && txtime.clockid != bindings::CLOCK_TAI as c_int
                    {
                        EINVAL
                    } else {
                        // SAFETY: The caller supplies a live locked socket.
                        unsafe {
                            set_flag(sk, SOCK_TXTIME, true);
                            set_value(sk, RUST_SOCKET_OPTION_CLOCKID, txtime.clockid as u64);
                            set_value(
                                sk,
                                RUST_SOCKET_OPTION_TXTIME_DEADLINE_MODE,
                                (txtime.flags & bindings::txtime_flags_SOF_TXTIME_DEADLINE_MODE
                                    != 0) as u64,
                            );
                            set_value(
                                sk,
                                RUST_SOCKET_OPTION_TXTIME_REPORT_ERRORS,
                                (txtime.flags & bindings::txtime_flags_SOF_TXTIME_REPORT_ERRORS
                                    != 0) as u64,
                            );
                        }
                        0
                    }
                }
            }
        }
        SO_BINDTOIFINDEX => {
            // SAFETY: The caller supplies a live locked socket.
            unsafe { bindings::rust_helper_socket_option_bindtoindex_locked(sk, value) }
        }
        SO_BUF_LOCK => {
            if value as u32 & !bindings::SOCK_BUF_LOCK_MASK != 0 {
                EINVAL
            } else {
                // SAFETY: The caller supplies a live locked socket.
                let locks = unsafe { get_value(sk, RUST_SOCKET_OPTION_USER_LOCKS) };
                // SAFETY: The caller supplies a live locked socket.
                unsafe {
                    set_value(
                        sk,
                        RUST_SOCKET_OPTION_USER_LOCKS,
                        value as u32 as u64 | locks & !bindings::SOCK_BUF_LOCK_MASK as u64,
                    )
                };
                0
            }
        }
        SO_RESERVE_MEM => {
            if !(0..=bindings::SZ_1G as c_int).contains(&value) {
                EINVAL
            } else {
                // SAFETY: The caller supplies a live locked socket.
                let reserved = unsafe { get_value(sk, RUST_SOCKET_OPTION_RESERVED_MEM) } as c_int;
                let delta = value - reserved;
                if delta < 0 {
                    // SAFETY: The caller supplies a live locked socket.
                    unsafe {
                        bindings::rust_helper_socket_option_release_reserved_memory(sk, -delta)
                    };
                    0
                } else {
                    // SAFETY: The caller supplies a live locked socket.
                    unsafe { bindings::rust_helper_socket_option_reserve_memory(sk, delta) }
                }
            }
        }
        _ => ENOPROTOOPT,
    };

    if reach(Stage::SetRelease) {
        // SAFETY: This path acquired the socket lock above.
        unsafe { bindings::sockopt_release_sock(sk) };
        return EIO;
    }
    // SAFETY: This path acquired the socket lock above.
    unsafe { bindings::sockopt_release_sock(sk) };
    ret
}

/// Gets one generic socket option.
///
/// # Safety
///
/// `sk` must point to a live socket. `optval` and `optlen` must be valid
/// sockptr values for the selected option.
#[export]
unsafe extern "C" fn sk_getsockopt(
    sk: *mut Sock,
    _level: c_int,
    optname: c_int,
    optval: SockPtr,
    optlen: SockPtr,
) -> c_int {
    if reach(Stage::GetEntry) {
        return EIO;
    }

    let mut len = 0;
    // SAFETY: The caller supplies a readable option length.
    if unsafe {
        copy_from(
            optlen,
            &mut len as *mut c_int as *mut core::ffi::c_void,
            mem::size_of::<c_int>(),
        )
    } != 0
    {
        return EFAULT;
    }
    if len < 0 {
        return EINVAL;
    }
    if reach(Stage::GetLookup) {
        return EIO;
    }

    let mut output = Value::zeroed();
    let mut output_len = mem::size_of::<c_int>();

    match optname {
        SO_DEBUG => output.put_i32(0, unsafe { get_flag(sk, SOCK_DBG) } as c_int),
        SO_DONTROUTE => output.put_i32(0, unsafe { get_flag(sk, SOCK_LOCALROUTE) } as c_int),
        SO_BROADCAST => output.put_i32(0, unsafe { get_flag(sk, SOCK_BROADCAST) } as c_int),
        SO_SNDBUF => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_SNDBUF) }
            as c_int),
        SO_RCVBUF => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_RCVBUF) }
            as c_int),
        SO_REUSEADDR => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_REUSE) }
            as c_int),
        SO_REUSEPORT => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_REUSEPORT) }
            as c_int),
        SO_KEEPALIVE => output.put_i32(0, unsafe { get_flag(sk, SOCK_KEEPOPEN) } as c_int),
        SO_TYPE => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_TYPE) }
            as c_int),
        SO_PROTOCOL => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_PROTOCOL) }
            as c_int),
        SO_DOMAIN => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_FAMILY) }
            as c_int),
        SO_ERROR => {
            let mut value = -(unsafe { get_value(sk, RUST_SOCKET_OPTION_ERR) } as c_int);
            if value == 0 {
                value = unsafe { get_value(sk, RUST_SOCKET_OPTION_ERR_SOFT) } as c_int;
                if value != 0 {
                    unsafe { set_value(sk, RUST_SOCKET_OPTION_ERR_SOFT, 0) };
                }
            }
            output.put_i32(0, value);
        }
        SO_OOBINLINE => output.put_i32(0, unsafe { get_flag(sk, SOCK_URGINLINE) } as c_int),
        SO_NO_CHECK => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_NO_CHECK_TX) }
            as c_int),
        SO_PRIORITY => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_PRIORITY) }
            as c_int),
        SO_LINGER => {
            output_len = mem::size_of::<bindings::linger>();
            output.put_i32(0, unsafe { get_flag(sk, SOCK_LINGER) } as c_int);
            output.put_i32(
                mem::size_of::<c_int>(),
                (unsafe { get_value(sk, RUST_SOCKET_OPTION_LINGER_TIME) } as usize
                    / unsafe { bindings::rust_helper_socket_option_hz() } as usize)
                    as c_int,
            );
        }
        SO_BSDCOMPAT => {}
        SO_TIMESTAMP_OLD => {
            output.put_i32(
                0,
                (unsafe { get_flag(sk, SOCK_RCVTSTAMP) }
                    && !unsafe { get_flag(sk, SOCK_TSTAMP_NEW) }
                    && !unsafe { get_flag(sk, SOCK_RCVTSTAMPNS) }) as c_int,
            );
        }
        SO_TIMESTAMPNS_OLD => {
            output.put_i32(
                0,
                (unsafe { get_flag(sk, SOCK_RCVTSTAMPNS) }
                    && !unsafe { get_flag(sk, SOCK_TSTAMP_NEW) }) as c_int,
            );
        }
        SO_TIMESTAMP_NEW => {
            output.put_i32(
                0,
                (unsafe { get_flag(sk, SOCK_RCVTSTAMP) }
                    && unsafe { get_flag(sk, SOCK_TSTAMP_NEW) }) as c_int,
            );
        }
        SO_TIMESTAMPNS_NEW => {
            output.put_i32(
                0,
                (unsafe { get_flag(sk, SOCK_RCVTSTAMPNS) }
                    && unsafe { get_flag(sk, SOCK_TSTAMP_NEW) }) as c_int,
            );
        }
        SO_TIMESTAMPING_OLD | SO_TIMESTAMPING_NEW => {
            output_len = mem::size_of::<bindings::so_timestamping>();
            if optname == SO_TIMESTAMPING_OLD || unsafe { get_flag(sk, SOCK_TSTAMP_NEW) } {
                output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_TS_FLAGS) }
                    as c_int);
                output.put_i32(mem::size_of::<c_int>(), unsafe {
                    get_value(sk, RUST_SOCKET_OPTION_TS_BIND_PHC)
                } as c_int);
            }
        }
        SO_RCVTIMEO_OLD | SO_RCVTIMEO_NEW => {
            output_len = unsafe {
                bindings::sock_get_timeout(
                    get_value(sk, RUST_SOCKET_OPTION_RCVTIMEO) as isize,
                    output.bytes.as_mut_ptr() as *mut core::ffi::c_void,
                    optname == SO_RCVTIMEO_OLD,
                )
            } as usize;
        }
        SO_SNDTIMEO_OLD | SO_SNDTIMEO_NEW => {
            output_len = unsafe {
                bindings::sock_get_timeout(
                    get_value(sk, RUST_SOCKET_OPTION_SNDTIMEO) as isize,
                    output.bytes.as_mut_ptr() as *mut core::ffi::c_void,
                    optname == SO_SNDTIMEO_OLD,
                )
            } as usize;
        }
        SO_RCVLOWAT => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_RCV_LOWAT) }
            as c_int),
        SO_SNDLOWAT => output.put_i32(0, 1),
        SO_PASSCRED => {
            if !unsafe { bindings::rust_helper_socket_option_may_scm_recv(sk) } {
                return EOPNOTSUPP;
            }
            output.put_i32(
                0,
                unsafe { get_value(sk, RUST_SOCKET_OPTION_SCM_CREDENTIALS) } as c_int,
            );
        }
        SO_PASSPIDFD => {
            if !unsafe { bindings::rust_helper_socket_option_is_unix(sk) } {
                return EOPNOTSUPP;
            }
            output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_SCM_PIDFD) }
                as c_int);
        }
        SO_PASSRIGHTS => {
            if !unsafe { bindings::rust_helper_socket_option_is_unix(sk) } {
                return EOPNOTSUPP;
            }
            output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_SCM_RIGHTS) }
                as c_int);
        }
        SO_PEERCRED => {
            len = len.min(mem::size_of::<bindings::ucred>() as c_int);
            // SAFETY: The helper bounds and publishes the credential structure.
            let ret = unsafe { bindings::rust_helper_socket_option_peercred(sk, optval, len) };
            if ret != 0 {
                return ret;
            }
            // SAFETY: The caller supplied a writable option length.
            return if unsafe {
                copy_to(
                    optlen,
                    &len as *const c_int as *const core::ffi::c_void,
                    mem::size_of::<c_int>(),
                )
            } != 0
            {
                EFAULT
            } else {
                0
            };
        }
        SO_PEERPIDFD => {
            // SAFETY: The helper owns pidfd preparation and publication.
            return unsafe {
                bindings::rust_helper_socket_option_peerpidfd(sk, optval, optlen, len)
            };
        }
        SO_PEERGROUPS => {
            // SAFETY: The helper owns credential groups and publication.
            return unsafe {
                bindings::rust_helper_socket_option_peergroups(sk, optval, optlen, len)
            };
        }
        SO_PEERNAME => {
            // SAFETY: The helper owns protocol address lookup and publication.
            return unsafe {
                bindings::rust_helper_socket_option_peername(sk, optval, optlen, len)
            };
        }
        SO_ACCEPTCONN => {
            output.put_i32(
                0,
                (unsafe { get_value(sk, RUST_SOCKET_OPTION_STATE) } as c_int
                    == bindings::TCP_LISTEN as c_int) as c_int,
            );
        }
        SO_PASSSEC => {
            #[cfg(CONFIG_SECURITY_NETWORK)]
            {
                if !unsafe { bindings::rust_helper_socket_option_may_scm_recv(sk) } {
                    return EOPNOTSUPP;
                }
                output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_SCM_SECURITY) }
                    as c_int);
            }
            #[cfg(not(CONFIG_SECURITY_NETWORK))]
            return EOPNOTSUPP;
        }
        SO_PEERSEC => {
            // SAFETY: The helper owns the security protocol lookup and publication.
            let sock = unsafe { bindings::rust_helper_socket_option_socket(sk) };
            return unsafe {
                bindings::rust_helper_socket_option_peersec(sock, optval, optlen, len)
            };
        }
        SO_MARK => output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_MARK) }
            as c_int),
        SO_RCVMARK => output.put_i32(0, unsafe { get_flag(sk, SOCK_RCVMARK) } as c_int),
        SO_RCVPRIORITY => output.put_i32(0, unsafe { get_flag(sk, SOCK_RCVPRIORITY) } as c_int),
        SO_RXQ_OVFL => output.put_i32(0, unsafe { get_flag(sk, SOCK_RXQ_OVFL) } as c_int),
        SO_WIFI_STATUS => output.put_i32(0, unsafe { get_flag(sk, SOCK_WIFI_STATUS) } as c_int),
        SO_PEEK_OFF => {
            // SAFETY: The caller supplies a live socket.
            let sock = unsafe { bindings::rust_helper_socket_option_socket(sk) };
            // SAFETY: The caller supplies a live socket.
            if !unsafe { bindings::rust_helper_socket_option_has_peek_off(sock) } {
                return EOPNOTSUPP;
            }
            output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_PEEK_OFF) }
                as c_int);
        }
        SO_NOFCS => output.put_i32(0, unsafe { get_flag(sk, SOCK_NOFCS) } as c_int),
        SO_BINDTODEVICE => {
            // SAFETY: The helper owns interface-name lookup and publication.
            return unsafe {
                bindings::rust_helper_socket_option_getbindtodevice(sk, optval, optlen, len)
            };
        }
        SO_GET_FILTER => {
            // SAFETY: The helper owns BPF filter serialization.
            let ret = unsafe { bindings::sk_get_filter(sk, optval, len as c_uint) };
            if ret < 0 {
                return ret;
            }
            // SAFETY: The caller supplied a writable option length.
            return if unsafe {
                copy_to(
                    optlen,
                    &ret as *const c_int as *const core::ffi::c_void,
                    mem::size_of::<c_int>(),
                )
            } != 0
            {
                EFAULT
            } else {
                0
            };
        }
        SO_LOCK_FILTER => output.put_i32(0, unsafe { get_flag(sk, SOCK_FILTER_LOCKED) } as c_int),
        SO_BPF_EXTENSIONS => {
            // SAFETY: The helper has no pointer arguments.
            output.put_i32(0, unsafe {
                bindings::rust_helper_socket_option_bpf_extensions()
            })
        }
        SO_SELECT_ERR_QUEUE => {
            output.put_i32(0, unsafe { get_flag(sk, SOCK_SELECT_ERR_QUEUE) } as c_int)
        }
        SO_BUSY_POLL => {
            #[cfg(CONFIG_NET_RX_BUSY_POLL)]
            {
                output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_LL_USEC) }
                    as c_int);
            }
            #[cfg(not(CONFIG_NET_RX_BUSY_POLL))]
            {
                return ENOPROTOOPT;
            }
        }
        SO_PREFER_BUSY_POLL => {
            #[cfg(CONFIG_NET_RX_BUSY_POLL)]
            {
                output.put_i32(
                    0,
                    unsafe { get_value(sk, RUST_SOCKET_OPTION_PREFER_BUSY_POLL) } as c_int,
                );
            }
            #[cfg(not(CONFIG_NET_RX_BUSY_POLL))]
            {
                return ENOPROTOOPT;
            }
        }
        SO_MAX_PACING_RATE => {
            let pacing = unsafe { get_value(sk, RUST_SOCKET_OPTION_MAX_PACING_RATE) } as usize;
            if mem::size_of::<usize>() != mem::size_of::<c_int>()
                && len as usize >= mem::size_of::<usize>()
            {
                output_len = mem::size_of::<usize>();
                output.put_ulong(0, pacing);
            } else {
                output.put_i32(0, pacing.min(u32::MAX as usize) as c_int);
            }
        }
        SO_INCOMING_CPU => output
            .put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_INCOMING_CPU) }
                as c_int),
        SO_MEMINFO => {
            // SAFETY: The helper bounds and copies the fixed memory information.
            let ret = unsafe { bindings::rust_helper_socket_option_meminfo(sk, optval, len) };
            if ret < 0 {
                return ret;
            }
            output_len = ret as usize;
            let option_len = output_len as c_int;
            // The helper wrote directly to optval.
            // SAFETY: The caller supplied a writable option length.
            return if unsafe {
                copy_to(
                    optlen,
                    &option_len as *const c_int as *const core::ffi::c_void,
                    mem::size_of::<c_int>(),
                )
            } != 0
            {
                EFAULT
            } else {
                0
            };
        }
        SO_INCOMING_NAPI_ID => {
            #[cfg(CONFIG_NET_RX_BUSY_POLL)]
            {
                output.put_i32(0, unsafe {
                    bindings::rust_helper_socket_option_incoming_napi_id(sk)
                });
            }
            #[cfg(not(CONFIG_NET_RX_BUSY_POLL))]
            {
                return ENOPROTOOPT;
            }
        }
        SO_COOKIE => {
            output_len = mem::size_of::<u64>();
            if len < output_len as c_int {
                return EINVAL;
            }
            output.put_u64(0, unsafe { bindings::rust_helper_socket_option_cookie(sk) });
        }
        SO_ZEROCOPY => output.put_i32(0, unsafe { get_flag(sk, SOCK_ZEROCOPY) } as c_int),
        SO_TXTIME => {
            output_len = mem::size_of::<bindings::sock_txtime>();
            output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_CLOCKID) }
                as c_int);
            let flags = unsafe {
                get_value(sk, RUST_SOCKET_OPTION_TXTIME_DEADLINE_MODE) as u32
                    * bindings::txtime_flags_SOF_TXTIME_DEADLINE_MODE
                    + get_value(sk, RUST_SOCKET_OPTION_TXTIME_REPORT_ERRORS) as u32
                        * bindings::txtime_flags_SOF_TXTIME_REPORT_ERRORS
            };
            output.put_u32(mem::size_of::<c_int>(), flags);
        }
        SO_BINDTOIFINDEX => output
            .put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_BOUND_DEV_IF) }
                as c_int),
        SO_NETNS_COOKIE => {
            output_len = mem::size_of::<u64>();
            if len as usize != output_len {
                return EINVAL;
            }
            output.put_u64(0, unsafe {
                bindings::rust_helper_socket_option_net_cookie(sk)
            });
        }
        SO_BUF_LOCK => output.put_i32(
            0,
            (unsafe { get_value(sk, RUST_SOCKET_OPTION_USER_LOCKS) } as u32
                & bindings::SOCK_BUF_LOCK_MASK) as c_int,
        ),
        SO_RESERVE_MEM => output
            .put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_RESERVED_MEM) }
                as c_int),
        SO_TXREHASH => {
            // SAFETY: The caller supplies a live socket.
            if !unsafe { bindings::rust_helper_socket_option_is_tcp(sk) } {
                return EOPNOTSUPP;
            }
            output.put_i32(0, unsafe { get_value(sk, RUST_SOCKET_OPTION_TXREHASH) }
                as c_int);
        }
        _ => return ENOPROTOOPT,
    }

    if reach(Stage::GetPublish) {
        return EIO;
    }
    if len as usize > output_len {
        len = output_len as c_int;
    }
    // SAFETY: The caller supplies a writable output buffer of at least len bytes.
    if unsafe {
        copy_to(
            optval,
            output.bytes.as_ptr() as *const core::ffi::c_void,
            len as usize,
        )
    } != 0
    {
        return EFAULT;
    }
    // SAFETY: The caller supplies a writable option length.
    if unsafe {
        copy_to(
            optlen,
            &len as *const c_int as *const core::ffi::c_void,
            mem::size_of::<c_int>(),
        )
    } != 0
    {
        return EFAULT;
    }
    0
}

/// Resets option test observation state.
///
/// # Safety
///
/// The caller must serialize with option test-control calls.
#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_socket_option_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

/// Fails the next traversal of one option state stage.
///
/// # Safety
///
/// `stage` must identify a valid option state stage.
#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_socket_option_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Relaxed);
}

/// Returns the number of traversals of one option state stage.
///
/// # Safety
///
/// The caller must serialize with option test-control calls.
#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_socket_option_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

/// Returns the number of injected option state failures.
///
/// # Safety
///
/// The caller must serialize with option test-control calls.
#[cfg(CONFIG_SOCKET_OPTION_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_socket_option_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}
