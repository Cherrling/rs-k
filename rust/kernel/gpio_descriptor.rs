// SPDX-License-Identifier: GPL-2.0-only

//! Native GPIO descriptor acquisition, configuration, and release state.
//!
//! Rust directly owns descriptor request publication, reference conservation,
//! label publication and retirement, lookup-to-request rollback, hog and
//! provider-owned acquisition, fixed-array rollback, device-managed
//! publication, and final release. C retains provider registration and
//! firmware lookup policy, layouts, SRCU and RCU primitives, callbacks,
//! allocators, bitmap primitives, devres callback ABIs, post-acquisition
//! direction and value operations, user interfaces, export metadata, and the
//! complete fallback.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
use crate::{bindings, str::CStrExt as _};
use core::mem;
use core::ptr;
use macros::export;

#[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type Flags = bindings::gpiod_flags;
type Fwnode = bindings::fwnode_handle;
type GpioArray = bindings::gpio_array;
type GpioChip = bindings::gpio_chip;
type GpioDesc = bindings::gpio_desc;
type GpioDescLabel = bindings::gpio_desc_label;
type GpioDescs = bindings::gpio_descs;
type GpioDevice = bindings::gpio_device;
type LookupFlags = bindings::gpio_lookup_flags;

const ENODEV: c_int = -(bindings::ENODEV as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const ENOENT: c_int = -(bindings::ENOENT as c_int);
const EPROBE_DEFER: c_int = -(bindings::EPROBE_DEFER as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EBADE: c_int = -(bindings::EBADE as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);

const BIT_REQUESTED: c_ulong = 0;
const BIT_ACTIVE_LOW: c_ulong = 6;
const BIT_OPEN_DRAIN: c_ulong = 7;
const BIT_OPEN_SOURCE: c_ulong = 8;
const BIT_IS_HOGGED: c_ulong = 11;
const BIT_PULL_UP: c_ulong = 13;
const BIT_PULL_DOWN: c_ulong = 14;
const BIT_BIAS_DISABLE: c_ulong = 15;
const BIT_EDGE_RISING: c_ulong = 16;
const BIT_EDGE_FALLING: c_ulong = 17;
const BIT_SHARED: c_ulong = 20;

const LOOKUP_ACTIVE_LOW: c_ulong = 1 << 0;
const LOOKUP_OPEN_DRAIN: c_ulong = 1 << 1;
const LOOKUP_OPEN_SOURCE: c_ulong = 1 << 2;
const LOOKUP_TRANSITORY: c_ulong = 1 << 3;
const LOOKUP_PULL_UP: c_ulong = 1 << 4;
const LOOKUP_PULL_DOWN: c_ulong = 1 << 5;
const LOOKUP_PULL_DISABLE: c_ulong = 1 << 6;

const DFLAG_DIR_SET: Flags = 1 << 0;
const DFLAG_DIR_OUT: Flags = 1 << 1;
const DFLAG_DIR_VAL: Flags = 1 << 2;
const DFLAG_OPEN_DRAIN: Flags = 1 << 3;
const DFLAG_NONEXCLUSIVE: Flags = 1 << 4;

const LINE_CHANGED_REQUESTED: c_ulong = 1;
const LINE_CHANGED_RELEASED: c_ulong = 2;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    FwnodeEntry = 0,
    GetEntry,
    GetOptionalEntry,
    GetIndexEntry,
    GetIndexOptionalEntry,
    GetArrayEntry,
    GetArrayOptionalEntry,
    PutEntry,
    PutArrayEntry,
    OwnGetEntry,
    OwnFreeEntry,
    DevmGetEntry,
    DevmGetOptionalEntry,
    DevmGetIndexEntry,
    DevmFwnodeEntry,
    DevmGetIndexOptionalEntry,
    DevmGetArrayEntry,
    DevmGetArrayOptionalEntry,
    DevmPutEntry,
    DevmUnhingeEntry,
    DevmPutArrayEntry,
    FindEntry,
    RequestEntry,
    RequestCommitEntry,
    FreeCommitEntry,
    FreeEntry,
    ConfigureEntry,
    HogEntry,
    ProviderRequest,
    ProviderFree,
    LabelPublish,
    ArrayRealloc,
    ArrayRollback,
    DevmAdd,
    DevmRelease,
    RequestRollback,
    ConfigureRollback,
}

#[derive(Clone, Copy)]
#[repr(u32)]
enum Failure {
    ModuleGet = 0,
    LabelAlloc,
    ArrayAlloc,
    ArrayGrow,
    DevmAdd,
}

#[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 37;
#[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST))]
fn gate(failure: Failure) -> bool {
    let _ = failure;
    false
}

unsafe fn err_ptr(error: c_int) -> *mut c_void {
    unsafe { bindings::rust_helper_gpio_descriptor_err_ptr(error) }
}

unsafe fn error_desc(error: c_int) -> *mut GpioDesc {
    unsafe { err_ptr(error).cast() }
}

unsafe fn error_descs(error: c_int) -> *mut GpioDescs {
    unsafe { err_ptr(error).cast() }
}

unsafe fn ptr_is_err(ptr: *const c_void) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_ptr_is_err(ptr) }
}

unsafe fn ptr_is_err_or_null(ptr: *const c_void) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_ptr_is_err_or_null(ptr) }
}

unsafe fn ptr_err(ptr: *const c_void) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_ptr_err(ptr) as c_int }
}

unsafe fn validate_desc(desc: *const GpioDesc, func: *const c_char) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_validate_desc(desc, func) }
}

unsafe fn might_sleep() {
    unsafe { bindings::rust_helper_gpio_descriptor_might_sleep() };
}

unsafe fn try_module_get(gdev: *mut GpioDevice) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_try_module_get(gdev) }
}

unsafe fn module_put(gdev: *mut GpioDevice) {
    unsafe { bindings::rust_helper_gpio_descriptor_module_put(gdev) };
}

