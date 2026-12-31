// SPDX-License-Identifier: GPL-2.0-only

//! Native IRQ enable and disable depth state.
//!
//! Rust directly defines nested disable, synchronized disable, hard-IRQ
//! disable, NMI aliases, and locked enable entries. C retains descriptor and
//! IRQ state layouts, descriptor and slow-bus locks, synchronization
//! primitives, the frozen IRQ chip transitions, diagnostics, and complete C
//! fallback and C-only implementations.

use crate::bindings;
use crate::ffi::{c_int, c_ulong, c_void};
#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
use core::ptr;
use macros::export;

const CHECK_GLOBAL: u32 = bindings::RUST_IRQ_ENABLE_DISABLE_STATE_CHECK_GLOBAL;

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
const FAIL_DISABLE_AFTER_DEPTH_SET: u32 =
    bindings::RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_DISABLE_AFTER_DEPTH_SET;
#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
const FAIL_ENABLE_AFTER_NOPROBE: u32 =
    bindings::RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_ENABLE_AFTER_NOPROBE;
#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
const FAIL_ENABLE_AFTER_DEPTH_DECREMENT: u32 =
    bindings::RUST_IRQ_ENABLE_DISABLE_STATE_FAIL_ENABLE_AFTER_DEPTH_DECREMENT;

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
const WARN_UNBALANCED: u32 = bindings::RUST_IRQ_ENABLE_DISABLE_STATE_WARN_UNBALANCED;
#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
const WARN_NO_CHIP: u32 = bindings::RUST_IRQ_ENABLE_DISABLE_STATE_WARN_NO_CHIP;

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
const EVENT_SYNC_IRQ: u32 = bindings::RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_SYNC_IRQ;
#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
const EVENT_SYNC_HARDIRQ: u32 = bindings::RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_SYNC_HARDIRQ;

#[derive(Clone, Copy)]
struct LockedDesc {
    raw: *mut c_void,
    flags: c_ulong,
}

impl LockedDesc {
    fn new(raw: *mut c_void, flags: c_ulong) -> Self {
        Self { raw, flags }
    }
}

trait Backend {
    fn lock_desc(&self, irq: u32) -> Option<LockedDesc>;
    fn unlock_desc(&self, desc: LockedDesc);
    fn depth(&self, desc: LockedDesc) -> c_int;
    fn set_depth(&self, desc: LockedDesc, depth: c_int);
    fn suspended(&self, desc: LockedDesc) -> bool;
    #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
    fn noprobe(&self, desc: LockedDesc) -> bool;
    fn set_noprobe(&self, desc: LockedDesc, noprobe: bool);
    fn chip_present(&self, desc: LockedDesc) -> bool;
    fn might_sleep(&self);
    fn disable_irq(&self, desc: LockedDesc);
    fn startup(&self, desc: LockedDesc);
    fn synchronize_irq(&self, irq: u32);
    fn synchronize_hardirq(&self, irq: u32) -> bool;
    fn warn_unbalanced(&self, desc: LockedDesc);
    fn warn_no_chip(&self, irq: u32);
    #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
    fn fail(&self, point: u32) -> bool;
}

struct KernelBackend;

impl Backend for KernelBackend {
    fn lock_desc(&self, irq: u32) -> Option<LockedDesc> {
        let mut flags = 0;

        // SAFETY: `flags` is valid output storage. The helper performs the
        // original global-descriptor reference and slow-bus lock operation,
        // returning null for an absent or non-global descriptor.
        let desc =
            unsafe { bindings::rust_helper_irq_ed_get_desc_buslock(irq, &mut flags, CHECK_GLOBAL) };
        if desc.is_null() {
            return None;
        }

        Some(LockedDesc::new(desc.cast(), flags))
    }

    fn unlock_desc(&self, desc: LockedDesc) {
        // SAFETY: A nonnull descriptor returned by the matching acquisition
        // helper remains referenced and locked until this release operation.
        unsafe {
            bindings::rust_helper_irq_ed_put_desc_busunlock(desc.raw.cast(), desc.flags);
        }
    }

