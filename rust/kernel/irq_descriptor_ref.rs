// SPDX-License-Identifier: GPL-2.0-only

//! Native sparse IRQ descriptor reference and release state.
//!
//! Rust directly defines the reference initialization, acquisition,
//! non-final and final release, RCU handoff, delayed kobject release, and
//! terminal cleanup entries for sparse IRQ descriptors.
//!
//! C retains the descriptor, pointer, and lifecycle layouts; `rcuref`
//! atomics; RCU grace periods; kobject reference semantics; allocator
//! primitives; and the complete C fallback, C-only, and dense implementations.

use crate::bindings;
use core::ffi::c_void;
#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

const STAGE_INIT_ENTRY: u32 = 0;
const STAGE_INIT_PUBLISH: u32 = 1;
#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
const STAGE_INIT_ROLLBACK: u32 = 2;
const STAGE_INIT_COMPLETE: u32 = 3;
const STAGE_GET_ENTRY: u32 = 4;
const STAGE_GET_ACQUIRED: u32 = 5;
const STAGE_GET_FAILED: u32 = 6;
#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
const STAGE_GET_ROLLBACK: u32 = 7;
const STAGE_GET_COMPLETE: u32 = 8;
const STAGE_PUT_ENTRY: u32 = 9;
const STAGE_PUT_NONFINAL: u32 = 10;
const STAGE_PUT_FINAL: u32 = 11;
#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
const STAGE_PUT_ROLLBACK: u32 = 12;
const STAGE_PUT_COMPLETE: u32 = 13;
const STAGE_RCU_ENTRY: u32 = 14;
const STAGE_RCU_SCHEDULED: u32 = 15;
const STAGE_RCU_COMPLETE: u32 = 16;
const STAGE_DELAYED_ENTRY: u32 = 17;
const STAGE_DELAYED_KOBJECT: u32 = 18;
const STAGE_DELAYED_COMPLETE: u32 = 19;
const STAGE_RELEASE_ENTRY: u32 = 20;
const STAGE_RELEASE_MASKS: u32 = 21;
const STAGE_RELEASE_PCPU: u32 = 22;
const STAGE_RELEASE_STORAGE: u32 = 23;
const STAGE_RELEASE_COMPLETE: u32 = 24;

const FREE_MASKS: u32 = 0;
const FREE_PCPU: u32 = 1;
const FREE_STORAGE: u32 = 2;

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;
#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
const FAIL_INIT_AFTER_PUBLISH: u32 = 0;
#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
const FAIL_GET_AFTER_ACQUIRE: u32 = 1;
#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
const FAIL_PUT_AFTER_RELEASE: u32 = 2;

/// Provides the retained reference and lifecycle primitives used by Rust.
trait Backend: Sized {
    /// Publishes one initial descriptor reference and returns the prior value.
    ///
    /// # Safety
    ///
    /// `target` must identify a live, unpublished reference target owned by
    /// the caller until the initialization transaction completes.
    unsafe fn ref_init(&self, target: *mut c_void) -> u32;

    /// Restores a reference value after an injected initialization failure.
    ///
    /// # Safety
    ///
    /// The caller must still own the unpublished target, and `count` must be
    /// the value returned by `ref_init`.
    #[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
    unsafe fn ref_restore(&self, target: *mut c_void, count: u32) {
        let _ = target;
        let _ = count;
    }

    /// Acquires one reference under the retained atomic semantics.
    ///
    /// # Safety
    ///
    /// `target` must remain allocated and valid for the complete operation.
    unsafe fn ref_get(&self, target: *mut c_void) -> bool;

    /// Releases one reference and reports whether this is the final release.
    ///
    /// # Safety
    ///
    /// `target` must hold the reference being released. If this returns true,
    /// the caller must schedule terminal release before dropping access.
    unsafe fn ref_put(&self, target: *mut c_void) -> bool;

    /// Schedules the retained RCU release after a final reference drop.
    ///
    /// # Safety
    ///
    /// The target must have reached its final reference and own a live RCU
    /// head that is not already scheduled.
    unsafe fn schedule_rcu(&self, target: *mut c_void);

