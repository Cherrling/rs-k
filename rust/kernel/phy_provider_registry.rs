// SPDX-License-Identifier: GPL-2.0-only

//! Native generic PHY provider-registry lifecycle state.
//!
//! Rust directly defines provider registration, device-managed registration,
//! unregistration, and provider lookup. C retains the public layouts, global
//! mutex and list primitives, OF node reference primitives, allocation,
//! devres callbacks, diagnostics, export metadata, and the complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::c_int;
use macros::export;

#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type DeviceNode = bindings::device_node;
type Module = bindings::module;
type OfPhandleArgs = bindings::of_phandle_args;
type Phy = bindings::phy;
type PhyProvider = bindings::phy_provider;
type OfXlate = Option<unsafe extern "C" fn(*mut Device, *const OfPhandleArgs) -> *mut Phy>;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EPROBE_DEFER: c_int = -(bindings::EPROBE_DEFER as c_int);

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    LookupEntry = 0,
    LookupListMatch,
    LookupChildVisit,
    LookupChildMatch,
    LookupMiss,
    RegisterEntry,
    RegisterAncestry,
    RegisterAlloc,
    RegisterLink,
    RegisterPublished,
    DevmEntry,
    DevmAlloc,
    DevmBuilt,
    DevmPublished,
    UnregisterEntry,
    UnregisterLink,
    UnregisterFinal,
    DevmUnregisterEntry,
    DevmRelease,
    DevmResult,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    RegisterAlloc = 0,
    DevmAlloc,
    DevmPublish,
}

#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 20;
#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
fn gate(failure: Failure) -> bool {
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
    false
}

#[cfg(not(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST))]
fn gate(failure: Failure) -> bool {
    let _ = failure;
    false
}

unsafe fn lock() {
    unsafe { bindings::rust_helper_phy_provider_registry_lock() };
}

unsafe fn unlock() {
    unsafe { bindings::rust_helper_phy_provider_registry_unlock() };
}

unsafe fn assert_lock_held() {
    unsafe { bindings::rust_helper_phy_provider_registry_assert_lock_held() };
}

unsafe fn list_first() -> *mut PhyProvider {
    unsafe { bindings::rust_helper_phy_provider_registry_list_first() }
}

unsafe fn list_next(provider: *mut PhyProvider) -> *mut PhyProvider {
    unsafe { bindings::rust_helper_phy_provider_registry_list_next(provider) }
}

unsafe fn list_add_tail(provider: *mut PhyProvider) {
    unsafe { bindings::rust_helper_phy_provider_registry_list_add_tail(provider) };
}

unsafe fn list_del(provider: *mut PhyProvider) {
    unsafe { bindings::rust_helper_phy_provider_registry_list_del(provider) };
}

unsafe fn allocate(size: usize) -> *mut PhyProvider {
    unsafe { bindings::rust_helper_phy_provider_registry_alloc(size) }.cast()
}

unsafe fn free(provider: *mut PhyProvider) {
    unsafe { bindings::rust_helper_phy_provider_registry_free(provider.cast()) };
}

unsafe fn node_get(node: *mut DeviceNode) -> *mut DeviceNode {
    unsafe { bindings::rust_helper_phy_provider_registry_node_get(node) }
}

unsafe fn node_parent(node: *mut DeviceNode) -> *mut DeviceNode {
    unsafe { bindings::rust_helper_phy_provider_registry_node_parent(node) }
}

unsafe fn node_put(node: *mut DeviceNode) {
    unsafe { bindings::rust_helper_phy_provider_registry_node_put(node) };
}

unsafe fn node_child_next(parent: *mut DeviceNode, previous: *mut DeviceNode) -> *mut DeviceNode {
    unsafe { bindings::rust_helper_phy_provider_registry_node_child_next(parent, previous) }
}

unsafe fn device_node(dev: *mut Device) -> *mut DeviceNode {
    unsafe { bindings::rust_helper_phy_provider_registry_device_node(dev) }
}

unsafe fn provider_children(provider: *mut PhyProvider) -> *mut DeviceNode {
    unsafe { bindings::rust_helper_phy_provider_registry_provider_children(provider) }
}

