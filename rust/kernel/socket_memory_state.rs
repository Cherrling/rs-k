// SPDX-License-Identifier: GPL-2.0-only

//! Native socket memory accounting and pressure admission state.
//!
//! Rust owns byte-to-page conversion, soft, pressure, and hard limit
//! decisions, minimum-buffer guarantees, global-pressure fairness, stream
//! send-buffer moderation, forced admission, memcg admission and rollback,
//! bypass accounting, forward-allocation rollback, and reclaim order.
//!
//! C retains socket and protocol layouts, per-CPU accounting primitives,
//! memcg charge and uncharge, slab charge, pressure callbacks, narrow field
//! access, tracing, and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::c_int;
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type Gfp = bindings::gfp_t;
type Sock = bindings::sock;

const PAGE_SHIFT: u32 = bindings::PAGE_SHIFT;
const PAGE_SIZE: usize = bindings::PAGE_SIZE;
const SK_MEM_SEND: c_int = bindings::RUST_SOCKET_MEMORY_SK_MEM_SEND as c_int;
const SK_MEM_RECV: c_int = bindings::RUST_SOCKET_MEMORY_SK_MEM_RECV as c_int;
const SOCK_STREAM: c_int = bindings::sock_type_SOCK_STREAM as c_int;
const GFP_NOFAIL: Gfp = bindings::SOCKET_MEMORY_GFP_NOFAIL;

const ENTRY_RAISE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_ENTRY_RAISE;
const ENTRY_SCHEDULE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_ENTRY_SCHEDULE;
const ENTRY_REDUCE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_ENTRY_REDUCE;
const ENTRY_RECLAIM: u32 = bindings::RUST_SOCKET_MEMORY_TEST_ENTRY_RECLAIM;
const ENTRY_CHARGE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_ENTRY_CHARGE;

const STAGE_ENTRY: u32 = bindings::RUST_SOCKET_MEMORY_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_SOCKET_MEMORY_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_SOCKET_MEMORY_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_STAGE_COMPLETE;

const TRACE_BYPASS: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_BYPASS;
const TRACE_ACCOUNTING_ADD: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_ADD;
const TRACE_ALLOCATED: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_ALLOCATED;
const TRACE_MEMCG_ENABLED: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_ENABLED;
const TRACE_MEMCG_CHARGE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_CHARGE;
const TRACE_MEMCG_REJECT: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_REJECT;
const TRACE_LIMIT_SOFT: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_SOFT;
const TRACE_LEAVE_PRESSURE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_LEAVE_PRESSURE;
const TRACE_LIMIT_PRESSURE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_PRESSURE;
const TRACE_ENTER_PRESSURE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_ENTER_PRESSURE;
const TRACE_LIMIT_HARD: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_LIMIT_HARD;
const TRACE_RMEM: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_RMEM;
const TRACE_RMEM0: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_RMEM0;
const TRACE_WMEM0: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_WMEM0;
const TRACE_SOCKET_TYPE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_SOCKET_TYPE;
const TRACE_WMEM_QUEUED: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_WMEM_QUEUED;
const TRACE_WMEM_ALLOC: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_WMEM_ALLOC;
const TRACE_HAS_PRESSURE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_HAS_PRESSURE;
const TRACE_GLOBAL_PRESSURE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_GLOBAL_PRESSURE;
const TRACE_SOCKETS_ALLOCATED: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_SOCKETS_ALLOCATED;
const TRACE_FAIR_LIMIT: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_FAIR_LIMIT;
const TRACE_FAIR_STATE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_FAIR_STATE;
const TRACE_MODERATE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_MODERATE;
const TRACE_SNDBUF: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_SNDBUF;
const TRACE_FORCE_CHARGE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_FORCE_CHARGE;
const TRACE_EXCEED: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_EXCEED_TRACE;
const TRACE_ACCOUNTING_SUB: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_ACCOUNTING_SUB;
const TRACE_MEMCG_UNCHARGE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_UNCHARGE;
const TRACE_FORWARD_ADD: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_FORWARD_ADD;
const TRACE_RECLAIM_ROUND: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_RECLAIM_ROUND;
const TRACE_CHARGE_NOFAIL: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_CHARGE_NOFAIL;
const TRACE_MEMCG_PRESENT: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_MEMCG_PRESENT;
const TRACE_KMEM_CHARGE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_KMEM_CHARGE;
const TRACE_RESULT_POSITIVE: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_RESULT_POSITIVE;
const TRACE_RESULT_SUPPRESS: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_RESULT_SUPPRESS;
const TRACE_REDUCE_BYPASS: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_REDUCE_BYPASS;
const TRACE_CHARGE_GFP: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_CHARGE_GFP;
const TRACE_FORWARD_ALLOC: u32 = bindings::RUST_SOCKET_MEMORY_TEST_TRACE_FORWARD_ALLOC;

