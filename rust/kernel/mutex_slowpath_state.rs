// SPDX-License-Identifier: GPL-2.0-only

//! Native non-RT mutex slow-path state.
//!
//! Rust directly defines the contended acquisition and slow unlock transitions
//! reached by the native public mutex entries. Rust owns optimistic waiting,
//! waiter publication and removal, blocked-on and task-state ordering, signal
//! and wound/wait cancellation, direct handoff selection, wake delivery, and
//! final task-reference release. C retains only layouts and named primitives.

use crate::{
    bindings,
    ffi::{c_int, c_uint, c_ulong},
};
use core::{mem::MaybeUninit, ptr};
use macros::export;

type Mutex = bindings::mutex;
type Task = bindings::task_struct;
type Waiter = bindings::mutex_waiter;
type WakeQ = bindings::wake_q_head;
type WwAcquireCtx = bindings::ww_acquire_ctx;
type WwMutex = bindings::ww_mutex;

const FLAG_WAITERS: c_ulong = bindings::MUTEX_FLAG_WAITERS as c_ulong;
const FLAG_HANDOFF: c_ulong = bindings::MUTEX_FLAG_HANDOFF as c_ulong;
const FLAGS: c_ulong = bindings::MUTEX_FLAGS as c_ulong;

const STAGE_ENTRY: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_ENTRY;
const STAGE_SPIN_TRY: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_SPIN_TRY;
const STAGE_SPIN_OWNER_WAIT: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_SPIN_OWNER_WAIT;
const STAGE_WAIT_LOCK: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_WAIT_LOCK;
const STAGE_WAITER_PUBLISHED: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_WAITER_PUBLISHED;
const STAGE_WAIT_LOOP: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_WAIT_LOOP;
const STAGE_RETRY: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_RETRY;
const STAGE_OPTIMISTIC: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_OPTIMISTIC;
const STAGE_REMOVED: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_REMOVED;
const STAGE_ERROR_CLEANUP: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_ERROR_CLEANUP;
const STAGE_ACQUIRED: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_ACQUIRED;
const STAGE_UNLOCK_ENTRY: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_ENTRY;
const STAGE_UNLOCK_PREPARE: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_PREPARE;
const STAGE_UNLOCK_DONOR: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_DONOR;
const STAGE_UNLOCK_WAITER: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_WAITER;
const STAGE_UNLOCK_HANDOFF: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_HANDOFF;
const STAGE_UNLOCK_WAKE: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_WAKE;
const STAGE_COMPLETE: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_STAGE_COMPLETE;

const FAILURE_AFTER_WAITER: u32 = bindings::RUST_MUTEX_SLOWPATH_STATE_FAILURE_AFTER_WAITER;

