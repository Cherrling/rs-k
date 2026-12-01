// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-class wake affinity.
//!
//! Rust directly defines `wake_wide()` and `wake_affine()`. It owns M:N
//! wake-relationship detection, idle and synchronous placement, capacity-
//! biased load comparison, feature precedence, affinity target fallback, and
//! statistics selection. C keeps scheduler-domain layout, load and capacity
//! reads, idle and cache predicates, runqueue counts, statistics updates, and
//! the complete fallback implementation.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type SchedDomain = bindings::sched_domain;
type Task = bindings::task_struct;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    WideEntry = 1,
    WideComplete = 2,
    IdleFeature = 3,
    IdleComplete = 4,
    WeightFeature = 5,
    WeightComplete = 6,
    Attempt = 7,
    PrevReturn = 8,
    ThisReturn = 9,
}

#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST))]
    let _ = stage;
}

fn wide_decision(mut master: u32, mut slave: u32, factor: c_int) -> bool {
    if master < slave {
        core::mem::swap(&mut master, &mut slave);
    }

    let factor = factor as u32;
    slave >= factor && master >= slave.wrapping_mul(factor)
}

struct IdleInput {
    this_idle: bool,
    shared: bool,
    prev_idle: bool,
    sync: bool,
    sync_runnable: bool,
}

fn idle_decision(input: &IdleInput, this_cpu: c_int, prev_cpu: c_int, no_cpu: c_int) -> c_int {
    if input.this_idle && input.shared {
        return if input.prev_idle { prev_cpu } else { this_cpu };
    }

    if input.sync && input.sync_runnable {
        return this_cpu;
    }

    if input.prev_idle { prev_cpu } else { no_cpu }
}

struct WeightInput {
    this_load: u64,
    prev_load: u64,
    current_load: u64,
    task_load: u64,
    this_capacity: u64,
    prev_capacity: u64,
    imbalance_pct: u32,
    bias: bool,
    sync: bool,
}

fn weight_decision(input: &WeightInput, this_cpu: c_int, no_cpu: c_int) -> c_int {
    let mut this_eff_load = input.this_load as i64;

    if input.sync {
        if input.current_load > input.this_load {
            return this_cpu;
        }
        this_eff_load = this_eff_load.wrapping_sub(input.current_load as i64);
    }

    let task_load = input.task_load as i64;
    this_eff_load = this_eff_load.wrapping_add(task_load);
    if input.bias {
        this_eff_load = this_eff_load.wrapping_mul(100);
    }
    this_eff_load = this_eff_load.wrapping_mul(input.prev_capacity as i64);

    let mut prev_eff_load = (input.prev_load as i64).wrapping_sub(task_load);
    if input.bias {
        let bias = 100 + input.imbalance_pct.wrapping_sub(100) / 2;
        prev_eff_load = prev_eff_load.wrapping_mul(i64::from(bias));
    }
    prev_eff_load = prev_eff_load.wrapping_mul(input.this_capacity as i64);

    if input.sync {
        prev_eff_load = prev_eff_load.wrapping_add(1);
    }

    if this_eff_load < prev_eff_load {
        this_cpu
    } else {
        no_cpu
    }
}

fn target_choice(target: c_int, this_cpu: c_int, prev_cpu: c_int) -> c_int {
    if target != this_cpu {
        prev_cpu
    } else {
        this_cpu
    }
}

/// Resets native fair-wake counters and failure injection.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native fair-wake stage counter.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of failures observed by the production state machine.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one fair-wake stage for the next injected plan failure.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure injection when its stage is reached.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Returns the M:N wake-relationship decision for explicit frequencies.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_wide(master: u32, slave: u32, factor: c_int) -> bool {
    wide_decision(master, slave, factor)
}

/// Returns the idle and synchronous affinity decision for explicit state.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_idle(
    this_idle: bool,
    shared: bool,
    prev_idle: bool,
    sync: bool,
    sync_runnable: bool,
    this_cpu: c_int,
    prev_cpu: c_int,
    no_cpu: c_int,
) -> c_int {
    let input = IdleInput {
        this_idle,
        shared,
        prev_idle,
        sync,
        sync_runnable,
    };

    idle_decision(&input, this_cpu, prev_cpu, no_cpu)
}

/// Returns the capacity-biased load comparison for explicit values.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[allow(clippy::too_many_arguments)]
#[export]
extern "C" fn rust_sched_fair_wake_test_weight(
    this_load: u64,
    prev_load: u64,
    current_load: u64,
    task_load: u64,
    this_capacity: u64,
    prev_capacity: u64,
    imbalance_pct: u32,
    bias: bool,
    sync: bool,
    this_cpu: c_int,
    no_cpu: c_int,
) -> c_int {
    let input = WeightInput {
        this_load,
        prev_load,
        current_load,
        task_load,
        this_capacity,
        prev_capacity,
        imbalance_pct,
        bias,
        sync,
    };

    weight_decision(&input, this_cpu, no_cpu)
}

/// Returns the CPU published by the affinity result policy.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_choice(
    target: c_int,
    this_cpu: c_int,
    prev_cpu: c_int,
) -> c_int {
    target_choice(target, this_cpu, prev_cpu)
}

/// Records one native fair-wake stage for single-CPU injection coverage.
#[cfg(CONFIG_SCHED_FAIR_WAKE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_fair_wake_test_record(stage: u32) {
    if stage < STAGE_COUNT as u32 {
        record(match stage {
            0 => Stage::Entry,
            1 => Stage::WideEntry,
            2 => Stage::WideComplete,
            3 => Stage::IdleFeature,
            4 => Stage::IdleComplete,
            5 => Stage::WeightFeature,
            6 => Stage::WeightComplete,
            7 => Stage::Attempt,
            8 => Stage::PrevReturn,
            _ => Stage::ThisReturn,
        });
    }
}

