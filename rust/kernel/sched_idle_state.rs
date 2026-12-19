// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler idle entry, selection, and exit state.
//!
//! Rust directly defines generic idle-loop orchestration, cpuidle selection,
//! polling control, CPU startup and idle injection, and every idle scheduling
//! class callback. C retains the physical `__cpuidle` polling and default
//! entry instructions, cpuidle and tick primitives, task and runqueue layouts,
//! scheduler completion callbacks, locks, architecture hooks, livepatch, and
//! the complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type CpuidleDevice = bindings::cpuidle_device;
type CpuidleDriver = bindings::cpuidle_driver;
type CpuidleState = bindings::cpuidle_state;
type Hrtimer = bindings::hrtimer;
type Rq = bindings::rq;
type RqFlags = bindings::rq_flags;
type TaskStruct = bindings::task_struct;
type TaskSnapshot = bindings::rust_sched_idle_task_snapshot;

const EBUSY: c_int = -(bindings::EBUSY as c_int);
const SCHED_FIFO: c_int = bindings::SCHED_FIFO as c_int;
const PF_IDLE: u32 = bindings::PF_IDLE;
const PF_KTHREAD: u32 = bindings::PF_KTHREAD;
const PF_NO_SETAFFINITY: u32 = bindings::PF_NO_SETAFFINITY;
const NSEC_PER_USEC: u64 = bindings::NSEC_PER_USEC as u64;

const ENTRY_STATE: u32 = 1;
const ENTRY_POLL_CTRL: u32 = 2;
const ENTRY_CALL_S2IDLE: u32 = 3;
const ENTRY_CALL: u32 = 4;
const ENTRY_TICK_POLICY: u32 = 5;
const ENTRY_CPUIDLE_CALL: u32 = 6;
const ENTRY_DO_IDLE: u32 = 7;
const ENTRY_CPU_IN_IDLE: u32 = 8;
const ENTRY_INJECT_TIMER: u32 = 9;
const ENTRY_PLAY: u32 = 10;
const ENTRY_STARTUP: u32 = 11;
const ENTRY_SELECT_RQ: u32 = 12;
const ENTRY_BALANCE: u32 = 13;
const ENTRY_WAKE_PREEMPT: u32 = 14;
const ENTRY_PUT_PREV: u32 = 15;
const ENTRY_SET_NEXT: u32 = 16;
const ENTRY_PICK: u32 = 17;
const ENTRY_DEQUEUE: u32 = 18;
const ENTRY_TASK_TICK: u32 = 19;
const ENTRY_SWITCHING: u32 = 20;
const ENTRY_PRIO: u32 = 21;
const ENTRY_UPDATE_CURR: u32 = 22;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

const PLAY_POLICY: u32 = 0x01;
const PLAY_AFFINITY: u32 = 0x02;
const PLAY_KTHREAD: u32 = 0x04;
const PLAY_NO_SETAFFINITY: u32 = 0x08;
const PLAY_DURATION: u32 = 0x10;
const PLAY_MM: u32 = 0x20;

const PLAN_RETURN: u32 = bindings::RUST_SCHED_IDLE_PLAN_RETURN;
const PLAN_DEFAULT: u32 = bindings::RUST_SCHED_IDLE_PLAN_DEFAULT;
const PLAN_S2IDLE: u32 = bindings::RUST_SCHED_IDLE_PLAN_S2IDLE;
const PLAN_FORCED: u32 = bindings::RUST_SCHED_IDLE_PLAN_FORCED;
const PLAN_GOVERNOR: u32 = bindings::RUST_SCHED_IDLE_PLAN_GOVERNOR;
const PLAN_SINGLE: u32 = bindings::RUST_SCHED_IDLE_PLAN_SINGLE;
const TICK_RETAIN: u32 = bindings::RUST_SCHED_IDLE_TICK_RETAIN;
const TICK_STOP: u32 = bindings::RUST_SCHED_IDLE_TICK_STOP;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    State = ENTRY_STATE,
    PollCtrl = ENTRY_POLL_CTRL,
    CallS2Idle = ENTRY_CALL_S2IDLE,
    Call = ENTRY_CALL,
    TickPolicy = ENTRY_TICK_POLICY,
    CpuidleCall = ENTRY_CPUIDLE_CALL,
    DoIdle = ENTRY_DO_IDLE,
    CpuInIdle = ENTRY_CPU_IN_IDLE,
    InjectTimer = ENTRY_INJECT_TIMER,
    Play = ENTRY_PLAY,
    Startup = ENTRY_STARTUP,
    SelectRq = ENTRY_SELECT_RQ,
    Balance = ENTRY_BALANCE,
    WakePreempt = ENTRY_WAKE_PREEMPT,
    PutPrev = ENTRY_PUT_PREV,
    SetNext = ENTRY_SET_NEXT,
    Pick = ENTRY_PICK,
    Dequeue = ENTRY_DEQUEUE,
    TaskTick = ENTRY_TASK_TICK,
    Switching = ENTRY_SWITCHING,
    Prio = ENTRY_PRIO,
    UpdateCurr = ENTRY_UPDATE_CURR,
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 22;
#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST))]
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
    #[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
    fn from_u32(value: u32) -> Option<Self> {
        let entry = match value {
            ENTRY_STATE => Self::State,
            ENTRY_POLL_CTRL => Self::PollCtrl,
            ENTRY_CALL_S2IDLE => Self::CallS2Idle,
            ENTRY_CALL => Self::Call,
            ENTRY_TICK_POLICY => Self::TickPolicy,
            ENTRY_CPUIDLE_CALL => Self::CpuidleCall,
            ENTRY_DO_IDLE => Self::DoIdle,
            ENTRY_CPU_IN_IDLE => Self::CpuInIdle,
            ENTRY_INJECT_TIMER => Self::InjectTimer,
            ENTRY_PLAY => Self::Play,
            ENTRY_STARTUP => Self::Startup,
            ENTRY_SELECT_RQ => Self::SelectRq,
            ENTRY_BALANCE => Self::Balance,
            ENTRY_WAKE_PREEMPT => Self::WakePreempt,
            ENTRY_PUT_PREV => Self::PutPrev,
            ENTRY_SET_NEXT => Self::SetNext,
            ENTRY_PICK => Self::Pick,
            ENTRY_DEQUEUE => Self::Dequeue,
            ENTRY_TASK_TICK => Self::TaskTick,
            ENTRY_SWITCHING => Self::Switching,
            ENTRY_PRIO => Self::Prio,
            ENTRY_UPDATE_CURR => Self::UpdateCurr,
            _ => return None,
        };
        Some(entry)
    }
}

