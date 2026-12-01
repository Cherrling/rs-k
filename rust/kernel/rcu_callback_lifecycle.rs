// SPDX-License-Identifier: GPL-2.0-only

//! Native Tree RCU callback lifecycle.
//!
//! Rust directly defines `call_rcu()` and `rcu_do_batch()`. Rust also defines
//! `call_rcu_hurry()` when `CONFIG_RCU_LAZY` is enabled. Rust owns callback
//! validation, preparation, lazy and hurry policy, per-CPU handoff, batch
//! orchestration, callback invocation, time limits, requeue decisions, and
//! release accounting. C retains RCU layouts, locks, IRQ primitives,
//! debug-head state, NOCB internals, tracepoints, grace-period state, and the
//! callback ABI.

use crate::bindings;
use crate::ffi::c_long;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type RcuData = bindings::rcu_data;
type RcuHead = bindings::callback_head;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    QueueEntry = 0,
    QueueAlign = 1,
    QueueFunc = 2,
    QueueDebug = 3,
    QueuePrepare = 4,
    QueueLazy = 5,
    QueueIrq = 6,
    QueueRdp = 7,
    QueueEnabled = 8,
    QueueOverload = 9,
    QueueOffload = 10,
    QueueCore = 11,
    QueueComplete = 12,
    BatchEntry = 13,
    BatchEmpty = 14,
    BatchExtract = 15,
    BatchInvoke = 16,
    BatchBreak = 17,
    BatchFinish = 18,
    BatchComplete = 19,
}

#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
const STAGE_COUNT: usize = 20;
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
    false
}

/// Resets native RCU callback counters and failure selection.
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_callback_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native RCU callback stage counter.
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_callback_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected RCU callback failures.
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_callback_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one RCU callback stage for the next injected failure.
#[cfg(CONFIG_RCU_CALLBACK_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_rcu_callback_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Queues one validated callback according to the supplied lazy policy.
///
/// # Safety
///
/// `head` must be a valid caller-owned RCU head. `func` must remain callable
/// until the callback is invoked. The function is callable from all contexts
/// accepted by the kernel API.
unsafe fn queue_callback(head: *mut RcuHead, func: bindings::rcu_callback_t, lazy_in: bool) {
    record(Stage::QueueEntry);
    if inject_failure(Stage::QueueEntry) {
        return;
    }

    // SAFETY: The public callback API supplies a caller-owned rcu_head.
    unsafe { bindings::rust_helper_rcu_head_misaligned(head) };
    record(Stage::QueueAlign);
    // SAFETY: A NULL callback is rejected before any head state is changed.
    if unsafe { bindings::rust_helper_rcu_callback_missing(func) } {
        return;
    }
    record(Stage::QueueFunc);
    // SAFETY: debugobjects validates whether this head was already queued.
    if unsafe { bindings::rust_helper_rcu_debug_head_queue(head) } {
        record(Stage::QueueDebug);
        // SAFETY: The helper reports the double queue and installs the leak
        // callback, preserving the established diagnostics.
        unsafe { bindings::rust_helper_rcu_report_double_free(head) };
        return;
    }

    // SAFETY: The callback and head are valid and the debug queue accepted
    // this transition.
    unsafe { bindings::rust_helper_rcu_prepare_head(head, func) };
    record(Stage::QueuePrepare);
    // SAFETY: IRQ state is restored on every path after this helper.
    let flags = unsafe { bindings::rust_helper_rcu_irq_save() };
    record(Stage::QueueIrq);
    // SAFETY: Interrupts are disabled, so the per-CPU data is stable.
    let rdp = unsafe { bindings::rust_helper_rcu_current_rdp() };
    // SAFETY: The per-CPU data remains stable with interrupts disabled.
    unsafe { bindings::rust_helper_rcu_check_online(rdp) };
    record(Stage::QueueRdp);

    // SAFETY: The per-CPU callback list remains stable with interrupts off.
    let lazy = unsafe { bindings::rust_helper_rcu_lazy_for(lazy_in) };
    record(Stage::QueueLazy);
    // SAFETY: The per-CPU callback list remains stable with interrupts off.
    if !unsafe { bindings::rust_helper_rcu_cblist_enabled(rdp) } {
        // SAFETY: This performs the validated early-boot callback-list setup.
        unsafe { bindings::rust_helper_rcu_prepare_cblist(rdp) };
    }
    record(Stage::QueueEnabled);

    // SAFETY: The callback list is enabled and interrupts remain disabled.
    unsafe { bindings::rust_helper_rcu_check_overload(rdp) };
    record(Stage::QueueOverload);
    // SAFETY: Interrupts remain disabled while the offload state is sampled.
    if unsafe { bindings::rust_helper_rcu_rdp_offloaded(rdp) } {
        record(Stage::QueueOffload);
        // SAFETY: NOCB handoff owns the required locking and wakeup state.
        unsafe { bindings::rust_helper_rcu_call_nocb(rdp, head, flags, lazy) };
    } else {
        record(Stage::QueueCore);
        // SAFETY: Core handoff owns callback-list publication and forcing.
        unsafe { bindings::rust_helper_rcu_call_core(rdp, head, flags) };
    }
    // SAFETY: This restores the IRQ state saved before per-CPU access.
    unsafe { bindings::rust_helper_rcu_irq_restore(flags) };
    record(Stage::QueueComplete);
}

