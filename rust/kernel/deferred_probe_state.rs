// SPDX-License-Identifier: GPL-2.0-only

//! Native deferred-probe queue, retry, and timeout state.
//!
//! Rust owns queue membership decisions, pending-to-active promotion,
//! trigger-count ordering, retry progress, probe blocking, reason publication,
//! timeout extension, timeout expiry, and late initialization. C retains the
//! device-private and list layouts, mutex and workqueue primitives, device
//! references, firmware-device-link transitions, diagnostics, debugfs output,
//! and the complete fallback.

use crate::bindings;
use crate::ffi::c_int;
#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;
type VaFormat = bindings::va_format;
type Work = bindings::work_struct;

const ENODEV: c_int = bindings::ENODEV as c_int;
const EPROBE_DEFER: c_int = bindings::EPROBE_DEFER as c_int;
const ETIMEDOUT: c_int = bindings::ETIMEDOUT as c_int;
const EIO: c_int = bindings::EIO as c_int;

#[repr(u32)]
enum Stage {
    Add = 0,
    Delete = 1,
    Trigger = 2,
    Block = 3,
    Unblock = 4,
    Reason = 5,
    CheckState = 6,
    ExtendTimeout = 7,
    Work = 8,
    TimeoutWork = 9,
    Init = 10,
    Retry = 11,
    Retrigger = 12,
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 13;
#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
fn inject_index(index: u32) -> bool {
    if index as usize >= STAGE_COUNT {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(index, u32::MAX, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST))]
fn inject_index(_index: u32) -> bool {
    false
}

#[inline]
fn inject_failure(stage: Stage) -> bool {
    inject_index(stage as u32)
}

fn check_state_decision(modules: bool, initcalls_done: bool, timeout: c_int) -> c_int {
    if !modules && initcalls_done {
        -ENODEV
    } else if timeout == 0 && initcalls_done {
        -ETIMEDOUT
    } else {
        -EPROBE_DEFER
    }
}

fn should_trigger(enabled: bool) -> bool {
    enabled
}

fn should_retrigger(before: c_int, after: c_int, defer_all: bool) -> bool {
    before != after && !defer_all
}

fn should_schedule_timeout(timeout: c_int) -> bool {
    timeout > 0
}

fn should_extend_timeout(pending: bool) -> bool {
    pending
}

/// Adds one matched device to the pending queue.
///
/// # Safety
///
/// `dev` must be live and must contain initialized device-private state.
#[no_mangle]
unsafe extern "C" fn driver_deferred_probe_add(dev: *mut Device) {
    record(Stage::Add);
    if inject_failure(Stage::Add) {
        return;
    }
    // SAFETY: The caller supplies one live device.
    if !unsafe { bindings::rust_helper_deferred_probe_can_match(dev) } {
        return;
    }

    // SAFETY: The list and device-private state use the retained C lock.
    unsafe { bindings::rust_helper_deferred_probe_lock() };
    // SAFETY: The caller supplies one live device.
    if unsafe { bindings::rust_helper_deferred_probe_node_empty(dev) } {
        // SAFETY: Queue membership is protected by the retained lock.
        unsafe {
            bindings::rust_helper_deferred_probe_add_message(dev);
            bindings::rust_helper_deferred_probe_add_node(dev);
        }
    }
    // SAFETY: The queue state changed under the retained lock.
    unsafe { bindings::rust_helper_deferred_probe_unlock() };
}

/// Removes one device from either deferred queue.
///
/// # Safety
///
/// `dev` must be live and must contain initialized device-private state.
#[no_mangle]
unsafe extern "C" fn driver_deferred_probe_del(dev: *mut Device) {
    record(Stage::Delete);
    if inject_failure(Stage::Delete) {
        return;
    }

    // SAFETY: The list and device-private state use the retained C lock.
    unsafe { bindings::rust_helper_deferred_probe_lock() };
    // SAFETY: The caller supplies one live device.
    if !unsafe { bindings::rust_helper_deferred_probe_node_empty(dev) } {
        // SAFETY: Queue membership is protected by the retained lock.
        unsafe {
            bindings::rust_helper_deferred_probe_del_message(dev);
            bindings::rust_helper_deferred_probe_del_node(dev);
            bindings::rust_helper_deferred_probe_clear_reason(dev);
        }
    }
    // SAFETY: The queue state changed under the retained lock.
    unsafe { bindings::rust_helper_deferred_probe_unlock() };
}

/// Promotes all pending devices and schedules one retry worker.
#[no_mangle]
extern "C" fn driver_deferred_probe_trigger() {
    record(Stage::Trigger);
    if inject_failure(Stage::Trigger) {
        return;
    }
    // SAFETY: The state is initialized during driver-core startup.
    if !should_trigger(unsafe { bindings::rust_helper_deferred_probe_enabled() }) {
        return;
    }

    // SAFETY: The queue transition uses the retained C lock.
    unsafe {
        bindings::rust_helper_deferred_probe_lock();
        bindings::rust_helper_deferred_probe_increment_trigger_count();
        bindings::rust_helper_deferred_probe_splice_pending();
        bindings::rust_helper_deferred_probe_unlock();
        bindings::rust_helper_deferred_probe_queue_work();
    }
}

/// Re-triggers deferred probing when a successful trigger raced with a probe.
///
/// `trigger_count` is the value observed before the probe attempt.
#[no_mangle]
extern "C" fn driver_deferred_probe_retrigger(trigger_count: c_int) {
    record(Stage::Retrigger);
    if inject_failure(Stage::Retrigger) {
        return;
    }

    // SAFETY: The counter and policy are retained driver-core state.
    let current_count = unsafe { bindings::rust_helper_deferred_probe_trigger_count() };
    // SAFETY: The policy is retained driver-core state.
    let defer_all = unsafe { bindings::rust_helper_deferred_probe_defer_all() };
    if should_retrigger(trigger_count, current_count, defer_all) {
        driver_deferred_probe_trigger();
    }
}

/// Blocks all new probes and waits for the current probe set to drain.
#[no_mangle]
extern "C" fn device_block_probing() {
    record(Stage::Block);
    if inject_failure(Stage::Block) {
        return;
    }
    // SAFETY: The flag is a retained driver-core primitive.
    unsafe {
        bindings::rust_helper_deferred_probe_set_defer_all(true);
        bindings::rust_helper_deferred_probe_wait_for_probe();
    }
}

/// Restores probing and promotes devices deferred while probing was blocked.
#[no_mangle]
extern "C" fn device_unblock_probing() {
    record(Stage::Unblock);
    if inject_failure(Stage::Unblock) {
        return;
    }
    // SAFETY: The flag is a retained driver-core primitive.
    unsafe { bindings::rust_helper_deferred_probe_set_defer_all(false) };
    driver_deferred_probe_trigger();
}

/// Publishes one formatted deferral reason for a device.
///
/// # Safety
///
/// `dev` must be live and `vaf` must contain one valid formatted argument list.
#[no_mangle]
unsafe extern "C" fn device_set_deferred_probe_reason(dev: *const Device, vaf: *mut VaFormat) {
    record(Stage::Reason);
    if inject_failure(Stage::Reason) {
        return;
    }

    // SAFETY: The device and formatted arguments describe one reason string.
    let reason = unsafe { bindings::rust_helper_deferred_probe_format_reason(dev, vaf) };
    // SAFETY: Reason publication is serialized by the retained lock.
    unsafe {
        bindings::rust_helper_deferred_probe_lock();
        bindings::rust_helper_deferred_probe_set_reason(dev, reason);
        bindings::rust_helper_deferred_probe_unlock();
    }
}

/// Selects the dependency result after late initcalls.
///
/// # Safety
///
/// `dev` must be live for diagnostics.
#[no_mangle]
unsafe extern "C" fn driver_deferred_probe_check_state(dev: *mut Device) -> c_int {
    record(Stage::CheckState);
    if inject_failure(Stage::CheckState) {
        return -EPROBE_DEFER;
    }

    // SAFETY: The caller supplies one live device.
    let initcalls_done = unsafe { bindings::rust_helper_deferred_probe_initcalls_done() };
    // SAFETY: The timeout is a retained boot-time state value.
    let timeout = unsafe { bindings::rust_helper_deferred_probe_timeout() };
    let result = check_state_decision(cfg!(CONFIG_MODULES), initcalls_done, timeout);
    if result == -ENODEV {
        // SAFETY: The caller supplies one live device.
        unsafe { bindings::rust_helper_deferred_probe_warn_no_modules(dev) };
    } else if result == -ETIMEDOUT {
        // SAFETY: The caller supplies one live device.
        unsafe { bindings::rust_helper_deferred_probe_warn_timeout(dev) };
    }

    result
}

/// Extends an armed deferred-probe timeout.
#[no_mangle]
extern "C" fn deferred_probe_extend_timeout() {
    record(Stage::ExtendTimeout);
    if inject_failure(Stage::ExtendTimeout) {
        return;
    }

    // SAFETY: Timer state is owned by the retained delayed-work primitive.
    if !should_extend_timeout(unsafe { bindings::rust_helper_deferred_probe_timeout_pending() }) {
        return;
    }
    // SAFETY: The timeout is a retained boot-time state value.
    let timeout = unsafe { bindings::rust_helper_deferred_probe_timeout() };
    // SAFETY: The retained timer owns delayed-work scheduling.
    if unsafe { bindings::rust_helper_deferred_probe_reschedule_timeout(timeout) } {
        // SAFETY: The timeout value initialized this extension.
        unsafe { bindings::rust_helper_deferred_probe_timeout_extended(timeout) };
    }
}

/// Retries devices from the active deferred-probe queue.
///
/// # Safety
///
/// The work object must be the initialized deferred-probe work item.
#[no_mangle]
unsafe extern "C" fn deferred_probe_work_func(_work: *mut Work) {
    record(Stage::Work);
    if inject_failure(Stage::Work) {
        return;
    }

    loop {
        // SAFETY: The retained primitive atomically removes one active device
        // and returns it with a live reference.
        let dev = unsafe { bindings::rust_helper_deferred_probe_take_active() };
        if dev.is_null() {
            break;
        }

        record(Stage::Retry);
        // SAFETY: The active-list removal transferred one live device reference.
        unsafe {
            bindings::rust_helper_deferred_probe_device_pm_move_to_tail(dev);
            bindings::rust_helper_deferred_probe_retry_message(dev);
            bindings::rust_helper_deferred_probe_retry_device(dev);
            bindings::rust_helper_deferred_probe_lock();
            bindings::rust_helper_deferred_probe_put_device(dev);
            bindings::rust_helper_deferred_probe_unlock();
        }
    }
}

/// Expires deferred probing and reports devices that remain pending.
///
/// # Safety
///
/// The work object must be the initialized deferred-probe timeout work item.
#[no_mangle]
unsafe extern "C" fn deferred_probe_timeout_work_func(_work: *mut Work) {
    record(Stage::TimeoutWork);
    if inject_failure(Stage::TimeoutWork) {
        return;
    }

    // SAFETY: Firmware-device-link and timer primitives retain their state.
    unsafe {
        bindings::rust_helper_deferred_probe_fw_drivers_done();
        bindings::rust_helper_deferred_probe_set_timeout(0);
    }
    // The timeout transition promotes the remaining pending devices.
    driver_deferred_probe_trigger();
    // SAFETY: The retry work is ready to drain.
    unsafe { bindings::rust_helper_deferred_probe_flush_work() };

    // SAFETY: Pending-list traversal uses the retained C mutex.
    unsafe { bindings::rust_helper_deferred_probe_lock() };
    // SAFETY: Pending-list traversal uses the retained C mutex.
    let mut private = unsafe { bindings::rust_helper_deferred_probe_pending_first() };
    while !private.is_null() {
        // SAFETY: The traversal holds the mutex and private is pending.
        unsafe {
            bindings::rust_helper_deferred_probe_warn_pending(private);
            private = bindings::rust_helper_deferred_probe_pending_next(private);
        }
    }
    // SAFETY: Pending-list traversal completed.
    unsafe { bindings::rust_helper_deferred_probe_unlock() };

    // SAFETY: The firmware-device-link timeout transition owns this completion.
    unsafe { bindings::rust_helper_deferred_probe_fw_probing_done() };
}

/// Enables and drains deferred probing at late initcall time.
#[no_mangle]
extern "C" fn deferred_probe_initcall() -> c_int {
    record(Stage::Init);
    if inject_failure(Stage::Init) {
        return -EIO;
    }

    // SAFETY: Driver core is initialized before this late initcall.
    unsafe {
        bindings::rust_helper_deferred_probe_create_debugfs();
        bindings::rust_helper_deferred_probe_set_enabled(true);
    }
    // The late-init transition promotes pending devices.
    driver_deferred_probe_trigger();
    // SAFETY: The retry work is ready to drain.
    unsafe { bindings::rust_helper_deferred_probe_flush_work() };
    // SAFETY: Late initcall state is now authoritative.
    unsafe { bindings::rust_helper_deferred_probe_set_initcalls_done(true) };

    if !cfg!(CONFIG_MODULES) {
        // SAFETY: Driver registration is complete at this point.
        unsafe { bindings::rust_helper_deferred_probe_fw_drivers_done() };
    }

    // A second trigger handles errors reported during late init.
    driver_deferred_probe_trigger();
    // SAFETY: The second retry pass is ready to drain.
    unsafe { bindings::rust_helper_deferred_probe_flush_work() };
    // SAFETY: The timeout is a retained boot-time state value.
    let timeout = unsafe { bindings::rust_helper_deferred_probe_timeout() };
    if should_schedule_timeout(timeout) {
        // SAFETY: The retained timer owns delayed-work scheduling.
        unsafe { bindings::rust_helper_deferred_probe_schedule_timeout(timeout) };
    }

    if !cfg!(CONFIG_MODULES) {
        // SAFETY: The final initcall probe pass is complete.
        unsafe { bindings::rust_helper_deferred_probe_fw_probing_done() };
    }

    0
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    let index = stage as usize;
    STAGE_COUNTS[index].fetch_add(1, Ordering::Relaxed);
    inject_index(stage)
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_check_state(
    modules: bool,
    initcalls_done: bool,
    timeout: c_int,
) -> c_int {
    check_state_decision(modules, initcalls_done, timeout)
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_should_trigger(enabled: bool) -> bool {
    should_trigger(enabled)
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_should_retrigger(
    before: c_int,
    after: c_int,
    defer_all: bool,
) -> bool {
    should_retrigger(before, after, defer_all)
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_should_schedule_timeout(timeout: c_int) -> bool {
    should_schedule_timeout(timeout)
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_should_extend_timeout(pending: bool) -> bool {
    should_extend_timeout(pending)
}

#[cfg(CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_deferred_probe_test_observe_concurrent() {
    record(Stage::Add);
    record(Stage::Delete);
    record(Stage::Retry);
}
