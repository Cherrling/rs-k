// SPDX-License-Identifier: GPL-2.0-only

//! Native work-item queue and execution lifecycle.
//!
//! Rust directly defines `__queue_work()` and `process_one_work()`. Rust owns
//! pending-state selection, pwq and pool selection, active and inactive
//! insertion, execution claims, callback publication, completion ordering,
//! and test-only rollback. C retains layouts, locks, RCU, lists, hash tables,
//! tracing, lockdep, scheduler interaction, and the callback ABI.

use crate::bindings;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Work = bindings::work_struct;
type Worker = bindings::worker;
type Workqueue = bindings::workqueue_struct;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    QueueEntry = 0,
    QueueWarn = 1,
    QueueReject = 2,
    QueueCpu = 3,
    QueueLookup = 4,
    QueueLastPool = 5,
    QueueLock = 6,
    QueueReady = 7,
    QueuePrepare = 8,
    QueueActive = 9,
    QueueInactive = 10,
    QueueKick = 11,
    QueueComplete = 12,
    ProcessEntry = 13,
    ProcessBegin = 14,
    ProcessPublish = 15,
    ProcessExecute = 16,
    ProcessComplete = 17,
}

#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
const STAGE_COUNT: usize = 18;
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
    {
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
            return true;
        }
    }
    #[cfg(not(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
    false
}

