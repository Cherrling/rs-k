// SPDX-License-Identifier: GPL-2.0-only

//! Native fsnotify group lifecycle and teardown state.
//!
//! Rust directly defines group allocation, queue shutdown, destruction,
//! reference acquisition and release, and fasync setup. Rust owns GFP
//! selection, allocation admission and rollback, initialization order,
//! reference and final-destroy decisions, shutdown publication, mark and
//! user-wait ordering, event flushing, overflow dispatch, and fasync error
//! conversion. C retains group, operation, event, file, lock, list, waitqueue,
//! reference, memcg, and fasync layouts plus their primitive operations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint};
use macros::export;

#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Event = bindings::fsnotify_event;
type File = bindings::file;
type Group = bindings::fsnotify_group;
type Gfp = bindings::gfp_t;
type Ops = bindings::fsnotify_ops;

const FSNOTIFY_GROUP_USER: c_int = bindings::FSNOTIFY_GROUP_USER as c_int;
const GFP_KERNEL: Gfp = bindings::GFP_KERNEL;
const GFP_KERNEL_ACCOUNT: Gfp = bindings::GFP_KERNEL_ACCOUNT;
const UINT_MAX: c_uint = u32::MAX;

const STAGE_ENTRY: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_STAGE_COMPLETE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Alloc = bindings::RUST_FSNOTIFY_GROUP_TEST_ENTRY_ALLOC,
    StopQueueing = bindings::RUST_FSNOTIFY_GROUP_TEST_ENTRY_STOP_QUEUEING,
    Destroy = bindings::RUST_FSNOTIFY_GROUP_TEST_ENTRY_DESTROY,
    Get = bindings::RUST_FSNOTIFY_GROUP_TEST_ENTRY_GET,
    Put = bindings::RUST_FSNOTIFY_GROUP_TEST_ENTRY_PUT,
    Fasync = bindings::RUST_FSNOTIFY_GROUP_TEST_ENTRY_FASYNC,
}

const TRACE_GFP_SELECTED: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_GFP_SELECTED;
const TRACE_ALLOC: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_ALLOC;
const TRACE_REFCOUNT_SET: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_REFCOUNT_SET;
const TRACE_USER_WAITS_RESET: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_USER_WAITS_RESET;
const TRACE_NOTIFICATION_LOCK_INIT: u32 =
    bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_LOCK_INIT;
const TRACE_NOTIFICATION_LIST_INIT: u32 =
    bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_LIST_INIT;
const TRACE_NOTIFICATION_WAITQ_INIT: u32 =
    bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_NOTIFICATION_WAITQ_INIT;
const TRACE_MAX_EVENTS_SET: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_MAX_EVENTS_SET;
const TRACE_MARK_MUTEX_INIT: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_MARK_MUTEX_INIT;
const TRACE_MARKS_LIST_INIT: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_MARKS_LIST_INIT;
const TRACE_OPS_SET: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_OPS_SET;
const TRACE_FLAGS_SET: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_FLAGS_SET;
const TRACE_STOP_LOCK: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_LOCK;
const TRACE_STOP_SHUTDOWN: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_SHUTDOWN;
const TRACE_STOP_UNLOCK: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_STOP_UNLOCK;
const TRACE_GET_INCREMENT: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_GET_INCREMENT;
const TRACE_PUT_DECREMENT: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_PUT_DECREMENT;
const TRACE_PUT_FINAL: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_PUT_FINAL;
const TRACE_FREE_GROUP_PRIV: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_FREE_GROUP_PRIV;
const TRACE_MEMCG_PUT: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_MEMCG_PUT;
const TRACE_MUTEX_DESTROY: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_MUTEX_DESTROY;
const TRACE_GROUP_FREE: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_GROUP_FREE;
const TRACE_DESTROY_STOP: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_STOP;
const TRACE_DESTROY_CLEAR_MARKS: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_CLEAR_MARKS;
const TRACE_DESTROY_WAIT_USER_WAITS: u32 =
    bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_WAIT_USER_WAITS;
const TRACE_DESTROY_WAIT_MARKS: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_WAIT_MARKS;
const TRACE_DESTROY_FLUSH: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_FLUSH;
const TRACE_DESTROY_OVERFLOW_CHECK: u32 =
    bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_OVERFLOW_CHECK;
const TRACE_DESTROY_FREE_OVERFLOW: u32 =
    bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_FREE_OVERFLOW;
