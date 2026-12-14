// SPDX-License-Identifier: GPL-2.0-only

//! Native performance-event execution and read state.
//!
//! Rust owns enable, disable, refresh, pause, grouped scheduling transitions,
//! active-event stop and rollback behavior, read aggregation, and address
//! filter generation publication. C retains event and context layouts, context
//! mutex and spinlock acquisition, cross-CPU function calls, time accounting,
//! PMU callbacks, context rescheduling, list traversal, and the complete
//! fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use core::cmp;
use core::ptr;
use macros::export;

#[cfg(CONFIG_PERF_EVENT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Event = bindings::perf_event;
type EventContext = bindings::perf_event_context;
type CpuContext = bindings::perf_cpu_context;
type Pmu = bindings::pmu;
type AddrFilters = bindings::perf_addr_filters_head;

const STATE_ERROR: c_int = -2;
const STATE_OFF: c_int = -1;
const STATE_INACTIVE: c_int = 0;
const STATE_ACTIVE: c_int = 1;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const PERF_EV_CAP_SIBLING: c_int = 1 << 2;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    DisableEntry = 1,
    EnableEntry,
    RefreshEntry,
    PauseEntry,
    ReadEntry,
    FiltersEntry,
    DisableTransition,
    EnableTransition,
    ScheduleIn,
    ScheduleOut,
}

#[cfg(CONFIG_PERF_EVENT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_PERF_EVENT_STATE_TEST_STAGE_COUNT as usize;

#[cfg(CONFIG_PERF_EVENT_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_PERF_EVENT_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize - 1].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_PERF_EVENT_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn ctx_lock(event: *mut Event) -> *mut EventContext {
    // SAFETY: The caller holds a live event with a stable context reference.
    unsafe { bindings::rust_helper_perf_event_state_ctx_lock(event) }
}

fn ctx_unlock(event: *mut Event, ctx: *mut EventContext) {
    // SAFETY: This pairs with the matching context lock operation.
    unsafe { bindings::rust_helper_perf_event_state_ctx_unlock(event, ctx) };
}

fn ctx_spin_lock(event: *mut Event) {
    // SAFETY: The caller holds the context mutex and supplies a live event.
    unsafe { bindings::rust_helper_perf_event_state_ctx_spin_lock(event) };
}

fn ctx_spin_unlock(event: *mut Event) {
    // SAFETY: This pairs with the immediately preceding context spinlock.
    unsafe { bindings::rust_helper_perf_event_state_ctx_spin_unlock(event) };
}

fn function_call(
    event: *mut Event,
    callback: bindings::rust_perf_event_state_cpu_fn,
    data: *mut c_void,
) {
    // SAFETY: The caller holds the context mutex. The retained primitive runs
    // the selected callback on the event CPU or selected task context.
    unsafe { bindings::rust_helper_perf_event_state_function_call(event, callback, data) };
}

fn state_read(event: *mut Event) -> c_int {
    // SAFETY: The caller owns or locks the event state domain.
    unsafe { bindings::rust_helper_perf_event_state_read(event) as c_int }
}

fn state_write(event: *mut Event, state: c_int) {
    // SAFETY: The caller holds the event context lock and publishes one state.
    unsafe { bindings::rust_helper_perf_event_state_write(event, state) };
}

fn ctx_matches(event: *mut Event, ctx: *mut EventContext) -> bool {
    // SAFETY: The caller holds the context mutex and supplies a live event.
    unsafe { bindings::rust_helper_perf_event_state_ctx_matches(event, ctx) }
}

fn warn_ctx_mismatch(event: *mut Event, ctx: *mut EventContext) {
    // SAFETY: The caller supplies the context protected by its mutex.
    unsafe { bindings::rust_helper_perf_event_state_warn_ctx_mismatch(event, ctx) };
}

fn update_time(event: *mut Event) {
    // SAFETY: The caller holds the event context lock or child lock required
    // for event time accounting.
    unsafe { bindings::rust_helper_perf_event_state_update_time(event) };
}

fn update_context_time(ctx: *mut EventContext, event: *mut Event) {
    // SAFETY: event_function supplies the locked event context.
    unsafe { bindings::rust_helper_perf_event_state_update_context_time(ctx, event) };
}

fn freeze_context_time(cpuctx: *mut CpuContext, ctx: *mut EventContext) {
    // SAFETY: The callback holds the CPU and task context locks.
    unsafe { bindings::rust_helper_perf_event_state_freeze_context_time(cpuctx, ctx) };
}

fn first_sibling(event: *mut Event) -> *mut Event {
    // SAFETY: The caller holds the context lock that protects sibling lists.
    unsafe { bindings::rust_helper_perf_event_state_first_sibling(event) }
}

