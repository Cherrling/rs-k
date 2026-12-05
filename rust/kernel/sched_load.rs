// SPDX-License-Identifier: GPL-2.0-only

//! Native global scheduler load state.
//!
//! Rust directly defines `get_avenrun()`, `calc_load_fold_active()`,
//! `calc_global_load()`, and `calc_global_load_tick()`. It owns local load
//! folding, sample-window decisions, global load transitions, NO_HZ catch-up
//! arithmetic, and runqueue update decisions. C retains runqueue and global
//! storage, NO_HZ storage, time reads, atomics, and the complete fallback.

use crate::{
    bindings,
    ffi::{c_int, c_long, c_uint, c_ulong},
};
use core::ptr;
use macros::export;

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

const FSHIFT: u32 = 11;
const FIXED_1: c_ulong = 1 << FSHIFT;
const EXP_1: c_ulong = 1884;
const EXP_5: c_ulong = 2014;
const EXP_15: c_ulong = 2037;
const EXPONENTIALS: [c_ulong; 3] = [EXP_1, EXP_5, EXP_15];
const SAMPLE_DELAY: c_ulong = 10;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    GetEntry = 0,
    GetRead = 1,
    GetCompute = 2,
    GetWrite = 3,
    GetReturn = 4,
    FoldEntry = 5,
    FoldSnapshot = 6,
    FoldCompute = 7,
    FoldStore = 8,
    FoldReturn = 9,
    GlobalEntry = 10,
    GlobalTime = 11,
    GlobalNohzTake = 12,
    GlobalNohzAdd = 13,
    GlobalTasks = 14,
    GlobalCompute = 15,
    GlobalStore = 16,
    GlobalUpdate = 17,
    GlobalNohzCheck = 18,
    GlobalCatchup = 19,
    GlobalFlip = 20,
    GlobalReturn = 21,
    TickEntry = 22,
    TickSnapshot = 23,
    TickTime = 24,
    TickFold = 25,
    TickTasks = 26,
    TickUpdate = 27,
    TickStore = 28,
    TickReturn = 29,
    CatchupTime = 30,
    Complete = 31,
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
const STAGE_COUNT: usize = 32;
#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

type RqState = bindings::rust_sched_load_rq_state;
type FoldResult = bindings::rust_sched_load_fold_result;
type GlobalResult = bindings::rust_sched_load_global_result;
type CatchupResult = bindings::rust_sched_load_catchup_result;
type TickResult = bindings::rust_sched_load_tick_result;

fn record_index(stage: u32) {
    #[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
    if (stage as usize) < STAGE_COUNT {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_SCHED_LOADAVG_KUNIT_TEST))]
    let _ = stage;
}

fn record(stage: Stage) {
    record_index(stage as u32);
}

fn injected_failure(stage: u32) -> bool {
    #[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    false
}

fn time_before(now: c_ulong, target: c_ulong) -> bool {
    (now.wrapping_sub(target) as c_long) < 0
}

fn calc_load(load: c_ulong, exp: c_ulong, active: c_ulong) -> c_ulong {
    let mut newload = load
        .wrapping_mul(exp)
        .wrapping_add(active.wrapping_mul(FIXED_1.wrapping_sub(exp)));
    if active >= load {
        newload = newload.wrapping_add(FIXED_1 - 1);
    }

    newload / FIXED_1
}

fn fixed_power(mut base: c_ulong, mut periods: c_uint) -> c_ulong {
    let mut result = FIXED_1;

    while periods != 0 {
        if periods & 1 != 0 {
            result = result.wrapping_mul(base).wrapping_add(FIXED_1 >> 1) >> FSHIFT;
        }

        periods >>= 1;
        if periods == 0 {
            break;
        }

        base = base.wrapping_mul(base).wrapping_add(FIXED_1 >> 1) >> FSHIFT;
    }

    result
}

fn calc_load_n(load: c_ulong, exp: c_ulong, active: c_ulong, periods: c_uint) -> c_ulong {
    calc_load(load, fixed_power(exp, periods), active)
}

