// SPDX-License-Identifier: GPL-2.0-only

//! Native real-time group bandwidth state.
//!
//! Rust directly defines group admission, runtime configuration, timer startup,
//! runtime borrowing selection, period replenishment, runtime-excess handling,
//! runtime accounting, and attach admission. C keeps the shared layouts,
//! hierarchy walk, borrowing distribution, runqueue and raw locks, timer
//! mechanics, enqueue operations, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_long};
use macros::export;

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type RtBandwidth = bindings::rt_bandwidth;
type RtRq = bindings::rt_rq;
type RqFlags = bindings::rq_flags;
type Task = bindings::task_struct;
type TaskGroup = bindings::task_group;

const RUNTIME_INF: u64 = u64::MAX;
const NSEC_PER_USEC: u64 = 1_000;
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);

const EXCEED_KEEP: u32 = bindings::RUST_RTG_EXCEED_KEEP;
const EXCEED_THROTTLE: u32 = bindings::RUST_RTG_EXCEED_THROTTLE;
const EXCEED_ZERO_RUNTIME: u32 = bindings::RUST_RTG_EXCEED_ZERO_RUNTIME;
const EXCEED_REQUEUE: u32 = bindings::RUST_RTG_EXCEED_REQUEUE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    StartDecision = 1,
    StartCommit = 2,
    BalanceDecision = 3,
    BalanceCommit = 4,
    PeriodEntry = 5,
    PeriodSkip = 6,
    PeriodRuntime = 7,
    PeriodUnthrottle = 8,
    PeriodEnqueue = 9,
    PeriodIdle = 10,
    ExceedEntry = 11,
    ExceedThrottled = 12,
    ExceedBalance = 13,
    ExceedZeroRuntime = 14,
    ExceedCommit = 15,
    AccountEntry = 16,
    SchedulableEntry = 17,
    SchedulableRuntime = 18,
    SchedulableTotal = 19,
    SchedulableChildren = 20,
    ConfigEntry = 21,
    ConfigValidate = 22,
    ConfigSchedulable = 23,
    ConfigCommit = 24,
    AttachEntry = 25,
    AttachDecision = 26,
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
const STAGE_COUNT: usize = 27;
#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_SCHED_RT_GROUP_KUNIT_TEST))]
    let _ = stage;
}

fn rt_rq_throttled(throttled: bool, boosted: bool) -> bool {
    throttled && !boosted
}

fn balance_needed(share: bool, time: u64, runtime: u64) -> bool {
    share && time > runtime
}

fn exceeded_action(
    throttled: bool,
    boosted: bool,
    runtime: u64,
    period: u64,
    time: u64,
    pool_runtime: u64,
) -> u32 {
    if throttled {
        return if boosted {
            EXCEED_KEEP
        } else {
            EXCEED_THROTTLE
        };
    }
    if runtime >= period || time <= runtime {
        return EXCEED_KEEP;
    }
    if pool_runtime == 0 {
        EXCEED_ZERO_RUNTIME
    } else {
        EXCEED_THROTTLE | EXCEED_REQUEUE
    }
}

fn set_valid(root: bool, period: u64, runtime: u64, max_runtime: u64) -> bool {
    !(root && runtime == 0) && period != 0 && (runtime == RUNTIME_INF || runtime <= max_runtime)
}

fn can_attach(group_enabled: bool, rt_task: bool, group_runtime: u64) -> bool {
    !(group_enabled && rt_task && group_runtime == 0)
}

#[repr(C)]
struct SchedulableData {
    tg: *mut TaskGroup,
    period: u64,
    runtime: u64,
}

