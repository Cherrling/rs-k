// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler pressure stall information state.
//!
//! Rust directly defines the PSI scheduler, cgroup, display, trigger, and
//! polling entries. It owns task-state classification, per-CPU sampling,
//! running averages, trigger windows, RT polling state, trigger admission and
//! lifetime, and completion ordering. C retains shared PSI storage, seqcount
//! and lock primitives, per-CPU allocation, workqueue and timer mechanics,
//! kthread and waitqueue operations, RCU, user parsing, output formatting,
//! and complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use crate::str::CStrExt as _;
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use macros::export;

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize};

type Cgroup = bindings::cgroup;
type Group = bindings::psi_group;
type GroupCpu = bindings::psi_group_cpu;
type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type Task = bindings::task_struct;
type Timer = bindings::timer_list;
type Trigger = bindings::psi_trigger;
type Window = bindings::psi_window;
type Work = bindings::work_struct;

const RQ_FLAGS_STORAGE_WORDS: usize =
    (bindings::RQ_FLAGS_SIZE as usize).div_ceil(size_of::<usize>());

const NR_IOWAIT: usize = bindings::RUST_SCHED_PSI_NR_IOWAIT as usize;
const NR_MEMSTALL: usize = bindings::RUST_SCHED_PSI_NR_MEMSTALL as usize;
const NR_RUNNING: usize = bindings::RUST_SCHED_PSI_NR_RUNNING as usize;
const NR_MEMSTALL_RUNNING: usize = bindings::RUST_SCHED_PSI_NR_MEMSTALL_RUNNING as usize;
const NR_TASK_COUNTS: usize = bindings::RUST_SCHED_PSI_NR_TASK_COUNTS as usize;

const TSK_IOWAIT: c_uint = bindings::RUST_SCHED_PSI_TSK_IOWAIT;
const TSK_MEMSTALL: c_uint = bindings::RUST_SCHED_PSI_TSK_MEMSTALL;
const TSK_RUNNING: c_uint = bindings::RUST_SCHED_PSI_TSK_RUNNING;
const TSK_MEMSTALL_RUNNING: c_uint = bindings::RUST_SCHED_PSI_TSK_MEMSTALL_RUNNING;
const TSK_ONCPU: c_uint = bindings::RUST_SCHED_PSI_TSK_ONCPU;

const RES_CPU: u32 = bindings::RUST_SCHED_PSI_RES_CPU;
#[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
const RES_IRQ: u32 = bindings::RUST_SCHED_PSI_RES_IRQ;

const STATE_IO_SOME: u32 = bindings::RUST_SCHED_PSI_STATE_IO_SOME;
const STATE_IO_FULL: u32 = bindings::RUST_SCHED_PSI_STATE_IO_FULL;
const STATE_MEM_SOME: u32 = bindings::RUST_SCHED_PSI_STATE_MEM_SOME;
const STATE_MEM_FULL: u32 = bindings::RUST_SCHED_PSI_STATE_MEM_FULL;
const STATE_CPU_SOME: u32 = bindings::RUST_SCHED_PSI_STATE_CPU_SOME;
const STATE_CPU_FULL: u32 = bindings::RUST_SCHED_PSI_STATE_CPU_FULL;
#[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
const STATE_IRQ_FULL: u32 = bindings::RUST_SCHED_PSI_STATE_IRQ_FULL;
const STATE_NONIDLE: u32 = bindings::RUST_SCHED_PSI_STATE_NONIDLE;
const NR_STATES: usize = bindings::RUST_SCHED_PSI_NR_STATES as usize;
const ONCPU_MASK: u32 = bindings::RUST_SCHED_PSI_ONCPU_MASK;
const STATE_RESCHEDULE: u32 = bindings::RUST_SCHED_PSI_STATE_RESCHEDULE;
const NR_TOTAL_STATES: usize = NR_STATES - 1;

const AVGS: u32 = bindings::RUST_SCHED_PSI_AVGS;
const POLL: u32 = bindings::RUST_SCHED_PSI_POLL;

const EXP_10S: c_ulong = bindings::RUST_SCHED_PSI_EXP_10S as c_ulong;
const EXP_60S: c_ulong = bindings::RUST_SCHED_PSI_EXP_60S as c_ulong;
const EXP_300S: c_ulong = bindings::RUST_SCHED_PSI_EXP_300S as c_ulong;
const EXPONENTIALS: [c_ulong; 3] = [EXP_10S, EXP_60S, EXP_300S];
const WINDOW_MAX_US: u32 = bindings::RUST_SCHED_PSI_WINDOW_MAX_US;
const UPDATES_PER_WINDOW: u64 = bindings::RUST_SCHED_PSI_UPDATES_PER_WINDOW as u64;
const UNPRIV_WINDOW_US: u32 = bindings::RUST_SCHED_PSI_UNPRIV_WINDOW_US;
const DEFAULT_POLLMASK: u32 = bindings::RUST_SCHED_PSI_DEFAULT_POLLMASK;
const EPOLLERR: u32 = bindings::RUST_SCHED_PSI_EPOLLERR;
const EPOLLPRI: u32 = bindings::RUST_SCHED_PSI_EPOLLPRI;

const FSHIFT: u32 = 11;
const FIXED_1: c_ulong = 1 << FSHIFT;
const PSI_FREQ: c_ulong = (2 * bindings::HZ + 1) as c_ulong;
const NSEC_PER_USEC: u64 = bindings::NSEC_PER_USEC as u64;

const EINVAL: c_int = bindings::EINVAL as c_int;
const ENOMEM: c_int = bindings::ENOMEM as c_int;
const EOPNOTSUPP: c_int = bindings::EOPNOTSUPP as c_int;
const DEFAULT_POLL_ERROR: u32 = DEFAULT_POLLMASK | EPOLLERR | EPOLLPRI;

static PERIOD_NS: AtomicU64 = AtomicU64::new(0);
static PSI_BUG: AtomicBool = AtomicBool::new(false);

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Init = 1,
    TaskChange = 2,
    TaskSwitch = 3,
    AccountIrq = 4,
    MemstallEnter = 5,
    MemstallLeave = 6,
    CgroupAlloc = 7,
    CgroupFree = 8,
    CgroupMove = 9,
    CgroupRestart = 10,
    Show = 11,
    TriggerWorker = 12,
    TriggerCreate = 13,
    TriggerDestroy = 14,
    TriggerPoll = 15,
}

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 15;
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static CAPTURE_CALL: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
fn failure_task_address() -> usize {
    // SAFETY: The helper returns the always-live current task pointer.
    unsafe { bindings::rust_helper_sched_psi_current_task() as usize }
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_CALL.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == failure_task_address())
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SCHED_PSI_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if CAPTURE_ISOLATED.load(Ordering::Acquire) && !capture_matches() {
        return false;
    }
    if FAIL_TASK.load(Ordering::Relaxed) != failure_task_address()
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

#[cfg(not(CONFIG_SCHED_PSI_STATE_KUNIT_TEST))]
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

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(value: u32) -> Option<Self> {
        let entry = match value {
            value if value == Self::Init as u32 => Self::Init,
            value if value == Self::TaskChange as u32 => Self::TaskChange,
            value if value == Self::TaskSwitch as u32 => Self::TaskSwitch,
            value if value == Self::AccountIrq as u32 => Self::AccountIrq,
            value if value == Self::MemstallEnter as u32 => Self::MemstallEnter,
            value if value == Self::MemstallLeave as u32 => Self::MemstallLeave,
            value if value == Self::CgroupAlloc as u32 => Self::CgroupAlloc,
            value if value == Self::CgroupFree as u32 => Self::CgroupFree,
            value if value == Self::CgroupMove as u32 => Self::CgroupMove,
            value if value == Self::CgroupRestart as u32 => Self::CgroupRestart,
            value if value == Self::Show as u32 => Self::Show,
            value if value == Self::TriggerWorker as u32 => Self::TriggerWorker,
            value if value == Self::TriggerCreate as u32 => Self::TriggerCreate,
            value if value == Self::TriggerDestroy as u32 => Self::TriggerDestroy,
            value if value == Self::TriggerPoll as u32 => Self::TriggerPoll,
            _ => return None,
        };
        Some(entry)
    }
}

fn periodic_ns() -> u64 {
    PERIOD_NS.load(Ordering::Acquire)
}

fn calc_load(load: c_ulong, exp: c_ulong, active: c_ulong) -> c_ulong {
    let mut newload = load
        .wrapping_mul(exp)
        .wrapping_add(active.wrapping_mul(FIXED_1.wrapping_sub(exp)));
    if active >= load {
        newload = newload.wrapping_add(FIXED_1 - 1);
    }
    newload / FIXED_1
}

fn fixed_power(mut base: c_ulong, mut periods: c_uint) -> c_ulong {
    let mut result = FIXED_1;

    while periods != 0 {
        if periods & 1 != 0 {
            result = result.wrapping_mul(base).wrapping_add(FIXED_1 >> 1) >> FSHIFT;
        }
        periods >>= 1;
        if periods == 0 {
            break;
        }
        base = base.wrapping_mul(base).wrapping_add(FIXED_1 >> 1) >> FSHIFT;
    }

    result
}

fn calc_load_n(load: c_ulong, exp: c_ulong, active: c_ulong, periods: c_uint) -> c_ulong {
    calc_load(load, fixed_power(exp, periods), active)
}

fn reached_entry_bug() -> bool {
    let observed = PSI_BUG.load(Ordering::Relaxed);
    if observed {
        true
    } else {
        PSI_BUG.swap(true, Ordering::AcqRel) || observed
    }
}

fn test_states(tasks: &[u32; NR_TASK_COUNTS], mut state_mask: u32) -> u32 {
    let oncpu = state_mask & ONCPU_MASK != 0;

    if tasks[NR_IOWAIT] != 0 {
        state_mask |= 1 << STATE_IO_SOME;
        if tasks[NR_RUNNING] == 0 {
            state_mask |= 1 << STATE_IO_FULL;
        }
    }

    if tasks[NR_MEMSTALL] != 0 {
        state_mask |= 1 << STATE_MEM_SOME;
        if tasks[NR_RUNNING] == tasks[NR_MEMSTALL_RUNNING] {
            state_mask |= 1 << STATE_MEM_FULL;
        }
    }

    if tasks[NR_RUNNING] > u32::from(oncpu) {
        state_mask |= 1 << STATE_CPU_SOME;
    }

    if tasks[NR_RUNNING] != 0 && !oncpu {
        state_mask |= 1 << STATE_CPU_FULL;
    }

    if tasks[NR_IOWAIT] != 0 || tasks[NR_MEMSTALL] != 0 || tasks[NR_RUNNING] != 0 {
        state_mask |= 1 << STATE_NONIDLE;
    }

    state_mask
}

