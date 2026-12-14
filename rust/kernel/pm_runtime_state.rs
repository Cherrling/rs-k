// SPDX-License-Identifier: GPL-2.0-only

//! Native runtime power-management state.
//!
//! Rust owns reference-count transitions, idle, suspend and resume ordering,
//! runtime status changes, barriers, and enable state. C retains the device
//! layout, spinlock and waitqueue primitives, callbacks, workqueue and timer
//! delivery, accounting, wake IRQ, device-link, and firmware interfaces.

#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::ref_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
#[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Device = bindings::device;

const RPM_ASYNC: c_int = 0x01;
const RPM_NOWAIT: c_int = 0x02;
const RPM_GET_PUT: c_int = 0x04;
const RPM_AUTO: c_int = 0x08;
const RPM_TRANSPARENT: c_int = 0x10;

const RPM_INVALID: c_int = bindings::rpm_status_RPM_INVALID as c_int;
const RPM_ACTIVE: c_int = bindings::rpm_status_RPM_ACTIVE as c_int;
const RPM_RESUMING: c_int = bindings::rpm_status_RPM_RESUMING as c_int;
const RPM_SUSPENDED: c_int = bindings::rpm_status_RPM_SUSPENDED as c_int;
const RPM_SUSPENDING: c_int = bindings::rpm_status_RPM_SUSPENDING as c_int;
const RPM_BLOCKED: c_int = bindings::rpm_status_RPM_BLOCKED as c_int;

const RPM_REQ_NONE: c_int = bindings::rpm_request_RPM_REQ_NONE as c_int;
const RPM_REQ_IDLE: c_int = bindings::rpm_request_RPM_REQ_IDLE as c_int;
const RPM_REQ_SUSPEND: c_int = bindings::rpm_request_RPM_REQ_SUSPEND as c_int;
const RPM_REQ_AUTOSUSPEND: c_int = bindings::rpm_request_RPM_REQ_AUTOSUSPEND as c_int;
const RPM_REQ_RESUME: c_int = bindings::rpm_request_RPM_REQ_RESUME as c_int;

const WAIT_NOT_SUSPENDING: u32 = 0;
const WAIT_NOT_RESUMING_OR_SUSPENDING: u32 = 1;
const WAIT_BARRIER: u32 = 2;

const CALLBACK_IDLE: u32 = 0;
const CALLBACK_SUSPEND: u32 = 1;
const CALLBACK_RESUME: u32 = 2;

const fn errno(code: u32) -> c_int {
    -(code as c_int)
}

#[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 9;
#[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[repr(u32)]
enum Stage {
    Idle = 0,
    Suspend = 1,
    Resume = 2,
    SetStatus = 3,
    Barrier = 4,
    Disable = 5,
    Enable = 6,
    Schedule = 7,
    #[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
    Concurrent = 8,
}

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

struct IrqLock {
    dev: *mut Device,
    flags: c_ulong,
}

impl IrqLock {
    fn new(dev: *mut Device) -> Self {
        // SAFETY: `dev` is live and the caller obeys the runtime-PM sleep rules.
        let flags = unsafe { bindings::rust_helper_pm_runtime_lock_irqsave(dev) };
        Self { dev, flags }
    }
}

impl Drop for IrqLock {
    #[inline(always)]
    fn drop(&mut self) {
        // SAFETY: This guard owns one successful irqsave lock acquisition.
        unsafe { bindings::rust_helper_pm_runtime_unlock_irqrestore(self.dev, self.flags) };
    }
}

fn trace_return(dev: *mut Device, result: c_int) -> c_int {
    // SAFETY: `dev` is live and the runtime-PM lock contract is satisfied.
    unsafe { bindings::rust_helper_pm_runtime_trace_return(dev, result) };
    result
}

fn rpm_drop_usage_count(dev: *mut Device) -> c_int {
    // SAFETY: The helper updates the runtime-PM usage atomic.
    let ret = unsafe { bindings::rust_helper_pm_runtime_usage_sub_return_one(dev) };
    if ret >= 0 {
        return ret;
    }

    // SAFETY: Restore the underflowed count before reporting the error.
    unsafe {
        bindings::rust_helper_pm_runtime_usage_inc(dev);
        bindings::rust_helper_pm_runtime_warn_usage_underflow(dev);
    }
    errno(bindings::EINVAL)
}

fn rpm_check_suspend_allowed(dev: *mut Device) -> c_int {
    // SAFETY: Every helper reads one field of a live runtime-PM device.
    unsafe {
        if bindings::rust_helper_pm_runtime_error(dev) != 0 {
            errno(bindings::EINVAL)
        } else if bindings::rust_helper_pm_runtime_disable_depth(dev) > 0 {
            errno(bindings::EACCES)
        } else if bindings::rust_helper_pm_runtime_usage_count(dev) != 0 {
            errno(bindings::EAGAIN)
        } else if !bindings::rust_helper_pm_runtime_ignore_children(dev)
            && bindings::rust_helper_pm_runtime_child_count(dev) != 0
        {
            errno(bindings::EBUSY)
        } else if (bindings::rust_helper_pm_runtime_deferred_resume(dev)
            && bindings::rust_helper_pm_runtime_status(dev) == RPM_SUSPENDING)
            || (bindings::rust_helper_pm_runtime_request_pending(dev)
                && bindings::rust_helper_pm_runtime_request(dev) == RPM_REQ_RESUME)
        {
            errno(bindings::EAGAIN)
        } else if bindings::rust_helper_pm_runtime_qos_latency(dev) == 0 {
            errno(bindings::EPERM)
        } else if bindings::rust_helper_pm_runtime_status(dev) == RPM_SUSPENDED {
            1
        } else {
            0
        }
    }
}

