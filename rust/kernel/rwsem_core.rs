// SPDX-License-Identifier: GPL-2.0-only

//! Native read-write semaphore count and owner protocol.
//!
//! Rust owns fast acquisition, optimistic reader stealing, contended writer
//! count transitions, owner encoding, release transitions, and the decision
//! to wake waiters. C helpers retain architecture atomics, intrusive waiter
//! lists, scheduling, wake queues, optimistic spinning, debugging, tracing,
//! lockdep, and public ABI adapters.

use crate::{
    bindings,
    ffi::{c_char, c_int, c_long, c_uint, c_ulong},
};
use macros::export;

type Rwsem = bindings::rw_semaphore;
type Task = bindings::task_struct;
type LockClassKey = bindings::lock_class_key;
#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
type LockdepMap = bindings::lockdep_map;

const READER_OWNED: c_ulong = bindings::RWSEM_READER_OWNED as c_ulong;
const NONSPINNABLE: c_ulong = bindings::RWSEM_NONSPINNABLE as c_ulong;
const OWNER_FLAGS_MASK: c_ulong = bindings::RWSEM_OWNER_FLAGS_MASK as c_ulong;

const WRITER_LOCKED: c_long = bindings::RWSEM_WRITER_LOCKED as c_long;
const WAITERS: c_long = bindings::RWSEM_FLAG_WAITERS as c_long;
const HANDOFF: c_long = bindings::RWSEM_FLAG_HANDOFF as c_long;
const READER_SHIFT: c_long = bindings::RWSEM_READER_SHIFT as c_long;
const READER_BIAS: c_long = bindings::RWSEM_READER_BIAS as c_long;
const READER_MASK: c_long = !(READER_BIAS - 1);
const LOCK_MASK: c_long = WRITER_LOCKED | READER_MASK;
const READ_FAILED_MASK: c_long = WRITER_LOCKED | WAITERS | HANDOFF | c_long::MIN;

const STOLE_LOCK: c_uint = bindings::RWSEM_RUST_STOLE_LOCK as c_uint;
const STEAL_WAKE_READERS: c_uint = bindings::RWSEM_RUST_STEAL_WAKE_READERS as c_uint;

const WRITE_FAILED: c_uint = bindings::RWSEM_RUST_WRITE_FAILED;
const WRITE_ACQUIRED: c_uint = bindings::RWSEM_RUST_WRITE_ACQUIRED;
const WRITE_HANDOFF: c_uint = bindings::RWSEM_RUST_WRITE_HANDOFF;

const WAKE_NONE: c_uint = bindings::RWSEM_RUST_WAKE_NONE;
const WAKE_ANY: c_uint = bindings::RWSEM_RUST_WAKE_ANY;
const WAKE_CLASS_READERS: c_uint = bindings::RWSEM_RUST_WAKE_CLASS_READERS;

/// Reads the count atomically.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn read_count(sem: *const Rwsem) -> c_long {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_read_count(sem) }
}

/// Adds to the count with acquire ordering and returns the new value.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn add_return_acquire(sem: *mut Rwsem, value: c_long) -> c_long {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_add_return_acquire(sem, value) }
}

/// Adds to the count with release ordering and returns the new value.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn add_return_release(sem: *mut Rwsem, value: c_long) -> c_long {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_add_return_release(sem, value) }
}

/// Adds to the count with release ordering and returns the old value.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn fetch_add_release(sem: *mut Rwsem, value: c_long) -> c_long {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_fetch_add_release(sem, value) }
}

/// Attempts an acquire-ordered count compare-exchange.
///
/// # Safety
///
/// `sem` must be valid and `count` must point to writable storage.
#[inline]
unsafe fn try_cmpxchg_count_acquire(sem: *mut Rwsem, count: &mut c_long, new: c_long) -> bool {
    // SAFETY: The caller guarantees validity of `sem` and `count`.
    unsafe { bindings::rust_rwsem_try_cmpxchg_count_acquire(sem, count, new) }
}

/// Reads the owner atomically.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn read_owner(sem: *mut Rwsem) -> c_ulong {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_read_owner(sem) }
}

