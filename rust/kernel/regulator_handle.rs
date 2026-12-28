// SPDX-License-Identifier: GPL-2.0-only

//! Native regulator consumer-handle acquisition and release state.
//!
//! Rust directly owns consumer-handle construction, provider reference
//! transfer, exclusive and bulk initialization, rollback, device-resource
//! publication, and final release. C retains provider registration and lookup
//! policy, operational enable/voltage/notifier state, layouts, locks, allocator
//! and reference primitives, callback ABIs, export metadata, and the complete
//! fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
use crate::ffi::{c_char, c_int, c_void};
use core::ptr;
use macros::export;

#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type GetType = bindings::regulator_get_type;
type Module = bindings::module;
type RegBulkData = bindings::regulator_bulk_data;
type RegBulkDevres = bindings::regulator_bulk_devres;
type Regulator = bindings::regulator;
type RegulatorDev = bindings::regulator_dev;

const ENODEV: c_int = -(bindings::ENODEV as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EPROBE_DEFER: c_int = -(bindings::EPROBE_DEFER as c_int);

const NORMAL_GET: GetType = bindings::regulator_get_type_NORMAL_GET;
const EXCLUSIVE_GET: GetType = bindings::regulator_get_type_EXCLUSIVE_GET;
const OPTIONAL_GET: GetType = bindings::regulator_get_type_OPTIONAL_GET;
const MAX_GET_TYPE: GetType = bindings::regulator_get_type_MAX_GET_TYPE;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    GetEntry = 0,
    ExclusiveGetEntry,
    OptionalGetEntry,
    PutEntry,
    BulkGetEntry,
    BulkFreeEntry,
    DevmGetEntry,
    DevmExclusiveEntry,
    DevmOptionalEntry,
    DevmPutEntry,
    DevmBulkGetEntry,
    DevmBulkExclusiveEntry,
    DevmBulkConstEntry,
    DevmBulkPutEntry,
    CommonCheckEntry,
    GetInternalEntry,
    GetCommonEntry,
    ResolveSupply,
    CreateEntry,
    NameAlloc,
    HandleAlloc,
    ListPublish,
    AuxiliaryPublish,
    ExclusiveInit,
    SupplyEnable,
    DeviceLinkPublish,
    PutInternalEntry,
    DestroyEntry,
    ListRetire,
    FinalReferences,
    BulkInternalEntry,
    BulkAcquire,
    BulkLoad,
    BulkRollback,
    BulkRelease,
    DevmSingleInternal,
    DevmBulkInternal,
    DevmPublish,
    DevmRelease,
    ConstCopy,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    ModuleGet = 0,
    NameAlloc,
    HandleAlloc,
    ExclusiveSupply,
    BulkAcquire,
    BulkLoad,
    ManagedPublish,
    ConstCopy,
}

#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 40;
#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST))]
fn gate(failure: Failure) -> bool {
    let _ = failure;
    false
}

unsafe fn err_ptr(error: c_int) -> *mut c_void {
    unsafe { bindings::rust_helper_regulator_handle_err_ptr(error) }
}

unsafe fn error_regulator(error: c_int) -> *mut Regulator {
    unsafe { err_ptr(error).cast() }
}

unsafe fn ptr_is_err(ptr: *const c_void) -> bool {
    unsafe { bindings::rust_helper_regulator_handle_ptr_is_err(ptr) }
}

unsafe fn ptr_is_err_or_null(ptr: *const c_void) -> bool {
    unsafe { bindings::rust_helper_regulator_handle_ptr_is_err_or_null(ptr) }
}

unsafe fn ptr_err(ptr: *const c_void) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_ptr_err(ptr) as c_int }
}

unsafe fn warn_on(condition: bool) -> bool {
    unsafe { bindings::rust_helper_regulator_handle_warn_on(condition) }
}

unsafe fn have_full_constraints() -> bool {
    unsafe { bindings::rust_helper_regulator_handle_have_full_constraints() }
}

unsafe fn dummy_rdev() -> *mut RegulatorDev {
    unsafe { bindings::rust_helper_regulator_handle_dummy_rdev() }
}

unsafe fn dev_lookup(dev: *mut Device, supply: *const c_char) -> *mut RegulatorDev {
    unsafe { bindings::rust_helper_regulator_handle_dev_lookup(dev, supply) }
}

