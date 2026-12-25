// SPDX-License-Identifier: GPL-2.0-only

//! Native driver asynchronous-probe and attachment state.
//!
//! Rust owns probe-policy selection, boot-option interpretation, synchronous
//! and asynchronous matching passes, asynchronous scheduling, completion,
//! stale-device admission, retry after scheduling failure, driver-reference
//! ownership, and completion ordering. C retains shared device and driver
//! layouts, locks, references, bus iteration, probe callbacks, runtime-PM,
//! allocator-backed storage, logging, scheduling primitives, and the complete
//! fallback.

#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_char, c_int, c_void};
use crate::str::CStrExt as _;
use core::ptr;
use macros::export;

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type AsyncCookie = u64;
type Device = bindings::device;
type DeviceDriver = bindings::device_driver;
type AsyncFunc = Option<unsafe extern "C" fn(*mut c_void, AsyncCookie)>;
type BusSubsys = bindings::subsys_private;

const EPROBE_DEFER: c_int = bindings::EPROBE_DEFER as c_int;

const PROBE_DEFAULT: c_int = bindings::probe_type_PROBE_DEFAULT_STRATEGY as c_int;
const PROBE_PREFER_ASYNC: c_int = bindings::probe_type_PROBE_PREFER_ASYNCHRONOUS as c_int;
const PROBE_FORCE_SYNC: c_int = bindings::probe_type_PROBE_FORCE_SYNCHRONOUS as c_int;

