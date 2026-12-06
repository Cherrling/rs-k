// SPDX-License-Identifier: GPL-2.0-only

//! Native devres resource-list state.
//!
//! Rust directly defines node insertion and removal. It owns the IRQ-save
//! lock scope, empty-state admission, tail insertion order, reverse identity
//! lookup, unlinking, logging order, and removal result. C retains the device
//! and node layouts, spinlock and intrusive-list primitives, logging sinks,
//! allocation, callback release, and group semantics.

use crate::bindings;
use core::{ffi::c_uint, ptr};
use macros::export;

#[cfg(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type DevresNode = bindings::devres_node;

#[cfg(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST)]
static TEST_FAIL_STAGE: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST)]
static TEST_FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST)]
fn test_should_fail(stage: c_uint) -> bool {
    let result = TEST_FAIL_STAGE.compare_exchange(stage, 0, Ordering::Relaxed, Ordering::Relaxed);
    if result.is_ok() {
        TEST_FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST))]
#[inline]
fn test_should_fail(_stage: c_uint) -> bool {
    false
}

/// Adds one initialized node to the device resource list.
///
/// # Safety
///
/// `dev` must identify an initialized device. `node` must identify a live,
/// initialized devres node that is not already queued.
#[export]
unsafe extern "C" fn devres_node_add(dev: *mut Device, node: *mut DevresNode) {
    let mut flags = 0usize;

    // SAFETY: The caller supplied an initialized device.
    unsafe { bindings::rust_devres_lock_irqsave(dev, &mut flags) };
    // SAFETY: The device lock is held and the caller supplied a live node.
    unsafe { bindings::rust_devres_node_log_add(dev, node) };
    // SAFETY: The device lock is held and the caller supplied a live node.
    if !unsafe { bindings::rust_devres_node_is_empty(node) } {
        // SAFETY: A queued node violates the public insertion contract.
        unsafe { bindings::rust_devres_node_require_empty(node) };
    }
    // SAFETY: The caller supplied an initialized node and device list.
    unsafe { bindings::rust_devres_node_add_tail(dev, node) };
    // SAFETY: The matching lock acquisition wrote `flags`.
    unsafe { bindings::rust_devres_unlock_irqrestore(dev, flags) };
}

/// Removes one exact node from the device resource list.
///
/// The reverse walk selects the newest matching identity, as required by the
/// devres removal contract.
///
/// # Safety
///
/// `dev` must identify an initialized device. `node` must identify a live
/// devres node for the duration of this call.
#[export]
unsafe extern "C" fn devres_node_remove(dev: *mut Device, node: *mut DevresNode) -> bool {
    let mut flags = 0usize;
    // SAFETY: The caller supplied a live node.
    let target = unsafe { ptr::addr_of_mut!((*node).entry) };

    // SAFETY: The caller supplied an initialized device.
    unsafe { bindings::rust_devres_lock_irqsave(dev, &mut flags) };
    // SAFETY: The device lock is held and the device list is initialized.
    let head = unsafe { ptr::addr_of_mut!((*dev).devres_head) };
    // SAFETY: The locked device list is initialized.
    let mut current = unsafe { (*head).prev };

    while current != head {
        if current == target {
            if test_should_fail(bindings::RUST_DEVRES_RESOURCE_STATE_TEST_FAIL_REMOVE_MATCH) {
                // SAFETY: The matching lock acquisition wrote `flags`.
                unsafe { bindings::rust_devres_unlock_irqrestore(dev, flags) };
                return false;
            }

            // SAFETY: The matching node is locked and currently queued.
            unsafe { bindings::rust_devres_node_del_init(node) };
            // SAFETY: The device lock is held and the node is live.
            unsafe { bindings::rust_devres_node_log_remove(dev, node) };
            // SAFETY: The matching lock acquisition wrote `flags`.
            unsafe { bindings::rust_devres_unlock_irqrestore(dev, flags) };
            return true;
        }

        // SAFETY: The locked device list remains initialized.
        current = unsafe { (*current).prev };
    }

    // SAFETY: The matching lock acquisition wrote `flags`.
    unsafe { bindings::rust_devres_unlock_irqrestore(dev, flags) };
    false
}

#[cfg(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST)]
/// Resets devres resource-state test controls.
#[export]
extern "C" fn rust_devres_resource_state_test_reset() {
    TEST_FAIL_STAGE.store(0, Ordering::Relaxed);
    TEST_FAILURE_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST)]
/// Arms one devres resource-state failure injection.
#[export]
extern "C" fn rust_devres_resource_state_test_fail_next(stage: c_uint) {
    TEST_FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_DEVRES_RESOURCE_STATE_KUNIT_TEST)]
/// Returns the number of consumed devres failure injections.
#[export]
extern "C" fn rust_devres_resource_state_test_failure_count() -> c_uint {
    TEST_FAILURE_COUNT.load(Ordering::Relaxed)
}
