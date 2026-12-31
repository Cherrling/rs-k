// SPDX-License-Identifier: GPL-2.0-only

//! Native IRQ pending-move completion state.
//!
//! Rust directly defines pending-move fixup, hierarchy force completion,
//! masked move completion, active mask/move/unmask, and process-context
//! ability. C retains descriptor and IRQ-data layouts, pending masks, locks,
//! chip and affinity callbacks, diagnostics, frozen pending creation and
//! resend state, and complete C fallback and C-only implementations.

use crate::bindings;
use crate::ffi::{c_int, c_void};
#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
use core::ptr;
use macros::export;

const FAIL_FIXUP_AFTER_CLEAR: u32 = bindings::RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_FIXUP_AFTER_CLEAR;
const FAIL_MASKED_AFTER_CLEAR: u32 =
    bindings::RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_MASKED_AFTER_CLEAR;
#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
const FAIL_ACTIVE_AFTER_MASK: u32 = bindings::RUST_IRQ_MOVE_COMPLETION_STATE_FAIL_ACTIVE_AFTER_MASK;

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
const EVENT_MASK: u32 = bindings::RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_MASK;
#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
const EVENT_AFFINITY: u32 = bindings::RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_AFFINITY;
#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
const EVENT_CLEAR_MASK: u32 = bindings::RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_CLEAR_MASK;
#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
const EVENT_UNMASK: u32 = bindings::RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_UNMASK;
#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
const EVENT_FORCE_COMPLETE: u32 = bindings::RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_FORCE_COMPLETE;

trait Backend {
    fn desc_from_data(&self, data: *mut c_void) -> *mut c_void;
    fn data_from_desc(&self, desc: *mut c_void) -> *mut c_void;
    fn parent_data(&self, data: *mut c_void) -> *mut c_void;
    fn setaffinity_pending(&self, data: *mut c_void) -> bool;
    fn set_move_pending(&self, data: *mut c_void);
    fn clear_move_pending(&self, data: *mut c_void);
    fn irq_disabled(&self, data: *mut c_void) -> bool;
    fn irq_masked(&self, data: *mut c_void) -> bool;
    fn irq_per_cpu(&self, data: *mut c_void) -> bool;
    fn can_move_pcntxt(&self, data: *mut c_void) -> bool;
    fn chip_has_affinity(&self, data: *mut c_void) -> bool;
    fn chip_has_force_complete(&self, data: *mut c_void) -> bool;
    fn pending_mask_empty(&self, desc: *mut c_void) -> bool;
    fn pending_mask_intersects_online(&self, desc: *mut c_void) -> bool;
    fn pending_mask_clear(&self, desc: *mut c_void);
    fn do_set_affinity_pending(&self, data: *mut c_void, desc: *mut c_void) -> c_int;
    fn chip_mask(&self, data: *mut c_void);
    fn chip_unmask(&self, data: *mut c_void);
    fn chip_force_complete(&self, data: *mut c_void);
    fn assert_irq_lock(&self, desc: *mut c_void);
    fn warn_percpu(&self);
    #[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
    fn fail(&self, point: u32) -> bool;
}

struct KernelBackend;

impl Backend for KernelBackend {
    fn desc_from_data(&self, data: *mut c_void) -> *mut c_void {
        // SAFETY: The entry receives live IRQ data under its original caller
        // contract and only projects the embedded descriptor relation.
        unsafe { bindings::rust_helper_irq_mc_desc_from_data(data.cast()).cast() }
    }

    fn data_from_desc(&self, desc: *mut c_void) -> *mut c_void {
        // SAFETY: The descriptor remains live for the complete entry.
        unsafe { bindings::rust_helper_irq_mc_data_from_desc(desc.cast()).cast() }
    }

    fn parent_data(&self, data: *mut c_void) -> *mut c_void {
        // SAFETY: A nonnull installed IRQ-data node retains its hierarchy
        // link for the traversal.
        unsafe { bindings::rust_helper_irq_mc_parent_data(data.cast()).cast() }
    }

