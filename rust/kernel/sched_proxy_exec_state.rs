// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler proxy-execution chain state.
//!
//! Rust directly defines `find_proxy_task()` and owns mutex blocked-on
//! traversal, owner selection, idle publication, donor deactivation,
//! cross-runqueue migration ordering, injected-failure rollback, and the final
//! scheduling result. C retains the shared layouts, locks, scheduler-class and
//! queue primitives, diagnostics, and complete fallback bodies.

use crate::bindings;
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Mutex = bindings::mutex;
type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type Task = bindings::task_struct;

#[derive(Default)]
struct EdgeInputs {
    owner_present: bool,
    owner_on_rq: bool,
    owner_delayed: bool,
    owner_other_cpu: bool,
    owner_migrating: bool,
    owner_queued: bool,
    owner_self: bool,
    current_in_chain: bool,
    owner_raced: bool,
}

const TASK_RUNNING: usize = bindings::TASK_RUNNING as usize;

const PLAN_RETURN_TASK: u32 = bindings::RUST_SCHED_PROXY_PLAN_RETURN_TASK;
const PLAN_CLEAR_DEACTIVATE: u32 = bindings::RUST_SCHED_PROXY_PLAN_CLEAR_DEACTIVATE;
const PLAN_IDLE: u32 = bindings::RUST_SCHED_PROXY_PLAN_IDLE;
const PLAN_MIGRATE: u32 = bindings::RUST_SCHED_PROXY_PLAN_MIGRATE;
const PLAN_RETRY: u32 = bindings::RUST_SCHED_PROXY_PLAN_RETRY;
const PLAN_PUBLISH: u32 = bindings::RUST_SCHED_PROXY_PLAN_PUBLISH;

const INPUT_OWNER_PRESENT: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_PRESENT;
const INPUT_OWNER_ON_RQ: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ;
const INPUT_OWNER_DELAYED: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_DELAYED;
const INPUT_OWNER_OTHER_CPU: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_OTHER_CPU;
const INPUT_OWNER_MIGRATING: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_MIGRATING;
const INPUT_OWNER_QUEUED: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_QUEUED;
const INPUT_OWNER_SELF: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_SELF;
const INPUT_CURRENT_IN_CHAIN: u32 = bindings::RUST_SCHED_PROXY_INPUT_CURRENT_IN_CHAIN;
const INPUT_OWNER_RACED: u32 = bindings::RUST_SCHED_PROXY_INPUT_OWNER_RACED;

const STAGE_ENTRY: u32 = bindings::RUST_SCHED_PROXY_STAGE_ENTRY;
const STAGE_MISSING: u32 = bindings::RUST_SCHED_PROXY_STAGE_MISSING;
const STAGE_CHECKED: u32 = bindings::RUST_SCHED_PROXY_STAGE_CHECKED;
const STAGE_PUBLISHED: u32 = bindings::RUST_SCHED_PROXY_STAGE_PUBLISHED;
const STAGE_IDLE: u32 = bindings::RUST_SCHED_PROXY_STAGE_IDLE;
const STAGE_DEACTIVATE: u32 = bindings::RUST_SCHED_PROXY_STAGE_DEACTIVATE;
const STAGE_MIGRATE: u32 = bindings::RUST_SCHED_PROXY_STAGE_MIGRATE;
const STAGE_RETURN_OWNER: u32 = bindings::RUST_SCHED_PROXY_STAGE_RETURN_OWNER;
const STAGE_RETURN_TASK: u32 = bindings::RUST_SCHED_PROXY_STAGE_RETURN_TASK;
const STAGE_RETRY: u32 = bindings::RUST_SCHED_PROXY_STAGE_RETRY;
const STAGE_ROLLBACK: u32 = bindings::RUST_SCHED_PROXY_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_SCHED_PROXY_STAGE_COMPLETE;
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SCHED_PROXY_STAGE_COUNT as usize;