unsafe fn gpio_device_get(gdev: *mut GpioDevice) {
    unsafe { bindings::rust_helper_gpio_descriptor_gpio_device_get(gdev) };
}

unsafe fn gpio_device_put(gdev: *mut GpioDevice) {
    unsafe { bindings::rust_helper_gpio_descriptor_gpio_device_put(gdev) };
}

unsafe fn devices_srcu_lock() -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_devices_srcu_lock() }
}

unsafe fn devices_srcu_unlock(index: c_int) {
    unsafe { bindings::rust_helper_gpio_descriptor_devices_srcu_unlock(index) };
}

unsafe fn device_srcu_lock(gdev: *mut GpioDevice) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_device_srcu_lock(gdev) }
}

unsafe fn device_srcu_unlock(gdev: *mut GpioDevice, index: c_int) {
    unsafe { bindings::rust_helper_gpio_descriptor_device_srcu_unlock(gdev, index) };
}

unsafe fn device_chip(gdev: *mut GpioDevice) -> *mut GpioChip {
    unsafe { bindings::rust_helper_gpio_descriptor_device_chip(gdev) }
}

unsafe fn flags_read(desc: *const GpioDesc) -> c_ulong {
    unsafe { bindings::rust_helper_gpio_descriptor_flags_read(desc) }
}

unsafe fn flags_write(desc: *mut GpioDesc, flags: c_ulong) {
    unsafe { bindings::rust_helper_gpio_descriptor_flags_write(desc, flags) };
}

unsafe fn flags_set(desc: *mut GpioDesc, bit: c_ulong) {
    unsafe { bindings::rust_helper_gpio_descriptor_flags_set(desc, bit) };
}

unsafe fn flags_clear(desc: *mut GpioDesc, bit: c_ulong) {
    unsafe { bindings::rust_helper_gpio_descriptor_flags_clear(desc, bit) };
}

unsafe fn flags_test_and_set(desc: *mut GpioDesc, bit: c_ulong) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_flags_test_and_set(desc, bit) }
}

unsafe fn label_alloc(label: *const c_char) -> *mut GpioDescLabel {
    unsafe { bindings::rust_helper_gpio_descriptor_label_alloc(label) }
}

unsafe fn label_publish(desc: *mut GpioDesc, label: *mut GpioDescLabel) -> *mut GpioDescLabel {
    unsafe { bindings::rust_helper_gpio_descriptor_label_publish(desc, label) }
}

unsafe fn label_retire(desc: *mut GpioDesc, label: *mut GpioDescLabel) {
    unsafe { bindings::rust_helper_gpio_descriptor_label_retire(desc, label) };
}

unsafe fn debounce_clear(desc: *mut GpioDesc) {
    unsafe { bindings::rust_helper_gpio_descriptor_debounce_clear(desc) };
}

unsafe fn hog_clear(desc: *mut GpioDesc) {
    unsafe { bindings::rust_helper_gpio_descriptor_hog_clear(desc) };
}

unsafe fn chip_has_request(gc: *const GpioChip) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_chip_has_request(gc) }
}

unsafe fn chip_request(gc: *mut GpioChip, offset: c_uint) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_chip_request(gc, offset) }
}

unsafe fn chip_has_free(gc: *const GpioChip) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_chip_has_free(gc) }
}

unsafe fn chip_free(gc: *mut GpioChip, offset: c_uint) {
    unsafe { bindings::rust_helper_gpio_descriptor_chip_free(gc, offset) };
}

unsafe fn chip_has_get_direction(gc: *const GpioChip) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_chip_has_get_direction(gc) }
}

unsafe fn desc_get_direction(desc: *mut GpioDesc) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_desc_get_direction(desc) }
}

unsafe fn chip_line_is_valid(gc: *const GpioChip, offset: c_uint) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_chip_line_is_valid(gc, offset) }
}

unsafe fn desc_hwgpio(desc: *const GpioDesc) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_desc_hwgpio(desc) }
}

unsafe fn chip_get_desc(gc: *mut GpioChip, hwnum: c_uint) -> *mut GpioDesc {
    unsafe { bindings::rust_helper_gpio_descriptor_chip_get_desc(gc, hwnum) }
}

unsafe fn desc_gpio_device(desc: *mut GpioDesc) -> *mut GpioDevice {
    unsafe { bindings::rust_helper_gpio_descriptor_desc_gpio_device(desc) }
}

unsafe fn desc_is_active_low(desc: *const GpioDesc) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_desc_is_active_low(desc) }
}

unsafe fn desc_set_transitory(desc: *mut GpioDesc, value: bool) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_desc_set_transitory(desc, value) }
}

unsafe fn desc_direction_input_nonotify(desc: *mut GpioDesc) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_desc_direction_input_nonotify(desc) }
}

unsafe fn desc_direction_output_nonotify(desc: *mut GpioDesc, value: c_int) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_desc_direction_output_nonotify(desc, value) }
}

unsafe fn line_notify(desc: *mut GpioDesc, action: c_ulong) {
    unsafe { bindings::rust_helper_gpio_descriptor_line_notify(desc, action) };
}

unsafe fn debug_request_status(desc: *mut GpioDesc, result: c_int) {
    unsafe { bindings::rust_helper_gpio_descriptor_debug_request_status(desc, result) };
}

unsafe fn warn_enforced_open_drain(desc: *mut GpioDesc) {
    unsafe { bindings::rust_helper_gpio_descriptor_warn_enforced_open_drain(desc) };
}

unsafe fn error_multiple_pull(desc: *mut GpioDesc) {
    unsafe { bindings::rust_helper_gpio_descriptor_error_multiple_pull(desc) };
}

unsafe fn debug_no_flags(desc: *mut GpioDesc, name: *const c_char) {
    unsafe { bindings::rust_helper_gpio_descriptor_debug_no_flags(desc, name) };
}

unsafe fn debug_hogged(desc: *mut GpioDesc, name: *const c_char, dflags: c_uint) {
    unsafe { bindings::rust_helper_gpio_descriptor_debug_hogged(desc, name, dflags) };
}

