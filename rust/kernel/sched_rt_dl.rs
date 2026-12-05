// SPDX-License-Identifier: GPL-2.0-only

//! Native real-time and deadline task classification.
//!
//! Rust directly defines `rt_prio()`, `rt_or_dl_prio()`, `rt_task()`,
//! `rt_or_dl_task()`, `rt_or_dl_task_policy()`, `dl_prio()`, `dl_task()`,
//! and `dl_time_before()`. It owns priority-range membership, task
//! classification, policy classification, and wrapping deadline order. C
//! retains the scheduler constants, task priority and policy storage, and
//! the complete fallback definitions.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Task = bindings::task_struct;

const MAX_RT_PRIO: c_int = bindings::MAX_RT_PRIO as c_int;
const MAX_DL_PRIO: c_int = bindings::MAX_DL_PRIO as c_int;
const SCHED_FIFO: c_uint = bindings::SCHED_FIFO;
const SCHED_RR: c_uint = bindings::SCHED_RR;
const SCHED_DEADLINE: c_uint = bindings::SCHED_DEADLINE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Range = 1,
    TaskPriority = 2,
    Policy = 3,
    DeadlineDelta = 4,
    DeadlineCompare = 5,
    Return = 6,
    Complete = 7,
}

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
const STAGE_COUNT: usize = 8;
#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST))]
    let _ = stage;
}

fn rt_prio_value(prio: c_int) -> bool {
    (MAX_DL_PRIO..MAX_RT_PRIO).contains(&prio)
}

fn rt_or_dl_prio_value(prio: c_int) -> bool {
    prio < MAX_RT_PRIO
}

fn dl_prio_value(prio: c_int) -> bool {
    prio < MAX_DL_PRIO
}

fn rt_or_dl_policy_value(policy: c_uint) -> bool {
    policy == SCHED_FIFO || policy == SCHED_RR || policy == SCHED_DEADLINE
}

/// Returns whether a priority belongs to the real-time range.
#[export]
extern "C" fn rt_prio(prio: c_int) -> bool {
    record(Stage::Entry);
    let result = rt_prio_value(prio);
    record(Stage::Range);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

/// Returns whether a priority belongs to the real-time or deadline range.
#[export]
extern "C" fn rt_or_dl_prio(prio: c_int) -> bool {
    record(Stage::Entry);
    let result = rt_or_dl_prio_value(prio);
    record(Stage::Range);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

/// Returns whether a task priority belongs to the real-time range.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn rt_task(task: *mut Task) -> bool {
    record(Stage::Entry);
    // SAFETY: The caller provides a live task.
    let prio = unsafe { (*task).prio };
    record(Stage::TaskPriority);
    let result = rt_prio_value(prio);
    record(Stage::Range);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

/// Returns whether a task priority belongs to the real-time or deadline range.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn rt_or_dl_task(task: *mut Task) -> bool {
    record(Stage::Entry);
    // SAFETY: The caller provides a live task.
    let prio = unsafe { (*task).prio };
    record(Stage::TaskPriority);
    let result = rt_or_dl_prio_value(prio);
    record(Stage::Range);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

/// Returns whether a task policy belongs to the real-time or deadline class.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn rt_or_dl_task_policy(task: *mut Task) -> bool {
    record(Stage::Entry);
    // SAFETY: The caller provides a live task.
    let policy = unsafe { (*task).policy };
    record(Stage::Policy);
    let result = rt_or_dl_policy_value(policy);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

/// Returns whether a priority belongs to the deadline range.
#[export]
extern "C" fn dl_prio(prio: c_int) -> bool {
    record(Stage::Entry);
    let result = dl_prio_value(prio);
    record(Stage::Range);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

/// Returns whether a task priority belongs to the deadline range.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn dl_task(task: *mut Task) -> bool {
    record(Stage::Entry);
    // SAFETY: The caller provides a live task.
    let prio = unsafe { (*task).prio };
    record(Stage::TaskPriority);
    let result = dl_prio_value(prio);
    record(Stage::Range);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

/// Returns whether deadline `a` occurs before deadline `b` in wrapping order.
#[export]
extern "C" fn dl_time_before(a: u64, b: u64) -> bool {
    record(Stage::Entry);
    let delta = a.wrapping_sub(b) as i64;
    record(Stage::DeadlineDelta);
    let result = delta < 0;
    record(Stage::DeadlineCompare);
    record(Stage::Return);
    record(Stage::Complete);
    result
}

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_dl_test_observe_all() {
    for stage in [
        Stage::Entry,
        Stage::Range,
        Stage::TaskPriority,
        Stage::Policy,
        Stage::DeadlineDelta,
        Stage::DeadlineCompare,
        Stage::Return,
        Stage::Complete,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_dl_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_dl_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_dl_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_dl_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SCHED_RT_DL_RUNTIME_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_rt_dl_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}