const FAIL_ADMISSION: u32 = bindings::RUST_SCHED_PROXY_FAIL_ADMISSION;
const FAIL_PUBLISH: u32 = bindings::RUST_SCHED_PROXY_FAIL_PUBLISH;
const FAIL_TRANSITION: u32 = bindings::RUST_SCHED_PROXY_FAIL_TRANSITION;
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
static LAST_PLAN: AtomicU32 = AtomicU32::new(0);

fn record(stage: u32) {
    #[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(not(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn record_plan(plan: u32) {
    #[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
    LAST_PLAN.store(plan, Ordering::Release);
    #[cfg(not(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST))]
    let _ = plan;
}

fn inject_failure(failure: u32) -> bool {
    #[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(failure, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST))]
    let _ = failure;
    false
}

fn ownerless_plan(task_current: bool) -> u32 {
    if task_current {
        PLAN_RETURN_TASK
    } else {
        PLAN_CLEAR_DEACTIVATE
    }
}

fn classify_edge(inputs: u32) -> u32 {
    if inputs & INPUT_OWNER_PRESENT == 0 {
        return PLAN_RETRY;
    }

    if inputs & INPUT_OWNER_ON_RQ == 0 || inputs & INPUT_OWNER_DELAYED != 0 {
        return if inputs & INPUT_CURRENT_IN_CHAIN != 0 {
            PLAN_IDLE
        } else {
            PLAN_CLEAR_DEACTIVATE
        };
    }

    if inputs & INPUT_OWNER_OTHER_CPU != 0 {
        return if inputs & INPUT_CURRENT_IN_CHAIN != 0 {
            PLAN_IDLE
        } else {
            PLAN_MIGRATE
        };
    }

    if inputs & INPUT_OWNER_MIGRATING != 0 {
        return PLAN_IDLE;
    }

    if inputs & INPUT_OWNER_QUEUED == 0 || inputs & INPUT_OWNER_RACED != 0 {
        return PLAN_RETRY;
    }

    if inputs & INPUT_OWNER_SELF != 0 {
        return PLAN_IDLE;
    }

    PLAN_PUBLISH
}

/// Resets native proxy-execution counters and failure selection.
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_proxy_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    LAST_PLAN.store(0, Ordering::Relaxed);
}

/// Returns one native proxy-execution stage counter.
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_proxy_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of consumed proxy-execution failures.
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_proxy_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one failure for the next matching proxy-execution transaction.
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_proxy_test_fail_next(failure: u32) {
    NEXT_FAILURE.store(failure, Ordering::Release);
}

/// Returns the last rendered proxy-execution action plan.
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_proxy_test_last_plan() -> u32 {
    LAST_PLAN.load(Ordering::Acquire)
}

/// Evaluates the production ownerless-edge plan.
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_proxy_test_ownerless_plan(task_current: bool) -> u32 {
    ownerless_plan(task_current)
}

/// Evaluates the production owner-edge plan for the supplied predicates.
#[cfg(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_proxy_test_edge_plan(inputs: u32) -> u32 {
    classify_edge(inputs)
}

/// Returns the mutex on which `task` is currently blocked.
///
/// # Safety
///
/// `task` must remain live for the duration of the call.
unsafe fn blocked_on(task: *mut Task) -> *mut Mutex {
    // SAFETY: The caller keeps the task live and the C helper reads only the
    // task's blocked-on pointer.
    unsafe { bindings::rust_helper_sched_proxy_get_blocked_on(task) }
}

/// Acquires the mutex wait lock and the task blocked lock in the original
/// scheduler lock order.
///
/// # Safety
///
/// `task` and `mutex` must remain live, the caller must hold the task's
/// runqueue lock, and neither edge lock may already be held by this context.
unsafe fn lock_edge(mutex: *mut Mutex, task: *mut Task) {
    // SAFETY: The caller supplies a live task and its blocked-on mutex, and
    // the C helper performs the required ordered raw-spinlock acquisition.
    unsafe { bindings::rust_helper_sched_proxy_lock_edge(mutex, task) };
}

