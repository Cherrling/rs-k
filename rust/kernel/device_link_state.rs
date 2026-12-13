// SPDX-License-Identifier: GPL-2.0-only

//! Native device-link state and lifetime.
//!
//! Rust owns link admission, duplicate-link promotion, driver-presence
//! transitions, synchronized-state deferral, unbind ordering, and final
//! purge. C retains device and link layouts, list and kref primitives,
//! SRCU and mutex operations, runtime-PM calls, device registration,
//! firmware-link traversal, sysfs, logging, and the complete fallback.

// This is a narrow C FFI boundary over validated device-link layouts.
#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::ref_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use core::ffi::c_int;
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type Link = bindings::device_link;
type SyncList = bindings::rust_device_link_sync;

const FLAG_STATELESS: u32 = 1 << 0;
const FLAG_AUTOREMOVE_CONSUMER: u32 = 1 << 1;
const FLAG_PM_RUNTIME: u32 = 1 << 2;
const FLAG_RPM_ACTIVE: u32 = 1 << 3;
const FLAG_AUTOREMOVE_SUPPLIER: u32 = 1 << 4;
const FLAG_AUTOPROBE_CONSUMER: u32 = 1 << 5;
const FLAG_MANAGED: u32 = 1 << 6;
const FLAG_SYNC_STATE_ONLY: u32 = 1 << 7;
const FLAG_INFERRED: u32 = 1 << 8;
const FLAG_CYCLE: u32 = 1 << 9;

const MANAGED_LINK_FLAGS: u32 = FLAG_AUTOREMOVE_CONSUMER
    | FLAG_AUTOREMOVE_SUPPLIER
    | FLAG_AUTOPROBE_CONSUMER
    | FLAG_SYNC_STATE_ONLY
    | FLAG_INFERRED
    | FLAG_CYCLE;
const ADD_VALID_FLAGS: u32 =
    MANAGED_LINK_FLAGS | FLAG_STATELESS | FLAG_PM_RUNTIME | FLAG_RPM_ACTIVE;
const MARKER_FLAGS: u32 = FLAG_INFERRED | FLAG_CYCLE | FLAG_MANAGED;

const STATE_NONE: c_int = -1;
const STATE_DORMANT: c_int = 0;
const STATE_AVAILABLE: c_int = 1;
const STATE_CONSUMER_PROBE: c_int = 2;
const STATE_ACTIVE: c_int = 3;
const STATE_SUPPLIER_UNBIND: c_int = 4;

const DEV_NO_DRIVER: c_int = 0;
const DEV_PROBING: c_int = 1;
const DEV_DRIVER_BOUND: c_int = 2;
const DEV_UNBINDING: c_int = 3;

const EPROBE_DEFER: c_int = bindings::EPROBE_DEFER as c_int;
const EAGAIN: c_int = bindings::EAGAIN as c_int;

static DEFER_SYNC_STATE_COUNT: AtomicU32 = AtomicU32::new(1);

#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 8;
#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[repr(u32)]
enum Stage {
    Add = 0,
    CheckSuppliers = 1,
    Bound = 2,
    NoDriver = 3,
    Cleanup = 4,
    Busy = 5,
    Purge = 6,
    #[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
    Concurrent = 7,
}

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

struct WriteLock;

impl WriteLock {
    fn new() -> Self {
        // SAFETY: The helper acquires the driver-core device-link mutex.
        unsafe { bindings::rust_helper_device_link_write_lock() };
        Self
    }
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        // SAFETY: This guard owns one successful write-lock acquisition.
        unsafe { bindings::rust_helper_device_link_write_unlock() };
    }
}

struct PmLock;

impl PmLock {
    fn new() -> Self {
        // SAFETY: The helper acquires the driver-core PM mutex.
        unsafe { bindings::rust_helper_device_link_pm_lock() };
        Self
    }
}

impl Drop for PmLock {
    fn drop(&mut self) {
        // SAFETY: This guard owns one successful PM-lock acquisition.
        unsafe { bindings::rust_helper_device_link_pm_unlock() };
    }
}

