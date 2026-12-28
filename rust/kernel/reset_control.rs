// SPDX-License-Identifier: GPL-2.0-only

//! Native reset-control handle, action, and lifecycle state.
//!
//! Rust directly owns consumer handle reuse, reference and sharing state,
//! exclusive acquisition, hardware action ordering, bulk and array rollback,
//! device-managed publication, provider detachment, and final release. C
//! retains provider registration and firmware discovery, private layouts,
//! locks and SRCU, list and reference primitives, allocation, reset-GPIO
//! auxiliary-device state, hardware and devres callback ABIs, export metadata,
//! and complete fallback implementations.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_int, c_void};
use macros::export;

#[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type Flags = bindings::reset_control_flags;
type Fwnode = bindings::fwnode_handle;
type ResetControl = bindings::reset_control;
type ResetControlArray = bindings::reset_control_array;
type ResetControlBulkData = bindings::reset_control_bulk_data;
type ResetController = bindings::reset_controller_dev;

const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EIO: c_int = -(bindings::EIO as c_int);
const ENODEV: c_int = -(bindings::ENODEV as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOTSUPP: c_int = -(bindings::ENOTSUPP as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

const FLAG_SHARED: Flags = 1;
const FLAG_OPTIONAL: Flags = 2;
const FLAG_ACQUIRED: Flags = 4;
const FLAG_DEASSERTED: Flags = 8;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    ResetEntry = 0,
    BulkResetEntry,
    RearmEntry,
    AssertEntry,
    BulkAssertEntry,
    DeassertEntry,
    BulkDeassertEntry,
    StatusEntry,
    AcquireEntry,
    BulkAcquireEntry,
    ReleaseEntry,
    BulkReleaseEntry,
    PutEntry,
    BulkPutEntry,
    BulkGetEntry,
    DevmGetEntry,
    DevmBulkGetEntry,
    DeviceResetEntry,
    FwnodeArrayEntry,
    DevmArrayEntry,
    InternalGetEntry,
    InternalDetachEntry,
    ArrayReset,
    ArrayRearm,
    ArrayAssert,
    ArrayDeassert,
    ArrayAcquire,
    ArrayRelease,
    FinalRelease,
    DevmDeassert,
    BulkRollback,
    ProviderAction,
    AllocationRollback,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    HandleAlloc = 0,
    SrcuInit,
    ModuleGet,
    DevresAlloc,
    ArrayAlloc,
    BulkAction,
}

#[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 33;
#[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn gate(failure: Failure) -> bool {
    #[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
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

    #[cfg(not(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST))]
    let _ = failure;

    false
}

unsafe fn controller_lock(rcdev: *mut ResetController) {
    unsafe { bindings::rust_helper_reset_control_controller_lock(rcdev) };
}

unsafe fn controller_unlock(rcdev: *mut ResetController) {
    unsafe { bindings::rust_helper_reset_control_controller_unlock(rcdev) };
}

unsafe fn handle_lock(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_handle_lock(rstc) };
}

unsafe fn handle_unlock(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_handle_unlock(rstc) };
}

unsafe fn srcu_init(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_srcu_init(rstc) }
}

unsafe fn srcu_cleanup(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_srcu_cleanup(rstc) };
}

unsafe fn srcu_lock(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_srcu_lock(rstc) }
}

unsafe fn srcu_unlock(rstc: *mut ResetControl, index: c_int) {
    unsafe { bindings::rust_helper_reset_control_srcu_unlock(rstc, index) };
}

unsafe fn srcu_synchronize(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_srcu_synchronize(rstc) };
}

unsafe fn srcu_dereference(rstc: *mut ResetControl) -> *mut ResetController {
    unsafe { bindings::rust_helper_reset_control_srcu_dereference(rstc) }
}

unsafe fn srcu_assign(rstc: *mut ResetControl, rcdev: *mut ResetController) {
    unsafe { bindings::rust_helper_reset_control_srcu_assign(rstc, rcdev) };
}

unsafe fn srcu_assign_null(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_srcu_assign_null(rstc) };
}

unsafe fn srcu_replace_null(rstc: *mut ResetControl) -> *mut ResetController {
    unsafe { bindings::rust_helper_reset_control_srcu_replace_null(rstc) }
}

unsafe fn list_first(rcdev: *mut ResetController) -> *mut ResetControl {
    unsafe { bindings::rust_helper_reset_control_list_first(rcdev) }
}

unsafe fn list_next(rstc: *mut ResetControl, rcdev: *mut ResetController) -> *mut ResetControl {
    unsafe { bindings::rust_helper_reset_control_list_next(rstc, rcdev) }
}

unsafe fn list_add(rstc: *mut ResetControl, rcdev: *mut ResetController) {
    unsafe { bindings::rust_helper_reset_control_list_add(rstc, rcdev) };
}

unsafe fn list_del(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_list_del(rstc) };
}

unsafe fn allocate(size: usize) -> *mut c_void {
    unsafe { bindings::rust_helper_reset_control_alloc(size) }
}

unsafe fn array_allocate(count: u32) -> *mut ResetControlArray {
    unsafe { bindings::rust_helper_reset_control_array_alloc(count) }.cast()
}