unsafe fn resolve_supply(rdev: *mut RegulatorDev) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_resolve_supply(rdev) }
}

unsafe fn list_lock() {
    unsafe { bindings::rust_helper_regulator_handle_list_lock() };
}

unsafe fn list_unlock() {
    unsafe { bindings::rust_helper_regulator_handle_list_unlock() };
}

unsafe fn rdev_lock(rdev: *mut RegulatorDev) {
    unsafe { bindings::rust_helper_regulator_handle_rdev_lock(rdev) };
}

unsafe fn rdev_unlock(rdev: *mut RegulatorDev) {
    unsafe { bindings::rust_helper_regulator_handle_rdev_unlock(rdev) };
}

unsafe fn assert_list_locked() {
    unsafe { bindings::rust_helper_regulator_handle_assert_list_locked() };
}

unsafe fn assert_rdev_locked(rdev: *mut RegulatorDev) {
    unsafe { bindings::rust_helper_regulator_handle_assert_rdev_locked(rdev) };
}

unsafe fn list_add(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_list_add(regulator) };
}

unsafe fn list_del(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_list_del(regulator) };
}

unsafe fn mark_always_on(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_mark_always_on(regulator) };
}

unsafe fn has_device_link(regulator: *const Regulator) -> bool {
    unsafe { bindings::rust_helper_regulator_handle_device_link(regulator) }
}

unsafe fn set_device_link(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_set_device_link(regulator) };
}

unsafe fn alloc_name(dev: *mut Device, id: *const c_char) -> *const c_char {
    unsafe { bindings::rust_helper_regulator_handle_alloc_name(dev, id) }
}

unsafe fn alloc_handle() -> *mut Regulator {
    unsafe { bindings::rust_helper_regulator_handle_alloc() }
}

unsafe fn free_name(name: *const c_char) {
    unsafe { bindings::rust_helper_regulator_handle_free_name(name) };
}

unsafe fn free_handle(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_free(regulator) };
}

unsafe fn module_get(owner: *mut Module) -> bool {
    unsafe { bindings::rust_helper_regulator_handle_module_get(owner) }
}

unsafe fn module_put(owner: *mut Module) {
    unsafe { bindings::rust_helper_regulator_handle_module_put(owner) };
}

unsafe fn device_get(dev: *mut Device) {
    unsafe { bindings::rust_helper_regulator_handle_device_get(dev) };
}

unsafe fn device_put(dev: *mut Device) {
    unsafe { bindings::rust_helper_regulator_handle_device_put(dev) };
}

unsafe fn publish_auxiliary(regulator: *mut Regulator, rdev: *mut RegulatorDev, dev: *mut Device) {
    unsafe { bindings::rust_helper_regulator_handle_link_and_create_debugfs(regulator, rdev, dev) };
}

unsafe fn rdev_is_enabled(rdev: *mut RegulatorDev) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_rdev_is_enabled(rdev) }
}

unsafe fn ops_status_valid(rdev: *mut RegulatorDev) -> bool {
    unsafe { bindings::rust_helper_regulator_handle_ops_status_valid(rdev) }
}

unsafe fn remove_debugfs(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_debugfs_remove(regulator) };
}

unsafe fn add_device_link(dev: *mut Device, rdev: *mut RegulatorDev) -> bool {
    unsafe { bindings::rust_helper_regulator_handle_device_link_add(dev, rdev) }
}

unsafe fn remove_device_link(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_device_link_remove(regulator) };
}

unsafe fn remove_sysfs(regulator: *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_sysfs_remove(regulator) };
}

unsafe fn log_invalid_type(dev: *mut Device, get_type: GetType) {
    unsafe {
        bindings::rust_helper_regulator_handle_log_invalid_type(dev, get_type as c_int);
    }
}

unsafe fn log_invalid_id(dev: *mut Device) {
    unsafe { bindings::rust_helper_regulator_handle_log_invalid_id(dev) };
}

unsafe fn log_incomplete_constraints(dev: *mut Device, id: *const c_char) {
    unsafe {
        bindings::rust_helper_regulator_handle_log_incomplete_constraints(dev, id);
    };
}

unsafe fn log_dummy(dev: *mut Device, id: *const c_char) {
    unsafe { bindings::rust_helper_regulator_handle_log_dummy(dev, id) };
}

