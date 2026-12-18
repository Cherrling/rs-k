// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler per-entity load-tracking state.
//!
//! Rust directly defines PELT decay, period accumulation, entity and
//! fair-runqueue updates, real-time, deadline, hardware-pressure, IRQ, and
//! aggregate load updates, plus initial entity load and utilization state.
//! C retains the scheduler layouts, architecture scaling, runqueue clocks,
//! scheduler features, trace callbacks, runqueue-lock assertions, and the
//! complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_ulong};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type CfsRq = bindings::cfs_rq;
type Rq = bindings::rq;
type SchedAvg = bindings::sched_avg;
type SchedEntity = bindings::sched_entity;
type TaskStruct = bindings::task_struct;

const LOAD_AVG_PERIOD: u64 = bindings::RUST_SCHED_PELT_LOAD_AVG_PERIOD as u64;
const LOAD_AVG_MAX: u64 = bindings::RUST_SCHED_PELT_LOAD_AVG_MAX as u64;
const MIN_DIVIDER: u32 = bindings::RUST_SCHED_PELT_MIN_DIVIDER;
const CAPACITY_SHIFT: u32 = bindings::SCHED_CAPACITY_SHIFT;
const UTIL_AVG_UNCHANGED: u32 = bindings::UTIL_AVG_UNCHANGED;

const RUNNABLE_AVG_YN_INV: [u32; 32] = [
    0xffffffff, 0xfa83b2da, 0xf5257d14, 0xefe4b99a, 0xeac0c6e6, 0xe5b906e6, 0xe0ccdeeb, 0xdbfbb796,
    0xd744fcc9, 0xd2a81d91, 0xce248c14, 0xc9b9bd85, 0xc5672a10, 0xc12c4cc9, 0xbd08a39e, 0xb8fbaf46,
    0xb504f333, 0xb123f581, 0xad583ee9, 0xa9a15ab4, 0xa5fed6a9, 0xa2704302, 0x9ef5325f, 0x9b8d39b9,
    0x9837f050, 0x94f4efa8, 0x91c3d373, 0x8ea4398a, 0x8b95c1e3, 0x88980e80, 0x85aac367, 0x82cd8698,
];

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Blocked = 1,
    Entity = 2,
    Cfs = 3,
    Rt = 4,
    Dl = 5,
    #[cfg(any(CONFIG_SCHED_HW_PRESSURE, CONFIG_SCHED_PELT_STATE_KUNIT_TEST))]
    Hw = 6,
    #[cfg(any(CONFIG_HAVE_SCHED_AVG_IRQ, CONFIG_SCHED_PELT_STATE_KUNIT_TEST))]
    Irq = 7,
    Other = 8,
    Init = 9,
    PostInit = 10,
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 10;
#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SCHED_PELT_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SCHED_PELT_STATE_KUNIT_TEST))]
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