fn rpm_idle_locked(dev: *mut Device, rpmflags: c_int) -> c_int {
    // SAFETY: The caller holds the runtime-PM lock with interrupts disabled.
    unsafe { bindings::rust_helper_pm_runtime_trace_idle(dev, rpmflags) };
    let mut retval = rpm_check_suspend_allowed(dev);

    if retval >= 0 && !(rpmflags & RPM_GET_PUT != 0 && retval == 1) {
        if unsafe { bindings::rust_helper_pm_runtime_status(dev) } != RPM_ACTIVE
            || (unsafe { bindings::rust_helper_pm_runtime_request_pending(dev) }
                && unsafe { bindings::rust_helper_pm_runtime_request(dev) } > RPM_REQ_IDLE)
        {
            retval = errno(bindings::EAGAIN);
        } else if unsafe { bindings::rust_helper_pm_runtime_idle_notification(dev) } {
            retval = errno(bindings::EINPROGRESS);
        }
    }

    if retval != 0 {
        return trace_return(dev, retval);
    }

    // SAFETY: The write is protected by the runtime-PM lock.
    unsafe { bindings::rust_helper_pm_runtime_set_request(dev, RPM_REQ_NONE) };

    let has_callback = unsafe { bindings::rust_helper_pm_runtime_has_callback(dev, CALLBACK_IDLE) };
    if !has_callback || unsafe { bindings::rust_helper_pm_runtime_no_callbacks(dev) } {
        trace_return(dev, 0);
        return trace_return(dev, rpm_suspend_locked(dev, rpmflags | RPM_AUTO));
    }

    if rpmflags & RPM_ASYNC != 0 {
        // SAFETY: Scheduling the idle request is protected by the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_queue_request(dev, RPM_REQ_IDLE) };
        return trace_return(dev, 0);
    }

    // SAFETY: The flag transitions are protected by the runtime-PM lock.
    unsafe { bindings::rust_helper_pm_runtime_set_idle_notification(dev, true) };
    // SAFETY: The helper releases and reacquires the runtime-PM lock and callback.
    let callback_ret =
        unsafe { bindings::rust_helper_pm_runtime_invoke_callback(dev, CALLBACK_IDLE) };
    // SAFETY: The lock is held again after the callback.
    unsafe {
        bindings::rust_helper_pm_runtime_set_idle_notification(dev, false);
        bindings::rust_helper_pm_runtime_wake(dev);
    }

    if callback_ret != 0 {
        trace_return(dev, callback_ret)
    } else {
        trace_return(dev, 0);
        trace_return(dev, rpm_suspend_locked(dev, rpmflags | RPM_AUTO))
    }
}

