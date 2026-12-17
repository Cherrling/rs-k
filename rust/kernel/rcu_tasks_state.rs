// SPDX-License-Identifier: GPL-2.0-only

//! Native classic Tasks RCU state.
//!
//! Rust directly defines the classic Tasks RCU callback, synchronize,
//! callback-barrier, diagnostic, query, and process-exit entries. Rust owns
//! callback enqueue policy, grace-period scheduling, callback fanout and
//! invocation, task and holdout scans, rollback order, and final release.
//! C retains task, list, callback, timer, workqueue, lock, wait, and diagnostic
//! layouts and primitives, plus the complete C implementations.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_ulong, c_void};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Rtp = bindings::rcu_tasks;
type Rtpcp = bindings::rcu_tasks_percpu;
type RcuHead = bindings::callback_head;
type RcuCallback = bindings::rcu_callback_t;
type Synchronize = bindings::rcu_synchronize;
type Holdouts = bindings::list_head;
type ExitIter = bindings::rcu_tasks_exit_iter;
type DoneContext = bindings::rcu_tasks_done_ctx;
type Timer = bindings::timer_list;
type Work = bindings::work_struct;

const STAGE_ENTRY: u32 = bindings::RUST_RCU_TASKS_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_RCU_TASKS_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_RCU_TASKS_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_RCU_TASKS_STAGE_COMPLETE;

const STATE_WAIT_CBS: c_int = bindings::RUST_RCU_TASKS_STATE_WAIT_WAIT_CBS as c_int;
const STATE_WAIT_GP: c_int = bindings::RUST_RCU_TASKS_STATE_WAIT_GP as c_int;
const STATE_PRE_WAIT_GP: c_int = bindings::RUST_RCU_TASKS_STATE_PRE_WAIT_GP as c_int;
const STATE_SCAN_TASKLIST: c_int = bindings::RUST_RCU_TASKS_STATE_SCAN_TASKLIST as c_int;
const STATE_POST_SCAN_TASKLIST: c_int = bindings::RUST_RCU_TASKS_STATE_POST_SCAN_TASKLIST as c_int;
const STATE_WAIT_SCAN_HOLDOUTS: c_int = bindings::RUST_RCU_TASKS_STATE_WAIT_SCAN_HOLDOUTS as c_int;
const STATE_SCAN_HOLDOUTS: c_int = bindings::RUST_RCU_TASKS_STATE_SCAN_HOLDOUTS as c_int;
const STATE_POST_GP: c_int = bindings::RUST_RCU_TASKS_STATE_POST_GP as c_int;
const STATE_INVOKE_CBS: c_int = bindings::RUST_RCU_TASKS_STATE_INVOKE_CBS as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Call = 1,
    Synchronize = 2,
    Barrier = 3,
    Show = 4,
    Torture = 5,
    GetKthread = 6,
    GetData = 7,
    ExitStart = 8,
    ExitFinish = 9,
}

#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 9;
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;

#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
    {
        // SAFETY: The C control only reads the current task command name.
        if unsafe { bindings::rust_rcu_tasks_state_test_active() } {
            let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
            COUNTS[index].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_RCU_TASKS_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
    {
        // SAFETY: The C control only reads the current task command name.
        if unsafe { bindings::rust_rcu_tasks_state_test_active() }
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

    #[cfg(not(CONFIG_RCU_TASKS_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
        false
    }
}

#[inline]
fn check(entry: Entry, stage: u32) -> bool {
    record(entry, stage);
    fail_point(entry, stage)
}

#[inline]
fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

#[inline]
fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

#[inline]
fn time_after(left: c_ulong, right: c_ulong) -> bool {
    (right.wrapping_sub(left) as c_long) < 0
}

#[inline]
fn time_before(left: c_ulong, right: c_ulong) -> bool {
    (left.wrapping_sub(right) as c_long) < 0
}

/// Returns the initialized classic Tasks RCU instance.
///
/// # Safety
///
/// The retained Tasks RCU instance is initialized before these entries run.
unsafe fn state() -> *mut Rtp {
    // SAFETY: This helper returns the static classic Tasks RCU instance.
    unsafe { bindings::rust_helper_rcu_tasks_state() }
}

/// Returns the current value of jiffies.
///
/// # Safety
///
/// The retained clock state is always readable.
unsafe fn jiffies() -> c_ulong {
    // SAFETY: This helper reads the retained kernel clock state.
    unsafe { bindings::rust_helper_rcu_tasks_jiffies() }
}

/// Returns the configured Tasks RCU kernel timer frequency.
///
/// # Safety
///
/// The retained HZ value is a build-time constant.
unsafe fn hz() -> c_ulong {
    // SAFETY: This helper returns the retained build-time clock rate.
    unsafe { bindings::rust_helper_rcu_tasks_hz() }
}

/// Updates the retained grace-period diagnostic state.
///
/// # Safety
///
/// `rtp` must remain live through the state update.
unsafe fn set_state(rtp: *mut Rtp, state: c_int) {
    // SAFETY: The helper writes only the retained diagnostic state.
    unsafe { bindings::rust_helper_rcu_tasks_set_state(rtp, state) };
}

/// Publishes one grace-period start timestamp.
///
/// # Safety
///
/// `rtp` must remain live through the timestamp update.
unsafe fn set_gp_start(rtp: *mut Rtp) {
    // SAFETY: The helper writes the retained start timestamp.
    unsafe { bindings::rust_helper_rcu_tasks_set_gp_start(rtp) };
}

/// Starts the classic grace-period sequence.
///
/// # Safety
///
/// The caller must hold `rtp`'s grace-period mutex.
unsafe fn sequence_start(rtp: *mut Rtp) {
    // SAFETY: The helper updates the retained grace-period sequence.
    unsafe { bindings::rust_helper_rcu_tasks_seq_start(rtp) };
}

/// Ends the classic grace-period sequence.
///
/// # Safety
///
/// The caller must hold `rtp`'s grace-period mutex.
unsafe fn sequence_end(rtp: *mut Rtp) {
    // SAFETY: The helper updates the retained grace-period sequence.
    unsafe { bindings::rust_helper_rcu_tasks_seq_end(rtp) };
}

/// Returns the retained grace-period sleep interval.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn gp_sleep(rtp: *mut Rtp) -> c_ulong {
    // SAFETY: The helper reads one initialized configuration field.
    unsafe { bindings::rust_helper_rcu_tasks_gp_sleep(rtp) }
}

/// Returns the configured initial holdout wait.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn init_fract(rtp: *mut Rtp) -> c_ulong {
    // SAFETY: The helper reads one initialized configuration field.
    unsafe { bindings::rust_helper_rcu_tasks_init_fract(rtp) }
}

/// Returns the configured lazy callback interval.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn lazy_jiffies(rtp: *mut Rtp) -> c_ulong {
    // SAFETY: The helper reads one initialized configuration field.
    unsafe { bindings::rust_helper_rcu_tasks_lazy_jiffies(rtp) }
}

/// Returns the published grace-period kthread pointer.
///
/// # Safety
///
/// `rtp` must remain live through the acquire read.
unsafe fn kthread(rtp: *mut Rtp) -> *mut bindings::task_struct {
    // SAFETY: The helper performs the retained acquire read.
    unsafe { bindings::rust_helper_rcu_tasks_kthread(rtp) }
}

/// Publishes the current task as the grace-period kthread.
///
/// # Safety
///
/// The current task must remain live for the lifetime of Tasks RCU.
unsafe fn publish_kthread(rtp: *mut Rtp) {
    // SAFETY: The helper releases publication of the retained pointer.
    unsafe { bindings::rust_helper_rcu_tasks_publish_kthread(rtp) };
}

/// Affinitizes the current task to housekeeping CPUs.
///
/// # Safety
///
/// The caller must be the Tasks RCU kthread.
unsafe fn housekeeping_affine() {
    // SAFETY: The helper changes only the current kthread affinity.
    unsafe { bindings::rust_helper_rcu_tasks_housekeeping_affine() };
}

/// Returns the retained scheduler-inactive predicate.
///
/// # Safety
///
/// The retained scheduler state is always readable.
unsafe fn scheduler_inactive() -> bool {
    // SAFETY: The helper reads one retained scheduler classification.
    unsafe { bindings::rust_helper_rcu_tasks_scheduler_inactive() }
}

/// Emits the established too-early synchronize warning.
///
/// # Safety
///
/// `rtp` must remain live through the diagnostic.
unsafe fn warn_too_soon(rtp: *mut Rtp) {
    // SAFETY: The helper prints only the retained flavor name.
    unsafe { bindings::rust_helper_rcu_tasks_warn_too_soon(rtp) };
}

/// Initializes a caller-owned callback head.
///
/// # Safety
///
/// `rhp` must be valid until the callback is invoked.
unsafe fn callback_init(rhp: *mut RcuHead, func: RcuCallback) {
    // SAFETY: The helper writes only the callback head fields.
    unsafe { bindings::rust_helper_rcu_tasks_callback_init(rhp, func) };
}

/// Tests whether a callback is the synchronous wake callback.
///
/// # Safety
///
/// The helper compares only callback function pointers.
unsafe fn is_wake_callback(func: RcuCallback) -> bool {
    // SAFETY: The helper performs only the established pointer comparison.
    unsafe { bindings::rust_helper_rcu_tasks_is_wake_callback(func) }
}

/// Returns the retained synchronous grace-period wake callback.
///
/// # Safety
///
/// The retained callback ABI is initialized as part of kernel startup.
unsafe fn wake_callback() -> RcuCallback {
    // SAFETY: The helper returns the retained callback function pointer.
    unsafe { bindings::rust_helper_rcu_tasks_wake_callback() }
}

/// Saves local interrupt state.
///
/// # Safety
///
/// The caller must pair this call with one IRQ restore.
unsafe fn irq_save(flags: *mut c_ulong) {
    // SAFETY: The helper saves the current interrupt state into `flags`.
    unsafe { bindings::rust_helper_rcu_tasks_irq_save(flags) };
}

/// Restores local interrupt state.
///
/// # Safety
///
/// `flags` must come from one matching IRQ save operation.
unsafe fn irq_restore(flags: c_ulong) {
    // SAFETY: The helper restores the caller-provided interrupt state.
    unsafe { bindings::rust_helper_rcu_tasks_irq_restore(flags) };
}

/// Enters a classic RCU read-side section.
///
/// # Safety
///
/// The caller must pair this call with one read unlock.
unsafe fn read_lock() {
    // SAFETY: The helper enters the retained RCU read-side section.
    unsafe { bindings::rust_helper_rcu_tasks_read_lock() };
}

/// Leaves a classic RCU read-side section.
///
/// # Safety
///
/// The caller must have entered one matching RCU read-side section.
unsafe fn read_unlock() {
    // SAFETY: The helper leaves the retained RCU read-side section.
    unsafe { bindings::rust_helper_rcu_tasks_read_unlock() };
}

/// Selects the retained per-CPU callback queue.
///
/// # Safety
///
/// RCU read locking must protect queue-limit updates.
unsafe fn enqueue_cpu(rtp: *mut Rtp) -> c_int {
    // SAFETY: The helper selects one possible CPU from retained state.
    unsafe { bindings::rust_helper_rcu_tasks_enqueue_cpu(rtp) }
}