    fn setaffinity_pending(&self, data: *mut c_void) -> bool {
        // SAFETY: The node belongs to a live descriptor and is lock-held or
        // callback-serialized by the original caller.
        unsafe { bindings::rust_helper_irq_mc_setaffinity_pending(data.cast()) }
    }

    fn set_move_pending(&self, data: *mut c_void) {
        // SAFETY: The node belongs to a live descriptor under the original
        // state-publication contract.
        unsafe {
            bindings::rust_helper_irq_mc_set_move_pending(data.cast());
        }
    }

    fn clear_move_pending(&self, data: *mut c_void) {
        // SAFETY: The node belongs to a live descriptor under the original
        // state-publication contract.
        unsafe {
            bindings::rust_helper_irq_mc_clear_move_pending(data.cast());
        }
    }

    fn irq_disabled(&self, data: *mut c_void) -> bool {
        // SAFETY: The node belongs to a live descriptor.
        unsafe { bindings::rust_helper_irq_mc_irq_disabled(data.cast()) }
    }

    fn irq_masked(&self, data: *mut c_void) -> bool {
        // SAFETY: The node belongs to a live descriptor.
        unsafe { bindings::rust_helper_irq_mc_irq_masked(data.cast()) }
    }

    fn irq_per_cpu(&self, data: *mut c_void) -> bool {
        // SAFETY: The node belongs to a live descriptor.
        unsafe { bindings::rust_helper_irq_mc_irq_per_cpu(data.cast()) }
    }

    fn can_move_pcntxt(&self, data: *mut c_void) -> bool {
        // SAFETY: The top-level node retains its chip pointer and immutable
        // move-policy flag for this observation.
        unsafe { bindings::rust_helper_irq_mc_can_move_pcntxt(data.cast()) }
    }

    fn chip_has_affinity(&self, data: *mut c_void) -> bool {
        // SAFETY: The node retains the installed chip while the caller holds
        // the original serialization contract.
        unsafe { bindings::rust_helper_irq_mc_chip_has_affinity(data.cast()) }
    }

    fn chip_has_force_complete(&self, data: *mut c_void) -> bool {
        // SAFETY: The node retains the installed chip while the caller holds
        // the original serialization contract.
        unsafe { bindings::rust_helper_irq_mc_chip_has_force_complete(data.cast()) }
    }

    fn pending_mask_empty(&self, desc: *mut c_void) -> bool {
        // SAFETY: The descriptor and its pending target mask remain allocated
        // for the complete entry.
        unsafe { bindings::rust_helper_irq_mc_pending_mask_empty(desc.cast()) }
    }

    fn pending_mask_intersects_online(&self, desc: *mut c_void) -> bool {
        // SAFETY: The descriptor and its pending target mask remain allocated
        // for the complete entry.
        unsafe { bindings::rust_helper_irq_mc_pending_mask_intersects_online(desc.cast()) }
    }

    fn pending_mask_clear(&self, desc: *mut c_void) {
        // SAFETY: The caller owns the live descriptor and its allocated
        // pending target mask.
        unsafe {
            bindings::rust_helper_irq_mc_pending_mask_clear(desc.cast());
        }
    }

    fn do_set_affinity_pending(&self, data: *mut c_void, desc: *mut c_void) -> c_int {
        // SAFETY: This is the frozen affinity entry called with the live
        // top-level data and allocated pending target mask under the original
        // descriptor-lock contract.
        unsafe { bindings::rust_helper_irq_mc_do_set_affinity_pending(data.cast(), desc.cast()) }
    }

    fn chip_mask(&self, data: *mut c_void) {
        // SAFETY: The active-move caller retains the installed chip and its
        // original non-null mask callback invariant.
        unsafe {
            bindings::rust_helper_irq_mc_chip_mask(data.cast());
        }
    }