unsafe fn debug_lookup_platform(consumer: *mut Device) {
    unsafe { bindings::rust_helper_gpio_descriptor_debug_lookup_platform(consumer) };
}

unsafe fn debug_no_consumer(consumer: *mut Device, name: *const c_char) {
    unsafe { bindings::rust_helper_gpio_descriptor_debug_no_consumer(consumer, name) };
}

unsafe fn error_setup(consumer: *mut Device, name: *const c_char, result: c_int) {
    unsafe { bindings::rust_helper_gpio_descriptor_error_setup(consumer, name, result) };
}

unsafe fn debug_non_consumer(consumer: *mut Device, name: *const c_char) {
    unsafe { bindings::rust_helper_gpio_descriptor_debug_non_exclusive(consumer, name) };
}

unsafe fn error_own_desc_get(gc: *mut GpioChip, name: *const c_char) {
    unsafe { bindings::rust_helper_gpio_descriptor_error_own_desc_get(gc, name) };
}

unsafe fn error_own_desc_setup(gc: *mut GpioChip, name: *const c_char) {
    unsafe { bindings::rust_helper_gpio_descriptor_error_own_desc_setup(gc, name) };
}

unsafe fn error_hog(desc: *mut GpioDesc, name: *const c_char, hwnum: c_uint, result: c_int) {
    unsafe { bindings::rust_helper_gpio_descriptor_error_hog(desc, name, hwnum, result) };
}

unsafe fn debug_array(dev: *mut Device, array_info: *mut GpioArray) {
    unsafe { bindings::rust_helper_gpio_descriptor_debug_array(dev, array_info) };
}

unsafe fn count_descriptors(dev: *mut Device, con_id: *const c_char) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_count(dev, con_id) }
}

unsafe fn dev_fwnode(dev: *mut Device) -> *mut Fwnode {
    unsafe { bindings::rust_helper_gpio_descriptor_dev_fwnode(dev) }
}

unsafe fn dev_name(dev: *mut Device) -> *const c_char {
    unsafe { bindings::rust_helper_gpio_descriptor_dev_name(dev) }
}

unsafe fn lookup_fwnode(
    fwnode: *mut Fwnode,
    consumer: *mut Device,
    con_id: *const c_char,
    idx: c_uint,
    flags: *mut Flags,
    lookupflags: *mut c_ulong,
) -> *mut GpioDesc {
    unsafe {
        bindings::rust_helper_gpio_descriptor_lookup_fwnode(
            fwnode,
            consumer,
            con_id,
            idx,
            flags,
            lookupflags,
        )
    }
}

unsafe fn lookup_platform(
    consumer: *mut Device,
    con_id: *const c_char,
    idx: c_uint,
    lookupflags: *mut c_ulong,
) -> *mut GpioDesc {
    unsafe {
        bindings::rust_helper_gpio_descriptor_lookup_platform(consumer, con_id, idx, lookupflags)
    }
}

unsafe fn shared_add_proxy_lookup(
    consumer: *mut Device,
    fwnode: *mut Fwnode,
    con_id: *const c_char,
    lookupflags: c_ulong,
) -> c_int {
    unsafe {
        bindings::rust_helper_gpio_descriptor_shared_add_proxy_lookup(
            consumer,
            fwnode,
            con_id,
            lookupflags,
        )
    }
}

unsafe fn allocate(size: usize) -> *mut c_void {
    unsafe { bindings::rust_helper_gpio_descriptor_alloc(size) }
}

unsafe fn reallocate_zero(ptr: *mut c_void, size: usize) -> *mut c_void {
    unsafe { bindings::rust_helper_gpio_descriptor_realloc_zero(ptr, size) }
}

unsafe fn free(ptr: *mut c_void) {
    unsafe { bindings::rust_helper_gpio_descriptor_free(ptr) };
}

unsafe fn bits_to_longs(bits: c_uint) -> c_ulong {
    unsafe { bindings::rust_helper_gpio_descriptor_bits_to_longs(bits) }
}

unsafe fn bitmap_set(mask: *mut c_ulong, start: c_ulong, nbits: c_ulong) {
    unsafe { bindings::rust_helper_gpio_descriptor_bitmap_set(mask, start, nbits) };
}

unsafe fn bit_set(mask: *mut c_ulong, nr: c_ulong) {
    unsafe { bindings::rust_helper_gpio_descriptor_bit_set(mask, nr) };
}

unsafe fn bit_clear(mask: *mut c_ulong, nr: c_ulong) {
    unsafe { bindings::rust_helper_gpio_descriptor_bit_clear(mask, nr) };
}

unsafe fn bitmap_full(mask: *const c_ulong, size: c_ulong) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_bitmap_full(mask, size) }
}

unsafe fn devm_add_single(dev: *mut Device, desc: *mut GpioDesc) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_devm_add_single(dev, desc) }
}

unsafe fn devm_add_array(dev: *mut Device, descs: *mut GpioDescs) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_devm_add_array(dev, descs) }
}

unsafe fn devm_is_single_added(dev: *mut Device, desc: *mut GpioDesc) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_devm_is_single_added(dev, desc) }
}

unsafe fn devm_release_single(dev: *mut Device, desc: *mut GpioDesc) {
    unsafe { bindings::rust_helper_gpio_descriptor_devm_release_single(dev, desc) };
}

unsafe fn devm_release_array(dev: *mut Device, descs: *mut GpioDescs) {
    unsafe { bindings::rust_helper_gpio_descriptor_devm_release_array(dev, descs) };
}

unsafe fn devm_remove_single(dev: *mut Device, desc: *mut GpioDesc) -> c_int {
    unsafe { bindings::rust_helper_gpio_descriptor_devm_remove_single(dev, desc) }
}

unsafe fn warn_on(condition: bool) -> bool {
    unsafe { bindings::rust_helper_gpio_descriptor_warn_on(condition) }
}