fn next_sibling(sibling: *mut Event) -> *mut Event {
    // SAFETY: `sibling` is a live element of the locked sibling list.
    unsafe { bindings::rust_helper_perf_event_state_next_sibling(sibling) }
}

fn is_group_leader(event: *mut Event) -> bool {
    // SAFETY: The caller supplies a live event.
    unsafe { bindings::rust_helper_perf_event_state_is_group_leader(event) }
}

fn event_caps(event: *mut Event) -> c_int {
    // SAFETY: Event capabilities are initialized for the event lifetime.
    unsafe { bindings::rust_helper_perf_event_state_event_caps(event) as c_int }
}

fn group_leader_state(event: *mut Event) -> c_int {
    // SAFETY: The caller holds the context lock for group state queries.
    unsafe { bindings::rust_helper_perf_event_state_group_leader_state(event) as c_int }
}

fn event_pmu(event: *mut Event) -> *mut Pmu {
    // SAFETY: The caller supplies a live event attached to a PMU.
    unsafe { bindings::rust_helper_perf_event_state_event_pmu(event) }
}

fn pmu_ctx_pmu(event: *mut Event) -> *mut Pmu {
    // SAFETY: The caller supplies a live event with a retained PMU context.
    unsafe { bindings::rust_helper_perf_event_state_pmu_ctx_pmu(event) }
}

fn is_software(event: *mut Event) -> bool {
    // SAFETY: Event capabilities are initialized for the event lifetime.
    unsafe { bindings::rust_helper_perf_event_state_is_software(event) }
}

fn is_freq_mode(event: *mut Event) -> bool {
    // SAFETY: Event attributes are immutable while execution state is owned.
    unsafe { bindings::rust_helper_perf_event_state_is_freq_mode(event) }
}

fn has_exclusive_attr(event: *mut Event) -> bool {
    // SAFETY: Event attributes are initialized for the event lifetime.
    unsafe { bindings::rust_helper_perf_event_state_has_exclusive_attr(event) }
}

fn active_remove(event: *mut Event) {
    // SAFETY: The caller holds the context lock and the event is active.
    unsafe { bindings::rust_helper_perf_event_state_active_remove(event) };
}

fn set_oncpu(event: *mut Event, cpu: c_int) {
    // SAFETY: The state-setting caller owns the active CPU publication point.
    unsafe { bindings::rust_helper_perf_event_state_set_oncpu(event, cpu) };
}

fn this_cpu() -> c_int {
    // SAFETY: The callback runs with migration disabled or IRQs disabled.
    unsafe { bindings::rust_helper_perf_event_state_this_cpu() }
}

fn memory_barrier() {
    // SAFETY: The caller is publishing oncpu before ACTIVE on this CPU.
    unsafe { bindings::rust_helper_perf_event_state_memory_barrier() };
}

fn pending_disable(event: *mut Event) -> bool {
    // SAFETY: The callback holds the context lock for the pending query.
    unsafe { bindings::rust_helper_perf_event_state_pending_disable(event) }
}

fn clear_pending_disable(event: *mut Event) {
    // SAFETY: The callback holds the context lock and observed the request.
    unsafe { bindings::rust_helper_perf_event_state_clear_pending_disable(event) };
}

fn cgroup_enable(event: *mut Event, ctx: *mut EventContext) {
    // SAFETY: The caller holds the context lock and selected a state crossing.
    unsafe { bindings::rust_helper_perf_event_state_cgroup_enable(event, ctx) };
}

fn cgroup_disable(event: *mut Event, ctx: *mut EventContext) {
    // SAFETY: The caller holds the context lock and selected a state crossing.
    unsafe { bindings::rust_helper_perf_event_state_cgroup_disable(event, ctx) };
}

fn active_inc(event: *mut Event) {
    // SAFETY: The callback scheduled this non-software event on this CPU.
    unsafe { bindings::rust_helper_perf_event_state_active_inc(event) };
}

fn active_dec(event: *mut Event) {
    // SAFETY: The callback removed this non-software event from this CPU.
    unsafe { bindings::rust_helper_perf_event_state_active_dec(event) };
}

fn active_count(event: *mut Event) -> c_int {
    // SAFETY: The callback queries the current CPU PMU state.
    unsafe { bindings::rust_helper_perf_event_state_active_count(event) }
}

fn exclusive_set(event: *mut Event) {
    // SAFETY: The callback scheduled an exclusive event on this CPU.
    unsafe { bindings::rust_helper_perf_event_state_exclusive_set(event) };
}

