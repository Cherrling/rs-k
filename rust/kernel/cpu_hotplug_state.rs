// SPDX-License-Identifier: GPL-2.0-only

//! Native CPU hotplug state.
//!
//! Rust owns hotplug admission, target selection, state increments and
//! decrements, empty-step skipping, callback selection, multi-instance
//! rollback, BP and AP handoff, teardown order, installation rollback, dead and
//! starting publication, and final online completion. C retains layout,
//! CPU-mask, lock, completion, stop-machine, IRQ, architecture, scheduler,
//! RCU, tick, lockdep, task, wakeup, tracepoint, diagnostic, and fallback
//! boundaries.

// This is a narrow C FFI boundary over retained hotplug state layouts.
#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::ref_as_ptr)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_void};
use core::ptr;
use macros::export;

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type CpuhpState = bindings::cpuhp_cpu_state;
type HlistNode = bindings::hlist_node;
type TaskStruct = bindings::task_struct;
type SingleCallback = unsafe extern "C" fn(c_uint) -> c_int;
type MultiCallback = unsafe extern "C" fn(c_uint, *mut HlistNode) -> c_int;

const CPUHP_INVALID: c_int = bindings::cpuhp_state_CPUHP_INVALID;
const CPUHP_OFFLINE: c_int = bindings::cpuhp_state_CPUHP_OFFLINE;
const CPUHP_BRINGUP_CPU: c_int = bindings::cpuhp_state_CPUHP_BRINGUP_CPU;
const CPUHP_AP_IDLE_DEAD: c_int = bindings::cpuhp_state_CPUHP_AP_IDLE_DEAD;
const CPUHP_AP_OFFLINE: c_int = bindings::cpuhp_state_CPUHP_AP_OFFLINE;
const CPUHP_AP_ONLINE: c_int = bindings::cpuhp_state_CPUHP_AP_ONLINE;
const CPUHP_TEARDOWN_CPU: c_int = bindings::cpuhp_state_CPUHP_TEARDOWN_CPU;
const CPUHP_AP_ONLINE_IDLE: c_int = bindings::cpuhp_state_CPUHP_AP_ONLINE_IDLE;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);

const STAGE_ENTRY: u32 = bindings::RUST_CPU_HOTPLUG_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_CPU_HOTPLUG_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_CPU_HOTPLUG_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_CPU_HOTPLUG_TEST_STAGE_COMPLETE;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    NextState = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_NEXT_STATE,
    InvokeCallback = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_CALLBACK,
    InvokeApCallback = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_AP_CALLBACK,
    KickAp = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_KICK_AP,
    KickApWork = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_KICK_AP_WORK,
    ThreadFun = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_THREAD_FUN,
    UpCallbacks = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_UP_CALLBACKS,
    DownCallbacks = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_DOWN_CALLBACKS,
    IssueCall = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_ISSUE_CALL,
    RollbackInstall = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_ROLLBACK_INSTALL,
    CpuUp = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_UP,
    CpuDown = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_DOWN,
    TakeCpuDown = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_TAKE_CPU_DOWN,
    TakedownCpu = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_TAKEDOWN_CPU,
    ReportIdleDead = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_REPORT_IDLE_DEAD,
    NotifyCpuStarting = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_NOTIFY_CPU_STARTING,
    OnlineIdle = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_ONLINE_IDLE,
    InvokeRange = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_RANGE,
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(entry: u32) -> Option<Self> {
        match entry {
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_NEXT_STATE => Some(Self::NextState),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_CALLBACK => Some(Self::InvokeCallback),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_AP_CALLBACK => {
                Some(Self::InvokeApCallback)
            }
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_KICK_AP => Some(Self::KickAp),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_KICK_AP_WORK => Some(Self::KickApWork),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_THREAD_FUN => Some(Self::ThreadFun),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_UP_CALLBACKS => Some(Self::UpCallbacks),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_DOWN_CALLBACKS => Some(Self::DownCallbacks),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_ISSUE_CALL => Some(Self::IssueCall),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_ROLLBACK_INSTALL => Some(Self::RollbackInstall),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_UP => Some(Self::CpuUp),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_CPU_DOWN => Some(Self::CpuDown),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_TAKE_CPU_DOWN => Some(Self::TakeCpuDown),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_TAKEDOWN_CPU => Some(Self::TakedownCpu),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_REPORT_IDLE_DEAD => Some(Self::ReportIdleDead),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_NOTIFY_CPU_STARTING => {
                Some(Self::NotifyCpuStarting)
            }
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_ONLINE_IDLE => Some(Self::OnlineIdle),
            bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_INVOKE_RANGE => Some(Self::InvokeRange),
            _ => None,
        }
    }

    fn index(self) -> usize {
        self as usize - 1
    }
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_CPU_HOTPLUG_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static MULTI_STARTUPS: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
static MULTI_TEARDOWNS: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = entry.index() * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !capture_matches()
        || FAIL_TASK.load(Ordering::Relaxed) != current_task_address()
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

#[cfg(not(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST))]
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

#[derive(Clone, Copy)]
struct Step {
    startup_single: Option<SingleCallback>,
    teardown_single: Option<SingleCallback>,
    startup_multi: Option<MultiCallback>,
    teardown_multi: Option<MultiCallback>,
    multi_instance: bool,
}

fn step_empty(bringup: bool, step: Step) -> bool {
    if step.multi_instance {
        if bringup {
            step.startup_multi.is_none()
        } else {
            step.teardown_multi.is_none()
        }
    } else if bringup {
        step.startup_single.is_none()
    } else {
        step.teardown_single.is_none()
    }
}

fn is_ap_state(state: c_int) -> bool {
    state > CPUHP_BRINGUP_CPU && state != CPUHP_TEARDOWN_CPU
}

fn is_atomic_state(state: c_int) -> bool {
    (CPUHP_AP_IDLE_DEAD..CPUHP_AP_ONLINE).contains(&state)
}

fn sync_dying(cpu: c_uint, bringup: bool) {
    let dying = !bringup;
    if unsafe { cpu_dying(cpu) } != dying {
        unsafe { set_cpu_dying(cpu, dying) };
    }
}

fn set_state(cpu: c_uint, st: *mut CpuhpState, target: c_int) -> c_int {
    let state = unsafe { &mut *st };
    let prev_state = state.state;
    let bringup = state.state < target;

    state.rollback = false;
    state.last = ptr::null_mut();
    state.target = target;
    state.single = false;
    state.bringup = bringup;
    sync_dying(cpu, bringup);

    prev_state
}