fn default_name() -> *const c_char {
    c"(default)".as_char_ptr()
}

fn label_or_question(label: *const c_char) -> *const c_char {
    if label.is_null() {
        c"?".as_char_ptr()
    } else {
        label
    }
}

unsafe fn desc_is_not_found(ptr: *mut GpioDesc) -> bool {
    unsafe { ptr_is_err(ptr.cast()) && ptr_err(ptr.cast()) == ENOENT }
}

unsafe fn descs_is_not_found(ptr: *mut GpioDescs) -> bool {
    unsafe { ptr_is_err(ptr.cast()) && ptr_err(ptr.cast()) == ENOENT }
}

unsafe fn set_label(desc: *mut GpioDesc, label: *const c_char) -> c_int {
    let new = if label.is_null() {
        ptr::null_mut()
    } else {
        if gate(Failure::LabelAlloc) {
            return ENOMEM;
        }
        let new = unsafe { label_alloc(label) };
        if new.is_null() {
            return ENOMEM;
        }
        new
    };

    let old = unsafe { label_publish(desc, new) };
    record(Stage::LabelPublish);
    if !old.is_null() {
        unsafe { label_retire(desc, old) };
    }
    0
}

unsafe fn desc_slots(descs: *mut GpioDescs) -> *mut *mut GpioDesc {
    unsafe { ptr::addr_of_mut!((*descs).desc).cast() }
}

unsafe fn descs_size(count: c_uint) -> Option<usize> {
    let count = usize::try_from(count).ok()?;
    mem::size_of::<GpioDescs>().checked_add(count.checked_mul(mem::size_of::<*mut GpioDesc>())?)
}

unsafe fn array_storage_size(bitmap_size: c_ulong) -> Option<usize> {
    // Keep the conversion checked where c_ulong and usize widths differ.
    #[allow(clippy::useless_conversion)]
    let bitmap_size = usize::try_from(bitmap_size).ok()?;
    let bitmaps = bitmap_size.checked_mul(3)?;
    mem::size_of::<GpioArray>().checked_add(bitmaps.checked_mul(mem::size_of::<c_ulong>())?)
}

unsafe fn find_and_request_locked(
    consumer: *mut Device,
    fwnode: *mut Fwnode,
    con_id: *const c_char,
    idx: c_uint,
    flags: Flags,
    label: *const c_char,
    mut platform_lookup_allowed: bool,
) -> *mut GpioDesc {
    let name = if con_id.is_null() {
        default_name()
    } else {
        con_id
    };
    let mut requested_flags = flags;
    let mut lookupflags: c_ulong = 0;
    let mut desc = unsafe {
        lookup_fwnode(
            fwnode,
            consumer,
            con_id,
            idx,
            &mut requested_flags,
            &mut lookupflags,
        )
    };

    if !unsafe { ptr_is_err_or_null(desc.cast()) }
        && (unsafe { flags_read(desc) } & (1 << BIT_SHARED)) != 0
    {
        let result = unsafe { shared_add_proxy_lookup(consumer, fwnode, con_id, lookupflags) };
        if result != 0 {
            return unsafe { error_desc(result) };
        }
        desc = unsafe { error_desc(ENOENT) };
        platform_lookup_allowed = true;
    }

    if unsafe { desc_is_not_found(desc) } && platform_lookup_allowed {
        unsafe { debug_lookup_platform(consumer) };
        desc = unsafe { lookup_platform(consumer, con_id, idx, &mut lookupflags) };
    }

    if unsafe { ptr_is_err(desc.cast()) } {
        unsafe { debug_no_consumer(consumer, name) };
        return desc;
    }

    let result = unsafe { gpiod_request(desc, label) };
    if result != 0 {
        if result != EBUSY || (flags & DFLAG_NONEXCLUSIVE) == 0 {
            return unsafe { error_desc(result) };
        }
        unsafe { debug_non_consumer(consumer, name) };
        return desc;
    }

    let result = unsafe { gpiod_configure_flags(desc, con_id, lookupflags, requested_flags) };
    if result < 0 {
        record(Stage::ConfigureRollback);
        unsafe { gpiod_put(desc) };
        unsafe { error_setup(consumer, name, result) };
        return unsafe { error_desc(result) };
    }

    unsafe { line_notify(desc, LINE_CHANGED_REQUESTED) };
    desc
}

/// Obtains one descriptor using a firmware node.
#[export]
unsafe extern "C" fn fwnode_gpiod_get_index(
    fwnode: *mut Fwnode,
    con_id: *const c_char,
    index: c_int,
    flags: Flags,
    label: *const c_char,
) -> *mut GpioDesc {
    record(Stage::FwnodeEntry);
    unsafe {
        gpiod_find_and_request(
            ptr::null_mut(),
            fwnode,
            con_id,
            index as u32,
            flags,
            label,
            false,
        )
    }
}

/// Obtains index zero for a GPIO function.
#[export]
unsafe extern "C" fn gpiod_get(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::GetEntry);
    unsafe { gpiod_get_index(dev, con_id, 0, flags) }
}

/// Obtains an optional GPIO and converts only `-ENOENT` to a null result.
#[export]
unsafe extern "C" fn gpiod_get_optional(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::GetOptionalEntry);
    unsafe { gpiod_get_index_optional(dev, con_id, 0, flags) }
}

/// Obtains a descriptor with its initial configuration flags.
#[export]
unsafe extern "C" fn gpiod_get_index(
    dev: *mut Device,
    con_id: *const c_char,
    index: c_uint,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::GetIndexEntry);
    let fwnode = if dev.is_null() {
        ptr::null_mut()
    } else {
        unsafe { dev_fwnode(dev) }
    };
    let devname = if dev.is_null() {
        c"?".as_char_ptr()
    } else {
        unsafe { dev_name(dev) }
    };
    let label = if con_id.is_null() { devname } else { con_id };

    unsafe { gpiod_find_and_request(dev, fwnode, con_id, index, flags, label, true) }
}