const ASYNC_NAMES_MAX_LEN: usize = bindings::DRIVER_ASYNC_PROBE_NAMES_MAX_LEN as usize;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum Stage {
    SaveOptions = 0,
    AllowsAsync = 1,
    DeviceMatchDriver = 2,
    DeviceAsyncHelper = 3,
    DeviceAttach = 4,
    DeviceAttachPublic = 5,
    DeviceInitialProbe = 6,
    DriverAsyncHelper = 7,
    DriverMatch = 8,
    DriverAttachPublic = 9,
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 10;
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 64;
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
static CAPTURE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
static TRACE: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
static SCOPE: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
struct DeviceAttachData {
    dev: *mut Device,
    check_async: bool,
    want_async: bool,
    have_async: bool,
}

fn record(_stage: Stage, _scope: usize) {
    #[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
    if CAPTURE.load(Ordering::Acquire) {
        let scope = SCOPE.load(Ordering::Acquire);
        if scope == 0 || scope == _scope {
            STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
            let index = TRACE_COUNT.fetch_add(1, Ordering::Relaxed) as usize;
            if index < TRACE_LIMIT {
                TRACE[index].store(_stage as u32, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
fn stage_failure(stage: Stage, scope: usize) -> bool {
    let selected_scope = SCOPE.load(Ordering::Acquire);
    if selected_scope != 0 && selected_scope != scope {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST))]
#[inline]
fn stage_failure(_stage: Stage, _scope: usize) -> bool {
    core::hint::black_box((_stage as u32, _scope));
    false
}

#[inline]
fn check_stage(stage: Stage, scope: usize) -> bool {
    record(stage, scope);
    stage_failure(stage, scope)
}

#[inline]
fn cmdline_requested_async_probing(async_drv: bool, async_default: bool) -> bool {
    async_default != async_drv
}

unsafe fn options_strlen(buf: *const c_char) -> usize {
    unsafe { bindings::rust_helper_driver_async_probe_strlen(buf) }
}

unsafe fn warn_options_too_long() {
    unsafe { bindings::rust_helper_driver_async_probe_warn_too_long() };
}

unsafe fn store_options(buf: *mut c_char) {
    unsafe { bindings::rust_helper_driver_async_probe_store_names(buf) };
}

unsafe fn parse_option(name: *const c_char) -> bool {
    unsafe { bindings::rust_helper_driver_async_probe_parse_option(name) }
}

unsafe fn options_default() -> bool {
    unsafe { bindings::rust_helper_driver_async_probe_default() }
}

unsafe fn set_options_default(enabled: bool) {
    unsafe { bindings::rust_helper_driver_async_probe_set_default(enabled) };
}

unsafe fn driver_probe_type(drv: *const DeviceDriver) -> c_int {
    unsafe { bindings::rust_helper_driver_async_probe_driver_probe_type(drv) }
}

unsafe fn driver_name(drv: *const DeviceDriver) -> *const c_char {
    unsafe { bindings::rust_helper_driver_async_probe_driver_name(drv) }
}

unsafe fn module_requested_async_probing(drv: *const DeviceDriver) -> bool {
    unsafe { bindings::rust_helper_driver_async_probe_module_requested(drv) }
}

unsafe fn match_driver(drv: *const DeviceDriver, dev: *mut Device) -> c_int {
    unsafe { bindings::rust_helper_driver_async_probe_match_driver(drv, dev) }
}

unsafe fn set_can_match(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_set_can_match(dev) };
}

unsafe fn log_match_defer(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_log_match_defer(dev) };
}

unsafe fn log_match_error(dev: *mut Device, ret: c_int) {
    unsafe { bindings::rust_helper_driver_async_probe_log_match_error(dev, ret) };
}

unsafe fn iterate_drivers(dev: *mut Device, data: *mut c_void) -> c_int {
    unsafe {
        bindings::rust_helper_driver_async_probe_iterate_drivers(
            dev,
            data,
            Some(__device_attach_driver),
        )
    }
}

unsafe fn iterate_devices(drv: *const DeviceDriver, data: *mut c_void) -> c_int {
    unsafe {
        bindings::rust_helper_driver_async_probe_iterate_devices(drv, data, Some(__driver_attach))
    }
}

unsafe fn probe_device(drv: *const DeviceDriver, dev: *mut Device) -> c_int {
    unsafe { bindings::rust_helper_driver_async_probe_probe_device(drv, dev) }
}

unsafe fn log_schedule_device(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_log_schedule_device(dev) };
}

unsafe fn log_async_completed(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_log_async_completed(dev) };
}

unsafe fn log_driver_async(dev: *mut Device, drv: *const DeviceDriver) {
    unsafe { bindings::rust_helper_driver_async_probe_log_driver_async(dev, drv) };
}

unsafe fn log_driver_completed(dev: *mut Device, drv: *const DeviceDriver, ret: c_int) {
    unsafe { bindings::rust_helper_driver_async_probe_log_driver_completed(dev, drv, ret) };
}

unsafe fn bus_subsys(dev: *mut Device) -> *mut BusSubsys {
    unsafe { bindings::rust_helper_driver_async_probe_bus_subsys(dev) }
}

unsafe fn subsys_autoprobe(sp: *mut BusSubsys) -> bool {
    unsafe { bindings::rust_helper_driver_async_probe_subsys_autoprobe(sp) }
}

unsafe fn subsys_put(sp: *mut BusSubsys) {
    unsafe { bindings::rust_helper_driver_async_probe_subsys_put(sp) };
}

unsafe fn device_parent(dev: *mut Device) -> *mut Device {
    unsafe { bindings::rust_helper_driver_async_probe_device_parent(dev) }
}

unsafe fn device_is_dead(dev: *mut Device) -> bool {
    unsafe { bindings::rust_helper_driver_async_probe_device_is_dead(dev) }
}

unsafe fn device_driver(dev: *mut Device) -> *mut DeviceDriver {
    unsafe { bindings::rust_helper_driver_async_probe_device_driver(dev) }
}

unsafe fn device_set_driver(dev: *mut Device, drv: *const DeviceDriver) {
    unsafe { bindings::rust_helper_driver_async_probe_device_set_driver(dev, drv) };
}

unsafe fn device_is_bound(dev: *mut Device) -> bool {
    unsafe { bindings::rust_helper_driver_async_probe_device_is_bound(dev) }
}

unsafe fn device_bind_driver(dev: *mut Device) -> c_int {
    unsafe { bindings::rust_helper_driver_async_probe_device_bind_driver(dev) }
}

unsafe fn device_get(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_device_get(dev) };
}

unsafe fn device_put(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_device_put(dev) };
}

unsafe fn device_async_driver(dev: *mut Device) -> *const DeviceDriver {
    unsafe { bindings::rust_helper_driver_async_probe_device_async_driver(dev) }
}