fn reset_state(cpu: c_uint, st: *mut CpuhpState, prev_state: c_int) {
    let state = unsafe { &mut *st };
    let bringup = !state.bringup;

    state.target = prev_state;
    if state.rollback {
        return;
    }

    state.rollback = true;
    if state.last.is_null() {
        if state.bringup {
            state.state -= 1;
        } else {
            state.state += 1;
        }
    }

    state.bringup = bringup;
    sync_dying(cpu, bringup);
}

fn kick_ap_wait(st: *mut CpuhpState) {
    let single = unsafe { (*st).single };
    let current = unsafe { (*st).state };
    let target = unsafe { (*st).target };
    if !single && current == target {
        return;
    }

    unsafe { (*st).result = 0 };
    unsafe { smp_mb() };
    unsafe { (*st).should_run = true };
    let thread = unsafe { (*st).thread };
    unsafe { wake_process(thread) };
    let bringup = unsafe { (*st).bringup };
    unsafe { wait_ap(st, bringup) };
}

fn kick_ap_state(cpu: c_uint, st: *mut CpuhpState, target: c_int) -> c_int {
    let prev_state = set_state(cpu, st, target);
    kick_ap_wait(st);
    let ret = unsafe { (*st).result };
    if ret != 0 {
        reset_state(cpu, st, prev_state);
        kick_ap_wait(st);
    }
    ret
}

unsafe fn per_cpu_state(cpu: c_uint) -> *mut CpuhpState {
    unsafe { bindings::rust_helper_cpu_hotplug_state_per_cpu_state(cpu) }
}

unsafe fn this_cpu_state() -> *mut CpuhpState {
    unsafe { bindings::rust_helper_cpu_hotplug_state_this_cpu_state() }
}

unsafe fn step_metadata(state: c_int) -> Step {
    Step {
        startup_single: unsafe {
            bindings::rust_helper_cpu_hotplug_state_step_startup_single(state)
        },
        teardown_single: unsafe {
            bindings::rust_helper_cpu_hotplug_state_step_teardown_single(state)
        },
        startup_multi: unsafe { bindings::rust_helper_cpu_hotplug_state_step_startup_multi(state) },
        teardown_multi: unsafe {
            bindings::rust_helper_cpu_hotplug_state_step_teardown_multi(state)
        },
        multi_instance: unsafe {
            bindings::rust_helper_cpu_hotplug_state_step_multi_instance(state)
        },
    }
}

unsafe fn first_node(state: c_int) -> *mut HlistNode {
    unsafe { bindings::rust_helper_cpu_hotplug_state_step_first_node(state) }
}

unsafe fn cpuhp_lock_acquire(bringup: bool) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpuhp_lock_acquire(bringup) };
}

unsafe fn cpuhp_lock_release(bringup: bool) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpuhp_lock_release(bringup) };
}

unsafe fn lockdep_cpus_acquire() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_lockdep_cpus_acquire() };
}

unsafe fn lockdep_cpus_release() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_lockdep_cpus_release() };
}

unsafe fn wait_ap(st: *mut CpuhpState, bringup: bool) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_wait_ap_thread(st, bringup);
    }
}

unsafe fn complete_ap(st: *mut CpuhpState, bringup: bool) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_complete_ap_thread(st, bringup);
    }
}

unsafe fn trace_enter(cpu: c_uint, target: c_int, state: c_int, callback: SingleCallback) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_trace_enter(cpu, target, state, Some(callback));
    }
}

unsafe fn trace_multi_enter(
    cpu: c_uint,
    target: c_int,
    state: c_int,
    callback: MultiCallback,
    node: *mut HlistNode,
) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_trace_multi_enter(
            cpu,
            target,
            state,
            Some(callback),
            node,
        );
    }
}

unsafe fn trace_exit(cpu: c_uint, state: c_int, step_state: c_int, ret: c_int) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_trace_exit(cpu, state, step_state, ret);
    }
}

unsafe fn bp_sync_dead(cpu: c_uint) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_bp_sync_dead(cpu) };
}

unsafe fn complete_idle_dead(st: *mut CpuhpState) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_complete_idle_dead(st) };
}

unsafe fn ap_update_sync_online() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_ap_update_sync_online() };
}

unsafe fn stop_machine_take_cpu_down(cpu: c_uint) -> c_int {
    unsafe { bindings::rust_helper_cpu_hotplug_state_stop_machine_take_cpu_down(cpu) }
}

unsafe fn report_debug(cpu: c_uint, bringup: bool, ret: c_int, state: c_int) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_report_debug(cpu, bringup, ret, state);
    }
}

unsafe fn report_nofail(cpu: c_uint, bringup: bool, state: c_int, err: c_int) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_report_nofail(cpu, bringup, state, err);
    }
}

unsafe fn report_dead_callback(cpu: c_uint) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_report_dead_callback(cpu) };
}

unsafe fn warn_once(condition: bool) -> bool {
    unsafe { bindings::rust_helper_cpu_hotplug_state_warn_once(condition) }
}

unsafe fn warn(condition: bool) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_warn(condition) };
}

unsafe fn bug(condition: bool) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_bug(condition) };
}

unsafe fn smp_mb() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_smp_mb() };
}

unsafe fn wake_process(task: *mut TaskStruct) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_wake_process(task) };
}

unsafe fn cpu_online(cpu: c_uint) -> bool {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpu_online(cpu) }
}

unsafe fn cpu_present(cpu: c_uint) -> bool {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpu_present(cpu) }
}

unsafe fn cpu_dying(cpu: c_uint) -> bool {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpu_dying(cpu) }
}

unsafe fn set_cpu_dying(cpu: c_uint, dying: bool) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_set_cpu_dying(cpu, dying);
    }
}

unsafe fn num_online_cpus() -> c_uint {
    unsafe { bindings::rust_helper_cpu_hotplug_state_num_online_cpus() }
}

unsafe fn housekeeping_online() -> bool {
    unsafe { bindings::rust_helper_cpu_hotplug_state_housekeeping_online() }
}

unsafe fn cpus_write_lock() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpus_write_lock() };
}

unsafe fn cpus_write_unlock() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpus_write_unlock() };
}

unsafe fn arch_smt_update() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_arch_smt_update() };
}

