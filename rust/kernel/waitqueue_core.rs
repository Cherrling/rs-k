// SPDX-License-Identifier: GPL-2.0-only

//! Native wait queue wake state machine.
//!
//! Rust owns entry ordering, entry flags, wait entry lifecycle, wait
//! preparation, task state transitions, signal rejection, finish cleanup,
//! wake traversal, callback order, exclusive wake accounting, and wake return
//! values. C helpers retain locking, intrusive list pointer updates, lockdep
//! checks, scheduler state writes, signal predicates, scheduler wake flags,
//! and poll key construction.

use crate::{
    bindings,
    ffi::{c_int, c_long, c_uint, c_void},
    sync::barrier::{smp_mb, Full},
};
use core::ptr;

type Head = bindings::wait_queue_head;
type Entry = bindings::wait_queue_entry;

const WQ_FLAG_EXCLUSIVE: c_uint = bindings::WQ_FLAG_EXCLUSIVE;
const WQ_FLAG_PRIORITY: c_uint = bindings::WQ_FLAG_PRIORITY;
const WQ_FLAG_WOKEN: c_uint = bindings::WQ_FLAG_WOKEN;

/// Acquires the wait queue lock and disables interrupts.
///
/// # Safety
///
/// `wq_head` must point to a valid wait queue.
#[inline]
unsafe fn lock_irqsave(wq_head: *mut Head) -> usize {
    let mut flags = 0;
    // SAFETY: The caller guarantees that `wq_head` is valid.
    unsafe { bindings::rust_waitqueue_lock_irqsave(wq_head, &mut flags) };
    flags
}

/// Releases the wait queue lock and restores interrupts.
///
/// # Safety
///
/// `wq_head` must be valid and the caller must own its lock.
#[inline]
unsafe fn unlock_irqrestore(wq_head: *mut Head, flags: usize) {
    // SAFETY: The caller guarantees that the lock is held.
    unsafe { bindings::rust_waitqueue_unlock_irqrestore(wq_head, flags) };
}

/// Inserts an entry after the priority prefix while the queue lock is held.
///
/// # Safety
///
/// `wq_head` and `entry` must be valid and the queue lock must be held.
unsafe fn add_priority_locked(wq_head: *mut Head, entry: *mut Entry) {
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let mut current = unsafe { bindings::rust_waitqueue_first_entry(wq_head) };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let mut position: *mut bindings::list_head = unsafe { ptr::addr_of_mut!((*wq_head).head) };

    // SAFETY: `wq_head` is valid and `current` is either its list head or a
    // queued entry reached from that list.
    while !unsafe { bindings::rust_waitqueue_entry_is_head(wq_head, current) } {
        // SAFETY: The loop condition established that `current` is queued.
        if (unsafe { (*current).flags } & WQ_FLAG_PRIORITY) == 0 {
            break;
        }
        // SAFETY: The loop condition established that `current` is queued.
        position = unsafe { ptr::addr_of_mut!((*current).entry) };
        // SAFETY: The queue lock is held and `current` is not the list head.
        current = unsafe { bindings::rust_waitqueue_next_entry(current) };
    }

    // SAFETY: The caller guarantees that `entry` is valid. `position` points
    // to the queue head or a queued entry under the same lock.
    unsafe { bindings::rust_waitqueue_list_add(position, ptr::addr_of_mut!((*entry).entry)) };
}

/// Adds an entry after any priority entries, without changing its flags.
///
/// # Safety
///
/// `wq_head` and `entry` must be valid and the queue lock must be held.
unsafe fn add_locked(wq_head: *mut Head, entry: *mut Entry) {
    // SAFETY: The caller guarantees that the lock is held.
    unsafe { bindings::rust_waitqueue_assert_locked(wq_head) };
    // SAFETY: The caller guarantees that both pointers are valid.
    unsafe { add_priority_locked(wq_head, entry) };
}

