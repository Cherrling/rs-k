// SPDX-License-Identifier: GPL-2.0-only

//! Native performance-event context lifecycle state.
//!
//! Rust owns event-context and PMU-context references, locking and
//! revalidation, task pinning, clone relations, task context acquisition,
//! inheritance rollback, task teardown, and RCU final release. C retains the
//! shared layouts, architecture and allocator primitives, event inheritance
//! and exit callbacks, event installation and migration, and the complete
//! fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::ptr::null_mut;
use macros::export;

#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Event = bindings::perf_event;
type EventContext = bindings::perf_event_context;
type Pmu = bindings::pmu;
type PmuContext = bindings::perf_event_pmu_context;
type RcuHead = bindings::callback_head;
type Task = bindings::task_struct;

const CLONE_THREAD: u64 = bindings::CLONE_THREAD as u64;
const CLONE_CLEAR_SIGHAND: u64 = bindings::CLONE_CLEAR_SIGHAND;
const EACCES: c_int = -(bindings::EACCES as c_int);
const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ESRCH: c_int = -(bindings::ESRCH as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    InitContext = 0,
    AllocContext,
    GetContext,
    PutContext,
    ContextLockNested,
    ContextLock,
    ContextUnlock,
    Unclone,
    TaskLock,
    PinContext,
    UnpinContext,
    InitPmuContext,
    FindPmuContext,
    GetPmuContext,
    PutPmuContext,
    FindContext,
    InheritTaskGroup,
    InitContextExec,
    InitTask,
    ExitContext,
    ExitTask,
    FreeTask,
    DelayedPut,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    ContextAlloc = 0,
    CpuPermission,
    TaskExiting,
    ExistingContextRetry,
    PmuAlloc,
    PmuInsert,
    ChildContextAlloc,
    InheritPinned,
    InheritFlexible,
    ClonePublish,
    ContextLockRefRetry,
    ContextLockValidateRetry,
    TaskLockValidateRetry,
    TaskLockRefRetry,
}

#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 23;
#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn gate(failure: Failure) -> bool {
    #[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
    if NEXT_FAILURE
        .compare_exchange(
            failure as u32,
            u32::MAX,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

    #[cfg(not(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST))]
    let _ = failure;

    false
}

fn error_ptr<T>(error: c_int) -> *mut T {
    unsafe { bindings::rust_helper_perf_context_error_ptr(error) }.cast()
}

fn is_tombstone(task: *mut Task) -> bool {
    task == unsafe { bindings::rust_helper_perf_context_task_tombstone() }
}

fn warn_once(condition: bool) {
    unsafe { bindings::rust_helper_perf_context_warn_once(condition) };
}

unsafe fn init_context(ctx: *mut EventContext) {
    unsafe { bindings::rust_helper_perf_context_ctx_lock_init(ctx) };
    unsafe { bindings::rust_helper_perf_context_ctx_mutex_init(ctx) };
    unsafe { bindings::rust_helper_perf_context_ctx_pmu_list_init(ctx) };
    unsafe { bindings::rust_helper_perf_context_ctx_pinned_groups_init(ctx) };
    unsafe { bindings::rust_helper_perf_context_ctx_flexible_groups_init(ctx) };
    unsafe { bindings::rust_helper_perf_context_ctx_event_list_init(ctx) };
    unsafe { bindings::rust_helper_perf_context_ref_set(ctx, 1) };
}

unsafe fn increment_pin_count(ctx: *mut EventContext) {
    let count = unsafe { bindings::rust_helper_perf_context_ctx_pin_count(ctx) };
    unsafe { bindings::rust_helper_perf_context_ctx_set_pin_count(ctx, count.saturating_add(1)) };
}

/// Initializes one performance-event context object.
///
/// # Safety
///
/// `ctx` must point to writable, uninitialized or exclusively owned context
/// storage.
#[export]
unsafe extern "C" fn __perf_event_init_context(ctx: *mut EventContext) {
    record(Stage::InitContext);
    unsafe { init_context(ctx) };
}

/// Allocates and initializes one performance-event context.
///
/// # Safety
///
/// `task` may be null or must be a live task whose usage reference remains
/// valid throughout this call.
#[export]
unsafe extern "C" fn alloc_perf_context(task: *mut Task) -> *mut EventContext {
    record(Stage::AllocContext);
    if gate(Failure::ContextAlloc) {
        return null_mut();
    }

    let ctx = unsafe { bindings::rust_helper_perf_context_alloc_ctx() }.cast::<EventContext>();
    if ctx.is_null() {
        return null_mut();
    }

    unsafe { init_context(ctx) };
    if !task.is_null() {
        unsafe { bindings::rust_helper_perf_context_task_get(task) };
        unsafe { bindings::rust_helper_perf_context_ctx_set_task(ctx, task) };
    }

    ctx
}

