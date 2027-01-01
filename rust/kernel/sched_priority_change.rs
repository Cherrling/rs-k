// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler priority-change state.
//!
//! Rust directly defines the temporary scheduler-class change entry and exit,
//! load-weight selection and publication, and the ordinary task nice update.
//! C retains shared layouts, runqueue locking, weight tables and scaling,
//! scheduling-class callback implementations, frozen queue operations, export
//! metadata, and complete Fallback and C-only state machines.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint, c_ulong};
use core::mem::MaybeUninit;
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type RqFlags = bindings::rust_sched_priority_rq_flags;
type SchedChange = bindings::sched_change_ctx;
type Task = bindings::task_struct;

const MIN_NICE: c_long = bindings::MIN_NICE as c_long;
const MAX_NICE: c_long = bindings::MAX_NICE as c_long;
const DEFAULT_PRIO: c_int = bindings::DEFAULT_PRIO as c_int;
const MAX_RT_PRIO: c_int = bindings::MAX_RT_PRIO as c_int;
const MAX_DL_PRIO: c_int = bindings::MAX_DL_PRIO as c_int;

const SCHED_FIFO: c_int = bindings::SCHED_FIFO as c_int;
const SCHED_RR: c_int = bindings::SCHED_RR as c_int;
const SCHED_IDLE: c_int = bindings::SCHED_IDLE as c_int;
const SCHED_DEADLINE: c_int = bindings::SCHED_DEADLINE as c_int;

const WEIGHT_IDLE: c_ulong = bindings::RUST_SCHED_PRIORITY_WEIGHT_IDLE as c_ulong;
const WMULT_IDLE: c_uint = bindings::RUST_SCHED_PRIORITY_WMULT_IDLE;
const DEQUEUE_SAVE: c_uint = bindings::RUST_SCHED_PRIORITY_DEQUEUE_SAVE;
const DEQUEUE_NOCLOCK: c_uint = bindings::RUST_SCHED_PRIORITY_DEQUEUE_NOCLOCK;
const DEQUEUE_CLASS: c_uint = bindings::RUST_SCHED_PRIORITY_DEQUEUE_CLASS;
const INVALID_FLAGS: c_uint = bindings::RUST_SCHED_PRIORITY_INVALID_FLAGS;

const STAGE_NICE_ENTRY: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_ENTRY;
const STAGE_NICE_NOOP: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_NOOP;
const STAGE_NICE_LOCKED: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_LOCKED;
const STAGE_NICE_RT_ONLY: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_RT_ONLY;
const STAGE_CHANGE_BEGIN_ENTRY: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_ENTRY;
const STAGE_CHANGE_BEGIN_CLOCK: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_CLOCK;
const STAGE_CHANGE_BEGIN_RECORD: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_RECORD;
const STAGE_CHANGE_BEGIN_DEQUEUED: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_DEQUEUED;
const STAGE_CHANGE_BEGIN_COMPLETE: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_COMPLETE;
const STAGE_WEIGHT_ENTRY: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_WEIGHT_ENTRY;
const STAGE_WEIGHT_SELECTED: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_WEIGHT_SELECTED;
const STAGE_WEIGHT_CALLBACK: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_WEIGHT_CALLBACK;
const STAGE_WEIGHT_DIRECT: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_WEIGHT_DIRECT;
const STAGE_WEIGHT_COMPLETE: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_WEIGHT_COMPLETE;
const STAGE_NICE_CHANGED: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_CHANGED;
const STAGE_NICE_EFFECTIVE: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_EFFECTIVE;
const STAGE_CHANGE_END_ENTRY: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_END_ENTRY;
const STAGE_CHANGE_END_CLASS: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_END_CLASS;
const STAGE_CHANGE_END_ENQUEUED: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_END_ENQUEUED;
const STAGE_CHANGE_END_RUNNING: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_END_RUNNING;
const STAGE_CHANGE_END_COMPLETE: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_CHANGE_END_COMPLETE;
const STAGE_NICE_COMPLETE: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_COMPLETE;
const STAGE_NICE_ROLLBACK: u32 = bindings::RUST_SCHED_PRIORITY_STAGE_NICE_ROLLBACK;

