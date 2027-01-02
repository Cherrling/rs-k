// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler wait-statistics update state.
//!
//! Rust directly defines `__update_stats_wait_start()`,
//! `__update_stats_wait_end()`, and `__update_stats_enqueue_sleeper()`. It
//! owns every sample, delta, clamp, maximum, accumulation, timestamp clear,
//! branch, and external-action decision. C retains the shared statistics and
//! scheduler layouts, runqueue clock, task predicates, tracepoint publication,
//! latency accounting, and complete fallback bodies.

use crate::bindings;
use macros::export;

type Rq = bindings::rq;
type Stats = bindings::sched_statistics;
type Task = bindings::task_struct;

const FAIL_ADMISSION: u32 = bindings::RUST_SCHED_WAIT_STATS_FAIL_ADMISSION;
const FAIL_BRANCH: u32 = bindings::RUST_SCHED_WAIT_STATS_FAIL_BRANCH;
const FAIL_COMMIT: u32 = bindings::RUST_SCHED_WAIT_STATS_FAIL_COMMIT;

const STAGE_ENTRY: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_ENTRY;
const STAGE_WAIT_SAMPLE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_SAMPLE;
const STAGE_WAIT_BRANCH: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_BRANCH;
const STAGE_WAIT_TRACE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_TRACE;
const STAGE_WAIT_COMMIT: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_COMMIT;
const STAGE_WAIT_COMPLETE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_COMPLETE;
const STAGE_WAIT_END_SAMPLE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_SAMPLE;
const STAGE_WAIT_END_BRANCH: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_BRANCH;
const STAGE_WAIT_MIGRATING: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_MIGRATING;
const STAGE_WAIT_AGGREGATE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_AGGREGATE;
const STAGE_WAIT_END_COMPLETE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_WAIT_END_COMPLETE;
const STAGE_SLEEPER_SNAPSHOT: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_SLEEPER_SNAPSHOT;
const STAGE_SLEEPER_BRANCH: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_SLEEPER_BRANCH;
const STAGE_SLEEP_SAMPLE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_SLEEP_SAMPLE;
const STAGE_SLEEP_COMMIT: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_SLEEP_COMMIT;
const STAGE_SLEEP_TASK: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_SLEEP_TASK;
const STAGE_BLOCK_SAMPLE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_BLOCK_SAMPLE;
const STAGE_BLOCK_COMMIT: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_BLOCK_COMMIT;
const STAGE_BLOCK_TASK: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_BLOCK_TASK;
const STAGE_IOWAIT: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_IOWAIT;
const STAGE_BLOCK_TRACE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_BLOCK_TRACE;
const STAGE_BLOCK_LATENCY: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_BLOCK_LATENCY;
const STAGE_COMPLETE: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_COMPLETE;
const STAGE_ROLLBACK: u32 = bindings::RUST_SCHED_WAIT_STATS_STAGE_ROLLBACK;

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SCHED_WAIT_STATS_STAGE_COUNT as usize;

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
static ACTIVE_STATS: AtomicPtr<Stats> = AtomicPtr::new(core::ptr::null_mut());
#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
static LAST_STAGE: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
static LAST_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