fn average_plan(
    now: u64,
    last_update: u64,
    next_update: u64,
    period_ns: u64,
) -> (u64, u64, c_ulong) {
    let expires_delta = now.wrapping_sub(next_update);
    let missed_periods = if expires_delta >= period_ns {
        expires_delta / period_ns
    } else {
        0
    };
    let next = next_update.wrapping_add((1 + missed_periods).wrapping_mul(period_ns));
    let sample_period =
        now.wrapping_sub(last_update.wrapping_add(missed_periods.wrapping_mul(period_ns)));
    (next, sample_period, missed_periods as c_ulong)
}

fn trigger_plan(
    res: u32,
    privileged: bool,
    full: bool,
    threshold_us: u32,
    window_us: u32,
) -> Result<(u32, u32), c_int> {
    let mut state = if full {
        STATE_IO_FULL.wrapping_add(res.wrapping_mul(2))
    } else {
        STATE_IO_SOME.wrapping_add(res.wrapping_mul(2))
    };

    #[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
    if res == RES_IRQ {
        state = state.wrapping_sub(1);
        if state != STATE_IRQ_FULL {
            return Err(-EINVAL);
        }
    }

    if state >= STATE_NONIDLE
        || window_us == 0
        || window_us > WINDOW_MAX_US
        || (!privileged && window_us % UNPRIV_WINDOW_US != 0)
        || threshold_us == 0
        || threshold_us > window_us
    {
        return Err(-EINVAL);
    }

    let aggregator = if privileged { POLL } else { AVGS };
    Ok((state, aggregator))
}

/// Recovers the PSI group that owns an average delayed-work object.
///
/// # Safety
///
/// `work` must point to the live delayed-work object embedded in an
/// initialized live `psi_group`.
unsafe fn group_from_work(work: *mut Work) -> *mut Group {
    // SAFETY: The caller passes the live delayed-work object embedded in a
    // live psi_group, as established when Rust initialized the callback.
    unsafe { bindings::rust_helper_sched_psi_group_from_avgs_work(work) }
}

/// Recovers the PSI group that owns an RT polling timer.
///
/// # Safety
///
/// `timer` must point to the live timer object embedded in an initialized
/// live `psi_group`.
unsafe fn group_from_timer(timer: *mut Timer) -> *mut Group {
    // SAFETY: The caller passes the live timer embedded in a live psi_group.
    unsafe { bindings::rust_helper_sched_psi_group_from_rtpoll_timer(timer) }
}

/// Reinitializes one trigger growth window.
///
/// # Safety
///
/// `window` must point to live writable `psi_window` storage owned by a live
/// trigger. The caller must serialize updates to this window.
unsafe fn reset_window(window: *mut Window, now: u64, value: u64, prev_growth: u64) {
    // SAFETY: `window` points to live writable trigger window storage.
    unsafe {
        bindings::rust_helper_sched_psi_set_window_start_time(window, now);
        bindings::rust_helper_sched_psi_set_window_start_value(window, value);
        bindings::rust_helper_sched_psi_set_window_prev_growth(window, prev_growth);
    }
}

/// Advances one trigger growth window and returns its current growth.
///
/// # Safety
///
/// `window` must point to live writable `psi_window` storage owned by a live
/// trigger. The caller must serialize updates to this window.
unsafe fn update_window(window: *mut Window, now: u64, value: u64) -> u64 {
    // SAFETY: `window` points to live trigger storage owned by its caller.
    unsafe {
        let start_time = bindings::rust_helper_sched_psi_window_start_time(window);
        let start_value = bindings::rust_helper_sched_psi_window_start_value(window);
        let size = bindings::rust_helper_sched_psi_window_size(window);
        let elapsed = now.wrapping_sub(start_time);
        let mut growth = value.wrapping_sub(start_value);

        if elapsed > size {
            reset_window(window, now, value, growth);
        } else {
            let remaining = size.wrapping_sub(elapsed) as u32;
            let previous = bindings::rust_helper_sched_psi_window_prev_growth(window);
            growth = growth.wrapping_add(previous.wrapping_mul(u64::from(remaining)) / size);
        }

        growth
    }
}

/// Advances the three PSI running averages by one sample period.
///
/// # Safety
///
/// `missed_periods` must be nonnegative and `period` must be nonzero.
unsafe fn calc_avgs(avg: &mut [c_ulong; 3], missed_periods: c_int, time: u64, period: u64) {
    if missed_periods != 0 {
        for (value, exp) in avg.iter_mut().zip(EXPONENTIALS) {
            *value = calc_load_n(*value, exp, 0, missed_periods as c_uint);
        }
    }

    let pct = (time.wrapping_mul(100) / period) as c_ulong;
    let pct = pct.wrapping_mul(FIXED_1);
    for (value, exp) in avg.iter_mut().zip(EXPONENTIALS) {
        *value = calc_load(*value, exp, pct);
    }
}

/// Initializes all retained PSI state in a newly allocated group.
///
/// # Safety
///
/// `group` must point to live writable, fully allocated PSI storage. No other
/// thread may publish or access the storage during initialization.
unsafe fn group_init(group: *mut Group) {
    // SAFETY: `group` points to live writable PSI storage that is not yet
    // published or used by another thread.
    unsafe {
        bindings::rust_helper_sched_psi_set_group_enabled(group, true);
        let now = bindings::rust_helper_sched_psi_sched_clock();
        bindings::rust_helper_sched_psi_set_group_avg_last_update(group, now);
        bindings::rust_helper_sched_psi_set_group_avg_next_update(
            group,
            now.wrapping_add(periodic_ns()),
        );
        bindings::rust_helper_sched_psi_init_avgs_lock(group);
        bindings::rust_helper_sched_psi_list_init(bindings::rust_helper_sched_psi_trigger_list(
            group, AVGS,
        ));
        for state in 0..NR_TOTAL_STATES {
            bindings::rust_helper_sched_psi_set_group_nr_triggers(group, AVGS, state as u32, 0);
        }
        bindings::rust_helper_sched_psi_init_avgs_work(group, Some(psi_avgs_work));

        bindings::rust_helper_sched_psi_atomic_set_rtpoll_scheduled(group, 0);
        bindings::rust_helper_sched_psi_init_rtpoll_lock(group);
        bindings::rust_helper_sched_psi_list_init(bindings::rust_helper_sched_psi_trigger_list(
            group, POLL,
        ));
        bindings::rust_helper_sched_psi_set_group_rtpoll_min_period(group, u64::from(u32::MAX));
        bindings::rust_helper_sched_psi_set_group_rtpoll_next_update(group, u64::MAX);
        bindings::rust_helper_sched_psi_init_rtpoll_wait(group);
        bindings::rust_helper_sched_psi_init_rtpoll_timer(group, Some(poll_timer_fn));
        bindings::rust_helper_sched_psi_rcu_assign_rtpoll_task(group, ptr::null_mut());
    }
}

/// Returns the per-CPU PSI state for a possible CPU.
///
/// # Safety
///
/// `group` must point to live PSI storage that owns per-CPU state. `cpu` must
/// identify a possible CPU within that allocation.
unsafe fn group_cpu(group: *mut Group, cpu: c_int) -> *mut GroupCpu {
    // SAFETY: `group` is live and owns a per-CPU allocation, and `cpu`
    // identifies a possible CPU.
    unsafe { bindings::rust_helper_sched_psi_group_cpu(group, cpu) }
}

/// Charges elapsed CPU time to the states recorded in a per-CPU mask.
///
/// # Safety
///
/// `groupc` must point to live per-CPU PSI storage. The caller must hold the
/// writer serialization for this CPU.
unsafe fn record_times(groupc: *mut GroupCpu, now: u64) {
    // SAFETY: `groupc` is live and the caller holds its writer serialization.
    unsafe {
        let start = bindings::rust_helper_sched_psi_group_cpu_state_start(groupc);
        let delta = now.wrapping_sub(start) as u32;
        bindings::rust_helper_sched_psi_set_group_cpu_state_start(groupc, now);
        let mask = bindings::rust_helper_sched_psi_group_cpu_state_mask(groupc);

        for (some, full, both) in [
            (STATE_IO_SOME, STATE_IO_FULL, true),
            (STATE_MEM_SOME, STATE_MEM_FULL, true),
            (STATE_CPU_SOME, STATE_CPU_FULL, true),
        ] {
            if mask & (1 << some) != 0 {
                let old = bindings::rust_helper_sched_psi_group_cpu_time(groupc, some);
                bindings::rust_helper_sched_psi_set_group_cpu_time(
                    groupc,
                    some,
                    old.wrapping_add(delta),
                );
                if both && mask & (1 << full) != 0 {
                    let old = bindings::rust_helper_sched_psi_group_cpu_time(groupc, full);
                    bindings::rust_helper_sched_psi_set_group_cpu_time(
                        groupc,
                        full,
                        old.wrapping_add(delta),
                    );
                }
            }
        }

        if mask & (1 << STATE_NONIDLE) != 0 {
            let old = bindings::rust_helper_sched_psi_group_cpu_time(groupc, STATE_NONIDLE);
            bindings::rust_helper_sched_psi_set_group_cpu_time(
                groupc,
                STATE_NONIDLE,
                old.wrapping_add(delta),
            );
        }
    }
}

/// Samples one CPU's PSI deltas for the selected aggregator.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. `cpu` must be possible,
/// `aggregator` must be a valid PSI aggregator, and the caller must hold that
/// aggregator's serialization.
unsafe fn get_recent_times(
    group: *mut Group,
    cpu: c_int,
    aggregator: u32,
    times: &mut [u32; NR_STATES],
    changed_states: &mut u32,
) {
    *changed_states = 0;
    // SAFETY: The helper reads the current CPU and `group` owns per-CPU
    // storage for the possible CPU supplied by its caller.
    let current_cpu = unsafe { bindings::rust_helper_sched_psi_current_cpu() };
    // SAFETY: Caller guarantees a live group, a possible CPU, and the matching
    // aggregator serialization.
    let groupc = unsafe { group_cpu(group, cpu) };
    let mut tasks = [0u32; NR_TASK_COUNTS];
    let mut now;
    let mut state_start;
    let mut state_mask;

    // SAFETY: `groupc` is live, the seqcount reader protects its fields, and
    // the caller supplied writable stack arrays.
    unsafe {
        loop {
            let seq = bindings::rust_helper_sched_psi_read_begin(cpu);
            now = bindings::rust_helper_sched_psi_cpu_clock(cpu);
            for (state, value) in times.iter_mut().enumerate() {
                *value = bindings::rust_helper_sched_psi_group_cpu_time(groupc, state as u32);
            }
            state_mask = bindings::rust_helper_sched_psi_group_cpu_state_mask(groupc);
            state_start = bindings::rust_helper_sched_psi_group_cpu_state_start(groupc);
            if cpu == current_cpu {
                for (index, value) in tasks.iter_mut().enumerate() {
                    *value = bindings::rust_helper_sched_psi_group_cpu_tasks(groupc, index as u32);
                }
            }
            if !bindings::rust_helper_sched_psi_read_retry(cpu, seq) {
                break;
            }
        }

        for (state, value) in times.iter_mut().enumerate() {
            if state_mask & (1 << state) != 0 {
                *value = (*value).wrapping_add(now.wrapping_sub(state_start) as u32);
            }

            let previous = bindings::rust_helper_sched_psi_group_cpu_time_prev(
                groupc,
                aggregator,
                state as u32,
            );
            let delta = (*value).wrapping_sub(previous);
            bindings::rust_helper_sched_psi_set_group_cpu_time_prev(
                groupc,
                aggregator,
                state as u32,
                *value,
            );
            *value = delta;
            if delta != 0 {
                *changed_states |= 1 << state;
            }
        }

        if bindings::rust_helper_sched_psi_current_work_is_avgs(group) {
            let reschedule = if cpu == current_cpu {
                tasks[NR_RUNNING]
                    .wrapping_add(tasks[NR_IOWAIT])
                    .wrapping_add(tasks[NR_MEMSTALL])
                    > 1
            } else {
                *changed_states & (1 << STATE_NONIDLE) != 0
            };
            if reschedule {
                *changed_states |= STATE_RESCHEDULE;
            }
        }
    }
}