/// Adds an entry to the tail without changing its flags.
///
/// # Safety
///
/// `wq_head` and `entry` must be valid and the queue lock must be held.
unsafe fn add_tail_locked(wq_head: *mut Head, entry: *mut Entry) {
    // SAFETY: The caller guarantees that the lock is held.
    unsafe { bindings::rust_waitqueue_assert_locked(wq_head) };
    // SAFETY: The caller guarantees that both pointers are valid. The queue
    // lock protects the list head and the new entry.
    unsafe {
        bindings::rust_waitqueue_list_add_tail(
            ptr::addr_of_mut!((*wq_head).head),
            ptr::addr_of_mut!((*entry).entry),
        )
    };
}

/// Initializes a default wait queue entry for a task.
///
/// # Safety
///
/// `wq_entry` must point to writable entry storage. `task` must remain valid
/// for the lifetime of the entry.
#[no_mangle]
unsafe extern "C" fn init_waitqueue_entry(wq_entry: *mut Entry, task: *mut bindings::task_struct) {
    // SAFETY: The caller guarantees that `wq_entry` is writable.
    unsafe {
        (*wq_entry).flags = 0;
        (*wq_entry).private = task.cast();
        (*wq_entry).func = Some(bindings::default_wake_function);
    }
}

/// Tests locklessly whether a wait queue has entries.
///
/// # Safety
///
/// `wq_head` must point to an initialized wait queue.
#[no_mangle]
unsafe extern "C" fn waitqueue_active(wq_head: *mut Head) -> c_int {
    // SAFETY: The caller guarantees that `wq_head` is initialized.
    c_int::from(unsafe { !bindings::rust_waitqueue_head_is_empty(wq_head) })
}

/// Tests whether a wait queue has exactly one entry.
///
/// # Safety
///
/// `wq_head` must point to an initialized wait queue.
#[no_mangle]
unsafe extern "C" fn wq_has_single_sleeper(wq_head: *mut Head) -> bool {
    // SAFETY: The caller guarantees that `wq_head` is initialized.
    unsafe { bindings::rust_waitqueue_head_is_singular(wq_head) }
}

/// Tests whether a wait queue has entries after a full memory barrier.
///
/// # Safety
///
/// `wq_head` must point to an initialized wait queue.
#[no_mangle]
unsafe extern "C" fn wq_has_sleeper(wq_head: *mut Head) -> bool {
    // Order wait queue insertion before this lockless observation.
    smp_mb(Full);
    // SAFETY: The caller guarantees that `wq_head` is initialized.
    unsafe { waitqueue_active(wq_head) != 0 }
}

/// Adds an entry after the priority prefix while the queue lock is held.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must be valid, and the queue lock must be held.
#[no_mangle]
unsafe extern "C" fn __add_wait_queue(wq_head: *mut Head, wq_entry: *mut Entry) {
    // SAFETY: The caller satisfies the locked insertion contract.
    unsafe { add_locked(wq_head, wq_entry) };
}

/// Adds an entry to the queue tail while the queue lock is held.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must be valid, and the queue lock must be held.
#[no_mangle]
unsafe extern "C" fn __add_wait_queue_entry_tail(wq_head: *mut Head, wq_entry: *mut Entry) {
    // SAFETY: The caller satisfies the locked insertion contract.
    unsafe { add_tail_locked(wq_head, wq_entry) };
}

/// Removes an entry while the queue lock is held.
///
/// # Safety
///
/// `wq_head` and `entry` must be valid and the queue lock must be held.
unsafe fn remove_locked(wq_head: *mut Head, entry: *mut Entry) {
    // SAFETY: The caller guarantees that the lock is held.
    unsafe { bindings::rust_waitqueue_assert_locked(wq_head) };
    // SAFETY: The caller guarantees that `entry` is queued on `wq_head`.
    unsafe { bindings::rust_waitqueue_list_del(ptr::addr_of_mut!((*entry).entry)) };
}

/// Adds a normal entry after the priority prefix.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn add_wait_queue(wq_head: *mut Head, wq_entry: *mut Entry) {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { (*wq_entry).flags &= !WQ_FLAG_EXCLUSIVE };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: This function acquired the queue lock and both pointers are
    // valid.
    unsafe { add_locked(wq_head, wq_entry) };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
}

/// Adds an exclusive entry to the queue tail.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn add_wait_queue_exclusive(wq_head: *mut Head, wq_entry: *mut Entry) {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { (*wq_entry).flags |= WQ_FLAG_EXCLUSIVE };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: This function acquired the queue lock and both pointers are
    // valid.
    unsafe { add_tail_locked(wq_head, wq_entry) };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
}