unsafe fn free(ptr: *mut c_void) {
    unsafe { bindings::rust_helper_reset_control_free(ptr) };
}

unsafe fn array_count(array: *mut ResetControlArray) -> u32 {
    unsafe { bindings::rust_helper_reset_control_array_count(array) }
}

unsafe fn array_set_count(array: *mut ResetControlArray, count: u32) {
    unsafe { bindings::rust_helper_reset_control_array_set_count(array, count) };
}

unsafe fn array_get(array: *mut ResetControlArray, index: u32) -> *mut ResetControl {
    unsafe { bindings::rust_helper_reset_control_array_get(array, index) }
}

unsafe fn array_set(array: *mut ResetControlArray, index: u32, rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_array_set(array, index, rstc) };
}

unsafe fn array_mark(array: *mut ResetControlArray) {
    unsafe { bindings::rust_helper_reset_control_array_mark(array) };
}

unsafe fn kref_init(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_kref_init(rstc) };
}

unsafe fn kref_get(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_kref_get(rstc) };
}

unsafe fn kref_dec_and_test(rstc: *mut ResetControl) -> bool {
    unsafe { bindings::rust_helper_reset_control_kref_dec_and_test(rstc) }
}

unsafe fn mutex_init(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_mutex_init(rstc) };
}

unsafe fn mutex_destroy(rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_mutex_destroy(rstc) };
}

unsafe fn try_module_get(rcdev: *mut ResetController) -> bool {
    unsafe { bindings::rust_helper_reset_control_try_module_get(rcdev) }
}

unsafe fn module_put(rcdev: *mut ResetController) {
    unsafe { bindings::rust_helper_reset_control_module_put(rcdev) };
}

unsafe fn get_device(rcdev: *mut ResetController) {
    unsafe { bindings::rust_helper_reset_control_get_device(rcdev) };
}

unsafe fn put_device(rcdev: *mut ResetController) {
    unsafe { bindings::rust_helper_reset_control_put_device(rcdev) };
}

unsafe fn deassert_read(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_deassert_read(rstc) }
}

unsafe fn deassert_inc_return(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_deassert_inc_return(rstc) }
}

unsafe fn deassert_dec_return(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_deassert_dec_return(rstc) }
}

unsafe fn triggered_read(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_triggered_read(rstc) }
}

unsafe fn triggered_inc_return(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_triggered_inc_return(rstc) }
}

unsafe fn triggered_dec_return(rstc: *mut ResetControl) -> c_int {
    unsafe { bindings::rust_helper_reset_control_triggered_dec_return(rstc) }
}

unsafe fn devres_single_alloc(deasserted: bool) -> *mut c_void {
    unsafe { bindings::rust_helper_reset_control_devres_single_alloc(deasserted) }
}

unsafe fn devres_single_set(res: *mut c_void, rstc: *mut ResetControl) {
    unsafe { bindings::rust_helper_reset_control_devres_single_set(res, rstc) };
}

unsafe fn devres_bulk_alloc(deasserted: bool) -> *mut c_void {
    unsafe { bindings::rust_helper_reset_control_devres_bulk_alloc(deasserted) }
}

unsafe fn devres_bulk_set(res: *mut c_void, count: c_int, rstcs: *mut ResetControlBulkData) {
    unsafe { bindings::rust_helper_reset_control_devres_bulk_set(res, count, rstcs) };
}

unsafe fn devres_add(dev: *mut Device, res: *mut c_void) {
    unsafe { bindings::rust_helper_reset_control_devres_add(dev, res) };
}

unsafe fn devres_free(res: *mut c_void) {
    unsafe { bindings::rust_helper_reset_control_devres_free(res) };
}

fn ptr_is_err_or_null(ptr: *const c_void) -> bool {
    unsafe { bindings::rust_helper_reset_control_ptr_is_err_or_null(ptr) }
}

fn ptr_is_err(ptr: *const c_void) -> bool {
    unsafe { bindings::rust_helper_reset_control_ptr_is_err(ptr) }
}

fn err_ptr(error: c_int) -> *mut ResetControl {
    unsafe { bindings::rust_helper_reset_control_err_ptr(error) }.cast()
}

fn ptr_err(ptr: *const c_void) -> c_int {
    (unsafe { bindings::rust_helper_reset_control_ptr_err(ptr) }) as c_int
}

fn warn_on(condition: bool) -> bool {
    unsafe { bindings::rust_helper_reset_control_warn_on(condition) }
}

unsafe fn warn_unacquired(rcdev: *mut ResetController, id: u32) {
    unsafe { bindings::rust_helper_reset_control_warn_unacquired(rcdev, id) };
}

unsafe fn callback_reset(
    rcdev: *mut ResetController,
    _id: usize,
) -> Option<unsafe extern "C" fn(*mut ResetController, usize) -> c_int> {
    unsafe { (*(*rcdev).ops).reset }.inspect(|_callback| {
        record(Stage::ProviderAction);
    })
}

unsafe fn callback_assert(
    rcdev: *mut ResetController,
    _id: usize,
) -> Option<unsafe extern "C" fn(*mut ResetController, usize) -> c_int> {
    unsafe { (*(*rcdev).ops).assert }.inspect(|_callback| {
        record(Stage::ProviderAction);
    })
}