fn play_violations(state: &TaskSnapshot, duration_ns: u64) -> u32 {
    let mut mask = 0;
    if state.policy != SCHED_FIFO {
        mask |= PLAY_POLICY;
    }
    if state.nr_cpus_allowed != 1 {
        mask |= PLAY_AFFINITY;
    }
    if state.flags & PF_KTHREAD == 0 {
        mask |= PLAY_KTHREAD;
    }
    if state.flags & PF_NO_SETAFFINITY == 0 {
        mask |= PLAY_NO_SETAFFINITY;
    }
    if duration_ns == 0 {
        mask |= PLAY_DURATION;
    }
    if state.has_mm {
        mask |= PLAY_MM;
    }
    mask
}

#[derive(Clone, Copy)]
struct IdlePlan {
    mode: u32,
    stop_tick: bool,
    max_latency_ns: u64,
}

#[allow(clippy::too_many_arguments)]
fn idle_plan(
    need_resched: bool,
    unavailable: bool,
    s2idle: bool,
    forced_latency: bool,
    forced_latency_ns: u64,
    state_count: c_int,
    stop_tick: bool,
    qos_latency_us: c_int,
) -> IdlePlan {
    if need_resched {
        return IdlePlan {
            mode: PLAN_RETURN,
            stop_tick,
            max_latency_ns: 0,
        };
    }
    if unavailable {
        return IdlePlan {
            mode: PLAN_DEFAULT,
            stop_tick,
            max_latency_ns: 0,
        };
    }
    if s2idle {
        return IdlePlan {
            mode: PLAN_S2IDLE,
            stop_tick: true,
            max_latency_ns: (i64::from(qos_latency_us) as u64).wrapping_mul(NSEC_PER_USEC),
        };
    }
    if forced_latency {
        return IdlePlan {
            mode: PLAN_FORCED,
            stop_tick: true,
            max_latency_ns: forced_latency_ns,
        };
    }
    if state_count > 1 {
        return IdlePlan {
            mode: PLAN_GOVERNOR,
            stop_tick: true,
            max_latency_ns: 0,
        };
    }
    IdlePlan {
        mode: PLAN_SINGLE,
        stop_tick,
        max_latency_ns: 0,
    }
}

fn tick_policy(stop_tick: bool, already_stopped: bool) -> u32 {
    if stop_tick || already_stopped {
        TICK_STOP
    } else {
        TICK_RETAIN
    }
}

fn exec_delta(now: u64, exec_start: u64) -> Option<i64> {
    let delta = now.wrapping_sub(exec_start) as i64;
    (delta > 0).then_some(delta)
}

/// Records the current CPU's selected idle state.
///
/// # Safety
///
/// `idle_state` must be null or point to live cpuidle state storage that
/// remains valid while the runqueue records it.
#[export]
unsafe extern "C" fn sched_idle_set_state(idle_state: *mut CpuidleState) {
    if !admit(Entry::State) || !progress(Entry::State) {
        return;
    }

    // SAFETY: The caller supplies valid state storage as documented above.
    unsafe { bindings::rust_helper_sched_idle_set_rq_state(idle_state) };
    complete(Entry::State);
}

/// Changes the temporary idle-polling force count.
#[export]
extern "C" fn cpu_idle_poll_ctrl(enable: bool) {
    if !admit(Entry::PollCtrl) || !progress(Entry::PollCtrl) {
        return;
    }

    // SAFETY: The helper accesses the monotonically initialized CPU-global
    // polling control state.
    let current = unsafe { bindings::rust_helper_sched_idle_force_poll_read() };
    let next = if enable {
        current.wrapping_add(1)
    } else {
        current.wrapping_sub(1)
    };
    // SAFETY: The helper stores the selected polling-control count.
    unsafe { bindings::rust_helper_sched_idle_force_poll_write(next) };
    if !enable && next < 0 {
        // SAFETY: The helper reports the detected invariant violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
    }
    complete(Entry::PollCtrl);
}

/// Attempts one suspend-to-idle cpuidle entry after clearing polling.
///
/// # Safety
///
/// `drv` and `dev` must be live cpuidle driver and device pointers, or the
/// retained cpuidle implementation must accept them for the selected state.
#[export]
unsafe extern "C" fn call_cpuidle_s2idle(
    drv: *mut CpuidleDriver,
    dev: *mut CpuidleDevice,
    max_latency_ns: u64,
) -> c_int {
    if !admit(Entry::CallS2Idle) || !progress(Entry::CallS2Idle) {
        return EBUSY;
    }

    // SAFETY: The helper clears polling and performs its paired ordering
    // barrier before testing the current task.
    if unsafe { bindings::rust_helper_sched_idle_clear_polling_and_test() } {
        complete(Entry::CallS2Idle);
        return EBUSY;
    }
    // SAFETY: The caller supplies live cpuidle framework pointers.
    let result = unsafe { bindings::cpuidle_enter_s2idle(drv, dev, max_latency_ns) };
    complete(Entry::CallS2Idle);
    result
}

/// Enters the selected cpuidle state, or rejects entry when rescheduling is
/// already pending.
///
/// # Safety
///
/// `drv` and `dev` must be live cpuidle driver and device pointers.
#[export]
unsafe extern "C" fn call_cpuidle(
    drv: *mut CpuidleDriver,
    dev: *mut CpuidleDevice,
    next_state: c_int,
) -> c_int {
    if !admit(Entry::Call) || !progress(Entry::Call) {
        return EBUSY;
    }

    // SAFETY: The helper clears polling and performs its paired ordering
    // barrier before testing the current task.
    if unsafe { bindings::rust_helper_sched_idle_clear_polling_and_test() } {
        // SAFETY: The caller supplies a live cpuidle device.
        unsafe { bindings::rust_helper_sched_idle_set_last_residency_zero(dev) };
        // SAFETY: The retained IRQ primitive restores the required entry
        // state.
        unsafe { bindings::rust_helper_sched_idle_local_irq_enable() };
        complete(Entry::Call);
        return EBUSY;
    }

    // SAFETY: The caller supplies live cpuidle framework pointers and an
    // index selected by the retained cpuidle implementation.
    let result = unsafe { bindings::cpuidle_enter(drv, dev, next_state) };
    complete(Entry::Call);
    result
}