/// Aggregates PSI deltas from every possible CPU into the selected state.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. `aggregator` must be a
/// valid PSI aggregator, and the caller must hold that aggregator's mutex.
unsafe fn collect_percpu_times(group: *mut Group, aggregator: u32, changed: Option<&mut u32>) {
    let mut deltas = [0u64; NR_TOTAL_STATES];
    let mut nonidle_total: c_ulong = 0;
    let mut changed_states = 0u32;
    // SAFETY: The helper returns the initialized online CPU identifier limit.
    let nr_cpus = unsafe { bindings::rust_helper_sched_psi_nr_cpu_ids() };

    // SAFETY: `group` is live and its per-CPU allocation covers every
    // possible CPU. The caller serializes the selected aggregator.
    unsafe {
        for cpu in 0..nr_cpus {
            if !bindings::rust_helper_sched_psi_cpu_possible(cpu) {
                continue;
            }

            let mut times = [0u32; NR_STATES];
            let mut cpu_changed = 0u32;
            get_recent_times(group, cpu, aggregator, &mut times, &mut cpu_changed);
            changed_states |= cpu_changed;

            let nonidle = bindings::rust_helper_sched_psi_nsecs_to_jiffies(u64::from(
                times[STATE_NONIDLE as usize],
            )) as u32;
            nonidle_total = nonidle_total.wrapping_add(nonidle as c_ulong);
            for state in 0..NR_TOTAL_STATES {
                deltas[state] =
                    deltas[state].wrapping_add(u64::from(times[state]) * u64::from(nonidle));
            }
        }

        let denominator = core::cmp::max(nonidle_total, 1);
        for (state, delta) in deltas.into_iter().enumerate() {
            let total =
                bindings::rust_helper_sched_psi_group_total(group, aggregator, state as u32);
            let addition = delta / (denominator as u64);
            bindings::rust_helper_sched_psi_set_group_total(
                group,
                aggregator,
                state as u32,
                total.wrapping_add(addition),
            );
        }
    }

    if let Some(changed) = changed {
        *changed = changed_states;
    }
}

/// Copies the current poll totals into the comparison snapshot.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. The caller must hold
/// `rtpoll_trigger_lock`.
unsafe fn copy_rtpoll_total(group: *mut Group) {
    // SAFETY: `group` is live and the caller serializes rtpoll state.
    unsafe {
        for state in 0..NR_TOTAL_STATES {
            let total = bindings::rust_helper_sched_psi_group_total(group, POLL, state as u32);
            bindings::rust_helper_sched_psi_set_group_agg_total(group, POLL, state as u32, total);
        }
    }
}

/// Evaluates linked triggers and publishes pending events.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. The caller must hold
/// the mutex for the selected aggregator. All linked triggers must be live.
unsafe fn update_triggers(group: *mut Group, now: u64, aggregator: u32) {
    // SAFETY: `group` is live and the caller holds the aggregator mutex.
    unsafe {
        let head = bindings::rust_helper_sched_psi_trigger_list(group, aggregator);
        let mut trigger = bindings::rust_helper_sched_psi_list_first_trigger(head);

        while !trigger.is_null() {
            let next = bindings::rust_helper_sched_psi_list_next_trigger(trigger, head);
            let state = bindings::rust_helper_sched_psi_trigger_state(trigger);
            let total = bindings::rust_helper_sched_psi_group_total(group, aggregator, state);
            let aggregator_total =
                bindings::rust_helper_sched_psi_group_agg_total(group, aggregator, state);
            let new_stall = aggregator_total != total;
            let mut pending = bindings::rust_helper_sched_psi_trigger_pending_event(trigger);

            if !new_stall && !pending {
                trigger = next;
                continue;
            }

            if new_stall {
                let window = bindings::rust_helper_sched_psi_trigger_window(trigger);
                let growth = update_window(window, now, total);
                if !pending {
                    let threshold = bindings::rust_helper_sched_psi_trigger_threshold(trigger);
                    if growth < threshold {
                        trigger = next;
                        continue;
                    }
                    pending = true;
                    bindings::rust_helper_sched_psi_set_trigger_pending_event(trigger, true);
                }
            }

            let window = bindings::rust_helper_sched_psi_trigger_window(trigger);
            let window_size = bindings::rust_helper_sched_psi_window_size(window);
            let last_event = bindings::rust_helper_sched_psi_trigger_last_event_time(trigger);
            if now < last_event.wrapping_add(window_size) {
                trigger = next;
                continue;
            }

            if bindings::rust_helper_sched_psi_cmpxchg_trigger_event(trigger, 0, 1) == 0 {
                let of = bindings::rust_helper_sched_psi_trigger_of(trigger);
                if of.is_null() {
                    bindings::rust_helper_sched_psi_wake_event_wait(trigger);
                } else {
                    bindings::rust_helper_sched_psi_notify_kernfs(of);
                }
            }
            bindings::rust_helper_sched_psi_set_trigger_last_event_time(trigger, now);
            bindings::rust_helper_sched_psi_set_trigger_pending_event(trigger, false);
            trigger = next;
        }
    }
}

/// Advances PSI totals and running averages to the current sample time.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. The caller must hold
/// `avgs_lock`, and the PSI update period must be initialized.
unsafe fn update_averages(group: *mut Group, now: u64) -> u64 {
    // SAFETY: `group` is live and the caller holds avgs_lock.
    unsafe {
        let expires = bindings::rust_helper_sched_psi_group_avg_next_update(group);
        let last = bindings::rust_helper_sched_psi_group_avg_last_update(group);
        let (next, period, missed) = average_plan(now, last, expires, periodic_ns());
        bindings::rust_helper_sched_psi_set_group_avg_last_update(group, now);

        for state in 0..NR_TOTAL_STATES {
            let total = bindings::rust_helper_sched_psi_group_total(group, AVGS, state as u32);
            let previous = bindings::rust_helper_sched_psi_group_avg_total(group, state as u32);
            let mut sample = total.wrapping_sub(previous) as u32;
            if u64::from(sample) > period {
                sample = period as u32;
            }
            bindings::rust_helper_sched_psi_set_group_avg_total(
                group,
                state as u32,
                previous.wrapping_add(u64::from(sample)),
            );

            let mut avg = [0; 3];
            for (window, value) in avg.iter_mut().enumerate() {
                *value =
                    bindings::rust_helper_sched_psi_group_avg(group, state as u32, window as u32);
            }
            calc_avgs(&mut avg, missed as c_int, u64::from(sample), period);
            for (window, value) in avg.into_iter().enumerate() {
                bindings::rust_helper_sched_psi_set_group_avg(
                    group,
                    state as u32,
                    window as u32,
                    value,
                );
            }
        }

        next
    }
}

/// Resets all RT trigger windows during a new polling period.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. The caller must hold
/// `rtpoll_trigger_lock`, and all linked triggers must be live.
unsafe fn init_rtpoll_triggers(group: *mut Group, now: u64) {
    // SAFETY: `group` is live and the caller holds rtpoll_trigger_lock.
    unsafe {
        let head = bindings::rust_helper_sched_psi_trigger_list(group, POLL);
        let mut trigger = bindings::rust_helper_sched_psi_list_first_trigger(head);
        while !trigger.is_null() {
            let state = bindings::rust_helper_sched_psi_trigger_state(trigger);
            let total = bindings::rust_helper_sched_psi_group_total(group, POLL, state);
            let window = bindings::rust_helper_sched_psi_trigger_window(trigger);
            reset_window(window, now, total, 0);
            trigger = bindings::rust_helper_sched_psi_list_next_trigger(trigger, head);
        }

        copy_rtpoll_total(group);
        let period = bindings::rust_helper_sched_psi_group_rtpoll_min_period(group);
        bindings::rust_helper_sched_psi_set_group_rtpoll_next_update(
            group,
            now.wrapping_add(period),
        );
    }
}

/// Arms the RT polling timer when the worker is still available.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. Access to its polling
/// task and timer must use the retained RCU and atomic invariants.
unsafe fn schedule_rtpoll_work(group: *mut Group, delay: c_ulong, force: bool) {
    // SAFETY: `group` is live; atomics and RCU protect rtpoll_task and timer.
    unsafe {
        let previous = bindings::rust_helper_sched_psi_atomic_xchg_rtpoll_scheduled(group, 1);
        if previous != 0 && !force {
            return;
        }

        bindings::rust_helper_sched_psi_rcu_read_lock();
        let task = bindings::rust_helper_sched_psi_rcu_access_rtpoll_task(group);
        if task.is_null() {
            bindings::rust_helper_sched_psi_atomic_set_rtpoll_scheduled(group, 0);
        } else {
            bindings::rust_helper_sched_psi_mod_rtpoll_timer(group, delay);
        }
        bindings::rust_helper_sched_psi_rcu_read_unlock();
    }
}