/// Obtains an optional multi-index descriptor.
#[export]
unsafe extern "C" fn gpiod_get_index_optional(
    dev: *mut Device,
    con_id: *const c_char,
    index: c_uint,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::GetIndexOptionalEntry);
    let desc = unsafe { gpiod_get_index(dev, con_id, index, flags) };
    if unsafe { desc_is_not_found(desc) } {
        ptr::null_mut()
    } else {
        desc
    }
}

/// Obtains all descriptors for a GPIO function.
#[export]
unsafe extern "C" fn gpiod_get_array(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDescs {
    record(Stage::GetArrayEntry);
    let count = unsafe { count_descriptors(dev, con_id) };
    if count < 0 {
        return unsafe { error_descs(count) };
    }

    let count = count as c_uint;
    let Some(base_size) = (unsafe { descs_size(count) }) else {
        return unsafe { error_descs(ENOMEM) };
    };
    let allocation = if gate(Failure::ArrayAlloc) {
        ptr::null_mut()
    } else {
        unsafe { allocate(base_size) }
    };
    if allocation.is_null() {
        return unsafe { error_descs(ENOMEM) };
    }

    let mut descs = allocation.cast::<GpioDescs>();
    let mut array_info: *mut GpioArray = ptr::null_mut();
    let mut index: c_uint = 0;

    while index < count {
        unsafe { (*descs).ndescs = index };
        let desc = unsafe { gpiod_get_index(dev, con_id, index, flags) };
        if unsafe { ptr_is_err(desc.cast()) } {
            record(Stage::ArrayRollback);
            unsafe { gpiod_put_array(descs) };
            return desc.cast();
        }
        unsafe { desc_slots(descs).add(index as usize).write(desc) };
        let gdev = unsafe { desc_gpio_device(desc) };

        if index == 0 && unsafe { desc_hwgpio(desc) } == 0 {
            let maximum = if unsafe { (*gdev).ngpio } > count as u16 {
                u32::from(unsafe { (*gdev).ngpio })
            } else {
                count
            };
            let bitmap_size = unsafe { bits_to_longs(maximum) };
            let Some(extra) = (unsafe { array_storage_size(bitmap_size) }) else {
                unsafe { (*descs).ndescs = index + 1 };
                record(Stage::ArrayRollback);
                unsafe { gpiod_put_array(descs) };
                return unsafe { error_descs(ENOMEM) };
            };
            let Some(new_size) = base_size.checked_add(extra) else {
                unsafe { (*descs).ndescs = index + 1 };
                record(Stage::ArrayRollback);
                unsafe { gpiod_put_array(descs) };
                return unsafe { error_descs(ENOMEM) };
            };
            let replacement = if gate(Failure::ArrayGrow) {
                ptr::null_mut()
            } else {
                unsafe { reallocate_zero(descs.cast(), new_size) }
            };
            if replacement.is_null() {
                unsafe { (*descs).ndescs = index + 1 };
                record(Stage::ArrayRollback);
                unsafe { gpiod_put_array(descs) };
                return unsafe { error_descs(ENOMEM) };
            }
            record(Stage::ArrayRealloc);
            descs = replacement.cast::<GpioDescs>();
            array_info = unsafe { descs.cast::<u8>().add(base_size).cast::<GpioArray>() };

            let invert = unsafe { ptr::addr_of_mut!((*array_info).invert_mask).cast::<c_ulong>() };
            unsafe {
                (*array_info).get_mask = invert.add(bitmap_size as usize);
                (*array_info).set_mask = (*array_info).get_mask.add(bitmap_size as usize);
                (*array_info).desc = desc_slots(descs);
                (*array_info).size = count;
                (*array_info).gdev = gdev;
                bitmap_set(
                    (*array_info).get_mask,
                    index as c_ulong,
                    (count - index) as c_ulong,
                );
                bitmap_set(
                    (*array_info).set_mask,
                    index as c_ulong,
                    (count - index) as c_ulong,
                );
                (*descs).info = array_info;
            }
        }

        if !array_info.is_null() {
            let gdev_for_fast_path = unsafe { (*array_info).gdev };
            if gdev_for_fast_path != gdev {
                unsafe {
                    bit_clear((*array_info).get_mask, index as c_ulong);
                    bit_clear((*array_info).set_mask, index as c_ulong);
                }
            } else if unsafe { desc_hwgpio(desc) } != index as c_int {
                if unsafe { bitmap_full((*array_info).get_mask, index as c_ulong) } {
                    array_info = ptr::null_mut();
                } else {
                    unsafe {
                        bit_clear((*array_info).get_mask, index as c_ulong);
                        bit_clear((*array_info).set_mask, index as c_ulong);
                    }
                }
            } else {
                let dflags = unsafe { flags_read(desc) };
                if (dflags & (1 << BIT_OPEN_DRAIN)) != 0 || (dflags & (1 << BIT_OPEN_SOURCE)) != 0 {
                    unsafe { bit_clear((*array_info).set_mask, index as c_ulong) };
                }
                if unsafe { desc_is_active_low(desc) } {
                    let invert =
                        unsafe { ptr::addr_of_mut!((*array_info).invert_mask).cast::<c_ulong>() };
                    unsafe { bit_set(invert, index as c_ulong) };
                }
            }
        }

        index += 1;
    }
    unsafe { (*descs).ndescs = count };
    if !array_info.is_null() {
        unsafe { debug_array(dev, array_info) };
    }
    descs
}

/// Obtains an optional array and maps `-ENOENT` to null.
#[export]
unsafe extern "C" fn gpiod_get_array_optional(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDescs {
    record(Stage::GetArrayOptionalEntry);
    let descs = unsafe { gpiod_get_array(dev, con_id, flags) };
    if unsafe { descs_is_not_found(descs) } {
        ptr::null_mut()
    } else {
        descs
    }
}

/// Releases one descriptor.
#[export]
unsafe extern "C" fn gpiod_put(desc: *mut GpioDesc) {
    record(Stage::PutEntry);
    unsafe { gpiod_free(desc) };
}

/// Releases every acquired array member and the array allocation.
#[export]
unsafe extern "C" fn gpiod_put_array(descs: *mut GpioDescs) {
    record(Stage::PutArrayEntry);
    let mut index = 0;
    let count = unsafe { (*descs).ndescs };
    while index < count {
        let desc = unsafe { *desc_slots(descs).add(index as usize) };
        unsafe { gpiod_put(desc) };
        index += 1;
    }
    unsafe { free(descs.cast()) };
}

/// Acquires a descriptor owned by its provider.
#[export]
unsafe extern "C" fn gpiochip_request_own_desc(
    gc: *mut GpioChip,
    hwnum: c_uint,
    label: *const c_char,
    lflags: LookupFlags,
    dflags: Flags,
) -> *mut GpioDesc {
    record(Stage::OwnGetEntry);
    let desc = unsafe { chip_get_desc(gc, hwnum) };
    let name = if label.is_null() {
        default_name()
    } else {
        label
    };
    if unsafe { ptr_is_err(desc.cast()) } {
        unsafe { error_own_desc_get(gc, name) };
        return desc;
    }

    let result = unsafe { gpiod_request_commit(desc, label) };
    if result < 0 {
        return unsafe { error_desc(result) };
    }

    let result = unsafe { gpiod_configure_flags(desc, label, lflags as c_ulong, dflags) };
    if result != 0 {
        unsafe { gpiod_free_commit(desc) };
        unsafe { error_own_desc_setup(gc, name) };
        return unsafe { error_desc(result) };
    }

    unsafe { line_notify(desc, LINE_CHANGED_REQUESTED) };
    desc
}

/// Releases a descriptor acquired with provider ownership.
#[export]
unsafe extern "C" fn gpiochip_free_own_desc(desc: *mut GpioDesc) {
    record(Stage::OwnFreeEntry);
    if !desc.is_null() {
        unsafe { gpiod_free_commit(desc) };
    }
}

/// Looks up and acquires a descriptor.
#[export]
unsafe extern "C" fn gpiod_find_and_request(
    consumer: *mut Device,
    fwnode: *mut Fwnode,
    con_id: *const c_char,
    idx: c_uint,
    flags: Flags,
    label: *const c_char,
    platform_lookup_allowed: bool,
) -> *mut GpioDesc {
    record(Stage::FindEntry);
    let srcu = unsafe { devices_srcu_lock() };
    let desc = unsafe {
        find_and_request_locked(
            consumer,
            fwnode,
            con_id,
            idx,
            flags,
            label,
            platform_lookup_allowed,
        )
    };
    unsafe { devices_srcu_unlock(srcu) };
    desc
}

/// Acquires and publishes the requested state of one descriptor slot.
#[export]
unsafe extern "C" fn gpiod_request_commit(desc: *mut GpioDesc, label: *const c_char) -> c_int {
    record(Stage::RequestCommitEntry);
    let gdev = unsafe { (*desc).gdev };
    let srcu = unsafe { device_srcu_lock(gdev) };
    let gc = unsafe { device_chip(gdev) };
    if gc.is_null() {
        unsafe { device_srcu_unlock(gdev, srcu) };
        return ENODEV;
    }

    if unsafe { flags_test_and_set(desc, BIT_REQUESTED) } {
        unsafe { device_srcu_unlock(gdev, srcu) };
        return EBUSY;
    }

    let offset = unsafe { desc_hwgpio(desc) } as c_uint;
    if !unsafe { chip_line_is_valid(gc, offset) } {
        unsafe { flags_clear(desc, BIT_REQUESTED) };
        unsafe { device_srcu_unlock(gdev, srcu) };
        return EINVAL;
    }

    if unsafe { chip_has_request(gc) } {
        record(Stage::ProviderRequest);
        let mut result = unsafe { chip_request(gc, offset) };
        if result > 0 {
            result = EBADE;
        }
        if result != 0 {
            unsafe { flags_clear(desc, BIT_REQUESTED) };
            unsafe { device_srcu_unlock(gdev, srcu) };
            return result;
        }
    }

    if unsafe { chip_has_get_direction(gc) } {
        let _ = unsafe { desc_get_direction(desc) };
    }

    let result = unsafe { set_label(desc, label_or_question(label)) };
    if result != 0 {
        record(Stage::RequestRollback);
        if unsafe { chip_has_free(gc) } {
            record(Stage::ProviderFree);
            unsafe { chip_free(gc, offset) };
        }
        unsafe { flags_clear(desc, BIT_REQUESTED) };
    }
    unsafe { device_srcu_unlock(gdev, srcu) };
    result
}

/// Acquires a descriptor and its provider and device references.
#[export]
unsafe extern "C" fn gpiod_request(desc: *mut GpioDesc, label: *const c_char) -> c_int {
    record(Stage::RequestEntry);
    let valid = unsafe { validate_desc(desc, c"gpiod_request".as_char_ptr()) };
    if valid <= 0 {
        return valid;
    }

    let gdev = unsafe { (*desc).gdev };
    let mut result = EPROBE_DEFER;
    if !gate(Failure::ModuleGet) && unsafe { try_module_get(gdev) } {
        result = unsafe { gpiod_request_commit(desc, label) };
        if result != 0 {
            unsafe { module_put(gdev) };
        } else {
            unsafe { gpio_device_get(gdev) };
        }
    }

    if result != 0 {
        unsafe { debug_request_status(desc, result) };
    }
    result
}

/// Clears the provider-visible ownership and configuration of one descriptor.
#[export]
unsafe extern "C" fn gpiod_free_commit(desc: *mut GpioDesc) {
    record(Stage::FreeCommitEntry);
    unsafe { might_sleep() };
    let gdev = unsafe { (*desc).gdev };
    let srcu = unsafe { device_srcu_lock(gdev) };
    let gc = unsafe { device_chip(gdev) };
    let mut flags = unsafe { flags_read(desc) };

    if !gc.is_null() && (flags & (1 << BIT_REQUESTED)) != 0 {
        if unsafe { chip_has_free(gc) } {
            record(Stage::ProviderFree);
            unsafe { chip_free(gc, desc_hwgpio(desc) as c_uint) };
        }

        for bit in [
            BIT_ACTIVE_LOW,
            BIT_REQUESTED,
            BIT_OPEN_DRAIN,
            BIT_OPEN_SOURCE,
            BIT_PULL_UP,
            BIT_PULL_DOWN,
            BIT_BIAS_DISABLE,
            BIT_EDGE_RISING,
            BIT_EDGE_FALLING,
            BIT_IS_HOGGED,
        ] {
            flags &= !(1 << bit);
        }
        unsafe { hog_clear(desc) };
        let _ = unsafe { set_label(desc, ptr::null()) };
        unsafe {
            flags_write(desc, flags);
            debounce_clear(desc);
            line_notify(desc, LINE_CHANGED_RELEASED);
        }
    }

    unsafe { device_srcu_unlock(gdev, srcu) };
}

/// Releases one acquired descriptor and its two retained references.
#[export]
unsafe extern "C" fn gpiod_free(desc: *mut GpioDesc) {
    record(Stage::FreeEntry);
    let valid = unsafe { validate_desc(desc, c"gpiod_free".as_char_ptr()) };
    if valid <= 0 {
        return;
    }

    unsafe { gpiod_free_commit(desc) };
    let gdev = unsafe { (*desc).gdev };
    unsafe {
        module_put(gdev);
        gpio_device_put(gdev);
    }
}

/// Applies lookup and consumer configuration flags to an acquired descriptor.
#[export]
unsafe extern "C" fn gpiod_configure_flags(
    desc: *mut GpioDesc,
    con_id: *const c_char,
    lflags: c_ulong,
    dflags: Flags,
) -> c_int {
    record(Stage::ConfigureEntry);
    let name = if con_id.is_null() {
        default_name()
    } else {
        con_id
    };

    if (lflags & LOOKUP_ACTIVE_LOW) != 0 {
        unsafe { flags_set(desc, BIT_ACTIVE_LOW) };
    }
    if (lflags & LOOKUP_OPEN_DRAIN) != 0 {
        unsafe { flags_set(desc, BIT_OPEN_DRAIN) };
    } else if (dflags & DFLAG_OPEN_DRAIN) != 0 {
        unsafe {
            flags_set(desc, BIT_OPEN_DRAIN);
            warn_enforced_open_drain(desc);
        }
    }
    if (lflags & LOOKUP_OPEN_SOURCE) != 0 {
        unsafe { flags_set(desc, BIT_OPEN_SOURCE) };
    }

    if ((lflags & LOOKUP_PULL_UP) != 0 && (lflags & LOOKUP_PULL_DOWN) != 0)
        || ((lflags & LOOKUP_PULL_UP) != 0 && (lflags & LOOKUP_PULL_DISABLE) != 0)
        || ((lflags & LOOKUP_PULL_DOWN) != 0 && (lflags & LOOKUP_PULL_DISABLE) != 0)
    {
        unsafe { error_multiple_pull(desc) };
        return EINVAL;
    }

    if (lflags & LOOKUP_PULL_UP) != 0 {
        unsafe { flags_set(desc, BIT_PULL_UP) };
    } else if (lflags & LOOKUP_PULL_DOWN) != 0 {
        unsafe { flags_set(desc, BIT_PULL_DOWN) };
    } else if (lflags & LOOKUP_PULL_DISABLE) != 0 {
        unsafe { flags_set(desc, BIT_BIAS_DISABLE) };
    }

    let result = unsafe { desc_set_transitory(desc, (lflags & LOOKUP_TRANSITORY) != 0) };
    if result < 0 {
        return result;
    }

    if (dflags & DFLAG_DIR_SET) == 0 {
        unsafe { debug_no_flags(desc, name) };
        return 0;
    }

    if (dflags & DFLAG_DIR_OUT) != 0 {
        unsafe { desc_direction_output_nonotify(desc, c_int::from((dflags & DFLAG_DIR_VAL) != 0)) }
    } else {
        unsafe { desc_direction_input_nonotify(desc) }
    }
}

/// Marks and acquires a hogged descriptor through provider ownership.
#[export]
unsafe extern "C" fn gpiod_hog(
    desc: *mut GpioDesc,
    name: *const c_char,
    lflags: c_ulong,
    dflags: Flags,
) -> c_int {
    record(Stage::HogEntry);
    let gdev = unsafe { (*desc).gdev };
    let srcu = unsafe { device_srcu_lock(gdev) };
    let gc = unsafe { device_chip(gdev) };
    if gc.is_null() {
        unsafe { device_srcu_unlock(gdev, srcu) };
        return ENODEV;
    }

    if unsafe { flags_test_and_set(desc, BIT_IS_HOGGED) } {
        unsafe { device_srcu_unlock(gdev, srcu) };
        return 0;
    }

    let hwnum = unsafe { desc_hwgpio(desc) } as c_uint;
    let local =
        unsafe { gpiochip_request_own_desc(gc, hwnum, name, lflags as LookupFlags, dflags) };
    if unsafe { ptr_is_err(local.cast()) } {
        unsafe { flags_clear(desc, BIT_IS_HOGGED) };
        let result = unsafe { ptr_err(local.cast()) };
        unsafe { error_hog(desc, name, hwnum, result) };
        unsafe { device_srcu_unlock(gdev, srcu) };
        return result;
    }

    unsafe { debug_hogged(desc, name, dflags) };
    unsafe { device_srcu_unlock(gdev, srcu) };
    0
}

/// Resource-managed acquisition of index zero.
#[export]
unsafe extern "C" fn devm_gpiod_get(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::DevmGetEntry);
    unsafe { devm_gpiod_get_index(dev, con_id, 0, flags) }
}

/// Resource-managed optional acquisition of index zero.
#[export]
unsafe extern "C" fn devm_gpiod_get_optional(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::DevmGetOptionalEntry);
    unsafe { devm_gpiod_get_index_optional(dev, con_id, 0, flags) }
}

