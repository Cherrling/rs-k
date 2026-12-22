// SPDX-License-Identifier: GPL-2.0-only

//! Native socket error publication, collection, and clear state.
//!
//! Rust owns active-error collection and clear ordering, socket error callback
//! and trace publication, error-queue accounting admission, skb ownership
//! transfer, error marker and destination publication, queue and dequeue
//! reconciliation, report ordering, receive truncation, copy failure
//! rollback, timestamp and extended-error publication, control-message
//! publication, and skb destruction completion.
//!
//! C retains socket and skb layouts, atomics and field access, callbacks,
//! tracing, queue locks and operations, skb ownership and destructor
//! installation, destination forcing, error metadata, user copying,
//! timestamps, skb destruction, diagnostics, and complete fallback bodies.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::c_int;
use core::ptr;
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type Sock = bindings::sock;
type Skb = bindings::sk_buff;
type SkbHead = bindings::sk_buff_head;
type Message = bindings::msghdr;
type ExtendedError = bindings::sock_extended_err;

const EAGAIN_ERROR: c_int = -(bindings::EAGAIN as c_int);
const ENOMEM_ERROR: c_int = -(bindings::ENOMEM as c_int);
const AF_INET_FAMILY: u16 = bindings::AF_INET as u16;
const AF_INET6_FAMILY: u16 = bindings::AF_INET6 as u16;
const MSG_TRUNC: bindings::__u32 = bindings::MSG_TRUNC as bindings::__u32;
const MSG_ERRQUEUE: bindings::__u32 = bindings::MSG_ERRQUEUE as bindings::__u32;
const ORIGIN_ICMP: u8 = bindings::SO_EE_ORIGIN_ICMP as u8;
const ORIGIN_ICMP6: u8 = bindings::SO_EE_ORIGIN_ICMP6 as u8;

const ENTRY_COLLECT: u32 = bindings::RUST_SOCKET_ERROR_TEST_ENTRY_COLLECT;
const ENTRY_REPORT: u32 = bindings::RUST_SOCKET_ERROR_TEST_ENTRY_REPORT;
const ENTRY_QUEUE: u32 = bindings::RUST_SOCKET_ERROR_TEST_ENTRY_QUEUE;
const ENTRY_DEQUEUE: u32 = bindings::RUST_SOCKET_ERROR_TEST_ENTRY_DEQUEUE;
const ENTRY_RECV: u32 = bindings::RUST_SOCKET_ERROR_TEST_ENTRY_RECV;

const STAGE_ENTRY: u32 = bindings::RUST_SOCKET_ERROR_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_SOCKET_ERROR_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_SOCKET_ERROR_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SOCKET_ERROR_TEST_STAGE_COMPLETE;

const TRACE_ACTIVE_READ: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_ACTIVE_READ;
const TRACE_ACTIVE_EXCHANGE: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_ACTIVE_EXCHANGE;
const TRACE_REPORT_CALLBACK: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_REPORT_CALLBACK;
const TRACE_REPORT_FAMILY: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_REPORT_FAMILY;
const TRACE_REPORT_TRACE: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_REPORT_TRACE;
const TRACE_QUEUE_RMEM: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RMEM;
const TRACE_QUEUE_RCVBUF: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_RCVBUF;
const TRACE_QUEUE_CAPACITY: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_CAPACITY;
const TRACE_QUEUE_ORPHAN: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_ORPHAN;
const TRACE_QUEUE_SET_SK: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_SET_SK;
const TRACE_QUEUE_SET_DESTRUCTOR: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_SET_DESTRUCTOR;
const TRACE_QUEUE_ACCOUNT: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_ACCOUNT;
const TRACE_QUEUE_MARK: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_MARK;
const TRACE_QUEUE_FORCE_DST: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_FORCE_DST;
const TRACE_QUEUE_TAIL: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_TAIL;
const TRACE_QUEUE_DEAD: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_DEAD;
const TRACE_QUEUE_REPORT: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_QUEUE_REPORT;
const TRACE_DEQUEUE_EMPTY: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_EMPTY;
const TRACE_DEQUEUE_LOCK: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_LOCK;
const TRACE_DEQUEUE_POP: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_POP;
const TRACE_DEQUEUE_PEEK: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_PEEK;
const TRACE_DEQUEUE_NEXT_ORIGIN: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_NEXT_ORIGIN;
const TRACE_DEQUEUE_SET_ERROR: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_SET_ERROR;
const TRACE_DEQUEUE_UNLOCK: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_UNLOCK;
const TRACE_DEQUEUE_CURRENT_ORIGIN: u32 =
    bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CURRENT_ORIGIN;