fn flags_valid(flags: u32) -> bool {
    if flags & !ADD_VALID_FLAGS != 0 {
        return false;
    }
    if flags & FLAG_STATELESS != 0 && flags & MANAGED_LINK_FLAGS != 0 {
        return false;
    }
    !(flags & FLAG_AUTOPROBE_CONSUMER != 0
        && flags & (FLAG_AUTOREMOVE_CONSUMER | FLAG_AUTOREMOVE_SUPPLIER) != 0)
}

fn sync_state_only(flags: u32) -> bool {
    flags & !MARKER_FLAGS == FLAG_SYNC_STATE_ONLY
}

fn initial_state(consumer_status: c_int, supplier_status: c_int) -> c_int {
    match supplier_status {
        DEV_PROBING => {
            if consumer_status == DEV_PROBING {
                STATE_CONSUMER_PROBE
            } else {
                STATE_DORMANT
            }
        }
        DEV_DRIVER_BOUND => match consumer_status {
            DEV_PROBING => STATE_CONSUMER_PROBE,
            DEV_DRIVER_BOUND => STATE_ACTIVE,
            _ => STATE_AVAILABLE,
        },
        DEV_UNBINDING => STATE_SUPPLIER_UNBIND,
        _ => STATE_DORMANT,
    }
}

/// Returns whether the flags describe a synchronized-state-only link.
#[no_mangle]
extern "C" fn device_link_flag_is_sync_state_only(flags: u32) -> bool {
    sync_state_only(flags)
}

/// Returns whether synchronized-state callbacks are currently deferred.
#[no_mangle]
extern "C" fn rust_device_link_sync_state_deferred() -> bool {
    DEFER_SYNC_STATE_COUNT.load(Ordering::Acquire) != 0
}

fn queue_or_defer(dev: *mut Device, list: *mut SyncList) {
    if rust_device_link_sync_state_deferred() {
        // SAFETY: The write lock is held and `dev` is live.
        unsafe {
            if bindings::rust_helper_device_link_defer_empty(dev)
                && bindings::rust_helper_device_link_has_sync_state(dev)
            {
                bindings::rust_helper_device_link_add_deferred(dev);
            }
        }
        return;
    }

    // SAFETY: The caller holds the write lock and supplies a live device.
    unsafe { try_queue_sync(dev, list) };
}

unsafe fn try_queue_sync(dev: *mut Device, list: *mut SyncList) {
    // SAFETY: The caller supplies a live device and holds the write lock.
    if !unsafe { bindings::rust_helper_device_link_has_sync_state(dev) }
        || unsafe { bindings::rust_helper_device_link_state_synced(dev) }
    {
        return;
    }

    let mut link = unsafe { bindings::rust_helper_device_link_first_consumer(dev) };
    while !link.is_null() {
        let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
        if flags & FLAG_MANAGED != 0
            && unsafe { bindings::rust_helper_device_link_status(link) } != STATE_ACTIVE
        {
            return;
        }
        link = unsafe { bindings::rust_helper_device_link_next_consumer(link) };
    }

    unsafe { bindings::rust_helper_device_link_mark_state_synced(dev) };
    if !unsafe { bindings::rust_helper_device_link_defer_empty(dev) } {
        unsafe { bindings::rust_helper_device_link_warn(true) };
        return;
    }
    unsafe { bindings::rust_helper_device_link_queue_sync(dev, list) };
}

unsafe fn missing_suppliers(dev: *mut Device) {
    let mut link = unsafe { bindings::rust_helper_device_link_first_supplier(dev) };
    while !link.is_null() {
        if unsafe { bindings::rust_helper_device_link_status(link) } == STATE_CONSUMER_PROBE {
            let supplier = unsafe { bindings::rust_helper_device_link_supplier(link) };
            if unsafe { bindings::rust_helper_device_link_dev_status(supplier) } == DEV_DRIVER_BOUND
            {
                unsafe { bindings::rust_helper_device_link_set_status(link, STATE_AVAILABLE) };
            } else {
                let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
                unsafe {
                    bindings::rust_helper_device_link_warn(flags & FLAG_SYNC_STATE_ONLY == 0)
                };
                unsafe { bindings::rust_helper_device_link_set_status(link, STATE_DORMANT) };
            }
        }
        link = unsafe { bindings::rust_helper_device_link_next_supplier(link) };
    }
}