/// Resource-managed acquisition of one indexed descriptor.
#[export]
unsafe extern "C" fn devm_gpiod_get_index(
    dev: *mut Device,
    con_id: *const c_char,
    idx: c_uint,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::DevmGetIndexEntry);
    let desc = unsafe { gpiod_get_index(dev, con_id, idx, flags) };
    if unsafe { ptr_is_err(desc.cast()) } {
        return desc;
    }

    if (flags & DFLAG_NONEXCLUSIVE) != 0 && unsafe { devm_is_single_added(dev, desc) } {
        return desc;
    }

    let result = if gate(Failure::DevmAdd) {
        ENOMEM
    } else {
        unsafe { devm_add_single(dev, desc) }
    };
    if result != 0 {
        record(Stage::DevmAdd);
        unsafe { gpiod_put(desc) };
        return unsafe { error_desc(result) };
    }
    record(Stage::DevmAdd);
    desc
}

/// Resource-managed firmware-node acquisition.
#[export]
unsafe extern "C" fn devm_fwnode_gpiod_get_index(
    dev: *mut Device,
    fwnode: *mut Fwnode,
    con_id: *const c_char,
    index: c_int,
    flags: Flags,
    label: *const c_char,
) -> *mut GpioDesc {
    record(Stage::DevmFwnodeEntry);
    let desc = unsafe {
        gpiod_find_and_request(dev, fwnode, con_id, index as c_uint, flags, label, false)
    };
    if unsafe { ptr_is_err(desc.cast()) } {
        return desc;
    }

    let result = if gate(Failure::DevmAdd) {
        ENOMEM
    } else {
        unsafe { devm_add_single(dev, desc) }
    };
    if result != 0 {
        record(Stage::DevmAdd);
        unsafe { gpiod_put(desc) };
        return unsafe { error_desc(result) };
    }
    record(Stage::DevmAdd);
    desc
}