unsafe fn device_set_async_driver(dev: *mut Device, drv: *const DeviceDriver) {
    unsafe {
        bindings::rust_helper_driver_async_probe_device_set_async_driver(dev, drv);
    };
}

unsafe fn lock_device(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_lock_device(dev) };
}

unsafe fn unlock_device(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_unlock_device(dev) };
}

unsafe fn lock_driver_pair(dev: *mut Device, parent: *mut Device) {
    unsafe {
        bindings::rust_helper_driver_async_probe_lock_driver_pair(dev, parent);
    };
}

unsafe fn unlock_driver_pair(dev: *mut Device, parent: *mut Device) {
    unsafe {
        bindings::rust_helper_driver_async_probe_unlock_driver_pair(dev, parent);
    };
}

unsafe fn pm_runtime_get(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_pm_runtime_get(dev) };
}

unsafe fn pm_runtime_put(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_pm_runtime_put(dev) };
}

unsafe fn pm_request_idle(dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_pm_request_idle(dev) };
}

unsafe fn schedule_nocall(func: AsyncFunc, dev: *mut Device) -> bool {
    unsafe { bindings::rust_helper_driver_async_probe_schedule_nocall(func, dev) }
}

unsafe fn schedule(func: AsyncFunc, dev: *mut Device) {
    unsafe { bindings::rust_helper_driver_async_probe_schedule(func, dev) };
}

/// Parses the boot-time asynchronous-probe driver list.
///
/// # Safety
///
/// `buf` must point to a NUL-terminated string for the duration of the call.
#[export]
unsafe extern "C" fn save_async_options(buf: *mut c_char) -> c_int {
    if check_stage(Stage::SaveOptions, buf as usize) {
        return 0;
    }

    if unsafe { options_strlen(buf) } >= ASYNC_NAMES_MAX_LEN {
        unsafe { warn_options_too_long() };
    }
    unsafe { store_options(buf) };
    let async_default = unsafe { parse_option(c"*".as_char_ptr()) };
    unsafe { set_options_default(async_default) };
    1
}

/// Selects whether a driver permits asynchronous probing.
///
/// # Safety
///
/// `drv` must be a live device driver for the complete policy selection.
#[export]
unsafe extern "C" fn driver_allows_async_probing(drv: *const DeviceDriver) -> bool {
    if check_stage(Stage::AllowsAsync, drv as usize) {
        return false;
    }

    let probe_type = unsafe { driver_probe_type(drv) };
    match probe_type {
        PROBE_PREFER_ASYNC => true,
        PROBE_FORCE_SYNC => false,
        PROBE_DEFAULT => {
            let name = unsafe { driver_name(drv) };
            let async_drv = unsafe { parse_option(name) };
            let async_default = unsafe { options_default() };
            if cmdline_requested_async_probing(async_drv, async_default) {
                return true;
            }
            unsafe { module_requested_async_probing(drv) }
        }
        _ => {
            let name = unsafe { driver_name(drv) };
            let async_drv = unsafe { parse_option(name) };
            let async_default = unsafe { options_default() };
            if cmdline_requested_async_probing(async_drv, async_default) {
                return true;
            }
            unsafe { module_requested_async_probing(drv) }
        }
    }
}