#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SCHED_PRIORITY_STAGE_COUNT as usize;
const FAIL_NICE_STATIC: u32 = bindings::RUST_SCHED_PRIORITY_FAIL_NICE_STATIC;
const FAIL_NICE_WEIGHT: u32 = bindings::RUST_SCHED_PRIORITY_FAIL_NICE_WEIGHT;
const FAIL_NICE_EFFECTIVE: u32 = bindings::RUST_SCHED_PRIORITY_FAIL_NICE_EFFECTIVE;

#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
static LAST_TRANSITION: AtomicU32 = AtomicU32::new(0);

fn record(stage: u32) {
    #[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(not(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(failure: u32) -> bool {
    #[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(failure, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST))]
    let _ = failure;
    false
}

/// Resets native scheduler priority-change counters and failure selection.
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_priority_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    LAST_TRANSITION.store(0, Ordering::Relaxed);
}

/// Returns one native scheduler priority-change stage counter.
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_priority_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected scheduler priority-change failures.
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_priority_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one failure for the next matching scheduler priority operation.
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_priority_test_fail_next(failure: c_uint) {
    NEXT_FAILURE.store(failure, Ordering::Release);
}

/// Returns the queued and running state recorded by the last change begin.
#[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_priority_test_last_transition() -> c_uint {
    LAST_TRANSITION.load(Ordering::Acquire)
}

fn dl_policy(policy: c_int) -> bool {
    policy == SCHED_DEADLINE
}

fn rt_policy(policy: c_int) -> bool {
    policy == SCHED_FIFO || policy == SCHED_RR
}

fn idle_policy(policy: c_int) -> bool {
    policy == SCHED_IDLE
}

/// Computes the normal priority from stable policy and priority fields.
///
/// # Safety
///
/// `task` must point to a live C `task_struct` whose policy, real-time
/// priority, and static-priority fields remain stable during this read.
unsafe fn normal_priority(task: *mut Task) -> c_int {
    // SAFETY: The caller pins the live task and its stable scheduling fields.
    let policy = unsafe { bindings::rust_helper_sched_priority_task_policy(task) };
    // SAFETY: The caller pins the live task and its stable scheduling fields.
    let rt_priority = unsafe { bindings::rust_helper_sched_priority_task_rt_priority(task) };
    // SAFETY: The caller pins the live task and its stable scheduling fields.
    let static_prio = unsafe { bindings::rust_helper_sched_priority_task_static_prio(task) };

    if dl_policy(policy) {
        MAX_DL_PRIO - 1
    } else if rt_policy(policy) {
        MAX_RT_PRIO - 1 - rt_priority
    } else {
        static_prio
    }
}

/// Publishes the normal priority and returns the effective task priority.
///
/// # Safety
///
/// `task` must point to a live C `task_struct` and the caller must hold its
/// task runqueue lock under the established scheduler protocol.
unsafe fn effective_priority(task: *mut Task) -> c_int {
    // SAFETY: The runqueue lock stabilizes this task's priority fields.
    let normal = unsafe { normal_priority(task) };
    // SAFETY: The runqueue lock stabilizes the normal-priority field.
    unsafe { bindings::rust_helper_sched_priority_task_set_normal_prio(task, normal) };
    // SAFETY: The runqueue lock stabilizes the current priority field.
    let current = unsafe { bindings::rust_helper_sched_priority_task_prio(task) };

    if current < MAX_RT_PRIO {
        current
    } else {
        normal
    }
}

/// Restores the fields changed by an injected task nice failure.
///
/// # Safety
///
/// `task` must be live, its runqueue lock and matching scheduler change must
/// be held, and the saved values must come from that task before the update.
unsafe fn restore_nice_state(task: *mut Task, static_prio: c_int, prio: c_int, normal_prio: c_int) {
    // SAFETY: The saved static priority belongs to this locked task.
    unsafe { bindings::rust_helper_sched_priority_task_set_static_prio(task, static_prio) };
    // SAFETY: The task is dequeued, so the reweight callback restores the
    // matching class state from the restored static priority.
    unsafe { set_load_weight(task, true) };
    // SAFETY: The matching scheduler change remains active under its lock.
    unsafe { bindings::rust_helper_sched_priority_task_set_prio(task, prio) };
    // SAFETY: The matching scheduler change remains active under its lock.
    unsafe { bindings::rust_helper_sched_priority_task_set_normal_prio(task, normal_prio) };
}

