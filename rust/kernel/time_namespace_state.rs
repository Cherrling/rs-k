// SPDX-License-Identifier: GPL-2.0

//! Native time namespace lifecycle and offset state.
//!
//! Rust directly defines time namespace conversion, creation, release,
//! reference callbacks, proc access, installation, fork transition, and boot
//! initialization. C retains the randomized layouts, allocation and RCU
//! primitives, namespace references, task and offset locks, clocks, VDSO
//! boundary, capability predicates, display ABI, and complete fallback.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long};
use crate::str::CStrExt as _;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type File = bindings::file;
type NsCommon = bindings::ns_common;
type NsProxy = bindings::nsproxy;
type Nsset = bindings::nsset;
type Offsets = bindings::timens_offsets;
type ProcOffset = bindings::proc_timens_offset;
type SeqFile = bindings::seq_file;
type Task = bindings::task_struct;
type TimeNamespace = bindings::time_namespace;
type Metadata = bindings::time_namespace_state_metadata;
type OffsetView = bindings::time_namespace_state_offsets;
type Timespec64 = bindings::timespec64;
type Ucounts = bindings::ucounts;
type UserNamespace = bindings::user_namespace;

const NSEC_PER_SEC: i64 = bindings::NSEC_PER_SEC as i64;
const NSEC_PER_SEC_LONG: c_long = bindings::NSEC_PER_SEC as c_long;
const KTIME_MAX: i64 = i64::MAX;
const KTIME_SEC_MAX: i64 = KTIME_MAX / NSEC_PER_SEC;
const CLONE_NEWTIME: u64 = bindings::CLONE_NEWTIME as u64;

const CLOCK_MONOTONIC: c_int = bindings::CLOCK_MONOTONIC as c_int;
const CLOCK_BOOTTIME: c_int = bindings::CLOCK_BOOTTIME as c_int;
const CLOCK_BOOTTIME_ALARM: c_int = bindings::CLOCK_BOOTTIME_ALARM as c_int;

const CAP_SYS_ADMIN: c_int = bindings::CAP_SYS_ADMIN as c_int;
const CAP_SYS_TIME: c_int = bindings::CAP_SYS_TIME as c_int;

