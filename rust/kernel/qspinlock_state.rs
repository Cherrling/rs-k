// SPDX-License-Identifier: GPL-2.0-or-later

//! Native queued spinlock slow-path state machine.
//!
//! Rust owns pending ownership, queue-node selection and initialization,
//! tail publication, predecessor linking, local waiter observation, final
//! acquisition, successor handoff, node-exhaustion recovery, and cleanup. C
//! helpers retain architecture atomics, per-CPU node storage, MCS layout
//! operations, barriers, tracing, and the ordinary export metadata.

use crate::{bindings, ffi::c_int};
use macros::export;

type Spinlock = bindings::qspinlock;
type McsNode = bindings::mcs_spinlock;

const fn field_mask(offset: u32, bits: u32) -> u32 {
    ((1u32 << bits) - 1) << offset
}

const LOCKED_MASK: u32 = field_mask(bindings::_Q_LOCKED_OFFSET, bindings::_Q_LOCKED_BITS);
const PENDING_MASK: u32 = field_mask(bindings::_Q_PENDING_OFFSET, bindings::_Q_PENDING_BITS);
const TAIL_MASK: u32 = field_mask(bindings::_Q_TAIL_IDX_OFFSET, bindings::_Q_TAIL_IDX_BITS)
    | field_mask(bindings::_Q_TAIL_CPU_OFFSET, bindings::_Q_TAIL_CPU_BITS);
const LOCKED_VAL: u32 = bindings::_Q_LOCKED_VAL;
const PENDING_VAL: u32 = bindings::_Q_PENDING_VAL;
const MAX_NODES: c_int = bindings::_Q_MAX_NODES as c_int;
const PENDING_LOOPS: c_int = bindings::_Q_PENDING_LOOPS as c_int;

const NON_LOCKED_MASK: u32 = !LOCKED_MASK;
const FAILURE_NODE_EXHAUSTION: u32 = 0;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    SlowpathEntry = 0,
    PendingWait,
    PendingClaim,
    PendingRollback,
    QueuePath,
    NodeExhaustion,
    NodeInitialized,
    TailPublished,
    PreviousLinked,
    LocalWait,
    NextWait,
    Handoff,
    DirectTry,
    DirectAcquire,
    FinalCmpxchg,
    SetLocked,
    NodeReleased,
}

#[cfg(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; 17] = [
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
    AtomicU32::new(0),
];

#[cfg(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[cfg(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)]
fn record(stage: Stage) {
    if let Some(counter) = STAGE_COUNTS.get(stage as usize) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST))]
fn record(_stage: Stage) {}

#[cfg(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST))]
fn take_failure(_failure: u32) -> bool {
    false
}