const TRACE_DEQUEUE_CLEAR: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_CLEAR;
const TRACE_DEQUEUE_REPORT: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_DEQUEUE_REPORT;
const TRACE_RECV_DEQUEUE: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_DEQUEUE;
const TRACE_RECV_EMPTY: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_EMPTY;
const TRACE_RECV_LENGTH: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_LENGTH;
const TRACE_RECV_TRUNCATE: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_TRUNCATE;
const TRACE_RECV_COPY: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_COPY;
const TRACE_RECV_COPY_ERROR: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_COPY_ERROR;
const TRACE_RECV_TIMESTAMP: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_TIMESTAMP;
const TRACE_RECV_EXTENDED: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_EXTENDED;
const TRACE_RECV_CMSG: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_CMSG;
const TRACE_RECV_FLAGS: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_FLAGS;
const TRACE_RECV_FREE: u32 = bindings::RUST_SOCKET_ERROR_TEST_TRACE_RECV_FREE;

#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_SOCKET_ERROR_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SOCKET_ERROR_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST))]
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

unsafe fn error_queue(sk: *mut Sock) -> *mut SkbHead {
    unsafe { ptr::addr_of_mut!((*sk).sk_error_queue) }
}

fn is_icmp(origin: u8) -> bool {
    origin == ORIGIN_ICMP || origin == ORIGIN_ICMP6
}

unsafe fn collect_error_inner(sk: *mut Sock) -> c_int {
    trace(TRACE_ACTIVE_READ);
    if unsafe { bindings::rust_helper_socket_error_read_active(sk) } == 0 {
        return 0;
    }

    trace(TRACE_ACTIVE_EXCHANGE);
    unsafe { bindings::rust_helper_socket_error_exchange_active(sk, 0) }.wrapping_neg()
}

unsafe fn report_error_inner(sk: *mut Sock) {
    trace(TRACE_REPORT_CALLBACK);
    unsafe { bindings::rust_helper_socket_error_report_callback(sk) };

    trace(TRACE_REPORT_FAMILY);
    let family = unsafe { bindings::rust_helper_socket_error_read_family(sk) };
    if family == AF_INET_FAMILY || family == AF_INET6_FAMILY {
        trace(TRACE_REPORT_TRACE);
        unsafe { bindings::rust_helper_socket_error_trace_inet_report(sk) };
    }
}

unsafe fn queue_error_inner(sk: *mut Sock, skb: *mut Skb) -> c_int {
    trace(TRACE_QUEUE_RMEM);
    let rmem = unsafe { bindings::rust_helper_socket_error_rmem_alloc(sk) };
    trace(TRACE_QUEUE_RCVBUF);
    let rcvbuf = unsafe { bindings::rust_helper_socket_error_rcvbuf(sk) };
    let truesize = unsafe { (*skb).truesize };

    trace(TRACE_QUEUE_CAPACITY);
    if rmem.wrapping_add(truesize) >= rcvbuf {
        return ENOMEM_ERROR;
    }

    trace(TRACE_QUEUE_ORPHAN);
    unsafe { bindings::rust_helper_socket_error_skb_orphan(skb) };
    trace(TRACE_QUEUE_SET_SK);
    unsafe { bindings::rust_helper_socket_error_skb_set_sk(skb, sk) };
    trace(TRACE_QUEUE_SET_DESTRUCTOR);
    unsafe { bindings::rust_helper_socket_error_skb_set_rmem_destructor(skb) };
    trace(TRACE_QUEUE_ACCOUNT);
    unsafe { bindings::rust_helper_socket_error_rmem_add(sk, truesize) };
    trace(TRACE_QUEUE_MARK);
    unsafe { bindings::rust_helper_socket_error_skb_mark_outgoing(skb) };
    trace(TRACE_QUEUE_FORCE_DST);
    unsafe { bindings::rust_helper_socket_error_skb_force_dst(skb) };

    trace(TRACE_QUEUE_TAIL);
    unsafe { bindings::skb_queue_tail(error_queue(sk), skb) };

    trace(TRACE_QUEUE_DEAD);
    if !unsafe { bindings::rust_helper_socket_error_is_dead(sk) } {
        trace(TRACE_QUEUE_REPORT);
        unsafe { sk_error_report(sk) };
    }
    0
}