    fn depth(&self, desc: LockedDesc) -> c_int {
        // SAFETY: The descriptor is live and held under its established lock.
        unsafe { bindings::rust_helper_irq_ed_depth(desc.raw.cast()) }
    }

    fn set_depth(&self, desc: LockedDesc, depth: c_int) {
        // SAFETY: The descriptor is live and held under its established lock.
        unsafe {
            bindings::rust_helper_irq_ed_set_depth(desc.raw.cast(), depth);
        }
    }

    fn suspended(&self, desc: LockedDesc) -> bool {
        // SAFETY: The descriptor is live and held under its established lock.
        unsafe { bindings::rust_helper_irq_ed_suspended(desc.raw.cast()) }
    }

    #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
    fn noprobe(&self, desc: LockedDesc) -> bool {
        // SAFETY: The descriptor is live and held under its established lock.
        unsafe { bindings::rust_helper_irq_ed_noprobe(desc.raw.cast()) }
    }

    fn set_noprobe(&self, desc: LockedDesc, noprobe: bool) {
        // SAFETY: The descriptor is live and held under its established lock.
        unsafe {
            bindings::rust_helper_irq_ed_set_noprobe(desc.raw.cast(), noprobe);
        }
    }

    fn chip_present(&self, desc: LockedDesc) -> bool {
        // SAFETY: The descriptor is live and held under its established lock.
        unsafe { bindings::rust_helper_irq_ed_chip_present(desc.raw.cast()) }
    }

    fn might_sleep(&self) {
        // SAFETY: This helper has no pointer preconditions and retains the
        // original sleeping-context annotation.
        unsafe { bindings::rust_helper_irq_ed_might_sleep() };
    }

    fn disable_irq(&self, desc: LockedDesc) {
        // SAFETY: The frozen transition entry has the same live-descriptor
        // and caller-owned lock contract as the original C implementation.
        unsafe { bindings::rust_helper_irq_ed_disable(desc.raw.cast()) };
    }

    fn startup(&self, desc: LockedDesc) {
        // SAFETY: The frozen transition entry receives the live descriptor
        // while the original descriptor and optional slow-bus locks are held.
        unsafe { bindings::rust_helper_irq_ed_startup(desc.raw.cast()) };
    }

    fn synchronize_irq(&self, irq: u32) {
        // SAFETY: This is the original synchronization primitive called only
        // after the descriptor lock has been released.
        unsafe { bindings::rust_helper_irq_ed_synchronize_irq(irq) };
    }

    fn synchronize_hardirq(&self, irq: u32) -> bool {
        // SAFETY: This is the original hard-IRQ synchronization primitive
        // called only after the descriptor lock has been released.
        unsafe { bindings::rust_helper_irq_ed_synchronize_hardirq(irq) }
    }

    fn warn_unbalanced(&self, desc: LockedDesc) {
        // SAFETY: The caller holds the original descriptor lock while the
        // warning observes the live descriptor.
        unsafe {
            bindings::rust_helper_irq_ed_warn_unbalanced(desc.raw.cast());
        }
    }

    fn warn_no_chip(&self, irq: u32) {
        // SAFETY: `irq` is the original unsigned IRQ argument.
        unsafe {
            bindings::rust_helper_irq_ed_warn_no_chip(irq);
        }
    }

    #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
    fn fail(&self, _point: u32) -> bool {
        false
    }
}

fn disable_locked<B: Backend + ?Sized>(backend: &B, desc: LockedDesc) -> bool {
    let old_depth = backend.depth(desc);
    let new_depth = old_depth.wrapping_add(1);

    backend.set_depth(desc, new_depth);

    #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
    if backend.fail(FAIL_DISABLE_AFTER_DEPTH_SET) {
        backend.set_depth(desc, old_depth);
        return false;
    }

    if old_depth == 0 {
        backend.disable_irq(desc);
    }

    true
}