unsafe fn device_matches(provider: *mut PhyProvider, node: *mut DeviceNode) -> bool {
    unsafe { bindings::rust_helper_phy_provider_registry_device_matches(provider, node) }
}

unsafe fn ptr_is_err(provider: *mut PhyProvider) -> bool {
    unsafe { bindings::rust_helper_phy_provider_registry_ptr_is_err(provider) }
}

unsafe fn err_ptr(error: c_int) -> *mut PhyProvider {
    unsafe { bindings::rust_helper_phy_provider_registry_err_ptr(error) }
}

unsafe fn warn_missing_device(dev: *mut Device) -> bool {
    unsafe { bindings::rust_helper_phy_provider_registry_warn_missing_device(dev) }
}

unsafe fn devres_allocate() -> *mut core::ffi::c_void {
    unsafe { bindings::rust_helper_phy_provider_registry_devres_alloc() }
}

unsafe fn devres_set(res: *mut core::ffi::c_void, provider: *mut PhyProvider) {
    unsafe { bindings::rust_helper_phy_provider_registry_devres_set(res, provider) };
}

unsafe fn devres_add(dev: *mut Device, res: *mut core::ffi::c_void) {
    unsafe { bindings::rust_helper_phy_provider_registry_devres_add(dev, res) };
}

unsafe fn devres_free(res: *mut core::ffi::c_void) {
    unsafe { bindings::rust_helper_phy_provider_registry_devres_free(res) };
}

unsafe fn devres_release(dev: *mut Device, provider: *mut PhyProvider) -> c_int {
    unsafe { bindings::rust_helper_phy_provider_registry_devres_release(dev, provider) as c_int }
}

unsafe fn warn_missing_devres(dev: *mut Device, result: c_int) {
    unsafe { bindings::rust_helper_phy_provider_registry_warn_missing_devres(dev, result) };
}

unsafe fn register_provider(
    dev: *mut Device,
    mut children: *mut DeviceNode,
    owner: *mut Module,
    of_xlate: OfXlate,
) -> *mut PhyProvider {
    record(Stage::RegisterEntry);
    if unsafe { warn_missing_device(dev) } {
        return unsafe { err_ptr(EINVAL) };
    }

    record(Stage::RegisterAncestry);
    if !children.is_null() {
        let mut current = unsafe { node_get(children) };
        let root = unsafe { device_node(dev) };
        while !current.is_null() && current != root {
            let parent = unsafe { node_parent(current) };
            unsafe { node_put(current) };
            current = parent;
        }
        if current.is_null() {
            return unsafe { err_ptr(EINVAL) };
        }
        unsafe { node_put(current) };
    } else {
        children = unsafe { device_node(dev) };
    }

    record(Stage::RegisterAlloc);
    let provider = if gate(Failure::RegisterAlloc) {
        core::ptr::null_mut()
    } else {
        unsafe { allocate(core::mem::size_of::<PhyProvider>()) }
    };
    if provider.is_null() {
        return unsafe { err_ptr(ENOMEM) };
    }

    unsafe {
        (*provider).dev = dev;
        (*provider).children = node_get(children);
        (*provider).owner = owner;
        (*provider).of_xlate = of_xlate;
    }

    record(Stage::RegisterLink);
    unsafe {
        lock();
        list_add_tail(provider);
        unlock();
    }
    record(Stage::RegisterPublished);

    provider
}

unsafe fn unregister_provider(provider: *mut PhyProvider) {
    record(Stage::UnregisterEntry);
    if unsafe { ptr_is_err(provider) } {
        return;
    }

    unsafe {
        lock();
        list_del(provider);
        record(Stage::UnregisterLink);
        node_put((*provider).children);
        free(provider);
        unlock();
    }
    record(Stage::UnregisterFinal);
}

/// Registers a generic PHY provider.
///
/// # Safety
///
/// `dev` must remain valid while the provider is published. `children`, if
/// non-NULL, must identify `dev`'s OF node or a descendant of it. `owner` and
/// `of_xlate` must remain valid for the provider lifetime.
#[export]
unsafe extern "C" fn __of_phy_provider_register(
    dev: *mut Device,
    children: *mut DeviceNode,
    owner: *mut Module,
    of_xlate: OfXlate,
) -> *mut PhyProvider {
    unsafe { register_provider(dev, children, owner, of_xlate) }
}