/// Writes the owner atomically.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn set_owner(sem: *mut Rwsem, owner: c_ulong) {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_set_owner_value(sem, owner) };
}

/// Returns the current task as an encoded-owner address.
///
/// # Safety
///
/// The caller must be in a valid kernel task context.
#[inline]
unsafe fn current() -> c_ulong {
    // SAFETY: The caller guarantees a current task.
    unsafe { bindings::rust_rwsem_current() }
}

/// Records the current task as the writer owner.
///
/// # Safety
///
/// `sem` must be valid and the caller must be in a task.
#[inline]
unsafe fn set_writer_owner(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees a valid semaphore and current task.
    unsafe { set_owner(sem, current()) };
}

/// Records the current task as a reader owner and preserves nonspinnable.
///
/// # Safety
///
/// `sem` must be valid and the caller must be in a task.
#[inline]
unsafe fn set_reader_owner(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that `sem` is valid.
    let old_owner = unsafe { read_owner(sem) };
    // SAFETY: The caller guarantees a current task.
    let owner = unsafe { current() } | READER_OWNED | (old_owner & NONSPINNABLE);
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { set_owner(sem, owner) };
}

/// Returns whether the semaphore has any reader or writer owner.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn is_locked(sem: *const Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { read_count(sem) != 0 }
}

/// Returns whether the semaphore has a writer owner.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[inline]
unsafe fn is_write_locked(sem: *const Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { read_count(sem) & WRITER_LOCKED != 0 }
}

/// Attempts the reader add-return fast path.
///
/// # Safety
///
/// `sem` must be valid, `count` must be writable, and the caller must have
/// disabled preemption.
#[export]
unsafe extern "C" fn rust_rwsem_read_fast(sem: *mut Rwsem, count: *mut c_long) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    let after = unsafe { add_return_acquire(sem, READER_BIAS) };
    // SAFETY: The caller guarantees that `count` is writable.
    unsafe { count.write(after) };

    // SAFETY: The caller guarantees that `sem` is valid.
    if unsafe { bindings::rust_rwsem_warn_negative_count(sem, after) } {
        // SAFETY: The caller guarantees that `sem` is valid.
        unsafe { bindings::rust_rwsem_set_nonspinnable(sem) };
    }

    if after & READ_FAILED_MASK != 0 {
        return false;
    }

    // SAFETY: The caller guarantees a current task and a valid semaphore.
    unsafe { set_reader_owner(sem) };
    true
}

/// Attempts a non-blocking reader count acquisition.
///
/// # Safety
///
/// `sem` must be valid, and the caller must have disabled preemption.
#[export]
unsafe extern "C" fn rust_rwsem_read_trylock(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    let mut count = unsafe { read_count(sem) };

    while count & READ_FAILED_MASK == 0 {
        let new = count.wrapping_add(READER_BIAS);
        // SAFETY: The caller guarantees that `sem` and the local count are valid.
        if unsafe { try_cmpxchg_count_acquire(sem, &mut count, new) } {
            // SAFETY: The caller guarantees a current task and a valid semaphore.
            unsafe { set_reader_owner(sem) };
            return true;
        }
    }

    false
}

/// Decides whether a reader slow path can optimistically steal the lock.
///
/// The return value contains `RWSEM_RUST_STOLE_LOCK` when acquisition
/// succeeds. `RWSEM_RUST_STEAL_WAKE_READERS` then requests a reader wakeup.
///
/// # Safety
///
/// `sem` must be valid, and the caller must have disabled preemption.
#[export]
unsafe extern "C" fn rust_rwsem_reader_slow_steal(sem: *mut Rwsem, count: c_long) -> c_uint {
    // SAFETY: The caller guarantees that `sem` is valid.
    let owner = unsafe { read_owner(sem) };
    let readers = count >> READER_SHIFT;

    if owner & READER_OWNED != 0 && readers > 1 && count & WRITER_LOCKED == 0 {
        return 0;
    }
    if count & (WRITER_LOCKED | HANDOFF) != 0 {
        return 0;
    }

    // SAFETY: The caller guarantees a current task and a valid semaphore.
    unsafe { set_reader_owner(sem) };

    let mut result = STOLE_LOCK;
    if readers == 1 && count & WAITERS != 0 {
        result |= STEAL_WAKE_READERS;
    }
    result
}