/// Resource-managed optional indexed acquisition.
#[export]
unsafe extern "C" fn devm_gpiod_get_index_optional(
    dev: *mut Device,
    con_id: *const c_char,
    index: c_uint,
    flags: Flags,
) -> *mut GpioDesc {
    record(Stage::DevmGetIndexOptionalEntry);
    let desc = unsafe { devm_gpiod_get_index(dev, con_id, index, flags) };
    if unsafe { desc_is_not_found(desc) } {
        ptr::null_mut()
    } else {
        desc
    }
}

/// Resource-managed acquisition of a complete descriptor array.
#[export]
unsafe extern "C" fn devm_gpiod_get_array(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDescs {
    record(Stage::DevmGetArrayEntry);
    let descs = unsafe { gpiod_get_array(dev, con_id, flags) };
    if unsafe { ptr_is_err(descs.cast()) } {
        return descs;
    }

    let result = if gate(Failure::DevmAdd) {
        ENOMEM
    } else {
        unsafe { devm_add_array(dev, descs) }
    };
    if result != 0 {
        record(Stage::DevmAdd);
        unsafe { gpiod_put_array(descs) };
        return unsafe { error_descs(result) };
    }
    record(Stage::DevmAdd);
    descs
}

/// Resource-managed optional array acquisition.
#[export]
unsafe extern "C" fn devm_gpiod_get_array_optional(
    dev: *mut Device,
    con_id: *const c_char,
    flags: Flags,
) -> *mut GpioDescs {
    record(Stage::DevmGetArrayOptionalEntry);
    let descs = unsafe { devm_gpiod_get_array(dev, con_id, flags) };
    if unsafe { descs_is_not_found(descs) } {
        ptr::null_mut()
    } else {
        descs
    }
}

/// Releases one previously registered managed action.
#[export]
unsafe extern "C" fn devm_gpiod_put(dev: *mut Device, desc: *mut GpioDesc) {
    record(Stage::DevmPutEntry);
    record(Stage::DevmRelease);
    unsafe { devm_release_single(dev, desc) };
}

/// Removes resource management from a descriptor without releasing it.
#[export]
unsafe extern "C" fn devm_gpiod_unhinge(dev: *mut Device, desc: *mut GpioDesc) {
    record(Stage::DevmUnhingeEntry);
    if unsafe { ptr_is_err_or_null(desc.cast()) } {
        return;
    }

    let result = unsafe { devm_remove_single(dev, desc) };
    if result == ENOENT {
        return;
    }
    let _ = unsafe { warn_on(result != 0) };
}

/// Releases one previously registered managed array action.
#[export]
unsafe extern "C" fn devm_gpiod_put_array(dev: *mut Device, descs: *mut GpioDescs) {
    record(Stage::DevmPutArrayEntry);
    record(Stage::DevmRelease);
    unsafe { devm_release_array(dev, descs) };
}

#[cfg(CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST)]
mod tests {
    use super::*;

    /// Resets native GPIO descriptor test observations.
    #[export]
    unsafe extern "C" fn rust_gpio_descriptor_test_reset() {
        for value in &STAGE_COUNTS {
            value.store(0, Ordering::Relaxed);
        }
        FAILURE_COUNT.store(0, Ordering::Relaxed);
        NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    }

    /// Reads one native GPIO descriptor lifecycle stage count.
    #[export]
    unsafe extern "C" fn rust_gpio_descriptor_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |value| value.load(Ordering::Relaxed))
    }

    /// Reads the number of consumed injected failures.
    #[export]
    unsafe extern "C" fn rust_gpio_descriptor_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Relaxed)
    }

    /// Arms one native GPIO descriptor failure stage.
    #[export]
    unsafe extern "C" fn rust_gpio_descriptor_test_fail_next(failure: c_uint) {
        NEXT_FAILURE.store(failure, Ordering::Relaxed);
    }
}