const TRACE_DESTROY_PUT: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_DESTROY_PUT;
const TRACE_FASYNC_GROUP: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_GROUP;
const TRACE_FASYNC_HELPER: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_HELPER;
const TRACE_FASYNC_RESULT: u32 = bindings::RUST_FSNOTIFY_GROUP_TEST_TRACE_FASYNC_RESULT;

const EIO: c_int = -(bindings::EIO as c_int);

#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_FSNOTIFY_GROUP_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_FSNOTIFY_GROUP_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 256;
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
static LAST_GFP: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: Reading the current task address is valid in task context.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
fn trace(code: u32) {
    if !capture_matches() {
        return;
    }
    let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
    if index < TRACE_LIMIT {
        TRACE_LOG[index].store(code, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST))]
fn trace(_code: u32) {}

#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !capture_matches()
        || FAIL_TASK.load(Ordering::Relaxed) != current_task_address()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry as u32
    {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: u32) -> bool {
    false
}

fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

fn remember_gfp(_gfp: Gfp) {
    #[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
    LAST_GFP.store(_gfp, Ordering::Relaxed);
}

fn allocation_error() -> *mut Group {
    // SAFETY: Constructing an ERR_PTR value does not dereference memory.
    unsafe { bindings::ERR_PTR(-(bindings::ENOMEM as c_long)).cast() }
}

fn raw_alloc(gfp: Gfp) -> *mut Group {
    // SAFETY: A caller in process context supplies a valid GFP allocation
    // policy. The helper returns a zeroed group or a null pointer.
    unsafe { bindings::rust_helper_fsnotify_group_alloc(gfp) }
}

fn raw_free(group: *mut Group) {
    // SAFETY: The caller owns one allocated group and transfers it here.
    unsafe { bindings::rust_helper_fsnotify_group_free(group) };
}

fn refcount_set(group: *mut Group) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_refcount_set(group, 1) };
}

fn refcount_inc(group: *mut Group) {
    // SAFETY: The caller holds a live group reference.
    unsafe { bindings::rust_helper_fsnotify_group_refcount_inc(group) };
}

fn refcount_dec_and_test(group: *mut Group) -> bool {
    // SAFETY: The caller owns one live group reference.
    unsafe { bindings::rust_helper_fsnotify_group_refcount_dec_and_test(group) }
}

fn user_waits_reset(group: *mut Group) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_user_waits_reset(group) };
}

fn wait_user_waits(group: *mut Group) {
    // SAFETY: The caller keeps the group alive and stops new user waits before
    // entering this blocking primitive.
    unsafe { bindings::rust_helper_fsnotify_group_wait_user_waits(group) };
}

fn notification_lock_init(group: *mut Group) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_notification_lock_init(group) };
}

fn notification_list_init(group: *mut Group) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_notification_list_init(group) };
}

fn notification_waitq_init(group: *mut Group) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_notification_waitq_init(group) };
}

fn mark_mutex_init(group: *mut Group) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_mark_mutex_init(group) };
}

fn marks_list_init(group: *mut Group) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_marks_list_init(group) };
}

fn set_max_events(group: *mut Group, max_events: c_uint) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe {
        bindings::rust_helper_fsnotify_group_set_max_events(group, max_events);
    };
}

fn set_ops(group: *mut Group, ops: *const Ops) {
    // SAFETY: The caller supplies a newly allocated group and retained
    // operation-table pointer.
    unsafe { bindings::rust_helper_fsnotify_group_set_ops(group, ops) };
}

fn set_flags(group: *mut Group, flags: c_int) {
    // SAFETY: The caller supplies a newly allocated, live group.
    unsafe { bindings::rust_helper_fsnotify_group_set_flags(group, flags) };
}

fn group_lock(group: *mut Group) {
    // SAFETY: The caller supplies a live group.
    unsafe { bindings::rust_helper_fsnotify_group_lock(group) };
}

fn group_unlock(group: *mut Group) {
    // SAFETY: The caller holds the retained notification spinlock.
    unsafe { bindings::rust_helper_fsnotify_group_unlock(group) };
}

fn set_shutdown(group: *mut Group) {
    // SAFETY: The caller holds the retained notification spinlock and supplies
    // a live group.
    unsafe {
        bindings::rust_helper_fsnotify_group_set_shutdown(group, true);
    };
}