    /// Hands a final reference from the put state to the RCU schedule entry.
    ///
    /// # Safety
    ///
    /// The target must have reached its final reference and have an
    /// unscheduled RCU head.
    unsafe fn handoff_final_release(&self, target: *mut c_void) {
        // SAFETY: The final reference drop owns the unscheduled RCU head.
        unsafe { self.schedule_rcu(target) };
        // SAFETY: The retained scheduler accepted the release callback.
        unsafe { self.note(STAGE_RCU_SCHEDULED) };
    }

    /// Drops one retained kobject reference during the RCU callback.
    ///
    /// # Safety
    ///
    /// The target must contain a live kobject reference acquired for this
    /// descriptor.
    unsafe fn kobject_put(&self, target: *mut c_void);

    /// Releases the descriptor-owned cpumask storage.
    ///
    /// # Safety
    ///
    /// The callback must own the already-published, unreachable descriptor.
    unsafe fn free_masks(&self, target: *mut c_void);

    /// Releases the descriptor-owned per-CPU statistics storage.
    ///
    /// # Safety
    ///
    /// The callback must own the already-published, unreachable descriptor.
    unsafe fn free_percpu(&self, target: *mut c_void);

    /// Releases the descriptor storage itself.
    ///
    /// # Safety
    ///
    /// This must follow every descriptor-owned allocation release and the
    /// target must never be accessed again.
    unsafe fn free_storage(&self, target: *mut c_void);

    /// Records one state-machine stage when supported by the backend.
    ///
    /// # Safety
    ///
    /// `stage` must be one of the fixed stage values owned by this backend.
    unsafe fn note(&self, stage: u32) {
        let _ = stage;
    }

    /// Consumes an armed test failure at one state-machine stage.
    ///
    /// # Safety
    ///
    /// The production backend always returns false.
    #[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
    unsafe fn take_failure(&self, failure: u32) -> bool {
        let _ = failure;
        false
    }

    /// Records one terminal cleanup step when supported by the backend.
    ///
    /// # Safety
    ///
    /// The caller must record exactly the fixed cleanup order values.
    unsafe fn record_free(&self, step: u32) {
        let _ = step;
    }
}

/// Uses the retained sparse IRQ descriptor C helpers.
struct KernelBackend;

impl Backend for KernelBackend {
    unsafe fn ref_init(&self, target: *mut c_void) -> u32 {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one unpublished sparse descriptor.
        unsafe { bindings::rust_helper_irq_descriptor_ref_state_ref_init(desc) }
    }

    unsafe fn ref_get(&self, target: *mut c_void) -> bool {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller supplies one allocated sparse descriptor.
        unsafe { bindings::rust_helper_irq_descriptor_ref_state_ref_get(desc) }
    }

    unsafe fn ref_put(&self, target: *mut c_void) -> bool {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The caller owns one descriptor reference being released.
        unsafe { bindings::rust_helper_irq_descriptor_ref_state_ref_put(desc) }
    }

    unsafe fn schedule_rcu(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The final reference drop owns the unscheduled RCU head.
        unsafe { bindings::rust_helper_irq_descriptor_ref_state_schedule_free(desc) };
    }

    unsafe fn handoff_final_release(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The final reference drop owns this unscheduled RCU head.
        unsafe { irq_desc_free_rcu(desc) };
    }

    unsafe fn kobject_put(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The RCU callback owns the descriptor until kobject release.
        unsafe { bindings::rust_helper_irq_descriptor_ref_state_kobject_put(desc) };
    }

    unsafe fn free_masks(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The kobject release callback owns the descriptor storage.
        unsafe {
            bindings::rust_helper_irq_descriptor_ref_state_free_masks(desc);
        }
    }

    unsafe fn free_percpu(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: The kobject release callback owns the per-CPU allocation.
        unsafe {
            bindings::rust_helper_irq_descriptor_ref_state_free_percpu(desc);
        }
    }