/// Registers a device-managed generic PHY provider.
///
/// # Safety
///
/// The caller must satisfy the same contracts as
/// [`__of_phy_provider_register`], and `dev` must support device-managed
/// resource publication.
#[export]
unsafe extern "C" fn __devm_of_phy_provider_register(
    dev: *mut Device,
    children: *mut DeviceNode,
    owner: *mut Module,
    of_xlate: OfXlate,
) -> *mut PhyProvider {
    record(Stage::DevmEntry);
    record(Stage::DevmAlloc);
    let res = if gate(Failure::DevmAlloc) {
        core::ptr::null_mut()
    } else {
        unsafe { devres_allocate() }
    };
    if res.is_null() {
        return unsafe { err_ptr(ENOMEM) };
    }

    let provider = unsafe { register_provider(dev, children, owner, of_xlate) };
    if unsafe { ptr_is_err(provider) } {
        unsafe { devres_free(res) };
        return provider;
    }

    record(Stage::DevmBuilt);
    if gate(Failure::DevmPublish) {
        unsafe {
            unregister_provider(provider);
            devres_free(res);
        }
        return unsafe { err_ptr(ENOMEM) };
    }

    unsafe {
        devres_set(res, provider);
        devres_add(dev, res);
    }
    record(Stage::DevmPublished);

    provider
}

/// Unregisters one generic PHY provider.
///
/// # Safety
///
/// `provider` must be a live provider previously returned by a direct
/// registration entry, or an error pointer.
#[export]
unsafe extern "C" fn of_phy_provider_unregister(provider: *mut PhyProvider) {
    unsafe { unregister_provider(provider) };
}

/// Releases one retained device-managed PHY provider registration.
///
/// # Safety
///
/// `provider` must be the pointer retained for `dev`, or must not be retained.
#[export]
unsafe extern "C" fn devm_of_phy_provider_unregister(dev: *mut Device, provider: *mut PhyProvider) {
    record(Stage::DevmUnregisterEntry);
    record(Stage::DevmRelease);
    let result = unsafe { devres_release(dev, provider) };
    record(Stage::DevmResult);
    if result != 0 {
        unsafe { warn_missing_devres(dev, result) };
    }
}

/// Looks up the generic PHY provider that owns an OF node.
///
/// # Safety
///
/// The provider mutex must be held. The returned provider is borrowed and
/// remains valid only while that mutex is held.
#[export]
unsafe extern "C" fn of_phy_provider_lookup(node: *mut DeviceNode) -> *mut PhyProvider {
    record(Stage::LookupEntry);
    unsafe { assert_lock_held() };

    let mut provider = unsafe { list_first() };
    while !provider.is_null() {
        if unsafe { device_matches(provider, node) } {
            record(Stage::LookupListMatch);
            return provider;
        }

        let children = unsafe { provider_children(provider) };
        let mut child = unsafe { node_child_next(children, core::ptr::null_mut()) };
        while !child.is_null() {
            record(Stage::LookupChildVisit);
            if child == node {
                record(Stage::LookupChildMatch);
                unsafe { node_put(child) };
                return provider;
            }
            child = unsafe { node_child_next(children, child) };
        }
        provider = unsafe { list_next(provider) };
    }

    record(Stage::LookupMiss);
    unsafe { err_ptr(EPROBE_DEFER) }
}

#[cfg(CONFIG_PHY_PROVIDER_REGISTRY_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native PHY provider-registry test observations.
    #[export]
    unsafe extern "C" fn rust_phy_provider_registry_test_reset() {
        for value in &STAGE_COUNTS {
            value.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native PHY provider-registry stage count.
    #[export]
    unsafe extern "C" fn rust_phy_provider_registry_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |value| value.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed injected failures.
    #[export]
    unsafe extern "C" fn rust_phy_provider_registry_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native PHY provider-registry failure stage.
    #[export]
    unsafe extern "C" fn rust_phy_provider_registry_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