impl Entry {
    #[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
    fn from_u32(value: u32) -> Option<Self> {
        match value {
            x if x == Entry::Blocked as u32 => Some(Entry::Blocked),
            x if x == Entry::Entity as u32 => Some(Entry::Entity),
            x if x == Entry::Cfs as u32 => Some(Entry::Cfs),
            x if x == Entry::Rt as u32 => Some(Entry::Rt),
            x if x == Entry::Dl as u32 => Some(Entry::Dl),
            x if x == Entry::Hw as u32 => Some(Entry::Hw),
            x if x == Entry::Irq as u32 => Some(Entry::Irq),
            x if x == Entry::Other as u32 => Some(Entry::Other),
            x if x == Entry::Init as u32 => Some(Entry::Init),
            x if x == Entry::PostInit as u32 => Some(Entry::PostInit),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct AvgState {
    last_update_time: u64,
    load_sum: u64,
    runnable_sum: u64,
    util_sum: u32,
    period_contrib: u32,
    load_avg: c_ulong,
    runnable_avg: c_ulong,
    util_avg: c_ulong,
}

impl AvgState {
    /// Reads the retained scheduler-average state.
    ///
    /// # Safety
    ///
    /// `avg` must point to live initialized scheduler-average storage.
    unsafe fn read(avg: *const SchedAvg) -> Self {
        // SAFETY: The caller supplies live scheduler-average storage.
        unsafe {
            Self {
                last_update_time: core::ptr::read(addr_of!((*avg).last_update_time)),
                load_sum: core::ptr::read(addr_of!((*avg).load_sum)),
                runnable_sum: core::ptr::read(addr_of!((*avg).runnable_sum)),
                util_sum: core::ptr::read(addr_of!((*avg).util_sum)),
                period_contrib: core::ptr::read(addr_of!((*avg).period_contrib)),
                load_avg: core::ptr::read(addr_of!((*avg).load_avg)),
                runnable_avg: core::ptr::read(addr_of!((*avg).runnable_avg)),
                util_avg: read_volatile(addr_of!((*avg).util_avg)),
            }
        }
    }

    /// Commits updated scheduler-average state.
    ///
    /// # Safety
    ///
    /// `avg` must point to live scheduler-average storage owned by the caller
    /// under its retained lock or initialization lifetime.
    unsafe fn commit(self, avg: *mut SchedAvg) {
        // SAFETY: The caller owns the live scheduler-average storage and its
        // retained lock or initialization lifetime.
        unsafe {
            core::ptr::write(addr_of_mut!((*avg).last_update_time), self.last_update_time);
            core::ptr::write(addr_of_mut!((*avg).load_sum), self.load_sum);
            core::ptr::write(addr_of_mut!((*avg).runnable_sum), self.runnable_sum);
            core::ptr::write(addr_of_mut!((*avg).util_sum), self.util_sum);
            core::ptr::write(addr_of_mut!((*avg).period_contrib), self.period_contrib);
            core::ptr::write(addr_of_mut!((*avg).load_avg), self.load_avg);
            core::ptr::write(addr_of_mut!((*avg).runnable_avg), self.runnable_avg);
            write_volatile(addr_of_mut!((*avg).util_avg), self.util_avg);
        }
    }
}

#[derive(Clone, Copy)]
struct UpdatePlan {
    entry: Entry,
    state: AvgState,
    result: u32,
}

#[derive(Clone, Copy)]
struct UpdateInput {
    now: u64,
    load: u64,
    runnable: u64,
    running: u64,
    update_avg: bool,
    weight: c_ulong,
}

fn decay_load(mut value: u64, periods: u64) -> u64 {
    if periods > LOAD_AVG_PERIOD * 63 {
        return 0;
    }

    let mut local_n = periods;
    if local_n >= LOAD_AVG_PERIOD {
        value >>= local_n / LOAD_AVG_PERIOD;
        local_n %= LOAD_AVG_PERIOD;
    }

    let coefficient = u128::from(RUNNABLE_AVG_YN_INV[local_n as usize]);
    ((u128::from(value) * coefficient) >> 32) as u64
}

fn accumulate_pelt_segments(periods: u64, d1: u32, d3: u32) -> u32 {
    let c1 = decay_load(u64::from(d1), periods) as u32;
    let c2 = LOAD_AVG_MAX
        .wrapping_sub(decay_load(LOAD_AVG_MAX, periods))
        .wrapping_sub(1024) as u32;

    c1.wrapping_add(c2).wrapping_add(d3)
}

fn accumulate_sum(
    delta_units: u64,
    state: &mut AvgState,
    load: u64,
    runnable: u64,
    running: u64,
) -> u64 {
    let mut contrib = delta_units as u32;
    let mut delta = delta_units.wrapping_add(u64::from(state.period_contrib));
    let periods = delta / 1024;

    if periods != 0 {
        state.load_sum = decay_load(state.load_sum, periods);
        state.runnable_sum = decay_load(state.runnable_sum, periods);
        state.util_sum = decay_load(u64::from(state.util_sum), periods) as u32;

        delta %= 1024;
        if load != 0 {
            contrib = accumulate_pelt_segments(periods, 1024 - state.period_contrib, delta as u32);
        }
    }
    state.period_contrib = delta as u32;

    if load != 0 {
        state.load_sum = state
            .load_sum
            .wrapping_add(load.wrapping_mul(u64::from(contrib)));
    }
    if runnable != 0 {
        state.runnable_sum = state.runnable_sum.wrapping_add(
            runnable
                .wrapping_mul(u64::from(contrib))
                .wrapping_shl(CAPACITY_SHIFT),
        );
    }
    if running != 0 {
        state.util_sum = state
            .util_sum
            .wrapping_add(contrib.wrapping_shl(CAPACITY_SHIFT));
    }

    periods
}

fn update_load_sum(
    now: u64,
    state: &mut AvgState,
    load: u64,
    mut runnable: u64,
    mut running: u64,
) -> bool {
    let delta = now.wrapping_sub(state.last_update_time);
    if (delta as i64) < 0 {
        state.last_update_time = now;
        return false;
    }

    let units = delta >> 10;
    if units == 0 {
        return false;
    }
    state.last_update_time = state.last_update_time.wrapping_add(units.wrapping_shl(10));

    if load == 0 {
        runnable = 0;
        running = 0;
    }

    accumulate_sum(units, state, load, runnable, running) != 0
}

fn update_load_avg(state: &mut AvgState, load: c_ulong) {
    let divider = u64::from(MIN_DIVIDER.wrapping_add(state.period_contrib));
    state.load_avg = ((load as u64).wrapping_mul(state.load_sum) / divider) as c_ulong;
    state.runnable_avg = (state.runnable_sum / divider) as c_ulong;
    state.util_avg = (u64::from(state.util_sum) / divider) as c_ulong;
}

fn plan_update_state(entry: Entry, mut state: AvgState, input: UpdateInput) -> Option<UpdatePlan> {
    if !admit(entry) {
        return None;
    }

    let crossed = update_load_sum(
        input.now,
        &mut state,
        input.load,
        input.runnable,
        input.running,
    );
    if crossed && input.update_avg {
        update_load_avg(&mut state, input.weight);
    }
    if !progress(entry) {
        return None;
    }

    Some(UpdatePlan {
        entry,
        state,
        result: u32::from(crossed && input.update_avg),
    })
}

fn plan_update(
    entry: Entry,
    avg: *mut SchedAvg,
    now: u64,
    load: u64,
    runnable: u64,
    running: u64,
    weight: c_ulong,
) -> Option<UpdatePlan> {
    // SAFETY: The caller supplies live scheduler-average storage.
    let state = unsafe { AvgState::read(avg) };
    plan_update_state(
        entry,
        state,
        UpdateInput {
            now,
            load,
            runnable,
            running,
            update_avg: true,
            weight,
        },
    )
}

fn commit_plan(plan: UpdatePlan, avg: *mut SchedAvg) {
    // SAFETY: The plan was computed from this live scheduler-average storage,
    // and the caller still owns its retained lock or initialization lifetime.
    unsafe { plan.state.commit(avg) };
}

fn plan_irq_update(
    entry: Entry,
    avg: *mut SchedAvg,
    clock: u64,
    running: u64,
) -> Option<UpdatePlan> {
    if !admit(entry) {
        return None;
    }

    // SAFETY: The caller supplies a live runqueue IRQ average.
    let mut state = unsafe { AvgState::read(avg) };
    let first = u32::from(update_load_sum(
        clock.wrapping_sub(running),
        &mut state,
        0,
        0,
        0,
    ));
    let second = u32::from(update_load_sum(clock, &mut state, 1, 1, 1));
    let result = first + second;
    if result != 0 {
        update_load_avg(&mut state, 1);
    }
    if !progress(entry) {
        return None;
    }

    Some(UpdatePlan {
        entry,
        state,
        result,
    })
}

/// Updates fair-entity utilization-estimation state.
///
/// # Safety
///
/// `avg` must remain live under the retained entity lock or lifetime.
unsafe fn cfs_se_util_change(avg: *mut SchedAvg) {
    // SAFETY: The helper reads the retained static scheduler feature state.
    if !unsafe { bindings::rust_helper_sched_pelt_util_est_enabled() } {
        return;
    }

    // SAFETY: The caller owns the live scheduler-average storage.
    let enqueued = unsafe { read_volatile(addr_of!((*avg).util_est)) };
    if enqueued & UTIL_AVG_UNCHANGED == 0 {
        return;
    }

    // SAFETY: The retained lock or caller lifetime owns the util-estimate
    // storage, and this store preserves the C WRITE_ONCE publication.
    unsafe {
        write_volatile(
            addr_of_mut!((*avg).util_est),
            enqueued & !UTIL_AVG_UNCHANGED,
        );
    }
}

fn finish_update(plan: UpdatePlan, avg: *mut SchedAvg, trace: impl FnOnce()) -> u32 {
    commit_plan(plan, avg);
    if plan.result != 0 {
        trace();
    }
    complete(plan.entry);
    plan.result
}

/// Updates a blocked fair entity's load average.
///
/// # Safety
///
/// `se` must remain live while its retained scheduler state is updated.
#[export]
unsafe extern "C" fn __update_load_avg_blocked_se(now: u64, se: *mut SchedEntity) -> c_int {
    // SAFETY: The caller supplies a live scheduler entity.
    let avg = unsafe { addr_of_mut!((*se).avg) };
    // SAFETY: The retained entity weight helper reads the entity layout only.
    let weight = unsafe { bindings::rust_helper_sched_pelt_se_weight(se) };
    let Some(plan) = plan_update(Entry::Blocked, avg, now, 0, 0, 0, weight) else {
        return 0;
    };

    finish_update(plan, avg, || {
        // SAFETY: The entity and its retained scheduler state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_se(se) };
    }) as c_int
}

/// Updates a fair entity's load average.
///
/// # Safety
///
/// `cfs_rq` and `se` must remain live under their scheduler lock or
/// initialization lifetime.
#[export]
unsafe extern "C" fn __update_load_avg_se(
    now: u64,
    cfs_rq: *mut CfsRq,
    se: *mut SchedEntity,
) -> c_int {
    // SAFETY: The caller supplies a live scheduler entity.
    let avg = unsafe { addr_of_mut!((*se).avg) };
    // SAFETY: The entity remains live under the retained scheduler lock.
    let load = u64::from(unsafe { (*se).on_rq } != 0);
    // SAFETY: The retained helper reads one runnable-weight storage field.
    let runnable = unsafe { bindings::rust_helper_sched_pelt_se_runnable(se) } as u64;
    // SAFETY: The retained helper compares the current-entity pointer.
    let running = u64::from(unsafe { bindings::rust_helper_sched_pelt_se_running(cfs_rq, se) });
    // SAFETY: The retained helper reads one entity weight field.
    let weight = unsafe { bindings::rust_helper_sched_pelt_se_weight(se) };
    let Some(plan) = plan_update(Entry::Entity, avg, now, load, runnable, running, weight) else {
        return 0;
    };

    finish_update(plan, avg, || {
        // SAFETY: This update owns the live utilization-average storage.
        unsafe { cfs_se_util_change(avg) };
        // SAFETY: The entity and its retained scheduler state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_se(se) };
    }) as c_int
}

/// Updates a fair runqueue's load average.
///
/// # Safety
///
/// `cfs_rq` must remain live under its retained scheduler lock or
/// initialization lifetime.
#[export]
unsafe extern "C" fn __update_load_avg_cfs_rq(now: u64, cfs_rq: *mut CfsRq) -> c_int {
    // SAFETY: The caller supplies a live fair runqueue.
    let avg = unsafe { bindings::rust_helper_sched_pelt_cfs_avg(cfs_rq) };
    // SAFETY: The retained helper reads one fair-runqueue weight field.
    let load = unsafe { bindings::rust_helper_sched_pelt_cfs_load_weight(cfs_rq) } as u64;
    // SAFETY: The retained helper reads one fair-runqueue count field.
    let runnable = unsafe { bindings::rust_helper_sched_pelt_cfs_h_nr_runnable(cfs_rq) } as u64;
    // SAFETY: The retained helper checks the current-entity storage field.
    let running = u64::from(unsafe { bindings::rust_helper_sched_pelt_cfs_running(cfs_rq) });
    let Some(plan) = plan_update(Entry::Cfs, avg, now, load, runnable, running, 1) else {
        return 0;
    };

    finish_update(plan, avg, || {
        // SAFETY: The fair runqueue and its retained state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_cfs(cfs_rq) };
    }) as c_int
}

/// Updates a real-time runqueue's load average.
///
/// # Safety
///
/// `rq` must remain live under the retained runqueue lock or scheduler
/// initialization lifetime.
#[export]
unsafe extern "C" fn update_rt_rq_load_avg(now: u64, rq: *mut Rq, running: c_int) -> c_int {
    // SAFETY: The caller supplies a live runqueue.
    let avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_rt(rq) };
    let load = i64::from(running) as u64;
    let Some(plan) = plan_update(Entry::Rt, avg, now, load, load, load, 1) else {
        return 0;
    };

    finish_update(plan, avg, || {
        // SAFETY: The runqueue and its retained state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_rt(rq) };
    }) as c_int
}

/// Updates a deadline runqueue's load average.
///
/// # Safety
///
/// `rq` must remain live under the retained runqueue lock or scheduler
/// initialization lifetime.
#[export]
unsafe extern "C" fn update_dl_rq_load_avg(now: u64, rq: *mut Rq, running: c_int) -> c_int {
    // SAFETY: The caller supplies a live runqueue.
    let avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_dl(rq) };
    let load = i64::from(running) as u64;
    let Some(plan) = plan_update(Entry::Dl, avg, now, load, load, load, 1) else {
        return 0;
    };

    finish_update(plan, avg, || {
        // SAFETY: The runqueue and its retained state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_dl(rq) };
    }) as c_int
}

#[cfg(CONFIG_SCHED_HW_PRESSURE)]
/// Updates a runqueue's hardware-pressure load average.
///
/// # Safety
///
/// `rq` must remain live under the retained runqueue lock.
#[export]
unsafe extern "C" fn update_hw_load_avg(now: u64, rq: *mut Rq, capacity: u64) -> c_int {
    // SAFETY: The caller supplies a live runqueue.
    let avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_hw(rq) };
    let Some(plan) = plan_update(Entry::Hw, avg, now, capacity, capacity, capacity, 1) else {
        return 0;
    };