fn rpm_suspend_locked(dev: *mut Device, rpmflags: c_int) -> c_int {
    // SAFETY: The caller holds the runtime-PM lock with interrupts disabled.
    unsafe { bindings::rust_helper_pm_runtime_trace_suspend(dev, rpmflags) };

    'repeat: loop {
        let mut retval = rpm_check_suspend_allowed(dev);
        if retval < 0 {
            return trace_return(dev, retval);
        }

        if unsafe { bindings::rust_helper_pm_runtime_status(dev) } == RPM_RESUMING
            && rpmflags & RPM_ASYNC == 0
        {
            retval = errno(bindings::EAGAIN);
        }
        if retval != 0 {
            return trace_return(dev, retval);
        }

        if rpmflags & RPM_AUTO != 0
            && unsafe { bindings::rust_helper_pm_runtime_status(dev) } != RPM_SUSPENDING
        {
            let expires = unsafe { bindings::rust_helper_pm_runtime_autosuspend_expiration(dev) };
            if expires != 0 {
                // SAFETY: Pending request state is protected by the runtime-PM lock.
                unsafe { bindings::rust_helper_pm_runtime_set_request(dev, RPM_REQ_NONE) };
                let timer_expires = unsafe { bindings::rust_helper_pm_runtime_timer_expires(dev) };
                if !(timer_expires != 0 && timer_expires <= expires) {
                    // SAFETY: The timer is owned by this device and the lock is held.
                    unsafe {
                        bindings::rust_helper_pm_runtime_start_autosuspend_timer(dev, expires)
                    };
                }
                return trace_return(dev, retval);
            }
        }

        // SAFETY: Canceling pending work and timer state requires the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_cancel_pending(dev) };

        if unsafe { bindings::rust_helper_pm_runtime_status(dev) } == RPM_SUSPENDING {
            if rpmflags & (RPM_ASYNC | RPM_NOWAIT) != 0 {
                return trace_return(dev, errno(bindings::EINPROGRESS));
            }
            if unsafe { bindings::rust_helper_pm_runtime_irq_safe(dev) } {
                // SAFETY: IRQ-safe devices cannot sleep while waiting.
                unsafe { bindings::rust_helper_pm_runtime_relax(dev) };
                continue 'repeat;
            }
            // SAFETY: The helper sleeps until the competing suspend completes.
            unsafe { bindings::rust_helper_pm_runtime_wait(dev, WAIT_NOT_SUSPENDING) };
            continue 'repeat;
        }

        if unsafe { bindings::rust_helper_pm_runtime_no_callbacks(dev) } {
            return rpm_suspend_finish(dev, retval);
        }

        if rpmflags & RPM_ASYNC != 0 {
            let request = if rpmflags & RPM_AUTO != 0 {
                RPM_REQ_AUTOSUSPEND
            } else {
                RPM_REQ_SUSPEND
            };
            // SAFETY: The request fields and workqueue operation are lock protected.
            unsafe { bindings::rust_helper_pm_runtime_queue_request(dev, request) };
            return trace_return(dev, retval);
        }

        // SAFETY: Rust owns the transition and publishes it under the lock.
        unsafe {
            bindings::rust_helper_pm_runtime_update_status(dev, RPM_SUSPENDING);
            bindings::rust_helper_pm_runtime_wake_irq_enable_check(dev, true);
        }
        // SAFETY: The callback helper releases and reacquires the runtime-PM lock.
        retval = unsafe { bindings::rust_helper_pm_runtime_invoke_callback(dev, CALLBACK_SUSPEND) };
        if retval != 0 {
            // SAFETY: The lock is held again after the callback.
            unsafe { bindings::rust_helper_pm_runtime_wake_irq_disable_check(dev, true) };
            unsafe { bindings::rust_helper_pm_runtime_update_status(dev, RPM_ACTIVE) };
            unsafe {
                bindings::rust_helper_pm_runtime_set_deferred_resume(dev, false);
                bindings::rust_helper_pm_runtime_wake(dev);
            }
            if retval != errno(bindings::EAGAIN) && retval != errno(bindings::EBUSY) {
                unsafe { bindings::rust_helper_pm_runtime_set_error(dev, retval) };
            }
            if unsafe { bindings::rust_helper_pm_runtime_error(dev) } == 0
                && rpmflags & RPM_AUTO != 0
                && unsafe { bindings::rust_helper_pm_runtime_autosuspend_expiration(dev) } != 0
            {
                continue 'repeat;
            }
            unsafe { bindings::rust_helper_pm_runtime_cancel_pending(dev) };
            return trace_return(dev, retval);
        }

        // SAFETY: The successful callback requires the final suspend publication.
        unsafe { bindings::rust_helper_pm_runtime_wake_irq_complete(dev) };
        return rpm_suspend_finish(dev, 0);
    }
}

fn rpm_suspend_finish(dev: *mut Device, retval: c_int) -> c_int {
    // SAFETY: The caller holds the runtime-PM lock.
    unsafe { bindings::rust_helper_pm_runtime_update_status(dev, RPM_SUSPENDED) };
    // SAFETY: The parent pointer is stable while the runtime-PM lock is held.
    let parent = unsafe { bindings::rust_helper_pm_runtime_parent(dev) };
    unsafe {
        bindings::rust_helper_pm_runtime_deactivate_timer(dev);
        bindings::rust_helper_pm_runtime_parent_child_dec(parent);
        bindings::rust_helper_pm_runtime_wake(dev);
    }

    if unsafe { bindings::rust_helper_pm_runtime_deferred_resume(dev) } {
        // SAFETY: The deferred request is consumed under the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_set_deferred_resume(dev, false) };
        rpm_resume_locked(dev, 0);
        return trace_return(dev, errno(bindings::EAGAIN));
    }

    if unsafe { bindings::rust_helper_pm_runtime_irq_safe(dev) } {
        return trace_return(dev, retval);
    }

    // SAFETY: Parent and supplier traversal follows the existing lock order.
    if !parent.is_null() && !unsafe { bindings::rust_helper_pm_runtime_ignore_children(parent) } {
        unsafe {
            bindings::rust_helper_pm_runtime_unlock(dev);
            bindings::rust_helper_pm_runtime_lock(parent);
        }
        rpm_idle_locked(parent, RPM_ASYNC);
        unsafe {
            bindings::rust_helper_pm_runtime_unlock(parent);
            bindings::rust_helper_pm_runtime_lock(dev);
        }
    }

    if unsafe { bindings::rust_helper_pm_runtime_links_count(dev) } > 0 {
        unsafe {
            bindings::rust_helper_pm_runtime_unlock_irq(dev);
            bindings::rust_helper_pm_runtime_suspend_suppliers(dev);
            bindings::rust_helper_pm_runtime_lock_irq(dev);
        }
    }

    trace_return(dev, retval)
}