fn fold_state(
    nr_running: c_uint,
    nr_uninterruptible: c_ulong,
    adjust: c_long,
    active: c_long,
) -> FoldResult {
    let nr_active = (nr_running as c_long)
        .wrapping_sub(adjust)
        .wrapping_add(nr_uninterruptible as c_long);

    if nr_active == active {
        FoldResult { delta: 0, active }
    } else {
        FoldResult {
            delta: nr_active.wrapping_sub(active),
            active: nr_active,
        }
    }
}

fn scaled_tasks(tasks: c_long) -> c_ulong {
    if tasks > 0 {
        (tasks as c_ulong).wrapping_mul(FIXED_1)
    } else {
        0
    }
}

fn sample_state(
    sample_window: c_ulong,
    tasks: c_long,
    avenrun: &[c_ulong; 3],
    period: c_ulong,
) -> GlobalResult {
    let active = scaled_tasks(tasks);
    let mut updated = [0; 3];

    for (index, exp) in EXPONENTIALS.iter().enumerate() {
        updated[index] = calc_load(avenrun[index], *exp, active);
    }

    GlobalResult {
        avenrun: updated,
        update: sample_window.wrapping_add(period),
    }
}

fn catchup_state(
    sample_window: c_ulong,
    now: c_ulong,
    tasks: c_long,
    avenrun: &[c_ulong; 3],
    period: c_ulong,
) -> CatchupResult {
    let mut result = CatchupResult {
        updated: false,
        periods: 0,
        avenrun: *avenrun,
        update: sample_window,
    };

    if time_before(now, sample_window.wrapping_add(SAMPLE_DELAY)) {
        return result;
    }

    let behind = now.wrapping_sub(sample_window).wrapping_sub(SAMPLE_DELAY);
    let periods = 1 + behind / period;
    let active = scaled_tasks(tasks);
    let periods_u32 = periods as c_uint;

    result.updated = true;
    result.periods = periods;
    for (index, exp) in EXPONENTIALS.iter().enumerate() {
        result.avenrun[index] = calc_load_n(avenrun[index], *exp, active, periods_u32);
    }
    result.update = sample_window.wrapping_add(periods.wrapping_mul(period));
    result
}

fn tick_state(
    now: c_ulong,
    update: c_ulong,
    nr_running: c_uint,
    nr_uninterruptible: c_ulong,
    active: c_long,
    period: c_ulong,
) -> TickResult {
    if time_before(now, update) {
        return TickResult {
            due: false,
            delta: 0,
            active,
            update,
        };
    }

    let fold = fold_state(nr_running, nr_uninterruptible, 0, active);
    TickResult {
        due: true,
        delta: fold.delta,
        active: fold.active,
        update: update.wrapping_add(period),
    }
}

fn rq_snapshot(rq: *mut bindings::rq) -> RqState {
    let mut state = core::mem::MaybeUninit::<RqState>::uninit();

    // SAFETY: The caller guarantees that `rq` remains live, and the helper
    // initializes every field of `state`.
    unsafe {
        bindings::rust_helper_sched_load_rq_snapshot(rq, state.as_mut_ptr());
        state.assume_init()
    }
}

fn avenrun_snapshot() -> [c_ulong; 3] {
    // SAFETY: The helper reads one element of the shared global load array.
    unsafe {
        [
            bindings::rust_helper_sched_load_avenrun_read(0),
            bindings::rust_helper_sched_load_avenrun_read(1),
            bindings::rust_helper_sched_load_avenrun_read(2),
        ]
    }
}

fn publish_avenrun(avenrun: &[c_ulong; 3]) {
    for (index, load) in avenrun.iter().enumerate() {
        // SAFETY: Rust owns the global load transition and writes a valid
        // array index selected by this loop.
        unsafe {
            bindings::rust_helper_sched_load_avenrun_write(index as u32, *load);
        }
    }
}

/// Copies and scales the global load-average array.
///
/// # Safety
///
/// `loads` must point to writable storage for three `unsigned long` values.
#[export]
unsafe extern "C" fn get_avenrun(loads: *mut c_ulong, offset: c_ulong, shift: c_int) {
    record(Stage::GetEntry);
    let current = avenrun_snapshot();
    record(Stage::GetRead);

    let shift = shift as u32;
    for (index, load) in current.iter().enumerate() {
        let value = load.wrapping_add(offset).wrapping_shl(shift);
        record(Stage::GetCompute);
        // SAFETY: The caller guarantees space for three array elements.
        unsafe { ptr::write(loads.add(index), value) };
        record(Stage::GetWrite);
    }

    record(Stage::GetReturn);
    record(Stage::Complete);
}