/// Performs one RT polling update while the caller holds its lock.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. The caller must hold
/// `rtpoll_trigger_lock`, and all linked triggers must be live.
unsafe fn rtpoll_work_locked(group: *mut Group) {
    // SAFETY: `group` is live and the caller holds rtpoll_trigger_lock.
    unsafe {
        let mut force_reschedule = false;
        let now = bindings::rust_helper_sched_psi_sched_clock();
        let until = bindings::rust_helper_sched_psi_group_rtpoll_until(group);

        if now > until {
            bindings::rust_helper_sched_psi_atomic_set_rtpoll_scheduled(group, 0);
            bindings::rust_helper_sched_psi_memory_barrier();
        } else {
            force_reschedule = true;
        }

        let mut changed_states = 0u32;
        collect_percpu_times(group, POLL, Some(&mut changed_states));
        let poll_states = bindings::rust_helper_sched_psi_group_rtpoll_states(group);
        if changed_states & poll_states != 0 {
            if now > until {
                init_rtpoll_triggers(group, now);
            }
            let period = bindings::rust_helper_sched_psi_group_rtpoll_min_period(group);
            bindings::rust_helper_sched_psi_set_group_rtpoll_until(
                group,
                now.wrapping_add(period.wrapping_mul(UPDATES_PER_WINDOW)),
            );
        }

        let until = bindings::rust_helper_sched_psi_group_rtpoll_until(group);
        if now > until {
            bindings::rust_helper_sched_psi_set_group_rtpoll_next_update(group, u64::MAX);
            return;
        }

        let mut next = bindings::rust_helper_sched_psi_group_rtpoll_next_update(group);
        if now >= next {
            if changed_states & poll_states != 0 {
                update_triggers(group, now, POLL);
                copy_rtpoll_total(group);
            }
            let period = bindings::rust_helper_sched_psi_group_rtpoll_min_period(group);
            next = now.wrapping_add(period);
            bindings::rust_helper_sched_psi_set_group_rtpoll_next_update(group, next);
        }

        let delay = bindings::rust_helper_sched_psi_nsecs_to_jiffies(next.wrapping_sub(now)) + 1;
        schedule_rtpoll_work(group, delay, force_reschedule);
    }
}

/// Performs one RT polling update under the group's RT polling lock.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. The caller must be in
/// a context where acquiring `rtpoll_trigger_lock` is valid and owns the path.
unsafe fn rtpoll_work(group: *mut Group) {
    // SAFETY: `group` is live and this path is the sole lock owner.
    unsafe {
        bindings::rust_helper_sched_psi_lock_rtpoll(group);
        rtpoll_work_locked(group);
        bindings::rust_helper_sched_psi_unlock_rtpoll(group);
    }
}

/// Runs one delayed average update for a PSI group.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. The caller must be in
/// the delayed-work callback context where acquiring `avgs_lock` is valid.
unsafe fn avgs_work_group(group: *mut Group) {
    // SAFETY: `group` is live and initialized for the delayed-work callback.
    unsafe {
        bindings::rust_helper_sched_psi_lock_avgs(group);
        let now = bindings::rust_helper_sched_psi_sched_clock();
        let mut changed_states = 0u32;
        collect_percpu_times(group, AVGS, Some(&mut changed_states));
        let next = bindings::rust_helper_sched_psi_group_avg_next_update(group);
        if now >= next {
            update_triggers(group, now, AVGS);
            let next_update = update_averages(group, now);
            bindings::rust_helper_sched_psi_set_group_avg_next_update(group, next_update);
        }

        if changed_states & STATE_RESCHEDULE != 0 {
            let next = bindings::rust_helper_sched_psi_group_avg_next_update(group);
            let delay =
                bindings::rust_helper_sched_psi_nsecs_to_jiffies(next.wrapping_sub(now)) + 1;
            bindings::rust_helper_sched_psi_schedule_avgs_work(group, delay);
        }
        bindings::rust_helper_sched_psi_unlock_avgs(group);
    }
}

/// Workqueue callback for delayed PSI average updates.
///
/// # Safety
///
/// `work` must point to the live average work object initialized by Rust for
/// an initialized live `psi_group`.
unsafe extern "C" fn psi_avgs_work(work: *mut Work) {
    // SAFETY: Workqueue passes the live work object initialized by Rust for
    // the containing psi_group.
    unsafe {
        let group = group_from_work(work);
        avgs_work_group(group);
    }
}

/// Timer callback for an RT polling PSI group.
///
/// # Safety
///
/// `timer` must point to the live RT polling timer initialized by Rust for an
/// initialized live `psi_group`.
unsafe extern "C" fn poll_timer_fn(timer: *mut Timer) {
    // SAFETY: Timer dispatches the live timer object initialized by Rust for
    // the containing psi_group.
    unsafe {
        let group = group_from_timer(timer);
        bindings::rust_helper_sched_psi_atomic_set_rtpoll_wakeup(group, 1);
        bindings::rust_helper_sched_psi_wake_rtpoll_wait(group);
    }
}

/// Wait condition for the RT polling PSI kthread.
///
/// # Safety
///
/// `data` must point to an initialized live `psi_group` owned by the kthread.
unsafe extern "C" fn rtpoll_wait_condition(data: *mut c_void) -> bool {
    // SAFETY: Rust initialized the kthread with a live psi_group pointer.
    unsafe {
        let group = data.cast::<Group>();
        bindings::rust_helper_sched_psi_atomic_cmpxchg_rtpoll_wakeup(group, 1, 0) != 0
            || bindings::rust_helper_sched_psi_kthread_should_stop()
    }
}

/// RT polling worker callback for a PSI group.
///
/// # Safety
///
/// `data` must point to an initialized live `psi_group`. The kthread owns the
/// callback lifecycle until the retained stop path completes.
unsafe extern "C" fn psi_rtpoll_worker(data: *mut c_void) -> c_int {
    // SAFETY: kthread_create passes the live psi_group pointer provided by
    // Rust, and the thread owns its lifecycle until stop.
    unsafe {
        let group = data.cast::<Group>();
        bindings::rust_helper_sched_psi_sched_fifo_low();

        loop {
            bindings::rust_helper_sched_psi_wait_event_interruptible(
                group,
                Some(rtpoll_wait_condition),
            );
            if bindings::rust_helper_sched_psi_kthread_should_stop() {
                break;
            }
            rtpoll_work(group);
        }
    }
    0
}

/// Selects the PSI account group that covers a task.
///
/// # Safety
///
/// `task` must point to a live task. Static-key state and the task's cgroup
/// references must be initialized and stable for this operation.
unsafe fn large_group_psi_group(task: *mut Task) -> *mut Group {
    #[cfg(CONFIG_CGROUPS)]
    {
        // SAFETY: Static-key state is initialized at boot, and the task is
        // live for this scheduler or cgroup operation.
        unsafe {
            if bindings::rust_helper_sched_psi_cgroups_enabled() {
                let cgroup = bindings::rust_helper_sched_psi_task_dfl_cgroup(task);
                if bindings::rust_helper_sched_psi_cgroup_ino(cgroup) == 1 {
                    return bindings::rust_helper_sched_psi_system_group();
                }
                return bindings::rust_helper_sched_psi_cgroup_psi(cgroup);
            }
        }
    }

    // SAFETY: The system PSI group has static lifetime.
    unsafe { bindings::rust_helper_sched_psi_system_group() }
}

/// Changes one task's retained PSI flags with mismatch reporting.
///
/// # Safety
///
/// `task` must point to a live task. The caller must serialize the task's PSI
/// state and supply valid clear and set flag masks.
unsafe fn psi_flags_change(task: *mut Task, clear: c_int, set: c_int) {
    // SAFETY: `task` is live and the caller serializes its PSI state.
    unsafe {
        let flags = bindings::rust_helper_sched_psi_task_psi_flags(task);
        let inconsistent = (flags & set) != 0 || (flags & clear) != clear;
        if inconsistent && !reached_entry_bug() {
            bindings::rust_helper_sched_psi_report_task_mismatch(task, clear, set);
        }
        let flags = (flags & !clear) | set;
        bindings::rust_helper_sched_psi_set_task_psi_flags(task, flags);
    }
}

/// Applies one task-state transition to a PSI group on one CPU.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage and `cpu` must be
/// possible. The caller must hold the target runqueue lock and per-CPU PSI
/// writer serialization. `clear` and `set` must contain supported task bits.
unsafe fn psi_group_change(
    group: *mut Group,
    cpu: c_int,
    mut clear: u32,
    mut set: u32,
    now: u64,
    wake_clock: bool,
) {
    // SAFETY: The caller holds the target runqueue lock and the per-CPU PSI
    // writer seqcount for `group` and `cpu`.
    unsafe {
        bindings::rust_helper_sched_psi_assert_cpu_rq_held(cpu);
        let groupc = group_cpu(group, cpu);

        let mut state_mask;
        if clear & TSK_ONCPU != 0 {
            state_mask = 0;
            clear &= !TSK_ONCPU;
        } else if set & TSK_ONCPU != 0 {
            state_mask = ONCPU_MASK;
            set &= !TSK_ONCPU;
        } else {
            state_mask = bindings::rust_helper_sched_psi_group_cpu_state_mask(groupc) & ONCPU_MASK;
        }

        for (index, bit) in [TSK_IOWAIT, TSK_MEMSTALL, TSK_RUNNING, TSK_MEMSTALL_RUNNING]
            .into_iter()
            .enumerate()
        {
            if clear & bit == 0 {
                continue;
            }
            let value = bindings::rust_helper_sched_psi_group_cpu_tasks(groupc, index as u32);
            if value != 0 {
                bindings::rust_helper_sched_psi_set_group_cpu_tasks(
                    groupc,
                    index as u32,
                    value - 1,
                );
            } else if !reached_entry_bug() {
                bindings::rust_helper_sched_psi_report_task_underflow(
                    groupc,
                    cpu,
                    index as u32,
                    clear,
                    set,
                );
            }
        }

        for (index, bit) in [TSK_IOWAIT, TSK_MEMSTALL, TSK_RUNNING, TSK_MEMSTALL_RUNNING]
            .into_iter()
            .enumerate()
        {
            if set & bit != 0 {
                let value = bindings::rust_helper_sched_psi_group_cpu_tasks(groupc, index as u32);
                bindings::rust_helper_sched_psi_set_group_cpu_tasks(
                    groupc,
                    index as u32,
                    value + 1,
                );
            }
        }

        if !bindings::rust_helper_sched_psi_group_enabled(group) {
            if state_mask & (1 << STATE_NONIDLE) != 0 {
                record_times(groupc, now);
            }
            bindings::rust_helper_sched_psi_set_group_cpu_state_mask(groupc, state_mask);
            return;
        }

        let tasks = [
            bindings::rust_helper_sched_psi_group_cpu_tasks(groupc, 0),
            bindings::rust_helper_sched_psi_group_cpu_tasks(groupc, 1),
            bindings::rust_helper_sched_psi_group_cpu_tasks(groupc, 2),
            bindings::rust_helper_sched_psi_group_cpu_tasks(groupc, 3),
        ];
        state_mask = test_states(&tasks, state_mask);

        if state_mask & ONCPU_MASK != 0 {
            let current = bindings::rust_helper_sched_psi_cpu_curr(cpu);
            if !current.is_null() && bindings::rust_helper_sched_psi_task_in_memstall(current) {
                state_mask |= 1 << STATE_MEM_FULL;
            }
        }

        record_times(groupc, now);
        bindings::rust_helper_sched_psi_set_group_cpu_state_mask(groupc, state_mask);

        let rtpoll_states = bindings::rust_helper_sched_psi_group_rtpoll_states(group);
        if state_mask & rtpoll_states != 0 {
            schedule_rtpoll_work(group, 1, false);
        }

        if wake_clock && !bindings::rust_helper_sched_psi_avgs_work_pending(group) {
            bindings::rust_helper_sched_psi_schedule_avgs_work(group, PSI_FREQ);
        }
    }
}

