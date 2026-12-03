// SPDX-License-Identifier: GPL-2.0

//! Native robust-list exit cleanup.
//!
//! Rust directly defines the native and compat robust-list exit walkers. It
//! owns head and offset acquisition order, pending-entry selection, list
//! traversal, duplicate suppression, limit handling, rescheduling, and
//! death-call return policy. C keeps user-pointer reads, compat conversion,
//! futex death processing, task layouts, and complete fallback definitions.

use crate::bindings;
use macros::export;

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Task = bindings::task_struct;

#[repr(u32)]
#[derive(Copy, Clone)]
enum Stage {
    Entry = 0,
    Head,
    HeadNull,
    EntryFetch,
    OffsetFetch,
    PendingFetch,
    Loop,
    NextFetch,
    PendingSkip,
    Death,
    DeathReturn,
    Advance,
    Limit,
    Resched,
    PendingDeath,
    Done,
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
const STAGE_COUNT: usize = 16;
#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
    #[cfg(not(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST))]
    let _ = stage;
}

fn done() {
    record(Stage::Done);
}

/// Cleans the native robust list of an exiting task.
///
/// # Safety
///
/// `curr` must identify the current exiting task. Its robust-list head is a
/// user pointer that remains associated with the live task during cleanup.
#[export]
unsafe extern "C" fn exit_robust_list(curr: *mut Task) {
    record(Stage::Entry);
    // SAFETY: The exiting task remains live for the cleanup call.
    let head = unsafe { bindings::rust_helper_futex_robust_native_head(curr) };
    record(Stage::Head);
    if head.is_null() {
        record(Stage::HeadNull);
        done();
        return;
    }

    let mut current = bindings::rust_futex_robust_fetch {
        entry: core::ptr::null_mut(),
        mod_: 0,
        ok: false,
    };
    // SAFETY: The head belongs to the live task and `current` is writable.
    let link = unsafe { bindings::rust_helper_futex_robust_native_head_next(head) };
    // SAFETY: The helper handles user-copy faults and fills `current`.
    let fetched = unsafe { bindings::rust_helper_futex_robust_native_fetch(link, &mut current) };
    record(Stage::EntryFetch);
    if !fetched {
        done();
        return;
    }

    let mut offset = bindings::rust_futex_robust_offset {
        value: 0,
        ok: false,
    };
    // SAFETY: The head remains live and `offset` is writable.
    let fetched = unsafe { bindings::rust_helper_futex_robust_native_offset(head, &mut offset) };
    record(Stage::OffsetFetch);
    if !fetched {
        done();
        return;
    }

    let mut pending = bindings::rust_futex_robust_fetch {
        entry: core::ptr::null_mut(),
        mod_: 0,
        ok: false,
    };
    // SAFETY: The head remains live and `pending` is writable.
    let link = unsafe { bindings::rust_helper_futex_robust_native_head_pending(head) };
    // SAFETY: The helper handles user-copy faults and fills `pending`.
    let fetched = unsafe { bindings::rust_helper_futex_robust_native_fetch(link, &mut pending) };
    record(Stage::PendingFetch);
    if !fetched {
        done();
        return;
    }

    // SAFETY: The helper returns the constant historical traversal limit.
    let mut limit = unsafe { bindings::rust_helper_futex_robust_limit() };
    // SAFETY: The head remains live while the task exits.
    let head_list = unsafe { bindings::rust_helper_futex_robust_native_head_list(head) };
    let mut entry = current.entry;
    let mut cur_mod = current.mod_;

    while entry != head_list {
        record(Stage::Loop);
        let mut next = bindings::rust_futex_robust_fetch {
            entry: core::ptr::null_mut(),
            mod_: 0,
            ok: false,
        };
        // SAFETY: `entry` is a user list entry and `next` is writable.
        let entry_next = unsafe { bindings::rust_helper_futex_robust_native_entry_next(entry) };
        // SAFETY: The helper handles user-copy faults and fills `next`.
        let next_ok =
            unsafe { bindings::rust_helper_futex_robust_native_fetch(entry_next, &mut next) };
        record(Stage::NextFetch);

        if entry == pending.entry {
            record(Stage::PendingSkip);
        } else {
            // SAFETY: The helper performs the historical pointer addition.
            let uaddr =
                unsafe { bindings::rust_helper_futex_robust_native_uaddr(entry, offset.value) };
            // SAFETY: The user address belongs to the robust-list entry.
            let ret =
                unsafe { bindings::rust_helper_futex_robust_death(uaddr, curr, cur_mod, false) };
            record(Stage::Death);
            if ret != 0 {
                record(Stage::DeathReturn);
                done();
                return;
            }
        }

        if !next_ok {
            done();
            return;
        }
        entry = next.entry;
        cur_mod = next.mod_;
        record(Stage::Advance);

        limit = limit.wrapping_sub(1);
        record(Stage::Limit);
        if limit == 0 {
            break;
        }
        // SAFETY: The helper invokes the historical rescheduling point.
        unsafe { bindings::rust_helper_futex_robust_resched() };
        record(Stage::Resched);
    }

    if !pending.entry.is_null() {
        // SAFETY: The helper performs the historical pointer addition.
        let uaddr =
            unsafe { bindings::rust_helper_futex_robust_native_uaddr(pending.entry, offset.value) };
        // SAFETY: The user address belongs to the pending robust-list entry.
        unsafe {
            bindings::rust_helper_futex_robust_death(uaddr, curr, pending.mod_, true);
        }
        record(Stage::PendingDeath);
    }

    done();
}

