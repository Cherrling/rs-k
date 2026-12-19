// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler deadline bandwidth and replenishment state.
//!
//! Rust directly defines deadline bandwidth initialization, validation,
//! accounting, cpuset and hotplug checks, CBS replenishment, constrained
//! throttling, task transitions, and execution accounting. C retains shared
//! scheduler and task layouts, runqueue and deadline-tree primitives,
//! bandwidth locks, timers, accounting operations, callbacks, and complete
//! fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::ptr::{addr_of, addr_of_mut};
use macros::export;

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Cpumask = bindings::cpumask;
type DlBw = bindings::dl_bw;
type DlRq = bindings::dl_rq;
type Rq = bindings::rq;
type SchedDlEntity = bindings::sched_dl_entity;
type Task = bindings::task_struct;

const BW_SHIFT: u32 = bindings::RUST_SCHED_DL_BW_BW_SHIFT;
const RATIO_SHIFT: u32 = bindings::RUST_SCHED_DL_BW_RATIO_SHIFT;
const DL_SCALE: u32 = bindings::RUST_SCHED_DL_BW_DL_SCALE;
const RUNTIME_INF: u64 = u64::MAX;

const ENQUEUE_WAKEUP: c_int = bindings::RUST_SCHED_DL_BW_ENQUEUE_WAKEUP as c_int;
const ENQUEUE_RESTORE: c_int = bindings::RUST_SCHED_DL_BW_ENQUEUE_RESTORE as c_int;
const ENQUEUE_MOVE: c_int = bindings::RUST_SCHED_DL_BW_ENQUEUE_MOVE as c_int;
const ENQUEUE_MIGRATING: c_int = bindings::RUST_SCHED_DL_BW_ENQUEUE_MIGRATING as c_int;
const ENQUEUE_REPLENISH: c_int = bindings::RUST_SCHED_DL_BW_ENQUEUE_REPLENISH as c_int;
const ENQUEUE_MIGRATED: c_int = bindings::RUST_SCHED_DL_BW_ENQUEUE_MIGRATED as c_int;

const DEQUEUE_SLEEP: c_int = bindings::RUST_SCHED_DL_BW_DEQUEUE_SLEEP as c_int;
const DEQUEUE_SAVE: c_int = bindings::RUST_SCHED_DL_BW_DEQUEUE_SAVE as c_int;
const DEQUEUE_MIGRATING: c_int = bindings::RUST_SCHED_DL_BW_DEQUEUE_MIGRATING as c_int;

const REQUEST_DEACTIVATE: c_int = 0;
const REQUEST_ALLOC: c_int = 1;
const REQUEST_FREE: c_int = 2;

const PLAN_TOUCH: u32 = 0x01;
const PLAN_LAGGED: u32 = 0x02;
const PLAN_CLEAR_ARMED: u32 = 0x04;
const PLAN_ARM_DEFER: u32 = 0x08;

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const ENQUEUE_RETURN: u32 = 0x01;
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const ENQUEUE_WAKEUP_ACTION: u32 = 0x02;
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const ENQUEUE_FILL: u32 = 0x04;
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const ENQUEUE_RESET: u32 = 0x08;
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const ENQUEUE_WAIT: u32 = 0x10;
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const ENQUEUE_COMMIT: u32 = 0x20;