unsafe fn callback_deassert(
    rcdev: *mut ResetController,
    _id: usize,
) -> Option<unsafe extern "C" fn(*mut ResetController, usize) -> c_int> {
    unsafe { (*(*rcdev).ops).deassert }.inspect(|_callback| {
        record(Stage::ProviderAction);
    })
}

unsafe fn callback_status(
    rcdev: *mut ResetController,
    _id: usize,
) -> Option<unsafe extern "C" fn(*mut ResetController, usize) -> c_int> {
    unsafe { (*(*rcdev).ops).status }.inspect(|_callback| {
        record(Stage::ProviderAction);
    })
}

unsafe fn reset_control_locked(rstc: *mut ResetControl, rcdev: *mut ResetController) -> c_int {
    let id = unsafe { (*rstc).id } as usize;
    let Some(reset) = (unsafe { callback_reset(rcdev, id) }) else {
        return ENOTSUPP;
    };
    let shared = unsafe { (*rstc).shared };

    if shared {
        if warn_on(unsafe { deassert_read(rstc) } != 0) {
            return EINVAL;
        }
        if unsafe { triggered_inc_return(rstc) } != 1 {
            return 0;
        }
    } else if !unsafe { (*rstc).acquired } {
        return EPERM;
    }

    let result = unsafe { reset(rcdev, id) };
    if shared && result != 0 {
        let _ = unsafe { triggered_dec_return(rstc) };
    }
    result
}

unsafe fn assert_control_locked(rstc: *mut ResetControl, rcdev: *mut ResetController) -> c_int {
    let id = unsafe { (*rstc).id } as usize;
    let shared = unsafe { (*rstc).shared };

    if shared {
        if warn_on(unsafe { triggered_read(rstc) } != 0)
            || warn_on(unsafe { deassert_read(rstc) } == 0)
        {
            return EINVAL;
        }
        if unsafe { deassert_dec_return(rstc) } != 0 {
            return 0;
        }
        if let Some(assert) = unsafe { callback_assert(rcdev, id) } {
            return unsafe { assert(rcdev, id) };
        }
        return 0;
    }

    let Some(assert) = (unsafe { callback_assert(rcdev, id) }) else {
        return ENOTSUPP;
    };
    if !unsafe { (*rstc).acquired } {
        let id = unsafe { (*rstc).id };
        unsafe { warn_unacquired(rcdev, id) };
        return EPERM;
    }
    unsafe { assert(rcdev, id) }
}

unsafe fn deassert_control_locked(rstc: *mut ResetControl, rcdev: *mut ResetController) -> c_int {
    let id = unsafe { (*rstc).id } as usize;
    let shared = unsafe { (*rstc).shared };

    if shared {
        if warn_on(unsafe { triggered_read(rstc) } != 0) {
            return EINVAL;
        }
        if unsafe { deassert_inc_return(rstc) } != 1 {
            return 0;
        }
    } else if !unsafe { (*rstc).acquired } {
        let id = unsafe { (*rstc).id };
        unsafe { warn_unacquired(rcdev, id) };
        return EPERM;
    }

    if let Some(deassert) = unsafe { callback_deassert(rcdev, id) } {
        unsafe { deassert(rcdev, id) }
    } else {
        0
    }
}

unsafe fn status_control_locked(rcdev: *mut ResetController, rstc: *mut ResetControl) -> c_int {
    let id = unsafe { (*rstc).id } as usize;
    match unsafe { callback_status(rcdev, id) } {
        Some(status) => unsafe { status(rcdev, id) },
        None => ENOTSUPP,
    }
}

unsafe fn array_from_control(rstc: *mut ResetControl) -> *mut ResetControlArray {
    rstc.cast()
}

unsafe fn array_release(array: *mut ResetControlArray) {
    record(Stage::ArrayRelease);
    let count = unsafe { array_count(array) };
    let mut index = 0;

    while index < count {
        let rstc = unsafe { array_get(array, index) };
        unsafe { reset_control_release(rstc) };
        index += 1;
    }
}

unsafe fn final_release(rstc: *mut ResetControl) {
    record(Stage::FinalRelease);
    let rcdev = unsafe { srcu_replace_null(rstc) };
    if !rcdev.is_null() {
        unsafe {
            list_del(rstc);
            module_put(rcdev);
            put_device(rcdev);
        }
    }
    unsafe { mutex_destroy(rstc) };
}

unsafe fn put_internal(rstc: *mut ResetControl) {
    if ptr_is_err_or_null(rstc.cast()) {
        return;
    }

    let index = unsafe { srcu_lock(rstc) };
    let rcdev = unsafe { srcu_dereference(rstc) };
    let mut final_ref = false;

    if !rcdev.is_null() {
        unsafe { get_device(rcdev) };
    }

    unsafe { srcu_unlock(rstc, index) };

    if !rcdev.is_null() {
        unsafe { controller_lock(rcdev) };
        if unsafe { (*rstc).rcdev == rcdev } {
            final_ref = unsafe { kref_dec_and_test(rstc) };
            if final_ref {
                unsafe { final_release(rstc) };
            }
        }
        unsafe { controller_unlock(rcdev) };
        unsafe { put_device(rcdev) };
    }

    if final_ref {
        unsafe {
            srcu_synchronize(rstc);
            srcu_cleanup(rstc);
            free(rstc.cast());
        }
    }
}