/// Acquires one reference to a performance-event context.
///
/// # Safety
///
/// `ctx` must be live and its refcount must be non-zero.
#[export]
unsafe extern "C" fn get_ctx(ctx: *mut EventContext) {
    record(Stage::GetContext);
    unsafe { bindings::rust_helper_perf_context_ref_inc(ctx) };
}

/// Drops one performance-event context reference.
///
/// # Safety
///
/// `ctx` must own one live reference and must not be used by the caller after
/// the call when that reference was the last one.
#[export]
unsafe extern "C" fn put_ctx(ctx: *mut EventContext) {
    record(Stage::PutContext);

    if unsafe { bindings::rust_helper_perf_context_ref_dec_and_test(ctx) } {
        let parent = unsafe { bindings::rust_helper_perf_context_ctx_parent(ctx) };
        if !parent.is_null() {
            unsafe { put_ctx(parent) };
        }

        let task = unsafe { bindings::rust_helper_perf_context_ctx_task(ctx) };
        if !task.is_null() && !is_tombstone(task) {
            unsafe { bindings::rust_helper_perf_context_task_put(task) };
        }

        unsafe { bindings::rust_helper_perf_context_ctx_call_rcu(ctx) };
    } else {
        unsafe { bindings::rust_helper_perf_context_smp_mb_after_atomic() };
        let task = unsafe { bindings::rust_helper_perf_context_ctx_task(ctx) };
        if is_tombstone(task) {
            unsafe { bindings::rust_helper_perf_context_wake_refcount(ctx) };
        }
    }
}

/// Final RCU release of an event context.
///
/// # Safety
///
/// `head` must be the embedded RCU head of an unlinked context.
#[export]
unsafe extern "C" fn rust_perf_context_free_ctx_rcu(head: *mut RcuHead) {
    let ctx = unsafe { bindings::rust_helper_perf_context_ctx_from_rcu(head) };
    unsafe { bindings::rust_helper_perf_context_free_ctx(ctx) };
}

/// Acquires and locks the stable event context with a nesting level.
///
/// # Safety
///
/// `event` must be a live event whose context pointer remains RCU-valid while
/// this function is acquiring a reference.
#[export]
unsafe extern "C" fn perf_event_ctx_lock_nested(
    event: *mut Event,
    nesting: c_int,
) -> *mut EventContext {
    record(Stage::ContextLockNested);

    loop {
        unsafe { bindings::rust_helper_perf_context_rcu_read_lock() };
        let ctx = unsafe { bindings::rust_helper_perf_context_event_ctx_read(event) };
        let acquired = if gate(Failure::ContextLockRefRetry) {
            false
        } else {
            unsafe { bindings::rust_helper_perf_context_ref_inc_not_zero(ctx) }
        };
        if !acquired {
            unsafe { bindings::rust_helper_perf_context_rcu_read_unlock() };
            continue;
        }
        unsafe { bindings::rust_helper_perf_context_rcu_read_unlock() };

        unsafe { bindings::rust_helper_perf_context_mutex_lock_nested(ctx, nesting) };
        let event_ctx = unsafe { bindings::rust_helper_perf_context_event_ctx_read(event) };
        let mismatch = gate(Failure::ContextLockValidateRetry) || event_ctx != ctx;
        if mismatch {
            unsafe { bindings::rust_helper_perf_context_mutex_unlock(ctx) };
            unsafe { put_ctx(ctx) };
            continue;
        }

        return ctx;
    }
}

/// Acquires and locks the stable event context with default nesting.
///
/// # Safety
///
/// `event` must be a live event whose context pointer remains RCU-valid while
/// this function is acquiring a reference.
#[export]
unsafe extern "C" fn perf_event_ctx_lock(event: *mut Event) -> *mut EventContext {
    record(Stage::ContextLock);
    unsafe { perf_event_ctx_lock_nested(event, 0) }
}

