// SPDX-License-Identifier: GPL-2.0-only

//! Native attached socket-filter lifecycle and execution state.
//!
//! Rust owns filter charging, reference transitions, RCU publication and
//! release, replacement rollback, execution ordering, packet trimming,
//! drop selection, and detach completion.
//!
//! C retains socket, filter, program, skb, and RCU layouts. C also retains
//! BPF execution, user-copy and program preparation primitives, locks, RCU
//! primitives, accounting atomics, callbacks, hooks, allocation, destruction,
//! and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::ptr;
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type BpfProg = bindings::bpf_prog;
type CallbackHead = bindings::callback_head;
type DropReason = c_uint;
type FProg = bindings::sock_fprog;
type SkFilter = bindings::sk_filter;
type Skb = bindings::sk_buff;
type Sock = bindings::sock;

const ENOENT_ERROR: c_int = -(bindings::ENOENT as c_int);
const ENOMEM_ERROR: c_int = -(bindings::ENOMEM as c_int);
const EFAULT_ERROR: c_int = -(bindings::EFAULT as c_int);
const EPERM_ERROR: c_int = -(bindings::EPERM as c_int);
const EINVAL_ERROR: c_int = -(bindings::EINVAL as c_int);

const DROP_PFMEMALLOC: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_PFMEMALLOC as DropReason;
const DROP_SECURITY: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_SECURITY_HOOK as DropReason;
const DROP_SOCKET_FILTER: DropReason =
    bindings::skb_drop_reason_SKB_DROP_REASON_SOCKET_FILTER as DropReason;
const DROP_NONE: DropReason = bindings::skb_drop_reason_SKB_NOT_DROPPED_YET as DropReason;

const ENTRY_RELEASE_BASE: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE_BASE;
const ENTRY_RELEASE_RCU: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE_RCU;
const ENTRY_RELEASE: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_RELEASE;
const ENTRY_CHARGE_BASE: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_CHARGE_BASE;
const ENTRY_CHARGE: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_CHARGE;
const ENTRY_UNCHARGE: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_UNCHARGE;
const ENTRY_ATTACH_PROG: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_ATTACH_PROG;
const ENTRY_TRIM: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_TRIM;
const ENTRY_ATTACH_FILTER: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_ATTACH_FILTER;
const ENTRY_DETACH: u32 = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_DETACH;

const STAGE_ENTRY: u32 = bindings::RUST_SOCKET_FILTER_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_SOCKET_FILTER_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_SOCKET_FILTER_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SOCKET_FILTER_TEST_STAGE_COMPLETE;