/// Returns one per-CPU Tasks RCU state pointer.
///
/// # Safety
///
/// `cpu` must name an array slot in `rtp`.
unsafe fn percpu(rtp: *mut Rtp, cpu: c_int) -> *mut Rtpcp {
    // SAFETY: The helper resolves the retained per-CPU pointer.
    unsafe { bindings::rust_helper_rcu_tasks_percpu(rtp, cpu) }
}

/// Returns the owner of one per-CPU state.
///
/// # Safety
///
/// `rtpcp` must remain live for the read.
unsafe fn percpu_owner(rtpcp: *mut Rtpcp) -> *mut Rtp {
    // SAFETY: The helper reads the initialized owner field.
    unsafe { bindings::rust_helper_rcu_tasks_percpu_rtp(rtpcp) }
}

/// Attempts to lock one callback queue with IRQs already disabled.
///
/// # Safety
///
/// The caller must own one matching unlock on success.
unsafe fn percpu_trylock(rtpcp: *mut Rtpcp) -> bool {
    // SAFETY: The helper attempts the retained raw lock.
    unsafe { bindings::rust_helper_rcu_tasks_percpu_trylock(rtpcp) }
}

/// Locks one callback queue and saves IRQ state.
///
/// # Safety
///
/// The caller must own one matching unlock.
unsafe fn percpu_lock_irqsave(rtpcp: *mut Rtpcp, flags: *mut c_ulong) {
    // SAFETY: The helper acquires the lock and saves IRQ state.
    unsafe { bindings::rust_helper_rcu_tasks_percpu_lock_irqsave(rtpcp, flags) };
}

/// Records one contention retry under an already acquired queue lock.
///
/// # Safety
///
/// The caller must hold `rtpcp`'s queue lock with IRQs disabled.
unsafe fn enqueue_lock(rtpcp: *mut Rtpcp) -> c_ulong {
    // SAFETY: The helper acquires the lock and updates retry accounting.
    unsafe { bindings::rust_helper_rcu_tasks_enqueue_lock(rtpcp) }
}

/// Releases one callback queue and restores saved IRQ state.
///
/// # Safety
///
/// The caller must hold one matching queue lock.
unsafe fn percpu_unlock(rtpcp: *mut Rtpcp, flags: c_ulong) {
    // SAFETY: The helper releases the retained raw lock.
    unsafe { bindings::rust_helper_rcu_tasks_percpu_unlock(rtpcp, flags) };
}

/// Tests whether one callback list is initialized.
///
/// # Safety
///
/// `rtpcp` must remain live through the read.
unsafe fn cblist_enabled(rtpcp: *mut Rtpcp) -> bool {
    // SAFETY: The helper reads the retained list state.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_enabled(rtpcp) }
}

/// Initializes one retained callback list.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn cblist_init(rtpcp: *mut Rtpcp) {
    // SAFETY: The helper initializes the retained callback list.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_init(rtpcp) };
}

/// Tests whether one callback list is empty.
///
/// # Safety
///
/// `rtpcp` must remain live through the read.
unsafe fn cblist_empty(rtpcp: *mut Rtpcp) -> bool {
    // SAFETY: The helper reads the retained callback list.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_empty(rtpcp) }
}

/// Returns one callback-list count.
///
/// # Safety
///
/// `rtpcp` must remain live through the read.
unsafe fn cblist_count(rtpcp: *mut Rtpcp) -> c_long {
    // SAFETY: The helper reads the retained callback count.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_count(rtpcp) }
}

/// Enqueues one callback into a locked retained list.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn cblist_enqueue(rtpcp: *mut Rtpcp, rhp: *mut RcuHead) {
    // SAFETY: The helper enqueues one initialized callback.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_enqueue(rtpcp, rhp) };
}

/// Tests whether the lazy timer is pending.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn timer_pending(rtpcp: *mut Rtpcp) -> bool {
    // SAFETY: The helper reads the retained timer state.
    unsafe { bindings::rust_helper_rcu_tasks_timer_pending(rtpcp) }
}

/// Arms the lazy callback timer.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn timer_start(rtp: *mut Rtp, rtpcp: *mut Rtpcp) {
    // SAFETY: The helper computes and publishes the retained timer.
    unsafe { bindings::rust_helper_rcu_tasks_timer_start(rtp, rtpcp) };
}

/// Initializes one lazy timer callback.
///
/// # Safety
///
/// `rtpcp` must not have an initialized live timer.
unsafe fn timer_setup(rtpcp: *mut Rtpcp) {
    // SAFETY: The helper initializes the retained timer callback ABI.
    unsafe { bindings::rust_helper_rcu_tasks_timer_setup(rtpcp) };
}

/// Stores the retained urgent grace-period count.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn urgent_set(rtpcp: *mut Rtpcp, value: c_int) {
    // SAFETY: The helper writes one retained counter.
    unsafe { bindings::rust_helper_rcu_tasks_urgent_set(rtpcp, value as u32) };
}

/// Returns the retained urgent grace-period count.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn urgent_get(rtpcp: *mut Rtpcp) -> c_int {
    // SAFETY: The helper reads one retained counter.
    unsafe { bindings::rust_helper_rcu_tasks_urgent_get(rtpcp) as c_int }
}

/// Decrements the retained urgent grace-period count.
///
/// # Safety
///
/// The count must be positive and protected by the per-CPU lock.
unsafe fn urgent_dec(rtpcp: *mut Rtpcp) {
    // SAFETY: The helper updates the retained counter.
    unsafe { bindings::rust_helper_rcu_tasks_urgent_dec(rtpcp) };
}

/// Resets the retained urgent grace-period count.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn urgent_reset(rtpcp: *mut Rtpcp) {
    // SAFETY: The helper resets one retained counter.
    unsafe { bindings::rust_helper_rcu_tasks_urgent_reset(rtpcp) };
}

/// Tests whether adaptive callback queue adjustment is enabled.
///
/// # Safety
///
/// The retained configuration is immutable after initialization.
unsafe fn adjust_enabled() -> bool {
    // SAFETY: The helper reads one retained policy flag.
    unsafe { bindings::rust_helper_rcu_tasks_adjust_enabled() }
}

/// Returns the initialized callback CPU count.
///
/// # Safety
///
/// Callback lists must have been initialized.
unsafe fn cpu_ids() -> c_int {
    // SAFETY: The helper reads one initialized count.
    unsafe { bindings::rust_helper_rcu_tasks_cpu_ids() }
}

/// Reads the enqueue queue limit.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn enqueue_limit(rtp: *mut Rtp) -> c_int {
    // SAFETY: The helper performs the retained read.
    unsafe { bindings::rust_helper_rcu_tasks_enqueue_limit(rtp) }
}

/// Reads the dequeue queue limit without acquire ordering.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn dequeue_limit_read(rtp: *mut Rtp) -> c_int {
    // SAFETY: The helper reads the retained queue limit.
    unsafe { bindings::rust_helper_rcu_tasks_dequeue_limit_read(rtp) }
}

/// Locks the global callback queue configuration lock.
///
/// # Safety
///
/// The caller must own one matching unlock.
unsafe fn cbs_lock(rtp: *mut Rtp, flags: *mut c_ulong) {
    // SAFETY: The helper acquires the retained configuration lock.
    unsafe { bindings::rust_helper_rcu_tasks_cbs_lock(rtp, flags) };
}

/// Unlocks the global callback queue configuration lock.
///
/// # Safety
///
/// The caller must hold the matching lock.
unsafe fn cbs_unlock(rtp: *mut Rtp, flags: c_ulong) {
    // SAFETY: The helper releases the retained configuration lock.
    unsafe { bindings::rust_helper_rcu_tasks_cbs_unlock(rtp, flags) };
}

/// Returns the configured lock contention limit.
///
/// # Safety
///
/// The retained module parameter is always readable.
unsafe fn contend_limit() -> c_int {
    // SAFETY: The helper reads one retained configuration value.
    unsafe { bindings::rust_helper_rcu_tasks_contend_limit() }
}

/// Returns the configured lazy callback count limit.
///
/// # Safety
///
/// The retained module parameter is always readable.
unsafe fn lazy_limit() -> c_int {
    // SAFETY: The helper reads one retained configuration value.
    unsafe { bindings::rust_helper_rcu_tasks_lazy_limit() }
}

/// Switches callback enqueueing to per-CPU queues.
///
/// # Safety
///
/// The caller must hold the global callback configuration lock.
unsafe fn switch_per_cpu(rtp: *mut Rtp) {
    // SAFETY: The helper publishes the retained switch state.
    unsafe { bindings::rust_helper_rcu_tasks_switch_per_cpu(rtp) };
}

/// Starts switching callback enqueueing to CPU zero.
///
/// # Safety
///
/// The caller must hold the global callback configuration lock.
unsafe fn switch_cpu0_enqueue(rtp: *mut Rtp) {
    // SAFETY: The helper publishes the retained switch state.
    unsafe { bindings::rust_helper_rcu_tasks_switch_cpu0_enqueue(rtp) };
}

/// Finishes switching callback dequeueing to CPU zero.
///
/// # Safety
///
/// The caller must hold the global callback configuration lock and have
/// completed the preceding grace-period threshold.
unsafe fn finish_cpu0_dequeue(rtp: *mut Rtp) {
    // SAFETY: The helper publishes the retained queue-limit change.
    unsafe { bindings::rust_helper_rcu_tasks_finish_cpu0_dequeue(rtp) };
}

/// Warns if a non-dequeued CPU still owns callbacks.
///
/// # Safety
///
/// `rtpcp` must remain live through the diagnostic.
unsafe fn warn_nonzero_cbs(rtpcp: *mut Rtpcp) {
    // SAFETY: The helper inspects only the retained callback count.
    unsafe { bindings::rust_helper_rcu_tasks_warn_nonzero_cbs(rtpcp) };
}

/// Queues the retained deferred wakeup work.
///
/// # Safety
///
/// `rtpcp` must remain live until the IRQ work fires.
unsafe fn irq_work_queue(rtpcp: *mut Rtpcp) {
    // SAFETY: The helper publishes the retained IRQ work item.
    unsafe { bindings::rust_helper_rcu_tasks_irq_work_queue(rtpcp) };
}

/// Wakes the retained grace-period callback wait state.
///
/// # Safety
///
/// `rtp` must remain live through the wake operation.
unsafe fn cbs_wait_wake(rtp: *mut Rtp) {
    // SAFETY: The helper wakes the retained rcuwait owner.
    unsafe { bindings::rust_helper_rcu_tasks_cbs_wait_wake(rtp) };
}

/// Returns the first possible CPU.
///
/// # Safety
///
/// The retained CPU mask is initialized before Tasks RCU starts.
unsafe fn possible_first() -> c_int {
    // SAFETY: The helper reads the retained possible-CPU mask.
    unsafe { bindings::rust_helper_rcu_tasks_possible_first() }
}

/// Returns the next possible CPU.
///
/// # Safety
///
/// `cpu` must be a valid CPU identifier.
unsafe fn possible_next(cpu: c_int) -> c_int {
    // SAFETY: The helper reads the retained possible-CPU mask.
    unsafe { bindings::rust_helper_rcu_tasks_possible_next(cpu) }
}

/// Tests whether one CPU identifier is possible.
///
/// # Safety
///
/// The retained CPU mask is initialized before Tasks RCU starts.
unsafe fn cpu_possible(cpu: c_int) -> bool {
    // SAFETY: The helper reads the retained possible-CPU mask.
    unsafe { bindings::rust_helper_rcu_tasks_cpu_possible(cpu) }
}