/// Processes one matching driver while scanning matches for a device.
///
/// # Safety
///
/// `raw_data` must point to one live `DeviceAttachData`, and the callback
/// caller must hold the device lock.
#[export]
unsafe extern "C" fn __device_attach_driver(
    drv: *mut DeviceDriver,
    raw_data: *mut c_void,
) -> c_int {
    let data = raw_data.cast::<DeviceAttachData>();
    if check_stage(Stage::DeviceMatchDriver, data as usize) {
        return 0;
    }

    // SAFETY: Bus iteration supplied the callback object and one driver.
    let dev = unsafe { (*data).dev };
    // SAFETY: Both objects are live for the driver-core iteration.
    let ret = unsafe { match_driver(drv, dev) };
    if ret == 0 {
        return 0;
    }
    if ret == -EPROBE_DEFER {
        // SAFETY: The matching device is live under the device lock.
        unsafe { log_match_defer(dev) };
        // SAFETY: The matching device is live under the device lock.
        unsafe { set_can_match(dev) };
        // SAFETY: Deferred membership is serialized by the retained queue.
        unsafe { bindings::driver_deferred_probe_add(dev) };
        return ret;
    }
    if ret < 0 {
        // SAFETY: The matching device is live under the device lock.
        unsafe { log_match_error(dev, ret) };
        return ret;
    }

    // SAFETY: The callback owns live device and driver objects.
    let async_allowed = unsafe { driver_allows_async_probing(drv) };
    if async_allowed {
        // SAFETY: Bus iteration owns the callback state object.
        unsafe { (*data).have_async = true };
    }
    // SAFETY: Bus iteration owns the callback state object.
    if unsafe { (*data).check_async && async_allowed != (*data).want_async } {
        return 0;
    }

    // SAFETY: The retained probe primitive accepts the live pair.
    let probe_ret = unsafe { probe_device(drv, dev) };
    if probe_ret < 0 {
        return probe_ret;
    }
    if probe_ret == 0 {
        1
    } else {
        0
    }
}

/// Completes the asynchronous device-side two-pass scan.
///
/// # Safety
///
/// `dev_arg` is one device reference held by the async scheduler until this
/// callback releases it.
#[export]
unsafe extern "C" fn __device_attach_async_helper(dev_arg: *mut c_void, _cookie: AsyncCookie) {
    let dev = dev_arg.cast::<Device>();
    if check_stage(Stage::DeviceAsyncHelper, dev as usize) {
        return;
    }

    // SAFETY: The scheduler transfers one live device reference.
    let parent = unsafe { device_parent(dev) };
    // SAFETY: The device and optional parent locks protect attachment state.
    unsafe { lock_driver_pair(dev, parent) };

    // SAFETY: The device is locked and live.
    if unsafe { device_is_dead(dev) } || !unsafe { device_driver(dev) }.is_null() {
        // SAFETY: This callback holds the locks and one device reference.
        unsafe { unlock_driver_pair(dev, parent) };
        // SAFETY: Release the reference transferred by the async scheduler.
        unsafe { device_put(dev) };
        return;
    }

    if !parent.is_null() {
        // SAFETY: The parent is live while the device is locked.
        unsafe { pm_runtime_get(parent) };
    }

    let mut data = DeviceAttachData {
        dev,
        check_async: true,
        want_async: true,
        have_async: false,
    };
    // SAFETY: The callback state lives across the synchronous bus iteration.
    unsafe { iterate_drivers(dev, ptr::addr_of_mut!(data).cast()) };
    // SAFETY: The device is locked and live.
    unsafe { log_async_completed(dev) };
    // SAFETY: Runtime PM state belongs to the observed device.
    unsafe { pm_request_idle(dev) };
    if !parent.is_null() {
        // SAFETY: Release the parent reference acquired above.
        unsafe { pm_runtime_put(parent) };
    }

    // SAFETY: The callback holds the locks.
    unsafe { unlock_driver_pair(dev, parent) };
    // SAFETY: Release the reference transferred by the async scheduler.
    unsafe { device_put(dev) };
}

