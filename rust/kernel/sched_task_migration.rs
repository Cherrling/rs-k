// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler task migration and affinity fallback control.
//!
//! Rust directly defines `select_fallback_rq()` and `migration_cpu_stop()`.
//! It owns affinity fallback progression, migration request interpretation,
//! pending completion, migrate-disabled handling, retry rearm, and the choice
//! between queue movement, wake-CPU assignment, and completion. C retains
//! scheduler layouts, affinity masks, runqueue and task locks, IRQ state,
//! stop-machine delivery, task movement, topology primitives, scheduling-class
//! affinity callbacks, diagnostics, and complete fallbacks.

use crate::bindings;
use crate::ffi::c_int;
use core::mem::{MaybeUninit, size_of};
use macros::export;

type Cpumask = bindings::cpumask;
type MigrationState = bindings::rust_migration_stop_state;
type RqFlags = bindings::rq_flags;
type Task = bindings::task_struct;

const FALLBACK_CPUSET: u32 = bindings::RUST_SCHED_FALLBACK_CPUSET;
const FALLBACK_POSSIBLE: u32 = bindings::RUST_SCHED_FALLBACK_POSSIBLE;
const FALLBACK_FAIL: u32 = bindings::RUST_SCHED_FALLBACK_FAIL;
const FALLBACK_FORCE: u32 = bindings::RUST_SCHED_FALLBACK_FORCE;

const STOP_FINISH: u32 = bindings::RUST_SCHED_MIGRATION_STOP_FINISH;
const STOP_CLEAR_PENDING: u32 = bindings::RUST_SCHED_MIGRATION_STOP_CLEAR_PENDING;
const STOP_COMPLETE: u32 = bindings::RUST_SCHED_MIGRATION_STOP_COMPLETE;
const STOP_MOVE: u32 = bindings::RUST_SCHED_MIGRATION_STOP_MOVE;
const STOP_WAKE: u32 = bindings::RUST_SCHED_MIGRATION_STOP_WAKE;
const STOP_REARM: u32 = bindings::RUST_SCHED_MIGRATION_STOP_REARM;
const RQ_FLAGS_STORAGE_WORDS: usize =
    (bindings::RQ_FLAGS_SIZE as usize).div_ceil(size_of::<usize>());

/// Selects the next affinity fallback step after the current mask was searched.
fn fallback_failure_plan(stage: u32, cpuset_succeeded: bool) -> u32 {
    if stage == FALLBACK_CPUSET && cpuset_succeeded {
        FALLBACK_POSSIBLE
    } else if stage != FALLBACK_FAIL {
        FALLBACK_FAIL | FALLBACK_FORCE
    } else {
        FALLBACK_FAIL
    }
}

/// Selects whether a successful fallback change must be reported.
fn fallback_reports(stage: u32, task_has_mm: bool, rate_limit: bool) -> bool {
    stage != FALLBACK_CPUSET && task_has_mm && rate_limit
}

/// Searches one CPU mask for a CPU on which the task may run.
///
/// # Safety
///
/// `mask` must remain live and `task` must remain live with affinity access
/// serialized by the caller.
unsafe fn allowed_cpu(task: *mut Task, mask: *const Cpumask) -> Option<c_int> {
    // SAFETY: The mask remains live under the caller's contract.
    let mut cpu = unsafe { bindings::rust_helper_sched_fallback_first_cpu(mask) };
    // SAFETY: The limit helper has no pointer arguments.
    let limit = unsafe { bindings::rust_helper_sched_fallback_nr_cpu_ids() };

    while cpu < limit {
        // SAFETY: The task and mask remain live under the caller's contract.
        if unsafe { bindings::rust_helper_sched_fallback_cpu_allowed(task, cpu) } {
            return Some(cpu);
        }
        // SAFETY: The mask remains live and contains a finite NR_CPUS bitmap.
        cpu = unsafe { bindings::rust_helper_sched_fallback_next_cpu(mask, cpu) };
    }

    None
}