/// Selects and publishes a task load weight.
///
/// # Safety
///
/// `task` must remain live and its runqueue lock must be held. Its policy and
/// static priority must be valid for the retained weight table. When
/// `update_load` is true, the caller must provide the matching dequeue scope
/// required by the task's scheduling class.
#[export]
unsafe extern "C" fn set_load_weight(task: *mut Task, update_load: bool) {
    record(STAGE_WEIGHT_ENTRY);
    // SAFETY: The caller pins the task and stabilizes its scheduling fields.
    let policy = unsafe { bindings::rust_helper_sched_priority_task_policy(task) };
    // SAFETY: The caller pins the task and stabilizes its scheduling fields.
    let static_prio = unsafe { bindings::rust_helper_sched_priority_task_static_prio(task) };

    let (weight, inv_weight) = if idle_policy(policy) {
        (WEIGHT_IDLE, WMULT_IDLE)
    } else {
        let index = static_prio - MAX_RT_PRIO;
        debug_assert!((0..40).contains(&index));
        // SAFETY: The validated static priority selects one retained table
        // entry, and the caller keeps the task and table state live.
        let raw_weight =
            unsafe { bindings::rust_helper_sched_priority_weight(index as c_uint) } as c_ulong;
        // SAFETY: The same validated index selects one inverse-weight entry.
        let inv_weight = unsafe { bindings::rust_helper_sched_priority_wmult(index as c_uint) };
        // SAFETY: The retained scaling primitive accepts this table weight.
        let weight = unsafe { bindings::rust_helper_sched_priority_scale_load(raw_weight) };
        (weight, inv_weight)
    };
    let weight = if idle_policy(policy) {
        // SAFETY: The retained scaling primitive accepts the idle weight
        // constant.
        unsafe { bindings::rust_helper_sched_priority_scale_load(weight) }
    } else {
        weight
    };
    record(STAGE_WEIGHT_SELECTED);

    // SAFETY: The task's scheduling class remains stable under its runqueue
    // lock. The helper may inspect the scheduling class only when the caller
    // permits load publication.
    let has_reweight =
        update_load && unsafe { bindings::rust_helper_sched_priority_has_reweight_task(task) };
    if update_load && has_reweight {
        record(STAGE_WEIGHT_CALLBACK);
        // SAFETY: The task belongs to a live runqueue for its locked duration.
        let rq = unsafe { bindings::rust_helper_sched_priority_task_rq(task) };
        // SAFETY: The runqueue and class are stable under the caller's lock,
        // and Rust selected the callback path for this published weight.
        unsafe { bindings::rust_helper_sched_priority_reweight_task(rq, task, weight, inv_weight) };
    } else {
        record(STAGE_WEIGHT_DIRECT);
        // SAFETY: The caller stabilizes the retained task layout and has
        // selected direct load publication for this weight.
        unsafe { bindings::rust_helper_sched_priority_task_set_weight(task, weight, inv_weight) };
    }
    record(STAGE_WEIGHT_COMPLETE);
}

