// SPDX-License-Identifier: GPL-2.0-only

//! Native driver probe state.
//!
//! Rust owns the probe admission, bind sequence, callback-error
//! normalization, test-remove rebind, resource rollback, and final
//! publication state. C retains device and driver layouts, runtime-PM
//! primitives, pinctrl and DMA callbacks, sysfs operations, bus
//! notifications, locks, logging, and the complete fallback.

use crate::bindings;
use core::ffi::c_int;
#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type Driver = bindings::device_driver;

const EPROBE_DEFER: c_int = bindings::EPROBE_DEFER as c_int;
const EAGAIN: c_int = bindings::EAGAIN as c_int;
const EBUSY: c_int = bindings::EBUSY as c_int;
const EIO: c_int = bindings::EIO as c_int;
const EINVAL: c_int = bindings::EINVAL as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Admission = 0,
    Suppliers = 1,
    Resources = 2,
    Bind = 3,
    Pins = 4,
    Dma = 5,
    Sysfs = 6,
    Activation = 7,
    Probe = 8,
    Groups = 9,
    Sync = 10,
    Cleanup = 11,
    Bound = 12,
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;
#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() {
    #[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

#[repr(u32)]
enum Failure {
    PinctrlOrDma = 0,
    Sysfs = 1,
    Probe = 2,
    Groups = 3,
    SyncFile = 4,
}

fn normalize_probe_error(link_ret: c_int, probe_ret: c_int) -> c_int {
    if probe_ret == 0 {
        return 0;
    }

    if link_ret == -EAGAIN {
        -EPROBE_DEFER
    } else {
        -probe_ret
    }
}

fn cleanup_mask(failure: &Failure) -> u32 {
    match failure {
        Failure::PinctrlOrDma => 0x6,
        Failure::Sysfs => 0x1e,
        Failure::Probe => 0x3e,
        Failure::Groups | Failure::SyncFile => 0x7e,
    }
}

/// Rolls back one failed probe attempt.
///
/// # Safety
///
/// `dev` must be live and prepared for the probe cleanup operations selected
/// by `failure`. The caller must hold the device lock.
unsafe fn unwind(dev: *mut Device, failure: Failure) {
    record(Stage::Cleanup);

    if cleanup_mask(&failure) & 0x40 != 0 {
        // SAFETY: The caller supplies a live device with probe state.
        unsafe { bindings::rust_helper_driver_probe_remove(dev) };
    }
    if cleanup_mask(&failure) & 0x20 != 0 {
        // SAFETY: The caller supplies a live device with probe state.
        unsafe { bindings::rust_helper_driver_probe_sysfs_remove(dev) };
    }
    if cleanup_mask(&failure) & 0x10 != 0 {
        // SAFETY: The caller supplies a live device with probe state.
        unsafe { bindings::rust_helper_driver_probe_notify_unbound(dev) };
    }
    if cleanup_mask(&failure) & 0x08 != 0 {
        // SAFETY: The caller supplies a live device with probe state.
        unsafe { bindings::rust_helper_driver_probe_dma_cleanup(dev) };
    }
    // SAFETY: The caller supplies a live device with probe state.
    unsafe { bindings::rust_helper_driver_probe_links_no_driver(dev) };
    // SAFETY: The caller supplies a live device with probe state.
    unsafe { bindings::rust_helper_driver_probe_unbind_cleanup(dev) };
}