/// Unlocks an event context and releases its acquisition reference.
///
/// # Safety
///
/// `ctx` must be the context returned by the matching event context lock, with
/// its mutex held for `event`.
#[export]
unsafe extern "C" fn perf_event_ctx_unlock(event: *mut Event, ctx: *mut EventContext) {
    record(Stage::ContextUnlock);
    let _ = event;
    unsafe { bindings::rust_helper_perf_context_mutex_unlock(ctx) };
    unsafe { put_ctx(ctx) };
}

/// Detaches a context's parent clone under the context spinlock.
///
/// # Safety
///
/// The caller holds `ctx->lock`, and `ctx` must remain live until the returned
/// parent reference is released by the caller.
#[export]
unsafe extern "C" fn unclone_ctx(ctx: *mut EventContext) -> *mut EventContext {
    record(Stage::Unclone);

    let parent = unsafe { bindings::rust_helper_perf_context_ctx_parent(ctx) };
    if !parent.is_null() {
        unsafe { bindings::rust_helper_perf_context_ctx_set_parent(ctx, null_mut()) };
    }

    let generation = unsafe { bindings::rust_helper_perf_context_ctx_generation(ctx) };
    unsafe {
        bindings::rust_helper_perf_context_ctx_set_generation(ctx, generation.wrapping_add(1))
    };

    parent
}

/// Looks up and locks a task's context with IRQs and RCU held.
///
/// # Safety
///
/// `task` must be a live task, and `flags` must point to writable storage for
/// the interrupt flags on success.
#[export]
unsafe extern "C" fn perf_lock_task_context(
    task: *mut Task,
    flags: *mut c_ulong,
) -> *mut EventContext {
    record(Stage::TaskLock);

    loop {
        let saved = unsafe { bindings::rust_helper_perf_context_local_irq_save() };
        unsafe { bindings::rust_helper_perf_context_rcu_read_lock() };
        let ctx = unsafe { bindings::rust_helper_perf_context_task_ctx_deref(task) };

        if !ctx.is_null() {
            unsafe { bindings::rust_helper_perf_context_spin_lock(ctx) };
            let current = unsafe { bindings::rust_helper_perf_context_task_ctx_deref(task) };
            if current != ctx || gate(Failure::TaskLockValidateRetry) {
                unsafe { bindings::rust_helper_perf_context_spin_unlock(ctx) };
                unsafe { bindings::rust_helper_perf_context_rcu_read_unlock() };
                unsafe { bindings::rust_helper_perf_context_local_irq_restore(saved) };
                continue;
            }

            let acquired = if gate(Failure::TaskLockRefRetry) {
                false
            } else {
                unsafe { bindings::rust_helper_perf_context_ref_inc_not_zero(ctx) }
            };
            let owner = unsafe { bindings::rust_helper_perf_context_ctx_task(ctx) };
            if is_tombstone(owner) || !acquired {
                unsafe { bindings::rust_helper_perf_context_spin_unlock(ctx) };
                unsafe { bindings::rust_helper_perf_context_rcu_read_unlock() };
                unsafe { bindings::rust_helper_perf_context_local_irq_restore(saved) };
                return null_mut();
            }

            warn_once(owner != task);
        }

        unsafe { bindings::rust_helper_perf_context_rcu_read_unlock() };
        if ctx.is_null() {
            unsafe { bindings::rust_helper_perf_context_local_irq_restore(saved) };
        } else {
            unsafe { *flags = saved };
        }
        return ctx;
    }
}

/// Looks up, locks, references, and pins a task context.
///
/// # Safety
///
/// `task` must be a live task for this call.
#[export]
unsafe extern "C" fn perf_pin_task_context(task: *mut Task) -> *mut EventContext {
    record(Stage::PinContext);

    let mut flags: c_ulong = 0;
    let ctx = unsafe { perf_lock_task_context(task, &mut flags) };
    if !ctx.is_null() {
        unsafe { increment_pin_count(ctx) };
        unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(ctx, flags) };
    }
    ctx
}

/// Releases one task context pin.
///
/// # Safety
///
/// `ctx` must have a positive pin count held by the caller.
#[export]
unsafe extern "C" fn perf_unpin_context(ctx: *mut EventContext) {
    record(Stage::UnpinContext);

    let flags = unsafe { bindings::rust_helper_perf_context_spin_lock_irqsave(ctx) };
    let count = unsafe { bindings::rust_helper_perf_context_ctx_pin_count(ctx) };
    unsafe { bindings::rust_helper_perf_context_ctx_set_pin_count(ctx, count.wrapping_sub(1)) };
    unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(ctx, flags) };
}

