// SPDX-License-Identifier: GPL-2.0-only

//! Native socket cgroup allocation, reference, and receive state.
//!
//! Rust owns interrupt-context selection, current-task cgroup acquisition,
//! reference retry, publication order, clone and release reference pairing,
//! and receive-time network priority and class update order.
//!
//! C retains cgroup, task, css-set, socket, file, and socket-cgroup-data
//! layouts. C also retains reference, RCU, context, and field primitives.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type File = bindings::file;
type SockCgroupData = bindings::sock_cgroup_data;

const ENTRY_ALLOC: u32 = bindings::RUST_SOCKET_CGROUP_TEST_ENTRY_ALLOC;
const ENTRY_CLONE: u32 = bindings::RUST_SOCKET_CGROUP_TEST_ENTRY_CLONE;
const ENTRY_FREE: u32 = bindings::RUST_SOCKET_CGROUP_TEST_ENTRY_FREE;
const ENTRY_RECEIVE: u32 = bindings::RUST_SOCKET_CGROUP_TEST_ENTRY_RECEIVE;

const STAGE_ENTRY: u32 = bindings::RUST_SOCKET_CGROUP_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_SOCKET_CGROUP_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SOCKET_CGROUP_TEST_STAGE_COMPLETE;

const TRACE_RCU_LOCK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_RCU_LOCK;
const TRACE_INTERRUPT_CHECK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_INTERRUPT_CHECK;
const TRACE_DEFAULT_ROOT: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_DEFAULT_ROOT;
const TRACE_CURRENT_CGROUP: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CURRENT_CGROUP;
const TRACE_CGROUP_TRYGET: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_TRYGET;
const TRACE_CPU_RELAX: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CPU_RELAX;
const TRACE_GET_CGROUP: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_GET_CGROUP;
const TRACE_PUBLISH_CGROUP: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_PUBLISH_CGROUP;
const TRACE_BPF_GET: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_BPF_GET;
const TRACE_RCU_UNLOCK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_RCU_UNLOCK;
const TRACE_CGROUP_PTR: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_PTR;
const TRACE_CLONE_CGROUP_GET: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CLONE_CGROUP_GET;
const TRACE_BPF_PUT: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_BPF_PUT;
const TRACE_CGROUP_PUT: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CGROUP_PUT;
const TRACE_SOCKET_FROM_FILE: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_FROM_FILE;
const TRACE_SOCKET_DATA: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_SOCKET_DATA;
const TRACE_NETPRIO_INTERRUPT_CHECK: u32 =
    bindings::RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_INTERRUPT_CHECK;
const TRACE_NETPRIO_RCU_LOCK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_RCU_LOCK;
const TRACE_NETPRIO_READ: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_READ;
const TRACE_NETPRIO_WRITE: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_WRITE;
const TRACE_NETPRIO_RCU_UNLOCK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_NETPRIO_RCU_UNLOCK;
const TRACE_CLASSID_INTERRUPT_CHECK: u32 =
    bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_INTERRUPT_CHECK;
const TRACE_CLASSID_RCU_LOCK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_RCU_LOCK;
const TRACE_CLASSID_READ: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_READ;
const TRACE_CLASSID_WRITE: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_WRITE;
const TRACE_CLASSID_RCU_UNLOCK: u32 = bindings::RUST_SOCKET_CGROUP_TEST_TRACE_CLASSID_RCU_UNLOCK;

#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_SOCKET_CGROUP_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SOCKET_CGROUP_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static INTERRUPT_OVERRIDE: AtomicI32 = AtomicI32::new(-1);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST))]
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

fn in_interrupt() -> bool {
    #[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
    {
        let override_value = INTERRUPT_OVERRIDE.load(Ordering::Relaxed);
        if override_value >= 0 {
            return override_value != 0;
        }
    }
    unsafe { bindings::rust_helper_socket_cgroup_in_interrupt() }
}

unsafe fn rcu_lock() {
    trace(TRACE_RCU_LOCK);
    unsafe { bindings::rust_helper_socket_cgroup_rcu_read_lock() };
}

unsafe fn rcu_unlock() {
    trace(TRACE_RCU_UNLOCK);
    unsafe { bindings::rust_helper_socket_cgroup_rcu_read_unlock() };
}

/// Updates the network-priority index from the current task cgroup.
///
/// # Safety
///
/// `skcd` must remain live for the call and for later socket operations.
pub(crate) unsafe fn socket_update_netprioidx(skcd: *mut SockCgroupData) {
    trace(TRACE_NETPRIO_INTERRUPT_CHECK);
    if in_interrupt() {
        return;
    }

    trace(TRACE_NETPRIO_RCU_LOCK);
    unsafe { bindings::rust_helper_socket_cgroup_rcu_read_lock() };
    trace(TRACE_NETPRIO_READ);
    let prioidx = unsafe { bindings::rust_helper_socket_cgroup_current_netprio_index() };
    trace(TRACE_NETPRIO_RCU_UNLOCK);
    unsafe { bindings::rust_helper_socket_cgroup_rcu_read_unlock() };

    trace(TRACE_NETPRIO_WRITE);
    unsafe { bindings::rust_helper_socket_cgroup_publish_prioidx(skcd, prioidx) };
}

