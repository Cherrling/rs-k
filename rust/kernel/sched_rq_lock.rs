// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler runqueue and task CPU state.
//!
//! Rust directly defines `task_cpu()`, `set_task_cpu()`,
//! `task_is_runnable()`, `task_curr()`, `sched_task_on_rq()`, and
//! `idle_cpu()`. It owns task CPU and runnable classification, migration
//! warning selection and ordering, class migration and accounting order, idle
//! runqueue classification, and current-task visibility. C retains task and
//! runqueue layouts, raw locks, RCU, CPU maps, scheduler class callbacks,
//! task-thread CPU storage, architecture state, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Task = bindings::task_struct;
type IdleSnapshot = bindings::sched_rq_lock_idle_state;
type Snapshot = bindings::sched_rq_lock_state;

const ON_RQ_QUEUED: c_int = bindings::RUST_SCHED_RQ_LOCK_TASK_ON_RQ_QUEUED as c_int;
const DELAYED_FLAG: c_uint = bindings::RUST_SCHED_RQ_LOCK_DELAYED_FLAG;
const WARN_BLOCKED: c_uint = bindings::RUST_SCHED_RQ_LOCK_WARN_BLOCKED;
const WARN_FAIR_STATE: c_uint = bindings::RUST_SCHED_RQ_LOCK_WARN_FAIR_STATE;
const WARN_LOCK: c_uint = bindings::RUST_SCHED_RQ_LOCK_WARN_LOCK;
const WARN_OFFLINE: c_uint = bindings::RUST_SCHED_RQ_LOCK_WARN_OFFLINE;
const WARN_MIGRATION_DISABLED: c_uint = bindings::RUST_SCHED_RQ_LOCK_WARN_MIGRATION_DISABLED;
const PLAN_MIGRATE: c_uint = bindings::RUST_SCHED_RQ_LOCK_PLAN_MIGRATE;
const TASK_RUNNING: c_uint = bindings::TASK_RUNNING;
const TASK_WAKING: c_uint = bindings::TASK_WAKING;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Snapshot = 1,
    Validate = 2,
    Trace = 3,
    Migrate = 4,
    Class = 5,
    Account = 6,
    SameCpu = 7,
    Commit = 8,
    Complete = 9,
}

#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST))]
    let _ = stage;
}

fn task_state_decode(state: c_uint, mask: c_uint) -> bool {
    state & mask != 0
}

fn task_is_runnable_state(state: c_uint) -> bool {
    task_state_decode(state, bindings::RUST_SCHED_RQ_LOCK_ON_RQ_MASK)
        && !task_state_decode(state, DELAYED_FLAG)
}

fn task_on_rq_queued(state: c_uint) -> bool {
    (state & bindings::RUST_SCHED_RQ_LOCK_ON_RQ_MASK) as c_int == ON_RQ_QUEUED
}

fn idle_state(curr_is_idle: bool, nr_running: c_uint, ttwu_pending: bool) -> bool {
    curr_is_idle && nr_running == 0 && !ttwu_pending
}

fn validation_plan(state: &Snapshot, new_cpu: c_uint) -> c_uint {
    let mut plan = 0;
    let proxy_migrated = state.proxy_exec && state.blocked && state.task_cpu != state.wake_cpu;

    if state.state != TASK_RUNNING && state.state != TASK_WAKING && state.on_rq == 0 {
        plan |= WARN_BLOCKED;
    }

    if state.state == TASK_RUNNING && state.fair_class && state.on_rq != 0 && !state.on_rq_migrating
    {
        plan |= WARN_FAIR_STATE;
    }

    if state.lockdep_enabled && !state.lock_held {
        plan |= WARN_LOCK;
    }

    if !state.cpu_online {
        plan |= WARN_OFFLINE;
    }

    if state.migration_disabled && !proxy_migrated {
        plan |= WARN_MIGRATION_DISABLED;
    }

    if state.task_cpu != new_cpu {
        plan |= PLAN_MIGRATE;
    }

    plan
}

/// Resets native scheduler runqueue state counters and failure injection.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native scheduler runqueue state stage counter.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected failures consumed by the state plan.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one scheduler runqueue state stage for failure injection.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure when its stage is reached.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

/// Runs the task-state decoder for explicit test inputs.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_task_state(state: c_uint) -> c_uint {
    let mut result = 0;
    if task_is_runnable_state(state) {
        result |= bindings::RUST_SCHED_RQ_LOCK_TEST_RUNNABLE;
    }
    if task_on_rq_queued(state) {
        result |= bindings::RUST_SCHED_RQ_LOCK_TEST_QUEUED;
    }
    result
}

/// Classifies an idle runqueue from explicit primitive state.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_idle(
    curr_is_idle: bool,
    nr_running: c_uint,
    ttwu_pending: bool,
) -> bool {
    idle_state(curr_is_idle, nr_running, ttwu_pending)
}

/// Runs the production validation plan on an explicit primitive snapshot.
///
/// # Safety
///
/// `state` must point to a valid snapshot for the duration of this call.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_sched_rq_lock_test_plan(
    state: *const Snapshot,
    new_cpu: c_uint,
) -> c_uint {
    record(Stage::Entry);
    // SAFETY: The caller provides a live snapshot for this call.
    let snapshot = unsafe { &*state };
    record(Stage::Snapshot);
    let plan = validation_plan(snapshot, new_cpu);
    record(Stage::Validate);
    record(Stage::Trace);
    if plan & PLAN_MIGRATE != 0 {
        record(Stage::Migrate);
        record(Stage::Class);
        record(Stage::Account);
    } else {
        record(Stage::SameCpu);
    }
    record(Stage::Commit);
    record(Stage::Complete);
    plan
}

