// SPDX-License-Identifier: GPL-2.0-only

//! Native real-time wake placement and task pickup.
//!
//! Rust directly defines `select_task_rq_rt()` and `pick_task_rt()`. It owns
//! wake validation, current and donor state decisions, capacity-motivated
//! migration, destination-priority admission, RT runnable decisions, and the
//! hierarchical RT entity traversal. C keeps cpupri and lowest-priority CPU
//! selection, runqueue and RT queue layout, priority bitmaps, entity lists,
//! capacity and affinity predicates, RCU, locks, accounting, balancing, and
//! the complete fallback implementation.

use crate::bindings;
use crate::ffi::c_int;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type Task = bindings::task_struct;
type WakeupState = bindings::rust_sched_rt_wakeup_state;

const NO_CPU: c_int = -1;
const WAKE_TTWU: c_int = bindings::RUST_SCHED_RT_WAKE_TTWU as c_int;
const WAKE_FORK: c_int = bindings::RUST_SCHED_RT_WAKE_FORK as c_int;

const PICK_IDLE: u32 = bindings::RUST_SCHED_RT_PICK_IDLE;
const PICK_DESCEND: u32 = bindings::RUST_SCHED_RT_PICK_DESCEND;
const PICK_TASK: u32 = bindings::RUST_SCHED_RT_PICK_TASK;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    WakeDefault = 1,
    WakeSnapshot = 2,
    WakeSearch = 3,
    WakeTarget = 4,
    WakeComplete = 5,
    PickEntry = 6,
    PickRunnable = 7,
    PickEntity = 8,
    PickDescend = 9,
    PickTask = 10,
    PickIdle = 11,
    Complete = 12,
}

#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST))]
    let _ = stage;
}

fn wakeup_requested(flags: c_int) -> bool {
    flags & (WAKE_TTWU | WAKE_FORK) != 0
}

fn wakeup_search_needed(
    wakeup: bool,
    curr_present: bool,
    donor_rt: bool,
    curr_nr_cpus_allowed: c_int,
    donor_prio: c_int,
    task_prio: c_int,
    target_fits: bool,
) -> bool {
    if !wakeup {
        return false;
    }

    let occupied =
        curr_present && donor_rt && (curr_nr_cpus_allowed < 2 || donor_prio <= task_prio);
    occupied || !target_fits
}

fn target_choice(
    test: bool,
    target: c_int,
    target_fits: bool,
    task_prio: c_int,
    target_highest_prio: c_int,
    cpu: c_int,
) -> c_int {
    if !test && target != NO_CPU && !target_fits {
        return cpu;
    }

    if target != NO_CPU && task_prio < target_highest_prio {
        target
    } else {
        cpu
    }
}

fn pick_plan(runnable: bool, entity_present: bool, group_present: bool) -> u32 {
    if !runnable || !entity_present {
        PICK_IDLE
    } else if group_present {
        PICK_DESCEND
    } else {
        PICK_TASK
    }
}

/// Resets native RT placement and pickup counters and failure injection.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native RT placement or pickup stage counter.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machines.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one RT placement or pickup stage for the next injected failure.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure injection when its stage is reached.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Returns whether RT wake placement must search another runqueue.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_wake_search(
    wakeup: bool,
    curr_present: bool,
    donor_rt: bool,
    curr_nr_cpus_allowed: c_int,
    donor_prio: c_int,
    task_prio: c_int,
    target_fits: bool,
) -> bool {
    wakeup_search_needed(
        wakeup,
        curr_present,
        donor_rt,
        curr_nr_cpus_allowed,
        donor_prio,
        task_prio,
        target_fits,
    )
}

/// Returns the CPU selected after an RT wake search.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_target(
    test: bool,
    target: c_int,
    target_fits: bool,
    task_prio: c_int,
    target_highest_prio: c_int,
    cpu: c_int,
) -> c_int {
    target_choice(
        test,
        target,
        target_fits,
        task_prio,
        target_highest_prio,
        cpu,
    )
}

/// Returns the next RT pickup action for explicit queue state.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_pick_plan(
    runnable: bool,
    entity_present: bool,
    group_present: bool,
) -> u32 {
    pick_plan(runnable, entity_present, group_present)
}

/// Records one native RT stage for explicit injection coverage.
#[cfg(CONFIG_SCHED_RT_PLACE_PICK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_test_record(stage: u32) {
    if stage < STAGE_COUNT as u32 {
        record(match stage {
            0 => Stage::Entry,
            1 => Stage::WakeDefault,
            2 => Stage::WakeSnapshot,
            3 => Stage::WakeSearch,
            4 => Stage::WakeTarget,
            5 => Stage::WakeComplete,
            6 => Stage::PickEntry,
            7 => Stage::PickRunnable,
            8 => Stage::PickEntity,
            9 => Stage::PickDescend,
            10 => Stage::PickTask,
            11 => Stage::PickIdle,
            _ => Stage::Complete,
        });
    }
}

