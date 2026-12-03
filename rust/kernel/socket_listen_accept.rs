// SPDX-License-Identifier: GPL-2.0

//! Native socket listen and accept state.
//!
//! Rust owns listen validation and publication, listener backlog and TFO
//! setup, request and accept queue transitions, accept wait and cleanup,
//! socket grafting, request queue close teardown, and SYN queue admission.
//! C retains socket and request layouts, allocation, locks, wait queues,
//! protocol callbacks, RCU, statistics, and routing primitives.

use crate::bindings;
#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use core::{
    ffi::{c_int, c_uchar, c_uint, c_ushort},
    ptr,
};
use macros::export;

type ProtoAcceptArg = bindings::proto_accept_arg;
type RequestSock = bindings::request_sock;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;
type Socket = bindings::socket;
type TcpHeader = bindings::tcphdr;
type TcpRequestSockOps = bindings::tcp_request_sock_ops;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);

const IPPROTO_TCP: c_int = bindings::IPPROTO_TCP as c_int;
const O_NONBLOCK: c_int = bindings::O_NONBLOCK as c_int;
const SOCK_STREAM: c_int = bindings::sock_type_SOCK_STREAM as c_int;
const SS_UNCONNECTED: bindings::socket_state = bindings::socket_state_SS_UNCONNECTED;
const SS_CONNECTED: bindings::socket_state = bindings::socket_state_SS_CONNECTED;
const TCP_CLOSE: c_uchar = bindings::TCP_CLOSE as c_uchar;
const TCP_LISTEN: c_uchar = bindings::TCP_LISTEN as c_uchar;
const TCPF_CLOSE: u32 = bindings::TCPF_CLOSE;
const TCPF_LISTEN: u32 = bindings::TCPF_LISTEN;
const SYNC_COOKIES_ALWAYS: c_uchar = 2;
const TFO_SERVER_ENABLE: c_int = bindings::TFO_SERVER_ENABLE as c_int;
const TFO_SERVER_WO_SOCKOPT1: c_int = bindings::TFO_SERVER_WO_SOCKOPT1 as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    GenericListenEntry = 0,
    GenericListenSecurity = 1,
    GenericListenOps = 2,
    KernelListenOps = 3,
    KernelAcceptAllocate = 4,
    KernelAcceptOps = 5,
    InetListenEntry = 6,
    InetListenState = 7,
    InetListenCoreEntry = 8,
    InetListenBacklog = 9,
    InetListenFastopen = 10,
    InetListenStart = 11,
    InetListenBpf = 12,
    ListenStartUlp = 13,
    ListenStartQueue = 14,
    ListenStartDelack = 15,
    ListenStartState = 16,
    ListenStartPort = 17,
    ListenStartHash = 18,
    AcceptEntry = 19,
    AcceptState = 20,
    AcceptWait = 21,
    AcceptDequeue = 22,
    AcceptTfo = 23,
    AcceptRelease = 24,
    InetAcceptEntry = 25,
    InetAcceptProtocol = 26,
    InetAcceptChildLock = 27,
    InetAcceptMemcg = 28,
    InetAcceptState = 29,
    InetAcceptGraft = 30,
    QueueAddEntry = 31,
    QueueAddListener = 32,
    ListenStopEntry = 33,
    ListenStopLoop = 34,
    ListenStopMigrate = 35,
    ListenStopFastopen = 36,
    RequestAdmissionEntry = 37,
    RequestAdmissionSyncookies = 38,
    RequestAdmissionQueue = 39,
    RequestAdmissionAcceptq = 40,
    SyncookieEntry = 41,
    SyncookieFlood = 42,
    SyncookieAcceptq = 43,
}

#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
const STAGE_COUNT: usize = Stage::SyncookieAcceptq as usize + 1;
#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST))]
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
        // SAFETY: The caller supplied a live socket for the listen operation.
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