const TRACE_PFMEMALLOC_CHECK: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_PFMEMALLOC_CHECK;
const TRACE_PFMEMALLOC_STAT: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_PFMEMALLOC_STAT;
const TRACE_CGROUP_INGRESS: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_CGROUP_INGRESS;
const TRACE_SECURITY_HOOK: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_SECURITY_HOOK;
const TRACE_RCU_LOCK: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_RCU_LOCK;
const TRACE_FILTER_READ: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_FILTER_READ;
const TRACE_FILTER_RUN: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_FILTER_RUN;
const TRACE_ZERO_RESULT: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ZERO_RESULT;
const TRACE_TRIM: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_TRIM;
const TRACE_RCU_UNLOCK: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_RCU_UNLOCK;
const TRACE_RELEASE_PROGRAM: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_RELEASE_PROGRAM;
const TRACE_RELEASE_FREE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_RELEASE_FREE;
const TRACE_RELEASE_RCU_MAP: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_RELEASE_RCU_MAP;
const TRACE_REFCNT_DEC: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_REFCNT_DEC;
const TRACE_RCU_SUBMIT: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_RCU_SUBMIT;
const TRACE_FILTER_SIZE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_FILTER_SIZE;
const TRACE_OPTMEM_MAX: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_OPTMEM_MAX;
const TRACE_OMEM_READ: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_OMEM_READ;
const TRACE_OMEM_ADD: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_OMEM_ADD;
const TRACE_OMEM_SUB: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_OMEM_SUB;
const TRACE_REFCNT_INC: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_REFCNT_INC;
const TRACE_CHARGE_CHECK: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_CHARGE_CHECK;
const TRACE_ATTACH_ALLOC: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_ALLOC;
const TRACE_ATTACH_SET_PROG: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_SET_PROG;
const TRACE_ATTACH_CHARGE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_CHARGE;
const TRACE_ATTACH_REFSET: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_REFSET;
const TRACE_ATTACH_READ_OLD: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_READ_OLD;
const TRACE_ATTACH_PUBLISH: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_PUBLISH;
const TRACE_ATTACH_UNCHARGE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_UNCHARGE;
const TRACE_ATTACH_FREE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_FREE;
const TRACE_ATTACH_VALIDATE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_VALIDATE;
const TRACE_ATTACH_BYTE_SIZE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_BYTE_SIZE;
const TRACE_ATTACH_ALLOC_PROG: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_ALLOC_PROG;
const TRACE_ATTACH_COPY: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_COPY;
const TRACE_ATTACH_SET_LEN: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_SET_LEN;
const TRACE_ATTACH_STORE_ORIG: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_STORE_ORIG;
const TRACE_ATTACH_PREPARE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_PREPARE;
const TRACE_ATTACH_RELEASE_PROG: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_RELEASE_PROG;
const TRACE_DETACH_LOCKED: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_DETACH_LOCKED;
const TRACE_DETACH_READ: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_DETACH_READ;
const TRACE_DETACH_CLEAR: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_DETACH_CLEAR;
const TRACE_DETACH_UNCHARGE: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_DETACH_UNCHARGE;
const TRACE_ATTACH_DISCARD_PROG: u32 = bindings::RUST_SOCKET_FILTER_TEST_TRACE_ATTACH_DISCARD_PROG;

#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_SOCKET_FILTER_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SOCKET_FILTER_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 2048;
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];

#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
fn record(entry: u32, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST))]
fn record(_entry: u32, _stage: u32) {}

#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST))]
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

unsafe fn release_filter_base(filter: *mut SkFilter) {
    trace(TRACE_RELEASE_PROGRAM);
    let prog = unsafe { (*filter).prog };
    unsafe { bindings::rust_helper_socket_filter_release_prog(prog) };

    trace(TRACE_RELEASE_FREE);
    unsafe { bindings::rust_helper_socket_filter_free(filter) };
}

unsafe fn charge_filter_base(sk: *mut Sock, filter: *mut SkFilter) -> bool {
    trace(TRACE_FILTER_SIZE);
    let size = unsafe { bindings::rust_helper_socket_filter_size(filter) };
    trace(TRACE_OPTMEM_MAX);
    let maximum = unsafe { bindings::rust_helper_socket_filter_optmem_max(sk) };
    trace(TRACE_OMEM_READ);
    let current = unsafe { bindings::rust_helper_socket_filter_omem_alloc(sk) };

    trace(TRACE_CHARGE_CHECK);
    if size <= maximum as u32 && (current as u32).wrapping_add(size) < maximum as u32 {
        trace(TRACE_OMEM_ADD);
        unsafe { bindings::rust_helper_socket_filter_omem_add(sk, size) };
        true
    } else {
        false
    }
}

unsafe fn attach_program_inner(program: *mut BpfProg, sk: *mut Sock) -> c_int {
    trace(TRACE_ATTACH_ALLOC);
    let filter = unsafe { bindings::rust_helper_socket_filter_allocate() };
    if filter.is_null() {
        return ENOMEM_ERROR;
    }

    trace(TRACE_ATTACH_SET_PROG);
    unsafe { bindings::rust_helper_socket_filter_set_prog(filter, program) };

    trace(TRACE_ATTACH_CHARGE);
    if !unsafe { __sk_filter_charge(sk, filter) } {
        trace(TRACE_ATTACH_FREE);
        unsafe { bindings::rust_helper_socket_filter_free(filter) };
        return ENOMEM_ERROR;
    }

    trace(TRACE_ATTACH_REFSET);
    unsafe { bindings::rust_helper_socket_filter_refcount_set(filter, 1) };

    trace(TRACE_ATTACH_READ_OLD);
    let old = unsafe { bindings::rust_helper_socket_filter_attach_read(sk) };
    trace(TRACE_ATTACH_PUBLISH);
    unsafe { bindings::rust_helper_socket_filter_attach_publish(sk, filter) };

    if !old.is_null() {
        trace(TRACE_ATTACH_UNCHARGE);
        unsafe { sk_filter_uncharge(sk, old) };
    }
    0
}

