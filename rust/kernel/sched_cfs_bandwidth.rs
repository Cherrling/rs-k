// SPDX-License-Identifier: GPL-2.0-only

//! Native CFS bandwidth runtime state.
//!
//! Rust directly defines quota refill, runtime assignment and accounting,
//! throttling, unthrottling, bandwidth return, period replenishment, slack
//! distribution, and period-timer startup. C retains the shared
//! `cfs_bandwidth` and `cfs_rq` layout, raw locks, RCU throttle list,
//! hierarchy and task-work callbacks, hrtimer mechanics, runqueue and IPI
//! mechanics, distribution, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use macros::export;

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type CfsBandwidth = bindings::cfs_bandwidth;
type CfsRq = bindings::cfs_rq;

const RUNTIME_INF: u64 = u64::MAX;
const MIN_RQ_RUNTIME: u64 = 1_000_000;
const MIN_EXPIRATION: u64 = 2_000_000;
const MIN_SLACK_LEAD: u64 = 7_000_000;

const ASSIGN_START: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_ASSIGN_START;
const ASSIGN_CONSUME: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_ASSIGN_CONSUME;
const ASSIGN_INFINITE: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_ASSIGN_INFINITE;

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
const PERIOD_REFILL: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_PERIOD_REFILL;
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
const PERIOD_DEACTIVATE: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_PERIOD_DEACTIVATE;
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
const PERIOD_IDLE: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_PERIOD_IDLE;
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
const PERIOD_DISTRIBUTE: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_PERIOD_DISTRIBUTE;

const RETURN_LOCK: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_RETURN_LOCK;
const RETURN_BURST: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_RETURN_BURST;
const RETURN_SLACK: u32 = bindings::RUST_SCHED_CFS_BANDWIDTH_RETURN_SLACK;

const SLACK_REFRESH: u32 = 0x01;
const SLACK_DISTRIBUTE: u32 = 0x02;

