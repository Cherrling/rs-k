// SPDX-License-Identifier: GPL-2.0-only

//! Native non-RT read-write semaphore wait and wake state.
//!
//! Rust directly defines the four internal transitions reached from the
//! native public rwsem layer after its count and owner fast paths. Rust owns
//! waiter publication and removal, reader batching, writer handoff,
//! optimistic owner waiting, cancellation, wake-queue ordering, task
//! references, and final state restoration. C retains layouts and named
//! synchronization, scheduler, list, atomic, and wake-queue primitives.

use crate::{
    bindings,
    ffi::{c_int, c_long, c_uint, c_ulong},
};
use core::{mem::MaybeUninit, ptr};
use macros::export;

type Rwsem = bindings::rw_semaphore;
type Task = bindings::task_struct;
type Waiter = bindings::rwsem_waiter;
type ListHead = bindings::list_head;
type WakeQ = bindings::wake_q_head;

const READER_OWNED: c_ulong = bindings::RWSEM_READER_OWNED as c_ulong;
const NONSPINNABLE: c_ulong = bindings::RWSEM_NONSPINNABLE as c_ulong;
const OWNER_FLAGS_MASK: c_ulong = bindings::RWSEM_OWNER_FLAGS_MASK as c_ulong;

const WRITER_MASK: c_long = bindings::RWSEM_WRITER_MASK as c_long;
const WAITERS: c_long = bindings::RWSEM_FLAG_WAITERS as c_long;
const HANDOFF: c_long = bindings::RWSEM_FLAG_HANDOFF as c_long;
const READER_SHIFT: c_long = bindings::RWSEM_READER_SHIFT as c_long;
const READER_BIAS: c_long = bindings::RWSEM_READER_BIAS as c_long;

const STOLE_LOCK: c_uint = bindings::RWSEM_RUST_STOLE_LOCK as c_uint;
const STEAL_WAKE_READERS: c_uint = bindings::RWSEM_RUST_STEAL_WAKE_READERS as c_uint;

const WRITE_ACQUIRED: c_uint = bindings::RWSEM_RUST_WRITE_ACQUIRED;
const WRITE_HANDOFF: c_uint = bindings::RWSEM_RUST_WRITE_HANDOFF;

const WAKE_NONE: c_uint = bindings::RWSEM_RUST_WAKE_NONE;
const WAKE_ANY: c_uint = bindings::RWSEM_RUST_WAKE_ANY;
const WAKE_CLASS_READERS: c_uint = bindings::RWSEM_RUST_WAKE_CLASS_READERS;

const WAKE_ANY_TYPE: c_uint = 0;
const WAKE_READERS_TYPE: c_uint = 1;
const WAKE_READ_OWNED_TYPE: c_uint = 2;

const MAX_READERS_WAKEUP: c_long = 0x100;
const NSEC_PER_USEC: u64 = bindings::NSEC_PER_USEC as u64;

const OWNER_NULL: c_uint = 1;
const OWNER_WRITER: c_uint = 2;
const OWNER_READER: c_uint = 4;
const OWNER_NONSPINNABLE: c_uint = 8;

const STAGE_READ_ENTRY: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_READ_ENTRY;
const STAGE_READ_STEAL: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_READ_STEAL;
const STAGE_READ_QUEUE: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_READ_QUEUE;
const STAGE_READ_WAKE: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_READ_WAKE;
const STAGE_READ_LOOP: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_READ_LOOP;
const STAGE_READ_CANCEL: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_READ_CANCEL;
const STAGE_READ_COMPLETE: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_READ_COMPLETE;
const STAGE_WRITE_ENTRY: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WRITE_ENTRY;
const STAGE_WRITE_SPIN: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WRITE_SPIN;
const STAGE_WRITE_QUEUE: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WRITE_QUEUE;
const STAGE_WRITE_LOOP: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WRITE_LOOP;
const STAGE_WRITE_HANDOFF: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WRITE_HANDOFF;
const STAGE_WRITE_CANCEL: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WRITE_CANCEL;
const STAGE_WRITE_COMPLETE: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WRITE_COMPLETE;
const STAGE_WAKE_ENTRY: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WAKE_ENTRY;
const STAGE_WAKE_MARK: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WAKE_MARK;
const STAGE_WAKE_COMPLETE: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_WAKE_COMPLETE;
const STAGE_DOWNGRADE_WAKE: u32 = bindings::RUST_RWSEM_WAKE_STATE_STAGE_DOWNGRADE_WAKE;

const FAILURE_AFTER_WAITER: u32 = bindings::RUST_RWSEM_WAKE_STATE_FAILURE_AFTER_WAITER;

const EVENT_SLEEP_READER: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_SLEEP_READER;
const EVENT_SLEEP_WRITER: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_SLEEP_WRITER;
const EVENT_WAKE_READER: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_WAKE_READER;
const EVENT_WAKE_WRITER: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_WAKE_WRITER;
const EVENT_OPT_LOCK: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_OPT_LOCK;
const EVENT_OPT_FAIL: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_OPT_FAIL;
const EVENT_OPT_NOSPIN: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_OPT_NOSPIN;
const EVENT_RLOCK: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_RLOCK;
const EVENT_RLOCK_STEAL: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_STEAL;
const EVENT_RLOCK_FAST: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_FAST;
const EVENT_RLOCK_FAIL: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_FAIL;
const EVENT_RLOCK_HANDOFF: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_HANDOFF;
const EVENT_WLOCK: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_WLOCK;
const EVENT_WLOCK_FAIL: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_WLOCK_FAIL;
const EVENT_WLOCK_HANDOFF: u32 = bindings::RUST_RWSEM_WAKE_STATE_EVENT_WLOCK_HANDOFF;