fn exclusive_clear(event: *mut Event) {
    // SAFETY: The callback removed the last conflicting active event.
    unsafe { bindings::rust_helper_perf_event_state_exclusive_clear(event) };
}

fn freq_adjust(event: *mut Event, delta: c_int) {
    // SAFETY: The callback holds the context lock and owns both counters.
    unsafe { bindings::rust_helper_perf_event_state_freq_adjust(event, delta) };
}

fn pmu_del(event: *mut Event) {
    // SAFETY: The callback holds the context lock and PMU protection.
    unsafe { bindings::rust_helper_perf_event_state_pmu_del(event) };
}

fn pmu_add(event: *mut Event) -> c_int {
    // SAFETY: The callback holds the context lock and PMU protection.
    unsafe { bindings::rust_helper_perf_event_state_pmu_add(event) }
}

fn pmu_start_txn(pmu: *mut Pmu) {
    // SAFETY: The caller holds the context lock and schedules a group.
    unsafe { bindings::rust_helper_perf_event_state_pmu_start_txn(pmu) };
}

fn pmu_commit_txn(pmu: *mut Pmu) -> c_int {
    // SAFETY: The caller selected a PMU transaction and retained its lock.
    unsafe { bindings::rust_helper_perf_event_state_pmu_commit_txn(pmu) }
}

fn pmu_cancel_txn(pmu: *mut Pmu) {
    // SAFETY: This balances the matching PMU transaction start.
    unsafe { bindings::rust_helper_perf_event_state_pmu_cancel_txn(pmu) };
}

fn is_throttled(event: *mut Event) -> bool {
    // SAFETY: The callback holds the context lock for the event.
    unsafe { bindings::rust_helper_perf_event_state_is_throttled(event) }
}

fn unthrottle(event: *mut Event) {
    // SAFETY: The callback observed the retained throttle marker.
    unsafe { bindings::rust_helper_perf_event_state_unthrottle(event) };
}

fn log_itrace_start(event: *mut Event) {
    // SAFETY: The callback runs with the event visible on this CPU.
    unsafe { bindings::rust_helper_perf_event_state_log_itrace_start(event) };
}

fn assert_pmu_disabled(pmu: *mut Pmu) {
    // SAFETY: The caller disabled this PMU for a group transition.
    unsafe { bindings::rust_helper_perf_event_state_assert_pmu_disabled(pmu) };
}

fn perf_pmu_disable(pmu: *mut Pmu) {
    // SAFETY: The caller holds the context lock and supplies a live PMU.
    unsafe { bindings::perf_pmu_disable(pmu) };
}

fn perf_pmu_enable(pmu: *mut Pmu) {
    // SAFETY: This balances the immediately preceding PMU disable.
    unsafe { bindings::perf_pmu_enable(pmu) };
}

fn ctx_is_active(ctx: *mut EventContext) -> bool {
    // SAFETY: The callback holds the context lock.
    unsafe { bindings::rust_helper_perf_event_state_ctx_is_active(ctx) }
}

fn cpuctx_task_ctx(cpuctx: *mut CpuContext) -> *mut EventContext {
    // SAFETY: The callback holds the CPU context lock.
    unsafe { bindings::rust_helper_perf_event_state_cpuctx_task_ctx(cpuctx) }
}

fn warn_task_ctx_mismatch(cpuctx: *mut CpuContext, ctx: *mut EventContext) {
    // SAFETY: The callback holds the task and CPU context locks.
    unsafe { bindings::rust_helper_perf_event_state_warn_task_ctx_mismatch(cpuctx, ctx) };
}

fn event_filter_match(event: *mut Event) -> bool {
    // SAFETY: The callback runs on the event CPU with the context locked.
    unsafe { bindings::rust_helper_perf_event_state_event_filter_match(event) }
}

fn event_type(event: *mut Event) -> c_uint {
    // SAFETY: The callback holds the event context lock.
    unsafe { bindings::rust_helper_perf_event_state_event_type(event) }
}

fn ctx_resched(
    cpuctx: *mut CpuContext,
    task_ctx: *mut EventContext,
    pmu: *mut Pmu,
    event_type: c_uint,
) {
    // SAFETY: The callback holds the CPU context lock and selected a matching
    // PMU and event type.
    unsafe {
        bindings::rust_helper_perf_event_state_ctx_resched(cpuctx, task_ctx, pmu, event_type)
    };
}

fn has_inherit(event: *mut Event) -> bool {
    // SAFETY: Event attributes are initialized for the event lifetime.
    unsafe { bindings::rust_helper_perf_event_state_has_inherit(event) }
}