/// Applies the selected tick stop or retention transition.
#[export]
extern "C" fn idle_call_stop_or_retain_tick(stop_tick: bool) {
    if !admit(Entry::TickPolicy) || !progress(Entry::TickPolicy) {
        return;
    }

    let action = if stop_tick {
        TICK_STOP
    } else {
        // SAFETY: The helper queries the current CPU's retained NOHZ state.
        let stopped = unsafe { bindings::rust_helper_sched_idle_tick_stopped() };
        tick_policy(false, stopped)
    };
    if action == TICK_STOP {
        // SAFETY: The helper performs the retained idle tick-stop transition.
        unsafe { bindings::rust_helper_sched_idle_tick_stop() };
    } else {
        // SAFETY: The helper performs the retained idle tick-retain transition.
        unsafe { bindings::rust_helper_sched_idle_tick_retain() };
    }
    complete(Entry::TickPolicy);
}

fn finish_cpuidle_idle_call() {
    // SAFETY: The helper restores the polling invariant on the current CPU.
    unsafe { bindings::rust_helper_sched_idle_set_polling() };

    // SAFETY: The helper queries the current CPU's IRQ state.
    if unsafe { bindings::rust_helper_sched_idle_irqs_disabled() } {
        // SAFETY: The helper reports the detected invariant violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
        // SAFETY: Restore the invariant after the detected IRQ-state
        // violation, matching the retained idle contract.
        unsafe { bindings::rust_helper_sched_idle_local_irq_enable() };
    }
}

/// Runs the generic cpuidle selection and entry state machine.
#[export]
extern "C" fn cpuidle_idle_call(stop_tick: bool) {
    if !admit(Entry::CpuidleCall) || !progress(Entry::CpuidleCall) {
        return;
    }

    // SAFETY: The helper reads the initialized per-CPU cpuidle device.
    let dev = unsafe { bindings::rust_helper_sched_idle_cpuidle_device() };
    // SAFETY: The retained cpuidle query accepts the initialized device.
    let drv = unsafe { bindings::cpuidle_get_cpu_driver(dev) };
    // SAFETY: The helper applies the current CPU's reschedule invariant.
    let need = unsafe { bindings::rust_helper_sched_idle_need_resched() };
    if need {
        // SAFETY: The retained IRQ primitive restores the required state when
        // the idle loop is re-entered with work pending.
        unsafe { bindings::rust_helper_sched_idle_local_irq_enable() };
        complete(Entry::CpuidleCall);
        return;
    }

    // SAFETY: The retained cpuidle query covers the live driver and device.
    let unavailable = unsafe { bindings::cpuidle_not_available(drv, dev) };
    let plan = if unavailable {
        idle_plan(false, true, false, false, 0, 0, stop_tick, 0)
    } else {
        // SAFETY: The helper reads the initialized suspend-to-idle state.
        let s2idle = unsafe { bindings::rust_helper_sched_idle_idle_should_enter_s2idle() };
        if s2idle {
            // SAFETY: The helper applies the retained device QoS query only
            // when the retained s2idle condition has already selected this
            // branch.
            let qos_latency_us =
                unsafe { bindings::rust_helper_sched_idle_cpu_wakeup_latency_us() };
            idle_plan(false, false, true, false, 0, 0, stop_tick, qos_latency_us)
        } else {
            // SAFETY: cpuidle_not_available() was false, so the helper can
            // project the live device's forced-idle limit.
            let forced_latency =
                unsafe { bindings::rust_helper_sched_idle_forced_idle_latency(dev) };
            if forced_latency != 0 {
                idle_plan(false, false, false, true, forced_latency, 0, stop_tick, 0)
            } else {
                // SAFETY: cpuidle_not_available() was false, so the helper can
                // project the live driver's state count.
                let state_count =
                    unsafe { bindings::rust_helper_sched_idle_driver_state_count(drv) };
                idle_plan(false, false, false, false, 0, state_count, stop_tick, 0)
            }
        }
    };

    match plan.mode {
        PLAN_RETURN => {
            // SAFETY: A pending reschedule restores the required IRQ state.
            unsafe { bindings::rust_helper_sched_idle_local_irq_enable() };
        }
        PLAN_DEFAULT => {
            idle_call_stop_or_retain_tick(plan.stop_tick);
            // SAFETY: The retained default entry owns the physical
            // `__cpuidle` instruction and instrumentation boundary.
            unsafe { bindings::default_idle_call() };
            finish_cpuidle_idle_call();
        }
        PLAN_S2IDLE => {
            // SAFETY: Recheck the retained suspend-to-idle state exactly as
            // the original idle entry does before preparing its entry.
            let should_enter =
                unsafe { bindings::rust_helper_sched_idle_idle_should_enter_s2idle() };
            let mut max_latency_ns = plan.max_latency_ns;
            if should_enter {
                let entered =
                    // SAFETY: The driver and device are live cpuidle pointers.
                    unsafe { call_cpuidle_s2idle(drv, dev, max_latency_ns) };
                if entered > 0 {
                    finish_cpuidle_idle_call();
                    complete(Entry::CpuidleCall);
                    return;
                }
            } else {
                // SAFETY: Re-read the live device's forced-idle limit.
                max_latency_ns =
                    unsafe { bindings::rust_helper_sched_idle_forced_idle_latency(dev) };
            }

            // SAFETY: The helper performs the retained stop-tick transition.
            unsafe { bindings::rust_helper_sched_idle_tick_stop() };
            // SAFETY: The retained cpuidle query selects the deepest state
            // permitted by the live framework objects.
            let next_state =
                unsafe { bindings::cpuidle_find_deepest_state(drv, dev, max_latency_ns) };
            // SAFETY: The live cpuidle objects selected this permitted state.
            let _ = unsafe { call_cpuidle(drv, dev, next_state) };
            finish_cpuidle_idle_call();
        }
        PLAN_FORCED => {
            // SAFETY: The helper performs the retained stop-tick transition.
            unsafe { bindings::rust_helper_sched_idle_tick_stop() };
            // SAFETY: The retained cpuidle query selects the deepest state
            // within the device's forced limit.
            let next_state =
                unsafe { bindings::cpuidle_find_deepest_state(drv, dev, plan.max_latency_ns) };
            // SAFETY: The live cpuidle objects selected this permitted state.
            let _ = unsafe { call_cpuidle(drv, dev, next_state) };
            finish_cpuidle_idle_call();
        }
        PLAN_GOVERNOR => {
            let mut stop = plan.stop_tick;
            // SAFETY: The retained governor sees the live driver and device
            // and writes the selected tick-stop decision.
            let next_state = unsafe { bindings::cpuidle_select(drv, dev, &mut stop) };
            idle_call_stop_or_retain_tick(stop);
            // SAFETY: The selected state belongs to the live cpuidle framework.
            let entered = unsafe { call_cpuidle(drv, dev, next_state) };
            // SAFETY: The retained reflection callback consumes the entered
            // state of the live device.
            unsafe { bindings::cpuidle_reflect(dev, entered) };
            finish_cpuidle_idle_call();
        }
        PLAN_SINGLE => {
            idle_call_stop_or_retain_tick(plan.stop_tick);
            // SAFETY: The live cpuidle objects select their only state.
            let _ = unsafe { call_cpuidle(drv, dev, 0) };
            finish_cpuidle_idle_call();
        }
        _ => {
            // SAFETY: Restore the polling invariant if a malformed plan ever
            // escapes the closed decision set.
            unsafe { bindings::rust_helper_sched_idle_local_irq_enable() };
        }
    }
    complete(Entry::CpuidleCall);
}