/// Releases the task blocked lock and then the mutex wait lock.
///
/// # Safety
///
/// Both locks must have been acquired by `lock_edge()` for the same matching
/// objects and must still be held by this context.
unsafe fn unlock_edge(mutex: *mut Mutex, task: *mut Task) {
    // SAFETY: The caller owns both matching edge locks and the helper releases
    // them in reverse acquisition order.
    unsafe { bindings::rust_helper_sched_proxy_unlock_edge(mutex, task) };
}

/// Rechecks the blocked-on edge while both edge locks are held.
///
/// # Safety
///
/// `task` must remain live and its blocked lock must be held.
unsafe fn recheck_blocked_on(task: *mut Task) -> *mut Mutex {
    // SAFETY: The blocked lock protects the field and is held by the caller.
    unsafe { bindings::rust_helper_sched_proxy_recheck_blocked_on(task) }
}

/// Returns the current mutex owner while the mutex wait lock is held.
///
/// # Safety
///
/// `mutex` must remain live and its wait lock must be held.
unsafe fn mutex_owner(mutex: *mut Mutex) -> *mut Task {
    // SAFETY: The wait lock stabilizes the owner and is held by the caller.
    unsafe { bindings::rust_helper_sched_proxy_get_owner(mutex) }
}

/// Clears `blocked_on` while the task blocked lock is already held.
///
/// # Safety
///
/// `task` must remain live and its blocked lock must be held.
unsafe fn clear_blocked_locked(task: *mut Task) {
    // SAFETY: The blocked lock serializes the field update and is held.
    unsafe { bindings::rust_helper_sched_proxy_clear_blocked_locked(task) };
}

/// Clears `blocked_on` by acquiring the task blocked lock for the update.
///
/// # Safety
///
/// `task` must remain live and the caller must not already hold its blocked
/// lock.
unsafe fn clear_blocked_unlocked(task: *mut Task) {
    // SAFETY: The helper acquires and releases the matching blocked lock
    // around the field update.
    unsafe { bindings::rust_helper_sched_proxy_clear_blocked_unlocked(task) };
}

/// Returns the task's current blocked-donor relationship.
///
/// # Safety
///
/// `task` must remain live and the caller must serialize this relationship
/// through the established scheduler and mutex locks.
unsafe fn blocked_donor(task: *mut Task) -> *mut Task {
    // SAFETY: The caller owns the task lock context that stabilizes the field.
    unsafe { bindings::rust_helper_sched_proxy_get_blocked_donor(task) }
}

/// Publishes the task's blocked-donor relationship.
///
/// # Safety
///
/// `task` and `donor` must remain live and the caller must hold the matching
/// scheduler and mutex locks.
unsafe fn set_blocked_donor(task: *mut Task, donor: *mut Task) {
    // SAFETY: The caller holds the locks that serialize blocked-donor
    // publication.
    unsafe { bindings::rust_helper_sched_proxy_set_blocked_donor(task, donor) };
}

/// Returns whether the task has an active blocked-on relationship.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its runqueue lock.
unsafe fn task_is_blocked(task: *mut Task) -> bool {
    // SAFETY: The runqueue lock stabilizes the scheduler classification.
    unsafe { bindings::rust_helper_sched_proxy_task_is_blocked(task) }
}

/// Updates the task's blocked classification.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its runqueue lock.
unsafe fn set_task_is_blocked(task: *mut Task, blocked: bool) {
    // SAFETY: The runqueue lock serializes scheduler task classification.
    unsafe { bindings::rust_helper_sched_proxy_set_task_is_blocked(task, blocked) };
}

/// Returns whether `task` is the current execution context of `rq`.
///
/// # Safety
///
/// `rq` and `task` must remain live and the caller must hold `rq`'s lock.
unsafe fn task_current(rq: *mut Rq, task: *mut Task) -> bool {
    // SAFETY: The runqueue lock stabilizes its current execution context.
    unsafe { bindings::rust_helper_sched_proxy_task_current(rq, task) }
}

