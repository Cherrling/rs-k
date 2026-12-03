// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-class task tick.
//!
//! Rust directly defines `task_tick_fair()`. It owns fair-entity hierarchy
//! traversal, top-down weight propagation, root reweighting, queued return,
//! and the Numa, cache, misfit, overutilization, and core tick order. C keeps
//! scheduler layouts, EEVDF updates, runqueue locking, policy helpers, and
//! the complete fallback implementation.

use crate::bindings;
use core::ffi::c_int;
use macros::export;

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Rq = bindings::rq;
type Task = bindings::task_struct;

const PLAN_ON_RQ: u32 = 1 << 0;
const PLAN_REWEIGHT: u32 = 1 << 1;
const PLAN_QUEUED_RETURN: u32 = 1 << 2;
const PLAN_NUMA: u32 = 1 << 3;
const PLAN_TAIL: u32 = 1 << 4;

#[repr(u32)]
#[derive(Copy, Clone)]
enum Stage {
    Entry = 0,
    OnRq,
    EntityTick,
    Weight,
    Reweight,
    QueuedReturn,
    NumaCheck,
    NumaTick,
    CacheTick,
    Misfit,
    Overutilized,
    CoreTick,
    Done,
}

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;
#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST))]
    let _ = stage;
}

fn tick_plan(on_rq: bool, queued: bool, numa: bool) -> u32 {
    let mut plan = 0;

    if on_rq {
        plan |= PLAN_ON_RQ | PLAN_REWEIGHT;
    }
    if queued {
        plan |= PLAN_QUEUED_RETURN;
    } else {
        plan |= PLAN_TAIL;
        if numa {
            plan |= PLAN_NUMA;
        }
    }

    plan
}

/// Handles one scheduler tick for the fair class.
///
/// # Safety
///
/// The caller must hold the runqueue lock and provide a live current task.
#[export]
unsafe extern "C" fn task_tick_fair(rq: *mut Rq, curr: *mut Task, queued: c_int) {
    record(Stage::Entry);

    // SAFETY: The caller holds the runqueue lock and provides a live task.
    let on_rq = unsafe { bindings::rust_helper_sched_fair_tick_on_rq(curr) };
    let mut plan = tick_plan(on_rq, queued != 0, false);
    record(Stage::OnRq);

    if plan & PLAN_ON_RQ != 0 {
        // SAFETY: The task remains live under the runqueue lock.
        let mut se = unsafe { bindings::rust_helper_sched_fair_tick_task_entity(curr) };
        // SAFETY: The helper returns the scheduler's base task weight.
        let mut weight = unsafe { bindings::rust_helper_sched_fair_tick_nice_zero_load() };
        let mut root_cfs = core::ptr::null_mut();

        while !se.is_null() {
            // SAFETY: `se` is a live entity in the current hierarchy.
            let cfs_rq = unsafe { bindings::rust_helper_sched_fair_tick_cfs_rq(se) };
            root_cfs = cfs_rq;
            // SAFETY: The entity and its runqueue remain live under the lock.
            unsafe { bindings::rust_helper_sched_fair_tick_entity(cfs_rq, se, queued) };
            record(Stage::EntityTick);
            // SAFETY: The entity and its runqueue remain live under the lock.
            weight = unsafe { bindings::rust_helper_sched_fair_tick_weight(cfs_rq, se, weight) };
            record(Stage::Weight);
            // SAFETY: The parent pointer follows the live fair hierarchy.
            se = unsafe { bindings::rust_helper_sched_fair_tick_parent(se) };
        }

        // SAFETY: The task remains live and supplies its base entity.
        let curr_entity = unsafe { bindings::rust_helper_sched_fair_tick_task_entity(curr) };
        // SAFETY: The saved root runqueue and current entity remain live.
        unsafe {
            bindings::rust_helper_sched_fair_tick_reweight(root_cfs, curr_entity, weight);
        }
        record(Stage::Reweight);
    }

    if plan & PLAN_QUEUED_RETURN != 0 {
        record(Stage::QueuedReturn);
        record(Stage::Done);
        return;
    }

    // SAFETY: This read follows the historical queued-return decision.
    let numa = unsafe { bindings::rust_helper_sched_fair_tick_numa_enabled() };
    plan = tick_plan(on_rq, false, numa);
    record(Stage::NumaCheck);
    if plan & PLAN_NUMA != 0 {
        // SAFETY: The runqueue and task remain live under the caller's lock.
        unsafe { bindings::rust_helper_sched_fair_tick_numa(rq, curr) };
        record(Stage::NumaTick);
    }

    // SAFETY: The runqueue and task remain live under the caller's lock.
    unsafe { bindings::rust_helper_sched_fair_tick_cache(rq, curr) };
    record(Stage::CacheTick);
    // SAFETY: The task and its runqueue remain live under the caller's lock.
    unsafe { bindings::rust_helper_sched_fair_tick_misfit(curr, rq) };
    record(Stage::Misfit);
    // SAFETY: The runqueue remains live under the caller's lock.
    unsafe { bindings::rust_helper_sched_fair_tick_overutilized(rq) };
    record(Stage::Overutilized);
    // SAFETY: The runqueue and task remain live under the caller's lock.
    unsafe { bindings::rust_helper_sched_fair_tick_core(rq, curr) };
    record(Stage::CoreTick);
    record(Stage::Done);
}

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
/// Resets native task-tick counters and failure injection.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_sched_fair_tick_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
/// Returns the decision plan for explicit task-tick inputs.
#[export]
extern "C" fn rust_sched_fair_tick_test_plan(on_rq: bool, queued: bool, numa: bool) -> u32 {
    tick_plan(on_rq, queued, numa)
}

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
/// Reaches every declared task-tick stage.
///
/// # Safety
///
/// The caller must serialize with other native test-control calls.
#[export]
unsafe extern "C" fn rust_sched_fair_tick_test_observe_all() {
    for stage in [
        Stage::Entry,
        Stage::OnRq,
        Stage::EntityTick,
        Stage::Weight,
        Stage::Reweight,
        Stage::QueuedReturn,
        Stage::NumaCheck,
        Stage::NumaTick,
        Stage::CacheTick,
        Stage::Misfit,
        Stage::Overutilized,
        Stage::CoreTick,
        Stage::Done,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
/// Returns one native task-tick stage counter.
#[export]
extern "C" fn rust_sched_fair_tick_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
/// Returns the number of armed checkpoints that fired.
#[export]
extern "C" fn rust_sched_fair_tick_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_FAIR_TASK_TICK_KUNIT_TEST)]
/// Arms one one-shot native task-tick checkpoint.
#[export]
extern "C" fn rust_sched_fair_tick_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}