/// Returns the acquire-ordered dequeue queue limit.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn dequeue_limit(rtp: *mut Rtp) -> c_int {
    // SAFETY: The helper performs the retained acquire read.
    unsafe { bindings::rust_helper_rcu_tasks_dequeue_limit(rtp) }
}

/// Returns the retained queue-collapse grace-period cookie.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn dequeue_gpseq(rtp: *mut Rtp) -> c_ulong {
    // SAFETY: The helper reads one retained sequence cookie.
    unsafe { bindings::rust_helper_rcu_tasks_dequeue_gpseq(rtp) }
}

/// Advances one segmented callback list.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn cblist_advance(rtp: *mut Rtp, rtpcp: *mut Rtpcp) {
    // SAFETY: The helper advances one retained callback list.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_advance(rtp, rtpcp) };
}

/// Accelerates one segmented callback list.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn cblist_accelerate(rtp: *mut Rtp, rtpcp: *mut Rtpcp) {
    // SAFETY: The helper accelerates one retained callback list.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_accelerate(rtp, rtpcp) };
}

/// Tests whether one callback list has pending callbacks.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn cblist_pending(rtpcp: *mut Rtpcp) -> bool {
    // SAFETY: The helper reads the retained callback segmentation.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_pending(rtpcp) }
}

/// Tests whether one callback list has ready callbacks.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn cblist_ready(rtpcp: *mut Rtpcp) -> bool {
    // SAFETY: The helper reads the retained callback segmentation.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_ready(rtpcp) }
}

/// Tests completion of one Tree RCU grace-period cookie.
///
/// # Safety
///
/// `cookie` must originate from the retained Tree RCU snapshot operation.
unsafe fn tree_rcu_done(cookie: c_ulong) -> bool {
    // SAFETY: The helper compares one valid Tree RCU cookie.
    unsafe { bindings::rust_helper_rcu_tasks_sync_rcu_done(cookie) }
}

/// Returns the configured collapse callback limit.
///
/// # Safety
///
/// The retained module parameter is always readable.
unsafe fn collapse_limit() -> c_int {
    // SAFETY: The helper reads one retained configuration value.
    unsafe { bindings::rust_helper_rcu_tasks_collapse_limit() }
}

/// Returns the callback fanout candidate index.
///
/// # Safety
///
/// `rtpcp` must remain live through the read.
unsafe fn work_candidate(rtp: *mut Rtp, rtpcp: *mut Rtpcp) -> c_int {
    // SAFETY: The helper reads the retained per-CPU array index.
    unsafe { bindings::rust_helper_rcu_tasks_work_candidate(rtp, rtpcp) }
}

/// Returns the possible-CPU count.
///
/// # Safety
///
/// The retained CPU mask is initialized before Tasks RCU starts.
unsafe fn possible_count() -> c_int {
    // SAFETY: The helper reads the retained possible-CPU count.
    unsafe { bindings::rust_helper_rcu_tasks_possible_count() }
}

/// Returns one retained per-CPU array entry.
///
/// # Safety
///
/// `index` must be in the initialized `rtpcp_array`.
unsafe fn array_item(rtp: *mut Rtp, index: c_int) -> *mut Rtpcp {
    // SAFETY: The helper resolves one retained array entry.
    unsafe { bindings::rust_helper_rcu_tasks_array_item(rtp, index) }
}

/// Returns one per-CPU state CPU number.
///
/// # Safety
///
/// `rtpcp` must remain live through the read.
unsafe fn rtpcp_cpu(rtpcp: *mut Rtpcp) -> c_int {
    // SAFETY: The helper reads one initialized per-CPU field.
    unsafe { bindings::rust_helper_rcu_tasks_rtpcp_cpu(rtpcp) }
}

/// Returns the workqueue CPU for one target.
///
/// # Safety
///
/// `cpu` must name a possible CPU.
unsafe fn work_cpu(cpu: c_int) -> c_int {
    // SAFETY: The helper selects the retained workqueue placement.
    unsafe { bindings::rust_helper_rcu_tasks_work_cpu(cpu) }
}

/// Queues one retained callback-invocation work item.
///
/// # Safety
///
/// `rtpcp` must remain live and `cpu` must be a valid workqueue CPU.
unsafe fn queue_work(rtpcp: *mut Rtpcp, cpu: c_int) {
    // SAFETY: The helper queues the retained work item.
    unsafe { bindings::rust_helper_rcu_tasks_queue_work(rtpcp, cpu) };
}

/// Initializes the temporary done-callback list.
///
/// # Safety
///
/// `ctx` must be writable for the duration of the callback batch.
unsafe fn done_init(ctx: *mut DoneContext) {
    // SAFETY: The helper initializes the retained callback-list wrapper.
    unsafe { bindings::rust_helper_rcu_tasks_done_init(ctx) };
}

/// Extracts ready callbacks into a temporary list.
///
/// # Safety
///
/// The caller must hold `rtpcp`'s lock and own `ctx`.
unsafe fn done_extract(rtpcp: *mut Rtpcp, ctx: *mut DoneContext) -> c_long {
    // SAFETY: The helper extracts one ready callback batch.
    unsafe { bindings::rust_helper_rcu_tasks_done_extract(rtpcp, ctx) }
}

/// Dequeues one callback from a temporary list.
///
/// # Safety
///
/// `ctx` must own one live extracted callback batch.
unsafe fn done_dequeue(ctx: *mut DoneContext) -> *mut RcuHead {
    // SAFETY: The helper removes one retained callback node.
    unsafe { bindings::rust_helper_rcu_tasks_done_dequeue(ctx) }
}

/// Invokes one ready callback through the retained callback ABI.
///
/// # Safety
///
/// `rhp` must identify one valid ready callback.
unsafe fn invoke_callback(rhp: *mut RcuHead) {
    // SAFETY: The helper invokes the retained callback ABI.
    unsafe { bindings::rust_helper_rcu_tasks_invoke_callback(rhp) };
}

/// Accounts one completed callback batch.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn cblist_add_len(rtpcp: *mut Rtpcp, len: c_long) {
    // SAFETY: The helper updates the retained callback count.
    unsafe { bindings::rust_helper_rcu_tasks_cblist_add_len(rtpcp, len) };
}

/// Locks the retained grace-period mutex.
///
/// # Safety
///
/// The caller must pair this call with one matching unlock.
unsafe fn gp_mutex_lock(rtp: *mut Rtp) {
    // SAFETY: The helper acquires the retained mutex.
    unsafe { bindings::rust_helper_rcu_tasks_mutex_lock(rtp) };
}

/// Unlocks the retained grace-period mutex.
///
/// # Safety
///
/// The caller must hold the matching mutex.
unsafe fn gp_mutex_unlock(rtp: *mut Rtp) {
    // SAFETY: The helper releases the retained mutex.
    unsafe { bindings::rust_helper_rcu_tasks_mutex_unlock(rtp) };
}

/// Publishes the current task into the retained rcuwait.
///
/// # Safety
///
/// The caller must eventually call the matching finish operation.
unsafe fn cbs_wait_prepare(rtp: *mut Rtp) {
    // SAFETY: The helper publishes the retained wait owner.
    unsafe { bindings::rust_helper_rcu_tasks_cbs_wait_prepare(rtp) };
}

/// Sets the current task to idle wait state.
///
/// # Safety
///
/// The caller must be in one prepared wait loop.
unsafe fn set_current_idle() {
    // SAFETY: The helper updates only the current task state.
    unsafe { bindings::rust_helper_rcu_tasks_set_current_idle() };
}

/// Schedules once in the retained wait loop.
///
/// # Safety
///
/// The caller must have set a valid sleep state.
unsafe fn schedule_once() {
    // SAFETY: The helper runs one retained scheduler transition.
    unsafe { bindings::rust_helper_rcu_tasks_schedule() };
}

/// Finishes the retained rcuwait publication.
///
/// # Safety
///
/// The caller must have completed one matching prepare operation.
unsafe fn cbs_wait_finish(rtp: *mut Rtp) {
    // SAFETY: The helper removes the retained wait owner.
    unsafe { bindings::rust_helper_rcu_tasks_cbs_wait_finish(rtp) };
}

/// Sleeps for the retained idle timeout.
///
/// # Safety
///
/// The caller must own one kthread or task sleep context.
unsafe fn schedule_timeout_idle(timeout: c_ulong) {
    // SAFETY: The helper runs the retained idle timeout transition.
    unsafe { bindings::rust_helper_rcu_tasks_schedule_timeout_idle(timeout) };
}

/// Sleeps for the retained PREEMPT_RT idle timeout.
///
/// # Safety
///
/// The caller must own one task sleep context.
unsafe fn schedule_hrtimer_idle(timeout: c_ulong) {
    // SAFETY: The helper runs the retained hard-hrtimer idle transition.
    unsafe { bindings::rust_helper_rcu_tasks_schedule_hrtimer_idle(timeout) };
}

/// Emits the retained unexpected-signal warning.
///
/// # Safety
///
/// The helper inspects only the current task.
unsafe fn warn_signal_pending() {
    // SAFETY: The helper emits the retained warning only.
    unsafe { bindings::rust_helper_rcu_tasks_warn_signal_pending() };
}

/// Performs one retained preemption point.
///
/// # Safety
///
/// The caller must be in a sleepable thread context.
unsafe fn cond_resched() {
    // SAFETY: The helper runs one retained scheduler point.
    unsafe { bindings::rust_helper_rcu_tasks_cond_resched() };
}

/// Waits for Tree RCU ordering required by Tasks RCU.
///
/// # Safety
///
/// The caller must be in one wait context accepted by `synchronize_rcu()`.
unsafe fn tree_rcu_sync() {
    // SAFETY: The helper executes the retained Tree RCU barrier.
    unsafe { bindings::rust_helper_rcu_tasks_rcu_sync() };
}

/// Initializes one local holdout list.
///
/// # Safety
///
/// `holdouts` must be writable for the grace-period scan.
unsafe fn holdouts_init(holdouts: *mut Holdouts) {
    // SAFETY: The helper initializes the retained list layout.
    unsafe { bindings::rust_helper_rcu_tasks_holdouts_init(holdouts) };
}

/// Tests whether one holdout list is empty.
///
/// # Safety
///
/// `holdouts` must be an initialized local list.
unsafe fn holdouts_empty(holdouts: *mut Holdouts) -> bool {
    // SAFETY: The helper reads the retained list layout.
    unsafe { bindings::rust_helper_rcu_tasks_holdouts_empty(holdouts) }
}

/// Returns the first holdout task.
///
/// # Safety
///
/// `holdouts` must contain initialized, pinned holdout nodes.
unsafe fn holdouts_first(holdouts: *mut Holdouts) -> *mut bindings::task_struct {
    // SAFETY: The helper converts one retained list node.
    unsafe { bindings::rust_helper_rcu_tasks_holdouts_first(holdouts) }
}

/// Returns the next holdout task.
///
/// # Safety
///
/// `task` must currently belong to `holdouts`.
unsafe fn holdouts_next(
    task: *mut bindings::task_struct,
    holdouts: *mut Holdouts,
) -> *mut bindings::task_struct {
    // SAFETY: The helper walks one retained task-list node.
    unsafe { bindings::rust_helper_rcu_tasks_holdouts_next(task, holdouts) }
}