unsafe fn array_put(array: *mut ResetControlArray) {
    let count = unsafe { array_count(array) };
    let mut index = 0;

    while index < count {
        unsafe { put_internal(array_get(array, index)) };
        index += 1;
    }
    unsafe { free(array.cast()) };
}

unsafe fn lookup_fwnode(
    fwnode: *mut Fwnode,
    id: *const crate::ffi::c_char,
    index: c_int,
    flags: Flags,
) -> *mut ResetControl {
    unsafe { bindings::__fwnode_reset_control_get(fwnode, id, index, flags) }
}

unsafe fn lookup_device(
    dev: *mut Device,
    id: *const crate::ffi::c_char,
    index: c_int,
    flags: Flags,
) -> *mut ResetControl {
    unsafe { bindings::__reset_control_get(dev, id, index, flags) }
}

unsafe fn fwnode_count(fwnode: *mut Fwnode) -> c_int {
    unsafe { bindings::rust_helper_reset_control_fwnode_count(fwnode) }
}

unsafe fn dev_fwnode(dev: *mut Device) -> *mut Fwnode {
    unsafe { bindings::rust_helper_reset_control_dev_fwnode(dev) }
}

unsafe fn acpi_try(dev: *mut Device, optional: bool, result: *mut c_int) -> bool {
    unsafe { bindings::rust_helper_reset_control_acpi_try(dev, optional, result) }
}

unsafe fn array_reset(array: *mut ResetControlArray) -> c_int {
    record(Stage::ArrayReset);
    let count = unsafe { array_count(array) };
    let mut index = 0;

    while index < count {
        let result = unsafe { reset_control_reset(array_get(array, index)) };
        if result != 0 {
            return result;
        }
        index += 1;
    }
    0
}

unsafe fn array_rearm(array: *mut ResetControlArray) -> c_int {
    record(Stage::ArrayRearm);
    let count = unsafe { array_count(array) };
    let mut index = 0;

    while index < count {
        let rstc = unsafe { array_get(array, index) };
        if !rstc.is_null() {
            if ptr_is_err(rstc.cast()) && warn_on(true) {
                return EINVAL;
            }
            if unsafe { (*rstc).shared } {
                if warn_on(unsafe { deassert_read(rstc) } != 0) {
                    return EINVAL;
                }
            } else if !unsafe { (*rstc).acquired } {
                return EPERM;
            }
        }
        index += 1;
    }

    index = 0;
    while index < count {
        let rstc = unsafe { array_get(array, index) };
        if !rstc.is_null() && unsafe { (*rstc).shared } {
            let result = unsafe { triggered_dec_return(rstc) };
            let _ = warn_on(result < 0);
        }
        index += 1;
    }
    0
}

unsafe fn array_assert(array: *mut ResetControlArray) -> c_int {
    record(Stage::ArrayAssert);
    let count = unsafe { array_count(array) };
    let mut index = 0;

    while index < count {
        let result = unsafe { reset_control_assert(array_get(array, index)) };
        if result != 0 {
            while index > 0 {
                index -= 1;
                unsafe { reset_control_deassert(array_get(array, index)) };
            }
            return result;
        }
        index += 1;
    }
    0
}

unsafe fn array_deassert(array: *mut ResetControlArray) -> c_int {
    record(Stage::ArrayDeassert);
    let count = unsafe { array_count(array) };
    let mut index = 0;

    while index < count {
        let result = unsafe { reset_control_deassert(array_get(array, index)) };
        if result != 0 {
            while index > 0 {
                index -= 1;
                unsafe { reset_control_assert(array_get(array, index)) };
            }
            return result;
        }
        index += 1;
    }
    0
}

unsafe fn array_acquire(array: *mut ResetControlArray) -> c_int {
    record(Stage::ArrayAcquire);
    let count = unsafe { array_count(array) };
    let mut index = 0;

    while index < count {
        let result = unsafe { reset_control_acquire(array_get(array, index)) };
        if result != 0 {
            while index > 0 {
                index -= 1;
                unsafe { reset_control_release(array_get(array, index)) };
            }
            return result;
        }
        index += 1;
    }
    0
}

/// Resets one reset-control handle or a reset-control array.
#[export]
unsafe extern "C" fn reset_control_reset(rstc: *mut ResetControl) -> c_int {
    record(Stage::ResetEntry);
    if rstc.is_null() {
        return 0;
    }
    if warn_on(ptr_is_err(rstc.cast())) {
        return EINVAL;
    }
    if unsafe { (*rstc).array } {
        return unsafe { array_reset(array_from_control(rstc)) };
    }

    let index = unsafe { srcu_lock(rstc) };
    let rcdev = unsafe { srcu_dereference(rstc) };
    let result = if rcdev.is_null() {
        ENODEV
    } else {
        unsafe { reset_control_locked(rstc, rcdev) }
    };
    unsafe { srcu_unlock(rstc, index) };
    result
}