unsafe fn set_tasks_frozen(frozen: c_int) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_set_tasks_frozen(frozen) };
}

unsafe fn prepare_idle(cpu: c_uint) -> c_int {
    unsafe { bindings::rust_helper_cpu_hotplug_state_prepare_idle(cpu) }
}

unsafe fn current_cpu() -> c_uint {
    unsafe { bindings::rust_helper_cpu_hotplug_state_current_cpu() }
}

unsafe fn cpu_disable() -> c_int {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpu_disable() }
}

unsafe fn stop_machine_park(cpu: c_uint) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_stop_machine_park(cpu) };
}

unsafe fn kthread_park(task: *mut TaskStruct) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_kthread_park(task) };
}

unsafe fn kthread_unpark(task: *mut TaskStruct) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_kthread_unpark(task) };
}

unsafe fn irq_lock_sparse() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_irq_lock_sparse() };
}

unsafe fn irq_unlock_sparse() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_irq_unlock_sparse() };
}

unsafe fn broadcast_tick_pull(cpu: c_uint) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_broadcast_tick_pull(cpu);
    }
}

unsafe fn cpu_die(cpu: c_uint) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_cpu_die(cpu) };
}

unsafe fn lockdep_cleanup_dead_cpu(cpu: c_uint) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_lockdep_cleanup_dead_cpu(cpu);
    }
}

unsafe fn rcutree_migrate_callbacks(cpu: c_uint) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_rcutree_migrate_callbacks(cpu);
    }
}

unsafe fn tick_assert_timekeeping_handover() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_tick_assert_timekeeping_handover() };
}

unsafe fn rcutree_report_cpu_dead() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_rcutree_report_cpu_dead() };
}

unsafe fn rcutree_report_cpu_starting(cpu: c_uint) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_rcutree_report_cpu_starting(cpu);
    }
}

unsafe fn set_booted_once(cpu: c_uint) {
    unsafe { bindings::rust_helper_cpu_hotplug_state_set_booted_once(cpu) };
}

unsafe fn stop_machine_unpark(cpu: c_uint) {
    unsafe {
        bindings::rust_helper_cpu_hotplug_state_stop_machine_unpark(cpu);
    }
}

unsafe fn first_present_cpu() -> c_uint {
    unsafe { bindings::rust_helper_cpu_hotplug_state_first_present_cpu() }
}

unsafe fn next_present_cpu(cpu: c_uint) -> c_uint {
    unsafe { bindings::rust_helper_cpu_hotplug_state_next_present_cpu(cpu) }
}

unsafe fn local_irq_disable() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_local_irq_disable() };
}

unsafe fn local_irq_enable() {
    unsafe { bindings::rust_helper_cpu_hotplug_state_local_irq_enable() };
}

unsafe fn invoke_callback_core(
    st: *mut CpuhpState,
    cpu: c_uint,
    state_id: c_int,
    bringup: bool,
    step: Step,
    node: *mut HlistNode,
    first: *mut HlistNode,
    lastp: *mut *mut HlistNode,
) -> c_int {
    if unsafe { (*st).fail == state_id } {
        unsafe { (*st).fail = CPUHP_INVALID };
        return EAGAIN;
    }

    if step_empty(bringup, step) {
        unsafe { warn_once(true) };
        return 0;
    }

    if !step.multi_instance {
        if !lastp.is_null() && unsafe { !(*lastp).is_null() } {
            unsafe { warn_once(true) };
        }
        let callback = if bringup {
            step.startup_single
        } else {
            step.teardown_single
        };
        let Some(callback) = callback else {
            return 0;
        };

        let target = unsafe { (*st).target };
        unsafe { trace_enter(cpu, target, state_id, callback) };
        let ret = unsafe { callback(cpu) };
        let current = unsafe { (*st).state };
        unsafe { trace_exit(cpu, current, state_id, ret) };
        return ret;
    }

    let saved_callback = if bringup {
        step.startup_multi
    } else {
        step.teardown_multi
    };
    let Some(callback) = saved_callback else {
        return 0;
    };

    if !node.is_null() {
        if !lastp.is_null() && unsafe { !(*lastp).is_null() } {
            unsafe { warn_once(true) };
        }
        let target = unsafe { (*st).target };
        unsafe { trace_multi_enter(cpu, target, state_id, callback, node) };
        let ret = unsafe { callback(cpu, node) };
        let current = unsafe { (*st).state };
        unsafe { trace_exit(cpu, current, state_id, ret) };
        return ret;
    }

    let mut current = first;
    let mut count = 0usize;
    let mut failure = 0;
    while !current.is_null() {
        if !lastp.is_null() && current == unsafe { *lastp } {
            unsafe { *lastp = ptr::null_mut() };
            return 0;
        }

        let target = unsafe { (*st).target };
        unsafe { trace_multi_enter(cpu, target, state_id, callback, current) };
        let ret = unsafe { callback(cpu, current) };
        let current_state = unsafe { (*st).state };
        unsafe { trace_exit(cpu, current_state, state_id, ret) };
        if ret != 0 {
            if !lastp.is_null() {
                unsafe { *lastp = current };
                return ret;
            }
            failure = ret;
            break;
        }
        count += 1;
        current = unsafe { (*current).next };
    }

    if current.is_null() {
        if !lastp.is_null() {
            unsafe { *lastp = ptr::null_mut() };
        }
        return 0;
    }

    let rollback_callback = if !bringup {
        step.startup_multi
    } else {
        step.teardown_multi
    };
    let Some(rollback_callback) = rollback_callback else {
        return failure;
    };

    let mut rollback_node = first;
    while count != 0 {
        count -= 1;
        let target = unsafe { (*st).target };
        unsafe {
            trace_multi_enter(cpu, target, state_id, rollback_callback, rollback_node);
        }
        let rollback_ret = unsafe { rollback_callback(cpu, rollback_node) };
        let current_state = unsafe { (*st).state };
        unsafe {
            trace_exit(cpu, current_state, state_id, rollback_ret);
            warn_once(rollback_ret != 0);
        }
        rollback_node = unsafe { (*rollback_node).next };
    }
    failure
}

