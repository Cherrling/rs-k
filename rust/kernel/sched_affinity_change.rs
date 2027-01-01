// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler affinity-change producer state.
//!
//! Rust directly defines the CPU-affinity admission, mask publication, pending
//! request, completion, rollback, and lock-release entries. The frozen Wave 7
//! migration consumer remains responsible for interpreting the installed
//! pending request and executing its CPU-stopper move or wake action.

use crate::bindings;
use crate::ffi::c_int;
use core::mem::MaybeUninit;
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type AffinityContext = bindings::affinity_context;
type ContextState = bindings::rust_sched_affinity_context_state;
type MaskSources = bindings::rust_sched_affinity_mask_sources;
type Pending = bindings::rust_sched_affinity_pending;
type Rq = bindings::rq;
type RqFlags = bindings::rust_sched_affinity_rq_flags;
type Snapshot = bindings::rust_sched_affinity_snapshot;
type Task = bindings::task_struct;
type TaskState = bindings::rust_sched_affinity_task_state;

const SCA_CHECK: u32 = bindings::RUST_SCHED_AFFINITY_SCA_CHECK;
const SCA_MIGRATE_DISABLE: u32 = bindings::RUST_SCHED_AFFINITY_SCA_MIGRATE_DISABLE;
const SCA_MIGRATE_ENABLE: u32 = bindings::RUST_SCHED_AFFINITY_SCA_MIGRATE_ENABLE;
const SCA_USER: u32 = bindings::RUST_SCHED_AFFINITY_SCA_USER;
const MIGRATE_FLAGS: u32 = SCA_MIGRATE_ENABLE | SCA_MIGRATE_DISABLE;
const USER_MASK_BYPASS: u32 = SCA_USER | MIGRATE_FLAGS;

const EINVAL: c_int = bindings::RUST_SCHED_AFFINITY_EINVAL;
const EBUSY: c_int = bindings::RUST_SCHED_AFFINITY_EBUSY;
const ENOMEM: c_int = bindings::RUST_SCHED_AFFINITY_ENOMEM;

const STAGE_ENTRY: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_ENTRY;
const STAGE_CONTEXT: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_CONTEXT;
const STAGE_INTERSECT: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_INTERSECT;
const STAGE_VALIDATED: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_VALIDATED;
const STAGE_SNAPSHOT: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_SNAPSHOT;
const STAGE_PUBLISHED: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_PUBLISHED;
const STAGE_PENDING: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_PENDING;
const STAGE_COMPLETE: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_COMPLETE;
const STAGE_WAIT: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_WAIT;
const STAGE_RELEASED: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_RELEASED;
const STAGE_ROLLBACK: u32 = bindings::RUST_SCHED_AFFINITY_STAGE_ROLLBACK;
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SCHED_AFFINITY_STAGE_COUNT as usize;

const FAIL_ADMISSION: u32 = bindings::RUST_SCHED_AFFINITY_FAIL_ADMISSION;
const FAIL_PUBLISH: u32 = bindings::RUST_SCHED_AFFINITY_FAIL_PUBLISH;
const FAIL_PENDING: u32 = bindings::RUST_SCHED_AFFINITY_FAIL_PENDING;
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

const PLAN_ENTRY: u32 = 1 << 0;
const PLAN_VALIDATED: u32 = 1 << 3;
const PLAN_PUBLISHED: u32 = 1 << 4;
const PLAN_IMMEDIATE: u32 = 1 << 5;
const PLAN_PUSH: u32 = 1 << 6;
const PLAN_PENDING_NEW: u32 = 1 << 7;
const PLAN_PENDING_REUSE: u32 = 1 << 8;
const PLAN_STOP: u32 = 1 << 9;
const PLAN_QUEUE_STOP: u32 = 1 << 10;
const PLAN_DIRECT_MOVE: u32 = 1 << 11;
const PLAN_WAIT: u32 = 1 << 12;
const PLAN_MIGRATE_RETURN: u32 = 1 << 13;

#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
static LAST_PLAN: AtomicU32 = AtomicU32::new(0);

fn record(stage: u32) {
    #[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(not(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn record_plan(plan: u32) {
    #[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
    LAST_PLAN.store(plan, Ordering::Release);
    #[cfg(not(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST))]
    let _ = plan;
}