unsafe fn release_program(program: *mut BpfProg) {
    trace(TRACE_ATTACH_RELEASE_PROG);
    unsafe { bindings::rust_helper_socket_filter_release_prog(program) };
}

unsafe fn discard_program(program: *mut BpfProg) {
    trace(TRACE_ATTACH_DISCARD_PROG);
    unsafe { bindings::rust_helper_socket_filter_discard_prog(program) };
}

unsafe fn prepare_program(fprog: *mut FProg) -> Result<*mut BpfProg, c_int> {
    trace(TRACE_ATTACH_VALIDATE);
    let filter = unsafe { (*fprog).filter };
    let len = c_uint::from(unsafe { (*fprog).len });
    if !unsafe { bindings::rust_helper_socket_filter_check_basics(filter, len) } {
        return Err(EINVAL_ERROR);
    }

    trace(TRACE_ATTACH_BYTE_SIZE);
    let size = unsafe { bindings::rust_helper_socket_filter_classic_proglen(fprog) };

    trace(TRACE_ATTACH_ALLOC_PROG);
    let mut program = unsafe { bindings::rust_helper_socket_filter_alloc_prog(len) };
    if program.is_null() {
        return Err(ENOMEM_ERROR);
    }

    trace(TRACE_ATTACH_COPY);
    if !unsafe { bindings::rust_helper_socket_filter_copy_prog(program, fprog, size) } {
        unsafe { discard_program(program) };
        return Err(EFAULT_ERROR);
    }

    trace(TRACE_ATTACH_SET_LEN);
    unsafe { bindings::rust_helper_socket_filter_set_prog_len(program, len) };

    trace(TRACE_ATTACH_STORE_ORIG);
    if unsafe { bindings::rust_helper_socket_filter_store_orig(program, fprog) } != 0 {
        unsafe { discard_program(program) };
        return Err(ENOMEM_ERROR);
    }

    trace(TRACE_ATTACH_PREPARE);
    let result = unsafe { bindings::rust_helper_socket_filter_prepare(&mut program) };
    if result != 0 {
        return Err(result);
    }

    Ok(program)
}

unsafe fn trim_cap_inner(sk: *mut Sock, skb: *mut Skb, cap: c_uint) -> DropReason {
    trace(TRACE_PFMEMALLOC_CHECK);
    let pfmemalloc = unsafe { (*skb).pfmemalloc() } != 0;
    if pfmemalloc && !unsafe { bindings::rust_helper_socket_filter_sock_memalloc(sk) } {
        trace(TRACE_PFMEMALLOC_STAT);
        unsafe { bindings::rust_helper_socket_filter_pfmemalloc_stat(sk) };
        return DROP_PFMEMALLOC;
    }

    trace(TRACE_CGROUP_INGRESS);
    if unsafe { bindings::rust_helper_socket_filter_cgroup_ingress(sk, skb) } != 0 {
        return DROP_SOCKET_FILTER;
    }

    trace(TRACE_SECURITY_HOOK);
    if unsafe { bindings::rust_helper_socket_filter_security_rcv(sk, skb) } != 0 {
        return DROP_SECURITY;
    }

    let mut reason = DROP_NONE;
    trace(TRACE_RCU_LOCK);
    unsafe { bindings::rust_helper_socket_filter_rcu_read_lock() };
    trace(TRACE_FILTER_READ);
    let filter = unsafe { bindings::rust_helper_socket_filter_read_rcu(sk) };
    if !filter.is_null() {
        trace(TRACE_FILTER_RUN);
        let packet_len = unsafe { bindings::rust_helper_socket_filter_run(filter, sk, skb) };
        let result = if packet_len == 0 {
            trace(TRACE_ZERO_RESULT);
            EPERM_ERROR
        } else {
            trace(TRACE_TRIM);
            let trim_len = if packet_len > cap { packet_len } else { cap };
            unsafe { bindings::rust_helper_socket_filter_trim(skb, trim_len) }
        };
        if result != 0 {
            reason = DROP_SOCKET_FILTER;
        }
    }
    trace(TRACE_RCU_UNLOCK);
    unsafe { bindings::rust_helper_socket_filter_rcu_read_unlock() };
    reason
}

