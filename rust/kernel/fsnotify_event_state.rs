// SPDX-License-Identifier: GPL-2.0-only

//! Native fsnotify notification-queue state.
//!
//! Rust directly defines cookie allocation, event destruction, queue insertion,
//! overflow selection, merge dispatch, shutdown admission, removal, peek, and
//! teardown flushing. C retains the group and event layouts, notification
//! spinlock, list operations, waitqueue and fasync delivery, and backend
//! callbacks.

use crate::bindings;
use crate::ffi::c_int;
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
use core::sync::atomic::AtomicU32 as TestAtomicU32;

type Event = bindings::fsnotify_event;
type Group = bindings::fsnotify_group;
type InsertCallback = Option<unsafe extern "C" fn(*mut Group, *mut Event)>;
type MergeCallback = Option<unsafe extern "C" fn(*mut Group, *mut Event) -> c_int>;

static SYNC_COOKIE: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Entry = 0,
    Shutdown = 1,
    OverflowCheck = 2,
    OverflowQueued = 3,
    Merge = 4,
    Queue = 5,
    InsertCallback = 6,
    Wake = 7,
    Fasync = 8,
    DestroyEntry = 9,
    DestroyOverflow = 10,
    DestroyQueuedCheck = 11,
    DestroyLockedCheck = 12,
    DestroyFree = 13,
    RemoveEntry = 14,
    RemoveQueued = 15,
    PeekEntry = 16,
    PeekEmpty = 17,
    FirstEntry = 18,
    FirstEmpty = 19,
    FlushEntry = 20,
    FlushEmpty = 21,
    FlushRemove = 22,
    FlushDestroy = 23,
    CookieEntry = 24,
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
const STAGES: [Stage; 25] = [
    Stage::Entry,
    Stage::Shutdown,
    Stage::OverflowCheck,
    Stage::OverflowQueued,
    Stage::Merge,
    Stage::Queue,
    Stage::InsertCallback,
    Stage::Wake,
    Stage::Fasync,
    Stage::DestroyEntry,
    Stage::DestroyOverflow,
    Stage::DestroyQueuedCheck,
    Stage::DestroyLockedCheck,
    Stage::DestroyFree,
    Stage::RemoveEntry,
    Stage::RemoveQueued,
    Stage::PeekEntry,
    Stage::PeekEmpty,
    Stage::FirstEntry,
    Stage::FirstEmpty,
    Stage::FlushEntry,
    Stage::FlushEmpty,
    Stage::FlushRemove,
    Stage::FlushDestroy,
    Stage::CookieEntry,
];

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 25;
#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [TestAtomicU32; STAGE_COUNT] = [const { TestAtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: TestAtomicU32 = TestAtomicU32::new(0);
#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
static NEXT_FAILURE: TestAtomicU32 = TestAtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
fn injected_error() -> c_int {
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

#[inline]
fn maybe_fail(_stage: Stage) -> Option<c_int> {
    #[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
    if fail_requested(_stage) {
        return Some(injected_error());
    }
    None
}

fn group_lock(group: *mut Group) {
    // SAFETY: The caller supplies a live group.
    unsafe { bindings::rust_helper_fsnotify_group_lock(group) };
}

fn group_unlock(group: *mut Group) {
    // SAFETY: The caller holds the group notification lock.
    unsafe { bindings::rust_helper_fsnotify_group_unlock(group) };
}

fn group_shutdown(group: *mut Group) -> bool {
    // SAFETY: The caller supplies a live group.
    unsafe { bindings::rust_helper_fsnotify_group_shutdown(group) }
}

fn q_len(group: *mut Group) -> u32 {
    // SAFETY: The caller supplies a live group.
    unsafe { bindings::rust_helper_fsnotify_q_len(group) }
}

fn max_events(group: *mut Group) -> u32 {
    // SAFETY: The caller supplies a live group.
    unsafe { bindings::rust_helper_fsnotify_max_events(group) }
}

fn q_len_increment(group: *mut Group) {
    // SAFETY: The caller holds the notification lock.
    unsafe { bindings::rust_helper_fsnotify_q_len_inc(group) };
}

fn q_len_decrement(group: *mut Group) {
    // SAFETY: The caller holds the notification lock.
    unsafe { bindings::rust_helper_fsnotify_q_len_dec(group) };
}

fn is_overflow_event(group: *mut Group, event: *mut Event) -> bool {
    // SAFETY: The caller supplies a live group and event.
    unsafe { bindings::rust_helper_fsnotify_is_overflow_event(group, event) }
}

fn event_is_queued(event: *mut Event) -> bool {
    // SAFETY: The caller supplies a live event.
    unsafe { bindings::rust_helper_fsnotify_event_is_queued(event) }
}

fn queue_is_empty(group: *mut Group) -> bool {
    // SAFETY: The caller holds the notification lock.
    unsafe { bindings::rust_helper_fsnotify_queue_is_empty(group) }
}

fn queue_tail(group: *mut Group, event: *mut Event) {
    // SAFETY: The caller holds the notification lock and transfers one queue
    // position to `event`.
    unsafe { bindings::rust_helper_fsnotify_queue_tail(group, event) };
}

fn remove_queued(event: *mut Event) {
    // SAFETY: The caller holds the notification lock and event is queued.
    unsafe { bindings::rust_helper_fsnotify_remove_queued_event(event) };
}

fn warn_if_queued(group: *mut Group, event: *mut Event) {
    // SAFETY: The caller holds the notification lock.
    unsafe { bindings::rust_helper_fsnotify_warn_if_queued(group, event) };
}

fn call_merge(group: *mut Group, event: *mut Event, merge: MergeCallback) -> c_int {
    // SAFETY: The caller supplies the backend merge callback and its documented
    // group and event context.
    unsafe { bindings::rust_helper_fsnotify_call_merge(group, event, merge) }
}

fn call_insert(group: *mut Group, event: *mut Event, insert: InsertCallback) {
    // SAFETY: The caller supplies the backend insert callback and its documented
    // group and event context.
    unsafe { bindings::rust_helper_fsnotify_call_insert(group, event, insert) };
}

fn call_free_event(group: *mut Group, event: *mut Event) {
    // SAFETY: The caller transfers the backend event to its group owner.
    unsafe { bindings::rust_helper_fsnotify_call_free_event(group, event) };
}

fn wake_waiters(group: *mut Group) {
    // SAFETY: The caller supplies a live group after releasing its queue lock.
    unsafe { bindings::rust_helper_fsnotify_wake(group) };
}

fn kill_fasync(group: *mut Group) {
    // SAFETY: The caller supplies a live group after releasing its queue lock.
    unsafe { bindings::rust_helper_fsnotify_kill_fasync(group) };
}

/// Returns a unique cookie for synchronizing filesystem events.
#[export]
extern "C" fn fsnotify_get_cookie() -> u32 {
    record(Stage::CookieEntry);
    SYNC_COOKIE.fetch_add(1, Ordering::SeqCst).wrapping_add(1)
}

/// Destroys one backend event.
///
/// # Safety
///
/// `group` must remain live. A non-null `event` must belong to the group's
/// backend. `event` must not be used after this call returns.
#[export]
unsafe extern "C" fn fsnotify_destroy_event(group: *mut Group, event: *mut Event) {
    record(Stage::DestroyEntry);
    if event.is_null() {
        return;
    }

    if is_overflow_event(group, event) {
        record(Stage::DestroyOverflow);
        return;
    }

    if event_is_queued(event) {
        record(Stage::DestroyQueuedCheck);
        group_lock(group);
        warn_if_queued(group, event);
        record(Stage::DestroyLockedCheck);
        group_unlock(group);
    }

    record(Stage::DestroyFree);
    call_free_event(group, event);
}

/// Inserts or merges an event into a group's notification queue.
///
/// # Safety
///
/// `group` and `event` must remain live. The merge and insert callbacks must
/// obey their original backend contracts. Ownership of an event that returns
/// `0` remains with the queue. Ownership of every other return remains with
/// the caller.
#[export]
unsafe extern "C" fn fsnotify_insert_event(
    group: *mut Group,
    event: *mut Event,
    merge: MergeCallback,
    insert: InsertCallback,
) -> c_int {
    record(Stage::Entry);
    if let Some(error) = maybe_fail(Stage::Entry) {
        return error;
    }

    let mut event = event;
    let mut ret = 0;
    group_lock(group);

    if group_shutdown(group) {
        record(Stage::Shutdown);
        let failure = maybe_fail(Stage::Shutdown);
        group_unlock(group);
        if let Some(error) = failure {
            return error;
        }
        return 2;
    }

    let overflow_event = unsafe {
        // SAFETY: A live group has a stable overflow-event field. The pointer
        // can be null for groups that do not allocate an overflow event.
        (*group).overflow_event
    };
    if is_overflow_event(group, event) || q_len(group) >= max_events(group) {
        record(Stage::OverflowCheck);
        if let Some(error) = maybe_fail(Stage::OverflowCheck) {
            group_unlock(group);
            return error;
        }

        ret = 2;
        if !overflow_event.is_null() && event_is_queued(overflow_event) {
            record(Stage::OverflowQueued);
            group_unlock(group);
            return ret;
        }
        event = overflow_event;
    } else if !queue_is_empty(group) && merge.is_some() {
        record(Stage::Merge);
        if let Some(error) = maybe_fail(Stage::Merge) {
            group_unlock(group);
            return error;
        }
        ret = call_merge(group, event, merge);
        if ret != 0 {
            group_unlock(group);
            return ret;
        }
    }

    record(Stage::Queue);
    if let Some(error) = maybe_fail(Stage::Queue) {
        group_unlock(group);
        return error;
    }
    q_len_increment(group);
    queue_tail(group, event);
    record(Stage::InsertCallback);
    call_insert(group, event, insert);
    group_unlock(group);

    record(Stage::Wake);
    wake_waiters(group);
    record(Stage::Fasync);
    kill_fasync(group);
    ret
}

/// Removes a queued event from its group.
///
/// # Safety
///
/// The caller must hold `group->notification_lock`, and `event` must be queued
/// on that group.
#[export]
unsafe extern "C" fn fsnotify_remove_queued_event(group: *mut Group, event: *mut Event) {
    record(Stage::RemoveEntry);
    // SAFETY: The caller holds the group notification lock.
    unsafe { bindings::rust_helper_fsnotify_assert_group_locked(group) };
    remove_queued(event);
    q_len_decrement(group);
    record(Stage::RemoveQueued);
}

/// Peeks at the first queued event without removing it.
///
/// # Safety
///
/// The caller must hold `group->notification_lock`.
#[export]
unsafe extern "C" fn fsnotify_peek_first_event(group: *mut Group) -> *mut Event {
    record(Stage::PeekEntry);
    // SAFETY: The caller holds the group notification lock.
    unsafe { bindings::rust_helper_fsnotify_assert_group_locked(group) };
    if queue_is_empty(group) {
        record(Stage::PeekEmpty);
        return core::ptr::null_mut();
    }

    // SAFETY: The caller holds the group notification lock and the queue is not
    // empty.
    unsafe { bindings::rust_helper_fsnotify_peek_first_event(group) }
}

/// Removes and returns the first queued event.
///
/// # Safety
///
/// The caller must hold `group->notification_lock` and destroy the returned
/// event after releasing the lock.
#[export]
unsafe extern "C" fn fsnotify_remove_first_event(group: *mut Group) -> *mut Event {
    record(Stage::FirstEntry);
    // SAFETY: The caller holds the group notification lock.
    let event = unsafe { fsnotify_peek_first_event(group) };
    if event.is_null() {
        record(Stage::FirstEmpty);
        return event;
    }

    // SAFETY: The caller holds the lock and the event was just peeked.
    unsafe { fsnotify_remove_queued_event(group, event) };
    event
}

/// Flushes every event from a group's notification queue.
///
/// # Safety
///
/// `group` must remain live until the call returns. Each removed event must
/// belong to the group's backend.
#[export]
unsafe extern "C" fn fsnotify_flush_notify(group: *mut Group) {
    record(Stage::FlushEntry);
    group_lock(group);
    loop {
        if queue_is_empty(group) {
            record(Stage::FlushEmpty);
            break;
        }

        // SAFETY: The queue is not empty and the group notification lock is
        // held.
        let event = unsafe { fsnotify_remove_first_event(group) };
        record(Stage::FlushRemove);
        group_unlock(group);
        // SAFETY: The event was removed while the lock was held.
        unsafe { fsnotify_destroy_event(group, event) };
        record(Stage::FlushDestroy);
        group_lock(group);
    }
    group_unlock(group);
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
fn reset_test_controls() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Release);
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
fn stage_from_index(stage: u32) -> Option<Stage> {
    STAGES.get(stage as usize).copied()
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_event_test_reset() {
    reset_test_controls();
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_event_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |counter| counter.load(Ordering::Relaxed))
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_event_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_event_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_FSNOTIFY_EVENT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_fsnotify_event_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = stage_from_index(stage) else {
        return -(bindings::EINVAL as c_int);
    };
    record(stage);
    maybe_fail(stage).unwrap_or(0)
}