const SCHED_FLAG_DL_OVERRUN: u32 = bindings::SCHED_FLAG_DL_OVERRUN;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Visited = 1,
    InitBw = 2,
    GlobalValidate = 3,
    InitRqRatio = 4,
    DoGlobal = 5,
    CpusetShrink = 6,
    Manage = 7,
    Deactivate = 8,
    Alloc = 9,
    Free = 10,
    ReplenishPeriod = 11,
    Setup = 12,
    Overflow = 13,
    Replenish = 14,
    RevisedWakeup = 15,
    Update = 16,
    NextPeriod = 17,
    StartTimer = 18,
    Constrained = 19,
    RuntimeExceeded = 20,
    TaskContending = 21,
    TaskNonContending = 22,
    EnqueueEntity = 23,
    DequeueEntity = 24,
    EnqueueTask = 25,
    DequeueTask = 26,
    TaskTick = 27,
    UpdateCurrSe = 28,
    UpdateCurr = 29,
}

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const ENTRY_COUNT: usize = 29;
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if FAIL_ENTRY.load(Ordering::Acquire) != entry as u32 {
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

#[cfg(not(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST))]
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

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
impl Entry {
    fn from_u32(value: u32) -> Option<Self> {
        let entry = match value {
            value if value == Self::Visited as u32 => Self::Visited,
            value if value == Self::InitBw as u32 => Self::InitBw,
            value if value == Self::GlobalValidate as u32 => Self::GlobalValidate,
            value if value == Self::InitRqRatio as u32 => Self::InitRqRatio,
            value if value == Self::DoGlobal as u32 => Self::DoGlobal,
            value if value == Self::CpusetShrink as u32 => Self::CpusetShrink,
            value if value == Self::Manage as u32 => Self::Manage,
            value if value == Self::Deactivate as u32 => Self::Deactivate,
            value if value == Self::Alloc as u32 => Self::Alloc,
            value if value == Self::Free as u32 => Self::Free,
            value if value == Self::ReplenishPeriod as u32 => Self::ReplenishPeriod,
            value if value == Self::Setup as u32 => Self::Setup,
            value if value == Self::Overflow as u32 => Self::Overflow,
            value if value == Self::Replenish as u32 => Self::Replenish,
            value if value == Self::RevisedWakeup as u32 => Self::RevisedWakeup,
            value if value == Self::Update as u32 => Self::Update,
            value if value == Self::NextPeriod as u32 => Self::NextPeriod,
            value if value == Self::StartTimer as u32 => Self::StartTimer,
            value if value == Self::Constrained as u32 => Self::Constrained,
            value if value == Self::RuntimeExceeded as u32 => Self::RuntimeExceeded,
            value if value == Self::TaskContending as u32 => Self::TaskContending,
            value if value == Self::TaskNonContending as u32 => Self::TaskNonContending,
            value if value == Self::EnqueueEntity as u32 => Self::EnqueueEntity,
            value if value == Self::DequeueEntity as u32 => Self::DequeueEntity,
            value if value == Self::EnqueueTask as u32 => Self::EnqueueTask,
            value if value == Self::DequeueTask as u32 => Self::DequeueTask,
            value if value == Self::TaskTick as u32 => Self::TaskTick,
            value if value == Self::UpdateCurrSe as u32 => Self::UpdateCurrSe,
            value if value == Self::UpdateCurr as u32 => Self::UpdateCurr,
            _ => return None,
        };
        Some(entry)
    }
}

fn time_before(a: u64, b: u64) -> bool {
    // SAFETY: The helper is a pure signed-difference comparison.
    unsafe { bindings::rust_helper_sched_dl_bw_time_before(a, b) }
}

fn overflow_pending(infinite: bool, limit: u64, total: u64, old_bw: u64, new_bw: u64) -> bool {
    !infinite && limit < total.wrapping_sub(old_bw).wrapping_add(new_bw)
}

fn deactivate_pending(
    infinite: bool,
    limit: u64,
    total: u64,
    server_bw: u64,
    remaining_cpus: c_int,
) -> bool {
    if total.wrapping_sub(server_bw) == 0 {
        false
    } else if remaining_cpus == 0 {
        true
    } else {
        overflow_pending(infinite, limit, total, server_bw, 0)
    }
}

fn entity_overflow_values(
    inherited_deadline: u64,
    inherited_runtime: u64,
    runtime: i64,
    deadline: u64,
    now: u64,
) -> bool {
    let left = (inherited_deadline >> DL_SCALE).wrapping_mul((runtime >> DL_SCALE) as u64);
    let right =
        (deadline.wrapping_sub(now) >> DL_SCALE).wrapping_mul(inherited_runtime >> DL_SCALE);
    time_before(right, left)
}

#[derive(Clone, Copy)]
struct ReplenishPlan {
    deadline: u64,
    runtime: i64,
    actions: u32,
}

#[allow(clippy::too_many_arguments)]
fn replenish_policy(
    mut runtime: i64,
    mut deadline: u64,
    relative_deadline: u64,
    inherited_runtime: u64,
    inherited_deadline: u64,
    inherited_period: u64,
    now: u64,
    yielded: bool,
    armed: bool,
    defer: bool,
    defer_running: bool,
    boosted: bool,
) -> ReplenishPlan {
    let mut actions = PLAN_TOUCH;

    if relative_deadline == 0
        || (armed
            && entity_overflow_values(
                inherited_deadline,
                inherited_runtime,
                runtime,
                deadline,
                now,
            ))
    {
        deadline = now.wrapping_add(inherited_deadline);
        runtime = inherited_runtime as i64;
    }

    if yielded && runtime > 0 {
        runtime = 0;
    }

    while runtime <= 0 {
        deadline = deadline.wrapping_add(inherited_period);
        runtime = runtime.wrapping_add(inherited_runtime as i64);
    }

    if time_before(deadline, now) {
        actions |= PLAN_LAGGED;
        deadline = now.wrapping_add(inherited_deadline);
        runtime = inherited_runtime as i64;
        if defer && !defer_running {
            actions |= PLAN_CLEAR_ARMED;
        }
    }

    if armed {
        actions |= PLAN_CLEAR_ARMED;
    } else if actions & PLAN_CLEAR_ARMED == 0
        && defer
        && !defer_running
        && time_before(now, deadline.wrapping_sub(runtime as u64))
        && !boosted
    {
        actions |= PLAN_ARM_DEFER;
    }

    ReplenishPlan {
        deadline,
        runtime,
        actions,
    }
}

fn constrained_to_throttle(
    deadline_before_now: bool,
    now_before_next: bool,
    boosted: bool,
    timer_started: bool,
) -> bool {
    deadline_before_now && now_before_next && !boosted && timer_started
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
fn enqueue_policy(
    flags: c_int,
    throttled: bool,
    defer: bool,
    boosted: bool,
    deadline_before_now: bool,
    timer_started: bool,
) -> u32 {
    let mut actions = 0;

    if !defer && throttled && flags & ENQUEUE_REPLENISH == 0 {
        actions |= ENQUEUE_RETURN;
        if flags & ENQUEUE_WAKEUP != 0 {
            actions |= ENQUEUE_WAKEUP_ACTION;
        }
        return actions;
    }

    if flags & ENQUEUE_WAKEUP != 0 {
        actions |= ENQUEUE_WAKEUP_ACTION;
    } else if flags & ENQUEUE_REPLENISH != 0 {
        actions |= ENQUEUE_FILL;
    } else if flags & ENQUEUE_MOVE != 0 && !boosted && deadline_before_now {
        actions |= ENQUEUE_RESET;
    }

    if throttled && timer_started {
        actions |= ENQUEUE_WAIT;
    } else {
        actions |= ENQUEUE_COMMIT;
    }
    actions
}

fn adjusted_dequeue_flags(flags: c_int, migrating: bool) -> c_int {
    if migrating {
        flags | DEQUEUE_MIGRATING
    } else {
        flags
    }
}

/// Tests the root-domain visit cookie for one CPU.
///
/// # Safety
///
/// `cpu` must identify a live possible CPU. The caller must hold the scheduler
/// RCU section or global serialization that keeps the root domain live.
unsafe fn dl_bw_visited_inner(cpu: c_int, cookie: u64) -> bool {
    // SAFETY: The caller supplies a valid CPU index.
    let root = unsafe { bindings::rust_helper_sched_dl_bw_root_of_cpu(cpu) };
    // SAFETY: The root domain remains live for the scheduler RCU section or
    // the caller's scheduler-domain serialization.
    let visited = unsafe { bindings::rust_helper_sched_dl_bw_root_visit_cookie(root) == cookie };
    if visited {
        return true;
    }

    // SAFETY: The selected root domain permits visit-cookie publication.
    unsafe { bindings::rust_helper_sched_dl_bw_set_root_visit_cookie(root, cookie) };
    false
}

/// Tests whether a root domain was already visited for one global update.
///
/// # Safety
///
/// `cpu` must identify a live possible CPU. The caller must serialize global
/// deadline-bandwidth updates.
#[export]
unsafe extern "C" fn dl_bw_visited(cpu: c_int, cookie: u64) -> bool {
    if !admit(Entry::Visited) || !progress(Entry::Visited) {
        return false;
    }

    // SAFETY: The caller documented a live CPU and global serialization.
    let visited = unsafe { dl_bw_visited_inner(cpu, cookie) };
    complete(Entry::Visited);
    visited
}

/// Initializes one root-domain deadline-bandwidth controller.
///
/// # Safety
///
/// `dl_b` must point to live, writable bandwidth storage.
#[export]
unsafe extern "C" fn init_dl_bw(dl_b: *mut DlBw) {
    if !admit(Entry::InitBw) || !progress(Entry::InitBw) {
        return;
    }

    // SAFETY: The global realtime configuration is monotonic under its
    // scheduler lock.
    let runtime = unsafe { bindings::rust_helper_sched_dl_bw_global_runtime() };
    // SAFETY: The global realtime period query has no pointer argument.
    let period = unsafe { bindings::rust_helper_sched_dl_bw_global_period() };
    let limit = if runtime == RUNTIME_INF {
        RUNTIME_INF
    } else {
        // SAFETY: The retained ratio primitive preserves scheduler arithmetic.
        unsafe { bindings::rust_helper_sched_dl_bw_to_ratio(period, runtime) }
    };

    // SAFETY: The caller supplies live bandwidth storage.
    unsafe {
        bindings::rust_helper_sched_dl_bw_init_lock(dl_b);
        bindings::rust_helper_sched_dl_bw_set_limit(dl_b, limit);
        bindings::rust_helper_sched_dl_bw_set_total(dl_b, 0);
    }
    complete(Entry::InitBw);
}

fn validate_global_bandwidth(period: u64, runtime: u64, cookie: u64) -> c_int {
    // SAFETY: The retained ratio primitive preserves scheduler arithmetic.
    let new_bw = unsafe { bindings::rust_helper_sched_dl_bw_to_ratio(period, runtime) };
    // SAFETY: The CPU count bounds the possible CPU range.
    let cpu_count = unsafe { bindings::rust_helper_sched_dl_bw_nr_cpu_ids() };
    let busy = -(bindings::EBUSY as c_int);

    for cpu in 0..cpu_count {
        // SAFETY: Online CPU predicates do not dereference caller storage.
        if !unsafe { bindings::rust_helper_sched_dl_bw_cpu_online(cpu) } {
            continue;
        }
        // SAFETY: Online CPUs have live root-domain state under scheduler RCU.
        unsafe { bindings::rust_helper_sched_dl_bw_rcu_lock_sched() };
        // SAFETY: The RCU section permits root-domain traversal.
        let already_visited = unsafe { dl_bw_visited_inner(cpu, cookie) };
        if already_visited {
            // SAFETY: This releases the scheduler RCU section above.
            unsafe { bindings::rust_helper_sched_dl_bw_rcu_unlock_sched() };
            continue;
        }

        // SAFETY: Scheduler RCU keeps the root domain live.
        let dl_b = unsafe { bindings::rust_helper_sched_dl_bw_of(cpu) };
        // SAFETY: Scheduler RCU keeps the CPU mask live.
        let cpus = unsafe { bindings::rust_helper_sched_dl_bw_cpus(cpu) };
        let mut flags: c_ulong = 0;
        // SAFETY: This acquires the root-domain bandwidth spinlock.
        unsafe { bindings::rust_helper_sched_dl_bw_lock_irqsave(dl_b, &mut flags) };
        // SAFETY: The lock protects the total reservation.
        let total = unsafe { bindings::rust_helper_sched_dl_bw_total(dl_b) };
        if new_bw.wrapping_mul(cpus as u64) < total {
            // SAFETY: This releases the bandwidth spinlock acquired above.
            unsafe { bindings::rust_helper_sched_dl_bw_unlock_irqrestore(dl_b, flags) };
            // SAFETY: This releases the scheduler RCU section above.
            unsafe { bindings::rust_helper_sched_dl_bw_rcu_unlock_sched() };
            return busy;
        }
        // SAFETY: This releases the bandwidth spinlock acquired above.
        unsafe { bindings::rust_helper_sched_dl_bw_unlock_irqrestore(dl_b, flags) };
        // SAFETY: This releases the scheduler RCU section above.
        unsafe { bindings::rust_helper_sched_dl_bw_rcu_unlock_sched() };
    }

    0
}

/// Validates that a new global deadline ratio covers every root domain.
///
/// # Caller requirements
///
/// The caller must hold the scheduler realtime-configuration mutex.
#[export]
extern "C" fn sched_dl_global_validate() -> c_int {
    if !admit(Entry::GlobalValidate) || !progress(Entry::GlobalValidate) {
        return 0;
    }

    // SAFETY: Global realtime bandwidth queries have no pointer arguments.
    let runtime = unsafe { bindings::rust_helper_sched_dl_bw_global_runtime() };
    // SAFETY: Global realtime period queries have no pointer arguments.
    let period = unsafe { bindings::rust_helper_sched_dl_bw_global_period() };
    // SAFETY: The global cookie update is serialized by the configuration
    // mutex.
    let cookie = unsafe { bindings::rust_helper_sched_dl_bw_next_cookie() };
    let result = validate_global_bandwidth(period, runtime, cookie);
    complete(Entry::GlobalValidate);
    result
}

fn init_rq_ratio_inner(runtime: u64, period: u64, dl_rq: *mut DlRq) {
    let (ratio, budget) = if runtime == RUNTIME_INF {
        (1u64 << RATIO_SHIFT, 1u64 << BW_SHIFT)
    } else {
        // SAFETY: The retained ratio primitive preserves scheduler arithmetic.
        let ratio = unsafe {
            bindings::rust_helper_sched_dl_bw_to_ratio(runtime, period) >> (BW_SHIFT - RATIO_SHIFT)
        };
        // SAFETY: The retained ratio primitive preserves scheduler arithmetic.
        let budget = unsafe { bindings::rust_helper_sched_dl_bw_to_ratio(period, runtime) };
        (ratio, budget)
    };

    // SAFETY: The caller supplies live deadline-runqueue storage.
    unsafe {
        bindings::rust_helper_sched_dl_bw_set_rq_bw_ratio(dl_rq, ratio);
        bindings::rust_helper_sched_dl_bw_set_rq_max_bw(dl_rq, budget);
        bindings::rust_helper_sched_dl_bw_set_rq_extra_bw(dl_rq, budget);
    }
}

/// Recomputes one runqueue's deadline reclaim ratios.
///
/// # Safety
///
/// `dl_rq` must point to live, writable deadline-runqueue storage.
#[export]
unsafe extern "C" fn init_dl_rq_bw_ratio(dl_rq: *mut DlRq) {
    if !admit(Entry::InitRqRatio) || !progress(Entry::InitRqRatio) {
        return;
    }

    // SAFETY: Global realtime bandwidth queries have no pointer arguments.
    let runtime = unsafe { bindings::rust_helper_sched_dl_bw_global_runtime() };
    // SAFETY: Global realtime period queries have no pointer arguments.
    let period = unsafe { bindings::rust_helper_sched_dl_bw_global_period() };
    init_rq_ratio_inner(runtime, period, dl_rq);
    complete(Entry::InitRqRatio);
}

fn do_global_inner() {
    // SAFETY: Global realtime bandwidth queries have no pointer arguments.
    let runtime = unsafe { bindings::rust_helper_sched_dl_bw_global_runtime() };
    // SAFETY: Global realtime period queries have no pointer arguments.
    let period = unsafe { bindings::rust_helper_sched_dl_bw_global_period() };
    let new_bw = if runtime == RUNTIME_INF {
        RUNTIME_INF
    } else {
        // SAFETY: The retained ratio primitive preserves scheduler arithmetic.
        unsafe { bindings::rust_helper_sched_dl_bw_to_ratio(period, runtime) }
    };
    // SAFETY: The global cookie update is serialized by the configuration
    // mutex.
    let cookie = unsafe { bindings::rust_helper_sched_dl_bw_next_cookie() };
    // SAFETY: The CPU count bounds the possible CPU range.
    let cpu_count = unsafe { bindings::rust_helper_sched_dl_bw_nr_cpu_ids() };

    for cpu in 0..cpu_count {
        // SAFETY: The possible-CPU predicate does not dereference storage.
        if !unsafe { bindings::rust_helper_sched_dl_bw_cpu_possible(cpu) } {
            continue;
        }
        // SAFETY: Possible CPUs have live per-CPU runqueue storage.
        let dl_rq = unsafe { bindings::rust_helper_sched_dl_bw_dl_rq(cpu) };
        init_rq_ratio_inner(runtime, period, dl_rq);
    }

    for cpu in 0..cpu_count {
        // SAFETY: The possible-CPU predicate does not dereference storage.
        if !unsafe { bindings::rust_helper_sched_dl_bw_cpu_possible(cpu) } {
            continue;
        }
        // SAFETY: Possible CPUs have live root-domain state under scheduler RCU.
        unsafe { bindings::rust_helper_sched_dl_bw_rcu_lock_sched() };
        // SAFETY: The RCU section permits root-domain traversal.
        if unsafe { dl_bw_visited_inner(cpu, cookie) } {
            // SAFETY: This releases the scheduler RCU section above.
            unsafe { bindings::rust_helper_sched_dl_bw_rcu_unlock_sched() };
            continue;
        }

        // SAFETY: Scheduler RCU keeps the root domain live.
        let dl_b = unsafe { bindings::rust_helper_sched_dl_bw_of(cpu) };
        let mut flags: c_ulong = 0;
        // SAFETY: This acquires the root-domain bandwidth spinlock.
        unsafe { bindings::rust_helper_sched_dl_bw_lock_irqsave(dl_b, &mut flags) };
        // SAFETY: The lock protects the root-domain ratio.
        unsafe { bindings::rust_helper_sched_dl_bw_set_limit(dl_b, new_bw) };
        // SAFETY: This releases the bandwidth spinlock acquired above.
        unsafe { bindings::rust_helper_sched_dl_bw_unlock_irqrestore(dl_b, flags) };
        // SAFETY: This releases the scheduler RCU section above.
        unsafe { bindings::rust_helper_sched_dl_bw_rcu_unlock_sched() };
    }
}

/// Publishes a validated global deadline ratio to all root domains.
///
/// # Caller requirements
///
/// The caller must hold the scheduler realtime-configuration and domain
/// mutexes after a successful global validation.
#[export]
extern "C" fn sched_dl_do_global() {
    if !admit(Entry::DoGlobal) || !progress(Entry::DoGlobal) {
        return;
    }

    do_global_inner();
    complete(Entry::DoGlobal);
}

fn cpuset_shrink_allowed(cur: *const Cpumask, trial: *const Cpumask) -> c_int {
    // SAFETY: Both masks are live for the cpuset check.
    unsafe { bindings::rust_helper_sched_dl_bw_rcu_lock_sched() };
    // SAFETY: The current mask is nonempty and names a root domain.
    let cpu = unsafe { bindings::rust_helper_sched_dl_bw_cpumask_any(cur) };
    // SAFETY: Scheduler RCU keeps the root domain live.
    let dl_b = unsafe { bindings::rust_helper_sched_dl_bw_of(cpu) };
    // SAFETY: The trial mask remains live for this call.
    let cap = unsafe { bindings::rust_helper_sched_dl_bw_capacity_of_mask(trial) };
    let mut flags: c_ulong = 0;
    // SAFETY: This acquires the root-domain bandwidth spinlock.
    unsafe { bindings::rust_helper_sched_dl_bw_lock_irqsave(dl_b, &mut flags) };
    // SAFETY: The lock protects the controller limit and allocation.
    let limit = unsafe { bindings::rust_helper_sched_dl_bw_limit(dl_b) };
    // SAFETY: The lock protects the controller limit and allocation.
    let total = unsafe { bindings::rust_helper_sched_dl_bw_total(dl_b) };
    let infinite = limit == RUNTIME_INF;
    let scaled = if infinite {
        0
    } else {
        // SAFETY: Capacity scaling uses retained scheduler arithmetic.
        unsafe { bindings::rust_helper_sched_dl_bw_cap_scale(limit, cap) }
    };
    let overflow = overflow_pending(infinite, scaled, total, 0, 0);
    // SAFETY: This releases the bandwidth spinlock acquired above.
    unsafe { bindings::rust_helper_sched_dl_bw_unlock_irqrestore(dl_b, flags) };
    // SAFETY: This releases the scheduler RCU section above.
    unsafe { bindings::rust_helper_sched_dl_bw_rcu_unlock_sched() };

    if overflow {
        0
    } else {
        1
    }
}

/// Checks whether deadline reservations fit in a shrunk cpuset.
///
/// # Safety
///
/// `cur` must be a live nonempty cpuset mask. `trial` must remain live for
/// the complete call.
#[export]
unsafe extern "C" fn dl_cpuset_cpumask_can_shrink(
    cur: *const Cpumask,
    trial: *const Cpumask,
) -> c_int {
    if !admit(Entry::CpusetShrink) || !progress(Entry::CpusetShrink) {
        return 0;
    }

    // The caller documented both masks as live and `cur` nonempty.
    let result = cpuset_shrink_allowed(cur, trial);
    complete(Entry::CpusetShrink);
    result
}

fn manage_bandwidth_inner(request: c_int, cpu: c_int, dl_bw: u64) -> c_int {
    // SAFETY: This brackets the root-domain lookup.
    unsafe { bindings::rust_helper_sched_dl_bw_rcu_lock_sched() };
    // SAFETY: Scheduler RCU keeps the root domain live.
    let controller = unsafe { bindings::rust_helper_sched_dl_bw_of(cpu) };
    let mut flags: c_ulong = 0;
    // SAFETY: This acquires the root-domain bandwidth spinlock.
    unsafe { bindings::rust_helper_sched_dl_bw_lock_irqsave(controller, &mut flags) };
    // SAFETY: The lock protects root-domain capacity accounting.
    let mut cap = unsafe { bindings::rust_helper_sched_dl_bw_capacity(cpu) };
    let mut overflow = false;

    match request {
        REQUEST_FREE => {
            // SAFETY: The bandwidth lock protects the reservation counters.
            let cpus = unsafe { bindings::rust_helper_sched_dl_bw_cpus(cpu) };
            // SAFETY: The lock protects the reservation counters.
            unsafe { bindings::rust_helper_sched_dl_bw_account_sub(controller, dl_bw, cpus) };
        }
        REQUEST_ALLOC => {
            // SAFETY: The lock protects the controller limit and allocation.
            let limit = unsafe { bindings::rust_helper_sched_dl_bw_limit(controller) };
            // SAFETY: The lock protects the controller limit and allocation.
            let total = unsafe { bindings::rust_helper_sched_dl_bw_total(controller) };
            let infinite = limit == RUNTIME_INF;
            let scaled = if infinite {
                0
            } else {
                // SAFETY: Capacity scaling uses retained scheduler arithmetic.
                unsafe { bindings::rust_helper_sched_dl_bw_cap_scale(limit, cap) }
            };
            overflow = overflow_pending(infinite, scaled, total, 0, dl_bw);
            if !overflow {
                // SAFETY: The bandwidth lock protects reservation counters.
                let cpus = unsafe { bindings::rust_helper_sched_dl_bw_cpus(cpu) };
                // SAFETY: The lock protects reservation counters.
                unsafe { bindings::rust_helper_sched_dl_bw_account_add(controller, dl_bw, cpus) };
            }
        }
        REQUEST_DEACTIVATE => {
            // SAFETY: CPU capacity queries have no pointer arguments.
            let cpu_cap = unsafe { bindings::rust_helper_sched_dl_bw_cpu_capacity(cpu) };
            cap = cap.wrapping_sub(cpu_cap);
            // SAFETY: The CPU index names live DL-server bandwidth state.
            let server_bw = unsafe { bindings::rust_helper_sched_dl_bw_server_read_bw(cpu) };
            // SAFETY: The lock protects the controller limit and allocation.
            let limit = unsafe { bindings::rust_helper_sched_dl_bw_limit(controller) };
            // SAFETY: The lock protects the controller limit and allocation.
            let total = unsafe { bindings::rust_helper_sched_dl_bw_total(controller) };
            // SAFETY: The lock protects the active CPU count.
            let cpus = unsafe { bindings::rust_helper_sched_dl_bw_cpus(cpu) };
            let infinite = limit == RUNTIME_INF;
            let scaled = if infinite {
                0
            } else {
                // SAFETY: Capacity scaling uses retained scheduler arithmetic.
                unsafe { bindings::rust_helper_sched_dl_bw_cap_scale(limit, cap) }
            };
            overflow = deactivate_pending(infinite, scaled, total, server_bw, cpus.wrapping_sub(1));
        }
        _ => {}
    }

    // SAFETY: This releases the bandwidth spinlock acquired above.
    unsafe { bindings::rust_helper_sched_dl_bw_unlock_irqrestore(controller, flags) };
    // SAFETY: This releases the scheduler RCU section above.
    unsafe { bindings::rust_helper_sched_dl_bw_rcu_unlock_sched() };

    if overflow {
        -(bindings::EBUSY as c_int)
    } else {
        0
    }
}

/// Reserves, frees, or tests deadline bandwidth for one CPU.
///
/// # Caller requirements
///
/// `cpu` must identify a live CPU and `request` must use a retained request
/// code. The caller must serialize root-domain topology changes.
#[export]
extern "C" fn dl_bw_manage(request: c_int, cpu: c_int, dl_bw: u64) -> c_int {
    if !admit(Entry::Manage) || !progress(Entry::Manage) {
        return 0;
    }

    let result = manage_bandwidth_inner(request, cpu, dl_bw);
    complete(Entry::Manage);
    result
}

/// Checks whether a CPU can be deactivated with its current reservations.
///
/// # Caller requirements
///
/// `cpu` must identify a live online CPU. The caller must serialize CPU
/// hotplug admission.
#[export]
extern "C" fn dl_bw_deactivate(cpu: c_int) -> c_int {
    if !admit(Entry::Deactivate) || !progress(Entry::Deactivate) {
        return 0;
    }

    let result = manage_bandwidth_inner(REQUEST_DEACTIVATE, cpu, 0);
    complete(Entry::Deactivate);
    result
}

/// Reserves deadline bandwidth in the CPU's root domain.
///
/// # Caller requirements
///
/// `cpu` must identify a live CPU in the destination root domain.
#[export]
extern "C" fn dl_bw_alloc(cpu: c_int, dl_bw: u64) -> c_int {
    if !admit(Entry::Alloc) || !progress(Entry::Alloc) {
        return 0;
    }

    let result = manage_bandwidth_inner(REQUEST_ALLOC, cpu, dl_bw);
    complete(Entry::Alloc);
    result
}

/// Releases deadline bandwidth from the CPU's root domain.
///
/// # Caller requirements
///
/// `cpu` must identify a live CPU in the source root domain.
#[export]
extern "C" fn dl_bw_free(cpu: c_int, dl_bw: u64) {
    if !admit(Entry::Free) || !progress(Entry::Free) {
        return;
    }

    let _ = manage_bandwidth_inner(REQUEST_FREE, cpu, dl_bw);
    complete(Entry::Free);
}

/// Returns the priority-inheritance source for a deadline entity.
///
/// # Safety
///
/// `dl_se` and its priority-inheritance source must remain live for the
/// caller's scheduler operation.
unsafe fn inherited_entity(dl_se: *const SchedDlEntity) -> *const SchedDlEntity {
    // SAFETY: The entity remains live for the caller's scheduler operation.
    let pi = unsafe { (*dl_se).pi_se };
    if pi.is_null() {
        dl_se
    } else {
        pi.cast_const()
    }
}

/// Starts a fresh CBS period and applies deferred throttling.
///
/// # Safety
///
/// `dl_se` and `rq` must remain live, `rq` must be locked, and the entity's
/// priority-inheritance source must remain live.
unsafe fn replenish_period_inner(dl_se: *mut SchedDlEntity, rq: *mut Rq) {
    // SAFETY: The caller supplies live entity and runqueue storage.
    let pi = unsafe { inherited_entity(dl_se) };
    // SAFETY: The inherited entity shares the caller's scheduler lifetime.
    let inherited_deadline = unsafe { (*pi).dl_deadline };
    // SAFETY: The inherited entity shares the caller's scheduler lifetime.
    let inherited_runtime = unsafe { (*pi).dl_runtime };
    // SAFETY: The runqueue remains live with its lock held.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };

    // SAFETY: The caller owns the deadline entity for this transition.
    unsafe {
        (*dl_se).deadline = now.wrapping_add(inherited_deadline);
        (*dl_se).runtime = inherited_runtime as i64;
    }
    // A deferred reservation waits for its activation point unless it is
    // already handling a starvation activation.
    // SAFETY: The caller owns the entity's state bitfields.
    if unsafe { (*dl_se).dl_defer() != 0 && (*dl_se).dl_defer_running() == 0 } {
        // SAFETY: The runqueue lock protects the entity transition.
        unsafe {
            (*dl_se).set_dl_throttled(1);
            (*dl_se).set_dl_defer_armed(1);
        }
    }
    // SAFETY: The trace callback only reads the committed entity state.
    unsafe { bindings::rust_helper_sched_dl_bw_trace_replenish(dl_se.cast(), rq) };
}

/// Starts a new deadline instance for an entity.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn replenish_dl_new_period(dl_se: *mut SchedDlEntity, rq: *mut Rq) {
    if !admit(Entry::ReplenishPeriod) || !progress(Entry::ReplenishPeriod) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks for this state
    // transition.
    unsafe {
        replenish_period_inner(dl_se, rq);
    }
    complete(Entry::ReplenishPeriod);
}

/// Initializes an unthrottled deadline entity's period.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn setup_new_entity_inner(dl_se: *mut SchedDlEntity) {
    // SAFETY: The entity identifies its owning live runqueue.
    let rq = unsafe { bindings::rust_helper_sched_dl_bw_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue clock is stable under the runqueue lock.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
    // SAFETY: The helper projects the entity's PI relation.
    let boosted = unsafe { bindings::rust_helper_sched_dl_bw_is_boosted(dl_se.cast()) };
    // SAFETY: The helper publishes the retained diagnostic.
    unsafe { bindings::rust_helper_sched_dl_bw_warn(boosted) };
    // SAFETY: The caller protects the entity deadline.
    let deadline = unsafe { (*dl_se).deadline };
    // SAFETY: The helper publishes the retained diagnostic.
    unsafe { bindings::rust_helper_sched_dl_bw_warn(time_before(now, deadline)) };
    // SAFETY: The runqueue lock protects the throttle bit.
    if unsafe { (*dl_se).dl_throttled() != 0 } {
        return;
    }

    // SAFETY: The runqueue lock protects the new-period publication.
    unsafe { replenish_period_inner(dl_se, rq) };
}

/// Replaces a deadline entity's current instance with a fresh period.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn setup_new_dl_entity(dl_se: *mut SchedDlEntity) {
    if !admit(Entry::Setup) || !progress(Entry::Setup) {
        return;
    }

    // SAFETY: The caller protects the entity and its runqueue.
    unsafe { setup_new_entity_inner(dl_se) };
    complete(Entry::Setup);
}