/// Releases one socket-filter object and its program.
///
/// # Safety
///
/// `filter` must hold one final RCU-protected socket-filter allocation.
#[export]
unsafe extern "C" fn __sk_filter_release(filter: *mut SkFilter) {
    if !admit(ENTRY_RELEASE_BASE) || !progress(ENTRY_RELEASE_BASE) {
        return;
    }
    unsafe { release_filter_base(filter) };
    complete(ENTRY_RELEASE_BASE);
}

/// Releases a socket filter from its RCU callback.
///
/// # Safety
///
/// `rcu` must be the RCU field embedded in a released socket-filter object.
#[export]
unsafe extern "C" fn sk_filter_release_rcu(rcu: *mut CallbackHead) {
    if !admit(ENTRY_RELEASE_RCU) || !progress(ENTRY_RELEASE_RCU) {
        return;
    }
    trace(TRACE_RELEASE_RCU_MAP);
    let filter = unsafe { bindings::rust_helper_socket_filter_from_rcu(rcu) };
    unsafe { release_filter_base(filter) };
    complete(ENTRY_RELEASE_RCU);
}

/// Releases one socket-filter reference and queues final RCU destruction.
///
/// # Safety
///
/// `filter` must hold a live reference owned by the caller.
#[export]
unsafe extern "C" fn sk_filter_release(filter: *mut SkFilter) {
    if !admit(ENTRY_RELEASE) || !progress(ENTRY_RELEASE) {
        return;
    }
    trace(TRACE_REFCNT_DEC);
    if unsafe { bindings::rust_helper_socket_filter_refcount_dec(filter) } {
        trace(TRACE_RCU_SUBMIT);
        unsafe {
            bindings::call_rcu(
                ptr::addr_of_mut!((*filter).rcu),
                Some(sk_filter_release_rcu),
            );
        }
    }
    complete(ENTRY_RELEASE);
}

/// Charges an unowned socket-filter object without changing its references.
///
/// # Safety
///
/// `sk` must be live. `filter` must have a valid program and no charged
/// ownership.
#[export]
unsafe extern "C" fn __sk_filter_charge(sk: *mut Sock, filter: *mut SkFilter) -> bool {
    if !admit(ENTRY_CHARGE_BASE) || !progress(ENTRY_CHARGE_BASE) {
        return false;
    }
    let charged = unsafe { charge_filter_base(sk, filter) };
    complete(ENTRY_CHARGE_BASE);
    charged
}

/// Acquires and charges one socket-filter reference.
///
/// # Safety
///
/// `sk` must be live. `filter` must hold a live reference that the caller
/// intends to transfer on success.
#[export]
unsafe extern "C" fn sk_filter_charge(sk: *mut Sock, filter: *mut SkFilter) -> bool {
    if !admit(ENTRY_CHARGE) || !progress(ENTRY_CHARGE) {
        return false;
    }

    trace(TRACE_REFCNT_INC);
    if !unsafe { bindings::rust_helper_socket_filter_refcount_inc(filter) } {
        complete(ENTRY_CHARGE);
        return false;
    }
    if !unsafe { __sk_filter_charge(sk, filter) } {
        unsafe { sk_filter_release(filter) };
        complete(ENTRY_CHARGE);
        return false;
    }
    complete(ENTRY_CHARGE);
    true
}