/// Returns the first process for an RCU-protected task scan.
///
/// # Safety
///
/// The caller must hold an RCU read-side section.
unsafe fn process_first() -> *mut bindings::task_struct {
    // SAFETY: The helper reads the retained process-list head.
    unsafe { bindings::rust_helper_rcu_tasks_process_first() }
}

/// Returns the next process for an RCU-protected task scan.
///
/// # Safety
///
/// The caller must hold an RCU read-side section.
unsafe fn process_next(process: *mut bindings::task_struct) -> *mut bindings::task_struct {
    // SAFETY: The helper walks one RCU-protected task-list node.
    unsafe { bindings::rust_helper_rcu_tasks_process_next(process) }
}

/// Returns the first thread of one process.
///
/// # Safety
///
/// The caller must hold an RCU read-side section and keep `process` live.
unsafe fn thread_first(process: *mut bindings::task_struct) -> *mut bindings::task_struct {
    // SAFETY: The helper reads the retained thread-list head.
    unsafe { bindings::rust_helper_rcu_tasks_thread_first(process) }
}

/// Returns the next thread of one process.
///
/// # Safety
///
/// The caller must hold an RCU read-side section and keep `task` live.
unsafe fn thread_next(task: *mut bindings::task_struct) -> *mut bindings::task_struct {
    // SAFETY: The helper walks one RCU-protected thread node.
    unsafe { bindings::rust_helper_rcu_tasks_thread_next(task) }
}

/// Tests whether one task is current.
///
/// # Safety
///
/// `task` must remain live through the comparison.
unsafe fn is_current(task: *mut bindings::task_struct) -> bool {
    // SAFETY: The helper performs only the retained pointer comparison.
    unsafe { bindings::rust_helper_rcu_tasks_is_current(task) }
}

/// Tests whether one task is a retained holdout.
///
/// # Safety
///
/// `task` must remain live through the scheduler-field reads.
unsafe fn is_holdout(task: *mut bindings::task_struct) -> bool {
    // SAFETY: The helper reads only retained scheduler fields.
    unsafe { bindings::rust_helper_rcu_tasks_is_holdout(task) }
}

/// Tests whether one task's holdout-list node is unused.
///
/// # Safety
///
/// `task` must remain live through the list check.
unsafe fn holdout_list_empty(task: *mut bindings::task_struct) -> bool {
    // SAFETY: The helper reads one retained list node.
    unsafe { bindings::rust_helper_rcu_tasks_task_holdout_list_empty(task) }
}

/// Tests whether one task still has its holdout flag.
///
/// # Safety
///
/// `task` must remain live through the read.
unsafe fn holdout_flag(task: *mut bindings::task_struct) -> bool {
    // SAFETY: The helper performs one retained read-once access.
    unsafe { bindings::rust_helper_rcu_tasks_task_holdout_flag(task) }
}

/// Tests whether one task changed its voluntary context-switch count.
///
/// # Safety
///
/// `task` must remain live through both reads.
unsafe fn holdout_nvcsw_changed(task: *mut bindings::task_struct) -> bool {
    // SAFETY: The helper compares only retained task fields.
    unsafe { bindings::rust_helper_rcu_tasks_task_nvcsw_changed(task) }
}

/// Tests the nohz-idle holdout condition.
///
/// # Safety
///
/// `task` must remain live through the read.
unsafe fn holdout_nohz_idle(task: *mut bindings::task_struct) -> bool {
    // SAFETY: The helper reads only retained scheduler fields.
    unsafe { bindings::rust_helper_rcu_tasks_task_nohz_idle(task) }
}

/// Pins one task and adds it to a local holdout list.
///
/// # Safety
///
/// The task must be a live holdout and its list node must be unused.
unsafe fn holdout_pin(task: *mut bindings::task_struct, holdouts: *mut Holdouts) {
    // SAFETY: The helper pins and publishes one retained holdout task.
    unsafe { bindings::rust_helper_rcu_tasks_holdout_pin(task, holdouts) };
}

/// Removes one task from its holdout list and drops its reference.
///
/// # Safety
///
/// The task must be the current pinned holdout member.
unsafe fn holdout_remove(task: *mut bindings::task_struct) {
    // SAFETY: The helper removes and releases one retained holdout task.
    unsafe { bindings::rust_helper_rcu_tasks_holdout_remove(task) };
}

/// Requests an urgent quiescent state from one holdout.
///
/// # Safety
///
/// `task` must remain live through the request.
unsafe fn holdout_request_qs(task: *mut bindings::task_struct) {
    // SAFETY: The helper requests the retained urgent quiescent state.
    unsafe { bindings::rust_helper_rcu_tasks_holdout_request_qs(task) };
}

/// Emits one retained holdout-stall report.
///
/// # Safety
///
/// `task` must remain live and `firstreport` must be writable.
unsafe fn holdout_report(task: *mut bindings::task_struct, firstreport: *mut bool) {
    // SAFETY: The helper emits only the retained diagnostic output.
    unsafe { bindings::rust_helper_rcu_tasks_holdout_report(task, firstreport) };
}

/// Arms the retained do_exit stall timer.
///
/// # Safety
///
/// The timer must not already have an active publication.
unsafe fn exit_timer_add() {
    // SAFETY: The helper arms the retained exit-scan diagnostic timer.
    unsafe { bindings::rust_helper_rcu_tasks_exit_timer_add() };
}

/// Deletes and synchronizes the retained do_exit stall timer.
///
/// # Safety
///
/// The caller must have armed the matching timer.
unsafe fn exit_timer_delete() {
    // SAFETY: The helper synchronizes the retained diagnostic timer.
    unsafe { bindings::rust_helper_rcu_tasks_exit_timer_delete() };
}

/// Starts iteration over one per-CPU do_exit list.
///
/// # Safety
///
/// `rtp` must remain live and `iter` must remain writable until the matching
/// end operation.
unsafe fn exit_iter_begin(rtp: *mut Rtp, cpu: c_int, iter: *mut ExitIter) -> bool {
    // SAFETY: The helper initializes the retained exit-list iterator.
    unsafe { bindings::rust_helper_rcu_tasks_exit_iter_begin(rtp, cpu, iter) }
}

/// Returns the current task in one exit-list iterator.
///
/// # Safety
///
/// `iter` must own one live exit-list lock.
unsafe fn exit_iter_task(iter: *mut ExitIter) -> *mut bindings::task_struct {
    // SAFETY: The helper reads one retained iterator field.
    unsafe { bindings::rust_helper_rcu_tasks_exit_iter_task(iter) }
}

/// Advances one exit-list iterator.
///
/// # Safety
///
/// `iter` must hold the matching per-CPU lock.
unsafe fn exit_iter_advance(iter: *mut ExitIter) {
    // SAFETY: The helper advances the retained exit-list iterator.
    unsafe { bindings::rust_helper_rcu_tasks_exit_iter_advance(iter) };
}

/// Pauses one exit-list iterator while preserving its position.
///
/// # Safety
///
/// `iter` must hold the matching per-CPU lock and identify a live task.
unsafe fn exit_iter_pause(iter: *mut ExitIter) {
    // SAFETY: The helper preserves and resumes the retained iterator position.
    unsafe { bindings::rust_helper_rcu_tasks_exit_iter_pause(iter) };
}

/// Ends one exit-list iterator.
///
/// # Safety
///
/// `iter` must have been initialized by one begin operation.
unsafe fn exit_iter_end(iter: *mut ExitIter) {
    // SAFETY: The helper releases any retained exit-list lock.
    unsafe { bindings::rust_helper_rcu_tasks_exit_iter_end(iter) };
}

/// Returns the configured stall warning interval.
///
/// # Safety
///
/// The retained module parameter is always readable.
unsafe fn stall_timeout() -> c_int {
    // SAFETY: The helper reads one retained configuration value.
    unsafe { bindings::rust_helper_rcu_tasks_stall_timeout() }
}

/// Returns the configured pre-stall information interval.
///
/// # Safety
///
/// The retained module parameter is always readable.
unsafe fn stall_info() -> c_int {
    // SAFETY: The helper reads one retained configuration value.
    unsafe { bindings::rust_helper_rcu_tasks_stall_info() }
}

/// Returns the configured pre-stall information multiplier.
///
/// # Safety
///
/// The retained module parameter is always readable.
unsafe fn stall_info_mult() -> c_int {
    // SAFETY: The helper reads one retained configuration value.
    unsafe { bindings::rust_helper_rcu_tasks_stall_info_mult() }
}

/// Emits the retained pre-stall grace-period diagnostic.
///
/// # Safety
///
/// `rtp` must remain live through the diagnostic.
unsafe fn print_stall_info(rtp: *mut Rtp) {
    // SAFETY: The helper emits only the retained diagnostic output.
    unsafe { bindings::rust_helper_rcu_tasks_print_stall_info(rtp) };
}

/// Snapshots the retained callback-barrier sequence.
///
/// # Safety
///
/// `rtp` must remain live through the snapshot.
unsafe fn barrier_snapshot(rtp: *mut Rtp) -> c_ulong {
    // SAFETY: The helper snapshots one retained barrier sequence.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_snapshot(rtp) }
}

/// Tests one callback-barrier cookie.
///
/// # Safety
///
/// `cookie` must come from the matching snapshot operation.
unsafe fn barrier_done(rtp: *mut Rtp, cookie: c_ulong) -> bool {
    // SAFETY: The helper tests one valid retained barrier cookie.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_done(rtp, cookie) }
}

/// Emits one retained full memory barrier.
///
/// # Safety
///
/// The helper emits only the retained memory barrier.
unsafe fn memory_barrier() {
    // SAFETY: The helper executes the required full memory barrier.
    unsafe { bindings::rust_helper_rcu_tasks_memory_barrier() };
}

/// Locks the retained callback-barrier mutex.
///
/// # Safety
///
/// The caller must pair this call with one matching unlock.
unsafe fn barrier_lock(rtp: *mut Rtp) {
    // SAFETY: The helper acquires the retained barrier mutex.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_lock(rtp) };
}

/// Unlocks the retained callback-barrier mutex.
///
/// # Safety
///
/// The caller must hold the matching mutex.
unsafe fn barrier_unlock(rtp: *mut Rtp) {
    // SAFETY: The helper releases the retained barrier mutex.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_unlock(rtp) };
}

/// Starts one retained callback barrier.
///
/// # Safety
///
/// The caller must hold the barrier mutex.
unsafe fn barrier_start(rtp: *mut Rtp) {
    // SAFETY: The helper initializes one retained barrier operation.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_start(rtp) };
}

/// Entrains one retained callback-barrier marker.
///
/// # Safety
///
/// The callback queues must be initialized and `cpu` must be possible.
unsafe fn barrier_queue(rtp: *mut Rtp, cpu: c_int) -> bool {
    // SAFETY: The helper publishes one retained barrier callback.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_queue(rtp, cpu) }
}

/// Subtracts one initial callback-barrier count.
///
/// # Safety
///
/// The caller must own the retained barrier count transition.
unsafe fn barrier_subtract(rtp: *mut Rtp, value: c_int) -> bool {
    // SAFETY: The helper performs one retained atomic subtraction.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_subtract(rtp, value) }
}

/// Completes the retained callback-barrier wait.
///
/// # Safety
///
/// The barrier count reached zero through the matching transition.
unsafe fn barrier_complete(rtp: *mut Rtp) {
    // SAFETY: The helper completes the retained barrier wait.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_complete(rtp) };
}