#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = STAGE_DOWNGRADE_WAKE as usize + 1;
#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
static FAILURE_TARGET: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: u32) {
    #[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
    if let Some(count) = STAGE_COUNTS.get(stage as usize) {
        count.fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn take_failure(sem: *mut Rwsem, failure: u32) -> bool {
    #[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
    {
        if FAILURE_TARGET.load(Ordering::Acquire) != sem as usize {
            return false;
        }

        if NEXT_FAILURE
            .compare_exchange(failure, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_TARGET.store(0, Ordering::Release);
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST))]
    let _ = (sem, failure);
    false
}

#[inline]
fn owner_flags(owner: c_ulong) -> c_ulong {
    owner & OWNER_FLAGS_MASK
}

#[inline]
fn owner_task(owner: c_ulong) -> *mut Task {
    (owner & !OWNER_FLAGS_MASK) as *mut Task
}

/// Records a reader-owner value while preserving the nonspinnable bit.
///
/// # Safety
///
/// `sem` must be a valid rwsem, and `owner` must remain a valid task pointer
/// for the owner observation lifetime.
#[inline]
unsafe fn set_reader_owner_value(sem: *mut Rwsem, owner: *mut Task) {
    // SAFETY: The caller guarantees that `sem` is valid.
    let old = unsafe { bindings::rust_rwsem_read_owner(sem) };
    let value = owner as c_ulong | READER_OWNED | (old & NONSPINNABLE);
    // SAFETY: The caller guarantees that `sem` is valid; the value encodes a
    // retained task observation and the reader/nonspinnable flags.
    unsafe { bindings::rust_rwsem_set_owner_value(sem, value) };
}

/// Records the current task as a reader owner.
///
/// # Safety
///
/// `sem` must be valid and the caller must be in a task with preemption
/// disabled across the count-to-owner publication.
#[inline]
unsafe fn set_reader_owner_current(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees a current task and a valid semaphore.
    let owner = unsafe { bindings::rust_rwsem_current() } as *mut Task;
    // SAFETY: The current task and semaphore satisfy the observation contract.
    unsafe { set_reader_owner_value(sem, owner) };
}

/// Returns the current task without acquiring a reference.
///
/// # Safety
///
/// The caller must be in a valid task and keep the task live through all
/// blocking operations.
#[inline]
unsafe fn current_task() -> *mut Task {
    // SAFETY: The caller guarantees a current task.
    (unsafe { bindings::rust_rwsem_current() }) as *mut Task
}

/// Records one lock-stat event.
///
/// # Safety
///
/// Lock events must be initialized by the kernel before this call.
#[inline]
unsafe fn event(event: u32, value: usize) {
    // SAFETY: The caller guarantees initialized lock-event storage.
    unsafe { bindings::rust_helper_rwsem_wake_event(event, value) };
}

/// Initializes the wake queue on a stable stack location.
///
/// # Safety
///
/// `wake_q` must point to writable stack storage that does not move before
/// its final drain.
#[inline]
unsafe fn wake_q_init(wake_q: *mut WakeQ) {
    // SAFETY: The caller guarantees stable writable wake-queue storage.
    unsafe { bindings::rust_helper_rwsem_wake_wake_q_init(wake_q) };
}

/// Returns whether a wake queue still contains tasks.
///
/// # Safety
///
/// `wake_q` must have been initialized with `wake_q_init`.
#[inline]
unsafe fn wake_q_empty(wake_q: *mut WakeQ) -> bool {
    // SAFETY: The caller guarantees an initialized wake queue.
    unsafe { bindings::rust_helper_rwsem_wake_wake_q_empty(wake_q) }
}

/// Drains an initialized wake queue.
///
/// # Safety
///
/// `wake_q` must be initialized and no longer observed by another task.
#[inline]
unsafe fn wake_up_q(wake_q: *mut WakeQ) {
    // SAFETY: The caller guarantees exclusive ownership of an initialized
    // wake queue.
    unsafe { bindings::rust_helper_rwsem_wake_up_q(wake_q) };
}

/// Reads the current first waiter while wait_lock is held.
///
/// # Safety
///
/// `sem` must be valid and its wait lock held when the returned pointer is
/// dereferenced.
#[inline]
unsafe fn first_waiter(sem: *mut Rwsem) -> *mut Waiter {
    // SAFETY: The caller guarantees validity of `sem`.
    unsafe { bindings::rust_helper_rwsem_wake_first_waiter(sem) }
}

/// Replaces the first-waiter pointer.
///
/// # Safety
///
/// `sem` must be valid and its wait lock held when updating the list.
#[inline]
unsafe fn set_first_waiter(sem: *mut Rwsem, waiter: *mut Waiter) {
    // SAFETY: The caller owns wait_lock and guarantees the published waiter
    // remains live for the duration of list membership.
    unsafe { bindings::rust_helper_rwsem_wake_set_first_waiter(sem, waiter) };
}

/// Returns the next waiter after `waiter`, stopping at the list sentinel.
///
/// # Safety
///
/// `sem` and `waiter` must be valid, `waiter` must be linked, and wait_lock
/// must be held.
unsafe fn next_waiter(sem: *mut Rwsem, waiter: *mut Waiter) -> *mut Waiter {
    // SAFETY: These checks establish the linked-list invariant.
    let next = unsafe { bindings::rust_helper_rwsem_wake_waiter_list_first(waiter) };
    // SAFETY: The caller holds wait_lock, so the head is stable.
    if next == unsafe { first_waiter(sem) } {
        ptr::null_mut()
    } else {
        next
    }
}

/// Removes `waiter` without clearing count flags.
///
/// # Safety
///
/// `sem` and `waiter` must be valid and wait_lock must be held.
unsafe fn del_waiter_primary(sem: *mut Rwsem, waiter: *mut Waiter) -> bool {
    // SAFETY: The waiter layout is valid under the caller's lifetime contract.
    if unsafe { bindings::rust_helper_rwsem_wake_waiter_list_empty(waiter) } {
        // SAFETY: The head is protected by wait_lock.
        unsafe { set_first_waiter(sem, ptr::null_mut()) };
        return false;
    }

    // SAFETY: The head protected by wait_lock determines whether this waiter
    // is the current sentinel owner.
    if unsafe { first_waiter(sem) } == waiter {
        // SAFETY: A non-empty waiter list has a first entry.
        let next = unsafe { bindings::rust_helper_rwsem_wake_waiter_list_first(waiter) };
        // SAFETY: The waiter is linked and wait_lock is held.
        unsafe { set_first_waiter(sem, next) };
    }
    // SAFETY: The caller holds wait_lock and the waiter is linked.
    unsafe { bindings::rust_helper_rwsem_wake_waiter_del(waiter) };
    true
}

/// Removes `waiter` and updates count phase flags.
///
/// # Safety
///
/// `sem` and `waiter` must be valid and wait_lock must be held.
unsafe fn del_waiter(sem: *mut Rwsem, waiter: *mut Waiter) -> bool {
    // SAFETY: The caller holds wait_lock.
    unsafe { bindings::rust_helper_rwsem_wake_assert_wait_lock_held(sem) };
    // SAFETY: The arguments satisfy the linked-list contract.
    if unsafe { del_waiter_primary(sem, waiter) } {
        return true;
    }

    let flags = HANDOFF | WAITERS;
    // SAFETY: `sem` is valid and the caller holds wait_lock.
    unsafe { bindings::rust_helper_rwsem_wake_count_andnot(sem, flags) };
    false
}

/// Handles an unqueued writer acquisition immediately before the waiter is
/// added to the queue.
///
/// # Safety
///
/// `sem` must be valid and preemption must remain disabled.
unsafe fn try_write_lock_unqueued(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller holds the optimistic-spinning preemption contract.
    let acquired = unsafe { bindings::rust_rwsem_write_unqueued(sem) };
    // SAFETY: Lock events are initialized for the running kernel.
    unsafe { event(EVENT_OPT_LOCK, usize::from(acquired)) };
    acquired
}

/// Decides whether optimistic owner spinning may begin.
///
/// # Safety
///
/// `sem` must be valid and preemption must be disabled.
unsafe fn can_spin_on_owner(sem: *mut Rwsem) -> bool {
    #[cfg(CONFIG_RWSEM_SPIN_ON_OWNER)]
    {
        // SAFETY: The scheduler and lock-event state are initialized.
        if unsafe { bindings::rust_helper_rwsem_wake_need_resched() } {
            // SAFETY: Lock-event storage is initialized.
            unsafe { event(EVENT_OPT_FAIL, 1) };
            return false;
        }

        // SAFETY: The caller guarantees a valid semaphore.
        let owner = unsafe { bindings::rust_rwsem_read_owner(sem) };
        let flags = owner_flags(owner);
        let task = owner_task(owner);
        let mut ret = true;

        if flags & NONSPINNABLE != 0
            || (!task.is_null()
                && flags & READER_OWNED == 0
                // SAFETY: Preemption is disabled, so the observed writer task
                // cannot be freed while its owner field still matches.
                && !unsafe { bindings::rust_helper_rwsem_wake_owner_on_cpu(task) })
        {
            ret = false;
        }

        // SAFETY: Lock-event storage is initialized.
        unsafe { event(EVENT_OPT_FAIL, usize::from(!ret)) };
        ret
    }
    #[cfg(not(CONFIG_RWSEM_SPIN_ON_OWNER))]
    {
        let _ = sem;
        false
    }
}

/// Classifies an owner value for optimistic spinning.
fn owner_state(owner: c_ulong) -> c_uint {
    let flags = owner_flags(owner);

    if flags & NONSPINNABLE != 0 {
        OWNER_NONSPINNABLE
    } else if flags & READER_OWNED != 0 {
        OWNER_READER
    } else if owner_task(owner).is_null() {
        OWNER_NULL
    } else {
        OWNER_WRITER
    }
}

/// Spins until the writer owner changes or can no longer run.
///
/// # Safety
///
/// `sem` must be valid and preemption must be disabled throughout the
/// optimistic-spin contract.
unsafe fn spin_on_owner(sem: *mut Rwsem) -> c_uint {
    #[cfg(CONFIG_RWSEM_SPIN_ON_OWNER)]
    {
        // SAFETY: The caller provides the preemption-disabled contract.
        unsafe { bindings::rust_helper_rwsem_wake_assert_preempt_disabled() };

        // SAFETY: `sem` is valid and an owner observation does not dereference
        // the stale reader address.
        let owner = unsafe { bindings::rust_rwsem_read_owner(sem) };
        let flags = owner_flags(owner);
        let state = owner_state(owner);
        if state != OWNER_WRITER {
            return state;
        }
        let task = owner_task(owner);

        loop {
            // SAFETY: The caller keeps preemption disabled while observing the
            // owner field and task lifetime.
            let new_owner = unsafe { bindings::rust_rwsem_read_owner(sem) };
            let new_flags = owner_flags(new_owner);
            let new_task = owner_task(new_owner);

            if new_task != task || new_flags != flags {
                return owner_state(new_owner);
            }

            // SAFETY: This barrier enforces the owner-matches-before-on-cpu
            // ordering required before dereferencing `task`.
            unsafe { bindings::rust_helper_rwsem_wake_barrier() };

            // SAFETY: Preemption was disabled before checking the owner, and
            // the new read above still matched `task`.
            let need_resched = unsafe { bindings::rust_helper_rwsem_wake_need_resched() };
            // SAFETY: The task remains live and the owner observation matched it
            // while preemption is disabled.
            let owner_on_cpu = unsafe { bindings::rust_helper_rwsem_wake_owner_on_cpu(task) };
            if need_resched || !owner_on_cpu {
                return OWNER_NONSPINNABLE;
            }

            // SAFETY: The scheduler remains initialized.
            unsafe { bindings::rust_helper_rwsem_wake_cpu_relax() };
        }
    }
    #[cfg(not(CONFIG_RWSEM_SPIN_ON_OWNER))]
    {
        let _ = sem;
        OWNER_NONSPINNABLE
    }
}

/// Computes the reader-owned optimistic-spin deadline.
///
/// # Safety
///
/// `sem` must be valid and preemption must be disabled.
unsafe fn reader_spin_threshold(sem: *mut Rwsem) -> u64 {
    #[cfg(CONFIG_RWSEM_SPIN_ON_OWNER)]
    {
        // SAFETY: The caller guarantees a valid semaphore.
        let count = unsafe { bindings::rust_rwsem_read_count(sem) };
        let mut readers = count >> READER_SHIFT;
        if readers > 30 {
            readers = 30;
        }
        let delta = ((20 + readers) as u64) * NSEC_PER_USEC / 2;
        // SAFETY: The scheduler clock is initialized.
        (unsafe { bindings::rust_helper_rwsem_wake_sched_clock() }) + delta
    }
    #[cfg(not(CONFIG_RWSEM_SPIN_ON_OWNER))]
    {
        let _ = sem;
        0
    }
}

/// Runs the complete optimistic writer-spin loop or OSQ cancellation.
///
/// # Safety
///
/// `sem` must be valid and preemption must be disabled.
unsafe fn optimistic_spin(sem: *mut Rwsem) -> bool {
    #[cfg(CONFIG_RWSEM_SPIN_ON_OWNER)]
    {
        let mut taken = false;
        let mut prev_owner_state = OWNER_NULL;
        let mut loop_count = 0;
        let mut spin_threshold = 0;

        // SAFETY: The semaphore OSQ storage was initialized by rwsem setup.
        if !unsafe { bindings::osq_lock(&mut (*sem).osq) } {
            // SAFETY: Lock-event storage is initialized.
            unsafe { event(EVENT_OPT_FAIL, 1) };
            return false;
        }

        loop {
            // SAFETY: Preemption remains disabled across the OSQ acquisition.
            let state = unsafe { spin_on_owner(sem) };
            if state == OWNER_NONSPINNABLE {
                break;
            }

            // SAFETY: The optimistic path has disabled preemption.
            taken = unsafe { try_write_lock_unqueued(sem) };
            if taken {
                break;
            }

            if state == OWNER_READER {
                if prev_owner_state != OWNER_READER {
                    // SAFETY: An owner observation is advisory but requires
                    // preemption disabled, which holds throughout this path.
                    let owner = unsafe { bindings::rust_rwsem_read_owner(sem) };
                    if owner & NONSPINNABLE != 0 {
                        break;
                    }
                    // SAFETY: The caller owns the preemption-disabled contract.
                    spin_threshold = unsafe { reader_spin_threshold(sem) };
                    loop_count = 0;
                } else {
                    loop_count += 1;
                    if loop_count & 0xf == 0 {
                        // SAFETY: The scheduler clock and preemption context
                        // are initialized.
                        let clock = unsafe { bindings::rust_helper_rwsem_wake_sched_clock() };
                        if clock > spin_threshold {
                            // SAFETY: The caller keeps preemption disabled
                            // and the semaphore valid.
                            unsafe { bindings::rust_rwsem_set_nonspinnable(sem) };
                            // SAFETY: Lock-event storage is initialized.
                            unsafe { event(EVENT_OPT_NOSPIN, 1) };
                            break;
                        }
                    }
                }
            }

            if state != OWNER_WRITER {
                // SAFETY: The scheduler and lock-event state are initialized.
                if unsafe { bindings::rust_helper_rwsem_wake_need_resched() } {
                    break;
                }
                // SAFETY: Preemption is disabled and the current task is live.
                let current = unsafe { current_task() };
                // SAFETY: The task and scheduler state remain live.
                if unsafe { bindings::rust_helper_rwsem_wake_rt_or_dl_task(current) }
                    && prev_owner_state != OWNER_WRITER
                {
                    break;
                }
            }

            prev_owner_state = state;
            // SAFETY: The scheduler remains initialized.
            unsafe { bindings::rust_helper_rwsem_wake_cpu_relax() };
        }

        // SAFETY: `osq_lock` acquired this semaphore's queue token above.
        unsafe { bindings::osq_unlock(&mut (*sem).osq) };
        // SAFETY: Lock-event storage is initialized.
        unsafe { event(EVENT_OPT_FAIL, usize::from(!taken)) };
        taken
    }
    #[cfg(not(CONFIG_RWSEM_SPIN_ON_OWNER))]
    {
        let _ = sem;
        false
    }
}

/// Wakes the head writer or batches up to 256 waiting readers.
///
/// # Safety
///
/// `sem` must be valid, wait_lock must be held, `wake_q` must be initialized,
/// and `sem->first_waiter` must be non-null.
unsafe fn mark_wake(sem: *mut Rwsem, wake_type: c_uint, wake_q: *mut WakeQ) {
    // SAFETY: The caller holds wait_lock.
    unsafe { bindings::rust_helper_rwsem_wake_assert_wait_lock_held(sem) };
    record(STAGE_WAKE_MARK);

    // SAFETY: The non-null head is protected by wait_lock.
    let mut waiter = unsafe { first_waiter(sem) };

    // SAFETY: The head waiter is live while wait_lock is held.
    if unsafe { bindings::rust_helper_rwsem_wake_waiter_is_writer(waiter) } {
        if wake_type == WAKE_ANY_TYPE {
            // SAFETY: The waiter task is live and wake_q_add establishes the
            // reference needed by the later drain.
            let task = unsafe { bindings::rust_helper_rwsem_wake_waiter_task(waiter) };
            // SAFETY: `wake_q` is initialized and `task` remains live.
            unsafe { bindings::rust_helper_rwsem_wake_wake_q_add(wake_q, task) };
            // SAFETY: Lock-event storage is initialized.
            unsafe { event(EVENT_WAKE_WRITER, 1) };
        }
        return;
    }

    // SAFETY: The caller guarantees semaphore validity.
    if unsafe { bindings::rust_rwsem_read_count(sem) } < 0 {
        return;
    }

    // SAFETY: The caller holds wait_lock, so the stored timeout is stable.
    let timeout = unsafe { bindings::rust_helper_rwsem_wake_waiter_timeout(waiter) };
    let mut adjustment: c_long = 0;

    if wake_type != WAKE_READ_OWNED_TYPE {
        adjustment = READER_BIAS;
        // SAFETY: The count is valid and wait_lock serializes phase changes.
        let old_count =
            unsafe { bindings::rust_helper_rwsem_wake_count_fetch_add(sem, adjustment) };

        if old_count & WRITER_MASK != 0 {
            // SAFETY: The timeout comparison preserves jiffies wraparound.
            if unsafe { bindings::rust_helper_rwsem_wake_time_expired(timeout) } {
                if old_count & HANDOFF == 0 {
                    adjustment -= HANDOFF;
                    // SAFETY: Lock-event storage is initialized.
                    unsafe { event(EVENT_RLOCK_HANDOFF, 1) };
                }
                // SAFETY: The waiter is linked and wait_lock is held.
                unsafe { bindings::rust_helper_rwsem_wake_waiter_set_handoff(waiter, true) };
            }

            // SAFETY: The caller holds wait_lock and owns the count correction
            // for the speculative reader grant above.
            unsafe { bindings::rust_helper_rwsem_wake_count_add(sem, -adjustment) };
            return;
        }

        // SAFETY: The waiter task remains live for this observation under the
        // waiter/task lifetime contract.
        let owner = unsafe { bindings::rust_helper_rwsem_wake_waiter_task(waiter) };
        // SAFETY: A successful reader count grant records the selected reader
        // owner before the batch is published.
        unsafe { set_reader_owner_value(sem, owner) };
    }

    let mut wlist_storage = MaybeUninit::<ListHead>::uninit();
    // The local list stays at one stable stack address.
    let wlist = wlist_storage.as_mut_ptr();
    // SAFETY: The local temporary list is writable and stable.
    unsafe { bindings::rust_helper_rwsem_wake_list_init(wlist) };

    let mut woken: c_long = 0;
    loop {
        // SAFETY: `waiter` is linked and wait_lock is held.
        let next = unsafe { next_waiter(sem, waiter) };

        // SAFETY: The waiter type is stable while wait_lock is held.
        if !unsafe { bindings::rust_helper_rwsem_wake_waiter_is_writer(waiter) } {
            woken += 1;
            // SAFETY: The waiter is linked and the local list is initialized.
            unsafe { bindings::rust_helper_rwsem_wake_list_move_tail(waiter, wlist) };

            // SAFETY: The wait-list head is protected by wait_lock.
            if unsafe { first_waiter(sem) } == waiter {
                // SAFETY: `next` was captured before moving this waiter.
                unsafe { set_first_waiter(sem, next) };
            }

            if woken >= MAX_READERS_WAKEUP {
                break;
            }
        }

        if next.is_null() {
            break;
        }
        waiter = next;
    }

    adjustment = woken.wrapping_mul(READER_BIAS).wrapping_sub(adjustment);
    // SAFETY: Lock-event storage is initialized.
    unsafe { event(EVENT_WAKE_READER, woken as usize) };

    // SAFETY: The count is valid and wait_lock serializes phase updates.
    let old_count = unsafe { bindings::rust_rwsem_read_count(sem) };
    // SAFETY: The first waiter is observed under wait_lock.
    if unsafe { first_waiter(sem) }.is_null() {
        adjustment -= WAITERS;
        if old_count & HANDOFF != 0 {
            adjustment -= HANDOFF;
        }
    } else if woken != 0 && old_count & HANDOFF != 0 {
        adjustment -= HANDOFF;
    }

    if adjustment != 0 {
        // SAFETY: The caller holds wait_lock and all phase decisions above are
        // complete before the aggregate count update.
        unsafe { bindings::rust_helper_rwsem_wake_count_add(sem, adjustment) };
    }

    loop {
        // SAFETY: The temporary list is initialized and contains only reader
        // waiters moved above.
        let waiter = unsafe { bindings::rust_helper_rwsem_wake_list_take(wlist) };
        if waiter.is_null() {
            break;
        }

        // SAFETY: The waiter remains live and its task is published until the
        // release store below.
        let task = unsafe { bindings::rust_helper_rwsem_wake_waiter_task(waiter) };
        // SAFETY: The protocol guarantees a non-null task before reference
        // acquisition; taking the reference permits wake delivery after the
        // waiter pointer is cleared.
        let task = unsafe { bindings::rust_helper_rwsem_wake_task_get(task) };
        // SAFETY: The explicit reference is held and wait_lock prevents a
        // competing reader slowpath from observing a partially released
        // waiter.
        unsafe {
            bindings::rust_helper_rwsem_wake_waiter_task_store_release(waiter, ptr::null_mut())
        };
        // SAFETY: `wake_q` is initialized and `task` owns the reference that
        // `wake_q_add_safe` transfers to the wake queue.
        unsafe { bindings::rust_helper_rwsem_wake_wake_q_add_safe(wake_q, task) };
    }
}

/// Removes a cancelled waiter and wakes the next eligible head.
///
/// # Safety
///
/// `sem` and `waiter` must be valid, wait_lock must be held, and `wake_q`
/// must point to writable stack storage. This function releases wait_lock
/// with IRQ restore.
unsafe fn del_wake_waiter(sem: *mut Rwsem, waiter: *mut Waiter, wake_q: *mut WakeQ) {
    // SAFETY: The caller holds wait_lock, so equality and membership are
    // stable.
    let first = unsafe { first_waiter(sem) } == waiter;
    // SAFETY: The wake queue storage is stable and writable.
    unsafe { wake_q_init(wake_q) };

    // SAFETY: The caller holds wait_lock and owns the waiter.
    if unsafe { del_waiter(sem, waiter) } && first {
        // SAFETY: `del_waiter` established a non-null head when an item
        // remains.
        if !unsafe { first_waiter(sem) }.is_null() {
            // SAFETY: wait_lock is held and the wake queue is initialized.
            unsafe { mark_wake(sem, WAKE_ANY_TYPE, wake_q) };
        }
    }

    // SAFETY: The caller holds wait_lock paired with the original IRQ state.
    unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };
    // SAFETY: The wake queue is initialized and exclusively owned here.
    if !unsafe { wake_q_empty(wake_q) } {
        // SAFETY: Every queued task carries its matching reference.
        unsafe { wake_up_q(wake_q) };
    }
}