#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_SOCKET_MEMORY_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SOCKET_MEMORY_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 512;
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: The current task pointer is valid in task context.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST))]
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

fn mem_pages(amount: c_int) -> c_int {
    let bytes = (amount as isize as usize).wrapping_add(PAGE_SIZE - 1);
    (bytes >> PAGE_SHIFT) as c_int
}

fn page_amount(amount: c_int) -> c_int {
    amount.wrapping_shl(PAGE_SHIFT)
}

unsafe fn suppress_allocated(
    sk: *mut Sock,
    size: c_int,
    amount: c_int,
    kind: c_int,
    allocated: isize,
    memcg_enabled: bool,
    charged: bool,
) -> c_int {
    if kind == SK_MEM_SEND {
        trace(TRACE_SOCKET_TYPE);
        let socket_type = unsafe { bindings::rust_helper_socket_memory_type(sk) };
        if socket_type == SOCK_STREAM {
            trace(TRACE_MODERATE);
            unsafe { bindings::rust_helper_socket_memory_moderate_sndbuf(sk) };
            trace(TRACE_WMEM_QUEUED);
            let queued = unsafe { bindings::rust_helper_socket_memory_wmem_queued(sk) };
            trace(TRACE_SNDBUF);
            let sndbuf = unsafe { bindings::rust_helper_socket_memory_sndbuf(sk) };

            if queued.wrapping_add(size) >= sndbuf {
                if memcg_enabled && !charged {
                    trace(TRACE_CHARGE_GFP);
                    let gfp =
                        unsafe { bindings::rust_helper_socket_memory_charge_gfp() } | GFP_NOFAIL;
                    trace(TRACE_FORCE_CHARGE);
                    unsafe {
                        let _ = bindings::rust_helper_socket_memory_memcg_charge(
                            sk,
                            amount as u32,
                            gfp,
                        );
                    }
                }
                trace(TRACE_RESULT_POSITIVE);
                return 1;
            }
        }
    }

    trace(TRACE_EXCEED);
    unsafe { bindings::rust_helper_socket_memory_trace_limit(sk, allocated, kind) };

    if allocated != 0 {
        trace(TRACE_ACCOUNTING_SUB);
        unsafe { bindings::rust_helper_socket_memory_allocated_sub(sk, amount) };
    }

    if charged {
        trace(TRACE_MEMCG_UNCHARGE);
        unsafe {
            bindings::rust_helper_socket_memory_memcg_uncharge(sk, amount as u32);
        };
    }

    trace(TRACE_RESULT_SUPPRESS);
    0
}

