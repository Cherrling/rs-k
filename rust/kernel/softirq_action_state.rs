// SPDX-License-Identifier: GPL-2.0-only

//! Native generic softirq registration, raise, dispatch, and completion state.
//!
//! Rust directly defines the non-RT generic softirq production entries. It
//! owns action publication, pending-bit coalescing, the bounded ascending
//! dispatch loop, restart and wake decisions, context restoration, and the
//! ksoftirqd and ktimerd callback decisions.
//!
//! C retains the action and per-CPU pending storage, architecture own-stack
//! switching, interrupt and preemption primitives, callbacks, accounting,
//! tracing, CPU-hotplug thread registration, the complete Fallback and
//! C-only implementations, and the complete PREEMPT_RT implementation.

use crate::bindings;
#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
use crate::ffi::{c_int, c_ulong};
use core::ffi::c_void;
use macros::export;

type Action = Option<unsafe extern "C" fn()>;
#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
type TestContext = bindings::softirq_action_state_test_context;

const MAX_SOFTIRQ_RESTART: u32 = 10;

const FAIL_OPEN_AFTER_PUBLISH: u32 = 0;
const FAIL_RAISE_AFTER_PENDING: u32 = 1;
const FAIL_DISPATCH_AFTER_CLEAR: u32 = 2;

trait Backend: Sized {
    /// Returns the registered action for one generic softirq vector.
    ///
    /// # Safety
    ///
    /// `nr` must be within the fixed softirq-vector table.
    unsafe fn action(&self, nr: u32) -> Action;

    /// Publishes one action into the fixed softirq-vector table.
    ///
    /// # Safety
    ///
    /// `nr` must be within the fixed table and `action` must remain live for
    /// every future pending dispatch.
    unsafe fn set_action(&self, nr: u32, action: Action);

    /// Returns the current CPU's pending softirq bitmap.
    ///
    /// # Safety
    ///
    /// The caller must use the current CPU's retained pending storage.
    unsafe fn pending(&self) -> u32;

    /// Replaces the current CPU's pending softirq bitmap.
    ///
    /// # Safety
    ///
    /// The caller must own the current CPU's pending publication transaction.
    unsafe fn set_pending(&self, pending: u32);

    /// Coalesces bits into the current CPU's pending softirq bitmap.
    ///
    /// # Safety
    ///
    /// The retained backend must provide atomic current-CPU publication.
    unsafe fn or_pending(&self, pending: u32);

    /// Reports whether the caller is in an interrupt or softirq context.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained kernel context.
    unsafe fn in_interrupt(&self) -> bool;

    /// Saves local IRQ state and disables local IRQs.
    ///
    /// # Safety
    ///
    /// The caller must restore the returned state before leaving the scope.
    unsafe fn irq_save(&self) -> c_ulong;

    /// Restores local IRQ state saved by `irq_save`.
    ///
    /// # Safety
    ///
    /// `flags` must come from the matching retained save operation.
    unsafe fn irq_restore(&self, flags: c_ulong);

    /// Enables local IRQs through the retained context primitive.
    ///
    /// # Safety
    ///
    /// The caller must own the corresponding IRQ-disabled region.
    unsafe fn irq_enable(&self);

    /// Disables local IRQs through the retained context primitive.
    ///
    /// # Safety
    ///
    /// The caller must own the corresponding IRQ-enabled region.
    unsafe fn irq_disable(&self);

    /// Asserts the irqoff entry precondition in the retained implementation.
    ///
    /// # Safety
    ///
    /// The caller must issue this only for an irqoff publication entry.
    unsafe fn assert_irqs_disabled(&self) {
        // The production backend overrides this retained assertion.
    }

    /// Enters one softirq execution context.
    ///
    /// # Safety
    ///
    /// The caller must pair this with `context_end`.
    unsafe fn context_begin(&self);

    /// Leaves one softirq execution context.
    ///
    /// # Safety
    ///
    /// The caller must have entered the same context with `context_begin`.
    unsafe fn context_end(&self);

    /// Begins retained lockdep softirq context.
    ///
    /// # Safety
    ///
    /// The caller must pair this with `lockdep_end`.
    unsafe fn lockdep_begin(&self) -> bool;

    /// Ends retained lockdep softirq context.
    ///
    /// # Safety
    ///
    /// `in_hardirq` must be the value returned by `lockdep_begin`.
    unsafe fn lockdep_end(&self, in_hardirq: bool);

    /// Enters retained softirq accounting.
    ///
    /// # Safety
    ///
    /// The caller must pair this with `account_end`.
    unsafe fn account_begin(&self);

    /// Leaves retained softirq accounting.
    ///
    /// # Safety
    ///
    /// The caller must have entered softirq accounting.
    unsafe fn account_end(&self);

    /// Reads the current task flags.
    ///
    /// # Safety
    ///
    /// The caller must run on a live current task.
    unsafe fn current_flags(&self) -> c_ulong;

    /// Clears `PF_MEMALLOC` from the current task flags.
    ///
    /// # Safety
    ///
    /// The caller must own the borrowed task flag transaction.
    unsafe fn clear_memalloc(&self);

    /// Restores the previous `PF_MEMALLOC` bit on the current task.
    ///
    /// # Safety
    ///
    /// `flags` must be the value observed by `current_flags`.
    unsafe fn restore_memalloc(&self, flags: c_ulong);

    /// Reads the current preemption count.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained execution context.
    unsafe fn preempt_count(&self) -> c_int;

    /// Repairs the current preemption count after one callback.
    ///
    /// # Safety
    ///
    /// `count` must be the value observed before the callback.
    unsafe fn set_preempt_count(&self, count: c_int);

    /// Accounts one dispatched vector.
    ///
    /// # Safety
    ///
    /// `nr` must identify a live generic softirq vector.
    unsafe fn kstat(&self, nr: u32);

    /// Emits the retained softirq-raise trace event.
    ///
    /// # Safety
    ///
    /// `nr` must identify a generic softirq vector.
    unsafe fn trace_raise(&self, nr: u32);

    /// Emits the retained softirq-entry trace event.
    ///
    /// # Safety
    ///
    /// `nr` must identify the vector about to be invoked.
    unsafe fn trace_entry(&self, nr: u32);

    /// Emits the retained softirq-exit trace event.
    ///
    /// # Safety
    ///
    /// `nr` must identify the vector just invoked.
    unsafe fn trace_exit(&self, nr: u32);

    /// Reports a callback preemption-count mismatch through retained C.
    ///
    /// # Safety
    ///
    /// The caller must have observed the mismatch on a live vector.
    unsafe fn report_preempt(&self, nr: u32, action: Action, previous: c_int, current: c_int);

