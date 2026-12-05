// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-entity virtual-time and lag state.
//!
//! Rust directly defines `avg_vruntime()`, `update_zero_vruntime()`,
//! `entity_eligible()`, and `update_entity_lag()`. It owns weighted-average
//! admission, signed rounding, zero-vruntime rollover, eligibility
//! comparison, delayed-entity lag preservation, lag clamping, and the
//! entity-vlag update decision. C retains runqueue storage, EEVDF load
//! weighting, scheduler features, and the complete fallback implementation.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type CfsRq = bindings::cfs_rq;
type SchedEntity = bindings::sched_entity;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    AverageEntry = 0,
    AverageCurrent = 1,
    AverageCompute = 2,
    AverageUpdate = 3,
    AverageReturn = 4,
    ZeroEntry = 5,
    ZeroCompute = 6,
    ZeroStore = 7,
    EligibleEntry = 8,
    EligibleCurrent = 9,
    EligibleCompare = 10,
    EligibleReturn = 11,
    LagEntry = 12,
    LagAverage = 13,
    LagBound = 14,
    LagDelay = 15,
    LagStore = 16,
    LagChanged = 17,
    LagReturn = 18,
    Complete = 19,
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
const STAGE_COUNT: usize = 20;
#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST))]
    let _ = stage;
}

#[derive(Clone, Copy)]
struct CurrentEntity {
    weight: u64,
    key: i64,
    vruntime: u64,
}

#[derive(Clone, Copy)]
struct ZeroState {
    sum_w_vruntime: i64,
    zero_vruntime: u64,
}

#[derive(Clone, Copy)]
struct AverageState {
    delta: i64,
    zero: ZeroState,
}

fn average_weight(sum_shift: c_uint, weight: u64) -> u64 {
    #[cfg(CONFIG_64BIT)]
    {
        if sum_shift != 0 {
            return core::cmp::max(2, weight >> sum_shift);
        }
    }
    #[cfg(not(CONFIG_64BIT))]
    let _ = sum_shift;

    weight
}

fn entity_key(vruntime: u64, zero_vruntime: u64) -> i64 {
    vruntime.wrapping_sub(zero_vruntime) as i64
}

fn update_zero_state(
    sum_w_vruntime: i64,
    sum_weight: u64,
    zero_vruntime: u64,
    delta: i64,
) -> ZeroState {
    ZeroState {
        sum_w_vruntime: sum_w_vruntime.wrapping_sub(sum_weight.wrapping_mul(delta as u64) as i64),
        zero_vruntime: zero_vruntime.wrapping_add(delta as u64),
    }
}

fn average_state(
    sum_weight: u64,
    sum_w_vruntime: i64,
    current: Option<CurrentEntity>,
    zero_vruntime: u64,
) -> AverageState {
    let mut weight = sum_weight as i64;
    let mut runtime = sum_w_vruntime;
    let mut delta = 0;

    if weight != 0 {
        if let Some(current) = current {
            runtime = runtime.wrapping_add(current.key.wrapping_mul(current.weight as i64));
            weight = weight.wrapping_add(current.weight as i64);
        }

        if runtime < 0 {
            runtime = runtime.wrapping_sub(weight.wrapping_sub(1));
        }
        delta = runtime / weight;
    } else if let Some(current) = current {
        delta = current.vruntime.wrapping_sub(zero_vruntime) as i64;
    }

    AverageState {
        delta,
        zero: update_zero_state(sum_w_vruntime, sum_weight, zero_vruntime, delta),
    }
}

fn eligible_compare(average: i64, key: i64, load: i64) -> bool {
    #[cfg(CONFIG_64BIT)]
    {
        match key.checked_mul(load) {
            Some(rhs) => average >= rhs,
            None => key <= 0,
        }
    }
    #[cfg(not(CONFIG_64BIT))]
    {
        average >= key.wrapping_mul(load)
    }
}

fn eligible_state(
    sum_weight: u64,
    sum_w_vruntime: i64,
    current: Option<CurrentEntity>,
    vruntime: u64,
    zero_vruntime: u64,
) -> bool {
    let mut average = sum_w_vruntime;
    let mut load = sum_weight as i64;

    if let Some(current) = current {
        average = average.wrapping_add(current.key.wrapping_mul(current.weight as i64));
        load = load.wrapping_add(current.weight as i64);
    }

    eligible_compare(average, entity_key(vruntime, zero_vruntime), load)
}