/// Starts a temporary scheduler-class change under a held runqueue lock.
///
/// # Safety
///
/// `task` must remain live, the caller must hold its task runqueue lock, and
/// `flags` must use supported lower-bit dequeue flags. The returned context
/// must be passed to the matching `sched_change_end()` before that lock is
/// released.
#[export]
unsafe extern "C" fn sched_change_begin(task: *mut Task, flags: c_uint) -> *mut SchedChange {
    record(STAGE_CHANGE_BEGIN_ENTRY);
    // SAFETY: The caller holds the task runqueue lock for this live task.
    let rq = unsafe { bindings::rust_helper_sched_priority_task_rq(task) };
    if flags & INVALID_FLAGS != 0 {
        // SAFETY: This helper emits the original one-shot invalid-flags
        // diagnostic without changing the selected transition.
        unsafe { bindings::rust_helper_sched_priority_warn_invalid_flags() };
    }
    // SAFETY: The caller's runqueue lock satisfies the original assertion.
    unsafe { bindings::rust_helper_sched_priority_assert_rq_held(rq) };

    let mut selected_flags = flags;
    if selected_flags & DEQUEUE_NOCLOCK == 0 {
        // SAFETY: The runqueue is live and locked by the caller.
        unsafe { bindings::rust_helper_sched_priority_update_rq_clock(rq) };
        selected_flags |= DEQUEUE_NOCLOCK;
        record(STAGE_CHANGE_BEGIN_CLOCK);
    }

    if selected_flags & DEQUEUE_CLASS != 0 {
        // SAFETY: The caller owns a class-changing transaction under the
        // runqueue lock, and this helper invokes only the outgoing hook.
        unsafe { bindings::rust_helper_sched_priority_switching_from(rq, task) };
    }

    // SAFETY: The runqueue lock stabilizes the selected class and task fields.
    let class = unsafe { bindings::rust_helper_sched_priority_task_class(task) };
    // SAFETY: The runqueue lock stabilizes task runqueue membership.
    let queued = unsafe { bindings::rust_helper_sched_priority_task_queued(task) };
    // SAFETY: The runqueue lock stabilizes the runqueue donor relation.
    let running = unsafe { bindings::rust_helper_sched_priority_task_current_donor(rq, task) };

    // SAFETY: The retained per-CPU context is live for this lock scope and
    // no nested scheduler change can reuse it before the matching end.
    let context = unsafe { bindings::rust_helper_sched_priority_change_ctx() };
    // SAFETY: The context has exclusive C-layout storage for this transaction.
    unsafe {
        (*context).prio = 0;
        (*context).p = task;
        (*context).class = class;
        (*context).flags = selected_flags as c_int;
        (*context).queued = queued;
        (*context).running = running;
    }

    let mut prio = 0u64;
    if selected_flags & DEQUEUE_CLASS == 0 {
        // SAFETY: The class and task remain stable under the runqueue lock.
        let from_class =
            unsafe { bindings::rust_helper_sched_priority_class_get_prio(rq, task, &mut prio) };
        if !from_class {
            // SAFETY: The runqueue lock stabilizes the task priority field.
            prio = unsafe { bindings::rust_helper_sched_priority_task_prio(task) } as u64;
        }
    }
    // SAFETY: The callback or priority projection above produced the value
    // for this transaction's exclusive context.
    unsafe { (*context).prio = prio };
    #[cfg(CONFIG_SCHED_PRIORITY_CHANGE_STATE_KUNIT_TEST)]
    LAST_TRANSITION.store(
        u32::from(queued) | (u32::from(running) << 1),
        Ordering::Release,
    );
    record(STAGE_CHANGE_BEGIN_RECORD);

    if queued {
        // SAFETY: The task is queued on the locked runqueue and the caller
        // selected the retained dequeue operation.
        unsafe {
            bindings::rust_helper_sched_priority_dequeue_task(rq, task, selected_flags as c_int)
        };
        record(STAGE_CHANGE_BEGIN_DEQUEUED);
    }
    if running {
        // SAFETY: The task is the locked runqueue donor and the caller
        // selected the retained put-prev operation.
        unsafe { bindings::rust_helper_sched_priority_put_prev_task(rq, task) };
    }
    if selected_flags & DEQUEUE_CLASS != 0 {
        // SAFETY: The outgoing class remains installed while this hook runs.
        unsafe { bindings::rust_helper_sched_priority_switched_from(rq, task) };
    }
    record(STAGE_CHANGE_BEGIN_COMPLETE);
    context
}