    /// Reads the retained kernel jiffies value.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained kernel execution context.
    unsafe fn jiffies(&self) -> c_ulong;

    /// Returns the retained two-millisecond dispatch bound.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained kernel execution context.
    unsafe fn max_time(&self) -> c_ulong;

    /// Applies the retained wrapping comparison `time_before`.
    ///
    /// # Safety
    ///
    /// Both values must use the retained jiffies representation.
    unsafe fn time_before(&self, now: c_ulong, end: c_ulong) -> bool;

    /// Reports whether the scheduler requests rescheduling.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained kernel execution context.
    unsafe fn need_resched(&self) -> bool;

    /// Reports one RCU quiescent state after a ksoftirqd pass.
    ///
    /// # Safety
    ///
    /// The caller must have completed the retained callback pass.
    unsafe fn rcu_qs(&self);

    /// Returns the retained forced-thread decision state.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained kernel execution context.
    unsafe fn force_irqthreads(&self) -> bool;

    /// Returns whether this CPU currently owns a ksoftirqd task.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained kernel execution context.
    unsafe fn has_ksoftirqd(&self) -> bool;

    /// Wakes the current CPU's ksoftirqd if one is published.
    ///
    /// # Safety
    ///
    /// Interrupts must be disabled and the caller must not run in an
    /// interrupt or softirq context.
    unsafe fn wake_ksoftirqd(&self);

    /// Enters the retained ksoftirqd execution guard.
    ///
    /// # Safety
    ///
    /// The caller must pair this with `run_end`.
    unsafe fn run_begin(&self);

    /// Leaves the retained ksoftirqd execution guard.
    ///
    /// # Safety
    ///
    /// The caller must have entered the same guard with `run_begin`.
    unsafe fn run_end(&self);

    /// Issues a scheduler point after a complete ksoftirqd pass.
    ///
    /// # Safety
    ///
    /// The caller must have left the retained execution guard.
    unsafe fn cond_resched(&self);

    /// Reads the current CPU's forced-thread timer bitmap.
    ///
    /// # Safety
    ///
    /// The caller must run in the retained kernel execution context.
    unsafe fn timer_pending(&self) -> c_ulong;

    /// Clears the current CPU's forced-thread timer bitmap.
    ///
    /// # Safety
    ///
    /// The caller must own the ktimerd transfer transaction.
    unsafe fn timer_set(&self, pending: c_ulong);

    /// Coalesces one forced-thread timer bit.
    ///
    /// # Safety
    ///
    /// The caller must publish on the current CPU while IRQs are disabled.
    unsafe fn timer_or(&self, pending: c_ulong);

    /// Returns the per-dispatch restart bound.
    ///
    /// # Safety
    ///
    /// The caller must invoke this once for a dispatch transaction.
    unsafe fn max_restart(&self) -> u32 {
        MAX_SOFTIRQ_RESTART
    }

    /// Records a state-machine stage when the selected backend observes it.
    ///
    /// # Safety
    ///
    /// The caller must provide one of the fixed stage values.
    unsafe fn note(&self, stage: u32) {
        let _ = stage;
    }

    /// Consumes a configured test-only failure at one stage.
    ///
    /// # Safety
    ///
    /// The production backend always returns false.
    unsafe fn take_failure(&self, failure: u32) -> bool {
        let _ = failure;
        false
    }

    /// Invokes one retained callback ABI.
    ///
    /// # Safety
    ///
    /// The caller must have selected a live registered callback.
    unsafe fn invoke_action(&self, action: Action) {
        // SAFETY: The retained C helper performs exactly the one ABI call.
        unsafe { bindings::rust_helper_softirq_action_state_invoke_action(action) };
    }

    /// Runs one complete dispatch pass on an architecture own-stack path.
    ///
    /// # Safety
    ///
    /// The caller must own the retained execution context.
    unsafe fn run_on_own_stack(&self) {
        // SAFETY: The fixture backend shares the same dispatch state machine.
        unsafe { handle_state(self, false) };
    }
}

struct KernelBackend;

impl Backend for KernelBackend {
    unsafe fn action(&self, nr: u32) -> Action {
        // SAFETY: The dispatch loop bounds `nr` to the fixed vector table.
        let slot = unsafe { bindings::rust_helper_softirq_action_state_action(nr) };
        if slot.is_null() {
            None
        } else {
            // SAFETY: The retained helper returned one live action slot.
            unsafe { (*slot).action }
        }
    }

    unsafe fn set_action(&self, nr: u32, action: Action) {
        // SAFETY: The caller publishes one callback in the fixed table.
        unsafe { bindings::rust_helper_softirq_action_state_set_action(nr, action) };
    }

    unsafe fn pending(&self) -> u32 {
        // SAFETY: The retained helper reads the current CPU pending storage.
        unsafe { bindings::rust_helper_softirq_action_state_pending() }
    }

    unsafe fn set_pending(&self, pending: u32) {
        // SAFETY: The caller owns the current CPU publication transaction.
        unsafe { bindings::rust_helper_softirq_action_state_set_pending(pending) };
    }

    unsafe fn or_pending(&self, pending: u32) {
        // SAFETY: The caller owns the current CPU irqoff publication.
        unsafe { bindings::rust_helper_softirq_action_state_or_pending(pending) };
    }

    unsafe fn in_interrupt(&self) -> bool {
        // SAFETY: The retained predicate tests the current execution context.
        unsafe { bindings::rust_helper_softirq_action_state_in_interrupt() }
    }

    unsafe fn irq_save(&self) -> c_ulong {
        // SAFETY: The caller owns and later restores the IRQ-disabled region.
        unsafe { bindings::rust_helper_softirq_action_state_irq_save() }
    }

    unsafe fn irq_restore(&self, flags: c_ulong) {
        // SAFETY: `flags` came from the matching retained save operation.
        unsafe { bindings::rust_helper_softirq_action_state_irq_restore(flags) };
    }

    unsafe fn irq_enable(&self) {
        // SAFETY: The caller owns the corresponding disabled region.
        unsafe { bindings::rust_helper_softirq_action_state_irq_enable() };
    }

    unsafe fn irq_disable(&self) {
        // SAFETY: The caller owns the corresponding enabled region.
        unsafe { bindings::rust_helper_softirq_action_state_irq_disable() };
    }

    unsafe fn assert_irqs_disabled(&self) {
        // SAFETY: The caller is on the retained irqoff publication path.
        unsafe { bindings::rust_helper_softirq_action_state_assert_irqs_disabled() };
    }

    unsafe fn context_begin(&self) {
        // SAFETY: The caller pairs this with one retained context exit.
        unsafe { bindings::rust_helper_softirq_action_state_handle_begin() };
    }

