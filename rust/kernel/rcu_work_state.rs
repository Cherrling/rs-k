// SPDX-License-Identifier: GPL-2.0-only

//! Native RCU work handoff state.
//!
//! Rust directly defines queueing, grace-period transfer, and flushing for an
//! `rcu_work`. Rust owns PENDING admission, target publication, RCU callback
//! publication, post-grace workqueue ordering, failure rollback, and final
//! flush sequencing. C retains the layouts, atomic and IRQ primitives, RCU
//! callback API, frozen workqueue entries, flush implementation, and complete
//! fallback and C-only state machines.

use crate::bindings;
use macros::export;

#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type RcuWork = bindings::rcu_work;
type RcuHead = bindings::callback_head;
type Workqueue = bindings::workqueue_struct;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    QueueEntry = 0,
    QueueClaimed = 1,
    QueueDisabled = 2,
    QueueDuplicate = 3,
    QueuePublished = 4,
    FlushEntry = 5,
    FlushPending = 6,
    FlushWait = 7,
    FlushBarrier = 8,
    FlushIdle = 9,
    CallbackEntry = 10,
    CallbackQueued = 11,
}

#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 12;
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_RCU_WORK_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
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
    #[cfg(not(CONFIG_RCU_WORK_STATE_KUNIT_TEST))]
    let _ = stage;
    false
}

/// Resets native RCU work counters and failure selection.
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_work_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native RCU work stage counter.
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_work_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected RCU work failures.
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_work_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one RCU work stage for the next injected failure.
#[cfg(CONFIG_RCU_WORK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_work_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Hands an RCU work from the RCU callback into its published workqueue.
///
/// # Safety
///
/// The RCU core must call this only for a live `rcu_work` whose target
/// workqueue was published before the RCU callback was queued.
#[export]
unsafe extern "C" fn rcu_work_rcufn(rcu: *mut RcuHead) {
    record(Stage::CallbackEntry);
    // SAFETY: The RCU core supplies the head embedded in the published
    // rcu_work and the object remains live through this callback.
    let rwork = unsafe { bindings::rust_helper_rcu_work_from_rcu(rcu) };
    // SAFETY: RCU work callbacks must enter the frozen workqueue entry with
    // local interrupts disabled, matching the original callback contract.
    unsafe { bindings::rust_helper_rcu_work_irq_disable() };
    // SAFETY: Target publication completed before call_rcu_hurry() made the
    // containing object visible to this callback.
    let wq = unsafe { bindings::rust_helper_rcu_work_get_wq(rwork) };
    // SAFETY: The work member belongs to the same live rcu_work.
    let work = unsafe { bindings::rust_helper_rcu_work_work(rwork) };
    // SAFETY: The published target is live, work is off queue with PENDING
    // claimed by queue_rcu_work(), and interrupts are disabled.
    unsafe { bindings::rust_helper_rcu_work_queue(wq, work) };
    record(Stage::CallbackQueued);
    // SAFETY: This restores the caller IRQ state after the frozen queue entry.
    unsafe { bindings::rust_helper_rcu_work_irq_enable() };
}

/// Queues work after an RCU grace period.
///
/// # Safety
///
/// `wq` must remain live while the queued RCU work is pending, and `rwork`
/// must be initialized and remain stable until its work callback and flush
/// complete.
#[export]
unsafe extern "C" fn queue_rcu_work(wq: *mut Workqueue, rwork: *mut RcuWork) -> bool {
    record(Stage::QueueEntry);
    if inject_failure(Stage::QueueEntry) {
        return false;
    }

    // SAFETY: The work member belongs to the caller-provided live rcu_work.
    let work = unsafe { bindings::rust_helper_rcu_work_work(rwork) };
    // SAFETY: This atomic read observes the idle or already-pending state.
    // Its value is restored only if the same call uniquely claimed PENDING.
    let old_data = unsafe { bindings::rust_helper_rcu_work_data(work) };
    // SAFETY: PENDING is the per-object atomic admission token in retained
    // work_struct storage.
    if !unsafe { bindings::rust_helper_rcu_work_claim_pending(work) } {
        record(Stage::QueueDuplicate);
        return false;
    }
    record(Stage::QueueClaimed);

    // SAFETY: This call uniquely owns PENDING and preserves the retained
    // warning and publication-barrier behavior for a disabled inner work.
    if unsafe { bindings::rust_helper_rcu_work_reject_if_disabled(work) } {
        record(Stage::QueueDisabled);
        return false;
    }
    if inject_failure(Stage::QueueClaimed) {
        // SAFETY: No RCU callback or target has been published by this call,
        // so restoring the pre-claim atomic word makes the object idle again.
        unsafe { bindings::rust_helper_rcu_work_restore_data(work, old_data) };
        return false;
    }

    // SAFETY: The target workqueue must outlive the pending RCU work, and the
    // target is published before the callback becomes visible to RCU.
    unsafe { bindings::rust_helper_rcu_work_set_wq(rwork, wq) };
    // SAFETY: The exact live rcu_work is published with the direct Rust
    // callback only after its target has been stored.
    unsafe {
        bindings::rust_helper_rcu_work_call_rcu_hurry(rwork, Some(rcu_work_rcufn));
    }
    record(Stage::QueuePublished);
    true
}

/// Waits for the RCU half and subsequent work execution to finish.
///
/// # Safety
///
/// `rwork` must be an initialized live object. The caller must follow the
/// established no-concurrent-new-queue contract when interpreting the idle
/// result.
#[export]
unsafe extern "C" fn flush_rcu_work(rwork: *mut RcuWork) -> bool {
    record(Stage::FlushEntry);
    // SAFETY: The work member belongs to the caller-provided live rcu_work.
    let work = unsafe { bindings::rust_helper_rcu_work_work(rwork) };
    // SAFETY: PENDING is read from the retained atomic work state.
    if unsafe { bindings::rust_helper_rcu_work_pending(work) } {
        record(Stage::FlushPending);
        if inject_failure(Stage::FlushWait) {
            return false;
        }
        // SAFETY: The pending work may still be owned by the RCU subsystem;
        // draining the RCU callback is required before flushing its work half.
        unsafe { bindings::rust_helper_rcu_work_barrier() };
        record(Stage::FlushBarrier);
        // SAFETY: The RCU callback can no longer be running and the work half
        // remains live until this retained flush completes.
        let _waited = unsafe { bindings::rust_helper_rcu_work_flush(work) };
        true
    } else {
        record(Stage::FlushIdle);
        if inject_failure(Stage::FlushWait) {
            return false;
        }
        // SAFETY: The caller retains the live work item through the retained
        // flush operation.
        unsafe { bindings::rust_helper_rcu_work_flush(work) }
    }
}