/// Selects a usable CPU after the requested mask became unusable.
///
/// The progression is cpuset fallback, possible-CPU fallback, then the
/// architecture fallback mask. The final step is a fatal scheduler invariant
/// if no allowed CPU appears.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the affinity serialization
/// required by `select_fallback_rq()`.
unsafe fn select_fallback_rq_locked(cpu: c_int, task: *mut Task) -> c_int {
    // SAFETY: The topology helper accepts any valid CPU identifier.
    let nid = unsafe { bindings::rust_helper_sched_fallback_cpu_to_node(cpu) };
    if nid != -1 {
        // SAFETY: A nonnegative node number names a live node mask.
        let node_mask = unsafe { bindings::rust_helper_sched_fallback_node_mask(nid) };
        // SAFETY: The node mask and task remain live under the scheduler's
        // affinity serialization.
        if let Some(dest_cpu) = unsafe { allowed_cpu(task, node_mask) } {
            return dest_cpu;
        }
    }

    let mut stage = FALLBACK_CPUSET;
    loop {
        // SAFETY: The affinity mask and task remain live under the caller's
        // serialization.
        let task_mask = unsafe { bindings::rust_helper_sched_fallback_task_cpus(task) };
        // SAFETY: The task affinity mask remains live during this search.
        if let Some(dest_cpu) = unsafe { allowed_cpu(task, task_mask) } {
            if stage != FALLBACK_CPUSET {
                // SAFETY: The mm check helper only reads the live task.
                let has_mm = unsafe { bindings::rust_helper_sched_fallback_task_has_mm(task) };
                let rate_limited = has_mm
                    // SAFETY: The rate-limit helper has no pointer arguments.
                    && unsafe { bindings::rust_helper_sched_fallback_rate_limit() };
                if fallback_reports(stage, has_mm, rate_limited) {
                    // SAFETY: The task remains live through fallback selection.
                    unsafe { bindings::rust_helper_sched_fallback_report(task, cpu) };
                }
            }
            return dest_cpu;
        }

        let cpuset_succeeded = stage == FALLBACK_CPUSET
            // SAFETY: The cpuset helper updates the task's allowed mask while
            // the caller holds the required affinity serialization.
            && unsafe { bindings::rust_helper_sched_fallback_cpuset(task) };
        let plan = fallback_failure_plan(stage, cpuset_succeeded);

        if plan & FALLBACK_FORCE != 0 {
            // SAFETY: The force helper updates the task's allowed mask while
            // the caller holds the required affinity serialization.
            unsafe { bindings::rust_helper_sched_fallback_set_fallback(task) };
        }
        stage = plan & !FALLBACK_FORCE;

        if plans_fatal_fallback(stage, plan) {
            // SAFETY: This is the original scheduler invariant failure.
            unsafe { bindings::rust_helper_sched_fallback_bug() };
        }
    }
}

/// Returns whether fallback progression reached the terminal invariant.
fn plans_fatal_fallback(stage: u32, plan: u32) -> bool {
    stage == FALLBACK_FAIL && plan & FALLBACK_FORCE == 0
}

/// Selects all migration-stop actions from the state sampled under both locks.
fn migration_plan(
    task_rq_matches: bool,
    pending: bool,
    migration_disabled: bool,
    task_cpu_in_cpus_mask: bool,
    task_cpu_in_cpus_ptr: bool,
    task_on_rq_queued: bool,
) -> u32 {
    if !task_rq_matches {
        if !pending {
            return STOP_FINISH;
        }
        if task_cpu_in_cpus_ptr {
            return STOP_CLEAR_PENDING | STOP_COMPLETE | STOP_FINISH;
        }
        return STOP_REARM;
    }

    if migration_disabled {
        return STOP_FINISH;
    }

    if pending {
        let pending_done = STOP_CLEAR_PENDING | STOP_COMPLETE;
        if task_cpu_in_cpus_mask {
            return pending_done | STOP_FINISH;
        }
        if task_on_rq_queued {
            return pending_done | STOP_MOVE | STOP_FINISH;
        }
        return pending_done | STOP_WAKE | STOP_FINISH;
    }

    if task_on_rq_queued {
        STOP_MOVE | STOP_FINISH
    } else {
        STOP_WAKE | STOP_FINISH
    }
}

/// Selects whether a planned retry is missing its stop-work reservation.
fn migration_warns_before_rearm(rearm: bool, pending_stop_pending: bool) -> bool {
    rearm && !pending_stop_pending
}