/// Runs the generic idle loop until a task must be scheduled.
#[export]
extern "C" fn do_idle() {
    if !admit(Entry::DoIdle) || !progress(Entry::DoIdle) {
        return;
    }

    // SAFETY: The helper reads the current CPU under the retained scheduler
    // preemption rules.
    let cpu = unsafe { bindings::rust_helper_sched_idle_smp_processor_id() };
    // SAFETY: The helper applies the retained offline-CPU query.
    if unsafe { bindings::rust_helper_sched_idle_cpu_is_offline(cpu) } {
        // SAFETY: The retained IRQ primitive disables interrupts before the
        // terminal offline handoff.
        unsafe { bindings::rust_helper_sched_idle_local_irq_disable() };
        // SAFETY: The helper checks the idle exit invariant.
        if unsafe { bindings::rust_helper_sched_idle_need_resched() } {
            // SAFETY: The helper reports the detected invariant violation.
            unsafe { bindings::rust_helper_sched_idle_warn(true) };
        }
        // SAFETY: The retained hotplug callback reports the terminal CPU
        // state without taking a scheduler lock.
        unsafe { bindings::rust_helper_sched_idle_cpuhp_report_dead() };
        // SAFETY: The retained architecture hook does not return.
        unsafe { bindings::arch_cpu_idle_dead() };
    }

    // SAFETY: The retained scheduler load-balance primitive uses a valid CPU
    // number from the current CPU.
    unsafe { bindings::rust_helper_sched_idle_nohz_idle_balance(cpu) };
    // SAFETY: The helper publishes the current CPU's polling state.
    unsafe { bindings::rust_helper_sched_idle_set_polling() };
    // SAFETY: The helper starts the current CPU's retained idle tick state.
    unsafe { bindings::rust_helper_sched_idle_tick_enter() };

    let mut got_tick = false;
    loop {
        // SAFETY: The helper applies the current scheduler reschedule query.
        if unsafe { bindings::rust_helper_sched_idle_need_resched() } {
            break;
        }

        // SAFETY: The retained IRQ primitive closes the pre-entry gap before
        // the CPU idle instruction or cpuidle transition.
        unsafe { bindings::rust_helper_sched_idle_local_irq_disable() };
        // SAFETY: The retained architecture hook prepares the current CPU.
        unsafe { bindings::arch_cpu_idle_enter() };
        // SAFETY: The helper flushes the retained RCU NOHZ deferred wakeup.
        unsafe { bindings::rust_helper_sched_idle_rcu_nocb_flush() };

        // SAFETY: The helper projects the temporary polling control state.
        let force_poll = unsafe { bindings::rust_helper_sched_idle_force_poll_read() } != 0;
        // SAFETY: The retained tick query reports whether wakeup broadcast
        // work is already pending.
        let broadcast_pending =
            unsafe { bindings::rust_helper_sched_idle_tick_broadcast_expired() };
        if force_poll || broadcast_pending {
            // SAFETY: The helper restarts the retained idle tick before
            // entering the retained physical poll primitive.
            unsafe { bindings::rust_helper_sched_idle_tick_restart() };
            // SAFETY: The retained `__cpuidle` physical polling primitive
            // returns only after its wake or reschedule condition.
            unsafe { bindings::rust_helper_sched_idle_cpu_idle_poll() };
        } else {
            cpuidle_idle_call(got_tick);
        }
        // SAFETY: The helper reads whether the retained idle tick fired during
        // the completed entry.
        got_tick = unsafe { bindings::rust_helper_sched_idle_tick_got() };
        // SAFETY: The retained architecture hook finishes the current entry.
        unsafe { bindings::arch_cpu_idle_exit() };
    }

    // SAFETY: The helper propagates the pending reschedule into the retained
    // preemption representation.
    unsafe { bindings::rust_helper_sched_idle_preempt_set_need_resched() };
    // SAFETY: The helper completes the retained idle tick exit transition.
    unsafe { bindings::rust_helper_sched_idle_tick_exit() };
    // SAFETY: The helper clears polling before publishing pending scheduler
    // work.
    unsafe { bindings::rust_helper_sched_idle_clear_polling() };
    // SAFETY: The helper applies the ordering barrier required after clearing
    // polling.
    unsafe { bindings::rust_helper_sched_idle_smp_mb_after_atomic() };
    // SAFETY: The retained call-function flush runs outside RCU read-side
    // critical sections as required by its contract.
    unsafe { bindings::rust_helper_sched_idle_flush_smp_calls() };
    // SAFETY: The retained idle scheduler entry completes the pending
    // reschedule.
    unsafe { bindings::schedule_idle() };

    // `current` is sampled after schedule_idle(), as in the original entry.
    // SAFETY: The helper reads the current task after the schedule boundary.
    let current = unsafe { bindings::rust_helper_sched_idle_current() };
    // SAFETY: The retained livepatch query accepts the live current task.
    if unsafe { bindings::rust_helper_sched_idle_livepatch_pending(current) } {
        // SAFETY: The retained livepatch callback updates only the live
        // current task after the schedule boundary.
        unsafe { bindings::rust_helper_sched_idle_livepatch_update(current) };
    }
    complete(Entry::DoIdle);
}