    fn chip_unmask(&self, data: *mut c_void) {
        // SAFETY: The active-move caller retains the installed chip and its
        // original non-null unmask callback invariant.
        unsafe {
            bindings::rust_helper_irq_mc_chip_unmask(data.cast());
        }
    }

    fn chip_force_complete(&self, data: *mut c_void) {
        // SAFETY: Rust selected this callback only after observing it present
        // on a live hierarchy node.
        unsafe {
            bindings::rust_helper_irq_mc_chip_force_complete(data.cast());
        }
    }

    fn assert_irq_lock(&self, desc: *mut c_void) {
        // SAFETY: The descriptor remains live while its retained raw lock is
        // asserted against the original caller contract.
        unsafe {
            bindings::rust_helper_irq_mc_assert_irq_lock(desc.cast());
        }
    }

    fn warn_percpu(&self) {
        // SAFETY: This is the retained no-argument diagnostic primitive.
        unsafe {
            bindings::rust_helper_irq_mc_warn_percpu();
        }
    }

    #[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
    fn fail(&self, _point: u32) -> bool {
        false
    }
}

fn clear_pending_with_rollback<B: Backend + ?Sized>(
    backend: &B,
    data: *mut c_void,
    point: u32,
) -> bool {
    backend.clear_move_pending(data);

    #[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
    if backend.fail(point) {
        backend.set_move_pending(data);
        return true;
    }

    let _ = point;
    false
}

fn fixup_move_pending<B: Backend + ?Sized>(
    backend: &B,
    desc: *mut c_void,
    force_clear: bool,
) -> bool {
    let data = backend.data_from_desc(desc);

    if !backend.setaffinity_pending(data) {
        return false;
    }

    if !backend.pending_mask_intersects_online(desc) {
        backend.clear_move_pending(data);

        #[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
        if backend.fail(FAIL_FIXUP_AFTER_CLEAR) {
            backend.set_move_pending(data);
        }

        return false;
    }

    if force_clear && clear_pending_with_rollback(backend, data, FAIL_FIXUP_AFTER_CLEAR) {
        return false;
    }

    true
}

fn force_complete_move<B: Backend + ?Sized>(backend: &B, desc: *mut c_void) {
    let mut data = backend.data_from_desc(desc);

    while !data.is_null() {
        if backend.chip_has_force_complete(data) {
            backend.chip_force_complete(data);
            return;
        }
        data = backend.parent_data(data);
    }
}

fn move_masked_irq<B: Backend + ?Sized>(backend: &B, idata: *mut c_void) -> bool {
    let desc = backend.desc_from_data(idata);
    let data = backend.data_from_desc(desc);

    if !backend.setaffinity_pending(data) {
        return false;
    }

    if clear_pending_with_rollback(backend, data, FAIL_MASKED_AFTER_CLEAR) {
        return false;
    }

    if backend.irq_per_cpu(data) {
        backend.warn_percpu();
        return false;
    }

    if backend.pending_mask_empty(desc) {
        return false;
    }

    if !backend.chip_has_affinity(data) {
        return false;
    }

    backend.assert_irq_lock(desc);

    if backend.pending_mask_intersects_online(desc) {
        let ret = backend.do_set_affinity_pending(data, desc);

        if ret == bindings::RUST_IRQ_MOVE_COMPLETION_STATE_EBUSY as c_int {
            backend.set_move_pending(data);
            return false;
        }
    }

    backend.pending_mask_clear(desc);
    true
}

fn active_move_irq<B: Backend + ?Sized>(backend: &B, idata: *mut c_void) -> bool {
    let desc = backend.desc_from_data(idata);
    let data = backend.data_from_desc(desc);

    if backend.irq_disabled(data) {
        return false;
    }

    let masked = backend.irq_masked(data);
    if !masked {
        backend.chip_mask(data);

        #[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
        if backend.fail(FAIL_ACTIVE_AFTER_MASK) {
            backend.chip_unmask(data);
            return false;
        }
    }

    let moved = move_masked_irq(backend, data);

    if !masked {
        backend.chip_unmask(data);
    }

    moved
}