/// Checks one real-time group against its hierarchy budget.
///
/// # Safety
///
/// `data` must point to a live `SchedulableData` value during the callback.
#[export]
unsafe extern "C" fn tg_rt_schedulable(tg: *mut TaskGroup, data: *mut core::ffi::c_void) -> c_int {
    record(Stage::SchedulableEntry);
    // SAFETY: The hierarchy walker passes a SchedulableData pointer.
    let data = unsafe { &*(data.cast::<SchedulableData>()) };
    // SAFETY: The callback receives a live task group under the hierarchy walk.
    let rt_b = unsafe { bindings::rust_helper_rtg_tg_bandwidth(tg) };
    // SAFETY: Group bandwidth storage remains live under the hierarchy walk.
    let mut period = unsafe { bindings::rust_helper_rtg_bandwidth_period(rt_b) };
    // SAFETY: Group bandwidth storage remains live under the hierarchy walk.
    let mut runtime = unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) };

    if tg == data.tg {
        period = data.period;
        runtime = data.runtime;
    }

    if runtime > period && runtime != RUNTIME_INF {
        return EINVAL;
    }

    // SAFETY: The global bandwidth state is readable.
    let enabled = unsafe { bindings::rust_helper_rtg_enabled() };
    // SAFETY: Group bandwidth storage remains live under the walk.
    let old_runtime = unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) };
    // SAFETY: The task list is readable under the hierarchy walk.
    let has_rt_tasks = unsafe { bindings::rust_helper_rtg_tg_has_rt_tasks(tg) };
    if enabled && runtime == 0 && old_runtime != 0 && has_rt_tasks {
        return EBUSY;
    }

    // SAFETY: The ratio helper only performs arithmetic.
    let total = unsafe { bindings::rust_helper_rtg_to_ratio(period, runtime) };
    record(Stage::SchedulableRuntime);
    // SAFETY: The global ratio helper only reads global policy.
    if total > unsafe { bindings::rust_helper_rtg_global_ratio() } {
        return EINVAL;
    }
    record(Stage::SchedulableTotal);

    // SAFETY: The hierarchy walk keeps the child list live.
    let mut child = unsafe { bindings::rust_helper_rtg_first_child(tg) };
    let mut sum: u64 = 0;
    while !child.is_null() {
        // SAFETY: The child remains live under the hierarchy walk.
        let child_b = unsafe { bindings::rust_helper_rtg_tg_bandwidth(child) };
        // SAFETY: Child bandwidth storage remains live under the walk.
        let mut child_period = unsafe { bindings::rust_helper_rtg_bandwidth_period(child_b) };
        // SAFETY: Child bandwidth storage remains live under the walk.
        let mut child_runtime = unsafe { bindings::rust_helper_rtg_bandwidth_runtime(child_b) };

        if child == data.tg {
            child_period = data.period;
            child_runtime = data.runtime;
        }

        // SAFETY: The ratio helper only performs arithmetic.
        sum = sum.wrapping_add(unsafe {
            bindings::rust_helper_rtg_to_ratio(child_period, child_runtime)
        });
        // SAFETY: The hierarchy walk keeps the next pointer live.
        child = unsafe { bindings::rust_helper_rtg_next_child(tg, child) };
    }
    record(Stage::SchedulableChildren);

    if sum > total {
        EINVAL
    } else {
        0
    }
}

/// Runs real-time group schedulability admission.
///
/// # Safety
///
/// `tg` must remain live while its hierarchy is walked.
#[export]
unsafe extern "C" fn __rt_schedulable(tg: *mut TaskGroup, period: u64, runtime: u64) -> c_int {
    record(Stage::ConfigSchedulable);
    let mut data = SchedulableData {
        tg,
        period,
        runtime,
    };
    // SAFETY: The helper holds RCU across the callback and data remains live.
    unsafe { bindings::rust_helper_rtg_schedulable_walk(tg, core::ptr::from_mut(&mut data).cast()) }
}

/// Starts a real-time bandwidth period if it is inactive.
///
/// # Safety
///
/// `rt_b` must remain live.
#[export]
unsafe extern "C" fn do_start_rt_bandwidth(rt_b: *mut RtBandwidth) {
    record(Stage::StartDecision);
    // SAFETY: The caller supplies a live bandwidth object.
    unsafe { bindings::rust_helper_rtg_lock(rt_b) };
    // SAFETY: The bandwidth lock protects period-active state.
    if !unsafe { bindings::rust_helper_rtg_bandwidth_active(rt_b) } {
        // SAFETY: This atomically publishes active state and starts the timer.
        unsafe { bindings::rust_helper_rtg_start_timer(rt_b) };
        record(Stage::StartCommit);
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_rtg_unlock(rt_b) };
}

/// Starts a limited real-time bandwidth timer when enabled.
///
/// # Safety
///
/// `rt_b` must remain live.
#[export]
unsafe extern "C" fn start_rt_bandwidth(rt_b: *mut RtBandwidth) {
    record(Stage::Entry);
    // SAFETY: The bandwidth object is live for both reads.
    if !unsafe { bindings::rust_helper_rtg_enabled() }
        // SAFETY: The bandwidth object is live for pool-runtime reads.
        || unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) } == RUNTIME_INF
    {
        return;
    }
    // SAFETY: The bandwidth object remains live across the start transition.
    unsafe { do_start_rt_bandwidth(rt_b) };
}

