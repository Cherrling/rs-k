// SPDX-License-Identifier: GPL-2.0-only

//! Native workqueue rescuer creation, mayday, and release state.
//!
//! Rust directly defines rescuer initialization, mayday delivery and pool
//! scanning, work selection, kthread progression, affinity rebind, and final
//! release. C retains workqueue layouts, locks, lists, worker attachment,
//! kthread and timer ABI, work execution primitives, allocation, and complete
//! fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_void};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
use core::ptr;
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type PoolWorkqueue = bindings::pool_workqueue;
type Timer = bindings::timer_list;
type Workqueue = bindings::workqueue_struct;
type Worker = bindings::worker;
type WorkerPool = bindings::worker_pool;

const TASK_IDLE: c_uint = bindings::TASK_IDLE;
const TASK_RUNNING: c_uint = bindings::TASK_RUNNING;
const NUMA_NO_NODE: c_int = bindings::NUMA_NO_NODE;
const ID_BUF_SIZE: usize = 64;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 7;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Entry {
    Init = 1,
    Release = 2,
    Rebind = 3,
    Mayday = 4,
    Timer = 5,
    Assign = 6,
    Thread = 7,
}

#[cfg_attr(not(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST), allow(dead_code))]
#[derive(Clone, Copy)]
enum Target {
    Wq(*mut Workqueue),
    Pool(*mut WorkerPool),
}

#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(not(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST), allow(dead_code))]
#[inline]
fn test_active(target: Target) -> bool {
    #[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
    {
        match target {
            Target::Wq(wq) => {
                // SAFETY: The caller supplies the live workqueue used by the
                // currently serialized KUnit transition.
                unsafe { bindings::workqueue_rescuer_state_test_active(wq, ptr::null_mut()) }
            }
            Target::Pool(pool) => {
                // SAFETY: The caller supplies the live synthetic or workqueue
                // pool used by the currently serialized KUnit transition.
                unsafe { bindings::workqueue_rescuer_state_test_active(ptr::null_mut(), pool) }
            }
        }
    }

    #[cfg(not(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST))]
    {
        let _ = target;
        false
    }
}

#[inline]
fn record(entry: Entry, stage: u32, target: Target) {
    #[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
    if test_active(target) {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST))]
    let _ = (entry, stage, target);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, target: Target) -> bool {
    #[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
    {
        if test_active(target)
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

    #[cfg(not(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage, target);
        false
    }
}

#[inline]
fn check_entry(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_ENTRY, target);
    fail_point(entry, STAGE_ENTRY, target)
}

#[inline]
fn check_progress(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_PROGRESS, target);
    fail_point(entry, STAGE_PROGRESS, target)
}

#[inline]
fn rollback(entry: Entry, target: Target) {
    record(entry, STAGE_ROLLBACK, target);
}

#[inline]
fn complete(entry: Entry, target: Target) {
    record(entry, STAGE_COMPLETE, target);
}

/// Parks a failed test-injected rescuer until final release stops it.
///
/// # Safety
///
/// The caller must be the rescuer kthread and must have cleared any optional
/// worker identity before parking.
unsafe fn park_failed_rescuer() {
    loop {
        // SAFETY: The rescuer owns its kthread task state.
        let should_stop = unsafe { bindings::kthread_should_stop() };
        if should_stop {
            // SAFETY: The kthread leaves the wait loop in the running state.
            unsafe {
                bindings::rust_helper_workqueue_rescuer_set_current_state(TASK_RUNNING);
            }
            return;
        }

        // SAFETY: The rescuer sleeps until final kthread_stop() wakes it.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_set_current_state(TASK_IDLE);
            bindings::schedule();
        }
    }
}

