// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler utilization-clamp state.
//!
//! Rust directly defines request validation, scheduler request replacement,
//! default RT minimum synchronization, effective-value aggregation,
//! per-runqueue bucket accounting, active-task reaccounting, fork state,
//! initialization, and task-group effective-value propagation. C retains the
//! shared scheduler layouts, static branch, raw locks, RCU and CSS traversal,
//! hierarchy, attribute reads, warning mechanics, and complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use macros::export;

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type ClampId = u32;
type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type SchedAttr = bindings::sched_attr;
type Task = bindings::task_struct;
type UclampSe = bindings::uclamp_se;

#[cfg(CONFIG_UCLAMP_TASK_GROUP)]
type CgroupSubsysState = bindings::cgroup_subsys_state;
#[cfg(CONFIG_UCLAMP_TASK_GROUP)]
type TaskGroup = bindings::task_group;

const UCLAMP_MIN: ClampId = bindings::uclamp_id_UCLAMP_MIN;
const UCLAMP_MAX: ClampId = bindings::uclamp_id_UCLAMP_MAX;
const UCLAMP_CNT: ClampId = bindings::uclamp_id_UCLAMP_CNT;
const CAPACITY_SCALE: u32 = bindings::SCHED_CAPACITY_SCALE;
const BUCKETS: u32 = bindings::RUST_UCLAMP_BUCKETS;
const BUCKET_DELTA: u32 = (CAPACITY_SCALE + BUCKETS / 2) / BUCKETS;
const ENQUEUE_DELAYED: c_int = bindings::RUST_UCLAMP_ENQUEUE_DELAYED as c_int;
const EINVAL: c_int = -(bindings::EINVAL as c_int);

const FLAG_UTIL_CLAMP_MIN: u32 = bindings::SCHED_FLAG_UTIL_CLAMP_MIN;
const FLAG_UTIL_CLAMP_MAX: u32 = bindings::SCHED_FLAG_UTIL_CLAMP_MAX;
const FLAG_UTIL_CLAMP: u32 = bindings::SCHED_FLAG_UTIL_CLAMP;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    ValidateEntry = 0,
    ValidateRange = 1,
    ValidateOrder = 2,
    ValidateEnable = 3,
    RequestReset = 4,
    RequestSet = 5,
    DefaultEntry = 6,
    DefaultUpdate = 7,
    EffectiveRestrict = 8,
    EffectiveDefault = 9,
    RqIncEntry = 10,
    RqIncBucket = 11,
    RqIncAggregate = 12,
    RqDecEntry = 13,
    RqDecInactive = 14,
    RqDecRelease = 15,
    RqDecRefresh = 16,
    RqOuter = 17,
    ActiveReinc = 18,
    ForkReset = 19,
    InitRq = 20,
    InitTask = 21,
    InitDefault = 22,
    GroupEffective = 23,
    GroupActive = 24,
    GroupAlloc = 25,
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
const STAGE_COUNT: usize = 26;
#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_SCHED_UCLAMP_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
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

#[derive(Clone, Copy)]
struct Effective {
    value: u32,
    bucket_id: u32,
    user_defined: bool,
}

fn none(clamp_id: ClampId) -> u32 {
    if clamp_id == UCLAMP_MIN {
        0
    } else {
        CAPACITY_SCALE
    }
}

fn bucket_id(value: u32) -> u32 {
    core::cmp::min(value / BUCKET_DELTA, BUCKETS - 1)
}

fn validate_values(
    current_min: i32,
    current_max: i32,
    flags: u32,
    attr_min: i32,
    attr_max: i32,
) -> c_int {
    let mut util_min = current_min;
    let mut util_max = current_max;

    if flags & FLAG_UTIL_CLAMP_MIN != 0 {
        util_min = attr_min;
        if i64::from(util_min) + 1 > i64::from(CAPACITY_SCALE) + 1 {
            return EINVAL;
        }
    }

    if flags & FLAG_UTIL_CLAMP_MAX != 0 {
        util_max = attr_max;
        if i64::from(util_max) + 1 > i64::from(CAPACITY_SCALE) + 1 {
            return EINVAL;
        }
    }

    if util_min != -1 && util_max != -1 && util_min > util_max {
        EINVAL
    } else {
        0
    }
}

fn should_reset(flags: u32, clamp_id: ClampId, user_defined: bool, attr_value: i32) -> bool {
    if flags & FLAG_UTIL_CLAMP == 0 && !user_defined {
        return true;
    }

    (clamp_id == UCLAMP_MIN && flags & FLAG_UTIL_CLAMP_MIN != 0 && attr_value == -1)
        || (clamp_id == UCLAMP_MAX && flags & FLAG_UTIL_CLAMP_MAX != 0 && attr_value == -1)
}

fn effective_value(
    request: Effective,
    group_restricts: bool,
    tg_min: u32,
    tg_max: u32,
    default_max: u32,
) -> Effective {
    let request = if group_restricts {
        let value = core::cmp::min(core::cmp::max(request.value, tg_min), tg_max);
        Effective {
            value,
            bucket_id: bucket_id(value),
            user_defined: false,
        }
    } else {
        request
    };

    if request.value > default_max {
        Effective {
            value: default_max,
            bucket_id: bucket_id(default_max),
            user_defined: false,
        }
    } else {
        request
    }
}