const EPERM: c_int = -(bindings::EPERM as c_int);
const ESRCH: c_int = -(bindings::ESRCH as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EACCES: c_int = -(bindings::EACCES as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ERANGE: c_int = -(bindings::ERANGE as c_int);
const ENOSPC: c_int = -(bindings::ENOSPC as c_int);
const EUSERS: c_int = -(bindings::EUSERS as c_int);

const ENTRY_DO_TIMENS: usize = 0;
const ENTRY_COPY: usize = 1;
const ENTRY_FREE: usize = 2;
const ENTRY_FORK: usize = 3;
const ENTRY_PROC_SHOW: usize = 4;
const ENTRY_PROC_SET: usize = 5;
const ENTRY_INIT: usize = 6;
const ENTRY_GET: usize = 7;
const ENTRY_GET_CHILDREN: usize = 8;
const ENTRY_PUT: usize = 9;
const ENTRY_INSTALL: usize = 10;
const ENTRY_OWNER: usize = 11;

const STAGE_ENTRY: usize = 0;
const STAGE_PROGRESS: usize = 1;
const STAGE_ROLLBACK: usize = 2;
const STAGE_COMPLETE: usize = 3;
#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
const STAGE_FAILURE: usize = 4;
#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 5;
#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 12;
#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
const STAT_COUNT: usize = ENTRY_COUNT * STAGE_COUNT;

const FAILURE_UCOUNT: u32 = 0;
const FAILURE_ALLOC: u32 = 1;
const FAILURE_VDSO: u32 = 2;
const FAILURE_COMMON: u32 = 3;

#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAT_COUNT] = [const { AtomicU32::new(0) }; STAT_COUNT];
#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[inline(always)]
fn record(_entry: usize, _stage: usize) {
    #[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
    {
        let index = _entry * STAGE_COUNT + _stage;
        if test_active() {
            if let Some(counter) = STAGE_COUNTS.get(index) {
                counter.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[inline(always)]
fn take_failure(_entry: usize, _failure: u32) -> bool {
    #[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
    {
        if test_active() {
            let armed = NEXT_FAILURE.compare_exchange(
                _failure,
                u32::MAX,
                Ordering::AcqRel,
                Ordering::Relaxed,
            );
            if armed.is_ok() {
                FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
                record(_entry, STAGE_FAILURE);
                return true;
            }
        }
        false
    }
    #[cfg(not(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
fn test_active() -> bool {
    // SAFETY: This test-only helper observes the task-owned fixture context.
    unsafe { bindings::time_namespace_state_test_active() }
}

/// Reads immutable metadata from the randomized time namespace layout.
///
/// # Safety
///
/// `ns` is live, or an active KUnit fixture supplies its state through the
/// retained helper.
unsafe fn metadata(ns: *const TimeNamespace) -> Metadata {
    let mut output = MaybeUninit::<Metadata>::uninit();
    // SAFETY: The helper initializes both immutable fields.
    unsafe {
        bindings::rust_helper_time_namespace_state_metadata(ns, output.as_mut_ptr());
    }
    // SAFETY: The helper initialized the complete value.
    unsafe { output.assume_init() }
}

/// Reads the two offset fields under their retained lock or caller lifetime.
///
/// # Safety
///
/// `ns` is live, and the caller follows the retained lock rule for offsets.
unsafe fn offsets(ns: *const TimeNamespace) -> OffsetView {
    let mut output = MaybeUninit::<OffsetView>::uninit();
    // SAFETY: The helper initializes both offset fields.
    unsafe {
        bindings::rust_helper_time_namespace_state_offsets(ns, output.as_mut_ptr());
    }
    // SAFETY: The helper initialized the complete value.
    unsafe { output.assume_init() }
}

/// Reads the offset-freeze flag under its retained lock or stable lifetime.
///
/// # Safety
///
/// `ns` is live, and the caller follows the retained lock rule for freezing.
unsafe fn frozen(ns: *const TimeNamespace) -> bool {
    // SAFETY: The helper reads the selected live flag.
    unsafe { bindings::rust_helper_time_namespace_state_frozen(ns) }
}

/// Transfers a live user namespace reference into the namespace field.
///
/// # Safety
///
/// `ns` must be exclusively owned by the current construction or replacement
/// transaction, and `user_ns` must carry the reference being installed.
unsafe fn set_user_ns(ns: *mut TimeNamespace, user_ns: *mut UserNamespace) {
    // SAFETY: The caller is constructing or replacing a live namespace field.
    unsafe {
        bindings::rust_helper_time_namespace_state_set_user_ns(ns, user_ns);
    }
}

/// Transfers a live ucount reference into the namespace field.
///
/// # Safety
///
/// `ns` must be exclusively owned by the current construction transaction,
/// and `ucounts` must carry the reference being installed.
unsafe fn set_ucounts(ns: *mut TimeNamespace, ucounts: *mut Ucounts) {
    // SAFETY: The caller owns the namespace construction transaction.
    unsafe {
        bindings::rust_helper_time_namespace_state_set_ucounts(ns, ucounts);
    }
}

/// Writes the monotonic offset while the namespace offset state is protected.
///
/// # Safety
///
/// `ns` must be live and either unpublished or protected by
/// `timens_offset_lock`.
unsafe fn set_monotonic(ns: *mut TimeNamespace, offset: &Timespec64) {
    // SAFETY: The helper copies one live timespec into the randomized layout.
    unsafe {
        bindings::rust_helper_time_namespace_state_set_monotonic(ns, offset);
    }
}

/// Writes the boottime offset while the namespace offset state is protected.
///
/// # Safety
///
/// `ns` must be live and either unpublished or protected by
/// `timens_offset_lock`.
unsafe fn set_boottime(ns: *mut TimeNamespace, offset: &Timespec64) {
    // SAFETY: The helper copies one live timespec into the randomized layout.
    unsafe {
        bindings::rust_helper_time_namespace_state_set_boottime(ns, offset);
    }
}

/// Writes the offset-freeze state during an owned namespace transition.
///
/// # Safety
///
/// `ns` must be live and either unpublished or exclusively changed by the
/// current install or copy transaction.
unsafe fn set_frozen(ns: *mut TimeNamespace, frozen: bool) {
    // SAFETY: The caller owns the selected namespace state transition.
    unsafe {
        bindings::rust_helper_time_namespace_state_set_frozen(ns, frozen);
    }
}

/// Recovers a live time namespace from its embedded common header.
///
/// # Safety
///
/// `ns` must point to the `ns_common` member embedded in a live
/// `time_namespace`.
unsafe fn time_ns_from_common(ns: *mut NsCommon) -> *mut TimeNamespace {
    // SAFETY: The caller transfers a live time-namespace common header.
    unsafe { bindings::rust_helper_time_namespace_state_from_common(ns) }
}

/// Encodes a kernel errno using the kernel error-pointer convention.
///
/// # Safety
///
/// `error` must be a negative kernel errno within the range accepted by
/// `ERR_PTR`; the result is only compared as an error pointer, never
/// dereferenced as a namespace.
unsafe fn document_pointer_error(error: c_int) -> *mut TimeNamespace {
    // SAFETY: The helper encodes one negative kernel error into the pointer.
    unsafe { bindings::rust_helper_time_namespace_state_err_ptr(error as c_long) }
}

fn normalized_add(left: Timespec64, right: Timespec64) -> Timespec64 {
    let mut seconds = left.tv_sec.wrapping_add(right.tv_sec);
    let mut nanoseconds = left.tv_nsec.wrapping_add(right.tv_nsec);

    if nanoseconds >= NSEC_PER_SEC_LONG {
        seconds = seconds.wrapping_add(1);
        nanoseconds = nanoseconds.wrapping_sub(NSEC_PER_SEC_LONG);
    } else if nanoseconds < 0 {
        seconds = seconds.wrapping_sub(1);
        nanoseconds = nanoseconds.wrapping_add(NSEC_PER_SEC_LONG);
    }

    Timespec64 {
        tv_sec: seconds,
        tv_nsec: nanoseconds,
    }
}

/// Runs the final release sequence for an unreferenced namespace.
///
/// # Safety
///
/// `ns` must be live, unpublished, and lack any outstanding reference; the
/// caller must own the final release sequence.
unsafe fn free_namespace(ns: *mut TimeNamespace) {
    // SAFETY: The caller owns the final release of this live namespace.
    let state = unsafe { metadata(ns) };

    // SAFETY: These helpers execute the retained release sequence for one
    // unreferenced namespace. The final operation schedules RCU retirement.
    unsafe {
        bindings::rust_helper_time_namespace_state_tree_remove(ns);
        bindings::rust_helper_time_namespace_state_dec_ucount(state.ucounts);
        bindings::rust_helper_time_namespace_state_put_user_ns(state.user_ns);
        bindings::rust_helper_time_namespace_state_common_free(ns);
        bindings::rust_helper_time_namespace_state_vdso_free(ns);
        bindings::rust_helper_time_namespace_state_free_rcu(ns);
    }
}

/// Drops one ordinary reference and performs final release when it was last.
///
/// # Safety
///
/// `ns` must be live and the caller must own one ordinary reference to it.
unsafe fn put_reference(ns: *mut TimeNamespace) {
    // SAFETY: The caller owns one ordinary reference to the live namespace.
    let final_reference = unsafe { bindings::rust_helper_time_namespace_state_ref_put(ns) };
    if final_reference {
        // SAFETY: The reference drop proved that no ordinary reference remains.
        unsafe { free_namespace(ns) };
    }
}

/// Releases the namespace reference carried by an embedded common header.
///
/// # Safety
///
/// `common` must be embedded in a live time namespace and carry exactly one
/// reference owned by the caller.
unsafe fn leave_common(common: *mut NsCommon) {
    // SAFETY: The caller transfers one live embedded common header.
    let ns = unsafe { time_ns_from_common(common) };
    // SAFETY: The common header carries the reference being dropped.
    unsafe { put_reference(ns) };
}

/// Writes the current value of a supported realtime-offset clock.
///
/// # Safety
///
/// `value` must be writable for one `Timespec64`, and `clockid` must be
/// `CLOCK_MONOTONIC` or `CLOCK_BOOTTIME`.
unsafe fn current_clock(clockid: c_int, value: *mut Timespec64) {
    match clockid {
        CLOCK_MONOTONIC => {
            // SAFETY: The helper writes the current monotonic timestamp.
            unsafe { bindings::rust_helper_time_namespace_state_monotonic_now(value) };
        }
        CLOCK_BOOTTIME => {
            // SAFETY: The helper writes the current boottime timestamp.
            unsafe { bindings::rust_helper_time_namespace_state_boottime_now(value) };
        }
        _ => {}
    }
}

/// Displays one offset through the retained C format helper.
///
/// # Safety
///
/// `m` must be a live `seq_file`, `clock` must be a valid NUL-terminated C
/// string, and `ts` must remain live for the complete call.
unsafe fn display_offset(m: *mut SeqFile, clock: *const c_char, ts: &Timespec64) {
    // SAFETY: The helper performs the retained C varargs display operation.
    unsafe { bindings::rust_helper_time_namespace_state_seq_offset(m, clock, ts) };
}

/// Converts a namespace realtime deadline to host time.
///
/// # Safety
///
/// `offsets` must point to a live namespace offset projection for the full
/// call.
#[export]
unsafe extern "C" fn do_timens_ktime_to_host(
    clockid: c_int,
    mut tim: i64,
    offsets: *mut Offsets,
) -> i64 {
    record(ENTRY_DO_TIMENS, STAGE_ENTRY);

    let offset = match clockid {
        CLOCK_MONOTONIC => {
            // SAFETY: The caller supplies a live offset projection.
            let offset = unsafe { &(*offsets).monotonic };
            // SAFETY: The helper preserves the kernel timespec conversion.
            unsafe { bindings::rust_helper_time_namespace_state_timespec_to_ktime(offset) }
        }
        CLOCK_BOOTTIME | CLOCK_BOOTTIME_ALARM => {
            // SAFETY: The caller supplies a live offset projection.
            let offset = unsafe { &(*offsets).boottime };
            // SAFETY: The helper preserves the kernel timespec conversion.
            unsafe { bindings::rust_helper_time_namespace_state_timespec_to_ktime(offset) }
        }
        _ => {
            record(ENTRY_DO_TIMENS, STAGE_COMPLETE);
            return tim;
        }
    };

    if tim < offset {
        tim = 0;
    } else {
        tim = tim.wrapping_sub(offset);
        if tim < 0 {
            tim = KTIME_MAX;
        }
    }

    record(ENTRY_DO_TIMENS, STAGE_PROGRESS);
    record(ENTRY_DO_TIMENS, STAGE_COMPLETE);
    tim
}

/// Copies or creates the child time namespace.
///
/// # Safety
///
/// `user_ns` and `old_ns` must remain live for the transaction, and the
/// caller must honor the returned reference or error pointer.
#[export]
unsafe extern "C" fn copy_time_ns(
    flags: u64,
    user_ns: *mut UserNamespace,
    old_ns: *mut TimeNamespace,
) -> *mut TimeNamespace {
    record(ENTRY_COPY, STAGE_ENTRY);

    if flags & CLONE_NEWTIME == 0 {
        // SAFETY: The caller owns the returned shared reference.
        unsafe { bindings::rust_helper_time_namespace_state_ref_inc(old_ns) };
        record(ENTRY_COPY, STAGE_COMPLETE);
        return old_ns;
    }

    if take_failure(ENTRY_COPY, FAILURE_UCOUNT) {
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(ENOSPC) };
    }

    // SAFETY: The caller supplies the owning user namespace.
    let ucounts = unsafe { bindings::rust_helper_time_namespace_state_inc_ucount(user_ns) };
    if ucounts.is_null() {
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(ENOSPC) };
    }

    if take_failure(ENTRY_COPY, FAILURE_ALLOC) {
        // SAFETY: Creation acquired exactly one ucount reference.
        unsafe {
            bindings::rust_helper_time_namespace_state_dec_ucount(ucounts);
        }
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(ENOMEM) };
    }

    // SAFETY: The helper allocates one unpublished time namespace.
    let ns = unsafe { bindings::rust_helper_time_namespace_state_alloc() };
    if ns.is_null() {
        // SAFETY: Creation acquired exactly one ucount reference.
        unsafe {
            bindings::rust_helper_time_namespace_state_dec_ucount(ucounts);
        }
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(ENOMEM) };
    }

    if take_failure(ENTRY_COPY, FAILURE_VDSO) {
        // SAFETY: The namespace has not been published.
        unsafe {
            bindings::rust_helper_time_namespace_state_free(ns);
            bindings::rust_helper_time_namespace_state_dec_ucount(ucounts);
        }
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(ENOMEM) };
    }

    // SAFETY: The allocation has not been published.
    let vdso_result = unsafe { bindings::rust_helper_time_namespace_state_vdso_alloc(ns) };
    if vdso_result != 0 {
        // SAFETY: Only the allocation and ucount reference are owned here.
        unsafe {
            bindings::rust_helper_time_namespace_state_free(ns);
            bindings::rust_helper_time_namespace_state_dec_ucount(ucounts);
        }
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(vdso_result) };
    }

    if take_failure(ENTRY_COPY, FAILURE_COMMON) {
        // SAFETY: The VVAR page, allocation, and ucount reference are owned.
        unsafe {
            bindings::rust_helper_time_namespace_state_vdso_free(ns);
            bindings::rust_helper_time_namespace_state_free(ns);
            bindings::rust_helper_time_namespace_state_dec_ucount(ucounts);
        }
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(ENOMEM) };
    }

    // SAFETY: The namespace is initialized and unpublished.
    let common_result = unsafe { bindings::rust_helper_time_namespace_state_common_init(ns) };
    if common_result != 0 {
        // SAFETY: Unwind only the stages completed before common init.
        unsafe {
            bindings::rust_helper_time_namespace_state_vdso_free(ns);
            bindings::rust_helper_time_namespace_state_free(ns);
            bindings::rust_helper_time_namespace_state_dec_ucount(ucounts);
        }
        record(ENTRY_COPY, STAGE_ROLLBACK);
        record(ENTRY_COPY, STAGE_COMPLETE);
        // SAFETY: A negative kernel errno is encoded as an error pointer.
        return unsafe { document_pointer_error(common_result) };
    }

    // SAFETY: The caller supplies the live namespace owner.
    let owner = unsafe { bindings::rust_helper_time_namespace_state_get_user_ns(user_ns) };
    // SAFETY: The old namespace remains live during the copy.
    let old = unsafe { offsets(old_ns) };
    // SAFETY: The new namespace is initialized and private.
    unsafe {
        set_ucounts(ns, ucounts);
        set_user_ns(ns, owner);
        set_monotonic(ns, &old.monotonic);
        set_boottime(ns, &old.boottime);
        set_frozen(ns, false);
        bindings::rust_helper_time_namespace_state_tree_add(ns);
    }

    record(ENTRY_COPY, STAGE_PROGRESS);
    record(ENTRY_COPY, STAGE_COMPLETE);
    ns
}