/// Defines the native rescuer-initialization state machine.
///
/// # Safety
///
/// The caller must hold `wq_pool_mutex` and supply a live workqueue. Worker
/// subsystem startup must be complete when the workqueue was allocated.
#[export]
unsafe extern "C" fn init_rescuer(wq: *mut Workqueue) -> c_int {
    let target = Target::Wq(wq);

    if check_entry(Entry::Init, target) {
        rollback(Entry::Init, target);
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The caller must hold wq_pool_mutex.
    unsafe { bindings::rust_helper_workqueue_rescuer_assert_pool_mutex() };

    let mem_reclaim = // SAFETY: wq is live under wq_pool_mutex.
        unsafe { bindings::rust_helper_workqueue_rescuer_wq_mem_reclaim(wq) };
    if !mem_reclaim {
        complete(Entry::Init, target);
        return 0;
    }

    let rescuer = // SAFETY: The allocation helper returns zeroed worker storage.
        unsafe { bindings::rust_helper_workqueue_rescuer_alloc_worker(NUMA_NO_NODE) };
    if rescuer.is_null() {
        // SAFETY: The live workqueue name is valid for retained diagnostics.
        unsafe { bindings::rust_helper_workqueue_rescuer_log_alloc_failed(wq) };
        rollback(Entry::Init, target);
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The newly allocated worker is private and wq remains live.
    unsafe { bindings::rust_helper_workqueue_rescuer_set_rescue_wq(rescuer, wq) };

    let mut id_buf = MaybeUninit::<[u8; ID_BUF_SIZE]>::uninit();
    // SAFETY: The buffer is private storage sized above retained WORKER_ID_LEN.
    unsafe {
        bindings::rust_helper_workqueue_rescuer_format_id(
            rescuer,
            id_buf.as_mut_ptr().cast::<u8>(),
            ID_BUF_SIZE,
        );
    }

    let task = // SAFETY: The worker owns the callback data and buffer is NUL terminated.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_create_task(
                rescuer,
                Some(rescuer_thread),
                id_buf.as_ptr().cast::<u8>(),
            )
        };

    let task_is_err = // SAFETY: The retained creation primitive returns a task or ERR_PTR.
        unsafe { bindings::IS_ERR(task.cast()) };
    if task_is_err {
        let error = // SAFETY: IS_ERR() accepted the encoded error pointer.
            unsafe { bindings::PTR_ERR(task.cast()) as c_int };
        // SAFETY: The failed task pointer is only used for formatting diagnostics.
        unsafe { bindings::rust_helper_workqueue_rescuer_log_task_failed(wq, task) };
        // SAFETY: The worker was never published and owns no external references.
        unsafe { bindings::kfree(rescuer.cast()) };
        rollback(Entry::Init, target);
        return error;
    }

    if check_progress(Entry::Init, target) {
        // SAFETY: The unstarted kthread is still owned by this failed creation.
        unsafe {
            bindings::kthread_stop(task);
            bindings::kfree(rescuer.cast());
        }
        rollback(Entry::Init, target);
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The created task is live and belongs to the private worker.
    unsafe {
        bindings::rust_helper_workqueue_rescuer_set_task(rescuer, task);
        bindings::rust_helper_workqueue_rescuer_publish(wq, rescuer);
    }

    let unbound_mask = // SAFETY: The global unbound mask is initialized before rescuer creation.
        unsafe { bindings::rust_helper_workqueue_rescuer_unbound_mask() };
    let active_mask = // SAFETY: The architecture active mask remains valid.
        unsafe { bindings::rust_helper_workqueue_rescuer_active_mask() };
    let initial_mask = if
    // SAFETY: Both masks remain live for the intersection query.
    unsafe {
        bindings::rust_helper_workqueue_rescuer_mask_intersects(unbound_mask, active_mask)
    } {
        unbound_mask
    } else {
        // SAFETY: The architecture possible mask remains valid.
        unsafe { bindings::rust_helper_workqueue_rescuer_possible_mask() }
    };

    // SAFETY: The task and selected mask are live and publish detached affinity.
    unsafe {
        bindings::rust_helper_workqueue_rescuer_bind_task(task, initial_mask);
    }
    // SAFETY: The new kthread is waiting to be started and task is live.
    unsafe {
        bindings::wake_up_process(task);
    }

    complete(Entry::Init, target);
    0
}

/// Defines native final rescuer stop and release.
///
/// # Safety
///
/// `wq` must be live, drained, and no longer usable by other callers when this
/// release path runs. The caller must serialize release with workqueue
/// destruction.
#[export]
unsafe extern "C" fn release_rescuer(wq: *mut Workqueue) {
    let target = Target::Wq(wq);

    if check_entry(Entry::Release, target) {
        rollback(Entry::Release, target);
        return;
    }

    let rescuer = // SAFETY: wq remains live for the serialized release decision.
        unsafe { bindings::rust_helper_workqueue_rescuer_wq_rescuer(wq) };
    if rescuer.is_null() {
        complete(Entry::Release, target);
        return;
    }

    if check_progress(Entry::Release, target) {
        rollback(Entry::Release, target);
        return;
    }

    let task = // SAFETY: A published rescuer always owns its kthread task.
        unsafe { bindings::rust_helper_workqueue_rescuer_worker_task(rescuer) };
    // SAFETY: kthread_stop waits until the rescuer drains maydays and exits.
    unsafe { bindings::kthread_stop(task) };
    // SAFETY: No caller can access the unrescued worker after its kthread exits.
    unsafe { bindings::kfree(rescuer.cast()) };
    // SAFETY: Clears the final published rescuer only after task and worker release.
    unsafe { bindings::rust_helper_workqueue_rescuer_publish(wq, core::ptr::null_mut()) };

    complete(Entry::Release, target);
}

/// Defines native detached-rescuer affinity refresh.
///
/// # Safety
///
/// The caller must hold `wq_pool_mutex` and `wq_pool_attach_mutex`, and `wq`
/// must remain live for the serialized housekeeping update.
#[export]
unsafe extern "C" fn rescuer_rebind(wq: *mut Workqueue) {
    let target = Target::Wq(wq);

    if check_entry(Entry::Rebind, target) {
        rollback(Entry::Rebind, target);
        return;
    }

    let rescuer = // SAFETY: wq is live under wq_pool_mutex.
        unsafe { bindings::rust_helper_workqueue_rescuer_wq_rescuer(wq) };
    if rescuer.is_null() {
        complete(Entry::Rebind, target);
        return;
    }

    let pool = // SAFETY: The attach mutex stabilizes the detached pool pointer.
        unsafe { bindings::rust_helper_workqueue_rescuer_worker_pool(rescuer) };
    if !pool.is_null() {
        complete(Entry::Rebind, target);
        return;
    }

    if check_progress(Entry::Rebind, target) {
        rollback(Entry::Rebind, target);
        return;
    }

    // SAFETY: The caller holds wq_pool_attach_mutex and rescuer is detached.
    unsafe { bindings::rust_helper_workqueue_rescuer_unbind(rescuer) };
    complete(Entry::Rebind, target);
}

/// Defines native mayday enqueue and wake policy.
///
/// # Safety
///
/// The caller must hold `wq_mayday_lock` and `pwq->pool->lock`, and `pwq` must
/// remain live while its workqueue is inspected.
#[export]
unsafe extern "C" fn send_mayday(pwq: *mut PoolWorkqueue) {
    let wq = // SAFETY: The caller supplies a live attached pool-workqueue.
        unsafe { bindings::rust_helper_workqueue_rescuer_pwq_wq(pwq) };
    let target = Target::Wq(wq);

    if check_entry(Entry::Mayday, target) {
        rollback(Entry::Mayday, target);
        return;
    }

    // SAFETY: The caller holds wq_mayday_lock as required by the entry contract.
    unsafe { bindings::rust_helper_workqueue_rescuer_mayday_assert_locked() };

    let rescuer = // SAFETY: wq_mayday_lock stabilizes the published rescuer.
        unsafe { bindings::rust_helper_workqueue_rescuer_wq_rescuer(wq) };
    if rescuer.is_null() {
        complete(Entry::Mayday, target);
        return;
    }

    if check_progress(Entry::Mayday, target) {
        rollback(Entry::Mayday, target);
        return;
    }

    let mayday_empty = // SAFETY: The caller holds wq_mayday_lock.
        unsafe { bindings::rust_helper_workqueue_rescuer_pwq_mayday_empty(pwq) };
    if mayday_empty {
        // SAFETY: The caller holds the pool lock and wq_mayday_lock.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_pwq_mayday_get_ref(pwq);
            bindings::rust_helper_workqueue_rescuer_pwq_mayday_enqueue(pwq);
        }
        let task = // SAFETY: The published rescuer owns a live kthread task.
            unsafe { bindings::rust_helper_workqueue_rescuer_worker_task(rescuer) };
        // SAFETY: The queued reference keeps the rescuer work target valid.
        unsafe {
            bindings::wake_up_process(task);
            bindings::rust_helper_workqueue_rescuer_record_mayday(pwq);
        }
    }

    complete(Entry::Mayday, target);
}