/// Adds a priority entry after the existing priority prefix.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn add_wait_queue_priority(wq_head: *mut Head, wq_entry: *mut Entry) {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { (*wq_entry).flags |= WQ_FLAG_PRIORITY };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: This function acquired the queue lock and both pointers are
    // valid.
    unsafe { add_locked(wq_head, wq_entry) };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
}

/// Adds one exclusive priority entry at the queue head.
///
/// This operation fails if another priority entry already leads the queue.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn add_wait_queue_priority_exclusive(
    wq_head: *mut Head,
    wq_entry: *mut Entry,
) -> c_int {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { (*wq_entry).flags |= WQ_FLAG_EXCLUSIVE | WQ_FLAG_PRIORITY };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: `wq_head` is valid.
    let first = unsafe { bindings::rust_waitqueue_first_entry(wq_head) };
    // SAFETY: `wq_head` is valid and `first` is either its list head or a
    // queued entry.
    let busy = !unsafe { bindings::rust_waitqueue_entry_is_head(wq_head, first) }
        && (unsafe { (*first).flags } & WQ_FLAG_PRIORITY) != 0;
    let ret = if busy {
        -(bindings::EBUSY as c_int)
    } else {
        // SAFETY: The queue lock is held and both pointers are valid.
        unsafe {
            bindings::rust_waitqueue_list_add(
                ptr::addr_of_mut!((*wq_head).head),
                ptr::addr_of_mut!((*wq_entry).entry),
            )
        };
        0
    };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
    ret
}

/// Removes an entry from a queue under its lock.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn remove_wait_queue(wq_head: *mut Head, wq_entry: *mut Entry) {
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: This function acquired the queue lock and both pointers are
    // valid.
    unsafe { remove_locked(wq_head, wq_entry) };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
}

/// Initializes a wait entry for the current wait operation.
///
/// # Safety
///
/// `wq_entry` must point to valid writable storage.
#[no_mangle]
unsafe extern "C" fn init_wait_entry(wq_entry: *mut Entry, flags: c_int) {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    let task = unsafe { bindings::get_current() };
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe {
        (*wq_entry).flags = flags as c_uint;
        (*wq_entry).private = task.cast();
        (*wq_entry).func = Some(autoremove_wake_function);
    }
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { bindings::rust_waitqueue_list_init(ptr::addr_of_mut!((*wq_entry).entry)) };
}

/// Wakes the configured task and removes the entry after a successful wake.
///
/// # Safety
///
/// `wq_entry` must point to a valid queued entry, and the wait queue lock must
/// be held.
#[no_mangle]
unsafe extern "C" fn autoremove_wake_function(
    wq_entry: *mut Entry,
    mode: c_uint,
    sync: c_int,
    key: *mut c_void,
) -> c_int {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    let ret = unsafe { bindings::rust_waitqueue_default_wake(wq_entry, mode, sync, key) };
    if ret != 0 {
        // SAFETY: Wake callbacks run under the wait queue lock. The caller
        // guarantees that `wq_entry` is queued.
        unsafe {
            bindings::rust_waitqueue_list_del_init_careful(ptr::addr_of_mut!((*wq_entry).entry))
        };
    }
    ret
}

/// Waits until the entry is marked woken or the timeout expires.
///
/// # Safety
///
/// `wq_entry` must point to a valid wait entry associated with the current
/// task.
#[no_mangle]
unsafe extern "C" fn wait_woken(wq_entry: *mut Entry, mode: c_uint, mut timeout: c_long) -> c_long {
    // SAFETY: The caller guarantees that `wq_entry` is valid. This helper
    // installs the task state with the scheduler's required barrier.
    unsafe { bindings::rust_waitqueue_set_current_state(mode) };
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    if (unsafe { (*wq_entry).flags } & WQ_FLAG_WOKEN) == 0
        // SAFETY: The scheduler predicate has no additional requirements.
        && !unsafe { bindings::kthread_should_stop_or_park() }
    {
        // SAFETY: The current task was placed in the requested wait state.
        timeout = unsafe { bindings::schedule_timeout(timeout) };
    }
    // SAFETY: The wait operation is complete. This helper updates the current
    // task state without a barrier as required by the woken wait protocol.
    unsafe { bindings::rust_waitqueue_set_current_state_relaxed(bindings::TASK_RUNNING as c_uint) };

    // SAFETY: The caller guarantees that `wq_entry` is valid.
    let flags = unsafe { (*wq_entry).flags } & !WQ_FLAG_WOKEN;
    // SAFETY: Store the flags with the release-side barrier required by the
    // woken wait protocol.
    unsafe { bindings::rust_waitqueue_store_flags_mb(wq_entry, flags) };

    timeout
}