/// Releases one final time namespace reference.
///
/// # Safety
///
/// `ns` must be unreferenced, unpublished, and owned by the caller.
#[export]
unsafe extern "C" fn free_time_ns(ns: *mut TimeNamespace) {
    record(ENTRY_FREE, STAGE_ENTRY);
    // SAFETY: The caller owns the final live and unreferenced namespace.
    unsafe { free_namespace(ns) };
    record(ENTRY_FREE, STAGE_PROGRESS);
    record(ENTRY_FREE, STAGE_COMPLETE);
}

/// Applies a pending child time namespace to a forked task.
///
/// # Safety
///
/// The proxy fields must be live, and the child reference supplied by
/// `copy_time_ns()` must already belong to the caller.
#[export]
unsafe extern "C" fn timens_on_fork(nsproxy: *mut NsProxy, task: *mut Task) {
    record(ENTRY_FORK, STAGE_ENTRY);
    // SAFETY: The caller owns a live nsproxy and task across the transition.
    let child = unsafe { bindings::rust_helper_time_namespace_state_nsproxy_children(nsproxy) };
    // SAFETY: The caller owns a live nsproxy and task across the transition.
    let current = unsafe { bindings::rust_helper_time_namespace_state_nsproxy_current(nsproxy) };

    if current == child {
        record(ENTRY_FORK, STAGE_COMPLETE);
        return;
    }

    // SAFETY: Applying the child reference to the current field transfers one
    // additional ordinary reference.
    unsafe {
        bindings::rust_helper_time_namespace_state_ref_inc(child);
        put_reference(current);
        bindings::rust_helper_time_namespace_state_set_nsproxy_current(nsproxy, child);
        bindings::rust_helper_time_namespace_state_timens_commit(task, child);
    }

    record(ENTRY_FORK, STAGE_PROGRESS);
    record(ENTRY_FORK, STAGE_COMPLETE);
}