/// Folds one runqueue's active-task delta into its load sample state.
///
/// # Safety
///
/// `rq` must remain live. The caller must hold the runqueue lock when the
/// scheduler requires it.
#[export]
unsafe extern "C" fn calc_load_fold_active(rq: *mut bindings::rq, adjust: c_long) -> c_long {
    record(Stage::FoldEntry);
    let state = rq_snapshot(rq);
    record(Stage::FoldSnapshot);

    let result = fold_state(
        state.nr_running,
        state.nr_uninterruptible,
        adjust,
        state.calc_load_active,
    );
    record(Stage::FoldCompute);

    if result.active != state.calc_load_active {
        // SAFETY: The caller guarantees that `rq` remains writable.
        unsafe { bindings::rust_helper_sched_load_rq_set_active(rq, result.active) };
    }
    record(Stage::FoldStore);
    record(Stage::FoldReturn);
    record(Stage::Complete);

    result.delta
}

/// Advances the global load average after all CPU samples are ready.
#[export]
extern "C" fn calc_global_load() {
    record(Stage::GlobalEntry);

    // SAFETY: These helpers read or update shared global load state.
    let now = unsafe { bindings::rust_helper_sched_load_now() };
    // SAFETY: The helper reads the published sample window.
    let sample_window = unsafe { bindings::rust_helper_sched_load_update_read() };
    record(Stage::GlobalTime);
    if time_before(now, sample_window.wrapping_add(SAMPLE_DELAY)) {
        record(Stage::GlobalReturn);
        record(Stage::Complete);
        return;
    }

    // SAFETY: The helper atomically removes the completed NO_HZ contribution.
    let delta = unsafe { bindings::rust_helper_sched_load_nohz_take() };
    record(Stage::GlobalNohzTake);
    if delta != 0 {
        // SAFETY: The helper atomically adds the completed contribution.
        unsafe { bindings::rust_helper_sched_load_tasks_add(delta) };
    }
    record(Stage::GlobalNohzAdd);

    // SAFETY: The helper reads the global active-task accumulator.
    let tasks = unsafe { bindings::rust_helper_sched_load_tasks_read() };
    record(Stage::GlobalTasks);
    let current = avenrun_snapshot();
    // SAFETY: The helper reads the configured load period.
    let period = unsafe { bindings::rust_helper_sched_load_period() };
    let result = sample_state(sample_window, tasks, &current, period);
    record(Stage::GlobalCompute);

    publish_avenrun(&result.avenrun);
    record(Stage::GlobalStore);
    // SAFETY: Rust completed the sample transition before publishing it.
    unsafe { bindings::rust_helper_sched_load_update_write(result.update) };
    record(Stage::GlobalUpdate);

    // SAFETY: The helpers read live time and state for the NO_HZ catch-up.
    let catchup_now = unsafe { bindings::rust_helper_sched_load_now() };
    // SAFETY: The helper reads the sample window Rust just published.
    let catchup_window = unsafe { bindings::rust_helper_sched_load_update_read() };
    // SAFETY: The helper reads the global active-task accumulator.
    let catchup_tasks = unsafe { bindings::rust_helper_sched_load_tasks_read() };
    record(Stage::GlobalNohzCheck);

    let catchup = catchup_state(
        catchup_window,
        catchup_now,
        catchup_tasks,
        &avenrun_snapshot(),
        period,
    );
    record(Stage::GlobalCatchup);
    if catchup.updated {
        publish_avenrun(&catchup.avenrun);
        // SAFETY: Catch-up arithmetic selected the next sample window.
        unsafe { bindings::rust_helper_sched_load_update_write(catchup.update) };
    }

    // SAFETY: The helper applies the write barrier and flips the NO_HZ index.
    unsafe { bindings::rust_helper_sched_load_nohz_finish() };
    record(Stage::GlobalFlip);
    record(Stage::GlobalReturn);
    record(Stage::Complete);
}

