// SPDX-License-Identifier: GPL-2.0-only

//! Native task publication into the scheduler.
//!
//! Rust directly defines `wake_up_new_task()` and owns the pi-lock region,
//! running-state publication, fork CPU selection, runqueue locking, activation,
//! wakeup preemption, optional scheduler-class callback, and unlock order. C
//! retains the raw lock operations, scheduler layout, CPU migration primitive,
//! utilization initialization, tracepoint, and scheduling-class callbacks.

use crate::bindings;
use core::ffi::c_int;
use macros::export;

#[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type RqFlags = bindings::rq_flags;
type Task = bindings::task_struct;

const RQ_FLAGS_STORAGE_WORDS: usize =
    (bindings::RQ_FLAGS_SIZE as usize).div_ceil(core::mem::size_of::<usize>());
const TASK_RUNNING: u32 = bindings::TASK_RUNNING;
const WF_FORK: c_int = bindings::RUST_TASK_FORK_PUBLICATION_WF_FORK as c_int;
const ENQUEUE_FLAGS: c_int = (bindings::RUST_TASK_FORK_PUBLICATION_ENQUEUE_NOCLOCK
    | bindings::RUST_TASK_FORK_PUBLICATION_ENQUEUE_INITIAL) as c_int;
const STAGE_ENTRY: u32 = 0;
const STAGE_STATE_RUNNING: u32 = 1;
const STAGE_RECENT_CPU: u32 = 2;
const STAGE_CPU_SELECTED: u32 = 3;
const STAGE_RQ_LOCKED: u32 = 4;
const STAGE_CLOCK_UPDATED: u32 = 5;
const STAGE_UTIL_AVG_READY: u32 = 6;
const STAGE_ACTIVATED: u32 = 7;
const STAGE_TRACED: u32 = 8;
const STAGE_PREEMPTION: u32 = 9;
const STAGE_TASK_WOKEN: u32 = 10;
const STAGE_RQ_REPINNED: u32 = 11;
const STAGE_COMPLETE: u32 = 12;
#[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;

#[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
static TEST_STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[inline]
fn record_stage(_stage: u32) {
    #[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
    if let Some(count) = TEST_STAGE_COUNTS.get(_stage as usize) {
        count.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
fn test_stage_count(stage: u32) -> u32 {
    TEST_STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::SeqCst))
}

/// Returns the number of native publication entry calls observed.
#[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
#[export]
extern "C" fn rust_fork_pub_test_entry_count() -> u32 {
    test_stage_count(STAGE_ENTRY)
}

/// Returns the number of completed native publication calls observed.
#[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
#[export]
extern "C" fn rust_fork_pub_test_complete_count() -> u32 {
    test_stage_count(STAGE_COMPLETE)
}

/// Returns the number of observations for one publication stage.
#[cfg(CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST)]
#[export]
extern "C" fn rust_fork_pub_test_stage_count(stage: u32) -> u32 {
    test_stage_count(stage)
}

/// Publishes a newly constructed task and makes it runnable.
///
/// # Safety
///
/// `task` must be a live, fully constructed task that has not yet been
/// published to the scheduler. The caller transfers the publication
/// responsibility for that task to this function.
#[cfg(CONFIG_RUST_TASK_FORK_PUBLICATION)]
#[export]
unsafe extern "C" fn wake_up_new_task(task: *mut Task) {
    record_stage(STAGE_ENTRY);

    let mut storage = [0_usize; RQ_FLAGS_STORAGE_WORDS];
    let rf = storage.as_mut_ptr().cast::<RqFlags>();

    // SAFETY: The caller guarantees that the unpublished task remains live.
    // The helper acquires the pi lock and records the interrupt state in rf.
    unsafe {
        bindings::rust_helper_fork_pub_lock_pi(task, rf);
    }

    // SAFETY: The pi lock serializes task-state publication.
    unsafe {
        core::ptr::addr_of_mut!((*task).__state).write_volatile(TASK_RUNNING);
    }
    record_stage(STAGE_STATE_RUNNING);

    // SAFETY: The pi lock keeps the task CPU stable.
    let cpu = unsafe { bindings::rust_helper_fork_pub_task_cpu(task) };
    // SAFETY: The task remains live and the pi lock serializes this write.
    unsafe {
        core::ptr::addr_of_mut!((*task).recent_used_cpu).write_volatile(cpu);
    }
    record_stage(STAGE_RECENT_CPU);

    let mut wake_flags = WF_FORK;
    // SAFETY: The caller owns task->pi_lock and task is not yet on a runqueue.
    let selected = unsafe { bindings::select_task_rq(task, cpu, &mut wake_flags) };
    // SAFETY: The task is unpublished and the pi lock keeps CPU placement stable.
    unsafe {
        bindings::rust_helper_fork_pub_set_cpu(task, selected as u32);
    }
    record_stage(STAGE_CPU_SELECTED);

    // SAFETY: The pi lock remains held and the selected CPU is now published.
    let rq = unsafe { bindings::rust_helper_fork_pub_rq_lock(task, rf) };
    record_stage(STAGE_RQ_LOCKED);
    // SAFETY: The helper acquired the runqueue lock and initialized rf.
    #[cfg(CONFIG_LOCKDEP)]
    unsafe {
        bindings::rust_helper_sched_resched_assert_locked(rq)
    };

    // SAFETY: The runqueue lock protects the selected runqueue clock.
    unsafe { bindings::update_rq_clock(rq) };
    record_stage(STAGE_CLOCK_UPDATED);

    // SAFETY: The task is placed on this runqueue and the lock is held.
    unsafe { bindings::rust_helper_fork_pub_util_avg(task) };
    record_stage(STAGE_UTIL_AVG_READY);

    // SAFETY: The task is live, placed on rq, and the runqueue lock is held.
    unsafe { bindings::activate_task(rq, task, ENQUEUE_FLAGS) };
    record_stage(STAGE_ACTIVATED);

    // SAFETY: The task is queued and remains live under the runqueue lock.
    unsafe { bindings::rust_helper_fork_pub_trace(task) };
    record_stage(STAGE_TRACED);

    // SAFETY: The task is queued and the caller holds its runqueue lock.
    unsafe { bindings::wakeup_preempt(rq, task, wake_flags) };
    record_stage(STAGE_PREEMPTION);

    // SAFETY: The runqueue lock remains held and the scheduling class is live.
    if unsafe { bindings::rust_helper_fork_pub_has_task_woken(task) } {
        // SAFETY: The raw runqueue lock remains held while lockdep pinning is
        // temporarily removed around the scheduling-class callback.
        unsafe { bindings::rust_helper_sched_rq_unpin_lock(rq, rf) };
        // SAFETY: The callback uses the runqueue lock contract of the caller.
        unsafe { bindings::rust_helper_fork_pub_task_woken(rq, task) };
        record_stage(STAGE_TASK_WOKEN);
        // SAFETY: Reinstate the original runqueue lock pin context.
        unsafe { bindings::rust_helper_sched_rq_repin_lock(rq, rf) };
        record_stage(STAGE_RQ_REPINNED);
    }

    // SAFETY: This releases the runqueue lock while the pi lock remains held.
    unsafe { bindings::rust_helper_fork_pub_rq_unlock(rq, task, rf) };
    // SAFETY: This restores the interrupt state saved by the pi-lock helper.
    unsafe { bindings::rust_helper_fork_pub_unlock_pi(task, rf) };
    record_stage(STAGE_COMPLETE);
}