fn idle_result(clamp_id: ClampId, clamp_value: u32) -> (u32, bool) {
    if clamp_id == UCLAMP_MAX {
        (clamp_value, true)
    } else {
        (none(UCLAMP_MIN), false)
    }
}

fn bucket_add(
    idle: bool,
    tasks: u32,
    bucket_value: u32,
    rq_value: u32,
    task_value: u32,
) -> (u32, u32, u32, bool) {
    let reset_value = if idle { task_value } else { rq_value };
    let tasks = tasks.wrapping_add(1);
    let bucket_value = if tasks == 1 || task_value > bucket_value {
        task_value
    } else {
        bucket_value
    };
    let rq_value = core::cmp::max(reset_value, task_value);

    (tasks, bucket_value, rq_value, false)
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
fn bucket_remove(
    clamp_id: ClampId,
    tasks: u32,
    bucket_value: u32,
    rq_value: u32,
    next_bucket_tasks: u32,
    next_bucket_value: u32,
) -> (u32, u32, bool) {
    let tasks = tasks.saturating_sub(1);
    let mut rq_value = rq_value;
    let mut idle = false;

    if tasks == 0 && bucket_value >= rq_value {
        if next_bucket_tasks != 0 {
            rq_value = next_bucket_value;
        } else {
            (rq_value, idle) = idle_result(clamp_id, bucket_value);
        }
    }

    (tasks, rq_value, idle)
}

/// Derives a task's effective clamp from its request and task group.
///
/// # Safety
///
/// `task` must remain live under the scheduler lock.
unsafe fn task_effective(task: *mut Task, clamp_id: ClampId) -> Effective {
    // SAFETY: The caller supplies a live task under the scheduler lock.
    let request = unsafe { bindings::rust_helper_uclamp_task_req(task, clamp_id) };
    // SAFETY: The request clamp belongs to the live task.
    let value = unsafe { bindings::rust_helper_uclamp_se_value(request) };
    // SAFETY: The request clamp belongs to the live task.
    let request_bucket = unsafe { bindings::rust_helper_uclamp_se_bucket(request) };
    // SAFETY: The request clamp belongs to the live task.
    let user_defined = unsafe { bindings::rust_helper_uclamp_se_user_defined(request) };
    let mut effective = Effective {
        value,
        bucket_id: request_bucket,
        user_defined,
    };

    #[cfg(CONFIG_UCLAMP_TASK_GROUP)]
    {
        // SAFETY: The task group pointer is stable under the scheduler lock.
        let tg = unsafe { bindings::rust_helper_uclamp_task_group(task) };
        // SAFETY: Autogroups and the root group use system defaults only.
        if !unsafe { bindings::rust_helper_uclamp_group_is_autogroup(tg) }
            // SAFETY: Root groups use system defaults only.
            && !unsafe { bindings::rust_helper_uclamp_group_is_root(tg) }
        {
            // SAFETY: The live task group stores its effective minimum.
            let tg_min = unsafe {
                bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_tg_eff(
                    tg, UCLAMP_MIN,
                ))
            };
            // SAFETY: The live task group stores its effective maximum.
            let tg_max = unsafe {
                bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_tg_eff(
                    tg, UCLAMP_MAX,
                ))
            };

            effective = effective_value(
                effective,
                true,
                tg_min,
                tg_max,
                // The system cap is applied below after group restriction.
                CAPACITY_SCALE,
            );
            record(Stage::EffectiveRestrict);
        }
    }

    // SAFETY: The system default is immutable outside initialization and sysctl.
    let default_max = unsafe { bindings::rust_helper_uclamp_default_value(clamp_id) };
    if effective.value > default_max {
        record(Stage::EffectiveDefault);
        Effective {
            value: default_max,
            bucket_id: bucket_id(default_max),
            user_defined: false,
        }
    } else {
        effective
    }
}

fn request_value(clamp_id: ClampId, rt: bool, reset: bool, current: u32, attr: i32) -> u32 {
    if reset {
        record(Stage::RequestReset);
        if rt && clamp_id == UCLAMP_MIN {
            // SAFETY: This helper reads the immutable sysctl value.
            unsafe { bindings::rust_helper_uclamp_min_rt_default() }
        } else {
            none(clamp_id)
        }
    } else if attr != -1 {
        record(Stage::RequestSet);
        attr as u32
    } else {
        current
    }
}

/// Validates a task-specific utilization clamp request.
///
/// # Safety
///
/// `p` and `attr` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn uclamp_validate(p: *mut Task, attr: *const SchedAttr) -> c_int {
    record(Stage::ValidateEntry);
    // SAFETY: The live task stores the current minimum request.
    let current_min = unsafe {
        bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_task_req(p, UCLAMP_MIN))
            as i32
    };
    // SAFETY: The live task stores the current maximum request.
    let current_max = unsafe {
        bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_task_req(p, UCLAMP_MAX))
            as i32
    };

    let ret = validate_values(
        current_min,
        current_max,
        // SAFETY: The caller supplies a live scheduler attribute.
        unsafe { bindings::rust_helper_uclamp_attr_flags(attr) },
        // SAFETY: The caller supplies a live scheduler attribute.
        unsafe { bindings::rust_helper_uclamp_attr_min(attr) },
        // SAFETY: The caller supplies a live scheduler attribute.
        unsafe { bindings::rust_helper_uclamp_attr_max(attr) },
    );
    record(Stage::ValidateRange);
    if ret != 0 {
        return ret;
    }
    record(Stage::ValidateOrder);

    // SAFETY: Enabling the static key is a global monotonic transition.
    unsafe { bindings::rust_helper_uclamp_enable() };
    record(Stage::ValidateEnable);
    0
}