/// Returns whether `owner` is currently on a runqueue.
///
/// # Safety
///
/// `owner` must remain live for the duration of the scheduler edge lock.
unsafe fn owner_on_rq(owner: *mut Task) -> bool {
    // SAFETY: The mutex wait lock keeps the owner live while its runqueue
    // classification is sampled.
    unsafe { bindings::rust_helper_sched_proxy_owner_on_rq(owner) }
}

/// Returns whether `owner` has a delayed scheduler dequeue.
///
/// # Safety
///
/// `owner` must remain live while the mutex edge lock stabilizes it.
unsafe fn owner_delayed(owner: *mut Task) -> bool {
    // SAFETY: The wait lock keeps the owner live for this read.
    unsafe { bindings::rust_helper_sched_proxy_owner_delayed(owner) }
}

/// Returns the CPU on which `task` is currently accounted.
///
/// # Safety
///
/// `task` must remain live and the relevant scheduler/mutex locks must be
/// held by the caller.
unsafe fn task_cpu(task: *mut Task) -> u32 {
    // SAFETY: The caller holds the locks that stabilize the task CPU.
    unsafe { bindings::rust_helper_sched_proxy_task_cpu(task) }
}

/// Returns whether `task` is migrating between runqueues.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its owner relationship
/// synchronization.
unsafe fn task_migrating(task: *mut Task) -> bool {
    // SAFETY: The caller holds the locks that stabilize task migration state.
    unsafe { bindings::rust_helper_sched_proxy_task_migrating(task) }
}

/// Returns whether `task` is queued on a runqueue.
///
/// # Safety
///
/// `task` must remain live and the caller must hold the locks that stabilize
/// its runqueue state.
unsafe fn task_queued(task: *mut Task) -> bool {
    // SAFETY: The caller holds the locks that stabilize queue membership.
    unsafe { bindings::rust_helper_sched_proxy_task_queued(task) }
}

/// Publishes the task's idle scheduling transition and marks idle for
/// rescheduling.
///
/// # Safety
///
/// `rq` must remain live, its lock must be held, and the current donor/class
/// callback contract must permit the idle transition.
unsafe fn idle_transition(rq: *mut Rq) {
    // SAFETY: The caller holds the runqueue lock and the replacement must
    // retire the current donor before any dequeue or migration.
    unsafe { bindings::rust_helper_sched_proxy_put_prev_set_next(rq) };
    // SAFETY: The class callback has completed and the runqueue lock remains
    // held for the matched idle donor/next-class publication.
    unsafe { bindings::rust_helper_sched_proxy_set_idle_transition(rq) };
    // SAFETY: Idle is the published next task and remains live under the
    // retained runqueue lock.
    unsafe { bindings::rust_helper_sched_proxy_mark_idle_resched(rq) };
}

/// Publishes idle as the scheduler context and returns the idle task.
///
/// # Safety
///
/// `rq` must remain live and its lock must be held.
unsafe fn reschedule_idle(rq: *mut Rq) -> *mut Task {
    // SAFETY: The caller owns the matching runqueue lock and the helper
    // performs the original frozen class/donor publication sequence.
    unsafe { idle_transition(rq) };
    record(STAGE_IDLE);
    // SAFETY: Idle is live for the complete lifetime of the runqueue.
    unsafe { bindings::rust_helper_sched_proxy_idle(rq) }
}

/// Returns the task's scheduler state word.
///
/// # Safety
///
/// `task` must remain live and its runqueue lock must be held.
unsafe fn task_state(task: *mut Task) -> usize {
    // SAFETY: The runqueue lock stabilizes scheduler state publication.
    unsafe { bindings::rust_helper_sched_proxy_task_state(task) }
}