/// Attempts writer acquisition of an unlocked count.
///
/// # Safety
///
/// `sem` must be valid, and the caller must have disabled preemption.
#[export]
unsafe extern "C" fn rust_rwsem_write_fast(sem: *mut Rwsem) -> bool {
    let mut expected = 0;
    // SAFETY: The caller guarantees that `sem` is valid.
    if !unsafe { try_cmpxchg_count_acquire(sem, &mut expected, WRITER_LOCKED) } {
        return false;
    }

    // SAFETY: The caller guarantees a current task and a valid semaphore.
    unsafe { set_writer_owner(sem) };
    true
}

/// Attempts writer acquisition before a waiter is queued.
///
/// # Safety
///
/// `sem` must be valid, and preemption must remain disabled.
#[export]
unsafe extern "C" fn rust_rwsem_write_unqueued(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    let mut count = unsafe { read_count(sem) };

    while count & (LOCK_MASK | HANDOFF) == 0 {
        let new = count | WRITER_LOCKED;
        // SAFETY: The caller guarantees that `sem` and the local count are valid.
        if unsafe { try_cmpxchg_count_acquire(sem, &mut count, new) } {
            // SAFETY: The caller guarantees a current task and valid semaphore.
            unsafe { set_writer_owner(sem) };
            return true;
        }
    }

    false
}

/// Runs a contended writer count transition while the wait lock is held.
///
/// `allow_handoff` includes the scheduling and timeout policy evaluated by C.
/// `waiters_empty` describes the list after this waiter is removed.
///
/// # Safety
///
/// `sem` must be valid, its wait lock must be held, and the caller must have
/// disabled preemption.
#[export]
unsafe extern "C" fn rust_rwsem_write_slow(
    sem: *mut Rwsem,
    allow_handoff: bool,
    waiter_is_first: bool,
    first_handoff_set: bool,
    waiters_empty: bool,
) -> c_uint {
    // SAFETY: The caller guarantees that `sem` is valid.
    let mut count = unsafe { read_count(sem) };

    loop {
        let has_handoff = count & HANDOFF != 0;

        if has_handoff && first_handoff_set && !waiter_is_first {
            return WRITE_FAILED;
        }

        let mut new = count;
        if count & LOCK_MASK != 0 {
            if has_handoff || !allow_handoff {
                return WRITE_FAILED;
            }
            new |= HANDOFF;
        } else {
            new |= WRITER_LOCKED;
            new &= !HANDOFF;
            if waiters_empty {
                new &= !WAITERS;
            }
        }

        // SAFETY: The caller guarantees that `sem` and the local count are valid.
        if unsafe { try_cmpxchg_count_acquire(sem, &mut count, new) } {
            if new & HANDOFF != 0 {
                return WRITE_HANDOFF;
            }

            return WRITE_ACQUIRED;
        }
    }
}

/// Records the current task as writer owner after waiter removal.
///
/// # Safety
///
/// `sem` must be valid, its wait lock must be held, and the caller must have
/// disabled preemption.
#[export]
unsafe extern "C" fn rust_rwsem_set_writer_owner(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees a current task and valid semaphore.
    unsafe { set_writer_owner(sem) };
}

/// Classifies waiters that can be woken after a count transition.
///
/// # Safety
///
/// `sem` must be valid and its wait lock must be held.
#[export]
unsafe extern "C" fn rust_rwsem_cond_wake(sem: *mut Rwsem, count: c_long) -> c_uint {
    if count & WRITER_LOCKED != 0 {
        WAKE_NONE
    } else if count & READER_MASK != 0 {
        WAKE_CLASS_READERS
    } else {
        // SAFETY: The caller guarantees that `sem` is valid.
        unsafe { bindings::rust_rwsem_clear_nonspinnable(sem) };
        WAKE_ANY
    }
}

/// Decodes the task pointer from the owner field.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rust_rwsem_owner(sem: *mut Rwsem) -> *mut Task {
    // SAFETY: The caller guarantees that `sem` is valid.
    let owner = unsafe { read_owner(sem) };
    (owner & !OWNER_FLAGS_MASK) as *mut Task
}