/// Attaches one device to the first matching synchronous or asynchronous
/// driver.
///
/// # Safety
///
/// `dev` must be a live initialized device. Its device lock must not be held.
#[export]
unsafe extern "C" fn __device_attach(dev: *mut Device, allow_async: bool) -> c_int {
    if check_stage(Stage::DeviceAttach, dev as usize) {
        return 0;
    }

    let mut ret = 0;
    let mut schedule_async = false;
    // SAFETY: The caller supplies one live initialized device.
    unsafe { lock_device(dev) };

    // SAFETY: The device is locked and live.
    if unsafe { device_is_dead(dev) } {
        // Attachment stops for a dead device.
    } else if !unsafe { device_driver(dev) }.is_null() {
        // SAFETY: The bound state is read under the device lock.
        if unsafe { device_is_bound(dev) } {
            ret = 1;
        } else {
            // SAFETY: Physical binding uses the retained device-model state.
            ret = unsafe { device_bind_driver(dev) };
            if ret == 0 {
                ret = 1;
            } else {
                // SAFETY: The physical bind failed and published no driver.
                unsafe { device_set_driver(dev, ptr::null()) };
                ret = 0;
            }
        }
    } else {
        // SAFETY: The device is locked and live.
        let parent = unsafe { device_parent(dev) };
        if !parent.is_null() {
            // SAFETY: The parent is live while the device is locked.
            unsafe { pm_runtime_get(parent) };
        }

        let mut data = DeviceAttachData {
            dev,
            check_async: allow_async,
            want_async: false,
            have_async: false,
        };
        // SAFETY: The callback state lives across the synchronous bus scan.
        ret = unsafe { iterate_drivers(dev, ptr::addr_of_mut!(data).cast()) };
        if ret == 0 && allow_async && data.have_async {
            // SAFETY: The device is locked and live.
            unsafe { log_schedule_device(dev) };
            // SAFETY: The scheduler takes ownership of this extra reference.
            unsafe { device_get(dev) };
            schedule_async = true;
        } else {
            // SAFETY: Runtime PM state belongs to the observed device.
            unsafe { pm_request_idle(dev) };
        }
        if !parent.is_null() {
            // SAFETY: Release the parent reference acquired above.
            unsafe { pm_runtime_put(parent) };
        }
    }

    // SAFETY: Attachment stops holding the device lock before scheduling.
    unsafe { unlock_device(dev) };

    if schedule_async {
        // SAFETY: The extra reference is held until the async callback runs.
        if !unsafe { schedule_nocall(Some(__device_attach_async_helper), dev) } {
            // SAFETY: Scheduling failed and transfers no callback ownership.
            unsafe { device_put(dev) };
            ret = 2;
        }
    }
    ret
}

/// Tries to attach a device and returns its attachment result.
///
/// # Safety
///
/// `dev` must be a live initialized device.
#[export]
unsafe extern "C" fn device_attach(dev: *mut Device) -> c_int {
    if check_stage(Stage::DeviceAttachPublic, dev as usize) {
        return 0;
    }
    // SAFETY: Public attachment always performs the synchronous-capable path.
    unsafe { __device_attach(dev, false) }
}

/// Performs initial automatic probing for a newly registered device.
///
/// # Safety
///
/// `dev` must be a live initialized device.
#[export]
unsafe extern "C" fn device_initial_probe(dev: *mut Device) {
    if check_stage(Stage::DeviceInitialProbe, dev as usize) {
        return;
    }

    // SAFETY: The returned subsystem reference remains live for both passes.
    let sp = unsafe { bus_subsys(dev) };
    if sp.is_null() {
        return;
    }

    // SAFETY: `sp` is the acquired subsystem reference for this bus.
    if unsafe { subsys_autoprobe(sp) } {
        // SAFETY: The device is live for both initial attachment passes.
        let ret = unsafe { __device_attach(dev, true) };
        if ret == 2 {
            // SAFETY: Scheduling failure requests one synchronous retry.
            unsafe { __device_attach(dev, false) };
        }
    }

    // SAFETY: Release the subsystem reference after both attachment passes.
    unsafe { subsys_put(sp) };
}

/// Completes driver registration's queued asynchronous probe.
///
/// # Safety
///
/// `dev_arg` is one device reference held by the async scheduler, and the
/// device-private async-driver slot contains one registered driver.
#[export]
unsafe extern "C" fn __driver_attach_async_helper(dev_arg: *mut c_void, _cookie: AsyncCookie) {
    let dev = dev_arg.cast::<Device>();
    if check_stage(Stage::DriverAsyncHelper, dev as usize) {
        return;
    }

    // SAFETY: The scheduler transfers one live device reference.
    let parent = unsafe { device_parent(dev) };
    // SAFETY: The device and optional parent locks protect the async slot.
    unsafe { lock_driver_pair(dev, parent) };
    // SAFETY: The slot is read under the driver-pair lock.
    let drv = unsafe { device_async_driver(dev) };
    // SAFETY: This callback consumes the retained async-driver slot.
    unsafe { device_set_async_driver(dev, ptr::null()) };
    // SAFETY: The retained probe primitive receives the selected pair.
    let ret = unsafe { probe_device(drv, dev) };
    // SAFETY: The async slot was consumed under the driver-pair lock.
    unsafe { unlock_driver_pair(dev, parent) };
    // SAFETY: The registered driver remains live until async completion.
    unsafe { log_driver_completed(dev, drv, ret) };
    // SAFETY: Release the reference transferred by the async scheduler.
    unsafe { device_put(dev) };
}