/// Tests whether scaled CBS runtime exceeds its deadline interval.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn entity_overflow_inner(dl_se: *mut SchedDlEntity, now: u64) -> bool {
    // SAFETY: The entity remains live under the caller's lock.
    let pi = unsafe { inherited_entity(dl_se) };
    // SAFETY: The inherited entity shares the caller's lifetime.
    let inherited_deadline = unsafe { (*pi).dl_deadline };
    // SAFETY: The inherited entity shares the caller's lifetime.
    let inherited_runtime = unsafe { (*pi).dl_runtime };
    // SAFETY: The caller protects the entity runtime and deadline.
    let runtime = unsafe { (*dl_se).runtime };
    // SAFETY: The caller protects the entity runtime and deadline.
    let deadline = unsafe { (*dl_se).deadline };
    entity_overflow_values(
        inherited_deadline,
        inherited_runtime,
        runtime,
        deadline,
        now,
    )
}

/// Tests whether the remaining CBS budget exceeds its allowed density.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
#[export]
unsafe extern "C" fn dl_entity_overflow(dl_se: *mut SchedDlEntity, now: u64) -> bool {
    if !admit(Entry::Overflow) || !progress(Entry::Overflow) {
        return false;
    }

    // SAFETY: The caller protects the deadline entity.
    let overflow = unsafe { entity_overflow_inner(dl_se, now) };
    complete(Entry::Overflow);
    overflow
}