/// Applies the common SYN queue and accept queue admission policy.
///
/// Returns zero to continue request setup. A nonzero result tells the caller
/// to run its original drop path.
///
/// # Safety
///
/// `sk` must be a live listener. `skb` must remain valid and `slab_name` must
/// point to a NUL-terminated request slab name.
#[export]
unsafe extern "C" fn tcp_conn_request_admission(
    sk: *mut Sock,
    skb: *mut Skb,
    slab_name: *const u8,
    want_cookie: *mut bool,
    isn: *mut u32,
    syncookies: *mut c_uchar,
) -> c_int {
    let error = reach(Stage::RequestAdmissionEntry);
    if error != 0 {
        return 1;
    }

    // SAFETY: The caller supplied the live request skb and output storage.
    let current_isn = unsafe { bindings::rust_helper_tcp_request_isn(skb) };
    let mut cookie = false;
    let mut syncookie_policy = 0;

    if current_isn == 0 {
        let error = reach(Stage::RequestAdmissionSyncookies);
        if error != 0 {
            return 1;
        }
        // SAFETY: The live listener carries the network namespace policy.
        syncookie_policy = unsafe { bindings::rust_helper_tcp_request_syncookies(sk) };
        // SAFETY: The live listener carries both request and accept queues.
        let queue_full = unsafe { bindings::rust_helper_tcp_request_queue_full(sk) };

        if syncookie_policy == SYNC_COOKIES_ALWAYS || queue_full {
            let error = reach(Stage::RequestAdmissionQueue);
            if error != 0 {
                return 1;
            }
            // SAFETY: The listener and slab name are live for the policy hook.
            cookie = unsafe { bindings::rust_helper_tcp_request_syn_flood(sk, slab_name.cast()) };
            if !cookie {
                return 1;
            }
        }
    }

    let error = reach(Stage::RequestAdmissionAcceptq);
    if error != 0 {
        return 1;
    }
    // SAFETY: The accept queue belongs to the live listener.
    if unsafe { bindings::rust_helper_tcp_request_acceptq_full(sk) } {
        // SAFETY: The live listener owns the namespace overflow statistic.
        unsafe { bindings::rust_helper_tcp_request_overflow(sk) };
        return 1;
    }

    // SAFETY: The caller supplied output storage for both decisions.
    unsafe {
        *want_cookie = cookie;
        *isn = current_isn;
        *syncookies = syncookie_policy;
    }
    0
}

/// Returns the MSS to encode in a SYN cookie.
///
/// # Safety
///
/// `rsk_ops`, `af_ops`, `sk`, and `th` must remain valid for the complete
/// request policy operation.
#[export]
unsafe extern "C" fn tcp_get_syncookie_mss(
    rsk_ops: *mut bindings::request_sock_ops,
    af_ops: *const TcpRequestSockOps,
    sk: *mut Sock,
    th: *mut TcpHeader,
) -> c_ushort {
    let error = reach(Stage::SyncookieEntry);
    if error != 0 {
        return 0;
    }

    // SAFETY: The live listener carries the syncookie sysctl.
    let syncookies = unsafe { bindings::rust_helper_tcp_request_syncookies(sk) };
    if syncookies != SYNC_COOKIES_ALWAYS {
        // SAFETY: The live listener carries the SYN request queue.
        if !unsafe { bindings::rust_helper_tcp_request_queue_full(sk) } {
            return 0;
        }
    }

    let error = reach(Stage::SyncookieFlood);
    if error != 0 {
        return 0;
    }
    // SAFETY: The request operations table supplies its live slab name.
    let slab_name = unsafe { bindings::rust_helper_tcp_request_slab_name(rsk_ops) };
    // SAFETY: The request operations and live listener provide the flood policy.
    if !unsafe { bindings::rust_helper_tcp_request_syn_flood(sk, slab_name) } {
        return 0;
    }

    let error = reach(Stage::SyncookieAcceptq);
    if error != 0 {
        return 0;
    }
    // SAFETY: The listener owns the accept queue and overflow statistic.
    if unsafe { bindings::rust_helper_tcp_request_acceptq_full(sk) } {
        // SAFETY: The live listener owns the namespace overflow statistic.
        unsafe { bindings::rust_helper_tcp_request_overflow(sk) };
        return 0;
    }

    // SAFETY: The live listener reports its configured user MSS.
    let user_mss = unsafe { bindings::rust_helper_tcp_request_user_mss(sk) };
    // SAFETY: The packet and listener are live for MSS extraction.
    let mss = unsafe { bindings::rust_helper_tcp_request_parse_mss(th, user_mss) };
    if mss != 0 {
        mss
    } else {
        // SAFETY: The live address-family request table supplies its clamp.
        unsafe { bindings::rust_helper_tcp_request_mss_clamp(af_ops) }
    }
}