unsafe fn invoke_callback_impl(
    cpu: c_uint,
    state_id: c_int,
    bringup: bool,
    node: *mut HlistNode,
    lastp: *mut *mut HlistNode,
) -> c_int {
    let st = unsafe { per_cpu_state(cpu) };
    let step = unsafe { step_metadata(state_id) };
    let first = if node.is_null() {
        unsafe { first_node(state_id) }
    } else {
        ptr::null_mut()
    };
    unsafe { invoke_callback_core(st, cpu, state_id, bringup, step, node, first, lastp) }
}

unsafe fn next_state_impl(
    bringup: bool,
    state_to_run: *mut c_int,
    st: *mut CpuhpState,
    target: c_int,
) -> bool {
    let state = unsafe { &mut *st };
    loop {
        let candidate = if bringup {
            if state.state >= target {
                return false;
            }
            state.state += 1;
            state.state
        } else {
            if state.state <= target {
                return false;
            }
            let candidate = state.state;
            state.state -= 1;
            candidate
        };

        let step = unsafe { step_metadata(candidate) };
        if !step_empty(bringup, step) {
            unsafe { *state_to_run = candidate };
            return true;
        }
    }
}

unsafe fn invoke_range_impl(
    bringup: bool,
    cpu: c_uint,
    st: *mut CpuhpState,
    target: c_int,
    nofail: bool,
) -> c_int {
    let mut ret = 0;
    let mut state = 0;

    while unsafe { next_state_impl(bringup, &mut state, st, target) } {
        let step = unsafe { step_metadata(state) };
        let first = unsafe { first_node(state) };
        let err = unsafe {
            invoke_callback_core(
                st,
                cpu,
                state,
                bringup,
                step,
                ptr::null_mut(),
                first,
                ptr::null_mut(),
            )
        };
        if err == 0 {
            continue;
        }

        if nofail {
            unsafe { report_nofail(cpu, bringup, (*st).state, err) };
            ret = -1;
        } else {
            ret = err;
            break;
        }
    }

    ret
}

fn can_rollback(st: *mut CpuhpState) -> bool {
    if cfg!(CONFIG_HOTPLUG_CPU) {
        return true;
    }
    unsafe { (*st).state <= CPUHP_BRINGUP_CPU }
}

unsafe fn up_callbacks_impl(cpu: c_uint, st: *mut CpuhpState, target: c_int) -> c_int {
    let prev_state = unsafe { (*st).state };
    let ret = unsafe { invoke_range_impl(true, cpu, st, target, false) };
    if ret != 0 {
        unsafe {
            report_debug(cpu, true, ret, (*st).state);
        }
        reset_state(cpu, st, prev_state);
        if can_rollback(st) {
            let rollback_ret = unsafe { invoke_range_impl(false, cpu, st, prev_state, false) };
            unsafe { warn(rollback_ret != 0) };
        }
    }
    ret
}

unsafe fn down_callbacks_impl(cpu: c_uint, st: *mut CpuhpState, target: c_int) -> c_int {
    let prev_state = unsafe { (*st).state };
    let ret = unsafe { invoke_range_impl(false, cpu, st, target, false) };
    if ret != 0 {
        unsafe {
            report_debug(cpu, false, ret, (*st).state);
        }
        reset_state(cpu, st, prev_state);
        if unsafe { (*st).state < prev_state } {
            let rollback_ret = unsafe { invoke_range_impl(true, cpu, st, prev_state, false) };
            unsafe { warn(rollback_ret != 0) };
        }
    }
    ret
}

unsafe fn invoke_ap_callback_impl(
    cpu: c_int,
    state_id: c_int,
    bringup: bool,
    node: *mut HlistNode,
) -> c_int {
    let cpu = cpu as c_uint;
    if unsafe { !cpu_online(cpu) } {
        return 0;
    }

    unsafe {
        cpuhp_lock_acquire(false);
        cpuhp_lock_release(false);
        cpuhp_lock_acquire(true);
        cpuhp_lock_release(true);
    }

    let st = unsafe { per_cpu_state(cpu) };
    if unsafe { (*st).thread.is_null() } {
        let step = unsafe { step_metadata(state_id) };
        let first = if node.is_null() {
            unsafe { first_node(state_id) }
        } else {
            ptr::null_mut()
        };
        return unsafe {
            invoke_callback_core(
                st,
                cpu,
                state_id,
                bringup,
                step,
                node,
                first,
                ptr::null_mut(),
            )
        };
    }

    unsafe {
        (*st).rollback = false;
        (*st).last = ptr::null_mut();
        (*st).node = node;
        (*st).bringup = bringup;
        (*st).cb_state = state_id;
        (*st).single = true;
    }

    kick_ap_wait(st);

    let ret = unsafe { (*st).result };
    if ret != 0 && unsafe { !(*st).last.is_null() } {
        unsafe {
            (*st).rollback = true;
            (*st).bringup = !bringup;
        }
        kick_ap_wait(st);
    }

    unsafe {
        (*st).node = ptr::null_mut();
        (*st).last = ptr::null_mut();
    }
    ret
}

unsafe fn kick_ap_work_impl(cpu: c_uint) -> c_int {
    let st = unsafe { per_cpu_state(cpu) };
    let prev_state = unsafe { (*st).state };

    unsafe {
        cpuhp_lock_acquire(false);
        cpuhp_lock_release(false);
        cpuhp_lock_acquire(true);
        cpuhp_lock_release(true);
        trace_enter(cpu, (*st).target, prev_state, cpuhp_kick_ap_work);
    }
    let ret = kick_ap_state(cpu, st, unsafe { (*st).target });
    unsafe {
        trace_exit(cpu, (*st).state, prev_state, ret);
    }
    ret
}

unsafe fn issue_call_impl(
    cpu: c_int,
    state_id: c_int,
    bringup: bool,
    node: *mut HlistNode,
) -> c_int {
    let step = unsafe { step_metadata(state_id) };
    if step_empty(bringup, step) {
        return 0;
    }

    let ret = if is_ap_state(state_id) {
        unsafe { invoke_ap_callback_impl(cpu, state_id, bringup, node) }
    } else {
        unsafe { invoke_callback_impl(cpu as c_uint, state_id, bringup, node, ptr::null_mut()) }
    };

    unsafe { bug(ret != 0 && !bringup) };
    ret
}