/// Removes socket-filter memory accounting and one filter reference.
///
/// # Safety
///
/// `sk` and `filter` must be live, and `filter` must carry one charge owned
/// by `sk`.
#[export]
unsafe extern "C" fn sk_filter_uncharge(sk: *mut Sock, filter: *mut SkFilter) {
    if !admit(ENTRY_UNCHARGE) || !progress(ENTRY_UNCHARGE) {
        return;
    }
    trace(TRACE_FILTER_SIZE);
    let size = unsafe { bindings::rust_helper_socket_filter_size(filter) };
    trace(TRACE_OMEM_SUB);
    unsafe { bindings::rust_helper_socket_filter_omem_sub(sk, size) };
    unsafe { sk_filter_release(filter) };
    complete(ENTRY_UNCHARGE);
}

/// Attaches one program and transfers it to the socket on success.
///
/// # Safety
///
/// `sk` must be locked and live. On success, `program` transfers to the
/// socket path. On failure, the caller keeps ownership of `program`.
#[export]
unsafe extern "C" fn __sk_attach_prog(program: *mut BpfProg, sk: *mut Sock) -> c_int {
    if !admit(ENTRY_ATTACH_PROG) || !progress(ENTRY_ATTACH_PROG) {
        return ENOMEM_ERROR;
    }
    let result = unsafe { attach_program_inner(program, sk) };
    complete(ENTRY_ATTACH_PROG);
    result
}

/// Runs the attached socket filter and selects packet trimming or drop.
///
/// # Safety
///
/// `sk` and `skb` must be live. The filter may be concurrently replaced only
/// through RCU publication.
#[export]
unsafe extern "C" fn sk_filter_trim_cap(sk: *mut Sock, skb: *mut Skb, cap: c_uint) -> DropReason {
    if !admit(ENTRY_TRIM) || !progress(ENTRY_TRIM) {
        return DROP_NONE;
    }
    let result = unsafe { trim_cap_inner(sk, skb, cap) };
    complete(ENTRY_TRIM);
    result
}

/// Prepares and attaches a user socket-filter program.
///
/// # Safety
///
/// `sk` must be locked and live, and `fprog` must describe a readable user
/// program for the full call.
#[export]
unsafe extern "C" fn sk_attach_filter(fprog: *mut FProg, sk: *mut Sock) -> c_int {
    if !admit(ENTRY_ATTACH_FILTER) || !progress(ENTRY_ATTACH_FILTER) {
        return ENOMEM_ERROR;
    }
    if unsafe { bindings::rust_helper_socket_filter_is_locked(sk) } {
        complete(ENTRY_ATTACH_FILTER);
        return EPERM_ERROR;
    }

    let program = match unsafe { prepare_program(fprog) } {
        Ok(program) => program,
        Err(result) => {
            complete(ENTRY_ATTACH_FILTER);
            return result;
        }
    };

    let result = unsafe { __sk_attach_prog(program, sk) };
    if result < 0 {
        unsafe { release_program(program) };
    }
    complete(ENTRY_ATTACH_FILTER);
    result
}

/// Detaches and charges out the current socket-filter program.
///
/// # Safety
///
/// `sk` must be locked and live for the full call.
#[export]
unsafe extern "C" fn sk_detach_filter(sk: *mut Sock) -> c_int {
    if !admit(ENTRY_DETACH) || !progress(ENTRY_DETACH) {
        return ENOENT_ERROR;
    }
    if unsafe { bindings::rust_helper_socket_filter_is_locked(sk) } {
        trace(TRACE_DETACH_LOCKED);
        complete(ENTRY_DETACH);
        return EPERM_ERROR;
    }

    trace(TRACE_DETACH_READ);
    let filter = unsafe { bindings::rust_helper_socket_filter_attach_read(sk) };
    if filter.is_null() {
        complete(ENTRY_DETACH);
        return ENOENT_ERROR;
    }

    trace(TRACE_DETACH_CLEAR);
    unsafe { bindings::rust_helper_socket_filter_attach_unpublish(sk) };
    trace(TRACE_DETACH_UNCHARGE);
    unsafe { sk_filter_uncharge(sk, filter) };
    complete(ENTRY_DETACH);
    0
}

/// Resets all native KUnit observations and controls.
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_reset() {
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
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops operation observations for the current KUnit task.
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_SOCKET_FILTER_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_socket_filter_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}
