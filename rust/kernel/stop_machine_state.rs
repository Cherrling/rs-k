// SPDX-License-Identifier: GPL-2.0-only

//! Native multi-CPU stop-machine state.
//!
//! Rust directly defines the top-level stop-machine entries and owns request
//! setup, completion accounting, multi-CPU state transitions, acknowledgment,
//! IRQ disable and restore order, callback selection, inactive-CPU busy-wait
//! settlement, rollback, and final results. C retains per-CPU stoppers, work
//! queues, raw locks, completions, CPU masks, IRQ and RCU diagnostics, the
//! callback ABI, and complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type CpuMask = bindings::cpumask;
type CpuStopFn = bindings::cpu_stop_fn_t;
type MultiStop = bindings::multi_stop_data;
type StopDone = bindings::cpu_stop_done;

const STATE_PREPARE: c_uint = bindings::multi_stop_state_MULTI_STOP_PREPARE as c_uint;
const STATE_DISABLE_IRQ: c_uint = bindings::multi_stop_state_MULTI_STOP_DISABLE_IRQ as c_uint;
const STATE_RUN: c_uint = bindings::multi_stop_state_MULTI_STOP_RUN as c_uint;
const STATE_EXIT: c_uint = bindings::multi_stop_state_MULTI_STOP_EXIT as c_uint;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 4;
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
const TEST_MODE_NONE: u32 = 0;
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
const TEST_MODE_EARLY_BOOT: u32 = 1;
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
const TEST_MODE_INACTIVE: u32 = 2;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Cpuslocked = 1,
    StopMachine = 2,
    CoreCpuslocked = 3,
    Inactive = 4,
}

#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
static TEST_MODE: AtomicU32 = AtomicU32::new(TEST_MODE_NONE);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
    {
        // SAFETY: The C control only reads the current task command name.
        if unsafe { bindings::rust_stop_machine_state_test_active() } {
            let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
            COUNTS[index].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
    {
        // SAFETY: The C control only reads the current task command name.
        if unsafe { bindings::rust_stop_machine_state_test_active() }
            && FAIL_STAGE.load(Ordering::Relaxed) == stage
            && FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    #[cfg(not(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
        false
    }
}

#[inline]
fn check_entry(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    fail_point(entry, STAGE_ENTRY)
}

#[inline]
fn check_progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    fail_point(entry, STAGE_PROGRESS)
}

#[inline]
fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