/// Advances or rebuilds a deadline entity's CBS period.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn replenish_entity_inner(dl_se: *mut SchedDlEntity) {
    // SAFETY: The entity identifies its owning live runqueue.
    let rq = unsafe { bindings::rust_helper_sched_dl_bw_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue clock is stable under the runqueue lock.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
    // SAFETY: The entity remains live under the runqueue lock.
    let pi = unsafe { inherited_entity(dl_se) };
    // SAFETY: The inherited entity shares the caller's lifetime.
    let inherited_runtime = unsafe { (*pi).dl_runtime };
    // SAFETY: The inherited entity shares the caller's lifetime.
    let inherited_deadline = unsafe { (*pi).dl_deadline };
    // SAFETY: The inherited entity shares the caller's lifetime.
    let inherited_period = unsafe { (*pi).dl_period };
    // SAFETY: The runqueue lock protects every entity field read here.
    let (runtime, deadline, yielded, armed, defer, defer_running, boosted) = unsafe {
        (
            (*dl_se).runtime,
            (*dl_se).deadline,
            (*dl_se).dl_yielded() != 0,
            (*dl_se).dl_defer_armed() != 0,
            (*dl_se).dl_defer() != 0,
            (*dl_se).dl_defer_running() != 0,
            bindings::rust_helper_sched_dl_bw_is_boosted(dl_se.cast()),
        )
    };

    // SAFETY: The inherited runtime is positive under CBS invariants.
    unsafe { bindings::rust_helper_sched_dl_bw_warn_once(inherited_runtime == 0) };
    // SAFETY: The caller holds the entity live under its runqueue lock.
    let relative_deadline = unsafe { (*dl_se).dl_deadline };
    let plan = replenish_policy(
        runtime,
        deadline,
        relative_deadline,
        inherited_runtime,
        inherited_deadline,
        inherited_period,
        now,
        yielded,
        armed,
        defer,
        defer_running,
        boosted,
    );

    if plan.actions & PLAN_LAGGED != 0 {
        // SAFETY: The helper preserves the deferred diagnostic ABI.
        unsafe { bindings::rust_helper_sched_dl_bw_print_replenish_lagged() };
        // SAFETY: C's lag recovery emits a replenishment trace after reset.
        unsafe { replenish_period_inner(dl_se, rq) };
    }
    // SAFETY: Apply the final planned values after any lag recovery.
    unsafe {
        (*dl_se).deadline = plan.deadline;
        (*dl_se).runtime = plan.runtime;
        (*dl_se).set_dl_yielded(0);
        (*dl_se).set_dl_throttled(0);
    }
    // SAFETY: The trace callback reads the committed replenished state.
    unsafe { bindings::rust_helper_sched_dl_bw_trace_replenish(dl_se.cast(), rq) };

    if plan.actions & PLAN_CLEAR_ARMED != 0 {
        // SAFETY: The runqueue lock protects the deferred activation bit.
        unsafe { (*dl_se).set_dl_defer_armed(0) };
        return;
    }

    if plan.actions & PLAN_ARM_DEFER != 0 {
        // SAFETY: The runqueue lock protects the deferred activation bits.
        unsafe {
            (*dl_se).set_dl_defer_armed(1);
            (*dl_se).set_dl_throttled(1);
        }
        // SAFETY: The caller holds the runqueue lock required by timer
        // startup.
        if unsafe { start_timer_inner(dl_se) } == 0 {
            // SAFETY: The runqueue lock protects timer cancellation.
            unsafe {
                bindings::rust_helper_sched_dl_bw_hrtimer_try_cancel(addr_of_mut!(
                    (*dl_se).dl_timer
                ))
            };
            // SAFETY: The runqueue lock protects the deferred activation bits.
            unsafe {
                (*dl_se).set_dl_defer_armed(0);
                (*dl_se).set_dl_throttled(0);
            }
        }
    }
}

/// Replenishes a CBS entity after runtime exhaustion or wakeup.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn replenish_dl_entity(dl_se: *mut SchedDlEntity) {
    if !admit(Entry::Replenish) || !progress(Entry::Replenish) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    unsafe { replenish_entity_inner(dl_se) };
    complete(Entry::Replenish);
}

/// Applies the revised wakeup rule to a constrained deadline entity.
///
/// # Safety
///
/// `dl_se` and `rq` must remain live and `rq` must be locked.
unsafe fn revised_wakeup_inner(dl_se: *mut SchedDlEntity, rq: *mut Rq) {
    // SAFETY: The runqueue clock is stable under the runqueue lock.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
    // SAFETY: The runqueue lock protects the entity.
    let (deadline, density) = unsafe { ((*dl_se).deadline, (*dl_se).dl_density) };
    let laxity = deadline.wrapping_sub(now);
    // SAFETY: The helper publishes the retained deadline diagnostic.
    unsafe { bindings::rust_helper_sched_dl_bw_warn(time_before(deadline, now)) };
    let runtime = (density.wrapping_mul(laxity) >> BW_SHIFT) as i64;
    // SAFETY: The runqueue lock protects runtime publication.
    unsafe { (*dl_se).runtime = runtime };
}

/// Applies the revisited CBS wakeup rule to a constrained-deadline entity.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn update_dl_revised_wakeup(dl_se: *mut SchedDlEntity, rq: *mut Rq) {
    if !admit(Entry::RevisedWakeup) || !progress(Entry::RevisedWakeup) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    unsafe { revised_wakeup_inner(dl_se, rq) };
    complete(Entry::RevisedWakeup);
}

/// Applies original or revised wakeup accounting to an entity.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn update_entity_inner(dl_se: *mut SchedDlEntity) {
    // SAFETY: The entity identifies its owning live runqueue.
    let rq = unsafe { bindings::rust_helper_sched_dl_bw_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue clock is stable under the runqueue lock.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
    // SAFETY: The runqueue lock protects all initial reads.
    let (deadline, dl_deadline, dl_period, defer, defer_running, server, boosted) = unsafe {
        (
            (*dl_se).deadline,
            (*dl_se).dl_deadline,
            (*dl_se).dl_period,
            (*dl_se).dl_defer() != 0,
            (*dl_se).dl_defer_running() != 0,
            (*dl_se).dl_server() != 0,
            bindings::rust_helper_sched_dl_bw_is_boosted(dl_se.cast()),
        )
    };
    let overdue = time_before(deadline, now);
    // SAFETY: The caller holds the entity and runqueue locks.
    let overflow = unsafe { entity_overflow_inner(dl_se, now) };

    if overdue || overflow {
        if (!(dl_deadline == dl_period) || (defer && defer_running)) && !overdue && !boosted {
            // SAFETY: The caller holds the runqueue lock.
            unsafe { revised_wakeup_inner(dl_se, rq) };
            return;
        }

        // SAFETY: The runqueue lock protects the running-defer bit.
        unsafe { (*dl_se).set_dl_defer_running(0) };
        // SAFETY: The runqueue lock protects the new-period commit.
        unsafe { replenish_period_inner(dl_se, rq) };
    } else if server && defer {
        // SAFETY: The runqueue lock protects the deferred activation bits.
        if unsafe { (*dl_se).dl_defer_running() == 0 } {
            // SAFETY: The runqueue lock protects the deferred activation bits.
            unsafe {
                (*dl_se).set_dl_defer_armed(1);
                (*dl_se).set_dl_throttled(1);
            }
        }
    }
}

/// Applies the original or revisited CBS wakeup rule to an entity.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn update_dl_entity(dl_se: *mut SchedDlEntity) {
    if !admit(Entry::Update) || !progress(Entry::Update) {
        return;
    }

    // SAFETY: The caller holds the runqueue lock.
    unsafe { update_entity_inner(dl_se) };
    complete(Entry::Update);
}

/// Computes the next relative deadline from retained CBS fields.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn next_period_inner(dl_se: *const SchedDlEntity) -> u64 {
    // SAFETY: The entity remains live under the caller's runqueue lock.
    let deadline = unsafe { (*dl_se).deadline };
    // SAFETY: The entity remains live under the caller's runqueue lock.
    let relative_deadline = unsafe { (*dl_se).dl_deadline };
    // SAFETY: The entity remains live under the caller's runqueue lock.
    let period = unsafe { (*dl_se).dl_period };
    deadline
        .wrapping_sub(relative_deadline)
        .wrapping_add(period)
}

/// Computes the next relative deadline period.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
#[export]
unsafe extern "C" fn dl_next_period(dl_se: *mut SchedDlEntity) -> u64 {
    if !admit(Entry::NextPeriod) || !progress(Entry::NextPeriod) {
        return 0;
    }

    // SAFETY: The caller protects the deadline entity.
    let next = unsafe { next_period_inner(dl_se) };
    complete(Entry::NextPeriod);
    next
}