/// Determines whether a program counter lies in the `__cpuidle` text range.
#[export]
extern "C" fn cpu_in_idle(pc: c_ulong) -> bool {
    if !admit(Entry::CpuInIdle) || !progress(Entry::CpuInIdle) {
        return false;
    }

    // SAFETY: The helpers project the linker-provided bounded text symbols.
    let start = unsafe { bindings::rust_helper_sched_idle_cpuidle_text_start() };
    // SAFETY: The helpers project the linker-provided bounded text symbols.
    let end = unsafe { bindings::rust_helper_sched_idle_cpuidle_text_end() };
    let inside = pc >= start && pc < end;
    complete(Entry::CpuInIdle);
    inside
}

/// Marks one injected-idle deadline complete and requests a reschedule.
///
/// # Safety
///
/// `timer` must point to the embedded timer of a live initialized injection
/// timer whose containing stack storage remains alive.
#[export]
unsafe extern "C" fn idle_inject_timer_fn(timer: *mut Hrtimer) -> bindings::hrtimer_restart {
    if !admit(Entry::InjectTimer) || !progress(Entry::InjectTimer) {
        return bindings::hrtimer_restart::HRTIMER_NORESTART;
    }

    // SAFETY: The caller supplies the embedded timer of a live injection
    // timer, and the retained layout defines the containing object.
    let it = unsafe { crate::container_of!(timer, bindings::rust_sched_idle_inject_timer, timer) };
    // SAFETY: The callback has exclusive completion ownership of this timer.
    unsafe { write_volatile(addr_of_mut!((*it).done), 1) };
    // SAFETY: The helper marks the current task for rescheduling.
    unsafe { bindings::rust_helper_sched_idle_set_current_need_resched() };
    complete(Entry::InjectTimer);
    bindings::hrtimer_restart::HRTIMER_NORESTART
}

/// Runs a constrained kernel thread in the deepest permitted idle state for
/// the requested duration.
///
/// # Safety
///
/// The caller must be a pinned FIFO worker with `PF_KTHREAD`,
/// `PF_NO_SETAFFINITY`, and no user address space, and must provide a nonzero
/// duration.
#[export]
unsafe extern "C" fn play_idle_precise(duration_ns: u64, latency_ns: u64) {
    if !admit(Entry::Play) || !progress(Entry::Play) {
        return;
    }

    // SAFETY: The helper returns the live current task for the validation and
    // bounded injection lifetime below.
    let task = unsafe { bindings::rust_helper_sched_idle_current() };
    // SAFETY: The retained layout projection reads the live current task.
    let state = unsafe { bindings::rust_helper_sched_idle_task_snapshot(task) };
    let violations = play_violations(&state, duration_ns);
    if violations & PLAY_POLICY != 0 {
        // SAFETY: Report the first retained precondition violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
    }
    if violations & PLAY_AFFINITY != 0 {
        // SAFETY: Report the retained single-CPU precondition violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
    }
    if violations & PLAY_KTHREAD != 0 {
        // SAFETY: Report the retained kernel-thread precondition violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
    }
    if violations & PLAY_NO_SETAFFINITY != 0 {
        // SAFETY: Report the retained affinity-lock precondition violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
    }
    if violations & PLAY_DURATION != 0 {
        // SAFETY: Report the retained duration precondition violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
    }
    if violations & PLAY_MM != 0 {
        // SAFETY: Report the retained address-space precondition violation.
        unsafe { bindings::rust_helper_sched_idle_warn(true) };
    }

    // SAFETY: The retained RCU check verifies sleep legality before the idle
    // section begins.
    unsafe { bindings::rust_helper_sched_idle_rcu_sleep_check() };
    // SAFETY: The helper disables preemption for the bounded idle lifetime.
    unsafe { bindings::rust_helper_sched_idle_preempt_disable() };
    // SAFETY: The helper marks this task as idle for the bounded lifetime.
    unsafe { bindings::rust_helper_sched_idle_task_set_flags(task, state.flags | PF_IDLE) };
    // SAFETY: The retained cpuidle override applies for this bounded idle
    // lifetime.
    unsafe { bindings::cpuidle_use_deepest_state(latency_ns) };

    // Initialize this local hrtimer storage before any callback or field read.
    let mut timer_storage =
        core::mem::MaybeUninit::<bindings::rust_sched_idle_inject_timer>::uninit();
    let timer = timer_storage.as_mut_ptr();
    // SAFETY: The done field has exclusive ownership before timer start.
    unsafe { write_volatile(addr_of_mut!((*timer).done), 0) };
    // SAFETY: The helper initializes the embedded stack hrtimer with the
    // direct Rust callback and retained timer configuration.
    unsafe {
        bindings::rust_helper_sched_idle_inject_timer_setup(timer, Some(idle_inject_timer_fn))
    };
    // SAFETY: Duration is finite and nonzero, and the timer storage stays
    // live until the callback completes the loop below.
    unsafe { bindings::rust_helper_sched_idle_inject_timer_start(timer, duration_ns) };

    loop {
        // SAFETY: The callback has exclusive publication ownership of the
        // initialized timer's completion flag.
        if unsafe { read_volatile(addr_of!((*timer).done)) } != 0 {
            break;
        }
        do_idle();
    }

    // SAFETY: The retained cpuidle override ends with the bounded lifetime.
    unsafe { bindings::cpuidle_use_deepest_state(0) };
    // Re-read task flags so an interrupt-time flag update during the bounded
    // idle interval is preserved while only `PF_IDLE` is cleared.
    // SAFETY: The retained layout projection reads the live current task.
    let current = unsafe { bindings::rust_helper_sched_idle_task_snapshot(task) };
    // SAFETY: Clear only the bounded idle marker from the current live flags.
    unsafe { bindings::rust_helper_sched_idle_task_set_flags(task, current.flags & !PF_IDLE) };
    // SAFETY: The helper folds a pending reschedule before re-enabling
    // preemption.
    unsafe { bindings::rust_helper_sched_idle_preempt_fold_need_resched() };
    // SAFETY: The helper ends the retained preemption-disabled section.
    unsafe { bindings::rust_helper_sched_idle_preempt_enable() };
    complete(Entry::Play);
}