/// Decides whether one requested clamp value must be replaced.
///
/// # Safety
///
/// `attr` and `uc_se` must remain live during the decision.
#[export]
unsafe extern "C" fn uclamp_reset(
    attr: *const SchedAttr,
    clamp_id: ClampId,
    uc_se: *mut UclampSe,
) -> bool {
    should_reset(
        // SAFETY: The caller supplies a live scheduler attribute.
        unsafe { bindings::rust_helper_uclamp_attr_flags(attr) },
        clamp_id,
        // SAFETY: The caller supplies a live requested clamp.
        unsafe { bindings::rust_helper_uclamp_se_user_defined(uc_se) },
        // SAFETY: The caller supplies a live scheduler attribute.
        unsafe {
            if clamp_id == UCLAMP_MIN {
                bindings::rust_helper_uclamp_attr_min(attr)
            } else {
                bindings::rust_helper_uclamp_attr_max(attr)
            }
        },
    )
}

/// Replaces task-specific clamp requests from a scheduler attribute.
///
/// # Safety
///
/// `p` and `attr` must remain live under the scheduler lock.
#[export]
unsafe extern "C" fn __setscheduler_uclamp(p: *mut Task, attr: *const SchedAttr) {
    // SAFETY: The caller supplies a live scheduler attribute.
    let flags = unsafe { bindings::rust_helper_uclamp_attr_flags(attr) };
    // SAFETY: The caller supplies a live task.
    let rt = unsafe { bindings::rust_helper_uclamp_task_is_rt(p) };

    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: The live task stores both requested clamps.
        let request = unsafe { bindings::rust_helper_uclamp_task_req(p, clamp_id) };
        // SAFETY: The scheduler attribute and requested clamp are live.
        if !unsafe { uclamp_reset(attr, clamp_id, request) } {
            continue;
        }

        // SAFETY: The caller supplies a live scheduler attribute.
        let attr_value = unsafe {
            if clamp_id == UCLAMP_MIN {
                bindings::rust_helper_uclamp_attr_min(attr)
            } else {
                bindings::rust_helper_uclamp_attr_max(attr)
            }
        };
        let value = request_value(
            clamp_id,
            rt,
            true,
            // SAFETY: The requested clamp belongs to the live task.
            unsafe { bindings::rust_helper_uclamp_se_value(request) },
            attr_value,
        );
        // SAFETY: The requested clamp is live and owned by this task.
        unsafe { bindings::rust_helper_uclamp_se_set(request, value, false) };
    }

    if flags & FLAG_UTIL_CLAMP == 0 {
        return;
    }

    if flags & FLAG_UTIL_CLAMP_MIN != 0 {
        // SAFETY: The scheduler attribute stores the requested minimum.
        let value = unsafe { bindings::rust_helper_uclamp_attr_min(attr) };
        if value != -1 {
            // SAFETY: The live task stores the requested minimum.
            unsafe {
                bindings::rust_helper_uclamp_se_set(
                    bindings::rust_helper_uclamp_task_req(p, UCLAMP_MIN),
                    value as u32,
                    true,
                )
            };
            record(Stage::RequestSet);
        }
    }

    if flags & FLAG_UTIL_CLAMP_MAX != 0 {
        // SAFETY: The scheduler attribute stores the requested maximum.
        let value = unsafe { bindings::rust_helper_uclamp_attr_max(attr) };
        if value != -1 {
            // SAFETY: The live task stores the requested maximum.
            unsafe {
                bindings::rust_helper_uclamp_se_set(
                    bindings::rust_helper_uclamp_task_req(p, UCLAMP_MAX),
                    value as u32,
                    true,
                )
            };
            record(Stage::RequestSet);
        }
    }
}

/// Returns the aggregate value retained when a runqueue becomes idle.
///
/// # Safety
///
/// `rq` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn uclamp_idle_value(rq: *mut Rq, clamp_id: ClampId, clamp_value: u32) -> u32 {
    let (value, idle) = idle_result(clamp_id, clamp_value);
    // SAFETY: The runqueue lock protects its clamp idle flag.
    unsafe { bindings::rust_helper_uclamp_set_rq_idle(rq, idle) };
    value
}

/// Returns the maximum active clamp across all runqueue buckets.
///
/// # Safety
///
/// `rq` must remain live and its runqueue lock must be held.
#[export]
unsafe extern "C" fn uclamp_rq_max_value(rq: *mut Rq, clamp_id: ClampId, clamp_value: u32) -> u32 {
    for bucket in (0..BUCKETS).rev() {
        // SAFETY: The runqueue lock protects bucket task counts.
        if unsafe { bindings::rust_helper_uclamp_bucket_tasks(rq, clamp_id, bucket) } != 0 {
            // SAFETY: The runqueue lock protects bucket values.
            return unsafe { bindings::rust_helper_uclamp_bucket_value(rq, clamp_id, bucket) };
        }
    }

    // SAFETY: The runqueue remains live and locked.
    unsafe { uclamp_idle_value(rq, clamp_id, clamp_value) }
}