fn enable_locked<B: Backend + ?Sized>(backend: &B, desc: LockedDesc) -> bool {
    let depth = backend.depth(desc);

    match depth {
        0 => {
            backend.warn_unbalanced(desc);
        }
        1 => {
            if backend.suspended(desc) {
                backend.warn_unbalanced(desc);
            } else {
                #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
                let old_noprobe = backend.noprobe(desc);

                backend.set_noprobe(desc, true);

                #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
                if backend.fail(FAIL_ENABLE_AFTER_NOPROBE) {
                    backend.set_noprobe(desc, old_noprobe);
                    return false;
                }

                backend.startup(desc);
            }
        }
        _ => {
            let new_depth = depth.wrapping_sub(1);

            backend.set_depth(desc, new_depth);

            #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
            if backend.fail(FAIL_ENABLE_AFTER_DEPTH_DECREMENT) {
                backend.set_depth(desc, depth);
                return false;
            }
        }
    }

    true
}

fn disable_nosync<B: Backend + ?Sized>(backend: &B, irq: u32) -> bool {
    let Some(desc) = backend.lock_desc(irq) else {
        return false;
    };

    let result = disable_locked(backend, desc);

    backend.unlock_desc(desc);
    result
}

fn disable_irq_entry<B: Backend + ?Sized>(backend: &B, irq: u32) -> bool {
    backend.might_sleep();

    if !disable_nosync(backend, irq) {
        return false;
    }

    backend.synchronize_irq(irq);
    true
}

fn disable_hardirq_entry<B: Backend + ?Sized>(backend: &B, irq: u32) -> bool {
    if !disable_nosync(backend, irq) {
        return false;
    }

    backend.synchronize_hardirq(irq)
}

fn enable_entry<B: Backend + ?Sized>(backend: &B, irq: u32) -> bool {
    let Some(desc) = backend.lock_desc(irq) else {
        return false;
    };

    if !backend.chip_present(desc) {
        backend.warn_no_chip(irq);
        backend.unlock_desc(desc);
        return false;
    }

    let result = enable_locked(backend, desc);

    backend.unlock_desc(desc);
    result
}

/// Disables an IRQ without waiting for active handlers.
///
/// # Safety
///
/// `irq` must be a valid IRQ number for the current context. The entry keeps
/// the original interrupt-context and chip slow-bus restrictions.
#[export]
unsafe extern "C" fn disable_irq_nosync(irq: u32) {
    let backend = KernelBackend;

    let _ = disable_nosync(&backend, irq);
}

/// Disables an IRQ and waits for active IRQ handlers.
///
/// # Safety
///
/// `irq` must be a valid IRQ number, and the caller must meet the original
/// preemptible-context requirement.
#[export]
unsafe extern "C" fn disable_irq(irq: u32) {
    let backend = KernelBackend;

    let _ = disable_irq_entry(&backend, irq);
}

/// Disables an IRQ and reports whether no threaded handler is active.
///
/// # Safety
///
/// `irq` must be a valid IRQ number for the original atomic or preemptible
/// caller contract.
#[export]
unsafe extern "C" fn disable_hardirq(irq: u32) -> bool {
    let backend = KernelBackend;

    disable_hardirq_entry(&backend, irq)
}

/// Defines the no-sync NMI alias directly in Rust.
///
/// # Safety
///
/// `irq` must identify an NMI requested through the NMI API.
#[export]
unsafe extern "C" fn disable_nmi_nosync(irq: u32) {
    let backend = KernelBackend;

    let _ = disable_nosync(&backend, irq);
}

/// Increments the locked descriptor disable depth.
///
/// # Safety
///
/// `desc` must be live and its caller must hold the original descriptor and
/// slow-bus lock contract.
#[export]
unsafe extern "C" fn __disable_irq(desc: *mut bindings::irq_desc) {
    let locked = LockedDesc::new(desc.cast(), 0);

    let _ = disable_locked(&KernelBackend, locked);
}