unsafe fn log_dummy_exclusive(dev: *mut Device, id: *const c_char) {
    unsafe { bindings::rust_helper_regulator_handle_log_dummy_exclusive(dev, id) };
}

unsafe fn report_get_error(dev: *mut Device, error: c_int, supply: *const c_char) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_dev_err_probe(dev, error, supply) }
}

unsafe fn set_initial_load(regulator: *mut Regulator, load: c_int) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_set_load(regulator, load) }
}

unsafe fn enable_supply(supply: *mut Regulator) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_enable_supply(supply) }
}

unsafe fn alloc_devres_single() -> *mut *mut Regulator {
    unsafe { bindings::rust_helper_regulator_handle_devres_alloc_single() }
}

unsafe fn add_devres_single(dev: *mut Device, res: *mut *mut Regulator) {
    unsafe { bindings::rust_helper_regulator_handle_devres_add_single(dev, res) };
}

unsafe fn alloc_devres_bulk() -> *mut RegBulkDevres {
    unsafe { bindings::rust_helper_regulator_handle_devres_alloc_bulk() }
}

unsafe fn add_devres_bulk(dev: *mut Device, res: *mut RegBulkDevres) {
    unsafe { bindings::rust_helper_regulator_handle_devres_add_bulk(dev, res) };
}

unsafe fn free_devres(res: *mut c_void) {
    unsafe { bindings::rust_helper_regulator_handle_devres_free(res) };
}

unsafe fn release_devres_single(dev: *mut Device, regulator: *mut Regulator) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_devres_release_single(dev, regulator) }
}

unsafe fn release_devres_bulk(consumers: *mut RegBulkData) -> c_int {
    unsafe { bindings::rust_helper_regulator_handle_devres_release_bulk(consumers) }
}

unsafe fn copy_devres_bulk(
    dev: *mut Device,
    num_consumers: c_int,
    consumers: *const RegBulkData,
) -> *mut RegBulkData {
    unsafe {
        bindings::rust_helper_regulator_handle_devres_copy_bulk(dev, num_consumers, consumers)
    }
}

/// Validates a consumer acquisition request before lookup.
#[export]
unsafe extern "C" fn _regulator_get_common_check(
    dev: *mut Device,
    id: *const c_char,
    get_type: GetType,
) -> c_int {
    record(Stage::CommonCheckEntry);
    if get_type >= MAX_GET_TYPE {
        unsafe { log_invalid_type(dev, get_type) };
        return EINVAL;
    }
    if id.is_null() {
        unsafe { log_invalid_id(dev) };
        return EINVAL;
    }
    0
}