/// Dispatches a listen through LSM and protocol callbacks.
///
/// # Safety
///
/// `sock` must remain live for the complete operation.
#[export]
unsafe extern "C" fn __sys_listen_socket(sock: *mut Socket, backlog: c_int) -> c_int {
    let error = reach(Stage::GenericListenEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The live socket references its network namespace.
    let somaxconn = unsafe { bindings::rust_helper_listen_somaxconn(sock) };
    let backlog = if backlog as c_uint > somaxconn as c_uint {
        somaxconn
    } else {
        backlog
    };

    let error = reach(Stage::GenericListenSecurity);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket is passed to the security and protocol layers.
    let error = unsafe { bindings::rust_helper_listen_security(sock, backlog) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::GenericListenOps);
    if error != 0 {
        return error;
    }
    // SAFETY: The security hook accepted the same live socket.
    unsafe { bindings::rust_helper_listen_ops(sock, backlog) }
}

/// Defines the kernel-space listen entry.
///
/// # Safety
///
/// `sock` must remain live for the complete operation.
#[export]
unsafe extern "C" fn kernel_listen(sock: *mut Socket, backlog: c_int) -> c_int {
    let error = reach(Stage::KernelListenOps);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket supplies the protocol listen callback.
    unsafe { bindings::rust_helper_listen_ops(sock, backlog) }
}

/// Creates and accepts a kernel-space child socket.
///
/// # Safety
///
/// `sock` and `newsock` must remain live for the complete operation.
#[export]
unsafe extern "C" fn kernel_accept(
    sock: *mut Socket,
    newsock: *mut *mut Socket,
    flags: c_int,
) -> c_int {
    let error = reach(Stage::KernelAcceptAllocate);
    if error != 0 {
        return error;
    }

    // SAFETY: The listening socket supplies the family, type, and protocol.
    let sk = unsafe { (*sock).sk };
    let (mut family, mut type_, mut protocol) = (0, 0, 0);
    // SAFETY: The live socket supplies the child socket identity.
    unsafe {
        bindings::rust_helper_listen_socket_identity(sk, &mut family, &mut type_, &mut protocol)
    };
    // SAFETY: The socket lifecycle entry creates an uninitialized child.
    let error = unsafe { bindings::sock_create_lite(family, type_, protocol, newsock) };
    if error < 0 {
        return error;
    }

    let mut arg = ProtoAcceptArg {
        flags,
        err: 0,
        is_empty: 0,
        kern: true,
    };
    let error = reach(Stage::KernelAcceptOps);
    if error != 0 {
        // SAFETY: The child was allocated by sock_create_lite.
        unsafe {
            bindings::sock_release(*newsock);
            *newsock = ptr::null_mut();
        }
        return error;
    }

    // SAFETY: The listener and newly allocated child are live.
    let error = unsafe { bindings::rust_helper_accept_ops(sock, *newsock, &mut arg) };
    if error < 0 {
        // SAFETY: The failed child allocation remains owned by this path.
        unsafe {
            bindings::sock_release(*newsock);
            *newsock = ptr::null_mut();
        }
        return error;
    }

    // SAFETY: The accepted child is live and the listener owns its ops table.
    unsafe { bindings::rust_helper_accept_finish(sock, *newsock) };
    0
}

/// Updates IPv4 listener backlog and TFO state.
///
/// # Safety
///
/// `sk` must be a live IPv4 listener owned by the caller.
#[export]
unsafe extern "C" fn __inet_listen_sk(sk: *mut Sock, backlog: c_int) -> c_int {
    let error = reach(Stage::InetListenCoreEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The live socket carries its current transport state.
    let old_state = unsafe { bindings::rust_helper_listen_sk_state(sk) };
    if (1u32 << old_state) & (TCPF_CLOSE | TCPF_LISTEN) == 0 {
        return EINVAL;
    }

    let error = reach(Stage::InetListenBacklog);
    if error != 0 {
        return error;
    }
    // SAFETY: The socket lock is held by inet_listen().
    unsafe { bindings::rust_helper_listen_set_max_backlog(sk, backlog) };

    if old_state != TCP_LISTEN {
        let error = reach(Stage::InetListenFastopen);
        if error != 0 {
            return error;
        }
        // SAFETY: The live listener carries its network namespace policy.
        let fastopen = unsafe { bindings::rust_helper_listen_fastopen_policy(sk) };
        // SAFETY: The listener owns its accept queue.
        let queue_set = unsafe { bindings::rust_helper_listen_fastopen_queue_set(sk) };
        if fastopen & TFO_SERVER_WO_SOCKOPT1 != 0 && fastopen & TFO_SERVER_ENABLE != 0 && !queue_set
        {
            // SAFETY: The live socket owns the TFO listener state.
            unsafe {
                bindings::rust_helper_listen_fastopen_tune(sk, backlog);
                bindings::rust_helper_listen_fastopen_key_init(sk);
            }
        }

        let error = reach(Stage::InetListenStart);
        if error != 0 {
            return error;
        }
        // SAFETY: The socket is locked and transitioning into listen state.
        let error = unsafe { bindings::inet_csk_listen_start(sk) };
        if error != 0 {
            return error;
        }

        let error = reach(Stage::InetListenBpf);
        if error != 0 {
            return error;
        }
        // SAFETY: Listener publication succeeded.
        unsafe { bindings::rust_helper_listen_call_bpf(sk) };
    }

    0
}

/// Moves a stream socket into listening state.
///
/// # Safety
///
/// `sock` must remain live for the complete operation.
#[export]
unsafe extern "C" fn inet_listen(sock: *mut Socket, backlog: c_int) -> c_int {
    let error = reach(Stage::InetListenEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The live socket references its live sock.
    let sk = unsafe { (*sock).sk };
    let _lock = SockLock::acquire(sk);

    let error = reach(Stage::InetListenState);
    if error != 0 {
        return error;
    }
    // SAFETY: The socket lock protects the socket state and type.
    if unsafe { (*sock).state != SS_UNCONNECTED || c_int::from((*sock).type_) != SOCK_STREAM } {
        return EINVAL;
    }

    // SAFETY: The caller holds the lock and provided a live IPv4 socket.
    unsafe { __inet_listen_sk(sk, backlog) }
}

/// Starts the IPv4 connection-sock listener state machine.
///
/// # Safety
///
/// `sk` must be a live socket whose lock is held by the caller.
#[export]
unsafe extern "C" fn inet_csk_listen_start(sk: *mut Sock) -> c_int {
    let error = reach(Stage::ListenStartUlp);
    if error != 0 {
        return error;
    }
    // SAFETY: The live socket carries any selected ULP.
    let error = unsafe { bindings::rust_helper_listen_ulp_check(sk) };
    if error != 0 {
        return error;
    }

    let error = reach(Stage::ListenStartQueue);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller holds the socket lock and owns listener setup.
    unsafe {
        bindings::rust_helper_listen_accept_queue_alloc(sk);
        bindings::rust_helper_listen_ack_backlog_reset(sk);
    }

    let error = reach(Stage::ListenStartDelack);
    if error != 0 {
        return error;
    }
    // SAFETY: The live connection sock owns delayed-ACK state.
    unsafe { bindings::rust_helper_listen_delack_init(sk) };

    let error = reach(Stage::ListenStartState);
    if error != 0 {
        return error;
    }
    // SAFETY: The caller holds the lock during listener publication.
    unsafe { bindings::rust_helper_listen_state_store(sk, TCP_LISTEN) };

    let error = reach(Stage::ListenStartPort);
    if error != 0 {
        return error;
    }
    // SAFETY: The locked socket carries the selected local port.
    let error = unsafe { bindings::rust_helper_listen_get_port(sk) };
    if error == 0 {
        // SAFETY: Port reservation succeeded for the locked listener.
        unsafe {
            bindings::rust_helper_listen_set_sport(sk);
            bindings::rust_helper_listen_reset_dst(sk);
        }

        let error = reach(Stage::ListenStartHash);
        if error != 0 {
            // SAFETY: Hash failure leaves the listener unpublished.
            unsafe { bindings::rust_helper_listen_state_set(sk, TCP_CLOSE) };
            return error;
        }
        // SAFETY: The reserved listener can now enter the lookup table.
        let error = unsafe { bindings::rust_helper_listen_hash(sk) };
        if error == 0 {
            return 0;
        }
        // SAFETY: Hash failure leaves the listener unpublished.
        unsafe { bindings::rust_helper_listen_state_set(sk, TCP_CLOSE) };
        return error;
    }

    // SAFETY: Port or hash setup failed and the listener must return to close.
    unsafe { bindings::rust_helper_listen_state_set(sk, TCP_CLOSE) };
    error
}

/// Destroys a dequeued child under the listener-close lock contract.
///
/// # Safety
///
/// `sk`, `req`, and `child` must remain live and owned by the caller.
unsafe fn forget_accepted_child(sk: *mut Sock, req: *mut RequestSock, child: *mut Sock) {
    // SAFETY: The caller owns the dequeued request and child.
    unsafe {
        bindings::rust_helper_listen_bh_disable();
        bindings::rust_helper_listen_child_lock(child);
        bindings::rust_helper_listen_child_hold(child);
        bindings::rust_helper_listen_child_forget(sk, req, child);
    }
    // SAFETY: This path acquired the child lock and bottom-half scope.
    unsafe {
        bindings::rust_helper_listen_child_unlock(child);
        bindings::rust_helper_listen_bh_enable();
        bindings::rust_helper_listen_child_put(child);
    }
}

/// Accepts the next established IPv4 connection.
///
/// # Safety
///
/// `sk` must be a live listener and `arg` must remain valid for the call.
#[export]
unsafe extern "C" fn inet_csk_accept(sk: *mut Sock, arg: *mut ProtoAcceptArg) -> *mut Sock {
    let error = reach(Stage::AcceptEntry);
    if error != 0 {
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = error };
        return ptr::null_mut();
    }

    let lock = SockLock::acquire(sk);

    let error = reach(Stage::AcceptState);
    if error != 0 {
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = error };
        return ptr::null_mut();
    }
    // SAFETY: The socket lock protects the listener state.
    if unsafe { bindings::rust_helper_listen_sk_state(sk) } != TCP_LISTEN {
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = EINVAL };
        return ptr::null_mut();
    }

    // SAFETY: The listener owns its accept queue.
    if unsafe { bindings::rust_helper_accept_queue_empty(sk) } {
        let error = reach(Stage::AcceptWait);
        if error != 0 {
            // SAFETY: The caller supplied the accept result storage.
            unsafe { (*arg).err = error };
            return ptr::null_mut();
        }
        // SAFETY: The caller supplied the accept flags.
        let nonblock = unsafe { (*arg).flags & O_NONBLOCK != 0 };
        // SAFETY: The live listener supplies its receive timeout.
        let timeo = unsafe { bindings::rust_helper_accept_rcvtimeo(sk, nonblock) };
        if timeo == 0 {
            // SAFETY: The caller supplied the accept result storage.
            unsafe { (*arg).err = EAGAIN };
            return ptr::null_mut();
        }
        // SAFETY: The helper temporarily releases and reacquires the socket lock.
        let error = unsafe { bindings::rust_helper_accept_wait(sk, timeo) };
        if error != 0 {
            // SAFETY: The caller supplied the accept result storage.
            unsafe { (*arg).err = error };
            return ptr::null_mut();
        }
    }

    let error = reach(Stage::AcceptDequeue);
    if error != 0 {
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = error };
        return ptr::null_mut();
    }
    // SAFETY: A queued request exists after state and wait validation.
    let mut req = unsafe { bindings::rust_helper_accept_queue_remove(sk) };
    if req.is_null() {
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = EAGAIN };
        return ptr::null_mut();
    }
    let request = req;
    // SAFETY: The listener owns its accept queue.
    unsafe { (*arg).is_empty = c_int::from(bindings::rust_helper_accept_queue_empty(sk)) };
    // SAFETY: The queued request owns the accepted child socket.
    let newsk = unsafe { bindings::rust_helper_accept_request_child(req) };

    let error = reach(Stage::AcceptTfo);
    if error != 0 {
        drop(lock);
        // SAFETY: The dequeued request and child are not returned to the caller.
        unsafe { forget_accepted_child(sk, request, newsk) };
        // SAFETY: The dequeued request reference belongs to this path.
        unsafe { bindings::rust_helper_accept_reqsk_put(request) };
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = error };
        return ptr::null_mut();
    }
    // SAFETY: The listener protocol selects whether request TFO state applies.
    let protocol = unsafe { bindings::rust_helper_accept_socket_protocol(sk) };
    if protocol == IPPROTO_TCP {
        // SAFETY: The TCP protocol check selected the proper request type.
        if unsafe { bindings::rust_helper_accept_request_tfo_listener(req) } {
            // SAFETY: The listener owns the TFO accept queue lock.
            unsafe { bindings::rust_helper_accept_fastopen_lock(sk) };
            // SAFETY: The fastopen lock protects the TFO listener flag.
            if unsafe { bindings::rust_helper_accept_request_tfo_listener(req) } {
                // SAFETY: Transferring ownership keeps the request until 3WHS.
                unsafe { bindings::rust_helper_accept_request_clear_child(req) };
                req = ptr::null_mut();
            }
            // SAFETY: This path acquired the TFO accept queue lock.
            unsafe { bindings::rust_helper_accept_fastopen_unlock(sk) };
        }
    }

    drop(lock);

    let error = reach(Stage::AcceptRelease);
    if error != 0 {
        // SAFETY: The dequeued request and child are not returned to the caller.
        unsafe { forget_accepted_child(sk, request, newsk) };
        // SAFETY: The dequeued request reference belongs to this path.
        unsafe { bindings::rust_helper_accept_reqsk_put(request) };
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = error };
        return ptr::null_mut();
    }

    if !req.is_null() {
        // SAFETY: The dequeued non-TFO request reference belongs to this path.
        unsafe { bindings::rust_helper_accept_reqsk_put(req) };
    }
    // SAFETY: The accepted child was removed from the listener queue.
    unsafe { bindings::rust_helper_accept_init_child_locks(newsk) };
    newsk
}