unsafe fn init_pmu_context(epc: *mut PmuContext, pmu: *mut Pmu) {
    unsafe { bindings::rust_helper_perf_context_pmu_ctx_set_pmu(epc, pmu) };
    unsafe { bindings::rust_helper_perf_context_pmu_ctx_entry_init(epc) };
    unsafe { bindings::rust_helper_perf_context_pmu_ctx_pinned_init(epc) };
    unsafe { bindings::rust_helper_perf_context_pmu_ctx_flexible_init(epc) };
    unsafe { bindings::rust_helper_perf_context_pmu_ctx_ref_set(epc, 1) };
}

/// Initializes one PMU context object.
///
/// # Safety
///
/// `epc` must point to writable, uninitialized or exclusively owned PMU
/// context storage, and `pmu` must remain valid for the context's lifetime.
#[export]
unsafe extern "C" fn __perf_init_event_pmu_context(epc: *mut PmuContext, pmu: *mut Pmu) {
    record(Stage::InitPmuContext);
    unsafe { init_pmu_context(epc, pmu) };
}

/// Finds or creates a PMU context for an event context.
///
/// # Safety
///
/// `pmu` must be registered and live, `ctx` must be live, and `event` must be
/// live with a valid CPU for a null task context.
#[export]
unsafe extern "C" fn find_get_pmu_context(
    pmu: *mut Pmu,
    ctx: *mut EventContext,
    event: *mut Event,
) -> *mut PmuContext {
    record(Stage::FindPmuContext);

    let owner = unsafe { bindings::rust_helper_perf_context_ctx_task(ctx) };
    if owner.is_null() {
        let cpu = unsafe { bindings::rust_helper_perf_context_event_cpu(event) };
        let epc = unsafe { bindings::rust_helper_perf_context_pmu_cpu_context(pmu, cpu) };

        unsafe { bindings::rust_helper_perf_context_spin_lock_irq(ctx) };
        let current = unsafe { bindings::rust_helper_perf_context_pmu_ctx_ctx(epc) };
        if current.is_null() {
            unsafe { bindings::rust_helper_perf_context_pmu_ctx_ref_set(epc, 2) };
            unsafe { bindings::rust_helper_perf_context_pmu_ctx_set_embedded(epc, true) };
            unsafe { bindings::rust_helper_perf_context_ctx_pmu_add_tail(ctx, epc) };
            unsafe { bindings::rust_helper_perf_context_pmu_ctx_set_ctx(epc, ctx) };
        } else {
            warn_once(current != ctx);
            unsafe { bindings::rust_helper_perf_context_pmu_ctx_ref_inc(epc) };
        }
        unsafe { bindings::rust_helper_perf_context_spin_unlock_irq(ctx) };
        return epc;
    }

    if gate(Failure::PmuAlloc) {
        return error_ptr(ENOMEM);
    }

    let new = unsafe { bindings::rust_helper_perf_context_alloc_epc() }.cast::<PmuContext>();
    if new.is_null() {
        return error_ptr(ENOMEM);
    }
    unsafe { init_pmu_context(new, pmu) };

    unsafe { bindings::rust_helper_perf_context_spin_lock_irq(ctx) };
    let target_type = unsafe { bindings::rust_helper_perf_context_pmu_type(pmu) };
    let mut position: *mut PmuContext = null_mut();
    let mut current = unsafe { bindings::rust_helper_perf_context_ctx_pmu_first(ctx) };
    let mut epc: *mut PmuContext = null_mut();

    while !current.is_null() {
        let current_pmu = unsafe { bindings::rust_helper_perf_context_pmu_ctx_pmu(current) };
        if current_pmu == pmu {
            let current_ctx = unsafe { bindings::rust_helper_perf_context_pmu_ctx_ctx(current) };
            warn_once(current_ctx != ctx);
            unsafe { bindings::rust_helper_perf_context_pmu_ctx_ref_inc(current) };
            epc = current;
            break;
        }

        if position.is_null()
            && unsafe { bindings::rust_helper_perf_context_pmu_type(current_pmu) } > target_type
        {
            position = current;
        }
        current = unsafe { bindings::rust_helper_perf_context_ctx_pmu_next(ctx, current) };
    }

    if epc.is_null() {
        if gate(Failure::PmuInsert) {
            unsafe { bindings::rust_helper_perf_context_spin_unlock_irq(ctx) };
            unsafe { bindings::rust_helper_perf_context_free_epc(new) };
            return error_ptr(ENOMEM);
        }

        epc = new;
        if position.is_null() {
            unsafe { bindings::rust_helper_perf_context_ctx_pmu_add_tail(ctx, epc) };
        } else {
            unsafe { bindings::rust_helper_perf_context_ctx_pmu_add_before(position, epc) };
        }
        unsafe { bindings::rust_helper_perf_context_pmu_ctx_set_ctx(epc, ctx) };
    }

    unsafe { bindings::rust_helper_perf_context_spin_unlock_irq(ctx) };
    if epc != new {
        unsafe { bindings::rust_helper_perf_context_free_epc(new) };
    }
    epc
}