/// Directly binds one matched device and driver.
///
/// # Safety
///
/// `dev` and `drv` must be live. The caller must hold the device lock and
/// must have completed the readiness checks required by the driver core.
#[no_mangle]
unsafe extern "C" fn really_probe(dev: *mut Device, drv: *const Driver) -> c_int {
    if dev.is_null() || drv.is_null() {
        return -EINVAL;
    }

    record(Stage::Admission);
    // SAFETY: The caller supplies a live driver.
    if unsafe { bindings::rust_helper_driver_probe_defer_all() } {
        // SAFETY: The caller supplies live device and driver objects.
        unsafe { bindings::rust_driver_defer(dev, drv) };
        return -EPROBE_DEFER;
    }
    if fail_requested(Stage::Admission) {
        failure();
        return -EPROBE_DEFER;
    }

    record(Stage::Suppliers);
    // SAFETY: The caller supplies a live device.
    let link_ret = unsafe { bindings::rust_helper_driver_probe_check_suppliers(dev) };
    if fail_requested(Stage::Suppliers) {
        failure();
        return -EIO;
    }
    if link_ret == -EPROBE_DEFER {
        return link_ret;
    }

    // SAFETY: The caller supplies live device and driver objects.
    unsafe { bindings::rust_helper_driver_probe_start_message(dev, drv) };
    record(Stage::Resources);
    // SAFETY: The caller supplies a live device.
    if !unsafe { bindings::rust_helper_driver_probe_devres_empty(dev) } {
        // SAFETY: The caller supplies a live device.
        unsafe { bindings::rust_helper_driver_probe_devres_message(dev) };
        return -EBUSY;
    }

    // SAFETY: The caller supplies a live driver.
    let mut test_remove = unsafe { bindings::rust_helper_driver_probe_test_remove(dev, drv) };

    loop {
        record(Stage::Bind);
        // SAFETY: The caller supplies live device and driver objects.
        unsafe { bindings::rust_helper_driver_probe_set_driver(dev, drv) };

        record(Stage::Pins);
        // SAFETY: The caller supplies a live device.
        let mut ret = unsafe { bindings::rust_helper_driver_probe_bind_pins(dev) };
        if fail_requested(Stage::Pins) {
            failure();
            ret = -EIO;
        }
        if ret != 0 {
            // SAFETY: The caller supplies a live device with prepared cleanup.
            unsafe { unwind(dev, Failure::PinctrlOrDma) };
            return ret;
        }

        record(Stage::Dma);
        // SAFETY: The caller supplies a live device.
        ret = unsafe { bindings::rust_helper_driver_probe_dma_configure(dev) };
        if fail_requested(Stage::Dma) {
            failure();
            ret = -EIO;
        }
        if ret != 0 {
            // SAFETY: The caller supplies a live device with prepared cleanup.
            unsafe { unwind(dev, Failure::PinctrlOrDma) };
            return ret;
        }

        record(Stage::Sysfs);
        // SAFETY: The caller supplies a live device.
        ret = unsafe { bindings::rust_helper_driver_probe_sysfs_add(dev) };
        if fail_requested(Stage::Sysfs) {
            failure();
            ret = -EIO;
        }
        if ret != 0 {
            // SAFETY: The caller supplies a live device with prepared cleanup.
            unsafe { unwind(dev, Failure::Sysfs) };
            return ret;
        }

        record(Stage::Activation);
        // SAFETY: The caller supplies a live device.
        ret = unsafe { bindings::rust_helper_driver_probe_pm_activate(dev) };
        if fail_requested(Stage::Activation) {
            failure();
            ret = -EIO;
        }
        if ret != 0 {
            // SAFETY: The caller supplies a live device with prepared cleanup.
            unsafe { unwind(dev, Failure::Probe) };
            return ret;
        }

        record(Stage::Probe);
        // SAFETY: The caller supplies live device and driver objects.
        let probe_ret = unsafe { bindings::rust_helper_driver_probe_call(dev, drv) };
        if fail_requested(Stage::Probe) {
            failure();
            ret = normalize_probe_error(link_ret, -EIO);
        } else {
            ret = normalize_probe_error(link_ret, probe_ret);
        }
        if ret != 0 {
            // SAFETY: The caller supplies a live device with prepared cleanup.
            unsafe { unwind(dev, Failure::Probe) };
            return ret;
        }

        record(Stage::Groups);
        // SAFETY: The caller supplies live device and driver objects.
        ret = unsafe { bindings::rust_helper_driver_probe_add_groups(dev, drv) };
        if fail_requested(Stage::Groups) {
            failure();
            ret = -EIO;
        }
        if ret != 0 {
            // SAFETY: The caller supplies a live device with prepared cleanup.
            unsafe { unwind(dev, Failure::Groups) };
            return ret;
        }

        record(Stage::Sync);
        // SAFETY: The caller supplies a live device.
        if unsafe { bindings::rust_helper_driver_probe_has_sync_state(dev) } {
            // SAFETY: The caller supplies a live device.
            ret = unsafe { bindings::rust_helper_driver_probe_add_sync_file(dev) };
            if fail_requested(Stage::Sync) {
                failure();
                ret = -EIO;
            }
            if ret != 0 {
                // SAFETY: The caller supplies a live device with prepared cleanup.
                unsafe { unwind(dev, Failure::SyncFile) };
                return ret;
            }
        }

        if test_remove {
            test_remove = false;
            record(Stage::Cleanup);
            // SAFETY: The caller supplies a live device bound by this attempt.
            unsafe {
                bindings::rust_helper_driver_probe_remove(dev);
                bindings::rust_helper_driver_probe_sysfs_remove(dev);
                bindings::rust_helper_driver_probe_dma_cleanup(dev);
                bindings::rust_helper_driver_probe_unbind_cleanup(dev);
            }
            continue;
        }

        // SAFETY: The caller supplies a live device.
        unsafe { bindings::rust_helper_driver_probe_pins_done(dev) };
        // SAFETY: The caller supplies a live device.
        unsafe { bindings::rust_helper_driver_probe_pm_sync(dev) };
        // SAFETY: The caller supplies a live device.
        unsafe { bindings::rust_helper_driver_probe_bound(dev) };
        record(Stage::Bound);
        // SAFETY: The caller supplies live device and driver objects.
        unsafe { bindings::rust_helper_driver_probe_bound_message(dev, drv) };
        return 0;
    }
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_take_failure(stage: u32) -> bool {
    let stage = match stage {
        0 => Stage::Admission,
        1 => Stage::Suppliers,
        2 => Stage::Resources,
        3 => Stage::Bind,
        4 => Stage::Pins,
        5 => Stage::Dma,
        6 => Stage::Sysfs,
        7 => Stage::Activation,
        8 => Stage::Probe,
        9 => Stage::Groups,
        10 => Stage::Sync,
        11 => Stage::Cleanup,
        _ => Stage::Bound,
    };
    if fail_requested(stage) {
        failure();
        true
    } else {
        false
    }
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_normalize(link_ret: c_int, probe_ret: c_int) -> c_int {
    normalize_probe_error(link_ret, probe_ret)
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_unwind(failure: u32) -> u32 {
    let failure = match failure {
        0 => Failure::PinctrlOrDma,
        1 => Failure::Sysfs,
        2 => Failure::Probe,
        3 => Failure::Groups,
        _ => Failure::SyncFile,
    };
    cleanup_mask(&failure)
}

#[cfg(CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_driver_probe_test_observe_concurrent() {
    record(Stage::Admission);
    record(Stage::Probe);
    record(Stage::Bound);
}
