// SPDX-License-Identifier: GPL-2.0-only

//! Native socket wakeup selection, callback, and deferred-notification state.
//!
//! Rust owns default callback ordering, waitqueue selection, writeability
//! admission, asynchronous flag transitions, signal dispatch, and final
//! callback completion.
//!
//! C retains socket, socket-wait, waitqueue, file, signal, and asynchronous
//! notification layouts. C also retains waitqueue, RCU, signal, callback,
//! tracing, and complete fallback primitives.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::c_int;
use core::ffi::c_uint;
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type Mask = c_uint;
type PollKey = c_uint;
type Sock = bindings::sock;
type Wq = bindings::socket_wq;

const SOCK_WAKE_IO: c_int = bindings::SOCK_WAKE_IO as c_int;
const SOCK_WAKE_WAITD: c_int = bindings::SOCK_WAKE_WAITD as c_int;
const SOCK_WAKE_SPACE: c_int = bindings::SOCK_WAKE_SPACE as c_int;
const SOCK_WAKE_URG: c_int = bindings::SOCK_WAKE_URG as c_int;

const SIGIO_SIGNAL: c_int = bindings::SIGIO as c_int;
const SIGURG_SIGNAL: c_int = bindings::SIGURG as c_int;

const POLL_IN_KEY: PollKey = bindings::POLL_IN;
const POLL_OUT_KEY: PollKey = bindings::POLL_OUT;
const POLL_PRI_KEY: PollKey = bindings::POLL_PRI;
const POLL_ERR_KEY: PollKey = bindings::POLLERR;

const EPOLLIN: Mask = 0x0001;
const EPOLLPRI: Mask = 0x0002;
const EPOLLERR: Mask = 0x0008;
const EPOLLRDNORM: Mask = 0x0040;
const EPOLLRDBAND: Mask = 0x0080;
const EPOLLWRNORM: Mask = 0x0100;
const EPOLLWRBAND: Mask = 0x0200;
const EPOLLOUT: Mask = 0x0004;

const EPOLL_ERROR_MASK: Mask = EPOLLERR;
const EPOLL_READ_MASK: Mask = EPOLLIN | EPOLLPRI | EPOLLRDNORM | EPOLLRDBAND;
const EPOLL_WRITE_MASK: Mask = EPOLLOUT | EPOLLWRNORM | EPOLLWRBAND;

const ENTRY_WAKEUP: u32 = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_WAKEUP;
const ENTRY_ERROR_REPORT: u32 = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_ERROR_REPORT;
const ENTRY_READABLE: u32 = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_READABLE;
const ENTRY_WRITE_SPACE: u32 = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_WRITE_SPACE;
const ENTRY_WRITE_SPACE_WFREE: u32 = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_WRITE_SPACE_WFREE;
const ENTRY_SEND_SIGURG: u32 = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_SEND_SIGURG;
const ENTRY_WAKE_ASYNC: u32 = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_WAKE_ASYNC;

const STAGE_ENTRY: u32 = bindings::RUST_SOCKET_WAKE_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_SOCKET_WAKE_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_SOCKET_WAKE_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SOCKET_WAKE_TEST_STAGE_COMPLETE;

const TRACE_RCU_LOCK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_RCU_LOCK;
const TRACE_WQ_READ: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WQ_READ;
const TRACE_SLEEPER_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_SLEEPER_CHECK;
const TRACE_WAKE_ALL: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WAKE_ALL;
const TRACE_WAKE_POLL_ERROR: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WAKE_POLL_ERROR;
const TRACE_WAKE_SYNC_READ: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WAKE_SYNC_READ;
const TRACE_WAKE_SYNC_WRITE: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WAKE_SYNC_WRITE;
const TRACE_WRITEABLE_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WRITEABLE_CHECK;
const TRACE_WRITEABLE_WMEM_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WRITEABLE_WMEM_CHECK;
const TRACE_AFTER_ATOMIC: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_AFTER_ATOMIC;
const TRACE_WQ_ACTIVE_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WQ_ACTIVE_CHECK;
const TRACE_ASYNC_ENABLED_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_ENABLED_CHECK;
const TRACE_ASYNC_WQ_READ: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_WQ_READ;
const TRACE_ASYNC_CALL: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_ASYNC_CALL;
const TRACE_DATA_READY: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_DATA_READY;
const TRACE_RCU_UNLOCK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_RCU_UNLOCK;
const TRACE_SOCKET_FILE_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_SOCKET_FILE_CHECK;
const TRACE_SEND_SIGURG: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_SEND_SIGURG;
const TRACE_HAS_FASYNC_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_HAS_FASYNC_CHECK;
const TRACE_WAITDATA_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_WAITDATA_CHECK;
const TRACE_NOSPACE_CHECK: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_NOSPACE_CHECK;
const TRACE_KILL_IO: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_KILL_IO;
const TRACE_KILL_URG: u32 = bindings::RUST_SOCKET_WAKE_TEST_TRACE_KILL_URG;

#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_SOCKET_WAKE_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SOCKET_WAKE_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST))]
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