/// Acquires one reference to a live PMU context.
///
/// # Safety
///
/// `epc` must be live and its PMU refcount must remain non-zero for this call.
#[export]
unsafe extern "C" fn get_pmu_ctx(epc: *mut PmuContext) {
    record(Stage::GetPmuContext);
    let acquired = unsafe { bindings::rust_helper_perf_context_pmu_ctx_ref_inc_not_zero(epc) };
    warn_once(!acquired);
}

/// Drops one PMU-context reference and retires it at zero.
///
/// # Safety
///
/// `epc` must own one live reference and remain live until this call's atomic
/// decrement-and-lock operation has acquired the context lock.
#[export]
unsafe extern "C" fn put_pmu_ctx(epc: *mut PmuContext) {
    record(Stage::PutPmuContext);

    let ctx = unsafe { bindings::rust_helper_perf_context_pmu_ctx_ctx(epc) };
    let mut flags: c_ulong = 0;
    if !unsafe {
        bindings::rust_helper_perf_context_pmu_ctx_dec_and_lock_irqsave(epc, ctx, &mut flags)
    } {
        return;
    }

    let entry_empty = unsafe { bindings::rust_helper_perf_context_pmu_ctx_entry_empty(epc) };
    warn_once(entry_empty);
    unsafe { bindings::rust_helper_perf_context_pmu_ctx_del_init(epc) };
    unsafe { bindings::rust_helper_perf_context_pmu_ctx_set_ctx(epc, null_mut()) };

    let pinned_empty = unsafe { bindings::rust_helper_perf_context_pmu_ctx_pinned_empty(epc) };
    let flexible_empty = unsafe { bindings::rust_helper_perf_context_pmu_ctx_flexible_empty(epc) };
    warn_once(!pinned_empty);
    warn_once(!flexible_empty);

    unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(ctx, flags) };

    if unsafe { bindings::rust_helper_perf_context_pmu_ctx_embedded(epc) } {
        unsafe { bindings::rust_helper_perf_context_epc_call_rcu_cpc(epc) };
    } else {
        unsafe { bindings::rust_helper_perf_context_epc_call_rcu_epc(epc) };
    }
}

/// Final RCU release of an allocated PMU context.
///
/// # Safety
///
/// `head` must be the embedded RCU head of an unlinked, non-embedded PMU
/// context.
#[export]
unsafe extern "C" fn rust_perf_context_free_epc_rcu(head: *mut RcuHead) {
    let epc = unsafe { bindings::rust_helper_perf_context_epc_from_rcu(head) };
    unsafe { bindings::rust_helper_perf_context_free_epc(epc) };
}

/// Final RCU release of an embedded per-CPU PMU context.
///
/// # Safety
///
/// `head` must be the embedded RCU head of a retired per-CPU PMU context.
#[export]
unsafe extern "C" fn rust_perf_context_free_cpc_rcu(head: *mut RcuHead) {
    let cpc = unsafe { bindings::rust_helper_perf_context_cpc_from_rcu(head) };
    unsafe { bindings::rust_helper_perf_context_free_cpc(cpc) };
}

#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_perf_context_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_perf_context_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_perf_context_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_PERF_CONTEXT_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_perf_context_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Relaxed);
}