/// Completes lookup ownership transfer into one consumer handle.
#[export]
unsafe extern "C" fn _regulator_get_common(
    mut rdev: *mut RegulatorDev,
    dev: *mut Device,
    id: *const c_char,
    get_type: GetType,
) -> *mut Regulator {
    record(Stage::GetCommonEntry);

    if unsafe { ptr_is_err(rdev.cast_const().cast()) } {
        let error = unsafe { ptr_err(rdev.cast_const().cast()) };
        if error != ENODEV {
            return unsafe { error_regulator(error) };
        }
        if !unsafe { have_full_constraints() } {
            unsafe { log_incomplete_constraints(dev, id) };
            return unsafe { error_regulator(ENODEV) };
        }
        match get_type {
            NORMAL_GET => {
                rdev = unsafe { dummy_rdev() };
                if rdev.is_null() {
                    return unsafe { error_regulator(EPROBE_DEFER) };
                }
                unsafe { log_dummy(dev, id) };
                unsafe { device_get(&raw mut (*rdev).dev) };
            }
            EXCLUSIVE_GET => {
                unsafe { log_dummy_exclusive(dev, id) };
                return unsafe { error_regulator(ENODEV) };
            }
            _ => return unsafe { error_regulator(ENODEV) },
        }
    }

    unsafe { rdev_lock(rdev) };
    let mut conflict = 0;
    if unsafe { (*rdev).exclusive } != 0 {
        conflict = EPERM;
    } else if get_type == EXCLUSIVE_GET && unsafe { (*rdev).open_count } != 0 {
        conflict = EBUSY;
    }
    unsafe { rdev_unlock(rdev) };
    if conflict != 0 {
        unsafe { device_put(&raw mut (*rdev).dev) };
        return unsafe { error_regulator(conflict) };
    }

    unsafe { list_lock() };
    let coupling_incomplete =
        unsafe { (*rdev).coupling_desc.n_resolved != (*rdev).coupling_desc.n_coupled };
    unsafe { list_unlock() };
    if coupling_incomplete {
        unsafe { device_put(&raw mut (*rdev).dev) };
        return unsafe { error_regulator(EPROBE_DEFER) };
    }

    let result = unsafe { resolve_supply(rdev) };
    if result < 0 {
        unsafe { device_put(&raw mut (*rdev).dev) };
        return unsafe { error_regulator(result) };
    }
    record(Stage::ResolveSupply);

    if gate(Failure::ModuleGet) || !unsafe { module_get((*rdev).owner) } {
        unsafe { device_put(&raw mut (*rdev).dev) };
        return unsafe { error_regulator(EPROBE_DEFER) };
    }

    unsafe { rdev_lock(rdev) };
    if unsafe { (*rdev).exclusive } != 0
        || (get_type == EXCLUSIVE_GET && unsafe { (*rdev).open_count } != 0)
    {
        let error = if unsafe { (*rdev).exclusive } != 0 {
            EPERM
        } else {
            EBUSY
        };
        unsafe { rdev_unlock(rdev) };
        unsafe { module_put((*rdev).owner) };
        unsafe { device_put(&raw mut (*rdev).dev) };
        return unsafe { error_regulator(error) };
    }
    let regulator = unsafe { create_regulator(rdev, dev, id) };
    let mut exclusive_enabled = false;
    if !regulator.is_null() {
        unsafe { (*rdev).open_count = (*rdev).open_count.wrapping_add(1) };
        if get_type == EXCLUSIVE_GET {
            record(Stage::ExclusiveInit);
            unsafe { (*rdev).exclusive = 1 };
            if unsafe { rdev_is_enabled(rdev) } > 0 {
                unsafe { (*rdev).use_count = 1 };
                unsafe { (*regulator).enable_count = 1 };
                exclusive_enabled = true;
            } else {
                unsafe { (*rdev).use_count = 0 };
                unsafe { (*regulator).enable_count = 0 };
            }
        }
    }
    unsafe { rdev_unlock(rdev) };
    if regulator.is_null() {
        unsafe { module_put((*rdev).owner) };
        unsafe { device_put(&raw mut (*rdev).dev) };
        return unsafe { error_regulator(ENOMEM) };
    }

    unsafe { publish_auxiliary(regulator, rdev, dev) };
    record(Stage::AuxiliaryPublish);

    if exclusive_enabled {
        let supply = unsafe { (*rdev).supply };
        if !supply.is_null() {
            record(Stage::SupplyEnable);
            let result = if gate(Failure::ExclusiveSupply) {
                EPROBE_DEFER
            } else {
                unsafe { enable_supply(supply) }
            };
            if result < 0 {
                unsafe { rdev_lock(rdev) };
                unsafe { (*rdev).use_count = 0 };
                unsafe { rdev_unlock(rdev) };
                unsafe { destroy_regulator(regulator) };
                unsafe { module_put((*rdev).owner) };
                unsafe { device_put(&raw mut (*rdev).dev) };
                return unsafe { error_regulator(result) };
            }
        }
    }

    if unsafe { add_device_link(dev, rdev) } {
        unsafe { set_device_link(regulator) };
        record(Stage::DeviceLinkPublish);
    }

    regulator
}

/// Checks, looks up, and transfers one regulator request.
#[export]
unsafe extern "C" fn _regulator_get(
    dev: *mut Device,
    id: *const c_char,
    get_type: GetType,
) -> *mut Regulator {
    record(Stage::GetInternalEntry);
    let result = unsafe { _regulator_get_common_check(dev, id, get_type) };
    if result != 0 {
        return unsafe { error_regulator(result) };
    }

    let rdev = unsafe { dev_lookup(dev, id) };
    record(Stage::GetInternalEntry);
    unsafe { _regulator_get_common(rdev, dev, id, get_type) }
}

/// Acquires one shared consumer handle.
#[export]
unsafe extern "C" fn regulator_get(dev: *mut Device, id: *const c_char) -> *mut Regulator {
    record(Stage::GetEntry);
    unsafe { _regulator_get(dev, id, NORMAL_GET) }
}