fn is_sampling(event: *mut Event) -> bool {
    // SAFETY: Event attributes are initialized for the event lifetime.
    unsafe { bindings::rust_helper_perf_event_state_is_sampling(event) }
}

fn event_limit_add(event: *mut Event, refresh: c_int) {
    // SAFETY: The caller holds the event context mutex.
    unsafe { bindings::rust_helper_perf_event_state_event_limit_add(event, refresh) };
}

fn warn_pause_inherit(event: *mut Event) {
    // SAFETY: The caller holds the event context mutex.
    unsafe { bindings::rust_helper_perf_event_state_warn_pause_inherit(event) };
}

fn count(event: *mut Event) -> u64 {
    // SAFETY: The caller holds the event context or child mutex.
    unsafe { bindings::rust_helper_perf_event_state_count(event) }
}

fn count_clear(event: *mut Event) {
    // SAFETY: The caller holds the event context mutex and owns the reset.
    unsafe { bindings::rust_helper_perf_event_state_count_clear(event) };
}

fn count_with_children(event: *mut Event) -> u64 {
    // SAFETY: The caller holds the context mutex for the event.
    unsafe { bindings::rust_helper_perf_event_state_count_with_children(event) }
}

fn child_mutex_lock(event: *mut Event) {
    // SAFETY: The caller holds a live event and follows the context lock order.
    unsafe { bindings::rust_helper_perf_event_state_child_mutex_lock(event) };
}

fn child_mutex_unlock(event: *mut Event) {
    // SAFETY: This balances the immediately preceding child mutex lock.
    unsafe { bindings::rust_helper_perf_event_state_child_mutex_unlock(event) };
}

fn read_event(event: *mut Event) {
    // SAFETY: The caller holds the context mutex and child mutex required by
    // the retained active-event read primitive.
    unsafe {
        let _ = bindings::rust_helper_perf_event_state_read_event(event);
    }
}

fn first_child(event: *mut Event) -> *mut Event {
    // SAFETY: The caller holds the parent child mutex.
    unsafe { bindings::rust_helper_perf_event_state_first_child(event) }
}

fn next_child(child: *mut Event) -> *mut Event {
    // SAFETY: `child` is a live element protected by the parent child mutex.
    unsafe { bindings::rust_helper_perf_event_state_next_child(child) }
}

fn total_time_enabled(event: *mut Event) -> u64 {
    // SAFETY: The caller holds the context lock and child mutex.
    unsafe { bindings::rust_helper_perf_event_state_total_time_enabled(event) }
}

fn total_time_running(event: *mut Event) -> u64 {
    // SAFETY: The caller holds the context lock and child mutex.
    unsafe { bindings::rust_helper_perf_event_state_total_time_running(event) }
}

fn child_total_time_enabled(event: *mut Event) -> u64 {
    // SAFETY: The caller holds the parent child mutex.
    unsafe { bindings::rust_helper_perf_event_state_child_total_time_enabled(event) }
}

fn child_total_time_running(event: *mut Event) -> u64 {
    // SAFETY: The caller holds the parent child mutex.
    unsafe { bindings::rust_helper_perf_event_state_child_total_time_running(event) }
}

fn has_addr_filter(event: *mut Event) -> bool {
    // SAFETY: The caller supplies a live event with an initialized PMU.
    unsafe { bindings::rust_helper_perf_event_state_has_addr_filter(event) }
}

fn addr_filters_head(event: *mut Event) -> *mut AddrFilters {
    // SAFETY: The caller supplies a live event and retains its parent lifetime.
    unsafe { bindings::rust_helper_perf_event_state_addr_filters_head(event) }
}

fn addr_filters_lock(head: *mut AddrFilters) {
    // SAFETY: The caller supplies the selected filter head.
    unsafe { bindings::rust_helper_perf_event_state_addr_filters_lock(head) };
}

fn addr_filters_unlock(head: *mut AddrFilters) {
    // SAFETY: This pairs with the immediately preceding filter lock.
    unsafe { bindings::rust_helper_perf_event_state_addr_filters_unlock(head) };
}

fn addr_filters_gen(event: *mut Event) -> usize {
    // SAFETY: The caller holds the filter head lock.
    unsafe { bindings::rust_helper_perf_event_state_addr_filters_gen(event) as usize }
}

fn hw_addr_filters_gen(event: *mut Event) -> usize {
    // SAFETY: The caller holds the filter head lock.
    unsafe { bindings::rust_helper_perf_event_state_hw_addr_filters_gen(event) as usize }
}