unsafe fn no_driver_suppliers(dev: *mut Device) {
    let mut link = unsafe { bindings::rust_helper_device_link_last_supplier(dev) };
    while !link.is_null() {
        let previous = unsafe { bindings::rust_helper_device_link_prev_supplier(link) };
        let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
        if flags & FLAG_MANAGED == 0 {
            link = previous;
            continue;
        }

        if flags & FLAG_AUTOREMOVE_CONSUMER != 0 {
            unsafe { bindings::rust_helper_device_link_drop_managed(link) };
            link = previous;
            continue;
        }

        let status = unsafe { bindings::rust_helper_device_link_status(link) };
        if status != STATE_CONSUMER_PROBE && status != STATE_ACTIVE {
            link = previous;
            continue;
        }

        let supplier = unsafe { bindings::rust_helper_device_link_supplier(link) };
        if unsafe { bindings::rust_helper_device_link_dev_status(supplier) } == DEV_DRIVER_BOUND {
            unsafe { bindings::rust_helper_device_link_set_status(link, STATE_AVAILABLE) };
        } else {
            let supplier_status = unsafe { bindings::rust_helper_device_link_dev_status(supplier) };
            unsafe {
                bindings::rust_helper_device_link_warn(
                    supplier_status != DEV_UNBINDING && flags & FLAG_SYNC_STATE_ONLY == 0,
                )
            };
            unsafe { bindings::rust_helper_device_link_set_status(link, STATE_DORMANT) };
        }
        link = previous;
    }
}