/// Defines native mayday timer scanning and rearm state.
///
/// # Safety
///
/// `t` must be the initialized `mayday_timer` embedded in a live worker pool.
#[export]
unsafe extern "C" fn pool_mayday_timeout(t: *mut Timer) {
    let pool = // SAFETY: The timer is embedded in its live worker pool.
        unsafe { bindings::rust_helper_workqueue_rescuer_pool_from_timer(t) };
    let target = Target::Pool(pool);

    if check_entry(Entry::Timer, target) {
        rollback(Entry::Timer, target);
        return;
    }

    // SAFETY: The callback owns the pool timer and takes the established locks.
    unsafe {
        bindings::rust_helper_workqueue_rescuer_pool_lock_irq(pool);
        bindings::rust_helper_workqueue_rescuer_mayday_lock();
    }

    if check_progress(Entry::Timer, target) {
        // SAFETY: Both locks acquired above remain held on this rollback path.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_mayday_unlock();
            bindings::rust_helper_workqueue_rescuer_pool_unlock_irq(pool);
        }
        rollback(Entry::Timer, target);
        return;
    }

    let need_worker = // SAFETY: pool->lock and the protected work list are held.
        unsafe { bindings::rust_helper_workqueue_rescuer_need_create_worker(pool) };
    if need_worker {
        let mut work = // SAFETY: The protected pool work list is inspected under its lock.
            unsafe { bindings::rust_helper_workqueue_rescuer_pool_first_work(pool) };
        while !work.is_null() {
            let pwq = // SAFETY: A real pool work item always encodes its live PWQ.
                unsafe { bindings::rust_helper_workqueue_rescuer_work_pwq(work) };
            // SAFETY: The caller holds pool->lock and wq_mayday_lock.
            unsafe { send_mayday(pwq) };
            work = // SAFETY: The list remains locked and work is a real list member.
                unsafe { bindings::rust_helper_workqueue_rescuer_pool_next_work(pool, work) };
            let at_end = // SAFETY: The sentinel is compared by address without dereferencing.
                unsafe {
                    bindings::rust_helper_workqueue_rescuer_work_at_end(
                        pool,
                        work.cast_const(),
                    )
                };
            if at_end {
                break;
            }
        }
    }

    // SAFETY: Both locks remain held and are released in reverse order.
    unsafe {
        bindings::rust_helper_workqueue_rescuer_mayday_unlock();
        bindings::rust_helper_workqueue_rescuer_pool_unlock_irq(pool);
        bindings::rust_helper_workqueue_rescuer_rearm_timer(pool);
    }

    complete(Entry::Timer, target);
}