/// Waits on the retained callback-barrier completion.
///
/// # Safety
///
/// The caller must hold the barrier mutex and have started the barrier.
unsafe fn barrier_wait(rtp: *mut Rtp) {
    // SAFETY: The helper waits on the retained completion.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_wait(rtp) };
}

/// Ends one retained callback barrier.
///
/// # Safety
///
/// The caller must hold the barrier mutex and have completed the wait.
unsafe fn barrier_end(rtp: *mut Rtp) {
    // SAFETY: The helper ends the retained barrier sequence.
    unsafe { bindings::rust_helper_rcu_tasks_barrier_end(rtp) };
}

/// Initializes one synchronous Tasks RCU stack request.
///
/// # Safety
///
/// `rs` must remain live until the callback is waited and destroyed.
unsafe fn sync_init(rs: *mut Synchronize) {
    // SAFETY: The helper initializes the retained stack completion and head.
    unsafe { bindings::rust_helper_rcu_tasks_sync_init(rs) };
}

/// Returns the retained synchronous wait state.
///
/// # Safety
///
/// `rtp` must remain live through the read.
unsafe fn wait_state(rtp: *mut Rtp) -> u32 {
    // SAFETY: The helper reads one retained task-state field.
    unsafe { bindings::rust_helper_rcu_tasks_wait_state(rtp) }
}

/// Waits for a synchronous stack callback.
///
/// # Safety
///
/// `rs` must own one initialized completion and callback publication.
unsafe fn sync_wait(rs: *mut Synchronize, state: u32) {
    // SAFETY: The helper waits on the retained stack completion.
    unsafe { bindings::rust_helper_rcu_tasks_sync_wait(rs, state) };
}

/// Tears down one completed synchronous stack request.
///
/// # Safety
///
/// `rs` must no longer have an outstanding callback.
unsafe fn sync_end(rs: *mut Synchronize) {
    // SAFETY: The helper destroys the retained on-stack callback head.
    unsafe { bindings::rust_helper_rcu_tasks_sync_end(rs) };
}

/// Emits retained kthread status output.
///
/// # Safety
///
/// `rtp` must remain live through the diagnostic.
unsafe fn show(rtp: *mut Rtp) {
    // SAFETY: The helper emits only the retained diagnostic output.
    unsafe { bindings::rust_helper_rcu_tasks_show(rtp) };
}

/// Emits retained torture statistics.
///
/// # Safety
///
/// `rtp` must remain live and string pointers must be valid for printing.
unsafe fn torture(rtp: *mut Rtp, tt: *mut c_char, tf: *mut c_char) {
    // SAFETY: The helper emits only the retained diagnostic output.
    unsafe { bindings::rust_helper_rcu_tasks_torture(rtp, tt, tf) };
}

/// Writes retained grace-period query fields.
///
/// # Safety
///
/// `flags` and `gp_seq` must be writable and `rtp` must remain live.
unsafe fn get_data(rtp: *mut Rtp, flags: *mut c_int, gp_seq: *mut c_ulong) {
    // SAFETY: The helper writes the retained query result.
    unsafe { bindings::rust_helper_rcu_tasks_get_data(rtp, flags, gp_seq) };
}

/// Disables preemption around one process-exit list update.
///
/// # Safety
///
/// The caller must pair this call with one matching enable.
unsafe fn preempt_disable() {
    // SAFETY: The helper disables retained local preemption.
    unsafe { bindings::rust_helper_rcu_tasks_preempt_disable() };
}

/// Enables preemption after one process-exit list update.
///
/// # Safety
///
/// The caller must have disabled matching preemption.
unsafe fn preempt_enable() {
    // SAFETY: The helper restores retained local preemption.
    unsafe { bindings::rust_helper_rcu_tasks_preempt_enable() };
}

/// Tests whether the current task is absent from its exit list.
///
/// # Safety
///
/// The helper reads only the current task layout.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
unsafe fn current_exit_empty() -> bool {
    // SAFETY: The helper reads one retained current-task list node.
    unsafe { bindings::rust_helper_rcu_tasks_current_exit_empty() }
}

/// Warns if the current task already has an exit-list node.
///
/// # Safety
///
/// The helper reads only the current task layout.
unsafe fn current_exit_duplicate_warn() {
    // SAFETY: The helper emits the retained duplicate-entry warning.
    unsafe { bindings::rust_helper_rcu_tasks_current_exit_duplicate_warn() };
}

/// Warns if the current task is already in its exit list.
///
/// # Safety
///
/// The helper reads only the current task layout.
unsafe fn current_exit_empty_warn() -> bool {
    // SAFETY: The helper emits the retained duplicate-entry warning.
    unsafe { bindings::rust_helper_rcu_tasks_current_exit_empty_warn() }
}

/// Records one exit-list CPU.
///
/// # Safety
///
/// Preemption must be disabled and the current task must be live.
unsafe fn exit_cpu_set() {
    // SAFETY: The helper writes one retained current-task field.
    unsafe { bindings::rust_helper_rcu_tasks_exit_cpu_set() };
}

/// Returns the per-CPU state selected by the current exit CPU.
///
/// # Safety
///
/// `rtp` must remain live and the current task must have recorded a CPU.
unsafe fn exit_rtpcp(rtp: *mut Rtp) -> *mut Rtpcp {
    // SAFETY: The helper resolves the retained per-CPU exit list.
    unsafe { bindings::rust_helper_rcu_tasks_exit_rtpcp(rtp) }
}

/// Verifies that one per-CPU exit list is initialized.
///
/// # Safety
///
/// The caller must hold the matching per-CPU lock.
unsafe fn exit_list_ready(rtpcp: *mut Rtpcp) -> bool {
    // SAFETY: The helper checks the retained list sentinel.
    unsafe { bindings::rust_helper_rcu_tasks_exit_list_ready(rtpcp) }
}

/// Adds the current task to one per-CPU exit list.
///
/// # Safety
///
/// The caller must hold the matching lock and an unused task-list node.
unsafe fn exit_task_add(rtpcp: *mut Rtpcp) {
    // SAFETY: The helper publishes the retained exit-list node.
    unsafe { bindings::rust_helper_rcu_tasks_exit_task_add(rtpcp) };
}

/// Removes the current task from its per-CPU exit list.
///
/// # Safety
///
/// The caller must hold the matching lock and own one linked task node.
unsafe fn exit_task_remove() {
    // SAFETY: The helper removes the retained exit-list node.
    unsafe { bindings::rust_helper_rcu_tasks_exit_task_remove() };
}

/// Enqueues one classic Tasks RCU callback.
///
/// # Safety
///
/// `rhp` must remain valid until its callback runs, and `func` must be a valid
/// callback for the lifetime of `rhp`.
unsafe fn enqueue_callback(entry: Entry, rhp: *mut RcuHead, func: RcuCallback) -> bool {
    // SAFETY: The caller provides the public callback ownership contract.
    let rtp = unsafe { state() };
    // SAFETY: `rtp` is the retained classic instance.
    let have_kthread = !unsafe { kthread(rtp) }.is_null();
    let mut flags = 0;

    // SAFETY: This enters the retained IRQ and RCU read-side guard pair.
    unsafe {
        irq_save(&mut flags);
        read_lock();
    }
    // SAFETY: The guards are active and the retained state is initialized.
    let cpu = unsafe { enqueue_cpu(rtp) };
    // SAFETY: The selected CPU belongs to the initialized array.
    let rtpcp = unsafe { percpu(rtp, cpu) };
    let mut retries = 0;
    // SAFETY: IRQs are disabled and one lock owner is acquired.
    if !unsafe { percpu_trylock(rtpcp) } {
        // SAFETY: The queue lock remains the one retained lock owner.
        retries = unsafe { enqueue_lock(rtpcp) };
    }

    if check(entry, STAGE_PROGRESS) {
        // SAFETY: These calls unwind the single held guard and lock pair.
        unsafe {
            percpu_unlock(rtpcp, flags);
            read_unlock();
        }
        // SAFETY: The outer saved IRQ state still belongs to this path.
        unsafe { irq_restore(flags) };
        rollback(entry);
        return false;
    }

    // SAFETY: The callback queue is initialized and owned by this lock.
    if !unsafe { cblist_enabled(rtpcp) } {
        // SAFETY: The retained list layout is writable under its queue lock.
        unsafe { cblist_init(rtpcp) };
    }

    // SAFETY: The lock protects all callback-list queries below.
    let mut needwake =
        (!have_kthread && unsafe { cblist_empty(rtpcp) }) || unsafe { is_wake_callback(func) };
    if !needwake {
        // SAFETY: The lock keeps callback counts stable for the policy test.
        needwake = unsafe { cblist_count(rtpcp) } == unsafe { lazy_limit() } as c_long;
    }
    if have_kthread && !needwake {
        // SAFETY: The lock keeps timer state stable for the policy test.
        if !unsafe { timer_pending(rtpcp) } {
            // SAFETY: The lock keeps the lazy interval stable.
            if unsafe { lazy_jiffies(rtp) } != 0 {
                // SAFETY: The timer belongs to the locked per-CPU state.
                unsafe { timer_start(rtp, rtpcp) };
            } else {
                // SAFETY: The callback list remains stable under its lock.
                needwake = unsafe { cblist_empty(rtpcp) };
            }
        }
    }
    if needwake {
        // SAFETY: The queue state is writable under its lock.
        unsafe { urgent_set(rtpcp, 3) };
    }
    // SAFETY: Callback fields and queue insertion are protected appropriately.
    unsafe {
        callback_init(rhp, func);
        cblist_enqueue(rtpcp, rhp);
    }
    // SAFETY: This releases the one held queue lock and guard pair.
    unsafe {
        percpu_unlock(rtpcp, flags);
    }

    // SAFETY: These are independent retained configuration queries.
    let need_adjust = unsafe { adjust_enabled() }
        && retries > unsafe { contend_limit() } as c_ulong
        && unsafe { enqueue_limit(rtp) } != unsafe { cpu_ids() };
    if need_adjust {
        let mut cflags = 0;
        // SAFETY: The global lock serializes queue-limit publication.
        unsafe { cbs_lock(rtp, &mut cflags) };
        // SAFETY: The global lock keeps the two queue limits stable.
        if unsafe { enqueue_limit(rtp) } != unsafe { cpu_ids() } {
            // SAFETY: The global lock owns the queue-limit publication.
            unsafe { switch_per_cpu(rtp) };
        }
        // SAFETY: The matching callback configuration lock is held.
        unsafe { cbs_unlock(rtp, cflags) };
    }
    // SAFETY: One matching RCU read-side section is active.
    unsafe { read_unlock() };
    // SAFETY: The outer saved local interrupt state still belongs to this path.
    unsafe { irq_restore(flags) };
    // SAFETY: This reads the retained pointer after interrupt restoration.
    if needwake && !unsafe { kthread(rtp) }.is_null() {
        // SAFETY: The per-CPU IRQ work item remains live with the array.
        unsafe { irq_work_queue(rtpcp) };
    }
    true
}

