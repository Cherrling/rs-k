// SPDX-License-Identifier: GPL-2.0-only

//! Native clocksource suspend lifecycle and selection state.
//!
//! Rust directly defines suspend clocksource selection, timing start and stop,
//! and clocksource suspend and resume callback ordering. C retains the shared
//! layouts, state pointers, list and callback ABI, cycle conversion, diag-
//! nostics, lock ownership, and complete fallback.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type ClockSource = bindings::clocksource;

const ENTRY_IS_SUSPEND: usize = 0;
const ENTRY_SELECT_ONE: usize = 1;
const ENTRY_SELECT_ALL: usize = 2;
const ENTRY_START: usize = 3;
const ENTRY_STOP: usize = 4;
const ENTRY_SUSPEND: usize = 5;
const ENTRY_RESUME: usize = 6;

const STAGE_ENTRY: usize = 0;
const STAGE_PROGRESS: usize = 1;
const STAGE_ROLLBACK: usize = 2;
const STAGE_COMPLETE: usize = 3;
#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
const STAGE_FAILURE: usize = 4;
#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 5;
#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 7;
#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
const STAT_COUNT: usize = ENTRY_COUNT * STAGE_COUNT;

const FAIL_SELECT_ONE: u32 = 0;
const FAIL_SELECT_ALL_AFTER_MUTATION: u32 = 1;
const FAIL_START_AFTER_ENABLE: u32 = 2;
const FAIL_STOP_BEFORE_DISABLE: u32 = 3;
const FAIL_SUSPEND_BEFORE_CALLBACK: u32 = 4;
const FAIL_RESUME_BEFORE_CALLBACK: u32 = 5;