/// Synchronizes a non-user-defined RT minimum request with the sysctl default.
///
/// # Safety
///
/// `p` must remain live and its `pi_lock` must be held.
#[export]
unsafe extern "C" fn __uclamp_update_util_min_rt_default(p: *mut Task) {
    record(Stage::DefaultEntry);
    // SAFETY: The caller holds the task's pi_lock.
    unsafe { bindings::rust_helper_uclamp_assert_pi_lock(p) };
    // SAFETY: The live task stores its requested minimum.
    let request = unsafe { bindings::rust_helper_uclamp_task_req(p, UCLAMP_MIN) };
    // SAFETY: The request clamp belongs to the live task.
    if unsafe { bindings::rust_helper_uclamp_se_user_defined(request) } {
        return;
    }

    // SAFETY: The sysctl helper only reads global scheduler policy.
    let value = unsafe { bindings::rust_helper_uclamp_min_rt_default() };
    // SAFETY: The request clamp is protected by the task's pi_lock.
    unsafe { bindings::rust_helper_uclamp_se_set(request, value, false) };
    record(Stage::DefaultUpdate);
}

/// Synchronizes the RT minimum default under the task and runqueue locks.
///
/// # Safety
///
/// `p` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn uclamp_update_util_min_rt_default(p: *mut Task) {
    // SAFETY: This helper only reads the task scheduling policy.
    if !unsafe { bindings::rust_helper_uclamp_task_is_rt(p) } {
        return;
    }

    let mut rf = core::mem::MaybeUninit::<RqFlags>::uninit();
    // SAFETY: The helper initializes rf and acquires the task's runqueue lock.
    let rq = unsafe { bindings::rust_helper_uclamp_task_rq_lock(p, rf.as_mut_ptr()) };
    // SAFETY: The task and runqueue locks are held by this scope.
    unsafe { __uclamp_update_util_min_rt_default(p) };
    // SAFETY: This releases the runqueue lock acquired above.
    unsafe { bindings::rust_helper_uclamp_task_rq_unlock(rq, p, rf.as_mut_ptr()) };
}

/// Returns a task's currently effective utilization clamp.
///
/// # Safety
///
/// `p` must remain live during the query.
#[export]
unsafe extern "C" fn uclamp_eff_value(p: *mut Task, clamp_id: ClampId) -> c_ulong {
    // SAFETY: The task stores its active effective clamp.
    let effective = unsafe { bindings::rust_helper_uclamp_task_eff(p, clamp_id) };
    // SAFETY: The effective clamp belongs to the live task.
    if unsafe { bindings::rust_helper_uclamp_se_active(effective) } {
        // SAFETY: The active clamp value remains valid for this query.
        return unsafe { bindings::rust_helper_uclamp_se_value(effective) } as c_ulong;
    }

    // SAFETY: The task remains live while deriving its effective request.
    unsafe { task_effective(p, clamp_id).value as c_ulong }
}

/// Adds one runnable task to its effective clamp bucket.
///
/// # Safety
///
/// `rq` and `p` must remain live and the runqueue lock must be held.
#[export]
unsafe extern "C" fn uclamp_rq_inc_id(rq: *mut Rq, p: *mut Task, clamp_id: ClampId) {
    record(Stage::RqIncEntry);
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_uclamp_assert_rq_held(rq) };
    // SAFETY: The task and runqueue remain live under the runqueue lock.
    let effective = unsafe { task_effective(p, clamp_id) };
    // SAFETY: The task stores an effective clamp slot for this index.
    let task_effective = unsafe { bindings::rust_helper_uclamp_task_eff(p, clamp_id) };
    // SAFETY: The effective slot is protected by the runqueue lock.
    unsafe {
        bindings::rust_helper_uclamp_se_set(task_effective, effective.value, effective.user_defined)
    };
    // SAFETY: The effective slot is protected by the runqueue lock.
    unsafe { bindings::rust_helper_uclamp_se_set_active(task_effective, true) };

    // SAFETY: The runqueue lock protects bucket task counts.
    let tasks =
        unsafe { bindings::rust_helper_uclamp_bucket_tasks(rq, clamp_id, effective.bucket_id) };
    // SAFETY: The runqueue lock protects bucket values.
    let bucket_value =
        unsafe { bindings::rust_helper_uclamp_bucket_value(rq, clamp_id, effective.bucket_id) };
    // SAFETY: The runqueue lock protects aggregate values.
    let rq_value = unsafe { bindings::rust_helper_uclamp_rq_value(rq, clamp_id) };
    // SAFETY: The runqueue lock protects the idle flag.
    let idle = unsafe { bindings::rust_helper_uclamp_rq_is_idle(rq) };
    let (tasks, bucket_value, rq_value, idle) =
        bucket_add(idle, tasks, bucket_value, rq_value, effective.value);

    // SAFETY: The runqueue lock protects bucket state.
    unsafe {
        bindings::rust_helper_uclamp_bucket_set_tasks(rq, clamp_id, effective.bucket_id, tasks)
    };
    record(Stage::RqIncBucket);
    // SAFETY: The runqueue lock protects bucket state.
    unsafe {
        bindings::rust_helper_uclamp_bucket_set_value(
            rq,
            clamp_id,
            effective.bucket_id,
            bucket_value,
        )
    };
    // SAFETY: The runqueue lock protects aggregate state.
    unsafe { bindings::rust_helper_uclamp_rq_set_value(rq, clamp_id, rq_value) };
    // SAFETY: The runqueue lock protects aggregate state.
    unsafe { bindings::rust_helper_uclamp_set_rq_idle(rq, idle) };
    record(Stage::RqIncAggregate);
}