/// Creates or returns a device link between a consumer and a supplier.
///
/// # Safety
///
/// The device pointers must be valid for the duration of the call. The caller
/// must obey the runtime-PM synchronization contract of `device_link_add()`.
#[no_mangle]
unsafe extern "C" fn device_link_add(
    consumer: *mut Device,
    supplier: *mut Device,
    mut flags: u32,
) -> *mut Link {
    if consumer.is_null() || supplier.is_null() || consumer == supplier || !flags_valid(flags) {
        return core::ptr::null_mut();
    }

    record(Stage::Add);
    let mut rpm_owned = false;
    if flags & (FLAG_PM_RUNTIME | FLAG_RPM_ACTIVE) == (FLAG_PM_RUNTIME | FLAG_RPM_ACTIVE) {
        if unsafe { bindings::rust_helper_device_link_pm_get_sync(supplier) } < 0 {
            unsafe { bindings::rust_helper_device_link_pm_put_noidle(supplier) };
            return core::ptr::null_mut();
        }
        rpm_owned = true;
    }

    if flags & FLAG_STATELESS == 0 {
        flags |= FLAG_MANAGED;
    }

    if flags & FLAG_SYNC_STATE_ONLY != 0 && !sync_state_only(flags) {
        if rpm_owned {
            unsafe { bindings::rust_helper_device_link_pm_put(supplier) };
        }
        return core::ptr::null_mut();
    }

    let link;
    {
        let _write = WriteLock::new();
        let _pm = PmLock::new();

        let reject = if !unsafe { bindings::rust_helper_device_link_supplier_initialized(supplier) }
        {
            true
        } else if flags & FLAG_SYNC_STATE_ONLY == 0 {
            unsafe { bindings::rust_helper_device_link_is_dependent(consumer, supplier) }
        } else {
            let status = unsafe { bindings::rust_helper_device_link_dev_status(consumer) };
            status != DEV_NO_DRIVER && status != DEV_PROBING
        };

        if reject {
            link = core::ptr::null_mut();
        } else {
            if flags & FLAG_AUTOREMOVE_SUPPLIER != 0 {
                flags &= !FLAG_AUTOREMOVE_CONSUMER;
            }

            let current = unsafe { bindings::rust_helper_device_link_find(supplier, consumer) };
            if !current.is_null() {
                let mut current_flags = unsafe { bindings::rust_helper_device_link_flags(current) };
                if current_flags & FLAG_INFERRED != 0 && flags & FLAG_INFERRED == 0 {
                    current_flags &= !FLAG_INFERRED;
                }

                if flags & FLAG_PM_RUNTIME != 0 {
                    if current_flags & FLAG_PM_RUNTIME == 0 {
                        unsafe { bindings::rust_helper_device_link_pm_new_link(consumer) };
                        current_flags |= FLAG_PM_RUNTIME;
                    }
                    if flags & FLAG_RPM_ACTIVE != 0 {
                        unsafe { bindings::rust_helper_device_link_rpm_active_inc(current) };
                    }
                }

                let mut reorder = false;
                if flags & FLAG_STATELESS != 0 {
                    unsafe { bindings::rust_helper_device_link_kref_get(current) };
                    if current_flags & FLAG_SYNC_STATE_ONLY != 0
                        && current_flags & FLAG_STATELESS == 0
                    {
                        current_flags |= FLAG_STATELESS;
                        reorder = true;
                    } else {
                        current_flags |= FLAG_STATELESS;
                    }
                } else {
                    if flags & FLAG_AUTOREMOVE_SUPPLIER != 0 {
                        if current_flags & FLAG_AUTOREMOVE_CONSUMER != 0 {
                            current_flags &= !FLAG_AUTOREMOVE_CONSUMER;
                            current_flags |= FLAG_AUTOREMOVE_SUPPLIER;
                        }
                    } else if flags & FLAG_AUTOREMOVE_CONSUMER == 0 {
                        current_flags &= !(FLAG_AUTOREMOVE_CONSUMER | FLAG_AUTOREMOVE_SUPPLIER);
                    }

                    if current_flags & FLAG_MANAGED == 0 {
                        unsafe { bindings::rust_helper_device_link_kref_get(current) };
                        current_flags |= FLAG_MANAGED;
                        let status = initial_state(
                            unsafe { bindings::rust_helper_device_link_dev_status(consumer) },
                            unsafe { bindings::rust_helper_device_link_dev_status(supplier) },
                        );
                        unsafe { bindings::rust_helper_device_link_set_status(current, status) };
                    }

                    if current_flags & FLAG_SYNC_STATE_ONLY != 0
                        && flags & FLAG_SYNC_STATE_ONLY == 0
                    {
                        current_flags &= !FLAG_SYNC_STATE_ONLY;
                        reorder = true;
                    }
                }

                unsafe { bindings::rust_helper_device_link_set_flags(current, current_flags) };
                if reorder {
                    unsafe { bindings::rust_helper_device_link_reorder(consumer) };
                    unsafe { bindings::rust_helper_device_link_link_message(current) };
                }
                link = current;
            } else {
                let new_link =
                    unsafe { bindings::rust_helper_device_link_create(consumer, supplier, flags) };
                if !new_link.is_null() {
                    let status = if flags & FLAG_STATELESS != 0 {
                        STATE_NONE
                    } else {
                        initial_state(
                            unsafe { bindings::rust_helper_device_link_dev_status(consumer) },
                            unsafe { bindings::rust_helper_device_link_dev_status(supplier) },
                        )
                    };
                    unsafe { bindings::rust_helper_device_link_set_status(new_link, status) };

                    if status == STATE_CONSUMER_PROBE && flags & FLAG_PM_RUNTIME != 0 {
                        unsafe { bindings::rust_helper_device_link_pm_resume(supplier) };
                    }

                    unsafe { bindings::rust_helper_device_link_publish(new_link) };
                    if flags & FLAG_SYNC_STATE_ONLY != 0 {
                        unsafe { bindings::rust_helper_device_link_sync_message(new_link) };
                    } else {
                        unsafe { bindings::rust_helper_device_link_reorder(consumer) };
                        unsafe { bindings::rust_helper_device_link_link_message(new_link) };
                    }
                };
                link = new_link;
            }
        }
    }

    // Keep runtime-PM rollback outside both locks, matching the C unlock order.
    if link.is_null() && rpm_owned {
        unsafe { bindings::rust_helper_device_link_pm_put(supplier) };
    }
    link
}