/// Tests whether the lock is owned by readers.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rust_rwsem_is_reader_owned(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    if unsafe { read_count(sem) } & WRITER_LOCKED != 0 {
        return false;
    }

    // SAFETY: The caller guarantees that `sem` is valid.
    let owner = unsafe { read_owner(sem) };
    owner & READER_OWNED != 0
}

/// Releases one reader and decides whether waiters must be woken.
///
/// # Safety
///
/// `sem` must be valid and reader-owned, and preemption must be disabled.
#[export]
unsafe extern "C" fn rust_rwsem_up_read(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is reader-owned.
    unsafe { bindings::rust_rwsem_clear_reader_owned(sem) };
    // SAFETY: The caller guarantees that `sem` is valid.
    let count = unsafe { add_return_release(sem, -READER_BIAS) };

    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_warn_release_count(sem, count) };
    if count & WAITERS != 0 {
        // SAFETY: The caller guarantees that `sem` is valid.
        unsafe { bindings::rust_rwsem_trace_release(sem) };
    }
    if count & (LOCK_MASK | WAITERS) != WAITERS {
        return false;
    }

    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_clear_nonspinnable(sem) };
    true
}

/// Releases a writer and decides whether waiters must be woken.
///
/// # Safety
///
/// `sem` must be valid and writer-owned by the current task, and preemption
/// must be disabled.
#[export]
unsafe extern "C" fn rust_rwsem_up_write(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { set_owner(sem, 0) };
    // SAFETY: The caller guarantees that `sem` is valid.
    let count = unsafe { fetch_add_release(sem, -WRITER_LOCKED) };
    if count & WAITERS == 0 {
        return false;
    }

    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_trace_release(sem) };
    true
}

/// Downgrades a writer lock to a reader lock.
///
/// # Safety
///
/// `sem` must be valid and writer-owned by the current task, and preemption
/// must be disabled.
#[export]
unsafe extern "C" fn rust_rwsem_downgrade_write(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    let count = unsafe { fetch_add_release(sem, -WRITER_LOCKED + READER_BIAS) };
    // SAFETY: The caller guarantees a current task and a valid semaphore.
    unsafe { set_reader_owner(sem) };
    if count & WAITERS == 0 {
        return false;
    }

    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_trace_release(sem) };
    true
}

/// Returns whether a read-write semaphore is locked.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rwsem_is_locked(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that `sem` is valid.
    c_int::from(unsafe { is_locked(sem) })
}

/// Asserts that a read-write semaphore is held without using lockdep.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rwsem_assert_held_nolockdep(sem: *const Rwsem) {
    // SAFETY: The caller guarantees that `sem` is valid.
    let held = unsafe { is_locked(sem) };
    if !held {
        // SAFETY: The caller guarantees that `sem` is valid.
        unsafe { bindings::rust_rwsem_warn_not_held(held) };
    }
}

/// Asserts that a read-write semaphore has a writer without using lockdep.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rwsem_assert_held_write_nolockdep(sem: *const Rwsem) {
    // SAFETY: The caller guarantees that `sem` is valid.
    let held = unsafe { is_write_locked(sem) };
    if !held {
        // SAFETY: The caller guarantees that `sem` is valid.
        unsafe { bindings::rust_rwsem_warn_not_held(held) };
    }
}

/// Asserts that a read-write semaphore is held.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rwsem_assert_held(sem: *const Rwsem) {
    #[cfg(CONFIG_LOCKDEP)]
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe {
        bindings::rust_rwsem_lockdep_assert_held(sem)
    };

    #[cfg(not(CONFIG_LOCKDEP))]
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe {
        rwsem_assert_held_nolockdep(sem)
    };
}

/// Asserts that a read-write semaphore has a writer.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rwsem_assert_held_write(sem: *const Rwsem) {
    #[cfg(CONFIG_LOCKDEP)]
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe {
        bindings::rust_rwsem_lockdep_assert_held_write(sem)
    };

    #[cfg(not(CONFIG_LOCKDEP))]
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe {
        rwsem_assert_held_write_nolockdep(sem)
    };
}