/// Publishes an accepted child socket and reports a rollbackable failure.
///
/// # Safety
///
/// `sock`, `newsock`, and `newsk` must remain live for the complete call.
unsafe fn inet_accept_publish(sock: *mut Socket, newsock: *mut Socket, newsk: *mut Sock) -> c_int {
    let error = reach(Stage::InetAcceptMemcg);
    if error != 0 {
        return error;
    }
    // SAFETY: The accepted child is live and not yet charged to a socket file.
    if unsafe { bindings::rust_helper_accept_memcg_enabled() } {
        // SAFETY: The child is live and this is the original charge point.
        unsafe { bindings::rust_helper_accept_memcg_charge(newsk) };
    }
    // SAFETY: The accepted child is live.
    unsafe { bindings::rust_helper_accept_rps_record(newsk) };

    let error = reach(Stage::InetAcceptState);
    if error != 0 {
        return error;
    }
    // SAFETY: The helper preserves the original state assertion semantics.
    unsafe { bindings::rust_helper_accept_assert_state(newsk) };

    let error = reach(Stage::InetAcceptGraft);
    if error != 0 {
        return error;
    }
    // SAFETY: Both sockets are live and the parent flags are stable.
    unsafe {
        bindings::rust_helper_accept_copy_zc(sock, newsock);
        bindings::rust_helper_accept_graft(newsk, newsock);
        (*newsock).state = SS_CONNECTED;
    }
    0
}