fn inject_failure(failure: u32) -> bool {
    #[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(failure, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST))]
    let _ = failure;
    false
}

/// Resets native affinity-change counters and failure selection.
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_affinity_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    LAST_PLAN.store(0, Ordering::Relaxed);
}

/// Returns one native affinity-change stage counter.
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_affinity_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of consumed affinity-change failures.
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_affinity_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one failure for the next matching affinity transaction.
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_affinity_test_fail_next(failure: u32) {
    NEXT_FAILURE.store(failure, Ordering::Release);
}

/// Returns the last rendered affinity-change action plan.
#[cfg(CONFIG_SCHED_AFFINITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_affinity_test_last_plan() -> u32 {
    LAST_PLAN.load(Ordering::Acquire)
}

/// Projects the locked task and runqueue state.
///
/// # Safety
///
/// `task` must remain live and both the task pi lock and `rq` lock must be
/// held by the caller.
unsafe fn probe_task(task: *mut Task, rq: *mut Rq) -> TaskState {
    let mut state = MaybeUninit::<TaskState>::uninit();
    // SAFETY: The caller holds the matching task/runqueue locks, and the C
    // projection helper initializes every field of the complete C state.
    unsafe {
        bindings::rust_helper_sched_affinity_probe_task(task, rq, state.as_mut_ptr());
        state.assume_init()
    }
}

/// Projects one live affinity context.
///
/// # Safety
///
/// `ctx` must point to a valid affinity context for the duration of the call.
unsafe fn probe_context(ctx: *mut AffinityContext) -> ContextState {
    let mut state = MaybeUninit::<ContextState>::uninit();
    // SAFETY: The affinity context remains live for the transaction and the
    // projection helper initializes the complete read-only C state.
    unsafe {
        bindings::rust_helper_sched_affinity_probe_context(ctx, state.as_mut_ptr());
        state.assume_init()
    }
}

/// Converts the projected task's migration-pending pointer.
///
/// # Safety
///
/// `state` must be an initialized projection whose migration-pending pointer
/// either is null or names a live affinity pending object.
unsafe fn pending_ptr(state: &TaskState) -> *mut Pending {
    state.migration_pending.cast::<Pending>()
}

/// Publishes the fields owned by a scheduling class's affinity callback.
///
/// # Safety
///
/// `task` must remain live and the scheduler-class callback contract must
/// hold the task runqueue lock for the duration of the publication.
unsafe fn publish_common(task: *mut Task, ctx: *mut AffinityContext) {
    record(STAGE_ENTRY);
    // SAFETY: The scheduler-class callback keeps the affinity context live.
    let ctx_state = unsafe { probe_context(ctx) };
    if ctx_state.flags & MIGRATE_FLAGS != 0 {
        // SAFETY: The callback contract pins the task and the requested mask
        // for the migration-pointer form of the update.
        unsafe { bindings::rust_helper_sched_affinity_set_cpus_ptr(task, ctx_state.new_mask) };
        return;
    }

    // SAFETY: The task remains live under the callback's runqueue lock and
    // the normal context supplies one complete allowed CPU mask.
    unsafe { bindings::rust_helper_sched_affinity_publish_common_mask(task, ctx) };
    if ctx_state.flags & SCA_USER != 0 {
        // SAFETY: The user-mode context owns the matching allocated mask and
        // the callback contract serializes this task's user-mask exchange.
        unsafe { bindings::rust_helper_sched_affinity_swap_user_mask(task, ctx) };
    }
    record_plan(PLAN_PUBLISHED);
}

/// Directly defines the scheduler-class CPU-mask publication callback.
///
/// # Safety
///
/// `task` must remain live and `ctx` must remain valid under the established
/// scheduling-class callback lock contract.
#[export]
unsafe extern "C" fn set_cpus_allowed_common(task: *mut Task, ctx: *mut AffinityContext) {
    // SAFETY: The scheduler-class callback satisfies the direct publication
    // contract.
    unsafe { publish_common(task, ctx) };
}