/// Completes one contended slow-path acquisition.
///
/// # Safety
///
/// `lock` must point to a valid queued spinlock, the caller must have observed
/// contention in its fast path, and the caller must permit spinning.
unsafe fn contended(lock: *mut Spinlock) {
    record(Stage::QueuePath);
    // SAFETY: The caller guarantees that `lock` is valid.
    unsafe { bindings::rust_helper_qspinlock_event_slowpath() };

    let mut index: c_int = 0;
    // SAFETY: This CPU is preempt-disabled while acquiring a spinlock.
    let base = unsafe { bindings::rust_helper_qspinlock_node_begin(&mut index) };
    // SAFETY: The index was produced by the per-CPU node storage.
    let tail = unsafe { bindings::rust_helper_qspinlock_encode_tail(index) };

    // SAFETY: The caller guarantees that `lock` is valid.
    unsafe { bindings::rust_helper_qspinlock_trace_begin(lock) };

    if index >= MAX_NODES || take_failure(FAILURE_NODE_EXHAUSTION) {
        record(Stage::NodeExhaustion);
        // SAFETY: This path emulates or reaches the documented node limit.
        unsafe { bindings::rust_helper_qspinlock_event_no_node() };

        loop {
            record(Stage::DirectTry);
            // SAFETY: The caller guarantees that `lock` is valid.
            let mut expected = unsafe { bindings::rust_helper_qspinlock_read_val(lock) };
            if expected == 0 {
                // SAFETY: `expected` is local writable storage and `lock` is valid.
                let acquired = unsafe {
                    bindings::rust_helper_qspinlock_try_cmpxchg_acquire(
                        lock,
                        &mut expected,
                        LOCKED_VAL,
                    )
                };
                if acquired {
                    record(Stage::DirectAcquire);
                    break;
                }
            }
            // SAFETY: This helper performs only an architecture relaxation.
            unsafe { bindings::rust_helper_qspinlock_relax() };
        }

        // SAFETY: The caller guarantees that `lock` is valid.
        unsafe { bindings::rust_helper_qspinlock_trace_end(lock) };
        // SAFETY: The per-CPU count was incremented above.
        unsafe { bindings::rust_helper_qspinlock_node_end() };
        record(Stage::NodeReleased);
        return;
    }

    // SAFETY: `base` addresses this CPU's four-node array and `index < 4`.
    let node = unsafe { bindings::rust_helper_qspinlock_grab_node(base, index) };
    // SAFETY: `index` identifies a usable nested node slot.
    unsafe { bindings::rust_helper_qspinlock_event_use_node(index) };
    // SAFETY: The increment must be ordered before initializing the node.
    unsafe { bindings::rust_helper_qspinlock_barrier() };
    // SAFETY: `node` is the dedicated slot selected above.
    unsafe { bindings::rust_helper_qspinlock_init_mcs(node) };
    record(Stage::NodeInitialized);

    // SAFETY: The caller guarantees that `lock` is valid.
    let mut expected = unsafe { bindings::rust_helper_qspinlock_read_val(lock) };
    if expected == 0 {
        // SAFETY: `expected` is local writable storage and `lock` is valid.
        let acquired = unsafe {
            bindings::rust_helper_qspinlock_try_cmpxchg_acquire(lock, &mut expected, LOCKED_VAL)
        };
        if acquired {
            record(Stage::DirectAcquire);
            // SAFETY: The caller guarantees that `lock` is valid.
            unsafe { bindings::rust_helper_qspinlock_trace_end(lock) };
            // SAFETY: The per-CPU count was incremented above.
            unsafe { bindings::rust_helper_qspinlock_node_end() };
            record(Stage::NodeReleased);
            return;
        }
    }

    // SAFETY: Node initialization must precede tail publication.
    unsafe { bindings::rust_helper_qspinlock_write_memory_barrier() };
    // SAFETY: `lock` is valid and `tail` identifies the initialized node.
    let old = unsafe { bindings::rust_helper_qspinlock_xchg_tail(lock, tail) };
    record(Stage::TailPublished);

    let mut next: *mut McsNode = core::ptr::null_mut();
    if old & TAIL_MASK != 0 {
        // SAFETY: The old tail names a live waiter encoded by the lock word.
        let prev = unsafe { bindings::rust_helper_qspinlock_decode_tail(old) };
        // SAFETY: `prev` is a live waiter and `node` is the current candidate.
        unsafe { bindings::rust_helper_qspinlock_link_next(prev, node) };
        record(Stage::PreviousLinked);
        // SAFETY: `node` is the current CPU's initialized MCS wait node.
        unsafe { bindings::rust_helper_qspinlock_wait_mcs_locked(node) };
        record(Stage::LocalWait);
        // SAFETY: The node is initialized and cannot be reused until release.
        next = unsafe { bindings::rust_helper_qspinlock_read_next(node) };
        if !next.is_null() {
            // SAFETY: `next` is a published successor node that may be written.
            unsafe { bindings::rust_helper_qspinlock_prefetch(next) };
        }
    }

    // SAFETY: `lock` is valid and the current waiter is now the queue head.
    let mut current = unsafe { bindings::rust_helper_qspinlock_wait_locked_pending_acquire(lock) };
    let mut acquired = false;
    if current & TAIL_MASK == tail {
        record(Stage::FinalCmpxchg);
        // SAFETY: `current` is local writable storage and `lock` is valid.
        acquired = unsafe {
            bindings::rust_helper_qspinlock_try_cmpxchg_relaxed(lock, &mut current, LOCKED_VAL)
        };
    }

    if !acquired {
        record(Stage::SetLocked);
        // SAFETY: The current waiter acquired ownership by setting LOCKED.
        unsafe { bindings::rust_helper_qspinlock_set_locked(lock) };
        if next.is_null() {
            record(Stage::NextWait);
            // SAFETY: The node remains live until this waiter releases it.
            next = unsafe { bindings::rust_helper_qspinlock_wait_next_relaxed(node) };
        }
        // SAFETY: `next` is the published successor that now receives ownership.
        unsafe { bindings::rust_helper_qspinlock_release_next(next) };
        record(Stage::Handoff);
    }

    // SAFETY: The caller guarantees that `lock` is valid.
    unsafe { bindings::rust_helper_qspinlock_trace_end(lock) };
    // SAFETY: The per-CPU count was incremented exactly once above.
    unsafe { bindings::rust_helper_qspinlock_node_end() };
    record(Stage::NodeReleased);
}