/// Finds or creates the event context for a task or CPU event.
///
/// # Safety
///
/// `task` may be null or must be a live task. `event` must be a live,
/// allocated event with a valid target CPU and mutable context assignment.
#[export]
unsafe extern "C" fn find_get_context(task: *mut Task, event: *mut Event) -> *mut EventContext {
    record(Stage::FindContext);

    if task.is_null() {
        if gate(Failure::CpuPermission) {
            return error_ptr(EACCES);
        }

        let allowed = unsafe { bindings::rust_helper_perf_context_perf_allow_cpu() };
        if allowed != 0 {
            return error_ptr(allowed);
        }

        let cpu = unsafe { bindings::rust_helper_perf_context_event_cpu(event) };
        let cpuctx = unsafe { bindings::rust_helper_perf_context_per_cpu_context(cpu) };
        let ctx = unsafe { bindings::rust_helper_perf_context_cpuctx_ctx(cpuctx) };
        unsafe { get_ctx(ctx) };

        let flags = unsafe { bindings::rust_helper_perf_context_spin_lock_irqsave(ctx) };
        unsafe { increment_pin_count(ctx) };
        unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(ctx, flags) };
        return ctx;
    }

    loop {
        let mut flags: c_ulong = 0;
        let ctx = unsafe { perf_lock_task_context(task, &mut flags) };
        if !ctx.is_null() {
            if gate(Failure::ExistingContextRetry) {
                unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(ctx, flags) };
                unsafe { put_ctx(ctx) };
                continue;
            }

            let clone_ctx = unsafe { unclone_ctx(ctx) };
            unsafe { increment_pin_count(ctx) };
            unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(ctx, flags) };

            if !clone_ctx.is_null() {
                unsafe { put_ctx(clone_ctx) };
            }
            return ctx;
        }

        let ctx = unsafe { alloc_perf_context(task) };
        if ctx.is_null() {
            return error_ptr(ENOMEM);
        }

        let mut error = 0;
        unsafe { bindings::rust_helper_perf_context_task_perf_mutex_lock(task) };
        if gate(Failure::TaskExiting)
            || unsafe { bindings::rust_helper_perf_context_task_is_exiting(task) }
        {
            error = ESRCH;
        } else if !unsafe { bindings::rust_helper_perf_context_task_ctx_read(task) }.is_null() {
            error = EAGAIN;
        } else {
            unsafe { get_ctx(ctx) };
            unsafe { increment_pin_count(ctx) };
            unsafe { bindings::rust_helper_perf_context_task_ctx_assign_rcu(task, ctx) };
        }
        unsafe { bindings::rust_helper_perf_context_task_perf_mutex_unlock(task) };

        if error != 0 {
            unsafe { put_ctx(ctx) };
            if error == EAGAIN {
                continue;
            }
            return error_ptr(error);
        }

        return ctx;
    }
}

/// Creates a child task context and inherits one event group.
///
/// # Safety
///
/// `event`, `parent`, `parent_ctx`, and `child` must be live. `parent_ctx`
/// must be locked by the caller, `child` must not be concurrently visible, and
/// `inherited_all` must be valid for one `int` write.
#[export]
unsafe extern "C" fn inherit_task_group(
    event: *mut Event,
    parent: *mut Task,
    parent_ctx: *mut EventContext,
    child: *mut Task,
    clone_flags: u64,
    inherited_all: *mut c_int,
) -> c_int {
    record(Stage::InheritTaskGroup);

    let inherit = unsafe { bindings::rust_helper_perf_context_event_inherit(event) };
    let inherit_thread = unsafe { bindings::rust_helper_perf_context_event_inherit_thread(event) };
    let sigtrap = unsafe { bindings::rust_helper_perf_context_event_sigtrap(event) };
    if !inherit
        || (inherit_thread && clone_flags & CLONE_THREAD == 0)
        || (sigtrap && clone_flags & CLONE_CLEAR_SIGHAND != 0)
    {
        unsafe { *inherited_all = 0 };
        return 0;
    }

    let mut child_ctx = unsafe { bindings::rust_helper_perf_context_task_ctx_read(child) };
    if child_ctx.is_null() {
        if gate(Failure::ChildContextAlloc) {
            return ENOMEM;
        }
        child_ctx = unsafe { alloc_perf_context(child) };
        if child_ctx.is_null() {
            return ENOMEM;
        }
        unsafe { bindings::rust_helper_perf_context_task_ctx_store(child, child_ctx) };
    }

    let ret = unsafe {
        bindings::rust_helper_perf_context_inherit_group(
            event, parent, parent_ctx, child, child_ctx,
        )
    };
    if ret != 0 {
        unsafe { *inherited_all = 0 };
    }
    ret
}