/// Aborts an accepted child while preserving the child lock lifetime.
///
/// # Safety
///
/// `child` must remain live and owned by the caller. `locked` is true only
/// when the caller already holds the child lock.
unsafe fn abort_accepted_child(child: *mut Sock, locked: bool) {
    // SAFETY: The temporary reference keeps the child live through unlock.
    unsafe { bindings::rust_helper_listen_child_hold(child) };
    if !locked {
        // SAFETY: The caller transferred child ownership to this path.
        unsafe { bindings::rust_helper_accept_lock_child(child) };
    }
    // SAFETY: The child lock protects disconnect and destruction.
    unsafe { bindings::rust_helper_accept_child_abort(child) };
    // SAFETY: The temporary reference keeps the destroyed child allocated.
    unsafe { bindings::rust_helper_accept_unlock_child(child) };
    // SAFETY: This path acquired the temporary child reference above.
    unsafe { bindings::rust_helper_listen_child_put(child) };
}

/// Publishes an accepted child socket.
///
/// # Safety
///
/// `sock`, `newsock`, and `newsk` must remain live for the complete call.
#[export]
unsafe extern "C" fn __inet_accept(sock: *mut Socket, newsock: *mut Socket, newsk: *mut Sock) {
    // SAFETY: The caller supplied the same live socket ownership contract.
    let _ = unsafe { inet_accept_publish(sock, newsock, newsk) };
}