const LEAF_RETURN: u8 = 0;
const LEAF_ADD: u8 = 1;
const LEAF_FINISH: u8 = 2;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    RefillEntry = 0,
    RefillQuota = 1,
    RefillAdd = 2,
    RefillSnap = 3,
    RefillClamp = 4,
    AssignEntry = 5,
    AssignAmount = 6,
    AssignStart = 7,
    AssignComplete = 8,
    AccountEntry = 9,
    AccountDock = 10,
    AccountThrottle = 11,
    ThrottleEntry = 12,
    ThrottleTarget = 13,
    ThrottleAssign = 14,
    ThrottleList = 15,
    ThrottleHierarchy = 16,
    ThrottleCommit = 17,
    UnthrottleEntry = 18,
    UnthrottleRuntime = 19,
    UnthrottleList = 20,
    UnthrottleHierarchy = 21,
    UnthrottleFinish = 22,
    PeriodEntry = 23,
    PeriodRefill = 24,
    PeriodDistribute = 25,
    PeriodComplete = 26,
    SlackEntry = 27,
    SlackRefresh = 28,
    SlackDistribute = 29,
    ReturnEntry = 30,
    ReturnLock = 31,
    ReturnSlack = 32,
    StartEntry = 33,
    StartTimer = 34,
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
const STAGE_COUNT: usize = 35;
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(not(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
fn consume_test_failure(stage: Stage) -> bool {
    let failed = NEXT_FAILURE
        .compare_exchange(
            stage as u32,
            NO_FAILURE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        )
        .is_ok();
    if failed {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    }
    failed
}

struct BandwidthLock(*mut CfsBandwidth);

impl Drop for BandwidthLock {
    fn drop(&mut self) {
        // SAFETY: This guard acquired the raw spinlock for this bandwidth.
        unsafe { bindings::rust_helper_cfsb_unlock(self.0) };
    }
}

fn lock(cfs_b: *mut CfsBandwidth) -> BandwidthLock {
    // SAFETY: The caller owns a live bandwidth object.
    unsafe { bindings::rust_helper_cfsb_lock(cfs_b) };
    BandwidthLock(cfs_b)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
type RefillResult = bindings::rust_sched_cfs_bandwidth_refill_result;
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
type PeriodResult = bindings::rust_sched_cfs_bandwidth_period_result;
#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
type AssignResult = bindings::rust_sched_cfs_bandwidth_assign_result;
#[cfg(not(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST))]
#[repr(C)]
struct AssignResult {
    runtime: u64,
    runtime_remaining: i64,
    actions: u32,
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
type ReturnResult = bindings::rust_sched_cfs_bandwidth_return_result;
#[cfg(not(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST))]
#[repr(C)]
struct ReturnResult {
    runtime: u64,
    runtime_remaining: i64,
    actions: u32,
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
fn refill_state(
    quota: u64,
    runtime: u64,
    runtime_snap: u64,
    burst: u64,
    burst_time: u64,
    nr_burst: c_int,
) -> RefillResult {
    record(Stage::RefillEntry);
    if quota == RUNTIME_INF {
        return RefillResult {
            runtime,
            runtime_snap,
            burst_time,
            nr_burst,
        };
    }

    let runtime = runtime.wrapping_add(quota);
    record(Stage::RefillAdd);
    let unused = runtime_snap.wrapping_sub(runtime) as i64;
    record(Stage::RefillSnap);
    let (burst_time, nr_burst) = if unused > 0 {
        (
            burst_time.wrapping_add(unused as u64),
            nr_burst.wrapping_add(1),
        )
    } else {
        (burst_time, nr_burst)
    };
    let runtime = core::cmp::min(runtime, quota.wrapping_add(burst));
    record(Stage::RefillClamp);

    RefillResult {
        runtime,
        runtime_snap: runtime,
        burst_time,
        nr_burst,
    }
}

/// Refills a task group's runtime according to its quota.
///
/// # Safety
///
/// `cfs_b` must remain live and the caller must hold `cfs_b->lock`.
#[export]
unsafe extern "C" fn __refill_cfs_bandwidth_runtime(cfs_b: *mut CfsBandwidth) {
    record(Stage::RefillEntry);
    // SAFETY: The caller supplies a locked bandwidth object.
    let quota = unsafe { bindings::rust_helper_cfsb_quota(cfs_b) };
    record(Stage::RefillQuota);
    if quota == RUNTIME_INF {
        return;
    }

    // SAFETY: The constant fields are stable under the bandwidth lock.
    let runtime = unsafe { bindings::rust_helper_cfsb_runtime(cfs_b) };
    let runtime = runtime.wrapping_add(quota);
    // SAFETY: This helper stores one bandwidth field.
    unsafe { bindings::rust_helper_cfsb_set_runtime(cfs_b, runtime) };
    record(Stage::RefillAdd);

    // SAFETY: The snapshot is stable under the bandwidth lock.
    let snap = unsafe { bindings::rust_helper_cfsb_runtime_snap(cfs_b) };
    let unused = snap.wrapping_sub(runtime) as i64;
    record(Stage::RefillSnap);
    if unused > 0 {
        // SAFETY: The statistics are stable under the bandwidth lock.
        let burst_time = unsafe { bindings::rust_helper_cfsb_burst_time(cfs_b) };
        // SAFETY: The burst statistic is stable under the bandwidth lock.
        let nr_burst = unsafe { bindings::rust_helper_cfsb_nr_burst(cfs_b) };
        // SAFETY: Each helper stores one bandwidth statistic.
        unsafe {
            bindings::rust_helper_cfsb_set_burst_time(
                cfs_b,
                burst_time.wrapping_add(unused as u64),
            );
            bindings::rust_helper_cfsb_set_nr_burst(cfs_b, nr_burst.wrapping_add(1));
        }
    }

    // SAFETY: The quota and burst are stable under the bandwidth lock.
    let burst = unsafe { bindings::rust_helper_cfsb_burst(cfs_b) };
    let runtime = core::cmp::min(runtime, quota.wrapping_add(burst));
    // SAFETY: Both helpers update one bandwidth field.
    unsafe {
        bindings::rust_helper_cfsb_set_runtime(cfs_b, runtime);
        bindings::rust_helper_cfsb_set_runtime_snap(cfs_b, runtime);
    }
    record(Stage::RefillClamp);
}

fn assign_state(
    quota: u64,
    runtime: u64,
    target_runtime: u64,
    runtime_remaining: i64,
) -> AssignResult {
    record(Stage::AssignEntry);
    let min_amount = target_runtime.wrapping_sub(runtime_remaining as u64);
    record(Stage::AssignAmount);

    let (runtime, amount, actions) = if quota == RUNTIME_INF {
        (runtime, min_amount, ASSIGN_INFINITE)
    } else {
        let mut amount = 0;
        let mut actions = ASSIGN_START;
        record(Stage::AssignStart);
        if runtime > 0 {
            amount = core::cmp::min(runtime, min_amount);
            actions |= ASSIGN_CONSUME;
        }
        (runtime.wrapping_sub(amount), amount, actions)
    };

    let runtime_remaining = runtime_remaining.wrapping_add(amount as i64);
    record(Stage::AssignComplete);
    AssignResult {
        runtime,
        runtime_remaining,
        actions,
    }
}

/// Starts a task group's bandwidth period timer.
///
/// # Safety
///
/// `cfs_b` must remain live and the caller must hold `cfs_b->lock`.
#[export]
unsafe extern "C" fn start_cfs_bandwidth(cfs_b: *mut CfsBandwidth) {
    record(Stage::StartEntry);
    // SAFETY: The caller supplies a locked bandwidth object.
    if unsafe { bindings::rust_helper_cfsb_period_active(cfs_b) } != 0 {
        return;
    }
    // SAFETY: The bandwidth lock protects this state transition.
    unsafe {
        bindings::rust_helper_cfsb_set_period_active(cfs_b, 1);
        bindings::rust_helper_cfsb_start_period_timer(cfs_b);
    }
    record(Stage::StartTimer);
}

/// Assigns runtime from a task group to one fair runqueue.
///
/// # Safety
///
/// The caller must hold `cfs_b->lock`, and both objects must remain live.
unsafe fn assign_runtime(
    cfs_b: *mut CfsBandwidth,
    cfs_rq: *mut CfsRq,
    target_runtime: u64,
) -> bool {
    // SAFETY: The caller holds the bandwidth lock.
    let quota = unsafe { bindings::rust_helper_cfsb_quota(cfs_b) };
    // SAFETY: The caller holds the bandwidth lock.
    let runtime = unsafe { bindings::rust_helper_cfsb_runtime(cfs_b) };
    // SAFETY: The runqueue lock keeps this runtime field stable.
    let remaining = unsafe { bindings::rust_helper_cfsb_runtime_remaining(cfs_rq) };
    let plan = assign_state(quota, runtime, target_runtime, remaining);

    if plan.actions & ASSIGN_START != 0 {
        // SAFETY: The caller holds the bandwidth lock.
        unsafe { start_cfs_bandwidth(cfs_b) };
    }
    if plan.actions & ASSIGN_CONSUME != 0 {
        // SAFETY: The helper stores one bandwidth field under its lock.
        unsafe {
            bindings::rust_helper_cfsb_set_runtime(cfs_b, plan.runtime);
            bindings::rust_helper_cfsb_set_idle(cfs_b, 0);
        }
    }
    // SAFETY: The runqueue lock protects this runtime field.
    unsafe { bindings::rust_helper_cfsb_set_runtime_remaining(cfs_rq, plan.runtime_remaining) };
    plan.runtime_remaining > 0
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
fn account_state(runtime_remaining: i64, delta_exec: u64, throttled: bool) -> i64 {
    record(Stage::AccountEntry);
    let remaining = runtime_remaining.wrapping_sub(delta_exec as i64);
    record(Stage::AccountDock);
    if remaining > 0 || throttled {
        return remaining;
    }
    record(Stage::AccountThrottle);
    remaining
}

/// Accounts execution runtime against one fair runqueue.
///
/// # Safety
///
/// `cfs_rq` must remain live and its runqueue lock must protect runtime state.
#[export]
unsafe extern "C" fn account_cfs_rq_runtime(cfs_rq: *mut CfsRq, delta_exec: u64) -> bool {
    record(Stage::AccountEntry);
    // SAFETY: The compile-time bandwidth state and runqueue state are readable.
    if !unsafe { bindings::rust_helper_cfsb_used() }
        // SAFETY: The runqueue lock protects runtime-enabled state.
        || !unsafe { bindings::rust_helper_cfsb_runtime_enabled(cfs_rq) }
    {
        return false;
    }

    // SAFETY: The runqueue lock protects this runtime field.
    let remaining = unsafe { bindings::rust_helper_cfsb_runtime_remaining(cfs_rq) };
    let remaining = remaining.wrapping_sub(delta_exec as i64);
    // SAFETY: The runqueue lock protects this runtime field.
    unsafe { bindings::rust_helper_cfsb_set_runtime_remaining(cfs_rq, remaining) };
    record(Stage::AccountDock);

    if remaining > 0 {
        return false;
    }
    // SAFETY: The runqueue lock protects the throttled state.
    if unsafe { bindings::rust_helper_cfsb_throttled(cfs_rq) } {
        return true;
    }
    record(Stage::AccountThrottle);
    // SAFETY: The fair runqueue remains live under its runqueue lock.
    unsafe { throttle_cfs_rq(cfs_rq) }
}

/// Throttles one fair runqueue after runtime exhaustion.
///
/// # Safety
///
/// `cfs_rq` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn throttle_cfs_rq(cfs_rq: *mut CfsRq) -> bool {
    record(Stage::ThrottleEntry);
    // SAFETY: The fair runqueue remains live under its runqueue lock.
    let cfs_b = unsafe { bindings::rust_helper_cfsb_instance(cfs_rq) };
    // SAFETY: The runqueue lock keeps the current entity stable.
    let runnable = unsafe { bindings::rust_helper_cfsb_h_curr_on_rq(cfs_rq) };
    let target_runtime = if runnable {
        // SAFETY: The scheduler slice is a process-wide sysctl read.
        unsafe { bindings::rust_helper_cfsb_slice() }
    } else {
        1
    };
    record(Stage::ThrottleTarget);

    {
        let _guard = lock(cfs_b);
        // SAFETY: The bandwidth lock protects runtime assignment.
        if unsafe { assign_runtime(cfs_b, cfs_rq, target_runtime) } {
            return false;
        }
        // SAFETY: The bandwidth lock protects its RCU throttle list.
        unsafe { bindings::rust_helper_cfsb_throttle_list_add(cfs_b, cfs_rq) };
        record(Stage::ThrottleList);
    }
    record(Stage::ThrottleAssign);

    // SAFETY: The hierarchy walk completes before the throttle flag is published.
    unsafe { bindings::rust_helper_cfsb_walk_throttle(cfs_rq) };
    record(Stage::ThrottleHierarchy);

    // SAFETY: The runqueue lock protects the throttle flag and clock.
    unsafe {
        bindings::rust_helper_cfsb_set_throttled(cfs_rq, true);
        bindings::rust_helper_cfsb_warn_throttle_clock(cfs_rq);
    }
    if runnable {
        // SAFETY: The runqueue lock keeps the donor task live.
        unsafe { bindings::rust_helper_cfsb_throttle_setup_work(cfs_rq) };
    }
    record(Stage::ThrottleCommit);
    true
}

/// Removes one fair runqueue from the throttled state.
///
/// # Safety
///
/// `cfs_rq` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn unthrottle_cfs_rq(cfs_rq: *mut CfsRq) {
    record(Stage::UnthrottleEntry);
    // SAFETY: The runqueue lock permits current-runtime catch-up.
    unsafe { bindings::rust_helper_cfsb_update_curr(cfs_rq) };
    // SAFETY: The runqueue lock protects runtime state.
    if unsafe { bindings::rust_helper_cfsb_runtime_enabled(cfs_rq) }
        // SAFETY: The runqueue lock protects remaining runtime.
        && unsafe { bindings::rust_helper_cfsb_runtime_remaining(cfs_rq) } <= 0
    {
        return;
    }
    record(Stage::UnthrottleRuntime);

    // SAFETY: The runqueue lock protects the throttle flag.
    unsafe { bindings::rust_helper_cfsb_set_throttled(cfs_rq, false) };
    // SAFETY: The fair runqueue remains live under its runqueue lock.
    let cfs_b = unsafe { bindings::rust_helper_cfsb_instance(cfs_rq) };
    {
        let _guard = lock(cfs_b);
        // SAFETY: The bandwidth lock protects its RCU throttle list.
        unsafe { bindings::rust_helper_cfsb_throttle_list_del(cfs_b, cfs_rq) };
        // SAFETY: The bandwidth lock protects clock statistics.
        let clock = unsafe { bindings::rust_helper_cfsb_throttle_clock(cfs_rq) };
        if clock != 0 {
            // SAFETY: The runqueue and bandwidth locks protect both clocks.
            let now = unsafe { bindings::rust_helper_cfsb_rq_clock(cfs_rq) };
            // SAFETY: Each helper updates one statistic under the bandwidth lock.
            unsafe {
                bindings::rust_helper_cfsb_add_throttled_time(cfs_b, now.wrapping_sub(clock));
                bindings::rust_helper_cfsb_clear_throttle_clock(cfs_rq);
            }
        }
    }
    record(Stage::UnthrottleList);

    // SAFETY: The fair runqueue remains live under its runqueue lock.
    unsafe { bindings::rust_helper_cfsb_walk_unthrottle(cfs_rq) };
    record(Stage::UnthrottleHierarchy);

    // SAFETY: The runqueue lock protects leaf-list and load state.
    let leaf = leaf_action(
        unsafe { bindings::rust_helper_cfsb_load_empty(cfs_rq) },
        unsafe { bindings::rust_helper_cfsb_on_list(cfs_rq) },
    );
    if leaf == LEAF_RETURN {
        return;
    }
    if leaf == LEAF_ADD {
        // SAFETY: The runqueue lock protects the leaf fair-runqueue list.
        unsafe { bindings::rust_helper_cfsb_add_unthrottle_leaf(cfs_rq) };
    }
    // SAFETY: The runqueue lock protects leaf-list completion and rescheduling.
    unsafe { bindings::rust_helper_cfsb_finish_unthrottle(cfs_rq) };
    record(Stage::UnthrottleFinish);
}

fn leaf_action(load_empty: bool, on_list: bool) -> u8 {
    if !load_empty {
        return LEAF_FINISH;
    }
    if on_list {
        LEAF_RETURN
    } else {
        LEAF_ADD
    }
}

fn period_should_distribute(throttled: bool, runtime: u64) -> bool {
    throttled && runtime > 0
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
fn period_state(
    quota: u64,
    throttled: bool,
    idle: bool,
    overrun: c_int,
    nr_periods: c_int,
    nr_throttled: c_int,
) -> PeriodResult {
    record(Stage::PeriodEntry);
    if quota == RUNTIME_INF {
        return PeriodResult {
            actions: PERIOD_DEACTIVATE,
            nr_periods,
            nr_throttled,
            idle: u8::from(idle),
        };
    }

    let nr_periods = nr_periods.wrapping_add(overrun);
    record(Stage::PeriodRefill);
    if idle && !throttled {
        return PeriodResult {
            actions: PERIOD_REFILL | PERIOD_DEACTIVATE,
            nr_periods,
            nr_throttled,
            idle: 1,
        };
    }
    if !throttled {
        return PeriodResult {
            actions: PERIOD_REFILL | PERIOD_IDLE,
            nr_periods,
            nr_throttled,
            idle: 1,
        };
    }
    PeriodResult {
        actions: PERIOD_REFILL | PERIOD_DISTRIBUTE,
        nr_periods,
        nr_throttled: nr_throttled.wrapping_add(overrun),
        idle: 0,
    }
}

/// Replenishes one bandwidth period and distributes available runtime.
///
/// # Safety
///
/// `cfs_b` must remain live and the caller must hold `cfs_b->lock`.
#[export]
unsafe extern "C" fn do_sched_cfs_period_timer(
    cfs_b: *mut CfsBandwidth,
    overrun: c_int,
    mut flags: c_ulong,
) -> c_int {
    record(Stage::PeriodEntry);
    // SAFETY: The caller holds the bandwidth lock.
    let quota = unsafe { bindings::rust_helper_cfsb_quota(cfs_b) };
    if quota == RUNTIME_INF {
        return 1;
    }

    // SAFETY: The bandwidth lock protects the throttle list and statistics.
    let throttled = !unsafe { bindings::rust_helper_cfsb_list_empty(cfs_b) };
    // SAFETY: The bandwidth lock protects period statistics.
    let nr_periods = unsafe { bindings::rust_helper_cfsb_nr_periods(cfs_b) };
    // SAFETY: The bandwidth lock protects period statistics.
    unsafe { bindings::rust_helper_cfsb_set_nr_periods(cfs_b, nr_periods.wrapping_add(overrun)) };
    // SAFETY: The caller holds the bandwidth lock.
    unsafe { __refill_cfs_bandwidth_runtime(cfs_b) };
    record(Stage::PeriodRefill);

    // SAFETY: The bandwidth lock protects idle and throttle state.
    let idle = unsafe { bindings::rust_helper_cfsb_idle(cfs_b) } != 0;
    if idle && !throttled {
        return 1;
    }
    if !throttled {
        // SAFETY: The bandwidth lock protects idle state.
        unsafe { bindings::rust_helper_cfsb_set_idle(cfs_b, 1) };
        return 0;
    }

    // SAFETY: The bandwidth lock protects period statistics.
    let nr_throttled = unsafe { bindings::rust_helper_cfsb_nr_throttled(cfs_b) };
    // SAFETY: The bandwidth lock protects period statistics.
    unsafe {
        bindings::rust_helper_cfsb_set_nr_throttled(cfs_b, nr_throttled.wrapping_add(overrun))
    };

    let mut throttled = throttled;
    loop {
        // SAFETY: The bandwidth lock protects available runtime.
        let runtime = unsafe { bindings::rust_helper_cfsb_runtime(cfs_b) };
        if !period_should_distribute(throttled, runtime) {
            break;
        }
        // SAFETY: This helper releases and reacquires the supplied lock.
        throttled = unsafe { bindings::rust_helper_cfsb_distribute_cycle(cfs_b, &mut flags) };
        record(Stage::PeriodDistribute);
    }
    // SAFETY: The bandwidth lock protects idle state.
    unsafe { bindings::rust_helper_cfsb_set_idle(cfs_b, 0) };
    record(Stage::PeriodComplete);
    0
}

fn slack_state(quota: u64, runtime: u64, slice: u64, refresh: bool, slack_started: bool) -> u32 {
    record(Stage::SlackEntry);
    if refresh || slack_started {
        return SLACK_REFRESH;
    }
    record(Stage::SlackRefresh);
    if quota != RUNTIME_INF && runtime > slice {
        SLACK_DISTRIBUTE
    } else {
        0
    }
}

/// Distributes deferred slack bandwidth.
///
/// # Safety
///
/// `cfs_b` must remain live. This function acquires its own bandwidth lock.
#[export]
unsafe extern "C" fn do_sched_cfs_slack_timer(cfs_b: *mut CfsBandwidth) {
    record(Stage::SlackEntry);
    let mut flags: c_ulong = 0;
    let plan;
    {
        // SAFETY: The helper acquires the bandwidth lock and returns its flags.
        unsafe { bindings::rust_helper_cfsb_lock_irqsave(cfs_b, &mut flags) };
        // SAFETY: The bandwidth lock protects slack state.
        unsafe { bindings::rust_helper_cfsb_set_slack_started(cfs_b, 0) };
        // SAFETY: The bandwidth lock protects timer and quota state.
        let refresh = unsafe { bindings::rust_helper_cfsb_period_timer_running(cfs_b) }
            || unsafe { bindings::rust_helper_cfsb_period_timer_remaining(cfs_b) }
                < MIN_EXPIRATION as i64;
        // SAFETY: The bandwidth lock protects quota, runtime, and slack state.
        let quota = unsafe { bindings::rust_helper_cfsb_quota(cfs_b) };
        // SAFETY: The bandwidth lock protects pool runtime.
        let runtime = unsafe { bindings::rust_helper_cfsb_runtime(cfs_b) };
        // SAFETY: The scheduler slice is a process-wide sysctl read.
        let slice = unsafe { bindings::rust_helper_cfsb_slice() };
        // SAFETY: The bandwidth lock protects slack-started state.
        let slack_started = unsafe { bindings::rust_helper_cfsb_slack_started(cfs_b) } != 0;
        plan = slack_state(quota, runtime, slice, refresh, slack_started);
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_cfsb_unlock_irqrestore(cfs_b, flags) };
    }
    if plan & SLACK_DISTRIBUTE != 0 {
        // SAFETY: The bandwidth object remains live after releasing its lock.
        unsafe { bindings::rust_helper_cfsb_distribute(cfs_b) };
        record(Stage::SlackDistribute);
    }
}

fn return_state(
    quota: u64,
    runtime: u64,
    runtime_remaining: i64,
    slice: u64,
    list_empty: bool,
    refresh_soon: bool,
    slack_started: bool,
) -> ReturnResult {
    record(Stage::ReturnEntry);
    let slack = runtime_remaining.wrapping_sub(MIN_RQ_RUNTIME as i64);
    if slack <= 0 {
        return ReturnResult {
            runtime,
            runtime_remaining,
            actions: 0,
        };
    }
    record(Stage::ReturnLock);
    let mut actions = RETURN_LOCK;
    let runtime = if quota != RUNTIME_INF {
        actions |= RETURN_BURST;
        let runtime = runtime.wrapping_add(slack as u64);
        if runtime > slice && !list_empty && !refresh_soon && !slack_started {
            actions |= RETURN_SLACK;
        }
        runtime
    } else {
        runtime
    };
    ReturnResult {
        runtime,
        runtime_remaining: runtime_remaining - slack,
        actions,
    }
}

/// Returns unused fair-runqueue runtime to its bandwidth pool.
///
/// # Safety
///
/// `cfs_rq` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn return_cfs_rq_runtime(cfs_rq: *mut CfsRq) {
    record(Stage::ReturnEntry);
    // SAFETY: The compile-time bandwidth state and runqueue state are readable.
    if !unsafe { bindings::rust_helper_cfsb_used() }
        // SAFETY: The runqueue lock protects runtime-enabled state.
        || !unsafe { bindings::rust_helper_cfsb_runtime_enabled(cfs_rq) }
        // SAFETY: The runqueue lock protects local queued-entity state.
        || unsafe { bindings::rust_helper_cfsb_nr_queued(cfs_rq) } != 0
    {
        return;
    }
    // SAFETY: The runqueue lock protects this runtime field.
    let remaining = unsafe { bindings::rust_helper_cfsb_runtime_remaining(cfs_rq) };
    if remaining <= MIN_RQ_RUNTIME as i64 {
        return;
    }

    // SAFETY: The fair runqueue remains live under its runqueue lock.
    let cfs_b = unsafe { bindings::rust_helper_cfsb_instance(cfs_rq) };
    {
        let _guard = lock(cfs_b);
        // SAFETY: The bandwidth lock protects quota, runtime, and throttle list.
        let quota = unsafe { bindings::rust_helper_cfsb_quota(cfs_b) };
        // SAFETY: The bandwidth lock protects pool runtime.
        let runtime = unsafe { bindings::rust_helper_cfsb_runtime(cfs_b) };
        // SAFETY: The scheduler slice is a process-wide sysctl read.
        let slice = unsafe { bindings::rust_helper_cfsb_slice() };
        // SAFETY: The bandwidth lock protects throttle-list membership.
        let list_empty = unsafe { bindings::rust_helper_cfsb_list_empty(cfs_b) };
        // SAFETY: The bandwidth lock protects period-timer state.
        let refresh_soon = unsafe { bindings::rust_helper_cfsb_period_timer_running(cfs_b) }
            // SAFETY: The bandwidth lock protects period-timer expiry.
            || unsafe { bindings::rust_helper_cfsb_period_timer_remaining(cfs_b) }
                < MIN_SLACK_LEAD as i64;
        // SAFETY: The bandwidth lock protects slack-started state.
        let slack_started = unsafe { bindings::rust_helper_cfsb_slack_started(cfs_b) } != 0;
        let plan = return_state(
            quota,
            runtime,
            remaining,
            slice,
            list_empty,
            refresh_soon,
            slack_started,
        );
        if plan.actions & RETURN_BURST != 0 {
            // SAFETY: The bandwidth lock protects pool runtime.
            unsafe { bindings::rust_helper_cfsb_set_runtime(cfs_b, plan.runtime) };
        }
        if plan.actions & RETURN_SLACK != 0 {
            // SAFETY: This updates timer state under the bandwidth lock.
            unsafe {
                bindings::rust_helper_cfsb_set_slack_started(cfs_b, 1);
                bindings::rust_helper_cfsb_start_slack_timer(cfs_b)
            };
            record(Stage::ReturnSlack);
        }
        // SAFETY: The runqueue lock protects runtime remaining.
        unsafe { bindings::rust_helper_cfsb_set_runtime_remaining(cfs_rq, plan.runtime_remaining) };
    }
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Computes a quota refill state transition for focused tests.
#[export]
extern "C" fn rust_cfsb_test_refill(
    quota: u64,
    runtime: u64,
    runtime_snap: u64,
    burst: u64,
    burst_time: u64,
    nr_burst: c_int,
) -> RefillResult {
    refill_state(quota, runtime, runtime_snap, burst, burst_time, nr_burst)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Computes a runtime-assignment transition for focused tests.
#[export]
extern "C" fn rust_cfsb_test_assign(
    quota: u64,
    runtime: u64,
    target_runtime: u64,
    runtime_remaining: i64,
) -> AssignResult {
    assign_state(quota, runtime, target_runtime, runtime_remaining)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Computes a runtime-accounting decision for focused tests.
#[export]
extern "C" fn rust_cfsb_test_account(
    runtime_remaining: i64,
    delta_exec: u64,
    throttled: bool,
) -> i64 {
    account_state(runtime_remaining, delta_exec, throttled)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Computes a period-timer transition for focused tests.
#[export]
extern "C" fn rust_cfsb_test_period(
    quota: u64,
    throttled: bool,
    idle: bool,
    overrun: c_int,
    nr_periods: c_int,
    nr_throttled: c_int,
) -> PeriodResult {
    period_state(quota, throttled, idle, overrun, nr_periods, nr_throttled)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Returns whether another period distribution cycle is required.
#[export]
extern "C" fn rust_cfsb_test_period_distribute(throttled: bool, runtime: u64) -> bool {
    period_should_distribute(throttled, runtime)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Computes a slack-timer decision for focused tests.
#[export]
extern "C" fn rust_cfsb_test_slack(
    quota: u64,
    runtime: u64,
    slice: u64,
    refresh: bool,
    slack_started: bool,
) -> u32 {
    slack_state(quota, runtime, slice, refresh, slack_started)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Computes a runtime-return transition for focused tests.
#[export]
extern "C" fn rust_cfsb_test_return(
    quota: u64,
    runtime: u64,
    runtime_remaining: i64,
    slice: u64,
    list_empty: bool,
    refresh_soon: bool,
    slack_started: bool,
) -> ReturnResult {
    return_state(
        quota,
        runtime,
        runtime_remaining,
        slice,
        list_empty,
        refresh_soon,
        slack_started,
    )
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Returns whether a bandwidth period timer must start.
#[export]
extern "C" fn rust_cfsb_test_start(period_active: bool) -> bool {
    !period_active
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Returns the leaf-list action for an unthrottled fair runqueue.
#[export]
extern "C" fn rust_cfsb_test_leaf(load_empty: bool, on_list: bool) -> u32 {
    u32::from(leaf_action(load_empty, on_list))
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Observes all native bandwidth stages.
#[export]
extern "C" fn rust_cfsb_test_observe_all() {
    for stage in [
        Stage::RefillEntry,
        Stage::RefillQuota,
        Stage::RefillAdd,
        Stage::RefillSnap,
        Stage::RefillClamp,
        Stage::AssignEntry,
        Stage::AssignAmount,
        Stage::AssignStart,
        Stage::AssignComplete,
        Stage::AccountEntry,
        Stage::AccountDock,
        Stage::AccountThrottle,
        Stage::ThrottleEntry,
        Stage::ThrottleTarget,
        Stage::ThrottleAssign,
        Stage::ThrottleList,
        Stage::ThrottleHierarchy,
        Stage::ThrottleCommit,
        Stage::UnthrottleEntry,
        Stage::UnthrottleRuntime,
        Stage::UnthrottleList,
        Stage::UnthrottleHierarchy,
        Stage::UnthrottleFinish,
        Stage::PeriodEntry,
        Stage::PeriodRefill,
        Stage::PeriodDistribute,
        Stage::PeriodComplete,
        Stage::SlackEntry,
        Stage::SlackRefresh,
        Stage::SlackDistribute,
        Stage::ReturnEntry,
        Stage::ReturnLock,
        Stage::ReturnSlack,
        Stage::StartEntry,
        Stage::StartTimer,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Resets native bandwidth counters and failure injection.
#[export]
extern "C" fn rust_cfsb_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Returns one native bandwidth stage counter.
#[export]
extern "C" fn rust_cfsb_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Returns the number of consumed failure injections.
#[export]
extern "C" fn rust_cfsb_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Selects one stage for the next injected failure.
#[export]
extern "C" fn rust_cfsb_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SCHED_CFS_BANDWIDTH_KUNIT_TEST)]
/// Consumes a pending failure for one observed stage.
#[export]
extern "C" fn rust_cfsb_test_should_fail(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    // SAFETY: The range check above guarantees a valid Stage discriminant.
    consume_test_failure(unsafe { core::mem::transmute::<u32, Stage>(stage) })
}