fn set_hw_addr_filters_gen(event: *mut Event, generation: usize) {
    // SAFETY: The caller completed the selected PMU synchronization callback.
    unsafe {
        bindings::rust_helper_perf_event_state_set_hw_addr_filters_gen(event, generation as c_ulong)
    };
}

fn pmu_addr_filters_sync(event: *mut Event) {
    // SAFETY: The caller selected an unsynchronized supported filter set.
    unsafe { bindings::rust_helper_perf_event_state_pmu_addr_filters_sync(event) };
}

/// Publishes one event state and closes its timing interval.
///
/// # Safety
///
/// The caller must hold the event context lock and select a valid state.
unsafe fn set_state(event: *mut Event, state: c_int) {
    let old = state_read(event);
    if old == state {
        return;
    }

    update_time(event);
    if (old < 0) != (state < 0) {
        let mut sibling = first_sibling(event);
        while !sibling.is_null() {
            update_time(sibling);
            sibling = next_sibling(sibling);
        }
    }
    state_write(event, state);
}

/// Publishes one event state.
///
/// # Safety
///
/// The caller must hold the event context lock and select a valid state.
#[export]
unsafe extern "C" fn rust_perf_event_state_set_state(event: *mut Event, state: c_int) {
    // SAFETY: The retained C caller holds the event context lock.
    unsafe { set_state(event, state) };
}

/// Removes one active event from its CPU and closes its execution interval.
///
/// # Safety
///
/// The caller must hold the event context lock for the event CPU.
unsafe fn sched_out(event: *mut Event, ctx: *mut EventContext) {
    record(Stage::ScheduleOut);
    if !ctx_matches(event, ctx) {
        warn_ctx_mismatch(event, ctx);
    }
    if state_read(event) != STATE_ACTIVE {
        return;
    }

    active_remove(event);
    let pmu = event_pmu(event);
    perf_pmu_disable(pmu);
    pmu_del(event);
    set_oncpu(event, -1);

    let mut state = STATE_INACTIVE;
    if pending_disable(event) {
        clear_pending_disable(event);
        cgroup_disable(event, ctx);
        state = STATE_OFF;
    }
    // SAFETY: The caller holds the context lock for this state publication.
    unsafe { set_state(event, state) };

    if !is_software(event) {
        active_dec(event);
    }
    if is_freq_mode(event) {
        freq_adjust(event, -1);
    }
    if has_exclusive_attr(event) || active_count(event) == 0 {
        exclusive_clear(event);
    }

    perf_pmu_enable(pmu);
}

/// Schedules one event out on its current CPU.
///
/// # Safety
///
/// The caller must hold the event context lock for the event CPU.
#[export]
unsafe extern "C" fn rust_perf_event_state_event_sched_out(
    event: *mut Event,
    ctx: *mut EventContext,
) {
    // SAFETY: The retained C caller holds the event context lock.
    unsafe { sched_out(event, ctx) };
}

/// Schedules one active group out on its current CPU.
///
/// # Safety
///
/// The caller must hold the event context lock for the group CPU.
unsafe fn group_sched_out(group: *mut Event, ctx: *mut EventContext) {
    if state_read(group) != STATE_ACTIVE {
        return;
    }

    assert_pmu_disabled(pmu_ctx_pmu(group));
    // SAFETY: The caller holds the context lock for both operations.
    unsafe { sched_out(group, ctx) };

    let mut sibling = first_sibling(group);
    while !sibling.is_null() {
        // SAFETY: The caller holds the context lock that protects siblings.
        unsafe { sched_out(sibling, ctx) };
        sibling = next_sibling(sibling);
    }
}

/// Schedules one active group out on its current CPU.
///
/// # Safety
///
/// The caller must hold the event context lock for the group CPU.
#[export]
unsafe extern "C" fn rust_perf_event_state_group_sched_out(
    group: *mut Event,
    ctx: *mut EventContext,
) {
    // SAFETY: The retained C caller holds the event context lock.
    unsafe { group_sched_out(group, ctx) };
}

/// Schedules one event in on its current CPU.
///
/// # Safety
///
/// The caller must hold the event context lock for the event CPU.
unsafe fn sched_in(event: *mut Event, ctx: *mut EventContext) -> c_int {
    record(Stage::ScheduleIn);
    if !ctx_matches(event, ctx) {
        warn_ctx_mismatch(event, ctx);
    }
    if state_read(event) <= STATE_OFF {
        return 0;
    }

    set_oncpu(event, this_cpu());
    memory_barrier();
    // SAFETY: The caller holds the context lock for this state publication.
    unsafe { set_state(event, STATE_ACTIVE) };

    if is_throttled(event) {
        unthrottle(event);
    }

    let pmu = event_pmu(event);
    perf_pmu_disable(pmu);
    log_itrace_start(event);

    let mut ret = 0;
    if pmu_add(event) != 0 {
        // SAFETY: The caller holds the context lock for the rollback.
        unsafe { set_state(event, STATE_INACTIVE) };
        set_oncpu(event, -1);
        ret = EAGAIN;
    } else {
        if !is_software(event) {
            active_inc(event);
        }
        if is_freq_mode(event) {
            freq_adjust(event, 1);
        }
        if has_exclusive_attr(event) {
            exclusive_set(event);
        }
    }

    perf_pmu_enable(pmu);
    ret
}