/// Applies one task PSI state change across the task's group hierarchy.
///
/// # Safety
///
/// `task` must point to a live, initialized task. The caller must serialize
/// the task's runqueue state and supply valid PSI clear and set bits.
unsafe fn psi_task_change_inner(task: *mut Task, clear: c_int, set: c_int) {
    // SAFETY: `task` is live and the caller supplied changes in valid PSI
    // task-state bits.
    unsafe {
        if bindings::rust_helper_sched_psi_task_pid(task) == 0 {
            return;
        }
        psi_flags_change(task, clear, set);

        let cpu = bindings::rust_helper_sched_psi_task_cpu(task);
        bindings::rust_helper_sched_psi_write_begin(cpu);
        let now = bindings::rust_helper_sched_psi_cpu_clock(cpu);
        let mut group = large_group_psi_group(task);
        while !group.is_null() {
            psi_group_change(group, cpu, clear as u32, set as u32, now, true);
            group = bindings::rust_helper_sched_psi_group_parent(group);
        }
        bindings::rust_helper_sched_psi_write_end(cpu);
    }
}

/// Applies a PSI transition for one task switch.
///
/// # Safety
///
/// `prev` and `next` must point to live tasks. The caller must hold the switch
/// runqueue lock and own the PSI transition for both tasks.
unsafe fn psi_task_switch_inner(prev: *mut Task, next: *mut Task, sleep: bool) {
    // SAFETY: Caller holds the runqueue lock for the live tasks and supplies
    // exclusive PSI transition ownership.
    unsafe {
        let cpu = bindings::rust_helper_sched_psi_task_cpu(prev);
        bindings::rust_helper_sched_psi_write_begin(cpu);
        let now = bindings::rust_helper_sched_psi_cpu_clock(cpu);
        let mut common: *mut Group = ptr::null_mut();

        if bindings::rust_helper_sched_psi_task_pid(next) != 0 {
            psi_flags_change(next, 0, TSK_ONCPU as c_int);
            let mut group = large_group_psi_group(next);
            while !group.is_null() {
                let groupc = group_cpu(group, cpu);
                let mask = bindings::rust_helper_sched_psi_group_cpu_state_mask(groupc);
                if mask & ONCPU_MASK != 0 {
                    common = group;
                    break;
                }
                psi_group_change(group, cpu, 0, TSK_ONCPU, now, true);
                group = bindings::rust_helper_sched_psi_group_parent(group);
            }
        }

        if bindings::rust_helper_sched_psi_task_pid(prev) != 0 {
            let mut clear = TSK_ONCPU as c_int;
            let mut set = 0;
            let mut wake_clock = true;

            if sleep {
                clear |= TSK_RUNNING as c_int;
                if bindings::rust_helper_sched_psi_task_in_memstall(prev) {
                    clear |= TSK_MEMSTALL_RUNNING as c_int;
                }
                if bindings::rust_helper_sched_psi_task_in_iowait(prev) {
                    set |= TSK_IOWAIT as c_int;
                }
                let flags = bindings::rust_helper_sched_psi_task_flags(prev);
                if flags & bindings::PF_WQ_WORKER != 0
                    && bindings::rust_helper_sched_psi_wq_last_func_is(prev, Some(psi_avgs_work))
                {
                    wake_clock = false;
                }
            }

            psi_flags_change(prev, clear, set);
            let mut group = large_group_psi_group(prev);
            while !group.is_null() && group != common {
                psi_group_change(group, cpu, clear as u32, set as u32, now, wake_clock);
                group = bindings::rust_helper_sched_psi_group_parent(group);
            }

            let prev_flags = bindings::rust_helper_sched_psi_task_psi_flags(prev);
            let next_flags = bindings::rust_helper_sched_psi_task_psi_flags(next);
            if ((prev_flags ^ next_flags) & !(TSK_ONCPU as c_int)) != 0 {
                clear &= !(TSK_ONCPU as c_int);
                group = common;
                while !group.is_null() {
                    psi_group_change(group, cpu, clear as u32, set as u32, now, wake_clock);
                    group = bindings::rust_helper_sched_psi_group_parent(group);
                }
            }
        }
        bindings::rust_helper_sched_psi_write_end(cpu);
    }
}

/// Accounts elapsed IRQ time to the current PSI cgroup hierarchy.
///
/// # Safety
///
/// `rq` must point to a locked live runqueue. `curr` must point to its live
/// current task, and `prev` must be null or point to the live previous task.
unsafe fn psi_account_irqtime_inner(rq: *mut Rq, curr: *mut Task, prev: *mut Task) {
    #[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
    {
        // SAFETY: The caller holds rq lock and passes live current and
        // previous tasks. IRQ-time storage is retained in the runqueue.
        unsafe {
            if bindings::rust_helper_sched_psi_disabled()
                || !bindings::rust_helper_sched_psi_irqtime_enabled()
            {
                return;
            }
            if bindings::rust_helper_sched_psi_task_pid(curr) == 0 {
                return;
            }
            bindings::rust_helper_sched_psi_assert_rq_held(rq);
            if !prev.is_null() && large_group_psi_group(prev) == large_group_psi_group(curr) {
                return;
            }

            let cpu = bindings::rust_helper_sched_psi_task_cpu(curr);
            let irq = bindings::rust_helper_sched_psi_irq_time_read(cpu);
            let previous = bindings::rust_helper_sched_psi_rq_psi_irq_time(rq);
            let delta = irq.wrapping_sub(previous) as i64;
            if delta <= 0 {
                return;
            }
            bindings::rust_helper_sched_psi_set_rq_psi_irq_time(rq, irq);

            bindings::rust_helper_sched_psi_write_begin(cpu);
            let now = bindings::rust_helper_sched_psi_cpu_clock(cpu);
            let mut group = large_group_psi_group(curr);
            while !group.is_null() {
                if bindings::rust_helper_sched_psi_group_enabled(group) {
                    let groupc = group_cpu(group, cpu);
                    record_times(groupc, now);
                    let old =
                        bindings::rust_helper_sched_psi_group_cpu_time(groupc, STATE_IRQ_FULL);
                    bindings::rust_helper_sched_psi_set_group_cpu_time(
                        groupc,
                        STATE_IRQ_FULL,
                        old.wrapping_add(delta as u32),
                    );
                    let states = bindings::rust_helper_sched_psi_group_rtpoll_states(group);
                    if states & (1 << STATE_IRQ_FULL) != 0 {
                        schedule_rtpoll_work(group, 1, false);
                    }
                }
                group = bindings::rust_helper_sched_psi_group_parent(group);
            }
            bindings::rust_helper_sched_psi_write_end(cpu);
        }
    }

    #[cfg(not(CONFIG_IRQ_TIME_ACCOUNTING))]
    let _ = (rq, curr, prev);
}

/// Allocates and links one validated PSI trigger.
///
/// # Safety
///
/// `group` must point to live, initialized PSI storage. `state` and
/// `aggregator` must be valid PSI enumerations. `of` must be null or point to
/// a live kernfs file. `need_worker` must point to writable, aligned caller
/// storage. The caller must own the trigger lifecycle and keep `group` live.
unsafe fn create_trigger_inner(
    group: *mut Group,
    state: u32,
    aggregator: u32,
    threshold_us: u32,
    window_us: u32,
    of: *mut bindings::kernfs_open_file,
    need_worker: *mut bool,
) -> *mut Trigger {
    // SAFETY: `group` is live and the caller owns its trigger life and the
    // output flag pointer. Allocation and intrusive list primitives retain
    // the shared layout.
    unsafe {
        let trigger = bindings::rust_helper_sched_psi_alloc_trigger();
        if trigger.is_null() {
            return bindings::rust_helper_sched_psi_err_ptr(-ENOMEM).cast::<Trigger>();
        }

        bindings::rust_helper_sched_psi_set_trigger_group(trigger, group);
        bindings::rust_helper_sched_psi_set_trigger_state(trigger, state);
        bindings::rust_helper_sched_psi_set_trigger_threshold(
            trigger,
            u64::from(threshold_us) * NSEC_PER_USEC,
        );
        let window = bindings::rust_helper_sched_psi_trigger_window(trigger);
        bindings::rust_helper_sched_psi_set_window_size(
            window,
            u64::from(window_us) * NSEC_PER_USEC,
        );
        let now = bindings::rust_helper_sched_psi_sched_clock();
        let total = bindings::rust_helper_sched_psi_group_total(group, POLL, state);
        reset_window(window, now, total, 0);

        bindings::rust_helper_sched_psi_set_trigger_event(trigger, 0);
        bindings::rust_helper_sched_psi_set_trigger_last_event_time(trigger, 0);
        bindings::rust_helper_sched_psi_set_trigger_of(trigger, of);
        if of.is_null() {
            bindings::rust_helper_sched_psi_init_event_wait(trigger);
        }
        bindings::rust_helper_sched_psi_set_trigger_pending_event(trigger, false);
        bindings::rust_helper_sched_psi_set_trigger_aggregator(trigger, aggregator);

        if aggregator == POLL {
            bindings::rust_helper_sched_psi_lock_rtpoll(group);
            let head = bindings::rust_helper_sched_psi_trigger_list(group, POLL);
            bindings::rust_helper_sched_psi_list_add_trigger(trigger, head);
            let current_period = bindings::rust_helper_sched_psi_group_rtpoll_min_period(group);
            let update_period =
                bindings::rust_helper_sched_psi_window_size(window) / UPDATES_PER_WINDOW;
            bindings::rust_helper_sched_psi_set_group_rtpoll_min_period(
                group,
                core::cmp::min(current_period, update_period),
            );
            let count = bindings::rust_helper_sched_psi_group_nr_triggers(group, POLL, state);
            bindings::rust_helper_sched_psi_set_group_nr_triggers(group, POLL, state, count + 1);
            let states = bindings::rust_helper_sched_psi_group_rtpoll_states(group);
            bindings::rust_helper_sched_psi_set_group_rtpoll_states(group, states | (1 << state));
            *need_worker = bindings::rust_helper_sched_psi_rcu_access_rtpoll_task(group).is_null();
            bindings::rust_helper_sched_psi_unlock_rtpoll(group);
        } else {
            bindings::rust_helper_sched_psi_lock_avgs(group);
            let head = bindings::rust_helper_sched_psi_trigger_list(group, AVGS);
            bindings::rust_helper_sched_psi_list_add_trigger(trigger, head);
            let count = bindings::rust_helper_sched_psi_group_nr_triggers(group, AVGS, state);
            bindings::rust_helper_sched_psi_set_group_nr_triggers(group, AVGS, state, count + 1);
            bindings::rust_helper_sched_psi_unlock_avgs(group);
        }

        trigger
    }
}