/// Drops one stateless reference to a device link.
///
/// # Safety
///
/// `link` must be a valid stateless device link.
#[no_mangle]
unsafe extern "C" fn device_link_del(link: *mut Link) {
    if link.is_null() {
        return;
    }
    let _write = WriteLock::new();
    unsafe { bindings::rust_helper_device_link_drop_kref(link) };
}

/// Drops one stateless link selected by its consumer and supplier.
///
/// # Safety
///
/// `supplier` must be a live device and `consumer` must use the same opaque
/// identity that was passed to `device_link_add()`.
#[no_mangle]
unsafe extern "C" fn device_link_remove(consumer: *mut core::ffi::c_void, supplier: *mut Device) {
    if consumer == supplier.cast() {
        unsafe { bindings::rust_helper_device_link_warn(true) };
        return;
    }

    let _write = WriteLock::new();
    let mut link = unsafe { bindings::rust_helper_device_link_first_consumer(supplier) };
    while !link.is_null() {
        if unsafe { bindings::rust_helper_device_link_consumer(link) }.cast() == consumer {
            unsafe { bindings::rust_helper_device_link_drop_kref(link) };
            break;
        }
        link = unsafe { bindings::rust_helper_device_link_next_consumer(link) };
    }
}

/// Checks whether all suppliers for a device are ready for probing.
///
/// # Safety
///
/// `dev` must be a live consumer device.
#[no_mangle]
unsafe extern "C" fn device_links_check_suppliers(dev: *mut Device) -> c_int {
    record(Stage::CheckSuppliers);
    let fwnode_ret = unsafe { bindings::rust_helper_device_link_check_fwnode(dev) };
    if fwnode_ret == -EPROBE_DEFER {
        return fwnode_ret;
    }

    let mut ret = 0;
    let _write = WriteLock::new();
    let mut link = unsafe { bindings::rust_helper_device_link_first_supplier(dev) };
    while !link.is_null() {
        let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
        let status = unsafe { bindings::rust_helper_device_link_status(link) };
        if flags & FLAG_MANAGED != 0
            && status != STATE_AVAILABLE
            && flags & FLAG_SYNC_STATE_ONLY == 0
        {
            let supplier = unsafe { bindings::rust_helper_device_link_supplier(link) };
            if unsafe { bindings::rust_helper_device_link_dev_is_best_effort(dev) }
                && flags & FLAG_INFERRED != 0
                && !unsafe { bindings::rust_helper_device_link_dev_can_match(supplier) }
            {
                ret = -EAGAIN;
                link = unsafe { bindings::rust_helper_device_link_next_supplier(link) };
                continue;
            }

            unsafe { missing_suppliers(dev) };
            ret = unsafe { bindings::rust_helper_device_link_defer_message(dev, supplier) };
            break;
        }
        unsafe { bindings::rust_helper_device_link_set_status(link, STATE_CONSUMER_PROBE) };
        link = unsafe { bindings::rust_helper_device_link_next_supplier(link) };
    }
    unsafe { bindings::rust_helper_device_link_set_dev_status(dev, DEV_PROBING) };
    if ret != 0 { ret } else { fwnode_ret }
}

/// Defers supplier `sync_state()` callbacks.
#[no_mangle]
extern "C" fn device_links_supplier_sync_state_pause() {
    let _write = WriteLock::new();
    DEFER_SYNC_STATE_COUNT.fetch_add(1, Ordering::AcqRel);
}