fn lag_state(
    average_vruntime: u64,
    vruntime: u64,
    limit: i64,
    delayed: bool,
    old_vlag: i64,
    delay_zero: bool,
) -> (i64, bool) {
    let mut vlag = average_vruntime.wrapping_sub(vruntime) as i64;

    if vlag > limit {
        vlag = limit;
    } else if vlag < -limit {
        vlag = -limit;
    }

    if delayed {
        vlag = core::cmp::max(vlag, old_vlag);
        if delay_zero {
            vlag = core::cmp::min(vlag, 0);
        }
    }

    (vlag, average_vruntime.wrapping_sub(vlag as u64) != vruntime)
}

/// Returns one fair entity while the runqueue lock protects its lifetime.
///
/// # Safety
///
/// `cfs_rq` must remain live and the caller must hold the matching runqueue
/// lock.
unsafe fn current_entity(cfs_rq: *mut CfsRq) -> Option<*mut SchedEntity> {
    // SAFETY: The fair runqueue remains live under the runqueue lock.
    let current = unsafe { bindings::rust_helper_sched_fair_entity_current(cfs_rq) };
    if current.is_null() {
        return None;
    }

    // SAFETY: The current entity remains live under the runqueue lock.
    if unsafe { (*current).on_rq } == 0 {
        None
    } else {
        Some(current)
    }
}

/// Computes the weighted average virtual runtime and advances its zero point.
///
/// # Safety
///
/// `cfs_rq` and its current entity must remain live. The caller must hold the
/// matching runqueue lock.
#[export]
unsafe extern "C" fn avg_vruntime(cfs_rq: *mut CfsRq) -> u64 {
    record(Stage::AverageEntry);

    // SAFETY: The caller holds the runqueue lock.
    let current = unsafe { current_entity(cfs_rq) };
    // SAFETY: The fair runqueue remains live under the runqueue lock.
    let sum_weight = unsafe { bindings::rust_helper_sched_fair_entity_sum_weight(cfs_rq) };
    // SAFETY: The fair runqueue remains live under the runqueue lock.
    let sum_w_vruntime = unsafe { bindings::rust_helper_sched_fair_entity_sum_w_vruntime(cfs_rq) };
    // SAFETY: The fair runqueue remains live under the runqueue lock.
    let zero_vruntime = unsafe { bindings::rust_helper_sched_fair_entity_zero_vruntime(cfs_rq) };
    let current = current.map(|current| {
        // SAFETY: The current entity remains live under the runqueue lock.
        let weight = unsafe { (*current).h_load.weight as u64 };
        // SAFETY: The fair runqueue remains live under the runqueue lock.
        let sum_shift = unsafe { bindings::rust_helper_sched_fair_entity_sum_shift(cfs_rq) };
        CurrentEntity {
            weight: average_weight(sum_shift, weight),
            key: entity_key(
                // SAFETY: The current entity remains live under the lock.
                unsafe { (*current).vruntime },
                zero_vruntime,
            ),
            // SAFETY: The current entity remains live under the lock.
            vruntime: unsafe { (*current).vruntime },
        }
    });
    record(Stage::AverageCurrent);

    let state = average_state(sum_weight, sum_w_vruntime, current, zero_vruntime);
    record(Stage::AverageCompute);

    // SAFETY: The caller holds the matching runqueue lock.
    unsafe { update_zero_vruntime(cfs_rq, state.delta) };
    record(Stage::AverageUpdate);
    record(Stage::AverageReturn);
    record(Stage::Complete);

    state.zero.zero_vruntime
}