unsafe fn init_task_context(parent: *mut Task, child: *mut Task, clone_flags: u64) -> c_int {
    let parent_ctx = unsafe { bindings::rust_helper_perf_context_task_ctx_read(parent) };
    if parent_ctx.is_null() {
        return 0;
    }

    let parent_ctx = unsafe { perf_pin_task_context(parent) };
    if parent_ctx.is_null() {
        return 0;
    }

    unsafe { bindings::rust_helper_perf_context_mutex_lock(parent_ctx) };
    let mut inherited_all = 1;
    let mut ret: c_int = 0;

    let mut event = unsafe { bindings::rust_helper_perf_context_ctx_group_first(parent_ctx, true) };
    while !event.is_null() {
        ret = if gate(Failure::InheritPinned) {
            ENOMEM
        } else {
            unsafe {
                inherit_task_group(
                    event,
                    parent,
                    parent_ctx,
                    child,
                    clone_flags,
                    &mut inherited_all,
                )
            }
        };
        if ret != 0 {
            break;
        }
        event = unsafe { bindings::rust_helper_perf_context_group_next(event) };
    }

    if ret == 0 {
        let flags = unsafe { bindings::rust_helper_perf_context_spin_lock_irqsave(parent_ctx) };
        unsafe { bindings::rust_helper_perf_context_ctx_set_rotate_disable(parent_ctx, 1) };
        unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(parent_ctx, flags) };

        event = unsafe { bindings::rust_helper_perf_context_ctx_group_first(parent_ctx, false) };
        while !event.is_null() {
            ret = if gate(Failure::InheritFlexible) {
                ENOMEM
            } else {
                unsafe {
                    inherit_task_group(
                        event,
                        parent,
                        parent_ctx,
                        child,
                        clone_flags,
                        &mut inherited_all,
                    )
                }
            };
            if ret != 0 {
                break;
            }
            event = unsafe { bindings::rust_helper_perf_context_group_next(event) };
        }

        let flags = unsafe { bindings::rust_helper_perf_context_spin_lock_irqsave(parent_ctx) };
        unsafe { bindings::rust_helper_perf_context_ctx_set_rotate_disable(parent_ctx, 0) };

        let child_ctx = unsafe { bindings::rust_helper_perf_context_task_ctx_read(child) };
        if ret == 0 && !child_ctx.is_null() && inherited_all != 0 {
            if gate(Failure::ClonePublish) {
                ret = ENOMEM;
            } else {
                let cloned = unsafe { bindings::rust_helper_perf_context_ctx_parent(parent_ctx) };
                let (published_parent, published_generation) = if !cloned.is_null() {
                    (cloned, unsafe {
                        bindings::rust_helper_perf_context_ctx_parent_gen(parent_ctx)
                    })
                } else {
                    (parent_ctx, unsafe {
                        bindings::rust_helper_perf_context_ctx_generation(parent_ctx)
                    })
                };

                unsafe {
                    bindings::rust_helper_perf_context_ctx_set_parent(child_ctx, published_parent)
                };
                unsafe {
                    bindings::rust_helper_perf_context_ctx_set_parent_gen(
                        child_ctx,
                        published_generation,
                    )
                };
                unsafe { get_ctx(published_parent) };
            }
        }

        unsafe { bindings::rust_helper_perf_context_spin_unlock_irqrestore(parent_ctx, flags) };
    }

    unsafe { bindings::rust_helper_perf_context_mutex_unlock(parent_ctx) };
    unsafe { perf_unpin_context(parent_ctx) };
    unsafe { put_ctx(parent_ctx) };
    ret
}

/// Initializes the performance-event context state for a child task.
///
/// # Safety
///
/// `child` must be a newly allocated task that is not visible to concurrent
/// context users.
#[export]
unsafe extern "C" fn perf_event_init_context(child: *mut Task, clone_flags: u64) -> c_int {
    record(Stage::InitContextExec);
    let parent = unsafe { bindings::rust_helper_perf_context_current_task() };
    unsafe { init_task_context(parent, child, clone_flags) }
}

/// Initializes performance-event task fields and inherited context state.
///
/// # Safety
///
/// `child` must be a newly allocated task, with enough task lifetime
/// protection to remain live across all inherited event setup and rollback.
#[export]
unsafe extern "C" fn perf_event_init_task(child: *mut Task, clone_flags: u64) -> c_int {
    record(Stage::InitTask);

    unsafe { bindings::rust_helper_perf_context_task_clear_perf_recursion(child) };
    unsafe { bindings::rust_helper_perf_context_task_set_ctx_null(child) };
    unsafe { bindings::rust_helper_perf_context_task_init_perf_mutex(child) };
    unsafe { bindings::rust_helper_perf_context_task_init_owner_list(child) };
    unsafe { bindings::rust_helper_perf_context_task_set_ctx_data_null(child) };

    let ret = unsafe { perf_event_init_context(child, clone_flags) };
    if ret != 0 {
        unsafe { perf_event_free_task(child) };
    }
    ret
}