fn rpm_resume_locked(dev: *mut Device, rpmflags: c_int) -> c_int {
    // SAFETY: The caller holds the runtime-PM lock with interrupts disabled.
    unsafe { bindings::rust_helper_pm_runtime_trace_resume(dev, rpmflags) };
    let mut parent = core::ptr::null_mut();

    'repeat: loop {
        let mut retval = 0;

        if unsafe { bindings::rust_helper_pm_runtime_error(dev) } != 0 {
            retval = errno(bindings::EINVAL);
        } else if unsafe { bindings::rust_helper_pm_runtime_disable_depth(dev) } > 0 {
            if unsafe { bindings::rust_helper_pm_runtime_status(dev) } == RPM_ACTIVE
                && unsafe { bindings::rust_helper_pm_runtime_last_status(dev) } == RPM_ACTIVE
            {
                retval = 1;
            } else if rpmflags & RPM_TRANSPARENT != 0 {
                return rpm_resume_finish(dev, parent, 0);
            } else {
                retval = errno(bindings::EACCES);
            }
        }
        if retval != 0 {
            return rpm_resume_finish(dev, parent, retval);
        }

        // SAFETY: Request and timer state are protected by the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_set_request(dev, RPM_REQ_NONE) };
        if !unsafe { bindings::rust_helper_pm_runtime_timer_autosuspends(dev) } {
            unsafe { bindings::rust_helper_pm_runtime_deactivate_timer(dev) };
        }

        let status = unsafe { bindings::rust_helper_pm_runtime_status(dev) };
        if status == RPM_ACTIVE {
            return rpm_resume_finish(dev, parent, 1);
        }

        if status == RPM_RESUMING || status == RPM_SUSPENDING {
            if rpmflags & (RPM_ASYNC | RPM_NOWAIT) != 0 {
                if status == RPM_SUSPENDING {
                    // SAFETY: A deferred resume request is lock protected.
                    unsafe { bindings::rust_helper_pm_runtime_set_deferred_resume(dev, true) };
                    if rpmflags & RPM_NOWAIT != 0 {
                        retval = errno(bindings::EINPROGRESS);
                    }
                } else {
                    retval = errno(bindings::EINPROGRESS);
                }
                return rpm_resume_finish(dev, parent, retval);
            }

            if unsafe { bindings::rust_helper_pm_runtime_irq_safe(dev) } {
                // SAFETY: IRQ-safe devices cannot sleep while waiting.
                unsafe { bindings::rust_helper_pm_runtime_relax(dev) };
                continue 'repeat;
            }

            // SAFETY: The helper sleeps until the competing transition completes.
            unsafe { bindings::rust_helper_pm_runtime_wait(dev, WAIT_NOT_RESUMING_OR_SUSPENDING) };
            continue 'repeat;
        }

        if unsafe { bindings::rust_helper_pm_runtime_no_callbacks(dev) } && parent.is_null() {
            // SAFETY: The parent pointer is stable while the child lock is held.
            let device_parent = unsafe { bindings::rust_helper_pm_runtime_parent(dev) };
            if !device_parent.is_null()
                && unsafe { bindings::rust_helper_pm_runtime_nested_parent_can_skip(device_parent) }
            {
                retval = 1;
                return rpm_resume_finish_status(dev, parent, retval, true);
            }
        }

        if rpmflags & RPM_ASYNC != 0 {
            // SAFETY: The request fields and workqueue operation are lock protected.
            unsafe { bindings::rust_helper_pm_runtime_queue_request(dev, RPM_REQ_RESUME) };
            return rpm_resume_finish(dev, parent, 0);
        }

        if parent.is_null() {
            // SAFETY: The parent pointer is stable while the device lock is held.
            parent = unsafe { bindings::rust_helper_pm_runtime_parent(dev) };
            if !parent.is_null() && !unsafe { bindings::rust_helper_pm_runtime_irq_safe(dev) } {
                // SAFETY: The helper preserves the parent/child lock order.
                retval = unsafe { bindings::rust_helper_pm_runtime_resume_parent(dev, parent) };
                if retval != 0 {
                    return rpm_resume_finish(dev, parent, retval);
                }
                continue 'repeat;
            }
        }

        if unsafe { bindings::rust_helper_pm_runtime_no_callbacks(dev) } {
            return rpm_resume_finish_status(dev, parent, retval, true);
        }

        // SAFETY: Rust owns the transition and publishes it under the lock.
        unsafe {
            bindings::rust_helper_pm_runtime_update_status(dev, RPM_RESUMING);
            bindings::rust_helper_pm_runtime_wake_irq_disable_check(dev, false);
        }
        // SAFETY: The callback helper releases and reacquires the runtime-PM lock.
        retval = unsafe { bindings::rust_helper_pm_runtime_invoke_callback(dev, CALLBACK_RESUME) };
        if retval != 0 {
            unsafe { bindings::rust_helper_pm_runtime_update_status(dev, RPM_SUSPENDED) };
            unsafe { bindings::rust_helper_pm_runtime_cancel_pending(dev) };
            unsafe { bindings::rust_helper_pm_runtime_wake_irq_enable_check(dev, false) };
            return rpm_resume_finish_status(dev, parent, retval, false);
        }

        return rpm_resume_finish_status(dev, parent, retval, true);
    }
}