/// Resets multiple reset controls in forward order.
#[export]
unsafe extern "C" fn reset_control_bulk_reset(
    num_rstcs: c_int,
    rstcs: *mut ResetControlBulkData,
) -> c_int {
    record(Stage::BulkResetEntry);
    let mut index = 0;

    while index < num_rstcs {
        let rstc = unsafe { (*rstcs.add(index as usize)).rstc };
        let result = unsafe { reset_control_reset(rstc) };
        if result != 0 {
            return result;
        }
        index += 1;
    }
    0
}

/// Rearms a shared reset control after a successful reset.
#[export]
unsafe extern "C" fn reset_control_rearm(rstc: *mut ResetControl) -> c_int {
    record(Stage::RearmEntry);
    if rstc.is_null() {
        return 0;
    }
    if warn_on(ptr_is_err(rstc.cast())) {
        return EINVAL;
    }
    if unsafe { (*rstc).array } {
        return unsafe { array_rearm(array_from_control(rstc)) };
    }

    if unsafe { (*rstc).shared } {
        if warn_on(unsafe { deassert_read(rstc) } != 0) {
            return EINVAL;
        }
        let result = unsafe { triggered_dec_return(rstc) };
        let _ = warn_on(result < 0);
    } else if !unsafe { (*rstc).acquired } {
        return EPERM;
    }
    0
}

/// Asserts one reset line.
#[export]
unsafe extern "C" fn reset_control_assert(rstc: *mut ResetControl) -> c_int {
    record(Stage::AssertEntry);
    if rstc.is_null() {
        return 0;
    }
    if warn_on(ptr_is_err(rstc.cast())) {
        return EINVAL;
    }
    if unsafe { (*rstc).array } {
        return unsafe { array_assert(array_from_control(rstc)) };
    }

    let index = unsafe { srcu_lock(rstc) };
    let rcdev = unsafe { srcu_dereference(rstc) };
    let result = if rcdev.is_null() {
        ENODEV
    } else {
        unsafe { assert_control_locked(rstc, rcdev) }
    };
    unsafe { srcu_unlock(rstc, index) };
    result
}

/// Asserts multiple reset lines in forward order and rolls back on failure.
#[export]
unsafe extern "C" fn reset_control_bulk_assert(
    num_rstcs: c_int,
    rstcs: *mut ResetControlBulkData,
) -> c_int {
    record(Stage::BulkAssertEntry);
    let mut index = 0;

    while index < num_rstcs {
        if index > 0 && gate(Failure::BulkAction) {
            record(Stage::BulkRollback);
            let mut rollback = index;
            while rollback > 0 {
                rollback -= 1;
                let rstc = unsafe { (*rstcs.add(rollback as usize)).rstc };
                unsafe { reset_control_deassert(rstc) };
            }
            return EIO;
        }

        let rstc = unsafe { (*rstcs.add(index as usize)).rstc };
        let result = unsafe { reset_control_assert(rstc) };
        if result != 0 {
            record(Stage::BulkRollback);
            let mut rollback = index;
            while rollback > 0 {
                rollback -= 1;
                let rstc = unsafe { (*rstcs.add(rollback as usize)).rstc };
                unsafe { reset_control_deassert(rstc) };
            }
            return result;
        }
        index += 1;
    }
    0
}

/// Deasserts one reset line.
#[export]
unsafe extern "C" fn reset_control_deassert(rstc: *mut ResetControl) -> c_int {
    record(Stage::DeassertEntry);
    if rstc.is_null() {
        return 0;
    }
    if warn_on(ptr_is_err(rstc.cast())) {
        return EINVAL;
    }
    if unsafe { (*rstc).array } {
        return unsafe { array_deassert(array_from_control(rstc)) };
    }

    let index = unsafe { srcu_lock(rstc) };
    let rcdev = unsafe { srcu_dereference(rstc) };
    let result = if rcdev.is_null() {
        ENODEV
    } else {
        unsafe { deassert_control_locked(rstc, rcdev) }
    };
    unsafe { srcu_unlock(rstc, index) };
    result
}

/// Deasserts multiple reset lines in reverse order and rolls back on failure.
#[export]
unsafe extern "C" fn reset_control_bulk_deassert(
    num_rstcs: c_int,
    rstcs: *mut ResetControlBulkData,
) -> c_int {
    record(Stage::BulkDeassertEntry);
    let mut index = num_rstcs - 1;

    while index >= 0 {
        let rstc = unsafe { (*rstcs.add(index as usize)).rstc };
        let result = unsafe { reset_control_deassert(rstc) };
        if result != 0 {
            record(Stage::BulkRollback);
            let mut rollback = index;
            while rollback < num_rstcs {
                let rstc = unsafe { (*rstcs.add(rollback as usize)).rstc };
                unsafe { reset_control_assert(rstc) };
                rollback += 1;
            }
            return result;
        }
        index -= 1;
    }
    0
}

/// Reads one reset-line status.
#[export]
unsafe extern "C" fn reset_control_status(rstc: *mut ResetControl) -> c_int {
    record(Stage::StatusEntry);
    if rstc.is_null() {
        return 0;
    }
    if warn_on(ptr_is_err(rstc.cast())) || unsafe { (*rstc).array } {
        return EINVAL;
    }

    let index = unsafe { srcu_lock(rstc) };
    let rcdev = unsafe { srcu_dereference(rstc) };
    let result = if rcdev.is_null() {
        ENODEV
    } else {
        unsafe { status_control_locked(rcdev, rstc) }
    };
    unsafe { srcu_unlock(rstc, index) };
    result
}