/// Marks an entry woken, emits the pairing barrier, and wakes its task.
///
/// # Safety
///
/// `wq_entry` must point to a valid queued wait entry, and the wait queue lock
/// must be held.
unsafe fn woken_wake_common(
    wq_entry: *mut Entry,
    mode: c_uint,
    sync: c_int,
    key: *mut c_void,
) -> c_int {
    // Pairs with the store barrier in `wait_woken`.
    smp_mb(Full);
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { (*wq_entry).flags |= WQ_FLAG_WOKEN };
    // SAFETY: The caller guarantees that `wq_entry` has a valid task target.
    unsafe { bindings::rust_waitqueue_default_wake(wq_entry, mode, sync, key) }
}

/// Marks an entry woken and wakes its task.
///
/// # Safety
///
/// `wq_entry` must point to a valid queued wait entry, and the wait queue lock
/// must be held.
#[no_mangle]
unsafe extern "C" fn woken_wake_function(
    wq_entry: *mut Entry,
    mode: c_uint,
    sync: c_int,
    key: *mut c_void,
) -> c_int {
    // SAFETY: The caller satisfies the common woken wake requirements.
    unsafe { woken_wake_common(wq_entry, mode, sync, key) }
}

/// Marks a matching variable wait entry woken and wakes its task.
///
/// # Safety
///
/// `wq_entry` must point to a valid queued variable wait entry, `key` must be
/// a valid wake key, and the wait queue lock must be held.
#[no_mangle]
unsafe extern "C" fn woken_wake_bit_function(
    wq_entry: *mut Entry,
    mode: c_uint,
    sync: c_int,
    key: *mut c_void,
) -> c_int {
    // SAFETY: The caller guarantees that `wq_entry` and `key` are valid.
    let key = unsafe { bindings::__var_wake_key(wq_entry, key) };
    if key.is_null() {
        return 0;
    }

    // SAFETY: `__var_wake_key` verified that this entry matches the wake key.
    unsafe { woken_wake_common(wq_entry, mode, sync, key.cast()) }
}

/// Prepares an interruptible locked wait without sleeping.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects, and the wait queue lock
/// must be held.
unsafe fn prepare_do_wait_intr(wq_head: *mut Head, wq_entry: *mut Entry) -> c_int {
    // SAFETY: The caller guarantees that the queue lock is held and that both
    // pointers are valid.
    if unsafe { bindings::rust_waitqueue_entry_is_empty(wq_entry) } {
        // SAFETY: The queue lock is held and both pointers are valid.
        unsafe { add_tail_locked(wq_head, wq_entry) };
    }

    // SAFETY: The queue lock is held. The helper provides the scheduler store
    // barrier required before the lock is released.
    unsafe { bindings::rust_waitqueue_set_current_state(bindings::TASK_INTERRUPTIBLE as c_uint) };
    // SAFETY: The helper reads the signal state of the current task.
    if unsafe { bindings::rust_waitqueue_signal_pending() } {
        -(bindings::ERESTARTSYS as c_int)
    } else {
        0
    }
}

/// Waits interruptibly while the caller holds the wait queue lock.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must be valid, and the wait queue lock must be held.
#[no_mangle]
unsafe extern "C" fn do_wait_intr(wq_head: *mut Head, wq_entry: *mut Entry) -> c_int {
    // SAFETY: The caller guarantees that the queue lock is held.
    let ret = unsafe { prepare_do_wait_intr(wq_head, wq_entry) };
    if ret != 0 {
        return ret;
    }

    // SAFETY: The caller guarantees that `wq_head` is valid and its lock is
    // held.
    unsafe { bindings::rust_waitqueue_schedule_locked(wq_head) };
    0
}