/// Schedules one event in on its current CPU.
///
/// # Safety
///
/// The caller must hold the event context lock for the event CPU.
#[export]
unsafe extern "C" fn rust_perf_event_state_event_sched_in(
    event: *mut Event,
    ctx: *mut EventContext,
) -> c_int {
    // SAFETY: The retained C caller holds the event context lock.
    unsafe { sched_in(event, ctx) }
}

/// Schedules one event group in on its current CPU.
///
/// # Safety
///
/// The caller must hold the event context lock for the group CPU.
unsafe fn group_sched_in(group: *mut Event, ctx: *mut EventContext) -> c_int {
    if state_read(group) == STATE_OFF {
        return 0;
    }

    let pmu = pmu_ctx_pmu(group);
    pmu_start_txn(pmu);

    // SAFETY: The caller holds the context lock for the whole group.
    if unsafe { sched_in(group, ctx) } != 0 {
        pmu_cancel_txn(pmu);
        return EAGAIN;
    }

    let mut partial: *mut Event = ptr::null_mut();
    let mut sibling = first_sibling(group);
    while !sibling.is_null() {
        // SAFETY: The caller holds the context lock that protects siblings.
        if unsafe { sched_in(sibling, ctx) } != 0 {
            partial = sibling;
            break;
        }
        sibling = next_sibling(sibling);
    }

    if partial.is_null() && pmu_commit_txn(pmu) == 0 {
        return 0;
    }

    let mut sibling = first_sibling(group);
    while !sibling.is_null() && sibling != partial {
        // SAFETY: This rolls back a sibling scheduled by this transaction.
        unsafe { sched_out(sibling, ctx) };
        sibling = next_sibling(sibling);
    }
    // SAFETY: This rolls back the group leader after a failed transaction.
    unsafe { sched_out(group, ctx) };
    pmu_cancel_txn(pmu);
    EAGAIN
}

/// Schedules one event group in on its current CPU.
///
/// # Safety
///
/// The caller must hold the event context lock for the group CPU.
#[export]
unsafe extern "C" fn rust_perf_event_state_group_sched_in(
    group: *mut Event,
    ctx: *mut EventContext,
) -> c_int {
    // SAFETY: The retained C caller holds the event context lock.
    unsafe { group_sched_in(group, ctx) }
}

/// Disables one event and lowers its state to the selected target.
///
/// # Safety
///
/// The caller must hold the event context lock on the event CPU.
unsafe fn disable_event(event: *mut Event, ctx: *mut EventContext, target: c_int) {
    // SAFETY: The caller holds the context lock and selected a disable.
    unsafe { sched_out(event, ctx) };
    if state_read(event) > STATE_OFF {
        cgroup_disable(event, ctx);
    }
    // SAFETY: The caller holds the context lock and selected the final state.
    unsafe { set_state(event, cmp::min(state_read(event), target)) };
}

/// Disables one event and lowers its state to the selected target.
///
/// # Safety
///
/// The caller must hold the event context lock on the event CPU.
#[export]
unsafe extern "C" fn rust_perf_event_state_disable_event(
    event: *mut Event,
    ctx: *mut EventContext,
    state: c_int,
) {
    // SAFETY: The retained C caller holds the event context lock.
    unsafe { disable_event(event, ctx, state) };
}

/// Runs one selected disable transition on the event CPU.
///
/// # Safety
///
/// The retained event-function primitive supplies the locked event context.
#[export]
unsafe extern "C" fn rust_perf_event_state_disable_cpu(
    event: *mut Event,
    _cpuctx: *mut CpuContext,
    ctx: *mut EventContext,
    _data: *mut c_void,
) {
    record(Stage::DisableTransition);
    if state_read(event) < STATE_INACTIVE {
        return;
    }

    let pmu = pmu_ctx_pmu(event);
    perf_pmu_disable(pmu);
    update_context_time(ctx, event);
    if is_group_leader(event) {
        // SAFETY: The caller holds the event context lock.
        unsafe { group_sched_out(event, ctx) };
    }
    // SAFETY: The caller holds the event context lock.
    unsafe { disable_event(event, ctx, STATE_OFF) };
    perf_pmu_enable(pmu);
}