/// Acquires exclusive use of one reset-control handle.
#[export]
unsafe extern "C" fn reset_control_acquire(rstc: *mut ResetControl) -> c_int {
    record(Stage::AcquireEntry);
    if rstc.is_null() {
        return 0;
    }
    if warn_on(ptr_is_err(rstc.cast())) {
        return EINVAL;
    }
    if unsafe { (*rstc).array } {
        return unsafe { array_acquire(array_from_control(rstc)) };
    }

    unsafe { handle_lock(rstc) };
    let result = if unsafe { (*rstc).acquired } {
        0
    } else {
        let index = unsafe { srcu_lock(rstc) };
        let rcdev = unsafe { srcu_dereference(rstc) };
        if !rcdev.is_null() {
            unsafe { get_device(rcdev) };
        }

        unsafe { srcu_unlock(rstc, index) };

        let mut result = ENODEV;

        if !rcdev.is_null() {
            unsafe { controller_lock(rcdev) };
            if unsafe { (*rstc).rcdev == rcdev } {
                let mut current = unsafe { list_first(rcdev) };
                result = 0;
                while !current.is_null() {
                    if current != rstc
                        && unsafe { (*rstc).id == (*current).id && (*current).acquired }
                    {
                        result = EBUSY;
                        break;
                    }
                    current = unsafe { list_next(current, rcdev) };
                }
                if result == 0 {
                    unsafe { (*rstc).acquired = true };
                }
            }
            unsafe { controller_unlock(rcdev) };
            unsafe { put_device(rcdev) };
        }
        result
    };
    unsafe { handle_unlock(rstc) };
    result
}

/// Acquires multiple reset controls in forward order and rolls back on failure.
#[export]
unsafe extern "C" fn reset_control_bulk_acquire(
    num_rstcs: c_int,
    rstcs: *mut ResetControlBulkData,
) -> c_int {
    record(Stage::BulkAcquireEntry);
    let mut index = 0;

    while index < num_rstcs {
        if index > 0 && gate(Failure::BulkAction) {
            record(Stage::BulkRollback);
            let mut rollback = index;
            while rollback > 0 {
                rollback -= 1;
                let rstc = unsafe { (*rstcs.add(rollback as usize)).rstc };
                unsafe { reset_control_release(rstc) };
            }
            return EIO;
        }

        let rstc = unsafe { (*rstcs.add(index as usize)).rstc };
        let result = unsafe { reset_control_acquire(rstc) };
        if result != 0 {
            record(Stage::BulkRollback);
            let mut rollback = index;
            while rollback > 0 {
                rollback -= 1;
                let rstc = unsafe { (*rstcs.add(rollback as usize)).rstc };
                unsafe { reset_control_release(rstc) };
            }
            return result;
        }
        index += 1;
    }
    0
}

/// Releases exclusive use of one reset-control handle.
#[export]
unsafe extern "C" fn reset_control_release(rstc: *mut ResetControl) {
    record(Stage::ReleaseEntry);
    if rstc.is_null() {
        return;
    }
    if warn_on(ptr_is_err(rstc.cast())) {
        return;
    }
    if unsafe { (*rstc).array } {
        unsafe { array_release(array_from_control(rstc)) };
    } else {
        unsafe { (*rstc).acquired = false };
    }
}

/// Releases multiple reset controls in forward order.
#[export]
unsafe extern "C" fn reset_control_bulk_release(
    num_rstcs: c_int,
    rstcs: *mut ResetControlBulkData,
) {
    record(Stage::BulkReleaseEntry);
    let mut index = 0;

    while index < num_rstcs {
        let rstc = unsafe { (*rstcs.add(index as usize)).rstc };
        unsafe { reset_control_release(rstc) };
        index += 1;
    }
}

/// Drops one reset-control handle or one reset-control array.
#[export]
unsafe extern "C" fn reset_control_put(rstc: *mut ResetControl) {
    record(Stage::PutEntry);
    if ptr_is_err_or_null(rstc.cast()) {
        return;
    }
    if unsafe { (*rstc).array } {
        unsafe { array_put(array_from_control(rstc)) };
    } else {
        unsafe { put_internal(rstc) };
    }
}

/// Drops a bulk set of reset controls in reverse order.
#[export]
unsafe extern "C" fn reset_control_bulk_put(num_rstcs: c_int, rstcs: *mut ResetControlBulkData) {
    record(Stage::BulkPutEntry);
    let mut count = num_rstcs;

    while count > 0 {
        count -= 1;
        let rstc = unsafe { (*rstcs.add(count as usize)).rstc };
        unsafe { put_internal(rstc) };
    }
}