#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAT_COUNT] = [const { AtomicU32::new(0) }; STAT_COUNT];
#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[inline(always)]
fn record(_entry: usize, _stage: usize) {
    #[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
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
    #[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
fn test_active() -> bool {
    // SAFETY: This test-only helper observes the task-owned fixture context.
    unsafe { bindings::clocksource_suspend_state_test_active() }
}

/// Returns the clocksource selected for suspend timing.
///
/// # Safety
///
/// The clocksource subsystem must be initialized. During a KUnit call, an
/// active task-owned fixture may supply the test source instead.
unsafe fn suspend_current() -> *mut ClockSource {
    // SAFETY: The retained helper reads the selected live state pointer.
    unsafe { bindings::rust_helper_clocksource_suspend_state_current() }
}

/// Replaces the clocksource selected for suspend timing.
///
/// # Safety
///
/// The caller must hold `clocksource_mutex` during registration or removal, or
/// the clocksource list must already be frozen for suspend.
unsafe fn set_suspend_current(cs: *mut ClockSource) {
    // SAFETY: The caller owns the corresponding selection transaction.
    unsafe { bindings::rust_helper_clocksource_suspend_state_set_current(cs) };
}

/// Returns the saved starting cycle for suspend timing.
///
/// # Safety
///
/// The suspend timing state must be initialized and the caller must observe it
/// in the established suspend or resume phase.
unsafe fn suspend_start() -> u64 {
    // SAFETY: The retained helper reads the published starting cycle.
    unsafe { bindings::rust_helper_clocksource_suspend_state_start() }
}

/// Publishes a new starting cycle for suspend timing.
///
/// # Safety
///
/// The caller must be in the identified suspend start or stop phase and own
/// publication of the timing snapshot.
unsafe fn set_suspend_start(start: u64) {
    // SAFETY: The helper publishes one caller-owned starting cycle.
    unsafe { bindings::rust_helper_clocksource_suspend_state_set_start(start) };
}

/// Returns the first registered clocksource.
///
/// # Safety
///
/// The clocksource list must remain stable for the complete traversal.
unsafe fn list_first() -> *mut ClockSource {
    // SAFETY: The retained helper returns a live registered entry or null.
    unsafe { bindings::rust_helper_clocksource_suspend_state_list_first() }
}

/// Returns the next registered clocksource.
///
/// # Safety
///
/// `cs` must be a live entry of the stable clocksource list.
unsafe fn list_next(cs: *mut ClockSource) -> *mut ClockSource {
    // SAFETY: The helper advances from one live registered entry.
    unsafe { bindings::rust_helper_clocksource_suspend_state_list_next(cs) }
}

/// Returns the last registered clocksource.
///
/// # Safety
///
/// The clocksource list must remain stable for the complete traversal.
unsafe fn list_last() -> *mut ClockSource {
    // SAFETY: The retained helper returns a live registered entry or null.
    unsafe { bindings::rust_helper_clocksource_suspend_state_list_last() }
}

/// Returns the previous registered clocksource.
///
/// # Safety
///
/// `cs` must be a live entry of the stable clocksource list.
unsafe fn list_prev(cs: *mut ClockSource) -> *mut ClockSource {
    // SAFETY: The helper retreats from one live registered entry.
    unsafe { bindings::rust_helper_clocksource_suspend_state_list_prev(cs) }
}

/// Projects the suspend-nonstop flag of a live clocksource.
///
/// # Safety
///
/// `cs` must remain live for the complete call.
unsafe fn is_nonstop(cs: *mut ClockSource) -> bool {
    // SAFETY: The helper observes one live clocksource flag.
    unsafe { bindings::rust_helper_clocksource_suspend_state_nonstop(cs) }
}

/// Projects whether a live clocksource has a suspend callback.
///
/// # Safety
///
/// `cs` must remain live for the complete call.
unsafe fn has_suspend(cs: *mut ClockSource) -> bool {
    // SAFETY: The helper observes one live clocksource callback.
    unsafe { bindings::rust_helper_clocksource_suspend_state_has_suspend(cs) }
}

/// Projects whether a live clocksource has a resume callback.
///
/// # Safety
///
/// `cs` must remain live for the complete call.
unsafe fn has_resume(cs: *mut ClockSource) -> bool {
    // SAFETY: The helper observes one live clocksource callback.
    unsafe { bindings::rust_helper_clocksource_suspend_state_has_resume(cs) }
}

/// Projects whether a live clocksource has an enable callback.
///
/// # Safety
///
/// `cs` must remain live for the complete call.
unsafe fn has_enable(cs: *mut ClockSource) -> bool {
    // SAFETY: The helper observes one live clocksource callback.
    unsafe { bindings::rust_helper_clocksource_suspend_state_has_enable(cs) }
}

/// Projects whether a live clocksource has a disable callback.
///
/// # Safety
///
/// `cs` must remain live for the complete call.
unsafe fn has_disable(cs: *mut ClockSource) -> bool {
    // SAFETY: The helper observes one live clocksource callback.
    unsafe { bindings::rust_helper_clocksource_suspend_state_has_disable(cs) }
}

/// Projects the rating of a live clocksource.
///
/// # Safety
///
/// `cs` must remain live for the complete call.
unsafe fn rating(cs: *mut ClockSource) -> c_int {
    // SAFETY: The helper observes one live clocksource rating.
    unsafe { bindings::rust_helper_clocksource_suspend_state_rating(cs) }
}

/// Invokes the retained enable callback of a live clocksource.
///
/// # Safety
///
/// `cs` must be live, have an enable callback, and permit this callback in the
/// established timekeeping suspend phase.
unsafe fn call_enable(cs: *mut ClockSource) -> bool {
    // SAFETY: The caller established callback presence and lifetime.
    unsafe { bindings::rust_helper_clocksource_suspend_state_call_enable(cs) }
}

/// Invokes the retained suspend callback of a live clocksource.
///
/// # Safety
///
/// `cs` must be live, have a suspend callback, and permit this callback in the
/// established suspend phase.
unsafe fn call_suspend(cs: *mut ClockSource) {
    // SAFETY: The caller established callback presence and lifetime.
    unsafe { bindings::rust_helper_clocksource_suspend_state_call_suspend(cs) };
}

/// Invokes the retained resume callback of a live clocksource.
///
/// # Safety
///
/// `cs` must be live, have a resume callback, and permit this callback in the
/// established resume phase.
unsafe fn call_resume(cs: *mut ClockSource) {
    // SAFETY: The caller established callback presence and lifetime.
    unsafe { bindings::rust_helper_clocksource_suspend_state_call_resume(cs) };
}

/// Invokes the retained disable callback of a live clocksource.
///
/// # Safety
///
/// `cs` must be live, have a disable callback, and permit this callback in the
/// established suspend or resume cleanup phase.
unsafe fn call_disable(cs: *mut ClockSource) {
    // SAFETY: The caller established callback presence and lifetime.
    unsafe { bindings::rust_helper_clocksource_suspend_state_call_disable(cs) };
}

/// Reads one cycle value from a live clocksource.
///
/// # Safety
///
/// `cs` must be live and permit its retained read callback in the established
/// suspend or resume phase.
unsafe fn call_read(cs: *mut ClockSource) -> u64 {
    // SAFETY: The caller established the retained read boundary.
    unsafe { bindings::rust_helper_clocksource_suspend_state_call_read(cs) }
}

/// Converts a suspend cycle interval through the retained clocksource ABI.
///
/// # Safety
///
/// `cs` must remain live and `end` must be the accepted cycle reached from
/// `start` on the same clocksource.
unsafe fn cycles_to_nsec(cs: *mut ClockSource, start: u64, end: u64) -> u64 {
    // SAFETY: The helper preserves the retained cycle conversion contract.
    unsafe { bindings::rust_helper_clocksource_suspend_state_cycles_to_nsec(cs, start, end) }
}

/// Requests the retained watchdog resume handoff.
///
/// # Safety
///
/// The resume phase must be active and the watchdog subsystem initialized, or
/// a complete KUnit fixture must supply its observation boundary.
unsafe fn resume_watchdog() {
    // SAFETY: The helper invokes the retained zero-argument handoff.
    unsafe { bindings::rust_helper_clocksource_suspend_state_resume_watchdog() }
}

/// Emits the retained warning for nonstop callback misuse.
///
/// # Safety
///
/// `cs` must remain live for the complete warning operation.
unsafe fn warn_nonstop(cs: *mut ClockSource) {
    // SAFETY: The helper formats one live clocksource name.
    unsafe { bindings::rust_helper_clocksource_suspend_state_warn_nonstop(cs) };
}

/// Emits the retained enable-failure warning.
///
/// # Safety
///
/// The established suspend phase must be active, or a complete KUnit fixture
/// must supply its observation boundary.
unsafe fn warn_enable_failed() {
    // SAFETY: The helper invokes the retained ratelimited warning.
    unsafe { bindings::rust_helper_clocksource_suspend_state_warn_enable_failed() };
}

/// Tests whether one clocksource is the selected suspend source.
///
/// # Safety
///
/// `cs` must remain live for the call, and the selected-source state must not
/// be replaced concurrently.
#[export]
unsafe extern "C" fn clocksource_is_suspend(cs: *mut ClockSource) -> bool {
    record(ENTRY_IS_SUSPEND, STAGE_ENTRY);
    // SAFETY: The retained helper returns the live selected pointer.
    let selected = unsafe { suspend_current() };
    let is_suspend = cs == selected;
    record(ENTRY_IS_SUSPEND, STAGE_COMPLETE);
    is_suspend
}

/// Considers one clocksource as a suspend timing source.
///
/// # Safety
///
/// `cs` must be live and the caller must hold the clocksource selection
/// transaction, either `clocksource_mutex` or the frozen suspend context.
#[export]
unsafe extern "C" fn __clocksource_suspend_select(cs: *mut ClockSource) {
    record(ENTRY_SELECT_ONE, STAGE_ENTRY);
    if take_failure(ENTRY_SELECT_ONE, FAIL_SELECT_ONE) {
        record(ENTRY_SELECT_ONE, STAGE_ROLLBACK);
        record(ENTRY_SELECT_ONE, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The caller supplies one live candidate clocksource.
    if !unsafe { is_nonstop(cs) } {
        record(ENTRY_SELECT_ONE, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The candidate remains live in the stable selection transaction.
    if unsafe { has_suspend(cs) } || unsafe { has_resume(cs) } {
        // SAFETY: The candidate remains live after its callback presence check.
        unsafe { warn_nonstop(cs) };
    }

    // SAFETY: The selected pointer is either null or remains live under the
    // selection transaction.
    let selected = unsafe { suspend_current() };
    // SAFETY: A nullable selected source is checked before its rating is read.
    if selected.is_null() || unsafe { rating(cs) > rating(selected) } {
        // SAFETY: The selection transaction protects the source identity.
        unsafe { set_suspend_current(cs) };
    }
    record(ENTRY_SELECT_ONE, STAGE_PROGRESS);
    record(ENTRY_SELECT_ONE, STAGE_COMPLETE);
}

/// Selects a suspend clocksource, optionally replacing the current selection.
///
/// # Safety
///
/// The clocksource list and entries must remain live, and the caller must hold
/// the clocksource selection transaction for the complete traversal.
#[export]
unsafe extern "C" fn clocksource_suspend_select(fallback: bool) {
    record(ENTRY_SELECT_ALL, STAGE_ENTRY);
    // SAFETY: The caller owns the selection transaction.
    let old = unsafe { suspend_current() };
    if fallback {
        // SAFETY: Fallback temporarily clears the selected pointer under the
        // same transaction.
        unsafe { set_suspend_current(core::ptr::null_mut()) };
    }

    // SAFETY: The caller keeps the complete registered list stable.
    let mut cs = unsafe { list_first() };
    while !cs.is_null() {
        // SAFETY: `cs` is live and the list remains stable, so its successor is
        // available before considering the current entry.
        let next = unsafe { list_next(cs) };
        if !fallback || cs != old {
            // SAFETY: The candidate belongs to the stable registered list and
            // the caller owns the selection transaction.
            unsafe { __clocksource_suspend_select(cs) };
        }
        cs = next;
    }

    if take_failure(ENTRY_SELECT_ALL, FAIL_SELECT_ALL_AFTER_MUTATION) {
        // SAFETY: Rollback restores the prior selection under the retained
        // transaction.
        unsafe { set_suspend_current(old) };
        record(ENTRY_SELECT_ALL, STAGE_ROLLBACK);
        record(ENTRY_SELECT_ALL, STAGE_COMPLETE);
        return;
    }

    record(ENTRY_SELECT_ALL, STAGE_PROGRESS);
    record(ENTRY_SELECT_ALL, STAGE_COMPLETE);
}

/// Starts suspend timing from a supplied current clocksource cycle.
///
/// # Safety
///
/// `cs` must be the live current timekeeping clocksource and the caller must be
/// in the late-suspend phase with non-boot CPUs frozen and interrupts disabled.
#[export]
unsafe extern "C" fn clocksource_start_suspend_timing(cs: *mut ClockSource, start_cycles: u64) {
    record(ENTRY_START, STAGE_ENTRY);
    // SAFETY: The suspended-source pointer is either null or live during the
    // retained late-suspend phase.
    let selected = unsafe { suspend_current() };
    if selected.is_null() {
        record(ENTRY_START, STAGE_COMPLETE);
        return;
    }

    if cs == selected {
        // SAFETY: The timekeeping caller supplies the already accepted cycle.
        unsafe { set_suspend_start(start_cycles) };
        record(ENTRY_START, STAGE_PROGRESS);
        record(ENTRY_START, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The previous start is retained for rollback if this transaction
    // is interrupted by a test failure.
    let old_start = unsafe { suspend_start() };
    // SAFETY: Callback presence is checked before invoking the retained ABI.
    let enabled = unsafe { has_enable(selected) }
        // SAFETY: The selected source remains live through the enable call.
        && unsafe { call_enable(selected) };
    if enabled {
        // SAFETY: The established suspend phase owns this diagnostic.
        unsafe { warn_enable_failed() };
        record(ENTRY_START, STAGE_COMPLETE);
        return;
    }

    if take_failure(ENTRY_START, FAIL_START_AFTER_ENABLE) {
        // SAFETY: Rollback disables the selected source when the corresponding
        // live callback exists.
        if unsafe { has_disable(selected) } {
            // SAFETY: The selected source remains live through disable cleanup.
            unsafe { call_disable(selected) };
        }
        // SAFETY: Rollback restores the previous timing snapshot.
        unsafe { set_suspend_start(old_start) };
        record(ENTRY_START, STAGE_ROLLBACK);
        record(ENTRY_START, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The selected source remains live, and its retained read callback
    // supplies the new snapshot.
    let start = unsafe { call_read(selected) };
    // SAFETY: The late-suspend caller owns snapshot publication.
    unsafe { set_suspend_start(start) };
    record(ENTRY_START, STAGE_PROGRESS);
    record(ENTRY_START, STAGE_COMPLETE);
}

/// Stops suspend timing and returns nanoseconds elapsed while suspended.
///
/// # Safety
///
/// `cs` must be the live current timekeeping clocksource and the caller must be
/// in the early-resume phase with only one CPU runnable and interrupts
/// disabled.
#[export]
unsafe extern "C" fn clocksource_stop_suspend_timing(cs: *mut ClockSource, cycle_now: u64) -> u64 {
    record(ENTRY_STOP, STAGE_ENTRY);
    // SAFETY: The suspended-source pointer is either null or live during the
    // retained early-resume phase.
    let selected = unsafe { suspend_current() };
    if selected.is_null() {
        record(ENTRY_STOP, STAGE_COMPLETE);
        return 0;
    }

    let now = if cs == selected {
        cycle_now
    } else {
        // SAFETY: The caller permits the selected source's retained read ABI.
        unsafe { call_read(selected) }
    };
    // SAFETY: The start snapshot was published in the matching suspend phase.
    let start = unsafe { suspend_start() };
    let elapsed = if now > start {
        // SAFETY: The interval and source satisfy the retained conversion ABI.
        unsafe { cycles_to_nsec(selected, start, now) }
    } else {
        0
    };

    if take_failure(ENTRY_STOP, FAIL_STOP_BEFORE_DISABLE) {
        // SAFETY: Rollback still disables a separate selected source so the
        // resume phase cannot leave hardware enablement behind.
        if cs != selected && unsafe { has_disable(selected) } {
            // SAFETY: The selected source remains live through cleanup.
            unsafe { call_disable(selected) };
        }
        record(ENTRY_STOP, STAGE_ROLLBACK);
        record(ENTRY_STOP, STAGE_COMPLETE);
        return 0;
    }

    if cs != selected {
        // SAFETY: Callback presence is checked before the retained disable ABI.
        if unsafe { has_disable(selected) } {
            // SAFETY: The selected source remains live through cleanup.
            unsafe { call_disable(selected) };
        }
    }
    record(ENTRY_STOP, STAGE_PROGRESS);
    record(ENTRY_STOP, STAGE_COMPLETE);
    elapsed
}

/// Runs registered clocksource suspend callbacks in reverse registration order.
///
/// # Safety
///
/// The registered list and all callbacks must remain live, and the caller must
/// be in the established late-suspend phase.
#[export]
unsafe extern "C" fn clocksource_suspend() {
    record(ENTRY_SUSPEND, STAGE_ENTRY);
    if take_failure(ENTRY_SUSPEND, FAIL_SUSPEND_BEFORE_CALLBACK) {
        record(ENTRY_SUSPEND, STAGE_ROLLBACK);
        record(ENTRY_SUSPEND, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The caller freezes the registered list for the complete traversal.
    let mut cs = unsafe { list_last() };
    while !cs.is_null() {
        // SAFETY: `cs` is live and the list remains stable for reverse traversal.
        let prev = unsafe { list_prev(cs) };
        // SAFETY: Callback presence is checked before the retained suspend ABI.
        if unsafe { has_suspend(cs) } {
            // SAFETY: The registered source remains live through its callback.
            unsafe { call_suspend(cs) };
        }
        cs = prev;
    }
    record(ENTRY_SUSPEND, STAGE_PROGRESS);
    record(ENTRY_SUSPEND, STAGE_COMPLETE);
}

/// Runs registered clocksource resume callbacks and the watchdog handoff.
///
/// # Safety
///
/// The registered list and all callbacks must remain live, and the caller must
/// be in the established early-resume phase.
#[export]
unsafe extern "C" fn clocksource_resume() {
    record(ENTRY_RESUME, STAGE_ENTRY);
    if take_failure(ENTRY_RESUME, FAIL_RESUME_BEFORE_CALLBACK) {
        record(ENTRY_RESUME, STAGE_ROLLBACK);
        record(ENTRY_RESUME, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The caller freezes the registered list for the complete traversal.
    let mut cs = unsafe { list_first() };
    while !cs.is_null() {
        // SAFETY: `cs` is live and its successor is read before any callback.
        let next = unsafe { list_next(cs) };
        // SAFETY: Callback presence is checked before the retained resume ABI.
        if unsafe { has_resume(cs) } {
            // SAFETY: The registered source remains live through its callback.
            unsafe { call_resume(cs) };
        }
        cs = next;
    }
    // SAFETY: The caller is in the retained resume phase.
    unsafe { resume_watchdog() };
    record(ENTRY_RESUME, STAGE_PROGRESS);
    record(ENTRY_RESUME, STAGE_COMPLETE);
}

#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
/// Resets serialized KUnit observation and failure controls.
///
/// # Safety
///
/// The caller must own the active fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_clocksource_suspend_state_test_reset() {
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
/// Arms one future Rust failure point.
///
/// # Safety
///
/// The caller must own the active fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_clocksource_suspend_state_test_fail_next(failure: c_uint) {
    NEXT_FAILURE.store(failure, Ordering::Relaxed);
}

#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
/// Returns the number of armed failures consumed.
///
/// # Safety
///
/// The caller must observe one consistent fixture transaction.
#[export]
unsafe extern "C" fn rust_clocksource_suspend_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_CLOCKSOURCE_SUSPEND_STATE_KUNIT_TEST)]
/// Returns one entry-stage observation.
///
/// # Safety
///
/// The caller must pass indices within the documented fixed array.
#[export]
unsafe extern "C" fn rust_clocksource_suspend_state_test_count(
    entry: c_uint,
    stage: c_uint,
) -> c_uint {
    let index = (entry as usize)
        .saturating_mul(STAGE_COUNT)
        .saturating_add(stage as usize);
    STAGE_COUNTS
        .get(index)
        .map_or(0, |counter| counter.load(Ordering::Relaxed))
}