fn exit_task_context_impl(task: *mut Task, exit: bool) {
    let ctx = unsafe { perf_pin_task_context(task) };
    if ctx.is_null() {
        return;
    }

    unsafe { bindings::rust_helper_perf_context_mutex_lock(ctx) };
    unsafe { bindings::rust_helper_perf_context_spin_lock_irq(ctx) };

    if exit {
        unsafe { bindings::rust_helper_perf_context_task_ctx_sched_out(ctx) };
    }

    unsafe { bindings::rust_helper_perf_context_task_set_ctx_null(task) };
    unsafe { put_ctx(ctx) };

    let tombstone = unsafe { bindings::rust_helper_perf_context_task_tombstone() };
    unsafe { bindings::rust_helper_perf_context_ctx_set_task(ctx, tombstone) };
    unsafe { bindings::rust_helper_perf_context_task_put(task) };

    let clone_ctx = unsafe { unclone_ctx(ctx) };
    unsafe { bindings::rust_helper_perf_context_spin_unlock_irq(ctx) };

    if !clone_ctx.is_null() {
        unsafe { put_ctx(clone_ctx) };
    }

    if exit {
        unsafe { bindings::rust_helper_perf_context_task_event(task, ctx) };
    }

    let mut event = unsafe { bindings::rust_helper_perf_context_ctx_event_first(ctx) };
    while !event.is_null() {
        let next = unsafe { bindings::rust_helper_perf_context_ctx_event_next(ctx, event) };
        let child_task = if exit { task } else { null_mut() };
        unsafe { bindings::rust_helper_perf_context_event_exit(event, ctx, child_task) };
        event = next;
    }

    unsafe { bindings::rust_helper_perf_context_mutex_unlock(ctx) };
    if !exit {
        unsafe { bindings::rust_helper_perf_context_wait_refcount_one(ctx) };
    }
    unsafe { put_ctx(ctx) };
}

/// Tears down a task context either for exit or fork rollback.
///
/// # Safety
///
/// `task` must own a valid task context relation or no context, and must keep
/// enough task lifetime protection while exit callbacks run.
#[export]
unsafe extern "C" fn perf_event_exit_task_context(task: *mut Task, exit: bool) {
    record(Stage::ExitContext);
    exit_task_context_impl(task, exit);
}

/// Detaches owner events and tears down the exiting task's context.
///
/// # Safety
///
/// `task` must be the current task and must hold a live task reference during
/// context teardown and exit callbacks.
#[export]
unsafe extern "C" fn perf_event_exit_task(task: *mut Task) {
    record(Stage::ExitTask);

    let current = unsafe { bindings::rust_helper_perf_context_current_task() };
    warn_once(task != current);

    unsafe { bindings::rust_helper_perf_context_task_perf_mutex_lock(task) };
    let mut event = unsafe { bindings::rust_helper_perf_context_task_owner_first(task) };
    while !event.is_null() {
        let next = unsafe { bindings::rust_helper_perf_context_task_owner_next(task, event) };
        unsafe { bindings::rust_helper_perf_context_event_owner_del_init(event) };
        unsafe { bindings::rust_helper_perf_context_event_owner_store_release_null(event) };
        event = next;
    }
    unsafe { bindings::rust_helper_perf_context_task_perf_mutex_unlock(task) };

    unsafe { perf_event_exit_task_context(task, true) };
    unsafe { bindings::rust_helper_perf_context_task_event(task, null_mut()) };
    unsafe { bindings::rust_helper_perf_context_detach_task_ctx_data(task) };
}

/// Tears down a child context after failed fork.
///
/// # Safety
///
/// `task` must be a never-published child with either no context or a context
/// created by task inheritance or context acquisition rollback.
#[export]
unsafe extern "C" fn perf_event_free_task(task: *mut Task) {
    record(Stage::FreeTask);
    unsafe { perf_event_exit_task_context(task, false) };
}

/// Validates that delayed task release no longer retains a task context.
///
/// # Safety
///
/// `task` must remain live through this validation in delayed task release.
#[export]
unsafe extern "C" fn perf_event_delayed_put(task: *mut Task) {
    record(Stage::DelayedPut);
    let ctx = unsafe { bindings::rust_helper_perf_context_task_ctx_read(task) };
    warn_once(!ctx.is_null());
}