/// Resumes supplier `sync_state()` callbacks.
#[no_mangle]
extern "C" fn device_links_supplier_sync_state_resume() {
    let mut list = core::mem::MaybeUninit::<SyncList>::uninit();
    // SAFETY: The helper initializes the opaque list storage.
    unsafe { bindings::rust_helper_device_link_sync_list_init(list.as_mut_ptr()) };

    {
        let _write = WriteLock::new();
        let count = DEFER_SYNC_STATE_COUNT.load(Ordering::Acquire);
        if count == 0 {
            unsafe { bindings::rust_helper_device_link_warn(true) };
            return;
        }
        if DEFER_SYNC_STATE_COUNT.fetch_sub(1, Ordering::AcqRel) != 1 {
            return;
        }

        let mut dev = unsafe { bindings::rust_helper_device_link_first_deferred() };
        while !dev.is_null() {
            let next = unsafe { bindings::rust_helper_device_link_next_deferred(dev) };
            unsafe {
                bindings::rust_helper_device_link_remove_deferred(dev);
                try_queue_sync(dev, list.as_mut_ptr());
            }
            dev = next;
        }
    }

    // SAFETY: The helper consumes the initialized list after lock release.
    unsafe {
        bindings::rust_helper_device_link_flush_sync(list.as_mut_ptr(), core::ptr::null_mut())
    };
}

/// Prepares a device for binding without a probe callback.
///
/// # Safety
///
/// `dev` must be a live consumer device.
#[no_mangle]
unsafe extern "C" fn device_links_force_bind(dev: *mut Device) {
    let _write = WriteLock::new();
    let mut link = unsafe { bindings::rust_helper_device_link_first_supplier(dev) };
    while !link.is_null() {
        let next = unsafe { bindings::rust_helper_device_link_next_supplier(link) };
        let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
        if flags & FLAG_MANAGED != 0 {
            if unsafe { bindings::rust_helper_device_link_status(link) } != STATE_AVAILABLE {
                unsafe { bindings::rust_helper_device_link_drop_managed(link) };
            } else {
                unsafe { bindings::rust_helper_device_link_set_status(link, STATE_CONSUMER_PROBE) };
            }
        }
        link = next;
    }
    unsafe { bindings::rust_helper_device_link_set_dev_status(dev, DEV_PROBING) };
}

/// Publishes device-link states after a successful driver probe.
///
/// # Safety
///
/// `dev` must be a live bound device.
#[no_mangle]
unsafe extern "C" fn device_links_driver_bound(dev: *mut Device) {
    record(Stage::Bound);
    let mut list = core::mem::MaybeUninit::<SyncList>::uninit();
    unsafe {
        bindings::rust_helper_device_link_bound_prepare(dev);
        bindings::rust_helper_device_link_sync_list_init(list.as_mut_ptr());
    }

    {
        let _write = WriteLock::new();
        let mut link = unsafe { bindings::rust_helper_device_link_first_consumer(dev) };
        while !link.is_null() {
            let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
            if flags & FLAG_MANAGED != 0 {
                let status = unsafe { bindings::rust_helper_device_link_status(link) };
                if status != STATE_CONSUMER_PROBE && status != STATE_ACTIVE {
                    unsafe {
                        bindings::rust_helper_device_link_warn(status != STATE_DORMANT);
                        bindings::rust_helper_device_link_set_status(link, STATE_AVAILABLE);
                    };
                    if flags & FLAG_AUTOPROBE_CONSUMER != 0 {
                        let consumer = unsafe { bindings::rust_helper_device_link_consumer(link) };
                        unsafe { bindings::rust_helper_device_link_autoprobe(consumer) };
                    }
                }
            }
            link = unsafe { bindings::rust_helper_device_link_next_consumer(link) };
        }

        queue_or_defer(dev, list.as_mut_ptr());

        link = unsafe { bindings::rust_helper_device_link_first_supplier(dev) };
        while !link.is_null() {
            let next = unsafe { bindings::rust_helper_device_link_next_supplier(link) };
            let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
            if flags & FLAG_MANAGED != 0 {
                let supplier = unsafe { bindings::rust_helper_device_link_supplier(link) };
                let status = unsafe { bindings::rust_helper_device_link_status(link) };
                if flags & FLAG_SYNC_STATE_ONLY != 0
                    || unsafe { bindings::rust_helper_device_link_dev_is_best_effort(dev) }
                        && flags & FLAG_INFERRED != 0
                        && status != STATE_CONSUMER_PROBE
                        && !unsafe { bindings::rust_helper_device_link_dev_can_match(supplier) }
                {
                    unsafe { bindings::rust_helper_device_link_drop_managed(link) };
                } else {
                    unsafe {
                        bindings::rust_helper_device_link_warn(status != STATE_CONSUMER_PROBE);
                        bindings::rust_helper_device_link_set_status(link, STATE_ACTIVE);
                    };
                }
                queue_or_defer(supplier, list.as_mut_ptr());
            }
            link = next;
        }

        unsafe { bindings::rust_helper_device_link_set_dev_status(dev, DEV_DRIVER_BOUND) };
    }

    unsafe { bindings::rust_helper_device_link_flush_sync(list.as_mut_ptr(), dev) };
}