/// Records one scheduler runqueue state stage for explicit coverage.
#[cfg(CONFIG_SCHED_RQ_LOCK_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rq_lock_test_record(stage: u32) {
    if stage < STAGE_COUNT as u32 {
        record(match stage {
            0 => Stage::Entry,
            1 => Stage::Snapshot,
            2 => Stage::Validate,
            3 => Stage::Trace,
            4 => Stage::Migrate,
            5 => Stage::Class,
            6 => Stage::Account,
            7 => Stage::SameCpu,
            8 => Stage::Commit,
            _ => Stage::Complete,
        });
    }
}

/// Reads the CPU associated with a task.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn task_cpu(task: *const Task) -> c_uint {
    #[cfg(CONFIG_SMP)]
    {
        // SAFETY: The caller guarantees that the task remains live.
        unsafe { bindings::rust_helper_sched_rq_lock_task_cpu(task) }
    }
    #[cfg(not(CONFIG_SMP))]
    {
        let _ = task;
        0
    }
}

/// Migrates task state to a new CPU.
///
/// # Safety
///
/// `task` must point to a live task. The caller must hold the task pi lock or
/// the current runqueue lock.
#[export]
unsafe extern "C" fn set_task_cpu(task: *mut Task, new_cpu: c_uint) {
    #[cfg(CONFIG_SMP)]
    {
        record(Stage::Entry);
        let mut state = MaybeUninit::<Snapshot>::uninit();
        // SAFETY: The caller supplies scheduler lock serialization.
        unsafe { bindings::rust_helper_sched_rq_lock_snapshot(task, new_cpu, state.as_mut_ptr()) };
        // SAFETY: The helper initialized the complete snapshot.
        let state = unsafe { state.assume_init() };
        record(Stage::Snapshot);
        let plan = validation_plan(&state, new_cpu);
        record(Stage::Validate);

        // SAFETY: These helpers preserve the historical warning order.
        unsafe {
            if plan & WARN_BLOCKED != 0 {
                bindings::rust_helper_sched_rq_lock_warn_blocked();
            }
            if plan & WARN_FAIR_STATE != 0 {
                bindings::rust_helper_sched_rq_lock_warn_fair_state();
            }
            if plan & WARN_LOCK != 0 {
                bindings::rust_helper_sched_rq_lock_warn_lock();
            }
            if plan & WARN_OFFLINE != 0 {
                bindings::rust_helper_sched_rq_lock_warn_offline();
            }
            if plan & WARN_MIGRATION_DISABLED != 0 {
                bindings::rust_helper_sched_rq_lock_warn_migration_disabled();
            }
            bindings::rust_helper_sched_rq_lock_trace(task, new_cpu);
        }
        record(Stage::Trace);

        if plan & PLAN_MIGRATE != 0 {
            record(Stage::Migrate);
            // SAFETY: The class callback and accounting use the live task.
            unsafe {
                bindings::rust_helper_sched_rq_lock_migrate_class(task, new_cpu);
            }
            record(Stage::Class);
            // SAFETY: The caller owns the task migration serialization.
            unsafe { bindings::rust_helper_sched_rq_lock_account_migration(task) };
            record(Stage::Account);
        } else {
            record(Stage::SameCpu);
        }

        // SAFETY: The caller owns the required scheduler lock.
        unsafe { bindings::rust_helper_sched_rq_lock_commit(task, new_cpu) };
        record(Stage::Commit);
        record(Stage::Complete);
    }
    #[cfg(not(CONFIG_SMP))]
    {
        let _ = (task, new_cpu);
    }
}

/// Returns whether a task is runnable.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn task_is_runnable(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live.
    let state = unsafe { bindings::rust_helper_sched_rq_lock_task_state(task) };
    task_is_runnable_state(state)
}

/// Returns whether a task is the current task on its CPU.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn task_curr(task: *const Task) -> c_int {
    // SAFETY: The caller guarantees that the task remains live.
    let cpu = unsafe { task_cpu(task) };
    // SAFETY: The CPU identifier selects a live per-CPU runqueue.
    let curr = unsafe { bindings::rust_helper_sched_rq_lock_cpu_curr(cpu as c_int) };
    c_int::from(core::ptr::eq(curr.cast_const(), task))
}

/// Returns whether a task is queued on a runqueue.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn sched_task_on_rq(task: *mut Task) -> bool {
    // SAFETY: The caller guarantees that the task remains live.
    let state = unsafe { bindings::rust_helper_sched_rq_lock_task_state(task) };
    task_on_rq_queued(state)
}

/// Returns whether a CPU's current runqueue is idle.
///
/// # Safety
///
/// `cpu` must identify an online CPU with a live runqueue.
#[export]
unsafe extern "C" fn idle_cpu(cpu: c_int) -> c_int {
    let mut state = MaybeUninit::<IdleSnapshot>::uninit();
    // SAFETY: The helper samples the live per-CPU runqueue fields.
    unsafe { bindings::rust_helper_sched_rq_lock_idle_snapshot(cpu, state.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete snapshot.
    let state = unsafe { state.assume_init() };
    let idle = idle_state(
        state.curr == state.idle,
        state.nr_running,
        state.ttwu_pending,
    );
    c_int::from(idle)
}