/// Arms an entity's replenishment timer from the current runqueue clock.
///
/// # Safety
///
/// `dl_se` must remain live, its owning runqueue must be locked, and any
/// acquired task reference must remain owned by the timer callback.
unsafe fn start_timer_inner(dl_se: *mut SchedDlEntity) -> c_int {
    // SAFETY: The entity identifies its owning live runqueue.
    let rq = unsafe { bindings::rust_helper_sched_dl_bw_rq_of_entity(dl_se.cast()) };
    // SAFETY: The helper asserts the lock required by the timer path.
    unsafe { bindings::rust_helper_sched_dl_bw_assert_rq_held(rq) };

    // SAFETY: The runqueue lock protects timer state and entity fields.
    let armed = unsafe { (*dl_se).dl_defer_armed() != 0 };
    // SAFETY: The runqueue lock protects timer state and entity fields.
    let throttled = unsafe { (*dl_se).dl_throttled() != 0 };
    // SAFETY: The runqueue lock protects timer state and entity fields.
    let server = unsafe { (*dl_se).dl_server() != 0 };

    let act = if armed {
        // SAFETY: The helper publishes the retained invariant diagnostic.
        unsafe { bindings::rust_helper_sched_dl_bw_warn_once(!throttled) };
        // SAFETY: The runqueue lock protects the entity deadline and runtime.
        let deadline = unsafe { (*dl_se).deadline };
        // SAFETY: The runqueue lock protects the entity deadline and runtime.
        let runtime = unsafe { (*dl_se).runtime };
        deadline.wrapping_sub(runtime as u64)
    } else {
        // SAFETY: The runqueue lock protects the derived period.
        unsafe { next_period_inner(dl_se) }
    };

    // SAFETY: The ktime and runqueue clock queries have no pointer arguments
    // beyond the locked runqueue supplied above.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_now_ns() };
    // SAFETY: The runqueue is locked and live.
    let rq_clock = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
    let delta = (now as u64).wrapping_sub(rq_clock) as i64;
    let expires = act.wrapping_add(delta as u64);
    // SAFETY: The retained ktime delta performs signed conversion rounding.
    if unsafe { bindings::rust_helper_sched_dl_bw_ktime_us_delta(expires as i64, now) } < 0 {
        return 0;
    }

    // SAFETY: The runqueue lock protects timer queue state.
    let queued =
        unsafe { bindings::rust_helper_sched_dl_bw_hrtimer_queued(addr_of!((*dl_se).dl_timer)) };
    if !queued {
        if !server {
            // SAFETY: The live task owns the entity and receives the timer
            // reference expected by the callback.
            let task = unsafe { bindings::rust_helper_sched_dl_bw_task_of(dl_se.cast()) };
            // SAFETY: The timer callback will release this task reference.
            unsafe { bindings::rust_helper_sched_dl_bw_get_task(task) };
        }
        // SAFETY: The timer belongs to the live entity under the runqueue
        // lock.
        unsafe {
            bindings::rust_helper_sched_dl_bw_hrtimer_start_abs(
                addr_of_mut!((*dl_se).dl_timer),
                expires as i64,
            )
        };
    }

    1
}

/// Starts the CBS replenishment or deferred-activation timer.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn start_dl_timer(dl_se: *mut SchedDlEntity) -> c_int {
    if !admit(Entry::StartTimer) || !progress(Entry::StartTimer) {
        return 0;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    let started = unsafe { start_timer_inner(dl_se) };
    complete(Entry::StartTimer);
    started
}

/// Throttles a constrained entity when its deadline interval elapses.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn constrained_inner(dl_se: *mut SchedDlEntity) {
    // SAFETY: The entity identifies its owning live runqueue.
    let rq = unsafe { bindings::rust_helper_sched_dl_bw_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue clock is stable under the runqueue lock.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
    // SAFETY: The runqueue lock protects the entity deadline.
    let deadline = unsafe { (*dl_se).deadline };
    // SAFETY: The runqueue lock protects the derived next period.
    let next = unsafe { next_period_inner(dl_se) };
    // SAFETY: The entity remains live under the runqueue lock.
    let boosted = unsafe { bindings::rust_helper_sched_dl_bw_is_boosted(dl_se.cast()) };

    if !time_before(deadline, now) || !time_before(now, next) || boosted {
        return;
    }
    // SAFETY: The runqueue lock protects timer state.
    let started = unsafe { start_timer_inner(dl_se) };
    if !constrained_to_throttle(true, true, boosted, started != 0) {
        return;
    }

    // SAFETY: The trace callback reads the live entity and runqueue.
    unsafe { bindings::rust_helper_sched_dl_bw_trace_throttle(dl_se.cast(), rq) };
    // SAFETY: The runqueue lock protects throttle and runtime state.
    unsafe {
        (*dl_se).set_dl_throttled(1);
        if (*dl_se).runtime > 0 {
            (*dl_se).runtime = 0;
        }
    }
}

/// Throttles a constrained-deadline entity awakened after its deadline.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn dl_check_constrained_dl(dl_se: *mut SchedDlEntity) {
    if !admit(Entry::Constrained) || !progress(Entry::Constrained) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    unsafe { constrained_inner(dl_se) };
    complete(Entry::Constrained);
}

/// Tests whether an entity exhausted its deadline runtime.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn runtime_exceeded_inner(dl_se: *const SchedDlEntity) -> bool {
    // SAFETY: The entity remains live under the caller's runqueue lock.
    unsafe { (*dl_se).runtime <= 0 }
}

/// Tests whether a deadline entity exhausted its runtime.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
#[export]
unsafe extern "C" fn dl_runtime_exceeded(dl_se: *mut SchedDlEntity) -> c_int {
    if !admit(Entry::RuntimeExceeded) || !progress(Entry::RuntimeExceeded) {
        return 0;
    }

    // SAFETY: The caller protects the deadline entity.
    let exceeded = unsafe { runtime_exceeded_inner(dl_se) };
    complete(Entry::RuntimeExceeded);
    c_int::from(exceeded)
}

/// Starts or restores active deadline bandwidth accounting.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn task_contending_inner(dl_se: *mut SchedDlEntity, flags: c_int) {
    // SAFETY: The entity identifies its live deadline runqueue.
    let dl_rq = unsafe { bindings::rust_helper_sched_dl_bw_dl_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue lock protects the entity parameters.
    if unsafe { (*dl_se).dl_runtime == 0 } {
        return;
    }
    if flags & ENQUEUE_MIGRATED != 0 {
        // SAFETY: The caller holds the runqueue lock for accounting.
        unsafe { bindings::rust_helper_sched_dl_bw_add_rq(dl_se, dl_rq) };
    }

    // SAFETY: The runqueue lock protects the non-contending bit.
    if unsafe { (*dl_se).dl_non_contending() != 0 } {
        // SAFETY: The runqueue lock protects the non-contending bit.
        unsafe { (*dl_se).set_dl_non_contending(0) };
        // SAFETY: The helper balances the inactive-timer task reference.
        unsafe { bindings::rust_helper_sched_dl_bw_cancel_inactive(dl_se) };
    } else {
        // SAFETY: The caller holds the runqueue lock for accounting.
        unsafe { bindings::rust_helper_sched_dl_bw_add_running(dl_se, dl_rq) };
    }
}

/// Restores active bandwidth for a waking deadline entity.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn task_contending(dl_se: *mut SchedDlEntity, flags: c_int) {
    if !admit(Entry::TaskContending) || !progress(Entry::TaskContending) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    unsafe { task_contending_inner(dl_se, flags) };
    complete(Entry::TaskContending);
}

/// Clears a terminated deadline entity's retained reservation fields.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock.
unsafe fn clear_params_inner(dl_se: *mut SchedDlEntity) {
    // SAFETY: This clears a dead or detached entity under the runqueue lock.
    unsafe {
        (*dl_se).dl_runtime = 0;
        (*dl_se).dl_deadline = 0;
        (*dl_se).dl_period = 0;
        (*dl_se).flags = 0;
        (*dl_se).dl_bw = 0;
        (*dl_se).dl_density = 0;
        (*dl_se).set_dl_throttled(0);
        (*dl_se).set_dl_yielded(0);
        (*dl_se).set_dl_non_contending(0);
        (*dl_se).set_dl_overrun(0);
        (*dl_se).set_dl_server(0);
        (*dl_se).set_dl_defer(0);
        (*dl_se).set_dl_defer_running(0);
        (*dl_se).set_dl_defer_armed(0);
    }
    #[cfg(CONFIG_RT_MUTEXES)]
    // SAFETY: The priority-inheritance pointer returns to its self-owning
    // state.
    unsafe {
        (*dl_se).pi_se = dl_se;
    };
}