    finish_update(plan, avg, || {
        // SAFETY: The runqueue and its retained state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_hw(rq) };
    }) as c_int
}

#[cfg(CONFIG_HAVE_SCHED_AVG_IRQ)]
/// Updates a runqueue's IRQ load average.
///
/// # Safety
///
/// `rq` must remain live under the retained runqueue lock.
#[export]
unsafe extern "C" fn update_irq_load_avg(rq: *mut Rq, running: u64) -> c_int {
    // SAFETY: The caller supplies a live runqueue and retained clock state.
    let clock = unsafe { bindings::rust_helper_sched_pelt_rq_clock(rq) };
    // SAFETY: The retained helper applies architecture frequency and capacity
    // scaling to this IRQ interval.
    let running = unsafe { bindings::rust_helper_sched_pelt_rq_irq_time(rq, running) };
    // SAFETY: The caller supplies a live runqueue IRQ average.
    let avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_irq(rq) };
    let Some(plan) = plan_irq_update(Entry::Irq, avg, clock, running) else {
        return 0;
    };

    finish_update(plan, avg, || {
        // SAFETY: The runqueue and its retained state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_irq(rq) };
    }) as c_int
}

/// Updates real-time, deadline, hardware-pressure, and IRQ load averages.
///
/// # Safety
///
/// `rq` must remain live and the caller must hold its retained runqueue lock.
#[export]
unsafe extern "C" fn update_other_load_avgs(rq: *mut Rq) -> bool {
    if !admit(Entry::Other) {
        return false;
    }

    // SAFETY: The caller holds the live runqueue and its clock is current.
    let now = unsafe { bindings::rust_helper_sched_pelt_rq_clock_pelt(rq) };
    // SAFETY: The retained helpers read current-class and runqueue storage.
    let runs_rt = unsafe { bindings::rust_helper_sched_pelt_rq_runs_rt(rq) };
    // SAFETY: The retained helper reads the current deadline-runqueue state.
    let runs_dl = unsafe { bindings::rust_helper_sched_pelt_rq_runs_dl(rq) };
    // SAFETY: The retained helper reads hardware-pressure runqueue state.
    let hw_pressure = unsafe { bindings::rust_helper_sched_pelt_rq_hw_pressure(rq) };
    #[cfg(not(CONFIG_SCHED_HW_PRESSURE))]
    let _ = hw_pressure;
    // SAFETY: The retained helper applies the original lock assertion.
    unsafe { bindings::rust_helper_sched_pelt_assert_rq_held(rq) };

    // SAFETY: The caller supplies a live runqueue.
    let rt_avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_rt(rq) };
    let rt_running = u64::from(runs_rt);
    let Some(rt_plan) = plan_update(
        Entry::Rt,
        rt_avg,
        now,
        rt_running,
        rt_running,
        rt_running,
        1,
    ) else {
        rollback(Entry::Other);
        return false;
    };

    // SAFETY: The caller supplies a live runqueue.
    let dl_avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_dl(rq) };
    let dl_running = u64::from(runs_dl);
    let Some(dl_plan) = plan_update(
        Entry::Dl,
        dl_avg,
        now,
        dl_running,
        dl_running,
        dl_running,
        1,
    ) else {
        rollback(Entry::Other);
        return false;
    };

    #[cfg(CONFIG_SCHED_HW_PRESSURE)]
    // SAFETY: The retained helper reads the current runqueue task clock.
    let clock_task = unsafe { bindings::rust_helper_sched_pelt_rq_clock_task(rq) };
    #[cfg(CONFIG_SCHED_HW_PRESSURE)]
    // SAFETY: The caller supplies a live runqueue.
    let hw_avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_hw(rq) };
    #[cfg(CONFIG_SCHED_HW_PRESSURE)]
    let hw_plan = if let Some(plan) = plan_update(
        Entry::Hw,
        hw_avg,
        clock_task,
        hw_pressure,
        hw_pressure,
        hw_pressure,
        1,
    ) {
        Some(plan)
    } else {
        rollback(Entry::Other);
        return false;
    };

    #[cfg(CONFIG_HAVE_SCHED_AVG_IRQ)]
    // SAFETY: The retained helper reads the current runqueue clock.
    let rq_clock = unsafe { bindings::rust_helper_sched_pelt_rq_clock(rq) };
    #[cfg(CONFIG_HAVE_SCHED_AVG_IRQ)]
    // SAFETY: The caller supplies a live runqueue.
    let irq_avg = unsafe { bindings::rust_helper_sched_pelt_rq_avg_irq(rq) };
    #[cfg(CONFIG_HAVE_SCHED_AVG_IRQ)]
    let irq_plan = if let Some(plan) = plan_irq_update(Entry::Irq, irq_avg, rq_clock, 0) {
        Some(plan)
    } else {
        rollback(Entry::Other);
        return false;
    };

    commit_plan(rt_plan, rt_avg);
    if rt_plan.result != 0 {
        // SAFETY: The runqueue and its retained state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_rt(rq) };
    }
    complete(rt_plan.entry);

    commit_plan(dl_plan, dl_avg);
    if dl_plan.result != 0 {
        // SAFETY: The runqueue and its retained state remain live.
        unsafe { bindings::rust_helper_sched_pelt_trace_dl(rq) };
    }
    complete(dl_plan.entry);

    let mut updated = rt_plan.result | dl_plan.result;

    #[cfg(CONFIG_SCHED_HW_PRESSURE)]
    {
        let hw_plan = hw_plan.unwrap();
        commit_plan(hw_plan, hw_avg);
        if hw_plan.result != 0 {
            // SAFETY: The runqueue and its retained state remain live.
            unsafe { bindings::rust_helper_sched_pelt_trace_hw(rq) };
        }
        complete(hw_plan.entry);
        updated |= hw_plan.result;
    }

    #[cfg(CONFIG_HAVE_SCHED_AVG_IRQ)]
    {
        let irq_plan = irq_plan.unwrap();
        commit_plan(irq_plan, irq_avg);
        if irq_plan.result != 0 {
            // SAFETY: The runqueue and its retained state remain live.
            unsafe { bindings::rust_helper_sched_pelt_trace_irq(rq) };
        }
        complete(irq_plan.entry);
        updated |= irq_plan.result;
    }

    complete(Entry::Other);
    updated != 0
}