/// Finishes a temporary scheduler-class change under its held runqueue lock.
///
/// # Safety
///
/// `context` must be the live context returned by the matching
/// `sched_change_begin()`. Its task must remain live and the caller must still
/// hold that task's runqueue lock.
#[export]
unsafe extern "C" fn sched_change_end(context: *mut SchedChange) {
    record(STAGE_CHANGE_END_ENTRY);
    // SAFETY: The matching begin context pins this task for the transaction.
    let task = unsafe { (*context).p };
    // SAFETY: The caller retains the matching task runqueue lock.
    let rq = unsafe { bindings::rust_helper_sched_priority_task_rq(task) };
    // SAFETY: The matching runqueue lock satisfies the original assertion.
    unsafe { bindings::rust_helper_sched_priority_assert_rq_held(rq) };

    // SAFETY: The context flags are copied from a C-layout transaction.
    let flags = unsafe { (*context).flags };
    // SAFETY: The context class is live for this transaction.
    let old_class = unsafe { (*context).class };
    // SAFETY: The runqueue lock stabilizes the current class.
    let new_class = unsafe { bindings::rust_helper_sched_priority_task_class(task) };
    if new_class != old_class && flags & DEQUEUE_CLASS as c_int == 0 {
        // SAFETY: This helper emits the original one-shot class-change
        // diagnostic without changing the selected restore path.
        unsafe { bindings::rust_helper_sched_priority_warn_class_change() };
    }

    if flags & DEQUEUE_CLASS as c_int != 0 {
        record(STAGE_CHANGE_END_CLASS);
        // SAFETY: The caller installed a live new class before ending the
        // transaction and still holds its runqueue lock.
        unsafe { bindings::rust_helper_sched_priority_switching_to(rq, task) };
    }
    // SAFETY: The context owns the original queued classification.
    let queued = unsafe { (*context).queued };
    // SAFETY: The context owns the original running classification.
    let running = unsafe { (*context).running };
    if queued {
        // SAFETY: The task and runqueue are live under their matching lock,
        // and Rust selected the retained enqueue operation.
        unsafe { bindings::rust_helper_sched_priority_enqueue_task(rq, task, flags) };
        record(STAGE_CHANGE_END_ENQUEUED);
    }
    if running {
        // SAFETY: The task and runqueue are live under their matching lock,
        // and Rust selected the retained set-next operation.
        unsafe { bindings::rust_helper_sched_priority_set_next_task(rq, task) };
        record(STAGE_CHANGE_END_RUNNING);
    }

    if flags & DEQUEUE_CLASS as c_int != 0 {
        // SAFETY: The new class and task remain live under the runqueue lock.
        unsafe { bindings::rust_helper_sched_priority_switched_to(rq, task) };
        if queued {
            // SAFETY: The restored queued task is live on the locked runqueue;
            // Rust requests the original zero-flag wakeup-preemption decision.
            unsafe { bindings::rust_helper_sched_priority_wakeup_preempt(rq, task, 0) };
        }
        if running {
            // SAFETY: Both class pointers are live for the transaction.
            let degraded =
                unsafe { bindings::rust_helper_sched_priority_class_above(old_class, new_class) };
            if degraded {
                // SAFETY: The runqueue remains live and locked for this class
                // degradation decision.
                unsafe { bindings::rust_helper_sched_priority_resched_curr(rq) };
            }
        }
    } else {
        // SAFETY: The old priority came from this context, the task remains
        // live, and its class callback ABI remains stable under the lock.
        unsafe { bindings::rust_helper_sched_priority_prio_changed(rq, task, (*context).prio) };
    }
    record(STAGE_CHANGE_END_COMPLETE);
}