/// Displays a task's pending monotonic and boottime offsets.
///
/// # Safety
///
/// `task` and `m` must be live, and any referenced entry must be held through
/// its documented proc callback lifetime.
#[export]
unsafe extern "C" fn proc_timens_show_offsets(task: *mut Task, m: *mut SeqFile) {
    record(ENTRY_PROC_SHOW, STAGE_ENTRY);
    // SAFETY: The task remains live for the complete callback.
    let common = unsafe {
        bindings::rust_helper_time_namespace_state_task_lock(task);
        let proxy = bindings::rust_helper_time_namespace_state_task_nsproxy(task);
        let ns = if proxy.is_null() {
            ptr::null_mut()
        } else {
            bindings::rust_helper_time_namespace_state_nsproxy_children(proxy)
        };
        if !ns.is_null() {
            bindings::rust_helper_time_namespace_state_ref_inc(ns);
        }
        bindings::rust_helper_time_namespace_state_task_unlock(task);
        if ns.is_null() {
            ptr::null_mut()
        } else {
            bindings::rust_helper_time_namespace_state_common(ns)
        }
    };
    if common.is_null() {
        record(ENTRY_PROC_SHOW, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The acquired reference keeps the namespace live.
    let ns = unsafe { time_ns_from_common(common) };
    // SAFETY: The acquired reference preserves the namespace's offset fields.
    let state = unsafe { offsets(ns) };
    // SAFETY: The retained helper owns the exact varargs format.
    unsafe {
        display_offset(m, c"monotonic".as_char_ptr(), &state.monotonic);
        display_offset(m, c"boottime".as_char_ptr(), &state.boottime);
        leave_common(common);
    }

    record(ENTRY_PROC_SHOW, STAGE_PROGRESS);
    record(ENTRY_PROC_SHOW, STAGE_COMPLETE);
}

/// Validates and applies new offsets to a task's pending time namespace.
///
/// # Safety
///
/// `file`, `task`, and `offsets` must be live; `offsets` must contain
/// `noffsets` writable records when that count is positive.
#[export]
unsafe extern "C" fn proc_timens_set_offset(
    file: *mut File,
    task: *mut Task,
    offsets: *mut ProcOffset,
    noffsets: c_int,
) -> c_int {
    record(ENTRY_PROC_SET, STAGE_ENTRY);

    // SAFETY: The proc caller supplies a live task.
    let common = unsafe {
        bindings::rust_helper_time_namespace_state_task_lock(task);
        let proxy = bindings::rust_helper_time_namespace_state_task_nsproxy(task);
        let ns = if proxy.is_null() {
            ptr::null_mut()
        } else {
            bindings::rust_helper_time_namespace_state_nsproxy_children(proxy)
        };
        if !ns.is_null() {
            bindings::rust_helper_time_namespace_state_ref_inc(ns);
        }
        bindings::rust_helper_time_namespace_state_task_unlock(task);
        if ns.is_null() {
            ptr::null_mut()
        } else {
            bindings::rust_helper_time_namespace_state_common(ns)
        }
    };
    if common.is_null() {
        record(ENTRY_PROC_SET, STAGE_COMPLETE);
        return ESRCH;
    }

    // SAFETY: The acquired reference keeps the namespace live.
    let ns = unsafe { time_ns_from_common(common) };
    // SAFETY: The namespace metadata is immutable for its live lifetime.
    let state = unsafe { metadata(ns) };
    // SAFETY: The caller supplies the opened proc file.
    let capable = unsafe {
        bindings::rust_helper_time_namespace_state_file_ns_capable(
            file,
            state.user_ns,
            CAP_SYS_TIME,
        )
    };
    if !capable {
        // SAFETY: Release the reference acquired by this callback.
        unsafe { leave_common(common) };
        record(ENTRY_PROC_SET, STAGE_COMPLETE);
        return EPERM;
    }

    let mut index = 0;
    while index < noffsets {
        // SAFETY: The caller guarantees this element is live and readable.
        let candidate = unsafe { &*offsets.add(index as usize) };
        let mut current = Timespec64::default();

        match candidate.clockid {
            CLOCK_MONOTONIC | CLOCK_BOOTTIME => {
                // SAFETY: The helper writes one current-clock snapshot.
                unsafe { current_clock(candidate.clockid, &mut current) };
            }
            _ => {
                // SAFETY: Release the reference acquired by this callback.
                unsafe { leave_common(common) };
                record(ENTRY_PROC_SET, STAGE_COMPLETE);
                return EINVAL;
            }
        }

        if candidate.val.tv_sec > KTIME_SEC_MAX || candidate.val.tv_sec < -KTIME_SEC_MAX {
            // SAFETY: Release the reference acquired by this callback.
            unsafe { leave_common(common) };
            record(ENTRY_PROC_SET, STAGE_COMPLETE);
            return ERANGE;
        }

        if candidate.val.tv_nsec < 0 || candidate.val.tv_nsec >= NSEC_PER_SEC_LONG {
            // SAFETY: Release the reference acquired by this callback.
            unsafe { leave_common(common) };
            record(ENTRY_PROC_SET, STAGE_COMPLETE);
            return EINVAL;
        }

        let result = normalized_add(current, candidate.val);
        if result.tv_sec < 0 || result.tv_sec > KTIME_SEC_MAX / 2 {
            // SAFETY: Release the reference acquired by this callback.
            unsafe { leave_common(common) };
            record(ENTRY_PROC_SET, STAGE_COMPLETE);
            return ERANGE;
        }

        index += 1;
    }

    // SAFETY: The retained helpers bracket the offset publication sequence.
    unsafe {
        bindings::rust_helper_time_namespace_state_mutex_lock();
    }
    // SAFETY: The offset mutex protects the freeze state.
    if unsafe { frozen(ns) } {
        // SAFETY: Unlock and release the callback-owned namespace reference.
        unsafe {
            bindings::rust_helper_time_namespace_state_mutex_unlock();
            leave_common(common);
        }
        record(ENTRY_PROC_SET, STAGE_COMPLETE);
        return EACCES;
    }

    index = 0;
    while index < noffsets {
        // SAFETY: Every element was validated before taking the mutex.
        let candidate = unsafe { &*offsets.add(index as usize) };
        // SAFETY: The mutex protects the randomized offset fields.
        unsafe {
            match candidate.clockid {
                CLOCK_MONOTONIC => set_monotonic(ns, &candidate.val),
                CLOCK_BOOTTIME => set_boottime(ns, &candidate.val),
                _ => unreachable!(),
            }
        }
        index += 1;
    }

    // SAFETY: Publication completed without a failure path after the mutex.
    unsafe {
        bindings::rust_helper_time_namespace_state_mutex_unlock();
        leave_common(common);
    }
    record(ENTRY_PROC_SET, STAGE_PROGRESS);
    record(ENTRY_PROC_SET, STAGE_COMPLETE);
    0
}

/// Initializes the boot time namespace tree.
///
/// # Safety
///
/// This runs once during single-threaded boot initialization.
#[export]
#[link_section = ".init.text"]
unsafe extern "C" fn time_ns_init() {
    record(ENTRY_INIT, STAGE_ENTRY);
    let ns = ptr::addr_of_mut!(bindings::init_time_ns);
    // SAFETY: No namespace can be published before initialization completes.
    unsafe {
        bindings::rust_helper_time_namespace_state_tree_add(ns);
    }
    record(ENTRY_INIT, STAGE_COMPLETE);
}

/// Returns and references a task's current time namespace.
///
/// # Safety
///
/// `task` must remain live during the callback. The returned header owns one
/// ordinary reference transferred to the caller.
#[export]
unsafe extern "C" fn timens_get(task: *mut Task) -> *mut NsCommon {
    record(ENTRY_GET, STAGE_ENTRY);
    // SAFETY: The retained helpers preserve the task-lock lifetime.
    let common = unsafe {
        bindings::rust_helper_time_namespace_state_task_lock(task);
        let proxy = bindings::rust_helper_time_namespace_state_task_nsproxy(task);
        let result = if proxy.is_null() {
            ptr::null_mut()
        } else {
            let ns = bindings::rust_helper_time_namespace_state_nsproxy_current(proxy);
            bindings::rust_helper_time_namespace_state_ref_inc(ns);
            bindings::rust_helper_time_namespace_state_common(ns)
        };
        bindings::rust_helper_time_namespace_state_task_unlock(task);
        result
    };
    record(ENTRY_GET, STAGE_COMPLETE);
    common
}

/// Returns and references a task's pending child time namespace.
///
/// # Safety
///
/// `task` must remain live during the callback. The returned header owns one
/// ordinary reference transferred to the caller.
#[export]
unsafe extern "C" fn timens_for_children_get(task: *mut Task) -> *mut NsCommon {
    record(ENTRY_GET_CHILDREN, STAGE_ENTRY);
    // SAFETY: The retained helpers preserve the task-lock lifetime.
    let common = unsafe {
        bindings::rust_helper_time_namespace_state_task_lock(task);
        let proxy = bindings::rust_helper_time_namespace_state_task_nsproxy(task);
        let result = if proxy.is_null() {
            ptr::null_mut()
        } else {
            let ns = bindings::rust_helper_time_namespace_state_nsproxy_children(proxy);
            bindings::rust_helper_time_namespace_state_ref_inc(ns);
            bindings::rust_helper_time_namespace_state_common(ns)
        };
        bindings::rust_helper_time_namespace_state_task_unlock(task);
        result
    };
    record(ENTRY_GET_CHILDREN, STAGE_COMPLETE);
    common
}

/// Releases one time namespace proc-operation reference.
///
/// # Safety
///
/// `common` must be the embedded header of a live time namespace with one
/// callback-owned reference.
#[export]
unsafe extern "C" fn timens_put(common: *mut NsCommon) {
    record(ENTRY_PUT, STAGE_ENTRY);
    // SAFETY: The callback transfers one ordinary namespace reference.
    unsafe { leave_common(common) };
    record(ENTRY_PUT, STAGE_COMPLETE);
}

/// Installs one validated time namespace into the current namespace set.
///
/// # Safety
///
/// `nsset` and `new` must be live during installation, and the caller retains
/// its reference to `new`.
#[export]
unsafe extern "C" fn timens_install(nsset: *mut Nsset, new: *mut NsCommon) -> c_int {
    record(ENTRY_INSTALL, STAGE_ENTRY);
    // SAFETY: The nsset and input namespace remain live for validation.
    let ns = unsafe { time_ns_from_common(new) };
    // SAFETY: The namespace metadata is immutable for its live lifetime.
    let state = unsafe { metadata(ns) };

    // SAFETY: These helpers perform the retained admission predicates.
    if !unsafe { bindings::rust_helper_time_namespace_state_current_single_threaded() } {
        record(ENTRY_INSTALL, STAGE_COMPLETE);
        return EUSERS;
    }

    // SAFETY: The nsset credential and namespace owner are live.
    let cred_owner =
        unsafe { bindings::rust_helper_time_namespace_state_nsset_cred_user_ns(nsset) };
    // SAFETY: The credential and namespace owner remain live for this check.
    let owner_capable = unsafe {
        bindings::rust_helper_time_namespace_state_ns_capable(state.user_ns, CAP_SYS_ADMIN)
    };
    // SAFETY: The credential and namespace owner remain live for this check.
    let cred_capable =
        unsafe { bindings::rust_helper_time_namespace_state_ns_capable(cred_owner, CAP_SYS_ADMIN) };
    if !owner_capable || !cred_capable {
        record(ENTRY_INSTALL, STAGE_COMPLETE);
        return EPERM;
    }

    // SAFETY: The parsed proxy is live for publication transaction.
    let proxy = unsafe { bindings::rust_helper_time_namespace_state_nsset_nsproxy(nsset) };
    // SAFETY: Acquire both replacement references before releasing either old
    // proxy field, preserving every namespace lifetime on success.
    unsafe {
        bindings::rust_helper_time_namespace_state_ref_inc(ns);
        let old = bindings::rust_helper_time_namespace_state_nsproxy_current(proxy);
        put_reference(old);
        bindings::rust_helper_time_namespace_state_set_nsproxy_current(proxy, ns);

        bindings::rust_helper_time_namespace_state_ref_inc(ns);
        let old = bindings::rust_helper_time_namespace_state_nsproxy_children(proxy);
        put_reference(old);
        bindings::rust_helper_time_namespace_state_set_nsproxy_children(proxy, ns);
    }

    record(ENTRY_INSTALL, STAGE_PROGRESS);
    record(ENTRY_INSTALL, STAGE_COMPLETE);
    0
}

/// Returns the namespace owner's user namespace.
///
/// # Safety
///
/// `common` must be the embedded header of a live time namespace.
#[export]
unsafe extern "C" fn timens_owner(common: *mut NsCommon) -> *mut UserNamespace {
    record(ENTRY_OWNER, STAGE_ENTRY);
    // SAFETY: The operation callback receives a live embedded header.
    let ns = unsafe { time_ns_from_common(common) };
    // SAFETY: The namespace metadata is immutable for its live lifetime.
    let owner = unsafe { metadata(ns).user_ns };
    record(ENTRY_OWNER, STAGE_COMPLETE);
    owner
}

#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
/// Resets the serialized KUnit observation and failure controls.
///
/// # Safety
///
/// The caller must own the active fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_time_namespace_state_test_reset() {
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
/// Arms one future Rust failure point.
///
/// # Safety
///
/// The caller must own the active fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_time_namespace_state_test_fail_next(failure: c_uint) {
    NEXT_FAILURE.store(failure, Ordering::Relaxed);
}

#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
/// Returns how many armed failures were consumed.
///
/// # Safety
///
/// The caller must observe one consistent fixture transaction.
#[export]
unsafe extern "C" fn rust_time_namespace_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIME_NAMESPACE_STATE_KUNIT_TEST)]
/// Returns one entry-stage observation.
///
/// # Safety
///
/// The caller must pass an index within the documented fixed array.
#[export]
unsafe extern "C" fn rust_time_namespace_state_test_count(entry: c_uint, stage: c_uint) -> c_uint {
    let index = (entry as usize)
        .saturating_mul(STAGE_COUNT)
        .saturating_add(stage as usize);
    STAGE_COUNTS
        .get(index)
        .map_or(0, |counter| counter.load(Ordering::Relaxed))
}