unsafe fn raise_allocated_inner(sk: *mut Sock, size: c_int, amount: c_int, kind: c_int) -> c_int {
    let mut memcg_enabled = false;
    let mut charged = false;
    let mut allocated = 0isize;

    trace(TRACE_BYPASS);
    if !unsafe { bindings::rust_helper_socket_memory_bypass(sk) } {
        trace(TRACE_ACCOUNTING_ADD);
        unsafe { bindings::rust_helper_socket_memory_allocated_add(sk, amount) };
        trace(TRACE_ALLOCATED);
        allocated = unsafe { bindings::rust_helper_socket_memory_allocated(sk) };
    }

    trace(TRACE_MEMCG_ENABLED);
    if unsafe { bindings::rust_helper_socket_memory_memcg_enabled(sk) } {
        memcg_enabled = true;
        trace(TRACE_CHARGE_GFP);
        let gfp = unsafe { bindings::rust_helper_socket_memory_charge_gfp() };
        trace(TRACE_MEMCG_CHARGE);
        charged =
            unsafe { bindings::rust_helper_socket_memory_memcg_charge(sk, amount as u32, gfp) };
        if !charged {
            trace(TRACE_MEMCG_REJECT);
            return unsafe {
                suppress_allocated(sk, size, amount, kind, allocated, memcg_enabled, charged)
            };
        }
    }

    if allocated == 0 {
        trace(TRACE_RESULT_POSITIVE);
        return 1;
    }

    trace(TRACE_LIMIT_SOFT);
    if allocated <= unsafe { bindings::rust_helper_socket_memory_limit(sk, 0) } {
        trace(TRACE_LEAVE_PRESSURE);
        unsafe { bindings::rust_helper_socket_memory_leave_pressure(sk) };
        trace(TRACE_RESULT_POSITIVE);
        return 1;
    }

    trace(TRACE_LIMIT_PRESSURE);
    if allocated > unsafe { bindings::rust_helper_socket_memory_limit(sk, 1) } {
        trace(TRACE_ENTER_PRESSURE);
        unsafe { bindings::rust_helper_socket_memory_enter_pressure(sk) };
    }

    trace(TRACE_LIMIT_HARD);
    if allocated > unsafe { bindings::rust_helper_socket_memory_limit(sk, 2) } {
        return unsafe {
            suppress_allocated(sk, size, amount, kind, allocated, memcg_enabled, charged)
        };
    }

    if kind == SK_MEM_RECV {
        trace(TRACE_RMEM);
        let rmem = unsafe { bindings::rust_helper_socket_memory_rmem_alloc(sk) };
        trace(TRACE_RMEM0);
        let rmem0 = unsafe { bindings::rust_helper_socket_memory_rmem0(sk) };
        if rmem < rmem0 {
            trace(TRACE_RESULT_POSITIVE);
            return 1;
        }
    } else {
        trace(TRACE_WMEM0);
        let wmem0 = unsafe { bindings::rust_helper_socket_memory_wmem0(sk) };
        trace(TRACE_SOCKET_TYPE);
        let socket_type = unsafe { bindings::rust_helper_socket_memory_type(sk) };
        if socket_type == SOCK_STREAM {
            trace(TRACE_WMEM_QUEUED);
            let queued = unsafe { bindings::rust_helper_socket_memory_wmem_queued(sk) };
            if queued < wmem0 {
                trace(TRACE_RESULT_POSITIVE);
                return 1;
            }
        } else {
            trace(TRACE_WMEM_ALLOC);
            let write_alloc = unsafe { bindings::rust_helper_socket_memory_wmem_alloc(sk) };
            if write_alloc < wmem0 {
                trace(TRACE_RESULT_POSITIVE);
                return 1;
            }
        }
    }

    trace(TRACE_HAS_PRESSURE);
    if unsafe { bindings::rust_helper_socket_memory_has_pressure(sk) } {
        trace(TRACE_GLOBAL_PRESSURE);
        if !unsafe { bindings::rust_helper_socket_memory_under_global_pressure(sk) } {
            trace(TRACE_RESULT_POSITIVE);
            return 1;
        }

        trace(TRACE_SOCKETS_ALLOCATED);
        let sockets = unsafe { bindings::rust_helper_socket_memory_sockets_allocated(sk) };
        trace(TRACE_FAIR_LIMIT);
        let limit = unsafe { bindings::rust_helper_socket_memory_limit(sk, 2) };
        trace(TRACE_FAIR_STATE);
        trace(TRACE_WMEM_QUEUED);
        let queued = unsafe { bindings::rust_helper_socket_memory_wmem_queued(sk) };
        trace(TRACE_RMEM);
        let rmem = unsafe { bindings::rust_helper_socket_memory_rmem_alloc(sk) };
        trace(TRACE_FORWARD_ALLOC);
        let forward = unsafe { bindings::rust_helper_socket_memory_forward_alloc(sk) };
        let total = queued.wrapping_add(rmem).wrapping_add(forward);
        let pages = i64::from(mem_pages(total)) as u64;
        if (limit as i64 as u64) > sockets.wrapping_mul(pages) {
            trace(TRACE_RESULT_POSITIVE);
            return 1;
        }
    }

    unsafe { suppress_allocated(sk, size, amount, kind, allocated, memcg_enabled, charged) }
}

unsafe fn reduce_allocated_inner(sk: *mut Sock, amount: c_int) {
    trace(TRACE_MEMCG_ENABLED);
    if unsafe { bindings::rust_helper_socket_memory_memcg_enabled(sk) } {
        trace(TRACE_MEMCG_UNCHARGE);
        unsafe {
            bindings::rust_helper_socket_memory_memcg_uncharge(sk, amount as u32);
        };
    }

    trace(TRACE_BYPASS);
    if unsafe { bindings::rust_helper_socket_memory_bypass(sk) } {
        trace(TRACE_REDUCE_BYPASS);
        return;
    }

    trace(TRACE_ACCOUNTING_SUB);
    unsafe { bindings::rust_helper_socket_memory_allocated_sub(sk, amount) };

    trace(TRACE_GLOBAL_PRESSURE);
    if unsafe { bindings::rust_helper_socket_memory_under_global_pressure(sk) } {
        trace(TRACE_ALLOCATED);
        let allocated = unsafe { bindings::rust_helper_socket_memory_allocated(sk) };
        trace(TRACE_LIMIT_SOFT);
        if allocated < unsafe { bindings::rust_helper_socket_memory_limit(sk, 0) } {
            trace(TRACE_LEAVE_PRESSURE);
            unsafe { bindings::rust_helper_socket_memory_leave_pressure(sk) };
        }
    }
}