/// Initializes a new scheduler entity's runnable load average.
///
/// # Safety
///
/// `se` must be a live, exclusively initialized scheduler entity.
#[export]
unsafe extern "C" fn init_entity_runnable_average(se: *mut SchedEntity) {
    if !admit(Entry::Init) {
        return;
    }

    // SAFETY: The retained helper reads the entity identity projection.
    let is_task = unsafe { bindings::rust_helper_sched_pelt_entity_is_task(se) };
    let initial_load = if is_task {
        // SAFETY: The entity remains live and its load weight is initialized.
        unsafe { bindings::rust_helper_sched_pelt_scale_load_down((*se).load.weight) }
    } else {
        0
    };
    if !progress(Entry::Init) {
        return;
    }

    // SAFETY: The caller gives exclusive ownership of this entity during
    // initialization. The complete generated average layout is replaced.
    unsafe {
        let avg = addr_of_mut!((*se).avg);
        core::ptr::write(avg, SchedAvg::default());
        if is_task {
            core::ptr::write(addr_of_mut!((*avg).load_avg), initial_load);
        }
    }
    complete(Entry::Init);
}

struct PostInitPlan {
    last_update_time: Option<u64>,
    util_avg: Option<c_ulong>,
    runnable_avg: Option<c_ulong>,
}