    unsafe fn free_storage(&self, target: *mut c_void) {
        let desc = target.cast::<bindings::irq_desc>();

        // SAFETY: Every descriptor-owned allocation has already been freed.
        unsafe {
            bindings::rust_helper_irq_descriptor_ref_state_free_storage(desc);
        }
    }
}

/// Publishes the initial reference and rolls back an injected test failure.
///
/// # Safety
///
/// `target` must identify one unpublished reference target owned by the
/// caller for the complete transaction.
unsafe fn init_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this initialization transaction.
    unsafe { backend.note(STAGE_INIT_ENTRY) };
    // SAFETY: The caller supplies one unpublished reference target.
    let previous = unsafe { backend.ref_init(target) };
    // SAFETY: Initialization has published one retained reference.
    unsafe { backend.note(STAGE_INIT_PUBLISH) };

    #[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture backend owns this initialization transaction.
    if unsafe { backend.take_failure(FAIL_INIT_AFTER_PUBLISH) } {
        // SAFETY: The target is still unpublished and restores its prior count.
        unsafe { backend.ref_restore(target, previous) };
        // SAFETY: Rollback has restored the prior reference value.
        unsafe { backend.note(STAGE_INIT_ROLLBACK) };
        // SAFETY: The failed initialization transaction has completed cleanup.
        unsafe { backend.note(STAGE_INIT_COMPLETE) };
        return;
    }

    #[cfg(not(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST))]
    let _ = previous;
    // SAFETY: The initialization transaction has completed.
    unsafe { backend.note(STAGE_INIT_COMPLETE) };
}

/// Acquires one reference and rolls back an injected post-acquire failure.
///
/// # Safety
///
/// `target` must remain allocated and valid for this synchronous call.
unsafe fn get_state<B: Backend>(backend: &B, target: *mut c_void) -> bool {
    // SAFETY: The caller owns this acquisition attempt.
    unsafe { backend.note(STAGE_GET_ENTRY) };
    // SAFETY: The caller supplies one live reference target.
    let acquired = unsafe { backend.ref_get(target) };
    if acquired {
        // SAFETY: The retained atomic operation acquired one reference.
        unsafe { backend.note(STAGE_GET_ACQUIRED) };
    } else {
        // SAFETY: The retained atomic operation refused a dead reference.
        unsafe { backend.note(STAGE_GET_FAILED) };
    }

    #[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture backend owns this acquisition transaction.
    if acquired && unsafe { backend.take_failure(FAIL_GET_AFTER_ACQUIRE) } {
        // SAFETY: The acquired reference is non-final and can be reversed.
        let final_reference = unsafe { backend.ref_put(target) };
        let _ = final_reference;
        // SAFETY: Rollback has restored the pre-acquisition reference count.
        unsafe { backend.note(STAGE_GET_ROLLBACK) };
        // SAFETY: The failed acquisition has completed cleanup.
        unsafe { backend.note(STAGE_GET_COMPLETE) };
        return false;
    }

    // SAFETY: The acquisition attempt has completed.
    unsafe { backend.note(STAGE_GET_COMPLETE) };
    acquired
}

/// Releases one reference and hands the final release to RCU.
///
/// # Safety
///
/// `target` must hold one reference owned by the caller. A final result must
/// not already have scheduled the descriptor's RCU head.
unsafe fn put_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this reference release transaction.
    unsafe { backend.note(STAGE_PUT_ENTRY) };
    // SAFETY: The caller owns one published reference to release.
    let final_reference = unsafe { backend.ref_put(target) };

    if final_reference {
        // SAFETY: The retained atomic operation reached the final release.
        unsafe { backend.note(STAGE_PUT_FINAL) };
    } else {
        // SAFETY: The retained atomic operation retained the object.
        unsafe { backend.note(STAGE_PUT_NONFINAL) };
    }

    #[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
    // SAFETY: The active fixture backend owns this non-final put transaction.
    if !final_reference && unsafe { backend.take_failure(FAIL_PUT_AFTER_RELEASE) } {
        // SAFETY: A non-final drop cannot have scheduled release, so the
        // corresponding get restores the exact prior reference count.
        let restored = unsafe { backend.ref_get(target) };
        let _ = restored;
        // SAFETY: Rollback has restored the pre-release reference count.
        unsafe { backend.note(STAGE_PUT_ROLLBACK) };
        // SAFETY: The failed non-final release has completed cleanup.
        unsafe { backend.note(STAGE_PUT_COMPLETE) };
        return;
    }

    if final_reference {
        // SAFETY: Final release alone hands this descriptor's RCU callback
        // to its scheduling entry.
        unsafe { backend.handoff_final_release(target) };
    }

    // SAFETY: The reference release transaction has completed.
    unsafe { backend.note(STAGE_PUT_COMPLETE) };
}