/// Returns whether the semaphore has any waiter.
///
/// # Safety
///
/// `sem` must point to a valid read-write semaphore.
#[export]
unsafe extern "C" fn rwsem_is_contended(sem: *mut Rwsem) -> bool {
    // SAFETY: The caller guarantees that `sem` is valid.
    let first_waiter = unsafe { bindings::rust_rwsem_first_waiter(sem) };
    !first_waiter.is_null()
}

/// Acquires a read lock and returns zero or an interrupted wait result.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
unsafe fn down_read_common(sem: *mut Rwsem, state: c_uint, subclass: c_int) -> c_int {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { bindings::rust_rwsem_might_sleep() };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_lockdep_acquire_read(sem, subclass as c_uint, false) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };

    let mut count = 0;
    // SAFETY: Preemption is disabled and `sem` is valid.
    let mut acquired = unsafe { rust_rwsem_read_fast(sem, &mut count) };
    if !acquired {
        #[cfg(CONFIG_LOCK_STAT)]
        // SAFETY: The fast path failed and `sem` is valid.
        unsafe {
            bindings::rust_rwsem_lock_contended(sem)
        };
        // SAFETY: Preemption is disabled and the fast path left its provisional
        // reader count in `count`.
        acquired = unsafe { bindings::rust_rwsem_down_read_slowpath(sem, count, state) };
    }

    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };

    if acquired {
        #[cfg(CONFIG_LOCK_STAT)]
        // SAFETY: The lock was acquired above.
        unsafe {
            bindings::rust_rwsem_lock_acquired(sem)
        };
        0
    } else {
        // SAFETY: The lock acquisition failed before returning to the caller.
        unsafe { bindings::rust_rwsem_lockdep_release(sem) };
        -(bindings::EINTR as c_int)
    }
}

/// Acquires a write lock and returns zero or an interrupted wait result.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
unsafe fn down_write_common(sem: *mut Rwsem, state: c_uint, subclass: c_int) -> c_int {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { bindings::rust_rwsem_might_sleep() };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_lockdep_acquire(sem, subclass as c_uint, false) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };

    // SAFETY: Preemption is disabled and `sem` is valid.
    let mut acquired = unsafe { rust_rwsem_write_fast(sem) };
    if !acquired {
        #[cfg(CONFIG_LOCK_STAT)]
        // SAFETY: The fast path failed and `sem` is valid.
        unsafe {
            bindings::rust_rwsem_lock_contended(sem)
        };
        // SAFETY: Preemption is disabled and `sem` is valid.
        acquired = unsafe { bindings::rust_rwsem_down_write_slowpath(sem, state) };
    }

    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };

    if acquired {
        #[cfg(CONFIG_LOCK_STAT)]
        // SAFETY: The lock was acquired above.
        unsafe {
            bindings::rust_rwsem_lock_acquired(sem)
        };
        0
    } else {
        // SAFETY: The lock acquisition failed before returning to the caller.
        unsafe { bindings::rust_rwsem_lockdep_release(sem) };
        -(bindings::EINTR as c_int)
    }
}

/// Acquires a write lock under a nested lockdep map.
///
/// # Safety
///
/// `sem` and `nest` must be valid and sleep must be permitted.
#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
unsafe fn down_write_nest_common(sem: *mut Rwsem, nest: *mut LockdepMap) {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { bindings::rust_rwsem_might_sleep() };
    // SAFETY: The caller guarantees that `sem` and `nest` are valid.
    unsafe { bindings::rust_rwsem_lockdep_acquire_nest(sem, nest) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };

    // SAFETY: Preemption is disabled and `sem` is valid.
    let acquired = unsafe { rust_rwsem_write_fast(sem) };
    if !acquired {
        #[cfg(CONFIG_LOCK_STAT)]
        // SAFETY: The fast path failed and `sem` is valid.
        unsafe {
            bindings::rust_rwsem_lock_contended(sem)
        };
        // SAFETY: Preemption is disabled and `sem` is valid.
        unsafe { bindings::rust_rwsem_down_write_slowpath(sem, bindings::TASK_UNINTERRUPTIBLE) };
    }

    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };
    #[cfg(CONFIG_LOCK_STAT)]
    // SAFETY: The lock is now held. An uninterruptible wait cannot fail.
    unsafe {
        bindings::rust_rwsem_lock_acquired(sem)
    };
}