/// Initializes the system PSI group during scheduler startup.
#[export]
extern "C" fn psi_init() {
    if !admit(Entry::Init) || !progress(Entry::Init) {
        return;
    }

    // SAFETY: This boot entry initializes the static group before any PSI
    // consumer can publish or schedule work against it.
    unsafe {
        if !bindings::rust_helper_sched_psi_enabled() {
            bindings::rust_helper_sched_psi_enable_disabled();
            bindings::rust_helper_sched_psi_disable_cgroups();
            complete(Entry::Init);
            return;
        }

        if !bindings::rust_helper_sched_psi_cgroup_enabled() {
            bindings::rust_helper_sched_psi_disable_cgroups();
        }

        let period = bindings::rust_helper_sched_psi_jiffies_to_nsecs(PSI_FREQ);
        PERIOD_NS.store(period as u64, Ordering::Release);
        let group = bindings::rust_helper_sched_psi_system_group();
        group_init(group);
    }
    complete(Entry::Init);
}

/// Updates one task's PSI state.
///
/// # Safety
///
/// `task` must point to a live task. The caller must hold the task's runqueue
/// serialization when changing task state.
#[export]
unsafe extern "C" fn psi_task_change(task: *mut Task, clear: c_int, set: c_int) {
    if !admit(Entry::TaskChange) || !progress(Entry::TaskChange) {
        return;
    }
    // SAFETY: The caller documented a live task and state serialization.
    unsafe { psi_task_change_inner(task, clear, set) };
    complete(Entry::TaskChange);
}

/// Performs one PSI task switch update.
///
/// # Safety
///
/// `prev` and `next` must point to live tasks. The caller must hold the
/// switch runqueue lock and own the PSI transition.
#[export]
unsafe extern "C" fn psi_task_switch(prev: *mut Task, next: *mut Task, sleep: bool) {
    if !admit(Entry::TaskSwitch) || !progress(Entry::TaskSwitch) {
        return;
    }
    // SAFETY: The caller documented live tasks and the serialized switch.
    unsafe { psi_task_switch_inner(prev, next, sleep) };
    complete(Entry::TaskSwitch);
}

/// Accounts IRQ execution time to the current PSI group.
///
/// # Safety
///
/// `rq` must point to the locked runqueue and `curr` to its live current task.
/// `prev` may be null or point to the live previous task.
#[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
#[export]
unsafe extern "C" fn psi_account_irqtime(rq: *mut Rq, curr: *mut Task, prev: *mut Task) {
    if !admit(Entry::AccountIrq) || !progress(Entry::AccountIrq) {
        return;
    }
    // SAFETY: The caller documented the locked runqueue and live tasks.
    unsafe { psi_account_irqtime_inner(rq, curr, prev) };
    complete(Entry::AccountIrq);
}

/// Marks the current task as entering a nested memory stall section.
///
/// # Safety
///
/// `flags` must point to live writable caller stack storage.
#[export]
unsafe extern "C" fn psi_memstall_enter(flags: *mut c_ulong) {
    if !admit(Entry::MemstallEnter) || !progress(Entry::MemstallEnter) {
        return;
    }

    // SAFETY: The caller documented writable flags storage, and the task
    // pointer is the always-live current task.
    unsafe {
        if bindings::rust_helper_sched_psi_disabled() {
            complete(Entry::MemstallEnter);
            return;
        }

        let task = bindings::rust_helper_sched_psi_current_task();
        *flags = c_ulong::from(bindings::rust_helper_sched_psi_task_in_memstall(task));
        if *flags != 0 {
            complete(Entry::MemstallEnter);
            return;
        }

        let mut rf_storage = [0usize; RQ_FLAGS_STORAGE_WORDS];
        let rf = rf_storage.as_mut_ptr().cast::<RqFlags>();
        let rq = bindings::rust_helper_sched_psi_this_rq_lock_irq(rf);
        bindings::rust_helper_sched_psi_set_task_in_memstall(task, true);
        psi_task_change_inner(task, 0, (TSK_MEMSTALL | TSK_MEMSTALL_RUNNING) as c_int);
        bindings::rust_helper_sched_psi_rq_unlock_irq(rq, rf);
    }
    complete(Entry::MemstallEnter);
}

/// Marks the current task as leaving a memory stall section.
///
/// # Safety
///
/// `flags` must point to live caller stack storage initialized by
/// `psi_memstall_enter()`.
#[export]
unsafe extern "C" fn psi_memstall_leave(flags: *mut c_ulong) {
    if !admit(Entry::MemstallLeave) || !progress(Entry::MemstallLeave) {
        return;
    }

    // SAFETY: `flags` belongs to the live caller and the current task pointer
    // has static lifetime.
    unsafe {
        if bindings::rust_helper_sched_psi_disabled() {
            complete(Entry::MemstallLeave);
            return;
        }
        if *flags != 0 {
            complete(Entry::MemstallLeave);
            return;
        }

        let task = bindings::rust_helper_sched_psi_current_task();
        let mut rf_storage = [0usize; RQ_FLAGS_STORAGE_WORDS];
        let rf = rf_storage.as_mut_ptr().cast::<RqFlags>();
        let rq = bindings::rust_helper_sched_psi_this_rq_lock_irq(rf);
        bindings::rust_helper_sched_psi_set_task_in_memstall(task, false);
        psi_task_change_inner(task, (TSK_MEMSTALL | TSK_MEMSTALL_RUNNING) as c_int, 0);
        bindings::rust_helper_sched_psi_rq_unlock_irq(rq, rf);
    }
    complete(Entry::MemstallLeave);
}

/// Allocates and initializes PSI state for a new control group.
///
/// # Safety
///
/// `cgroup` must point to a live, not-yet-published control group whose parent
/// state is initialized.
#[cfg(CONFIG_CGROUPS)]
#[export]
unsafe extern "C" fn psi_cgroup_alloc(cgroup: *mut Cgroup) -> c_int {
    if !admit(Entry::CgroupAlloc) || !progress(Entry::CgroupAlloc) {
        return 0;
    }
    // SAFETY: The helper only reads the initialized static key.
    if !unsafe { bindings::rust_helper_sched_psi_cgroups_enabled() } {
        complete(Entry::CgroupAlloc);
        return 0;
    }

    // SAFETY: The caller documented an unpublished live cgroup. Allocation
    // helpers return owned storage, and the parent is live.
    unsafe {
        let group = bindings::rust_helper_sched_psi_alloc_group();
        if group.is_null() {
            complete(Entry::CgroupAlloc);
            return -ENOMEM;
        }

        let pcpu = bindings::rust_helper_sched_psi_alloc_group_pcpu();
        if pcpu.is_null() {
            bindings::rust_helper_sched_psi_free_group(group);
            complete(Entry::CgroupAlloc);
            return -ENOMEM;
        }
        bindings::rust_helper_sched_psi_set_group_pcpu(group, pcpu);
        group_init(group);

        let parent = bindings::rust_helper_sched_psi_cgroup_parent(cgroup);
        let parent_group = if bindings::rust_helper_sched_psi_cgroup_ino(parent) == 1 {
            bindings::rust_helper_sched_psi_system_group()
        } else {
            bindings::rust_helper_sched_psi_cgroup_psi(parent)
        };
        bindings::rust_helper_sched_psi_set_group_parent(group, parent_group);
        bindings::rust_helper_sched_psi_set_cgroup_psi(cgroup, group);
    }
    complete(Entry::CgroupAlloc);
    0
}

/// Stops and releases PSI state for an exiting control group.
///
/// # Safety
///
/// `cgroup` must point to a live control group whose triggers have already
/// been removed and whose PSI storage is no longer visible to new readers.
#[cfg(CONFIG_CGROUPS)]
#[export]
unsafe extern "C" fn psi_cgroup_free(cgroup: *mut Cgroup) {
    if !admit(Entry::CgroupFree) || !progress(Entry::CgroupFree) {
        return;
    }
    // SAFETY: The helper only reads the initialized static key.
    if !unsafe { bindings::rust_helper_sched_psi_cgroups_enabled() } {
        complete(Entry::CgroupFree);
        return;
    }

    // SAFETY: The caller documented a dying unpublished group. All teardown
    // helpers act on its owned storage in the original order.
    unsafe {
        let group = bindings::rust_helper_sched_psi_cgroup_psi(cgroup);
        bindings::rust_helper_sched_psi_cancel_avgs_work_sync(group);
        bindings::rust_helper_sched_psi_shutdown_rtpoll_timer(group);
        let pcpu = bindings::rust_helper_sched_psi_group_pcpu(group);
        bindings::rust_helper_sched_psi_free_group_pcpu(pcpu);
        if bindings::rust_helper_sched_psi_group_rtpoll_states(group) != 0 {
            bindings::rust_helper_sched_psi_warn_trigger_leak();
        }
        bindings::rust_helper_sched_psi_free_group(group);
    }
    complete(Entry::CgroupFree);
}

/// Moves a live task's PSI accounting to another CSS set.
///
/// # Safety
///
/// `task` must remain live under the caller's task reference and `to` must
/// remain live under the caller's CSS-set reference.
#[cfg(CONFIG_CGROUPS)]
#[export]
unsafe extern "C" fn cgroup_move_task(task: *mut Task, to: *mut bindings::css_set) {
    if !admit(Entry::CgroupMove) || !progress(Entry::CgroupMove) {
        return;
    }

    // SAFETY: The caller documented live task and CSS-set lifetime. The
    // retained task-rq lock serializes scheduling-state changes.
    unsafe {
        if !bindings::rust_helper_sched_psi_cgroups_enabled() {
            bindings::rust_helper_sched_psi_assign_task_cgroups(task, to);
            complete(Entry::CgroupMove);
            return;
        }

        let mut rf_storage = [0usize; RQ_FLAGS_STORAGE_WORDS];
        let rf = rf_storage.as_mut_ptr().cast::<RqFlags>();
        let rq = bindings::rust_helper_sched_psi_task_rq_lock(task, rf);
        let flags = bindings::rust_helper_sched_psi_task_psi_flags(task);
        if flags != 0 {
            psi_task_change_inner(task, flags, 0);
        }
        bindings::rust_helper_sched_psi_assign_task_cgroups(task, to);
        if flags != 0 {
            psi_task_change_inner(task, 0, flags);
        }
        bindings::rust_helper_sched_psi_task_rq_unlock(rq, task, rf);
    }
    complete(Entry::CgroupMove);
}