/// Waits interruptibly with interrupts disabled while the caller holds the lock.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must be valid. The wait queue lock must be held
/// with interrupts disabled.
#[no_mangle]
unsafe extern "C" fn do_wait_intr_irq(wq_head: *mut Head, wq_entry: *mut Entry) -> c_int {
    // SAFETY: The caller guarantees that the queue lock is held.
    let ret = unsafe { prepare_do_wait_intr(wq_head, wq_entry) };
    if ret != 0 {
        return ret;
    }

    // SAFETY: The caller guarantees that `wq_head` is valid and its lock is
    // held with interrupts disabled.
    unsafe { bindings::rust_waitqueue_schedule_locked_irq(wq_head) };
    0
}

/// Prepares a normal wait entry and sets the current task state.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn prepare_to_wait(wq_head: *mut Head, wq_entry: *mut Entry, state: c_int) {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { (*wq_entry).flags &= !WQ_FLAG_EXCLUSIVE };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: The queue lock is held and `wq_entry` is valid.
    if unsafe { bindings::rust_waitqueue_entry_is_empty(wq_entry) } {
        // SAFETY: The queue lock is held and both pointers are valid.
        unsafe { add_locked(wq_head, wq_entry) };
    }
    // SAFETY: The queue lock is held. The helper provides the required
    // scheduler store barrier.
    unsafe { bindings::rust_waitqueue_set_current_state(state as c_uint) };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
}

/// Prepares an exclusive wait entry and reports whether it led an empty queue.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn prepare_to_wait_exclusive(
    wq_head: *mut Head,
    wq_entry: *mut Entry,
    state: c_int,
) -> bool {
    // SAFETY: The caller guarantees that `wq_entry` is valid.
    unsafe { (*wq_entry).flags |= WQ_FLAG_EXCLUSIVE };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    let mut was_empty = false;
    // SAFETY: The queue lock is held and `wq_entry` is valid.
    if unsafe { bindings::rust_waitqueue_entry_is_empty(wq_entry) } {
        // SAFETY: The queue lock is held and `wq_head` is valid.
        was_empty = unsafe { bindings::rust_waitqueue_head_is_empty(wq_head) };
        // SAFETY: The queue lock is held and both pointers are valid.
        unsafe { add_tail_locked(wq_head, wq_entry) };
    }
    // SAFETY: The queue lock is held. The helper provides the required
    // scheduler store barrier.
    unsafe { bindings::rust_waitqueue_set_current_state(state as c_uint) };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
    was_empty
}

/// Prepares a wait entry unless an eligible signal is pending.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn prepare_to_wait_event(
    wq_head: *mut Head,
    wq_entry: *mut Entry,
    state: c_int,
) -> c_long {
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: The helper reads the state of the current task.
    let interrupted =
        unsafe { bindings::rust_waitqueue_signal_pending_state(state as c_uint) } != 0;
    let ret = if interrupted {
        // SAFETY: `wq_entry` is valid. `list_del_init` accepts a self-linked
        // entry, which preserves the queued or unqueued state correctly.
        unsafe { bindings::rust_waitqueue_list_del_init(ptr::addr_of_mut!((*wq_entry).entry)) };
        -(bindings::ERESTARTSYS as c_long)
    } else {
        // SAFETY: The queue lock is held and `wq_entry` is valid.
        if unsafe { bindings::rust_waitqueue_entry_is_empty(wq_entry) } {
            // SAFETY: `wq_entry` is valid.
            if (unsafe { (*wq_entry).flags } & WQ_FLAG_EXCLUSIVE) != 0 {
                // SAFETY: The queue lock is held and both pointers are valid.
                unsafe { add_tail_locked(wq_head, wq_entry) };
            } else {
                // SAFETY: The queue lock is held and both pointers are valid.
                unsafe { add_locked(wq_head, wq_entry) };
            }
        }
        // SAFETY: The queue lock is held. The helper provides the required
        // scheduler store barrier.
        unsafe { bindings::rust_waitqueue_set_current_state(state as c_uint) };
        0
    };
    // SAFETY: This function acquired the queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };
    ret
}