/// Starts the permanent idle loop for a newly online CPU.
///
/// # Safety
///
/// The caller must be the CPU's idle startup context and enter with a valid
/// hotplug state.
#[export]
unsafe extern "C" fn cpu_startup_entry(state: bindings::cpuhp_state) -> ! {
    record(Entry::Startup, STAGE_ENTRY);
    record(Entry::Startup, STAGE_PROGRESS);

    // SAFETY: The helper returns the live current idle startup task.
    let task = unsafe { bindings::rust_helper_sched_idle_current() };
    // SAFETY: The retained layout projection reads the live current task.
    let current = unsafe { bindings::rust_helper_sched_idle_task_snapshot(task) };
    // SAFETY: Mark the permanent idle task before architecture startup begins.
    unsafe { bindings::rust_helper_sched_idle_task_set_flags(task, current.flags | PF_IDLE) };
    // SAFETY: The retained architecture hook prepares this CPU for idle entry.
    unsafe { bindings::arch_cpu_idle_prepare() };
    // SAFETY: The retained hotplug transition publishes this CPU online before
    // the permanent idle loop begins.
    unsafe { bindings::rust_helper_sched_idle_cpuhp_online_idle(state) };

    loop {
        do_idle();
    }
}

/// Keeps an idle task on its assigned CPU.
///
/// # Safety
///
/// `task` must be a live task and remain valid during the query.
#[export]
unsafe extern "C" fn select_task_rq_idle(
    task: *mut TaskStruct,
    cpu: c_int,
    _flags: c_int,
) -> c_int {
    if !admit(Entry::SelectRq) || !progress(Entry::SelectRq) {
        return cpu;
    }

    // SAFETY: The caller supplies a live task pointer.
    let selected = unsafe { bindings::rust_helper_sched_idle_task_cpu(task) } as c_int;
    complete(Entry::SelectRq);
    selected
}

/// Reports an impossible attempt to balance an idle runqueue.
///
/// # Safety
///
/// The caller must hold the normal runqueue lock and provide live runqueue
/// storage for the retained warning boundary.
#[export]
unsafe extern "C" fn balance_idle(_rq: *mut Rq, _rf: *mut RqFlags) -> c_int {
    if !admit(Entry::Balance) || !progress(Entry::Balance) {
        return 0;
    }

    // SAFETY: The retained warning primitive preserves the original invariant
    // report for this impossible callback.
    unsafe { bindings::rust_helper_sched_idle_warn(true) };
    complete(Entry::Balance);
    1
}

/// Accepts every runnable task as preempting an idle task.
///
/// # Safety
///
/// `rq` must be the live runqueue whose lock is held by the scheduler caller.
#[export]
unsafe extern "C" fn wakeup_preempt_idle(rq: *mut Rq, _task: *mut TaskStruct, _flags: c_int) {
    if !admit(Entry::WakePreempt) || !progress(Entry::WakePreempt) {
        return;
    }

    // SAFETY: The retained scheduler entry marks the locked runqueue for
    // rescheduling.
    unsafe { bindings::resched_curr(rq) };
    complete(Entry::WakePreempt);
}

/// Completes idle runtime accounting and idle exit publication.
///
/// # Safety
///
/// `rq`, `prev`, and `next` must be live scheduler objects under the retained
/// runqueue lock or transition ownership.
#[export]
unsafe extern "C" fn put_prev_task_idle(
    rq: *mut Rq,
    _prev: *mut TaskStruct,
    _next: *mut TaskStruct,
) {
    if !admit(Entry::PutPrev) || !progress(Entry::PutPrev) {
        return;
    }

    // SAFETY: The runqueue remains live under the caller's scheduler lock.
    unsafe { update_curr_idle(rq) };
    // SAFETY: The helper queries the retained SCX activation state.
    if unsafe { bindings::rust_helper_sched_idle_scx_enabled() } {
        // SAFETY: The idle class has exclusive transition ownership here.
        unsafe { bindings::rust_helper_sched_idle_scx_update(rq, false, true) };
    }
    // SAFETY: The retained scheduler completion callback consumes the locked
    // live runqueue.
    unsafe { bindings::update_rq_avg_idle(rq) };
    complete(Entry::PutPrev);
}

/// Publishes the idle task as the current runqueue task.
///
/// # Safety
///
/// `rq` and `next` must be live scheduler objects under the caller's retained
/// runqueue lock or transition ownership.
#[export]
unsafe extern "C" fn set_next_task_idle(rq: *mut Rq, next: *mut TaskStruct, _first: bool) {
    if !admit(Entry::SetNext) || !progress(Entry::SetNext) {
        return;
    }

    // SAFETY: The helper updates retained idle-core state for the locked
    // runqueue when the architecture supports SMT.
    unsafe { bindings::rust_helper_sched_idle_update_idle_core(rq) };
    // SAFETY: The helper queries the retained SCX activation state.
    if unsafe { bindings::rust_helper_sched_idle_scx_enabled() } {
        // SAFETY: The idle class has exclusive transition ownership here.
        unsafe { bindings::rust_helper_sched_idle_scx_update(rq, true, true) };
    }
    // SAFETY: The helper applies the retained scheduler-statistics update.
    unsafe { bindings::rust_helper_sched_idle_account_goidle(rq) };
    // SAFETY: The helper projects the live idle task's embedded entity.
    let se = unsafe { bindings::rust_helper_sched_idle_task_se(next) };
    // SAFETY: The helper reads the locked runqueue's task clock.
    let now = unsafe { bindings::rust_helper_sched_idle_rq_clock_task(rq) };
    // SAFETY: Transition ownership grants exclusive update of the idle
    // entity's execution start.
    unsafe { core::ptr::write(addr_of_mut!((*se).exec_start), now) };
    // SAFETY: The helper accounts the retained lost-idle PELT clock when the
    // locked runqueue becomes idle.
    unsafe { bindings::rust_helper_sched_idle_update_rq_clock_pelt(rq) };
    complete(Entry::SetNext);
}