/// Rebuilds per-CPU PSI masks after a control group is re-enabled.
///
/// # Safety
///
/// `group` must remain live for the whole function and no caller may release
/// its per-CPU allocation concurrently.
#[cfg(CONFIG_CGROUPS)]
#[export]
unsafe extern "C" fn psi_cgroup_restart(group: *mut Group) {
    if !admit(Entry::CgroupRestart) || !progress(Entry::CgroupRestart) {
        return;
    }

    // SAFETY: The caller documented live group storage. Each possible CPU's
    // runqueue lock serializes the matching group change.
    unsafe {
        if !bindings::rust_helper_sched_psi_group_enabled(group) {
            complete(Entry::CgroupRestart);
            return;
        }

        let nr_cpus = bindings::rust_helper_sched_psi_nr_cpu_ids();
        for cpu in 0..nr_cpus {
            if !bindings::rust_helper_sched_psi_cpu_possible(cpu) {
                continue;
            }
            let mut rf_storage = [0usize; RQ_FLAGS_STORAGE_WORDS];
            let rf = rf_storage.as_mut_ptr().cast::<RqFlags>();
            let rq = bindings::rust_helper_sched_psi_cpu_rq_lock_irq(cpu, rf);
            bindings::rust_helper_sched_psi_write_begin(cpu);
            let now = bindings::rust_helper_sched_psi_cpu_clock(cpu);
            psi_group_change(group, cpu, 0, 0, now, true);
            bindings::rust_helper_sched_psi_write_end(cpu);
            bindings::rust_helper_sched_psi_rq_unlock_irq(rq, rf);
        }
    }
    complete(Entry::CgroupRestart);
}

/// Writes one PSI resource's averages and totals to a seq_file.
///
/// # Safety
///
/// `m` must point to a live seq_file and `group` to initialized live PSI
/// storage for the whole operation.
#[export]
unsafe extern "C" fn psi_show(m: *mut bindings::seq_file, group: *mut Group, res: u32) -> c_int {
    if !admit(Entry::Show) || !progress(Entry::Show) {
        return -EOPNOTSUPP;
    }
    // SAFETY: The retained checks only read initialized static keys. The
    // caller documented live seq-file and group storage, and the aggregator
    // mutex serializes the sampling read.
    unsafe {
        if bindings::rust_helper_sched_psi_disabled() {
            complete(Entry::Show);
            return -EOPNOTSUPP;
        }

        #[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
        if !bindings::rust_helper_sched_psi_irqtime_enabled() && res == RES_IRQ {
            complete(Entry::Show);
            return -EOPNOTSUPP;
        }

        bindings::rust_helper_sched_psi_lock_avgs(group);
        let now = bindings::rust_helper_sched_psi_sched_clock();
        collect_percpu_times(group, AVGS, None);
        let next = bindings::rust_helper_sched_psi_group_avg_next_update(group);
        if now >= next {
            let next_update = update_averages(group, now);
            bindings::rust_helper_sched_psi_set_group_avg_next_update(group, next_update);
        }
        bindings::rust_helper_sched_psi_unlock_avgs(group);

        #[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
        let only_full = res == RES_IRQ;
        #[cfg(not(CONFIG_IRQ_TIME_ACCOUNTING))]
        let only_full = false;
        let rows = if only_full { 1 } else { 2 };
        let system = bindings::rust_helper_sched_psi_system_group();
        for full in 0..rows {
            let mut avg = [0; 3];
            let mut total = 0u64;
            if !(group == system && res == RES_CPU && full != 0) {
                let index = (res as usize).wrapping_mul(2).wrapping_add(full);
                for (window, value) in avg.iter_mut().enumerate() {
                    *value = bindings::rust_helper_sched_psi_group_avg(
                        group,
                        index as u32,
                        window as u32,
                    );
                }
                total = bindings::rust_helper_sched_psi_group_total(group, AVGS, index as u32)
                    / NSEC_PER_USEC;
            }

            let name = if full != 0 || only_full {
                c"full".as_char_ptr()
            } else {
                c"some".as_char_ptr()
            };
            bindings::rust_helper_sched_psi_seq_show_line(m, name, avg.as_ptr(), total);
        }
    }
    complete(Entry::Show);
    0
}

/// Creates the RT polling kthread for a PSI group that requested it.
///
/// # Safety
///
/// `group` must remain live until the function returns and the caller must
/// hold no lock that the kthread creation path cannot wait behind.
#[export]
unsafe extern "C" fn psi_trigger_create_rtpoll_worker(group: *mut Group) -> c_int {
    if !admit(Entry::TriggerWorker) || !progress(Entry::TriggerWorker) {
        return 0;
    }

    // SAFETY: The caller documented a live group. The task returned by the
    // retained kthread primitive owns the callback until its final stop.
    unsafe {
        let task = bindings::rust_helper_sched_psi_kthread_create(
            Some(psi_rtpoll_worker),
            group.cast::<c_void>(),
        );
        if bindings::rust_helper_sched_psi_is_err(task.cast::<c_void>()) {
            let error = bindings::rust_helper_sched_psi_ptr_err(task.cast::<c_void>());
            complete(Entry::TriggerWorker);
            return error as c_int;
        }

        bindings::rust_helper_sched_psi_lock_rtpoll(group);
        let existing = bindings::rust_helper_sched_psi_rcu_access_rtpoll_task(group);
        if existing.is_null() {
            bindings::rust_helper_sched_psi_atomic_set_rtpoll_wakeup(group, 0);
            bindings::rust_helper_sched_psi_wake_up_process(task);
            bindings::rust_helper_sched_psi_rcu_assign_rtpoll_task(group, task);
            schedule_rtpoll_work(group, 1, true);
            bindings::rust_helper_sched_psi_unlock_rtpoll(group);
            complete(Entry::TriggerWorker);
            return 0;
        }
        bindings::rust_helper_sched_psi_unlock_rtpoll(group);
        bindings::rust_helper_sched_psi_kthread_stop(task);
    }
    complete(Entry::TriggerWorker);
    0
}

/// Parses, validates, allocates, and links one PSI trigger.
///
/// # Safety
///
/// `group` and `file` must remain live for the call. `buffer` must point to a
/// live nul-terminated string. `of` may be null or point to a live kernfs file.
/// `need_rtpoll_worker` must point to writable caller storage.
#[export]
unsafe extern "C" fn psi_trigger_create(
    group: *mut Group,
    buffer: *mut u8,
    res: u32,
    file: *mut bindings::file,
    of: *mut bindings::kernfs_open_file,
    need_rtpoll_worker: *mut bool,
) -> *mut Trigger {
    if !admit(Entry::TriggerCreate) || !progress(Entry::TriggerCreate) {
        // SAFETY: The early injected failure does not inspect caller storage.
        return unsafe { bindings::rust_helper_sched_psi_err_ptr(-ENOMEM).cast() };
    }

    // SAFETY: The caller documented the live input and output storage.
    unsafe {
        *need_rtpoll_worker = false;
        if bindings::rust_helper_sched_psi_disabled() {
            let trigger = bindings::rust_helper_sched_psi_err_ptr(-EOPNOTSUPP).cast::<Trigger>();
            complete(Entry::TriggerCreate);
            return trigger;
        }

        let privileged = bindings::rust_helper_sched_psi_file_sys_resource(file);
        let mut threshold_us = 0u32;
        let mut window_us = 0u32;
        let mut full = false;
        if bindings::rust_helper_sched_psi_parse_trigger(
            buffer,
            &mut threshold_us,
            &mut window_us,
            &mut full,
        ) == 0
        {
            let trigger = bindings::rust_helper_sched_psi_err_ptr(-EINVAL).cast::<Trigger>();
            complete(Entry::TriggerCreate);
            return trigger;
        }

        let (state, aggregator) = match trigger_plan(res, privileged, full, threshold_us, window_us)
        {
            Ok(plan) => plan,
            Err(error) => {
                let trigger = bindings::rust_helper_sched_psi_err_ptr(error).cast::<Trigger>();
                complete(Entry::TriggerCreate);
                return trigger;
            }
        };

        let trigger = create_trigger_inner(
            group,
            state,
            aggregator,
            threshold_us,
            window_us,
            of,
            need_rtpoll_worker,
        );
        complete(Entry::TriggerCreate);
        trigger
    }
}

/// Destroys one PSI trigger and stops its RT polling kthread when required.
///
/// # Safety
///
/// `trigger` may be null or point to a live trigger created by
/// `psi_trigger_create()` that is no longer published to new callers.
#[export]
unsafe extern "C" fn psi_trigger_destroy(trigger: *mut Trigger) {
    if !admit(Entry::TriggerDestroy) || !progress(Entry::TriggerDestroy) {
        return;
    }
    if trigger.is_null() {
        complete(Entry::TriggerDestroy);
        return;
    }

    // SAFETY: The caller documented exclusive trigger destruction. Its group
    // remains live until the function completes.
    unsafe {
        let group = bindings::rust_helper_sched_psi_trigger_group(trigger);
        let of = bindings::rust_helper_sched_psi_trigger_of(trigger);
        if of.is_null() {
            bindings::rust_helper_sched_psi_wake_event_wait(trigger);
        } else {
            bindings::rust_helper_sched_psi_notify_kernfs(of);
        }

        let aggregator = bindings::rust_helper_sched_psi_trigger_aggregator(trigger);
        let state = bindings::rust_helper_sched_psi_trigger_state(trigger);
        let mut task_to_destroy: *mut Task = ptr::null_mut();

        if aggregator == AVGS {
            bindings::rust_helper_sched_psi_lock_avgs(group);
            if bindings::rust_helper_sched_psi_trigger_linked(trigger) {
                bindings::rust_helper_sched_psi_list_del_trigger(trigger);
                let count = bindings::rust_helper_sched_psi_group_nr_triggers(group, AVGS, state);
                bindings::rust_helper_sched_psi_set_group_nr_triggers(
                    group,
                    AVGS,
                    state,
                    count - 1,
                );
            }
            bindings::rust_helper_sched_psi_unlock_avgs(group);
        } else {
            bindings::rust_helper_sched_psi_lock_rtpoll(group);
            if bindings::rust_helper_sched_psi_trigger_linked(trigger) {
                bindings::rust_helper_sched_psi_list_del_trigger(trigger);
                let count = bindings::rust_helper_sched_psi_group_nr_triggers(group, POLL, state);
                let count = count - 1;
                bindings::rust_helper_sched_psi_set_group_nr_triggers(group, POLL, state, count);
                let mut states = bindings::rust_helper_sched_psi_group_rtpoll_states(group);
                if count == 0 {
                    states &= !(1 << state);
                    bindings::rust_helper_sched_psi_set_group_rtpoll_states(group, states);
                }

                let period = bindings::rust_helper_sched_psi_group_rtpoll_min_period(group);
                let window = bindings::rust_helper_sched_psi_trigger_window(trigger);
                let trigger_period =
                    bindings::rust_helper_sched_psi_window_size(window) / UPDATES_PER_WINDOW;
                if period == trigger_period {
                    let head = bindings::rust_helper_sched_psi_trigger_list(group, POLL);
                    let mut next = bindings::rust_helper_sched_psi_list_first_trigger(head);
                    let mut minimum = u64::MAX;
                    while !next.is_null() {
                        let window = bindings::rust_helper_sched_psi_trigger_window(next);
                        let update = bindings::rust_helper_sched_psi_window_size(window)
                            / UPDATES_PER_WINDOW;
                        minimum = core::cmp::min(minimum, update);
                        next = bindings::rust_helper_sched_psi_list_next_trigger(next, head);
                    }
                    bindings::rust_helper_sched_psi_set_group_rtpoll_min_period(group, minimum);
                }

                if states == 0 {
                    bindings::rust_helper_sched_psi_set_group_rtpoll_until(group, 0);
                    task_to_destroy =
                        bindings::rust_helper_sched_psi_rcu_deref_rtpoll_task_locked(group);
                    bindings::rust_helper_sched_psi_rcu_assign_rtpoll_task(group, ptr::null_mut());
                    bindings::rust_helper_sched_psi_delete_rtpoll_timer(group);
                }
            }
            bindings::rust_helper_sched_psi_unlock_rtpoll(group);
        }

        bindings::rust_helper_sched_psi_synchronize_rcu();
        if !task_to_destroy.is_null() {
            bindings::rust_helper_sched_psi_kthread_stop(task_to_destroy);
            bindings::rust_helper_sched_psi_atomic_set_rtpoll_scheduled(group, 0);
        }
        bindings::rust_helper_sched_psi_free_trigger(trigger);
    }
    complete(Entry::TriggerDestroy);
}