/// Validates and performs one affinity transaction with both scheduler locks
/// already held.
///
/// # Safety
///
/// `task` must remain live, `rq` must be its runqueue, and both the task pi
/// lock and runqueue lock must be held. `rf` must be the matching storage.
unsafe fn apply_locked(
    task: *mut Task,
    ctx: *mut AffinityContext,
    rq: *mut Rq,
    rf: *mut RqFlags,
) -> c_int {
    record(STAGE_CONTEXT);
    // SAFETY: The context and task remain live under both retained locks.
    let mut ctx_state = unsafe { probe_context(ctx) };
    // SAFETY: The caller holds the task pi and runqueue locks.
    let task_state = unsafe { probe_task(task, rq) };
    let mut masks = MaybeUninit::<MaskSources>::uninit();
    // SAFETY: The locked task state supplies the task and the mask projection
    // helper initializes every source-mask field.
    let masks = unsafe {
        bindings::rust_helper_sched_affinity_valid_masks(&task_state, masks.as_mut_ptr());
        masks.assume_init()
    };
    let valid_mask = if task_state.kthread || task_state.migration_disabled {
        masks.online
    } else {
        masks.active
    };

    if !task_state.kthread
        // SAFETY: Both masks remain live under the task pi and runqueue locks.
        && !unsafe {
            bindings::rust_helper_sched_affinity_mask_subset(
                ctx_state.new_mask,
                masks.possible,
            )
        }
    {
        // SAFETY: The helper releases the exact matching task/runqueue locks.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        return EINVAL;
    }

    if ctx_state.flags & SCA_CHECK != 0 && task_state.no_setaffinity {
        // SAFETY: The helper releases the exact matching task/runqueue locks.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        return EINVAL;
    }

    if ctx_state.flags & SCA_MIGRATE_ENABLE == 0 {
        // SAFETY: The caller holds the task locks that stabilize both masks.
        if unsafe {
            bindings::rust_helper_sched_affinity_mask_equal(
                task_state.cpus_mask,
                ctx_state.new_mask,
            )
        } {
            if ctx_state.flags & SCA_USER != 0 {
                // SAFETY: The equal-mask no-op still performs the caller's
                // serialized user-mask exchange.
                unsafe { bindings::rust_helper_sched_affinity_swap_user_mask(task, ctx) };
            }
            record_plan(PLAN_VALIDATED);
            // SAFETY: The helper releases the exact matching task/runqueue
            // locks before returning the no-op result.
            unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
            return 0;
        }

        let current_cpu_allowed = task_state.task_current
            && task_state.migration_disabled
            // SAFETY: The locked task-state snapshot names a live mask and
            // the current CPU field captured under the same locks.
            && !unsafe {
                bindings::rust_helper_sched_affinity_task_mask_contains_cpu(
                    &task_state,
                    task_state.task_cpu,
                )
            };
        if current_cpu_allowed {
            // SAFETY: This helper emits the original one-shot scheduler
            // diagnostic without changing the transaction.
            unsafe { bindings::rust_helper_sched_affinity_warn_migrate_disabled() };
            // SAFETY: The helper releases the exact matching locks.
            unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
            return EBUSY;
        }
    }

    let dest_cpu = unsafe {
        // SAFETY: The selected valid mask and requested mask remain live
        // under the task pi and runqueue locks.
        bindings::rust_helper_sched_affinity_choose_destination(valid_mask, ctx_state.new_mask)
    };
    if dest_cpu >= masks.nr_cpu_ids {
        // SAFETY: The helper releases the exact matching task/runqueue locks.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        return EINVAL;
    }

    record(STAGE_VALIDATED);
    if inject_failure(FAIL_ADMISSION) {
        record_plan(PLAN_VALIDATED);
        // SAFETY: No affinity field was changed; this releases the exact
        // matching task/runqueue locks.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        return ENOMEM;
    }

    let mut snapshot = MaybeUninit::<Snapshot>::uninit();
    // SAFETY: The task feeds the live affinity fields and the helper
    // initializes all complete snapshot storage.
    let snapshot_ptr = unsafe {
        bindings::rust_helper_sched_affinity_snapshot_mask(task, snapshot.as_mut_ptr());
        snapshot.assume_init_mut()
    };
    record(STAGE_SNAPSHOT);

    // SAFETY: The frozen scheduler-change adapter and selected class callback
    // publish this context while the caller holds the matching locks.
    unsafe { bindings::rust_helper_sched_affinity_publish_context_mask(task, ctx) };
    record(STAGE_PUBLISHED);
    // SAFETY: The published context remains live under both retained locks.
    ctx_state = unsafe { probe_context(ctx) };
    record_plan(PLAN_PUBLISHED);

    if inject_failure(FAIL_PUBLISH) {
        // SAFETY: Restoring the saved mask uses the same locked scheduler
        // callback contract and reverses the just-published fields.
        unsafe { bindings::rust_helper_sched_affinity_restore_mask(task, ctx, snapshot_ptr) };
        record(STAGE_ROLLBACK);
        // SAFETY: The restore completed while both locks remain held.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        return ENOMEM;
    }

    unsafe {
        // SAFETY: The caller retains both locks and all pointers remain live.
        affine_move_task(task, ctx, rq, rf, dest_cpu, ctx_state.flags, snapshot_ptr)
    }
}