/// Defines the production real-time wake placement entry.
///
/// # Safety
///
/// `p` must remain live for the wake placement. `cpu` must identify the
/// requested runqueue. The caller supplies scheduler wake-lock serialization.
#[export]
unsafe extern "C" fn select_task_rq_rt(p: *mut Task, cpu: c_int, flags: c_int) -> c_int {
    record(Stage::Entry);
    if !wakeup_requested(flags) {
        record(Stage::WakeDefault);
        record(Stage::Complete);
        return cpu;
    }

    // SAFETY: The CPU identifier selects a live runqueue for this wake.
    let rq = unsafe { bindings::rust_helper_sched_rt_rq(cpu) };
    let mut state = MaybeUninit::<WakeupState>::uninit();

    // SAFETY: The RCU read-side section keeps the sampled runqueue state live.
    unsafe { bindings::rust_helper_sched_rt_rcu_read_lock() };
    // SAFETY: The helper samples current, donor, and priority state under RCU.
    unsafe { bindings::rust_helper_sched_rt_wakeup_state(rq, p, state.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete wakeup state.
    let state = unsafe { state.assume_init_ref() };
    record(Stage::WakeSnapshot);

    let occupied = !state.curr.is_null()
        && state.donor_rt
        && (state.curr_nr_cpus_allowed < 2 || state.donor_prio <= state.task_prio);
    let target_fits = occupied || {
        // SAFETY: The target CPU and wakee remain live under the caller
        // contract.
        unsafe { bindings::rust_helper_sched_rt_task_fits(p, cpu) }
    };
    let search = wakeup_search_needed(
        true,
        !state.curr.is_null(),
        state.donor_rt,
        state.curr_nr_cpus_allowed,
        state.donor_prio,
        state.task_prio,
        target_fits,
    );
    let mut selected = cpu;

    if search {
        record(Stage::WakeSearch);
        // SAFETY: The wakee remains live and cpupri is consulted under RCU.
        let target = unsafe { bindings::rust_helper_sched_rt_find_lowest_rq(p) };
        let target_valid = target != NO_CPU;
        let target_rejected = if !occupied && target_valid {
            // SAFETY: A valid target and the wakee remain live under RCU.
            !unsafe { bindings::rust_helper_sched_rt_task_fits(p, target) }
        } else {
            false
        };
        let target_highest_prio = if target_valid && !target_rejected {
            // SAFETY: A valid target selects a live destination runqueue.
            unsafe { bindings::rust_helper_sched_rt_highest_prio(target) }
        } else {
            state.task_prio
        };
        record(Stage::WakeTarget);
        selected = target_choice(
            occupied,
            target,
            !target_rejected,
            state.task_prio,
            target_highest_prio,
            cpu,
        );
    }

    // SAFETY: This closes the read-side section opened above.
    unsafe { bindings::rust_helper_sched_rt_rcu_read_unlock() };
    record(Stage::WakeComplete);
    record(Stage::Complete);
    selected
}

/// Defines the production real-time task pickup entry.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its runqueue lock.
#[export]
unsafe extern "C" fn pick_task_rt(rq: *mut Rq, _rf: *mut RqFlags) -> *mut Task {
    record(Stage::PickEntry);
    // SAFETY: The caller holds the runqueue lock across this pickup.
    if !unsafe { bindings::rust_helper_sched_rt_runnable(rq) } {
        record(Stage::PickIdle);
        record(Stage::Complete);
        return core::ptr::null_mut();
    }
    record(Stage::PickRunnable);

    // SAFETY: The caller holds the runqueue lock and the root queue is live.
    let mut entity = unsafe { bindings::rust_helper_sched_rt_root_entity(rq) };
    loop {
        let group = if entity.is_null() {
            core::ptr::null_mut()
        } else {
            // SAFETY: The entity and its group remain live under the runqueue
            // lock.
            unsafe { bindings::rust_helper_sched_rt_entity_group(entity) }
        };
        let plan = pick_plan(true, !entity.is_null(), !group.is_null());

        if plan & PICK_IDLE != 0 {
            record(Stage::PickIdle);
            record(Stage::Complete);
            return core::ptr::null_mut();
        }
        if plan & PICK_DESCEND != 0 {
            record(Stage::PickEntity);
            record(Stage::PickDescend);
            // SAFETY: The selected RT group queue remains live under the
            // runqueue lock.
            entity = unsafe { bindings::rust_helper_sched_rt_next_group_entity(entity) };
            continue;
        }

        debug_assert_ne!(plan & PICK_TASK, 0);
        record(Stage::PickEntity);
        record(Stage::PickTask);
        // SAFETY: The terminal RT entity belongs to a live task and the caller
        // retains the runqueue lock.
        let task = unsafe { bindings::rust_helper_sched_rt_entity_task(entity) };
        record(Stage::Complete);
        return task;
    }
}