/// Accounts whether a real-time runqueue remains within its bandwidth.
///
/// # Safety
///
/// `rt_rq` must remain live.
#[export]
unsafe extern "C" fn sched_rt_bandwidth_account(rt_rq: *mut RtRq) -> bool {
    record(Stage::AccountEntry);
    // SAFETY: The runqueue points at live group bandwidth storage.
    let rt_b = unsafe { bindings::rust_helper_rtg_bandwidth_of(rt_rq) };
    // SAFETY: The timer and runtime fields are readable for this query.
    (unsafe { bindings::rust_helper_rtg_timer_active(rt_b) })
        // SAFETY: The runqueue runtime fields are readable for this query.
        || unsafe { bindings::rust_helper_rtg_rt_time(rt_rq) }
            < unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) }
}

/// Borrows runtime from sibling real-time runqueues when needed.
///
/// # Safety
///
/// `rt_rq` must be live and its runtime lock must be held.
#[export]
unsafe extern "C" fn balance_runtime(rt_rq: *mut RtRq) {
    record(Stage::BalanceDecision);
    // SAFETY: The caller holds the runtime lock and the runqueue is live.
    let share = unsafe { bindings::rust_helper_rtg_share_enabled() };
    // SAFETY: The runtime lock protects these fields.
    let time = unsafe { bindings::rust_helper_rtg_rt_time(rt_rq) };
    // SAFETY: The runtime lock protects these fields.
    let runtime = unsafe { bindings::rust_helper_rtg_rt_runtime(rt_rq) };
    if balance_needed(share, time, runtime) {
        // SAFETY: The helper preserves the caller's runtime-lock contract.
        unsafe { bindings::rust_helper_rtg_balance_cycle(rt_rq) };
        record(Stage::BalanceCommit);
    }
}