/// Selects whether one event needs a CPU disable transition.
///
/// # Safety
///
/// The caller must hold the event context mutex.
unsafe fn disable_local(event: *mut Event) {
    ctx_spin_lock(event);
    if state_read(event) <= STATE_OFF {
        ctx_spin_unlock(event);
        return;
    }
    ctx_spin_unlock(event);

    function_call(
        event,
        Some(rust_perf_event_state_disable_cpu),
        ptr::null_mut(),
    );
}

/// Selects whether one event needs a CPU disable transition.
///
/// # Safety
///
/// The caller must hold the event context mutex.
#[export]
unsafe extern "C" fn rust_perf_event_state_disable_local(event: *mut Event) {
    // SAFETY: The retained C caller holds the event context mutex.
    unsafe { disable_local(event) };
}

/// Disables a performance event.
///
/// # Safety
///
/// `event` must be a live performance event.
#[export]
unsafe extern "C" fn perf_event_disable(event: *mut Event) {
    record(Stage::DisableEntry);
    let ctx = ctx_lock(event);
    // SAFETY: The context mutex stabilizes the event context.
    unsafe { disable_local(event) };
    ctx_unlock(event, ctx);
}

/// Runs one selected enable transition on the event CPU.
///
/// # Safety
///
/// The retained event-function primitive supplies the locked event context.
#[export]
unsafe extern "C" fn rust_perf_event_state_enable_cpu(
    event: *mut Event,
    cpuctx: *mut CpuContext,
    ctx: *mut EventContext,
    _data: *mut c_void,
) {
    record(Stage::EnableTransition);
    let state = state_read(event);
    if state >= STATE_INACTIVE || state <= STATE_ERROR {
        return;
    }

    freeze_context_time(cpuctx, ctx);
    // SAFETY: The callback holds the event context lock.
    unsafe { set_state(event, STATE_INACTIVE) };
    cgroup_enable(event, ctx);

    if !ctx_is_active(ctx) || !event_filter_match(event) {
        return;
    }

    if !is_group_leader(event) && group_leader_state(event) != STATE_ACTIVE {
        return;
    }

    warn_task_ctx_mismatch(cpuctx, ctx);
    let task_ctx = cpuctx_task_ctx(cpuctx);
    ctx_resched(cpuctx, task_ctx, pmu_ctx_pmu(event), event_type(event));
}

/// Selects whether one event needs a CPU enable transition.
///
/// # Safety
///
/// The caller must hold the event context mutex.
unsafe fn enable_local(event: *mut Event) {
    ctx_spin_lock(event);
    let state = state_read(event);
    if !(STATE_ERROR..STATE_INACTIVE).contains(&state) {
        ctx_spin_unlock(event);
        return;
    }

    if state == STATE_ERROR {
        // Detached SIBLING events cannot leave ERROR state.
        if event_caps(event) & PERF_EV_CAP_SIBLING != 0 && is_group_leader(event) {
            ctx_spin_unlock(event);
            return;
        }
        state_write(event, STATE_OFF);
    }
    ctx_spin_unlock(event);

    function_call(
        event,
        Some(rust_perf_event_state_enable_cpu),
        ptr::null_mut(),
    );
}

/// Selects whether one event needs a CPU enable transition.
///
/// # Safety
///
/// The caller must hold the event context mutex.
#[export]
unsafe extern "C" fn rust_perf_event_state_enable_local(event: *mut Event) {
    // SAFETY: The retained C caller holds the event context mutex.
    unsafe { enable_local(event) };
}

/// Enables a performance event.
///
/// # Safety
///
/// `event` must be a live performance event.
#[export]
unsafe extern "C" fn perf_event_enable(event: *mut Event) {
    record(Stage::EnableEntry);
    let ctx = ctx_lock(event);
    // SAFETY: The context mutex stabilizes the event context.
    unsafe { enable_local(event) };
    ctx_unlock(event, ctx);
}

/// Refreshes a sampling event under the held context mutex.
///
/// # Safety
///
/// The caller must hold the event context mutex.
unsafe fn refresh_local(event: *mut Event, refresh: c_int) -> c_int {
    if has_inherit(event) || !is_sampling(event) {
        return EINVAL;
    }

    event_limit_add(event, refresh);
    // SAFETY: The caller holds the event context mutex.
    unsafe { enable_local(event) };
    0
}