fn rpm_resume_finish_status(
    dev: *mut Device,
    parent: *mut Device,
    retval: c_int,
    success: bool,
) -> c_int {
    if success {
        // SAFETY: The successful no-callback or callback path publishes active state.
        unsafe {
            bindings::rust_helper_pm_runtime_update_status(dev, RPM_ACTIVE);
            bindings::rust_helper_pm_runtime_mark_last_busy(dev);
        }
        if !parent.is_null() {
            unsafe { bindings::rust_helper_pm_runtime_parent_child_inc(parent) };
        }
    }
    // SAFETY: Wake after every completed callback path.
    unsafe { bindings::rust_helper_pm_runtime_wake(dev) };
    if retval >= 0 {
        rpm_idle_locked(dev, RPM_ASYNC);
    }
    rpm_resume_finish(dev, parent, retval)
}

fn rpm_resume_finish(dev: *mut Device, parent: *mut Device, retval: c_int) -> c_int {
    if !parent.is_null() && !unsafe { bindings::rust_helper_pm_runtime_irq_safe(dev) } {
        // SAFETY: The helper releases the child lock while dropping the parent reference.
        unsafe { bindings::rust_helper_pm_runtime_put_parent(dev, parent) };
    }
    trace_return(dev, retval)
}

#[no_mangle]
unsafe extern "C" fn rust_pm_runtime_idle_locked(dev: *mut Device, rpmflags: c_int) -> c_int {
    record(Stage::Idle);
    rpm_idle_locked(dev, rpmflags)
}

#[no_mangle]
unsafe extern "C" fn rust_pm_runtime_suspend_locked(dev: *mut Device, rpmflags: c_int) -> c_int {
    record(Stage::Suspend);
    rpm_suspend_locked(dev, rpmflags)
}

#[no_mangle]
unsafe extern "C" fn rust_pm_runtime_resume_locked(dev: *mut Device, rpmflags: c_int) -> c_int {
    record(Stage::Resume);
    rpm_resume_locked(dev, rpmflags)
}

/// Queues or performs a runtime idle operation.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn __pm_runtime_idle(dev: *mut Device, rpmflags: c_int) -> c_int {
    if dev.is_null() {
        return errno(bindings::EINVAL);
    }
    record(Stage::Idle);
    if rpmflags & RPM_GET_PUT != 0 {
        let retval = rpm_drop_usage_count(dev);
        if retval < 0 {
            return retval;
        }
        if retval > 0 {
            // SAFETY: The device is live and the usage transition is complete.
            unsafe { bindings::rust_helper_pm_runtime_trace_usage(dev, rpmflags) };
            return 0;
        }
    }
    // SAFETY: Debugging the sleep contract does not change device state.
    unsafe { bindings::rust_helper_pm_runtime_might_sleep(dev, rpmflags) };
    let _lock = IrqLock::new(dev);
    rpm_idle_locked(dev, rpmflags)
}

/// Queues or performs a runtime suspend operation.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn __pm_runtime_suspend(dev: *mut Device, rpmflags: c_int) -> c_int {
    if dev.is_null() {
        return errno(bindings::EINVAL);
    }
    record(Stage::Suspend);
    if rpmflags & RPM_GET_PUT != 0 {
        let retval = rpm_drop_usage_count(dev);
        if retval < 0 {
            return retval;
        }
        if retval > 0 {
            // SAFETY: The device is live and the usage transition is complete.
            unsafe { bindings::rust_helper_pm_runtime_trace_usage(dev, rpmflags) };
            return 0;
        }
    }
    // SAFETY: Debugging the sleep contract does not change device state.
    unsafe { bindings::rust_helper_pm_runtime_might_sleep(dev, rpmflags) };
    let _lock = IrqLock::new(dev);
    rpm_suspend_locked(dev, rpmflags)
}

/// Queues or performs a runtime resume operation.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn __pm_runtime_resume(dev: *mut Device, rpmflags: c_int) -> c_int {
    if dev.is_null() {
        return errno(bindings::EINVAL);
    }
    record(Stage::Resume);
    // SAFETY: Debugging the sleep contract does not change device state.
    unsafe { bindings::rust_helper_pm_runtime_might_sleep_if_inactive(dev, rpmflags) };
    if rpmflags & RPM_GET_PUT != 0 {
        // SAFETY: The helper updates the runtime-PM usage atomic.
        unsafe { bindings::rust_helper_pm_runtime_usage_inc(dev) };
    }
    let _lock = IrqLock::new(dev);
    rpm_resume_locked(dev, rpmflags)
}

/// Schedules a future runtime suspend.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_schedule_suspend(dev: *mut Device, delay: u32) -> c_int {
    if dev.is_null() {
        return errno(bindings::EINVAL);
    }
    record(Stage::Schedule);
    let _lock = IrqLock::new(dev);
    if delay == 0 {
        return rpm_suspend_locked(dev, RPM_ASYNC);
    }

    let retval = rpm_check_suspend_allowed(dev);
    if retval != 0 {
        return retval;
    }

    // SAFETY: Pending request state is protected by the runtime-PM lock.
    unsafe { bindings::rust_helper_pm_runtime_cancel_pending(dev) };
    let expires = unsafe { bindings::rust_helper_pm_runtime_now_ns() }
        + delay as u64 * bindings::NSEC_PER_MSEC as u64;
    unsafe { bindings::rust_helper_pm_runtime_start_timer(dev, expires) };
    0
}