/// Replenishes real-time group runtime for one timer period.
///
/// # Safety
///
/// `rt_b` must remain live.
#[export]
unsafe extern "C" fn do_sched_rt_period_timer(rt_b: *mut RtBandwidth, overrun: c_int) -> c_int {
    record(Stage::PeriodEntry);
    // SAFETY: The helper returns a live cpumask for this callback.
    let span = unsafe { bindings::rust_helper_rtg_period_span(rt_b) };
    // SAFETY: The span remains live for this timer callback.
    let mut cpu = unsafe { bindings::rust_helper_rtg_cpumask_first(span) };
    let mut idle = true;
    let mut throttled = false;

    while cpu >= 0 {
        // SAFETY: The timer owns a live runqueue mapping for this CPU.
        let rt_rq = unsafe { bindings::rust_helper_rtg_period_rt_rq(rt_b, cpu) };
        // SAFETY: The runqueue mapping returns a live runqueue.
        let rq = unsafe { bindings::rust_helper_rtg_rq_of(rt_rq) };

        // SAFETY: The runtime lock protects runtime and queued state.
        unsafe { bindings::rust_helper_rtg_lock_runtime(rt_rq) };
        // SAFETY: The runtime lock protects the sharing state.
        if !unsafe { bindings::rust_helper_rtg_share_enabled() }
            // SAFETY: The runtime lock protects assigned runtime.
            && unsafe { bindings::rust_helper_rtg_rt_runtime(rt_rq) } != RUNTIME_INF
        {
            // SAFETY: The runtime lock allows the refresh.
            unsafe {
                bindings::rust_helper_rtg_set_rt_runtime(
                    rt_rq,
                    bindings::rust_helper_rtg_bandwidth_runtime(rt_b),
                )
            };
        }
        // SAFETY: The runtime lock protects consumed runtime.
        let time = unsafe { bindings::rust_helper_rtg_rt_time(rt_rq) };
        // SAFETY: The runtime lock protects queued entity state.
        let nr_running = unsafe { bindings::rust_helper_rtg_rt_nr_running(rt_rq) };
        let skip = time == 0 && nr_running == 0;
        // SAFETY: This releases the runtime lock acquired above.
        unsafe { bindings::rust_helper_rtg_unlock_runtime(rt_rq) };
        if skip {
            record(Stage::PeriodSkip);
            // SAFETY: The period span remains live for iteration.
            cpu = unsafe { bindings::rust_helper_rtg_cpumask_next(cpu, span) };
            continue;
        }

        let mut rf = core::mem::MaybeUninit::<RqFlags>::uninit();
        // SAFETY: The helper initializes and acquires the runqueue lock.
        unsafe { bindings::rust_helper_rtg_rq_lock(rq, rf.as_mut_ptr()) };
        // SAFETY: The runqueue lock permits clock update.
        unsafe { bindings::rust_helper_rtg_update_rq_clock(rq) };
        let mut enqueue = false;

        // SAFETY: The runtime lock protects consumed runtime.
        let time = unsafe { bindings::rust_helper_rtg_rt_time(rt_rq) };
        if time != 0 {
            // SAFETY: The runtime lock protects borrowing state.
            unsafe { bindings::rust_helper_rtg_lock_runtime(rt_rq) };
            // SAFETY: The runtime lock protects throttled state.
            let was_throttled = unsafe { bindings::rust_helper_rtg_rt_throttled(rt_rq) };
            if was_throttled {
                // SAFETY: balance_runtime preserves the runtime-lock contract.
                unsafe { balance_runtime(rt_rq) };
            }
            // SAFETY: The runtime lock protects assigned runtime.
            let runtime = unsafe { bindings::rust_helper_rtg_rt_runtime(rt_rq) };
            // SAFETY: The runtime lock protects consumed runtime.
            let time = unsafe { bindings::rust_helper_rtg_rt_time(rt_rq) };
            let consumed = (overrun as u64).wrapping_mul(runtime);
            // SAFETY: The runtime lock protects consumed runtime storage.
            unsafe {
                bindings::rust_helper_rtg_set_rt_time(
                    rt_rq,
                    time.wrapping_sub(core::cmp::min(time, consumed)),
                )
            };
            record(Stage::PeriodRuntime);

            // SAFETY: The runtime lock protects these accounting fields.
            let throttled_now = unsafe { bindings::rust_helper_rtg_rt_throttled(rt_rq) };
            // SAFETY: The runtime lock protects consumed runtime.
            let time = unsafe { bindings::rust_helper_rtg_rt_time(rt_rq) };
            // SAFETY: The runtime lock protects queued entity state.
            let nr_running = unsafe { bindings::rust_helper_rtg_rt_nr_running(rt_rq) };
            if throttled_now && time < runtime {
                // SAFETY: The runtime lock protects throttled-state publication.
                unsafe { bindings::rust_helper_rtg_set_rt_throttled(rt_rq, false) };
                enqueue = true;
                record(Stage::PeriodUnthrottle);
                // SAFETY: The runqueue lock protects current and queued state.
                if nr_running != 0 && unsafe { bindings::rust_helper_rtg_curr_idle(rq) } {
                    // SAFETY: The runqueue lock permits skip-update cancellation.
                    unsafe { bindings::rust_helper_rtg_cancel_skipupdate(rq) };
                }
            }
            if time != 0 || nr_running != 0 {
                idle = false;
            }
            // SAFETY: This releases the runtime lock acquired above.
            unsafe { bindings::rust_helper_rtg_unlock_runtime(rt_rq) };
        // SAFETY: The runtime lock protects queued entity state.
        } else if unsafe { bindings::rust_helper_rtg_rt_nr_running(rt_rq) } != 0 {
            idle = false;
            // SAFETY: The runqueue lock protects throttle state for this query.
            let throttled_now = unsafe { bindings::rust_helper_rtg_rt_throttled(rt_rq) };
            // SAFETY: The runqueue lock protects boosted state.
            let boosted = unsafe { bindings::rust_helper_rtg_rt_nr_boosted(rt_rq) } != 0;
            if !rt_rq_throttled(throttled_now, boosted) {
                enqueue = true;
            }
        }
        // SAFETY: The runqueue lock protects throttle state for this query.
        if unsafe { bindings::rust_helper_rtg_rt_throttled(rt_rq) } {
            throttled = true;
        }
        if enqueue {
            // SAFETY: The runqueue lock permits the enqueue operation.
            unsafe { bindings::rust_helper_rtg_enqueue_rq(rt_rq) };
            record(Stage::PeriodEnqueue);
        }
        // SAFETY: This releases the runqueue lock acquired above.
        unsafe { bindings::rust_helper_rtg_rq_unlock(rq, rf.as_mut_ptr()) };
        record(Stage::PeriodIdle);
        // SAFETY: The period span remains live for iteration.
        cpu = unsafe { bindings::rust_helper_rtg_cpumask_next(cpu, span) };
    }

    // SAFETY: The global bandwidth state is readable.
    let enabled = unsafe { bindings::rust_helper_rtg_enabled() };
    // SAFETY: The bandwidth object remains live for the pool-runtime read.
    let pool_runtime = unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) };
    if !throttled && (!enabled || pool_runtime == RUNTIME_INF) {
        return 1;
    }
    c_int::from(idle)
}