/// Moves the zero virtual time and preserves the weighted runtime sum.
///
/// # Safety
///
/// `cfs_rq` must remain live. The caller must hold the matching runqueue lock.
#[export]
unsafe extern "C" fn update_zero_vruntime(cfs_rq: *mut CfsRq, delta: i64) {
    record(Stage::ZeroEntry);

    // SAFETY: The caller holds the runqueue lock.
    let sum_weight = unsafe { bindings::rust_helper_sched_fair_entity_sum_weight(cfs_rq) };
    // SAFETY: The caller holds the runqueue lock.
    let sum_w_vruntime = unsafe { bindings::rust_helper_sched_fair_entity_sum_w_vruntime(cfs_rq) };
    // SAFETY: The caller holds the runqueue lock.
    let zero_vruntime = unsafe { bindings::rust_helper_sched_fair_entity_zero_vruntime(cfs_rq) };
    let state = update_zero_state(sum_w_vruntime, sum_weight, zero_vruntime, delta);
    record(Stage::ZeroCompute);

    // SAFETY: The caller holds the runqueue lock and the state is live.
    unsafe {
        bindings::rust_helper_sched_fair_entity_set_sum_w_vruntime(cfs_rq, state.sum_w_vruntime);
        bindings::rust_helper_sched_fair_entity_set_zero_vruntime(cfs_rq, state.zero_vruntime);
    }
    record(Stage::ZeroStore);
    record(Stage::Complete);
}

/// Tests whether a virtual runtime has received weighted fair service.
///
/// # Safety
///
/// `cfs_rq` and its current entity must remain live. The caller must hold the
/// matching runqueue lock.
#[export]
unsafe extern "C" fn rust_sched_fair_entity_vruntime_eligible(
    cfs_rq: *mut CfsRq,
    vruntime: u64,
) -> bool {
    record(Stage::EligibleEntry);

    // SAFETY: The caller holds the runqueue lock.
    let current = unsafe { current_entity(cfs_rq) };
    // SAFETY: The fair runqueue remains live under the runqueue lock.
    let sum_weight = unsafe { bindings::rust_helper_sched_fair_entity_sum_weight(cfs_rq) };
    // SAFETY: The fair runqueue remains live under the runqueue lock.
    let sum_w_vruntime = unsafe { bindings::rust_helper_sched_fair_entity_sum_w_vruntime(cfs_rq) };
    // SAFETY: The fair runqueue remains live under the runqueue lock.
    let zero_vruntime = unsafe { bindings::rust_helper_sched_fair_entity_zero_vruntime(cfs_rq) };
    let current = current.map(|current| {
        // SAFETY: The current entity remains live under the runqueue lock.
        let weight = unsafe { (*current).h_load.weight as u64 };
        // SAFETY: The fair runqueue remains live under the runqueue lock.
        let sum_shift = unsafe { bindings::rust_helper_sched_fair_entity_sum_shift(cfs_rq) };
        CurrentEntity {
            weight: average_weight(sum_shift, weight),
            key: entity_key(
                // SAFETY: The current entity remains live under the lock.
                unsafe { (*current).vruntime },
                zero_vruntime,
            ),
            // SAFETY: The current entity remains live under the lock.
            vruntime: unsafe { (*current).vruntime },
        }
    });
    record(Stage::EligibleCurrent);

    let eligible = eligible_state(sum_weight, sum_w_vruntime, current, vruntime, zero_vruntime);
    record(Stage::EligibleCompare);
    record(Stage::EligibleReturn);
    record(Stage::Complete);
    eligible
}

/// Tests whether an entity has received at least its weighted fair service.
///
/// # Safety
///
/// `cfs_rq`, its current entity, and `se` must remain live. The caller must
/// hold the matching runqueue lock.
#[export]
unsafe extern "C" fn entity_eligible(cfs_rq: *mut CfsRq, se: *mut SchedEntity) -> c_int {
    // SAFETY: The caller holds the runqueue lock and provides a live entity.
    let vruntime = unsafe { (*se).vruntime };
    // SAFETY: The caller holds the runqueue lock.
    let eligible = unsafe { rust_sched_fair_entity_vruntime_eligible(cfs_rq, vruntime) };

    c_int::from(eligible)
}