/// Applies the locked descriptor enable transition and depth warnings.
///
/// # Safety
///
/// `desc` must be live and its caller must hold the original descriptor lock
/// contract.
#[export]
unsafe extern "C" fn __enable_irq(desc: *mut bindings::irq_desc) {
    let locked = LockedDesc::new(desc.cast(), 0);
    let _ = enable_locked(&KernelBackend, locked);
}

/// Enables one IRQ after acquiring the original descriptor and slow-bus locks.
///
/// # Safety
///
/// `irq` must be a valid IRQ number for the original public API contract.
#[export]
unsafe extern "C" fn enable_irq(irq: u32) {
    let backend = KernelBackend;

    let _ = enable_entry(&backend, irq);
}

/// Defines the NMI enable alias directly in Rust.
///
/// # Safety
///
/// `irq` must identify an NMI requested through the NMI API.
#[export]
unsafe extern "C" fn enable_nmi(irq: u32) {
    let backend = KernelBackend;

    let _ = enable_entry(&backend, irq);
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
type TestContext = bindings::irq_enable_ctx;

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
struct TestBackend {
    context: *mut TestContext,
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
impl TestBackend {
    fn read_u32(&self, pointer: *const u32) -> u32 {
        // SAFETY: The C fixture owns this aligned atomic-test field for the
        // complete test transaction, and volatile access mirrors READ_ONCE.
        unsafe { ptr::read_volatile(pointer) }
    }

    fn write_u32(&self, pointer: *mut u32, value: u32) {
        // SAFETY: The C fixture owns this aligned atomic-test field for the
        // complete test transaction, and volatile access mirrors WRITE_ONCE.
        unsafe { ptr::write_volatile(pointer, value) };
    }

    fn read_depth(&self) -> c_int {
        // SAFETY: `context` points to the live C fixture.
        unsafe { ptr::read_volatile(ptr::addr_of!((*self.context).depth)) }
    }

    fn write_depth(&self, value: c_int) {
        // SAFETY: `context` points to the live C fixture.
        unsafe { ptr::write_volatile(ptr::addr_of_mut!((*self.context).depth), value) };
    }

    fn read_istate(&self) -> u32 {
        // SAFETY: `context` points to the live C fixture.
        unsafe { ptr::read_volatile(ptr::addr_of!((*self.context).istate)) }
    }

    fn read_noprobe(&self) -> bool {
        // SAFETY: `context` points to the live C fixture.
        unsafe { ptr::read_volatile(ptr::addr_of!((*self.context).noprobe)) }
    }

    fn write_noprobe(&self, value: bool) {
        // SAFETY: `context` points to the live C fixture.
        unsafe { ptr::write_volatile(ptr::addr_of_mut!((*self.context).noprobe), value) };
    }

    fn read_flag(pointer: *const bool) -> bool {
        // SAFETY: The C fixture owns this aligned field for the test.
        unsafe { ptr::read_volatile(pointer) }
    }

    fn record_event(&self, event: u32) {
        // SAFETY: `context` points to the live C fixture.
        let count = unsafe { ptr::read_volatile(ptr::addr_of!((*self.context).event_count)) };
        let capacity = bindings::RUST_IRQ_ENABLE_DISABLE_STATE_EVENT_COUNT;

        if count < capacity {
            // SAFETY: `context` is live and the bounded index remains inside
            // the fixture array.
            unsafe {
                ptr::write_volatile(
                    ptr::addr_of_mut!((*self.context).event_order)
                        .cast::<u32>()
                        .add(count as usize),
                    event,
                );
            }
            // SAFETY: `context` points to the live C fixture.
            let count_pointer = unsafe { ptr::addr_of_mut!((*self.context).event_count) };
            self.write_u32(count_pointer, count + 1);
        }
    }

    fn record_warning(&self, kind: u32) {
        // SAFETY: `context` points to the live C fixture.
        let pointer = unsafe {
            ptr::addr_of_mut!((*self.context).warn_calls)
                .cast::<u32>()
                .add(kind as usize)
        };
        let value = self.read_u32(pointer);
        self.write_u32(pointer, value + 1);
    }
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
impl Backend for TestBackend {
    fn lock_desc(&self, _irq: u32) -> Option<LockedDesc> {
        // SAFETY: `context` points to the live C fixture.
        let present = Self::read_flag(unsafe { ptr::addr_of!((*self.context).desc_present) });
        if !present {
            return None;
        }
        Some(LockedDesc::new(self.context.cast(), 0))
    }

    fn unlock_desc(&self, _desc: LockedDesc) {}

    fn depth(&self, _desc: LockedDesc) -> c_int {
        self.read_depth()
    }

    fn set_depth(&self, _desc: LockedDesc, depth: c_int) {
        self.write_depth(depth);
    }

    fn suspended(&self, _desc: LockedDesc) -> bool {
        self.read_istate() & bindings::RUST_IRQ_ENABLE_DISABLE_STATE_IRQS_SUSPENDED != 0
    }

    #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
    fn noprobe(&self, _desc: LockedDesc) -> bool {
        self.read_noprobe()
    }

    fn set_noprobe(&self, _desc: LockedDesc, noprobe: bool) {
        self.write_noprobe(noprobe);
    }

    fn chip_present(&self, _desc: LockedDesc) -> bool {
        // SAFETY: `context` points to the live C fixture.
        Self::read_flag(unsafe { ptr::addr_of!((*self.context).chip_present) })
    }

    fn might_sleep(&self) {
        // SAFETY: `context` points to the live C fixture.
        let pointer = unsafe { ptr::addr_of_mut!((*self.context).might_sleep_calls) };
        let value = self.read_u32(pointer);
        self.write_u32(pointer, value + 1);
    }

    fn disable_irq(&self, _desc: LockedDesc) {
        // SAFETY: `context` points to the live C fixture.
        let pointer = unsafe { ptr::addr_of_mut!((*self.context).disable_calls) };
        let value = self.read_u32(pointer);
        self.write_u32(pointer, value + 1);
    }

    fn startup(&self, _desc: LockedDesc) {
        // SAFETY: `context` points to the live C fixture.
        let pointer = unsafe { ptr::addr_of_mut!((*self.context).startup_calls) };
        let value = self.read_u32(pointer);
        self.write_u32(pointer, value + 1);
        // The frozen startup transition resets disable depth after accepting
        // the one-depth enable handoff.
        self.write_depth(0);
    }

    fn synchronize_irq(&self, _irq: u32) {
        // SAFETY: `context` points to the live C fixture.
        let pointer = unsafe { ptr::addr_of_mut!((*self.context).sync_calls) };
        let value = self.read_u32(pointer);
        self.write_u32(pointer, value + 1);
        self.record_event(EVENT_SYNC_IRQ);
    }

    fn synchronize_hardirq(&self, _irq: u32) -> bool {
        // SAFETY: `context` points to the live C fixture.
        let pointer = unsafe { ptr::addr_of_mut!((*self.context).hard_sync_calls) };
        let value = self.read_u32(pointer);
        self.write_u32(pointer, value + 1);
        self.record_event(EVENT_SYNC_HARDIRQ);

        // SAFETY: `context` points to the live C fixture.
        Self::read_flag(unsafe { ptr::addr_of!((*self.context).chip_present) })
    }

    fn warn_unbalanced(&self, _desc: LockedDesc) {
        self.record_warning(WARN_UNBALANCED);
    }

    fn warn_no_chip(&self, _irq: u32) {
        self.record_warning(WARN_NO_CHIP);
    }

    #[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
    fn fail(&self, point: u32) -> bool {
        // SAFETY: `context` points to the live C fixture.
        let pointer = unsafe { ptr::addr_of_mut!((*self.context).failure_point) };
        let selected = self.read_u32(pointer);
        if selected != point {
            return false;
        }

        self.write_u32(pointer, u32::MAX);
        // SAFETY: `context` points to the live C fixture.
        let count = unsafe { ptr::addr_of_mut!((*self.context).failure_count) };
        let value = self.read_u32(count);
        self.write_u32(count, value + 1);
        true
    }
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
fn test_backend(context: *mut TestContext) -> TestBackend {
    TestBackend { context }
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Resets one C-owned Rust state-machine fixture.
///
/// # Safety
///
/// `context` must point to aligned, live, writable fixture storage.
#[export]
unsafe extern "C" fn rust_irq_enable_test_reset(
    context: *mut TestContext,
    depth: c_int,
    istate: u32,
    noprobe: bool,
    desc_present: bool,
    chip_present: bool,
) {
    // SAFETY: The caller supplies live aligned fixture storage.
    unsafe {
        ptr::write_bytes(context, 0, 1);
        ptr::write_volatile(ptr::addr_of_mut!((*context).depth), depth);
        ptr::write_volatile(ptr::addr_of_mut!((*context).istate), istate);
        ptr::write_volatile(ptr::addr_of_mut!((*context).noprobe), noprobe);
        ptr::write_volatile(ptr::addr_of_mut!((*context).desc_present), desc_present);
        ptr::write_volatile(ptr::addr_of_mut!((*context).chip_present), chip_present);
        ptr::write_volatile(ptr::addr_of_mut!((*context).failure_point), u32::MAX);
    }
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Runs the Rust no-sync disable state machine against one fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_enable_test_disable_nosync(context: *mut TestContext) -> bool {
    let backend = test_backend(context);

    disable_nosync(&backend, 0)
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Runs a synchronized disable choice against one fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_enable_test_disable(
    context: *mut TestContext,
    hardirq: bool,
) -> bool {
    let backend = test_backend(context);

    if hardirq {
        disable_hardirq_entry(&backend, 0)
    } else {
        disable_irq_entry(&backend, 0)
    }
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Runs the public enable state machine against one fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_enable_test_enable(context: *mut TestContext) -> bool {
    let backend = test_backend(context);

    enable_entry(&backend, 0)
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Runs the direct NMI no-sync alias state against one fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_enable_test_nmi_nosync(context: *mut TestContext) {
    let backend = test_backend(context);

    let _ = disable_nosync(&backend, 0);
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Runs the direct NMI enable alias state against one fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_enable_test_nmi(context: *mut TestContext) {
    let backend = test_backend(context);

    let _ = enable_entry(&backend, 0);
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Runs the caller-locked disable state against one fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture whose lock
/// contract is represented by the test harness.
#[export]
unsafe extern "C" fn rust_irq_enable_test_locked_disable(context: *mut TestContext) {
    let backend = test_backend(context);
    let desc = LockedDesc::new(context.cast(), 0);

    let _ = disable_locked(&backend, desc);
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Runs the caller-locked enable state against one fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture whose lock
/// contract is represented by the test harness.
#[export]
unsafe extern "C" fn rust_irq_enable_test_locked_enable(context: *mut TestContext) {
    let backend = test_backend(context);
    let desc = LockedDesc::new(context.cast(), 0);

    let _ = enable_locked(&backend, desc);
}

#[cfg(CONFIG_IRQ_ENABLE_DISABLE_STATE_KUNIT_TEST)]
/// Arms one prehandoff failure point on a fixture.
///
/// # Safety
///
/// `context` must point to a live initialized test fixture.
#[export]
unsafe extern "C" fn rust_irq_enable_test_fail_next(context: *mut TestContext, point: u32) {
    // SAFETY: The caller supplies live aligned fixture storage.
    unsafe {
        ptr::write_volatile(ptr::addr_of_mut!((*context).failure_point), point);
    }
}
