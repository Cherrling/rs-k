// SPDX-License-Identifier: GPL-2.0

//! Native optimistic-spin queue state machine.
//!
//! Rust directly defines `osq_lock()` and `osq_unlock()` and owns queue
//! insertion, cancellation, successor stabilization, handoff, and final
//! cleanup. C retains the shared layouts, per-CPU node storage, atomics,
//! memory ordering, and scheduler/virtual-CPU wait policy.

use crate::{bindings, ffi::c_int};
use macros::export;

type Osq = bindings::optimistic_spin_queue;
type Node = bindings::optimistic_spin_node;

const UNLOCKED: c_int = 0;
const FAILURE_CANCEL_WAIT: u32 = 0;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    LockEntry = 0,
    FastAcquire,
    QueueLink,
    WaitAcquire,
    CancelStart,
    CancelRetry,
    CancelStabilized,
    WaitTailClaim,
    WaitNextFound,
    CancelTailMoved,
    CancelUnlinked,
    UnlockEntry,
    UnlockFast,
    UnlockNext,
    UnlockWaitTail,
    UnlockHandoff,
}

#[cfg(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; 16] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];

#[cfg(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[cfg(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)]
fn record(stage: Stage) {
    if let Some(counter) = STAGE_COUNTS.get(stage as usize) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST))]
fn record(_stage: Stage) {}

#[cfg(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)]
fn take_failure(failure: u32) -> bool {
    let armed =
        NEXT_FAILURE.compare_exchange(failure, u32::MAX, Ordering::AcqRel, Ordering::Relaxed);
    if armed.is_ok() {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST))]
fn take_failure(_failure: u32) -> bool {
    false
}

fn take_cancel() -> bool {
    take_failure(FAILURE_CANCEL_WAIT)
}

/// Waits for the successor or moves the tail back to the expected owner.
///
/// # Safety
///
/// `lock` must be a valid OSQ lock and `node` must be the current CPU's
/// initialized node. `old_cpu` must encode the predecessor CPU for a
/// cancellation or `OSQ_UNLOCKED_VAL` for an unlock.
unsafe fn wait_next(lock: *mut Osq, node: *mut Node, old_cpu: c_int) -> *mut Node {
    // SAFETY: The caller guarantees that preemption is disabled, so the
    // current CPU encoding is stable throughout this queue operation.
    let current = unsafe { bindings::rust_helper_osq_current_encoded_cpu() };

    loop {
        // SAFETY: The caller guarantees that `lock` is valid.
        if unsafe { bindings::rust_helper_osq_read_tail(lock) } == current
            // SAFETY: Tail and CPU encoding belong to this queue and CPU.
            && unsafe {
                bindings::rust_helper_osq_try_claim_tail(lock, current, old_cpu)
            }
        {
            record(Stage::WaitTailClaim);
            return core::ptr::null_mut();
        }

        // SAFETY: `node` is the current CPU's live queue node.
        let next = unsafe { bindings::rust_helper_osq_take_next(node) };
        if !next.is_null() {
            record(Stage::WaitNextFound);
            return next;
        }

        // SAFETY: This helper only issues the architecture relaxation.
        unsafe { bindings::rust_helper_osq_relax() };
    }
}

/// Unlinks a cancelled waiter and restores queue ownership.
///
/// # Safety
///
/// `lock` must remain valid, `node` must be the current CPU's linked node,
/// and `prev` must be the predecessor encoded by the node's initial tail
/// observation.
unsafe fn unqueue(lock: *mut Osq, node: *mut Node, mut prev: *mut Node) -> bool {
    loop {
        record(Stage::CancelRetry);
        // SAFETY: `prev` points to the current predecessor's per-CPU node.
        if unsafe { bindings::rust_helper_osq_prev_next_is(prev, node) }
            // SAFETY: The preceding check established the expected link.
            && unsafe {
                bindings::rust_helper_osq_try_unlink_prev_next(prev, node)
            }
        {
            record(Stage::CancelStabilized);
            break;
        }

        // SAFETY: `node` remains live and can observe a racing handoff.
        if unsafe { bindings::rust_helper_osq_load_locked_acquire(node) } {
            record(Stage::WaitAcquire);
            return true;
        }

        // SAFETY: This helper only issues the architecture relaxation.
        unsafe { bindings::rust_helper_osq_relax() };
        // SAFETY: A concurrent cancellation may publish a new predecessor.
        prev = unsafe { bindings::rust_helper_osq_read_prev(node) };
    }

    // SAFETY: `prev` is stable after its successor link was removed.
    let old_cpu = unsafe { bindings::rust_helper_osq_read_node_cpu(prev) };
    // SAFETY: `lock`, `node`, and the encoded predecessor CPU are valid.
    let next = unsafe { wait_next(lock, node, old_cpu) };
    if next.is_null() {
        record(Stage::CancelTailMoved);
        return false;
    }

    // SAFETY: `next` is a stable successor and `prev` is stable.
    unsafe { bindings::rust_helper_osq_write_next_prev(next, prev) };
    // SAFETY: The successor and predecessor pointers are stable.
    unsafe { bindings::rust_helper_osq_link_next(prev, next) };
    record(Stage::CancelUnlinked);
    false
}