/// Accepts an IPv4 child through the protocol callback.
///
/// # Safety
///
/// `sock` and `newsock` must remain live and `arg` must remain valid.
#[export]
unsafe extern "C" fn inet_accept(
    sock: *mut Socket,
    newsock: *mut Socket,
    arg: *mut ProtoAcceptArg,
) -> c_int {
    let error = reach(Stage::InetAcceptEntry);
    if error != 0 {
        return error;
    }

    // SAFETY: The live listening socket references its sock.
    let sk1 = unsafe { (*sock).sk };
    // SAFETY: The caller supplied accept result storage.
    unsafe { (*arg).err = EINVAL };

    let error = reach(Stage::InetAcceptProtocol);
    if error != 0 {
        // SAFETY: The caller supplied accept result storage.
        unsafe { (*arg).err = error };
        return error;
    }
    // SAFETY: The protocol callback remains valid for the live listener.
    let sk2 = unsafe { bindings::rust_helper_accept_protocol(sk1, arg) };
    if sk2.is_null() {
        // SAFETY: The callback wrote its error into the caller storage.
        return unsafe { (*arg).err };
    }

    let error = reach(Stage::InetAcceptChildLock);
    if error != 0 {
        // SAFETY: The protocol callback transferred the child reference.
        unsafe { abort_accepted_child(sk2, false) };
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = error };
        return error;
    }
    // SAFETY: The accepted child is live and exclusively published here.
    unsafe { bindings::rust_helper_accept_lock_child(sk2) };
    // SAFETY: The child remains live until publication completes.
    let error = unsafe { inet_accept_publish(sock, newsock, sk2) };
    if error != 0 {
        // SAFETY: Publication failed before ownership transferred to newsock.
        unsafe { abort_accepted_child(sk2, true) };
        // SAFETY: The caller supplied the accept result storage.
        unsafe { (*arg).err = error };
        return error;
    }
    // SAFETY: This path acquired the child lock above.
    unsafe { bindings::rust_helper_accept_unlock_child(sk2) };
    0
}