/// Acquires a queued spinlock through its contended slow path.
///
/// # Safety
///
/// `lock` must point to a valid queued spinlock and `val` must be the value
/// observed by the inline fast path before it entered this function.
#[export]
#[link_section = ".spinlock.text"]
unsafe extern "C" fn queued_spin_lock_slowpath(lock: *mut Spinlock, mut val: u32) {
    record(Stage::SlowpathEntry);
    // SAFETY: The caller guarantees that `lock` is valid.
    if unsafe { bindings::rust_helper_qspinlock_virt_spin(lock) } {
        return;
    }

    if val == PENDING_VAL {
        record(Stage::PendingWait);
        let mut count = PENDING_LOOPS;
        // SAFETY: `count` is local writable storage and `lock` is valid.
        val = unsafe { bindings::rust_helper_qspinlock_wait_pending_relaxed(lock, &mut count) };
    }

    if val & NON_LOCKED_MASK == 0 {
        record(Stage::PendingClaim);
        // SAFETY: The caller guarantees that `lock` is valid.
        val = unsafe { bindings::rust_helper_qspinlock_fetch_set_pending_acquire(lock) };

        if val & NON_LOCKED_MASK != 0 {
            record(Stage::PendingRollback);
            if val & PENDING_MASK == 0 {
                // SAFETY: This waiter set PENDING and therefore owns rollback.
                unsafe { bindings::rust_helper_qspinlock_clear_pending(lock) };
            }
        } else {
            if val & LOCKED_MASK != 0 {
                // SAFETY: PENDING is held and `lock` is valid.
                unsafe { bindings::rust_helper_qspinlock_wait_locked_release_acquire(lock) };
            }
            // SAFETY: The previous owner released and this waiter owns PENDING.
            unsafe { bindings::rust_helper_qspinlock_clear_pending_set_locked(lock) };
            // SAFETY: Observability only; no lock state is changed.
            unsafe { bindings::rust_helper_qspinlock_event_pending() };
            return;
        }
    }

    // SAFETY: Queueing is required and the caller permits spinning.
    unsafe { contended(lock) };
}

#[cfg(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native qspinlock slow-path test observations.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_qspinlock_slowpath_test_reset() {
        for counter in &STAGE_COUNTS {
            counter.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native qspinlock slow-path stage count.
    ///
    /// # Safety
    ///
    /// `stage` is accepted as a u32 value and is bounds-checked before use.
    #[export]
    pub(crate) unsafe extern "C" fn rust_qspinlock_slowpath_test_count(stage: u32) -> u32 {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed native qspinlock injected failures.
    ///
    /// # Safety
    ///
    /// This function has no pointer arguments.
    #[export]
    pub(crate) unsafe extern "C" fn rust_qspinlock_slowpath_test_failure_count() -> u32 {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native qspinlock slow-path failure stage.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_qspinlock_slowpath_test_fail_next(failure: u32) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