/// Restores the current task state and removes a queued wait entry.
///
/// # Safety
///
/// `wq_head` and `wq_entry` must point to valid objects.
#[no_mangle]
unsafe extern "C" fn finish_wait(wq_head: *mut Head, wq_entry: *mut Entry) {
    // SAFETY: The helper updates the current task state without a barrier as
    // required by the finish_wait protocol.
    unsafe { bindings::rust_waitqueue_set_current_state_relaxed(bindings::TASK_RUNNING as c_uint) };
    // SAFETY: `wq_entry` is valid. The careful emptiness check is the existing
    // lockless protocol for avoiding half-pending intrusive list updates.
    if !unsafe { bindings::rust_waitqueue_entry_is_empty_careful(wq_entry) } {
        // SAFETY: The caller guarantees that `wq_head` is valid.
        let flags = unsafe { lock_irqsave(wq_head) };
        // SAFETY: The queue lock is held and `wq_entry` is valid.
        unsafe { bindings::rust_waitqueue_list_del_init(ptr::addr_of_mut!((*wq_entry).entry)) };
        // SAFETY: This function acquired the queue lock.
        unsafe { unlock_irqrestore(wq_head, flags) };
    }
}

/// Runs all eligible callbacks while the wait queue lock is held.
///
/// # Safety
///
/// `wq_head` must be valid and its lock must be held. All queued entries and
/// callbacks must remain valid for the duration of this call.
unsafe fn wake_common(
    wq_head: *mut Head,
    mode: c_uint,
    mut nr_exclusive: c_int,
    wake_flags: c_int,
    key: *mut c_void,
) -> c_int {
    // SAFETY: The caller guarantees that the wait queue lock is held.
    unsafe { bindings::rust_waitqueue_assert_locked(wq_head) };

    // SAFETY: The caller guarantees that `wq_head` is valid.
    let mut current = unsafe { bindings::rust_waitqueue_first_entry(wq_head) };

    // SAFETY: `wq_head` is valid and `current` is either its list head or a
    // queued entry reached from that list.
    while !unsafe { bindings::rust_waitqueue_entry_is_head(wq_head, current) } {
        // SAFETY: The queue lock is held and `current` is not the list head.
        let next = unsafe { bindings::rust_waitqueue_next_entry(current) };
        // SAFETY: `current` is a queued entry.
        let flags = unsafe { (*current).flags };
        // SAFETY: `current` is a queued entry with a valid callback.
        let func = unsafe { (*current).func };
        // A valid queued entry has a callback. A missing callback cannot wake
        // this entry and must not stop traversal.
        let ret = match func {
            // SAFETY: The callback receives the queued entry and its wake data.
            Some(func) => unsafe { func(current, mode, wake_flags, key) },
            None => 0,
        };

        if ret < 0 {
            break;
        }

        if ret != 0 && (flags & bindings::WQ_FLAG_EXCLUSIVE) != 0 {
            nr_exclusive = nr_exclusive.wrapping_sub(1);
            if nr_exclusive == 0 {
                break;
            }
        }

        current = next;
    }

    nr_exclusive
}

/// Runs the common wake path under the wait queue lock.
///
/// # Safety
///
/// `wq_head` must point to a valid wait queue.
unsafe fn wake_common_locked(
    wq_head: *mut Head,
    mode: c_uint,
    nr_exclusive: c_int,
    wake_flags: c_int,
    key: *mut c_void,
) -> c_int {
    // SAFETY: The caller guarantees that `wq_head` is valid.
    let flags = unsafe { lock_irqsave(wq_head) };
    // SAFETY: This function acquired the wait queue lock.
    let remaining = unsafe { wake_common(wq_head, mode, nr_exclusive, wake_flags, key) };
    // SAFETY: This function acquired the wait queue lock.
    unsafe { unlock_irqrestore(wq_head, flags) };

    nr_exclusive.wrapping_sub(remaining)
}

/// Wakes waiters with an explicit exclusive wake budget.
///
/// # Safety
///
/// `wq_head` must point to a valid wait queue.
#[no_mangle]
unsafe extern "C" fn __wake_up(
    wq_head: *mut Head,
    mode: c_uint,
    nr_exclusive: c_int,
    key: *mut c_void,
) -> c_int {
    // SAFETY: The caller guarantees that `wq_head` is valid.
    unsafe { wake_common_locked(wq_head, mode, nr_exclusive, 0, key) }
}