/// Adds an established child request to the accept queue.
///
/// # Safety
///
/// `sk`, `req`, and `child` must remain live for the complete call.
#[export]
unsafe extern "C" fn inet_csk_reqsk_queue_add(
    sk: *mut Sock,
    req: *mut RequestSock,
    child: *mut Sock,
) -> *mut Sock {
    let error = reach(Stage::QueueAddEntry);
    if error != 0 {
        // SAFETY: The failed queue operation transfers child cleanup to this
        // path, matching the listener-state failure below.
        unsafe { bindings::rust_helper_listen_child_forget(sk, req, child) };
        return ptr::null_mut();
    }

    // SAFETY: The listener owns the accept queue lock.
    unsafe { bindings::rust_helper_listen_accept_queue_lock(sk) };

    let error = reach(Stage::QueueAddListener);
    // SAFETY: The live listener reports its transport state.
    let state = unsafe { bindings::rust_helper_listen_sk_state(sk) };
    if error != 0 || state != TCP_LISTEN {
        // SAFETY: The live listener owns cleanup of the rejected child.
        unsafe { bindings::rust_helper_listen_child_forget(sk, req, child) };
        // SAFETY: This path acquired the accept queue lock.
        unsafe { bindings::rust_helper_listen_accept_queue_unlock(sk) };
        return ptr::null_mut();
    }

    // SAFETY: The accept queue lock is held and both objects are live.
    unsafe { bindings::rust_helper_listen_accept_queue_append(sk, req, child) };
    // SAFETY: This path acquired the accept queue lock.
    unsafe { bindings::rust_helper_listen_accept_queue_unlock(sk) };
    child
}

