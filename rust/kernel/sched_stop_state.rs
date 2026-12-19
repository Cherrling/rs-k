// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler stop-task creation, runnable classification, and class
//! callbacks.
//!
//! Rust directly defines stop-task installation order, runnable admission,
//! task selection, enqueue and dequeue accounting, execution start,
//! scheduling completion, fatal invariants, and callback return decisions.
//! C retains scheduler, task, runqueue, and class layouts, scheduling policy
//! admission, the persistent lockdep key, class tables, clocks, accounting
//! primitives, diagnostics, and complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use core::ptr::null_mut;
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use macros::export;

type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type TaskStruct = bindings::task_struct;

const ENTRY_SET_STOP: u32 = 1;
const ENTRY_RUNNABLE: u32 = 2;
const ENTRY_SELECT_RQ: u32 = 3;
const ENTRY_BALANCE: u32 = 4;
const ENTRY_WAKE_PREEMPT: u32 = 5;
const ENTRY_SET_NEXT: u32 = 6;
const ENTRY_PUT_PREV: u32 = 7;
const ENTRY_PICK: u32 = 8;
const ENTRY_ENQUEUE: u32 = 9;
const ENTRY_DEQUEUE: u32 = 10;
const ENTRY_TASK_TICK: u32 = 11;
const ENTRY_SWITCHING: u32 = 12;
const ENTRY_PRIO: u32 = 13;
const ENTRY_UPDATE_CURR: u32 = 14;
const ENTRY_YIELD: u32 = 15;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

const SETUP_SCHEDULER: u32 = bindings::RUST_SCHED_STOP_SETUP_SCHEDULER;
const SETUP_STOP_CLASS: u32 = bindings::RUST_SCHED_STOP_SETUP_STOP_CLASS;
const SETUP_PI_CLASS: u32 = bindings::RUST_SCHED_STOP_SETUP_PI_CLASS;
const SETUP_PUBLISH: u32 = bindings::RUST_SCHED_STOP_SETUP_PUBLISH;
const SETUP_RT_CLASS: u32 = bindings::RUST_SCHED_STOP_SETUP_RT_CLASS;
const SETUP_STEP_COUNT: usize = bindings::RUST_SCHED_STOP_SETUP_STEP_COUNT as usize;

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
const PRIO_RETURN: u32 = bindings::RUST_SCHED_STOP_PRIO_RETURN;
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
const PRIO_BUG: u32 = bindings::RUST_SCHED_STOP_PRIO_BUG;

const ACCOUNT_COUNT: c_uint = 1;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    SetStop = ENTRY_SET_STOP,
    Runnable = ENTRY_RUNNABLE,
    SelectRq = ENTRY_SELECT_RQ,
    Balance = ENTRY_BALANCE,
    WakePreempt = ENTRY_WAKE_PREEMPT,
    SetNext = ENTRY_SET_NEXT,
    PutPrev = ENTRY_PUT_PREV,
    Pick = ENTRY_PICK,
    Enqueue = ENTRY_ENQUEUE,
    Dequeue = ENTRY_DEQUEUE,
    TaskTick = ENTRY_TASK_TICK,
    Switching = ENTRY_SWITCHING,
    Prio = ENTRY_PRIO,
    UpdateCurr = ENTRY_UPDATE_CURR,
    Yield = ENTRY_YIELD,
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 15;
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    crate::task::Task::current_raw() as usize
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SCHED_STOP_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return false;
    }
    if FAIL_TASK.load(Ordering::Relaxed) != current_task_address()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry as u32
    {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_SCHED_STOP_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: u32) -> bool {
    false
}

fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(value: u32) -> Option<Self> {
        let entry = match value {
            ENTRY_SET_STOP => Self::SetStop,
            ENTRY_RUNNABLE => Self::Runnable,
            ENTRY_SELECT_RQ => Self::SelectRq,
            ENTRY_BALANCE => Self::Balance,
            ENTRY_WAKE_PREEMPT => Self::WakePreempt,
            ENTRY_SET_NEXT => Self::SetNext,
            ENTRY_PUT_PREV => Self::PutPrev,
            ENTRY_PICK => Self::Pick,
            ENTRY_ENQUEUE => Self::Enqueue,
            ENTRY_DEQUEUE => Self::Dequeue,
            ENTRY_TASK_TICK => Self::TaskTick,
            ENTRY_SWITCHING => Self::Switching,
            ENTRY_PRIO => Self::Prio,
            ENTRY_UPDATE_CURR => Self::UpdateCurr,
            ENTRY_YIELD => Self::Yield,
            _ => return None,
        };
        Some(entry)
    }
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn runnable_plan(has_stop: bool, queued: bool) -> bool {
    has_stop && queued
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn pick_plan(has_stop: bool, queued: bool) -> bool {
    runnable_plan(has_stop, queued)
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn prio_plan(prio: c_int, oldprio: u64) -> u32 {
    if prio as u64 == oldprio {
        PRIO_RETURN
    } else {
        PRIO_BUG
    }
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn account_plan(dequeue: bool) -> bindings::rust_sched_stop_account_plan {
    if dequeue {
        bindings::rust_sched_stop_account_plan {
            delta: -1,
            subtract: true,
            returns_true: true,
        }
    } else {
        bindings::rust_sched_stop_account_plan {
            delta: 1,
            subtract: false,
            returns_true: false,
        }
    }
}

fn setup_steps(install: bool, restore_old: bool) -> ([u32; SETUP_STEP_COUNT], usize) {
    let mut steps = [0; SETUP_STEP_COUNT];
    let mut count = 0;

    if install {
        steps[count] = SETUP_SCHEDULER;
        count += 1;
        steps[count] = SETUP_STOP_CLASS;
        count += 1;
        steps[count] = SETUP_PI_CLASS;
        count += 1;
    }
    steps[count] = SETUP_PUBLISH;
    count += 1;
    if restore_old {
        steps[count] = SETUP_RT_CLASS;
        count += 1;
    }

    (steps, count)
}

fn stop_is_runnable(rq: *mut Rq) -> bool {
    // SAFETY: The scheduler caller owns a live runqueue, and the short-circuit
    // below avoids the queued-state query when no stop task is installed.
    let stop = unsafe { bindings::rust_helper_sched_stop_rq_stop(rq) };
    if stop.is_null() {
        return false;
    }
    // SAFETY: A non-null installed pointer identifies the caller's live stop
    // task while the retained scheduler lock protects queue state.
    unsafe { bindings::rust_helper_sched_stop_task_on_rq_queued(stop) }
}

/// Installs or removes a per-CPU stop task.
///
/// # Safety
///
/// `cpu` must identify a possible CPU. A non-null `stop` must point to a live
/// task that remains valid through scheduler-policy admission and publication.
#[export]
unsafe extern "C" fn sched_set_stop_task(cpu: c_int, stop: *mut TaskStruct) {
    if !admit(Entry::SetStop) || !progress(Entry::SetStop) {
        return;
    }

    // Read the old pointer before any candidate task mutation, as required by
    // the original replacement protocol.
    // SAFETY: The caller provides a possible CPU, and this helper retains the
    // per-CPU runqueue projection and stop-pointer read.
    let old_stop = unsafe { bindings::rust_helper_sched_stop_cpu_rq_stop(cpu) };
    let (steps, count) = setup_steps(!stop.is_null(), !old_stop.is_null());

    for &step in &steps[..count] {
        match step {
            SETUP_SCHEDULER => {
                // SAFETY: A non-null candidate task was admitted by the setup
                // plan and remains owned by this installation operation.
                unsafe { bindings::rust_helper_sched_stop_set_fifo_policy(stop) };
            }
            SETUP_STOP_CLASS => {
                // SAFETY: The same admitted candidate task is live here.
                unsafe { bindings::rust_helper_sched_stop_set_stop_class(stop) };
            }
            SETUP_PI_CLASS => {
                // SAFETY: The same admitted candidate task is live here, and
                // the helper retains the persistent lockdep class key.
                unsafe { bindings::rust_helper_sched_stop_set_pi_lock_class(stop) };
            }
            SETUP_PUBLISH => {
                // SAFETY: The caller's possible CPU owns the published
                // runqueue pointer, and either pointer value was admitted.
                unsafe { bindings::rust_helper_sched_stop_set_cpu_rq_stop(cpu, stop) };
            }
            SETUP_RT_CLASS => {
                // SAFETY: A non-null old stop task was live when sampled and
                // remains owned by the replacement protocol.
                unsafe { bindings::rust_helper_sched_stop_set_rt_class(old_stop) };
            }
            _ => {}
        }
    }

    complete(Entry::SetStop);
}

/// Reports whether the runqueue has a queued stop task.
///
/// # Safety
///
/// `rq` must be a live scheduler runqueue whose stop pointer and task queue
/// state are stable under the caller's scheduler ownership.
#[export]
unsafe extern "C" fn sched_stop_runnable(rq: *mut Rq) -> bool {
    if !admit(Entry::Runnable) || !progress(Entry::Runnable) {
        return false;
    }

    let runnable = stop_is_runnable(rq);
    complete(Entry::Runnable);
    runnable
}

/// Keeps a stop task on its assigned CPU.
///
/// # Safety
///
/// `task` must point to a live task whose CPU relation is stable under the
/// retained `pi_lock` ownership of the selection caller.
#[export]
unsafe extern "C" fn select_task_rq_stop(
    task: *mut TaskStruct,
    cpu: c_int,
    _flags: c_int,
) -> c_int {
    if !admit(Entry::SelectRq) || !progress(Entry::SelectRq) {
        return cpu;
    }

    // SAFETY: The selection caller owns the live task's CPU relation.
    let selected = unsafe { bindings::rust_helper_sched_stop_task_cpu(task) };
    complete(Entry::SelectRq);
    selected
}

/// Reports whether a stop runqueue can balance.
///
/// # Safety
///
/// `rq` must be live under the caller's scheduler lock. `rf` is retained by
/// the class ABI and is unused by the stop balancing contract.
#[export]
unsafe extern "C" fn balance_stop(rq: *mut Rq, _rf: *mut RqFlags) -> c_int {
    if !admit(Entry::Balance) || !progress(Entry::Balance) {
        return 0;
    }

    // SAFETY: The balancing caller owns the live runqueue.
    let runnable = unsafe { sched_stop_runnable(rq) };
    complete(Entry::Balance);
    c_int::from(runnable)
}

/// Retains the stop class's no-preemption callback contract.
///
/// # Safety
///
/// Scheduler transition ownership must protect `rq` and `task` when supplied,
/// although this callback intentionally performs no access to either object.
#[export]
unsafe extern "C" fn wakeup_preempt_stop(_rq: *mut Rq, _task: *mut TaskStruct, _flags: c_int) {
    if !admit(Entry::WakePreempt) || !progress(Entry::WakePreempt) {
        return;
    }
    complete(Entry::WakePreempt);
}

/// Records the stop task's execution start when it becomes current.
///
/// # Safety
///
/// `rq` and `task` must be live scheduler objects under retained transition
/// ownership.
#[export]
unsafe extern "C" fn set_next_task_stop(rq: *mut Rq, task: *mut TaskStruct, _first: bool) {
    if !admit(Entry::SetNext) || !progress(Entry::SetNext) {
        return;
    }

    // SAFETY: The transition caller owns the live runqueue clock state.
    let now = unsafe { bindings::rust_helper_sched_stop_rq_clock_task(rq) };
    // SAFETY: The transition caller owns the live stop task's entity state.
    unsafe { bindings::rust_helper_sched_stop_set_exec_start(task, now) };
    complete(Entry::SetNext);
}

/// Completes the common runtime accounting before the stop task leaves.
///
/// # Safety
///
/// `rq` must remain live under the caller's runqueue lock or transition
/// ownership.
#[export]
unsafe extern "C" fn put_prev_task_stop(
    rq: *mut Rq,
    _prev: *mut TaskStruct,
    _next: *mut TaskStruct,
) {
    if !admit(Entry::PutPrev) || !progress(Entry::PutPrev) {
        return;
    }

    // SAFETY: The leaving-task caller owns the live runqueue accounting.
    unsafe { bindings::rust_helper_sched_stop_update_curr_common(rq) };
    complete(Entry::PutPrev);
}

/// Picks the queued stop task, or returns null when it is not runnable.
///
/// # Safety
///
/// `rq` must be live under the caller's scheduler pick ownership.
#[export]
unsafe extern "C" fn pick_task_stop(rq: *mut Rq, _rf: *mut RqFlags) -> *mut TaskStruct {
    if !admit(Entry::Pick) || !progress(Entry::Pick) {
        return null_mut();
    }

    // SAFETY: The pick caller owns the live runqueue.
    if !unsafe { sched_stop_runnable(rq) } {
        complete(Entry::Pick);
        return null_mut();
    }

    // SAFETY: This second read preserves the original pick order for the live
    // runqueue under scheduler pick ownership.
    let stop = unsafe { bindings::rust_helper_sched_stop_rq_stop(rq) };
    complete(Entry::Pick);
    stop
}

/// Adds one runnable stop task to the runqueue accounting.
///
/// # Safety
///
/// `rq` must be live under the caller's scheduler enqueue ownership.
#[export]
unsafe extern "C" fn enqueue_task_stop(rq: *mut Rq, _task: *mut TaskStruct, _flags: c_int) {
    if !admit(Entry::Enqueue) || !progress(Entry::Enqueue) {
        return;
    }

    // SAFETY: The runqueue stays live under scheduler enqueue ownership.
    unsafe { bindings::rust_helper_sched_stop_add_nr_running(rq, ACCOUNT_COUNT) };
    complete(Entry::Enqueue);
}

/// Subtracts one runnable stop task from the runqueue accounting.
///
/// # Safety
///
/// `rq` must be live under the caller's scheduler dequeue ownership.
#[export]
unsafe extern "C" fn dequeue_task_stop(rq: *mut Rq, _task: *mut TaskStruct, _flags: c_int) -> bool {
    if !admit(Entry::Dequeue) || !progress(Entry::Dequeue) {
        return true;
    }

    // SAFETY: The runqueue stays live under scheduler dequeue ownership.
    unsafe { bindings::rust_helper_sched_stop_sub_nr_running(rq, ACCOUNT_COUNT) };
    complete(Entry::Dequeue);
    true
}

/// Retains the stop class's empty scheduler-tick callback contract.
///
/// # Safety
///
/// The scheduler tick caller owns `rq` and `curr`, although this callback
/// intentionally performs no access to either object.
#[export]
unsafe extern "C" fn task_tick_stop(_rq: *mut Rq, _curr: *mut TaskStruct, _queued: c_int) {
    if !admit(Entry::TaskTick) || !progress(Entry::TaskTick) {
        return;
    }
    complete(Entry::TaskTick);
}

/// Enforces the impossible scheduling-class transition invariant.
///
/// # Safety
///
/// The caller must own a legal scheduler transition for the live runqueue.
#[export]
unsafe extern "C" fn switching_to_stop(_rq: *mut Rq, _task: *mut TaskStruct) {
    if !admit(Entry::Switching) || !progress(Entry::Switching) {
        return;
    }

    // SAFETY: Reaching this transition is forbidden by the retained scheduler
    // class contract, and the helper reports the fatal invariant.
    unsafe { bindings::rust_helper_sched_stop_bug() };
}

/// Enforces the unchanged stop-task priority invariant.
///
/// # Safety
///
/// `task` must be the live stop task under scheduler transition ownership.
#[export]
unsafe extern "C" fn prio_changed_stop(_rq: *mut Rq, task: *mut TaskStruct, oldprio: u64) {
    if !admit(Entry::Prio) || !progress(Entry::Prio) {
        return;
    }

    // SAFETY: The transition caller owns the live task priority.
    let prio = unsafe { bindings::rust_helper_sched_stop_task_prio(task) };
    if prio as u64 == oldprio {
        complete(Entry::Prio);
        return;
    }

    // SAFETY: A changed stop-task priority violates the scheduling-class
    // contract, and the helper reports the fatal invariant.
    unsafe { bindings::rust_helper_sched_stop_bug() };
}

/// Retains the stop class's empty current-task update callback contract.
///
/// # Safety
///
/// The runqueue caller owns `rq`, although this callback intentionally
/// performs no access to it.
#[export]
unsafe extern "C" fn update_curr_stop(_rq: *mut Rq) {
    if !admit(Entry::UpdateCurr) || !progress(Entry::UpdateCurr) {
        return;
    }
    complete(Entry::UpdateCurr);
}

/// Enforces the stop task's no-yield invariant.
///
/// # Safety
///
/// The caller must own a legal scheduler yield for the live runqueue.
#[export]
unsafe extern "C" fn yield_task_stop(_rq: *mut Rq) {
    if !admit(Entry::Yield) || !progress(Entry::Yield) {
        return;
    }

    // SAFETY: A stop task cannot yield by contract, and the helper reports
    // the fatal invariant.
    unsafe { bindings::rust_helper_sched_stop_bug() };
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    CAPTURE_ACTIVE.store(true, Ordering::Release);
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Clears all focused counters and armed failure state.
#[export]
extern "C" fn rust_sched_stop_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Selects unrestricted or current-task-isolated observation.
#[export]
extern "C" fn rust_sched_stop_test_scope(isolated: bool) {
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
    if isolated {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    } else {
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Opens or closes an explicit production-call observation window.
#[export]
extern "C" fn rust_sched_stop_test_capture(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure for the current task.
#[export]
extern "C" fn rust_sched_stop_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_sched_stop_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_sched_stop_test_count(entry: u32, stage: u32) -> u32 {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or observation state remains.
#[export]
extern "C" fn rust_sched_stop_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
        && !CAPTURE_ACTIVE.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. The focused
/// path consumes that failure before any argument dereference or mutation.
#[export]
unsafe extern "C" fn rust_sched_stop_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_ACTIVE.store(true, Ordering::Release);
    // SAFETY: The caller armed an early failure. Every listed path returns at
    // admission or progress before reading or changing its null arguments.
    unsafe {
        match entry {
            Entry::SetStop => sched_set_stop_task(0, null_mut()),
            Entry::Runnable => {
                let _ = sched_stop_runnable(null_mut());
            }
            Entry::SelectRq => {
                let _ = select_task_rq_stop(null_mut(), 17, 0);
            }
            Entry::Balance => {
                let _ = balance_stop(null_mut(), null_mut());
            }
            Entry::WakePreempt => {
                wakeup_preempt_stop(null_mut(), null_mut(), 0);
            }
            Entry::SetNext => {
                set_next_task_stop(null_mut(), null_mut(), false);
            }
            Entry::PutPrev => {
                put_prev_task_stop(null_mut(), null_mut(), null_mut());
            }
            Entry::Pick => {
                let _ = pick_task_stop(null_mut(), null_mut());
            }
            Entry::Enqueue => {
                enqueue_task_stop(null_mut(), null_mut(), 0);
            }
            Entry::Dequeue => {
                let _ = dequeue_task_stop(null_mut(), null_mut(), 0);
            }
            Entry::TaskTick => {
                task_tick_stop(null_mut(), null_mut(), 0);
            }
            Entry::Switching => {
                switching_to_stop(null_mut(), null_mut());
            }
            Entry::Prio => {
                prio_changed_stop(null_mut(), null_mut(), 0);
            }
            Entry::UpdateCurr => {
                update_curr_stop(null_mut());
            }
            Entry::Yield => {
                yield_task_stop(null_mut());
            }
        }
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Observes every entry and stage through the shared synthetic state path.
#[export]
extern "C" fn rust_sched_stop_test_observe_all() {
    for entry in [
        Entry::SetStop,
        Entry::Runnable,
        Entry::SelectRq,
        Entry::Balance,
        Entry::WakePreempt,
        Entry::SetNext,
        Entry::PutPrev,
        Entry::Pick,
        Entry::Enqueue,
        Entry::Dequeue,
        Entry::TaskTick,
        Entry::Switching,
        Entry::Prio,
        Entry::UpdateCurr,
        Entry::Yield,
    ] {
        observe_synthetic(entry);
    }
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Writes the ordered stop-task installation plan and returns its step count.
///
/// # Safety
///
/// `steps` must be null or point to writable storage for six `u32` values.
#[export]
unsafe extern "C" fn rust_sched_stop_test_setup_plan(
    install: bool,
    restore_old: bool,
    steps: *mut u32,
) -> u32 {
    let (planned, count) = setup_steps(install, restore_old);
    if steps.is_null() {
        return 0;
    }
    for (index, value) in planned.iter().take(count).enumerate() {
        // SAFETY: The caller supplies six writable elements and `count` is at
        // most six.
        unsafe { core::ptr::write(steps.add(index), *value) };
    }
    count as u32
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Computes explicit runnable admission from pointer presence and queue state.
#[export]
extern "C" fn rust_sched_stop_test_runnable_plan(has_stop: bool, queued: bool) -> bool {
    runnable_plan(has_stop, queued)
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Computes explicit stop-task pick admission.
#[export]
extern "C" fn rust_sched_stop_test_pick_plan(has_stop: bool, queued: bool) -> bool {
    pick_plan(has_stop, queued)
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Computes the unchanged-priority or fatal return decision.
#[export]
extern "C" fn rust_sched_stop_test_prio_plan(prio: c_int, oldprio: u64) -> u32 {
    prio_plan(prio, oldprio)
}

#[cfg(CONFIG_SCHED_STOP_STATE_KUNIT_TEST)]
/// Returns the signed accounting delta and dequeue completion decision.
#[export]
extern "C" fn rust_sched_stop_test_account_plan(
    dequeue: bool,
) -> bindings::rust_sched_stop_account_plan {
    account_plan(dequeue)
}