/// Publishes a reader waiter into an existing or empty wait list.
///
/// # Safety
///
/// `sem` and `waiter` must be valid and wait_lock must be held.
unsafe fn publish_waiter(sem: *mut Rwsem, waiter: *mut Waiter, first: *mut Waiter) {
    if first.is_null() {
        // SAFETY: The empty list transitions to the first waiter; the caller
        // owns the associated count transition.
        unsafe { bindings::rust_helper_rwsem_wake_set_first_waiter(sem, waiter) };
    } else {
        // SAFETY: Both waiters are stable under wait_lock and `first` owns the
        // intrusive sentinel.
        unsafe { bindings::rust_helper_rwsem_wake_waiter_add_tail(waiter, first) };
    }
}

/// Classifies the readers or any waiter selected after a count transition.
///
/// # Safety
///
/// `sem` must be valid, wait_lock must be held, and `wake_q` must be
/// initialized.
unsafe fn conditional_wake(sem: *mut Rwsem, count: c_long, wake_q: *mut WakeQ) {
    // SAFETY: The caller holds wait_lock for the wake classification.
    let class = unsafe { bindings::rust_rwsem_cond_wake(sem, count) };

    if class == WAKE_NONE {
        return;
    }

    let wake_type = if class == WAKE_CLASS_READERS {
        WAKE_READERS_TYPE
    } else if class == WAKE_ANY {
        WAKE_ANY_TYPE
    } else {
        // The frozen Wave 7 classifier has only the three declared results.
        // Conservatively avoid touching the queue if an impossible value is
        // observed.
        return;
    };

    // SAFETY: Every caller checks the head before entering the wake protocol.
    if !unsafe { first_waiter(sem) }.is_null() {
        // SAFETY: wait_lock is held and `wake_q` is initialized.
        unsafe { mark_wake(sem, wake_type, wake_q) };
    }
}