/// Schedules exactly the RCU callback in the retained release chain.
///
/// # Safety
///
/// `target` must be ready for final descriptor release and have an
/// unscheduled RCU head.
unsafe fn schedule_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller reached the single final-release point.
    unsafe { backend.note(STAGE_RCU_ENTRY) };
    // SAFETY: The caller owns the unscheduled RCU release head.
    unsafe { backend.schedule_rcu(target) };
    // SAFETY: The retained RCU primitive accepted the callback.
    unsafe { backend.note(STAGE_RCU_SCHEDULED) };
    // SAFETY: RCU scheduling has completed.
    unsafe { backend.note(STAGE_RCU_COMPLETE) };
}

/// Transfers the RCU callback into one kobject reference drop.
///
/// # Safety
///
/// `target` must still own the descriptor after the RCU grace period and must
/// contain the live kobject reference acquired during allocation.
unsafe fn delayed_release_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this one RCU callback transaction.
    unsafe { backend.note(STAGE_DELAYED_ENTRY) };
    // SAFETY: The RCU callback owns the descriptor's kobject reference.
    unsafe { backend.kobject_put(target) };
    // SAFETY: The retained kobject operation completed this callback stage.
    unsafe { backend.note(STAGE_DELAYED_KOBJECT) };
    // SAFETY: The delayed release callback has completed.
    unsafe { backend.note(STAGE_DELAYED_COMPLETE) };
}

/// Performs kobject-driven terminal cleanup in the frozen allocation order.
///
/// # Safety
///
/// `target` must be unreachable, every owned allocation must still be live,
/// and no other cleanup callback may run for it.
unsafe fn final_release_state<B: Backend>(backend: &B, target: *mut c_void) {
    // SAFETY: The caller owns this one kobject release callback.
    unsafe { backend.note(STAGE_RELEASE_ENTRY) };
    // SAFETY: The callback owns and releases the descriptor cpumasks.
    unsafe { backend.free_masks(target) };
    // SAFETY: The caller records the fixed cleanup step.
    unsafe { backend.record_free(FREE_MASKS) };
    // SAFETY: Descriptor cpumask release has completed.
    unsafe { backend.note(STAGE_RELEASE_MASKS) };
    // SAFETY: The callback owns and releases the per-CPU statistics storage.
    unsafe { backend.free_percpu(target) };
    // SAFETY: The caller records the fixed cleanup step.
    unsafe { backend.record_free(FREE_PCPU) };
    // SAFETY: Per-CPU statistics release has completed.
    unsafe { backend.note(STAGE_RELEASE_PCPU) };
    // SAFETY: Every descriptor-owned allocation has been released.
    unsafe { backend.free_storage(target) };
    // SAFETY: The caller records the terminal cleanup step.
    unsafe { backend.record_free(FREE_STORAGE) };
    // SAFETY: Descriptor storage release has completed.
    unsafe { backend.note(STAGE_RELEASE_STORAGE) };
    // SAFETY: The complete terminal release has finished.
    unsafe { backend.note(STAGE_RELEASE_COMPLETE) };
}