fn clear_marks(group: *mut Group) {
    // SAFETY: The caller owns the group destruction path.
    unsafe { bindings::rust_helper_fsnotify_group_clear_marks(group) };
}

fn wait_marks_destroyed() {
    // SAFETY: Mark destruction work is initialized before fsnotify users run.
    unsafe { bindings::rust_helper_fsnotify_wait_marks_destroyed() };
}

fn overflow_event(group: *mut Group) -> *mut Event {
    // SAFETY: The caller keeps the live group alive through this operation.
    unsafe { bindings::rust_helper_fsnotify_group_overflow_event(group) }
}

fn free_group_priv(group: *mut Group) {
    // SAFETY: The caller is performing final group destruction and the
    // operation table remains valid for the group lifetime.
    unsafe { bindings::rust_helper_fsnotify_group_free_priv(group) };
}

fn memcg_put(group: *mut Group) {
    // SAFETY: The caller is performing final group destruction with no
    // remaining references that can access the memcg field.
    unsafe { bindings::rust_helper_fsnotify_group_memcg_put(group) };
}

fn mutex_destroy(group: *mut Group) {
    // SAFETY: The caller is performing final group destruction with no
    // remaining lock users.
    unsafe { bindings::rust_helper_fsnotify_group_mutex_destroy(group) };
}

fn flush_notify(group: *mut Group) {
    // SAFETY: The caller has stopped queueing and waited for outstanding
    // event users, so all remaining queued events belong to this group.
    unsafe { bindings::fsnotify_flush_notify(group) };
}

fn free_event(group: *mut Group, event: *mut Event) {
    // SAFETY: The event is the group's retained overflow event and is not
    // queued or referenced by another owner.
    unsafe { bindings::rust_helper_fsnotify_call_free_event(group, event) };
}

fn fasync_helper(fd: c_int, file: *mut File, on: c_int) -> c_int {
    // SAFETY: The caller supplies a retained file and live private fsnotify
    // group. The helper preserves the original fasync locking and callbacks.
    unsafe { bindings::rust_helper_fsnotify_fasync(fd, file, on) }
}

fn fasync_result(result: c_int) -> c_int {
    trace(TRACE_FASYNC_RESULT);
    if result >= 0 {
        0
    } else {
        EIO
    }
}

fn stop_queueing_inner(group: *mut Group) {
    trace(TRACE_STOP_LOCK);
    group_lock(group);
    trace(TRACE_STOP_SHUTDOWN);
    set_shutdown(group);
    trace(TRACE_STOP_UNLOCK);
    group_unlock(group);
}

fn final_destroy_group(group: *mut Group) {
    trace(TRACE_PUT_FINAL);
    trace(TRACE_FREE_GROUP_PRIV);
    free_group_priv(group);
    trace(TRACE_MEMCG_PUT);
    memcg_put(group);
    trace(TRACE_MUTEX_DESTROY);
    mutex_destroy(group);
    trace(TRACE_GROUP_FREE);
    raw_free(group);
}

fn put_group_inner(group: *mut Group) {
    trace(TRACE_PUT_DECREMENT);
    if refcount_dec_and_test(group) {
        final_destroy_group(group);
    }
}

/// Resets all KUnit state.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
    LAST_GFP.store(0, Ordering::Relaxed);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    for trace_entry in &TRACE_LOG {
        trace_entry.store(0, Ordering::Relaxed);
    }
}

/// Selects task isolation for the KUnit harness.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops records for the current KUnit task.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Returns the number of retained operation trace records.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Acquire)
}

/// Returns one retained operation trace record.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}

/// Returns the GFP policy observed by the last group allocation.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_last_gfp() -> u32 {
    LAST_GFP.load(Ordering::Acquire)
}

/// Applies the package fasync result conversion for a focused control case.
#[cfg(CONFIG_FSNOTIFY_GROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_group_test_fasync_result(result: c_int) -> c_int {
    fasync_result(result)
}