unsafe fn rcu_lock() {
    trace(TRACE_RCU_LOCK);
    unsafe { bindings::rust_helper_socket_wake_rcu_read_lock() };
}

unsafe fn rcu_unlock() {
    trace(TRACE_RCU_UNLOCK);
    unsafe { bindings::rust_helper_socket_wake_rcu_read_unlock() };
}

unsafe fn read_wq(sk: *mut Sock) -> *mut Wq {
    trace(TRACE_WQ_READ);
    unsafe { bindings::rust_helper_socket_wake_read_wq(sk) }
}

unsafe fn async_enabled(sk: *mut Sock) -> bool {
    trace(TRACE_ASYNC_ENABLED_CHECK);
    unsafe { bindings::rust_helper_socket_wake_async_enabled(sk) }
}

unsafe fn async_wake_under_rcu(sk: *mut Sock, how: c_int, band: c_int) {
    if unsafe { async_enabled(sk) } {
        trace(TRACE_ASYNC_WQ_READ);
        let wq = unsafe { bindings::rust_helper_socket_wake_read_wq(sk) };
        trace(TRACE_ASYNC_CALL);
        let _ = unsafe { sock_wake_async(wq, how, band) };
    }
}

unsafe fn wake_waiters(wq: *mut Wq, mask: Mask, sync: bool, code: u32) {
    trace(TRACE_SLEEPER_CHECK);
    if unsafe { bindings::rust_helper_socket_wake_has_sleeper(wq) } {
        trace(code);
        if sync {
            unsafe { bindings::rust_helper_socket_wake_sync_poll(wq, mask) };
        } else {
            unsafe { bindings::rust_helper_socket_wake_poll(wq, mask) };
        }
    }
}

/// Runs the default socket state-change wakeup callback.
///
/// # Safety
///
/// `sk` must be live. The socket wait pointer must follow RCU publication
/// rules for the full call.
#[export]
unsafe extern "C" fn sock_def_wakeup(sk: *mut Sock) {
    if !admit(ENTRY_WAKEUP) || !progress(ENTRY_WAKEUP) {
        return;
    }

    unsafe { rcu_lock() };
    let wq = unsafe { read_wq(sk) };
    trace(TRACE_SLEEPER_CHECK);
    if unsafe { bindings::rust_helper_socket_wake_has_sleeper(wq) } {
        trace(TRACE_WAKE_ALL);
        unsafe { bindings::rust_helper_socket_wake_all(wq) };
    }
    unsafe { rcu_unlock() };
    complete(ENTRY_WAKEUP);
}

/// Publishes an error wakeup and deferred SIGIO notification.
///
/// # Safety
///
/// `sk` must be live. The socket wait pointer must follow RCU publication
/// rules for the full call.
#[export]
unsafe extern "C" fn sock_def_error_report(sk: *mut Sock) {
    if !admit(ENTRY_ERROR_REPORT) || !progress(ENTRY_ERROR_REPORT) {
        return;
    }

    unsafe { rcu_lock() };
    let wq = unsafe { read_wq(sk) };
    unsafe { wake_waiters(wq, EPOLL_ERROR_MASK, false, TRACE_WAKE_POLL_ERROR) };
    unsafe { async_wake_under_rcu(sk, SOCK_WAKE_IO, POLL_ERR_KEY as c_int) };
    unsafe { rcu_unlock() };
    complete(ENTRY_ERROR_REPORT);
}

/// Runs the default readable callback with trace, waitqueue, and SIGIO state.
///
/// # Safety
///
/// `sk` must be live. The socket wait pointer must follow RCU publication
/// rules for the full call.
#[export]
unsafe extern "C" fn sock_def_readable(sk: *mut Sock) {
    if !admit(ENTRY_READABLE) || !progress(ENTRY_READABLE) {
        return;
    }

    trace(TRACE_DATA_READY);
    unsafe { bindings::rust_helper_socket_wake_trace_data_ready(sk) };
    unsafe { rcu_lock() };
    let wq = unsafe { read_wq(sk) };
    unsafe { wake_waiters(wq, EPOLL_READ_MASK, true, TRACE_WAKE_SYNC_READ) };
    unsafe { async_wake_under_rcu(sk, SOCK_WAKE_WAITD, POLL_IN_KEY as c_int) };
    unsafe { rcu_unlock() };
    complete(ENTRY_READABLE);
}

/// Runs the default write-space callback when significant progress is possible.
///
/// # Safety
///
/// `sk` must be live. The socket wait pointer must follow RCU publication
/// rules for the full call.
#[export]
unsafe extern "C" fn sock_def_write_space(sk: *mut Sock) {
    if !admit(ENTRY_WRITE_SPACE) || !progress(ENTRY_WRITE_SPACE) {
        return;
    }

    unsafe { rcu_lock() };
    trace(TRACE_WRITEABLE_CHECK);
    if unsafe { bindings::rust_helper_socket_wake_writeable(sk) } {
        let wq = unsafe { read_wq(sk) };
        unsafe { wake_waiters(wq, EPOLL_WRITE_MASK, true, TRACE_WAKE_SYNC_WRITE) };
        unsafe { async_wake_under_rcu(sk, SOCK_WAKE_SPACE, POLL_OUT_KEY as c_int) };
    }
    unsafe { rcu_unlock() };
    complete(ENTRY_WRITE_SPACE);
}