unsafe fn dequeue_error_inner(sk: *mut Sock) -> *mut Skb {
    let queue = unsafe { error_queue(sk) };

    trace(TRACE_DEQUEUE_EMPTY);
    if unsafe { bindings::rust_helper_socket_error_queue_empty_lockless(queue) } {
        return ptr::null_mut();
    }

    trace(TRACE_DEQUEUE_LOCK);
    let flags = unsafe { bindings::rust_helper_socket_error_queue_lock_irqsave(queue) };
    trace(TRACE_DEQUEUE_POP);
    let skb = unsafe { bindings::rust_helper_socket_error_queue_dequeue(queue) };
    let mut next: *mut Skb = ptr::null_mut();
    let mut icmp_next = false;

    if !skb.is_null() {
        trace(TRACE_DEQUEUE_PEEK);
        next = unsafe { bindings::rust_helper_socket_error_queue_peek(queue) };
        if !next.is_null() {
            trace(TRACE_DEQUEUE_NEXT_ORIGIN);
            let origin = unsafe { bindings::rust_helper_socket_error_skb_origin(next) };
            if is_icmp(origin) {
                icmp_next = true;
                let errno = unsafe { bindings::rust_helper_socket_error_skb_errno(next) };
                trace(TRACE_DEQUEUE_SET_ERROR);
                unsafe { bindings::rust_helper_socket_error_set_active(sk, errno as c_int) };
            }
        }
    }

    trace(TRACE_DEQUEUE_UNLOCK);
    unsafe { bindings::rust_helper_socket_error_queue_unlock_irqrestore(queue, flags) };

    if !skb.is_null() {
        trace(TRACE_DEQUEUE_CURRENT_ORIGIN);
        let origin = unsafe { bindings::rust_helper_socket_error_skb_origin(skb) };
        if is_icmp(origin) && !icmp_next {
            trace(TRACE_DEQUEUE_CLEAR);
            unsafe { bindings::rust_helper_socket_error_set_active(sk, 0) };
        }
    }

    if !next.is_null() {
        trace(TRACE_DEQUEUE_REPORT);
        unsafe { sk_error_report(sk) };
    }
    skb
}