    unsafe fn context_end(&self) {
        // SAFETY: The caller entered the matching softirq context.
        unsafe { bindings::rust_helper_softirq_action_state_handle_end() };
    }

    unsafe fn lockdep_begin(&self) -> bool {
        // SAFETY: The caller pairs this with one retained lockdep exit.
        unsafe { bindings::rust_helper_softirq_action_state_lockdep_start() }
    }

    unsafe fn lockdep_end(&self, in_hardirq: bool) {
        // SAFETY: `in_hardirq` came from the matching retained start.
        unsafe { bindings::rust_helper_softirq_action_state_lockdep_end(in_hardirq) };
    }

    unsafe fn account_begin(&self) {
        // SAFETY: The caller pairs this with one accounting exit.
        unsafe { bindings::rust_helper_softirq_action_state_account_enter() };
    }

    unsafe fn account_end(&self) {
        // SAFETY: The caller entered the matching softirq accounting.
        unsafe { bindings::rust_helper_softirq_action_state_account_exit() };
    }

    unsafe fn current_flags(&self) -> c_ulong {
        // SAFETY: The retained helper observes the live current task.
        unsafe { bindings::rust_helper_softirq_action_state_current_flags() }
    }

    unsafe fn clear_memalloc(&self) {
        // SAFETY: The caller owns the borrowed task flag transaction.
        unsafe { bindings::rust_helper_softirq_action_state_clear_memalloc() };
    }

    unsafe fn restore_memalloc(&self, flags: c_ulong) {
        // SAFETY: `flags` came from the matching retained observation.
        unsafe { bindings::rust_helper_softirq_action_state_restore_memalloc(flags) };
    }

    unsafe fn preempt_count(&self) -> c_int {
        // SAFETY: The retained helper observes the current execution context.
        unsafe { bindings::rust_helper_softirq_action_state_preempt_count() }
    }

    unsafe fn set_preempt_count(&self, count: c_int) {
        // SAFETY: The caller detected a callback mismatch and restores it.
        unsafe { bindings::rust_helper_softirq_action_state_set_preempt_count(count) };
    }

    unsafe fn kstat(&self, nr: u32) {
        // SAFETY: `nr` identifies the callback about to run on this CPU.
        unsafe { bindings::rust_helper_softirq_action_state_kstat(nr) };
    }

    unsafe fn trace_raise(&self, nr: u32) {
        // SAFETY: `nr` identifies one raised generic softirq.
        unsafe { bindings::rust_helper_softirq_action_state_trace_raise(nr) };
    }

    unsafe fn trace_entry(&self, nr: u32) {
        // SAFETY: `nr` identifies the callback about to run.
        unsafe { bindings::rust_helper_softirq_action_state_trace_entry(nr) };
    }

    unsafe fn trace_exit(&self, nr: u32) {
        // SAFETY: `nr` identifies the callback that just returned.
        unsafe { bindings::rust_helper_softirq_action_state_trace_exit(nr) };
    }

    unsafe fn report_preempt(&self, nr: u32, action: Action, previous: c_int, current: c_int) {
        // SAFETY: The caller observed this exact callback mismatch.
        unsafe {
            bindings::rust_helper_softirq_action_state_report_preempt(nr, action, previous, current)
        };
    }

    unsafe fn jiffies(&self) -> c_ulong {
        // SAFETY: The retained helper reads the live kernel time source.
        unsafe { bindings::rust_helper_softirq_action_state_jiffies() }
    }

    unsafe fn max_time(&self) -> c_ulong {
        // SAFETY: The retained helper supplies the fixed dispatch bound.
        unsafe { bindings::rust_helper_softirq_action_state_max_time() }
    }

    unsafe fn time_before(&self, now: c_ulong, end: c_ulong) -> bool {
        // SAFETY: The retained helper preserves kernel wrapping arithmetic.
        unsafe { bindings::rust_helper_softirq_action_state_time_before(now, end) }
    }

    unsafe fn need_resched(&self) -> bool {
        // SAFETY: The retained helper observes the current task state.
        unsafe { bindings::rust_helper_softirq_action_state_need_resched() }
    }

    unsafe fn rcu_qs(&self) {
        // SAFETY: The caller completed one ksoftirqd callback pass.
        unsafe { bindings::rust_helper_softirq_action_state_rcu_qs() };
    }

    unsafe fn force_irqthreads(&self) -> bool {
        // SAFETY: The retained helper evaluates the forced-thread static key.
        unsafe { bindings::rust_helper_softirq_action_state_force_irqthreads() }
    }

    unsafe fn has_ksoftirqd(&self) -> bool {
        // SAFETY: The retained helper observes the current CPU daemon slot.
        unsafe {
            !bindings::rust_helper_softirq_action_state_ksoftirqd()
                .cast::<c_void>()
                .is_null()
        }
    }

    unsafe fn wake_ksoftirqd(&self) {
        // SAFETY: The retained helper observes the current CPU daemon slot.
        let task = unsafe { bindings::rust_helper_softirq_action_state_ksoftirqd() };
        if !task.is_null() {
            // SAFETY: `task` is the live published ksoftirqd slot.
            unsafe { bindings::rust_helper_softirq_action_state_wake(task) };
        }
    }

    unsafe fn run_begin(&self) {
        // SAFETY: The caller pairs this with one retained run exit.
        unsafe { bindings::rust_helper_softirq_action_state_run_begin() };
    }

    unsafe fn run_end(&self) {
        // SAFETY: The caller entered the matching retained run guard.
        unsafe { bindings::rust_helper_softirq_action_state_run_end() };
    }

    unsafe fn cond_resched(&self) {
        // SAFETY: The caller left the retained run guard.
        unsafe { bindings::rust_helper_softirq_action_state_cond_resched() };
    }

    unsafe fn timer_pending(&self) -> c_ulong {
        // SAFETY: The retained helper observes current CPU timer storage.
        unsafe { bindings::rust_helper_softirq_action_state_timer_pending() }
    }

    unsafe fn timer_set(&self, pending: c_ulong) {
        // SAFETY: The caller owns the current CPU timer transfer transaction.
        unsafe { bindings::rust_helper_softirq_action_state_timer_set(pending) };
    }

    unsafe fn timer_or(&self, pending: c_ulong) {
        // SAFETY: The caller owns the current CPU irqoff timer publication.
        unsafe { bindings::rust_helper_softirq_action_state_timer_or(pending) };
    }

    unsafe fn run_on_own_stack(&self) {
        // SAFETY: The architecture helper invokes the published Rust
        // `__do_softirq` definition on the selected stack.
        unsafe { bindings::rust_helper_softirq_action_state_do_own_stack() };
    }
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
struct TestBackend {
    context: *mut TestContext,
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
impl Backend for TestBackend {
    unsafe fn action(&self, nr: u32) -> Action {
        if nr as usize >= bindings::NR_SOFTIRQS as usize {
            return None;
        }
        // SAFETY: The caller supplies a live task-owned fixture and `nr` was
        // bounded against the retained fixed table.
        unsafe { (*self.context).actions[nr as usize].action }
    }