/// Acquires one exclusive consumer handle.
#[export]
unsafe extern "C" fn regulator_get_exclusive(
    dev: *mut Device,
    id: *const c_char,
) -> *mut Regulator {
    record(Stage::ExclusiveGetEntry);
    unsafe { _regulator_get(dev, id, EXCLUSIVE_GET) }
}

/// Acquires one optional consumer handle.
#[export]
unsafe extern "C" fn regulator_get_optional(dev: *mut Device, id: *const c_char) -> *mut Regulator {
    record(Stage::OptionalGetEntry);
    unsafe { _regulator_get(dev, id, OPTIONAL_GET) }
}

/// Constructs and publishes one consumer handle under the provider lock.
#[export]
unsafe extern "C" fn create_regulator(
    rdev: *mut RegulatorDev,
    dev: *mut Device,
    supply_name: *const c_char,
) -> *mut Regulator {
    record(Stage::CreateEntry);
    unsafe { assert_rdev_locked(rdev) };

    let name = if gate(Failure::NameAlloc) {
        ptr::null()
    } else {
        unsafe { alloc_name(dev, supply_name) }
    };
    if name.is_null() {
        return ptr::null_mut();
    }
    record(Stage::NameAlloc);

    let regulator = if gate(Failure::HandleAlloc) {
        ptr::null_mut()
    } else {
        unsafe { alloc_handle() }
    };
    if regulator.is_null() {
        unsafe { free_name(name) };
        return ptr::null_mut();
    }
    record(Stage::HandleAlloc);

    unsafe { (*regulator).rdev = rdev };
    unsafe { (*regulator).supply_name = name };
    unsafe { list_add(regulator) };
    record(Stage::ListPublish);

    if !unsafe { ops_status_valid(rdev) } && unsafe { rdev_is_enabled(rdev) } > 0 {
        unsafe { mark_always_on(regulator) };
    }

    regulator
}

/// Retires every handle-local resource before dropping provider references.
#[export]
unsafe extern "C" fn destroy_regulator(regulator: *mut Regulator) {
    record(Stage::DestroyEntry);
    let rdev = unsafe { (*regulator).rdev };

    unsafe { remove_debugfs(regulator) };
    if unsafe { !(*regulator).dev.is_null() } {
        if unsafe { has_device_link(regulator) } {
            unsafe { remove_device_link(regulator) };
        }
        unsafe { remove_sysfs(regulator) };
    }

    unsafe { rdev_lock(rdev) };
    unsafe { list_del(regulator) };
    unsafe { (*rdev).open_count = (*rdev).open_count.wrapping_sub(1) };
    unsafe { (*rdev).exclusive = 0 };
    unsafe { rdev_unlock(rdev) };
    record(Stage::ListRetire);

    unsafe { free_name((*regulator).supply_name) };
    unsafe { free_handle(regulator) };
}

/// Releases one non-null handle while the global regulator list lock is held.
#[export]
unsafe extern "C" fn _regulator_put(regulator: *mut Regulator) {
    record(Stage::PutInternalEntry);
    if unsafe { ptr_is_err_or_null(regulator.cast_const().cast()) } {
        return;
    }
    unsafe { assert_list_locked() };
    let _ = unsafe { warn_on((*regulator).enable_count != 0) };

    let rdev = unsafe { (*regulator).rdev };
    unsafe { destroy_regulator(regulator) };
    unsafe { module_put((*rdev).owner) };
    unsafe { device_put(&raw mut (*rdev).dev) };
    record(Stage::FinalReferences);
}

/// Releases one regulator consumer handle.
#[export]
unsafe extern "C" fn regulator_put(regulator: *mut Regulator) {
    record(Stage::PutEntry);
    unsafe { list_lock() };
    unsafe { _regulator_put(regulator) };
    unsafe { list_unlock() };
}

