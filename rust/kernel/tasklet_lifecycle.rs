// SPDX-License-Identifier: GPL-2.0-only

//! Native tasklet setup, queue, execution, and teardown lifecycle.
//!
//! Rust directly defines tasklet initialization, normal and high-priority
//! queueing, both softirq action entries, kill, and RUN-state release and
//! waiting. Rust owns state reset, per-CPU queue insertion and detachment,
//! execution serialization, disabled-item requeueing, callback dispatch
//! ordering, and teardown synchronization.
//!
//! C retains the tasklet layout, per-CPU queue storage, IRQ masking, bit and
//! atomic primitives, callback ABI, tracepoints, PREEMPT_RT callback
//! synchronization, and the complete fallback implementation.

use crate::bindings;
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
use core::ffi::c_int;
use core::ffi::c_uint;
use core::ptr;
use macros::export;

type Tasklet = bindings::tasklet_struct;
type TaskletHead = bindings::tasklet_head;
type TaskletCallback = Option<unsafe extern "C" fn(*mut Tasklet)>;
type TaskletFunc = Option<unsafe extern "C" fn(usize)>;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Setup = 0,
    LegacyInit = 1,
    ScheduleEntry = 2,
    ScheduleIrq = 3,
    ScheduleHead = 4,
    ScheduleAppend = 5,
    ScheduleRaise = 6,
    ScheduleDone = 7,
    ActionEntry = 8,
    ActionBegin = 9,
    ActionHead = 10,
    ActionExtract = 11,
    ActionItem = 12,
    ActionTryLock = 13,
    ActionLocked = 14,
    ActionDisabled = 15,
    ActionClearSched = 16,
    ActionInvoke = 17,
    ActionUnlock = 18,
    ActionRequeue = 19,
    ActionSync = 20,
    ActionDone = 21,
    KillEntry = 22,
    KillWarn = 23,
    KillWaitSched = 24,
    KillWaitRun = 25,
    KillClear = 26,
    KillDone = 27,
    Unlock = 28,
    UnlockWait = 29,
    UnlockSpinEntry = 30,
    UnlockSpinRelax = 31,
}

#[cfg(CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST)]
const STAGE_COUNT: usize = 32;

#[cfg(CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

fn record(stage: Stage) {
    #[cfg(CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
}

/// Resets native tasklet lifecycle counters.
#[cfg(CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_tasklet_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

/// Returns one native tasklet lifecycle stage counter.
#[cfg(CONFIG_TASKLET_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_tasklet_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Initializes one callback-style tasklet.
///
/// # Safety
///
/// `t` must point to writable tasklet storage that remains live until the
/// tasklet is killed.
#[export]
unsafe extern "C" fn tasklet_setup(t: *mut Tasklet, callback: TaskletCallback) {
    // SAFETY: The caller supplies writable tasklet storage.
    unsafe {
        (*t).next = ptr::null_mut();
        (*t).state = 0;
        bindings::rust_helper_tasklet_atomic_set(t, 0);
        (*t).__bindgen_anon_1.callback = callback;
        (*t).use_callback = true;
        (*t).data = 0;
    }
    record(Stage::Setup);
}

/// Initializes one legacy function and data tasklet.
///
/// # Safety
///
/// `t` must point to writable tasklet storage that remains live until the
/// tasklet is killed.
#[export]
unsafe extern "C" fn tasklet_init(t: *mut Tasklet, func: TaskletFunc, data: usize) {
    // SAFETY: The caller supplies writable tasklet storage.
    unsafe {
        (*t).next = ptr::null_mut();
        (*t).state = 0;
        bindings::rust_helper_tasklet_atomic_set(t, 0);
        (*t).__bindgen_anon_1.func = func;
        (*t).use_callback = false;
        (*t).data = data;
    }
    record(Stage::LegacyInit);
}

/// Appends one tasklet to a per-CPU queue after the SCHED bit is claimed.
///
/// # Safety
///
/// `t` must identify a live tasklet and the caller must own its SCHED bit.
unsafe fn schedule_common(t: *mut Tasklet, high: bool, softirq_nr: c_uint) {
    record(Stage::ScheduleEntry);
    // SAFETY: IRQ masking prevents migration during the queue operation.
    let flags = unsafe { bindings::rust_helper_tasklet_irq_save() };
    record(Stage::ScheduleIrq);
    // SAFETY: IRQ masking prevents migration and returns the current queue.
    let head = unsafe { bindings::rust_helper_tasklet_head(high) };
    record(Stage::ScheduleHead);
    // SAFETY: The caller owns `t` and the tasklet remains live while queued.
    unsafe {
        (*t).next = ptr::null_mut();
        *(*head).tail = t;
        (*head).tail = ptr::addr_of_mut!((*t).next);
    }
    record(Stage::ScheduleAppend);
    // SAFETY: The tasklet is queued and interrupts remain disabled.
    unsafe { bindings::rust_helper_tasklet_raise(softirq_nr) };
    record(Stage::ScheduleRaise);
    // SAFETY: This restores the state saved above.
    unsafe { bindings::rust_helper_tasklet_irq_restore(flags) };
    record(Stage::ScheduleDone);
}