/// Advances one CPU's load sample and publishes its active-task delta.
///
/// # Safety
///
/// `rq` must remain live. The caller must hold the runqueue lock when the
/// scheduler requires it.
#[export]
unsafe extern "C" fn calc_global_load_tick(rq: *mut bindings::rq) {
    record(Stage::TickEntry);
    let state = rq_snapshot(rq);
    record(Stage::TickSnapshot);

    // SAFETY: These helpers read the current time and configured period.
    let now = unsafe { bindings::rust_helper_sched_load_now() };
    // SAFETY: The helper reads the configured load period.
    let period = unsafe { bindings::rust_helper_sched_load_period() };
    let result = tick_state(
        now,
        state.calc_load_update,
        state.nr_running,
        state.nr_uninterruptible,
        state.calc_load_active,
        period,
    );
    record(Stage::TickTime);
    if !result.due {
        record(Stage::TickReturn);
        record(Stage::Complete);
        return;
    }

    record(Stage::TickFold);
    if result.delta != 0 {
        // SAFETY: The helper atomically adds this CPU's active-task delta.
        unsafe { bindings::rust_helper_sched_load_tasks_add(result.delta) };
    }
    record(Stage::TickTasks);

    // SAFETY: The caller guarantees that `rq` remains writable.
    unsafe {
        bindings::rust_helper_sched_load_rq_set_active(rq, result.active);
        bindings::rust_helper_sched_load_rq_set_update(rq, result.update);
    }
    record(Stage::TickUpdate);
    record(Stage::TickStore);
    record(Stage::TickReturn);
    record(Stage::Complete);
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_calc_load(
    load: c_ulong,
    exp: c_ulong,
    active: c_ulong,
) -> c_ulong {
    record(Stage::Complete);
    calc_load(load, exp, active)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_calc_load_n(
    load: c_ulong,
    exp: c_ulong,
    active: c_ulong,
    periods: c_uint,
) -> c_ulong {
    record(Stage::Complete);
    calc_load_n(load, exp, active, periods)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_time_before(now: c_ulong, target: c_ulong) -> bool {
    record(Stage::CatchupTime);
    time_before(now, target)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_fold(
    nr_running: c_uint,
    nr_uninterruptible: c_ulong,
    adjust: c_long,
    active: c_long,
) -> FoldResult {
    record(Stage::FoldCompute);
    fold_state(nr_running, nr_uninterruptible, adjust, active)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_global(
    sample_window: c_ulong,
    tasks: c_long,
    avenrun: *const c_ulong,
) -> GlobalResult {
    record(Stage::GlobalCompute);
    // SAFETY: The test caller provides three input load values.
    let loads = unsafe { [*avenrun, *avenrun.add(1), *avenrun.add(2)] };
    // SAFETY: The helper reads the configured load period.
    let period = unsafe { bindings::rust_helper_sched_load_period() };
    sample_state(sample_window, tasks, &loads, period)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_catchup(
    sample_window: c_ulong,
    now: c_ulong,
    tasks: c_long,
    avenrun: *const c_ulong,
) -> CatchupResult {
    record(Stage::CatchupTime);
    // SAFETY: The test caller provides three input load values.
    let loads = unsafe { [*avenrun, *avenrun.add(1), *avenrun.add(2)] };
    // SAFETY: The helper reads the configured load period.
    let period = unsafe { bindings::rust_helper_sched_load_period() };
    catchup_state(sample_window, now, tasks, &loads, period)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_tick(
    now: c_ulong,
    update: c_ulong,
    nr_running: c_uint,
    nr_uninterruptible: c_ulong,
    active: c_long,
) -> TickResult {
    record(Stage::TickTime);
    // SAFETY: The helper reads the configured load period.
    let period = unsafe { bindings::rust_helper_sched_load_period() };
    tick_state(now, update, nr_running, nr_uninterruptible, active, period)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_observe_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }

    record_index(stage);
    !injected_failure(stage)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SCHED_LOADAVG_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_load_test_should_fail(stage: u32) -> bool {
    injected_failure(stage)
}