/// Removes active bandwidth for a blocking or terminating task.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock. `dl_task`
/// must accurately describe the retained deadline-policy projection.
unsafe fn task_non_contending_inner(dl_se: *mut SchedDlEntity, dl_task: bool) {
    // SAFETY: The entity identifies its owning live runqueue.
    let rq = unsafe { bindings::rust_helper_sched_dl_bw_rq_of_entity(dl_se.cast()) };
    // SAFETY: The entity identifies its live deadline runqueue.
    let dl_rq = unsafe { bindings::rust_helper_sched_dl_bw_dl_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue lock protects the entity parameters.
    if unsafe { (*dl_se).dl_runtime == 0 } {
        return;
    }
    // SAFETY: The helper projects the special-server marker.
    if unsafe { bindings::rust_helper_sched_dl_bw_is_special(dl_se.cast()) } {
        return;
    }
    // SAFETY: The diagnostic observes the live non-contending bit.
    unsafe { bindings::rust_helper_sched_dl_bw_warn((*dl_se).dl_non_contending() != 0) };

    // SAFETY: The runqueue lock protects the zero-lag operands.
    let zero_point = unsafe { bindings::rust_helper_sched_dl_bw_zerolag_point(dl_se.cast()) };
    // SAFETY: The runqueue clock is stable under the runqueue lock.
    let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
    let zero_lag = zero_point.wrapping_sub(now as i64);
    // SAFETY: The runqueue lock protects inactive-timer state.
    let inactive_active = unsafe {
        bindings::rust_helper_sched_dl_bw_hrtimer_active(addr_of!((*dl_se).inactive_timer))
    };

    if zero_lag < 0 || inactive_active {
        // SAFETY: The runqueue lock protects server state.
        let server = unsafe { (*dl_se).dl_server() != 0 };
        if server {
            // SAFETY: The runqueue lock protects running bandwidth.
            unsafe { bindings::rust_helper_sched_dl_bw_sub_running(dl_se, dl_rq) };
            return;
        }

        // SAFETY: A non-server deadline entity belongs to a live task.
        let task = unsafe { bindings::rust_helper_sched_dl_bw_task_of(dl_se.cast()) };
        if dl_task {
            // SAFETY: The runqueue lock protects running bandwidth.
            unsafe { bindings::rust_helper_sched_dl_bw_sub_running(dl_se, dl_rq) };
        }
        // SAFETY: The retained helper reads the task's live state.
        let dead = unsafe { bindings::rust_helper_sched_dl_bw_task_is_dead(task) };
        if !dl_task || dead {
            if dead {
                // SAFETY: The runqueue lock protects the runqueue reservation.
                unsafe { bindings::rust_helper_sched_dl_bw_sub_rq(dl_se, dl_rq) };
            }
            // SAFETY: The task identifies its live CPU.
            let cpu = unsafe { bindings::rust_helper_sched_dl_bw_task_cpu(task) };
            // SAFETY: The live task root-domain lookup has no null inputs.
            let controller = unsafe { bindings::rust_helper_sched_dl_bw_of(cpu) };
            // SAFETY: This acquires the root-domain bandwidth spinlock.
            unsafe { bindings::rust_helper_sched_dl_bw_lock(controller) };
            // SAFETY: The lock protects active CPU accounting.
            let cpus = unsafe { bindings::rust_helper_sched_dl_bw_cpus(cpu) };
            // SAFETY: The runqueue lock protects the entity bandwidth.
            let bw = unsafe { (*dl_se).dl_bw };
            // SAFETY: The bandwidth lock protects root-domain reservations.
            unsafe { bindings::rust_helper_sched_dl_bw_account_sub(controller, bw, cpus) };
            // SAFETY: This releases the bandwidth lock acquired above.
            unsafe { bindings::rust_helper_sched_dl_bw_unlock(controller) };
            // SAFETY: The runqueue lock protects the detached entity.
            unsafe { clear_params_inner(dl_se) };
        }
        return;
    }

    // SAFETY: The runqueue lock protects the non-contending bit.
    unsafe { (*dl_se).set_dl_non_contending(1) };
    // SAFETY: The runqueue lock protects server state.
    if unsafe { (*dl_se).dl_server() == 0 } {
        // SAFETY: The inactive timer callback will release this task
        // reference.
        let task = unsafe { bindings::rust_helper_sched_dl_bw_task_of(dl_se.cast()) };
        // SAFETY: The timer callback owns one new live task reference.
        unsafe { bindings::rust_helper_sched_dl_bw_get_task(task) };
    }
    // SAFETY: The inactive timer belongs to the live entity under the
    // runqueue lock.
    unsafe { bindings::rust_helper_sched_dl_bw_start_inactive(dl_se, zero_lag) };
}

/// Removes active bandwidth when a deadline entity blocks or terminates.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held. `dl_task`
/// must describe whether the current policy is deadline.
#[export]
unsafe extern "C" fn task_non_contending(dl_se: *mut SchedDlEntity, dl_task: bool) {
    if !admit(Entry::TaskNonContending) || !progress(Entry::TaskNonContending) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    unsafe { task_non_contending_inner(dl_se, dl_task) };
    complete(Entry::TaskNonContending);
}

/// Enqueues a deadline entity and commits its bandwidth transitions.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock. `flags` must
/// contain only retained enqueue flags.
unsafe fn enqueue_entity_inner(dl_se: *mut SchedDlEntity, flags: c_int) {
    // SAFETY: The entity identifies its live deadline runqueue.
    let dl_rq = unsafe { bindings::rust_helper_sched_dl_bw_dl_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue lock protects deadline-tree membership.
    let queued = unsafe { bindings::rust_helper_sched_dl_bw_on_dl_rq(dl_se.cast()) };
    // SAFETY: The helper publishes the retained invariant diagnostic.
    unsafe { bindings::rust_helper_sched_dl_bw_warn_once(queued) };
    // SAFETY: The statistics callback observes one enqueue transition.
    unsafe { bindings::rust_helper_sched_dl_bw_stats_enqueue(dl_rq, dl_se, flags) };

    // SAFETY: The runqueue lock protects these entity fields.
    let (throttled, implicit) = unsafe {
        (
            (*dl_se).dl_throttled() != 0,
            (*dl_se).dl_deadline == (*dl_se).dl_period,
        )
    };
    if !throttled && !implicit {
        // SAFETY: The runqueue lock protects the constrained transition.
        unsafe { constrained_inner(dl_se) };
    }

    if flags & (ENQUEUE_RESTORE | ENQUEUE_MIGRATING) != 0 {
        // SAFETY: The runqueue lock protects both bandwidth counters.
        unsafe {
            bindings::rust_helper_sched_dl_bw_add_rq(dl_se, dl_rq);
            bindings::rust_helper_sched_dl_bw_add_running(dl_se, dl_rq);
        }
    }

    // SAFETY: The runqueue lock protects throttle and deferred state.
    let (throttled, defer) = unsafe { ((*dl_se).dl_throttled() != 0, (*dl_se).dl_defer() != 0) };
    if !defer && throttled && flags & ENQUEUE_REPLENISH == 0 {
        if flags & ENQUEUE_WAKEUP != 0 {
            // SAFETY: The runqueue lock protects contention accounting.
            unsafe { task_contending_inner(dl_se, flags) };
        }
        return;
    }

    if flags & ENQUEUE_WAKEUP != 0 {
        // SAFETY: The runqueue lock protects contention and CBS state.
        unsafe {
            task_contending_inner(dl_se, flags);
            update_entity_inner(dl_se);
        }
    } else if flags & ENQUEUE_REPLENISH != 0 {
        // SAFETY: The runqueue lock protects replenishment state.
        unsafe { replenish_entity_inner(dl_se) };
    } else if flags & ENQUEUE_MOVE != 0
        // SAFETY: The runqueue lock protects entity state.
        && !unsafe {
            bindings::rust_helper_sched_dl_bw_is_boosted(dl_se.cast())
        }
    {
        // SAFETY: The entity identifies its live runqueue.
        let rq = unsafe { bindings::rust_helper_sched_dl_bw_rq_of_entity(dl_se.cast()) };
        // SAFETY: The runqueue clock is stable under the runqueue lock.
        let now = unsafe { bindings::rust_helper_sched_dl_bw_rq_clock(rq) };
        // SAFETY: The runqueue lock protects the entity deadline.
        let deadline = unsafe { (*dl_se).deadline };
        if time_before(deadline, now) {
            // SAFETY: The runqueue lock protects the reset state.
            unsafe { setup_new_entity_inner(dl_se) };
        }
    }

    // SAFETY: The runqueue lock protects the remaining throttle state.
    if unsafe { (*dl_se).dl_throttled() != 0 }
        // SAFETY: The runqueue lock protects timer and entity state.
        && unsafe { start_timer_inner(dl_se) } != 0
    {
        return;
    }

    // SAFETY: The runqueue lock protects these fields.
    if unsafe { (*dl_se).dl_throttled() != 0 } {
        // SAFETY: The runqueue lock protects timer cancellation.
        unsafe {
            bindings::rust_helper_sched_dl_bw_hrtimer_try_cancel(addr_of_mut!((*dl_se).dl_timer));
            (*dl_se).set_dl_defer_armed(0);
            (*dl_se).set_dl_throttled(0);
        }
    }

    // SAFETY: The runqueue lock permits deadline-tree insertion.
    unsafe { bindings::rust_helper_sched_dl_bw_enqueue_tree(dl_se) };
}

/// Commits one deadline entity to its runqueue after CBS preparation.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn enqueue_dl_entity(dl_se: *mut SchedDlEntity, flags: c_int) {
    if !admit(Entry::EnqueueEntity) || !progress(Entry::EnqueueEntity) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    unsafe { enqueue_entity_inner(dl_se, flags) };
    complete(Entry::EnqueueEntity);
}

/// Removes a deadline entity and releases its active bandwidth.
///
/// # Safety
///
/// `dl_se` must remain live and protected by its runqueue lock. `flags` must
/// contain only retained dequeue flags.
unsafe fn dequeue_entity_inner(dl_se: *mut SchedDlEntity, flags: c_int) {
    // SAFETY: The caller holds the runqueue lock for tree removal.
    unsafe { bindings::rust_helper_sched_dl_bw_dequeue_tree(dl_se) };

    if flags & (DEQUEUE_SAVE | DEQUEUE_MIGRATING) != 0 {
        // SAFETY: The entity identifies its live deadline runqueue.
        let dl_rq = unsafe { bindings::rust_helper_sched_dl_bw_dl_rq_of_entity(dl_se.cast()) };
        // SAFETY: The runqueue lock protects both bandwidth counters.
        unsafe {
            bindings::rust_helper_sched_dl_bw_sub_running(dl_se, dl_rq);
            bindings::rust_helper_sched_dl_bw_sub_rq(dl_se, dl_rq);
        }
    }

    if flags & DEQUEUE_SLEEP != 0 {
        // SAFETY: The runqueue lock protects the non-contending transition.
        unsafe { task_non_contending_inner(dl_se, true) };
    }
}

/// Removes one deadline entity from its runqueue.
///
/// # Safety
///
/// `dl_se` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn dequeue_dl_entity(dl_se: *mut SchedDlEntity, flags: c_int) {
    if !admit(Entry::DequeueEntity) || !progress(Entry::DequeueEntity) {
        return;
    }

    // SAFETY: The caller holds the entity and runqueue locks.
    unsafe { dequeue_entity_inner(dl_se, flags) };
    complete(Entry::DequeueEntity);
}

/// Enqueues a deadline task into its policy-specific scheduler state.
///
/// # Safety
///
/// `rq` and `task` must remain live and `rq` must be the locked runqueue for
/// this task.
unsafe fn enqueue_task_inner(rq: *mut Rq, task: *mut Task, mut flags: c_int) {
    // SAFETY: The task belongs to the live scheduling operation.
    let dl_se = unsafe { bindings::rust_helper_sched_dl_bw_task_dl_entity(task) };
    // SAFETY: The runqueue and task locks protect this projection.
    let boosted = unsafe { bindings::rust_helper_sched_dl_bw_is_boosted(dl_se.cast()) };
    // SAFETY: The runqueue and task locks protect the task policy.
    let normal_prio = unsafe { bindings::rust_helper_sched_dl_bw_task_normal_prio(task) };
    // SAFETY: The retained predicate uses a scalar priority.
    let dl_prio = unsafe { bindings::rust_helper_sched_dl_bw_dl_prio(normal_prio) };

    if boosted {
        // SAFETY: The runqueue lock protects throttle and timer state.
        if unsafe { (*dl_se).dl_throttled() != 0 } {
            // SAFETY: The helper balances the replenishment timer reference.
            unsafe { bindings::rust_helper_sched_dl_bw_cancel_replenish(dl_se) };
            // SAFETY: The runqueue lock protects the throttle bit.
            unsafe { (*dl_se).set_dl_throttled(0) };
        }
    } else if !dl_prio {
        // SAFETY: The runqueue lock protects the throttle bit.
        unsafe { (*dl_se).set_dl_throttled(0) };
        if flags & ENQUEUE_REPLENISH == 0 {
            // SAFETY: The task identifies its live PID.
            let pid = unsafe { bindings::rust_helper_sched_dl_bw_task_pid(task) };
            // SAFETY: The helper preserves the deferred warning callback.
            unsafe { bindings::rust_helper_sched_dl_bw_print_deboost_missing(pid) };
        }
        return;
    }

    // SAFETY: The scheduler-statistics helper changes no scheduler state.
    unsafe { bindings::rust_helper_sched_dl_bw_check_schedstat_required() };
    // SAFETY: The entity's deadline runqueue is live under the runqueue lock.
    let dl_rq = unsafe { bindings::rust_helper_sched_dl_bw_dl_rq_of_entity(dl_se.cast()) };
    // SAFETY: The runqueue lock protects statistics state.
    unsafe { bindings::rust_helper_sched_dl_bw_stats_wait_start(dl_rq, dl_se) };

    // SAFETY: The task's migration bit is protected by the runqueue lock.
    if unsafe { bindings::rust_helper_sched_dl_bw_task_on_rq_migrating(task) } {
        flags |= ENQUEUE_MIGRATING;
    }
    // SAFETY: The runqueue and entity locks protect the enqueue transition.
    unsafe { enqueue_entity_inner(dl_se, flags) };

    // SAFETY: The runqueue lock protects server and throttle state.
    if unsafe { (*dl_se).dl_server() != 0 } {
        return;
    }
    // SAFETY: The task state remains stable under the runqueue lock.
    if unsafe { bindings::rust_helper_sched_dl_bw_task_is_blocked(task) } {
        return;
    }
    // SAFETY: The deadline runqueue remains live under the runqueue lock.
    if unsafe { bindings::rust_helper_sched_dl_bw_rq_curr_is(dl_rq, dl_se.cast()) } {
        return;
    }
    // SAFETY: The task and runqueue locks protect all pushability inputs.
    let current = unsafe { bindings::rust_helper_sched_dl_bw_task_is_current(rq, task) };
    // SAFETY: The runqueue lock protects the throttle bit.
    let throttled = unsafe { (*dl_se).dl_throttled() != 0 };
    // SAFETY: The task affinity field is stable under the runqueue lock.
    let cpus_allowed = unsafe { bindings::rust_helper_sched_dl_bw_task_nr_cpus_allowed(task) };
    if !current && !throttled && cpus_allowed > 1 {
        // SAFETY: The runqueue lock protects the pushable tree.
        unsafe { bindings::rust_helper_sched_dl_bw_enqueue_pushable(rq, task) };
    }
}