/// Executes the pending producer protocol after the requested mask has been
/// published. Both scheduler locks are consumed on every path.
///
/// # Safety
///
/// The caller must retain both handles, the task and context must remain live,
/// and the published snapshot must match the request being performed.
unsafe fn affine_move_task(
    task: *mut Task,
    ctx: *mut AffinityContext,
    mut rq: *mut Rq,
    rf: *mut RqFlags,
    dest_cpu: c_int,
    flags: u32,
    snapshot: *mut Snapshot,
) -> c_int {
    // SAFETY: The transaction entry retains both locks through this probe.
    let mut state = unsafe { probe_task(task, rq) };
    let current_allowed = unsafe {
        // SAFETY: The locked task-state snapshot names the live published
        // task mask and current CPU.
        bindings::rust_helper_sched_affinity_task_mask_contains_cpu(&state, state.task_cpu)
    };
    if current_allowed || state.current_donor && !state.task_current {
        let push = flags & SCA_MIGRATE_ENABLE != 0 && state.migration_push && !state.push_busy;
        if push {
            // SAFETY: Rust selected the push path from the locked task and
            // runqueue state; the helper acquires its task reference once.
            unsafe { bindings::rust_helper_sched_affinity_enter_push(rq, task) };
        }
        // SAFETY: Both locks keep the projected pending pointer stable.
        let pending = unsafe { pending_ptr(&state) };
        let mut complete = false;
        if !pending.is_null()
            // SAFETY: The pending pointer is stable while both task locks are
            // retained by this caller.
            && !unsafe {
                bindings::rust_helper_sched_affinity_pending_stop_pending(pending)
            }
        {
            // SAFETY: The locked pending belongs to this task and has no
            // scheduled stop work.
            unsafe { bindings::rust_helper_sched_affinity_pending_clear(task) };
            complete = true;
        }
        // SAFETY: The helper performs the required preemption-disabled lock
        // release and selected CPU-stopper delivery order.
        unsafe { bindings::rust_helper_sched_affinity_finish_immediate(rq, task, rf, push) };
        if complete {
            record(STAGE_COMPLETE);
            // SAFETY: The matching pending remains live until all waiters
            // observe completion; locks were released in the original order.
            unsafe { bindings::rust_helper_sched_affinity_pending_complete(pending) };
        }
        record_plan(PLAN_IMMEDIATE | if push { PLAN_PUSH } else { 0 });
        return 0;
    }

    // SAFETY: Both locks keep the projected pending pointer stable.
    let mut pending = unsafe { pending_ptr(&state) };
    let mut my_pending = MaybeUninit::<Pending>::uninit();
    let mut newly_installed = false;
    if flags & SCA_MIGRATE_ENABLE == 0 {
        if pending.is_null() {
            pending = my_pending.as_mut_ptr();
            // SAFETY: This local bridge has the statically checked C pending
            // layout and the helper initializes its complete matching state.
            // The storage stays live for the whole transaction because the
            // pending pointer may be queued on CPU stoppers and retained by
            // concurrent waiters until their final reference is released.
            unsafe { bindings::rust_helper_sched_affinity_pending_init(pending, task, dest_cpu) };
            // SAFETY: The task pi lock serializes installation of the new
            // pending pointer.
            unsafe { bindings::rust_helper_sched_affinity_pending_install(task, pending) };
            newly_installed = true;
            record(STAGE_PENDING);
        } else {
            // SAFETY: The locked task owns this pending and the pi lock
            // serializes its destination and reference publication.
            unsafe { bindings::rust_helper_sched_affinity_pending_update(pending, dest_cpu) };
            record_plan(PLAN_PENDING_REUSE);
        }
    }

    if newly_installed && inject_failure(FAIL_PENDING) {
        // SAFETY: No stopper has observed this new pending yet because both
        // locks are held; clearing it prevents a dangling stack pointer.
        unsafe { bindings::rust_helper_sched_affinity_pending_clear(task) };
        // SAFETY: The saved published mask is restored through the same
        // scheduler-class adapter while both locks remain held.
        unsafe { bindings::rust_helper_sched_affinity_restore_mask(task, ctx, snapshot) };
        record(STAGE_ROLLBACK);
        record_plan(PLAN_PENDING_NEW);
        // SAFETY: The rollback completed and releases both matching locks.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        return ENOMEM;
    }

    if pending.is_null() {
        // SAFETY: This helper emits the original one-shot missing-pending
        // scheduler warning without changing task state.
        unsafe { bindings::rust_helper_sched_affinity_warn_missing_pending() };
        // SAFETY: The helper releases the exact matching task/runqueue locks.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        return EINVAL;
    }

    // SAFETY: Both locks remain held and the task remains live.
    state = unsafe { probe_task(task, rq) };
    let stop_pending = unsafe {
        // SAFETY: The pending remains installed under the retained task locks.
        bindings::rust_helper_sched_affinity_pending_stop_pending(pending)
    };
    if state.on_cpu || state.waking {
        if !stop_pending {
            // SAFETY: The task pi lock serializes this reservation bit.
            unsafe { bindings::rust_helper_sched_affinity_pending_set_stop_pending(pending) };
        }
        if flags & SCA_MIGRATE_ENABLE != 0 && state.migration_push {
            // SAFETY: The cleared push marker belongs to this locked task.
            unsafe { bindings::rust_helper_sched_affinity_clear_migration_push(task) };
        }
        // SAFETY: The helper releases both locks in the original order and
        // queues the frozen consumer only when Rust selected queue=true.
        unsafe {
            bindings::rust_helper_sched_affinity_finish_stop(rq, task, rf, !stop_pending, pending)
        };
        let plan = PLAN_STOP | PLAN_PENDING_NEW | if !stop_pending { PLAN_QUEUE_STOP } else { 0 };
        if flags & SCA_MIGRATE_ENABLE != 0 {
            record_plan(plan | PLAN_MIGRATE_RETURN);
            return 0;
        }
        record_plan(plan | PLAN_WAIT);
    } else {
        let mut complete = false;
        if !state.migration_disabled {
            if state.queued {
                // SAFETY: The queued task is locked on the supplied runqueue;
                // the helper transfers the runqueue lock to the destination.
                rq = unsafe {
                    bindings::rust_helper_sched_affinity_move_queued(rq, rf, task, dest_cpu)
                };
            }
            if !stop_pending {
                // SAFETY: The direct no-stop path owns the pending removal
                // under both retained locks.
                unsafe { bindings::rust_helper_sched_affinity_pending_clear(task) };
                complete = true;
            }
        }
        // SAFETY: The helper releases both matching locks after any lock
        // transfer performed by the selected queued move.
        unsafe { bindings::rust_helper_sched_affinity_unlock_task_rq(rq, task, rf) };
        if complete {
            record(STAGE_COMPLETE);
            // SAFETY: Static task state now points to this live pending, and
            // all new waiters will observe the published completion.
            unsafe { bindings::rust_helper_sched_affinity_pending_complete(pending) };
        }
        let plan = PLAN_PENDING_NEW | if state.queued { PLAN_DIRECT_MOVE } else { 0 };
        record_plan(plan | PLAN_WAIT);
    }

    record(STAGE_WAIT);
    // SAFETY: The pending remains live through the owner stack frame until
    // the consumer and all later users complete it.
    unsafe { bindings::rust_helper_sched_affinity_pending_wait(pending) };
    // SAFETY: Completion has been observed and the matching reference belongs
    // to this transaction.
    if unsafe { bindings::rust_helper_sched_affinity_pending_ref_dec(pending) } {
        // SAFETY: This decrement was the final reference; waking the var
        // releases the original owner's final wait.
        unsafe { bindings::rust_helper_sched_affinity_pending_ref_wake(pending) };
    }
    if newly_installed {
        // SAFETY: The pending object is owned by this stack frame and remains
        // live until every later requester has seen completion and released
        // its reference.
        unsafe { bindings::rust_helper_sched_affinity_pending_wait_refs(pending) };
    }
    if newly_installed
        // SAFETY: The local pending has remained live for the complete wait
        // and all later requesters have released their references.
        && unsafe {
            bindings::rust_helper_sched_affinity_pending_stop_pending(pending)
        }
    {
        // SAFETY: This helper emits the original one-shot stop-reservation
        // invariant warning.
        unsafe { bindings::rust_helper_sched_affinity_warn_stop_pending() };
    }
    record(STAGE_RELEASED);
    0
}