/// Polls one PSI trigger and consumes a pending event notification.
///
/// # Safety
///
/// `trigger_ptr` must point to a live publishable trigger pointer, `file` to
/// a live file, and `wait` to a live poll table for the duration of the call.
#[export]
unsafe extern "C" fn psi_trigger_poll(
    trigger_ptr: *mut *mut c_void,
    file: *mut bindings::file,
    wait: *mut bindings::poll_table_struct,
) -> u32 {
    if !admit(Entry::TriggerPoll) || !progress(Entry::TriggerPoll) {
        return DEFAULT_POLLMASK;
    }
    // SAFETY: The helper only reads the initialized static key.
    if unsafe { bindings::rust_helper_sched_psi_disabled() } {
        complete(Entry::TriggerPoll);
        return DEFAULT_POLL_ERROR;
    }

    // SAFETY: The caller documented live polling storage. The acquire load
    // pairs with the retained seq-file publication operation.
    unsafe {
        let trigger = bindings::rust_helper_sched_psi_rcu_access_trigger(trigger_ptr);
        if trigger.is_null() {
            complete(Entry::TriggerPoll);
            return DEFAULT_POLL_ERROR;
        }

        let of = bindings::rust_helper_sched_psi_trigger_of(trigger);
        if of.is_null() {
            bindings::rust_helper_sched_psi_poll_event_wait(file, trigger, wait);
        } else {
            bindings::rust_helper_sched_psi_kernfs_poll(of, wait);
        }

        let mut ret = DEFAULT_POLLMASK;
        if bindings::rust_helper_sched_psi_cmpxchg_trigger_event(trigger, 1, 0) == 1 {
            ret |= EPOLLPRI;
        }
        complete(Entry::TriggerPoll);
        ret
    }
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Resets focused counters and injected failure state.
#[export]
extern "C" fn rust_sched_psi_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Selects unrestricted capture or isolated capture for the current test.
#[export]
extern "C" fn rust_sched_psi_test_scope(isolated: bool) {
    if isolated {
        CAPTURE_CALL.store(false, Ordering::Release);
        CAPTURE_TASK.store(failure_task_address(), Ordering::Relaxed);
        CAPTURE_ISOLATED.store(true, Ordering::Release);
    } else {
        CAPTURE_CALL.store(false, Ordering::Release);
        CAPTURE_ISOLATED.store(false, Ordering::Release);
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Opens or closes one explicit production-call observation window.
#[export]
extern "C" fn rust_sched_psi_test_capture(active: bool) {
    CAPTURE_CALL.store(active, Ordering::Release);
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure.
#[export]
extern "C" fn rust_sched_psi_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(failure_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_sched_psi_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_sched_psi_test_count(entry: u32, stage: u32) -> u32 {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or consumed count remains.
#[export]
extern "C" fn rust_sched_psi_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    CAPTURE_CALL.store(true, Ordering::Release);
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
    CAPTURE_CALL.store(false, Ordering::Release);
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms a failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. The focused
/// path returns before any argument is dereferenced when that failure is
/// consumed.
#[export]
unsafe extern "C" fn rust_sched_psi_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_CALL.store(true, Ordering::Release);
    // SAFETY: The caller arms an early failure before this call. Every path
    // below returns before reading or mutating its null arguments.
    unsafe {
        match entry {
            Entry::Init => psi_init(),
            Entry::TaskChange => psi_task_change(ptr::null_mut(), 0, 0),
            Entry::TaskSwitch => psi_task_switch(ptr::null_mut(), ptr::null_mut(), false),
            #[cfg(CONFIG_IRQ_TIME_ACCOUNTING)]
            Entry::AccountIrq => {
                psi_account_irqtime(ptr::null_mut(), ptr::null_mut(), ptr::null_mut())
            }
            #[cfg(not(CONFIG_IRQ_TIME_ACCOUNTING))]
            Entry::AccountIrq => {}
            Entry::MemstallEnter => psi_memstall_enter(ptr::null_mut()),
            Entry::MemstallLeave => psi_memstall_leave(ptr::null_mut()),
            #[cfg(CONFIG_CGROUPS)]
            Entry::CgroupAlloc => {
                let _ = psi_cgroup_alloc(ptr::null_mut());
            }
            #[cfg(not(CONFIG_CGROUPS))]
            Entry::CgroupAlloc => {}
            #[cfg(CONFIG_CGROUPS)]
            Entry::CgroupFree => psi_cgroup_free(ptr::null_mut()),
            #[cfg(not(CONFIG_CGROUPS))]
            Entry::CgroupFree => {}
            #[cfg(CONFIG_CGROUPS)]
            Entry::CgroupMove => cgroup_move_task(ptr::null_mut(), ptr::null_mut()),
            #[cfg(not(CONFIG_CGROUPS))]
            Entry::CgroupMove => {}
            #[cfg(CONFIG_CGROUPS)]
            Entry::CgroupRestart => psi_cgroup_restart(ptr::null_mut()),
            #[cfg(not(CONFIG_CGROUPS))]
            Entry::CgroupRestart => {}
            Entry::Show => {
                let _ = psi_show(ptr::null_mut(), ptr::null_mut(), 0);
            }
            Entry::TriggerWorker => {
                let _ = psi_trigger_create_rtpoll_worker(ptr::null_mut());
            }
            Entry::TriggerCreate => {
                let _ = psi_trigger_create(
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
            Entry::TriggerDestroy => psi_trigger_destroy(ptr::null_mut()),
            Entry::TriggerPoll => {
                let _ = psi_trigger_poll(ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            }
        }
    }
    CAPTURE_CALL.store(false, Ordering::Release);
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Exercises every direct-entry stage path with synthetic state.
#[export]
extern "C" fn rust_sched_psi_test_observe_all() {
    for entry in [
        Entry::Init,
        Entry::TaskChange,
        Entry::TaskSwitch,
        Entry::AccountIrq,
        Entry::MemstallEnter,
        Entry::MemstallLeave,
        Entry::CgroupAlloc,
        Entry::CgroupFree,
        Entry::CgroupMove,
        Entry::CgroupRestart,
        Entry::Show,
        Entry::TriggerWorker,
        Entry::TriggerCreate,
        Entry::TriggerDestroy,
        Entry::TriggerPoll,
    ] {
        observe_synthetic(entry);
    }
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Classifies explicit PSI task counts and an encoded current mask.
#[export]
extern "C" fn rust_sched_psi_test_states(
    iowait: u32,
    memstall: u32,
    running: u32,
    memstall_running: u32,
    state_mask: u32,
) -> u32 {
    let tasks = [iowait, memstall, running, memstall_running];
    test_states(&tasks, state_mask)
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Applies one explicit PSI growth-window transition.
///
/// # Safety
///
/// `window` must point to writable `psi_window` storage for this call.
#[export]
unsafe extern "C" fn rust_sched_psi_test_window_update(
    window: *mut Window,
    now: u64,
    value: u64,
) -> u64 {
    // SAFETY: The caller supplies writable live window storage.
    unsafe { update_window(window, now, value) }
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Applies one explicit running-average update.
///
/// # Safety
///
/// `avg` must point to a writable three-element `unsigned long` array.
#[export]
unsafe extern "C" fn rust_sched_psi_test_calc_avgs(
    avg: *mut c_ulong,
    missed_periods: c_int,
    time: u64,
    period: u64,
) {
    if avg.is_null() {
        return;
    }

    // SAFETY: The caller supplies the three-element array required by the PSI
    // average calculation.
    unsafe {
        calc_avgs(
            &mut *(avg.cast::<[c_ulong; 3]>()),
            missed_periods,
            time,
            period,
        )
    };
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Computes one explicit delayed-average update plan.
///
/// # Safety
///
/// `plan` must point to writable plan-output storage.
#[export]
unsafe extern "C" fn rust_sched_psi_test_average_plan(
    now: u64,
    last_update: u64,
    next_update: u64,
    psi_period: u64,
    plan: *mut bindings::rust_sched_psi_test_average_plan,
) {
    if plan.is_null() {
        return;
    }

    let (next, period, missed) = average_plan(now, last_update, next_update, psi_period);
    // SAFETY: The caller supplies writable live plan-output storage.
    unsafe {
        (*plan).next_update = next;
        (*plan).period = period;
        (*plan).missed_periods = missed;
    }
}

#[cfg(CONFIG_SCHED_PSI_STATE_KUNIT_TEST)]
/// Validates one explicit trigger-admission plan.
///
/// # Safety
///
/// Non-null output pointers must point to writable enum storage.
#[export]
unsafe extern "C" fn rust_sched_psi_test_trigger_plan(
    res: bindings::psi_res,
    privileged: bool,
    full: bool,
    threshold_us: u32,
    window_us: u32,
    state: *mut bindings::psi_states,
    aggregator: *mut bindings::psi_aggregators,
) -> c_int {
    match trigger_plan(res, privileged, full, threshold_us, window_us) {
        Ok((planned_state, planned_aggregator)) => {
            // SAFETY: Non-null output pointers point to writable enum storage
            // supplied by the focused caller.
            unsafe {
                if !state.is_null() {
                    *state = planned_state;
                }
                if !aggregator.is_null() {
                    *aggregator = planned_aggregator;
                }
            }
            0
        }
        Err(error) => error,
    }
}