/// Stops a listener and tears down all queued children and TFO requests.
///
/// # Safety
///
/// `sk` must be a live socket that is no longer published as a listener.
#[export]
unsafe extern "C" fn inet_csk_listen_stop(sk: *mut Sock) {
    let error = reach(Stage::ListenStopEntry);
    if error != 0 {
        return;
    }

    loop {
        let error = reach(Stage::ListenStopLoop);
        if error != 0 {
            return;
        }
        // SAFETY: The socket owns its request and accept queues.
        let req = unsafe { bindings::rust_helper_accept_queue_remove(sk) };
        if req.is_null() {
            break;
        }

        // SAFETY: The dequeued request owns an accepted child reference.
        let child = unsafe { bindings::rust_helper_accept_request_child(req) };
        // SAFETY: The close path temporarily disables bottom halves.
        unsafe {
            bindings::rust_helper_listen_bh_disable();
            bindings::rust_helper_listen_child_lock(child);
            bindings::rust_helper_listen_child_assert_unowned(child);
            bindings::rust_helper_listen_child_hold(child);
        }

        let error = reach(Stage::ListenStopMigrate);
        let mut migrated = false;
        if error == 0 {
            // SAFETY: The listener owns the live child and reuseport state.
            let new_listener = unsafe { bindings::rust_helper_listen_reuseport_migrate(sk, child) };
            if !new_listener.is_null() {
                // SAFETY: The request belongs to the migrating listener.
                let new_req =
                    unsafe { bindings::rust_helper_listen_reqsk_clone(req, new_listener) };
                if !new_req.is_null() {
                    // SAFETY: The cloned request owns one initial reference.
                    unsafe { bindings::rust_helper_listen_reqsk_ref_init(new_req) };
                    // SAFETY: Queue insertion is protected by the close path.
                    unsafe { bindings::rust_helper_listen_rcu_lock() };
                    // SAFETY: The new listener and cloned request are live.
                    let queued = unsafe { inet_csk_reqsk_queue_add(new_listener, new_req, child) };
                    if !queued.is_null() {
                        // SAFETY: The new listener owns its statistics state.
                        unsafe {
                            bindings::rust_helper_listen_stats_migrate_success(new_listener);
                            bindings::rust_helper_listen_reqsk_migrate_reset(req);
                            bindings::rust_helper_listen_data_ready(new_listener);
                        }
                    } else {
                        // SAFETY: The failed clone remains owned by this path.
                        unsafe {
                            bindings::rust_helper_listen_stats_migrate_failure(new_listener);
                            bindings::rust_helper_listen_reqsk_migrate_reset(new_req);
                            bindings::rust_helper_accept_reqsk_put(new_req);
                        }
                    }
                    // SAFETY: This path acquired the RCU read lock.
                    unsafe { bindings::rust_helper_listen_rcu_unlock() };
                    migrated = true;
                }
            }
        }

        if !migrated {
            // SAFETY: The listener owns cleanup of the unaccepted child.
            unsafe { bindings::rust_helper_listen_child_forget(sk, req, child) };
        }

        // SAFETY: The dequeued request reference belongs to the close path.
        unsafe { bindings::rust_helper_accept_reqsk_put(req) };
        // SAFETY: This path acquired the child lock and bottom-half scope.
        unsafe {
            bindings::rust_helper_listen_child_unlock(child);
            bindings::rust_helper_listen_bh_enable();
            bindings::rust_helper_listen_child_put(child);
        }

        // SAFETY: The helper only checks for an active BPF execution context.
        if unsafe { !bindings::rust_helper_listen_has_bpf_ctx() } {
            // SAFETY: The close loop may yield between children.
            unsafe { bindings::rust_helper_listen_cond_resched() };
        }
    }

    let error = reach(Stage::ListenStopFastopen);
    if error == 0 {
        // SAFETY: The listener owns its TFO reset queue.
        let mut req = unsafe { bindings::rust_helper_listen_fastopen_rst_detach(sk) };
        while !req.is_null() {
            // SAFETY: The reset queue owns the next pointer.
            let next = unsafe { bindings::rust_helper_listen_reqsk_next(req) };
            // SAFETY: The detached reset request reference belongs to this path.
            unsafe { bindings::rust_helper_accept_reqsk_put(req) };
            req = next;
        }
    }

    // SAFETY: The close path preserves the original empty-backlog assertion.
    unsafe { bindings::rust_helper_listen_warn_backlog(sk) };
}

#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
/// Resets native test failure and observation state.
#[export]
extern "C" fn rust_listen_accept_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
/// Selects the next native failure stage.
#[export]
extern "C" fn rust_listen_accept_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
/// Returns a native stage observation count.
#[export]
extern "C" fn rust_listen_accept_test_count(stage: c_uint) -> c_int {
    STAGE_COUNTS
        .get(stage as usize)
        .map(|count| count.load(Ordering::Relaxed) as c_int)
        .unwrap_or(0)
}

#[cfg(CONFIG_SOCKET_LISTEN_ACCEPT_KUNIT_TEST)]
/// Returns the number of consumed native failures.
#[export]
extern "C" fn rust_listen_accept_test_failure_count() -> c_int {
    FAILURE_COUNT.load(Ordering::Relaxed) as c_int
}