unsafe fn rollback_install_impl(failedcpu: c_int, state_id: c_int, node: *mut HlistNode) {
    let mut cpu = unsafe { first_present_cpu() };
    let nr_cpu_ids = unsafe { bindings::nr_cpu_ids };
    while cpu < nr_cpu_ids {
        if cpu >= failedcpu as c_uint {
            break;
        }

        let st = unsafe { per_cpu_state(cpu) };
        let cpustate = unsafe { (*st).state };
        if cpustate >= state_id {
            unsafe {
                let _ = issue_call_impl(cpu as c_int, state_id, false, node);
            }
        }
        cpu = unsafe { next_present_cpu(cpu) };
    }
}

unsafe fn cpu_up_impl(cpu: c_uint, tasks_frozen: c_int, target: c_int) -> c_int {
    let st = unsafe { per_cpu_state(cpu) };
    let mut ret = 0;

    unsafe { cpus_write_lock() };
    if unsafe { !cpu_present(cpu) } {
        ret = EINVAL;
    } else if unsafe { (*st).state < target } {
        if unsafe { (*st).state == CPUHP_OFFLINE } {
            ret = unsafe { prepare_idle(cpu) };
        }

        if ret == 0 {
            unsafe { set_tasks_frozen(tasks_frozen) };
            let _ = set_state(cpu, st, target);
            if unsafe { (*st).state > CPUHP_BRINGUP_CPU } {
                ret = unsafe { kick_ap_work_impl(cpu) };
            }
            if ret == 0 {
                let bp_target = target.min(CPUHP_BRINGUP_CPU);
                ret = unsafe { up_callbacks_impl(cpu, st, bp_target) };
            }
        }
    }
    unsafe { cpus_write_unlock() };
    unsafe { arch_smt_update() };
    ret
}

unsafe fn cpu_down_impl(cpu: c_uint, tasks_frozen: c_int, target: c_int) -> c_int {
    if unsafe { num_online_cpus() == 1 } {
        return EBUSY;
    }
    if unsafe { !cpu_present(cpu) } {
        return EINVAL;
    }

    let st = unsafe { per_cpu_state(cpu) };
    let mut ret = 0;
    unsafe { cpus_write_lock() };

    if unsafe { !housekeeping_online() } {
        ret = EBUSY;
    } else {
        unsafe { set_tasks_frozen(tasks_frozen) };
        let prev_state = set_state(cpu, st, target);
        let mut ap_done = false;

        if unsafe { (*st).state > CPUHP_TEARDOWN_CPU } {
            unsafe {
                (*st).target = target.max(CPUHP_TEARDOWN_CPU);
            }
            ret = unsafe { kick_ap_work_impl(cpu) };
            if ret == 0 && unsafe { (*st).state > CPUHP_TEARDOWN_CPU } {
                ap_done = true;
            }
            if ret == 0 && !ap_done {
                unsafe { (*st).target = target };
            }
        }

        if ret == 0 && !ap_done {
            ret = unsafe { down_callbacks_impl(cpu, st, target) };
            if ret != 0 && unsafe { (*st).state < prev_state } {
                if unsafe { (*st).state == CPUHP_TEARDOWN_CPU } {
                    reset_state(cpu, st, prev_state);
                    kick_ap_wait(st);
                } else {
                    unsafe { report_dead_callback(cpu) };
                }
            }
        }
    }

    unsafe { cpus_write_unlock() };
    unsafe { arch_smt_update() };
    ret
}

unsafe fn thread_fun_impl(cpu: c_uint) {
    let st = unsafe { this_cpu_state() };
    let bringup = unsafe { (*st).bringup };

    if unsafe { warn_once(!(*st).should_run) } {
        return;
    }

    unsafe { smp_mb() };
    unsafe {
        lockdep_cpus_acquire();
        cpuhp_lock_acquire(bringup);
    }

    let mut step_state = 0;
    let run = if unsafe { (*st).single } {
        step_state = unsafe { (*st).cb_state };
        unsafe { (*st).should_run = false };
        true
    } else {
        let target = unsafe { (*st).target };
        let should_run = unsafe { next_state_impl(bringup, &mut step_state, st, target) };
        unsafe { (*st).should_run = should_run };
        should_run
    };

    if run {
        unsafe { warn_once(!is_ap_state(step_state)) };
        let node = unsafe { (*st).node };
        let lastp = unsafe { ptr::addr_of_mut!((*st).last) };
        let ret = if is_atomic_state(step_state) {
            unsafe { local_irq_disable() };
            let ret = unsafe { invoke_callback_impl(cpu, step_state, bringup, node, lastp) };
            unsafe { local_irq_enable() };
            unsafe { warn_once(ret != 0) };
            ret
        } else {
            unsafe { invoke_callback_impl(cpu, step_state, bringup, node, lastp) }
        };

        unsafe { (*st).result = ret };
        if ret != 0 {
            unsafe {
                let rollback = (*st).rollback;
                warn_once(rollback);
                (*st).should_run = false;
            }
        }
    }

    unsafe {
        cpuhp_lock_release(bringup);
        lockdep_cpus_release();
    }
    if unsafe { !(*st).should_run } {
        unsafe { complete_ap(st, bringup) };
    }
}

unsafe fn take_cpu_down_impl() -> c_int {
    let st = unsafe { this_cpu_state() };
    let target = unsafe { (*st).target }.max(CPUHP_AP_OFFLINE);
    let cpu = unsafe { current_cpu() };

    let err = unsafe { cpu_disable() };
    if err < 0 {
        return err;
    }

    unsafe { warn_once((*st).state != CPUHP_TEARDOWN_CPU - 1) };
    unsafe {
        let _ = invoke_range_impl(false, cpu, st, target, true);
    };
    unsafe { stop_machine_park(cpu) };
    0
}

unsafe fn takedown_cpu_impl(cpu: c_uint) -> c_int {
    let st = unsafe { per_cpu_state(cpu) };

    unsafe { kthread_park((*st).thread) };
    unsafe { irq_lock_sparse() };
    let err = unsafe { stop_machine_take_cpu_down(cpu) };
    if err != 0 {
        unsafe {
            irq_unlock_sparse();
            kthread_unpark((*st).thread);
        }
        return err;
    }

    unsafe {
        bug(cpu_online(cpu));
        wait_ap(st, false);
        bug((*st).state != CPUHP_AP_IDLE_DEAD);
        irq_unlock_sparse();
        broadcast_tick_pull(cpu);
        cpu_die(cpu);
        bp_sync_dead(cpu);
        lockdep_cleanup_dead_cpu(cpu);
        rcutree_migrate_callbacks(cpu);
    }
    0
}