/// Creates a new fsnotify group with one owned reference.
///
/// # Safety
///
/// `ops` must remain valid for the group lifetime under its existing fsnotify
/// backend contract.
#[export]
unsafe extern "C" fn fsnotify_alloc_group(ops: *const Ops, flags: c_int) -> *mut Group {
    let entry = Entry::Alloc;
    if !admit(entry) {
        return allocation_error();
    }

    let gfp = if flags & FSNOTIFY_GROUP_USER != 0 {
        GFP_KERNEL_ACCOUNT
    } else {
        GFP_KERNEL
    };
    trace(TRACE_GFP_SELECTED);
    remember_gfp(gfp);
    trace(TRACE_ALLOC);
    let group = raw_alloc(gfp);
    if group.is_null() {
        rollback(entry);
        return allocation_error();
    }
    if !progress(entry) {
        raw_free(group);
        return allocation_error();
    }

    trace(TRACE_REFCOUNT_SET);
    refcount_set(group);
    trace(TRACE_USER_WAITS_RESET);
    user_waits_reset(group);
    trace(TRACE_NOTIFICATION_LOCK_INIT);
    notification_lock_init(group);
    trace(TRACE_NOTIFICATION_LIST_INIT);
    notification_list_init(group);
    trace(TRACE_NOTIFICATION_WAITQ_INIT);
    notification_waitq_init(group);
    trace(TRACE_MAX_EVENTS_SET);
    set_max_events(group, UINT_MAX);
    trace(TRACE_MARK_MUTEX_INIT);
    mark_mutex_init(group);
    trace(TRACE_MARKS_LIST_INIT);
    marks_list_init(group);
    trace(TRACE_OPS_SET);
    set_ops(group, ops);
    trace(TRACE_FLAGS_SET);
    set_flags(group, flags);

    complete(entry);
    group
}

/// Stops queueing new events for an fsnotify group.
///
/// # Safety
///
/// `group` must be live and remain live for the duration of this call.
#[export]
unsafe extern "C" fn fsnotify_group_stop_queueing(group: *mut Group) {
    let entry = Entry::StopQueueing;
    if !admit(entry) || !progress(entry) {
        return;
    }

    stop_queueing_inner(group);
    complete(entry);
}

/// Destroys an fsnotify group in the original wait, flush, and release order.
///
/// # Safety
///
/// The caller transfers the group's owned lifecycle reference. The group and
/// all retained mark, event, callback, and memcg relationships must satisfy
/// the original fsnotify teardown contract.
#[export]
unsafe extern "C" fn fsnotify_destroy_group(group: *mut Group) {
    let entry = Entry::Destroy;
    if !admit(entry) || !progress(entry) {
        return;
    }

    trace(TRACE_DESTROY_STOP);
    stop_queueing_inner(group);
    trace(TRACE_DESTROY_CLEAR_MARKS);
    clear_marks(group);
    trace(TRACE_DESTROY_WAIT_USER_WAITS);
    wait_user_waits(group);
    trace(TRACE_DESTROY_WAIT_MARKS);
    wait_marks_destroyed();
    trace(TRACE_DESTROY_FLUSH);
    flush_notify(group);

    trace(TRACE_DESTROY_OVERFLOW_CHECK);
    let event = overflow_event(group);
    if !event.is_null() {
        trace(TRACE_DESTROY_FREE_OVERFLOW);
        free_event(group, event);
    }

    trace(TRACE_DESTROY_PUT);
    put_group_inner(group);
    complete(entry);
}

/// Acquires one reference to an fsnotify group.
///
/// # Safety
///
/// `group` must be live and the caller must already hold a valid reference.
#[export]
unsafe extern "C" fn fsnotify_get_group(group: *mut Group) {
    let entry = Entry::Get;
    if !admit(entry) || !progress(entry) {
        return;
    }

    trace(TRACE_GET_INCREMENT);
    refcount_inc(group);
    complete(entry);
}

/// Drops one reference to an fsnotify group.
///
/// # Safety
///
/// The caller must own one live reference to `group`. The group is freed when
/// this call drops the final reference.
#[export]
unsafe extern "C" fn fsnotify_put_group(group: *mut Group) {
    let entry = Entry::Put;
    if !admit(entry) || !progress(entry) {
        return;
    }

    put_group_inner(group);
    complete(entry);
}

/// Applies async notification setup to an fsnotify file.
///
/// # Safety
///
/// `file` must be live and its `private_data` must reference a live fsnotify
/// group throughout the retained fasync helper call.
#[export]
unsafe extern "C" fn fsnotify_fasync(fd: c_int, file: *mut File, on: c_int) -> c_int {
    let entry = Entry::Fasync;
    if !admit(entry) || !progress(entry) {
        return EIO;
    }

    trace(TRACE_FASYNC_GROUP);
    trace(TRACE_FASYNC_HELPER);
    let result = fasync_helper(fd, file, on);
    let ret = fasync_result(result);
    complete(entry);
    ret
}