/// Removes one runnable task from its effective clamp bucket.
///
/// # Safety
///
/// `rq` and `p` must remain live and the runqueue lock must be held.
#[export]
unsafe extern "C" fn uclamp_rq_dec_id(rq: *mut Rq, p: *mut Task, clamp_id: ClampId) {
    record(Stage::RqDecEntry);
    // SAFETY: The caller holds the runqueue lock.
    unsafe { bindings::rust_helper_uclamp_assert_rq_held(rq) };
    // SAFETY: The task stores its active effective clamp.
    let effective = unsafe { bindings::rust_helper_uclamp_task_eff(p, clamp_id) };
    // SAFETY: The effective clamp belongs to the live task.
    if !unsafe { bindings::rust_helper_uclamp_se_active(effective) } {
        record(Stage::RqDecInactive);
        return;
    }

    // SAFETY: The effective clamp belongs to the live task.
    let bucket_id = unsafe { bindings::rust_helper_uclamp_se_bucket(effective) };
    // SAFETY: The effective clamp belongs to the live task.
    let task_value = unsafe { bindings::rust_helper_uclamp_se_value(effective) };
    // SAFETY: The runqueue lock protects bucket task counts.
    let tasks = unsafe { bindings::rust_helper_uclamp_bucket_tasks(rq, clamp_id, bucket_id) };
    if tasks == 0 {
        // SAFETY: This reports the defensive invariant violation.
        unsafe { bindings::rust_helper_uclamp_warn_empty_bucket() };
    } else {
        // SAFETY: The runqueue lock protects the bucket count.
        unsafe {
            bindings::rust_helper_uclamp_bucket_set_tasks(rq, clamp_id, bucket_id, tasks - 1)
        };
    }
    // SAFETY: The runqueue lock protects the active flag.
    unsafe { bindings::rust_helper_uclamp_se_set_active(effective, false) };
    record(Stage::RqDecRelease);

    if tasks > 1 {
        return;
    }

    // SAFETY: The runqueue lock protects aggregate values.
    let rq_value = unsafe { bindings::rust_helper_uclamp_rq_value(rq, clamp_id) };
    // SAFETY: The runqueue lock protects bucket values.
    let bucket_value =
        unsafe { bindings::rust_helper_uclamp_bucket_value(rq, clamp_id, bucket_id) };
    if bucket_value > rq_value {
        // SAFETY: This reports the defensive invariant violation.
        unsafe { bindings::rust_helper_uclamp_warn_bucket_above_rq() };
    }
    if bucket_value >= rq_value {
        // SAFETY: The task and runqueue remain locked during the refresh.
        let value = unsafe { uclamp_rq_max_value(rq, clamp_id, task_value) };
        // SAFETY: The runqueue lock protects aggregate state.
        unsafe { bindings::rust_helper_uclamp_rq_set_value(rq, clamp_id, value) };
        record(Stage::RqDecRefresh);
    }
}

/// Accounts a runnable task into both utilization clamps.
///
/// # Safety
///
/// `rq` and `p` must remain live and the runqueue lock must be held.
#[export]
unsafe extern "C" fn uclamp_rq_inc(rq: *mut Rq, p: *mut Task, flags: c_int) {
    // SAFETY: The static key helper only reads global activation state.
    if !unsafe { bindings::rust_helper_uclamp_used() }
        // SAFETY: The task class remains live under the runqueue lock.
        || !unsafe { bindings::rust_helper_uclamp_class_enabled(p) }
        // SAFETY: Delayed tasks are accounted only on their delayed wake.
        || (unsafe { bindings::rust_helper_uclamp_task_delayed(p) }
            && flags & ENQUEUE_DELAYED == 0)
    {
        return;
    }

    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: The runqueue and task remain live and locked.
        unsafe { uclamp_rq_inc_id(rq, p, clamp_id) };
    }
    // SAFETY: The runqueue lock protects aggregate state.
    unsafe { bindings::rust_helper_uclamp_set_rq_idle(rq, false) };
    record(Stage::RqOuter);
}

/// Removes a dequeued task from both utilization clamps.
///
/// # Safety
///
/// `rq` and `p` must remain live and the runqueue lock must be held.
#[export]
unsafe extern "C" fn uclamp_rq_dec(rq: *mut Rq, p: *mut Task) {
    // SAFETY: The static key helper only reads global activation state.
    if !unsafe { bindings::rust_helper_uclamp_used() }
        // SAFETY: The task class remains live under the runqueue lock.
        || !unsafe { bindings::rust_helper_uclamp_class_enabled(p) }
        // SAFETY: A delayed dequeue retains its enqueue accounting.
        || unsafe { bindings::rust_helper_uclamp_task_delayed(p) }
    {
        return;
    }

    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: The runqueue and task remain live and locked.
        unsafe { uclamp_rq_dec_id(rq, p, clamp_id) };
    }
    record(Stage::RqOuter);
}