/// Publishes device-link states after a failed driver probe.
///
/// # Safety
///
/// `dev` must be a live device with no bound driver.
#[no_mangle]
unsafe extern "C" fn device_links_no_driver(dev: *mut Device) {
    record(Stage::NoDriver);
    let _write = WriteLock::new();
    let mut link = unsafe { bindings::rust_helper_device_link_first_consumer(dev) };
    while !link.is_null() {
        let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
        let status = unsafe { bindings::rust_helper_device_link_status(link) };
        if flags & FLAG_MANAGED != 0 && (status == STATE_CONSUMER_PROBE || status == STATE_ACTIVE) {
            unsafe { bindings::rust_helper_device_link_set_status(link, STATE_DORMANT) };
        }
        link = unsafe { bindings::rust_helper_device_link_next_consumer(link) };
    }
    unsafe {
        no_driver_suppliers(dev);
        bindings::rust_helper_device_link_set_dev_status(dev, DEV_NO_DRIVER);
    }
}

/// Publishes device-link states after driver removal.
///
/// # Safety
///
/// `dev` must be a live device whose driver is being removed.
#[no_mangle]
unsafe extern "C" fn device_links_driver_cleanup(dev: *mut Device) {
    record(Stage::Cleanup);
    let _write = WriteLock::new();
    let mut link = unsafe { bindings::rust_helper_device_link_first_consumer(dev) };
    while !link.is_null() {
        let next = unsafe { bindings::rust_helper_device_link_next_consumer(link) };
        let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
        if flags & FLAG_MANAGED != 0 {
            let status = unsafe { bindings::rust_helper_device_link_status(link) };
            unsafe {
                bindings::rust_helper_device_link_warn(
                    flags & FLAG_AUTOREMOVE_CONSUMER != 0 || status != STATE_SUPPLIER_UNBIND,
                )
            };
            if status == STATE_SUPPLIER_UNBIND && flags & FLAG_AUTOREMOVE_SUPPLIER != 0 {
                unsafe { bindings::rust_helper_device_link_drop_managed(link) };
            }
            unsafe { bindings::rust_helper_device_link_set_status(link, STATE_DORMANT) };
        }
        link = next;
    }
    unsafe {
        bindings::rust_helper_device_link_remove_deferred(dev);
        no_driver_suppliers(dev);
    }
}

/// Marks a supplier busy if any managed consumer is active or probing.
///
/// # Safety
///
/// `dev` must be a live supplier device.
#[no_mangle]
unsafe extern "C" fn device_links_busy(dev: *mut Device) -> bool {
    record(Stage::Busy);
    let mut busy = false;
    let _write = WriteLock::new();
    let mut link = unsafe { bindings::rust_helper_device_link_first_consumer(dev) };
    while !link.is_null() {
        let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
        if flags & FLAG_MANAGED != 0 {
            let status = unsafe { bindings::rust_helper_device_link_status(link) };
            if status == STATE_CONSUMER_PROBE || status == STATE_ACTIVE {
                busy = true;
                break;
            }
            unsafe { bindings::rust_helper_device_link_set_status(link, STATE_SUPPLIER_UNBIND) };
        }
        link = unsafe { bindings::rust_helper_device_link_next_consumer(link) };
    }
    unsafe { bindings::rust_helper_device_link_set_dev_status(dev, DEV_UNBINDING) };
    busy
}