unsafe fn reclaim_inner(sk: *mut Sock, amount: c_int) {
    trace(TRACE_RECLAIM_ROUND);
    let pages = amount >> PAGE_SHIFT;
    trace(TRACE_FORWARD_ADD);
    unsafe {
        bindings::rust_helper_socket_memory_forward_alloc_add(
            sk,
            page_amount(pages).wrapping_neg(),
        );
    }
    unsafe { __sk_mem_reduce_allocated(sk, pages) };
}

unsafe fn charge_inner(sk: *mut Sock, gfp: Gfp) {
    trace(TRACE_CHARGE_NOFAIL);
    let gfp = gfp | GFP_NOFAIL;

    trace(TRACE_MEMCG_PRESENT);
    if unsafe { bindings::rust_helper_socket_memory_memcg_present(sk) } {
        trace(TRACE_FORWARD_ALLOC);
        let forward = unsafe { bindings::rust_helper_socket_memory_forward_alloc(sk) };
        trace(TRACE_RMEM);
        let rmem = unsafe { bindings::rust_helper_socket_memory_rmem_alloc(sk) };
        let amount = mem_pages(forward.wrapping_add(rmem));
        if amount != 0 {
            trace(TRACE_MEMCG_CHARGE);
            unsafe {
                let _ = bindings::rust_helper_socket_memory_memcg_charge(sk, amount as u32, gfp);
            }
        }
    }

    trace(TRACE_KMEM_CHARGE);
    unsafe { bindings::rust_helper_socket_memory_kmem_cache_charge(sk, gfp) };
}

/// Raises socket memory accounting without changing forward allocation.
///
/// # Safety
///
/// `sk` must point to a live socket whose protocol accounting state remains
/// valid for the duration of the call.
#[export]
unsafe extern "C" fn __sk_mem_raise_allocated(
    sk: *mut Sock,
    size: c_int,
    amount: c_int,
    kind: c_int,
) -> c_int {
    if !admit(ENTRY_RAISE) || !progress(ENTRY_RAISE) {
        return 0;
    }
    let ret = unsafe { raise_allocated_inner(sk, size, amount, kind) };
    complete(ENTRY_RAISE);
    ret
}

/// Schedules socket memory and updates forward allocation.
///
/// # Safety
///
/// `sk` must point to a live socket whose protocol accounting state remains
/// valid for the duration of the call.
#[export]
unsafe extern "C" fn __sk_mem_schedule(sk: *mut Sock, size: c_int, kind: c_int) -> c_int {
    if !admit(ENTRY_SCHEDULE) || !progress(ENTRY_SCHEDULE) {
        return 0;
    }

    let amount = mem_pages(size);
    let bytes = page_amount(amount);
    trace(TRACE_FORWARD_ADD);
    unsafe { bindings::rust_helper_socket_memory_forward_alloc_add(sk, bytes) };
    let ret = unsafe { __sk_mem_raise_allocated(sk, size, amount, kind) };
    if ret == 0 {
        trace(TRACE_FORWARD_ADD);
        unsafe {
            bindings::rust_helper_socket_memory_forward_alloc_add(sk, bytes.wrapping_neg());
        };
    }
    complete(ENTRY_SCHEDULE);
    ret
}

/// Reduces socket memory accounting without changing forward allocation.
///
/// # Safety
///
/// `sk` must point to a live socket whose protocol accounting state remains
/// valid for the duration of the call.
#[export]
unsafe extern "C" fn __sk_mem_reduce_allocated(sk: *mut Sock, amount: c_int) {
    if !admit(ENTRY_REDUCE) || !progress(ENTRY_REDUCE) {
        return;
    }
    unsafe { reduce_allocated_inner(sk, amount) };
    complete(ENTRY_REDUCE);
}

/// Reclaims rounded-down socket memory from forward and allocated accounting.
///
/// # Safety
///
/// `sk` must point to a live socket whose protocol accounting state remains
/// valid for the duration of the call.
#[export]
unsafe extern "C" fn __sk_mem_reclaim(sk: *mut Sock, amount: c_int) {
    if !admit(ENTRY_RECLAIM) || !progress(ENTRY_RECLAIM) {
        return;
    }
    unsafe { reclaim_inner(sk, amount) };
    complete(ENTRY_RECLAIM);
}

/// Forces socket and slab charging before an accepted socket is published.
///
/// # Safety
///
/// `sk` must point to a live unaccepted socket allocation that can receive
/// the retained slab post-charge operation.
#[export]
unsafe extern "C" fn __sk_charge(sk: *mut Sock, gfp: Gfp) {
    if !admit(ENTRY_CHARGE) || !progress(ENTRY_CHARGE) {
        return;
    }
    unsafe { charge_inner(sk, gfp) };
    complete(ENTRY_CHARGE);
}

/// Resets all native KUnit observations and controls.
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_reset() {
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
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops operation observations for the current KUnit task.
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_SOCKET_MEMORY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_memory_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