/// Detects one pending grace period or ready callback batch.
///
/// # Safety
///
/// `rtp` must remain live and its callback lists must be initialized.
unsafe fn need_gpcb(rtp: *mut Rtp) -> c_int {
    // SAFETY: This tests the retained collapse cookie.
    let mut gpdone = unsafe { tree_rcu_done(dequeue_gpseq(rtp)) };
    let mut ncbs: c_long = 0;
    let mut ncbsnz: c_long = 0;
    let mut needgpcb: c_int = 0;
    // SAFETY: The queue limit is acquire-published by callback initialization.
    let dequeue_limit = unsafe { dequeue_limit(rtp) };
    let mut cpu = 0;
    while cpu < dequeue_limit {
        // SAFETY: The initialized CPU mask classifies `cpu`.
        if unsafe { cpu_possible(cpu) } {
            // SAFETY: `cpu` is one initialized possible CPU.
            let rtpcp = unsafe { percpu(rtp, cpu) };
            // SAFETY: This is a retained lockless callback-count read.
            if unsafe { cblist_count(rtpcp) } != 0 {
                let mut flags = 0;
                // SAFETY: This acquires the queue lock and IRQ state together.
                unsafe { percpu_lock_irqsave(rtpcp, &mut flags) };
                // SAFETY: The queue lock keeps this count stable.
                let n = unsafe { cblist_count(rtpcp) };
                if n != 0 {
                    ncbs += n;
                    if cpu > 0 {
                        ncbsnz += n;
                    }
                }
                // SAFETY: These retained list transitions occur under the lock.
                unsafe {
                    cblist_advance(rtp, rtpcp);
                    cblist_accelerate(rtp, rtpcp);
                }
                // SAFETY: The queue lock protects urgent and segmentation state.
                if unsafe { urgent_get(rtpcp) } > 0 && unsafe { cblist_pending(rtpcp) } {
                    // SAFETY: The classifier reads one immutable policy field.
                    if unsafe { lazy_jiffies(rtp) } != 0 {
                        // SAFETY: The lock protects the urgent count.
                        unsafe { urgent_dec(rtpcp) };
                    }
                    needgpcb |= 0x3;
                } else if
                // SAFETY: The queue lock protects callback-list emptiness.
                unsafe { cblist_empty(rtpcp) } {
                    // SAFETY: The lock protects the urgent count.
                    unsafe { urgent_reset(rtpcp) };
                }
                // SAFETY: The lock protects ready-callback segmentation.
                if unsafe { cblist_ready(rtpcp) } {
                    needgpcb |= 0x1;
                }
                // SAFETY: This releases the one acquired queue lock.
                unsafe { percpu_unlock(rtpcp, flags) };
            }
        }
        cpu += 1;
    }

    // SAFETY: These retained configuration values are initialized.
    if unsafe { adjust_enabled() } && ncbs <= unsafe { collapse_limit() } as c_long {
        let mut flags = 0;
        // SAFETY: The global lock serializes queue-limit changes.
        unsafe { cbs_lock(rtp, &mut flags) };
        // SAFETY: The lock keeps the current enqueue limit stable.
        if unsafe { enqueue_limit(rtp) } > 1 {
            // SAFETY: The global lock owns this queue-limit transition.
            unsafe { switch_cpu0_enqueue(rtp) };
            gpdone = false;
        }
        // SAFETY: The matching global lock is held.
        unsafe { cbs_unlock(rtp, flags) };
    }

    // SAFETY: These retained policy values and queue limits are initialized.
    if unsafe { adjust_enabled() } && ncbsnz == 0 && gpdone {
        let mut flags = 0;
        // SAFETY: The global lock serializes queue-limit changes.
        unsafe { cbs_lock(rtp, &mut flags) };
        // SAFETY: The lock keeps both published limits stable.
        if unsafe { enqueue_limit(rtp) } < unsafe { dequeue_limit_read(rtp) } {
            // SAFETY: The global lock owns this queue-limit transition.
            unsafe { finish_cpu0_dequeue(rtp) };
        }
        // SAFETY: The lock keeps the resulting dequeue limit stable.
        if unsafe { dequeue_limit_read(rtp) } == 1 {
            // SAFETY: The CPU count and CPU mask are initialized.
            let ids = unsafe { cpu_ids() };
            let mut cpu = 1;
            while cpu < ids {
                // SAFETY: The initialized CPU mask classifies `cpu`.
                if unsafe { cpu_possible(cpu) } {
                    // SAFETY: `cpu` belongs to the initialized per-CPU array.
                    unsafe { warn_nonzero_cbs(percpu(rtp, cpu)) };
                }
                cpu += 1;
            }
        }
        // SAFETY: The matching global lock is held.
        unsafe { cbs_unlock(rtp, flags) };
    }
    needgpcb
}

/// Invokes ready callbacks from one per-CPU queue.
///
/// # Safety
///
/// `rtp` and `rtpcp` must remain live and belong to one initialized classic
/// Tasks RCU instance.
unsafe fn invoke_cbs(rtp: *mut Rtp, rtpcp: *mut Rtpcp) {
    // SAFETY: This reads retained array and queue limits.
    let mut index = unsafe { work_candidate(rtp, rtpcp) };
    // SAFETY: The initialized possible-CPU count bounds the retained array.
    let limit = unsafe { possible_count() };
    if index < limit {
        // SAFETY: `index` is in the initialized per-CPU pointer array.
        let next = unsafe { array_item(rtp, index) };
        // SAFETY: These calls read initialized per-CPU placement.
        if unsafe { rtpcp_cpu(next) } < unsafe { dequeue_limit(rtp) } {
            // SAFETY: These calls inspect one initialized peer.
            let selected_cpu = unsafe { work_cpu(rtpcp_cpu(next)) };
            // SAFETY: The peer and selected workqueue CPU are live.
            unsafe { queue_work(next, selected_cpu) };
            index += 1;
            if index < limit {
                // SAFETY: `index` remains in the initialized pointer array.
                let next = unsafe { array_item(rtp, index) };
                // SAFETY: These calls read initialized per-CPU placement.
                if unsafe { rtpcp_cpu(next) } < unsafe { dequeue_limit(rtp) } {
                    // SAFETY: These calls inspect one initialized peer.
                    let selected_cpu = unsafe { work_cpu(rtpcp_cpu(next)) };
                    // SAFETY: The peer and selected workqueue CPU are live.
                    unsafe { queue_work(next, selected_cpu) };
                }
            }
        }
    }

    // SAFETY: The queue lock does not protect the fast empty query in C.
    if unsafe { cblist_empty(rtpcp) } {
        return;
    }
    let mut done = MaybeUninit::<DoneContext>::uninit();
    let mut flags = 0;
    // SAFETY: These operations initialize one local callback batch.
    unsafe {
        done_init(done.as_mut_ptr());
        percpu_lock_irqsave(rtpcp, &mut flags);
        cblist_advance(rtp, rtpcp);
    }
    // SAFETY: The queue lock and done context are initialized and owned here.
    let len = unsafe { done_extract(rtpcp, done.as_mut_ptr()) };
    // SAFETY: This releases the one queue lock before callback execution.
    unsafe { percpu_unlock(rtpcp, flags) };
    loop {
        // SAFETY: The local context owns the extracted callback batch.
        let rhp = unsafe { done_dequeue(done.as_mut_ptr()) };
        if rhp.is_null() {
            break;
        }
        // SAFETY: Every dequeued callback is valid and ready for invocation.
        unsafe { invoke_callback(rhp) };
    }
    // SAFETY: Callback completion updates only the locked queue accounting.
    unsafe {
        percpu_lock_irqsave(rtpcp, &mut flags);
        cblist_add_len(rtpcp, len);
        cblist_accelerate(rtp, rtpcp);
        percpu_unlock(rtpcp, flags);
    }
}

/// Runs one classic Tasks RCU task-list grace period.
///
/// # Safety
///
/// The caller must hold the retained grace-period mutex.
unsafe fn wait_gp(rtp: *mut Rtp) {
    let mut holdouts = MaybeUninit::<Holdouts>::uninit();
    // SAFETY: The local list layout is initialized before any insertion.
    unsafe { holdouts_init(holdouts.as_mut_ptr()) };
    // SAFETY: The retained state and holdout list are valid.
    unsafe { set_state(rtp, STATE_PRE_WAIT_GP) };
    // SAFETY: This implements the retained pre-grace-period ordering.
    unsafe { tree_rcu_sync() };
    // SAFETY: The retained state is writable under the GP mutex.
    unsafe { set_state(rtp, STATE_SCAN_TASKLIST) };

    // SAFETY: RCU read locking protects the retained process/thread lists.
    unsafe { read_lock() };
    // SAFETY: The RCU-protected process walk starts at the first process.
    let mut process = unsafe { process_first() };
    while !process.is_null() {
        // SAFETY: `process` is live under the active RCU read-side section.
        let mut task = unsafe { thread_first(process) };
        while !task.is_null() {
            // SAFETY: These calls inspect one live RCU-protected task.
            if !unsafe { is_current(task) } && unsafe { is_holdout(task) } {
                // SAFETY: The task is live and its holdout node is unused.
                unsafe { holdout_pin(task, holdouts.as_mut_ptr()) };
            }
            // SAFETY: The current task remains live under the RCU lock.
            task = unsafe { thread_next(task) };
        }
        // SAFETY: The process remains live under the RCU lock.
        process = unsafe { process_next(process) };
    }
    // SAFETY: This leaves the one active RCU read-side section.
    unsafe { read_unlock() };

    // SAFETY: The retained state is writable under the GP mutex.
    unsafe { set_state(rtp, STATE_POST_SCAN_TASKLIST) };
    // SAFETY: The exit-list diagnostic timer is not active.
    unsafe { exit_timer_add() };
    // SAFETY: The initialized CPU mask starts a complete possible-CPU walk.
    let mut cpu = unsafe { possible_first() };
    while cpu >= 0 {
        let mut iter = MaybeUninit::<ExitIter>::uninit();
        // SAFETY: The iterator remains owned until the loop finishes.
        if unsafe { exit_iter_begin(rtp, cpu, iter.as_mut_ptr()) } {
            // SAFETY: The retained clock provides the initial pause boundary.
            let mut pause_at = unsafe { jiffies() }.wrapping_add(1);
            loop {
                // SAFETY: The iterator owns one live task under its queue lock.
                let task = unsafe { exit_iter_task(iter.as_mut_ptr()) };
                if task.is_null() {
                    break;
                }
                // SAFETY: The exit-list lock keeps the task's list node stable.
                let list_empty = unsafe { holdout_list_empty(task) };
                // SAFETY: `task` remains live under the exit-list lock.
                let not_current = !unsafe { is_current(task) };
                // SAFETY: `task` remains live under the exit-list lock.
                let holdout = unsafe { is_holdout(task) };
                if list_empty && not_current && holdout {
                    // SAFETY: The exiting task is live and its node is unused.
                    unsafe {
                        holdout_pin(task, holdouts.as_mut_ptr());
                    }
                }
                // SAFETY: The helper reads the retained clock.
                let now = unsafe { jiffies() };
                if !cfg!(CONFIG_PREEMPT_RT) && time_before(now, pause_at) {
                    // SAFETY: The iterator remains locked with a live position.
                    unsafe { exit_iter_advance(iter.as_mut_ptr()) };
                } else {
                    // SAFETY: This preserves and resumes the retained iterator.
                    unsafe { exit_iter_pause(iter.as_mut_ptr()) };
                    // SAFETY: The iterator remains locked after resumption.
                    pause_at = unsafe { jiffies() }.wrapping_add(1);
                }
            }
            // SAFETY: The exit-list iterator owns its remaining lock.
            unsafe { exit_iter_end(iter.as_mut_ptr()) };
        }
        // SAFETY: The retained CPU mask remains initialized.
        cpu = unsafe { possible_next(cpu) };
    }
    // SAFETY: The matching exit-list diagnostic timer is active.
    unsafe { exit_timer_delete() };

    // SAFETY: The retained clock and module parameters are readable.
    let mut lastreport = unsafe { jiffies() };
    let mut lastinfo = lastreport;
    // SAFETY: The retained pre-stall interval is readable.
    let mut rtsi = unsafe { stall_info() };
    let mut reported = false;
    // SAFETY: The per-grace-period initial wait is initialized.
    let mut fract = unsafe { init_fract(rtp) };
    // SAFETY: The local holdout list belongs to this grace-period owner.
    while !unsafe { holdouts_empty(holdouts.as_mut_ptr()) } {
        // SAFETY: The retained state is writable under the GP mutex.
        unsafe { set_state(rtp, STATE_WAIT_SCAN_HOLDOUTS) };
        if cfg!(CONFIG_PREEMPT_RT) {
            // SAFETY: This is the retained PREEMPT_RT wait primitive.
            unsafe { schedule_hrtimer_idle(fract) };
        } else {
            // SAFETY: This is the retained ordinary task wait primitive.
            unsafe { schedule_timeout_idle(fract) };
        }
        // SAFETY: The retained clock rate bounds the backoff interval.
        if fract < unsafe { hz() } {
            fract = fract.wrapping_add(1);
        }

        // SAFETY: These retained policy values are readable.
        let rtst = unsafe { stall_timeout() };
        // SAFETY: The retained clock is readable after the idle wait.
        let now = unsafe { jiffies() };
        let needreport = rtst > 0 && time_after(now, lastreport.wrapping_add(rtst as c_ulong));
        if needreport {
            lastreport = now;
            reported = true;
        }
        let mut firstreport = true;
        // SAFETY: The helper inspects only the current task for signals.
        unsafe { warn_signal_pending() };
        // SAFETY: The retained state is writable under the GP mutex.
        unsafe { set_state(rtp, STATE_SCAN_HOLDOUTS) };

        // SAFETY: The local list contains pinned, live holdout tasks.
        let mut task = unsafe { holdouts_first(holdouts.as_mut_ptr()) };
        while !task.is_null() {
            // SAFETY: The next member is saved before a possible removal.
            let next = unsafe { holdouts_next(task, holdouts.as_mut_ptr()) };
            // SAFETY: These calls read only one pinned live task.
            let remove = !unsafe { holdout_flag(task) }
                || unsafe { holdout_nvcsw_changed(task) }
                || !unsafe { is_holdout(task) }
                || unsafe { holdout_nohz_idle(task) };
            if remove {
                // SAFETY: This removes and releases the pinned member.
                unsafe { holdout_remove(task) };
            } else {
                // SAFETY: The task remains pinned and live.
                unsafe { holdout_request_qs(task) };
                if needreport {
                    // SAFETY: The report pointer names a local writable flag.
                    unsafe { holdout_report(task, &mut firstreport) };
                }
            }
            // SAFETY: The scan runs in a preemptible task context.
            unsafe { cond_resched() };
            task = next;
        }

        // SAFETY: The retained clock and policy fields are readable.
        let now = unsafe { jiffies() };
        if rtsi > 0 && !reported && time_after(now, lastinfo.wrapping_add(rtsi as c_ulong)) {
            lastinfo = now;
            // SAFETY: The retained multiplier is readable.
            rtsi = rtsi.wrapping_mul(unsafe { stall_info_mult() });
            // SAFETY: `rtp` remains live through the retained diagnostic.
            unsafe { print_stall_info(rtp) };
        }
    }

    // SAFETY: The retained state is writable under the GP mutex.
    unsafe { set_state(rtp, STATE_POST_GP) };
    // SAFETY: This implements the retained post-grace-period ordering.
    unsafe { tree_rcu_sync() };
}