/// Places one deadline task into its scheduling class.
///
/// # Safety
///
/// `rq` and `task` must remain live and `rq` must be locked for this task.
#[export]
unsafe extern "C" fn enqueue_task_dl(rq: *mut Rq, task: *mut Task, flags: c_int) {
    if !admit(Entry::EnqueueTask) || !progress(Entry::EnqueueTask) {
        return;
    }

    // SAFETY: The caller holds the task runqueue lock.
    unsafe { enqueue_task_inner(rq, task, flags) };
    complete(Entry::EnqueueTask);
}

/// Accounts execution time and throttles an exhausted deadline entity.
///
/// # Safety
///
/// `rq` and `dl_se` must remain live and `rq` must be locked.
unsafe fn update_curr_dl_se_inner(rq: *mut Rq, dl_se: *mut SchedDlEntity, delta_exec: i64) {
    // SAFETY: The CPU identifier and runqueue are live.
    let idle = unsafe { bindings::rust_helper_sched_dl_bw_rq_idle(rq.cast_const()) };
    // SAFETY: The runqueue lock protects the entity bits.
    let yielded = unsafe { (*dl_se).dl_yielded() != 0 };
    let throttle = if delta_exec <= 0 {
        if !yielded {
            return;
        }
        true
    } else {
        // SAFETY: The runqueue lock protects server and throttle bits.
        let (server, throttled, defer) = unsafe {
            (
                (*dl_se).dl_server() != 0,
                (*dl_se).dl_throttled() != 0,
                (*dl_se).dl_defer() != 0,
            )
        };
        // SAFETY: The helper projects the special-server marker.
        let special = unsafe { bindings::rust_helper_sched_dl_bw_is_special(dl_se.cast()) };
        if server && throttled && !defer {
            return;
        }
        if special {
            return;
        }

        let scaled = if server {
            delta_exec
        } else {
            // SAFETY: The runqueue lock protects frequency, capacity, and
            // entity reclaim parameters.
            unsafe { bindings::rust_helper_sched_dl_bw_scale_delta(rq, dl_se, delta_exec) }
        };
        // SAFETY: The runqueue lock protects runtime accounting.
        unsafe {
            (*dl_se).runtime = (*dl_se).runtime.wrapping_sub(scaled);
        }
        // SAFETY: The runqueue lock protects the deferred-idle bit.
        if unsafe { (*dl_se).dl_defer_idle() != 0 && !idle } {
            // SAFETY: The runqueue lock protects the deferred-idle bit.
            unsafe { (*dl_se).set_dl_defer_idle(0) };
        }

        // SAFETY: The runqueue lock protects deferred-server state.
        let (server, throttled, defer) = unsafe {
            (
                (*dl_se).dl_server() != 0,
                (*dl_se).dl_throttled() != 0,
                (*dl_se).dl_defer() != 0,
            )
        };
        // SAFETY: The runqueue lock protects the entity runtime.
        let exceeded = unsafe { runtime_exceeded_inner(dl_se) };
        if defer && throttled && exceeded {
            // SAFETY: The retained diagnostic observes the live entity.
            unsafe { bindings::rust_helper_sched_dl_bw_warn_once(!server) };
            // SAFETY: The runqueue lock protects deferred-idle state.
            if unsafe { (*dl_se).dl_defer_idle() != 0 && idle } {
                // SAFETY: The runqueue lock protects zeroing runtime.
                unsafe { (*dl_se).runtime = 0 };
                return;
            }

            // SAFETY: The runqueue lock protects the deferred-running bit.
            unsafe { (*dl_se).set_dl_defer_running(0) };
            // SAFETY: The runqueue lock protects timer state.
            unsafe {
                bindings::rust_helper_sched_dl_bw_hrtimer_try_cancel(addr_of_mut!(
                    (*dl_se).dl_timer
                ))
            };
            // SAFETY: The runqueue lock protects the reset period.
            unsafe { replenish_period_inner(dl_se, rq) };
            if idle {
                // SAFETY: The runqueue lock protects deferred-idle state.
                unsafe { (*dl_se).set_dl_defer_idle(1) };
            }
            // SAFETY: The runqueue lock protects timer startup.
            let started = unsafe { start_timer_inner(dl_se) };
            // SAFETY: The retained diagnostic observes startup failure.
            unsafe { bindings::rust_helper_sched_dl_bw_warn_once(started == 0) };
            return;
        }

        // SAFETY: The runqueue lock protects runtime and yielded state.
        unsafe {
            let (exceeded, yielded) = (runtime_exceeded_inner(dl_se), (*dl_se).dl_yielded() != 0);
            exceeded || yielded
        }
    };

    // SAFETY: The entity identifies its deadline runqueue and runqueue owner.
    let dl_rq = unsafe { bindings::rust_helper_sched_dl_bw_dl_rq_of_entity(dl_se.cast()) };
    if throttle {
        // SAFETY: The trace callback observes the live entity and runqueue.
        unsafe { bindings::rust_helper_sched_dl_bw_trace_throttle(dl_se.cast(), rq) };
        // SAFETY: The runqueue lock protects throttle, runtime, and overrun.
        let (exceeded, flagged_overrun) = unsafe {
            (
                runtime_exceeded_inner(dl_se),
                (*dl_se).flags & SCHED_FLAG_DL_OVERRUN != 0,
            )
        };
        // SAFETY: The runqueue lock protects throttle state.
        unsafe {
            (*dl_se).set_dl_throttled(1);
            if exceeded && flagged_overrun {
                (*dl_se).set_dl_overrun(1);
            }
        }
        // SAFETY: The runqueue lock protects the dequeue transition.
        unsafe { dequeue_entity_inner(dl_se, 0) };
        // SAFETY: The runqueue lock protects server state.
        if unsafe { (*dl_se).dl_server() == 0 } {
            // SAFETY: The runqueue lock protects statistics and pushable tree.
            unsafe { bindings::rust_helper_sched_dl_bw_stats_dequeue(dl_rq, dl_se, 0) };
            // SAFETY: The non-server entity belongs to a live task.
            let task = unsafe { bindings::rust_helper_sched_dl_bw_task_of(dl_se.cast()) };
            // SAFETY: The runqueue lock protects the pushable tree.
            unsafe { bindings::rust_helper_sched_dl_bw_dequeue_pushable(rq, task) };
        }

        // SAFETY: The entity remains live under the runqueue lock.
        let boosted = unsafe { bindings::rust_helper_sched_dl_bw_is_boosted(dl_se.cast()) };
        let timer_failed = if boosted {
            false
        } else {
            // SAFETY: The runqueue lock protects timer startup.
            unsafe { start_timer_inner(dl_se) == 0 }
        };
        if boosted || timer_failed {
            // SAFETY: The runqueue lock protects server and deferred state.
            let (server, defer) = unsafe { ((*dl_se).dl_server() != 0, (*dl_se).dl_defer() != 0) };
            if server {
                if defer {
                    // SAFETY: The runqueue lock protects the replenishment.
                    unsafe {
                        replenish_period_inner(dl_se, rq);
                        let _ = start_timer_inner(dl_se);
                    }
                } else {
                    // SAFETY: The runqueue lock protects server enqueue.
                    unsafe { enqueue_entity_inner(dl_se, ENQUEUE_REPLENISH) };
                }
            } else {
                // SAFETY: The non-server entity belongs to a live task.
                let task = unsafe { bindings::rust_helper_sched_dl_bw_task_of(dl_se.cast()) };
                // SAFETY: The runqueue lock and public entry require the live
                // task and runqueue.
                unsafe { enqueue_task_inner(rq, task, ENQUEUE_REPLENISH) };
            }
        }

        // SAFETY: The runqueue lock protects tree membership.
        if unsafe {
            !bindings::rust_helper_sched_dl_bw_is_leftmost(dl_se.cast(), dl_rq.cast_const())
        } {
            // SAFETY: The live runqueue accepts a reschedule request.
            unsafe { bindings::resched_curr(rq) };
        }
    } else {
        // SAFETY: The trace callback observes runtime accounting.
        unsafe { bindings::rust_helper_sched_dl_bw_trace_update(dl_se.cast(), rq) };
    }

    // SAFETY: The runqueue lock protects server state.
    if unsafe { (*dl_se).dl_server() != 0 } {
        return;
    }
    // SAFETY: The RT accounting helper preserves its configuration-specific
    // lock handling.
    unsafe { bindings::rust_helper_sched_dl_bw_rt_account(rq, delta_exec) };
}

/// Consumes deadline runtime and publishes throttling when exhausted.
///
/// # Safety
///
/// `rq` and `dl_se` must remain live and `rq` must be locked.
#[export]
unsafe extern "C" fn update_curr_dl_se(rq: *mut Rq, dl_se: *mut SchedDlEntity, delta_exec: i64) {
    if !admit(Entry::UpdateCurrSe) || !progress(Entry::UpdateCurrSe) {
        return;
    }

    // SAFETY: The caller holds the runqueue lock.
    unsafe { update_curr_dl_se_inner(rq, dl_se, delta_exec) };
    complete(Entry::UpdateCurrSe);
}

/// Accounts the current deadline donor's scheduling runtime.
///
/// # Safety
///
/// `rq` must remain live and its runqueue lock must be held.
unsafe fn update_curr_dl_inner(rq: *mut Rq) {
    // SAFETY: The scheduler runqueue remains live under its lock.
    let donor = unsafe { bindings::rust_helper_sched_dl_bw_rq_donor(rq) };
    if donor.is_null() {
        return;
    }
    // SAFETY: The donor identifies its embedded deadline entity.
    let dl_se = unsafe { bindings::rust_helper_sched_dl_bw_task_dl_entity(donor) };
    // SAFETY: The runqueue lock protects task policy.
    let is_deadline = unsafe { bindings::rust_helper_sched_dl_bw_dl_task(donor.cast_const()) };
    // SAFETY: The entity identifies its deadline-runqueue membership.
    if !is_deadline || !unsafe { bindings::rust_helper_sched_dl_bw_on_dl_rq(dl_se.cast_const()) } {
        return;
    }
    // SAFETY: The runqueue lock permits common execution accounting.
    let delta = unsafe { bindings::rust_helper_sched_dl_bw_update_curr_common(rq) };
    // SAFETY: The runqueue lock protects the complete accounting transition.
    unsafe { update_curr_dl_se_inner(rq, dl_se, delta) };
}