/// Queues an RCU callback with the default lazy policy.
///
/// # Safety
///
/// `head` must be a valid caller-owned RCU head. `func` must remain callable
/// until the callback is invoked. The function is callable from all contexts
/// accepted by the kernel API.
#[export]
unsafe extern "C" fn call_rcu(head: *mut RcuHead, func: bindings::rcu_callback_t) {
    // SAFETY: The public API contract is forwarded unchanged.
    unsafe {
        queue_callback(head, func, bindings::rust_helper_rcu_default_lazy());
    }
}

/// Queues an RCU callback that must hurry grace-period processing.
///
/// # Safety
///
/// `head` must be a valid caller-owned RCU head. `func` must remain callable
/// until the callback is invoked. The function is callable from all contexts
/// accepted by the kernel API.
#[cfg(CONFIG_RCU_LAZY)]
#[export]
unsafe extern "C" fn call_rcu_hurry(head: *mut RcuHead, func: bindings::rcu_callback_t) {
    // SAFETY: The public API contract is forwarded unchanged.
    unsafe { queue_callback(head, func, false) };
}

/// Invokes ready Tree RCU callbacks for one CPU.
///
/// # Safety
///
/// `rdp` must identify the current CPU's live `rcu_data` in a context accepted
/// by RCU core processing. The function owns no callback storage after it
/// returns.
#[export]
unsafe extern "C" fn rcu_do_batch(rdp: *mut RcuData) {
    record(Stage::BatchEntry);
    if inject_failure(Stage::BatchEntry) {
        return;
    }
    // SAFETY: The caller supplies the current CPU's RCU data.
    if !unsafe { bindings::rust_helper_rcu_batch_ready(rdp) } {
        // SAFETY: The caller supplies the current CPU's RCU data.
        unsafe { bindings::rust_helper_rcu_batch_empty(rdp) };
        record(Stage::BatchEmpty);
        return;
    }

    let mut context = MaybeUninit::<bindings::rust_rcu_batch_context>::uninit();
    // SAFETY: The helper initializes the complete batch context and transfers
    // ready callbacks into its local callback list.
    unsafe {
        bindings::rust_helper_rcu_batch_extract(rdp, context.as_mut_ptr());
    }
    // SAFETY: The helper initialized every field of the batch context.
    let context = unsafe { context.assume_init_mut() };
    record(Stage::BatchExtract);

    let mut count: c_long = 0;
    loop {
        // SAFETY: The batch context owns all extracted callbacks.
        let head = unsafe { bindings::rust_helper_rcu_batch_dequeue(context) };
        if head.is_null() {
            break;
        }
        count += 1;
        record(Stage::BatchInvoke);
        // SAFETY: The extracted head is live and owned by this batch.
        let func = unsafe { bindings::rust_helper_rcu_batch_callback_begin(rdp, head) };
        if let Some(func) = func {
            // SAFETY: The RCU callback ABI requires a live head pointer.
            unsafe { func(head) };
        }
        // SAFETY: This closes the callback execution lockdep annotation.
        unsafe { bindings::rust_helper_rcu_batch_callback_end() };

        // SAFETY: The context and current CPU state govern batch throttling.
        if unsafe { bindings::rust_helper_rcu_batch_should_break(rdp, context, count) } {
            record(Stage::BatchBreak);
            break;
        }
    }

    // SAFETY: The callback loop has stopped and the context owns remaining
    // callbacks. The helper updates counts and requeues them.
    unsafe {
        bindings::rust_helper_rcu_batch_finish(rdp, context, count);
    }
    record(Stage::BatchFinish);
    record(Stage::BatchComplete);
}