    unsafe fn set_action(&self, nr: u32, action: Action) {
        if (nr as usize) < bindings::NR_SOFTIRQS as usize {
            // SAFETY: This writes only the task-owned fixture's action slot.
            unsafe {
                (*self.context).actions[nr as usize].action = action;
            }
        }
    }

    unsafe fn pending(&self) -> u32 {
        // SAFETY: The caller serializes one task-owned fixture transaction.
        unsafe { (*self.context).pending }
    }

    unsafe fn set_pending(&self, pending: u32) {
        // SAFETY: The caller serializes one task-owned fixture transaction.
        unsafe {
            (*self.context).pending = pending;
        }
    }

    unsafe fn or_pending(&self, pending: u32) {
        // SAFETY: The caller serializes one task-owned fixture transaction.
        unsafe {
            (*self.context).pending |= pending;
        }
    }

    unsafe fn in_interrupt(&self) -> bool {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).in_interrupt }
    }

    unsafe fn irq_save(&self) -> c_ulong {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            let context = &mut *self.context;
            let flags = c_ulong::from(context.irqs_enabled);
            context.saved_irq_flags = flags as u32;
            context.irqs_enabled = false;
            context.irq_saves += 1;
            flags
        }
    }

    unsafe fn irq_restore(&self, flags: c_ulong) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            let context = &mut *self.context;
            context.irqs_enabled = flags != 0;
            context.irq_restores += 1;
        }
    }

    unsafe fn irq_enable(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).irqs_enabled = true;
            (*self.context).irq_enables += 1;
        }
    }

    unsafe fn irq_disable(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).irqs_enabled = false;
            (*self.context).irq_disables += 1;
        }
    }

    unsafe fn assert_irqs_disabled(&self) {
        // SAFETY: The caller owns the task-local fixture.
        let context = unsafe { &*self.context };
        if context.irqs_enabled {
            // Match the retained irqoff publication contract: tests only
            // invoke this API after setting the fixture's IRQ state.
            // SAFETY: The caller owns the task-local fixture and requested
            // the irqoff assertion.
            unsafe { (*self.context).stage_counts[45] += 1 };
        }
    }

    unsafe fn context_begin(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).preempt_count += bindings::SOFTIRQ_OFFSET as c_int;
            self.note(32);
        }
    }

    unsafe fn context_end(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).preempt_count -= bindings::SOFTIRQ_OFFSET as c_int;
            self.note(33);
        }
    }

    unsafe fn lockdep_begin(&self) -> bool {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(34) };
        false
    }

    unsafe fn lockdep_end(&self, _in_hardirq: bool) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(35) };
    }

    unsafe fn account_begin(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(36) };
    }

    unsafe fn account_end(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(37) };
    }

    unsafe fn current_flags(&self) -> c_ulong {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).current_flags }
    }

    unsafe fn clear_memalloc(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).current_flags &= !(bindings::PF_MEMALLOC as c_ulong);
            self.note(38);
        }
    }

    unsafe fn restore_memalloc(&self, flags: c_ulong) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            let context = &mut *self.context;
            context.current_flags = (context.current_flags & !(bindings::PF_MEMALLOC as c_ulong))
                | (flags & (bindings::PF_MEMALLOC as c_ulong));
            self.note(39);
        }
    }

    unsafe fn preempt_count(&self) -> c_int {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).preempt_count }
    }

    unsafe fn set_preempt_count(&self, count: c_int) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).preempt_count = count;
            (*self.context).preempt_repairs += 1;
            self.note(40);
        }
    }

    unsafe fn kstat(&self, _nr: u32) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(44) };
    }

    unsafe fn trace_raise(&self, _nr: u32) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(41) };
    }

    unsafe fn trace_entry(&self, _nr: u32) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(42) };
    }

    unsafe fn trace_exit(&self, _nr: u32) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { self.note(43) };
    }

    unsafe fn report_preempt(&self, _nr: u32, _action: Action, _previous: c_int, _current: c_int) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).diagnostics += 1;
        }
    }

    unsafe fn jiffies(&self) -> c_ulong {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).jiffies }
    }

    unsafe fn max_time(&self) -> c_ulong {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).max_time }
    }

    unsafe fn time_before(&self, now: c_ulong, end: c_ulong) -> bool {
        (now.wrapping_sub(end) as c_int) < 0
    }

    unsafe fn need_resched(&self) -> bool {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).need_resched }
    }

    unsafe fn rcu_qs(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).rcu_qs += 1;
        }
    }

    unsafe fn force_irqthreads(&self) -> bool {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).force_irqthreads }
    }

    unsafe fn has_ksoftirqd(&self) -> bool {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).has_ksoftirqd }
    }

    unsafe fn wake_ksoftirqd(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).wake_ksoftirqd += 1;
        }
    }

    unsafe fn run_begin(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).irqs_enabled = false;
            self.note(20);
        }
    }

    unsafe fn run_end(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).irqs_enabled = true;
            self.note(21);
        }
    }

    unsafe fn cond_resched(&self) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).cond_resched += 1;
            self.note(22);
        }
    }

    unsafe fn timer_pending(&self) -> c_ulong {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).timer_pending as c_ulong }
    }

    unsafe fn timer_set(&self, pending: c_ulong) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).timer_pending = pending as u32;
        }
    }

    unsafe fn timer_or(&self, pending: c_ulong) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            (*self.context).timer_pending |= pending as u32;
        }
    }

    unsafe fn max_restart(&self) -> u32 {
        // SAFETY: The caller owns the task-local fixture.
        unsafe { (*self.context).max_restart }
    }

    unsafe fn note(&self, stage: u32) {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            if (stage as usize) < bindings::RUST_SOFTIRQ_ACTION_STATE_STAGE_COUNT as usize {
                (*self.context).stage_counts[stage as usize] += 1;
            }
        }
    }

    unsafe fn take_failure(&self, failure: u32) -> bool {
        // SAFETY: The caller owns the task-local fixture.
        unsafe {
            if (*self.context).failure_point == failure {
                (*self.context).failure_point = c_uint::MAX;
                (*self.context).failure_count += 1;
                self.note(45);
                true
            } else {
                false
            }
        }
    }
}

#[inline]
#[cfg(CONFIG_HAVE_IRQ_EXIT_ON_IRQ_STACK)]
fn irq_exit_on_irq_stack() -> bool {
    true
}