/// Runs one classic Tasks RCU callback cycle.
///
/// # Safety
///
/// The caller must own the retained grace-period serialization contract.
unsafe fn one_gp(rtp: *mut Rtp, midboot: bool) {
    // SAFETY: This acquires the one retained GP mutex owner.
    unsafe { gp_mutex_lock(rtp) };
    let needgpcb;
    if midboot {
        needgpcb = 0x2;
    } else {
        // SAFETY: The caller owns the one retained GP mutex.
        unsafe { gp_mutex_unlock(rtp) };
        // SAFETY: The retained diagnostic state is writable.
        unsafe { set_state(rtp, STATE_WAIT_CBS) };
        // SAFETY: This publishes the retained rcuwait owner once.
        unsafe { cbs_wait_prepare(rtp) };
        loop {
            // SAFETY: The wait owner is prepared for each idle iteration.
            unsafe { set_current_idle() };
            // SAFETY: The retained callback lists are initialized.
            let observed = unsafe { need_gpcb(rtp) };
            if observed != 0 {
                needgpcb = observed;
                break;
            }
            // SAFETY: A wakeup causes this loop to reevaluate retained state.
            unsafe { schedule_once() };
        }
        // SAFETY: The matching retained wait owner is still active.
        unsafe { cbs_wait_finish(rtp) };
        // SAFETY: This reacquires the retained GP mutex.
        unsafe { gp_mutex_lock(rtp) };
    }

    if needgpcb & 0x2 != 0 {
        // SAFETY: The GP mutex serializes all retained GP state transitions.
        unsafe { set_state(rtp, STATE_WAIT_GP) };
        // SAFETY: The retained GP start time is writable.
        unsafe { set_gp_start(rtp) };
        // SAFETY: The GP mutex owns the retained sequence transition.
        unsafe { sequence_start(rtp) };
        // SAFETY: The task-list scan runs with the GP mutex held.
        unsafe { wait_gp(rtp) };
        // SAFETY: The GP mutex owns the matching sequence end.
        unsafe { sequence_end(rtp) };
    }

    // SAFETY: The retained diagnostic state is writable.
    unsafe { set_state(rtp, STATE_INVOKE_CBS) };
    // SAFETY: CPU zero is initialized in every supported Tasks RCU build.
    unsafe {
        invoke_cbs(rtp, percpu(rtp, 0));
    }
    // SAFETY: This releases the one held GP mutex.
    unsafe { gp_mutex_unlock(rtp) };
}

/// Runs the classic Tasks RCU grace-period kthread.
///
/// # Safety
///
/// `arg` must point to the live static classic Tasks RCU instance.
#[export]
unsafe extern "C" fn rust_rcu_tasks_kthread_entry(arg: *mut c_void) -> c_int {
    let rtp = arg.cast::<Rtp>();
    // SAFETY: The retained CPU mask is initialized before kthread spawn.
    let mut cpu = unsafe { possible_first() };
    while cpu >= 0 {
        // SAFETY: `cpu` belongs to the initialized per-CPU array.
        let rtpcp = unsafe { percpu(rtp, cpu) };
        // SAFETY: The kthread initializes each lazy timer exactly once.
        unsafe { timer_setup(rtpcp) };
        // SAFETY: The fresh per-CPU state accepts initial urgent policy.
        unsafe { urgent_set(rtpcp, 1) };
        // SAFETY: The retained CPU mask is initialized.
        cpu = unsafe { possible_next(cpu) };
    }
    // SAFETY: The kthread publishes its housekeeping affinity.
    unsafe { housekeeping_affine() };
    // SAFETY: The kthread publishes its liveness for grace-period starts.
    unsafe { publish_kthread(rtp) };
    loop {
        // SAFETY: This kthread owns one serialized callback cycle.
        unsafe { one_gp(rtp, false) };
        // SAFETY: This is the retained paranoid kthread sleep.
        unsafe { schedule_timeout_idle(gp_sleep(rtp)) };
    }
}

/// Executes the callback policy for one lazy timer firing.
///
/// # Safety
///
/// `tlp` must be the initialized retained per-CPU lazy timer callback.
#[export]
unsafe extern "C" fn rust_rcu_tasks_timer_entry(tlp: *mut Timer) {
    // SAFETY: The retained timer callback is called only for its lazy timer.
    let rtpcp = unsafe { bindings::rust_helper_rcu_tasks_timer_percpu(tlp) };
    if rtpcp.is_null() {
        return;
    }
    // SAFETY: `rtpcp` owns its initialized classic instance pointer.
    let rtp = unsafe { percpu_owner(rtpcp) };
    let mut flags = 0;
    // SAFETY: The retained timer state is protected by the queue lock.
    unsafe { percpu_lock_irqsave(rtpcp, &mut flags) };
    // SAFETY: These calls inspect only the locked callback and timer state.
    let needwake = !unsafe { cblist_empty(rtpcp) } && unsafe { lazy_jiffies(rtp) } != 0;
    if needwake {
        // SAFETY: The queue lock protects the urgent counter.
        if unsafe { urgent_get(rtpcp) } == 0 {
            // SAFETY: The queue lock protects the urgent counter.
            unsafe { urgent_set(rtpcp, 1) };
        }
        // SAFETY: The queue lock protects timer rearming.
        unsafe { timer_start(rtp, rtpcp) };
    }
    // SAFETY: This releases the one timer queue lock.
    unsafe { percpu_unlock(rtpcp, flags) };
    if needwake {
        // SAFETY: `rtp` remains live through the deferred wake.
        unsafe { cbs_wait_wake(rtp) };
    }
}

/// Executes one callback-invocation work item.
///
/// # Safety
///
/// `work` must be an initialized retained per-CPU callback work item.
#[export]
unsafe extern "C" fn rust_rcu_tasks_work_entry(work: *mut Work) {
    // SAFETY: The retained workqueue callback is called only for its work item.
    let rtpcp = unsafe { bindings::rust_helper_rcu_tasks_work_percpu(work) };
    if rtpcp.is_null() {
        return;
    }
    // SAFETY: `rtpcp` and its owner remain live with the static array.
    let rtp = unsafe { percpu_owner(rtpcp) };
    // SAFETY: The work item owns one callback-invocation batch.
    unsafe { invoke_cbs(rtp, rtpcp) };
}

/// Runs the classic Tasks RCU callback-barrier state machine.
///
/// # Safety
///
/// The caller must serialize the public entry through `entry`.
unsafe fn barrier_core(entry: Entry) -> bool {
    // SAFETY: This resolves the initialized classic Tasks RCU instance.
    let rtp = unsafe { state() };
    // SAFETY: This snapshots one retained callback-barrier sequence.
    let cookie = unsafe { barrier_snapshot(rtp) };
    // SAFETY: This acquires the one retained callback-barrier mutex.
    unsafe { barrier_lock(rtp) };

    if check(entry, STAGE_PROGRESS) {
        // SAFETY: This releases the single retained barrier mutex.
        unsafe { barrier_unlock(rtp) };
        rollback(entry);
        return false;
    }

    // SAFETY: The retained barrier mutex keeps its sequence stable.
    if unsafe { barrier_done(rtp, cookie) } {
        // SAFETY: This orders the completed-cookie path before unlock.
        unsafe {
            memory_barrier();
            barrier_unlock(rtp);
        }
        return true;
    }

    // SAFETY: The barrier mutex owns the complete retained barrier transition.
    unsafe { barrier_start(rtp) };
    // SAFETY: The initialized CPU mask and acquire-published limit are valid.
    let mut cpu = unsafe { possible_first() };
    while cpu >= 0 {
        // SAFETY: The retained dequeue limit bounds barrier marker insertion.
        if cpu >= unsafe { dequeue_limit(rtp) } {
            break;
        }
        // SAFETY: The initialized callback list accepts one marker callback.
        unsafe { barrier_queue(rtp, cpu) };
        // SAFETY: This walks the initialized possible-CPU mask.
        cpu = unsafe { possible_next(cpu) };
    }
    // SAFETY: The initial count transition owns one possible completion.
    if unsafe { barrier_subtract(rtp, 2) } {
        // SAFETY: This completes the retained completion that just reached zero.
        unsafe { barrier_complete(rtp) };
    }
    // SAFETY: The completion has all required callback or initial releases.
    unsafe { barrier_wait(rtp) };
    // SAFETY: The barrier mutex owns the sequence end and final release.
    unsafe {
        barrier_end(rtp);
        barrier_unlock(rtp);
    }
    true
}