#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = STAGE_COMPLETE as usize + 1;
#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
static FAILURE_TARGET: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: u32) {
    #[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
    {
        STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn complete(ret: c_int) -> c_int {
    record(STAGE_COMPLETE);
    ret
}

fn take_failure(lock: *mut Mutex, failure: u32) -> bool {
    #[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
    {
        if FAILURE_TARGET.load(Ordering::Acquire) != lock as usize {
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
    #[cfg(not(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST))]
    let _ = (lock, failure);
    false
}

#[inline]
fn owner_task(owner: c_ulong) -> c_ulong {
    owner & !FLAGS
}

#[inline]
fn owner_flags(owner: c_ulong) -> c_ulong {
    owner & FLAGS
}

/// Reads the encoded owner without changing it.
///
/// # Safety
///
/// `lock` must point to a valid mutex.
unsafe fn read_owner(lock: *mut Mutex) -> c_ulong {
    // SAFETY: The caller guarantees that `lock` is valid.
    unsafe { bindings::rust_mutex_read_owner(lock) }
}

/// Attempts the shared owner trylock or handoff-request protocol.
///
/// # Safety
///
/// `lock` must point to a valid mutex and the caller must be a task.
unsafe fn trylock_common(lock: *mut Mutex, handoff: bool) -> *mut Task {
    // SAFETY: The caller guarantees a valid mutex and task context.
    unsafe { bindings::rust_mutex_trylock_common(lock, handoff) }
}

/// Returns the current task without taking a reference.
///
/// # Safety
///
/// The caller must be in a valid kernel task context.
unsafe fn current_task() -> *mut Task {
    // SAFETY: The caller guarantees a valid current task.
    unsafe { bindings::get_current() }
}

/// Returns whether the selected task is currently running on a CPU.
///
/// # Safety
///
/// `owner` must be live for the duration of the optimistic-spin contract.
unsafe fn owner_on_cpu(owner: *mut Task) -> bool {
    // SAFETY: The caller guarantees that `owner` remains live.
    unsafe { bindings::rust_helper_mutex_slowpath_owner_on_cpu(owner) }
}

/// Returns whether the current task should reschedule.
///
/// # Safety
///
/// This function must run in a task context with preemption disabled.
unsafe fn need_resched() -> bool {
    // SAFETY: The caller provides the scheduler context.
    unsafe { bindings::rust_helper_mutex_slowpath_need_resched() }
}

/// Returns whether wound/wait proxy execution is enabled.
///
/// # Safety
///
/// The scheduler static key must be initialized.
unsafe fn sched_proxy_exec() -> bool {
    // SAFETY: The kernel has completed scheduler initialization.
    unsafe { bindings::rust_helper_mutex_slowpath_sched_proxy_exec() }
}

/// Starts a normal mutex contention trace record.
///
/// # Safety
///
/// `lock` must remain live while the tracepoint executes.
unsafe fn contention_begin(lock: *mut Mutex) {
    // SAFETY: The caller guarantees that `lock` remains live.
    unsafe { bindings::rust_helper_mutex_slowpath_contention_begin(lock) }
}

/// Ends the current mutex contention trace record.
///
/// # Safety
///
/// `lock` must remain live while the tracepoint executes.
unsafe fn contention_end(lock: *mut Mutex, ret: c_int) {
    // SAFETY: The caller guarantees that `lock` remains live.
    unsafe { bindings::rust_mutex_contention_end(lock, ret) }
}

/// Records a successful lock acquisition for lockdep and tracing.
///
/// # Safety
///
/// `lock` must be valid and acquired by the current task.
unsafe fn lock_acquired(lock: *mut Mutex) {
    // SAFETY: The caller guarantees that `lock` is held.
    unsafe { bindings::rust_mutex_lock_acquired(lock) };
}

/// Records a contended lock attempt for lockdep.
///
/// # Safety
///
/// `lock` must be valid and `ip` must be a valid return address.
unsafe fn lock_contended(lock: *mut Mutex, ip: c_ulong) {
    // SAFETY: The caller guarantees that the lock and address are valid.
    unsafe { bindings::rust_helper_mutex_slowpath_lock_contended(lock, ip) };
}

/// Removes a held lock from lockdep.
///
/// # Safety
///
/// `lock` must be valid and `ip` must be a valid return address.
unsafe fn mutex_release(lock: *mut Mutex, ip: c_ulong) {
    // SAFETY: The caller guarantees that the lock and address are valid.
    unsafe { bindings::rust_helper_mutex_slowpath_mutex_release(lock, ip) };
}

/// Decides whether optimistic spinning may start on the current owner.
///
/// # Safety
///
/// `lock` must be valid and preemption must be disabled.
unsafe fn can_spin_on_owner(lock: *mut Mutex) -> bool {
    // SAFETY: The caller provides the required task and lock contracts.
    if unsafe { need_resched() } {
        return false;
    }

    // SAFETY: The caller guarantees that `lock` is valid.
    let owner = owner_task(unsafe { read_owner(lock) }) as *mut Task;
    if owner.is_null() {
        return true;
    }

    // SAFETY: The speculative owner remains live while preemption is disabled.
    unsafe { owner_on_cpu(owner) }
}

/// Decides whether wound/wait policy permits continued owner spinning.
///
/// # Safety
///
/// `lock` must be valid, `ww_ctx` must be non-null and owned by the current
/// task, and preemption must remain disabled while `waiter` is dereferenced.
unsafe fn ww_spin_on_owner(
    lock: *mut Mutex,
    ww_ctx: *mut WwAcquireCtx,
    waiter: *mut Waiter,
) -> bool {
    let ww = lock.cast::<WwMutex>();

    // SAFETY: The caller owns `ww_ctx`, and the field is a plain read.
    if unsafe { (*ww_ctx).acquired } > 0
        // SAFETY: `ww` shares its base layout with `lock`; the helper performs
        // the required READ_ONCE of the context pointer.
        && !unsafe { bindings::rust_helper_mutex_slowpath_read_ww_ctx(ww) }.is_null()
    {
        return false;
    }

    // SAFETY: The caller guarantees that `lock` is valid.
    let flags = owner_flags(unsafe { read_owner(lock) });
    if waiter.is_null() && flags & FLAG_WAITERS != 0 {
        return false;
    }

    if !waiter.is_null()
        // SAFETY: The helper reads the wait-list head with data-race
        // annotation; the caller supplies a valid lock.
        && unsafe { bindings::rust_helper_mutex_slowpath_read_first_waiter(lock) } != waiter
    {
        return false;
    }

    true
}

/// Spins on a running owner while it still owns the mutex.
///
/// # Safety
///
/// `lock` must be valid, `owner` must remain live while preemption is
/// disabled, `ww_ctx` must be null or a valid task-owned context, and `waiter`
/// must be null or remain stable on the current stack.
unsafe fn spin_on_owner(
    lock: *mut Mutex,
    owner: *mut Task,
    ww_ctx: *mut WwAcquireCtx,
    waiter: *mut Waiter,
) -> bool {
    record(STAGE_SPIN_OWNER_WAIT);
    let owner_value = owner as c_ulong;
    let mut result = true;

    // SAFETY: The caller guarantees that `lock`, `owner`, and any context or
    // waiter remain live while preemption is disabled.
    while owner_task(unsafe { read_owner(lock) }) == owner_value {
        // SAFETY: The primitive emits the compiler barrier required before
        // dereferencing speculative owner state.
        unsafe { bindings::rust_helper_mutex_slowpath_barrier() };

        // SAFETY: Preemption remains disabled throughout the speculative read.
        if !unsafe { owner_on_cpu(owner) } || unsafe { need_resched() } {
            result = false;
            break;
        }

        if !ww_ctx.is_null() {
            // SAFETY: The caller supplies a valid wound/wait context and waiter.
            if !unsafe { ww_spin_on_owner(lock, ww_ctx, waiter) } {
                result = false;
                break;
            }
        }

        crate::processor::cpu_relax();
    }

    result
}

/// Reschedules after an optimistic-wait failure when required.
///
/// # Safety
///
/// The caller must have released raw locks and still have preemption disabled.
unsafe fn optimistic_spin_fail() -> bool {
    // SAFETY: The caller provides the optimistic-spin scheduler contract.
    if unsafe { need_resched() } {
        // SAFETY: The current task state must be restored before scheduling.
        unsafe { bindings::rust_helper_mutex_slowpath_set_current_state_running() };
        // SAFETY: The caller has disabled preemption and is in task context.
        unsafe { bindings::rust_helper_mutex_slowpath_schedule_preempt_disabled() };
    }

    false
}

/// Runs the complete optimistic-wait loop.
///
/// # Safety
///
/// `lock` must be valid, preemption must be disabled, `ww_ctx` must be null or
/// task-owned, and `waiter` must be null or stable on the current stack.
#[cfg(CONFIG_MUTEX_SPIN_ON_OWNER)]
unsafe fn optimistic_spin(
    lock: *mut Mutex,
    ww_ctx: *mut WwAcquireCtx,
    waiter: *mut Waiter,
) -> bool {
    if waiter.is_null() {
        // SAFETY: The caller provides the scheduler and lock contracts.
        if !unsafe { can_spin_on_owner(lock) } {
            // SAFETY: The caller has disabled preemption for this spin policy.
            return unsafe { optimistic_spin_fail() };
        }

        // SAFETY: `lock` contains the valid OSQ storage, and the helper is the
        // direct queue-entry primitive for this field.
        if !unsafe { bindings::osq_lock(ptr::addr_of_mut!((*lock).osq)) } {
            // SAFETY: Preemption remains disabled and rescheduling is permitted.
            return unsafe { optimistic_spin_fail() };
        }
    }

    loop {
        record(STAGE_SPIN_TRY);
        // SAFETY: The caller guarantees that `lock` is valid.
        let owner = unsafe { trylock_common(lock, false) };
        if owner.is_null() {
            break;
        }

        // SAFETY: The speculative owner remains live while preemption is
        // disabled, and any waiter is stable for this call.
        if !unsafe { spin_on_owner(lock, owner, ww_ctx, waiter) } {
            if waiter.is_null() {
                // SAFETY: This call acquired the OSQ entry above.
                unsafe { bindings::osq_unlock(ptr::addr_of_mut!((*lock).osq)) };
            }
            // SAFETY: The caller keeps preemption disabled after spin failure.
            return unsafe { optimistic_spin_fail() };
        }

        crate::processor::cpu_relax();
    }

    if waiter.is_null() {
        // SAFETY: This call acquired the OSQ entry above.
        unsafe { bindings::osq_unlock(ptr::addr_of_mut!((*lock).osq)) };
    }

    true
}

/// Skips optimistic waiting when owner spinning is disabled.
///
/// # Safety
///
/// The caller provides the same contracts as [`optimistic_spin`].
#[cfg(not(CONFIG_MUTEX_SPIN_ON_OWNER))]
unsafe fn optimistic_spin(
    _lock: *mut Mutex,
    _ww_ctx: *mut WwAcquireCtx,
    _waiter: *mut Waiter,
) -> bool {
    false
}

/// Publishes a waiter into the intrusive FIFO or wound/wait position selected
/// by the caller.
///
/// # Safety
///
/// `lock` must be valid, `wait_lock` must be held, and `waiter` must remain
/// stable for its intrusive lifetime. `pos` must be null or a live waiter in
/// the same list.
unsafe fn publish_waiter(lock: *mut Mutex, waiter: *mut Waiter, pos: *mut Waiter, task: *mut Task) {
    // SAFETY: The caller holds the wait lock and supplies live pointers.
    unsafe { bindings::rust_helper_mutex_slowpath_hung_task_set(lock) };
    // SAFETY: The caller holds the wait lock and supplies a live waiter.
    unsafe { bindings::rust_helper_mutex_slowpath_debug_add_waiter(lock, waiter, task) };

    // SAFETY: `wait_lock` held by the caller serializes the list head.
    let first = unsafe { (*lock).first_waiter };
    if !pos.is_null() {
        // SAFETY: Both waiters are live and the wait lock is held.
        unsafe { bindings::rust_helper_mutex_slowpath_waiter_add_tail(waiter, pos) };
        if pos == first {
            // SAFETY: The wait lock is held and this publication makes `waiter`
            // the new list head.
            unsafe { (*lock).first_waiter = waiter };
        }
        return;
    }

    if !first.is_null() {
        // SAFETY: The list head and new waiter are live under wait_lock.
        unsafe { bindings::rust_helper_mutex_slowpath_waiter_add_tail(waiter, first) };
        return;
    }

    // SAFETY: This is the first waiter, so its list node is initialized before
    // publication and no other waiter can observe it yet.
    unsafe { bindings::rust_helper_mutex_slowpath_waiter_list_init(waiter) };
    // SAFETY: The wait lock is held and this publication establishes the head.
    unsafe { (*lock).first_waiter = waiter };
    // SAFETY: The owner atomic operation records the non-empty wait list.
    unsafe { bindings::rust_helper_mutex_slowpath_set_owner_waiters(lock) };
}

/// Removes a waiter from the list and performs all paired rollback effects.
///
/// # Safety
///
/// `lock` must be valid, `wait_lock` must be held, and `waiter` must be the
/// published stack waiter represented in this list.
unsafe fn remove_waiter(lock: *mut Mutex, waiter: *mut Waiter, task: *mut Task) {
    // SAFETY: The caller holds the wait lock and supplies a live waiter.
    if unsafe { bindings::rust_helper_mutex_slowpath_waiter_list_empty(waiter) } {
        // SAFETY: Removing the last waiter requires clearing all owner list
        // flags atomically and clearing the list head under wait_lock.
        unsafe { bindings::rust_helper_mutex_slowpath_clear_owner_flags(lock) };
        // SAFETY: The wait lock serializes the list head.
        unsafe { (*lock).first_waiter = ptr::null_mut() };
    } else {
        // SAFETY: The wait lock serializes both the list head and next pointer.
        if unsafe { (*lock).first_waiter } == waiter {
            // SAFETY: The caller holds the wait lock and the list is non-empty.
            let next = unsafe { bindings::rust_helper_mutex_slowpath_waiter_list_next(waiter) };
            // SAFETY: The wait lock protects the new head publication.
            unsafe { (*lock).first_waiter = next };
        }
        // SAFETY: The caller holds the wait lock and `waiter` is linked.
        unsafe { bindings::rust_helper_mutex_slowpath_waiter_list_del(waiter) };
    }

    // SAFETY: The caller holds the wait lock and supplies the owning task.
    unsafe { bindings::rust_helper_mutex_slowpath_debug_remove_waiter(lock, waiter, task) };
    // SAFETY: Removal pairs with the hung-task blocker publication above.
    unsafe { bindings::rust_helper_mutex_slowpath_hung_task_clear() };
    record(STAGE_REMOVED);
}

/// Applies identifier-group state after acquiring the selected owner context.
///
/// # Safety
///
/// `lock` must be owned by the current task and `ww` must be its containing
/// wound/wait mutex when `ww_ctx` is non-null.
unsafe fn finish_acquired(
    lock: *mut Mutex,
    ww: *mut WwMutex,
    ww_ctx: *mut WwAcquireCtx,
    wait_lock_held: bool,
    flags: c_ulong,
    wake_q: *mut WakeQ,
) {
    // SAFETY: The caller guarantees that the lock and context are acquired.
    unsafe { lock_acquired(lock) };
    // SAFETY: The caller guarantees the tracepoint sees a live lock.
    unsafe { contention_end(lock, 0) };
    if !ww_ctx.is_null() {
        // SAFETY: `ww` contains `lock` as its base and `ww_ctx` is live.
        unsafe { bindings::rust_helper_mutex_slowpath_ww_lock_acquired(ww, ww_ctx) };
    }
    if wait_lock_held {
        // SAFETY: The caller acquired `wait_lock` with these saved flags and
        // initialized `wake_q` before publication.
        unsafe { bindings::rust_helper_mutex_slowpath_unlock_wait_wake(lock, flags, wake_q) };
    }
    record(STAGE_ACQUIRED);
}

/// Cleans up an error after waiter publication.
///
/// # Safety
///
/// `lock` must be valid, `wait_lock` must be held, the caller must not hold
/// `blocked_lock`, and `waiter` must be published in `lock`.
unsafe fn cleanup_published_error(
    lock: *mut Mutex,
    waiter: *mut Waiter,
    task: *mut Task,
    flags: c_ulong,
    wake_q: *mut WakeQ,
    ip: c_ulong,
    ret: c_int,
) {
    // SAFETY: `blocked_lock` is not held; this helper acquires it to clear the
    // published blocked-on relationship.
    unsafe { bindings::rust_helper_mutex_slowpath_clear_task_blocker(task, lock) };
    // SAFETY: The task is returning to the running state.
    unsafe { bindings::rust_helper_mutex_slowpath_set_current_state_running() };
    // SAFETY: The wait lock is held and the waiter was published.
    unsafe { remove_waiter(lock, waiter, task) };
    // SAFETY: The helper acquires `blocked_lock` and checks the cleanup state.
    unsafe { bindings::rust_helper_mutex_slowpath_warn_if_blocker(task) };
    // SAFETY: The caller guarantees that `lock` is live.
    unsafe { contention_end(lock, ret) };
    // SAFETY: The wait lock is held with saved flags and wake_q is initialized.
    unsafe { bindings::rust_helper_mutex_slowpath_unlock_wait_wake(lock, flags, wake_q) };
    // SAFETY: The receipt removes the published stack waiter from all lists.
    unsafe { bindings::rust_helper_mutex_slowpath_debug_free_waiter(waiter) };
    // SAFETY: The error path releases the recorded lockdep acquisition.
    unsafe { mutex_release(lock, ip) };
    record(STAGE_ERROR_CLEANUP);
}

/// Runs the contended acquisition transition selected by the public entry.
///
/// # Safety
///
/// `lock` must be valid, sleeping must be permitted, `ww_ctx` must be null or
/// live for the wound/wait transaction, and `use_ww_ctx` must identify whether
/// `lock` is a wound/wait base.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn rust_mutex_lock_slow(
    lock: *mut Mutex,
    state: c_uint,
    ww_ctx_arg: *mut WwAcquireCtx,
    use_ww_ctx: bool,
) -> c_int {
    record(STAGE_ENTRY);
    let ww_ctx = if use_ww_ctx {
        ww_ctx_arg
    } else {
        ptr::null_mut()
    };
    let ww = lock.cast::<WwMutex>();
    let ip = core::intrinsics::return_address() as c_ulong;

    let mut wake_storage = MaybeUninit::<WakeQ>::uninit();
    let wake_q = wake_storage.as_mut_ptr();
    // SAFETY: `wake_q` is stable on this stack frame before publishing its
    // self-pointer, and no move occurs afterwards.
    unsafe { bindings::rust_helper_mutex_slowpath_wake_q_init(wake_q) };

    record(STAGE_SPIN_TRY);
    // SAFETY: The caller guarantees a valid lock and task context.
    let mut acquired = unsafe { trylock_common(lock, false) }.is_null();
    if !acquired {
        // SAFETY: Preemption is disabled by the Wave 7 public prelude and the
        // caller supplies valid lock/context contracts.
        acquired = unsafe { optimistic_spin(lock, ww_ctx, ptr::null_mut()) };
    }
    if acquired {
        // SAFETY: The caller guarantees that the acquired lock and trace
        // context remain live.
        unsafe { lock_acquired(lock) };
        if !ww_ctx.is_null() {
            // SAFETY: The lock is a wound/wait base and `ww_ctx` is live.
            unsafe { bindings::rust_ww_mutex_set_context_fastpath(ww, ww_ctx) };
        }
        // SAFETY: The caller owns the trace begun by the Wave 7 prelude.
        unsafe { contention_end(lock, 0) };
        record(STAGE_ACQUIRED);
        return complete(0);
    }

    let mut flags = 0;
    record(STAGE_WAIT_LOCK);
    // SAFETY: `lock` is valid and `flags` is writable stack storage.
    unsafe { bindings::rust_helper_mutex_slowpath_lock_wait_irqsave(lock, &mut flags) };

    // SAFETY: The wait lock serializes acquisition against release.
    if unsafe { trylock_common(lock, false) }.is_null() {
        if !ww_ctx.is_null() {
            // SAFETY: The caller holds wait_lock, and the wake queue and
            // acquire context are live.
            unsafe { bindings::rust_helper_mutex_slowpath_ww_check_waiters(lock, ww_ctx, wake_q) };
        }
        // SAFETY: The lock is acquired while wait_lock remains held.
        unsafe { finish_acquired(lock, ww, ww_ctx, true, flags, wake_q) };
        return complete(0);
    }

    // SAFETY: The contended slow path runs in valid current task context.
    let task = unsafe { current_task() };
    let mut waiter_storage = MaybeUninit::<Waiter>::zeroed();
    let waiter = waiter_storage.as_mut_ptr();
    // SAFETY: The wait lock is held; the debug helper initializes the waiter
    // or is compiled to its no-op equivalent.
    unsafe { bindings::rust_helper_mutex_slowpath_debug_lock_common(lock, waiter) };
    // SAFETY: The waiter is stable and writable while wait_lock is held.
    unsafe { (*waiter).task = task };
    if use_ww_ctx {
        // SAFETY: The waiter is stable and its context field is present.
        unsafe { (*waiter).ww_ctx = ww_ctx };
    }
    // SAFETY: The caller owns the lockdep acquisition recorded by the Wave 7
    // prelude.
    unsafe { lock_contended(lock, ip) };

    let mut ret;
    if !use_ww_ctx {
        // SAFETY: The wait lock is held and the waiter is stable.
        unsafe { publish_waiter(lock, waiter, ptr::null_mut(), task) };
        ret = 0;
    } else {
        let mut pos = ptr::null_mut();
        // SAFETY: The caller holds wait_lock and supplies live wound/wait,
        // wake-queue, and waiter objects.
        ret = unsafe {
            bindings::rust_helper_mutex_slowpath_ww_find_position(
                waiter, lock, ww_ctx, wake_q, &mut pos,
            )
        };
        if ret != 0 {
            // SAFETY: The waiter is initialized but was not linked or
            // published, and the wake queue and wait lock are live.
            unsafe { bindings::rust_helper_mutex_slowpath_warn_if_blocker(task) };
            // SAFETY: The lock remains live while wait_lock is held.
            unsafe { contention_end(lock, ret) };
            // SAFETY: The wait lock is held with the saved IRQ flags.
            unsafe { bindings::rust_helper_mutex_slowpath_unlock_wait_wake(lock, flags, wake_q) };
            // SAFETY: The helper clears the initialized stack waiter.
            unsafe { bindings::rust_helper_mutex_slowpath_debug_free_waiter(waiter) };
            // SAFETY: The error path releases the Wave 7 lockdep acquisition.
            unsafe { mutex_release(lock, ip) };
            return complete(ret);
        }
        // SAFETY: The wound/wait policy returned a valid position and the wait
        // lock remains held.
        unsafe { publish_waiter(lock, waiter, pos, task) };
        if !ww_ctx.is_null() {
            // SAFETY: The wound/wait context belongs to this task and the
            // waiter has now published the WAITERS flag under wait_lock.
            if unsafe { (*ww_ctx).is_wait_die } == 0 {
                // SAFETY: Wait_lock is held, publication is complete, and the
                // wake queue is initialized for any wounded owner.
                unsafe { bindings::rust_helper_mutex_slowpath_ww_wound(lock, ww_ctx, wake_q) };
            }
        }
    }
    record(STAGE_WAITER_PUBLISHED);

    // SAFETY: The wait lock is held and `blocked_lock` serializes publication
    // of the blocked-on relationship with scheduler state.
    unsafe { bindings::rust_helper_mutex_slowpath_lock_blocked(task) };
    // SAFETY: `blocked_lock` is held and the mutex is live.
    unsafe { bindings::rust_helper_mutex_slowpath_set_blocker(task, lock) };
    // SAFETY: The public caller supplied its task wait state and owns this
    // publication while wait_lock and blocked_lock are held.
    unsafe { bindings::rust_helper_mutex_slowpath_set_current_state(state) };

    if take_failure(lock, FAILURE_AFTER_WAITER) {
        // SAFETY: `blocked_lock` is held and the waiter publication is live.
        unsafe { bindings::rust_helper_mutex_slowpath_clear_blocker(task, lock) };
        // SAFETY: Release the paired blocked lock before rollback.
        unsafe { bindings::rust_helper_mutex_slowpath_unlock_blocked(task) };
        let ret = -(bindings::EINTR as c_int);
        // SAFETY: The waiter is published, both raw locks and the initialized
        // wake queue match the cleanup contract, and `blocked_lock` was
        // released just above.
        unsafe { cleanup_published_error(lock, waiter, task, flags, wake_q, ip, ret) };
        return complete(ret);
    }

    // SAFETY: `lock` remains live while both raw locks protect the waiter.
    unsafe { contention_begin(lock) };

    record(STAGE_WAIT_LOOP);
    let mut error = false;
    loop {
        // SAFETY: The wait lock remains held and the waiter was published.
        if unsafe { trylock_common(lock, false) }.is_null() {
            break;
        }

        // SAFETY: `blocked_lock` was acquired before entering this iteration.
        unsafe { bindings::rust_helper_mutex_slowpath_unlock_blocked(task) };

        // SAFETY: The caller holds wait_lock and queries only the current task.
        if unsafe { bindings::rust_helper_mutex_slowpath_signal_pending(state) } {
            ret = -(bindings::EINTR as c_int);
            error = true;
            break;
        }

        if !ww_ctx.is_null() {
            // SAFETY: The wait lock is held and the waiter, lock, and context
            // are live wound/wait objects.
            ret =
                unsafe { bindings::rust_helper_mutex_slowpath_ww_check_kill(lock, waiter, ww_ctx) };
            if ret != 0 {
                error = true;
                break;
            }
        }

        // SAFETY: The wait lock is held, the wake queue is initialized on this
        // stable frame, and this path is about to schedule.
        unsafe { bindings::rust_helper_mutex_slowpath_unlock_wait_wake(lock, flags, wake_q) };
        // SAFETY: Both raw locks are released and preemption remains disabled.
        unsafe { bindings::rust_helper_mutex_slowpath_schedule_preempt_disabled() };

        // SAFETY: The helper reads the wait-list head with data-race
        // annotation before reacquiring the wait lock.
        let first =
            unsafe { bindings::rust_helper_mutex_slowpath_read_first_waiter(lock) } == waiter;

        record(STAGE_RETRY);
        // SAFETY: The mutex remains live; reacquire in the original lock order.
        unsafe { bindings::rust_helper_mutex_slowpath_lock_wait_irqsave(lock, &mut flags) };
        // SAFETY: Acquire the task lock before republishing blocked state.
        unsafe { bindings::rust_helper_mutex_slowpath_lock_blocked(task) };
        // SAFETY: Both raw locks are held and the relationship is owned by the
        // current task.
        unsafe { bindings::rust_helper_mutex_slowpath_set_blocker(task, lock) };
        // SAFETY: Restore the requested wait state after wake delivery.
        unsafe { bindings::rust_helper_mutex_slowpath_set_current_state(state) };

        // SAFETY: The wait lock and blocked lock are held, and trylock_common
        // must observe a handoff when this waiter became first.
        if unsafe { trylock_common(lock, first) }.is_null() {
            break;
        }

        if first {
            record(STAGE_OPTIMISTIC);
            // SAFETY: Both raw locks are held and the relationship is live.
            unsafe { bindings::rust_helper_mutex_slowpath_clear_blocker(task, lock) };
            // SAFETY: Release the blocked lock before spinning.
            unsafe { bindings::rust_helper_mutex_slowpath_unlock_blocked(task) };
            // SAFETY: Release the wait lock before spinning; its IRQ state is
            // restored from the saved flags.
            unsafe { bindings::rust_helper_mutex_slowpath_unlock_wait_irqrestore(lock, flags) };

            // SAFETY: Preemption remains disabled and the waiter is stable on
            // this stack while the public prelude owns preemption control.
            unsafe { bindings::rust_mutex_contention_begin_spin(lock) };
            // SAFETY: Both raw locks were released and the waiter remains the
            // first waiter eligible to spin.
            let opt_acquired = unsafe { optimistic_spin(lock, ww_ctx, waiter) };

            // SAFETY: The mutex and task are live; reacquire the original lock
            // order before testing the result.
            unsafe { bindings::rust_helper_mutex_slowpath_lock_wait_irqsave(lock, &mut flags) };
            // SAFETY: Reacquire the blocked lock before publication.
            unsafe { bindings::rust_helper_mutex_slowpath_lock_blocked(task) };
            // SAFETY: The waiter remains published and owned by this task.
            unsafe { bindings::rust_helper_mutex_slowpath_set_blocker(task, lock) };
            // SAFETY: Restore the waiter state after the optimistic attempt.
            unsafe { bindings::rust_helper_mutex_slowpath_set_current_state(state) };

            if opt_acquired {
                break;
            }

            // SAFETY: The lock and waiter remain live under both raw locks.
            unsafe { contention_begin(lock) };
        }
    }

    if error {
        // SAFETY: Wait_lock remains held, the waiter is published, the wake
        // queue is initialized, and the signal or wound/wait path released
        // `blocked_lock` before selecting this error exit.
        unsafe { cleanup_published_error(lock, waiter, task, flags, wake_q, ip, ret) };
        return complete(ret);
    }

    // SAFETY: Acquisition exits with both raw locks held and the blocked-on
    // relationship still published.
    unsafe { bindings::rust_helper_mutex_slowpath_clear_blocker(task, lock) };
    // SAFETY: Return the task to the running state before releasing the lock.
    unsafe { bindings::rust_helper_mutex_slowpath_set_current_state_running() };
    // SAFETY: Release the paired blocked lock.
    unsafe { bindings::rust_helper_mutex_slowpath_unlock_blocked(task) };

    if !ww_ctx.is_null() {
        // SAFETY: The wait lock is held, so the wound/wait context and list
        // head are stable.
        let is_wait_die = unsafe { (*ww_ctx).is_wait_die } != 0;
        // SAFETY: The wait lock serializes the list head.
        let first_waiter = unsafe { (*lock).first_waiter } == waiter;
        if !is_wait_die && !first_waiter {
            // SAFETY: The wait lock is held and the context and wake queue are
            // live.
            unsafe { bindings::rust_helper_mutex_slowpath_ww_check_waiters(lock, ww_ctx, wake_q) };
        }
    }

    // SAFETY: The wait lock is held and the published stack waiter is live.
    unsafe { remove_waiter(lock, waiter, task) };
    // SAFETY: Removal has detached the waiter from all lists.
    unsafe { bindings::rust_helper_mutex_slowpath_debug_free_waiter(waiter) };
    // SAFETY: The lock is owned and wait_lock is still held.
    unsafe { finish_acquired(lock, ww, ww_ctx, true, flags, wake_q) };
    complete(0)
}

/// Runs the complete slow unlock, handoff, wakeup, and reference-release path.
///
/// # Safety
///
/// `lock` must be valid and owned by the current task. The caller must permit
/// the normal mutex-unlock context; preemption is disabled by this function.
#[export]
#[link_section = ".sched.text"]
unsafe extern "C" fn rust_mutex_unlock_slow(lock: *mut Mutex) {
    record(STAGE_UNLOCK_ENTRY);
    let ip = core::intrinsics::return_address() as c_ulong;
    // SAFETY: The caller guarantees that the current task owns the mutex.
    unsafe { mutex_release(lock, ip) };

    record(STAGE_UNLOCK_PREPARE);
    // SAFETY: The Wave 7 helper disables preemption through the paired enable
    // below and preserves the normal mutex-unlock context.
    unsafe { bindings::rust_mutex_preempt_disable() };
    let mut owner = 0;
    // SAFETY: `lock` is valid, `owner` is writable, and preemption is disabled.
    if unsafe { bindings::rust_mutex_unlock_prepare(lock, &mut owner) } {
        // SAFETY: This pairs with `rust_mutex_preempt_disable` above.
        unsafe { bindings::rust_mutex_preempt_enable() };
        record(STAGE_COMPLETE);
        return;
    }

    // SAFETY: The slow unlock path runs in valid current task context.
    let task = unsafe { current_task() };
    let mut flags = 0;
    // SAFETY: The lock is valid and `flags` is writable stack storage.
    unsafe { bindings::rust_helper_mutex_slowpath_lock_wait_irqsave(lock, &mut flags) };
    // SAFETY: Acquire the current task's blocked lock before inspecting donor
    // or wait-list state.
    unsafe { bindings::rust_helper_mutex_slowpath_lock_blocked(task) };
    // SAFETY: The caller owns `lock`, and wait_lock plus blocked_lock are held.
    unsafe { bindings::rust_helper_mutex_slowpath_debug_unlock(lock) };

    let mut next = ptr::null_mut();
    // SAFETY: Scheduler initialization has completed and preemption is off.
    if unsafe { sched_proxy_exec() } {
        // SAFETY: `blocked_lock` is held and the field is stable.
        let donor = unsafe { (*task).blocked_donor };
        if !donor.is_null() {
            record(STAGE_UNLOCK_DONOR);
            // SAFETY: The current blocked lock is held and nested acquisition
            // preserves the original donor lock order.
            unsafe { bindings::rust_helper_mutex_slowpath_lock_blocked_nested(donor) };
            // SAFETY: Donor's blocked lock is held and serializes its blocker.
            let next_lock = unsafe { bindings::rust_helper_mutex_slowpath_get_blocker(donor) };
            if next_lock == lock {
                // SAFETY: The donor task is live while wait_lock is held.
                next = unsafe { bindings::rust_helper_mutex_slowpath_get_task(donor) };
                // SAFETY: The donor blocked lock is held and the relationship
                // is the same mutex released here.
                unsafe { bindings::rust_helper_mutex_slowpath_clear_blocker(next, lock) };
                // SAFETY: The current blocked lock is held and clearing the
                // selected donor transfers responsibility here.
                unsafe { (*task).blocked_donor = ptr::null_mut() };
            }
            // SAFETY: Release the donor blocked lock paired with acquisition.
            unsafe { bindings::rust_helper_mutex_slowpath_unlock_blocked(donor) };
        }
    }

    // SAFETY: Wait_lock is held and serializes the list head.
    let waiter = unsafe { (*lock).first_waiter };
    if next.is_null() && !waiter.is_null() {
        record(STAGE_UNLOCK_WAITER);
        // SAFETY: Wait_lock is held and the first waiter remains live until
        // its blocked relationship is cleared.
        next = unsafe { bindings::rust_helper_mutex_slowpath_get_task((*waiter).task) };
        // SAFETY: The new waiter task cannot belong to current here, and its
        // blocked lock is acquired in the original nested order.
        unsafe { bindings::rust_helper_mutex_slowpath_lock_blocked_nested(next) };
        // SAFETY: Wait_lock and the new waiter's blocked lock are held.
        unsafe { bindings::rust_helper_mutex_slowpath_debug_wake_waiter(lock, waiter) };
        // SAFETY: The waiter's blocked lock is held and the relationship is
        // the mutex being released.
        unsafe { bindings::rust_helper_mutex_slowpath_clear_blocker(next, lock) };
        // SAFETY: Release the waiter blocked lock paired with acquisition.
        unsafe { bindings::rust_helper_mutex_slowpath_unlock_blocked(next) };
    }

    if !waiter.is_null() {
        // SAFETY: Tracepoint enablement is a process-wide read-only condition.
        if unsafe { bindings::rust_helper_mutex_slowpath_contended_release_enabled() } {
            // SAFETY: Wait_lock is held and the waiter belongs to this lock.
            unsafe { bindings::rust_helper_mutex_slowpath_contended_release(lock) };
        }
    }

    let handed_off = owner & FLAG_HANDOFF != 0;
    // SAFETY: The Wave 7 helper checks the prepared owner flag and performs
    // the direct handoff when requested; `next` is null or referenced here.
    unsafe { bindings::rust_mutex_handoff_if_requested(lock, owner, next) };
    if handed_off {
        record(STAGE_UNLOCK_HANDOFF);
    }

    // SAFETY: Release the current blocked lock before the wait lock.
    unsafe { bindings::rust_helper_mutex_slowpath_unlock_blocked(task) };
    // SAFETY: Release wait_lock and restore its saved IRQ state.
    unsafe { bindings::rust_helper_mutex_slowpath_unlock_wait_irqrestore(lock, flags) };

    if !next.is_null() {
        record(STAGE_UNLOCK_WAKE);
        // SAFETY: The acquired task reference keeps `next` live through wake.
        unsafe { bindings::rust_helper_mutex_slowpath_wake_process(next) };
        // SAFETY: This consumes the reference acquired by the donor or waiter
        // selection above after wake has finished using it.
        unsafe { bindings::rust_helper_mutex_slowpath_put_task(next) };
    }

    // SAFETY: This pairs with `rust_mutex_preempt_disable` above after all
    // wake and task-reference work has completed.
    unsafe { bindings::rust_mutex_preempt_enable() };
    record(STAGE_COMPLETE);
}

#[cfg(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets all native slow-path stage and failure counters.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to these controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_mutex_slowpath_state_test_reset() {
        for counter in &STAGE_COUNTS {
            counter.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
        FAILURE_TARGET.store(0, Ordering::Relaxed);
    }

    /// Reads one native slow-path transition stage count.
    ///
    /// # Safety
    ///
    /// `stage` is bounds-checked before use.
    #[export]
    pub(crate) unsafe extern "C" fn rust_mutex_slowpath_state_test_count(stage: u32) -> u32 {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |counter| counter.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed native slow-path failures.
    ///
    /// # Safety
    ///
    /// This function has no pointer arguments.
    #[export]
    pub(crate) unsafe extern "C" fn rust_mutex_slowpath_state_test_failure_count() -> u32 {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native slow-path failure point.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to these controls.
    #[export]
    pub(crate) unsafe extern "C" fn rust_mutex_slowpath_state_test_fail_next(
        lock: *mut Mutex,
        failure: u32,
    ) {
        FAILURE_TARGET.store(lock as usize, Ordering::Relaxed);
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