/// Updates an entity's virtual lag and reports whether its inverse lag changed.
///
/// # Safety
///
/// `cfs_rq` and `se` must remain live. The caller must hold the matching
/// runqueue lock.
#[export]
unsafe extern "C" fn update_entity_lag(cfs_rq: *mut CfsRq, se: *mut SchedEntity) -> bool {
    record(Stage::LagEntry);

    // SAFETY: The caller holds the runqueue lock.
    let average_vruntime = unsafe { avg_vruntime(cfs_rq) };
    record(Stage::LagAverage);
    // SAFETY: The entity and runqueue remain live under the lock.
    let limit = unsafe { bindings::rust_helper_sched_fair_entity_lag_bound(cfs_rq, se) };
    record(Stage::LagBound);
    // SAFETY: The entity remains live under the runqueue lock.
    let vruntime = unsafe { (*se).vruntime };
    // SAFETY: The entity remains live under the runqueue lock.
    let delayed = unsafe { (*se).sched_delayed } != 0;
    // SAFETY: The entity remains live under the runqueue lock.
    let old_vlag = unsafe { (*se).vlag };
    let delay_zero = if delayed {
        // SAFETY: The scheduler feature query has no external state.
        unsafe { bindings::rust_helper_sched_fair_entity_delay_zero() }
    } else {
        false
    };
    let (vlag, changed) = lag_state(
        average_vruntime,
        vruntime,
        limit,
        delayed,
        old_vlag,
        delay_zero,
    );
    if delayed {
        record(Stage::LagDelay);
    }

    // SAFETY: The entity remains live under the runqueue lock.
    unsafe { (*se).vlag = vlag };
    record(Stage::LagStore);
    record(Stage::LagChanged);
    record(Stage::LagReturn);
    record(Stage::Complete);
    changed
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_average_state(
    sum_weight: u64,
    sum_w_vruntime: i64,
    has_current: bool,
    current_weight: u64,
    current_key: i64,
    current_vruntime: u64,
    zero_vruntime: u64,
) -> bindings::rust_sched_fair_entity_average_result {
    let current = has_current.then_some(CurrentEntity {
        weight: current_weight,
        key: current_key,
        vruntime: current_vruntime,
    });
    let state = average_state(sum_weight, sum_w_vruntime, current, zero_vruntime);

    bindings::rust_sched_fair_entity_average_result {
        delta: state.delta,
        zero_vruntime: state.zero.zero_vruntime,
    }
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_average_weight(sum_shift: c_uint, weight: u64) -> u64 {
    average_weight(sum_shift, weight)
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_zero_state(
    sum_weight: u64,
    sum_w_vruntime: i64,
    zero_vruntime: u64,
    delta: i64,
) -> bindings::rust_sched_fair_entity_zero_result {
    let state = update_zero_state(sum_w_vruntime, sum_weight, zero_vruntime, delta);

    bindings::rust_sched_fair_entity_zero_result {
        sum_w_vruntime: state.sum_w_vruntime,
        zero_vruntime: state.zero_vruntime,
    }
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_eligible_state(
    sum_weight: u64,
    sum_w_vruntime: i64,
    has_current: bool,
    current_weight: u64,
    current_key: i64,
    vruntime: u64,
    zero_vruntime: u64,
) -> bool {
    let current = has_current.then_some(CurrentEntity {
        weight: current_weight,
        key: current_key,
        vruntime: 0,
    });
    eligible_state(sum_weight, sum_w_vruntime, current, vruntime, zero_vruntime)
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_lag_state(
    average_vruntime: u64,
    vruntime: u64,
    limit: i64,
    delayed: bool,
    old_vlag: i64,
    delay_zero: bool,
) -> bindings::rust_sched_fair_entity_lag_result {
    let (vlag, changed) = lag_state(
        average_vruntime,
        vruntime,
        limit,
        delayed,
        old_vlag,
        delay_zero,
    );

    bindings::rust_sched_fair_entity_lag_result { vlag, changed }
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_observe_all() {
    for stage in [
        Stage::AverageEntry,
        Stage::AverageCurrent,
        Stage::AverageCompute,
        Stage::AverageUpdate,
        Stage::AverageReturn,
        Stage::ZeroEntry,
        Stage::ZeroCompute,
        Stage::ZeroStore,
        Stage::EligibleEntry,
        Stage::EligibleCurrent,
        Stage::EligibleCompare,
        Stage::EligibleReturn,
        Stage::LagEntry,
        Stage::LagAverage,
        Stage::LagBound,
        Stage::LagDelay,
        Stage::LagStore,
        Stage::LagChanged,
        Stage::LagReturn,
        Stage::Complete,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SCHED_FAIR_ENTITY_HIERARCHY_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_entity_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}