/// Acquires a fixed sequence of bulk handles and rolls back failures.
#[export]
unsafe extern "C" fn _regulator_bulk_get(
    dev: *mut Device,
    num_consumers: c_int,
    consumers: *mut RegBulkData,
    get_type: GetType,
) -> c_int {
    record(Stage::BulkInternalEntry);
    let mut index = 0;
    while index < num_consumers {
        unsafe { (*consumers.offset(index as isize)).consumer = ptr::null_mut() };
        index += 1;
    }

    index = 0;
    while index < num_consumers {
        record(Stage::BulkAcquire);
        let entry = unsafe { consumers.offset(index as isize) };
        let regulator = if gate(Failure::BulkAcquire) {
            unsafe { error_regulator(EPROBE_DEFER) }
        } else {
            unsafe { _regulator_get(dev, (*entry).supply, get_type) }
        };
        unsafe { (*entry).consumer = regulator };
        if unsafe { ptr_is_err(regulator.cast_const().cast()) } {
            let error = unsafe { ptr_err(regulator.cast_const().cast()) };
            let error = unsafe { report_get_error(dev, error, (*entry).supply) };
            unsafe { (*entry).consumer = ptr::null_mut() };
            record(Stage::BulkRollback);
            while index > 0 {
                index -= 1;
                unsafe { regulator_put((*consumers.offset(index as isize)).consumer) };
            }
            return error;
        }

        if unsafe { (*entry).init_load_uA } > 0 {
            record(Stage::BulkLoad);
            let error = if gate(Failure::BulkLoad) {
                EPROBE_DEFER
            } else {
                unsafe { set_initial_load(regulator, (*entry).init_load_uA) }
            };
            if error != 0 {
                index += 1;
                record(Stage::BulkRollback);
                while index > 0 {
                    index -= 1;
                    unsafe { regulator_put((*consumers.offset(index as isize)).consumer) };
                }
                return error;
            }
        }
        index += 1;
    }
    0
}

/// Acquires a shared sequence of bulk regulator handles.
#[export]
unsafe extern "C" fn regulator_bulk_get(
    dev: *mut Device,
    num_consumers: c_int,
    consumers: *mut RegBulkData,
) -> c_int {
    record(Stage::BulkGetEntry);
    unsafe { _regulator_bulk_get(dev, num_consumers, consumers, NORMAL_GET) }
}

/// Releases a complete bulk handle sequence in forward order.
#[export]
unsafe extern "C" fn regulator_bulk_free(num_consumers: c_int, consumers: *mut RegBulkData) {
    record(Stage::BulkFreeEntry);
    let mut index = 0;
    while index < num_consumers {
        let entry = unsafe { consumers.offset(index as isize) };
        unsafe { regulator_put((*entry).consumer) };
        unsafe { (*entry).consumer = ptr::null_mut() };
        record(Stage::BulkRelease);
        index += 1;
    }
}

/// Creates and publishes a device-managed single-handle record.
#[export]
unsafe extern "C" fn _devm_regulator_get(
    dev: *mut Device,
    id: *const c_char,
    get_type: GetType,
) -> *mut Regulator {
    record(Stage::DevmSingleInternal);
    let res = unsafe { alloc_devres_single() };
    if res.is_null() {
        return unsafe { error_regulator(ENOMEM) };
    }

    let regulator = unsafe { _regulator_get(dev, id, get_type) };
    if unsafe { ptr_is_err(regulator.cast_const().cast()) } {
        unsafe { free_devres(res.cast()) };
        return regulator;
    }

    if gate(Failure::ManagedPublish) {
        unsafe { free_devres(res.cast()) };
        unsafe { regulator_put(regulator) };
        return unsafe { error_regulator(ENOMEM) };
    }

    unsafe { *res = regulator };
    unsafe { add_devres_single(dev, res) };
    record(Stage::DevmPublish);
    regulator
}

/// Acquires a device-managed shared single handle.
#[export]
unsafe extern "C" fn devm_regulator_get(dev: *mut Device, id: *const c_char) -> *mut Regulator {
    record(Stage::DevmGetEntry);
    unsafe { _devm_regulator_get(dev, id, NORMAL_GET) }
}

/// Acquires a device-managed exclusive single handle.
#[export]
unsafe extern "C" fn devm_regulator_get_exclusive(
    dev: *mut Device,
    id: *const c_char,
) -> *mut Regulator {
    record(Stage::DevmExclusiveEntry);
    unsafe { _devm_regulator_get(dev, id, EXCLUSIVE_GET) }
}

