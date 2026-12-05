// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler reschedule flag, owner-on-CPU, and proxy state.
//!
//! Rust directly defines `set_tsk_need_resched()`,
//! `clear_tsk_need_resched()`, `test_tsk_need_resched()`,
//! `set_need_resched_current()`, `owner_on_cpu()`, and
//! `sched_proxy_exec()`. It owns trace selection and ordering, reschedule-flag
//! transitions, current-task ordering, owner classification, and proxy
//! visibility. C retains thread flags, tracepoints, atomics, interrupt and
//! lockdep checks, task storage, CPU storage, vCPU queries, and static keys.

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Task = bindings::task_struct;

const NEED_RESCHED: c_int = bindings::TIF_NEED_RESCHED as c_int;
const SET_TRACE: u32 = bindings::RUST_SCHED_WAKE_PROXY_SET_TRACE;
const SET_FLAG: u32 = bindings::RUST_SCHED_WAKE_PROXY_SET_FLAG;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Inspect = 1,
    Trace = 2,
    SetFlag = 3,
    AssertIrq = 4,
    Snapshot = 5,
    SetPreempt = 6,
    Complete = 7,
}

#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
const STAGE_COUNT: usize = 8;
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST))]
    let _ = stage;
}

fn set_plan(trace_enabled: bool, flag_set: bool) -> u32 {
    let mut plan = SET_FLAG;
    if trace_enabled && !flag_set {
        plan |= SET_TRACE;
    }
    plan
}

fn owner_plan(on_cpu: bool, vcpu_preempted: bool) -> bool {
    on_cpu && !vcpu_preempted
}

fn proxy_plan(raw: bool) -> bool {
    raw
}

/// Sets one task need-reschedule flag with the historical trace order.
///
/// # Safety
///
/// `task` must point to a live task.
unsafe fn set_task_need_resched(task: *mut Task) {
    record(Stage::Inspect);
    // SAFETY: The caller provides a live task.
    let trace_enabled = unsafe { bindings::rust_helper_sched_wake_proxy_trace_enabled() };
    // SAFETY: The caller provides a live task.
    let flag_set = unsafe { bindings::rust_helper_sched_wake_proxy_test_flag(task, NEED_RESCHED) };
    let plan = set_plan(trace_enabled, flag_set);
    record(Stage::Trace);
    if plan & SET_TRACE != 0 {
        // SAFETY: The task remains live and the tracepoint is enabled.
        unsafe { bindings::rust_helper_sched_wake_proxy_trace(task, NEED_RESCHED) };
    }

    record(Stage::SetFlag);
    // SAFETY: The task remains live.
    unsafe { bindings::rust_helper_sched_wake_proxy_set_flag(task, NEED_RESCHED) };
}

/// Sets the need-reschedule flag on a task.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn set_tsk_need_resched(task: *mut Task) {
    record(Stage::Entry);
    // SAFETY: The caller provides a live task.
    unsafe { set_task_need_resched(task) };
    record(Stage::Complete);
}

/// Clears both the normal and lazy need-reschedule flags on a task.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn clear_tsk_need_resched(task: *mut Task) {
    record(Stage::Entry);
    // SAFETY: The caller provides a live task.
    unsafe { bindings::rust_helper_sched_wake_proxy_clear_need_resched(task) };
    record(Stage::Complete);
}

/// Tests the normal need-reschedule flag on a task.
///
/// # Safety
///
/// `task` must point to a live task.
#[export]
unsafe extern "C" fn test_tsk_need_resched(task: *mut Task) -> c_int {
    // SAFETY: The caller provides a live task.
    let set = unsafe { bindings::rust_helper_sched_wake_proxy_test_flag(task, NEED_RESCHED) };
    c_int::from(set)
}

/// Sets need-reschedule state for the current task.
#[export]
extern "C" fn set_need_resched_current() {
    record(Stage::Entry);
    // SAFETY: The caller must disable interrupts.
    unsafe { bindings::rust_helper_sched_wake_proxy_assert_irqs_disabled() };
    record(Stage::AssertIrq);
    // SAFETY: The current task is live throughout this call.
    let current = unsafe { bindings::rust_helper_sched_wake_proxy_current() };
    record(Stage::Snapshot);
    // SAFETY: The current task pointer is live.
    unsafe { set_task_need_resched(current) };
    // SAFETY: The caller disabled interrupts.
    unsafe { bindings::rust_helper_sched_wake_proxy_set_preempt_need_resched() };
    record(Stage::SetPreempt);
    record(Stage::Complete);
}

/// Returns whether a task and its CPU are available for optimistic spinning.
///
/// # Safety
///
/// `owner` must point to a live task while this call reads its state.
#[export]
unsafe extern "C" fn owner_on_cpu(owner: *mut Task) -> bool {
    // SAFETY: The caller provides a live task.
    let on_cpu = unsafe { bindings::rust_helper_sched_wake_proxy_on_cpu(owner) };
    if !on_cpu {
        return false;
    }

    // SAFETY: The caller provides a live task.
    let cpu = unsafe { bindings::rust_helper_sched_wake_proxy_task_cpu(owner) };
    // SAFETY: The helper reads the architecture vCPU preemption state.
    let vcpu_preempted =
        unsafe { bindings::rust_helper_sched_wake_proxy_vcpu_preempted(cpu as c_int) };
    owner_plan(on_cpu, vcpu_preempted)
}

/// Returns whether proxy execution is enabled.
#[export]
extern "C" fn sched_proxy_exec() -> bool {
    // SAFETY: The helper reads a process-wide static key.
    proxy_plan(unsafe { bindings::rust_helper_sched_wake_proxy_static_branch() })
}

/// Returns the trace and flag plan for explicit reschedule inputs.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_set_plan(trace_enabled: bool, flag_set: bool) -> u32 {
    set_plan(trace_enabled, flag_set)
}

/// Returns the owner-on-CPU plan for explicit primitive inputs.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_owner_plan(on_cpu: bool, vcpu_preempted: bool) -> bool {
    owner_plan(on_cpu, vcpu_preempted)
}

/// Returns the proxy plan for an explicit static-key value.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_proxy_plan(raw: bool) -> bool {
    proxy_plan(raw)
}

/// Resets native reschedule state counters and failure injection.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native reschedule state stage counter.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected failures consumed by the state plan.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one reschedule state stage for failure injection.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Consumes the pending failure when its stage is reached.
#[cfg(CONFIG_SCHED_WAKE_PROXY_QUEUE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wake_proxy_test_should_fail(stage: u32) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}