#[inline]
#[cfg(not(CONFIG_HAVE_IRQ_EXIT_ON_IRQ_STACK))]
fn irq_exit_on_irq_stack() -> bool {
    false
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InvokePlan {
    Direct = 0,
    OwnStack = 1,
    Wake = 2,
}

#[inline]
fn invoke_plan(force_irqthreads: bool, has_ksoftirqd: bool) -> InvokePlan {
    if !force_irqthreads || !has_ksoftirqd {
        if irq_exit_on_irq_stack() {
            InvokePlan::Direct
        } else {
            InvokePlan::OwnStack
        }
    } else {
        InvokePlan::Wake
    }
}

/// Publishes one action through the shared state machine.
///
/// # Safety
///
/// The backend and action must obey the retained action-table lifetime rules.
unsafe fn publish_action<B: Backend>(backend: &B, nr: u32, action: Action) {
    // SAFETY: The caller owns the corresponding action publication.
    unsafe { backend.note(0) };
    // SAFETY: Preserve the prior action for test failure rollback.
    let previous = unsafe { backend.action(nr) };
    // SAFETY: The caller owns the corresponding action publication.
    unsafe { backend.set_action(nr, action) };
    // SAFETY: The caller owns the corresponding action publication.
    unsafe { backend.note(1) };
    // SAFETY: The active backend owns this publication transaction.
    if unsafe { backend.take_failure(FAIL_OPEN_AFTER_PUBLISH) } {
        // SAFETY: Failure rollback restores the prior action in this backend.
        unsafe { backend.set_action(nr, previous) };
        // SAFETY: Failure rollback records one completed recovery.
        unsafe { backend.note(2) };
    }
    // SAFETY: The publication transaction has completed or rolled back.
    unsafe { backend.note(3) };
}

/// Coalesces one generic softirq bit through the shared state machine.
///
/// # Safety
///
/// The caller must issue this in irqoff context and keep IRQs disabled until
/// the retained pending publication completes.
unsafe fn raise_state<B: Backend>(backend: &B, nr: u32) {
    // SAFETY: The caller owns the generic softirq raise transaction.
    unsafe { backend.note(4) };
    // SAFETY: The previous bitmap supports test failure rollback.
    let previous = unsafe { backend.pending() };
    // SAFETY: `nr` identifies the raised generic vector.
    unsafe { backend.trace_raise(nr) };
    // The retained generic vector set bounds the shift count.
    let pending = 1u32.checked_shl(nr).unwrap_or(0);
    // SAFETY: The caller already disabled local IRQs.
    unsafe { backend.or_pending(pending) };
    // SAFETY: The publication has made the raised bit visible.
    unsafe { backend.note(5) };
    // SAFETY: The active backend owns this raise transaction.
    if unsafe { backend.take_failure(FAIL_RAISE_AFTER_PENDING) } {
        // SAFETY: Failure rollback restores only this backend's prior bitmap.
        unsafe { backend.set_pending(previous) };
        // SAFETY: Failure rollback records one completed recovery.
        unsafe { backend.note(6) };
    }
    // SAFETY: The raise transaction has completed or rolled back.
    unsafe { backend.note(7) };
}

/// Executes one complete bounded generic-softirq dispatch transaction.
///
/// # Safety
///
/// The caller must own the retained execution context and provide a backend
/// whose callbacks, flags, accounting, and context primitives remain live for
/// the complete pass.
unsafe fn handle_state<B: Backend>(backend: &B, ksirqd: bool) {
    // SAFETY: The caller owns one complete dispatch transaction.
    unsafe { backend.note(8) };
    // SAFETY: The snapshot precedes context entry, matching the retained
    // publication ordering used during IRQ exit and local-BH enable.
    let old_flags = unsafe { backend.current_flags() };
    // SAFETY: The caller owns the complete dispatch transaction.
    let now = unsafe { backend.jiffies() };
    // SAFETY: The caller owns the complete dispatch transaction.
    let end = now.wrapping_add(unsafe { backend.max_time() });
    // SAFETY: The caller supplies disabled local IRQ state.
    let initial_pending = unsafe { backend.pending() };
    // SAFETY: The caller supplies one complete dispatch transaction.
    unsafe { backend.note(9) };
    // SAFETY: The transaction owns clearing PF_MEMALLOC for its duration.
    unsafe { backend.clear_memalloc() };
    // SAFETY: The transaction enters and later leaves one softirq context.
    unsafe { backend.context_begin() };
    // SAFETY: `in_hardirq` is later passed to the matching lockdep exit.
    let in_hardirq = unsafe { backend.lockdep_begin() };
    // SAFETY: The transaction enters and later leaves softirq accounting.
    unsafe { backend.account_begin() };

    let mut pending = initial_pending;
    // SAFETY: The caller owns the complete dispatch transaction.
    let mut max_restart = unsafe { backend.max_restart() };

    loop {
        // SAFETY: The transaction owns pending publication with IRQs disabled.
        unsafe { backend.set_pending(0) };
        // SAFETY: The transaction has published the clear.
        unsafe { backend.note(10) };

        // SAFETY: The active backend owns this dispatch transaction.
        if unsafe { backend.take_failure(FAIL_DISPATCH_AFTER_CLEAR) } {
            // SAFETY: The fixture records the dispatch-specific failure point.
            unsafe { backend.note(17) };
            // SAFETY: Failure rollback restores the captured snapshot without
            // allowing a callback to observe a dropped pending bit.
            unsafe { backend.set_pending(initial_pending) };
            // SAFETY: Failure rollback records one completed recovery.
            unsafe { backend.note(18) };
            break;
        }

        // SAFETY: The callback loop owns this IRQ-enabled dispatch region.
        unsafe { backend.irq_enable() };
        // SAFETY: The transaction has enabled local IRQs for callbacks.
        unsafe { backend.note(11) };

        let mut vector = 0u32;
        while pending != 0 {
            let bit = pending.trailing_zeros().saturating_add(1);
            vector = vector.saturating_add(bit.saturating_sub(1));

            if vector < bindings::NR_SOFTIRQS {
                // SAFETY: `vector` is bounded to one registered table slot.
                let action = unsafe { backend.action(vector) };
                // SAFETY: The current callback observes its pre-entry count.
                let previous = unsafe { backend.preempt_count() };
                // SAFETY: `vector` identifies the callback about to run.
                unsafe { backend.kstat(vector) };
                // SAFETY: `vector` identifies the callback about to run.
                unsafe { backend.trace_entry(vector) };
                // SAFETY: The callback was selected in ascending vector order.
                unsafe { backend.invoke_action(action) };
                // SAFETY: `vector` identifies the callback that just returned.
                unsafe { backend.trace_exit(vector) };
                // SAFETY: The transaction did not yield inside the ABI call.
                let current = unsafe { backend.preempt_count() };
                if previous != current {
                    // SAFETY: Report the exact mismatch observed around this
                    // one callback through the retained diagnostic helper.
                    unsafe { backend.report_preempt(vector, action, previous, current) };
                    // SAFETY: Restoring the entry count is the final repair
                    // before the transaction advances to the next vector.
                    unsafe { backend.set_preempt_count(previous) };
                }
            }

            // SAFETY: The transaction selected and completed this vector.
            unsafe { backend.note(12) };
            vector = vector.saturating_add(1);
            pending = pending.checked_shr(bit).unwrap_or(0);
        }

        if ksirqd {
            // SAFETY: All selected callbacks completed on the retained
            // ksoftirqd path.
            unsafe { backend.rcu_qs() };
        }
        // SAFETY: The transaction owns closing this callback region.
        unsafe { backend.irq_disable() };
        // SAFETY: Local IRQ state is disabled for restart decision.
        unsafe { backend.note(13) };

        // SAFETY: Re-read only after callbacks and IRQ restoration.
        pending = unsafe { backend.pending() };
        if pending != 0 {
            // SAFETY: The caller owns the complete dispatch transaction.
            let now = unsafe { backend.jiffies() };
            // SAFETY: `now` and `end` belong to the same bounded pass.
            let before_end = unsafe { backend.time_before(now, end) };
            // SAFETY: The caller owns the complete dispatch transaction.
            let resched = unsafe { backend.need_resched() };
            if before_end && !resched && max_restart > 1 {
                max_restart -= 1;
                // SAFETY: The bounded restart reuses the same context and
                // clears the newly observed pending snapshot on next entry.
                unsafe { backend.note(14) };
                continue;
            }
            // SAFETY: Pending work exceeded this pass's bounded policy.
            unsafe { backend.wake_ksoftirqd() };
            // SAFETY: The wake handoff is complete while IRQs stay disabled.
            unsafe { backend.note(15) };
        }
        break;
    }

    // SAFETY: The transaction exits accounting before lockdep and context.
    unsafe { backend.account_end() };
    // SAFETY: `in_hardirq` comes from the matching lockdep entry.
    unsafe { backend.lockdep_end(in_hardirq) };
    // SAFETY: The transaction closes its retained softirq context.
    unsafe { backend.context_end() };
    // SAFETY: Restore only the borrowed PF_MEMALLOC bit from the snapshot.
    unsafe { backend.restore_memalloc(old_flags) };
    // SAFETY: All context and flag cleanup has completed.
    unsafe { backend.note(16) };
    // SAFETY: The complete transaction is now terminal.
    unsafe { backend.note(19) };
}

/// Runs one ksoftirqd decision and completion cycle on the shared machine.
///
/// # Safety
///
/// The caller must own one retained ksoftirqd execution transaction.
unsafe fn run_ksoftirqd_state<B: Backend>(backend: &B) {
    // SAFETY: The caller owns this retained daemon execution guard.
    unsafe { backend.run_begin() };
    // SAFETY: The backend owns this retained daemon decision cycle.
    if unsafe { backend.pending() } != 0 {
        // SAFETY: The guard and pending snapshot are live.
        unsafe { handle_state(backend, true) };
        // SAFETY: Close the guard before issuing the scheduler point.
        unsafe { backend.run_end() };
        // SAFETY: The callback pass completed and the daemon may reschedule.
        unsafe { backend.cond_resched() };
    } else {
        // SAFETY: The guard has no pending callback pass to complete.
        unsafe { backend.run_end() };
    }
}

/// Transfers one ktimerd forced-thread timer snapshot into pending state.
///
/// # Safety
///
/// The caller must own the current CPU timer snapshot and disabled IRQ state.
unsafe fn transfer_ktimerd_state<B: Backend>(backend: &B) {
    // SAFETY: The caller owns the current CPU timer snapshot.
    let timers = unsafe { backend.timer_pending() };
    // SAFETY: This transaction owns clearing the published timer snapshot.
    unsafe { backend.timer_set(0) };
    // SAFETY: Transfer the exact snapshot into the generic pending bitmap.
    unsafe { backend.or_pending(timers as u32) };
    // SAFETY: The snapshot has been cleared and republished.
    unsafe { backend.note(23) };
}

/// Transfers and dispatches one ktimerd forced-thread timer snapshot.
///
/// # Safety
///
/// The caller must own one retained ktimerd execution transaction.
#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
unsafe fn run_ktimerd_state<B: Backend>(backend: &B) {
    // SAFETY: The caller owns this retained daemon execution guard.
    unsafe { backend.run_begin() };
    // SAFETY: The snapshot transfer owns current CPU pending publication.
    unsafe { transfer_ktimerd_state(backend) };
    // SAFETY: The transferred bitmap runs through the common dispatcher.
    unsafe { handle_state(backend, false) };
    // SAFETY: Close the guard after the common dispatcher returns.
    unsafe { backend.run_end() };
}

/// Executes the arch-facing non-RT `do_softirq` decision and own-stack handoff.
///
/// # Safety
///
/// The caller must own a retained IRQ-save region and execution context.
unsafe fn do_softirq_state<B: Backend>(backend: &B) {
    // SAFETY: The caller owns the arch-facing dispatch transaction.
    unsafe { backend.note(24) };
    // SAFETY: The caller owns the arch-facing dispatch transaction.
    if unsafe { backend.in_interrupt() } {
        // SAFETY: Nested interrupt entry is a terminal rejection.
        unsafe { backend.note(31) };
        return;
    }

    // SAFETY: The caller owns the returned IRQ-save state.
    let flags = unsafe { backend.irq_save() };
    // SAFETY: Nesting is excluded and IRQs are now disabled.
    unsafe { backend.note(25) };
    // SAFETY: The caller owns the arch-facing dispatch transaction.
    if unsafe { backend.pending() } != 0 {
        // SAFETY: The nonempty snapshot takes the architecture own-stack
        // path, where the published Rust `__do_softirq` runs the same machine.
        unsafe { backend.run_on_own_stack() };
        // SAFETY: The own-stack dispatch has returned.
        unsafe { backend.note(26) };
    }
    // SAFETY: `flags` is the exact retained save result.
    unsafe { backend.irq_restore(flags) };
    // SAFETY: The arch-facing decision transaction is terminal.
    unsafe { backend.note(27) };
}

/// Registers one generic softirq action in Rust.
///
/// # Safety
///
/// `nr` must identify a writable fixed vector and `action` must stay live.
#[export]
unsafe extern "C" fn open_softirq(nr: c_int, action: Action) {
    let backend = KernelBackend;
    // SAFETY: The caller supplies one valid fixed action-table publication.
    unsafe { publish_action(&backend, nr as u32, action) };
}

/// Raises one generic softirq with local IRQs already disabled.
///
/// # Safety
///
/// The caller must keep local IRQs disabled and must not nest this publication
/// with another pending-bit writer on the current CPU.
#[export]
unsafe extern "C" fn __raise_softirq_irqoff(nr: u32) {
    let backend = KernelBackend;
    // SAFETY: The caller established the retained irqoff precondition.
    unsafe { backend.assert_irqs_disabled() };
    // SAFETY: The caller owns the irqoff pending transaction.
    unsafe { raise_state(&backend, nr) };
}

/// Raises one generic softirq and conditionally wakes ksoftirqd.
///
/// # Safety
///
/// The caller must keep local IRQs disabled for the complete raise decision.
#[export]
unsafe extern "C" fn raise_softirq_irqoff(nr: u32) {
    // SAFETY: The public entry owns the constructed irqoff publication.
    unsafe { __raise_softirq_irqoff(nr) };
    let backend = KernelBackend;
    // SAFETY: The public entry owns this irqoff wake decision.
    if !unsafe { backend.in_interrupt() } {
        // SAFETY: The raise is outside interrupt/softirq context and local
        // IRQs remain disabled, matching the retained wake contract.
        unsafe { backend.wake_ksoftirqd() };
    }
}

/// Raises one generic softirq under a retained local-IRQ save.
///
/// # Safety
///
/// The caller must not invoke this while holding an unbalanced local IRQ
/// region owned by an outer save.
#[export]
unsafe extern "C" fn raise_softirq(nr: u32) {
    let backend = KernelBackend;
    // SAFETY: This transaction owns and later restores the local IRQ state.
    let flags = unsafe { backend.irq_save() };
    // SAFETY: Local IRQs are disabled for the complete public raise.
    unsafe { raise_softirq_irqoff(nr) };
    // SAFETY: `flags` is the exact retained save result.
    unsafe { backend.irq_restore(flags) };
}

/// Runs the non-RT arch-facing softirq entry.
///
/// # Safety
///
/// The caller must invoke this from an architecture-supported kernel entry
/// context.
#[export]
unsafe extern "C" fn do_softirq() {
    let backend = KernelBackend;
    // SAFETY: The public entry owns its nesting check and IRQ-save region.
    unsafe { do_softirq_state(&backend) };
}

/// Runs the stack-switched generic-softirq callback dispatcher.
///
/// # Safety
///
/// The caller must have disabled local IRQs and selected the valid
/// architecture own-stack entry path.
#[export]
#[inline(never)]
#[link_section = ".softirqentry.text"]
unsafe extern "C" fn __do_softirq() {
    let backend = KernelBackend;
    // SAFETY: The callback dispatcher owns the complete dispatch transaction.
    unsafe { handle_state(&backend, false) };
}

/// Runs the bounded common softirq callback dispatcher.
///
/// # Safety
///
/// The caller must own the dispatch context and keep its pending snapshot
/// coherent with this CPU until the transaction completes.
#[export]
#[inline(never)]
unsafe extern "C" fn handle_softirqs(ksirqd: bool) {
    let backend = KernelBackend;
    // SAFETY: The caller owns the complete common dispatch transaction.
    unsafe { handle_state(&backend, ksirqd) };
}

/// Selects the non-RT IRQ-exit handoff for pending generic work.
///
/// # Safety
///
/// The caller must own the IRQ-exit context and its selected stack boundary.
#[export]
unsafe extern "C" fn invoke_softirq() {
    let backend = KernelBackend;
    let plan = invoke_plan(
        // SAFETY: The static key is live on the IRQ-exit path.
        unsafe { backend.force_irqthreads() },
        // SAFETY: The current CPU daemon slot is live on the IRQ-exit path.
        unsafe { backend.has_ksoftirqd() },
    );
    match plan {
        InvokePlan::Direct => {
            // SAFETY: The caller selected the direct IRQ-stack path.
            unsafe { __do_softirq() };
        }
        InvokePlan::OwnStack => {
            // SAFETY: The architecture helper switches to the retained stack
            // and calls the published Rust `__do_softirq` symbol.
            unsafe { backend.run_on_own_stack() };
        }
        InvokePlan::Wake => {
            // SAFETY: Pending work crosses the retained ksoftirqd handoff.
            unsafe { backend.wake_ksoftirqd() };
        }
    }
}

/// Initializes tasklet queues and publishes their frozen action callbacks.
///
/// # Safety
///
/// The caller must be the single boot-time initializer.
#[export]
#[link_section = ".init.text"]
unsafe extern "C" fn softirq_init() {
    // SAFETY: The retained helper initializes only the C-owned tasklet queue
    // heads during the unique boot-time initialization transaction.
    unsafe { bindings::rust_helper_softirq_action_state_init_tasklet_queues() };
    // SAFETY: Each helper returns the callback selected by the frozen tasklet
    // implementation and publishes nothing itself.
    let tasklet = unsafe { bindings::rust_helper_softirq_action_state_tasklet_action() }.action;
    // SAFETY: The helper returns the frozen high-tasklet action callback and
    // publishes no action-table state itself.
    let tasklet_hi =
        unsafe { bindings::rust_helper_softirq_action_state_tasklet_hi_action() }.action;
    let backend = KernelBackend;
    // SAFETY: The installation order is part of the boot registration state.
    unsafe {
        publish_action(&backend, bindings::TASKLET_SOFTIRQ, tasklet);
        publish_action(&backend, bindings::HI_SOFTIRQ, tasklet_hi);
    }
}

/// Raises one forced-thread timer softirq into the ktimerd handoff bitmap.
///
/// # Safety
///
/// The caller must publish from a retained timer context on this CPU.
#[export]
unsafe extern "C" fn raise_ktimers_thread(nr: u32) {
    let backend = KernelBackend;
    // SAFETY: `nr` identifies the raised timer vector.
    unsafe { backend.trace_raise(nr) };
    let bit = 1usize.checked_shl(nr).unwrap_or(0) as c_ulong;
    // SAFETY: This CPU's retained timer bitmap publishes the exact bit.
    unsafe { backend.timer_or(bit) };
}

/// Implements the ksoftirqd thread callback decision.
///
/// # Safety
///
/// `cpu` must identify the current retained ksoftirqd CPU.
#[export]
unsafe extern "C" fn ksoftirqd_should_run(cpu: u32) -> c_int {
    let _ = cpu;
    let backend = KernelBackend;
    // SAFETY: The callback observes the matching current CPU pending state.
    c_int::from(unsafe { backend.pending() } != 0)
}

/// Implements one retained ksoftirqd thread callback.
///
/// # Safety
///
/// `cpu` must identify the current retained ksoftirqd CPU.
#[export]
unsafe extern "C" fn run_ksoftirqd(cpu: u32) {
    let _ = cpu;
    let backend = KernelBackend;
    // SAFETY: The callback owns one complete retained daemon cycle.
    unsafe { run_ksoftirqd_state(&backend) };
}

/// Implements the ktimerd setup callback.
///
/// # Safety
///
/// `cpu` must identify the current retained ktimerd CPU.
#[export]
unsafe extern "C" fn ktimerd_setup(cpu: u32) {
    let _ = cpu;
    // SAFETY: The retained setup callback raises current to low SCHED_FIFO.
    unsafe { bindings::rust_helper_softirq_action_state_ktimerd_fifo() };
}

/// Implements the ktimerd thread callback decision.
///
/// # Safety
///
/// `cpu` must identify the current retained ktimerd CPU.
#[export]
unsafe extern "C" fn ktimerd_should_run(cpu: u32) -> c_int {
    let _ = cpu;
    let backend = KernelBackend;
    // SAFETY: The callback observes the matching current CPU timer bitmap.
    c_int::from(unsafe { backend.timer_pending() } != 0)
}

/// Implements one retained ktimerd thread callback.
///
/// # Safety
///
/// `cpu` must identify the current retained ktimerd CPU.
#[export]
unsafe extern "C" fn run_ktimerd(cpu: u32) {
    let _ = cpu;
    let backend = KernelBackend;
    // SAFETY: The callback owns this retained daemon execution guard.
    unsafe { backend.run_begin() };
    // SAFETY: The callback owns the current CPU timer transfer transaction.
    unsafe { transfer_ktimerd_state(&backend) };
    // SAFETY: The arch-facing callback dispatches the exact transferred
    // snapshot through the directly defined Rust stack entry.
    unsafe { __do_softirq() };
    // SAFETY: The callback closes its matching retained execution guard.
    unsafe { backend.run_end() };
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Publishes one action through the shared registration state machine.
///
/// # Safety
///
/// `context` must remain live and task-owned through this synchronous call.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_open(
    context: *mut TestContext,
    nr: u32,
    action: Action,
) {
    let backend = TestBackend { context };
    // SAFETY: The fixture supplies a live isolated action table.
    unsafe { publish_action(&backend, nr, action) };
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Raises one fixture bit through the shared irqoff raise state machine.
///
/// # Safety
///
/// `context` must remain live, task-owned, and have modeled local IRQs disabled.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_raise_irqoff(
    context: *mut TestContext,
    nr: u32,
) {
    let backend = TestBackend { context };
    // SAFETY: The fixture owns the isolated irqoff pending transaction.
    unsafe { backend.assert_irqs_disabled() };
    // SAFETY: The fixture owns the isolated irqoff pending transaction.
    unsafe { raise_state(&backend, nr) };
    // SAFETY: The fixture owns this retained wake decision.
    if !unsafe { backend.in_interrupt() } {
        // SAFETY: The fixture models the retained non-interrupt wake decision.
        unsafe { backend.wake_ksoftirqd() };
    }
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Raises one fixture bit under the retained IRQ-save entry.
///
/// # Safety
///
/// `context` must remain live and task-owned through this synchronous call.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_raise(context: *mut TestContext, nr: u32) {
    let backend = TestBackend { context };
    // SAFETY: The fixture owns the retained IRQ-save transaction.
    let flags = unsafe { backend.irq_save() };
    // SAFETY: The fixture's irqoff transaction owns the published bit.
    unsafe { rust_softirq_action_state_test_raise_irqoff(context, nr) };
    // SAFETY: `flags` came from the matching fixture save.
    unsafe { backend.irq_restore(flags) };
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Executes one fixture-backed `do_softirq` state transaction.
///
/// # Safety
///
/// `context` must remain live and task-owned through this synchronous call.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_do(context: *mut TestContext) {
    let backend = TestBackend { context };
    // SAFETY: The fixture owns one isolated complete decision transaction.
    unsafe { do_softirq_state(&backend) };
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Executes one fixture-backed common dispatch transaction.
///
/// # Safety
///
/// `context` must remain live and task-owned through this synchronous call.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_handle(
    context: *mut TestContext,
    ksirqd: bool,
) {
    let backend = TestBackend { context };
    // SAFETY: The fixture owns one isolated complete dispatch transaction.
    unsafe { handle_state(&backend, ksirqd) };
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Executes one fixture-backed IRQ-exit handoff decision.
///
/// # Safety
///
/// `context` must remain live and task-owned through this synchronous call.
///
/// Returns 0 for direct dispatch, 1 for own-stack dispatch, and 2 for wakeup.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_invoke(context: *mut TestContext) -> u32 {
    let backend = TestBackend { context };
    let plan = invoke_plan(
        // SAFETY: The fixture models the retained forced-thread static key.
        unsafe { backend.force_irqthreads() },
        // SAFETY: The fixture models the retained per-CPU daemon slot.
        unsafe { backend.has_ksoftirqd() },
    );

    match plan {
        InvokePlan::Direct => {
            // SAFETY: The fixture records the selected direct dispatch path.
            unsafe { backend.note(28) };
            // SAFETY: Direct dispatch runs through the shared state machine.
            unsafe { handle_state(&backend, false) };
        }
        InvokePlan::OwnStack => {
            // SAFETY: The fixture records the selected own-stack path.
            unsafe { backend.note(29) };
            // SAFETY: The fixture's own-stack method shares the state machine.
            unsafe { backend.run_on_own_stack() };
        }
        InvokePlan::Wake => {
            // SAFETY: The fixture records and models the daemon wake handoff.
            unsafe { backend.note(30) };
            // SAFETY: The fixture owns this retained daemon wake transition.
            unsafe { backend.wake_ksoftirqd() };
        }
    }

    plan as u32
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Executes one fixture-backed ksoftirqd cycle.
///
/// # Safety
///
/// `context` must remain live and task-owned through this synchronous call.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_run_ksoftirqd(context: *mut TestContext) {
    let backend = TestBackend { context };
    // SAFETY: The fixture owns one complete retained daemon cycle.
    unsafe { run_ksoftirqd_state(&backend) };
}

#[cfg(CONFIG_SOFTIRQ_ACTION_STATE_KUNIT_TEST)]
/// Executes one fixture-backed ktimerd cycle.
///
/// # Safety
///
/// `context` must remain live and task-owned through this synchronous call.
#[export]
unsafe extern "C" fn rust_softirq_action_state_test_run_ktimerd(context: *mut TestContext) {
    let backend = TestBackend { context };
    // SAFETY: The fixture owns one complete retained timer transfer cycle.
    unsafe { run_ktimerd_state(&backend) };
}