/// Wakes one waiter with a preference for the current CPU.
///
/// # Safety
///
/// `wq_head` must point to a valid wait queue.
#[no_mangle]
unsafe extern "C" fn __wake_up_on_current_cpu(wq_head: *mut Head, mode: c_uint, key: *mut c_void) {
    // SAFETY: The scheduler helper has no additional requirements.
    let wake_flags = unsafe { bindings::rust_waitqueue_current_cpu_wake_flags() };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    unsafe { wake_common_locked(wq_head, mode, 1, wake_flags, key) };
}

/// Wakes waiters while the caller holds the wait queue lock.
///
/// # Safety
///
/// `wq_head` must be valid and its lock must be held.
#[no_mangle]
unsafe extern "C" fn __wake_up_locked(wq_head: *mut Head, mode: c_uint, nr: c_int) {
    // SAFETY: The caller guarantees that the lock is held.
    unsafe { wake_common(wq_head, mode, nr, 0, ptr::null_mut()) };
}

/// Wakes one keyed waiter while the caller holds the wait queue lock.
///
/// # Safety
///
/// `wq_head` must be valid and its lock must be held.
#[no_mangle]
unsafe extern "C" fn __wake_up_locked_key(wq_head: *mut Head, mode: c_uint, key: *mut c_void) {
    // SAFETY: The caller guarantees that the lock is held.
    unsafe { wake_common(wq_head, mode, 1, 0, key) };
}

/// Wakes one keyed waiter with synchronized wake semantics.
///
/// # Safety
///
/// `wq_head` must point to a valid wait queue.
#[no_mangle]
unsafe extern "C" fn __wake_up_sync_key(wq_head: *mut Head, mode: c_uint, key: *mut c_void) {
    if wq_head.is_null() {
        return;
    }

    // SAFETY: The scheduler helper has no additional requirements.
    let wake_flags = unsafe { bindings::rust_waitqueue_sync_wake_flags() };
    // SAFETY: The pointer was checked above.
    unsafe { wake_common_locked(wq_head, mode, 1, wake_flags, key) };
}

/// Wakes one keyed waiter with synchronized semantics under the queue lock.
///
/// # Safety
///
/// `wq_head` must be valid and its lock must be held.
#[no_mangle]
unsafe extern "C" fn __wake_up_locked_sync_key(wq_head: *mut Head, mode: c_uint, key: *mut c_void) {
    // SAFETY: The scheduler helper has no additional requirements.
    let wake_flags = unsafe { bindings::rust_waitqueue_sync_wake_flags() };
    // SAFETY: The caller guarantees that the lock is held.
    unsafe { wake_common(wq_head, mode, 1, wake_flags, key) };
}

/// Wakes one waiter with synchronized wake semantics.
///
/// # Safety
///
/// `wq_head` must point to a valid wait queue.
#[no_mangle]
unsafe extern "C" fn __wake_up_sync(wq_head: *mut Head, mode: c_uint) {
    if wq_head.is_null() {
        return;
    }

    // SAFETY: The scheduler helper has no additional requirements.
    let wake_flags = unsafe { bindings::rust_waitqueue_sync_wake_flags() };
    // SAFETY: The pointer was checked above.
    unsafe { wake_common_locked(wq_head, mode, 1, wake_flags, ptr::null_mut()) };
}

/// Wakes poll waiters when the underlying object disappears.
///
/// # Safety
///
/// `wq_head` must point to a valid wait queue.
#[no_mangle]
unsafe extern "C" fn __wake_up_pollfree(wq_head: *mut Head) {
    // SAFETY: The poll helper has no additional requirements.
    let key = unsafe { bindings::rust_waitqueue_pollfree_key() };
    // SAFETY: The caller guarantees that `wq_head` is valid.
    unsafe { wake_common_locked(wq_head, bindings::TASK_NORMAL, 0, 0, key) };
    // SAFETY: Poll callbacks must remove themselves from the queue.
    unsafe { bindings::rust_waitqueue_assert_pollfree_empty(wq_head) };
}
