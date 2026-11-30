// SPDX-License-Identifier: GPL-2.0-only

//! Native fair-class task picking.
//!
//! Rust directly defines `pick_task_fair()`. It owns the empty-queue path,
//! current-entity update decision, entity-pick retry, idle-balance result
//! handling, core-scheduling short circuit, and selected-task return. C keeps
//! the fair-runqueue layout, EEVDF entity selection, clock update, new-idle
//! balancing, task conversion, retry sentinel, and runqueue lock ownership.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type Task = bindings::task_struct;

const ACTION_AGAIN: u32 = bindings::RUST_SCHED_FAIR_PICK_ACTION_AGAIN;
const ACTION_RETRY: u32 = bindings::RUST_SCHED_FAIR_PICK_ACTION_RETRY;
const ACTION_IDLE: u32 = bindings::RUST_SCHED_FAIR_PICK_ACTION_IDLE;
const ACTION_TASK: u32 = bindings::RUST_SCHED_FAIR_PICK_ACTION_TASK;

/// Selects the action for an empty fair runqueue.
fn idle_result_plan(core_enabled: bool, new_tasks: c_int) -> u32 {
    if core_enabled {
        ACTION_IDLE
    } else if new_tasks < 0 {
        ACTION_RETRY
    } else if new_tasks > 0 {
        ACTION_AGAIN
    } else {
        ACTION_IDLE
    }
}

/// Selects the action for one EEVDF entity-pick result.
fn entity_result_plan(has_entity: bool) -> u32 {
    if has_entity {
        ACTION_TASK
    } else {
        ACTION_AGAIN
    }
}

/// Implements the production fair-class task-pick state machine.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock
/// across the complete call.
unsafe fn pick_task_fair_locked(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task {
    loop {
        // SAFETY: The caller holds the runqueue lock.
        if unsafe { bindings::rust_helper_sched_fair_cfs_empty(rq) } {
            // SAFETY: The caller holds the runqueue lock.
            let core_enabled = unsafe { bindings::rust_helper_sched_fair_core_enabled(rq) };
            let new_tasks = if core_enabled {
                0
            } else {
                // SAFETY: The caller holds the runqueue lock across balancing.
                unsafe { bindings::rust_helper_sched_fair_newidle(rq, rf) }
            };
            let plan = idle_result_plan(core_enabled, new_tasks);

            if plan & ACTION_RETRY != 0 {
                // SAFETY: The retry helper returns the scheduler sentinel.
                return unsafe { bindings::rust_helper_sched_fair_retry_task() };
            }
            if plan & ACTION_AGAIN != 0 {
                continue;
            }
            debug_assert_ne!(plan, 0);
            return core::ptr::null_mut();
        }

        // SAFETY: The caller holds the runqueue lock.
        if unsafe { bindings::rust_helper_sched_fair_curr_on_rq(rq) } {
            // SAFETY: The caller holds the runqueue lock.
            unsafe { bindings::rust_helper_sched_fair_update_curr(rq) };
        }

        // SAFETY: The caller holds the runqueue lock.
        let entity = unsafe { bindings::rust_helper_sched_fair_pick_entity(rq) };
        let plan = entity_result_plan(!entity.is_null());
        if plan & ACTION_TASK != 0 {
            // SAFETY: The selected entity belongs to a live task.
            return unsafe { bindings::rust_helper_sched_fair_task_of(entity) };
        }
        debug_assert_ne!(plan, 0);
    }
}

/// Returns the action for an empty fair runqueue.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_fair_pick_idle_select(core_enabled: bool, new_tasks: c_int) -> u32 {
    idle_result_plan(core_enabled, new_tasks)
}

/// Returns the action for one EEVDF entity-pick result.
#[cfg(CONFIG_KUNIT)]
#[export]
extern "C" fn rust_sched_fair_pick_entity_select(has_entity: bool) -> u32 {
    entity_result_plan(has_entity)
}

/// Defines the production fair-class task-pick entry.
///
/// # Safety
///
/// `rq` and `rf` must remain live and the caller must hold the runqueue lock.
#[export]
unsafe extern "C" fn pick_task_fair(rq: *mut Rq, rf: *mut RqFlags) -> *mut Task {
    // SAFETY: The caller satisfies the direct scheduler entry contract.
    unsafe { pick_task_fair_locked(rq, rf) }
}