/// Reaccounts one active task into a changed effective bucket.
///
/// # Safety
///
/// `rq` and `p` must remain live and the runqueue lock must be held.
#[export]
unsafe extern "C" fn uclamp_rq_reinc_id(rq: *mut Rq, p: *mut Task, clamp_id: ClampId) {
    // SAFETY: The task stores its active effective clamp.
    if !unsafe {
        bindings::rust_helper_uclamp_se_active(bindings::rust_helper_uclamp_task_eff(p, clamp_id))
    } {
        return;
    }

    // SAFETY: The runqueue and task remain live and locked.
    unsafe { uclamp_rq_dec_id(rq, p, clamp_id) };
    // SAFETY: The runqueue and task remain live and locked.
    unsafe { uclamp_rq_inc_id(rq, p, clamp_id) };
    if clamp_id == UCLAMP_MAX {
        // SAFETY: A transient empty bucket can set the idle flag.
        unsafe { bindings::rust_helper_uclamp_set_rq_idle(rq, false) };
    }
    record(Stage::ActiveReinc);
}

/// Reaccounts all active clamps for one task.
///
/// # Safety
///
/// `p` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn uclamp_update_active(p: *mut Task) {
    let mut rf = core::mem::MaybeUninit::<RqFlags>::uninit();
    // SAFETY: The helper initializes rf and acquires the task's runqueue lock.
    let rq = unsafe { bindings::rust_helper_uclamp_task_rq_lock(p, rf.as_mut_ptr()) };
    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: The task and runqueue remain live and locked.
        unsafe { uclamp_rq_reinc_id(rq, p, clamp_id) };
    }
    // SAFETY: This releases the runqueue lock acquired above.
    unsafe { bindings::rust_helper_uclamp_task_rq_unlock(rq, p, rf.as_mut_ptr()) };
}

/// Reaccounts every task belonging to a task group.
///
/// # Safety
///
/// `css` must remain live during the walk.
#[cfg(CONFIG_UCLAMP_TASK_GROUP)]
#[export]
unsafe extern "C" fn uclamp_update_active_tasks(css: *mut CgroupSubsysState) {
    // SAFETY: The helper walks the live CSS task set.
    unsafe { bindings::rust_helper_uclamp_active_tasks_walk(css) };
    record(Stage::GroupActive);
}

/// Initializes utilization clamp state for a task before publication.
///
/// # Safety
///
/// `p` must remain live and must not yet be visible to scheduling.
#[export]
unsafe extern "C" fn uclamp_fork(p: *mut Task) {
    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: The newly created task owns both effective clamp slots.
        unsafe {
            bindings::rust_helper_uclamp_se_set_active(
                bindings::rust_helper_uclamp_task_eff(p, clamp_id),
                false,
            )
        };
    }

    // SAFETY: This helper only reads the new task's reset flag.
    if !unsafe { bindings::rust_helper_uclamp_reset_on_fork(p) } {
        return;
    }

    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: The new task owns both requested clamp slots.
        unsafe {
            bindings::rust_helper_uclamp_se_set(
                bindings::rust_helper_uclamp_task_req(p, clamp_id),
                none(clamp_id),
                false,
            )
        };
    }
    record(Stage::ForkReset);
}

/// Initializes utilization clamp state for a post-fork task.
///
/// # Safety
///
/// `p` must remain live until the post-fork synchronization completes.
#[export]
unsafe extern "C" fn uclamp_post_fork(p: *mut Task) {
    // SAFETY: The task remains live and the helper applies its lock contract.
    unsafe { uclamp_update_util_min_rt_default(p) };
}

/// Initializes one runqueue's utilization clamp state.
///
/// # Safety
///
/// `rq` must remain live and must not yet run tasks.
#[export]
unsafe extern "C" fn init_uclamp_rq(rq: *mut Rq) {
    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: Initialization owns the runqueue clamp aggregate.
        unsafe { bindings::rust_helper_uclamp_rq_set_value(rq, clamp_id, none(clamp_id)) };
    }
    // SAFETY: Initialization owns the runqueue idle flag.
    unsafe { bindings::rust_helper_uclamp_set_rq_idle(rq, true) };
    record(Stage::InitRq);
}

/// Initializes all scheduler utilization clamp state.
///
/// # Safety
///
/// This function must be called once during scheduler initialization.
#[export]
unsafe extern "C" fn init_uclamp() {
    // SAFETY: This helper returns the first possible CPU or -1.
    let mut cpu = unsafe { bindings::rust_helper_uclamp_cpumask_first() };
    while cpu >= 0 {
        // SAFETY: The CPU index is in the possible mask.
        let rq = unsafe { bindings::rust_helper_uclamp_rq_of_cpu(cpu) };
        // SAFETY: Initialization owns the runqueue state.
        unsafe { init_uclamp_rq(rq) };
        // SAFETY: The helper bounds the next CPU by nr_cpu_ids.
        cpu = unsafe { bindings::rust_helper_uclamp_cpumask_next(cpu) };
    }

    // SAFETY: The helper returns the statically allocated initial task.
    let init_task = unsafe { bindings::rust_helper_uclamp_init_task() };
    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: Initialization owns the initial task request.
        unsafe {
            bindings::rust_helper_uclamp_se_set(
                bindings::rust_helper_uclamp_task_req(init_task, clamp_id),
                none(clamp_id),
                false,
            )
        };
    }
    record(Stage::InitTask);

    let system_default = none(UCLAMP_MAX);
    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: Initialization owns the system default clamp.
        unsafe { bindings::rust_helper_uclamp_set_default(clamp_id, system_default) };

        #[cfg(CONFIG_UCLAMP_TASK_GROUP)]
        {
            // SAFETY: The root CSS has static lifetime.
            let root_css = unsafe { bindings::rust_helper_uclamp_root_css() };
            // SAFETY: The root CSS belongs to the root task group.
            let root = unsafe { bindings::rust_helper_uclamp_tg_of_css(root_css) };
            // SAFETY: Initialization owns the root requested clamp.
            unsafe {
                bindings::rust_helper_uclamp_se_set(
                    bindings::rust_helper_uclamp_tg_req(root, clamp_id),
                    system_default,
                    false,
                )
            };
            // SAFETY: Initialization owns the root effective clamp.
            unsafe {
                bindings::rust_helper_uclamp_se_set(
                    bindings::rust_helper_uclamp_tg_eff(root, clamp_id),
                    system_default,
                    false,
                )
            };
        }
    }
    record(Stage::InitDefault);
}

