// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler RT and RR sysctl callback state.
//!
//! Rust directly defines `sched_rt_handler()` and `sched_rr_handler()`. It
//! owns their parse, validation, rollback, publication, lock-release, and
//! scheduler-domain rebuild order. C retains the sysctl table, proc callback
//! ABI, scheduler fields and locks, validation/distribution consumers,
//! conversion primitives, and complete fallback bodies.

use crate::bindings;
use core::ffi::{c_int, c_void};
use macros::export;

type CtlTable = bindings::ctl_table;

const EIO_VALUE: c_int = -(bindings::EIO as c_int);

const STAGE_RT_ENTRY: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_ENTRY;
const STAGE_RT_LOCK: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_LOCK;
const STAGE_RT_DOMAINS_LOCK: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_DOMAINS_LOCK;
const STAGE_RT_SNAPSHOT: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_SNAPSHOT;
const STAGE_RT_PARSE: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_PARSE;
const STAGE_RT_VALIDATE_RT: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_VALIDATE_RT;
const STAGE_RT_VALIDATE_DL: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_VALIDATE_DL;
const STAGE_RT_COMMIT: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_COMMIT;
const STAGE_RT_ROLLBACK: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_ROLLBACK;
const STAGE_RT_UNLOCK_DOMAINS: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_UNLOCK_DOMAINS;
const STAGE_RT_UNLOCK: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_UNLOCK;
const STAGE_RT_REBUILD: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_REBUILD;
const STAGE_RT_COMPLETE: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RT_COMPLETE;
const STAGE_RR_ENTRY: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_ENTRY;
const STAGE_RR_LOCK: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_LOCK;
const STAGE_RR_PARSE: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_PARSE;
const STAGE_RR_BRANCH: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_BRANCH;
const STAGE_RR_CONVERT: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_CONVERT;
const STAGE_RR_ROLLBACK: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_ROLLBACK;
const STAGE_RR_COMMIT: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_COMMIT;
const STAGE_RR_UNLOCK: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_UNLOCK;
const STAGE_RR_COMPLETE: u32 = bindings::RUST_SCHED_RT_SYSCTL_STAGE_RR_COMPLETE;

const FAIL_ADMISSION: u32 = bindings::RUST_SCHED_RT_SYSCTL_FAIL_ADMISSION;
const FAIL_RT_PARSE: u32 = bindings::RUST_SCHED_RT_SYSCTL_FAIL_RT_PARSE;
const FAIL_RT_AFTER_RT: u32 = bindings::RUST_SCHED_RT_SYSCTL_FAIL_RT_AFTER_RT;
const FAIL_RT_AFTER_DL: u32 = bindings::RUST_SCHED_RT_SYSCTL_FAIL_RT_AFTER_DL;
const FAIL_RR_BRANCH: u32 = bindings::RUST_SCHED_RT_SYSCTL_FAIL_RR_BRANCH;
const FAIL_RR_COMMIT: u32 = bindings::RUST_SCHED_RT_SYSCTL_FAIL_RR_COMMIT;

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SCHED_RT_SYSCTL_STAGE_COUNT as usize;

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
static ACTIVE_TABLE: AtomicPtr<CtlTable> = AtomicPtr::new(core::ptr::null_mut());
#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
static LAST_STAGE: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
static LAST_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