unsafe fn report_idle_dead_impl() {
    let st = unsafe { this_cpu_state() };
    unsafe { bug((*st).state != CPUHP_AP_OFFLINE) };
    unsafe { tick_assert_timekeeping_handover() };
    unsafe { rcutree_report_cpu_dead() };
    unsafe { (*st).state = CPUHP_AP_IDLE_DEAD };
    unsafe { complete_idle_dead(st) };
}

unsafe fn notify_starting_impl(cpu: c_uint) {
    let st = unsafe { per_cpu_state(cpu) };
    let target = unsafe { (*st).target }.min(CPUHP_AP_ONLINE);

    unsafe { rcutree_report_cpu_starting(cpu) };
    unsafe { set_booted_once(cpu) };
    unsafe {
        let _ = invoke_range_impl(true, cpu, st, target, true);
    };
}

unsafe fn online_idle_impl(state_id: c_int) {
    if state_id != CPUHP_AP_ONLINE_IDLE {
        return;
    }

    let st = unsafe { this_cpu_state() };
    unsafe { ap_update_sync_online() };
    unsafe { stop_machine_unpark(current_cpu()) };
    unsafe { (*st).state = CPUHP_AP_ONLINE_IDLE };
    unsafe { complete_ap(st, true) };
}

/// Selects the next non-empty hotplug step while advancing retained state.
///
/// # Safety
///
/// `st` and `state_to_run` must be live and exclusively accessed by the
/// retained hotplug serialization.
#[export]
unsafe extern "C" fn cpuhp_next_state(
    bringup: bool,
    state_to_run: *mut c_int,
    st: *mut CpuhpState,
    target: c_int,
) -> bool {
    if !admit(Entry::NextState) {
        return false;
    }
    if !progress(Entry::NextState) {
        return false;
    }

    let ret = unsafe { next_state_impl(bringup, state_to_run, st, target) };
    complete(Entry::NextState);
    ret
}

/// Invokes one single or multi-instance hotplug callback in state order.
///
/// # Safety
///
/// The callback table, state, node, and rollback cursor must follow the
/// retained CPU-hotplug locking and lifetime rules.
#[export]
unsafe extern "C" fn cpuhp_invoke_callback(
    cpu: c_uint,
    state_id: c_int,
    bringup: bool,
    node: *mut HlistNode,
    lastp: *mut *mut HlistNode,
) -> c_int {
    if !admit(Entry::InvokeCallback) {
        return EIO;
    }
    if !progress(Entry::InvokeCallback) {
        return EIO;
    }

    let ret = unsafe { invoke_callback_impl(cpu, state_id, bringup, node, lastp) };
    complete(Entry::InvokeCallback);
    ret
}

/// Runs one AP-bound callback through the retained AP handoff.
///
/// # Safety
///
/// The retained hotplug lock, AP thread lifetime, and callback state must be
/// valid for `cpu`.
#[export]
unsafe extern "C" fn cpuhp_invoke_ap_callback(
    cpu: c_int,
    state_id: c_int,
    bringup: bool,
    node: *mut HlistNode,
) -> c_int {
    if !admit(Entry::InvokeApCallback) {
        return EIO;
    }
    if !progress(Entry::InvokeApCallback) {
        return EIO;
    }

    let ret = unsafe { invoke_ap_callback_impl(cpu, state_id, bringup, node) };
    complete(Entry::InvokeApCallback);
    ret
}

/// Selects a target and synchronously drives or rolls back AP state.
///
/// # Safety
///
/// `st` must belong to `cpu` and remain exclusively owned by the retained
/// hotplug serialization.
#[export]
unsafe extern "C" fn cpuhp_kick_ap(cpu: c_int, st: *mut CpuhpState, target: c_int) -> c_int {
    if !admit(Entry::KickAp) {
        return EIO;
    }
    if !progress(Entry::KickAp) {
        return EIO;
    }

    let ret = kick_ap_state(cpu as c_uint, st, target);
    complete(Entry::KickAp);
    ret
}

/// Drives the retained AP thread to the already selected target.
///
/// # Safety
///
/// The caller must hold the retained hotplug write lock and provide a valid
/// per-CPU state.
#[export]
unsafe extern "C" fn cpuhp_kick_ap_work(cpu: c_uint) -> c_int {
    if !admit(Entry::KickApWork) {
        return EIO;
    }
    if !progress(Entry::KickApWork) {
        return EIO;
    }

    let ret = unsafe { kick_ap_work_impl(cpu) };
    complete(Entry::KickApWork);
    ret
}

/// Runs one queued AP hotplug state callback.
///
/// # Safety
///
/// The retained smpboot thread must invoke this only on the matching CPU after
/// publishing its retained state.
#[export]
unsafe extern "C" fn cpuhp_thread_fun(cpu: c_uint) {
    if !admit(Entry::ThreadFun) {
        return;
    }
    if !progress(Entry::ThreadFun) {
        return;
    }

    unsafe { thread_fun_impl(cpu) };
    complete(Entry::ThreadFun);
}

/// Runs BP startup callbacks and rolls back a failed transition.
///
/// # Safety
///
/// `st` must belong to `cpu` and remain exclusively owned by the retained
/// hotplug serialization.
#[export]
unsafe extern "C" fn cpuhp_up_callbacks(cpu: c_uint, st: *mut CpuhpState, target: c_int) -> c_int {
    if !admit(Entry::UpCallbacks) {
        return EIO;
    }
    if !progress(Entry::UpCallbacks) {
        return EIO;
    }

    let ret = unsafe { up_callbacks_impl(cpu, st, target) };
    complete(Entry::UpCallbacks);
    ret
}

/// Runs BP teardown callbacks and rolls back a failed transition.
///
/// # Safety
///
/// `st` must belong to `cpu` and remain exclusively owned by the retained
/// hotplug serialization.
#[export]
unsafe extern "C" fn cpuhp_down_callbacks(
    cpu: c_uint,
    st: *mut CpuhpState,
    target: c_int,
) -> c_int {
    if !admit(Entry::DownCallbacks) {
        return EIO;
    }
    if !progress(Entry::DownCallbacks) {
        return EIO;
    }

    let ret = unsafe { down_callbacks_impl(cpu, st, target) };
    complete(Entry::DownCallbacks);
    ret
}