/// Updates a task's nice value through the complete priority-change state.
///
/// # Safety
///
/// `task` must remain live through the locked update. Its runqueue must obey
/// the established scheduler lifetime and locking protocol, and callers must
/// not hold its runqueue or PI lock across this entry.
#[export]
unsafe extern "C" fn set_user_nice(task: *mut Task, nice: c_long) {
    record(STAGE_NICE_ENTRY);
    // SAFETY: The caller keeps the task live for the complete update.
    let current_nice = unsafe { bindings::rust_helper_sched_priority_task_nice(task) } as c_long;
    if current_nice == nice || !(MIN_NICE..=MAX_NICE).contains(&nice) {
        record(STAGE_NICE_NOOP);
        return;
    }

    let mut rf = MaybeUninit::<RqFlags>::uninit();
    // SAFETY: The helper acquires the task runqueue lock and initializes rf.
    let rq = unsafe { bindings::rust_helper_sched_priority_task_rq_lock(task, rf.as_mut_ptr()) };
    record(STAGE_NICE_LOCKED);
    // SAFETY: The task runqueue lock stabilizes its scheduling policy.
    let policy = unsafe { bindings::rust_helper_sched_priority_task_policy(task) };

    if dl_policy(policy) || rt_policy(policy) {
        if inject_failure(FAIL_NICE_STATIC) {
            record(STAGE_NICE_ROLLBACK);
            // SAFETY: This releases the runqueue lock acquired above.
            unsafe {
                bindings::rust_helper_sched_priority_task_rq_unlock(rq, task, rf.as_mut_ptr())
            };
            return;
        }
        // SAFETY: The runqueue lock stabilizes this task's static priority.
        let old_static = unsafe { bindings::rust_helper_sched_priority_task_static_prio(task) };
        // SAFETY: The runqueue lock stabilizes the retained static-priority
        // field and the validated nice value maps to a legal priority.
        unsafe {
            bindings::rust_helper_sched_priority_task_set_static_prio(
                task,
                nice as c_int + DEFAULT_PRIO,
            )
        };
        record(STAGE_NICE_RT_ONLY);
        if inject_failure(FAIL_NICE_WEIGHT) {
            // SAFETY: The failed RT/DL update changed only static priority,
            // and the same task remains protected by the runqueue lock.
            unsafe { bindings::rust_helper_sched_priority_task_set_static_prio(task, old_static) };
            record(STAGE_NICE_ROLLBACK);
            // SAFETY: This releases the runqueue lock acquired above.
            unsafe {
                bindings::rust_helper_sched_priority_task_rq_unlock(rq, task, rf.as_mut_ptr())
            };
            return;
        }
        // SAFETY: This releases the runqueue lock acquired above.
        unsafe { bindings::rust_helper_sched_priority_task_rq_unlock(rq, task, rf.as_mut_ptr()) };
        record(STAGE_NICE_COMPLETE);
        return;
    }

    // SAFETY: The task runqueue lock stabilizes every saved field below.
    let old_static = unsafe { bindings::rust_helper_sched_priority_task_static_prio(task) };
    // SAFETY: The task runqueue lock stabilizes the saved effective priority.
    let old_prio = unsafe { bindings::rust_helper_sched_priority_task_prio(task) };
    // SAFETY: The task runqueue lock stabilizes the saved normal priority.
    let old_normal = unsafe { bindings::rust_helper_sched_priority_task_normal_prio(task) };

    // SAFETY: The runqueue lock and live task satisfy the direct entry
    // contract, and this call owns the matching begin/end transaction.
    let context = unsafe { sched_change_begin(task, DEQUEUE_SAVE) };
    if inject_failure(FAIL_NICE_STATIC) {
        record(STAGE_NICE_ROLLBACK);
        // SAFETY: No visible task state changed after begin, so ending the
        // matching transaction restores the original runqueue state.
        unsafe { sched_change_end(context) };
        // SAFETY: This releases the runqueue lock acquired above after the
        // matching scheduler change has ended.
        unsafe { bindings::rust_helper_sched_priority_task_rq_unlock(rq, task, rf.as_mut_ptr()) };
        return;
    }

    // SAFETY: The task is dequeued by the active scheduler change and the
    // validated nice value maps to a legal static priority.
    unsafe {
        bindings::rust_helper_sched_priority_task_set_static_prio(
            task,
            nice as c_int + DEFAULT_PRIO,
        )
    };
    // SAFETY: The active scheduler change provides the dequeue scope required
    // by the selected weight-update path.
    unsafe { set_load_weight(task, true) };
    record(STAGE_NICE_CHANGED);
    if inject_failure(FAIL_NICE_WEIGHT) {
        // SAFETY: The matching change is active under the task runqueue lock,
        // so restoring the saved state restores both task and class weights.
        unsafe { restore_nice_state(task, old_static, old_prio, old_normal) };
        record(STAGE_NICE_ROLLBACK);
        // SAFETY: The matching change ends before the runqueue lock releases.
        unsafe { sched_change_end(context) };
        // SAFETY: This releases the matching task runqueue lock.
        unsafe { bindings::rust_helper_sched_priority_task_rq_unlock(rq, task, rf.as_mut_ptr()) };
        return;
    }

    // SAFETY: The task is dequeued, its policy and static priority are
    // published, and the runqueue lock stabilizes its priority fields.
    let effective = unsafe { effective_priority(task) };
    // SAFETY: The active scheduler change and runqueue lock stabilize the
    // task's effective priority field.
    unsafe { bindings::rust_helper_sched_priority_task_set_prio(task, effective) };
    record(STAGE_NICE_EFFECTIVE);
    if inject_failure(FAIL_NICE_EFFECTIVE) {
        // SAFETY: The matching change is active under the task runqueue lock,
        // so restoring the saved state restores the visible priority change.
        unsafe { restore_nice_state(task, old_static, old_prio, old_normal) };
        record(STAGE_NICE_ROLLBACK);
        // SAFETY: The matching change ends before the runqueue lock releases.
        unsafe { sched_change_end(context) };
        // SAFETY: This releases the matching task runqueue lock.
        unsafe { bindings::rust_helper_sched_priority_task_rq_unlock(rq, task, rf.as_mut_ptr()) };
        return;
    }

    // SAFETY: The matching change owns the dequeue scope and must end before
    // the runqueue lock is released.
    unsafe { sched_change_end(context) };
    // SAFETY: This releases the task runqueue lock acquired above.
    unsafe { bindings::rust_helper_sched_priority_task_rq_unlock(rq, task, rf.as_mut_ptr()) };
    record(STAGE_NICE_COMPLETE);
}