/// Direct Rust entry for a contended reader acquisition.
///
/// # Safety
///
/// `sem` must be valid in the native non-RT representation, the caller must
/// be a task with preemption disabled, and `state` must be a valid task state.
#[export]
unsafe extern "C" fn rust_rwsem_down_read_slowpath(
    sem: *mut Rwsem,
    count: c_long,
    state: c_uint,
) -> bool {
    record(STAGE_READ_ENTRY);
    // SAFETY: The public Rust prelude supplies a live semaphore, current task,
    // and preemption-disabled context.
    let task = unsafe { current_task() };

    let mut wake_storage = MaybeUninit::<WakeQ>::uninit();
    // The wake queue remains at one stable stack address until every member is
    // drained or transferred.
    let wake_q = wake_storage.as_mut_ptr();
    // SAFETY: `wake_q` is stable writable storage.
    unsafe { wake_q_init(wake_q) };

    // SAFETY: The caller supplies the frozen Wave 7 count snapshot.
    let steal = unsafe { bindings::rust_rwsem_reader_slow_steal(sem, count) };
    if steal & STOLE_LOCK != 0 {
        record(STAGE_READ_STEAL);
        // SAFETY: The reader lock was stolen and lock events are initialized.
        unsafe { event(EVENT_RLOCK_STEAL, 1) };

        if steal & STEAL_WAKE_READERS != 0 {
            // SAFETY: The semaphore wait lock is initialized.
            unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irq(sem) };
            // SAFETY: The first waiter is observed under wait_lock.
            if !unsafe { first_waiter(sem) }.is_null() {
                // SAFETY: wait_lock is held and the wake queue is initialized.
                unsafe { mark_wake(sem, WAKE_READ_OWNED_TYPE, wake_q) };
            }
            // SAFETY: wait_lock is held and its matching IRQ lock was taken.
            unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };
            // SAFETY: The wake queue is exclusively owned.
            unsafe { wake_up_q(wake_q) };
            record(STAGE_READ_WAKE);
        }

        // SAFETY: The successful reader is owned by the current task and the
        // debug helper enforces the original reader-owner diagnostic.
        let owned = unsafe { bindings::rust_rwsem_is_reader_owned(sem) };
        // SAFETY: `sem` remains live and debug state is initialized.
        unsafe { bindings::rust_helper_rwsem_wake_debug_warn_reader(sem, !owned) };
        record(STAGE_READ_COMPLETE);
        return true;
    }

    let mut waiter_storage = MaybeUninit::<Waiter>::zeroed();
    // `waiter_storage` is stable stack storage for the complete blocked or
    // rollback lifetime.
    let waiter = waiter_storage.as_mut_ptr();
    // SAFETY: The deadline helper implements the exact jiffies timeout policy.
    let timeout: c_ulong = unsafe { bindings::rust_helper_rwsem_wake_waiter_deadline() };
    // SAFETY: `task` is live, `waiter` is stable, and this initializes its list
    // head and private fields before publication.
    unsafe { bindings::rust_helper_rwsem_wake_waiter_init(waiter, task, false, timeout) };

    // SAFETY: The wait lock is initialized and protects waiter publication.
    unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irq(sem) };
    // SAFETY: The wait-list head is stable under wait_lock.
    let first = unsafe { first_waiter(sem) };
    let mut adjustment = -READER_BIAS;

    if first.is_null() {
        // SAFETY: The caller holds wait_lock while checking writer ownership.
        if unsafe { bindings::rust_rwsem_read_count(sem) } & WRITER_MASK == 0 {
            // SAFETY: The empty queue plus no writer phase establishes the
            // dependency required for the reader fast completion.
            unsafe { bindings::rust_helper_rwsem_wake_smp_acquire_after_ctrl_dep() };
            // SAFETY: wait_lock was acquired above.
            unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };
            // SAFETY: The reader owns the count and preemption remains disabled.
            unsafe { set_reader_owner_current(sem) };
            // SAFETY: Lock-event storage is initialized.
            unsafe { event(EVENT_RLOCK_FAST, 1) };
            // SAFETY: The reader-owner publication is complete and debug state
            // is initialized.
            let owned = unsafe { bindings::rust_rwsem_is_reader_owned(sem) };
            // SAFETY: `sem` remains live through this diagnostic query.
            unsafe { bindings::rust_helper_rwsem_wake_debug_warn_reader(sem, !owned) };
            record(STAGE_READ_COMPLETE);
            return true;
        }
        adjustment += WAITERS;
        // SAFETY: wait_lock is held and the waiter fields are initialized.
        unsafe { publish_waiter(sem, waiter, first) };
    } else {
        // SAFETY: wait_lock is held and both waiters are live.
        unsafe { publish_waiter(sem, waiter, first) };
    }

    // SAFETY: The waiter is published, wait_lock is held, and the caller
    // owns this stack waiter until its terminal removal.
    let count = unsafe { bindings::rust_helper_rwsem_wake_count_add_return(sem, adjustment) };
    record(STAGE_READ_QUEUE);

    if take_failure(sem, FAILURE_AFTER_WAITER) {
        // SAFETY: The waiter is published, wait_lock is held, and deletion
        // releases the matching IRQ lock and drains any selected wakeup.
        unsafe { del_wake_waiter(sem, waiter, wake_q) };
        // SAFETY: This task entered with preemption disabled and can restore
        // its running state after the rollback.
        unsafe { bindings::rust_helper_rwsem_wake_set_current_running() };
        // SAFETY: Lock-event storage is initialized.
        unsafe { event(EVENT_RLOCK_FAIL, 1) };
        record(STAGE_READ_COMPLETE);
        return false;
    }

    // SAFETY: wait_lock is held, the waiter list is stable, and `wake_q` is
    // initialized.
    unsafe { conditional_wake(sem, count, wake_q) };
    // SAFETY: wait_lock was acquired above.
    unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };
    // SAFETY: The wake queue is initialized and exclusively owned here.
    if !unsafe { wake_q_empty(wake_q) } {
        // SAFETY: Queued tasks carry their required references.
        unsafe { wake_up_q(wake_q) };
    }
    record(STAGE_READ_WAKE);

    // SAFETY: The semaphore remains live and maintains the contention trace.
    unsafe { bindings::rust_helper_rwsem_wake_contention_begin_read(sem) };
    // SAFETY: `state` is supplied by the public Rust reader entry.
    unsafe { bindings::rust_helper_rwsem_wake_set_current_state(state) };

    let uninterruptible = state == bindings::TASK_UNINTERRUPTIBLE;
    if uninterruptible {
        // SAFETY: The semaphore and blocker storage are live.
        unsafe { bindings::rust_helper_rwsem_wake_hung_set(sem, false) };
    }

    record(STAGE_READ_LOOP);
    loop {
        // SAFETY: The waiter remains published until this acquire load either
        // observes the release publication or proceeds to removal.
        if unsafe { bindings::rust_helper_rwsem_wake_waiter_task_load_acquire(waiter) }.is_null() {
            break;
        }

        // SAFETY: The current task and requested wait state are valid.
        if unsafe { bindings::rust_helper_rwsem_wake_signal_pending(state, task) } {
            // SAFETY: The wait lock serializes cancellation with mark_wake.
            unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irq(sem) };
            // SAFETY: `waiter.task` is read again under wait_lock.
            if !unsafe { bindings::rust_helper_rwsem_wake_waiter_task(waiter) }.is_null() {
                record(STAGE_READ_CANCEL);
                // SAFETY: The caller holds wait_lock and owns the linked
                // waiter. The helper releases wait_lock and drains wakeups.
                unsafe { del_wake_waiter(sem, waiter, wake_q) };
                // SAFETY: This path still owns the task state publication.
                unsafe { bindings::rust_helper_rwsem_wake_set_current_running() };
                // SAFETY: Lock-event storage is initialized.
                unsafe { event(EVENT_RLOCK_FAIL, 1) };
                // SAFETY: The contention trace begun above is still active.
                unsafe {
                    bindings::rust_helper_rwsem_wake_contention_end(
                        sem,
                        -(bindings::EINTR as c_int),
                    )
                };
                record(STAGE_READ_COMPLETE);
                return false;
            }
            // SAFETY: The acquire-load observation may have raced with a
            // completed wake, which wait_lock has now ordered.
            unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };
            break;
        }

        // SAFETY: The public entry owns the preemption-disabled sleep
        // contract.
        unsafe { bindings::rust_helper_rwsem_wake_schedule_preempt_disabled() };
        // SAFETY: Lock-event storage is initialized.
        unsafe { event(EVENT_SLEEP_READER, 1) };
        // SAFETY: The waiter remains blocked and restores its requested state.
        unsafe { bindings::rust_helper_rwsem_wake_set_current_state(state) };
    }

    if uninterruptible {
        // SAFETY: This pairs with the blocker publication above.
        unsafe { bindings::rust_helper_rwsem_wake_hung_clear() };
    }
    // SAFETY: This task has completed its wait and owns its task state.
    unsafe { bindings::rust_helper_rwsem_wake_set_current_running() };
    // SAFETY: Lock-event storage is initialized.
    unsafe { event(EVENT_RLOCK, 1) };
    // SAFETY: The successful wait terminates the contention trace.
    unsafe { bindings::rust_helper_rwsem_wake_contention_end(sem, 0) };

    // SAFETY: The successful reader is owned by the current task and debug
    // state is initialized.
    let owned = unsafe { bindings::rust_rwsem_is_reader_owned(sem) };
    // SAFETY: `sem` remains live.
    unsafe { bindings::rust_helper_rwsem_wake_debug_warn_reader(sem, !owned) };
    record(STAGE_READ_COMPLETE);
    true
}