/// Tries to acquire the rwsem for reading.
///
/// # Safety
///
/// `sem` must be valid.
unsafe fn down_read_trylock_common(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_warn_bad_lock(sem) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };
    // SAFETY: Preemption is disabled and `sem` is valid.
    let acquired = unsafe { rust_rwsem_read_trylock(sem) };
    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };

    if acquired {
        // SAFETY: The caller guarantees that `sem` is valid.
        unsafe { bindings::rust_rwsem_lockdep_acquire_read(sem, 0, true) };
    }
    c_int::from(acquired)
}

/// Tries to acquire the rwsem for writing.
///
/// # Safety
///
/// `sem` must be valid.
unsafe fn down_write_trylock_common(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_warn_bad_lock(sem) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };
    // SAFETY: Preemption is disabled and `sem` is valid.
    let acquired = unsafe { rust_rwsem_write_fast(sem) };
    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };

    if acquired {
        // SAFETY: The caller guarantees that `sem` is valid.
        unsafe { bindings::rust_rwsem_lockdep_acquire(sem, 0, true) };
    }
    c_int::from(acquired)
}

/// Initializes a read-write semaphore.
///
/// # Safety
///
/// `sem` must point to writable storage for a read-write semaphore.
#[export]
unsafe extern "C" fn __init_rwsem(sem: *mut Rwsem, name: *const c_char, key: *mut LockClassKey) {
    // SAFETY: The caller guarantees writable semaphore storage.
    unsafe { bindings::rust_rwsem_init(sem, name, key) };
}

/// Acquires a read lock.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn down_read(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_read_common(sem, bindings::TASK_UNINTERRUPTIBLE, 0) };
}

/// Acquires a read lock unless interrupted.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn down_read_interruptible(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_read_common(sem, bindings::TASK_INTERRUPTIBLE, 0) }
}

/// Acquires a read lock unless killed.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn down_read_killable(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_read_common(sem, bindings::TASK_KILLABLE, 0) }
}

/// Tries to acquire a read lock.
///
/// # Safety
///
/// `sem` must be valid.
#[export]
unsafe extern "C" fn down_read_trylock(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { down_read_trylock_common(sem) }
}

/// Acquires a write lock.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn down_write(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_write_common(sem, bindings::TASK_UNINTERRUPTIBLE, 0) };
}

/// Acquires a write lock unless killed.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn down_write_killable(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_write_common(sem, bindings::TASK_KILLABLE, 0) }
}

/// Tries to acquire a write lock.
///
/// # Safety
///
/// `sem` must be valid.
#[export]
unsafe extern "C" fn down_write_trylock(sem: *mut Rwsem) -> c_int {
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { down_write_trylock_common(sem) }
}

/// Releases a read lock.
///
/// # Safety
///
/// `sem` must be reader-owned by the caller.
#[export]
unsafe extern "C" fn up_read(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that `sem` is reader-owned.
    unsafe { bindings::rust_rwsem_lockdep_release(sem) };
    // SAFETY: The caller guarantees that `sem` is reader-owned.
    unsafe { bindings::rust_rwsem_warn_read_unlock(sem) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };
    // SAFETY: Preemption is disabled and `sem` is reader-owned.
    if unsafe { rust_rwsem_up_read(sem) } {
        // SAFETY: The release helper selects waiters after the count change.
        unsafe { bindings::rust_rwsem_wake(sem) };
    }
    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };
}

/// Releases a write lock.
///
/// # Safety
///
/// `sem` must be writer-owned by the caller.
#[export]
unsafe extern "C" fn up_write(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that `sem` is writer-owned here.
    unsafe { bindings::rust_rwsem_lockdep_release(sem) };
    // SAFETY: The caller guarantees that `sem` is writer-owned here.
    unsafe { bindings::rust_rwsem_warn_write_unlock(sem) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };
    // SAFETY: Preemption is disabled and `sem` is writer-owned.
    if unsafe { rust_rwsem_up_write(sem) } {
        // SAFETY: The release helper selects waiters after the count change.
        unsafe { bindings::rust_rwsem_wake(sem) };
    }
    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };
}