fn pm_runtime_get_conditional(dev: *mut Device, ign_usage_count: bool) -> c_int {
    let _lock = IrqLock::new(dev);
    let retval = unsafe {
        if bindings::rust_helper_pm_runtime_disable_depth(dev) > 0 {
            errno(bindings::EINVAL)
        } else if bindings::rust_helper_pm_runtime_status(dev) != RPM_ACTIVE {
            0
        } else if ign_usage_count
            || (!bindings::rust_helper_pm_runtime_ignore_children(dev)
                && bindings::rust_helper_pm_runtime_child_count(dev) > 0)
        {
            bindings::rust_helper_pm_runtime_usage_inc(dev);
            1
        } else {
            bindings::rust_helper_pm_runtime_usage_inc_not_zero(dev)
        }
    };
    // SAFETY: Trace only after the conditional usage transition.
    unsafe { bindings::rust_helper_pm_runtime_trace_usage(dev, 0) };
    retval
}

/// Increments the usage count if runtime PM is active.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_get_if_active(dev: *mut Device) -> c_int {
    pm_runtime_get_conditional(dev, true)
}

/// Increments the usage count if the active device is in use.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_get_if_in_use(dev: *mut Device) -> c_int {
    pm_runtime_get_conditional(dev, false)
}

/// Sets the runtime PM status while runtime PM is disabled.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn __pm_runtime_set_status(dev: *mut Device, status: u32) -> c_int {
    if status != RPM_ACTIVE as u32 && status != RPM_SUSPENDED as u32 {
        return errno(bindings::EINVAL);
    }
    record(Stage::SetStatus);
    // SAFETY: The parent pointer is captured before the first lock segment.
    let parent = unsafe { bindings::rust_helper_pm_runtime_parent(dev) };

    let mut error;
    {
        let _lock = IrqLock::new(dev);
        // SAFETY: Runtime error and disable depth are read and updated under the lock.
        unsafe {
            if bindings::rust_helper_pm_runtime_error(dev) != 0
                || bindings::rust_helper_pm_runtime_disable_depth(dev) > 0
            {
                let depth = bindings::rust_helper_pm_runtime_disable_depth(dev);
                bindings::rust_helper_pm_runtime_set_disable_depth(dev, depth + 1);
                error = 0;
            } else {
                error = errno(bindings::EAGAIN);
            }
        }
    }
    if error != 0 {
        return error;
    }

    let mut target = status as c_int;
    if target == RPM_ACTIVE {
        // SAFETY: Supplier activation is synchronized by device links.
        error = unsafe { bindings::rust_helper_pm_runtime_get_suppliers(dev) };
        if error != 0 {
            target = RPM_SUSPENDED;
        }
    }

    let mut notify_parent = false;
    {
        let _lock = IrqLock::new(dev);
        let current = unsafe { bindings::rust_helper_pm_runtime_status(dev) };
        if current == target || parent.is_null() {
            // SAFETY: Runtime status and error are published under the lock.
            unsafe {
                bindings::rust_helper_pm_runtime_update_status(dev, target);
                if error == 0 {
                    bindings::rust_helper_pm_runtime_set_error(dev, 0);
                }
            }
        } else if target == RPM_SUSPENDED {
            // SAFETY: The parent child count is protected by its runtime-PM lock.
            unsafe { bindings::rust_helper_pm_runtime_parent_child_dec(parent) };
            notify_parent = !unsafe { bindings::rust_helper_pm_runtime_ignore_children(parent) };
            unsafe {
                bindings::rust_helper_pm_runtime_update_status(dev, target);
                if error == 0 {
                    bindings::rust_helper_pm_runtime_set_error(dev, 0);
                }
            }
        } else {
            // SAFETY: The helper preserves the parent/child nested lock order.
            error = unsafe { bindings::rust_helper_pm_runtime_set_active_parent(dev, parent) };
            if error != 0 {
                // SAFETY: The error helper only logs while the lock is held.
                unsafe { bindings::rust_helper_pm_runtime_error_parent_inactive(dev, parent) };
                target = RPM_SUSPENDED;
            } else {
                unsafe {
                    bindings::rust_helper_pm_runtime_update_status(dev, target);
                    if error == 0 {
                        bindings::rust_helper_pm_runtime_set_error(dev, 0);
                    }
                }
            }
        }
    }

    if notify_parent {
        // SAFETY: Parent idle work is queued after releasing the child lock.
        unsafe { bindings::rust_helper_pm_runtime_request_parent_idle(parent) };
    }
    if target == RPM_SUSPENDED {
        // SAFETY: Supplier references are dropped after the child lock is released.
        unsafe { bindings::rust_helper_pm_runtime_put_suppliers(dev) };
    }
    unsafe { pm_runtime_enable(dev) };
    error
}