/// Allocates utilization clamp state for a new task group.
///
/// # Safety
///
/// `tg` and `parent` must remain live until initialization completes.
#[cfg(CONFIG_UCLAMP_TASK_GROUP)]
#[export]
unsafe extern "C" fn alloc_uclamp_sched_group(tg: *mut TaskGroup, parent: *mut TaskGroup) {
    for clamp_id in 0..UCLAMP_CNT {
        // SAFETY: The new task group owns its requested clamp.
        unsafe {
            bindings::rust_helper_uclamp_se_set(
                bindings::rust_helper_uclamp_tg_req(tg, clamp_id),
                none(clamp_id),
                false,
            )
        };
        // SAFETY: The parent effective clamp belongs to the live parent group.
        let parent_eff = unsafe { bindings::rust_helper_uclamp_tg_eff(parent, clamp_id) };
        // SAFETY: The new task group owns its effective clamp.
        unsafe {
            bindings::rust_helper_uclamp_se_set(
                bindings::rust_helper_uclamp_tg_eff(tg, clamp_id),
                bindings::rust_helper_uclamp_se_value(parent_eff),
                bindings::rust_helper_uclamp_se_user_defined(parent_eff),
            )
        };
    }
    record(Stage::GroupAlloc);
}

/// Propagates the most restrictive effective clamps through a task-group tree.
///
/// # Safety
///
/// `css` must remain live while its descendants are walked. The caller must
/// hold `uclamp_mutex` and an RCU read lock.
#[cfg(CONFIG_UCLAMP_TASK_GROUP)]
#[export]
unsafe extern "C" fn cpu_util_update_eff(css: *mut CgroupSubsysState) {
    // SAFETY: The caller holds both synchronization domains.
    unsafe { bindings::rust_helper_uclamp_group_assert_locked() };
    let top = css;
    // SAFETY: The helper starts a bounded descendant walk.
    let mut css = unsafe { bindings::rust_helper_uclamp_css_first_descendant(top) };

    while !css.is_null() {
        // SAFETY: The CSS remains live during the descendant walk.
        let tg = unsafe { bindings::rust_helper_uclamp_tg_of_css(css) };
        // SAFETY: The live task group stores both requested clamps.
        let mut effective_min = unsafe {
            bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_tg_req(
                tg, UCLAMP_MIN,
            ))
        };
        // SAFETY: The live task group stores both requested clamps.
        let mut effective_max = unsafe {
            bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_tg_req(
                tg, UCLAMP_MAX,
            ))
        };

        // SAFETY: The hierarchy walk keeps the parent effective clamps live.
        let parent_min = unsafe { bindings::rust_helper_uclamp_tg_parent_eff(tg, UCLAMP_MIN) };
        // SAFETY: The hierarchy walk keeps the parent effective clamps live.
        let parent_max = unsafe { bindings::rust_helper_uclamp_tg_parent_eff(tg, UCLAMP_MAX) };
        if !parent_min.is_null() {
            // SAFETY: The parent effective minimum is live.
            effective_min = core::cmp::min(effective_min, unsafe {
                bindings::rust_helper_uclamp_se_value(parent_min)
            });
        }
        if !parent_max.is_null() {
            // SAFETY: The parent effective maximum is live.
            effective_max = core::cmp::min(effective_max, unsafe {
                bindings::rust_helper_uclamp_se_value(parent_max)
            });
        }
        effective_min = core::cmp::min(effective_min, effective_max);

        let mut changed = false;
        // SAFETY: The live task group stores its effective minimum.
        let current_min = unsafe {
            bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_tg_eff(
                tg, UCLAMP_MIN,
            ))
        };
        if current_min != effective_min {
            // SAFETY: The live task group owns its effective minimum.
            unsafe {
                bindings::rust_helper_uclamp_se_set_value(
                    bindings::rust_helper_uclamp_tg_eff(tg, UCLAMP_MIN),
                    effective_min,
                )
            };
            changed = true;
        }

        // SAFETY: The live task group stores its effective maximum.
        let current_max = unsafe {
            bindings::rust_helper_uclamp_se_value(bindings::rust_helper_uclamp_tg_eff(
                tg, UCLAMP_MAX,
            ))
        };
        if current_max != effective_max {
            // SAFETY: The live task group owns its effective maximum.
            unsafe {
                bindings::rust_helper_uclamp_se_set_value(
                    bindings::rust_helper_uclamp_tg_eff(tg, UCLAMP_MAX),
                    effective_max,
                )
            };
            changed = true;
        }

        if changed {
            // SAFETY: Changed descendants must immediately reaccount their tasks.
            unsafe { uclamp_update_active_tasks(css) };
            record(Stage::GroupEffective);
        } else {
            // SAFETY: The helper skips the unchanged subtree.
            css = unsafe { bindings::rust_helper_uclamp_css_rightmost_descendant(css) };
        }

        // SAFETY: The top CSS remains live for the bounded walk.
        css = unsafe { bindings::rust_helper_uclamp_css_next_descendant(css, top) };
    }
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_validate(
    util_min: c_int,
    util_max: c_int,
    flags: u32,
    attr_min: c_int,
    attr_max: c_int,
) -> c_int {
    validate_values(util_min, util_max, flags, attr_min, attr_max)
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_reset(
    flags: u32,
    clamp_id: ClampId,
    user_defined: bool,
    attr_value: c_int,
) -> bool {
    should_reset(flags, clamp_id, user_defined, attr_value)
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_request(
    clamp_id: ClampId,
    rt: bool,
    reset: bool,
    current_value: u32,
    attr_value: c_int,
) -> u32 {
    request_value(clamp_id, rt, reset, current_value, attr_value)
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_effective(
    value: u32,
    user_defined: bool,
    group_restricts: bool,
    tg_min: u32,
    tg_max: u32,
    default_max: u32,
) -> bindings::rust_uclamp_effective_result {
    let result = effective_value(
        Effective {
            value,
            bucket_id: bucket_id(value),
            user_defined,
        },
        group_restricts,
        tg_min,
        tg_max,
        default_max,
    );
    bindings::rust_uclamp_effective_result {
        value: result.value,
        bucket_id: result.bucket_id,
        user_defined: result.user_defined,
    }
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_bucket_add(
    _clamp_id: ClampId,
    idle: bool,
    tasks: u32,
    bucket_value: u32,
    rq_value: u32,
    task_value: u32,
) -> bindings::rust_uclamp_bucket_result {
    let (tasks, bucket_value, rq_value, idle) =
        bucket_add(idle, tasks, bucket_value, rq_value, task_value);
    bindings::rust_uclamp_bucket_result {
        value: rq_value,
        bucket_tasks: tasks,
        bucket_value,
        idle,
    }
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_bucket_remove(
    clamp_id: ClampId,
    tasks: u32,
    bucket_value: u32,
    rq_value: u32,
    _task_value: u32,
    next_bucket_tasks: u32,
    next_bucket_value: u32,
) -> bindings::rust_uclamp_bucket_result {
    let (tasks, rq_value, idle) = bucket_remove(
        clamp_id,
        tasks,
        bucket_value,
        rq_value,
        next_bucket_tasks,
        next_bucket_value,
    );
    bindings::rust_uclamp_bucket_result {
        value: rq_value,
        bucket_tasks: tasks,
        bucket_value,
        idle,
    }
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_enable() {
    // SAFETY: Enabling the uclamp static key is a global monotonic transition.
    unsafe { bindings::rust_helper_uclamp_enable() };
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_observe_all() {
    for stage in [
        Stage::ValidateEntry,
        Stage::ValidateRange,
        Stage::ValidateOrder,
        Stage::ValidateEnable,
        Stage::RequestReset,
        Stage::RequestSet,
        Stage::DefaultEntry,
        Stage::DefaultUpdate,
        Stage::EffectiveRestrict,
        Stage::EffectiveDefault,
        Stage::RqIncEntry,
        Stage::RqIncBucket,
        Stage::RqIncAggregate,
        Stage::RqDecEntry,
        Stage::RqDecInactive,
        Stage::RqDecRelease,
        Stage::RqDecRefresh,
        Stage::RqOuter,
        Stage::ActiveReinc,
        Stage::ForkReset,
        Stage::InitRq,
        Stage::InitTask,
        Stage::InitDefault,
        Stage::GroupEffective,
        Stage::GroupActive,
        Stage::GroupAlloc,
    ] {
        record(stage);
    }
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_reset_counters() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_count(stage: u32) -> u32 {
    COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_UCLAMP_KUNIT_TEST)]
#[export]
extern "C" fn rust_uclamp_test_should_fail(stage: u32) -> bool {
    let stage = match stage {
        0 => Stage::ValidateEntry,
        1 => Stage::ValidateRange,
        2 => Stage::ValidateOrder,
        3 => Stage::ValidateEnable,
        4 => Stage::RequestReset,
        5 => Stage::RequestSet,
        6 => Stage::DefaultEntry,
        7 => Stage::DefaultUpdate,
        8 => Stage::EffectiveRestrict,
        9 => Stage::EffectiveDefault,
        10 => Stage::RqIncEntry,
        11 => Stage::RqIncBucket,
        12 => Stage::RqIncAggregate,
        13 => Stage::RqDecEntry,
        14 => Stage::RqDecInactive,
        15 => Stage::RqDecRelease,
        16 => Stage::RqDecRefresh,
        17 => Stage::RqOuter,
        18 => Stage::ActiveReinc,
        19 => Stage::ForkReset,
        20 => Stage::InitRq,
        21 => Stage::InitTask,
        22 => Stage::InitDefault,
        23 => Stage::GroupEffective,
        24 => Stage::GroupActive,
        25 => Stage::GroupAlloc,
        _ => return false,
    };
    consume_test_failure(stage)
}