fn post_init_plan(
    fair: bool,
    cfs_util_avg: c_ulong,
    cfs_load_avg: c_ulong,
    weight: c_ulong,
    cpu_scale: c_long,
    cfs_clock: u64,
) -> Option<PostInitPlan> {
    if !admit(Entry::PostInit) {
        return None;
    }

    let mut plan = PostInitPlan {
        last_update_time: None,
        util_avg: None,
        runnable_avg: None,
    };
    if !fair {
        plan.last_update_time = Some(cfs_clock);
    } else {
        let cap = ((cpu_scale as i64) - (cfs_util_avg as i64)) / 2;
        if cap > 0 {
            let util_avg = if cfs_util_avg != 0 {
                let estimate = cfs_util_avg.wrapping_mul(weight) / cfs_load_avg.wrapping_add(1);
                core::cmp::min(estimate, cap as c_ulong)
            } else {
                cap as c_ulong
            };

            plan.util_avg = Some(util_avg);
            plan.runnable_avg = Some(util_avg);
        }
    }

    progress(Entry::PostInit).then_some(plan)
}

/// Propagates a newly initialized task's utilization estimate.
///
/// # Safety
///
/// `p` must remain live during task initialization and its fair-runqueue
/// relation must be initialized.
#[export]
unsafe extern "C" fn post_init_entity_util_avg(p: *mut TaskStruct) {
    // SAFETY: The retained helper projects the live task's embedded entity.
    let se = unsafe { bindings::rust_helper_sched_pelt_task_se(p) };
    // SAFETY: The retained helper reads the task's initialized fair-runqueue
    // relation.
    let cfs_rq = unsafe { bindings::rust_helper_sched_pelt_task_cfs_rq(p) };
    // SAFETY: The retained helper reads the task's scheduler class.
    let fair = unsafe { bindings::rust_helper_sched_pelt_task_is_fair(p) };
    // SAFETY: The retained helper returns live fair-runqueue average storage.
    let cfs_avg = unsafe { bindings::rust_helper_sched_pelt_cfs_avg(cfs_rq) };
    // SAFETY: The fair-runqueue average is initialized under task lifetime.
    let cfs_util_avg = unsafe { read_volatile(addr_of!((*cfs_avg).util_avg)) };
    // SAFETY: The retained lock or task initialization lifetime owns this
    // average field.
    let cfs_load_avg = unsafe { core::ptr::read(addr_of!((*cfs_avg).load_avg)) };
    // SAFETY: The retained helper reads the task entity's scaled weight.
    let weight = unsafe { bindings::rust_helper_sched_pelt_se_weight(se) };
    // SAFETY: The retained helper applies the architecture capacity primitive.
    let cpu_scale = unsafe { bindings::rust_helper_sched_pelt_cfs_cpu_capacity(cfs_rq) };
    // SAFETY: The retained helper reads the fair-runqueue PELT clock.
    let cfs_clock = unsafe { bindings::rust_helper_sched_pelt_cfs_clock(cfs_rq) };

    let Some(plan) = post_init_plan(
        fair,
        cfs_util_avg,
        cfs_load_avg,
        weight,
        cpu_scale,
        cfs_clock,
    ) else {
        return;
    };
    // SAFETY: The caller owns this task's initialization lifetime.
    let avg = unsafe { addr_of_mut!((*se).avg) };
    if let Some(last_update_time) = plan.last_update_time {
        // SAFETY: This task's initialization lifetime owns the average.
        unsafe { core::ptr::write(addr_of_mut!((*avg).last_update_time), last_update_time) };
    }
    if let Some(util_avg) = plan.util_avg {
        // SAFETY: This task's initialization lifetime owns the average.
        unsafe { core::ptr::write(addr_of_mut!((*avg).util_avg), util_avg) };
    }
    if let Some(runnable_avg) = plan.runnable_avg {
        // SAFETY: This task's initialization lifetime owns the average.
        unsafe { core::ptr::write(addr_of_mut!((*avg).runnable_avg), runnable_avg) };
    }
    complete(Entry::PostInit);
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
impl AvgState {
    fn from_test(state: &bindings::rust_sched_pelt_test_state) -> Self {
        Self {
            last_update_time: state.last_update_time,
            load_sum: state.load_sum,
            runnable_sum: state.runnable_sum,
            util_sum: state.util_sum,
            period_contrib: state.period_contrib,
            load_avg: state.load_avg,
            runnable_avg: state.runnable_avg,
            util_avg: state.util_avg,
        }
    }

    fn write_test(self, state: &mut bindings::rust_sched_pelt_test_state) {
        state.last_update_time = self.last_update_time;
        state.load_sum = self.load_sum;
        state.runnable_sum = self.runnable_sum;
        state.util_sum = self.util_sum;
        state.period_contrib = self.period_contrib;
        state.load_avg = self.load_avg;
        state.runnable_avg = self.runnable_avg;
        state.util_avg = self.util_avg;
    }
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Returns one generated PELT decay coefficient.
#[export]
extern "C" fn rust_sched_pelt_state_test_decay(value: u64, periods: u64) -> u64 {
    decay_load(value, periods)
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Exercises one PELT update entry against synthetic average state.
///
/// # Safety
///
/// `state` must point to writable test storage for the duration of the call.
#[export]
unsafe extern "C" fn rust_sched_pelt_state_test_update(
    state: *mut bindings::rust_sched_pelt_test_state,
    now: u64,
    load: c_ulong,
    runnable: c_ulong,
    running: c_int,
    update_avg: bool,
    weight: c_ulong,
    entry: u32,
) -> u32 {
    let Some(entry) = Entry::from_u32(entry) else {
        return 0;
    };
    // SAFETY: The caller supplies a writable synthetic state allocation.
    let before = unsafe { AvgState::from_test(&*state) };
    let Some(plan) = plan_update_state(
        entry,
        before,
        UpdateInput {
            now,
            load: load as u64,
            runnable: runnable as u64,
            running: i64::from(running) as u64,
            update_avg,
            weight,
        },
    ) else {
        return 0;
    };

    // SAFETY: The caller retains exclusive ownership of synthetic state.
    unsafe { plan.state.write_test(&mut *state) };
    complete(plan.entry);
    plan.result
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Computes the initial PELT load average for an entity.
#[export]
extern "C" fn rust_sched_pelt_state_test_init(task: bool, weight: c_ulong) -> c_ulong {
    if !admit(Entry::Init) {
        return 0;
    }

    let load_avg = if task {
        // SAFETY: The helper performs the retained weight conversion only.
        unsafe { bindings::rust_helper_sched_pelt_scale_load_down(weight) }
    } else {
        0
    };
    if !progress(Entry::Init) {
        return 0;
    }

    complete(Entry::Init);
    load_avg
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Computes the post-initialization utilization state.
#[export]
extern "C" fn rust_sched_pelt_state_test_post_init(
    fair: bool,
    cfs_util_avg: c_ulong,
    cfs_load_avg: c_ulong,
    weight: c_ulong,
    cpu_scale: c_long,
    cfs_clock: u64,
) -> bindings::rust_sched_pelt_test_post_init {
    let result = bindings::rust_sched_pelt_test_post_init {
        last_update_time: 0,
        util_avg: 0,
        runnable_avg: 0,
    };
    let Some(plan) = post_init_plan(
        fair,
        cfs_util_avg,
        cfs_load_avg,
        weight,
        cpu_scale,
        cfs_clock,
    ) else {
        return result;
    };

    complete(Entry::PostInit);
    bindings::rust_sched_pelt_test_post_init {
        last_update_time: plan.last_update_time.unwrap_or(0),
        util_avg: plan.util_avg.unwrap_or(0),
        runnable_avg: plan.runnable_avg.unwrap_or(0),
    }
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Resets focused test counters and injected failure state.
#[export]
extern "C" fn rust_sched_pelt_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Arms a one-shot failure at an entry and stage.
#[export]
extern "C" fn rust_sched_pelt_state_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_sched_pelt_state_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_sched_pelt_state_test_count(entry: u32, stage: u32) -> u32 {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Returns whether no injected failure remains pending.
#[export]
extern "C" fn rust_sched_pelt_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAILURES.load(Ordering::Acquire) == 0
}

#[cfg(CONFIG_SCHED_PELT_STATE_KUNIT_TEST)]
/// Exercises every direct-entry state path with synthetic inputs.
#[export]
extern "C" fn rust_sched_pelt_state_test_observe_all() {
    let mut state = bindings::rust_sched_pelt_test_state {
        last_update_time: 0,
        load_sum: 0,
        runnable_sum: 0,
        util_sum: 0,
        period_contrib: 0,
        load_avg: 0,
        runnable_avg: 0,
        util_avg: 0,
    };

    for entry in 1..=8 {
        let entry = match Entry::from_u32(entry) {
            Some(entry) => entry,
            None => continue,
        };
        // SAFETY: This local synthetic state remains exclusively owned.
        unsafe {
            rust_sched_pelt_state_test_update(
                &mut state,
                1024 * 32,
                1024,
                1,
                1,
                true,
                1024,
                entry as u32,
            );
        }
    }
    rust_sched_pelt_state_test_init(true, 2048);
    rust_sched_pelt_state_test_post_init(true, 512, 1024, 1024, 1024, 4096);
}