unsafe fn receive_error_inner(
    sk: *mut Sock,
    msg: *mut Message,
    len: c_int,
    level: c_int,
    error_type: c_int,
) -> c_int {
    trace(TRACE_RECV_DEQUEUE);
    let skb = unsafe { sock_dequeue_err_skb(sk) };
    if skb.is_null() {
        trace(TRACE_RECV_EMPTY);
        return EAGAIN_ERROR;
    }

    trace(TRACE_RECV_LENGTH);
    let mut copied = unsafe { (*skb).len } as c_int;
    if copied > len {
        trace(TRACE_RECV_TRUNCATE);
        unsafe { (*msg).msg_flags |= MSG_TRUNC };
        copied = len;
    }

    trace(TRACE_RECV_COPY);
    let err = unsafe { bindings::rust_helper_socket_error_skb_copy_msg(skb, msg, copied) };
    if err != 0 {
        trace(TRACE_RECV_COPY_ERROR);
        trace(TRACE_RECV_FREE);
        unsafe { bindings::rust_helper_socket_error_skb_free(skb) };
        return err;
    }

    trace(TRACE_RECV_TIMESTAMP);
    unsafe { bindings::rust_helper_socket_error_skb_recv_timestamp(msg, sk, skb) };

    trace(TRACE_RECV_EXTENDED);
    let mut extended: ExtendedError = unsafe { core::mem::zeroed() };
    unsafe { bindings::rust_helper_socket_error_skb_copy_extended(skb, &mut extended) };

    trace(TRACE_RECV_CMSG);
    unsafe {
        bindings::put_cmsg(
            msg,
            level,
            error_type,
            core::mem::size_of::<ExtendedError>() as c_int,
            ptr::addr_of_mut!(extended).cast(),
        );
    };

    trace(TRACE_RECV_FLAGS);
    unsafe { (*msg).msg_flags |= MSG_ERRQUEUE };
    trace(TRACE_RECV_FREE);
    unsafe { bindings::rust_helper_socket_error_skb_free(skb) };
    copied
}

/// Collects and clears one active socket error.
///
/// # Safety
///
/// `sk` must point to a live socket for the duration of the call.
#[export]
unsafe extern "C" fn sock_error(sk: *mut Sock) -> c_int {
    if !admit(ENTRY_COLLECT) || !progress(ENTRY_COLLECT) {
        return 0;
    }
    let ret = unsafe { collect_error_inner(sk) };
    complete(ENTRY_COLLECT);
    ret
}

/// Calls the socket error callback and emits the inet error trace.
///
/// # Safety
///
/// `sk` must point to a live socket with a valid error report callback.
#[export]
unsafe extern "C" fn sk_error_report(sk: *mut Sock) {
    if !admit(ENTRY_REPORT) || !progress(ENTRY_REPORT) {
        return;
    }
    unsafe { report_error_inner(sk) };
    complete(ENTRY_REPORT);
}

/// Charges and queues an skb on the socket error queue.
///
/// # Safety
///
/// `sk` and `skb` must be live. A queued skb transfers ownership to the socket.
#[export]
unsafe extern "C" fn sock_queue_err_skb(sk: *mut Sock, skb: *mut Skb) -> c_int {
    if !admit(ENTRY_QUEUE) || !progress(ENTRY_QUEUE) {
        return ENOMEM_ERROR;
    }
    let ret = unsafe { queue_error_inner(sk, skb) };
    complete(ENTRY_QUEUE);
    ret
}

/// Removes one error skb and reconciles adjacent active-error state.
///
/// # Safety
///
/// `sk` must point to a live socket. A returned skb transfers ownership to the
/// caller.
#[export]
unsafe extern "C" fn sock_dequeue_err_skb(sk: *mut Sock) -> *mut Skb {
    if !admit(ENTRY_DEQUEUE) || !progress(ENTRY_DEQUEUE) {
        return ptr::null_mut();
    }
    let skb = unsafe { dequeue_error_inner(sk) };
    complete(ENTRY_DEQUEUE);
    skb
}

/// Receives one queued error skb and publishes its datagram and control data.
///
/// # Safety
///
/// `sk` and `msg` must be live. The message iterator and control buffer must
/// obey the supplied `len` and caller-provided control-message contract.
#[export]
unsafe extern "C" fn sock_recv_errqueue(
    sk: *mut Sock,
    msg: *mut Message,
    len: c_int,
    level: c_int,
    error_type: c_int,
) -> c_int {
    if !admit(ENTRY_RECV) || !progress(ENTRY_RECV) {
        return EAGAIN_ERROR;
    }
    let ret = unsafe { receive_error_inner(sk, msg, len, level, error_type) };
    complete(ENTRY_RECV);
    ret
}

/// Resets all native KUnit observations and controls.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_reset() {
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

/// Selects task isolation for the native KUnit harness.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops operation observations for the current KUnit task.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_SOCKET_ERROR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_error_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