/// Defines native rescue work selection, cursor advancement, and statistics.
///
/// # Safety
///
/// The caller must hold `pwq->pool->lock`, and the rescuer must be attached to
/// that pool. `pwq` must remain live while the caller owns a mayday reference.
#[export]
unsafe extern "C" fn assign_rescuer_work(pwq: *mut PoolWorkqueue, rescuer: *mut Worker) -> bool {
    let wq = // SAFETY: pwq is live and owned by a pool-workqueue reference.
        unsafe { bindings::rust_helper_workqueue_rescuer_pwq_wq(pwq) };
    let target = Target::Wq(wq);

    if check_entry(Entry::Assign, target) {
        rollback(Entry::Assign, target);
        return false;
    }
    if check_progress(Entry::Assign, target) {
        rollback(Entry::Assign, target);
        return false;
    }

    let pool = // SAFETY: pwq->pool is stable while pwq is referenced.
        unsafe { bindings::rust_helper_workqueue_rescuer_pwq_pool(pwq) };
    let nr_active = // SAFETY: The caller holds pool->lock.
        unsafe { bindings::rust_helper_workqueue_rescuer_pwq_nr_active(pwq) };
    if nr_active == 0 {
        complete(Entry::Assign, target);
        return false;
    }

    let need_worker = // SAFETY: The caller holds pool->lock.
        unsafe { bindings::rust_helper_workqueue_rescuer_need_create_worker(pool) };
    if !need_worker {
        let manager_active = // SAFETY: The caller holds pool->lock.
            unsafe { bindings::rust_helper_workqueue_rescuer_manager_active(pool) };
        let maydays_empty = // SAFETY: The caller holds wq_mayday_lock through send_mayday.
            unsafe { bindings::rust_helper_workqueue_rescuer_wq_maydays_empty(wq) };
        if !manager_active || !maydays_empty {
            complete(Entry::Assign, target);
            return false;
        }
    }

    let cursor_empty = // SAFETY: The caller holds pool->lock.
        unsafe { bindings::rust_helper_workqueue_rescuer_pwq_cursor_empty(pwq) };
    let mut work = if cursor_empty {
        // SAFETY: The protected work list is read under pool->lock.
        unsafe { bindings::rust_helper_workqueue_rescuer_pool_first_work(pool) }
    } else {
        // SAFETY: A nonempty cursor is linked into the protected pool work list.
        unsafe { bindings::rust_helper_workqueue_rescuer_pwq_cursor_next(pwq, pool) }
    };

    while !work.is_null() {
        let at_end = // SAFETY: The sentinel comparison does not dereference the cursor.
            unsafe {
                bindings::rust_helper_workqueue_rescuer_work_at_end(
                    pool,
                    work.cast_const(),
                )
            };
        if at_end {
            break;
        }

        let mut next = // SAFETY: Safe traversal starts at a live list member.
            unsafe { bindings::rust_helper_workqueue_rescuer_pool_next_work(pool, work) };
        let work_pwq = // SAFETY: A queued work item encodes its owning PWQ.
            unsafe { bindings::rust_helper_workqueue_rescuer_work_pwq(work) };

        if work_pwq == pwq {
            let assigned = // SAFETY: The caller holds pool->lock and supplies the linked cursor.
                unsafe {
                    bindings::rust_helper_workqueue_rescuer_assign_work(
                        work,
                        rescuer,
                        &mut next,
                    )
                };
            if assigned {
                // SAFETY: The assigned work and its rescuer reference are live.
                unsafe {
                    bindings::rust_helper_workqueue_rescuer_record_rescued(pwq);
                    bindings::rust_helper_workqueue_rescuer_pwq_cursor_move(pwq, next);
                }
                complete(Entry::Assign, target);
                return true;
            }
        }

        work = next;
    }

    complete(Entry::Assign, target);
    false
}

