// SPDX-License-Identifier: GPL-2.0-only

//! Native timecounter initialization and cycle-read state.
//!
//! Rust directly defines initialization, the internal read transaction, and
//! the public timecounter reader. Shared layouts, hardware callbacks, public
//! inline conversion helpers, GPL export metadata, and the complete fallback
//! remain in C.

use crate::bindings;
#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
use macros::export;

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type CycleCounter = bindings::cyclecounter;
type TimeCounter = bindings::timecounter;

const ENTRY_INIT: usize = 0;
const ENTRY_READ_DELTA: usize = 1;
const ENTRY_READ: usize = 2;

const STAGE_ENTRY: usize = 0;
const STAGE_CALLBACK: usize = 1;
const STAGE_PROGRESS: usize = 2;
const STAGE_ROLLBACK: usize = 3;
const STAGE_COMPLETE: usize = 4;
#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
const STAGE_FAILURE: usize = 5;
#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 6;
#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 3;
#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
const STAT_COUNT: usize = ENTRY_COUNT * STAGE_COUNT;

const FAIL_INIT_AFTER_CALLBACK: u32 = 0;
const FAIL_DELTA_BEFORE_PUBLISH: u32 = 1;
const FAIL_READ_BEFORE_PUBLISH: u32 = 2;

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAT_COUNT] = [const { AtomicU32::new(0) }; STAT_COUNT];
#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[inline(always)]
fn record(_entry: usize, _stage: usize) {
    #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
    {
        let index = _entry * STAGE_COUNT + _stage;
        if let Some(counter) = STAGE_COUNTS.get(index) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[inline(always)]
fn take_failure(_entry: usize, _failure: u32) -> bool {
    #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
    {
        let armed =
            NEXT_FAILURE.compare_exchange(_failure, u32::MAX, Ordering::AcqRel, Ordering::Relaxed);
        if armed.is_ok() {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            record(_entry, STAGE_FAILURE);
            return true;
        }
        false
    }
    #[cfg(not(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
struct Snapshot {
    cc: *mut CycleCounter,
    cycle_last: u64,
    nsec: u64,
    mask: u64,
    frac: u64,
}

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
impl Snapshot {
    /// Captures the complete mutable timecounter state.
    ///
    /// # Safety
    ///
    /// `tc` must point to an initialized or readable timecounter fixture.
    unsafe fn capture(tc: *mut TimeCounter) -> Self {
        // SAFETY: The test fixture supplies a live timecounter object.
        let cc = unsafe { time_cc(tc) };
        // SAFETY: The test fixture supplies a live timecounter object.
        let cycle_last = unsafe { time_cycle_last(tc) };
        // SAFETY: The test fixture supplies a live timecounter object.
        let nsec = unsafe { time_nsec(tc) };
        // SAFETY: The test fixture supplies a live timecounter object.
        let mask = unsafe { time_mask(tc) };
        // SAFETY: The test fixture supplies a live timecounter object.
        let frac = unsafe { time_frac(tc) };
        Self {
            cc,
            cycle_last,
            nsec,
            mask,
            frac,
        }
    }

    /// Restores one captured timecounter snapshot.
    ///
    /// # Safety
    ///
    /// `tc` must be the same live fixture from which the snapshot was taken.
    unsafe fn restore(self, tc: *mut TimeCounter) {
        // SAFETY: This restore runs only on the captured live fixture.
        unsafe { set_cc(tc, self.cc) };
        // SAFETY: This restore runs only on the captured live fixture.
        unsafe { set_cycle_last(tc, self.cycle_last) };
        // SAFETY: This restore runs only on the captured live fixture.
        unsafe { set_nsec(tc, self.nsec) };
        // SAFETY: This restore runs only on the captured live fixture.
        unsafe { set_mask(tc, self.mask) };
        // SAFETY: This restore runs only on the captured live fixture.
        unsafe { set_frac(tc, self.frac) };
    }
}

fn cycle_to_ns(cycles: u64, mult: u32, shift: u32, mask: u64, frac: u64) -> (u64, u64) {
    let scaled = cycles.wrapping_mul(u64::from(mult)).wrapping_add(frac);
    (scaled >> shift, scaled & mask)
}

/// Reads the cycle-counter mask.
///
/// # Safety
///
/// `cc` must point to a live cycle counter.
unsafe fn cycle_mask(cc: *mut CycleCounter) -> u64 {
    // SAFETY: The retained helper observes one live cycle counter.
    unsafe { bindings::rust_helper_timecounter_state_cycle_mask(cc) }
}

/// Reads the cycle-counter multiplier.
///
/// # Safety
///
/// `cc` must point to a live cycle counter.
unsafe fn cycle_mult(cc: *mut CycleCounter) -> u32 {
    // SAFETY: The retained helper observes one live cycle counter.
    unsafe { bindings::rust_helper_timecounter_state_cycle_mult(cc) }
}

/// Reads the cycle-counter shift.
///
/// # Safety
///
/// `cc` must point to a live cycle counter.
unsafe fn cycle_shift(cc: *mut CycleCounter) -> u32 {
    // SAFETY: The retained helper observes one live cycle counter.
    unsafe { bindings::rust_helper_timecounter_state_cycle_shift(cc) }
}

/// Invokes the retained hardware cycle-counter read callback.
///
/// # Safety
///
/// `cc` must be live and permit its read callback in the caller's context.
unsafe fn cycle_read(cc: *mut CycleCounter) -> u64 {
    // SAFETY: The caller established callback presence and lifetime.
    unsafe { bindings::rust_helper_timecounter_state_cycle_read(cc) }
}

/// Reads the cycle counter owned by a live timecounter.
///
/// # Safety
///
/// `tc` must point to an initialized timecounter.
unsafe fn time_cc(tc: *mut TimeCounter) -> *mut CycleCounter {
    // SAFETY: The retained helper observes one live timecounter.
    unsafe { bindings::rust_helper_timecounter_state_time_cc(tc) }
}

/// Replaces the cycle counter owned by a live timecounter.
///
/// # Safety
///
/// `tc` must be writable and the caller must own its state transaction.
unsafe fn set_cc(tc: *mut TimeCounter, cc: *mut CycleCounter) {
    // SAFETY: The caller owns the corresponding initialization transaction.
    unsafe { bindings::rust_helper_timecounter_state_time_set_cc(tc, cc) }
}

/// Reads the last observed cycle value.
///
/// # Safety
///
/// `tc` must point to an initialized timecounter.
unsafe fn time_cycle_last(tc: *mut TimeCounter) -> u64 {
    // SAFETY: The retained helper observes one live timecounter.
    unsafe { bindings::rust_helper_timecounter_state_time_cycle_last(tc) }
}

/// Publishes the last observed cycle value.
///
/// # Safety
///
/// `tc` must be writable and the caller must own its state transaction.
unsafe fn set_cycle_last(tc: *mut TimeCounter, cycle_last: u64) {
    // SAFETY: The caller owns the corresponding read-state transaction.
    unsafe { bindings::rust_helper_timecounter_state_time_set_cycle_last(tc, cycle_last) };
}

/// Reads the accumulated nanosecond base.
///
/// # Safety
///
/// `tc` must point to an initialized timecounter.
unsafe fn time_nsec(tc: *mut TimeCounter) -> u64 {
    // SAFETY: The retained helper observes one live timecounter.
    unsafe { bindings::rust_helper_timecounter_state_time_nsec(tc) }
}

/// Publishes the accumulated nanosecond base.
///
/// # Safety
///
/// `tc` must be writable and the caller must own its state transaction.
unsafe fn set_nsec(tc: *mut TimeCounter, nsec: u64) {
    // SAFETY: The caller owns the corresponding read-state transaction.
    unsafe { bindings::rust_helper_timecounter_state_time_set_nsec(tc, nsec) };
}

/// Reads the fractional-nanosecond mask.
///
/// # Safety
///
/// `tc` must point to an initialized timecounter.
unsafe fn time_mask(tc: *mut TimeCounter) -> u64 {
    // SAFETY: The retained helper observes one live timecounter.
    unsafe { bindings::rust_helper_timecounter_state_time_mask(tc) }
}

/// Replaces the fractional-nanosecond mask.
///
/// # Safety
///
/// `tc` must be writable and the caller must own its state transaction.
unsafe fn set_mask(tc: *mut TimeCounter, mask: u64) {
    // SAFETY: The caller owns the corresponding initialization transaction.
    unsafe { bindings::rust_helper_timecounter_state_time_set_mask(tc, mask) };
}

/// Reads the retained fractional nanoseconds.
///
/// # Safety
///
/// `tc` must point to an initialized timecounter.
unsafe fn time_frac(tc: *mut TimeCounter) -> u64 {
    // SAFETY: The retained helper observes one live timecounter.
    unsafe { bindings::rust_helper_timecounter_state_time_frac(tc) }
}

/// Publishes the retained fractional nanoseconds.
///
/// # Safety
///
/// `tc` must be writable and the caller must own its state transaction.
unsafe fn set_frac(tc: *mut TimeCounter, frac: u64) {
    // SAFETY: The caller owns the corresponding read-state transaction.
    unsafe { bindings::rust_helper_timecounter_state_time_set_frac(tc, frac) };
}

/// Initializes a timecounter from a live cycle counter.
///
/// # Safety
///
/// `tc` and `cc` must be live writable objects and the caller must own `tc`
/// for the complete initialization transaction.
#[export]
unsafe extern "C" fn timecounter_init(
    tc: *mut TimeCounter,
    cc: *mut CycleCounter,
    start_tstamp: u64,
) {
    record(ENTRY_INIT, STAGE_ENTRY);
    #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
    // SAFETY: Injected init failures restore a task-owned live fixture.
    let snapshot = unsafe { Snapshot::capture(tc) };

    // SAFETY: Initialization publishes the selected live cycle counter before
    // invoking its retained callback, matching the original state order.
    unsafe { set_cc(tc, cc) };
    record(ENTRY_INIT, STAGE_CALLBACK);
    // SAFETY: The caller supplies a live cycle counter and read callback.
    let cycle_last = unsafe { cycle_read(cc) };
    // SAFETY: The selected cycle counter remains live for field projection.
    let shift = unsafe { cycle_shift(cc) };
    let mask = (1u64 << shift) - 1;

    if take_failure(ENTRY_INIT, FAIL_INIT_AFTER_CALLBACK) {
        #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
        // SAFETY: Failure rollback rewrites only the captured live fixture.
        unsafe {
            snapshot.restore(tc);
        }
        record(ENTRY_INIT, STAGE_ROLLBACK);
        record(ENTRY_INIT, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The initialization transaction owns all following publications.
    unsafe { set_cycle_last(tc, cycle_last) };
    // SAFETY: The initialization transaction owns all following publications.
    unsafe { set_nsec(tc, start_tstamp) };
    // SAFETY: The initialization transaction owns all following publications.
    unsafe { set_mask(tc, mask) };
    // SAFETY: The initialization transaction owns all following publications.
    unsafe { set_frac(tc, 0) };
    record(ENTRY_INIT, STAGE_PROGRESS);
    record(ENTRY_INIT, STAGE_COMPLETE);
}

/// Reads cycles since the previous state publication through one cycle counter.
///
/// # Safety
///
/// `tc` must point to an initialized live timecounter, and the caller must own
/// or externally serialize its mutable state transaction.
#[export]
unsafe extern "C" fn timecounter_read_delta(tc: *mut TimeCounter) -> u64 {
    record(ENTRY_READ_DELTA, STAGE_ENTRY);
    // SAFETY: An initialized timecounter owns a live cycle counter.
    let cc = unsafe { time_cc(tc) };
    record(ENTRY_READ_DELTA, STAGE_CALLBACK);
    // SAFETY: The retained callback belongs to the live cycle counter.
    let cycle_now = unsafe { cycle_read(cc) };
    // SAFETY: The live timecounter exposes the previous cycle anchor.
    let cycle_last = unsafe { time_cycle_last(tc) };
    // SAFETY: The live cycle counter exposes its wrapped-delta mask.
    let cycle_mask = unsafe { cycle_mask(cc) };
    // SAFETY: The live timecounter exposes the previous fractional carry.
    let frac = unsafe { time_frac(tc) };
    // SAFETY: The live timecounter exposes its fractional mask.
    let mask = unsafe { time_mask(tc) };
    // SAFETY: The live cycle counter exposes its retained scale.
    let mult = unsafe { cycle_mult(cc) };
    // SAFETY: The live cycle counter exposes its retained shift.
    let shift = unsafe { cycle_shift(cc) };

    let delta = cycle_now.wrapping_sub(cycle_last) & cycle_mask;
    let (ns_offset, next_frac) = cycle_to_ns(delta, mult, shift, mask, frac);

    if take_failure(ENTRY_READ_DELTA, FAIL_DELTA_BEFORE_PUBLISH) {
        record(ENTRY_READ_DELTA, STAGE_ROLLBACK);
        record(ENTRY_READ_DELTA, STAGE_COMPLETE);
        return 0;
    }

    // SAFETY: The retained read transaction owns fractional publication.
    unsafe { set_frac(tc, next_frac) };
    // SAFETY: The retained read transaction owns the cycle-anchor publication.
    unsafe { set_cycle_last(tc, cycle_now) };
    record(ENTRY_READ_DELTA, STAGE_PROGRESS);
    record(ENTRY_READ_DELTA, STAGE_COMPLETE);
    ns_offset
}

/// Advances and returns the nanosecond base from one cycle-counter read.
///
/// # Safety
///
/// `tc` must point to an initialized live timecounter, and the caller must own
/// or externally serialize its mutable state transaction.
#[export]
unsafe extern "C" fn timecounter_read(tc: *mut TimeCounter) -> u64 {
    record(ENTRY_READ, STAGE_ENTRY);
    #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
    // SAFETY: Injected read failures restore a task-owned live fixture.
    let snapshot = unsafe { Snapshot::capture(tc) };

    // SAFETY: The external owner serializes the nested retained read state.
    let ns_offset = unsafe { timecounter_read_delta(tc) };
    // SAFETY: The live timecounter exposes its current nanosecond base.
    let base = unsafe { time_nsec(tc) };
    let nsec = ns_offset.wrapping_add(base);

    if take_failure(ENTRY_READ, FAIL_READ_BEFORE_PUBLISH) {
        #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
        let restored_nsec = snapshot.nsec;
        #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
        // SAFETY: Failure rollback rewrites only the captured live fixture.
        unsafe {
            snapshot.restore(tc);
        }
        record(ENTRY_READ, STAGE_ROLLBACK);
        record(ENTRY_READ, STAGE_COMPLETE);
        #[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
        {
            return restored_nsec;
        }
        #[cfg(not(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST))]
        {
            return nsec;
        }
    }

    // SAFETY: The public read transaction owns nanosecond publication.
    unsafe { set_nsec(tc, nsec) };
    record(ENTRY_READ, STAGE_PROGRESS);
    record(ENTRY_READ, STAGE_COMPLETE);
    nsec
}

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
/// Resets serialized failure and stage observation controls.
///
/// # Safety
///
/// The caller must serialize active KUnit controls.
#[export]
unsafe extern "C" fn rust_timecounter_state_test_reset() {
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
/// Arms one future native timecounter failure point.
///
/// # Safety
///
/// The caller must serialize active KUnit controls.
#[export]
unsafe extern "C" fn rust_timecounter_state_test_fail_next(failure: c_uint) {
    NEXT_FAILURE.store(failure, Ordering::Relaxed);
}

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
/// Returns the number of armed failures consumed.
///
/// # Safety
///
/// The caller must observe one consistent serialized fixture transaction.
#[export]
unsafe extern "C" fn rust_timecounter_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMECOUNTER_STATE_KUNIT_TEST)]
/// Returns one entry-stage observation.
///
/// # Safety
///
/// The caller must pass indices within the documented fixed array.
#[export]
unsafe extern "C" fn rust_timecounter_state_test_count(entry: c_uint, stage: c_uint) -> c_uint {
    let index = (entry as usize)
        .saturating_mul(STAGE_COUNT)
        .saturating_add(stage as usize);
    STAGE_COUNTS
        .get(index)
        .map_or(0, |counter| counter.load(Ordering::Relaxed))
}