/// Applies the real-time runtime-excess policy.
///
/// # Safety
///
/// `rt_rq` must remain live and its runtime lock must be held.
#[export]
unsafe extern "C" fn sched_rt_runtime_exceeded(rt_rq: *mut RtRq) -> c_int {
    record(Stage::ExceedEntry);
    // SAFETY: The runtime lock protects assigned runtime.
    let runtime = unsafe { bindings::rust_helper_rtg_rt_runtime(rt_rq) };
    // SAFETY: The runtime lock protects throttled state.
    let was_throttled = unsafe { bindings::rust_helper_rtg_rt_throttled(rt_rq) };
    if was_throttled {
        // SAFETY: The runtime lock protects boosted state.
        let boosted = unsafe { bindings::rust_helper_rtg_rt_nr_boosted(rt_rq) } != 0;
        record(Stage::ExceedThrottled);
        return c_int::from(rt_rq_throttled(was_throttled, boosted));
    }

    // SAFETY: The runqueue points at live group bandwidth storage.
    let rt_b = unsafe { bindings::rust_helper_rtg_bandwidth_of(rt_rq) };
    // SAFETY: Group period is stable for this admission decision.
    let period = unsafe { bindings::rust_helper_rtg_bandwidth_period(rt_b) };
    if runtime >= period {
        return 0;
    }

    record(Stage::ExceedBalance);
    // SAFETY: balance_runtime preserves the runtime-lock contract.
    unsafe { balance_runtime(rt_rq) };
    // SAFETY: The runtime lock protects assigned runtime.
    let runtime = unsafe { bindings::rust_helper_rtg_rt_runtime(rt_rq) };
    if runtime == RUNTIME_INF {
        return 0;
    }
    // SAFETY: The runtime lock protects consumed runtime.
    let time = unsafe { bindings::rust_helper_rtg_rt_time(rt_rq) };
    if time <= runtime {
        return 0;
    }

    // SAFETY: The bandwidth object remains live under the runtime lock.
    let pool_runtime = unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) };
    let action = exceeded_action(was_throttled, false, runtime, period, time, pool_runtime);
    if action & EXCEED_ZERO_RUNTIME != 0 {
        // SAFETY: The runtime lock protects accumulated runtime.
        unsafe { bindings::rust_helper_rtg_set_rt_time(rt_rq, 0) };
        record(Stage::ExceedZeroRuntime);
    } else if action & EXCEED_THROTTLE != 0 {
        // SAFETY: The runtime lock protects throttled-state publication.
        unsafe { bindings::rust_helper_rtg_set_rt_throttled(rt_rq, true) };
        // SAFETY: This emits one deferred kernel warning message.
        unsafe { bindings::rust_helper_rtg_printk_throttle() };
    }

    // SAFETY: The runtime lock protects throttled and boosted state.
    let throttled_now = unsafe { bindings::rust_helper_rtg_rt_throttled(rt_rq) };
    // SAFETY: The runtime lock protects boosted state.
    let boosted = unsafe { bindings::rust_helper_rtg_rt_nr_boosted(rt_rq) } != 0;
    if action & EXCEED_REQUEUE != 0 && rt_rq_throttled(throttled_now, boosted) {
        // SAFETY: The runtime lock permits dequeueing the throttled hierarchy.
        unsafe { bindings::rust_helper_rtg_dequeue_rq(rt_rq) };
        record(Stage::ExceedCommit);
        return 1;
    }
    0
}