/// Refreshes a sampling event under the held context mutex.
///
/// # Safety
///
/// The caller must hold the event context mutex.
#[export]
unsafe extern "C" fn rust_perf_event_state_refresh_local(
    event: *mut Event,
    refresh: c_int,
) -> c_int {
    // SAFETY: The retained C caller holds the event context mutex.
    unsafe { refresh_local(event, refresh) }
}

/// Refreshes a sampling performance event.
///
/// # Safety
///
/// `event` must be a live performance event.
#[export]
unsafe extern "C" fn perf_event_refresh(event: *mut Event, refresh: c_int) -> c_int {
    record(Stage::RefreshEntry);
    let ctx = ctx_lock(event);
    // SAFETY: The context mutex stabilizes the event context.
    let ret = unsafe { refresh_local(event, refresh) };
    ctx_unlock(event, ctx);
    ret
}

/// Disables an event and returns its own count.
///
/// # Safety
///
/// `event` must be a live performance event without inheritance.
#[export]
unsafe extern "C" fn perf_event_pause(event: *mut Event, reset: bool) -> u64 {
    record(Stage::PauseEntry);
    let ctx = ctx_lock(event);
    warn_pause_inherit(event);
    // SAFETY: The context mutex stabilizes the event context.
    unsafe { disable_local(event) };
    let value = count(event);
    if reset {
        count_clear(event);
    }
    ctx_unlock(event, ctx);
    value
}

/// Reads one event and its attached children under the held context mutex.
///
/// # Safety
///
/// The caller must hold the event context mutex. Both output pointers must be
/// valid for one `u64` write.
unsafe fn read_value_locked(event: *mut Event, enabled: *mut u64, running: *mut u64) -> u64 {
    // SAFETY: The retained C ABI guarantees two writable u64 outputs.
    unsafe {
        *enabled = 0;
        *running = 0;
    }

    child_mutex_lock(event);
    read_event(event);
    let mut total = count_with_children(event);
    // SAFETY: `enabled` is writable for the duration of the call.
    unsafe {
        *enabled = (*enabled)
            .wrapping_add(total_time_enabled(event).wrapping_add(child_total_time_enabled(event)));
    }
    // SAFETY: `running` is writable for the duration of the call.
    unsafe {
        *running = (*running)
            .wrapping_add(total_time_running(event).wrapping_add(child_total_time_running(event)));
    }

    let mut child = first_child(event);
    while !child.is_null() {
        read_event(child);
        total = total.wrapping_add(count_with_children(child));
        // SAFETY: `enabled` remains writable and child_mutex protects the
        // attached child time.
        unsafe {
            *enabled = (*enabled).wrapping_add(total_time_enabled(child));
        }
        // SAFETY: `running` remains writable for the same locked scope.
        unsafe {
            *running = (*running).wrapping_add(total_time_running(child));
        }
        child = next_child(child);
    }
    child_mutex_unlock(event);
    total
}

/// Reads one event and its attached children under the held context mutex.
///
/// # Safety
///
/// The caller must hold the event context mutex. Both output pointers must be
/// valid for one `u64` write.
#[export]
unsafe extern "C" fn rust_perf_event_state_read_value_locked(
    event: *mut Event,
    enabled: *mut u64,
    running: *mut u64,
) -> u64 {
    // SAFETY: The retained C caller holds the event context mutex.
    unsafe { read_value_locked(event, enabled, running) }
}

/// Reads one performance event and its attached children.
///
/// # Safety
///
/// `event` must be a live performance event. Both output pointers must be
/// valid for one `u64` write.
#[export]
unsafe extern "C" fn perf_event_read_value(
    event: *mut Event,
    enabled: *mut u64,
    running: *mut u64,
) -> u64 {
    record(Stage::ReadEntry);
    let ctx = ctx_lock(event);
    // SAFETY: The context mutex stabilizes the event context.
    let total = unsafe { read_value_locked(event, enabled, running) };
    ctx_unlock(event, ctx);
    total
}

/// Synchronizes one event's address filters.
///
/// # Safety
///
/// `event` must be a live performance event.
#[export]
unsafe extern "C" fn perf_event_addr_filters_sync(event: *mut Event) {
    record(Stage::FiltersEntry);
    if !has_addr_filter(event) {
        return;
    }

    let head = addr_filters_head(event);
    addr_filters_lock(head);
    let generation = addr_filters_gen(event);
    if generation != hw_addr_filters_gen(event) {
        pmu_addr_filters_sync(event);
        set_hw_addr_filters_gen(event, generation);
    }
    addr_filters_unlock(head);
}

#[cfg(CONFIG_PERF_EVENT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_perf_event_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_PERF_EVENT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_perf_event_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize - 1)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