/// Accounts the current deadline entity's scheduling runtime.
///
/// # Safety
///
/// `rq` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn update_curr_dl(rq: *mut Rq) {
    if !admit(Entry::UpdateCurr) || !progress(Entry::UpdateCurr) {
        return;
    }

    // SAFETY: The caller holds the runqueue lock.
    unsafe { update_curr_dl_inner(rq) };
    complete(Entry::UpdateCurr);
}

/// Dequeues a deadline task and removes its pushable-tree state.
///
/// # Safety
///
/// `rq` and `task` must remain live and `rq` must be the locked runqueue for
/// this task.
unsafe fn dequeue_task_inner(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool {
    // SAFETY: The runqueue lock protects execution accounting.
    unsafe { update_curr_dl_inner(rq) };
    // SAFETY: The task state is stable under the runqueue lock.
    let migrating = unsafe { bindings::rust_helper_sched_dl_bw_task_on_rq_migrating(task) };
    let flags = adjusted_dequeue_flags(flags, migrating);
    // SAFETY: The task identifies its live embedded deadline entity.
    let dl_se = unsafe { bindings::rust_helper_sched_dl_bw_task_dl_entity(task) };
    // SAFETY: The runqueue lock protects the dequeue transition.
    unsafe { dequeue_entity_inner(dl_se, flags) };

    // SAFETY: The runqueue lock protects throttle and server state.
    let (throttled, server) = unsafe { ((*dl_se).dl_throttled() != 0, (*dl_se).dl_server() != 0) };
    if !throttled && !server {
        // SAFETY: The runqueue lock protects the pushable tree.
        unsafe { bindings::rust_helper_sched_dl_bw_dequeue_pushable(rq, task) };
    }
    true
}

/// Removes one deadline task from its scheduling class.
///
/// # Safety
///
/// `rq` and `task` must remain live and `rq` must be locked for this task.
#[export]
unsafe extern "C" fn dequeue_task_dl(rq: *mut Rq, task: *mut Task, flags: c_int) -> bool {
    if !admit(Entry::DequeueTask) || !progress(Entry::DequeueTask) {
        return false;
    }

    // SAFETY: The caller holds the task runqueue lock.
    let result = unsafe { dequeue_task_inner(rq, task, flags) };
    complete(Entry::DequeueTask);
    result
}

/// Accounts a deadline task tick and arms hrtick when selected.
///
/// # Safety
///
/// `rq` and `task` must remain live and `rq` must be the locked runqueue for
/// this task.
unsafe fn task_tick_inner(rq: *mut Rq, task: *mut Task, queued: c_int) {
    // SAFETY: The runqueue lock protects execution accounting.
    unsafe { update_curr_dl_inner(rq) };
    // SAFETY: The helper updates the deadline class's PELT state.
    unsafe { bindings::rust_helper_sched_dl_bw_update_dl_load_avg(rq) };

    // SAFETY: The task identifies its live embedded deadline entity.
    let dl_se = unsafe { bindings::rust_helper_sched_dl_bw_task_dl_entity(task) };
    // SAFETY: The runqueue lock protects hrtick and entity state.
    let (enabled, runtime, leftmost) = unsafe {
        (
            bindings::rust_helper_sched_dl_bw_hrtick_enabled(rq.cast_const()),
            (*dl_se).runtime,
            bindings::rust_helper_sched_dl_bw_is_leftmost(
                dl_se.cast_const(),
                bindings::rust_helper_sched_dl_bw_dl_rq_of_entity(dl_se.cast()).cast_const(),
            ),
        )
    };
    if enabled && queued != 0 && runtime > 0 && leftmost {
        // SAFETY: The runqueue lock protects hrtick scheduling.
        unsafe { bindings::rust_helper_sched_dl_bw_start_hrtick(rq, dl_se.cast_const()) };
    }
}

/// Handles one scheduler tick for a deadline task.
///
/// # Safety
///
/// `rq` and `task` must remain live and the runqueue lock must be held.
#[export]
unsafe extern "C" fn task_tick_dl(rq: *mut Rq, task: *mut Task, queued: c_int) {
    if !admit(Entry::TaskTick) || !progress(Entry::TaskTick) {
        return;
    }

    // SAFETY: The caller holds the runqueue lock.
    unsafe { task_tick_inner(rq, task, queued) };
    complete(Entry::TaskTick);
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Tests one synthetic root-domain bandwidth overflow condition.
#[export]
extern "C" fn rust_sched_dl_bw_test_overflow(
    infinite: bool,
    limit: u64,
    total: u64,
    old_bw: u64,
    new_bw: u64,
) -> bool {
    overflow_pending(infinite, limit, total, old_bw, new_bw)
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Tests one synthetic CPU-deactivation bandwidth condition.
#[export]
extern "C" fn rust_sched_dl_bw_test_deactivate(
    infinite: bool,
    limit: u64,
    total: u64,
    server_bw: u64,
    remaining_cpus: c_int,
) -> bool {
    deactivate_pending(infinite, limit, total, server_bw, remaining_cpus)
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Computes one replenishment plan from explicit CBS state.
#[export]
#[allow(clippy::too_many_arguments)]
extern "C" fn rust_sched_dl_bw_test_replenish(
    runtime: i64,
    deadline: u64,
    relative_deadline: u64,
    inherited_runtime: u64,
    inherited_deadline: u64,
    inherited_period: u64,
    now: u64,
    yielded: bool,
    armed: bool,
    defer: bool,
    defer_running: bool,
    boosted: bool,
) -> bindings::rust_sched_dl_bw_replenish_plan {
    let plan = replenish_policy(
        runtime,
        deadline,
        relative_deadline,
        inherited_runtime,
        inherited_deadline,
        inherited_period,
        now,
        yielded,
        armed,
        defer,
        defer_running,
        boosted,
    );
    bindings::rust_sched_dl_bw_replenish_plan {
        deadline: plan.deadline,
        runtime: plan.runtime,
        actions: plan.actions,
    }
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Computes the constrained-deadline throttle decision.
#[export]
extern "C" fn rust_sched_dl_bw_test_constrained(
    deadline_before_now: bool,
    now_before_next: bool,
    boosted: bool,
    timer_started: bool,
) -> bool {
    constrained_to_throttle(deadline_before_now, now_before_next, boosted, timer_started)
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Computes the CBS enqueue action for explicit entity state.
#[export]
extern "C" fn rust_sched_dl_bw_test_enqueue(
    flags: c_int,
    throttled: bool,
    defer: bool,
    boosted: bool,
    deadline_before_now: bool,
    timer_started: bool,
) -> u32 {
    enqueue_policy(
        flags,
        throttled,
        defer,
        boosted,
        deadline_before_now,
        timer_started,
    )
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Computes the normalized dequeue action for explicit migration state.
#[export]
extern "C" fn rust_sched_dl_bw_test_dequeue(
    flags: c_int,
    migrating: bool,
    throttled: bool,
    server: bool,
) -> c_int {
    let adjusted = adjusted_dequeue_flags(flags, migrating);
    let _ = (throttled, server);
    adjusted
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Resets focused counters and injected failure state.
#[export]
extern "C" fn rust_sched_dl_bw_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Arms one entry or progress failure.
#[export]
extern "C" fn rust_sched_dl_bw_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_sched_dl_bw_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_sched_dl_bw_test_count(entry: u32, stage: u32) -> u32 {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Returns whether no injected failure or consumed count remains.
#[export]
extern "C" fn rust_sched_dl_bw_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAILURES.load(Ordering::Acquire) == 0
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Drives one direct entry after the caller arms a failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. The focused
/// path returns before any argument is dereferenced when that failure is
/// consumed.
#[export]
unsafe extern "C" fn rust_sched_dl_bw_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    // SAFETY: The caller arms an early failure before this call. Every path
    // below returns before reading or mutating its null arguments.
    unsafe {
        match entry {
            Entry::Visited => {
                let _ = dl_bw_visited(0, 0);
            }
            Entry::InitBw => init_dl_bw(core::ptr::null_mut()),
            Entry::GlobalValidate => {
                let _ = sched_dl_global_validate();
            }
            Entry::InitRqRatio => {
                init_dl_rq_bw_ratio(core::ptr::null_mut());
            }
            Entry::DoGlobal => sched_dl_do_global(),
            Entry::CpusetShrink => {
                let _ = dl_cpuset_cpumask_can_shrink(core::ptr::null(), core::ptr::null());
            }
            Entry::Manage => {
                let _ = dl_bw_manage(REQUEST_DEACTIVATE, 0, 0);
            }
            Entry::Deactivate => {
                let _ = dl_bw_deactivate(0);
            }
            Entry::Alloc => {
                let _ = dl_bw_alloc(0, 0);
            }
            Entry::Free => dl_bw_free(0, 0),
            Entry::ReplenishPeriod => {
                replenish_dl_new_period(core::ptr::null_mut(), core::ptr::null_mut())
            }
            Entry::Setup => setup_new_dl_entity(core::ptr::null_mut()),
            Entry::Overflow => {
                let _ = dl_entity_overflow(core::ptr::null_mut(), 0);
            }
            Entry::Replenish => replenish_dl_entity(core::ptr::null_mut()),
            Entry::RevisedWakeup => {
                update_dl_revised_wakeup(core::ptr::null_mut(), core::ptr::null_mut())
            }
            Entry::Update => update_dl_entity(core::ptr::null_mut()),
            Entry::NextPeriod => {
                let _ = dl_next_period(core::ptr::null_mut());
            }
            Entry::StartTimer => {
                let _ = start_dl_timer(core::ptr::null_mut());
            }
            Entry::Constrained => {
                dl_check_constrained_dl(core::ptr::null_mut());
            }
            Entry::RuntimeExceeded => {
                let _ = dl_runtime_exceeded(core::ptr::null_mut());
            }
            Entry::TaskContending => {
                task_contending(core::ptr::null_mut(), 0);
            }
            Entry::TaskNonContending => {
                task_non_contending(core::ptr::null_mut(), true);
            }
            Entry::EnqueueEntity => {
                enqueue_dl_entity(core::ptr::null_mut(), 0);
            }
            Entry::DequeueEntity => {
                dequeue_dl_entity(core::ptr::null_mut(), 0);
            }
            Entry::EnqueueTask => enqueue_task_dl(core::ptr::null_mut(), core::ptr::null_mut(), 0),
            Entry::DequeueTask => {
                let _ = dequeue_task_dl(core::ptr::null_mut(), core::ptr::null_mut(), 0);
            }
            Entry::TaskTick => task_tick_dl(core::ptr::null_mut(), core::ptr::null_mut(), 0),
            Entry::UpdateCurrSe => {
                update_curr_dl_se(core::ptr::null_mut(), core::ptr::null_mut(), 0)
            }
            Entry::UpdateCurr => update_curr_dl(core::ptr::null_mut()),
        }
    }
}

#[cfg(CONFIG_SCHED_DL_BANDWIDTH_KUNIT_TEST)]
/// Exercises every direct-entry stage path with synthetic state.
#[export]
extern "C" fn rust_sched_dl_bw_test_observe_all() {
    for value in 1..=bindings::RUST_SCHED_DL_BW_ENTRY_COUNT {
        if let Some(entry) = Entry::from_u32(value) {
            observe_synthetic(entry);
        }
    }
}