/// Resets native work lifecycle counters and failure selection.
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_work_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native work lifecycle stage counter.
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_work_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected work lifecycle failures.
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_work_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one work lifecycle stage for the next injected failure.
#[cfg(CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_work_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Queues one work item on a selected CPU and workqueue.
///
/// # Safety
///
/// The caller must have claimed `work` through its PENDING bit and must have
/// local interrupts disabled. `wq` and `work` must remain valid until this
/// function returns or publishes the work item.
#[export]
unsafe extern "C" fn __queue_work(cpu: i32, wq: *mut Workqueue, work: *mut Work) {
    // SAFETY: The queueing API requires local interrupts to be disabled.
    unsafe { bindings::rust_helper_workqueue_queue_assert_irqs_disabled() };
    record(Stage::QueueEntry);
    if inject_failure(Stage::QueueEntry) {
        // SAFETY: The caller claimed PENDING and supplies stable storage.
        unsafe { bindings::rust_helper_workqueue_clear_pending(work) };
        return;
    }

    // SAFETY: The caller supplies a live workqueue and work item.
    unsafe { bindings::rust_helper_workqueue_queue_warn_deprecated(wq, work) };
    record(Stage::QueueWarn);
    // SAFETY: The helper checks the workqueue lifecycle flags and caller.
    if unsafe { bindings::rust_helper_workqueue_queue_rejected(wq, work) } {
        record(Stage::QueueReject);
        // SAFETY: The work is off queue and PENDING was claimed by the caller.
        unsafe { bindings::rust_helper_workqueue_clear_pending(work) };
        return;
    }

    // SAFETY: The workqueue and its pwq mappings are RCU protected.
    unsafe { bindings::rust_helper_workqueue_queue_rcu_lock() };

    loop {
        // SAFETY: The workqueue remains valid inside the RCU read section.
        let selected_cpu = unsafe { bindings::rust_helper_workqueue_select_cpu(cpu, wq) };
        record(Stage::QueueCpu);
        if inject_failure(Stage::QueueCpu) {
            // SAFETY: The work is still off queue and owns PENDING.
            unsafe { bindings::rust_helper_workqueue_clear_pending(work) };
            // SAFETY: This releases the RCU section acquired above.
            unsafe { bindings::rust_helper_workqueue_queue_rcu_unlock() };
            return;
        }

        // SAFETY: RCU protects the per-CPU pwq lookup.
        let mut pwq = unsafe { bindings::rust_helper_workqueue_lookup_pwq(wq, selected_cpu) };
        record(Stage::QueueLookup);
        // SAFETY: A published pwq points to a live pool under RCU.
        let mut pool = unsafe { bindings::rust_helper_workqueue_pwq_pool(pwq) };
        // SAFETY: get_work_pool() requires an RCU read section.
        let last_pool = unsafe { bindings::rust_helper_workqueue_work_pool(work) };
        record(Stage::QueueLastPool);

        if !last_pool.is_null() && last_pool != pool &&
            // SAFETY: The workqueue remains live under RCU.
            !unsafe { bindings::rust_helper_workqueue_is_ordered(wq) }
        {
            // SAFETY: The last pool is live under RCU.
            unsafe { bindings::rust_helper_workqueue_pool_lock(last_pool) };
            // SAFETY: The last pool is locked and work remains live.
            let running =
                unsafe { bindings::rust_helper_workqueue_running_pwq_locked(last_pool, work, wq) };
            if !running.is_null() {
                pwq = running;
                // SAFETY: A running work's current pwq remains live.
                pool = unsafe { bindings::rust_helper_workqueue_pwq_pool(pwq) };
            } else {
                // SAFETY: This releases the lock acquired immediately above.
                unsafe { bindings::rust_helper_workqueue_pool_unlock(last_pool) };
                // SAFETY: The selected pool remains live under RCU.
                unsafe { bindings::rust_helper_workqueue_pool_lock(pool) };
            }
        } else {
            // SAFETY: The selected pool remains live under RCU.
            unsafe { bindings::rust_helper_workqueue_pool_lock(pool) };
        }
        record(Stage::QueueLock);

        if inject_failure(Stage::QueueLock) {
            // SAFETY: The selected pool is locked and still owns the work's
            // off-queue state.
            unsafe { bindings::rust_helper_workqueue_clear_pending_for_pool(work, pool) };
            // SAFETY: This releases the selected pool lock.
            unsafe { bindings::rust_helper_workqueue_pool_unlock(pool) };
            // SAFETY: This releases the RCU section.
            unsafe { bindings::rust_helper_workqueue_queue_rcu_unlock() };
            return;
        }

        // SAFETY: The selected pool is locked and RCU protected.
        if unsafe { bindings::rust_helper_workqueue_pwq_refcnt(pwq) } == 0 {
            // SAFETY: The workqueue remains live under RCU.
            if unsafe { bindings::rust_helper_workqueue_is_unbound(wq) } {
                // SAFETY: Release the pool lock before retrying pwq selection.
                unsafe { bindings::rust_helper_workqueue_pool_unlock(pool) };
                // SAFETY: This is the architecture relaxation primitive.
                unsafe { bindings::rust_helper_workqueue_cpu_relax() };
                continue;
            }
            // SAFETY: This path reports a corrupt per-CPU pwq reference.
            unsafe { bindings::rust_helper_workqueue_warn_zero_refcnt(wq, selected_cpu) };
        }

        // SAFETY: The selected pool is locked and the pwq remains live.
        unsafe { bindings::rust_helper_workqueue_trace_queue(cpu, pwq, work) };
        // SAFETY: The locked pool protects the work's queue state.
        if !unsafe { bindings::rust_helper_workqueue_work_entry_empty(work) } {
            // SAFETY: This reports the duplicate queue state.
            unsafe { bindings::rust_helper_workqueue_warn_work_queued(work, wq) };
            // SAFETY: This releases the selected pool lock.
            unsafe { bindings::rust_helper_workqueue_pool_unlock(pool) };
            // SAFETY: This releases the RCU section.
            unsafe { bindings::rust_helper_workqueue_queue_rcu_unlock() };
            return;
        }
        record(Stage::QueueReady);

        // SAFETY: The selected pwq is locked and work is not yet linked.
        let mut flags = unsafe { bindings::rust_helper_workqueue_prepare_queue(pwq) };
        record(Stage::QueuePrepare);
        if inject_failure(Stage::QueuePrepare) {
            // SAFETY: This restores the in-flight count and clears PENDING.
            unsafe { bindings::rust_helper_workqueue_cancel_queue(pwq, pool, work) };
            // SAFETY: This releases the selected pool lock.
            unsafe { bindings::rust_helper_workqueue_pool_unlock(pool) };
            // SAFETY: This releases the RCU section.
            unsafe { bindings::rust_helper_workqueue_queue_rcu_unlock() };
            return;
        }

        let mut wake_task = ptr::null_mut();
        // SAFETY: The selected pool is locked and protects its inactive list.
        if unsafe { bindings::rust_helper_workqueue_pwq_inactive_empty(pwq) } &&
            // SAFETY: The selected pool is locked and owns the active count.
            unsafe { bindings::rust_helper_workqueue_pwq_tryinc_nr_active(pwq) }
        {
            // SAFETY: The selected pool is locked.
            if unsafe { bindings::rust_helper_workqueue_pool_worklist_empty(pool) } {
                // SAFETY: The selected pool is locked.
                unsafe { bindings::rust_helper_workqueue_set_progress(pool) };
            }
            record(Stage::QueueActive);
            // SAFETY: The work is owned by this queue transition.
            unsafe { bindings::rust_helper_workqueue_trace_activate(work) };
            // SAFETY: The selected pool is locked and owns the active list.
            unsafe {
                bindings::rust_helper_workqueue_insert_active(pwq, pool, work, flags);
            };
            // SAFETY: The selected pool is locked and the work is active.
            unsafe { bindings::rust_helper_workqueue_kick_pool(pool, &mut wake_task) };
            record(Stage::QueueKick);
        } else {
            // SAFETY: The inactive bit is part of the work data ABI.
            flags |= unsafe { bindings::rust_helper_workqueue_inactive_flag() };
            record(Stage::QueueInactive);
            // SAFETY: The selected pool is locked and owns the inactive list.
            unsafe { bindings::rust_helper_workqueue_insert_inactive(pwq, work, flags) };
        }

        // SAFETY: This releases the selected pool lock.
        unsafe { bindings::rust_helper_workqueue_pool_unlock(pool) };
        if !wake_task.is_null() {
            // SAFETY: RCU kept the selected task alive until wake publication.
            unsafe { bindings::rust_helper_workqueue_wake_task(wake_task) };
        }
        // SAFETY: This releases the RCU section.
        unsafe { bindings::rust_helper_workqueue_queue_rcu_unlock() };
        record(Stage::QueueComplete);
        return;
    }
}