/// Queues one normal tasklet after the caller claims its SCHED bit.
///
/// # Safety
///
/// `t` must identify a live tasklet and the caller must own its SCHED bit.
#[export]
unsafe extern "C" fn __tasklet_schedule(t: *mut Tasklet) {
    // SAFETY: The caller supplies a live tasklet with a claimed SCHED bit.
    unsafe { schedule_common(t, false, bindings::TASKLET_SOFTIRQ) };
}

/// Queues one high-priority tasklet after the caller claims its SCHED bit.
///
/// # Safety
///
/// `t` must identify a live tasklet and the caller must own its SCHED bit.
#[export]
unsafe extern "C" fn __tasklet_hi_schedule(t: *mut Tasklet) {
    // SAFETY: The caller supplies a live tasklet with a claimed SCHED bit.
    unsafe { schedule_common(t, true, bindings::HI_SOFTIRQ) };
}

/// Attempts to claim the tasklet RUN serialization bit.
///
/// # Safety
///
/// `t` must point to a live tasklet.
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
#[export]
unsafe extern "C" fn tasklet_trylock(t: *mut Tasklet) -> c_int {
    #[cfg(any(CONFIG_SMP, CONFIG_PREEMPT_RT))]
    {
        // SAFETY: The helper performs the historical test-and-set operation.
        unsafe { c_int::from(bindings::rust_helper_tasklet_trylock(t)) }
    }
    #[cfg(not(any(CONFIG_SMP, CONFIG_PREEMPT_RT)))]
    {
        let _ = t;
        1
    }
}

/// Schedules a normal tasklet if another caller does not already own SCHED.
///
/// # Safety
///
/// `t` must point to a live tasklet.
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
#[export]
unsafe extern "C" fn tasklet_schedule(t: *mut Tasklet) {
    // SAFETY: The helper atomically claims the SCHED bit.
    if unsafe { bindings::rust_helper_tasklet_claim_sched(t) } {
        // SAFETY: This function owns SCHED and queues the live tasklet.
        unsafe { __tasklet_schedule(t) };
    }
}

/// Schedules a high-priority tasklet unless another caller owns SCHED.
///
/// # Safety
///
/// `t` must point to a live tasklet.
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
#[export]
unsafe extern "C" fn tasklet_hi_schedule(t: *mut Tasklet) {
    // SAFETY: The helper atomically claims the SCHED bit.
    if unsafe { bindings::rust_helper_tasklet_claim_sched(t) } {
        // SAFETY: This function owns SCHED and queues the live tasklet.
        unsafe { __tasklet_hi_schedule(t) };
    }
}

/// Disables a tasklet without waiting for an active execution.
///
/// # Safety
///
/// `t` must point to a live tasklet.
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
#[export]
unsafe extern "C" fn tasklet_disable_nosync(t: *mut Tasklet) {
    // SAFETY: The helper increments the live tasklet's disable count.
    unsafe { bindings::rust_helper_tasklet_count_inc(t) };
    // SAFETY: This preserves the historical post-increment ordering.
    unsafe { bindings::rust_helper_tasklet_mb_after_atomic() };
}

/// Disables a tasklet and spins until an active execution completes.
///
/// # Safety
///
/// `t` must point to a live tasklet and the caller must use atomic context.
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
#[export]
unsafe extern "C" fn tasklet_disable_in_atomic(t: *mut Tasklet) {
    // SAFETY: The caller guarantees a live tasklet.
    unsafe { tasklet_disable_nosync(t) };
    #[cfg(any(CONFIG_SMP, CONFIG_PREEMPT_RT))]
    {
        // SAFETY: The caller permits spinning until RUN is released.
        unsafe { tasklet_unlock_spin_wait(t) };
    }
    // SAFETY: This preserves the historical full memory barrier.
    unsafe { bindings::rust_helper_tasklet_mb() };
}

/// Disables a tasklet and waits until an active execution completes.
///
/// # Safety
///
/// `t` must point to a live tasklet and the caller must use process context.
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
#[export]
unsafe extern "C" fn tasklet_disable(t: *mut Tasklet) {
    // SAFETY: The caller guarantees a live tasklet.
    unsafe { tasklet_disable_nosync(t) };
    #[cfg(any(CONFIG_SMP, CONFIG_PREEMPT_RT))]
    {
        // SAFETY: The caller permits waiting until RUN is released.
        unsafe { tasklet_unlock_wait(t) };
    }
    // SAFETY: This preserves the historical full memory barrier.
    unsafe { bindings::rust_helper_tasklet_mb() };
}