/// Issues one installation or removal callback for the selected state.
///
/// # Safety
///
/// The caller must hold the retained hotplug read lock and state mutex
/// according to the callback-local versus AP-bound state class.
#[export]
unsafe extern "C" fn cpuhp_issue_call(
    cpu: c_int,
    state_id: c_int,
    bringup: bool,
    node: *mut HlistNode,
) -> c_int {
    if !admit(Entry::IssueCall) {
        return EIO;
    }
    if !progress(Entry::IssueCall) {
        return EIO;
    }

    let ret = unsafe { issue_call_impl(cpu, state_id, bringup, node) };
    complete(Entry::IssueCall);
    ret
}

/// Rolls back already issued installation callbacks on earlier CPUs.
///
/// # Safety
///
/// The caller must hold the retained hotplug read lock and state mutex.
#[export]
unsafe extern "C" fn cpuhp_rollback_install(
    failedcpu: c_int,
    state_id: c_int,
    node: *mut HlistNode,
) {
    if !admit(Entry::RollbackInstall) {
        return;
    }
    if !progress(Entry::RollbackInstall) {
        return;
    }

    unsafe { rollback_install_impl(failedcpu, state_id, node) };
    complete(Entry::RollbackInstall);
}

/// Admits and drives a CPU online transition.
///
/// # Safety
///
/// The caller must hold the retained CPU-maps lock, and `cpu` must be a
/// valid CPU identifier.
#[export]
unsafe extern "C" fn _cpu_up(cpu: c_uint, tasks_frozen: c_int, target: c_int) -> c_int {
    if !admit(Entry::CpuUp) {
        return EIO;
    }
    if !progress(Entry::CpuUp) {
        return EIO;
    }

    let ret = unsafe { cpu_up_impl(cpu, tasks_frozen, target) };
    complete(Entry::CpuUp);
    ret
}

/// Admits and drives a CPU offline transition.
///
/// # Safety
///
/// The caller must hold the retained CPU-maps lock, and `cpu` must be a
/// valid CPU identifier.
#[export]
unsafe extern "C" fn _cpu_down(cpu: c_uint, tasks_frozen: c_int, target: c_int) -> c_int {
    if !admit(Entry::CpuDown) {
        return EIO;
    }
    if !progress(Entry::CpuDown) {
        return EIO;
    }

    let ret = unsafe { cpu_down_impl(cpu, tasks_frozen, target) };
    complete(Entry::CpuDown);
    ret
}

/// Executes the AP side of CPU teardown under stop-machine.
///
/// # Safety
///
/// The retained stop-machine call must invoke this on the target CPU and must
/// hold the retained hotplug write lock.
#[export]
unsafe extern "C" fn take_cpu_down(_param: *mut c_void) -> c_int {
    if !admit(Entry::TakeCpuDown) {
        return EIO;
    }
    if !progress(Entry::TakeCpuDown) {
        return EIO;
    }

    let ret = unsafe { take_cpu_down_impl() };
    complete(Entry::TakeCpuDown);
    ret
}

/// Coordinates the retained BP-side hardware teardown sequence.
///
/// # Safety
///
/// The caller must hold the retained hotplug write lock and provide a valid
/// online CPU whose AP thread and stop-machine state are live.
#[export]
unsafe extern "C" fn takedown_cpu(cpu: c_uint) -> c_int {
    if !admit(Entry::TakedownCpu) {
        return EIO;
    }
    if !progress(Entry::TakedownCpu) {
        return EIO;
    }

    let ret = unsafe { takedown_cpu_impl(cpu) };
    complete(Entry::TakedownCpu);
    ret
}

/// Publishes the dying AP's idle-dead state and delegates completion.
///
/// # Safety
///
/// The retained architecture teardown must invoke this on the dying CPU after
/// its final quiescent report point.
#[export]
unsafe extern "C" fn cpuhp_report_idle_dead() {
    if !admit(Entry::ReportIdleDead) {
        return;
    }
    if !progress(Entry::ReportIdleDead) {
        return;
    }

    unsafe { report_idle_dead_impl() };
    complete(Entry::ReportIdleDead);
}

/// Publishes starting state and runs non-failing starting callbacks.
///
/// # Safety
///
/// The retained architecture bringup must invoke this on the starting CPU at
/// the required point before interrupt enable.
#[export]
unsafe extern "C" fn notify_cpu_starting(cpu: c_uint) {
    if !admit(Entry::NotifyCpuStarting) {
        return;
    }
    if !progress(Entry::NotifyCpuStarting) {
        return;
    }

    unsafe { notify_starting_impl(cpu) };
    complete(Entry::NotifyCpuStarting);
}

/// Publishes final online-idle state and wakes the retained BP waiter.
///
/// # Safety
///
/// The retained idle entry must invoke this on the matching CPU after the
/// architecture has prepared its stopper.
#[export]
unsafe extern "C" fn cpuhp_online_idle(state_id: c_int) {
    if !admit(Entry::OnlineIdle) {
        return;
    }
    if !progress(Entry::OnlineIdle) {
        return;
    }

    unsafe { online_idle_impl(state_id) };
    complete(Entry::OnlineIdle);
}