/// Defines the production M:N wake-relationship decision.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its `pi_lock`.
#[export]
unsafe extern "C" fn wake_wide(task: *mut Task) -> c_int {
    record(Stage::WideEntry);
    // SAFETY: The caller holds the task and its `pi_lock`.
    let master = unsafe { bindings::rust_helper_sched_fair_wake_current_flips() };
    // SAFETY: The wakee remains live under `pi_lock`.
    let slave = unsafe { bindings::rust_helper_sched_fair_wake_task_flips(task) };
    // SAFETY: The caller runs on the CPU whose LLC size applies.
    let factor = unsafe { bindings::rust_helper_sched_fair_wake_llc_size() };
    let wide = wide_decision(master, slave, factor);
    record(Stage::WideComplete);

    wide.into()
}

/// Defines the production fair-class affine wake placement decision.
///
/// # Safety
///
/// `sd`, `p`, and the current task must remain live. Both CPUs must belong to
/// the scheduler domain and the wakee affinity mask. The caller must hold the
/// wakee `pi_lock`.
#[export]
unsafe extern "C" fn wake_affine(
    sd: *mut SchedDomain,
    p: *mut Task,
    this_cpu: c_int,
    prev_cpu: c_int,
    sync: c_int,
) -> c_int {
    record(Stage::Entry);
    // SAFETY: CPU identifiers are bounded by the live CPU mask.
    let no_cpu = unsafe { bindings::rust_helper_sched_fair_wake_nr_cpumask_bits() };
    let mut target = no_cpu;

    // SAFETY: Scheduling features are process-global immutable state.
    if unsafe { bindings::rust_helper_sched_fair_wake_idle_feature() } {
        record(Stage::IdleFeature);
        // SAFETY: CPU identifiers are bounded by the live CPU mask.
        let this_idle = unsafe { bindings::rust_helper_sched_fair_wake_idle_cpu(this_cpu) };
        // SAFETY: Both CPUs are valid and their cache topology is stable.
        let shared =
            unsafe { bindings::rust_helper_sched_fair_wake_share_cache(this_cpu, prev_cpu) };
        // SAFETY: CPU identifiers are bounded by the live CPU mask.
        let prev_idle = unsafe { bindings::rust_helper_sched_fair_wake_idle_cpu(prev_cpu) };
        // SAFETY: The synchronous runqueue count is read only for the sync path.
        let sync_runnable = sync != 0
            && !(this_idle && shared)
            && unsafe { bindings::rust_helper_sched_fair_wake_sync_runnable(this_cpu) };

        let input = IdleInput {
            this_idle,
            shared,
            prev_idle,
            sync: sync != 0,
            sync_runnable,
        };

        target = idle_decision(&input, this_cpu, prev_cpu, no_cpu);
        record(Stage::IdleComplete);
    }

    // SAFETY: Scheduling features are process-global immutable state.
    if target == no_cpu && unsafe { bindings::rust_helper_sched_fair_wake_weight_feature() } {
        record(Stage::WeightFeature);
        let current_load = if sync != 0 {
            // SAFETY: `current` is valid on this CPU and the helper only reads
            // its load.
            unsafe { bindings::rust_helper_sched_fair_wake_current_load() }
        } else {
            0
        };
        let input = WeightInput {
            // SAFETY: Scheduler-domain loads are read with the existing
            // lockless scheduler primitive.
            this_load: unsafe { bindings::rust_helper_sched_fair_wake_cpu_load(this_cpu) },
            // SAFETY: Scheduler-domain loads are read with the existing
            // lockless scheduler primitive.
            prev_load: unsafe { bindings::rust_helper_sched_fair_wake_cpu_load(prev_cpu) },
            current_load,
            // SAFETY: The wakee remains live under `pi_lock`.
            task_load: unsafe { bindings::rust_helper_sched_fair_wake_task_load(p) },
            // SAFETY: CPU identifiers are bounded by the live CPU mask.
            this_capacity: unsafe { bindings::rust_helper_sched_fair_wake_capacity(this_cpu) },
            // SAFETY: CPU identifiers are bounded by the live CPU mask.
            prev_capacity: unsafe { bindings::rust_helper_sched_fair_wake_capacity(prev_cpu) },
            // SAFETY: The scheduler domain remains live for this call.
            imbalance_pct: unsafe { bindings::rust_helper_sched_fair_wake_imbalance_pct(sd) },
            // SAFETY: Scheduling features are process-global immutable state.
            bias: unsafe { bindings::rust_helper_sched_fair_wake_bias_feature() },
            sync: sync != 0,
        };
        target = weight_decision(&input, this_cpu, no_cpu);
        record(Stage::WeightComplete);
    }

    // SAFETY: The wakee remains live under `pi_lock`.
    unsafe { bindings::rust_helper_sched_fair_wake_stats_attempt(p) };
    record(Stage::Attempt);
    let result = target_choice(target, this_cpu, prev_cpu);
    if target != this_cpu {
        record(Stage::PrevReturn);
        return result;
    }

    // SAFETY: The scheduler domain and wakee remain live for this call.
    unsafe { bindings::rust_helper_sched_fair_wake_stats_move(sd, p) };
    record(Stage::ThisReturn);
    result
}