fn can_move_in_process_context<B: Backend + ?Sized>(backend: &B, idata: *mut c_void) -> bool {
    let desc = backend.desc_from_data(idata);
    let data = backend.data_from_desc(desc);

    backend.can_move_pcntxt(data)
}

/// Cleans up a pending IRQ affinity move from a dying CPU.
///
/// # Safety
///
/// `desc` must be live and its caller must hold the original descriptor lock.
#[export]
unsafe extern "C" fn irq_fixup_move_pending(
    desc: *mut bindings::irq_desc,
    force_clear: bool,
) -> bool {
    let backend = KernelBackend;

    fixup_move_pending(&backend, desc.cast(), force_clear)
}

/// Invokes the first chip force-completion callback in the hierarchy.
///
/// # Safety
///
/// `desc` must be live under the original CPU-hotplug migration contract.
#[export]
unsafe extern "C" fn irq_force_complete_move(desc: *mut bindings::irq_desc) {
    let backend = KernelBackend;

    force_complete_move(&backend, desc.cast());
}

/// Completes one masked pending IRQ affinity move.
///
/// # Safety
///
/// `idata` must belong to a live descriptor and the caller must hold the
/// original descriptor lock contract.
#[export]
unsafe extern "C" fn irq_move_masked_irq(idata: *mut bindings::irq_data) {
    let backend = KernelBackend;

    let _ = move_masked_irq(&backend, idata.cast());
}

/// Performs an active pending IRQ move with the original mask/unmask order.
///
/// # Safety
///
/// `idata` must belong to a live descriptor that arrived through the original
/// architecture IRQ entry with its established serialization contract.
#[export]
unsafe extern "C" fn __irq_move_irq(idata: *mut bindings::irq_data) {
    let backend = KernelBackend;

    let _ = active_move_irq(&backend, idata.cast());
}