/// Configures one real-time group bandwidth tuple.
///
/// # Safety
///
/// `tg` must remain live for the duration of the hierarchy walk.
#[export]
unsafe extern "C" fn tg_set_rt_bandwidth(tg: *mut TaskGroup, period: u64, runtime: u64) -> c_int {
    record(Stage::ConfigEntry);
    // SAFETY: The task-group layout is readable.
    let root = unsafe { bindings::rust_helper_rtg_tg_is_root(tg) };
    if root && runtime == 0 {
        return EINVAL;
    }
    // SAFETY: The max runtime helper only reads a constant.
    let max_runtime = unsafe { bindings::rust_helper_rtg_max_runtime() };
    if !set_valid(root, period, runtime, max_runtime) {
        return EINVAL;
    }
    record(Stage::ConfigValidate);

    // SAFETY: The constraints mutex serializes hierarchy admission.
    unsafe { bindings::rust_helper_rtg_constraints_lock() };
    // SAFETY: The task group remains live under the constraints mutex.
    let ret = unsafe { __rt_schedulable(tg, period, runtime) };
    if ret == 0 {
        // SAFETY: The storage helper applies the admitted tuple atomically.
        unsafe { bindings::rust_helper_rtg_set_storage(tg, period, runtime) };
        record(Stage::ConfigCommit);
    }
    // SAFETY: This releases the constraints mutex acquired above.
    unsafe { bindings::rust_helper_rtg_constraints_unlock() };
    ret
}

/// Sets real-time group runtime in microseconds.
///
/// # Safety
///
/// `tg` must remain live.
#[export]
unsafe extern "C" fn sched_group_set_rt_runtime(tg: *mut TaskGroup, runtime_us: c_long) -> c_int {
    // SAFETY: The task group points at live bandwidth storage.
    let rt_b = unsafe { bindings::rust_helper_rtg_tg_bandwidth(tg) };
    // SAFETY: Bandwidth storage is stable for this setter.
    let period = unsafe { bindings::rust_helper_rtg_bandwidth_period(rt_b) };
    let runtime = if runtime_us < 0 {
        RUNTIME_INF
    } else if runtime_us as u64 > u64::MAX / NSEC_PER_USEC {
        return EINVAL;
    } else {
        runtime_us as u64 * NSEC_PER_USEC
    };
    // SAFETY: The task group remains live for the configuration operation.
    unsafe { tg_set_rt_bandwidth(tg, period, runtime) }
}

/// Returns real-time group runtime in microseconds.
///
/// # Safety
///
/// `tg` must remain live.
#[export]
unsafe extern "C" fn sched_group_rt_runtime(tg: *mut TaskGroup) -> c_long {
    // SAFETY: The task group points at live bandwidth storage.
    let rt_b = unsafe { bindings::rust_helper_rtg_tg_bandwidth(tg) };
    // SAFETY: Bandwidth storage is stable for this query.
    let runtime = unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) };
    if runtime == RUNTIME_INF {
        return -1;
    }
    (runtime / NSEC_PER_USEC) as c_long
}

/// Sets real-time group period in microseconds.
///
/// # Safety
///
/// `tg` must remain live.
#[export]
unsafe extern "C" fn sched_group_set_rt_period(tg: *mut TaskGroup, period_us: u64) -> c_int {
    if period_us > u64::MAX / NSEC_PER_USEC {
        return EINVAL;
    }
    let period = period_us * NSEC_PER_USEC;
    // SAFETY: The task group points at live bandwidth storage.
    let rt_b = unsafe { bindings::rust_helper_rtg_tg_bandwidth(tg) };
    // SAFETY: Bandwidth storage is stable for this setter.
    let runtime = unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) };
    // SAFETY: The task group remains live for the configuration operation.
    unsafe { tg_set_rt_bandwidth(tg, period, runtime) }
}

/// Returns real-time group period in microseconds.
///
/// # Safety
///
/// `tg` must remain live.
#[export]
unsafe extern "C" fn sched_group_rt_period(tg: *mut TaskGroup) -> c_long {
    // SAFETY: The task group points at live bandwidth storage.
    let rt_b = unsafe { bindings::rust_helper_rtg_tg_bandwidth(tg) };
    // SAFETY: Bandwidth storage is stable for this query.
    let period = unsafe { bindings::rust_helper_rtg_bandwidth_period(rt_b) };
    (period / NSEC_PER_USEC) as c_long
}