/// Runs the write-memory completion path under an existing RCU read section.
///
/// # Safety
///
/// `sk` must be live and RCU-free. The caller must hold an RCU read lock and
/// must have already published `wmem_alloc`.
#[export]
unsafe extern "C" fn sock_def_write_space_wfree(sk: *mut Sock, wmem_alloc: c_int) {
    if !admit(ENTRY_WRITE_SPACE_WFREE) || !progress(ENTRY_WRITE_SPACE_WFREE) {
        return;
    }

    trace(TRACE_WRITEABLE_WMEM_CHECK);
    if unsafe { bindings::rust_helper_socket_wake_writeable_wmem(sk, wmem_alloc) } {
        trace(TRACE_AFTER_ATOMIC);
        unsafe { bindings::rust_helper_socket_wake_after_atomic() };
        let wq = unsafe { read_wq(sk) };
        trace(TRACE_WQ_ACTIVE_CHECK);
        if !wq.is_null() && unsafe { bindings::rust_helper_socket_wake_wq_active(wq) } {
            trace(TRACE_WAKE_SYNC_WRITE);
            unsafe { bindings::rust_helper_socket_wake_sync_poll(wq, EPOLL_WRITE_MASK) };
        }
        unsafe { async_wake_under_rcu(sk, SOCK_WAKE_SPACE, POLL_OUT_KEY as c_int) };
    }
    complete(ENTRY_WRITE_SPACE_WFREE);
}

/// Sends SIGURG and publishes the matching asynchronous wakeup.
///
/// # Safety
///
/// `sk` must be live. The socket file pointer must remain valid for the call.
#[export]
unsafe extern "C" fn sk_send_sigurg(sk: *mut Sock) {
    if !admit(ENTRY_SEND_SIGURG) || !progress(ENTRY_SEND_SIGURG) {
        return;
    }

    trace(TRACE_SOCKET_FILE_CHECK);
    let file = unsafe { bindings::rust_helper_socket_wake_socket_file(sk) };
    if file.is_null() {
        complete(ENTRY_SEND_SIGURG);
        return;
    }

    trace(TRACE_SEND_SIGURG);
    if !unsafe { bindings::rust_helper_socket_wake_send_sigurg(file) } {
        complete(ENTRY_SEND_SIGURG);
        return;
    }

    if unsafe { async_enabled(sk) } {
        unsafe { rcu_lock() };
        trace(TRACE_ASYNC_WQ_READ);
        let wq = unsafe { bindings::rust_helper_socket_wake_read_wq(sk) };
        trace(TRACE_ASYNC_CALL);
        let _ = unsafe { sock_wake_async(wq, SOCK_WAKE_URG, POLL_PRI_KEY as c_int) };
        unsafe { rcu_unlock() };
    }
    complete(ENTRY_SEND_SIGURG);
}

/// Selects and dispatches asynchronous socket signals from the waiter flags.
///
/// # Safety
///
/// `wq` must remain RCU-reachable for the full call when it is non-null.
#[export]
unsafe extern "C" fn sock_wake_async(wq: *mut Wq, how: c_int, band: c_int) -> c_int {
    if !admit(ENTRY_WAKE_ASYNC) || !progress(ENTRY_WAKE_ASYNC) {
        return -1;
    }

    trace(TRACE_HAS_FASYNC_CHECK);
    if !unsafe { bindings::rust_helper_socket_wake_has_fasync(wq) } {
        complete(ENTRY_WAKE_ASYNC);
        return -1;
    }

    match how {
        SOCK_WAKE_WAITD => {
            trace(TRACE_WAITDATA_CHECK);
            if !unsafe { bindings::rust_helper_socket_wake_waitdata_bit(wq) } {
                trace(TRACE_KILL_IO);
                unsafe { bindings::rust_helper_socket_wake_kill_fasync(wq, SIGIO_SIGNAL, band) };
            }
        }
        SOCK_WAKE_SPACE => {
            trace(TRACE_NOSPACE_CHECK);
            if unsafe { bindings::rust_helper_socket_wake_test_clear_nospace(wq) } {
                trace(TRACE_KILL_IO);
                unsafe { bindings::rust_helper_socket_wake_kill_fasync(wq, SIGIO_SIGNAL, band) };
            }
        }
        SOCK_WAKE_IO => {
            trace(TRACE_KILL_IO);
            unsafe { bindings::rust_helper_socket_wake_kill_fasync(wq, SIGIO_SIGNAL, band) };
        }
        SOCK_WAKE_URG => {
            trace(TRACE_KILL_URG);
            unsafe { bindings::rust_helper_socket_wake_kill_fasync(wq, SIGURG_SIGNAL, band) };
        }
        _ => {}
    }

    complete(ENTRY_WAKE_ASYNC);
    0
}

/// Resets all native KUnit observations and controls.
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_reset() {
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
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops operation observations for the current KUnit task.
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_SOCKET_WAKE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_wake_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