/// Direct Rust entry for a contended writer acquisition.
///
/// # Safety
///
/// `sem` must be valid in the native non-RT representation, the caller must
/// be a task with preemption disabled, and `state` must be a valid task state.
#[export]
unsafe extern "C" fn rust_rwsem_down_write_slowpath(sem: *mut Rwsem, state: c_uint) -> bool {
    record(STAGE_WRITE_ENTRY);
    // SAFETY: The public Rust prelude supplies live semaphore, task, and
    // preemption-disabled state.
    let task = unsafe { current_task() };

    let mut wake_storage = MaybeUninit::<WakeQ>::uninit();
    // The wake queue remains at one stable stack address throughout this entry.
    let wake_q = wake_storage.as_mut_ptr();
    // SAFETY: `wake_q` is stable writable storage.
    unsafe { wake_q_init(wake_q) };

    // SAFETY: Preemption is disabled by the public Rust entry.
    if unsafe { can_spin_on_owner(sem) } {
        record(STAGE_WRITE_SPIN);
        // SAFETY: The same preemption-disabled context permits OSQ use.
        if unsafe { optimistic_spin(sem) } {
            record(STAGE_WRITE_COMPLETE);
            return true;
        }
    }

    let mut waiter_storage = MaybeUninit::<Waiter>::zeroed();
    // The waiter remains at one stable stack address for its complete queued
    // lifetime.
    let waiter = waiter_storage.as_mut_ptr();
    // SAFETY: The deadline helper implements the rwsem timeout policy.
    let timeout: c_ulong = unsafe { bindings::rust_helper_rwsem_wake_waiter_deadline() };
    // SAFETY: `task` is live, `waiter` is writable, and initialization happens
    // before any publication.
    unsafe { bindings::rust_helper_rwsem_wake_waiter_init(waiter, task, true, timeout) };

    // SAFETY: The wait lock is initialized and protects writer publication.
    unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irq(sem) };
    // SAFETY: The wait-list head is stable under wait_lock.
    let first = unsafe { first_waiter(sem) };
    if first.is_null() {
        // SAFETY: wait_lock is held and the new waiter owns the list sentinel.
        unsafe { publish_waiter(sem, waiter, first) };
        // SAFETY: The empty-to-first transition publishes the WAITERS phase
        // bit while wait_lock is held.
        unsafe { bindings::rust_helper_rwsem_wake_count_or(sem, WAITERS) };
    } else {
        // SAFETY: wait_lock is held and both linked nodes remain live.
        unsafe { publish_waiter(sem, waiter, first) };
        // SAFETY: The count is read and phase wake selection performed while
        // wait_lock is held.
        let count = unsafe { bindings::rust_rwsem_read_count(sem) };
        // SAFETY: The wake queue is initialized and serialized by wait_lock.
        unsafe { conditional_wake(sem, count, wake_q) };

        // SAFETY: The wake queue was initialized while wait_lock is held.
        if !unsafe { wake_q_empty(wake_q) } {
            // SAFETY: Shorten wait_lock hold time before draining the reader
            // batch, matching the original publication order.
            unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };
            // SAFETY: The wake queue is exclusively owned here.
            unsafe { wake_up_q(wake_q) };
            // SAFETY: The lock belongs to the live semaphore and was released
            // immediately above.
            unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irq(sem) };
        }
    }
    record(STAGE_WRITE_QUEUE);

    // SAFETY: The waiter is linked and wait_lock is held.
    unsafe { bindings::rust_helper_rwsem_wake_set_current_state(state) };
    // SAFETY: The semaphore remains live and owns the writer contention trace.
    unsafe { bindings::rust_helper_rwsem_wake_contention_begin_write(sem) };

    let uninterruptible = state == bindings::TASK_UNINTERRUPTIBLE;
    if uninterruptible {
        // SAFETY: The semaphore and blocker storage are live.
        unsafe { bindings::rust_helper_rwsem_wake_hung_set(sem, true) };
    }

    record(STAGE_WRITE_LOOP);
    loop {
        // SAFETY: wait_lock is held and the first waiter is non-null.
        let first = unsafe { first_waiter(sem) };
        // SAFETY: The waiter's task remains live while it is linked.
        let waiter_task = unsafe { bindings::rust_helper_rwsem_wake_waiter_task(waiter) };
        // SAFETY: The scheduler policy query is valid on the live task.
        let allow_handoff = unsafe { bindings::rust_helper_rwsem_wake_rt_or_dl_task(waiter_task) }
            // SAFETY: The timeout query preserves jiffies wraparound.
            || unsafe { bindings::rust_helper_rwsem_wake_time_expired(timeout) };
        // SAFETY: wait_lock is held, so first and both waiter fields remain
        // stable for the frozen count transition.
        let first_handoff = unsafe { bindings::rust_helper_rwsem_wake_waiter_handoff(first) };
        // SAFETY: wait_lock is held for the list query.
        let waiters_empty = unsafe { bindings::rust_helper_rwsem_wake_list_empty(&(*first).list) };
        // SAFETY: The caller holds wait_lock and supplies valid phase inputs.
        let result = unsafe {
            bindings::rust_rwsem_write_slow(
                sem,
                allow_handoff,
                waiter == first,
                first_handoff,
                waiters_empty,
            )
        };

        if result == WRITE_HANDOFF {
            record(STAGE_WRITE_HANDOFF);
            // SAFETY: The first waiter is linked and wait_lock is held.
            unsafe { bindings::rust_helper_rwsem_wake_waiter_set_handoff(first, true) };
            // SAFETY: Lock-event storage is initialized.
            unsafe { event(EVENT_WLOCK_HANDOFF, 1) };
        } else if result == WRITE_ACQUIRED {
            // SAFETY: The frozen count transition acquired the lock while the
            // waiter remains linked under wait_lock.
            unsafe { del_waiter_primary(sem, waiter) };
            // SAFETY: wait_lock is held and the count is writer-owned.
            unsafe { bindings::rust_rwsem_set_writer_owner(sem) };
            break;
        }

        // SAFETY: The waiter remains linked and the frozen transition failed
        // or requested handoff while wait_lock was held. Both paths release
        // the lock before making signal, spinning, or scheduling decisions.
        unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };

        // SAFETY: The current task and requested wait state are valid.
        if unsafe { bindings::rust_helper_rwsem_wake_signal_pending(state, task) } {
            // SAFETY: This task is cancelling and still owns its state.
            unsafe { bindings::rust_helper_rwsem_wake_set_current_running() };
            // SAFETY: Acquire wait_lock before removing the linked waiter.
            unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irq(sem) };
            record(STAGE_WRITE_CANCEL);
            // SAFETY: The caller holds wait_lock and owns the waiter. The
            // helper releases wait_lock and drains selected wakeups.
            unsafe { del_wake_waiter(sem, waiter, wake_q) };
            // SAFETY: Lock-event storage is initialized.
            unsafe { event(EVENT_WLOCK_FAIL, 1) };
            // SAFETY: The writer contention trace remains owned by this entry.
            unsafe {
                bindings::rust_helper_rwsem_wake_contention_end(sem, -(bindings::EINTR as c_int))
            };
            record(STAGE_WRITE_COMPLETE);
            return false;
        }

        // SAFETY: The waiter and its handoff bit are stable on this task's
        // stack while it is the only owner of waiter.handoff_set.
        let handoff = unsafe { bindings::rust_helper_rwsem_wake_waiter_handoff(waiter) };
        let mut trylock_again = false;
        if handoff {
            // SAFETY: Preemption remains disabled and the owner observation is
            // valid before scheduling.
            let state = unsafe { spin_on_owner(sem) };
            trylock_again = state == OWNER_NULL;
        }

        if !trylock_again {
            // SAFETY: Preemption remains disabled across the sleep transition.
            unsafe { bindings::rust_helper_rwsem_wake_schedule_preempt_disabled() };
            // SAFETY: Lock-event storage is initialized.
            unsafe { event(EVENT_SLEEP_WRITER, 1) };
            // SAFETY: The waiter remains queued and resumes its requested
            // wait state.
            unsafe { bindings::rust_helper_rwsem_wake_set_current_state(state) };
        }

        // SAFETY: Reacquire wait_lock before the next try-write transition.
        unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irq(sem) };
    }

    if uninterruptible {
        // SAFETY: This pairs with the blocker publication above.
        unsafe { bindings::rust_helper_rwsem_wake_hung_clear() };
    }
    // SAFETY: This task has acquired the lock and owns its state publication.
    unsafe { bindings::rust_helper_rwsem_wake_set_current_running() };
    // SAFETY: The successful acquisition path finishes under wait_lock.
    unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irq(sem) };
    // SAFETY: Lock-event storage is initialized.
    unsafe { event(EVENT_WLOCK, 1) };
    // SAFETY: The successful wait terminates the contention trace.
    unsafe { bindings::rust_helper_rwsem_wake_contention_end(sem, 0) };
    record(STAGE_WRITE_COMPLETE);
    true
}