/// Runs a complete non-failing or fail-fast callback range.
///
/// # Safety
///
/// `st` must belong to `cpu` and remain live for all selected callbacks.
#[export]
unsafe extern "C" fn __cpuhp_invoke_callback_range(
    bringup: bool,
    cpu: c_uint,
    st: *mut CpuhpState,
    target: c_int,
    nofail: bool,
) -> c_int {
    if !admit(Entry::InvokeRange) {
        return EIO;
    }
    if !progress(Entry::InvokeRange) {
        return EIO;
    }

    let ret = unsafe { invoke_range_impl(bringup, cpu, st, target, nofail) };
    complete(Entry::InvokeRange);
    ret
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
unsafe extern "C" fn multi_startup(_cpu: c_uint, _node: *mut HlistNode) -> c_int {
    if MULTI_STARTUPS.fetch_add(1, Ordering::Relaxed) == 1 {
        return -(bindings::EIO as c_int);
    }
    0
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
unsafe extern "C" fn multi_teardown(_cpu: c_uint, _node: *mut HlistNode) -> c_int {
    MULTI_TEARDOWNS.fetch_add(1, Ordering::Relaxed);
    0
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
const ALL_ENTRIES: [Entry; ENTRY_COUNT] = [
    Entry::NextState,
    Entry::InvokeCallback,
    Entry::InvokeApCallback,
    Entry::KickAp,
    Entry::KickApWork,
    Entry::ThreadFun,
    Entry::UpCallbacks,
    Entry::DownCallbacks,
    Entry::IssueCall,
    Entry::RollbackInstall,
    Entry::CpuUp,
    Entry::CpuDown,
    Entry::TakeCpuDown,
    Entry::TakedownCpu,
    Entry::ReportIdleDead,
    Entry::NotifyCpuStarting,
    Entry::OnlineIdle,
    Entry::InvokeRange,
];

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Resets focused counters and armed failure state.
#[export]
extern "C" fn rust_cpu_hotplug_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Selects unrestricted or current-task-isolated observation.
#[export]
extern "C" fn rust_cpu_hotplug_test_scope(isolated: bool) {
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
    if isolated {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    } else {
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Opens or closes an explicit production-call observation window.
#[export]
extern "C" fn rust_cpu_hotplug_test_capture(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure for the current task.
#[export]
extern "C" fn rust_cpu_hotplug_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_cpu_hotplug_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_cpu_hotplug_test_count(entry: u32, stage: u32) -> u32 {
    let Some(entry) = Entry::from_u32(entry) else {
        return 0;
    };
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    COUNTS[entry.index() * STAGE_COUNT + stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or observation state remains.
#[export]
extern "C" fn rust_cpu_hotplug_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
        && !CAPTURE_ACTIVE.load(Ordering::Acquire)
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. Every path
/// consumes that failure before argument dereference or state mutation.
#[export]
unsafe extern "C" fn rust_cpu_hotplug_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_ACTIVE.store(true, Ordering::Release);
    unsafe {
        match entry {
            Entry::NextState => {
                let _ = cpuhp_next_state(false, ptr::null_mut(), ptr::null_mut(), 0);
            }
            Entry::InvokeCallback => {
                let _ = cpuhp_invoke_callback(0, 0, false, ptr::null_mut(), ptr::null_mut());
            }
            Entry::InvokeApCallback => {
                let _ = cpuhp_invoke_ap_callback(0, 0, false, ptr::null_mut());
            }
            Entry::KickAp => {
                let _ = cpuhp_kick_ap(0, ptr::null_mut(), 0);
            }
            Entry::KickApWork => {
                let _ = cpuhp_kick_ap_work(0);
            }
            Entry::ThreadFun => cpuhp_thread_fun(0),
            Entry::UpCallbacks => {
                let _ = cpuhp_up_callbacks(0, ptr::null_mut(), 0);
            }
            Entry::DownCallbacks => {
                let _ = cpuhp_down_callbacks(0, ptr::null_mut(), 0);
            }
            Entry::IssueCall => {
                let _ = cpuhp_issue_call(0, 0, false, ptr::null_mut());
            }
            Entry::RollbackInstall => {
                cpuhp_rollback_install(0, 0, ptr::null_mut());
            }
            Entry::CpuUp => {
                let _ = _cpu_up(0, 0, 0);
            }
            Entry::CpuDown => {
                let _ = _cpu_down(0, 0, 0);
            }
            Entry::TakeCpuDown => {
                let _ = take_cpu_down(ptr::null_mut());
            }
            Entry::TakedownCpu => {
                let _ = takedown_cpu(0);
            }
            Entry::ReportIdleDead => cpuhp_report_idle_dead(),
            Entry::NotifyCpuStarting => notify_cpu_starting(0),
            Entry::OnlineIdle => cpuhp_online_idle(0),
            Entry::InvokeRange => {
                let _ = __cpuhp_invoke_callback_range(false, 0, ptr::null_mut(), 0, false);
            }
        }
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Observes every entry and stage through the shared synthetic state path.
#[export]
extern "C" fn rust_cpu_hotplug_test_observe_all() {
    CAPTURE_ACTIVE.store(true, Ordering::Release);
    for entry in ALL_ENTRIES {
        observe_synthetic(entry);
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_CPU_HOTPLUG_STATE_KUNIT_TEST)]
/// Exercises real multi-instance callback rollback with a private fixture.
#[export]
unsafe extern "C" fn rust_cpu_hotplug_test_multi_rollback() -> bool {
    let mut st = CpuhpState {
        target: bindings::cpuhp_state_CPUHP_ONLINE,
        state: bindings::cpuhp_state_CPUHP_OFFLINE,
        ..Default::default()
    };

    let mut nodes = [HlistNode::default(); 3];
    nodes[0].next = ptr::addr_of_mut!(nodes[1]);
    nodes[1].next = ptr::addr_of_mut!(nodes[2]);

    MULTI_STARTUPS.store(0, Ordering::Relaxed);
    MULTI_TEARDOWNS.store(0, Ordering::Relaxed);
    let step = Step {
        startup_single: None,
        teardown_single: None,
        startup_multi: Some(multi_startup),
        teardown_multi: Some(multi_teardown),
        multi_instance: true,
    };

    unsafe {
        let ret = invoke_callback_core(
            &mut st,
            0,
            bindings::cpuhp_state_CPUHP_BRINGUP_CPU,
            true,
            step,
            ptr::null_mut(),
            ptr::addr_of_mut!(nodes[0]),
            ptr::null_mut(),
        );
        if ret != -(bindings::EIO as c_int)
            || MULTI_STARTUPS.load(Ordering::Relaxed) != 2
            || MULTI_TEARDOWNS.load(Ordering::Relaxed) != 1
        {
            return false;
        }

        MULTI_STARTUPS.store(0, Ordering::Relaxed);
        MULTI_TEARDOWNS.store(0, Ordering::Relaxed);
        let mut cursor = ptr::addr_of_mut!(nodes[1]);
        let ret = invoke_callback_core(
            &mut st,
            0,
            bindings::cpuhp_state_CPUHP_BRINGUP_CPU,
            true,
            step,
            ptr::null_mut(),
            ptr::addr_of_mut!(nodes[0]),
            ptr::addr_of_mut!(cursor),
        );
        ret == 0
            && MULTI_STARTUPS.load(Ordering::Relaxed) == 1
            && MULTI_TEARDOWNS.load(Ordering::Relaxed) == 0
            && cursor.is_null()
    }
}

const _: () = {
    assert!(Entry::NextState as u32 == 1);
    assert!(Entry::InvokeRange as u32 == 18);
    assert!(STAGE_COMPLETE == 3);
};