/// Forces consumers of a supplier to unbind before the supplier goes away.
///
/// # Safety
///
/// `dev` must be a live supplier device.
#[no_mangle]
unsafe extern "C" fn device_links_unbind_consumers(dev: *mut Device) {
    'retry: loop {
        let write = WriteLock::new();
        let mut link = unsafe { bindings::rust_helper_device_link_first_consumer(dev) };
        while !link.is_null() {
            let flags = unsafe { bindings::rust_helper_device_link_flags(link) };
            if flags & (FLAG_MANAGED | FLAG_SYNC_STATE_ONLY) == FLAG_MANAGED {
                let status = unsafe { bindings::rust_helper_device_link_status(link) };
                if status == STATE_CONSUMER_PROBE {
                    drop(write);
                    unsafe { bindings::rust_helper_device_link_wait_probe() };
                    continue 'retry;
                }

                unsafe {
                    bindings::rust_helper_device_link_set_status(link, STATE_SUPPLIER_UNBIND)
                };
                if status == STATE_ACTIVE {
                    let consumer = unsafe { bindings::rust_helper_device_link_consumer(link) };
                    unsafe { bindings::rust_helper_device_link_get_device(consumer) };
                    drop(write);
                    unsafe {
                        bindings::rust_helper_device_link_release_driver(consumer);
                        bindings::rust_helper_device_link_put_device(consumer);
                    }
                    continue 'retry;
                }
            }
            link = unsafe { bindings::rust_helper_device_link_next_consumer(link) };
        }
        return;
    }
}

/// Deletes all remaining links owned by a device.
///
/// # Safety
///
/// `dev` must be entering device deletion.
#[no_mangle]
unsafe extern "C" fn device_links_purge(dev: *mut Device) {
    record(Stage::Purge);
    if unsafe { bindings::rust_helper_device_link_is_devlink(dev) } {
        return;
    }

    let _write = WriteLock::new();
    let mut link = unsafe { bindings::rust_helper_device_link_last_supplier(dev) };
    while !link.is_null() {
        let previous = unsafe { bindings::rust_helper_device_link_prev_supplier(link) };
        unsafe {
            bindings::rust_helper_device_link_warn(
                bindings::rust_helper_device_link_status(link) == STATE_ACTIVE,
            );
            bindings::rust_helper_device_link_del_immediate(link);
        }
        link = previous;
    }

    link = unsafe { bindings::rust_helper_device_link_last_consumer(dev) };
    while !link.is_null() {
        let previous = unsafe { bindings::rust_helper_device_link_prev_consumer(link) };
        let status = unsafe { bindings::rust_helper_device_link_status(link) };
        unsafe {
            bindings::rust_helper_device_link_warn(status != STATE_DORMANT && status != STATE_NONE);
            bindings::rust_helper_device_link_del_immediate(link);
        }
        link = previous;
    }
}

#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_device_link_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_device_link_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_device_link_test_initial_state(
    consumer_status: c_int,
    supplier_status: c_int,
) -> c_int {
    initial_state(consumer_status, supplier_status)
}

#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_device_link_test_classify(flags: u32) -> c_int {
    if !flags_valid(flags)
        || flags & FLAG_SYNC_STATE_ONLY != 0 && !sync_state_only(flags | FLAG_MANAGED)
    {
        0
    } else if flags & FLAG_STATELESS != 0 {
        1
    } else if sync_state_only(flags | FLAG_MANAGED) {
        3
    } else {
        2
    }
}

#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_device_link_test_managed_flags() -> u32 {
    ADD_VALID_FLAGS
}

#[cfg(CONFIG_DEVICE_LINK_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_device_link_test_observe_concurrent() {
    record(Stage::Concurrent);
}