/// Acquires the optimistic-spin queue or cancels after insertion.
///
/// # Safety
///
/// `lock` must point to a valid initialized OSQ lock and the caller must
/// have disabled preemption while spinning.
#[export]
unsafe extern "C" fn osq_lock(lock: *mut Osq) -> bool {
    record(Stage::LockEntry);

    // SAFETY: Preemption is disabled and `osq_node` is private per-CPU state.
    let node = unsafe { bindings::rust_helper_osq_current_node() };
    // SAFETY: The current CPU is stable while preemption is disabled.
    let current = unsafe { bindings::rust_helper_osq_current_encoded_cpu() };
    // SAFETY: `node` addresses the current CPU's private queue node.
    unsafe { bindings::rust_helper_osq_init_node(node, current) };

    // SAFETY: `lock` is valid and node initialization precedes publication.
    let old = unsafe { bindings::rust_helper_osq_exchange_tail(lock, current) };
    if old == UNLOCKED {
        record(Stage::FastAcquire);
        return true;
    }

    // SAFETY: The non-zero old tail encodes a live predecessor CPU.
    let prev = unsafe { bindings::rust_helper_osq_decode_cpu(old) };
    // SAFETY: `node` is the current CPU's initialized queue node.
    unsafe { bindings::rust_helper_osq_set_prev(node, prev) };
    // SAFETY: Node initialization and `prev` must precede the link store.
    unsafe { bindings::rust_helper_osq_write_memory_barrier() };
    // SAFETY: `prev` is the published predecessor of `node`.
    unsafe { bindings::rust_helper_osq_link_next(prev, node) };
    record(Stage::QueueLink);

    // Nothing observes `node` until the predecessor link is published above.
    let cancel = take_cancel();
    // SAFETY: The wait helper preserves the exact scheduler and virtual-CPU
    // cancellation predicate while returning the typed `locked` value.
    if unsafe { bindings::rust_helper_osq_wait_locked(node, cancel) } {
        record(Stage::WaitAcquire);
        return true;
    }

    record(Stage::CancelStart);
    // SAFETY: The node is linked and cancellation must remove it in order.
    unsafe { unqueue(lock, node, prev) }
}

/// Releases one optimistic-spin queue ownership token.
///
/// # Safety
///
/// `lock` must be the valid OSQ lock currently owned by this CPU, and
/// preemption must remain disabled across acquisition through release.
#[export]
unsafe extern "C" fn osq_unlock(lock: *mut Osq) {
    record(Stage::UnlockEntry);

    // SAFETY: The current CPU is stable while preemption is disabled.
    let current = unsafe { bindings::rust_helper_osq_current_encoded_cpu() };
    // SAFETY: Release only changes the tail if this CPU still owns it.
    if unsafe { bindings::rust_helper_osq_try_unlock_tail(lock, current) } {
        record(Stage::UnlockFast);
        return;
    }

    // SAFETY: Preemption is disabled and the node belongs to this CPU.
    let node = unsafe { bindings::rust_helper_osq_current_node() };
    // SAFETY: The current CPU's node is live until ownership is handed off.
    let next = unsafe { bindings::rust_helper_osq_take_next(node) };
    if !next.is_null() {
        // SAFETY: `next` is the published successor awaiting this handoff.
        unsafe { bindings::rust_helper_osq_mark_next_locked(next) };
        record(Stage::UnlockNext);
        return;
    }

    // SAFETY: `lock` and `node` are live; zero is the empty-tail sentinel.
    let next = unsafe { wait_next(lock, node, UNLOCKED) };
    if !next.is_null() {
        // SAFETY: `next` is the stabilized successor selected for handoff.
        unsafe { bindings::rust_helper_osq_mark_next_locked(next) };
        record(Stage::UnlockHandoff);
    } else {
        record(Stage::UnlockWaitTail);
    }
}

#[cfg(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native OSQ test observations.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_osq_wait_queue_test_reset() {
        for counter in &STAGE_COUNTS {
            counter.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native OSQ state-machine stage count.
    ///
    /// # Safety
    ///
    /// `stage` is accepted as a u32 value and is bounds-checked before use.
    #[export]
    pub(crate) unsafe extern "C" fn rust_osq_wait_queue_test_count(stage: u32) -> u32 {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed native OSQ injected failures.
    ///
    /// # Safety
    ///
    /// This function has no pointer arguments.
    #[export]
    pub(crate) unsafe extern "C" fn rust_osq_wait_queue_test_failure_count() -> u32 {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native OSQ failure stage.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_osq_wait_queue_test_fail_next(failure: u32) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