/// Downgrades a write lock to a read lock.
///
/// # Safety
///
/// `sem` must be writer-owned by the caller.
#[export]
unsafe extern "C" fn downgrade_write(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that `sem` is writer-owned here.
    unsafe { bindings::rust_rwsem_lockdep_downgrade(sem) };
    // SAFETY: The caller guarantees that `sem` is writer-owned here.
    unsafe { bindings::rust_rwsem_warn_downgrade(sem) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };
    // SAFETY: Preemption is disabled and `sem` is writer-owned.
    if unsafe { rust_rwsem_downgrade_write(sem) } {
        // SAFETY: The downgrade helper selects eligible readers.
        unsafe { bindings::rust_rwsem_downgrade_wake(sem) };
    }
    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };
}

#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
/// Acquires a read lock with a lockdep subclass.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
unsafe extern "C" fn down_read_nested(sem: *mut Rwsem, subclass: c_int) {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_read_common(sem, bindings::TASK_UNINTERRUPTIBLE, subclass) };
}

#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
/// Acquires a read lock with a lockdep subclass unless killed.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
unsafe extern "C" fn down_read_killable_nested(sem: *mut Rwsem, subclass: c_int) -> c_int {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_read_common(sem, bindings::TASK_KILLABLE, subclass) }
}

#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
/// Acquires a write lock under a nested lockdep map.
///
/// # Safety
///
/// `sem` and `nest` must be valid and sleep must be permitted.
#[export]
unsafe extern "C" fn _down_write_nest_lock(sem: *mut Rwsem, nest: *mut LockdepMap) {
    // SAFETY: The caller guarantees that `sem` and `nest` are valid.
    unsafe { down_write_nest_common(sem, nest) };
}

#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
/// Acquires a read lock that another task will release.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
unsafe extern "C" fn down_read_non_owner(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { bindings::rust_rwsem_might_sleep() };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };

    let mut count = 0;
    // SAFETY: Preemption is disabled and `sem` is valid.
    if !unsafe { rust_rwsem_read_fast(sem, &mut count) } {
        // SAFETY: Preemption is disabled and `sem` is valid.
        unsafe {
            bindings::rust_rwsem_down_read_slowpath(sem, count, bindings::TASK_UNINTERRUPTIBLE)
        };
    }
    // SAFETY: The lock is now reader-owned and ownership is intentionally
    // anonymous for this API.
    unsafe { bindings::rust_rwsem_set_reader_owned_null(sem) };
    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };
}

#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
/// Acquires a write lock with a lockdep subclass.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
unsafe extern "C" fn down_write_nested(sem: *mut Rwsem, subclass: c_int) {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_write_common(sem, bindings::TASK_UNINTERRUPTIBLE, subclass) };
}

#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
/// Acquires a write lock with a lockdep subclass unless killed.
///
/// # Safety
///
/// `sem` must be valid and the caller must permit sleeping.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn down_write_killable_nested(sem: *mut Rwsem, subclass: c_int) -> c_int {
    // SAFETY: The caller guarantees that sleeping is permitted.
    unsafe { down_write_common(sem, bindings::TASK_KILLABLE, subclass) }
}

#[cfg(CONFIG_DEBUG_LOCK_ALLOC)]
/// Releases a read lock acquired by another task.
///
/// # Safety
///
/// `sem` must be reader-owned.
#[export]
unsafe extern "C" fn up_read_non_owner(sem: *mut Rwsem) {
    // SAFETY: The caller guarantees that `sem` is reader-owned.
    unsafe { bindings::rust_rwsem_warn_read_unlock(sem) };
    // SAFETY: The caller guarantees that `sem` is valid.
    unsafe { bindings::rust_rwsem_preempt_disable() };
    // SAFETY: Preemption is disabled and `sem` is reader-owned.
    if unsafe { rust_rwsem_up_read(sem) } {
        // SAFETY: The release helper selects waiters after the count change.
        unsafe { bindings::rust_rwsem_wake(sem) };
    }
    // SAFETY: This function disabled preemption above.
    unsafe { bindings::rust_rwsem_preempt_enable() };
}