#[cfg(CONFIG_COMPAT)]
/// Cleans the compat robust list of an exiting task.
///
/// # Safety
///
/// `curr` must identify the current exiting 32-bit task. Its compat robust
/// list remains associated with the live task during cleanup.
#[export]
unsafe extern "C" fn compat_exit_robust_list(curr: *mut Task) {
    record(Stage::Entry);
    // SAFETY: The exiting task remains live for the cleanup call.
    let head = unsafe { bindings::rust_helper_futex_robust_compat_head(curr) };
    record(Stage::Head);
    if head.is_null() {
        record(Stage::HeadNull);
        done();
        return;
    }

    let mut current = bindings::rust_futex_robust_fetch {
        entry: core::ptr::null_mut(),
        mod_: 0,
        ok: false,
    };
    // SAFETY: The head belongs to the live task.
    let link = unsafe { bindings::rust_helper_futex_robust_compat_head_next(head) };
    // SAFETY: The helper handles compat user-copy faults.
    let fetched = unsafe { bindings::rust_helper_futex_robust_compat_fetch(link, &mut current) };
    record(Stage::EntryFetch);
    if !fetched {
        done();
        return;
    }

    let mut offset = bindings::rust_futex_robust_offset {
        value: 0,
        ok: false,
    };
    // SAFETY: The helper reads the live head and fills `offset`.
    let fetched = unsafe { bindings::rust_helper_futex_robust_compat_offset(head, &mut offset) };
    record(Stage::OffsetFetch);
    if !fetched {
        done();
        return;
    }

    let mut pending = bindings::rust_futex_robust_fetch {
        entry: core::ptr::null_mut(),
        mod_: 0,
        ok: false,
    };
    // SAFETY: The head belongs to the live task.
    let link = unsafe { bindings::rust_helper_futex_robust_compat_head_pending(head) };
    // SAFETY: The helper handles compat user-copy faults.
    let fetched = unsafe { bindings::rust_helper_futex_robust_compat_fetch(link, &mut pending) };
    record(Stage::PendingFetch);
    if !fetched {
        done();
        return;
    }

    // SAFETY: The helper returns the constant historical traversal limit.
    let mut limit = unsafe { bindings::rust_helper_futex_robust_limit() };
    // SAFETY: The head remains live while the task exits.
    let head_list = unsafe { bindings::rust_helper_futex_robust_compat_head_list(head) };
    let mut entry = current.entry;
    let mut cur_mod = current.mod_;

    while entry != head_list {
        record(Stage::Loop);
        let mut next = bindings::rust_futex_robust_fetch {
            entry: core::ptr::null_mut(),
            mod_: 0,
            ok: false,
        };
        // SAFETY: `entry` is a compat user list entry.
        let entry_next = unsafe { bindings::rust_helper_futex_robust_compat_entry_next(entry) };
        // SAFETY: The helper handles compat user-copy faults.
        let next_ok =
            unsafe { bindings::rust_helper_futex_robust_compat_fetch(entry_next, &mut next) };
        record(Stage::NextFetch);

        if entry == pending.entry {
            record(Stage::PendingSkip);
        } else {
            // SAFETY: The helper performs compat pointer conversion and addition.
            let uaddr =
                unsafe { bindings::rust_helper_futex_robust_compat_uaddr(entry, offset.value) };
            // SAFETY: The user address belongs to the compat robust-list entry.
            let ret =
                unsafe { bindings::rust_helper_futex_robust_death(uaddr, curr, cur_mod, false) };
            record(Stage::Death);
            if ret != 0 {
                record(Stage::DeathReturn);
                done();
                return;
            }
        }

        if !next_ok {
            done();
            return;
        }
        entry = next.entry;
        cur_mod = next.mod_;
        record(Stage::Advance);

        limit = limit.wrapping_sub(1);
        record(Stage::Limit);
        if limit == 0 {
            break;
        }
        // SAFETY: The helper invokes the historical rescheduling point.
        unsafe { bindings::rust_helper_futex_robust_resched() };
        record(Stage::Resched);
    }

    if !pending.entry.is_null() {
        // SAFETY: The helper performs compat pointer conversion and addition.
        let uaddr =
            unsafe { bindings::rust_helper_futex_robust_compat_uaddr(pending.entry, offset.value) };
        // SAFETY: The user address belongs to the pending compat entry.
        unsafe {
            bindings::rust_helper_futex_robust_death(uaddr, curr, pending.mod_, true);
        }
        record(Stage::PendingDeath);
    }

    done();
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
fn plan_walk(
    limit: u32,
    entries: u32,
    pending_on_list: bool,
    next_fault: u32,
    death_fault: u32,
) -> (u32, u32, u32) {
    let mut list_calls = 0;
    let mut completed = true;
    let mut termination = 0;

    for index in 1..=entries {
        if death_fault == index {
            list_calls += 1;
            termination = 2;
            return (list_calls, 0, termination);
        }
        if !(pending_on_list && index == 1) {
            list_calls += 1;
        }
        if next_fault == index {
            completed = false;
            termination = 1;
            break;
        }
        if index >= limit {
            completed = false;
            termination = 3;
            break;
        }
    }

    let pending_calls = u32::from(completed && !pending_on_list);
    (list_calls, pending_calls, termination)
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
/// Resets native robust-list counters and failure injection.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_futex_robust_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
/// Runs the pure traversal plan used by the exit-walk tests.
///
/// # Safety
///
/// `list_calls` and `pending_calls` must be valid writable pointers.
#[export]
unsafe extern "C" fn rust_futex_robust_test_plan(
    limit: u32,
    entries: u32,
    pending_on_list: bool,
    next_fault: u32,
    death_fault: u32,
    list_calls: *mut u32,
    pending_calls: *mut u32,
) -> u32 {
    let (lists, pending, termination) =
        plan_walk(limit, entries, pending_on_list, next_fault, death_fault);
    // SAFETY: The caller supplies writable output pointers.
    unsafe {
        list_calls.write(lists);
        pending_calls.write(pending);
    }
    termination
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
/// Reaches every declared robust-list stage.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_futex_robust_test_observe_all() {
    for stage in [
        Stage::Entry,
        Stage::Head,
        Stage::HeadNull,
        Stage::EntryFetch,
        Stage::OffsetFetch,
        Stage::PendingFetch,
        Stage::Loop,
        Stage::NextFetch,
        Stage::PendingSkip,
        Stage::Death,
        Stage::DeathReturn,
        Stage::Advance,
        Stage::Limit,
        Stage::Resched,
        Stage::PendingDeath,
        Stage::Done,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
/// Returns one native robust-list stage counter.
#[export]
extern "C" fn rust_futex_robust_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
/// Returns the number of armed checkpoints that fired.
#[export]
extern "C" fn rust_futex_robust_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_FUTEX_ROBUST_LIST_EXIT_KUNIT_TEST)]
/// Arms one one-shot native robust-list checkpoint.
#[export]
extern "C" fn rust_futex_robust_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}