/// Defines the native rescuer kthread lifecycle.
///
/// # Safety
///
/// `__rescuer` must point to the live worker passed to the retained kthread
/// creation primitive. The worker must be published before the task starts.
#[export]
unsafe extern "C" fn rescuer_thread(__rescuer: *mut c_void) -> c_int {
    let rescuer = __rescuer.cast::<Worker>();
    let wq = // SAFETY: Rescuer creation set rescue_wq before starting the task.
        unsafe { bindings::rust_helper_workqueue_rescuer_worker_rescue_wq(rescuer) };
    let target = Target::Wq(wq);

    if check_entry(Entry::Thread, target) {
        rollback(Entry::Thread, target);
        // SAFETY: The rescuer owns its kthread and remains stoppable until release.
        unsafe { park_failed_rescuer() };
        return -(bindings::EIO as c_int);
    }

    // SAFETY: The kthread owns the scheduler transition and worker identity.
    unsafe {
        bindings::rust_helper_workqueue_rescuer_set_nice();
        bindings::rust_helper_workqueue_rescuer_set_pf_worker(true);
    }

    if check_progress(Entry::Thread, target) {
        // SAFETY: The kthread identity must be cleared before a failed return.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_set_pf_worker(false);
        }
        rollback(Entry::Thread, target);
        // SAFETY: The rescuer identity was cleared and the kthread remains stoppable.
        unsafe { park_failed_rescuer() };
        return -(bindings::EIO as c_int);
    }

    loop {
        // SAFETY: The rescuer is a kthread that owns its task state.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_set_current_state(TASK_IDLE);
        }
        let should_stop = // SAFETY: This is the retained kthread stop query for self.
            unsafe { bindings::kthread_should_stop() };

        // SAFETY: The rescuer owns the mayday drain loop while interrupts are disabled.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_mayday_lock_irq();
        }

        while !// SAFETY: wq_mayday_lock protects the mayday list.
            unsafe { bindings::rust_helper_workqueue_rescuer_wq_maydays_empty(wq) }
        {
            let pwq = // SAFETY: The nonempty mayday list is read under wq_mayday_lock.
                unsafe { bindings::rust_helper_workqueue_rescuer_first_mayday(wq) };
            let pool = // SAFETY: A queued PWQ has a stable owning worker pool.
                unsafe { bindings::rust_helper_workqueue_rescuer_pwq_pool(pwq) };
            let mut count = 0_u32;

            // SAFETY: The rescuer is active and enters the pool for one mayday turn.
            unsafe {
                bindings::rust_helper_workqueue_rescuer_set_current_state(TASK_RUNNING);
                bindings::rust_helper_workqueue_rescuer_pwq_mayday_dequeue(pwq);
                bindings::rust_helper_workqueue_rescuer_mayday_unlock_irq();
                bindings::rust_helper_workqueue_rescuer_attach(rescuer, pool);
                bindings::rust_helper_workqueue_rescuer_pool_lock_irq(pool);
                bindings::rust_helper_workqueue_rescuer_warn_scheduled(rescuer);
            }

            while
            // SAFETY: The rescuer holds pool->lock and owns the mayday reference.
            unsafe { assign_rescuer_work(pwq, rescuer) } {
                // SAFETY: Assigned work runs on the attached rescuer with pool->lock held.
                unsafe {
                    bindings::rust_helper_workqueue_rescuer_process_scheduled(rescuer);
                }
                count = count.wrapping_add(1);

                let batch_limit = // SAFETY: The batch limit is a retained invariant.
                    unsafe { bindings::rust_helper_workqueue_rescuer_batch_limit() };
                let maydays_empty =
                    // SAFETY: The caller holds pool->lock for this policy check.
                    unsafe { bindings::rust_helper_workqueue_rescuer_wq_maydays_empty(wq) };
                let nr_active = // SAFETY: The caller holds pool->lock.
                    unsafe { bindings::rust_helper_workqueue_rescuer_pwq_nr_active(pwq) };
                let need_worker = // SAFETY: The caller holds pool->lock.
                    unsafe { bindings::rust_helper_workqueue_rescuer_need_create_worker(pool) };
                if count > batch_limit && !maydays_empty && nr_active != 0 && need_worker {
                    // SAFETY: pool->lock remains held; mayday lock is taken before requeue.
                    unsafe {
                        bindings::rust_helper_workqueue_rescuer_mayday_lock();
                        send_mayday(pwq);
                        bindings::rust_helper_workqueue_rescuer_mayday_unlock();
                    }
                    break;
                }
            }

            let cursor_empty = // SAFETY: The caller holds pool->lock.
                unsafe { bindings::rust_helper_workqueue_rescuer_pwq_cursor_empty(pwq) };
            let mayday_empty = // SAFETY: A requeue has released and reacquired mayday ownership.
                unsafe { bindings::rust_helper_workqueue_rescuer_pwq_mayday_empty(pwq) };
            if !cursor_empty && mayday_empty {
                // SAFETY: The cursor belongs to this pool and no rescuer watches it.
                unsafe {
                    bindings::rust_helper_workqueue_rescuer_pwq_cursor_clear(pwq);
                }
            }

            // SAFETY: The rescuer is leaving the pool and releases every held resource.
            unsafe {
                bindings::rust_helper_workqueue_rescuer_kick_pool(pool);
                bindings::rust_helper_workqueue_rescuer_pool_unlock_irq(pool);
                bindings::rust_helper_workqueue_rescuer_detach(rescuer);
                bindings::rust_helper_workqueue_rescuer_put_pwq(pwq);
                bindings::rust_helper_workqueue_rescuer_mayday_lock_irq();
            }
        }

        // SAFETY: The drain loop leaves wq_mayday_lock held.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_mayday_unlock_irq();
        }

        if should_stop {
            // SAFETY: The rescuer has drained maydays and clears both self-owned flags.
            unsafe {
                bindings::rust_helper_workqueue_rescuer_set_current_state(TASK_RUNNING);
                bindings::rust_helper_workqueue_rescuer_set_pf_worker(false);
            }
            complete(Entry::Thread, target);
            return 0;
        }

        // SAFETY: The retained diagnostic checks the rescuer's permanent running mask.
        unsafe {
            bindings::rust_helper_workqueue_rescuer_warn_running(rescuer);
        }
        // SAFETY: The rescuer is idle with no held locks and yields until next wakeup.
        unsafe {
            bindings::schedule();
        }
    }
}

/// Resets native rescuer state-test counters and failure selection.
///
/// # Safety
///
/// The test runner must call this before selecting a failure.
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_rescuer_state_test_reset() {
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
/// The test runner must call this before invoking the selected entry for its
/// reserved test target.
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_rescuer_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

/// Selects one entry and stage for an injected failure.
///
/// # Safety
///
/// The test runner must supply documented entry and stage values.
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_rescuer_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

/// Returns the number of injected failures observed since reset.
///
/// # Safety
///
/// The test runner must serialize test transitions.
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_rescuer_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry-stage counter.
///
/// # Safety
///
/// Entry and stage arguments must use documented enum values.
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_rescuer_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

/// Checks that no injected failure remains pending.
///
/// # Safety
///
/// The test runner must serialize reads and injections.
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_rescuer_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

/// Checks that every native production entry recorded one completion.
///
/// # Safety
///
/// The test runner must invoke every entry for its reserved test target after
/// the last reset.
#[cfg(CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_rescuer_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