/// Executes the migration-stop state machine.
///
/// # Safety
///
/// `data` must point to a live `struct migration_arg` owned by the CPU stopper
/// invocation.
unsafe fn migration_stop(data: *mut core::ffi::c_void) -> c_int {
    let mut state = MaybeUninit::<MigrationState>::uninit();
    let mut rf_storage = [0_usize; RQ_FLAGS_STORAGE_WORDS];
    let rf = rf_storage.as_mut_ptr().cast::<RqFlags>();

    // SAFETY: The helper derives all private migration fields from `data`,
    // initializes the complete state, and initializes `rf` while taking the
    // task pi lock and current runqueue lock.
    unsafe { bindings::rust_helper_migration_stop_begin(data, state.as_mut_ptr(), rf) };
    // SAFETY: The begin helper initialized the complete state and runqueue
    // flags and retained both scheduler locks.
    let state = unsafe { state.assume_init_mut() };

    if state.pending_mismatch {
        // SAFETY: This helper only emits the original scheduler warning.
        unsafe { bindings::rust_helper_migration_stop_warn_pending() };
    }

    let plan = migration_plan(
        state.task_rq_matches,
        !state.pending.is_null(),
        state.migration_disabled,
        state.task_cpu_in_cpus_mask,
        state.task_cpu_in_cpus_ptr,
        state.task_on_rq_queued,
    );
    let complete = plan & STOP_COMPLETE != 0;

    if plan & STOP_CLEAR_PENDING != 0 {
        // SAFETY: The state remains live and both scheduler locks are held.
        unsafe { bindings::rust_helper_migration_clear(state) };
    }

    if plan & STOP_MOVE != 0 {
        // SAFETY: The task is queued on the current runqueue. The helper
        // transfers the runqueue lock to the destination when movement occurs.
        unsafe { bindings::rust_helper_migration_stop_move(state) };
    } else if plan & STOP_WAKE != 0 {
        // SAFETY: The task is not queued and both scheduler locks are held.
        unsafe { bindings::rust_helper_migration_stop_wake(state) };
    }

    if plan & STOP_REARM != 0 {
        if migration_warns_before_rearm(true, state.pending_stop_pending) {
            // SAFETY: This helper only emits the original scheduler warning.
            unsafe { bindings::rust_helper_migration_stop_warn_no_rearm() };
        }
        // SAFETY: The helper drops both locks and queues the retry stopper
        // with the pending request retained.
        unsafe { bindings::rust_helper_migration_stop_rearm(state) };
        return 0;
    }

    debug_assert_ne!(plan & STOP_FINISH, 0);
    // SAFETY: The helper drops both scheduler locks and completes the pending
    // request after lock release when requested.
    unsafe { bindings::rust_helper_migration_stop_finish(state, complete) };
    0
}

/// Defines the production affinity fallback selection entry.
///
/// # Safety
///
/// The caller must hold the affinity serialization required by the scheduler.
#[export]
unsafe extern "C" fn select_fallback_rq(cpu: c_int, task: *mut Task) -> c_int {
    // SAFETY: The caller satisfies the direct scheduler entry contract.
    unsafe { select_fallback_rq_locked(cpu, task) }
}

/// Defines the production CPU-stopper migration entry.
///
/// # Safety
///
/// `data` must point to a live `struct migration_arg`.
#[export]
unsafe extern "C" fn migration_cpu_stop(data: *mut core::ffi::c_void) -> c_int {
    // SAFETY: The CPU stopper satisfies the direct scheduler entry contract.
    unsafe { migration_stop(data) }
}

/// Returns the next affinity fallback plan.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_fallback_next(stage: u32, cpuset_succeeded: bool) -> u32 {
    fallback_failure_plan(stage, cpuset_succeeded)
}

/// Returns whether a fallback placement emits the affinity warning.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_fallback_report(stage: u32, task_has_mm: bool, rate_limit: bool) -> bool {
    fallback_reports(stage, task_has_mm, rate_limit)
}

/// Returns the migration-stop action plan.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_migration_stop_select(
    task_rq_matches: bool,
    pending: bool,
    migration_disabled: bool,
    task_cpu_in_cpus_mask: bool,
    task_cpu_in_cpus_ptr: bool,
    task_on_rq_queued: bool,
) -> u32 {
    migration_plan(
        task_rq_matches,
        pending,
        migration_disabled,
        task_cpu_in_cpus_mask,
        task_cpu_in_cpus_ptr,
        task_on_rq_queued,
    )
}

/// Returns whether a retry rearm reports a missing stop-work reservation.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_migration_stop_rearm_select(
    rearm: bool,
    pending_stop_pending: bool,
) -> bool {
    migration_warns_before_rearm(rearm, pending_stop_pending)
}