/// Acquires a device-managed optional single handle.
#[export]
unsafe extern "C" fn devm_regulator_get_optional(
    dev: *mut Device,
    id: *const c_char,
) -> *mut Regulator {
    record(Stage::DevmOptionalEntry);
    unsafe { _devm_regulator_get(dev, id, OPTIONAL_GET) }
}

/// Releases exactly one retained device-managed single handle.
#[export]
unsafe extern "C" fn devm_regulator_put(regulator: *mut Regulator) {
    record(Stage::DevmPutEntry);
    let dev = unsafe { (*regulator).dev };
    let result = unsafe { release_devres_single(dev, regulator) };
    if result != 0 {
        let _ = unsafe { warn_on(true) };
    }
    record(Stage::DevmRelease);
}

/// Creates and publishes a device-managed bulk record.
#[export]
unsafe extern "C" fn _devm_regulator_bulk_get(
    dev: *mut Device,
    num_consumers: c_int,
    consumers: *mut RegBulkData,
    get_type: GetType,
) -> c_int {
    record(Stage::DevmBulkInternal);
    let res = unsafe { alloc_devres_bulk() };
    if res.is_null() {
        return ENOMEM;
    }

    let result = unsafe { _regulator_bulk_get(dev, num_consumers, consumers, get_type) };
    if result != 0 {
        unsafe { free_devres(res.cast()) };
        return result;
    }

    if gate(Failure::ManagedPublish) {
        unsafe { free_devres(res.cast()) };
        unsafe { regulator_bulk_free(num_consumers, consumers) };
        return ENOMEM;
    }

    unsafe { (*res).consumers = consumers };
    unsafe { (*res).num_consumers = num_consumers };
    unsafe { add_devres_bulk(dev, res) };
    record(Stage::DevmPublish);
    0
}

/// Acquires device-managed shared bulk handles.
#[export]
unsafe extern "C" fn devm_regulator_bulk_get(
    dev: *mut Device,
    num_consumers: c_int,
    consumers: *mut RegBulkData,
) -> c_int {
    record(Stage::DevmBulkGetEntry);
    unsafe { _devm_regulator_bulk_get(dev, num_consumers, consumers, NORMAL_GET) }
}

/// Acquires device-managed exclusive bulk handles.
#[export]
unsafe extern "C" fn devm_regulator_bulk_get_exclusive(
    dev: *mut Device,
    num_consumers: c_int,
    consumers: *mut RegBulkData,
) -> c_int {
    record(Stage::DevmBulkExclusiveEntry);
    unsafe { _devm_regulator_bulk_get(dev, num_consumers, consumers, EXCLUSIVE_GET) }
}

/// Copies static bulk descriptors before managed publication.
#[export]
unsafe extern "C" fn devm_regulator_bulk_get_const(
    dev: *mut Device,
    num_consumers: c_int,
    in_consumers: *const RegBulkData,
    out_consumers: *mut *mut RegBulkData,
) -> c_int {
    record(Stage::DevmBulkConstEntry);
    let copied = if gate(Failure::ConstCopy) {
        ptr::null_mut()
    } else {
        unsafe { copy_devres_bulk(dev, num_consumers, in_consumers) }
    };
    unsafe { *out_consumers = copied };
    if copied.is_null() {
        return ENOMEM;
    }
    record(Stage::ConstCopy);
    unsafe { devm_regulator_bulk_get(dev, num_consumers, copied) }
}

/// Releases exactly one retained device-managed bulk handle sequence.
#[export]
unsafe extern "C" fn devm_regulator_bulk_put(consumers: *mut RegBulkData) {
    record(Stage::DevmBulkPutEntry);
    let result = unsafe { release_devres_bulk(consumers) };
    if result != 0 {
        let _ = unsafe { warn_on(true) };
    }
    record(Stage::DevmRelease);
}

#[cfg(CONFIG_REGULATOR_HANDLE_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native regulator-handle test observations.
    #[export]
    unsafe extern "C" fn rust_regulator_handle_test_reset() {
        for value in &STAGE_COUNTS {
            value.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native regulator-handle lifecycle stage count.
    #[export]
    unsafe extern "C" fn rust_regulator_handle_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |value| value.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed injected failures.
    #[export]
    unsafe extern "C" fn rust_regulator_handle_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native regulator-handle failure stage.
    #[export]
    unsafe extern "C" fn rust_regulator_handle_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