/// Reports whether the top-level chip permits a process-context move.
///
/// # Safety
///
/// `idata` must belong to a live descriptor.
#[export]
unsafe extern "C" fn irq_can_move_in_process_context(idata: *mut bindings::irq_data) -> bool {
    let backend = KernelBackend;

    can_move_in_process_context(&backend, idata.cast())
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
type TestNode = bindings::irq_move_test_node;
#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
type TestContext = bindings::irq_move_ctx;

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
struct TestBackend {
    context: *mut TestContext,
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
impl TestBackend {
    fn context(node: *mut c_void) -> *mut TestContext {
        // SAFETY: Every test node is initialized by the fixture with a live
        // owning context pointer.
        unsafe { (*node.cast::<TestNode>()).context }
    }

    fn node(data: *mut c_void) -> *mut TestNode {
        data.cast()
    }

    fn record_event(context: *mut TestContext, event: u32) {
        // SAFETY: The C fixture owns this trace array for the transaction.
        unsafe {
            let count = (*context).event_count;
            if (count as usize) < bindings::RUST_IRQ_MOVE_COMPLETION_STATE_EVENT_COUNT as usize {
                (*context).event_order[count as usize] = event;
                (*context).event_count = count + 1;
            }
        }
    }

    fn reset_node(node: *mut TestNode, context: *mut TestContext) {
        // SAFETY: Reset is called before any concurrent worker observes the
        // synthetic context.
        unsafe {
            (*node).parent = ptr::null_mut();
            (*node).context = context;
            (*node).per_cpu = false;
            (*node).disabled = false;
            (*node).masked = false;
            (*node).can_move = false;
            (*node).chip_affinity = false;
            (*node).chip_force_complete = false;
            (*node).affinity_calls = 0;
            (*node).mask_calls = 0;
            (*node).unmask_calls = 0;
            (*node).force_complete_calls = 0;
        }
    }
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
impl Backend for TestBackend {
    fn desc_from_data(&self, data: *mut c_void) -> *mut c_void {
        Self::context(data).cast()
    }

    fn data_from_desc(&self, desc: *mut c_void) -> *mut c_void {
        // SAFETY: The test descriptor pointer always refers to the owning
        // synthetic context whose top node is valid.
        unsafe { ptr::addr_of_mut!((*desc.cast::<TestContext>()).top).cast() }
    }

    fn parent_data(&self, data: *mut c_void) -> *mut c_void {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe { (*Self::node(data)).parent.cast() }
    }

    fn setaffinity_pending(&self, data: *mut c_void) -> bool {
        // SAFETY: The synthetic context is owned by this fixture transaction.
        unsafe { (*Self::context(data)).pending }
    }

    fn set_move_pending(&self, data: *mut c_void) {
        // SAFETY: The synthetic context is owned by this fixture transaction.
        unsafe {
            let context = Self::context(data);
            (*context).pending = true;
            (*context).pending_set_calls += 1;
        }
    }

    fn clear_move_pending(&self, data: *mut c_void) {
        // SAFETY: The synthetic context is owned by this fixture transaction.
        unsafe {
            let context = Self::context(data);
            (*context).pending = false;
            (*context).pending_clear_calls += 1;
        }
    }

    fn irq_disabled(&self, data: *mut c_void) -> bool {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe { (*Self::node(data)).disabled }
    }

    fn irq_masked(&self, data: *mut c_void) -> bool {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe { (*Self::node(data)).masked }
    }

    fn irq_per_cpu(&self, data: *mut c_void) -> bool {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe { (*Self::node(data)).per_cpu }
    }

    fn can_move_pcntxt(&self, data: *mut c_void) -> bool {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe { (*Self::node(data)).can_move }
    }

    fn chip_has_affinity(&self, data: *mut c_void) -> bool {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe { (*Self::node(data)).chip_affinity }
    }

    fn chip_has_force_complete(&self, data: *mut c_void) -> bool {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe { (*Self::node(data)).chip_force_complete }
    }

    fn pending_mask_empty(&self, desc: *mut c_void) -> bool {
        // SAFETY: The test descriptor pointer owns this live context.
        unsafe { (*desc.cast::<TestContext>()).pending_mask_empty }
    }

    fn pending_mask_intersects_online(&self, desc: *mut c_void) -> bool {
        // SAFETY: The test descriptor pointer owns this live context.
        unsafe { (*desc.cast::<TestContext>()).pending_mask_intersects_online }
    }

    fn pending_mask_clear(&self, desc: *mut c_void) {
        // SAFETY: The test descriptor pointer owns this live context.
        unsafe {
            let context = desc.cast::<TestContext>();
            (*context).pending_mask_empty = true;
            (*context).pending_mask_intersects_online = false;
            (*context).pending_clear_mask_calls += 1;
            Self::record_event(context, EVENT_CLEAR_MASK);
        }
    }

    fn do_set_affinity_pending(&self, data: *mut c_void, desc: *mut c_void) -> c_int {
        // SAFETY: Both pointers belong to the same live fixture context.
        unsafe {
            let context = desc.cast::<TestContext>();
            (*Self::node(data)).affinity_calls += 1;
            Self::record_event(context, EVENT_AFFINITY);
            (*context).affinity_result
        }
    }

    fn chip_mask(&self, data: *mut c_void) {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe {
            let node = Self::node(data);
            (*node).masked = true;
            (*node).mask_calls += 1;
            Self::record_event((*node).context, EVENT_MASK);
        }
    }

    fn chip_unmask(&self, data: *mut c_void) {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe {
            let node = Self::node(data);
            (*node).masked = false;
            (*node).unmask_calls += 1;
            Self::record_event((*node).context, EVENT_UNMASK);
        }
    }

    fn chip_force_complete(&self, data: *mut c_void) {
        // SAFETY: The test node belongs to the live fixture context.
        unsafe {
            let node = Self::node(data);
            (*node).force_complete_calls += 1;
            Self::record_event((*node).context, EVENT_FORCE_COMPLETE);
        }
    }

    fn assert_irq_lock(&self, desc: *mut c_void) {
        // SAFETY: The test descriptor pointer owns this live context.
        unsafe {
            (*desc.cast::<TestContext>()).lock_checks += 1;
        }
    }

    fn warn_percpu(&self) {
        // SAFETY: The test backend retains the live fixture context for the
        // complete call.
        unsafe {
            (*self.context).per_cpu_warnings += 1;
        }
    }

    fn fail(&self, point: u32) -> bool {
        // SAFETY: The test backend retains the live fixture context for the
        // complete call.
        unsafe {
            let context = self.context;
            if (*context).failure_point == point {
                (*context).failure_point = u32::MAX;
                (*context).failure_count += 1;
                true
            } else {
                false
            }
        }
    }
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
/// Resets one synthetic IRQ move-completion fixture.
///
/// # Safety
///
/// `context` must point to live, aligned, writable test storage.
#[export]
unsafe extern "C" fn rust_irq_move_test_reset(context: *mut TestContext) {
    // SAFETY: The caller supplies live aligned fixture storage and no worker
    // observes it during reset.
    unsafe {
        let top = ptr::addr_of_mut!((*context).top);
        let parent = ptr::addr_of_mut!((*context).parent);
        let grandparent = ptr::addr_of_mut!((*context).grandparent);
        TestBackend::reset_node(top, context);
        TestBackend::reset_node(parent, context);
        TestBackend::reset_node(grandparent, context);

        (*context).pending = false;
        (*context).pending_mask_empty = true;
        (*context).pending_mask_intersects_online = false;
        (*context).affinity_result = 0;
        (*context).pending_set_calls = 0;
        (*context).pending_clear_calls = 0;
        (*context).pending_clear_mask_calls = 0;
        (*context).lock_checks = 0;
        (*context).per_cpu_warnings = 0;
        (*context).event_count = 0;
        (*context).failure_point = u32::MAX;
        (*context).failure_count = 0;
        for event in &mut (*context).event_order {
            *event = 0;
        }
    }
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
/// Runs pending-move fixup against one synthetic fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_move_test_fixup(
    context: *mut TestContext,
    force_clear: bool,
) -> bool {
    let backend = TestBackend { context };

    fixup_move_pending(&backend, context.cast(), force_clear)
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
/// Runs masked move completion against one synthetic fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_move_test_masked(context: *mut TestContext) -> bool {
    let backend = TestBackend { context };
    // SAFETY: The caller supplies the live initialized fixture required by
    // the documented contract above.
    let node = unsafe { ptr::addr_of_mut!((*context).top).cast::<c_void>() };

    move_masked_irq(&backend, node)
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
/// Runs active move mask/completion/unmask against one synthetic fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_move_test_active(context: *mut TestContext) -> bool {
    let backend = TestBackend { context };
    // SAFETY: The caller supplies the live initialized fixture required by
    // the documented contract above.
    let node = unsafe { ptr::addr_of_mut!((*context).top).cast::<c_void>() };

    active_move_irq(&backend, node)
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
/// Reports process-context move capability against one synthetic fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_move_test_can_move(context: *mut TestContext) -> bool {
    let backend = TestBackend { context };
    // SAFETY: The caller supplies the live initialized fixture required by
    // the documented contract above.
    let node = unsafe { ptr::addr_of_mut!((*context).top).cast::<c_void>() };

    can_move_in_process_context(&backend, node)
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
/// Runs hierarchy force completion against one synthetic fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_move_test_force_complete(context: *mut TestContext) {
    let backend = TestBackend { context };

    force_complete_move(&backend, context.cast());
}

#[cfg(CONFIG_IRQ_MOVE_COMPLETION_STATE_KUNIT_TEST)]
/// Arms one reversible failure point on a synthetic fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_move_test_fail_next(context: *mut TestContext, point: u32) {
    // SAFETY: The caller supplies live aligned fixture storage.
    unsafe {
        (*context).failure_point = point;
    }
}