/// Publishes one reference for a sparse IRQ descriptor.
///
/// # Safety
///
/// `desc` must point to one unpublished sparse descriptor whose owned
/// allocations and embedded kobject/RCU storage are ready for the initial
/// reference.
#[export]
unsafe extern "C" fn irq_desc_ref_init(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;
    let target = desc.cast::<c_void>();

    // SAFETY: The caller owns one unpublished sparse descriptor.
    unsafe { init_state(&backend, target) };
}

/// Acquires one reference for a sparse IRQ descriptor.
///
/// # Safety
///
/// `desc` must remain allocated and valid for this synchronous call.
#[export]
unsafe extern "C" fn irq_desc_get_ref(desc: *mut bindings::irq_desc) -> bool {
    let backend = KernelBackend;
    let target = desc.cast::<c_void>();

    // SAFETY: The caller supplies one allocated sparse descriptor.
    unsafe { get_state(&backend, target) }
}

/// Releases one reference for a sparse IRQ descriptor.
///
/// # Safety
///
/// `desc` must hold one reference owned by the caller and must not already
/// have a scheduled final-release RCU callback.
#[export]
unsafe extern "C" fn irq_desc_put_ref(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;
    let target = desc.cast::<c_void>();

    // SAFETY: The caller owns one reference to this sparse descriptor.
    unsafe { put_state(&backend, target) };
}

/// Schedules final sparse-descriptor release after the RCU grace period.
///
/// # Safety
///
/// `desc` must have reached its final reference and have an unscheduled RCU
/// head that remains live until the callback completes.
#[export]
unsafe extern "C" fn irq_desc_free_rcu(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;
    let target = desc.cast::<c_void>();

    // SAFETY: The caller owns one unscheduled final-release RCU head.
    unsafe { schedule_state(&backend, target) };
}

/// Transfers one RCU callback into the descriptor's kobject release path.
///
/// # Safety
///
/// `rhp` must be the retired RCU head embedded in a live sparse descriptor.
#[export]
unsafe extern "C" fn delayed_free_desc(rhp: *mut bindings::callback_head) {
    let backend = KernelBackend;

    // SAFETY: The retained sparse descriptor owns this retired RCU head.
    let desc = unsafe { bindings::rust_helper_irq_descriptor_ref_state_desc_from_rcu(rhp) };
    let target = desc.cast::<c_void>();

    // SAFETY: The RCU callback owns this descriptor's kobject reference.
    unsafe { delayed_release_state(&backend, target) };
}