/// Enables one previously disabled tasklet.
///
/// # Safety
///
/// `t` must point to a live tasklet with a positive disable count.
#[cfg(CONFIG_RUST_TASKLET_SOFTIRQ_STATE)]
#[export]
unsafe extern "C" fn tasklet_enable(t: *mut Tasklet) {
    // SAFETY: This preserves the historical pre-decrement ordering.
    unsafe { bindings::rust_helper_tasklet_mb_before_atomic() };
    // SAFETY: The helper decrements the live tasklet's disable count.
    unsafe { bindings::rust_helper_tasklet_count_dec(t) };
}

/// Detaches the current CPU's tasklet queue while masking hard IRQs.
///
/// # Safety
///
/// `head` must identify the current CPU's tasklet queue.
unsafe fn extract(head: *mut TaskletHead) -> *mut Tasklet {
    // SAFETY: IRQ masking prevents migration during queue access.
    let flags = unsafe { bindings::rust_helper_tasklet_irq_save() };
    // SAFETY: The caller supplied the current CPU's queue.
    let list = unsafe {
        let list = (*head).head;
        (*head).head = ptr::null_mut();
        (*head).tail = ptr::addr_of_mut!((*head).head);
        list
    };
    // SAFETY: This restores the state saved above.
    unsafe { bindings::rust_helper_tasklet_irq_restore(flags) };
    record(Stage::ActionExtract);
    list
}

/// Requeues one tasklet that is running elsewhere or disabled.
///
/// # Safety
///
/// `t` must remain live and `head` must identify the current CPU's queue.
unsafe fn requeue(head: *mut TaskletHead, t: *mut Tasklet, softirq_nr: c_uint) {
    // SAFETY: IRQ masking prevents migration during the queue operation.
    let flags = unsafe { bindings::rust_helper_tasklet_irq_save() };
    // SAFETY: The caller owns the detached tasklet and current CPU queue.
    unsafe {
        (*t).next = ptr::null_mut();
        *(*head).tail = t;
        (*head).tail = ptr::addr_of_mut!((*t).next);
    }
    // SAFETY: The tasklet is queued and interrupts remain disabled.
    unsafe { bindings::rust_helper_tasklet_raise(softirq_nr) };
    // SAFETY: This restores the state saved above.
    unsafe { bindings::rust_helper_tasklet_irq_restore(flags) };
    record(Stage::ActionRequeue);
}

/// Executes one detached tasklet queue.
///
/// # Safety
///
/// `head` must identify the current CPU's queue and the caller must run in
/// the corresponding softirq context.
unsafe fn action_common(head: *mut TaskletHead, softirq_nr: c_uint) {
    // SAFETY: The caller supplies a tasklet queue from softirq context.
    let mut list = unsafe { extract(head) };
    // SAFETY: This preserves the PREEMPT_RT callback critical section.
    unsafe { bindings::rust_helper_tasklet_callback_lock() };

    while !list.is_null() {
        let t = list;
        // SAFETY: Read the link before callback code can alter the tasklet.
        list = unsafe { (*t).next };
        record(Stage::ActionItem);

        // SAFETY: The detached tasklet remains live for this attempt.
        let locked = unsafe { bindings::rust_helper_tasklet_trylock(t) };
        record(Stage::ActionTryLock);
        if locked {
            record(Stage::ActionLocked);
            // SAFETY: The tasklet is exclusively serialized by the RUN bit.
            if unsafe { bindings::rust_helper_tasklet_atomic_read(t) } == 0 {
                // SAFETY: The tasklet is still exclusively owned here.
                if unsafe { bindings::rust_helper_tasklet_clear_sched(t) } {
                    record(Stage::ActionClearSched);
                    // SAFETY: Invocation preserves the callback and trace ABI.
                    unsafe { bindings::rust_helper_tasklet_invoke(t) };
                    record(Stage::ActionInvoke);
                }
                // SAFETY: The tasklet remains live through its RUN release.
                unsafe { bindings::rust_helper_tasklet_clear_run(t) };
                record(Stage::ActionUnlock);
                // SAFETY: This preserves the PREEMPT_RT synchronization point.
                unsafe { bindings::rust_helper_tasklet_callback_sync_wait_running() };
                record(Stage::ActionSync);
                continue;
            }
            record(Stage::ActionDisabled);
            // SAFETY: The disabled tasklet remains live before requeueing.
            unsafe { bindings::rust_helper_tasklet_clear_run(t) };
            record(Stage::ActionUnlock);
        }

        // SAFETY: A running or disabled tasklet must execute in a later pass.
        unsafe { requeue(head, t, softirq_nr) };
    }

    // SAFETY: This closes the PREEMPT_RT callback critical section.
    unsafe { bindings::rust_helper_tasklet_callback_unlock() };
    record(Stage::ActionDone);
}