/// Creates or reuses a consumer handle while the retained provider lock is
/// held.
#[export]
unsafe extern "C" fn reset_control_state_get_internal(
    rcdev: *mut ResetController,
    index: u32,
    flags: Flags,
) -> *mut ResetControl {
    record(Stage::InternalGetEntry);
    let shared = flags & FLAG_SHARED != 0;
    let acquired = flags & FLAG_ACQUIRED != 0;

    if warn_on(flags & !(FLAG_SHARED | FLAG_ACQUIRED) != 0) {
        return err_ptr(EINVAL);
    }

    let mut current = unsafe { list_first(rcdev) };
    while !current.is_null() {
        if unsafe { (*current).id == index } {
            if !unsafe { (*current).shared } && !shared && !acquired {
                break;
            }
            if warn_on(!unsafe { (*current).shared } || !shared) {
                return err_ptr(EBUSY);
            }
            unsafe { kref_get(current) };
            return current;
        }
        current = unsafe { list_next(current, rcdev) };
    }

    if gate(Failure::HandleAlloc) {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }
    let rstc = unsafe { allocate(core::mem::size_of::<ResetControl>()) }.cast::<ResetControl>();
    if rstc.is_null() {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }

    if gate(Failure::SrcuInit) {
        record(Stage::AllocationRollback);
        unsafe { free(rstc.cast()) };
        return err_ptr(ENOMEM);
    }
    let result = unsafe { srcu_init(rstc) };
    if result != 0 {
        record(Stage::AllocationRollback);
        unsafe { free(rstc.cast()) };
        return err_ptr(result);
    }

    if gate(Failure::ModuleGet) || !unsafe { try_module_get(rcdev) } {
        record(Stage::AllocationRollback);
        unsafe {
            srcu_cleanup(rstc);
            free(rstc.cast());
        }
        return err_ptr(ENODEV);
    }

    unsafe {
        srcu_assign(rstc, rcdev);
        list_add(rstc, rcdev);
        (*rstc).id = index;
        kref_init(rstc);
        mutex_init(rstc);
        (*rstc).acquired = acquired;
        (*rstc).shared = shared;
        get_device(rcdev);
    }
    rstc
}

/// Detaches every remaining consumer handle before a provider disappears.
#[export]
unsafe extern "C" fn reset_control_state_detach_controller(rcdev: *mut ResetController) {
    record(Stage::InternalDetachEntry);
    let mut current = unsafe { list_first(rcdev) };

    while !current.is_null() {
        let next = unsafe { list_next(current, rcdev) };
        unsafe {
            srcu_assign_null(current);
            srcu_synchronize(current);
            list_del(current);
            module_put(rcdev);
            put_device(rcdev);
        }
        current = next;
    }
}

/// Looks up reset controls for every named entry and rolls back partial
/// success.
#[export]
unsafe extern "C" fn __reset_control_bulk_get(
    dev: *mut Device,
    num_rstcs: c_int,
    rstcs: *mut ResetControlBulkData,
    flags: Flags,
) -> c_int {
    record(Stage::BulkGetEntry);
    let mut index = 0;

    while index < num_rstcs {
        let entry = unsafe { rstcs.add(index as usize) };
        let id = unsafe { (*entry).id };
        let rstc = unsafe { lookup_device(dev, id, 0, flags) };
        unsafe { (*entry).rstc = rstc };
        if ptr_is_err(rstc.cast()) {
            let result = ptr_err(rstc.cast());
            record(Stage::BulkRollback);
            while index > 0 {
                index -= 1;
                let previous = unsafe { (*rstcs.add(index as usize)).rstc };
                unsafe { put_internal(previous) };
            }
            return result;
        }
        index += 1;
    }
    0
}

/// Allocates and publishes a device-managed single reset control.
#[export]
unsafe extern "C" fn __devm_reset_control_get(
    dev: *mut Device,
    id: *const crate::ffi::c_char,
    index: c_int,
    flags: Flags,
) -> *mut ResetControl {
    record(Stage::DevmGetEntry);
    let deasserted = flags & FLAG_DEASSERTED != 0;

    if gate(Failure::DevresAlloc) {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }
    let record_ptr = unsafe { devres_single_alloc(deasserted) };
    if record_ptr.is_null() {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }

    let flags = flags & !FLAG_DEASSERTED;
    let rstc = unsafe { lookup_device(dev, id, index, flags) };
    if ptr_is_err_or_null(rstc.cast()) {
        unsafe { devres_free(record_ptr) };
        return rstc;
    }

    if deasserted {
        record(Stage::DevmDeassert);
        let result = unsafe { reset_control_deassert(rstc) };
        if result != 0 {
            record(Stage::AllocationRollback);
            unsafe {
                reset_control_put(rstc);
                devres_free(record_ptr);
            }
            return err_ptr(result);
        }
    }

    unsafe {
        devres_single_set(record_ptr, rstc);
        devres_add(dev, record_ptr);
    }
    rstc
}