/// Decides whether a real-time task may attach to a task group.
///
/// # Safety
///
/// Both objects must remain live for the query.
#[export]
unsafe extern "C" fn sched_rt_can_attach(tg: *mut TaskGroup, task: *mut Task) -> c_int {
    record(Stage::AttachEntry);
    // SAFETY: The task group points at live bandwidth storage.
    let rt_b = unsafe { bindings::rust_helper_rtg_tg_bandwidth(tg) };
    // SAFETY: Both objects remain live for the admission query.
    let allowed = can_attach(
        unsafe { bindings::rust_helper_rtg_group_enabled() },
        unsafe { bindings::rust_helper_rtg_task_is_rt(task) },
        unsafe { bindings::rust_helper_rtg_bandwidth_runtime(rt_b) },
    );
    record(Stage::AttachDecision);
    c_int::from(allowed)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
type RuntimeUsResult = bindings::rust_rtg_runtime_us_result;

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
fn convert_runtime_us(runtime_us: i64) -> RuntimeUsResult {
    if runtime_us < 0 {
        RuntimeUsResult {
            runtime: RUNTIME_INF,
            valid: 1,
        }
    } else if runtime_us as u64 > u64::MAX / NSEC_PER_USEC {
        RuntimeUsResult {
            runtime: 0,
            valid: 0,
        }
    } else {
        RuntimeUsResult {
            runtime: runtime_us as u64 * NSEC_PER_USEC,
            valid: 1,
        }
    }
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Converts a real-time runtime value in microseconds for focused tests.
#[export]
extern "C" fn rust_rtg_test_runtime_us(runtime_us: i64) -> RuntimeUsResult {
    convert_runtime_us(runtime_us)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Returns the group bandwidth tuple admission result for explicit state.
#[export]
extern "C" fn rust_rtg_test_set_valid(
    root: bool,
    period: u64,
    runtime: u64,
    max_runtime: u64,
) -> bool {
    set_valid(root, period, runtime, max_runtime)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Returns the runtime-excess action for explicit state.
#[export]
extern "C" fn rust_rtg_test_exceeded(
    throttled: bool,
    boosted: bool,
    runtime: u64,
    period: u64,
    time: u64,
    pool_runtime: u64,
) -> u32 {
    exceeded_action(throttled, boosted, runtime, period, time, pool_runtime)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Returns whether sibling runtime borrowing is required.
#[export]
extern "C" fn rust_rtg_test_balance(share: bool, time: u64, runtime: u64) -> bool {
    balance_needed(share, time, runtime)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Returns whether an RT task may attach to a task group.
#[export]
extern "C" fn rust_rtg_test_can_attach(
    group_enabled: bool,
    rt_task: bool,
    group_runtime: u64,
) -> bool {
    can_attach(group_enabled, rt_task, group_runtime)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Observes all native real-time group stages.
#[export]
extern "C" fn rust_rtg_test_observe_all() {
    for stage in [
        Stage::Entry,
        Stage::StartDecision,
        Stage::StartCommit,
        Stage::BalanceDecision,
        Stage::BalanceCommit,
        Stage::PeriodEntry,
        Stage::PeriodSkip,
        Stage::PeriodRuntime,
        Stage::PeriodUnthrottle,
        Stage::PeriodEnqueue,
        Stage::PeriodIdle,
        Stage::ExceedEntry,
        Stage::ExceedThrottled,
        Stage::ExceedBalance,
        Stage::ExceedZeroRuntime,
        Stage::ExceedCommit,
        Stage::AccountEntry,
        Stage::SchedulableEntry,
        Stage::SchedulableRuntime,
        Stage::SchedulableTotal,
        Stage::SchedulableChildren,
        Stage::ConfigEntry,
        Stage::ConfigValidate,
        Stage::ConfigSchedulable,
        Stage::ConfigCommit,
        Stage::AttachEntry,
        Stage::AttachDecision,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Resets native real-time group counters and failure injection.
#[export]
extern "C" fn rust_rtg_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Returns one native real-time group stage counter.
#[export]
extern "C" fn rust_rtg_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Returns the number of consumed failure injections.
#[export]
extern "C" fn rust_rtg_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Selects one stage for the next injected failure.
#[export]
extern "C" fn rust_rtg_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SCHED_RT_GROUP_KUNIT_TEST)]
/// Consumes a pending failure for one observed stage.
#[export]
extern "C" fn rust_rtg_test_should_fail(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    let failed = NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok();
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}