fn record(stage: u32, stats: *mut Stats) {
    #[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
    if ACTIVE_STATS.load(Ordering::Acquire) == stats {
        if let Some(counter) = COUNTS.get(stage as usize) {
            counter.fetch_add(1, Ordering::Relaxed);
            LAST_STAGE.store(stage, Ordering::Relaxed);
        }
    }
    #[cfg(not(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST))]
    {
        let _ = stage;
        let _ = stats;
    }
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
fn consume_failure(expected: u32, stats: *mut Stats) -> bool {
    if ACTIVE_STATS.load(Ordering::Acquire) != stats {
        return false;
    }
    NEXT_FAILURE
        .compare_exchange(expected, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
fn inject_failure(expected: u32, stats: *mut Stats) -> bool {
    if consume_failure(expected, stats) {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        LAST_FAILURE.store(expected, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST))]
fn inject_failure(_expected: u32, _stats: *mut Stats) -> bool {
    false
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn sample_clock(rq: *mut Rq) -> u64 {
    // SAFETY: The caller's scheduler context owns a live runqueue.
    unsafe { bindings::rust_helper_sched_wait_stats_rq_clock(rq) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn task_migrating(task: *mut Task) -> bool {
    // SAFETY: The non-NULL task remains live across the synchronous call.
    unsafe { bindings::rust_helper_sched_wait_stats_task_on_rq_migrating(task) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn task_in_iowait(task: *mut Task) -> bool {
    // SAFETY: The non-NULL task remains live across the synchronous call.
    unsafe { bindings::rust_helper_sched_wait_stats_task_in_iowait(task) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_wait_start(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_wait_start(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_wait_start(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_wait_start(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_wait_max(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_wait_max(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_wait_max(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_wait_max(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_wait_count(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_wait_count(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_wait_count(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_wait_count(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_wait_sum(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_wait_sum(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_wait_sum(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_wait_sum(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_sleep_start(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_sleep_start(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_sleep_start(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_sleep_start(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_sleep_max(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_sleep_max(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_sleep_max(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_sleep_max(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_sleep_runtime(stats: *mut Stats) -> i64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_sleep_runtime(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_sleep_runtime(stats: *mut Stats, value: i64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_sleep_runtime(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_block_start(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_block_start(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_block_start(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_block_start(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_block_max(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_block_max(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_block_max(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_block_max(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_block_runtime(stats: *mut Stats) -> i64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_block_runtime(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_block_runtime(stats: *mut Stats, value: i64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_block_runtime(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_iowait_sum(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_iowait_sum(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_iowait_sum(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_iowait_sum(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn get_iowait_count(stats: *mut Stats) -> u64 {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_get_iowait_count(stats) }
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn set_iowait_count(stats: *mut Stats, value: u64) {
    // SAFETY: The caller owns a live scheduler-statistics object.
    unsafe { bindings::rust_helper_sched_wait_stats_set_iowait_count(stats, value) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn trace_wait(task: *mut Task, delta: u64) {
    // SAFETY: The caller selected a present task for the retained tracepoint.
    unsafe { bindings::rust_helper_sched_wait_stats_trace_wait(task, delta) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn trace_sleep(task: *mut Task, delta: u64) {
    // SAFETY: The caller selected a present task for the retained tracepoint.
    unsafe { bindings::rust_helper_sched_wait_stats_trace_sleep(task, delta) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn trace_iowait(task: *mut Task, delta: u64) {
    // SAFETY: The caller selected a present I/O-wait task.
    unsafe { bindings::rust_helper_sched_wait_stats_trace_iowait(task, delta) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn trace_blocked(task: *mut Task, delta: u64) {
    // SAFETY: The caller selected a present task for the retained tracepoint.
    unsafe { bindings::rust_helper_sched_wait_stats_trace_blocked(task, delta) };
}

/// # Safety
///
/// The caller must satisfy the pointer and scheduler-context contract of the
/// retained helper called by this wrapper.
unsafe fn account_latency(task: *mut Task, delta: u64, sleep: bool) {
    let usecs = (delta >> 10) as i32;
    // SAFETY: The caller selected a present task and preserved the original
    // shift and sleep/block classification.
    unsafe {
        bindings::rust_helper_sched_wait_stats_account_latency(task, usecs, sleep);
    }
}

/// Directly defines the scheduler wait-start statistics production entry.
///
/// # Safety
///
/// `rq` and `stats` must remain live for the complete call. `p` must be NULL
/// for non-task statistics or name a live task, and the caller's scheduler
/// context must protect `stats` as required by the original C entry.
#[export]
unsafe extern "C" fn __update_stats_wait_start(rq: *mut Rq, p: *mut Task, stats: *mut Stats) {
    let record = |stage| record(stage, stats);
    record(STAGE_ENTRY);
    if inject_failure(FAIL_ADMISSION, stats) {
        record(STAGE_ROLLBACK);
        return;
    }

    // SAFETY: The caller supplied a live runqueue and statistics object.
    let wait_start = unsafe { sample_clock(rq) };
    // SAFETY: The caller supplied a live statistics object.
    let prev_wait_start = unsafe { get_wait_start(stats) };
    record(STAGE_WAIT_SAMPLE);
    record(STAGE_WAIT_BRANCH);
    if inject_failure(FAIL_BRANCH, stats) {
        record(STAGE_ROLLBACK);
        return;
    }

    let value = if !p.is_null() && wait_start > prev_wait_start {
        wait_start.wrapping_sub(prev_wait_start)
    } else {
        wait_start
    };
    if inject_failure(FAIL_COMMIT, stats) {
        record(STAGE_ROLLBACK);
        return;
    }
    // SAFETY: The caller supplied a live statistics object.
    unsafe { set_wait_start(stats, value) };
    record(STAGE_WAIT_COMMIT);
    record(STAGE_WAIT_COMPLETE);
    record(STAGE_COMPLETE);
}

/// Directly defines the scheduler wait-end statistics production entry.
///
/// # Safety
///
/// `rq` and `stats` must remain live for the complete call. `p` must be NULL
/// for non-task statistics or name a live task, and the caller's scheduler
/// context must protect `stats` as required by the original C entry.
#[export]
unsafe extern "C" fn __update_stats_wait_end(rq: *mut Rq, p: *mut Task, stats: *mut Stats) {
    let record = |stage| record(stage, stats);
    record(STAGE_ENTRY);
    if inject_failure(FAIL_ADMISSION, stats) {
        record(STAGE_ROLLBACK);
        return;
    }

    // SAFETY: The caller supplied a live runqueue and statistics object.
    let clock = unsafe { sample_clock(rq) };
    // SAFETY: The caller supplied a live statistics object.
    let wait_start = unsafe { get_wait_start(stats) };
    let delta = clock.wrapping_sub(wait_start);
    record(STAGE_WAIT_END_SAMPLE);
    let migrating = if !p.is_null() {
        // SAFETY: The non-NULL task remains live for the synchronous predicate.
        unsafe { task_migrating(p) }
    } else {
        false
    };
    record(STAGE_WAIT_END_BRANCH);
    if inject_failure(FAIL_BRANCH, stats) {
        record(STAGE_ROLLBACK);
        return;
    }

    if migrating {
        record(STAGE_WAIT_MIGRATING);
        if inject_failure(FAIL_COMMIT, stats) {
            record(STAGE_ROLLBACK);
            return;
        }
        // SAFETY: The migrating-task branch precedes terminal aggregation.
        unsafe { set_wait_start(stats, delta) };
        record(STAGE_WAIT_END_COMPLETE);
        record(STAGE_COMPLETE);
        return;
    }

    if inject_failure(FAIL_COMMIT, stats) {
        record(STAGE_ROLLBACK);
        return;
    }
    if !p.is_null() {
        record(STAGE_WAIT_TRACE);
        // SAFETY: The original non-migrating task path publishes this trace
        // before changing any aggregate field.
        unsafe { trace_wait(p, delta) };
    }
    record(STAGE_WAIT_AGGREGATE);
    // SAFETY: The caller owns a live statistics object.
    let wait_max = unsafe { get_wait_max(stats) };
    if delta > wait_max {
        // SAFETY: The caller owns a live statistics object.
        unsafe { set_wait_max(stats, delta) };
    }
    // SAFETY: The caller owns a live statistics object.
    let wait_count = unsafe { get_wait_count(stats) };
    // SAFETY: Unsigned increment keeps the original modulo-2^64 behavior.
    unsafe { set_wait_count(stats, wait_count.wrapping_add(1)) };
    // SAFETY: The caller owns a live statistics object.
    let wait_sum = unsafe { get_wait_sum(stats) };
    // SAFETY: Unsigned addition keeps the original modulo-2^64 behavior.
    unsafe { set_wait_sum(stats, wait_sum.wrapping_add(delta)) };
    // SAFETY: The caller owns a live statistics object.
    unsafe { set_wait_start(stats, 0) };
    record(STAGE_WAIT_END_COMPLETE);
    record(STAGE_COMPLETE);
}

/// Directly defines the scheduler sleeper-statistics production entry.
///
/// # Safety
///
/// `rq` and `stats` must remain live for the complete call. `p` must be NULL
/// for non-task statistics or name a live task, and the caller's scheduler
/// context must protect `stats` as required by the original C entry.
#[export]
unsafe extern "C" fn __update_stats_enqueue_sleeper(rq: *mut Rq, p: *mut Task, stats: *mut Stats) {
    let record = |stage| record(stage, stats);
    record(STAGE_ENTRY);
    if inject_failure(FAIL_ADMISSION, stats) {
        record(STAGE_ROLLBACK);
        return;
    }

    // SAFETY: The caller owns a live statistics object.
    let sleep_start = unsafe { get_sleep_start(stats) };
    // SAFETY: The caller owns the same live statistics object.
    let block_start = unsafe { get_block_start(stats) };
    record(STAGE_SLEEPER_SNAPSHOT);
    record(STAGE_SLEEPER_BRANCH);
    if inject_failure(FAIL_BRANCH, stats) {
        record(STAGE_ROLLBACK);
        return;
    }

    if sleep_start != 0 {
        // SAFETY: The caller supplied a live runqueue.
        let mut delta = unsafe { sample_clock(rq) }.wrapping_sub(sleep_start);
        if (delta as i64) < 0 {
            delta = 0;
        }
        record(STAGE_SLEEP_SAMPLE);
        if inject_failure(FAIL_COMMIT, stats) {
            record(STAGE_ROLLBACK);
            return;
        }
        // SAFETY: The caller owns a live statistics object.
        let sleep_max = unsafe { get_sleep_max(stats) };
        if delta > sleep_max {
            // SAFETY: The caller owns a live statistics object.
            unsafe { set_sleep_max(stats, delta) };
        }
        // SAFETY: The sleep stamp is cleared before runtime publication.
        unsafe { set_sleep_start(stats, 0) };
        // SAFETY: The caller owns a live statistics object.
        let sleep_runtime = unsafe { get_sleep_runtime(stats) };
        let next_runtime = (sleep_runtime as u64).wrapping_add(delta) as i64;
        // SAFETY: The original C addition uses modulo-2^64 arithmetic before
        // conversion to the signed storage field.
        unsafe { set_sleep_runtime(stats, next_runtime) };
        record(STAGE_SLEEP_COMMIT);
        if !p.is_null() {
            record(STAGE_SLEEP_TASK);
            // SAFETY: Latency accounting precedes the sleep trace in the
            // original present-task branch.
            unsafe { account_latency(p, delta, true) };
            // SAFETY: The present task remains live for this tracepoint.
            unsafe { trace_sleep(p, delta) };
        }
    }

    if block_start != 0 {
        // SAFETY: The caller supplied a live runqueue.
        let mut delta = unsafe { sample_clock(rq) }.wrapping_sub(block_start);
        if (delta as i64) < 0 {
            delta = 0;
        }
        record(STAGE_BLOCK_SAMPLE);
        if sleep_start == 0 && inject_failure(FAIL_COMMIT, stats) {
            record(STAGE_ROLLBACK);
            return;
        }
        // SAFETY: The caller owns a live statistics object.
        let block_max = unsafe { get_block_max(stats) };
        if delta > block_max {
            // SAFETY: The caller owns a live statistics object.
            unsafe { set_block_max(stats, delta) };
        }
        // SAFETY: The block stamp is cleared before runtime publication.
        unsafe { set_block_start(stats, 0) };
        // SAFETY: The caller owns a live statistics object.
        let sleep_runtime = unsafe { get_sleep_runtime(stats) };
        let next_sleep_runtime = (sleep_runtime as u64).wrapping_add(delta) as i64;
        // SAFETY: The original C addition uses modulo-2^64 arithmetic.
        unsafe { set_sleep_runtime(stats, next_sleep_runtime) };
        // SAFETY: The caller owns a live statistics object.
        let block_runtime = unsafe { get_block_runtime(stats) };
        let next_block_runtime = (block_runtime as u64).wrapping_add(delta) as i64;
        // SAFETY: The original C addition uses modulo-2^64 arithmetic.
        unsafe { set_block_runtime(stats, next_block_runtime) };
        record(STAGE_BLOCK_COMMIT);

        if !p.is_null() {
            record(STAGE_BLOCK_TASK);
            // SAFETY: The present task remains live while the original
            // I/O-wait classification is tested.
            if unsafe { task_in_iowait(p) } {
                record(STAGE_IOWAIT);
                // SAFETY: The caller owns a live statistics object.
                let iowait_sum = unsafe { get_iowait_sum(stats) };
                // SAFETY: The unsigned sum keeps original wrap semantics.
                unsafe {
                    set_iowait_sum(stats, iowait_sum.wrapping_add(delta));
                }
                // SAFETY: The caller owns a live statistics object.
                let iowait_count = unsafe { get_iowait_count(stats) };
                // SAFETY: The unsigned count keeps original wrap semantics.
                unsafe {
                    set_iowait_count(stats, iowait_count.wrapping_add(1));
                }
                // SAFETY: The present I/O-wait task remains live for this
                // tracepoint.
                unsafe { trace_iowait(p, delta) };
            }
            record(STAGE_BLOCK_TRACE);
            // SAFETY: The present task remains live for this tracepoint.
            unsafe { trace_blocked(p, delta) };
            record(STAGE_BLOCK_LATENCY);
            // SAFETY: Latency accounting follows the blocked trace and
            // classifies this as a block rather than sleep.
            unsafe { account_latency(p, delta, false) };
        }
    }

    record(STAGE_COMPLETE);
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wait_stats_test_reset(stats: *mut Stats) {
    ACTIVE_STATS.store(stats, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    LAST_STAGE.store(0, Ordering::Relaxed);
    LAST_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wait_stats_test_count(stage: u32) -> u32 {
    COUNTS
        .get(stage as usize)
        .map_or(0, |counter| counter.load(Ordering::Relaxed))
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wait_stats_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wait_stats_test_fail_next(failure: u32) {
    NEXT_FAILURE.store(failure, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wait_stats_test_last_stage() -> u32 {
    LAST_STAGE.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wait_stats_test_should_fail(failure: u32) -> bool {
    consume_failure(failure, ACTIVE_STATS.load(Ordering::Acquire))
}

#[cfg(CONFIG_SCHED_WAIT_STATISTICS_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_wait_stats_test_last_failure() -> u32 {
    LAST_FAILURE.load(Ordering::Relaxed)
}