fn pm_runtime_barrier_locked(dev: *mut Device) {
    // SAFETY: Timer and request state are protected by the runtime-PM lock.
    unsafe { bindings::rust_helper_pm_runtime_deactivate_timer(dev) };
    if unsafe { bindings::rust_helper_pm_runtime_request_pending(dev) } {
        unsafe { bindings::rust_helper_pm_runtime_set_request(dev, RPM_REQ_NONE) };
        unsafe { bindings::rust_helper_pm_runtime_unlock_irq(dev) };
        unsafe { bindings::rust_helper_pm_runtime_cancel_work(dev) };
        unsafe { bindings::rust_helper_pm_runtime_lock_irq(dev) };
        unsafe { bindings::rust_helper_pm_runtime_set_request_pending(dev, false) };
    }

    if unsafe { bindings::rust_helper_pm_runtime_status(dev) } == RPM_SUSPENDING
        || unsafe { bindings::rust_helper_pm_runtime_status(dev) } == RPM_RESUMING
        || unsafe { bindings::rust_helper_pm_runtime_idle_notification(dev) }
    {
        // SAFETY: The helper waits until all runtime operations complete.
        unsafe { bindings::rust_helper_pm_runtime_wait(dev, WAIT_BARRIER) };
    }
}

/// Flushes pending runtime PM work and waits for transitions.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_barrier(dev: *mut Device) {
    record(Stage::Barrier);
    // SAFETY: Prevent a new suspend while the barrier runs.
    unsafe { bindings::rust_helper_pm_runtime_usage_inc(dev) };
    {
        let _lock = IrqLock::new(dev);
        if unsafe { bindings::rust_helper_pm_runtime_request_pending(dev) }
            && unsafe { bindings::rust_helper_pm_runtime_request(dev) } == RPM_REQ_RESUME
        {
            rpm_resume_locked(dev, 0);
        }
        pm_runtime_barrier_locked(dev);
    }
    // SAFETY: Drop the temporary barrier reference after releasing the lock.
    unsafe { bindings::rust_helper_pm_runtime_usage_put_noidle(dev) };
}

/// Blocks runtime PM enabling after system resume.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_block_if_disabled(dev: *mut Device) -> bool {
    let _lock = IrqLock::new(dev);
    let ret = !unsafe { bindings::rust_helper_pm_runtime_enabled(dev) };
    if ret && unsafe { bindings::rust_helper_pm_runtime_last_status(dev) } == RPM_INVALID {
        // SAFETY: Last status is protected by the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_set_last_status(dev, RPM_BLOCKED) };
    }
    ret
}

/// Clears the runtime PM blocked marker.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_unblock(dev: *mut Device) {
    let _lock = IrqLock::new(dev);
    if unsafe { bindings::rust_helper_pm_runtime_last_status(dev) } == RPM_BLOCKED {
        // SAFETY: Last status is protected by the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_set_last_status(dev, RPM_INVALID) };
    }
}

/// Disables runtime PM and optionally wakes a pending resume.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn __pm_runtime_disable(dev: *mut Device, check_resume: bool) {
    record(Stage::Disable);
    let _lock = IrqLock::new(dev);
    let depth = unsafe { bindings::rust_helper_pm_runtime_disable_depth(dev) };
    if depth > 0 {
        // SAFETY: The nesting depth is protected by the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_set_disable_depth(dev, depth + 1) };
        return;
    }

    if check_resume
        && unsafe { bindings::rust_helper_pm_runtime_request_pending(dev) }
        && unsafe { bindings::rust_helper_pm_runtime_request(dev) } == RPM_REQ_RESUME
    {
        // SAFETY: Complete the pending resume before runtime PM is disabled.
        unsafe { bindings::rust_helper_pm_runtime_usage_inc(dev) };
        rpm_resume_locked(dev, 0);
        unsafe { bindings::rust_helper_pm_runtime_usage_put_noidle(dev) };
    }

    // SAFETY: Preserve time accounting before disabling runtime PM.
    unsafe { bindings::rust_helper_pm_runtime_update_accounting(dev) };
    unsafe { bindings::rust_helper_pm_runtime_set_disable_depth(dev, 1) };
    pm_runtime_barrier_locked(dev);
    let status = unsafe { bindings::rust_helper_pm_runtime_status(dev) };
    unsafe { bindings::rust_helper_pm_runtime_set_last_status(dev, status) };
}

/// Enables runtime PM for a device.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_enable(dev: *mut Device) {
    record(Stage::Enable);
    let _lock = IrqLock::new(dev);
    let depth = unsafe { bindings::rust_helper_pm_runtime_disable_depth(dev) };
    if depth == 0 {
        // SAFETY: The warning only observes a live device.
        unsafe { bindings::rust_helper_pm_runtime_warn_unbalanced_enable(dev) };
        return;
    }
    if depth > 1 {
        // SAFETY: The nesting depth is protected by the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_set_disable_depth(dev, depth - 1) };
        return;
    }

    if unsafe { bindings::rust_helper_pm_runtime_last_status(dev) } == RPM_BLOCKED {
        // SAFETY: The helper reports the blocked enable attempt.
        unsafe { bindings::rust_helper_pm_runtime_warn_blocked_enable(dev) };
    }
    unsafe {
        bindings::rust_helper_pm_runtime_set_last_status(dev, RPM_INVALID);
        bindings::rust_helper_pm_runtime_set_accounting_now(dev);
        bindings::rust_helper_pm_runtime_set_disable_depth(dev, 0);
    }
    if unsafe { bindings::rust_helper_pm_runtime_status(dev) } == RPM_SUSPENDED
        && !unsafe { bindings::rust_helper_pm_runtime_ignore_children(dev) }
        && unsafe { bindings::rust_helper_pm_runtime_child_count(dev) } > 0
    {
        // SAFETY: The warning only observes a live device.
        unsafe { bindings::rust_helper_pm_runtime_warn_active_children(dev) };
    }
}