/// Direct Rust entry for releasing tasks after reader or writer unlock.
///
/// # Safety
///
/// `sem` must be valid, waiters must be published, and the public Rust unlock
/// entry must currently own the preemption-disabled release context.
#[export]
unsafe extern "C" fn rust_rwsem_wake(sem: *mut Rwsem) {
    record(STAGE_WAKE_ENTRY);
    let mut flags: c_ulong = 0;
    let mut wake_storage = MaybeUninit::<WakeQ>::uninit();
    // The wake queue is stable writable stack storage.
    let wake_q = wake_storage.as_mut_ptr();
    // SAFETY: `wake_q` is stable storage.
    unsafe { wake_q_init(wake_q) };

    // SAFETY: The wait lock and IRQ state belong to this semaphore.
    unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irqsave(sem, &mut flags) };
    // SAFETY: The wait-list head is stable under wait_lock.
    if !unsafe { first_waiter(sem) }.is_null() {
        // SAFETY: wait_lock is held and `wake_q` is initialized.
        unsafe { mark_wake(sem, WAKE_ANY_TYPE, wake_q) };
    }
    // SAFETY: Restore the exact IRQ state saved with the lock above.
    unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irqrestore(sem, flags) };
    // SAFETY: The initialized wake queue is exclusively owned by this entry.
    unsafe { wake_up_q(wake_q) };
    record(STAGE_WAKE_COMPLETE);
}