/// Performs final kobject-driven cleanup for one sparse IRQ descriptor.
///
/// # Safety
///
/// `kobj` must be the embedded kobject of an unreachable sparse descriptor
/// whose cpumask, per-CPU statistics, and descriptor allocations remain live.
#[export]
unsafe extern "C" fn irq_kobj_release(kobj: *mut bindings::kobject) {
    let backend = KernelBackend;

    // SAFETY: The retained sparse descriptor owns this release callback.
    let desc = unsafe { bindings::rust_helper_irq_descriptor_ref_state_desc_from_kobj(kobj) };
    let target = desc.cast::<c_void>();

    // SAFETY: The kobject release callback owns terminal descriptor cleanup.
    unsafe { final_release_state(&backend, target) };
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
type TestContext = bindings::irq_descriptor_ref_state_test_context;

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Returns one atomic view over aligned test-fixture storage.
///
/// # Safety
///
/// `field` must point to aligned four-byte storage owned by a live test
/// context for the returned borrow.
unsafe fn atomic_u32<'a>(field: *mut u32) -> &'a AtomicU32 {
    // The C ABI gives `unsigned int` the same size and alignment as
    // `AtomicU32`; the fixture remains live for this synchronous borrow.
    // SAFETY: The caller guarantees aligned live fixture storage.
    unsafe { &*field.cast::<AtomicU32>() }
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Uses isolated task-owned fixture state for deterministic fault and order
/// tests.
struct TestBackend {
    context: *mut TestContext,
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
impl TestBackend {
    /// Returns the atomic counter for the fixture's reference count.
    ///
    /// # Safety
    ///
    /// The context must remain live for this synchronous borrow.
    unsafe fn ref_counter(&self) -> &AtomicU32 {
        // SAFETY: The caller owns one live task-local fixture.
        unsafe { atomic_u32(core::ptr::addr_of_mut!((*self.context).ref_count)) }
    }

    /// Returns the atomic counter for one fixture stage.
    ///
    /// # Safety
    ///
    /// `stage` must identify one stage in the fixed array.
    unsafe fn stage_counter(&self, stage: u32) -> &AtomicU32 {
        // SAFETY: `stage` is within the fixed fixture stage array.
        unsafe {
            atomic_u32(core::ptr::addr_of_mut!(
                (*self.context).stage_counts[stage as usize]
            ))
        }
    }
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
impl Backend for TestBackend {
    unsafe fn ref_init(&self, _target: *mut c_void) -> u32 {
        // SAFETY: The fixture owns this isolated initialization transaction.
        unsafe { self.ref_counter().swap(1, Ordering::AcqRel) }
    }

    unsafe fn ref_restore(&self, _target: *mut c_void, count: u32) {
        // SAFETY: The fixture is unpublished after its injected failure.
        unsafe { self.ref_counter().store(count, Ordering::Release) };
    }

    unsafe fn ref_get(&self, _target: *mut c_void) -> bool {
        // SAFETY: The fixture owns this isolated reference acquisition.
        let counter = unsafe { self.ref_counter() };

        loop {
            let current = counter.load(Ordering::Relaxed);

            if current == 0 {
                return false;
            }
            if counter
                .compare_exchange_weak(current, current + 1, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return true;
            }
        }
    }

    unsafe fn ref_put(&self, _target: *mut c_void) -> bool {
        // SAFETY: The fixture owns this isolated reference release.
        let counter = unsafe { self.ref_counter() };

        loop {
            let current = counter.load(Ordering::Relaxed);

            if current == 0 {
                return false;
            }
            let next = current - 1;

            if counter
                .compare_exchange_weak(current, next, Ordering::Release, Ordering::Relaxed)
                .is_ok()
            {
                return next == 0;
            }
        }
    }

    unsafe fn schedule_rcu(&self, _target: *mut c_void) {
        // The core schedule state records this simulated primitive step.
    }

    unsafe fn kobject_put(&self, _target: *mut c_void) {
        // The delayed state records this simulated primitive step.
    }

    unsafe fn free_masks(&self, _target: *mut c_void) {
        // The final state records this simulated cleanup step.
    }

    unsafe fn free_percpu(&self, _target: *mut c_void) {
        // The final state records this simulated cleanup step.
    }

    unsafe fn free_storage(&self, _target: *mut c_void) {
        // The final state records this simulated cleanup step.
    }

    unsafe fn note(&self, stage: u32) {
        // SAFETY: The caller supplies one fixed stage of this live fixture.
        unsafe {
            self.stage_counter(stage).fetch_add(1, Ordering::Relaxed);
        }
    }

    unsafe fn take_failure(&self, failure: u32) -> bool {
        // SAFETY: The fixture owns its task-local failure controls.
        let failure_point =
            unsafe { atomic_u32(core::ptr::addr_of_mut!((*self.context).failure_point)) };
        let armed = failure_point.load(Ordering::Relaxed);

        if armed != failure {
            return false;
        }
        if failure_point
            .compare_exchange(armed, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }

        // SAFETY: The caller consumed one fixture-local failure point.
        unsafe {
            atomic_u32(core::ptr::addr_of_mut!((*self.context).failure_count))
                .fetch_add(1, Ordering::Relaxed);
        }
        true
    }

    unsafe fn record_free(&self, step: u32) {
        // SAFETY: Terminal cleanup runs as one serialized callback.
        let order_count =
            unsafe { atomic_u32(core::ptr::addr_of_mut!((*self.context).free_order_count)) };
        let used = order_count.load(Ordering::Relaxed) as usize;

        if used < 3 {
            // SAFETY: `used` is bounded by the fixed three-step order array.
            unsafe {
                atomic_u32(core::ptr::addr_of_mut!((*self.context).free_order[used]))
                    .store(step, Ordering::Release);
            }
            order_count.store((used + 1) as u32, Ordering::Release);
        }
    }
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Resets one isolated test context and publishes its initial reference
/// count.
///
/// # Safety
///
/// `context` must be valid, writable, and unshared for the reset.
#[export]
unsafe extern "C" fn rust_irq_descriptor_ref_state_test_reset(
    context: *mut TestContext,
    initial_count: u32,
) {
    // SAFETY: The caller owns this task-local fixture and excludes
    // concurrent access during reset.
    unsafe { core::ptr::write_bytes(context, 0, 1) };
    // SAFETY: The reset fixture is owned by the caller and is now zeroed.
    unsafe {
        atomic_u32(core::ptr::addr_of_mut!((*context).ref_count))
            .store(initial_count, Ordering::Release);
    }
    // SAFETY: No failure is armed for a freshly reset fixture.
    unsafe {
        atomic_u32(core::ptr::addr_of_mut!((*context).failure_point))
            .store(NO_FAILURE, Ordering::Release);
    }
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Runs the shared initialization state against one test fixture.
///
/// # Safety
///
/// `context` must be valid, task-owned, and unused by concurrent tests.
#[export]
unsafe extern "C" fn rust_irq_descriptor_ref_state_test_init(context: *mut TestContext) {
    let backend = TestBackend { context };
    let target = context.cast::<c_void>();

    // SAFETY: The caller owns this task-local fixture.
    unsafe { init_state(&backend, target) };
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Runs the shared get state against one test fixture.
///
/// # Safety
///
/// `context` must be valid, task-owned, and unused by concurrent tests.
#[export]
unsafe extern "C" fn rust_irq_descriptor_ref_state_test_get(context: *mut TestContext) -> bool {
    let backend = TestBackend { context };
    let target = context.cast::<c_void>();

    // SAFETY: The caller owns this task-local fixture.
    unsafe { get_state(&backend, target) }
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Runs the shared put state against one test fixture.
///
/// # Safety
///
/// `context` must be valid, task-owned, and unused by concurrent tests that
/// could race with the same operation setup.
#[export]
unsafe extern "C" fn rust_irq_descriptor_ref_state_test_put(context: *mut TestContext) {
    let backend = TestBackend { context };
    let target = context.cast::<c_void>();

    // SAFETY: The caller owns the fixture reference being released.
    unsafe { put_state(&backend, target) };
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Runs the shared RCU schedule state against one test fixture.
///
/// # Safety
///
/// `context` must identify one pending fixture release.
#[export]
unsafe extern "C" fn rust_irq_descriptor_ref_state_test_schedule(context: *mut TestContext) {
    let backend = TestBackend { context };
    let target = context.cast::<c_void>();

    // SAFETY: The caller owns one pending fixture release.
    unsafe { schedule_state(&backend, target) };
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Runs the shared delayed-release state against one test fixture.
///
/// # Safety
///
/// `context` must identify one scheduled fixture callback.
#[export]
unsafe extern "C" fn rust_irq_descriptor_ref_state_test_delayed(context: *mut TestContext) {
    let backend = TestBackend { context };
    let target = context.cast::<c_void>();

    // SAFETY: The caller owns one scheduled fixture callback.
    unsafe { delayed_release_state(&backend, target) };
}

#[cfg(CONFIG_IRQ_DESCRIPTOR_REF_STATE_KUNIT_TEST)]
/// Runs the shared terminal-release state against one test fixture.
///
/// # Safety
///
/// `context` must identify one unreachable fixture descriptor.
#[export]
unsafe extern "C" fn rust_irq_descriptor_ref_state_test_final(context: *mut TestContext) {
    let backend = TestBackend { context };
    let target = context.cast::<c_void>();

    // SAFETY: The caller owns one unreachable fixture descriptor.
    unsafe { final_release_state(&backend, target) };
}