/// Processes one device while scanning matches for a registered driver.
///
/// # Safety
///
/// `raw_driver` must contain one live registered driver for the bus scan.
#[export]
unsafe extern "C" fn __driver_attach(dev: *mut Device, raw_driver: *mut c_void) -> c_int {
    let drv = raw_driver.cast::<DeviceDriver>();
    if check_stage(Stage::DriverMatch, dev as usize) {
        return 0;
    }

    // SAFETY: The bus scan provides one live driver and device.
    let ret = unsafe { match_driver(drv, dev) };
    if ret == 0 {
        return 0;
    }
    if ret == -EPROBE_DEFER {
        // SAFETY: The matched device is live for diagnostics.
        unsafe { log_match_defer(dev) };
        // SAFETY: The matched device is live for deferred admission.
        unsafe { set_can_match(dev) };
        // SAFETY: Deferred membership is serialized by the retained queue.
        unsafe { bindings::driver_deferred_probe_add(dev) };
        return 0;
    }
    if ret < 0 {
        // SAFETY: The matched device is live for diagnostics.
        unsafe { log_match_error(dev, ret) };
        return 0;
    }

    // SAFETY: The cached driver policy is selected for the live driver.
    if unsafe { driver_allows_async_probing(drv) } {
        // SAFETY: Both the device and driver are live for diagnostics.
        unsafe { log_driver_async(dev, drv) };
        // SAFETY: The device lock protects the driver and async slots.
        unsafe { lock_device(dev) };
        let mut async_driver = false;
        // SAFETY: Both slots are read under the device lock.
        if unsafe { device_driver(dev) }.is_null() && unsafe { device_async_driver(dev) }.is_null()
        {
            // SAFETY: The scheduler takes ownership of this extra reference.
            unsafe { device_get(dev) };
            // SAFETY: The device lock protects async-slot publication.
            unsafe { device_set_async_driver(dev, drv) };
            async_driver = true;
        }
        // SAFETY: The device lock is released on every slot state.
        unsafe { unlock_device(dev) };
        if async_driver {
            // SAFETY: The published async slot owns the extra reference.
            unsafe { schedule(Some(__driver_attach_async_helper), dev) };
        }
        return 0;
    }

    // SAFETY: The device is live and not currently locked.
    let parent = unsafe { device_parent(dev) };
    // SAFETY: Synchronous probing requires the device-pair lock.
    unsafe { lock_driver_pair(dev, parent) };
    // SAFETY: The retained probe primitive accepts the matched pair.
    unsafe { probe_device(drv, dev) };
    // SAFETY: Synchronous probing completed under the driver-pair lock.
    unsafe { unlock_driver_pair(dev, parent) };
    0
}

/// Tries a newly registered driver against every device on its bus.
///
/// # Safety
///
/// `drv` must be one live driver whose bus is registered.
#[export]
unsafe extern "C" fn driver_attach(drv: *const DeviceDriver) -> c_int {
    if check_stage(Stage::DriverAttachPublic, drv as usize) {
        return 0;
    }
    // SAFETY: Bus iteration receives the callback data cast back by the
    // retained callback ABI.
    unsafe { iterate_devices(drv, drv.cast_mut().cast()) }
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    CAPTURE.store(false, Ordering::Relaxed);
    TRACE_COUNT.store(0, Ordering::Relaxed);
    SCOPE.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_scope(object: *const c_void) {
    SCOPE.store(object as usize, Ordering::Relaxed);
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_capture(enable: bool) {
    CAPTURE.store(enable, Ordering::Relaxed);
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_fail_next(stage: u32) {
    if (stage as usize) < STAGE_COUNT {
        NEXT_FAILURE.store(stage, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_trace_count() -> u32 {
    TRACE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_driver_async_probe_state_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return u32::MAX;
    }
    TRACE[index as usize].load(Ordering::Relaxed)
}