/// Deactivates and blocks a donor that does not have a usable owner.
///
/// # Safety
///
/// `rq` and `donor` must remain live, `rq` must hold the donor, and its lock
/// must be held by the caller. The donor blocked-on field must already be
/// clear.
unsafe fn deactivate_donor(rq: *mut Rq, donor: *mut Task) {
    // SAFETY: The caller holds the runqueue lock and saved the donor from
    // pick_next_task(), so its scheduler state remains live for this read.
    let state = unsafe { task_state(donor) };
    if state == TASK_RUNNING {
        // SAFETY: This helper emits the original one-shot fatal warning for
        // the forbidden running-donor deactivation state.
        unsafe { bindings::rust_helper_sched_proxy_warn_running() };
    }
    // SAFETY: The donor remains protected by the matching runqueue lock.
    if !unsafe { blocked_on(donor) }.is_null() {
        // SAFETY: This helper emits the original one-shot fatal warning when
        // a donor still has a mutex relationship.
        unsafe { bindings::rust_helper_sched_proxy_warn_blocked_on() };
    }
    // SAFETY: Idle must become the published donor before the saved donor is
    // removed from the runqueue.
    unsafe { reschedule_idle(rq) };
    record(STAGE_DEACTIVATE);
    // SAFETY: The matching runqueue lock is held, idle is already published,
    // and the donor state word was sampled for the frozen block operation.
    unsafe { bindings::rust_helper_sched_proxy_block_task(rq, donor, state) };
    record(STAGE_COMPLETE);
}

/// Migrates a blocked donor to another runqueue while preserving its wake CPU
/// and reclaiming the original caller's runqueue lock.
///
/// # Safety
///
/// `rq`, `rf`, and `donor` must remain valid and `rq`'s lock must be held by
/// the caller. `target_cpu` must identify a live runqueue for this scheduler
/// operation.
unsafe fn migrate_donor(rq: *mut Rq, rf: *mut RqFlags, donor: *mut Task, target_cpu: u32) {
    // SAFETY: The target CPU names a per-CPU runqueue owned by the scheduler
    // for the complete operation.
    let target_rq = unsafe { bindings::rust_helper_sched_proxy_cpu_rq(target_cpu) };
    // SAFETY: The caller holds the source lock and ensures the donor is not
    // the current execution context.
    unsafe { bindings::rust_helper_sched_proxy_assert_migration(rq, donor) };
    // SAFETY: The source donor relationship must be retired before dropping
    // the source runqueue lock.
    unsafe { reschedule_idle(rq) };
    record(STAGE_MIGRATE);
    // SAFETY: The source runqueue lock is held and the published next context
    // is no longer the donor.
    unsafe { bindings::rust_helper_sched_proxy_deactivate(rq, donor) };
    // SAFETY: The donor remains live under the source runqueue lock.
    let wake_cpu = unsafe { bindings::rust_helper_sched_proxy_wake_cpu(donor) };
    // SAFETY: The donor is dequeued and its task CPU update is serialized by
    // the retained scheduler migration contract.
    unsafe { bindings::rust_helper_sched_proxy_set_task_cpu(donor, target_cpu) };
    // SAFETY: Rust owns preserving the donor's original wake CPU after the
    // CPU publication and calls the matched setter in the original order.
    unsafe { bindings::rust_helper_sched_proxy_set_wake_cpu(donor, wake_cpu) };
    // SAFETY: Balance callbacks must be removed and the source lock released
    // before attaching the donor to the target runqueue.
    unsafe { bindings::rust_helper_sched_proxy_release_rq_lock(rq, rf) };
    // SAFETY: The target runqueue is live and attach_one_task() acquires its
    // matching lock for the donor publication.
    unsafe { bindings::rust_helper_sched_proxy_attach_one_task(target_rq, donor) };
    // SAFETY: The original caller requires the source runqueue lock and its
    // matching pin clock state to be restored.
    unsafe { bindings::rust_helper_sched_proxy_reacquire_rq_lock(rq, rf) };
    record(STAGE_COMPLETE);
}