/// Directly defines the locked CPU-affinity change transaction.
///
/// # Safety
///
/// The caller must hold the task pi lock and task runqueue lock and must
/// provide their matching runqueue and storage pointers.
#[export]
unsafe extern "C" fn __set_cpus_allowed_ptr_locked(
    task: *mut Task,
    ctx: *mut AffinityContext,
    rq: *mut Rq,
    rf: *mut bindings::rq_flags,
) -> c_int {
    // SAFETY: The direct locked-entry contract supplies all retained locks.
    unsafe { apply_locked(task, ctx, rq, rf.cast::<RqFlags>()) }
}

/// Directly defines the public internal CPU-affinity change entry.
///
/// # Safety
///
/// `task` must remain live, `ctx` must remain valid, and no scheduler lock may
/// be held by the caller.
#[export]
unsafe extern "C" fn __set_cpus_allowed_ptr(task: *mut Task, ctx: *mut AffinityContext) -> c_int {
    record(STAGE_ENTRY);
    let mut rf_storage = MaybeUninit::<RqFlags>::zeroed();
    let rf = rf_storage.as_mut_ptr();
    // SAFETY: Rust owns zeroed complete lock storage and the C primitive
    // acquires the task pi lock and matching runqueue lock.
    let rq = unsafe { bindings::rust_helper_sched_affinity_lock_task_rq(task, rf) };
    // SAFETY: The lock helper acquired the matching task and runqueue locks.
    let task_state = unsafe { probe_task(task, rq) };
    // SAFETY: The caller keeps the affinity context live under those locks.
    let ctx_state = unsafe { probe_context(ctx) };
    if !task_state.user_cpus_ptr.is_null()
        && ctx_state.flags & USER_MASK_BYPASS == 0
        // SAFETY: Both masks and the scratch storage are live under the task
        // pi and runqueue locks acquired above.
        && unsafe {
            bindings::rust_helper_sched_affinity_intersect_user(rq, task, ctx)
        }
    {
        record(STAGE_INTERSECT);
    }
    record_plan(PLAN_ENTRY);
    // SAFETY: The same two locks remain held and their exact handles are
    // passed to the direct locked transaction.
    unsafe { apply_locked(task, ctx, rq, rf) }
}

/// Directly defines the GPL-only public CPU-affinity change entry.
///
/// # Safety
///
/// `task` must remain live and `new_mask` must remain valid for the complete
/// non-atomic affinity transaction.
#[export]
unsafe extern "C" fn set_cpus_allowed_ptr(
    task: *mut Task,
    new_mask: *const bindings::cpumask,
) -> c_int {
    let mut ctx = MaybeUninit::<bindings::rust_sched_affinity_context>::uninit();
    // SAFETY: This bridge matches the statically checked affinity-context
    // layout and the helper initializes its complete ordinary zero-flag form.
    let ctx_ptr = unsafe {
        let ptr = ctx.as_mut_ptr();
        (*ptr).new_mask = new_mask;
        (*ptr).user_mask = core::ptr::null_mut();
        (*ptr).flags = 0;
        ptr
    };
    // SAFETY: The complete bridge has the C context layout and the ordinary
    // direct entry consumes it while the task remains live; the bridge has no
    // interior padding obligation beyond the statically checked layout.
    unsafe { __set_cpus_allowed_ptr(task, ctx_ptr.cast::<AffinityContext>()) }
}