fn record(stage: u32, table: *const CtlTable) {
    #[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
    if ACTIVE_TABLE.load(Ordering::Acquire) == table.cast_mut() {
        if let Some(counter) = COUNTS.get(stage as usize) {
            counter.fetch_add(1, Ordering::Relaxed);
            LAST_STAGE.store(stage, Ordering::Relaxed);
        }
    }
    #[cfg(not(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST))]
    {
        let _ = stage;
        let _ = table;
    }
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
fn consume_failure(expected: u32, table: *const CtlTable) -> bool {
    if ACTIVE_TABLE.load(Ordering::Acquire) != table.cast_mut() {
        return false;
    }
    NEXT_FAILURE
        .compare_exchange(expected, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
fn inject_failure(expected: u32, table: *const CtlTable) -> bool {
    if consume_failure(expected, table) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        LAST_FAILURE.store(expected, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST))]
fn inject_failure(_expected: u32, _table: *const CtlTable) -> bool {
    false
}

/// # Safety
///
/// The caller must be inside the original RT callback transaction and pair
/// this acquisition with the retained RT mutex release.
unsafe fn rt_lock() {
    // SAFETY: The retained RT callback mutex is live for the kernel lifetime.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rt_lock() };
}

/// # Safety
///
/// The caller must own the RT callback mutex acquired by ``rt_lock()``.
unsafe fn rt_unlock() {
    // SAFETY: The caller owns the live RT callback mutex.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rt_unlock() };
}

/// # Safety
///
/// The caller must hold the RT callback mutex and scheduler-domain mutex at
/// the original RT snapshot point.
unsafe fn get_rt_period() -> c_int {
    // SAFETY: The original RT locks serialize this persisted scheduler field.
    unsafe { bindings::rust_helper_sched_rt_sysctl_get_rt_period() }
}

/// # Safety
///
/// The caller must hold both RT transaction locks and restore the snapshot
/// only before releasing them.
unsafe fn set_rt_period(value: c_int) {
    // SAFETY: The original RT locks serialize this persisted scheduler field.
    unsafe { bindings::rust_helper_sched_rt_sysctl_set_rt_period(value) };
}

/// # Safety
///
/// The caller must hold the RT callback mutex and scheduler-domain mutex at
/// the original RT snapshot point.
unsafe fn get_rt_runtime() -> c_int {
    // SAFETY: The original RT locks serialize this persisted scheduler field.
    unsafe { bindings::rust_helper_sched_rt_sysctl_get_rt_runtime() }
}

/// # Safety
///
/// The caller must hold both RT transaction locks and restore the snapshot
/// only before releasing them.
unsafe fn set_rt_runtime(value: c_int) {
    // SAFETY: The original RT locks serialize this persisted scheduler field.
    unsafe { bindings::rust_helper_sched_rt_sysctl_set_rt_runtime(value) };
}

/// # Safety
///
/// ``table`` must satisfy the retained proc_handler ABI and point at one of
/// the existing RT sysctl entries. ``buffer``, ``lenp``, and ``ppos`` must
/// satisfy that same ABI.
unsafe fn rt_proc(
    table: *const CtlTable,
    write: c_int,
    buffer: *mut c_void,
    lenp: *mut usize,
    ppos: *mut bindings::loff_t,
) -> c_int {
    // SAFETY: The callback arguments are forwarded unchanged to the retained
    // proc integer/min/max user-copy primitive.
    unsafe {
        bindings::rust_helper_sched_rt_sysctl_proc_dointvec_minmax(table, write, buffer, lenp, ppos)
    }
}

/// # Safety
///
/// The caller must hold both RT transaction locks while the frozen RT
/// validation consumes the newly parsed values.
unsafe fn validate_rt() -> c_int {
    // SAFETY: The retained validator preserves the RT constraints and
    // scheduler configuration contract under both original locks.
    unsafe { bindings::rust_helper_sched_rt_sysctl_validate_rt() }
}

/// # Safety
///
/// The caller must have released every RT and scheduler-domain lock before
/// entering the retained scheduler-domain rebuild.
unsafe fn rebuild_domains() {
    // SAFETY: Both callback locks are released and the retained boundary
    // preserves the CPUSETS-disabled no-op.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rebuild_domains() };
}

/// # Safety
///
/// The caller must be inside the original RR callback transaction and pair
/// this acquisition with the retained RR mutex release.
unsafe fn rr_lock() {
    // SAFETY: The retained RR callback mutex is live for the kernel lifetime.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rr_lock() };
}

/// # Safety
///
/// The caller must own the RR callback mutex acquired by ``rr_lock()``.
unsafe fn rr_unlock() {
    // SAFETY: The caller owns the live RR callback mutex.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rr_unlock() };
}

/// # Safety
///
/// The caller must hold the RR callback mutex while reading the persisted
/// user-facing value.
unsafe fn get_rr_sysctl() -> c_int {
    // SAFETY: The RR callback mutex serializes this table-backed field.
    unsafe { bindings::rust_helper_sched_rt_sysctl_get_rr_sysctl() }
}

/// # Safety
///
/// The caller must hold the RR callback mutex while restoring or normalizing
/// the user-facing value.
unsafe fn set_rr_sysctl(value: c_int) {
    // SAFETY: The RR callback mutex serializes this table-backed field.
    unsafe { bindings::rust_helper_sched_rt_sysctl_set_rr_sysctl(value) };
}

/// # Safety
///
/// The caller must hold the RR callback mutex at the publication point selected
/// by the original conversion/reset transaction.
unsafe fn set_rr_timeslice(value: c_int) {
    // SAFETY: The RR callback mutex serializes this scheduler-class field.
    unsafe { bindings::rust_helper_sched_rt_sysctl_set_rr_timeslice(value) };
}

/// # Safety
///
/// ``table`` must satisfy the retained proc_handler ABI and point at the
/// existing RR sysctl entry. ``buffer``, ``lenp``, and ``ppos`` must satisfy
/// that same ABI.
unsafe fn rr_proc(
    table: *const CtlTable,
    write: c_int,
    buffer: *mut c_void,
    lenp: *mut usize,
    ppos: *mut bindings::loff_t,
) -> c_int {
    // SAFETY: The callback arguments are forwarded unchanged to the retained
    // proc integer user-copy primitive.
    unsafe { bindings::rust_helper_sched_rt_sysctl_proc_dointvec(table, write, buffer, lenp, ppos) }
}

fn rr_msecs_to_jiffies(msecs: c_int) -> c_int {
    // SAFETY: The retained conversion has no pointer inputs and preserves
    // the original HZ-dependent integer conversion.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rr_msecs_to_jiffies(msecs) }
}

fn rr_default_jiffies() -> c_int {
    // SAFETY: The retained constant conversion has no pointer inputs.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rr_default_jiffies() }
}

fn rr_default_msecs() -> c_int {
    // SAFETY: The retained default conversion has no pointer inputs.
    unsafe { bindings::rust_helper_sched_rt_sysctl_rr_default_msecs() }
}

/// Directly defines the scheduler RT period/runtime sysctl callback.
///
/// # Safety
///
/// ``table`` must name the existing RT period/runtime entry and the remaining
/// arguments must satisfy the generic proc_handler ABI. The existing proc
/// layer owns the callback lifetime and user buffer access.
#[export]
unsafe extern "C" fn sched_rt_handler(
    table: *const CtlTable,
    write: c_int,
    buffer: *mut c_void,
    lenp: *mut usize,
    ppos: *mut bindings::loff_t,
) -> c_int {
    record(STAGE_RT_ENTRY, table);
    if inject_failure(FAIL_ADMISSION, table) {
        record(STAGE_RT_ROLLBACK, table);
        return EIO_VALUE;
    }

    // SAFETY: This call begins the original RT callback transaction.
    unsafe { rt_lock() };
    record(STAGE_RT_LOCK, table);
    // SAFETY: The original RT callback acquires the domain lock after its
    // local mutex and keeps it through validation and distribution.
    unsafe { bindings::sched_domains_mutex_lock() };
    record(STAGE_RT_DOMAINS_LOCK, table);

    // SAFETY: Both original RT locks protect the persisted scheduler fields.
    let old_period = unsafe { get_rt_period() };
    // SAFETY: Both original RT locks protect the persisted scheduler fields.
    let old_runtime = unsafe { get_rt_runtime() };
    record(STAGE_RT_SNAPSHOT, table);

    // SAFETY: The existing callback arguments remain valid under the generic
    // proc_handler ABI and both original locks are held.
    let mut ret = unsafe { rt_proc(table, write, buffer, lenp, ppos) };
    record(STAGE_RT_PARSE, table);

    let mut rollback = false;
    if ret == 0 && write != 0 {
        if inject_failure(FAIL_RT_PARSE, table) {
            ret = EIO_VALUE;
            rollback = true;
        }

        if ret == 0 {
            // SAFETY: Both original RT locks remain held after successful
            // parsing and before RT constraint validation.
            ret = unsafe { validate_rt() };
            record(STAGE_RT_VALIDATE_RT, table);
            if ret != 0 {
                rollback = true;
            }
        }

        if ret == 0 && inject_failure(FAIL_RT_AFTER_RT, table) {
            ret = EIO_VALUE;
            rollback = true;
        }

        if ret == 0 {
            // SAFETY: The frozen deadline-bandwidth validator preserves the
            // original RT/domain lock contract.
            ret = unsafe { bindings::sched_dl_global_validate() };
            record(STAGE_RT_VALIDATE_DL, table);
            if ret != 0 {
                rollback = true;
            }
        }

        if ret == 0 && inject_failure(FAIL_RT_AFTER_DL, table) {
            ret = EIO_VALUE;
            rollback = true;
        }

        if ret == 0 {
            // SAFETY: Both validators accepted the parsed values and both
            // original locks still serialize the frozen DL distribution.
            unsafe { bindings::sched_dl_do_global() };
            record(STAGE_RT_COMMIT, table);
        }
    }

    if rollback {
        // SAFETY: Both original RT locks remain held and only the parsed
        // values are being restored to their exact snapshot.
        unsafe { set_rt_period(old_period) };
        // SAFETY: Both original RT locks remain held and only the parsed
        // values are being restored to their exact snapshot.
        unsafe { set_rt_runtime(old_runtime) };
        record(STAGE_RT_ROLLBACK, table);
    }

    // SAFETY: The caller still owns both locks in reverse acquisition order.
    unsafe { bindings::sched_domains_mutex_unlock() };
    record(STAGE_RT_UNLOCK_DOMAINS, table);
    // SAFETY: The caller still owns the RT callback mutex.
    unsafe { rt_unlock() };
    record(STAGE_RT_UNLOCK, table);

    // SAFETY: Both original callback locks are released before rebuilding.
    unsafe { rebuild_domains() };
    record(STAGE_RT_REBUILD, table);
    record(STAGE_RT_COMPLETE, table);
    ret
}

/// Directly defines the scheduler RR timeslice sysctl callback.
///
/// # Safety
///
/// ``table`` must name the existing RR timeslice entry and the remaining
/// arguments must satisfy the generic proc_handler ABI. The existing proc
/// layer owns the callback lifetime and user buffer access.
#[export]
unsafe extern "C" fn sched_rr_handler(
    table: *const CtlTable,
    write: c_int,
    buffer: *mut c_void,
    lenp: *mut usize,
    ppos: *mut bindings::loff_t,
) -> c_int {
    record(STAGE_RR_ENTRY, table);
    if inject_failure(FAIL_ADMISSION, table) {
        record(STAGE_RR_ROLLBACK, table);
        return EIO_VALUE;
    }

    // SAFETY: This call begins the original independent RR transaction.
    unsafe { rr_lock() };
    record(STAGE_RR_LOCK, table);
    // SAFETY: The RR mutex remains held and is used to restore the parsed
    // user-facing field on the Native-only injected rollback paths.
    let old_sysctl = unsafe { get_rr_sysctl() };

    // SAFETY: The existing callback arguments remain valid under the generic
    // proc_handler ABI and the original RR mutex is held.
    let mut ret = unsafe { rr_proc(table, write, buffer, lenp, ppos) };
    record(STAGE_RR_PARSE, table);

    if ret == 0 && write != 0 {
        record(STAGE_RR_BRANCH, table);
        if inject_failure(FAIL_RR_BRANCH, table) {
            // SAFETY: The RR mutex is still held and restores the value
            // changed by the successful proc conversion.
            unsafe { set_rr_sysctl(old_sysctl) };
            record(STAGE_RR_ROLLBACK, table);
            ret = EIO_VALUE;
        }

        if ret == 0 {
            // SAFETY: The RR mutex remains held and serializes the persisted
            // user-facing selector.
            let parsed = unsafe { get_rr_sysctl() };
            let (jiffies, reset_ms) = if parsed <= 0 {
                (rr_default_jiffies(), Some(rr_default_msecs()))
            } else {
                (rr_msecs_to_jiffies(parsed), None)
            };
            record(STAGE_RR_CONVERT, table);

            if inject_failure(FAIL_RR_COMMIT, table) {
                // SAFETY: The RR mutex is still held and restores the value
                // changed by the successful proc conversion before either
                // RR field is published.
                unsafe { set_rr_sysctl(old_sysctl) };
                record(STAGE_RR_ROLLBACK, table);
                ret = EIO_VALUE;
            } else {
                // SAFETY: The RR mutex serializes the internal scheduler-class
                // field and Rust publishes it first.
                unsafe { set_rr_timeslice(jiffies) };
                if let Some(default_ms) = reset_ms {
                    // SAFETY: The non-positive branch normalizes the
                    // user-facing value after publishing the default jiffies.
                    unsafe { set_rr_sysctl(default_ms) };
                }
                record(STAGE_RR_COMMIT, table);
            }
        }
    }

    // SAFETY: The caller still owns the RR callback mutex.
    unsafe { rr_unlock() };
    record(STAGE_RR_UNLOCK, table);
    record(STAGE_RR_COMPLETE, table);
    ret
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_sysctl_test_reset(table: *const CtlTable) {
    ACTIVE_TABLE.store(table.cast_mut(), Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    LAST_STAGE.store(0, Ordering::Relaxed);
    LAST_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_sysctl_test_count(stage: u32) -> u32 {
    COUNTS
        .get(stage as usize)
        .map_or(0, |counter| counter.load(Ordering::Relaxed))
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_sysctl_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_sysctl_test_fail_next(failure: u32) {
    NEXT_FAILURE.store(failure, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_sysctl_test_last_stage() -> u32 {
    LAST_STAGE.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_sysctl_test_should_fail(failure: u32) -> bool {
    consume_failure(failure, ACTIVE_TABLE.load(Ordering::Acquire))
}

#[cfg(CONFIG_SCHED_RT_SYSCTL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_sysctl_test_last_failure() -> u32 {
    LAST_FAILURE.load(Ordering::Relaxed)
}