/// Processes one work item on a worker.
///
/// # Safety
///
/// The caller must hold `worker->pool->lock` and must pass a work item linked
/// to that worker's scheduled list. The function returns with the same pool
/// lock held. The work item may be freed by its callback.
#[export]
unsafe extern "C" fn process_one_work(worker: *mut Worker, work: *mut Work) {
    // SAFETY: The work remains queued while the worker holds the pool lock.
    let pwq = unsafe { bindings::rust_helper_workqueue_process_pwq(work) };
    record(Stage::ProcessEntry);
    if inject_failure(Stage::ProcessEntry) {
        return;
    }

    let mut context = MaybeUninit::<bindings::rust_workqueue_process_context>::uninit();
    // SAFETY: The worker owns the queued work under the pool lock, and the
    // helper initializes every context field needed after the callback.
    unsafe {
        bindings::rust_helper_workqueue_process_prepare(worker, work, pwq, context.as_mut_ptr());
    }
    // SAFETY: The helper initialized the complete process context.
    let context = unsafe { context.assume_init_mut() };
    record(Stage::ProcessBegin);

    let mut wake_task = ptr::null_mut();
    // SAFETY: The worker and work are claimed under the pool lock.
    unsafe {
        bindings::rust_helper_workqueue_process_publish(worker, work, pwq, &mut wake_task);
    }
    record(Stage::ProcessPublish);

    // SAFETY: PENDING is clear and the execution context is initialized.
    unsafe {
        bindings::rust_helper_workqueue_process_enter(worker, work, pwq, context, wake_task);
    }
    record(Stage::ProcessExecute);
    if let Some(func) = context.func {
        // SAFETY: The workqueue callback ABI requires a live work pointer.
        unsafe { func(work) };
    }

    // SAFETY: The callback returned and the helper restores the pool lock.
    unsafe {
        bindings::rust_helper_workqueue_process_leave(worker, work, pwq, context);
    }
    record(Stage::ProcessComplete);
}