/// Allocates and publishes device-managed bulk reset controls.
#[export]
unsafe extern "C" fn __devm_reset_control_bulk_get(
    dev: *mut Device,
    num_rstcs: c_int,
    rstcs: *mut ResetControlBulkData,
    flags: Flags,
) -> c_int {
    record(Stage::DevmBulkGetEntry);
    let deasserted = flags & FLAG_DEASSERTED != 0;

    if gate(Failure::DevresAlloc) {
        record(Stage::AllocationRollback);
        return ENOMEM;
    }
    let record_ptr = unsafe { devres_bulk_alloc(deasserted) };
    if record_ptr.is_null() {
        record(Stage::AllocationRollback);
        return ENOMEM;
    }

    let flags = flags & !FLAG_DEASSERTED;
    let result = unsafe { __reset_control_bulk_get(dev, num_rstcs, rstcs, flags) };
    if result < 0 {
        unsafe { devres_free(record_ptr) };
        return result;
    }

    if deasserted {
        record(Stage::DevmDeassert);
        let result = unsafe { reset_control_bulk_deassert(num_rstcs, rstcs) };
        if result != 0 {
            record(Stage::AllocationRollback);
            unsafe {
                reset_control_bulk_put(num_rstcs, rstcs);
                devres_free(record_ptr);
            }
            return result;
        }
    }

    unsafe {
        devres_bulk_set(record_ptr, num_rstcs, rstcs);
        devres_add(dev, record_ptr);
    }
    0
}

/// Performs the ACPI or generic firmware reset for one device.
#[export]
unsafe extern "C" fn __device_reset(dev: *mut Device, optional: bool) -> c_int {
    record(Stage::DeviceResetEntry);
    let mut result = 0;
    if unsafe { acpi_try(dev, optional, &mut result) } {
        return result;
    }

    let flags = if optional {
        bindings::reset_control_flags_RESET_CONTROL_OPTIONAL_EXCLUSIVE
    } else {
        bindings::reset_control_flags_RESET_CONTROL_EXCLUSIVE
    };
    let rstc = unsafe { lookup_device(dev, core::ptr::null(), 0, flags) };
    if ptr_is_err(rstc.cast()) {
        return ptr_err(rstc.cast());
    }

    let result = unsafe { reset_control_reset(rstc) };
    unsafe { reset_control_put(rstc) };
    result
}

/// Builds and owns a reset-control array from fwnode references.
#[export]
unsafe extern "C" fn fwnode_reset_control_array_get(
    fwnode: *mut Fwnode,
    flags: Flags,
) -> *mut ResetControl {
    record(Stage::FwnodeArrayEntry);
    let optional = flags & FLAG_OPTIONAL != 0;
    let count = unsafe { fwnode_count(fwnode) };
    if count < 0 {
        return if optional {
            core::ptr::null_mut()
        } else {
            err_ptr(count)
        };
    }

    if gate(Failure::ArrayAlloc) {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }
    let array = unsafe { array_allocate(count as u32) };
    if array.is_null() {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }
    unsafe { array_set_count(array, count as u32) };

    let mut index = 0;
    while index < count {
        let rstc = unsafe { lookup_fwnode(fwnode, core::ptr::null(), index, flags) };
        if ptr_is_err(rstc.cast()) {
            record(Stage::AllocationRollback);
            let mut rollback = index;
            while rollback > 0 {
                rollback -= 1;
                let previous = unsafe { array_get(array, rollback as u32) };
                unsafe { put_internal(previous) };
            }
            unsafe { free(array.cast()) };
            return rstc;
        }
        unsafe { array_set(array, index as u32, rstc) };
        index += 1;
    }

    unsafe { array_mark(array) };
    array.cast()
}

/// Allocates and publishes a device-managed reset-control array.
#[export]
unsafe extern "C" fn devm_reset_control_array_get(
    dev: *mut Device,
    flags: Flags,
) -> *mut ResetControl {
    record(Stage::DevmArrayEntry);
    if gate(Failure::DevresAlloc) {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }
    let record_ptr = unsafe { devres_single_alloc(false) };
    if record_ptr.is_null() {
        record(Stage::AllocationRollback);
        return err_ptr(ENOMEM);
    }

    let rstc = unsafe { fwnode_reset_control_array_get(dev_fwnode(dev), flags) };
    if ptr_is_err_or_null(rstc.cast()) {
        unsafe { devres_free(record_ptr) };
        return rstc;
    }

    unsafe {
        devres_single_set(record_ptr, rstc);
        devres_add(dev, record_ptr);
    }
    rstc
}

#[cfg(CONFIG_RESET_CONTROL_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native reset-control test observations.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    unsafe extern "C" fn rust_reset_control_test_reset() {
        for value in &STAGE_COUNTS {
            value.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native reset-control lifecycle stage count.
    ///
    /// # Safety
    ///
    /// `stage` is bounds-checked before indexing.
    #[export]
    unsafe extern "C" fn rust_reset_control_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |value| value.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed injected failures.
    ///
    /// # Safety
    ///
    /// This function has no pointer arguments.
    #[export]
    unsafe extern "C" fn rust_reset_control_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native reset-control failure stage.
    ///
    /// # Safety
    ///
    /// Test callers must serialize access to the test controls.
    #[export]
    unsafe extern "C" fn rust_reset_control_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }

    /// Reads one live reset-control handle reference count.
    ///
    /// # Safety
    ///
    /// `rstc` must remain live while this test observation is read.
    #[export]
    unsafe extern "C" fn rust_reset_control_test_refcount(rstc: *mut ResetControl) -> c_uint {
        unsafe { bindings::rust_helper_reset_control_kref_read(rstc) }
    }
}