#[inline]
fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[inline]
fn take_early_boot_override() -> bool {
    // SAFETY: The C control only reads the current task command name.
    (unsafe { bindings::rust_stop_machine_state_test_active() })
        && TEST_MODE
            .compare_exchange(
                TEST_MODE_EARLY_BOOT,
                TEST_MODE_NONE,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
}

#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[inline]
fn take_inactive_override() -> bool {
    // SAFETY: The C control only reads the current task command name.
    (unsafe { bindings::rust_stop_machine_state_test_active() })
        && TEST_MODE
            .compare_exchange(
                TEST_MODE_INACTIVE,
                TEST_MODE_NONE,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
}

/// Reads the retained stop-machine initialization state.
///
/// # Safety
///
/// The caller must serialize this read with stop-machine initialization.
#[inline]
unsafe fn state_initialized() -> bool {
    // SAFETY: The helper reads one retained stop-machine initialization state.
    unsafe { bindings::rust_helper_stop_machine_initialized() }
}

/// Reads the retained online-CPU count.
///
/// # Safety
///
/// The caller must hold the CPU hotplug policy required for this snapshot.
#[inline]
unsafe fn num_online_cpus() -> c_uint {
    // SAFETY: The helper reads the retained online-CPU count.
    unsafe { bindings::rust_helper_stop_machine_num_online_cpus() }
}

/// Reads the retained active-CPU count.
///
/// # Safety
///
/// The caller must hold the CPU hotplug policy required for this snapshot.
#[inline]
unsafe fn num_active_cpus() -> c_uint {
    // SAFETY: The helper reads the retained active-CPU count.
    unsafe { bindings::rust_helper_stop_machine_num_active_cpus() }
}

/// Reads the weight of a retained CPU mask.
///
/// # Safety
///
/// `mask` must point to a live retained CPU mask.
#[inline]
unsafe fn cpumask_weight(mask: *const CpuMask) -> c_uint {
    // SAFETY: The caller supplies a live CPU mask.
    unsafe { bindings::rust_helper_stop_machine_cpumask_weight(mask) }
}

/// Returns the retained online-CPU mask.
///
/// # Safety
///
/// The CPU hotplug state must remain live for the returned pointer's use.
#[inline]
unsafe fn online_mask() -> *const CpuMask {
    // SAFETY: The helper returns the retained live online-CPU mask.
    unsafe { bindings::rust_helper_stop_machine_online_mask() }
}

/// Returns the retained active-CPU mask.
///
/// # Safety
///
/// The CPU hotplug state must remain live for the returned pointer's use.
#[inline]
unsafe fn active_mask() -> *const CpuMask {
    // SAFETY: The helper returns the retained live active-CPU mask.
    unsafe { bindings::rust_helper_stop_machine_active_mask() }
}

/// Returns one CPU's retained SMT sibling mask.
///
/// # Safety
///
/// `cpu` must identify a live online CPU, and CPU hotplug must be locked.
#[cfg(CONFIG_SCHED_SMT)]
#[inline]
unsafe fn smt_mask(cpu: c_uint) -> *const CpuMask {
    // SAFETY: The caller supplies an online CPU with live topology state.
    unsafe { bindings::rust_helper_stop_machine_smt_mask(cpu) }
}

/// Finds the first CPU in a retained mask.
///
/// # Safety
///
/// `mask` must point to a live CPU mask.
#[inline]
unsafe fn first_cpu(mask: *const CpuMask) -> c_int {
    // SAFETY: The caller supplies a live nonempty CPU mask.
    unsafe { bindings::rust_helper_stop_machine_first_cpu(mask) }
}

/// Tests one CPU in a retained mask.
///
/// # Safety
///
/// `cpu` must be valid for `mask`, and `mask` must remain live.
#[inline]
unsafe fn test_cpu(cpu: c_int, mask: *const CpuMask) -> bool {
    // SAFETY: The caller supplies a valid CPU number and live CPU mask.
    unsafe { bindings::rust_helper_stop_machine_test_cpu(cpu, mask) }
}

/// Initializes one retained multi-stop request.
///
/// # Safety
///
/// `msdata` must point to writable, properly aligned storage that is not live
/// and is not accessed concurrently. `fn_`, `data`, and `active_cpus` must
/// remain valid for the complete request.
#[inline]
unsafe fn init_data(
    msdata: *mut MultiStop,
    fn_: CpuStopFn,
    data: *mut c_void,
    num_threads: c_uint,
    active_cpus: *const CpuMask,
) {
    // SAFETY: The caller supplies a fresh retained request layout.
    unsafe {
        bindings::rust_helper_stop_machine_init_data(msdata, fn_, data, num_threads, active_cpus);
    }
}

/// Reads one initialized request's active-CPU policy.
///
/// # Safety
///
/// `msdata` must point to an initialized live request.
#[inline]
unsafe fn active_cpus(msdata: *mut MultiStop) -> *const CpuMask {
    // SAFETY: `msdata` is an initialized live request.
    unsafe { bindings::rust_helper_stop_machine_active_cpus(msdata) }
}

/// Resets one initialized request's acknowledgment count.
///
/// # Safety
///
/// `msdata` must point to an initialized live request.
#[inline]
unsafe fn ack_reset(msdata: *mut MultiStop) {
    // SAFETY: `msdata` is an initialized live request.
    unsafe { bindings::rust_helper_stop_machine_ack_reset(msdata) };
}

/// Decrements and tests one initialized request's acknowledgment count.
///
/// # Safety
///
/// `msdata` must point to an initialized live request.
#[inline]
unsafe fn ack_dec_test(msdata: *mut MultiStop) -> bool {
    // SAFETY: `msdata` is an initialized live request.
    unsafe { bindings::rust_helper_stop_machine_ack_dec_test(msdata) }
}

/// Reads one initialized request's published state.
///
/// # Safety
///
/// `msdata` must point to an initialized live request.
#[inline]
unsafe fn state_get(msdata: *mut MultiStop) -> c_uint {
    // SAFETY: `msdata` is an initialized live request.
    unsafe { bindings::rust_helper_stop_machine_state_get(msdata) }
}

/// Publishes one initialized request's state.
///
/// # Safety
///
/// `msdata` must point to an initialized live request, and the caller must
/// serialize state publication.
#[inline]
unsafe fn state_set(msdata: *mut MultiStop, state: c_uint) {
    // SAFETY: `msdata` is an initialized live request.
    unsafe { bindings::rust_helper_stop_machine_state_set(msdata, state) };
}

/// Emits the retained SMP write barrier.
///
/// # Safety
///
/// The caller must use this barrier to order live shared stop-machine state.
#[inline]
unsafe fn write_barrier() {
    // SAFETY: The helper emits the retained SMP write barrier.
    unsafe { bindings::rust_helper_stop_machine_wmb() };
}

/// Reads the current processor identifier.
///
/// # Safety
///
/// The caller must prevent migration or run in stopper context.
#[inline]
unsafe fn cpu_id() -> c_int {
    // SAFETY: The caller runs in preemption-disabled or stopper context.
    unsafe { bindings::rust_helper_stop_machine_cpu_id() }
}

/// Saves the current CPU interrupt state.
///
/// # Safety
///
/// The caller must use the returned flags on the same CPU.
#[inline]
unsafe fn save_flags() -> c_ulong {
    // SAFETY: The helper reads the current CPU interrupt state.
    unsafe { bindings::rust_helper_stop_machine_save_flags() }
}

/// Disables local interrupts.
///
/// # Safety
///
/// The caller must own the interrupt transition and later restore the flags.
#[inline]
unsafe fn disable_irq() {
    // SAFETY: The caller owns the retained interrupt transition.
    unsafe { bindings::rust_helper_stop_machine_disable_irq() };
}

/// Forces hard interrupts disabled.
///
/// # Safety
///
/// The caller must own the interrupt transition and later restore the flags.
#[inline]
unsafe fn hard_irq_disable() {
    // SAFETY: The caller owns the retained hard-interrupt transition.
    unsafe { bindings::rust_helper_stop_machine_hard_irq_disable() };
}

/// Restores the saved interrupt state.
///
/// # Safety
///
/// `flags` must have been saved on this CPU by the same interrupt transition.
#[inline]
unsafe fn restore_irq(flags: c_ulong) {
    // SAFETY: The caller saved and disabled this CPU's interrupts.
    unsafe { bindings::rust_helper_stop_machine_restore_irq(flags) };
}

/// Yields while a stop request is active.
///
/// # Safety
///
/// `mask` must remain live for the complete request.
#[inline]
unsafe fn yield_cpu(mask: *const CpuMask) {
    // SAFETY: `mask` must remain live for the complete stop request.
    unsafe { bindings::rust_helper_stop_machine_yield(mask) };
}

/// Touches the NMI watchdog.
///
/// # Safety
///
/// The caller must run on a stopped CPU with interrupts handled.
#[inline]
unsafe fn touch_nmi_watchdog() {
    // SAFETY: The caller owns disabled interrupts under stop_machine.
    unsafe { bindings::rust_helper_stop_machine_touch_nmi_watchdog() };
}

/// Suppresses RCU stall diagnostics for one stopped CPU.
///
/// # Safety
///
/// The caller must run on a stopped CPU with interrupts handled.
#[inline]
unsafe fn rcu_momentary_eqs() {
    // SAFETY: The caller is in a stopped CPU with interrupts handled.
    unsafe { bindings::rust_helper_stop_machine_rcu_momentary_eqs() };
}

/// Invokes one retained stop callback.
///
/// # Safety
///
/// `fn_` must be non-null and valid, and `data` must remain live.
#[inline]
unsafe fn invoke(fn_: CpuStopFn, data: *mut c_void) -> c_int {
    // SAFETY: The caller supplies the valid stop callback and its argument.
    unsafe { bindings::rust_helper_stop_machine_invoke(fn_, data) }
}

/// Invokes the retained callback from one initialized request.
///
/// # Safety
///
/// `msdata` must contain a valid callback and live argument.
#[inline]
unsafe fn invoke_state(msdata: *mut MultiStop) -> c_int {
    // SAFETY: `msdata` contains a valid callback and live argument.
    unsafe { bindings::rust_helper_stop_machine_invoke_state(msdata) }
}

/// Warns unless one early-boot participant is present.
///
/// # Safety
///
/// The caller must use this only on the retained early-boot path.
#[inline]
unsafe fn warn_threads(num_threads: c_uint) {
    // SAFETY: The helper performs only the retained boot-time assertion.
    unsafe { bindings::rust_helper_stop_machine_warn_threads(num_threads) };
}

/// Asserts that the CPU hotplug read lock is held.
///
/// # Safety
///
/// The caller must hold the retained CPU hotplug read lock.
#[inline]
unsafe fn lockdep_assert_cpus() {
    // SAFETY: The caller must hold the retained CPU hotplug read lock.
    unsafe { bindings::rust_helper_stop_machine_lockdep_assert_cpus() };
}

/// Asserts that the current CPU is inactive.
///
/// # Safety
///
/// `cpu` must identify the current CPU during CPU hotplug.
#[inline]
unsafe fn assert_inactive(cpu: c_int) {
    // SAFETY: `cpu` is the current inactive CPU during hotplug.
    unsafe { bindings::rust_helper_stop_machine_assert_inactive(cpu) };
}

/// Initializes one local stop completion.
///
/// # Safety
///
/// `done` must point to fresh writable completion storage.
#[inline]
unsafe fn done_init(done: *mut StopDone, nr_todo: c_uint) {
    // SAFETY: `done` points to fresh writable completion storage.
    unsafe { bindings::rust_helper_stop_machine_done_init(done, nr_todo) };
}

/// Waits for one initialized stop completion.
///
/// # Safety
///
/// `done` must be initialized, and the caller must be allowed to sleep.
#[inline]
unsafe fn done_wait(done: *mut StopDone) {
    // SAFETY: `done` is initialized and the caller permits sleeping.
    unsafe { bindings::rust_helper_stop_machine_done_wait(done) };
}

/// Tests whether one initialized stop completion is done.
///
/// # Safety
///
/// `done` must be initialized and owned by the caller.
#[inline]
unsafe fn done_complete(done: *mut StopDone) -> bool {
    // SAFETY: `done` is initialized and read only by its owner.
    unsafe { bindings::rust_helper_stop_machine_done_complete(done) }
}

/// Reads one completed stop result.
///
/// # Safety
///
/// `done` must be initialized and its completion must be published.
#[inline]
unsafe fn done_result(done: *mut StopDone) -> c_int {
    // SAFETY: Completion publication orders the retained result read.
    unsafe { bindings::rust_helper_stop_machine_done_result(done) }
}

/// Queues one callback on CPUs in a live mask.
///
/// # Safety
///
/// `mask` and `done` must remain live, `fn_` must be valid, and the caller must
/// serialize stop requests.
#[inline]
unsafe fn queue_cpus(
    mask: *const CpuMask,
    fn_: CpuStopFn,
    arg: *mut c_void,
    done: *mut StopDone,
) -> bool {
    // SAFETY: `mask` and `done` are live; the caller serializes stop requests.
    unsafe { bindings::rust_helper_stop_machine_queue_cpus(mask, fn_, arg, done) }
}

/// Acquires the retained stop-request serialization lock.
///
/// # Safety
///
/// The caller must be allowed to sleep and must later unlock the lock.
#[inline]
unsafe fn stop_cpus_lock() {
    // SAFETY: The caller permits sleeping before this serialized request.
    unsafe { bindings::rust_helper_stop_machine_stop_cpus_lock() };
}

/// Attempts to acquire the retained stop-request serialization lock.
///
/// # Safety
///
/// The caller must use this in the retained inactive-CPU busy-wait context.
#[inline]
unsafe fn stop_cpus_trylock() -> bool {
    // SAFETY: The caller holds the inactive-CPU hotplug contract.
    unsafe { bindings::rust_helper_stop_machine_stop_cpus_trylock() }
}

/// Releases the retained stop-request serialization lock.
///
/// # Safety
///
/// The caller must own the matching stop-request lock.
#[inline]
unsafe fn stop_cpus_unlock() {
    // SAFETY: The caller owns the matching stop-CPU serialization lock.
    unsafe { bindings::rust_helper_stop_machine_stop_cpus_unlock() };
}

/// Relaxes the CPU during a busy wait.
///
/// # Safety
///
/// The caller must remain in the retained busy-wait context.
#[inline]
unsafe fn cpu_relax() {
    // SAFETY: The helper issues only the retained busy-wait relaxation.
    unsafe { bindings::rust_helper_stop_machine_cpu_relax() };
}

/// Acquires the retained CPU hotplug read lock.
///
/// # Safety
///
/// The caller must later release the matching CPU hotplug read lock.
#[inline]
unsafe fn cpus_read_lock() {
    // SAFETY: The caller permits acquiring the CPU hotplug read lock.
    unsafe { bindings::rust_helper_stop_machine_cpus_read_lock() };
}

/// Releases the retained CPU hotplug read lock.
///
/// # Safety
///
/// The caller must own the matching CPU hotplug read lock.
#[inline]
unsafe fn cpus_read_unlock() {
    // SAFETY: The caller owns the matching CPU hotplug read lock.
    unsafe { bindings::rust_helper_stop_machine_cpus_read_unlock() };
}

/// Publishes the next state of one initialized stop request.
///
/// # Safety
///
/// `msdata` must be an initialized live request, and the caller must own the
/// protocol transition.
#[inline]
unsafe fn set_state(msdata: *mut MultiStop, state: c_uint) {
    // SAFETY: `msdata` is a live request initialized for this request.
    unsafe { ack_reset(msdata) };
    // SAFETY: This orders the acknowledgment reset before state publication.
    unsafe { write_barrier() };
    // SAFETY: The request remains live through all state transitions.
    unsafe { state_set(msdata, state) };
}

/// Acknowledges one request state and advances the last participant.
///
/// # Safety
///
/// `msdata` must be an initialized live request, and the caller must own one
/// request participation.
#[inline]
unsafe fn ack_state(msdata: *mut MultiStop) {
    // SAFETY: The request has one acknowledgment count per participating CPU.
    if unsafe { ack_dec_test(msdata) } {
        // SAFETY: The last acknowledgment observes the published state.
        let current = unsafe { state_get(msdata) };
        // SAFETY: The last participant owns the next state transition.
        unsafe { set_state(msdata, current + 1) };
    }
}

enum StopRun {
    Completed(c_int),
    RolledBack(c_int),
}

/// Runs one retained callback on each CPU in `mask`.
///
/// # Safety
///
/// `mask` and `fn_` must be valid for the request, and `arg` must point to
/// storage that remains live until all participating stoppers finish.
unsafe fn run_stop_cpus(
    entry: Entry,
    mask: *const CpuMask,
    nr_todo: c_uint,
    fn_: CpuStopFn,
    arg: *mut c_void,
) -> StopRun {
    let mut done = MaybeUninit::<StopDone>::uninit();
    // SAFETY: The local completion storage is writable and uninitialized.
    unsafe { done_init(done.as_mut_ptr(), nr_todo) };
    // SAFETY: The caller permits sleeping before the serialized stop request.
    unsafe { stop_cpus_lock() };
    if check_progress(entry) {
        rollback(entry);
        // SAFETY: This path acquired the serialization lock without work.
        unsafe { stop_cpus_unlock() };
        return StopRun::RolledBack(-(bindings::EIO as c_int));
    }
    // SAFETY: The request owns the serialization lock and live completion.
    let queued = unsafe { queue_cpus(mask, fn_, arg, done.as_mut_ptr()) };
    if !queued {
        rollback(entry);
        // SAFETY: This path acquired the serialization lock without work.
        unsafe { stop_cpus_unlock() };
        return StopRun::RolledBack(-(bindings::ENOENT as c_int));
    }
    // SAFETY: At least one stopper owns the initialized completion.
    unsafe { done_wait(done.as_mut_ptr()) };
    // SAFETY: Published completion orders the retained result read.
    let result = unsafe { done_result(done.as_mut_ptr()) };
    // SAFETY: All queued work completed before the serialization unlock.
    unsafe { stop_cpus_unlock() };
    StopRun::Completed(result)
}

/// Implements one CPU's retained multi-stop state machine.
///
/// # Safety
///
/// `data` must point to an initialized live `multi_stop_data` request. The C
/// stopper owns one request participation for this CPU.
#[export]
unsafe extern "C" fn rust_stop_machine_multi_cpu_stop(data: *mut c_void) -> c_int {
    let msdata = data.cast::<MultiStop>();
    // SAFETY: The stopper owns one request participation with migration disabled.
    let cpu = unsafe { cpu_id() };
    let mut curstate = bindings::multi_stop_state_MULTI_STOP_NONE as c_uint;
    let mut err: c_int = 0;
    // SAFETY: The caller owns the saved interrupt state for this participation.
    let flags = unsafe { save_flags() };
    // SAFETY: The request was initialized before the stopper was queued.
    let active = unsafe { active_cpus(msdata) };
    let cpumask: *const CpuMask;
    let is_active: bool;
    if active.is_null() {
        // SAFETY: The online mask remains live during the stopped request.
        cpumask = unsafe { online_mask() };
        // SAFETY: The CPU number and online mask are live.
        is_active = cpu == unsafe { first_cpu(cpumask) };
    } else {
        cpumask = active;
        // SAFETY: The retained mask remains live during the request.
        is_active = unsafe { test_cpu(cpu, cpumask) };
    }

    loop {
        // SAFETY: The live request owns its retained CPU policy.
        unsafe { yield_cpu(cpumask) };
        // SAFETY: The state field is synchronized through retained publication.
        let newstate = unsafe { state_get(msdata) };
        if newstate != curstate {
            curstate = newstate;
            match curstate {
                STATE_DISABLE_IRQ => {
                    // SAFETY: This participation has not disabled interrupts.
                    unsafe { disable_irq() };
                    // SAFETY: Stop-machine ownership requires hard-IRQ disable.
                    unsafe { hard_irq_disable() };
                }
                STATE_RUN if is_active => {
                    // SAFETY: The request owns a live callback and its argument.
                    err = unsafe { invoke_state(msdata) };
                }
                _ => {}
            }
            // SAFETY: Every participating CPU acknowledges every new state.
            unsafe { ack_state(msdata) };
        } else if curstate > STATE_PREPARE {
            // SAFETY: The stopped CPU owns disabled interrupts and diagnostics.
            unsafe { touch_nmi_watchdog() };
            // SAFETY: The stopped CPU suppresses RCU stall diagnostics.
            unsafe { rcu_momentary_eqs() };
        }
        if curstate == STATE_EXIT {
            break;
        }
    }

    // SAFETY: This path saved the interrupt state before disabling it.
    unsafe { restore_irq(flags) };
    err
}

/// Executes a stop callback on online CPUs while CPU hotplug is locked.
///
/// # Safety
///
/// `fn_` must be a valid non-sleeping callback, `data` must remain live for all
/// invocations, and the caller must own one CPU hotplug read lock.
#[export]
unsafe extern "C" fn stop_machine_cpuslocked(
    fn_: CpuStopFn,
    data: *mut c_void,
    cpus: *const CpuMask,
) -> c_int {
    let early_boot;
    #[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
    {
        early_boot = take_early_boot_override();
    }
    if check_entry(Entry::Cpuslocked) {
        return -(bindings::EIO as c_int);
    }
    #[cfg(not(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST))]
    {
        early_boot = false;
    }
    let num_threads = if early_boot {
        1
    } else {
        // SAFETY: The helper reads the retained online-CPU count.
        unsafe { num_online_cpus() }
    };
    let mut msdata = MaybeUninit::<MultiStop>::uninit();
    // SAFETY: The local retained request layout is writable and fresh.
    unsafe { init_data(msdata.as_mut_ptr(), fn_, data, num_threads, cpus) };
    // SAFETY: The caller holds the retained CPU hotplug read lock.
    unsafe { lockdep_assert_cpus() };

    // SAFETY: The retained initialization state remains live during this entry.
    if early_boot || !unsafe { state_initialized() } {
        // SAFETY: Early boot requires exactly one online CPU.
        unsafe { warn_threads(num_threads) };
        // SAFETY: This path is before stoppers exist and saves the IRQ state.
        let flags = unsafe { save_flags() };
        // SAFETY: The caller owns the pre-initialization interrupt transition.
        unsafe { disable_irq() };
        // SAFETY: Stop-machine execution requires hard-IRQ disable.
        unsafe { hard_irq_disable() };
        // SAFETY: The caller supplied a valid callback and data argument.
        let ret = unsafe { invoke(fn_, data) };
        // SAFETY: This path saved the interrupt state before disabling it.
        unsafe { restore_irq(flags) };
        complete(Entry::Cpuslocked);
        return ret;
    }

    // SAFETY: The request is initialized and owns the initial transition.
    unsafe { set_state(msdata.as_mut_ptr(), STATE_PREPARE) };
    // SAFETY: The online mask, callback, and request remain live.
    match unsafe {
        run_stop_cpus(
            Entry::Cpuslocked,
            online_mask(),
            num_threads,
            Some(rust_stop_machine_multi_cpu_stop),
            msdata.as_mut_ptr().cast::<c_void>(),
        )
    } {
        StopRun::Completed(ret) => {
            complete(Entry::Cpuslocked);
            ret
        }
        StopRun::RolledBack(ret) => ret,
    }
}

/// Executes a stop callback while CPU hotplug is locked by this entry.
///
/// # Safety
///
/// `fn_` must be a valid non-sleeping callback and `data` must remain live for
/// all invocations.
#[export]
unsafe extern "C" fn stop_machine(
    fn_: CpuStopFn,
    data: *mut c_void,
    cpus: *const CpuMask,
) -> c_int {
    if check_entry(Entry::StopMachine) {
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The entry owns the matching CPU hotplug lock transition.
    unsafe { cpus_read_lock() };
    if check_progress(Entry::StopMachine) {
        rollback(Entry::StopMachine);
        // SAFETY: This path acquired the matching CPU hotplug lock.
        unsafe { cpus_read_unlock() };
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The callback, data, and CPU mask remain live during this entry.
    let ret = unsafe { stop_machine_cpuslocked(fn_, data, cpus) };
    // SAFETY: This path acquired the matching CPU hotplug lock.
    unsafe { cpus_read_unlock() };
    complete(Entry::StopMachine);
    ret
}

#[cfg(CONFIG_SCHED_SMT)]
/// Executes a stop callback on all online threads of one SMT core.
///
/// # Safety
///
/// `fn_` must be a valid non-sleeping callback, `data` must remain live for all
/// invocations, and the caller must own one CPU hotplug read lock.
#[export]
unsafe extern "C" fn stop_core_cpuslocked(cpu: c_uint, fn_: CpuStopFn, data: *mut c_void) -> c_int {
    if check_entry(Entry::CoreCpuslocked) {
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The caller supplies a CPU with live SMT topology.
    let mask = unsafe { smt_mask(cpu) };
    // SAFETY: The SMT mask remains live while CPU hotplug is locked.
    let num_threads = unsafe { cpumask_weight(mask) };
    let mut msdata = MaybeUninit::<MultiStop>::uninit();
    // SAFETY: The local retained request layout is writable and fresh.
    unsafe { init_data(msdata.as_mut_ptr(), fn_, data, num_threads, mask) };
    // SAFETY: The caller holds the retained CPU hotplug read lock.
    unsafe { lockdep_assert_cpus() };
    // SAFETY: The request owns the initial state transition.
    unsafe { set_state(msdata.as_mut_ptr(), STATE_PREPARE) };
    // SAFETY: The SMT mask, callback, and request remain live.
    match unsafe {
        run_stop_cpus(
            Entry::CoreCpuslocked,
            mask,
            num_threads,
            Some(rust_stop_machine_multi_cpu_stop),
            msdata.as_mut_ptr().cast::<c_void>(),
        )
    } {
        StopRun::Completed(ret) => {
            complete(Entry::CoreCpuslocked);
            ret
        }
        StopRun::RolledBack(ret) => ret,
    }
}

/// Executes a stop callback from an inactive CPU during CPU hotplug.
///
/// # Safety
///
/// The local CPU must be inactive and the caller must own CPU hotplug. `fn_`
/// must be a valid non-sleeping callback and `data` must remain live for the
/// complete request.
#[export]
unsafe extern "C" fn stop_machine_from_inactive_cpu(
    fn_: CpuStopFn,
    data: *mut c_void,
    cpus: *const CpuMask,
) -> c_int {
    #[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
    let simulated = take_inactive_override();
    if check_entry(Entry::Inactive) {
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The local CPU number is stable while CPU hotplug is active.
    let cpu = unsafe { cpu_id() };
    #[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
    let mut test_active_mask = MaybeUninit::<CpuMask>::uninit();
    let active_count: c_uint;
    let active_mask_ptr: *const CpuMask;
    #[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
    {
        if simulated {
            // SAFETY: The test control checks the active KUnit context and
            // initializes one local cpumask excluding the synthetic local CPU.
            if !unsafe {
                bindings::rust_stop_machine_state_test_active_mask(
                    test_active_mask.as_mut_ptr(),
                    cpu,
                )
            } {
                rollback(Entry::Inactive);
                return -(bindings::EIO as c_int);
            }
            // The test control initialized the local active mask.
            active_mask_ptr = test_active_mask.as_ptr();
            // SAFETY: The initialized mask is live for this request.
            active_count = unsafe { cpumask_weight(active_mask_ptr) };
        } else {
            // SAFETY: The caller owns the retained inactive-CPU contract.
            unsafe { assert_inactive(cpu) };
            // SAFETY: The inactive-CPU path computes the retained active count.
            active_count = unsafe { num_active_cpus() };
            // SAFETY: The helper returns the retained live active-CPU mask.
            active_mask_ptr = unsafe { active_mask() };
        }
    }
    #[cfg(not(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST))]
    {
        // SAFETY: The caller owns the retained inactive-CPU contract.
        unsafe { assert_inactive(cpu) };
        // SAFETY: The inactive-CPU path computes the retained active count.
        active_count = unsafe { num_active_cpus() };
        // SAFETY: The helper returns the retained live active-CPU mask.
        active_mask_ptr = unsafe { active_mask() };
    }

    let num_threads = active_count + 1;
    let mut msdata = MaybeUninit::<MultiStop>::uninit();
    // SAFETY: The local retained request layout is writable and fresh.
    unsafe { init_data(msdata.as_mut_ptr(), fn_, data, num_threads, cpus) };

    loop {
        // SAFETY: This inactive CPU must not sleep before acquiring the mutex.
        if unsafe { stop_cpus_trylock() } {
            break;
        }
        // SAFETY: The busy wait uses only the retained CPU relaxation.
        unsafe { cpu_relax() };
    }
    if check_progress(Entry::Inactive) {
        rollback(Entry::Inactive);
        // SAFETY: This path acquired the serialization lock without work.
        unsafe { stop_cpus_unlock() };
        return -(bindings::EIO as c_int);
    }
    // SAFETY: The request is initialized and owns the initial transition.
    unsafe { set_state(msdata.as_mut_ptr(), STATE_PREPARE) };
    let mut done = MaybeUninit::<StopDone>::uninit();
    // SAFETY: The local completion storage is writable and uninitialized.
    unsafe { done_init(done.as_mut_ptr(), active_count) };
    // SAFETY: The active mask, callback, and completion remain live.
    unsafe {
        queue_cpus(
            active_mask_ptr,
            Some(rust_stop_machine_multi_cpu_stop),
            msdata.as_mut_ptr().cast::<c_void>(),
            done.as_mut_ptr(),
        );
    }
    // SAFETY: The local inactive CPU participates in the same request.
    let ret = unsafe { rust_stop_machine_multi_cpu_stop(msdata.as_mut_ptr().cast::<c_void>()) };
    loop {
        #[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
        if simulated && active_count == 0 {
            break;
        }
        // SAFETY: The completion is initialized and may now be observed.
        if unsafe { done_complete(done.as_mut_ptr()) } {
            break;
        }
        // SAFETY: This inactive CPU busy-waits without sleeping.
        unsafe { cpu_relax() };
    }
    // SAFETY: Published completion orders the retained result read.
    let done_ret = unsafe { done_result(done.as_mut_ptr()) };
    // SAFETY: All remote work completed before releasing serialization.
    unsafe { stop_cpus_unlock() };
    let result = if ret != 0 { ret } else { done_ret };
    complete(Entry::Inactive);
    result
}

/// Resets native stop-machine state-test counters and failure selection.
///
/// # Safety
///
/// The test runner must call this before selecting a failure.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TEST_MODE.store(TEST_MODE_NONE, Ordering::Relaxed);
}

/// Selects one entry for an entry-stage failure.
///
/// # Safety
///
/// The test runner must call this before invoking the selected entry.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

/// Selects one entry and stage for an injected failure.
///
/// # Safety
///
/// The stage must identify a documented native test stage.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

/// Returns the number of injected failures observed since reset.
///
/// # Safety
///
/// The test runner must serialize test transitions.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry-stage counter.
///
/// # Safety
///
/// Entry and stage indices must use documented enum values.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

/// Requests the controlled early-boot uninitialized path for one entry.
///
/// # Safety
///
/// The KUnit test runner must call this before the selected entry.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_force_early_boot() {
    TEST_MODE.store(TEST_MODE_EARLY_BOOT, Ordering::Release);
}

/// Requests the controlled inactive-CPU path for one entry.
///
/// # Safety
///
/// The KUnit test runner must call this before the selected entry.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_force_inactive() {
    TEST_MODE.store(TEST_MODE_INACTIVE, Ordering::Release);
}

/// Checks that no injected failure or path selection remains pending.
///
/// # Safety
///
/// The test runner must serialize reads and injections.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0
        && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
        && TEST_MODE.load(Ordering::Relaxed) == TEST_MODE_NONE
}

/// Checks that every native production entry recorded one completion.
///
/// # Safety
///
/// The test runner must invoke every entry after the last reset.
#[cfg(CONFIG_STOP_MACHINE_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_stop_machine_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