/// Updates the network class identifier from the current task cgroup.
///
/// # Safety
///
/// `skcd` must remain live for the call and for later socket operations.
pub(crate) unsafe fn socket_update_classid(skcd: *mut SockCgroupData) {
    trace(TRACE_CLASSID_INTERRUPT_CHECK);
    let classid = if in_interrupt() {
        0
    } else {
        trace(TRACE_CLASSID_RCU_LOCK);
        unsafe { bindings::rust_helper_socket_cgroup_rcu_read_lock() };
        trace(TRACE_CLASSID_READ);
        let classid = unsafe { bindings::rust_helper_socket_cgroup_current_classid() };
        trace(TRACE_CLASSID_RCU_UNLOCK);
        unsafe { bindings::rust_helper_socket_cgroup_rcu_read_unlock() };
        classid
    };

    trace(TRACE_CLASSID_WRITE);
    unsafe { bindings::rust_helper_socket_cgroup_publish_classid(skcd, classid) };
}

/// Attaches a socket-cgroup-data object to the current task's default cgroup.
///
/// # Safety
///
/// `skcd` must be zeroed, live, and unpublished before the call.
#[export]
unsafe extern "C" fn cgroup_sk_alloc(skcd: *mut SockCgroupData) {
    if !admit(ENTRY_ALLOC) || !progress(ENTRY_ALLOC) {
        return;
    }

    unsafe { rcu_lock() };
    trace(TRACE_INTERRUPT_CHECK);

    let cgroup = if in_interrupt() {
        trace(TRACE_DEFAULT_ROOT);
        let cgroup = unsafe { bindings::rust_helper_socket_cgroup_default_root() };
        trace(TRACE_GET_CGROUP);
        unsafe { bindings::rust_helper_socket_cgroup_cgroup_get(cgroup) };
        cgroup
    } else {
        loop {
            trace(TRACE_CURRENT_CGROUP);
            let cgroup = unsafe { bindings::rust_helper_socket_cgroup_current_default_cgroup() };
            trace(TRACE_CGROUP_TRYGET);
            if unsafe { bindings::rust_helper_socket_cgroup_cgroup_tryget(cgroup) } {
                break cgroup;
            }
            trace(TRACE_CPU_RELAX);
            unsafe { bindings::rust_helper_socket_cgroup_cpu_relax() };
        }
    };

    trace(TRACE_PUBLISH_CGROUP);
    unsafe { bindings::rust_helper_socket_cgroup_publish_cgroup(skcd, cgroup) };
    trace(TRACE_BPF_GET);
    unsafe { bindings::rust_helper_socket_cgroup_bpf_get(cgroup) };
    unsafe { rcu_unlock() };
    complete(ENTRY_ALLOC);
}

/// Adds one cgroup and matching BPF reference to a cloned socket.
///
/// # Safety
///
/// `skcd` must contain a published live cgroup that remains valid for the call.
#[export]
unsafe extern "C" fn cgroup_sk_clone(skcd: *mut SockCgroupData) {
    if !admit(ENTRY_CLONE) || !progress(ENTRY_CLONE) {
        return;
    }

    trace(TRACE_CGROUP_PTR);
    let cgroup = unsafe { bindings::rust_helper_socket_cgroup_cgroup_ptr(skcd) };
    trace(TRACE_CLONE_CGROUP_GET);
    unsafe { bindings::rust_helper_socket_cgroup_cgroup_get(cgroup) };
    trace(TRACE_BPF_GET);
    unsafe { bindings::rust_helper_socket_cgroup_bpf_get(cgroup) };
    complete(ENTRY_CLONE);
}

/// Releases the BPF and cgroup references owned by a socket-cgroup-data object.
///
/// # Safety
///
/// `skcd` must own one published reference pair and must not be used afterward.
#[export]
unsafe extern "C" fn cgroup_sk_free(skcd: *mut SockCgroupData) {
    if !admit(ENTRY_FREE) || !progress(ENTRY_FREE) {
        return;
    }

    trace(TRACE_CGROUP_PTR);
    let cgroup = unsafe { bindings::rust_helper_socket_cgroup_cgroup_ptr(skcd) };
    trace(TRACE_BPF_PUT);
    unsafe { bindings::rust_helper_socket_cgroup_bpf_put(cgroup) };
    trace(TRACE_CGROUP_PUT);
    unsafe { bindings::rust_helper_socket_cgroup_cgroup_put(cgroup) };
    complete(ENTRY_FREE);
}

/// Updates network priority then class identity for a received socket file.
///
/// # Safety
///
/// `file` must reference a live open file for the full call.
#[export]
unsafe extern "C" fn __receive_sock(file: *mut File) {
    if !admit(ENTRY_RECEIVE) || !progress(ENTRY_RECEIVE) {
        return;
    }

    trace(TRACE_SOCKET_FROM_FILE);
    let socket = unsafe { bindings::rust_helper_socket_cgroup_socket_from_file(file) };
    if socket.is_null() {
        complete(ENTRY_RECEIVE);
        return;
    }

    trace(TRACE_SOCKET_DATA);
    let skcd = unsafe { bindings::rust_helper_socket_cgroup_socket_data(socket) };
    unsafe { socket_update_netprioidx(skcd) };
    unsafe { socket_update_classid(skcd) };
    complete(ENTRY_RECEIVE);
}

/// Resets all native KUnit observations and controls.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    INTERRUPT_OVERRIDE.store(-1, Ordering::Relaxed);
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
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops operation observations for the current KUnit task.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Overrides interrupt-context detection for the current native KUnit case.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_in_interrupt(in_interrupt: bool) {
    INTERRUPT_OVERRIDE.store(i32::from(in_interrupt), Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_SOCKET_CGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_cgroup_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