/// Runs the classic Tasks RCU synchronous grace-period state machine.
///
/// # Safety
///
/// The caller must satisfy the public `synchronize_rcu_tasks()` contract.
unsafe fn synchronize_core(entry: Entry) -> bool {
    // SAFETY: This resolves the initialized classic Tasks RCU instance.
    let rtp = unsafe { state() };
    // SAFETY: This tests the retained scheduler activation state.
    if unsafe { scheduler_inactive() } {
        // SAFETY: This emits only the retained too-early warning.
        unsafe { warn_too_soon(rtp) };
        return true;
    }

    if check(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }

    // SAFETY: This reads the acquire-published retained kthread pointer.
    if !unsafe { kthread(rtp) }.is_null() {
        let mut sync = MaybeUninit::<Synchronize>::uninit();
        // SAFETY: The stack request is initialized before publication.
        unsafe { sync_init(sync.as_mut_ptr()) };
        // SAFETY: This resolves the retained synchronous wake callback.
        let wake = unsafe { wake_callback() };
        // SAFETY: The public callback entry queues the retained wake callback.
        unsafe { call_rcu_tasks(&mut (*sync.as_mut_ptr()).head, wake) };
        // SAFETY: The retained task state is one valid wait state.
        let state = unsafe { wait_state(rtp) };
        // SAFETY: The callback and completion own the stack request lifetime.
        unsafe { sync_wait(sync.as_mut_ptr(), state) };
        // SAFETY: The callback completed before stack-head teardown.
        unsafe { sync_end(sync.as_mut_ptr()) };
    } else {
        // SAFETY: With no kthread, this caller owns one mid-boot GP cycle.
        unsafe { one_gp(rtp, true) };
    }
    true
}

/// Queues one callback for a classic Tasks RCU grace period.
///
/// # Safety
///
/// `head` must remain valid until `func` is invoked.
#[export]
unsafe extern "C" fn call_rcu_tasks(head: *mut RcuHead, func: RcuCallback) {
    if check(Entry::Call, STAGE_ENTRY) {
        return;
    }
    // SAFETY: The caller owns the public callback lifetime contract.
    if !unsafe { enqueue_callback(Entry::Call, head, func) } {
        return;
    }
    complete(Entry::Call);
}

/// Waits for one classic Tasks RCU grace period.
///
/// # Safety
///
/// The caller must satisfy the blocking `synchronize_rcu_tasks()` contract.
#[export]
unsafe extern "C" fn synchronize_rcu_tasks() {
    if check(Entry::Synchronize, STAGE_ENTRY) {
        return;
    }
    // SAFETY: The caller owns the public synchronous grace-period contract.
    if !unsafe { synchronize_core(Entry::Synchronize) } {
        return;
    }
    complete(Entry::Synchronize);
}

/// Waits for in-flight classic Tasks RCU callbacks.
///
/// # Safety
///
/// The caller must satisfy the blocking `rcu_barrier_tasks()` contract.
#[export]
unsafe extern "C" fn rcu_barrier_tasks() {
    if check(Entry::Barrier, STAGE_ENTRY) {
        return;
    }
    // SAFETY: The caller owns the public callback-barrier contract.
    if !unsafe { barrier_core(Entry::Barrier) } {
        return;
    }
    complete(Entry::Barrier);
}

/// Prints retained classic Tasks RCU kthread status.
///
/// # Safety
///
/// The retained classic Tasks RCU instance is live.
#[export]
unsafe extern "C" fn show_rcu_tasks_classic_gp_kthread() {
    if check(Entry::Show, STAGE_ENTRY) {
        return;
    }
    if check(Entry::Show, STAGE_PROGRESS) {
        rollback(Entry::Show);
        return;
    }
    // SAFETY: This emits the retained classic status diagnostic.
    unsafe { show(state()) };
    complete(Entry::Show);
}

/// Prints retained classic Tasks RCU torture statistics.
///
/// # Safety
///
/// String pointers must be valid for the duration of the diagnostic.
#[export]
unsafe extern "C" fn rcu_tasks_torture_stats_print(tt: *mut c_char, tf: *mut c_char) {
    if check(Entry::Torture, STAGE_ENTRY) {
        return;
    }
    if check(Entry::Torture, STAGE_PROGRESS) {
        rollback(Entry::Torture);
        return;
    }
    // SAFETY: This emits only the retained torture diagnostic.
    unsafe { torture(state(), tt, tf) };
    complete(Entry::Torture);
}

/// Returns the retained classic Tasks RCU grace-period kthread.
///
/// # Safety
///
/// The retained classic Tasks RCU instance is live.
#[export]
unsafe extern "C" fn get_rcu_tasks_gp_kthread() -> *mut bindings::task_struct {
    if check(Entry::GetKthread, STAGE_ENTRY) {
        return core::ptr::null_mut();
    }
    if check(Entry::GetKthread, STAGE_PROGRESS) {
        rollback(Entry::GetKthread);
        return core::ptr::null_mut();
    }
    // SAFETY: This reads the retained kthread pointer.
    let task = unsafe { kthread(state()) };
    complete(Entry::GetKthread);
    task
}

/// Writes classic Tasks RCU grace-period query data.
///
/// # Safety
///
/// `flags` and `gp_seq` must be writable.
#[export]
unsafe extern "C" fn rcu_tasks_get_gp_data(flags: *mut c_int, gp_seq: *mut c_ulong) {
    if check(Entry::GetData, STAGE_ENTRY) {
        return;
    }
    if check(Entry::GetData, STAGE_PROGRESS) {
        rollback(Entry::GetData);
        return;
    }
    // SAFETY: The caller provides two writable result pointers.
    unsafe { get_data(state(), flags, gp_seq) };
    complete(Entry::GetData);
}

/// Adds the current task to the classic Tasks RCU exit list.
///
/// # Safety
///
/// The caller must follow the retained `do_exit()` list lifecycle.
#[export]
unsafe extern "C" fn exit_tasks_rcu_start() {
    if check(Entry::ExitStart, STAGE_ENTRY) {
        return;
    }
    // SAFETY: This emits the retained duplicate-entry warning.
    unsafe { current_exit_duplicate_warn() };
    // SAFETY: The current task is pinned by the process-exit path.
    unsafe { preempt_disable() };
    if check(Entry::ExitStart, STAGE_PROGRESS) {
        // SAFETY: This restores the matching preemption guard.
        unsafe { preempt_enable() };
        rollback(Entry::ExitStart);
        return;
    }
    // SAFETY: Preemption is disabled and the static array is initialized.
    unsafe {
        exit_cpu_set();
        let rtp = state();
        let rtpcp = exit_rtpcp(rtp);
        let mut flags = 0;
        percpu_lock_irqsave(rtpcp, &mut flags);
        exit_list_ready(rtpcp);
        exit_task_add(rtpcp);
        percpu_unlock(rtpcp, flags);
        preempt_enable();
    }
    complete(Entry::ExitStart);
}

/// Removes the current task from the classic Tasks RCU exit list.
///
/// # Safety
///
/// The caller must follow the retained `do_exit()` list lifecycle.
#[export]
unsafe extern "C" fn exit_tasks_rcu_finish() {
    if check(Entry::ExitFinish, STAGE_ENTRY) {
        return;
    }
    // SAFETY: This emits the retained missing-entry warning.
    unsafe {
        current_exit_empty_warn();
    }
    if check(Entry::ExitFinish, STAGE_PROGRESS) {
        rollback(Entry::ExitFinish);
        return;
    }
    // SAFETY: The current task recorded its exit CPU before list insertion.
    unsafe {
        let rtpcp = exit_rtpcp(state());
        let mut flags = 0;
        percpu_lock_irqsave(rtpcp, &mut flags);
        exit_task_remove();
        percpu_unlock(rtpcp, flags);
    }
    complete(Entry::ExitFinish);
}

/// # Safety
///
/// The test runner must pass valid callback fixtures and serialize execution.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
unsafe fn test_run_entry(entry: u32, head: *mut RcuHead, func: RcuCallback) {
    // SAFETY: Test dispatch runs only with initialized public API fixtures.
    unsafe {
        match entry {
            1 => call_rcu_tasks(head, func),
            2 => synchronize_rcu_tasks(),
            3 => rcu_barrier_tasks(),
            4 => show_rcu_tasks_classic_gp_kthread(),
            5 => rcu_tasks_torture_stats_print(core::ptr::null_mut(), core::ptr::null_mut()),
            6 => {
                let _ = get_rcu_tasks_gp_kthread();
            }
            7 => {
                let mut flags = 0;
                let mut seq = 0;
                rcu_tasks_get_gp_data(&mut flags, &mut seq);
            }
            8 => exit_tasks_rcu_start(),
            9 => {
                if current_exit_empty() {
                    exit_tasks_rcu_start();
                }
                exit_tasks_rcu_finish();
            }
            _ => {}
        }
    }
}

/// Resets native Tasks RCU state-test counters and failure selection.
///
/// # Safety
///
/// The test runner must call this before selecting a failure.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

/// Selects an entry for a stage-zero failure.
///
/// # Safety
///
/// The test runner must call this before invoking the selected entry.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

/// Selects an entry and stage for one injected failure.
///
/// # Safety
///
/// The stage must identify one exported test stage.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

/// Returns the number of injected failures observed since reset.
///
/// # Safety
///
/// The test runner owns serialization of test transitions.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry-stage counter.
///
/// # Safety
///
/// Entry and stage indices must use the documented enum values.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

/// Dispatches one production entry for controlled failure testing.
///
/// # Safety
///
/// The test runner must reset counters and supply valid fixture objects.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_run(
    entry: u32,
    head: *mut RcuHead,
    func: RcuCallback,
) -> i64 {
    let before = FAILURES.load(Ordering::Relaxed);
    if entry == 0 || entry as usize > ENTRY_COUNT {
        return -i64::from(bindings::EINVAL);
    }
    // SAFETY: The test dispatches only public APIs with live fixtures.
    unsafe { test_run_entry(entry, head, func) };
    if FAILURES.load(Ordering::Relaxed) != before {
        -i64::from(bindings::EIO)
    } else {
        0
    }
}

/// Checks that no test failure selection remains pending.
///
/// # Safety
///
/// The test runner must serialize reads and injections.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

/// Checks that every production entry recorded one completion.
///
/// # Safety
///
/// The test runner must invoke every entry after the last reset.
#[cfg(CONFIG_RCU_TASKS_STATE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_rcu_tasks_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let index = (entry - 1) * STAGE_COUNT + STAGE_COMPLETE as usize;
        if COUNTS[index].load(Ordering::Acquire) == 0 {
            return false;
        }
    }
    true
}