fn encode_edge_inputs(inputs: EdgeInputs) -> u32 {
    let mut encoded = 0;
    if inputs.owner_present {
        encoded |= INPUT_OWNER_PRESENT;
    }
    if inputs.owner_on_rq {
        encoded |= INPUT_OWNER_ON_RQ;
    }
    if inputs.owner_delayed {
        encoded |= INPUT_OWNER_DELAYED;
    }
    if inputs.owner_other_cpu {
        encoded |= INPUT_OWNER_OTHER_CPU;
    }
    if inputs.owner_migrating {
        encoded |= INPUT_OWNER_MIGRATING;
    }
    if inputs.owner_queued {
        encoded |= INPUT_OWNER_QUEUED;
    }
    if inputs.owner_self {
        encoded |= INPUT_OWNER_SELF;
    }
    if inputs.current_in_chain {
        encoded |= INPUT_CURRENT_IN_CHAIN;
    }
    if inputs.owner_raced {
        encoded |= INPUT_OWNER_RACED;
    }
    encoded
}

/// Directly defines the scheduler proxy-execution production entry.
///
/// # Safety
///
/// `rq`, `rf`, and `donor` must remain live for the complete call, `rq`'s
/// lock must be held by the caller, and `donor` must satisfy the original
/// pick_next_task() publication contract.
#[export]
unsafe extern "C" fn find_proxy_task(rq: *mut Rq, donor: *mut Task, rf: *mut RqFlags) -> *mut Task {
    record(STAGE_ENTRY);
    if inject_failure(FAIL_ADMISSION) {
        record(STAGE_ROLLBACK);
        record_plan(PLAN_RETRY);
        return core::ptr::null_mut();
    }

    let mut owner: *mut Task = core::ptr::null_mut();
    let mut current_in_chain = false;
    // SAFETY: The caller holds the live source runqueue lock for this read.
    let this_cpu = unsafe { bindings::rust_helper_sched_proxy_cpu_of(rq) };
    let mut task = donor;

    while unsafe {
        // SAFETY: The caller's runqueue lock stabilizes task classification
        // while the current chain node remains live.
        task_is_blocked(task)
    } {
        // SAFETY: The current chain node remains live under the caller's
        // scheduler lock.
        let mutex = unsafe { blocked_on(task) };
        if mutex.is_null() {
            record(STAGE_MISSING);
            // SAFETY: The current node remains live and no blocked lock is
            // held by this context, so the helper may acquire it.
            unsafe { clear_blocked_unlocked(task) };
            // SAFETY: The source runqueue lock still stabilizes the current
            // execution context after the blocked-on clear.
            let is_current = unsafe { task_current(rq, task) };
            let plan = ownerless_plan(is_current);
            if plan == PLAN_RETURN_TASK {
                // SAFETY: The caller holds the runqueue lock while clearing
                // the blocked classification of the current task.
                unsafe { set_task_is_blocked(task, false) };
                record(STAGE_RETURN_TASK);
                record_plan(plan);
                return task;
            }
            if inject_failure(FAIL_TRANSITION) {
                record(STAGE_ROLLBACK);
                record_plan(plan);
                return core::ptr::null_mut();
            }
            // SAFETY: No owner exists, the task is not current, the caller
            // holds its runqueue lock, and its blocked-on field is clear.
            unsafe { deactivate_donor(rq, task) };
            record_plan(plan);
            return core::ptr::null_mut();
        }

        // SAFETY: The task and mutex remain live, and the caller owns the
        // source runqueue lock required by the edge-lock protocol.
        unsafe { lock_edge(mutex, task) };
        // SAFETY: Both required edge locks are held and stabilize the
        // blocked-on field for the exact recheck.
        let rechecked = unsafe { recheck_blocked_on(task) };
        if rechecked != mutex {
            // SAFETY: The matching edge locks are still held and must be
            // released in reverse acquisition order before returning.
            unsafe { unlock_edge(mutex, task) };
            record(STAGE_RETRY);
            record_plan(PLAN_RETRY);
            return core::ptr::null_mut();
        }
        record(STAGE_CHECKED);
        // SAFETY: Both edge locks and the source runqueue lock are held, so
        // this sample matches the original locked current-task check.
        let is_current = unsafe { task_current(rq, task) };
        if is_current {
            current_in_chain = true;
        }

        // SAFETY: The mutex wait lock is held, which stabilizes the owner.
        owner = unsafe { mutex_owner(mutex) };
        if owner.is_null() {
            let plan = ownerless_plan(is_current);
            if inject_failure(FAIL_TRANSITION) {
                // SAFETY: The matching edge locks are still held and the
                // failure precedes any field mutation.
                unsafe { unlock_edge(mutex, task) };
                record(STAGE_ROLLBACK);
                record_plan(plan);
                return core::ptr::null_mut();
            }
            // SAFETY: Both edge locks are held and protect the blocked-on
            // field update.
            unsafe { clear_blocked_locked(task) };
            if plan == PLAN_RETURN_TASK {
                // SAFETY: The source runqueue lock remains held, the task is
                // current, and the original locked return path clears the
                // blocked classification before releasing the edge locks.
                unsafe { set_task_is_blocked(task, false) };
                // SAFETY: The field update is complete and the matching edge
                // locks are released in reverse acquisition order.
                unsafe { unlock_edge(mutex, task) };
                record(STAGE_RETURN_TASK);
                record_plan(plan);
                return task;
            }
            // SAFETY: The matching edge locks must be released before the
            // frozen deactivation operation.
            unsafe { unlock_edge(mutex, task) };
            // SAFETY: The task has no owner, its blocked-on field is clear,
            // and the source runqueue lock remains held.
            unsafe { deactivate_donor(rq, task) };
            record_plan(plan);
            return core::ptr::null_mut();
        }

        // SAFETY: The owner remains live while the mutex wait lock is held.
        let on_rq = unsafe { owner_on_rq(owner) };
        let delayed = on_rq
            && unsafe {
                // SAFETY: The wait lock keeps the live owner valid while its
                // scheduler delay state is sampled.
                owner_delayed(owner)
            };
        let mut owner_other_cpu = false;
        let mut owner_migrating = false;
        let mut owner_queued = false;
        let mut owner_raced = false;
        let mut owner_cpu = 0;

        if on_rq && !delayed {
            // SAFETY: The wait lock keeps the owner live for its CPU sample.
            owner_cpu = unsafe { task_cpu(owner) };
            owner_other_cpu = owner_cpu != this_cpu;
            if !owner_other_cpu {
                // SAFETY: The caller holds the source runqueue lock and this
                // check samples the owner's migration membership.
                owner_migrating = unsafe { task_migrating(owner) };
                if !owner_migrating {
                    // SAFETY: The caller holds the source runqueue lock and
                    // the wait lock stabilizes the owner relationship.
                    owner_queued = unsafe { task_queued(owner) };
                    // SAFETY: This second CPU sample implements the original
                    // race recheck after queue membership is observed.
                    let rechecked_cpu = unsafe { task_cpu(owner) };
                    owner_raced = rechecked_cpu != this_cpu;
                }
            }
        }

        let inputs = encode_edge_inputs(EdgeInputs {
            owner_present: true,
            owner_on_rq: on_rq,
            owner_delayed: delayed,
            owner_other_cpu,
            owner_migrating,
            owner_queued,
            owner_self: owner == task,
            current_in_chain,
            owner_raced,
        });
        let plan = classify_edge(inputs);
        match plan {
            PLAN_IDLE => {
                if inject_failure(FAIL_TRANSITION) {
                    // SAFETY: Both edge locks are held and no scheduler field
                    // has changed at this failure point.
                    unsafe { unlock_edge(mutex, task) };
                    record(STAGE_ROLLBACK);
                    record_plan(plan);
                    return core::ptr::null_mut();
                }
                // SAFETY: The original branch publishes idle while both edge
                // locks and the source runqueue lock are held.
                let idle = unsafe { reschedule_idle(rq) };
                // SAFETY: The idle publication completed and the matching
                // edge locks are released after publication.
                unsafe { unlock_edge(mutex, task) };
                record_plan(plan);
                return idle;
            }
            PLAN_CLEAR_DEACTIVATE => {
                if inject_failure(FAIL_TRANSITION) {
                    // SAFETY: Both edge locks are held and the blocked-on
                    // field has not changed at this failure point.
                    unsafe { unlock_edge(mutex, task) };
                    record(STAGE_ROLLBACK);
                    record_plan(plan);
                    return core::ptr::null_mut();
                }
                // SAFETY: Both edge locks are held and protect the exact
                // blocked-on clear required before deactivation.
                unsafe { clear_blocked_locked(task) };
                // SAFETY: The edge relationship is clear and both locks are
                // released before the frozen deactivation operation.
                unsafe { unlock_edge(mutex, task) };
                // SAFETY: The source runqueue lock remains held and the
                // donor now has no usable mutex owner.
                unsafe { deactivate_donor(rq, task) };
                record_plan(plan);
                return core::ptr::null_mut();
            }
            PLAN_MIGRATE => {
                if inject_failure(FAIL_TRANSITION) {
                    // SAFETY: Both edge locks are held and no scheduler state
                    // has changed at this failure point.
                    unsafe { unlock_edge(mutex, task) };
                    record(STAGE_ROLLBACK);
                    record_plan(plan);
                    return core::ptr::null_mut();
                }
                // SAFETY: Migration runs after the edge locks are released
                // while the source runqueue lock remains held.
                unsafe { unlock_edge(mutex, task) };
                // SAFETY: The source runqueue lock and lock storage remain
                // valid, and owner_cpu was sampled under the edge locks.
                unsafe { migrate_donor(rq, rf, task, owner_cpu) };
                record_plan(plan);
                return core::ptr::null_mut();
            }
            PLAN_RETRY => {
                // SAFETY: Both matching edge locks are still held and no
                // scheduler state changed on the racing-owner path.
                unsafe { unlock_edge(mutex, task) };
                record(STAGE_RETRY);
                record_plan(plan);
                return core::ptr::null_mut();
            }
            PLAN_PUBLISH => {
                // SAFETY: Both edge locks are held and the owner remains live
                // while its previous blocked donor is captured.
                let previous = unsafe { blocked_donor(owner) };
                // SAFETY: The wait and blocked locks serialize the owner's
                // blocked-donor relationship publication.
                unsafe { set_blocked_donor(owner, task) };
                record(STAGE_PUBLISHED);
                if inject_failure(FAIL_PUBLISH) {
                    // SAFETY: The matching edge locks are still held and the
                    // saved relationship restores the exact pre-write value.
                    unsafe { set_blocked_donor(owner, previous) };
                    // SAFETY: The publication was restored and matching edge
                    // locks are released before returning to the caller.
                    unsafe { unlock_edge(mutex, task) };
                    record(STAGE_ROLLBACK);
                    record_plan(plan);
                    return core::ptr::null_mut();
                }
                record_plan(plan);
                // SAFETY: Publication is complete and the matching edge
                // locks are released in reverse acquisition order.
                unsafe { unlock_edge(mutex, task) };
                task = owner;
            }
            _ => unreachable!(),
        }
    }

    let owner_missing = if owner.is_null() {
        false
    } else {
        // SAFETY: The final owner was live through the last edge lock and the
        // caller continues to hold the source runqueue lock.
        !unsafe { owner_on_rq(owner) }
    };
    if owner_missing {
        // SAFETY: This helper emits the original one-shot warning when the
        // final owner unexpectedly left its runqueue.
        unsafe { bindings::rust_helper_sched_proxy_warn_owner_not_on_rq() };
    }
    record(STAGE_RETURN_OWNER);
    record_plan(PLAN_PUBLISH);
    owner
}