/// Executes the normal tasklet softirq.
#[export]
extern "C" fn tasklet_action() {
    record(Stage::ActionEntry);
    // SAFETY: This preserves the workqueue softirq ordering contract.
    unsafe { bindings::rust_helper_tasklet_action_begin(false) };
    record(Stage::ActionBegin);
    // SAFETY: Softirq context pins execution to the current CPU.
    let head = unsafe { bindings::rust_helper_tasklet_head(false) };
    record(Stage::ActionHead);
    // SAFETY: `head` is the current CPU's normal tasklet queue.
    unsafe { action_common(head, bindings::TASKLET_SOFTIRQ) };
}

/// Executes the high-priority tasklet softirq.
#[export]
extern "C" fn tasklet_hi_action() {
    record(Stage::ActionEntry);
    // SAFETY: This preserves the workqueue softirq ordering contract.
    unsafe { bindings::rust_helper_tasklet_action_begin(true) };
    record(Stage::ActionBegin);
    // SAFETY: Softirq context pins execution to the current CPU.
    let head = unsafe { bindings::rust_helper_tasklet_head(true) };
    record(Stage::ActionHead);
    // SAFETY: `head` is the current CPU's high-priority tasklet queue.
    unsafe { action_common(head, bindings::HI_SOFTIRQ) };
}

/// Waits for and removes one scheduled or running tasklet.
///
/// # Safety
///
/// `t` must remain live and the caller must not be the tasklet callback.
#[export]
unsafe extern "C" fn tasklet_kill(t: *mut Tasklet) {
    record(Stage::KillEntry);
    // SAFETY: This helper reads the current execution context.
    if unsafe { bindings::rust_helper_tasklet_in_interrupt() } {
        record(Stage::KillWarn);
        // SAFETY: This helper preserves the original diagnostic.
        unsafe { bindings::rust_helper_tasklet_warn_kill_interrupt() };
    }
    // SAFETY: The caller guarantees process context and a live tasklet.
    unsafe { bindings::rust_helper_tasklet_wait_sched_lock(t) };
    record(Stage::KillWaitSched);
    // SAFETY: The caller guarantees process context and a live tasklet.
    unsafe { bindings::rust_helper_tasklet_wait_run(t) };
    record(Stage::KillWaitRun);
    // SAFETY: SCHED was claimed above and the tasklet remains live.
    unsafe { bindings::rust_helper_tasklet_clear_sched(t) };
    record(Stage::KillClear);
    record(Stage::KillDone);
}

#[cfg(any(CONFIG_SMP, CONFIG_PREEMPT_RT))]
/// Releases the RUN serialization bit and wakes waiters.
///
/// # Safety
///
/// `t` must identify a live tasklet that the current execution owns.
#[export]
unsafe extern "C" fn tasklet_unlock(t: *mut Tasklet) {
    record(Stage::Unlock);
    // SAFETY: The caller owns the RUN bit and live tasklet storage.
    unsafe { bindings::rust_helper_tasklet_clear_run(t) };
}

#[cfg(any(CONFIG_SMP, CONFIG_PREEMPT_RT))]
/// Waits until the RUN serialization bit is released.
///
/// # Safety
///
/// `t` must remain live and the caller must use process context.
#[export]
unsafe extern "C" fn tasklet_unlock_wait(t: *mut Tasklet) {
    record(Stage::UnlockWait);
    // SAFETY: The caller guarantees process context and live storage.
    unsafe { bindings::rust_helper_tasklet_wait_run(t) };
}

#[cfg(any(CONFIG_SMP, CONFIG_PREEMPT_RT))]
/// Spins until the RUN serialization bit is released.
///
/// # Safety
///
/// `t` must remain live and the caller must not be the tasklet callback.
#[export]
unsafe extern "C" fn tasklet_unlock_spin_wait(t: *mut Tasklet) {
    record(Stage::UnlockSpinEntry);
    // SAFETY: The caller guarantees live tasklet storage.
    while unsafe { bindings::rust_helper_tasklet_test_run(t) } {
        record(Stage::UnlockSpinRelax);
        if cfg!(CONFIG_PREEMPT_RT) {
            // SAFETY: This prevents the historical PREEMPT_RT live lock.
            unsafe { bindings::rust_helper_tasklet_callback_cancel_wait_running() };
        } else {
            // SAFETY: This is the historical architecture spin relaxation.
            unsafe { bindings::rust_helper_tasklet_spin_relax() };
        }
    }
}
