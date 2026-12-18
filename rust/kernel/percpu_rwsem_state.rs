// SPDX-License-Identifier: GPL-2.0-only

//! Native per-CPU reader-writer semaphore state.
//!
//! Rust directly defines the initialization, release, slow-path reader,
//! status, and writer entries. Rust owns reader and writer admission,
//! contention waits, wake selection, writer draining, release ordering,
//! rollback, and final results. C retains layout, per-CPU counters, atomics,
//! RCU synchronization, waitqueues, scheduling, lockdep, tracing, and the
//! complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_uint, c_void};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Sem = bindings::percpu_rw_semaphore;
type WaitEntry = bindings::wait_queue_entry;
type LockClassKey = bindings::lock_class_key;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Init = 1,
    Free = 2,
    DownRead = 3,
    IsReadLocked = 4,
    DownWrite = 5,
    UpWrite = 6,
    UpRead = 7,
}

const STAGE_ENTRY: u32 = bindings::RUST_PERCPU_RWSEM_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_PERCPU_RWSEM_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_PERCPU_RWSEM_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_PERCPU_RWSEM_STAGE_COMPLETE;

#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 7;
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
    {
        // SAFETY: The C control only reads the current task command name.
        if unsafe { bindings::rust_percpu_rwsem_state_test_active() } {
            let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
            COUNTS[index].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
    {
        // SAFETY: The helper reads only the current task command name.
        if unsafe { bindings::rust_percpu_rwsem_state_test_active() }
            && FAIL_STAGE.load(Ordering::Relaxed) == stage
            && FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    #[cfg(not(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
        false
    }
}

#[inline]
fn check(entry: Entry, stage: u32) -> bool {
    record(entry, stage);
    fail_point(entry, stage)
}

#[inline]
fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

#[inline]
fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

/// Allocates the retained per-CPU reader counter.
///
/// # Safety
///
/// `sem` must point to writable semaphore storage whose `read_count` field is
/// empty and not concurrently accessed.
#[inline]
unsafe fn alloc_read_count(sem: *mut Sem) -> bool {
    // SAFETY: `sem` points to writable retained semaphore storage.
    unsafe { bindings::rust_helper_percpu_rwsem_alloc_read_count(sem) }
}

/// Reports whether the retained per-CPU reader counter is published.
///
/// # Safety
///
/// `sem` must point to readable retained semaphore storage with an initialized
/// `read_count` field.
#[inline]
unsafe fn has_read_count(sem: *mut Sem) -> bool {
    // SAFETY: The helper reads one retained pointer field.
    unsafe { bindings::rust_helper_percpu_rwsem_has_read_count(sem) }
}

/// Frees the retained per-CPU reader counter.
///
/// # Safety
///
/// `sem->read_count` must be an allocated, live per-CPU allocation. The caller
/// must own that allocation and ensure that no other access remains.
#[inline]
unsafe fn free_read_count(sem: *mut Sem) {
    // SAFETY: The caller checked that the retained pointer is non-NULL.
    unsafe { bindings::rust_helper_percpu_rwsem_free_read_count(sem) };
}

/// Clears the retained per-CPU reader counter pointer.
///
/// # Safety
///
/// `sem` must point to writable semaphore storage whose `read_count` field is
/// initialized.
#[inline]
unsafe fn clear_read_count(sem: *mut Sem) {
    // SAFETY: `sem` points to writable retained semaphore storage.
    unsafe { bindings::rust_helper_percpu_rwsem_clear_read_count(sem) };
}

/// Initializes the retained RCU synchronization state.
///
/// # Safety
///
/// `sem` must point to writable semaphore storage. Its `rss` field must not be
/// live and must not be accessed concurrently.
#[inline]
unsafe fn rcu_sync_init(sem: *mut Sem) {
    // SAFETY: `sem` points to writable retained semaphore storage.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_sync_init(sem) };
}

/// Destroys the retained RCU synchronization state.
///
/// # Safety
///
/// `sem->rss` must be initialized and have no active synchronization users.
#[inline]
unsafe fn rcu_sync_dtor(sem: *mut Sem) {
    // SAFETY: The retained RCU synchronization state was initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_sync_dtor(sem) };
}

/// Initializes the retained writer wait owner.
///
/// # Safety
///
/// `sem` must point to writable semaphore storage whose `writer` field is not
/// live and is not accessed concurrently.
#[inline]
unsafe fn rcu_wait_init(sem: *mut Sem) {
    // SAFETY: `sem` points to writable retained semaphore storage.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_wait_init(sem) };
}

/// Initializes the retained waiter queue.
///
/// # Safety
///
/// `sem` must point to writable semaphore storage whose waitqueue layout is not
/// live and contains no waiters.
#[inline]
unsafe fn waiters_init(sem: *mut Sem) {
    // SAFETY: `sem` points to writable retained semaphore storage.
    unsafe { bindings::rust_helper_percpu_rwsem_waiters_init(sem) };
}

/// Initializes the retained writer block flag.
///
/// # Safety
///
/// `sem` must point to writable semaphore storage. The `block` atomic must not
/// be live or accessed concurrently.
#[inline]
unsafe fn block_init(sem: *mut Sem) {
    // SAFETY: `sem` points to writable retained semaphore storage.
    unsafe { bindings::rust_helper_percpu_rwsem_block_init(sem) };
}

/// Initializes the retained lockdep map.
///
/// # Safety
///
/// `sem` must be writable, and `name` and `key` must identify valid lockdep
/// storage. The caller must ensure that no lock ownership is active.
#[inline]
unsafe fn lockdep_init(sem: *mut Sem, name: *const c_char, key: *mut LockClassKey) {
    // SAFETY: The caller supplies initialized lockdep metadata.
    unsafe { bindings::rust_helper_percpu_rwsem_lockdep_init(sem, name, key) };
}

/// Reads the retained writer block flag.
///
/// # Safety
///
/// `sem` must be initialized and its `block` atomic must remain live.
#[inline]
unsafe fn block_read(sem: *mut Sem) -> c_int {
    // SAFETY: The atomic block field is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_block_read(sem) }
}

/// Reads the retained writer block flag with acquire ordering.
///
/// # Safety
///
/// `sem` must be initialized and its `block` atomic must remain live.
#[inline]
unsafe fn block_acquire(sem: *mut Sem) -> c_int {
    // SAFETY: The atomic block field is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_block_acquire(sem) }
}

/// Attempts to exchange the retained writer block flag.
///
/// # Safety
///
/// `sem` must be initialized and its `block` atomic must remain live.
#[inline]
unsafe fn block_try_set(sem: *mut Sem) -> c_int {
    // SAFETY: The atomic block field is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_block_try_set(sem) }
}

/// Clears the retained writer block flag.
///
/// # Safety
///
/// `sem` must be initialized, and this task must own the writer block.
#[inline]
unsafe fn block_clear(sem: *mut Sem) {
    // SAFETY: Writer ownership serializes block transitions.
    unsafe { bindings::rust_helper_percpu_rwsem_block_clear(sem) };
}

/// Increments the current CPU's retained reader contribution.
///
/// # Safety
///
/// `sem` must have a live `read_count` allocation. Preemption must be disabled,
/// and the caller must own the reader contribution that this increment creates.
#[inline]
unsafe fn reader_inc(sem: *mut Sem) {
    // SAFETY: Preemption is disabled and the per-CPU pointer is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_reader_inc(sem) };
}

/// Decrements the current CPU's retained reader contribution.
///
/// # Safety
///
/// `sem` must have a live `read_count` allocation. Preemption must be disabled,
/// and the caller must own one reader contribution on the current CPU.
#[inline]
unsafe fn reader_dec(sem: *mut Sem) {
    // SAFETY: Preemption is disabled and the per-CPU pointer is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_reader_dec(sem) };
}

/// Sums the retained per-CPU reader contributions.
///
/// # Safety
///
/// `sem` must be initialized and its `read_count` allocation must remain live.
#[inline]
unsafe fn reader_sum(sem: *mut Sem) -> c_uint {
    // SAFETY: The per-CPU pointer is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_reader_sum(sem) }
}

/// Sums reader contributions for the writer drain diagnostic.
///
/// # Safety
///
/// `sem` must be initialized and its `read_count` allocation must remain live
/// while concurrent updates are intentionally observed through `data_race`.
#[inline]
unsafe fn reader_sum_data_race(sem: *mut Sem) -> c_uint {
    // SAFETY: The diagnostic helper performs the retained data-race access.
    unsafe { bindings::rust_helper_percpu_rwsem_reader_sum_data_race(sem) }
}

/// Issues the retained full memory barrier.
///
/// # Safety
///
/// This helper has no additional memory or context precondition.
#[inline]
unsafe fn memory_barrier() {
    // SAFETY: The helper emits the retained full memory barrier.
    unsafe { bindings::rust_helper_percpu_rwsem_memory_barrier() };
}

/// Enters the retained RCU synchronization section.
///
/// # Safety
///
/// `sem` must be initialized, and the caller must pair this operation with one
/// matching `rcu_sync_exit()`.
#[inline]
unsafe fn rcu_sync_enter(sem: *mut Sem) {
    // SAFETY: The retained RCU synchronization state is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_sync_enter(sem) };
}

/// Exits the retained RCU synchronization section.
///
/// # Safety
///
/// `sem` must be initialized, and the caller must own one matching
/// `rcu_sync_enter()`.
#[inline]
unsafe fn rcu_sync_exit(sem: *mut Sem) {
    // SAFETY: The matching retained RCU synchronization enter is active.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_sync_exit(sem) };
}

/// Reports whether the retained writer wait owner is active.
///
/// # Safety
///
/// `sem` must be initialized and its `writer` wait owner must remain live.
#[inline]
unsafe fn rcu_wait_active(sem: *mut Sem) -> c_int {
    // SAFETY: The retained rcuwait layout is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_wait_active(sem) }
}

/// Wakes the retained writer wait owner.
///
/// # Safety
///
/// `sem` must be initialized and its `writer` wait owner must remain live.
#[inline]
unsafe fn rcu_wait_wake(sem: *mut Sem) {
    // SAFETY: The retained rcuwait layout is initialized and live.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_wait_wake(sem) };
}

/// Prepares the current task as the retained writer wait owner.
///
/// # Safety
///
/// `sem` must be initialized, this task must own writer serialization, and it
/// must be able to enter an uninterruptible wait.
#[inline]
unsafe fn rcu_wait_prep(sem: *mut Sem) {
    // SAFETY: The caller serializes the retained writer wait owner.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_wait_prep(sem) };
}

/// Finishes the retained writer wait owner operation.
///
/// # Safety
///
/// `sem` must be initialized, and the current task must own the matching
/// `rcu_wait_prep()` operation.
#[inline]
unsafe fn rcu_wait_finish(sem: *mut Sem) {
    // SAFETY: The caller prepared this retained writer wait owner.
    unsafe { bindings::rust_helper_percpu_rwsem_rcu_wait_finish(sem) };
}

/// Acquires the retained waitqueue lock with interrupts disabled.
///
/// # Safety
///
/// `sem` must be initialized and its waitqueue lock must remain live. The
/// caller must permit acquiring a spinlock and must pair the lock operation.
#[inline]
unsafe fn waiters_lock(sem: *mut Sem) {
    // SAFETY: The retained waitqueue lock is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_waiters_lock(sem) };
}

/// Releases the retained waitqueue lock and restores interrupts.
///
/// # Safety
///
/// The current task must own the matching `waiters_lock()` operation and must
/// not have released its interrupt state.
#[inline]
unsafe fn waiters_unlock(sem: *mut Sem) {
    // SAFETY: This path acquired the matching retained waitqueue lock.
    unsafe { bindings::rust_helper_percpu_rwsem_waiters_unlock(sem) };
}

/// Initializes a retained waitqueue entry.
///
/// # Safety
///
/// `entry` must point to writable, properly aligned waiter storage that is not
/// live and is not accessed concurrently.
#[inline]
unsafe fn wait_entry_init(entry: *mut WaitEntry) {
    // SAFETY: `entry` points to uninitialized writable waiter storage.
    unsafe { bindings::rust_helper_percpu_rwsem_wait_entry_init(entry) };
}

/// Sets the retained waiter access kind.
///
/// # Safety
///
/// `entry` must be initialized and writable. The caller must prevent concurrent
/// callback access while changing its flags.
#[inline]
unsafe fn wait_kind(entry: *mut WaitEntry, reader: bool) {
    // SAFETY: The retained waiter entry is initialized and writable.
    unsafe { bindings::rust_helper_percpu_rwsem_wait_kind(entry, reader) };
}

/// Reports whether a retained waiter requests reader access.
///
/// # Safety
///
/// `entry` must be initialized and synchronized so its waiter flags remain live
/// during this read.
#[inline]
unsafe fn is_reader(entry: *mut WaitEntry) -> bool {
    // SAFETY: The helper reads one initialized waiter flag field.
    unsafe { bindings::rust_helper_percpu_rwsem_is_reader(entry) }
}

/// Adds a retained waiter to the tail of the queue.
///
/// # Safety
///
/// `sem` must be initialized, the waitqueue lock must be held, and `entry` must
/// be initialized and must not already belong to a queue.
#[inline]
unsafe fn wait_add_tail(sem: *mut Sem, entry: *mut WaitEntry) {
    // SAFETY: The waitqueue lock is held and the waiter node is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_wait_add_tail(sem, entry) };
}

/// Acquire-loads the retained waiter's admission marker.
///
/// # Safety
///
/// `entry` must be a live waiter. The callback release store and this load must
/// use the retained acquire-release protocol.
#[inline]
unsafe fn is_acquired(entry: *mut WaitEntry) -> bool {
    // SAFETY: The waiter private field is initialized and synchronized.
    unsafe { bindings::rust_helper_percpu_rwsem_is_acquired(entry) }
}

/// Removes an admitted waiter and wakes its task.
///
/// # Safety
///
/// `entry` must be a live queued waiter under the waitqueue lock, and its
/// private task reference must remain valid until this helper returns.
#[inline]
unsafe fn wake_waiter(entry: *mut WaitEntry) {
    // SAFETY: The waitqueue lock protects a live task reference in the entry.
    unsafe { bindings::rust_helper_percpu_rwsem_wake_waiter(entry) };
}

/// Wakes eligible callers from the retained waitqueue.
///
/// # Safety
///
/// `sem` must be initialized, and both its waitqueue and semaphore key must
/// remain live for the complete wake traversal.
#[inline]
unsafe fn waiters_wake(sem: *mut Sem) {
    // SAFETY: The retained waitqueue and semaphore key are live.
    unsafe { bindings::rust_helper_percpu_rwsem_waiters_wake(sem) };
}

/// Reports whether the retained waitqueue contains a sleeper.
///
/// # Safety
///
/// `sem` must be initialized and its waitqueue layout must remain live.
#[inline]
unsafe fn has_sleeper(sem: *mut Sem) -> bool {
    // SAFETY: The retained waitqueue layout is initialized.
    unsafe { bindings::rust_helper_percpu_rwsem_has_sleeper(sem) }
}

/// Sets the current task state for the retained scheduler wait.
///
/// # Safety
///
/// The caller must hold valid task context, must supply a valid task-state
/// mask, and must arrange the matching scheduler state transition.
#[inline]
unsafe fn set_current_state(state: c_uint) {
    // SAFETY: The caller permits the requested scheduler state transition.
    unsafe { bindings::rust_helper_percpu_rwsem_set_current_state(state) };
}

/// Schedules once while the current retained wait is published.
///
/// # Safety
///
/// The caller must hold valid task context, must have published a blocking task
/// state, and must permit rescheduling.
#[inline]
unsafe fn schedule_once() {
    // SAFETY: The caller published a blocking task state and may reschedule.
    unsafe { bindings::rust_helper_percpu_rwsem_schedule() };
}

/// Disables preemption for a retained counter operation.
///
/// # Safety
///
/// The caller must pair this operation with one matching `preempt_enable()` and
/// must not sleep before that pair completes.
#[inline]
unsafe fn preempt_disable() {
    // SAFETY: The caller owns the retained preemption protection contract.
    unsafe { bindings::rust_helper_percpu_rwsem_preempt_disable() };
}

/// Enables preemption after a retained counter operation.
///
/// # Safety
///
/// The current task must own exactly one matching `preempt_disable()`.
#[inline]
unsafe fn preempt_enable() {
    // SAFETY: This path disabled preemption exactly once.
    unsafe { bindings::rust_helper_percpu_rwsem_preempt_enable() };
}

/// Asserts that preemption is disabled for a retained reader release.
///
/// # Safety
///
/// The caller must hold valid lockdep context and must not rely on this
/// diagnostic operation to change preemption state.
#[inline]
unsafe fn preempt_assert() {
    // SAFETY: The helper checks the retained lockdep preemption assertion.
    unsafe { bindings::rust_helper_percpu_rwsem_preempt_assert() };
}

/// Runs the retained might-sleep diagnostic.
///
/// # Safety
///
/// The caller must hold valid task context and must permit the retained blocking
/// entry's sleeping rules.
#[inline]
unsafe fn might_sleep() {
    // SAFETY: The public blocking entry permits sleeping.
    unsafe { bindings::rust_helper_percpu_rwsem_might_sleep() };
}

/// Acquires the retained writer lockdep map.
///
/// # Safety
///
/// `sem` must be initialized with a live lockdep map, and the caller must
/// arrange one matching `dep_release()` for this writer acquisition.
#[inline]
unsafe fn dep_acquire(sem: *mut Sem) {
    // SAFETY: The retained lockdep map is initialized for this semaphore.
    unsafe { bindings::rust_helper_percpu_rwsem_dep_acquire(sem) };
}

/// Releases the retained writer lockdep map.
///
/// # Safety
///
/// `sem` must have a live lockdep map, and the current task must own the
/// matching retained writer lockdep acquisition.
#[inline]
unsafe fn dep_release(sem: *mut Sem) {
    // SAFETY: This path acquired the matching retained write lockdep map.
    unsafe { bindings::rust_helper_percpu_rwsem_dep_release(sem) };
}

/// Starts a retained reader-contention trace event.
///
/// # Safety
///
/// `sem` must identify a live semaphore for the complete trace event.
#[inline]
unsafe fn trace_read(sem: *mut Sem) {
    // SAFETY: The semaphore identity remains live for the trace event.
    unsafe { bindings::rust_helper_percpu_rwsem_trace_read(sem) };
}

/// Starts a retained writer-contention trace event.
///
/// # Safety
///
/// `sem` must identify a live semaphore for the complete trace event.
#[inline]
unsafe fn trace_write(sem: *mut Sem) {
    // SAFETY: The semaphore identity remains live for the trace event.
    unsafe { bindings::rust_helper_percpu_rwsem_trace_write(sem) };
}

/// Ends an active retained contention trace event.
///
/// # Safety
///
/// `sem` must identify a live semaphore whose matching contention-start event
/// is active.
#[inline]
unsafe fn trace_end(sem: *mut Sem) {
    // SAFETY: The matching contention start is active for this semaphore.
    unsafe { bindings::rust_helper_percpu_rwsem_trace_end(sem) };
}

/// Reports whether retained reader-release tracing is enabled.
///
/// # Safety
///
/// This helper has no additional memory or context precondition.
#[inline]
unsafe fn trace_release_enabled() -> bool {
    // SAFETY: The helper reads only the retained tracepoint policy.
    unsafe { bindings::rust_helper_percpu_rwsem_trace_release_enabled() }
}

/// Emits a retained reader-release trace event.
///
/// # Safety
///
/// `sem` must identify a live semaphore for the complete trace event.
#[inline]
unsafe fn trace_release(sem: *mut Sem) {
    // SAFETY: The semaphore identity remains live for the trace event.
    unsafe { bindings::rust_helper_percpu_rwsem_trace_release(sem) };
}

/// Waits until a contended reader or writer is granted access.
///
/// # Safety
///
/// `sem` must be initialized. The caller must permit sleeping and must own one
/// reference to the selected access kind.
unsafe fn wait_for_lock(sem: *mut Sem, reader: bool, freeze: bool) {
    let mut entry = MaybeUninit::<WaitEntry>::uninit();
    // SAFETY: This local waiter storage remains live until the wait completes.
    unsafe { wait_entry_init(entry.as_mut_ptr()) };
    // SAFETY: The retained waitqueue lock protects admission and insertion.
    unsafe { waiters_lock(sem) };
    // SAFETY: The lock and retained semaphore state are initialized.
    let wait = !unsafe { try_lock(sem, reader) };
    if wait {
        // SAFETY: The waiter entry is initialized and outside the queue yet.
        unsafe { wait_kind(entry.as_mut_ptr(), reader) };
        // SAFETY: The waitqueue lock is held for intrusive insertion.
        unsafe { wait_add_tail(sem, entry.as_mut_ptr()) };
    }
    // SAFETY: This path acquired the matching waitqueue lock.
    unsafe { waiters_unlock(sem) };

    if wait {
        loop {
            let state = bindings::TASK_UNINTERRUPTIBLE as c_uint
                | if freeze {
                    bindings::TASK_FREEZABLE as c_uint
                } else {
                    0
                };
            // SAFETY: The caller permits the retained uninterruptible wait state.
            unsafe { set_current_state(state) };
            // SAFETY: The waiter callback pairs its release store with this load.
            if !unsafe { is_acquired(entry.as_mut_ptr()) } {
                break;
            }
            // SAFETY: The waiter is published and the caller permits sleeping.
            unsafe { schedule_once() };
        }
    }
    // SAFETY: Every wait path restores the current task to running state.
    unsafe { set_current_state(bindings::TASK_RUNNING as c_uint) };
}

/// Attempts one reader acquisition while preemption is disabled.
///
/// # Safety
///
/// `sem` must be initialized and the caller must disable preemption.
unsafe fn reader_trylock_locked(sem: *mut Sem) -> bool {
    // SAFETY: Preemption is disabled and the retained read counter is live.
    unsafe { reader_inc(sem) };
    // SAFETY: This orders the count increment with block observation.
    unsafe { memory_barrier() };
    // SAFETY: The writer block flag is initialized and publish-ordered.
    if unsafe { block_acquire(sem) } == 0 {
        return true;
    }
    // SAFETY: This reverses the increment on the same CPU.
    unsafe { reader_dec(sem) };
    // SAFETY: The writer wait owner remains live with the semaphore.
    unsafe { rcu_wait_wake(sem) };
    false
}

/// Attempts one writer acquisition.
///
/// # Safety
///
/// `sem` must be initialized and writer exclusion must be serialized.
unsafe fn writer_trylock(sem: *mut Sem) -> bool {
    // SAFETY: The atomic writer block flag is initialized.
    if unsafe { block_read(sem) } != 0 {
        return false;
    }
    // SAFETY: The atomic exchange provides writer-writer exclusion.
    unsafe { block_try_set(sem) == 0 }
}

/// Attempts one reader or writer acquisition without sleeping.
///
/// # Safety
///
/// `sem` must be initialized. The caller must serialize the selected access.
unsafe fn try_lock(sem: *mut Sem, reader: bool) -> bool {
    if reader {
        // SAFETY: The retained reader path requires disabled preemption.
        unsafe { preempt_disable() };
        // SAFETY: Preemption is disabled for the retained per-CPU counter.
        let acquired = unsafe { reader_trylock_locked(sem) };
        // SAFETY: This path disabled preemption around the reader counter.
        unsafe { preempt_enable() };
        acquired
    } else {
        // SAFETY: The atomic writer trylock needs no preemption change.
        unsafe { writer_trylock(sem) }
    }
}

/// Tests whether all slow-path readers have left the critical sections.
///
/// # Safety
///
/// `sem` must be initialized and writer exclusion must be owned.
unsafe fn readers_active(sem: *mut Sem) -> bool {
    // SAFETY: The diagnostic helper accounts for intentional count races.
    if unsafe { reader_sum_data_race(sem) } != 0 {
        return false;
    }
    // SAFETY: The full barrier orders reader decrements before writer entry.
    unsafe { memory_barrier() };
    true
}

/// Releases one reader contribution and wakes a waiting writer.
///
/// # Safety
///
/// `sem` must be initialized, one reader crate must be held, and preemption
/// must be disabled.
unsafe fn release_read_lock(sem: *mut Sem) {
    // SAFETY: The reader decrement is protected by disabled preemption.
    unsafe { reader_dec(sem) };
    // SAFETY: A blocked writer may need to re-evaluate the reader sum.
    unsafe { rcu_wait_wake(sem) };
}

/// Rolls back a writer admission after it published exclusive ownership.
///
/// # Safety
///
/// `sem` must be initialized and this path must own the writer block.
unsafe fn rollback_write_lock(sem: *mut Sem, contended: bool) {
    if contended {
        // SAFETY: The matching write contention event is still active.
        unsafe { trace_end(sem) };
    }
    // SAFETY: The writer owns the block transition before this rollback.
    unsafe { block_clear(sem) };
    // SAFETY: Pending readers or writers must observe released ownership.
    unsafe { waiters_wake(sem) };
    // SAFETY: This matches the retained writer synchronization enter.
    unsafe { rcu_sync_exit(sem) };
    // SAFETY: This matches the retained write lockdep acquisition.
    unsafe { dep_release(sem) };
}

/// Rolls back an interrupted semaphore initialization.
///
/// # Safety
///
/// `sem` has an allocated per-CPU counter and initialized `rcu_sync` state.
unsafe fn rollback_init(sem: *mut Sem) {
    // SAFETY: No reader or writer entered this partially initialized object.
    unsafe { rcu_sync_dtor(sem) };
    // SAFETY: The allocated per-CPU counter has not been published.
    unsafe { free_read_count(sem) };
    // SAFETY: Restore the initial retained layout fields after the failure.
    unsafe {
        clear_read_count(sem);
        rcu_wait_init(sem);
        waiters_init(sem);
        block_init(sem);
    }
}

/// Initializes one per-CPU reader-writer semaphore.
///
/// # Safety
///
/// `sem`, `name`, and `key` must identify valid writable semaphore and lockdep
/// storage.
#[export]
unsafe extern "C" fn __percpu_init_rwsem(
    sem: *mut Sem,
    name: *const c_char,
    key: *mut LockClassKey,
) -> c_int {
    if check(Entry::Init, STAGE_ENTRY) {
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The caller provides one writable semaphore layout.
    if !unsafe { alloc_read_count(sem) } {
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The fresh retained layouts are writable and uninitialized.
    unsafe {
        rcu_sync_init(sem);
        rcu_wait_init(sem);
        waiters_init(sem);
        block_init(sem);
    }
    if check(Entry::Init, STAGE_PROGRESS) {
        // SAFETY: The core fields are initialized and no user can observe them.
        unsafe { rollback_init(sem) };
        rollback(Entry::Init);
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The caller supplies valid optional lockdep initialization data.
    unsafe { lockdep_init(sem, name, key) };
    complete(Entry::Init);
    0
}

/// Frees one per-CPU reader-writer semaphore.
///
/// # Safety
///
/// `sem` must be initialized or zero-initialized. No user may access it after
/// this call.
#[export]
unsafe extern "C" fn percpu_free_rwsem(sem: *mut Sem) {
    if check(Entry::Free, STAGE_ENTRY) {
        return;
    }
    // SAFETY: The retained pointer field is readable.
    if !unsafe { has_read_count(sem) } {
        complete(Entry::Free);
        return;
    }
    if check(Entry::Free, STAGE_PROGRESS) {
        rollback(Entry::Free);
        return;
    }
    // SAFETY: The retained RCU synchronization state is initialized.
    unsafe { rcu_sync_dtor(sem) };
    // SAFETY: The retained per-CPU allocation is live and owned here.
    unsafe { free_read_count(sem) };
    // SAFETY: Clearing the pointer prevents use-after-free in diagnostics.
    unsafe { clear_read_count(sem) };
    complete(Entry::Free);
}

/// Acquires the slow-path reader state.
///
/// # Safety
///
/// `sem` must be initialized. The caller must disable preemption and satisfy
/// the public blocking contract unless `try` is true.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn __percpu_down_read(sem: *mut Sem, try_lock: bool, freeze: bool) -> bool {
    if check(Entry::DownRead, STAGE_ENTRY) {
        return false;
    }
    // SAFETY: The caller disabled preemption for the retained counter path.
    if unsafe { reader_trylock_locked(sem) } {
        if check(Entry::DownRead, STAGE_PROGRESS) {
            // SAFETY: This path acquired one reader on the current CPU.
            unsafe { release_read_lock(sem) };
            rollback(Entry::DownRead);
            return false;
        }
        complete(Entry::DownRead);
        return true;
    }
    if try_lock {
        complete(Entry::DownRead);
        return false;
    }

    // SAFETY: The semaphore identity remains live during this contention.
    unsafe { trace_read(sem) };
    // SAFETY: The retained wait path permits sleeping.
    unsafe { preempt_enable() };
    // SAFETY: A live semaphore is valid and this path permits sleeping.
    unsafe { wait_for_lock(sem, true, freeze) };
    // SAFETY: The public slow-path caller requires disabled preemption.
    unsafe { preempt_disable() };
    // SAFETY: This closes the matching read contention trace event.
    unsafe { trace_end(sem) };
    if check(Entry::DownRead, STAGE_PROGRESS) {
        // SAFETY: The wait callback granted one read owner to this task.
        unsafe { release_read_lock(sem) };
        rollback(Entry::DownRead);
        return false;
    }
    complete(Entry::DownRead);
    true
}

/// Reports whether any reader currently owns the semaphore.
///
/// # Safety
///
/// `sem` must be initialized and remain live for this query.
#[export]
unsafe extern "C" fn percpu_is_read_locked(sem: *mut Sem) -> bool {
    if check(Entry::IsReadLocked, STAGE_ENTRY) {
        return false;
    }
    if check(Entry::IsReadLocked, STAGE_PROGRESS) {
        rollback(Entry::IsReadLocked);
        return false;
    }
    // SAFETY: The retained per-CPU pointer is initialized and readable.
    let readers = unsafe { reader_sum(sem) };
    // SAFETY: The atomic writer block is initialized.
    let writer = unsafe { block_read(sem) };
    let locked = readers != 0 && writer == 0;
    complete(Entry::IsReadLocked);
    locked
}

/// Acquires the semaphore for writing after all readers drain.
///
/// # Safety
///
/// `sem` must be initialized and the caller must permit sleeping.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn percpu_down_write(sem: *mut Sem) {
    if check(Entry::DownWrite, STAGE_ENTRY) {
        return;
    }
    // SAFETY: The public writer entry permits sleeping.
    unsafe { might_sleep() };
    // SAFETY: The retained write lockdep map is initialized.
    unsafe { dep_acquire(sem) };
    // SAFETY: The retained reader synchronization state is initialized.
    unsafe { rcu_sync_enter(sem) };
    if check(Entry::DownWrite, STAGE_PROGRESS) {
        // SAFETY: No writer ownership was published yet.
        unsafe {
            rcu_sync_exit(sem);
            dep_release(sem);
        }
        rollback(Entry::DownWrite);
        return;
    }

    // SAFETY: The atomic writer block lookup returns its previous value.
    let contended = if unsafe { block_try_set(sem) } != 0 {
        // SAFETY: The semaphore identity remains live during contention.
        unsafe { trace_write(sem) };
        // SAFETY: The live semaphore wait permits sleeping.
        unsafe { wait_for_lock(sem, false, false) };
        true
    } else {
        false
    };

    if check(Entry::DownWrite, STAGE_PROGRESS) {
        // SAFETY: This path owns the writer block and matching trace state.
        unsafe { rollback_write_lock(sem, contended) };
        rollback(Entry::DownWrite);
        return;
    }

    // SAFETY: The retained writer wait owner is available to this task.
    unsafe { rcu_wait_prep(sem) };
    loop {
        // SAFETY: The blocking writer wait uses an uninterruptible state.
        unsafe { set_current_state(bindings::TASK_UNINTERRUPTIBLE as c_uint) };
        // SAFETY: The writer owns block exclusion and reads reader counts.
        if unsafe { readers_active(sem) } {
            break;
        }
        // SAFETY: The writer wait owner is published and may reschedule.
        unsafe { schedule_once() };
    }
    // SAFETY: This path prepared the matching retained writer wait owner.
    unsafe { rcu_wait_finish(sem) };

    if check(Entry::DownWrite, STAGE_PROGRESS) {
        // SAFETY: This path owns the complete writer state to roll back.
        unsafe { rollback_write_lock(sem, contended) };
        rollback(Entry::DownWrite);
        return;
    }
    if contended {
        // SAFETY: This closes the matching write contention trace event.
        unsafe { trace_end(sem) };
    }
    complete(Entry::DownWrite);
}

/// Releases the writer lock and wakes pending readers or writers.
///
/// # Safety
///
/// `sem` must be initialized and this task must own the writer lock.
#[export]
unsafe extern "C" fn percpu_up_write(sem: *mut Sem) {
    if check(Entry::UpWrite, STAGE_ENTRY) {
        return;
    }
    if check(Entry::UpWrite, STAGE_PROGRESS) {
        rollback(Entry::UpWrite);
        return;
    }
    // SAFETY: This task acquired the matching retained write lockdep map.
    unsafe { dep_release(sem) };
    // SAFETY: The trace policy and waitqueue layout are initialized.
    if unsafe { trace_release_enabled() } && unsafe { has_sleeper(sem) } {
        // SAFETY: The live semaphore identity is the trace event key.
        unsafe { trace_release(sem) };
    }
    // SAFETY: Writer ownership permits the atomic release publication.
    unsafe { block_clear(sem) };
    // SAFETY: Queued readers or writers must observe released ownership.
    unsafe { waiters_wake(sem) };
    // SAFETY: This matches the retained writer synchronization enter.
    unsafe { rcu_sync_exit(sem) };
    complete(Entry::UpWrite);
}

/// Releases one slow-path reader contribution.
///
/// # Safety
///
/// `sem` must be initialized, one reader crate must be held, and preemption
/// must be disabled.
#[export]
unsafe extern "C" fn __percpu_up_read(sem: *mut Sem) {
    if check(Entry::UpRead, STAGE_ENTRY) {
        return;
    }
    // SAFETY: The retained slow-path contract requires disabled preemption.
    unsafe { preempt_assert() };
    if check(Entry::UpRead, STAGE_PROGRESS) {
        rollback(Entry::UpRead);
        return;
    }
    // SAFETY: The trace policy and writer wait layout are initialized.
    if unsafe { trace_release_enabled() } && unsafe { rcu_wait_active(sem) } != 0 {
        // SAFETY: The live semaphore identity is the trace event key.
        unsafe { trace_release(sem) };
    }
    // SAFETY: This orders the reader decrement with writer observation.
    unsafe { memory_barrier() };
    // SAFETY: The caller holds one reader and disabled preemption.
    unsafe { release_read_lock(sem) };
    complete(Entry::UpRead);
}

/// Grants one queued waiter according to the retained waitqueue callback ABI.
///
/// # Safety
///
/// `wq_entry` is live under the waitqueue lock. `key` points to the live
/// semaphore associated with that waitqueue.
#[export]
unsafe extern "C" fn rust_percpu_rwsem_wake_function(
    wq_entry: *mut WaitEntry,
    _mode: c_uint,
    _wake_flags: c_int,
    key: *mut c_void,
) -> c_int {
    let sem = key.cast::<Sem>();
    // SAFETY: The initialized waiter flags identify its retained access kind.
    let reader = unsafe { is_reader(wq_entry) };
    // SAFETY: The live semaphore state is protected by the waitqueue contract.
    if !unsafe { try_lock(sem, reader) } {
        return 1;
    }
    // SAFETY: The callback removed this exclusive waiter only after admission.
    unsafe { wake_waiter(wq_entry) };
    c_int::from(!reader)
}

/// # Safety
///
/// The test runner must supply initialized semaphore and lockdep fixtures.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
unsafe fn test_run_entry(entry: u32, sem: *mut Sem, name: *const c_char, key: *mut LockClassKey) {
    // SAFETY: The test dispatcher supplies fixtures for the selected entry.
    unsafe {
        match entry {
            1 => {
                let _ = __percpu_init_rwsem(sem, name, key);
            }
            2 => percpu_free_rwsem(sem),
            3 => {
                let _ = __percpu_down_read(sem, false, false);
            }
            4 => {
                let _ = percpu_is_read_locked(sem);
            }
            5 => percpu_down_write(sem),
            6 => percpu_up_write(sem),
            7 => __percpu_up_read(sem),
            _ => {}
        }
    }
}

/// Resets native semaphore state-test counters and failure selection.
///
/// # Safety
///
/// The test runner must call this before selecting a failure.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

/// Selects one entry for an entry-stage failure.
///
/// # Safety
///
/// The test runner must call this before invoking the selected entry.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

/// Selects one entry and stage for an injected failure.
///
/// # Safety
///
/// The stage must identify a documented native test stage.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

/// Returns the number of injected failures observed since reset.
///
/// # Safety
///
/// The test runner must serialize test transitions.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry-stage counter.
///
/// # Safety
///
/// Entry and stage indices must use documented enum values.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

/// Dispatches one production entry for controlled failure testing.
///
/// # Safety
///
/// The test runner must reset counters and supply valid fixture objects.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_run(
    entry: u32,
    sem: *mut Sem,
    name: *const c_char,
    key: *mut LockClassKey,
) -> i64 {
    let before = FAILURES.load(Ordering::Relaxed);
    if entry == 0 || entry as usize > ENTRY_COUNT {
        return -i64::from(bindings::EINVAL);
    }
    // SAFETY: The test dispatcher only uses valid public fixtures.
    unsafe { test_run_entry(entry, sem, name, key) };
    if FAILURES.load(Ordering::Relaxed) != before {
        -i64::from(bindings::EIO)
    } else {
        0
    }
}

/// Checks that no injected failure selection remains pending.
///
/// # Safety
///
/// The test runner must serialize reads and injections.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

/// Checks that every production entry recorded one completion.
///
/// # Safety
///
/// The test runner must invoke every entry after the last reset.
#[cfg(CONFIG_PERCPU_RWSEM_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_percpu_rwsem_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