/// Direct Rust entry for waking readers after a writer downgrade.
///
/// # Safety
///
/// `sem` must be valid, waiting readers must have been granted the reader
/// phase, and the public Rust downgrade entry must own the release context.
#[export]
unsafe extern "C" fn rust_rwsem_downgrade_wake(sem: *mut Rwsem) {
    record(STAGE_DOWNGRADE_WAKE);
    let mut flags: c_ulong = 0;
    let mut wake_storage = MaybeUninit::<WakeQ>::uninit();
    // The wake queue is stable writable stack storage.
    let wake_q = wake_storage.as_mut_ptr();
    // SAFETY: `wake_q` is stable storage.
    unsafe { wake_q_init(wake_q) };

    // SAFETY: The wait lock and IRQ state belong to this semaphore.
    unsafe { bindings::rust_helper_rwsem_wake_lock_wait_irqsave(sem, &mut flags) };
    // SAFETY: The wait-list head is stable under wait_lock.
    if !unsafe { first_waiter(sem) }.is_null() {
        // SAFETY: wait_lock is held and `wake_q` is initialized.
        unsafe { mark_wake(sem, WAKE_READ_OWNED_TYPE, wake_q) };
    }
    // SAFETY: Restore the exact IRQ state saved with the lock above.
    unsafe { bindings::rust_helper_rwsem_wake_unlock_wait_irqrestore(sem, flags) };
    // SAFETY: The initialized wake queue is exclusively owned by this entry.
    unsafe { wake_up_q(wake_q) };
}

#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
/// Resets the unexported focused test state.
#[export]
extern "C" fn rust_rwsem_wake_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    FAILURE_TARGET.store(0, Ordering::Release);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Release);
}

#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
/// Returns one stage counter for the focused KUnit suite.
#[export]
extern "C" fn rust_rwsem_wake_state_test_count(stage: c_uint) -> c_uint {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
/// Returns the number of injected failures consumed by the focused suite.
#[export]
extern "C" fn rust_rwsem_wake_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)]
/// Arms one failure for the selected semaphore and injection point.
#[export]
extern "C" fn rust_rwsem_wake_state_test_fail_next(sem: *mut Rwsem, failure: c_uint) {
    FAILURE_TARGET.store(sem as usize, Ordering::Release);
    NEXT_FAILURE.store(failure, Ordering::Release);
}