/// Forbids runtime suspend by holding one usage reference.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_forbid(dev: *mut Device) {
    let _lock = IrqLock::new(dev);
    if !unsafe { bindings::rust_helper_pm_runtime_runtime_auto(dev) } {
        return;
    }
    unsafe {
        bindings::rust_helper_pm_runtime_set_runtime_auto(dev, false);
        bindings::rust_helper_pm_runtime_usage_inc(dev);
    }
    rpm_resume_locked(dev, 0);
}

/// Allows runtime suspend after a forbid operation.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_allow(dev: *mut Device) {
    let _lock = IrqLock::new(dev);
    if unsafe { bindings::rust_helper_pm_runtime_runtime_auto(dev) } {
        return;
    }
    unsafe { bindings::rust_helper_pm_runtime_set_runtime_auto(dev, true) };
    let ret = rpm_drop_usage_count(dev);
    if ret == 0 {
        rpm_idle_locked(dev, RPM_AUTO | RPM_ASYNC);
    } else if ret > 0 {
        unsafe { bindings::rust_helper_pm_runtime_trace_usage(dev, RPM_AUTO | RPM_ASYNC) };
    }
}

/// Marks a parent-managed device as having no runtime callbacks.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_no_callbacks(dev: *mut Device) {
    {
        let _lock = IrqLock::new(dev);
        // SAFETY: The callback flag is protected by the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_set_no_callbacks(dev, true) };
    }
    if unsafe { bindings::rust_helper_pm_runtime_device_registered(dev) } {
        // SAFETY: Sysfs removal runs after releasing the runtime-PM lock.
        unsafe { bindings::rust_helper_pm_runtime_remove_sysfs(dev) };
    }
}

/// Marks a device as safe for callbacks with interrupts disabled.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_irq_safe(dev: *mut Device) {
    let parent = unsafe { bindings::rust_helper_pm_runtime_parent(dev) };
    if !parent.is_null() {
        // SAFETY: Keep the parent active for the lifetime of the IRQ-safe child.
        unsafe { bindings::rust_helper_pm_runtime_get_sync(parent) };
    }
    let _lock = IrqLock::new(dev);
    unsafe { bindings::rust_helper_pm_runtime_set_irq_safe(dev, true) };
}

fn update_autosuspend(dev: *mut Device, old_delay: c_int, old_use: bool) {
    let delay = unsafe { bindings::rust_helper_pm_runtime_autosuspend_delay(dev) };
    if unsafe { bindings::rust_helper_pm_runtime_use_autosuspend(dev) } && delay < 0 {
        if !old_use || old_delay >= 0 {
            unsafe { bindings::rust_helper_pm_runtime_usage_inc(dev) };
            rpm_resume_locked(dev, 0);
        } else {
            unsafe { bindings::rust_helper_pm_runtime_trace_usage(dev, 0) };
        }
    } else {
        if old_use && old_delay < 0 {
            // SAFETY: Reverse the reference held by the previous negative delay.
            unsafe { bindings::rust_helper_pm_runtime_usage_dec(dev) };
        }
        rpm_idle_locked(dev, RPM_AUTO);
    }
}

/// Sets the autosuspend delay.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn pm_runtime_set_autosuspend_delay(dev: *mut Device, delay: c_int) {
    let _lock = IrqLock::new(dev);
    let old_delay = unsafe { bindings::rust_helper_pm_runtime_autosuspend_delay(dev) };
    let old_use = unsafe { bindings::rust_helper_pm_runtime_use_autosuspend(dev) };
    unsafe { bindings::rust_helper_pm_runtime_set_autosuspend_delay(dev, delay) };
    update_autosuspend(dev, old_delay, old_use);
}

/// Selects or clears autosuspend.
///
/// # Safety
///
/// `dev` must be a live device with initialized runtime-PM fields.
#[no_mangle]
unsafe extern "C" fn __pm_runtime_use_autosuspend(dev: *mut Device, use_autosuspend: bool) {
    let _lock = IrqLock::new(dev);
    let old_delay = unsafe { bindings::rust_helper_pm_runtime_autosuspend_delay(dev) };
    let old_use = unsafe { bindings::rust_helper_pm_runtime_use_autosuspend(dev) };
    unsafe { bindings::rust_helper_pm_runtime_set_use_autosuspend(dev, use_autosuspend) };
    update_autosuspend(dev, old_delay, old_use);
}

#[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_pm_runtime_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_pm_runtime_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_PM_RUNTIME_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_pm_runtime_test_observe_concurrent() {
    record(Stage::Concurrent);
}