/// Selects the idle task for the runqueue, notifying SCX only for an
/// idle-to-idle re-pick.
///
/// # Safety
///
/// `rq` must be a live runqueue under the scheduler pick ownership.
#[export]
unsafe extern "C" fn pick_task_idle(rq: *mut Rq, _rf: *mut RqFlags) -> *mut TaskStruct {
    if !admit(Entry::Pick) || !progress(Entry::Pick) {
        return core::ptr::null_mut();
    }

    // SAFETY: The caller supplies a live runqueue pointer.
    let curr = unsafe { bindings::rust_helper_sched_idle_rq_curr(rq) };
    // SAFETY: The helper queries the retained SCX activation state.
    if unsafe { bindings::rust_helper_sched_idle_scx_enabled() } {
        // SAFETY: The retained query checks whether the live current task is
        // an idle task.
        if unsafe { bindings::rust_helper_sched_idle_is_idle_task(curr) } {
            // SAFETY: This is an idle-to-idle re-pick, so notify SCX without
            // duplicating the real transition.
            unsafe { bindings::rust_helper_sched_idle_scx_update(rq, true, false) };
        }
    }
    // SAFETY: The helper projects the live runqueue's idle task pointer.
    let idle = unsafe { bindings::rust_helper_sched_idle_rq_idle(rq) };
    complete(Entry::Pick);
    idle
}

/// Reports an illegal dequeue of an idle task.
///
/// # Safety
///
/// `rq` must be the live runqueue whose lock is held by the scheduler caller.
#[export]
unsafe extern "C" fn dequeue_task_idle(rq: *mut Rq, _task: *mut TaskStruct, _flags: c_int) -> bool {
    if !admit(Entry::Dequeue) || !progress(Entry::Dequeue) {
        return true;
    }

    // SAFETY: The helper releases the locked runqueue and restores IRQs for
    // the retained diagnostic stack dump.
    unsafe { bindings::rust_helper_sched_idle_rq_unlock_irq(rq) };
    // SAFETY: The retained diagnostic primitive prints the invariant failure
    // and dumps the stack after the lock and IRQ release.
    unsafe { bindings::rust_helper_sched_idle_bad_dequeue() };
    // SAFETY: The helper reacquires the live runqueue and disables IRQs before
    // returning to the scheduler caller.
    unsafe { bindings::rust_helper_sched_idle_rq_lock_irq(rq) };
    complete(Entry::Dequeue);
    true
}

/// Accounts the idle task on a scheduler tick.
///
/// # Safety
///
/// `rq` must be the live target runqueue and `curr` must be its idle task.
#[export]
unsafe extern "C" fn task_tick_idle(rq: *mut Rq, _curr: *mut TaskStruct, _queued: c_int) {
    if !admit(Entry::TaskTick) || !progress(Entry::TaskTick) {
        return;
    }

    // SAFETY: The caller supplies the live target runqueue and idle task.
    unsafe { update_curr_idle(rq) };
    complete(Entry::TaskTick);
}

/// Reports an impossible transition to the idle scheduling class.
///
/// # Safety
///
/// The caller must hold scheduler transition ownership for the live
/// runqueue.
#[export]
unsafe extern "C" fn switching_to_idle(_rq: *mut Rq, _task: *mut TaskStruct) {
    if !admit(Entry::Switching) || !progress(Entry::Switching) {
        return;
    }

    // SAFETY: The retained fatal primitive enforces the scheduler invariant.
    unsafe { bindings::rust_helper_sched_idle_bug() };
}

/// Rejects an idle-task priority change after the runqueue lock is owned.
///
/// # Safety
///
/// `task` must be the live idle task in `rq` under transition ownership.
#[export]
unsafe extern "C" fn prio_changed_idle(_rq: *mut Rq, task: *mut TaskStruct, oldprio: u64) {
    if !admit(Entry::Prio) || !progress(Entry::Prio) {
        return;
    }

    // SAFETY: The helper projects the live task's retained priority.
    let prio = unsafe { bindings::rust_helper_sched_idle_task_prio(task) };
    if prio as u64 == oldprio {
        complete(Entry::Prio);
        return;
    }
    // SAFETY: The retained fatal primitive enforces the unchanged-priority
    // invariant for idle tasks.
    unsafe { bindings::rust_helper_sched_idle_bug() };
}

/// Accounts elapsed execution time for the current runqueue's idle task.
///
/// # Safety
///
/// `rq` must be the live target runqueue under its retained scheduler lock or
/// remote-tick ownership.
#[export]
unsafe extern "C" fn update_curr_idle(rq: *mut Rq) {
    if !admit(Entry::UpdateCurr) || !progress(Entry::UpdateCurr) {
        return;
    }

    // SAFETY: The helper projects the live runqueue's idle task.
    let idle = unsafe { bindings::rust_helper_sched_idle_rq_idle(rq) };
    // SAFETY: The helper projects the idle task's embedded scheduler entity.
    let se = unsafe { bindings::rust_helper_sched_idle_task_se(idle) };
    // SAFETY: The helper reads the target runqueue's retained task clock.
    let now = unsafe { bindings::rust_helper_sched_idle_rq_clock_task(rq) };
    // SAFETY: The scheduler lock or remote-tick owner grants read access to
    // the entity's execution start.
    let exec_start = unsafe { core::ptr::read(addr_of!((*se).exec_start)) };

    let Some(delta) = exec_delta(now, exec_start) else {
        complete(Entry::UpdateCurr);
        return;
    };

    // SAFETY: The caller's retained scheduler ownership grants exclusive
    // update of the entity's execution start.
    unsafe { core::ptr::write(addr_of_mut!((*se).exec_start), now) };
    // SAFETY: The retained fair-server accounting consumes the positive idle
    // execution interval.
    unsafe { bindings::rust_helper_sched_idle_dl_server_fair(rq, delta) };
    // SAFETY: The helper queries whether the extended scheduler server exists.
    if unsafe { bindings::rust_helper_sched_idle_dl_server_ext_enabled() } {
        // SAFETY: The retained extended-server accounting consumes the same
        // positive idle interval after the fair server.
        unsafe { bindings::rust_helper_sched_idle_dl_server_ext(rq, delta) };
    }
    complete(Entry::UpdateCurr);
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Returns the validation failures for one synthetic idle-injection task.
#[export]
extern "C" fn rust_sched_idle_state_test_play_plan(
    state: *const TaskSnapshot,
    duration_ns: u64,
) -> u32 {
    if state.is_null() {
        return u32::MAX;
    }
    // SAFETY: The caller provides readable synthetic snapshot storage.
    play_violations(unsafe { &*state }, duration_ns)
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Computes one cpuidle idle-entry plan from synthetic inputs.
#[export]
extern "C" fn rust_sched_idle_state_test_plan(
    need_resched: bool,
    unavailable: bool,
    s2idle: bool,
    forced_latency: bool,
    forced_latency_ns: u64,
    state_count: c_int,
    stop_tick: bool,
    qos_latency_us: c_int,
) -> bindings::rust_sched_idle_plan {
    let plan = idle_plan(
        need_resched,
        unavailable,
        s2idle,
        forced_latency,
        forced_latency_ns,
        state_count,
        stop_tick,
        qos_latency_us,
    );
    bindings::rust_sched_idle_plan {
        mode: plan.mode,
        stop_tick: plan.stop_tick,
        max_latency_ns: plan.max_latency_ns,
    }
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Computes the tick action for one synthetic stop/stopped state.
#[export]
extern "C" fn rust_sched_idle_state_test_tick_policy(stop_tick: bool, stopped: bool) -> u32 {
    tick_policy(stop_tick, stopped)
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Computes one idle execution delta from synthetic clock values.
#[export]
extern "C" fn rust_sched_idle_state_test_delta(
    now: u64,
    exec_start: u64,
) -> bindings::rust_sched_idle_delta {
    let delta = now.wrapping_sub(exec_start) as i64;
    bindings::rust_sched_idle_delta {
        positive: delta > 0,
        delta,
    }
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Resets focused counters and injected failure state.
#[export]
extern "C" fn rust_sched_idle_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Arms one synthetic or direct-entry failure.
#[export]
extern "C" fn rust_sched_idle_state_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_sched_idle_state_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_sched_idle_state_test_count(entry: u32, stage: u32) -> u32 {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or consumed count remains.
#[export]
extern "C" fn rust_sched_idle_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAILURES.load(Ordering::Acquire) == 0
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
fn exercise_synthetic(entry: Entry) {
    if !admit(entry) || !progress(entry) {
        return;
    }
    complete(entry);
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry` before this
/// call. The focused path returns before it dereferences any argument.
#[export]
unsafe extern "C" fn rust_sched_idle_state_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };
    let mut timer = core::mem::MaybeUninit::<bindings::rust_sched_idle_inject_timer>::uninit();

    // SAFETY: The caller arms an entry or progress failure. Every direct path
    // below returns before consuming its arguments or mutating state when
    // that failure is consumed.
    unsafe {
        match entry {
            Entry::State => sched_idle_set_state(core::ptr::null_mut()),
            Entry::PollCtrl => cpu_idle_poll_ctrl(true),
            Entry::CallS2Idle => {
                let _ = call_cpuidle_s2idle(core::ptr::null_mut(), core::ptr::null_mut(), 0);
            }
            Entry::Call => {
                let _ = call_cpuidle(core::ptr::null_mut(), core::ptr::null_mut(), 0);
            }
            Entry::TickPolicy => idle_call_stop_or_retain_tick(false),
            Entry::CpuidleCall => cpuidle_idle_call(false),
            Entry::DoIdle => do_idle(),
            Entry::CpuInIdle => {
                let _ = cpu_in_idle(0);
            }
            Entry::InjectTimer => {
                let _ = idle_inject_timer_fn(addr_of_mut!((*timer.as_mut_ptr()).timer));
            }
            Entry::Play => play_idle_precise(1, 0),
            Entry::Startup => exercise_synthetic(entry),
            Entry::SelectRq => {
                let _ = select_task_rq_idle(core::ptr::null_mut(), 0, 0);
            }
            Entry::Balance => {
                let _ = balance_idle(core::ptr::null_mut(), core::ptr::null_mut());
            }
            Entry::WakePreempt => {
                wakeup_preempt_idle(core::ptr::null_mut(), core::ptr::null_mut(), 0);
            }
            Entry::PutPrev => {
                put_prev_task_idle(
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                );
            }
            Entry::SetNext => {
                set_next_task_idle(core::ptr::null_mut(), core::ptr::null_mut(), false);
            }
            Entry::Pick => {
                let _ = pick_task_idle(core::ptr::null_mut(), core::ptr::null_mut());
            }
            Entry::Dequeue => {
                let _ = dequeue_task_idle(core::ptr::null_mut(), core::ptr::null_mut(), 0);
            }
            Entry::TaskTick => {
                task_tick_idle(core::ptr::null_mut(), core::ptr::null_mut(), 0);
            }
            Entry::Switching => {
                switching_to_idle(core::ptr::null_mut(), core::ptr::null_mut());
            }
            Entry::Prio => {
                prio_changed_idle(core::ptr::null_mut(), core::ptr::null_mut(), 0);
            }
            Entry::UpdateCurr => update_curr_idle(core::ptr::null_mut()),
        }
    }
}

#[cfg(CONFIG_SCHED_IDLE_STATE_KUNIT_TEST)]
/// Exercises every direct-entry stage path with synthetic state.
#[export]
extern "C" fn rust_sched_idle_state_test_observe_all() {
    for value in 1..=22 {
        if let Some(entry) = Entry::from_u32(value) {
            observe_synthetic(entry);
        }
    }
}
