// SPDX-License-Identifier: GPL-2.0-only

//! Native timer tick broadcast state.
//!
//! Rust owns broadcast device installation and replacement, periodic and
//! oneshot mode transitions, per-CPU enter and exit decisions, suspend and
//! resume ordering, offline mask cleanup, and hotplug tick handoff. C retains
//! the static broadcast device and mask layouts, raw locking, clockevent
//! operations, callback implementations, hrtimer broadcast mechanics, and the
//! complete fallback.

use crate::bindings;
use core::ffi::{c_int, c_uint};
#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type EventDevice = bindings::clock_event_device;

const TICKDEV_MODE_PERIODIC: c_uint = 0;
const TICKDEV_MODE_ONESHOT: c_uint = 1;

const TICK_BROADCAST_OFF: c_uint = bindings::tick_broadcast_mode_TICK_BROADCAST_OFF;
const TICK_BROADCAST_ON: c_uint = bindings::tick_broadcast_mode_TICK_BROADCAST_ON;
const TICK_BROADCAST_FORCE: c_uint = bindings::tick_broadcast_mode_TICK_BROADCAST_FORCE;
const TICK_BROADCAST_ENTER: c_uint = bindings::tick_broadcast_state_TICK_BROADCAST_ENTER;

const FEAT_DUMMY: c_uint = bindings::CLOCK_EVT_FEAT_DUMMY;
const FEAT_PERCPU: c_uint = bindings::CLOCK_EVT_FEAT_PERCPU;
const FEAT_C3STOP: c_uint = bindings::CLOCK_EVT_FEAT_C3STOP;
const FEAT_ONESHOT: c_uint = bindings::CLOCK_EVT_FEAT_ONESHOT;
const FEAT_HRTIMER: c_uint = bindings::CLOCK_EVT_FEAT_HRTIMER;

const KTIME_MAX: i64 = i64::MAX;

#[derive(Clone, Copy)]
enum Stage {
    Install = 0,
    UsesBroadcast = 1,
    Control = 2,
    SuspendResume = 3,
    OneshotEnter = 4,
    OneshotExit = 5,
    Hotplug = 6,
    Handler = 7,
    Query = 8,
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_TICK_BROADCAST_STAGE_COUNT as usize;
#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() {
    #[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

fn features(dev: *mut EventDevice) -> c_uint {
    // SAFETY: The caller supplies a live clockevent device.
    unsafe { bindings::rust_helper_clockevent_features(dev) }
}

fn functional(dev: *mut EventDevice) -> bool {
    // SAFETY: The caller supplies a live clockevent device.
    unsafe { bindings::rust_helper_clockevent_functional(dev) }
}

fn mode() -> c_uint {
    // SAFETY: This helper reads initialized broadcast state.
    unsafe { bindings::rust_helper_tick_broadcast_mode() }
}

fn broadcast_device() -> *mut EventDevice {
    // SAFETY: This helper reads initialized broadcast state.
    unsafe { bindings::rust_helper_tick_broadcast_device() }
}

fn mask_empty() -> bool {
    // SAFETY: This helper reads the initialized broadcast mask.
    unsafe { bindings::rust_helper_tick_broadcast_mask_empty() }
}

fn current_cpu() -> c_uint {
    // SAFETY: This helper reads the current CPU identifier.
    unsafe { bindings::rust_helper_tick_current_cpu() }
}

fn check_device(curdev: *mut EventDevice, newdev: *mut EventDevice) -> bool {
    let new_features = features(newdev);
    if new_features & (FEAT_DUMMY | FEAT_PERCPU | FEAT_C3STOP) != 0 {
        return false;
    }

    // SAFETY: The helper reads initialized broadcast mode.
    if unsafe { bindings::rust_helper_tick_broadcast_mode() } == TICKDEV_MODE_ONESHOT
        && new_features & FEAT_ONESHOT == 0
    {
        return false;
    }

    if curdev.is_null() {
        return true;
    }

    // SAFETY: Both devices are live.
    (unsafe { bindings::rust_helper_clockevent_rating(newdev) })
        // SAFETY: The current device is live.
        > unsafe { bindings::rust_helper_clockevent_rating(curdev) }
}

fn needs_cpu(bc: *mut EventDevice, cpu: c_uint) -> c_int {
    if features(bc) & FEAT_HRTIMER == 0 {
        return 0;
    }
    // SAFETY: The caller supplies a live broadcast device.
    if unsafe { bindings::rust_helper_clockevent_next_event(bc) } == KTIME_MAX {
        return 0;
    }
    // SAFETY: The caller supplies a live broadcast device.
    if unsafe { bindings::rust_helper_clockevent_bound_on(bc) } == cpu as c_int {
        -16
    } else {
        0
    }
}

fn set_event(bc: *mut EventDevice, cpu: c_uint, expires: i64) {
    // SAFETY: The caller supplies live broadcast state.
    unsafe { bindings::rust_helper_tick_broadcast_set_event(bc, cpu as c_int, expires) };
}

fn shutdown_local(bc: *mut EventDevice, dev: *mut EventDevice, cpu: c_uint) {
    if features(bc) & FEAT_HRTIMER != 0 {
        if needs_cpu(bc, cpu) != 0 {
            return;
        }
        // SAFETY: Both devices are live.
        if (unsafe { bindings::rust_helper_clockevent_next_event(dev) })
            // SAFETY: Broadcast device is live.
            < unsafe { bindings::rust_helper_clockevent_next_event(bc) }
        {
            return;
        }
    }

    // SAFETY: The caller supplies a live local device.
    unsafe { bindings::rust_helper_clockevents_switch_shutdown(dev) };
}

/// Installs or replaces one broadcast clockevent device.
///
/// # Safety
///
/// `dev` must remain live for the duration of the call.
#[no_mangle]
unsafe extern "C" fn tick_install_broadcast_device(dev: *mut EventDevice, cpu: c_int) {
    record(Stage::Install);
    if fail_requested(Stage::Install) {
        failure();
        return;
    }

    // SAFETY: This helper acquires the broadcast raw spinlock.
    let flags = unsafe { bindings::rust_helper_tick_broadcast_lock_irqsave() };
    // SAFETY: The helper exchanges a live clockevent device.
    if unsafe { bindings::rust_helper_tick_set_oneshot_wakeup_device(dev, cpu) } {
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
        return;
    }

    // SAFETY: The helper reads the current broadcast device.
    let cur = unsafe { bindings::rust_helper_tick_broadcast_device() };
    if !check_device(cur, dev) {
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
        return;
    }

    // SAFETY: The helper obtains the module reference used below.
    if !unsafe { bindings::rust_helper_tick_module_get((*dev).owner) } {
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
        return;
    }

    // SAFETY: Both devices are live and the exchange runs under the lock.
    unsafe { bindings::rust_helper_clockevents_exchange(cur, dev) };
    if !cur.is_null() {
        // SAFETY: The replaced device is live.
        unsafe { bindings::rust_helper_clockevent_handler_noop(cur) };
    }
    // SAFETY: The new device is live and remains owned by the broadcast state.
    unsafe { bindings::rust_helper_tick_broadcast_device_set(dev) };
    if !mask_empty() {
        // SAFETY: The replacement device is live.
        unsafe { bindings::rust_helper_tick_broadcast_start_periodic(dev) };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };

    if !cur.is_null() {
        // SAFETY: The old device remains live after the exchange.
        unsafe { bindings::rust_helper_tick_module_put((*cur).owner) };
    }

    if features(dev) & FEAT_ONESHOT == 0 {
        return;
    }

    #[cfg(CONFIG_TICK_ONESHOT)]
    {
        // SAFETY: The installed device remains live.
        if unsafe { tick_broadcast_oneshot_active() } != 0 {
            // SAFETY: The installed device remains live.
            unsafe { tick_broadcast_switch_to_oneshot() };
        } else {
            // SAFETY: The helper notifies all CPUs about the new device.
            unsafe { bindings::rust_helper_tick_clock_notify() };
        }
    }
}

/// Returns whether one device is the selected broadcast device.
///
/// # Safety
///
/// `dev` must be null or point to a live clockevent device.
#[no_mangle]
unsafe extern "C" fn tick_is_broadcast_device(dev: *mut EventDevice) -> c_int {
    record(Stage::Query);
    c_int::from(!dev.is_null() && broadcast_device() == dev)
}

/// Updates the frequency of the selected broadcast device.
///
/// # Safety
///
/// `dev` must point to a live clockevent device.
#[no_mangle]
unsafe extern "C" fn tick_broadcast_update_freq(dev: *mut EventDevice, freq: u32) -> c_int {
    // SAFETY: The caller supplies a live clockevent device.
    if unsafe { tick_is_broadcast_device(dev) } == 0 {
        return -19;
    }

    // SAFETY: The helper acquires the broadcast raw spinlock.
    unsafe { bindings::rust_helper_tick_broadcast_lock() };
    // SAFETY: The selected device is live.
    let ret = unsafe { bindings::rust_helper_clockevents_update_freq(dev, freq) };
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock() };
    ret
}

/// Selects the periodic handler for one CPU clockevent device.
///
/// # Safety
///
/// `dev` must remain live during the call.
#[no_mangle]
unsafe extern "C" fn tick_set_periodic_handler(dev: *mut EventDevice, broadcast: c_int) {
    record(Stage::Handler);
    if broadcast == 0 {
        // SAFETY: The caller supplies a live device and callback.
        unsafe { bindings::rust_helper_clockevent_handler_periodic(dev) };
    } else {
        // SAFETY: The caller supplies a live device and callback.
        unsafe { bindings::rust_helper_clockevent_handler_periodic_broadcast(dev) };
    }
}

/// Configures one CPU device to use or stop using broadcast ticks.
///
/// # Safety
///
/// `dev` must remain live during the call.
#[no_mangle]
unsafe extern "C" fn tick_device_uses_broadcast(dev: *mut EventDevice, cpu: c_int) -> c_int {
    record(Stage::UsesBroadcast);
    // SAFETY: This helper acquires the broadcast raw spinlock.
    let flags = unsafe { bindings::rust_helper_tick_broadcast_lock_irqsave() };
    let bc = broadcast_device();
    let mut ret = 0;

    if !functional(dev) {
        // SAFETY: The caller supplies a live device and callback.
        unsafe { bindings::rust_helper_clockevent_handler_periodic(dev) };
        // SAFETY: The device remains live under the lock.
        unsafe { bindings::rust_helper_clockevent_setup_broadcast(dev) };
        // SAFETY: The CPU identifier belongs to this device.
        unsafe { bindings::rust_helper_tick_broadcast_mask_set(cpu as c_uint) };
        if mode() == TICKDEV_MODE_PERIODIC {
            // SAFETY: The broadcast state is live under the lock.
            unsafe { bindings::rust_helper_tick_broadcast_start_periodic(bc) };
        } else {
            #[cfg(CONFIG_TICK_ONESHOT)]
            // SAFETY: The broadcast state is live under the lock.
            unsafe {
                bindings::rust_helper_tick_broadcast_setup_oneshot(bc, false)
            };
        }
        ret = 1;
    } else {
        if features(dev) & FEAT_C3STOP == 0 {
            // SAFETY: The CPU identifier belongs to this device.
            unsafe { bindings::rust_helper_tick_broadcast_mask_clear(cpu as c_uint) };
        } else {
            // SAFETY: The device remains live under the lock.
            unsafe { bindings::rust_helper_clockevent_setup_broadcast(dev) };
        }

        // SAFETY: The helper reads the initialized broadcast-on mask.
        if !unsafe { bindings::rust_helper_tick_broadcast_on_test(cpu as c_uint) } {
            // SAFETY: The CPU identifier belongs to this device.
            unsafe { bindings::rust_helper_tick_broadcast_mask_clear(cpu as c_uint) };
        }

        match mode() {
            TICKDEV_MODE_ONESHOT => {
                #[cfg(CONFIG_TICK_ONESHOT)]
                // SAFETY: The oneshot mask is initialized.
                unsafe {
                    bindings::rust_helper_tick_broadcast_clear_oneshot(cpu)
                };
            }
            TICKDEV_MODE_PERIODIC => {
                if mask_empty() && !bc.is_null() {
                    // SAFETY: The broadcast device is live.
                    unsafe { bindings::rust_helper_clockevents_shutdown(bc) };
                }
                if !bc.is_null() && features(bc) & FEAT_HRTIMER == 0 {
                    // SAFETY: The helper reads the initialized broadcast mask.
                    ret = c_int::from(unsafe {
                        bindings::rust_helper_tick_broadcast_mask_test(cpu as c_uint)
                    });
                }
            }
            _ => {}
        }
    }

    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
    ret
}

/// Delivers one broadcast event on the current CPU.
///
/// # Safety
///
/// The current CPU must have an initialized tick device and callback state.
#[no_mangle]
unsafe extern "C" fn tick_receive_broadcast() -> c_int {
    // SAFETY: The helper returns this CPU's live tick device.
    let td = unsafe { bindings::rust_helper_tick_this_device() };
    // SAFETY: The tick device is live.
    let dev = unsafe { bindings::rust_helper_tick_device_event(td) };
    if dev.is_null() {
        return -19;
    }
    // SAFETY: The local event device remains live.
    if !unsafe { bindings::rust_helper_clockevent_has_handler(dev) } {
        return -22;
    }
    // SAFETY: The local event device and callback are live.
    unsafe { bindings::rust_helper_clockevent_invoke_handler(dev) };
    0
}

/// Enables, disables, or forces periodic broadcast mode.
///
/// # Safety
///
/// The current CPU must have initialized tick broadcast mask state.
#[no_mangle]
unsafe extern "C" fn tick_broadcast_control(broadcast_mode: c_uint) {
    record(Stage::Control);
    if fail_requested(Stage::Control) {
        failure();
        return;
    }

    // SAFETY: This helper acquires the broadcast raw spinlock.
    let flags = unsafe { bindings::rust_helper_tick_broadcast_lock_irqsave() };
    // SAFETY: The helper returns this CPU's live tick device.
    let td = unsafe { bindings::rust_helper_tick_this_device() };
    // SAFETY: The tick device is live.
    let dev = unsafe { bindings::rust_helper_tick_device_event(td) };
    if dev.is_null() || features(dev) & FEAT_C3STOP == 0 || !functional(dev) {
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
        return;
    }

    let cpu = current_cpu();
    let bc = broadcast_device();
    let bc_stopped = mask_empty();

    match broadcast_mode {
        TICK_BROADCAST_OFF => {
            // SAFETY: The helper reads initialized forced state.
            if unsafe { bindings::rust_helper_tick_broadcast_forced() } {
                // SAFETY: This releases the lock acquired above.
                unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
                return;
            }
            // SAFETY: The helper updates the initialized broadcast-on mask.
            unsafe { bindings::rust_helper_tick_broadcast_on_clear(cpu) };
            // SAFETY: The helper updates the initialized broadcast mask.
            if unsafe { bindings::rust_helper_tick_broadcast_mask_test_and_clear(cpu) }
                && mode() == TICKDEV_MODE_PERIODIC
            {
                // SAFETY: The local device is live.
                unsafe { bindings::rust_helper_tick_broadcast_start_periodic(dev) };
            }
        }
        TICK_BROADCAST_ON | TICK_BROADCAST_FORCE => {
            if broadcast_mode == TICK_BROADCAST_FORCE {
                // SAFETY: The helper updates initialized forced state.
                unsafe { bindings::rust_helper_tick_broadcast_forced_set(true) };
            }
            // SAFETY: The helper updates the initialized broadcast-on mask.
            unsafe { bindings::rust_helper_tick_broadcast_on_set(cpu) };
            // SAFETY: The helper updates the initialized broadcast mask.
            if !unsafe { bindings::rust_helper_tick_broadcast_mask_test_and_set(cpu) }
                && !bc.is_null()
                && features(bc) & FEAT_HRTIMER == 0
                && mode() == TICKDEV_MODE_PERIODIC
            {
                // SAFETY: The local device is live.
                unsafe { bindings::rust_helper_clockevents_shutdown(dev) };
            }
        }
        _ => {}
    }

    if !bc.is_null() {
        if mask_empty() {
            if !bc_stopped {
                // SAFETY: The broadcast device is live.
                unsafe { bindings::rust_helper_clockevents_shutdown(bc) };
            }
        } else if bc_stopped {
            if mode() == TICKDEV_MODE_PERIODIC {
                // SAFETY: The broadcast device is live.
                unsafe { bindings::rust_helper_tick_broadcast_start_periodic(bc) };
            } else {
                #[cfg(CONFIG_TICK_ONESHOT)]
                // SAFETY: The broadcast device is live.
                unsafe {
                    bindings::rust_helper_tick_broadcast_setup_oneshot(bc, false)
                };
            }
        }
    }

    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
}

/// Suspends the selected broadcast device.
///
/// # Safety
///
/// The broadcast state and selected device must remain live during the call.
#[no_mangle]
unsafe extern "C" fn tick_suspend_broadcast() {
    record(Stage::SuspendResume);
    // SAFETY: This helper acquires the broadcast raw spinlock.
    let flags = unsafe { bindings::rust_helper_tick_broadcast_lock_irqsave() };
    let bc = broadcast_device();
    if !bc.is_null() {
        // SAFETY: The broadcast device is live.
        unsafe { bindings::rust_helper_clockevents_shutdown(bc) };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
}

/// Returns whether the resuming CPU needs periodic broadcast handling.
///
/// # Safety
///
/// The current CPU and broadcast mask state must be initialized.
#[no_mangle]
unsafe extern "C" fn tick_resume_check_broadcast() -> bool {
    record(Stage::SuspendResume);
    if mode() == TICKDEV_MODE_ONESHOT {
        return false;
    }
    // SAFETY: The helper reads the initialized broadcast mask.
    unsafe { bindings::rust_helper_tick_broadcast_mask_test(current_cpu()) }
}

/// Resumes the selected broadcast device and its active mode.
///
/// # Safety
///
/// The broadcast state and selected device must remain live during the call.
#[no_mangle]
unsafe extern "C" fn tick_resume_broadcast() {
    record(Stage::SuspendResume);
    // SAFETY: This helper acquires the broadcast raw spinlock.
    let flags = unsafe { bindings::rust_helper_tick_broadcast_lock_irqsave() };
    let bc = broadcast_device();
    if !bc.is_null() {
        // SAFETY: The broadcast device is live.
        unsafe { bindings::rust_helper_clockevents_tick_resume(bc) };
        match mode() {
            TICKDEV_MODE_PERIODIC => {
                if !mask_empty() {
                    // SAFETY: The broadcast device is live.
                    unsafe { bindings::rust_helper_tick_broadcast_start_periodic(bc) };
                }
            }
            TICKDEV_MODE_ONESHOT => {
                #[cfg(CONFIG_TICK_ONESHOT)]
                if !mask_empty() {
                    // SAFETY: The broadcast device is live.
                    unsafe { bindings::rust_helper_tick_broadcast_resume_oneshot(bc) };
                }
            }
            _ => {}
        }
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
}

#[cfg(CONFIG_TICK_ONESHOT)]
/// Reenables the local device after a oneshot broadcast wakeup.
///
/// # Safety
///
/// The current CPU tick device must be initialized and remain live.
#[no_mangle]
unsafe extern "C" fn tick_check_oneshot_broadcast_this_cpu() {
    let cpu = current_cpu();
    // SAFETY: The helper reads the initialized oneshot mask.
    if unsafe { bindings::rust_helper_tick_broadcast_oneshot_mask_test(cpu) } {
        // SAFETY: The helper returns this CPU's live tick device.
        let td = unsafe { bindings::rust_helper_tick_this_device() };
        // SAFETY: The tick device is live.
        if unsafe { bindings::rust_helper_tick_device_mode(td) } == TICKDEV_MODE_ONESHOT {
            // SAFETY: The tick device owns a live clockevent device.
            let dev = unsafe { bindings::rust_helper_tick_device_event(td) };
            // SAFETY: The local device is live.
            unsafe { bindings::rust_helper_clockevents_switch_oneshot(dev) };
        }
    }
}

#[cfg(CONFIG_TICK_ONESHOT)]
/// Handles the oneshot broadcast enter and exit paths.
///
/// # Safety
///
/// The current CPU tick device and all broadcast masks must be initialized.
#[no_mangle]
unsafe extern "C" fn __tick_broadcast_oneshot_control(state: c_uint) -> c_int {
    // SAFETY: The helper returns this CPU's live tick device.
    let td = unsafe { bindings::rust_helper_tick_this_device() };
    let cpu = current_cpu();

    // SAFETY: The helper applies the oneshot wakeup-device contract.
    if unsafe { bindings::rust_helper_tick_oneshot_wakeup_control(state, td, cpu as c_int) } == 0 {
        return 0;
    }

    record(Stage::OneshotEnter);
    if fail_requested(Stage::OneshotEnter) {
        failure();
        return -16;
    }

    if broadcast_device().is_null() {
        return -16;
    }

    // SAFETY: This helper acquires the broadcast raw spinlock.
    unsafe { bindings::rust_helper_tick_broadcast_lock() };
    let bc = broadcast_device();
    // SAFETY: The tick device is live.
    let dev = unsafe { bindings::rust_helper_tick_device_event(td) };
    let mut ret = 0;

    if state == TICK_BROADCAST_ENTER {
        ret = needs_cpu(bc, cpu);
        if ret == 0 {
            if mode() == TICKDEV_MODE_PERIODIC {
                if features(bc) & FEAT_HRTIMER != 0 {
                    ret = -16;
                }
            } else if
            // SAFETY: The oneshot mask is initialized.
            !unsafe {
                bindings::rust_helper_tick_broadcast_oneshot_mask_test_and_set(cpu)
            } {
                // SAFETY: The helper validates the initialized pending mask.
                unsafe { bindings::rust_helper_tick_broadcast_pending_mask_validate(cpu) };
                shutdown_local(bc, dev, cpu);

                // SAFETY: The force mask is initialized.
                if unsafe { bindings::rust_helper_tick_broadcast_force_mask_test(cpu) } {
                    ret = -16;
                } else {
                    // SAFETY: The local device is live.
                    let dev_next = unsafe { bindings::rust_helper_clockevent_next_event(dev) };
                    // SAFETY: The broadcast device is live.
                    let bc_next = unsafe { bindings::rust_helper_clockevent_next_event(bc) };

                    if dev_next < bc_next {
                        // SAFETY: The local device is live.
                        set_event(bc, cpu, unsafe {
                            bindings::rust_helper_clockevent_next_event(dev)
                        });
                        ret = needs_cpu(bc, cpu);
                        if ret != 0 {
                            // SAFETY: The oneshot mask is initialized.
                            unsafe {
                                bindings::rust_helper_tick_broadcast_oneshot_mask_clear(cpu);
                            }
                        }
                    }
                }
            }
        }
    } else {
        record(Stage::OneshotExit);
        // SAFETY: The oneshot mask is initialized.
        if unsafe { bindings::rust_helper_tick_broadcast_oneshot_mask_test_and_clear(cpu) } {
            // SAFETY: The local device is live.
            unsafe { bindings::rust_helper_clockevents_switch_oneshot(dev) };
            // SAFETY: The pending mask is initialized.
            if unsafe { bindings::rust_helper_tick_broadcast_pending_mask_test_and_clear(cpu) } {
                // SAFETY: This releases the lock acquired above.
                unsafe { bindings::rust_helper_tick_broadcast_unlock() };
                return ret;
            }
            // SAFETY: The local device is live.
            if unsafe { bindings::rust_helper_clockevent_next_event(dev) } == KTIME_MAX {
                // SAFETY: This releases the lock acquired above.
                unsafe { bindings::rust_helper_tick_broadcast_unlock() };
                return ret;
            }
            // SAFETY: The helper obtains current monotonic time.
            let now = unsafe { bindings::rust_helper_tick_broadcast_now() };
            // SAFETY: The local device is live.
            if unsafe { bindings::rust_helper_clockevent_next_event(dev) } <= now {
                // SAFETY: The force mask is initialized.
                unsafe { bindings::rust_helper_tick_broadcast_force_mask_set(cpu) };
            } else {
                // SAFETY: The local device is live and its expiry is in the future.
                unsafe {
                    bindings::rust_helper_tick_program_event(
                        bindings::rust_helper_clockevent_next_event(dev),
                        true,
                    )
                };
            }
        }
    }

    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock() };
    ret
}

#[cfg(CONFIG_TICK_ONESHOT)]
/// Switches the selected broadcast device to oneshot mode.
///
/// # Safety
///
/// The broadcast state and selected device must remain live during the call.
#[no_mangle]
unsafe extern "C" fn tick_broadcast_switch_to_oneshot() {
    record(Stage::OneshotEnter);
    if fail_requested(Stage::OneshotEnter) {
        failure();
        return;
    }

    // SAFETY: This helper acquires the broadcast raw spinlock.
    let flags = unsafe { bindings::rust_helper_tick_broadcast_lock_irqsave() };
    let oldmode = mode();
    // SAFETY: The helper updates initialized broadcast mode.
    unsafe { bindings::rust_helper_tick_broadcast_mode_set(TICKDEV_MODE_ONESHOT) };
    let bc = broadcast_device();
    if !bc.is_null() {
        // SAFETY: The broadcast device is live.
        unsafe {
            bindings::rust_helper_tick_broadcast_setup_oneshot(bc, oldmode == TICKDEV_MODE_PERIODIC)
        };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
}

#[cfg(CONFIG_HOTPLUG_CPU)]
/// Removes one offline CPU from every broadcast mask.
///
/// # Safety
///
/// The broadcast state and all mask state must be initialized.
#[no_mangle]
unsafe extern "C" fn tick_broadcast_offline(cpu: c_uint) {
    record(Stage::Hotplug);
    // SAFETY: This helper acquires the broadcast raw spinlock.
    unsafe { bindings::rust_helper_tick_broadcast_lock() };
    // SAFETY: The helpers update initialized broadcast masks.
    unsafe {
        bindings::rust_helper_tick_broadcast_mask_clear(cpu);
        bindings::rust_helper_tick_broadcast_on_clear(cpu);
    }
    #[cfg(CONFIG_TICK_ONESHOT)]
    // SAFETY: The helper clears initialized oneshot masks.
    unsafe {
        bindings::rust_helper_tick_broadcast_oneshot_offline(cpu)
    };

    if mode() == TICKDEV_MODE_PERIODIC {
        let bc = broadcast_device();
        if !bc.is_null() && mask_empty() {
            // SAFETY: The periodic broadcast device is live.
            unsafe { bindings::rust_helper_clockevents_shutdown(bc) };
        }
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock() };
}

#[cfg(all(CONFIG_HOTPLUG_CPU, CONFIG_TICK_ONESHOT))]
/// Moves a hrtimer broadcast assignment away from a dying CPU.
///
/// # Safety
///
/// The broadcast state and selected devices must remain live during the call.
#[no_mangle]
unsafe extern "C" fn hotplug_cpu__broadcast_tick_pull(deadcpu: c_int) {
    record(Stage::Hotplug);
    if fail_requested(Stage::Hotplug) {
        failure();
        return;
    }

    // SAFETY: This helper acquires the broadcast raw spinlock.
    let flags = unsafe { bindings::rust_helper_tick_broadcast_lock_irqsave() };
    let bc = broadcast_device();
    if !bc.is_null() && needs_cpu(bc, deadcpu as c_uint) != 0 {
        // SAFETY: The helper checks the initialized force mask.
        if unsafe { bindings::rust_helper_tick_broadcast_expired() } {
            let cpu = current_cpu();
            // SAFETY: The helper returns this CPU's live tick device.
            let td = unsafe { bindings::rust_helper_tick_this_device() };
            // SAFETY: The local tick device is live.
            let dev = unsafe { bindings::rust_helper_tick_device_event(td) };
            // SAFETY: The force mask is initialized and the local device is live.
            unsafe {
                bindings::rust_helper_tick_broadcast_force_mask_clear(cpu);
                bindings::rust_helper_tick_program_event(
                    bindings::rust_helper_clockevent_next_event(dev),
                    true,
                );
            }
        }

        // SAFETY: The broadcast device is live.
        unsafe { bindings::rust_helper_clockevent_next_event_forced_clear(bc) };
        // SAFETY: The broadcast device is live.
        unsafe {
            bindings::rust_helper_clockevents_program(
                bc,
                bindings::rust_helper_clockevent_next_event(bc),
                true,
            )
        };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_tick_broadcast_unlock_irqrestore(flags) };
}

#[cfg(CONFIG_TICK_ONESHOT)]
/// Returns whether broadcast state is in oneshot mode.
///
/// # Safety
///
/// The broadcast state must be initialized.
#[no_mangle]
unsafe extern "C" fn tick_broadcast_oneshot_active() -> c_int {
    record(Stage::Query);
    c_int::from(mode() == TICKDEV_MODE_ONESHOT)
}

#[cfg(CONFIG_TICK_ONESHOT)]
/// Returns whether the selected device supports oneshot mode.
///
/// # Safety
///
/// The broadcast state and selected device must remain live during the call.
#[no_mangle]
unsafe extern "C" fn tick_broadcast_oneshot_available() -> bool {
    let bc = broadcast_device();
    !bc.is_null() && features(bc) & FEAT_ONESHOT != 0
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn tick_broadcast_test_check_device(
    cur_features: c_uint,
    new_features: c_uint,
    test_mode: c_uint,
    has_current: bool,
    cur_rating: c_int,
    new_rating: c_int,
) -> bool {
    let _ = cur_features;
    if new_features & (FEAT_DUMMY | FEAT_PERCPU | FEAT_C3STOP) != 0 {
        return false;
    }
    if test_mode == TICKDEV_MODE_ONESHOT && new_features & FEAT_ONESHOT == 0 {
        return false;
    }
    !has_current || new_rating > cur_rating
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn tick_broadcast_test_control_action(
    test_mode: c_uint,
    forced: bool,
    in_mask: bool,
    _mask_test_and_set: bool,
    mask_test_and_clear: bool,
) -> c_uint {
    if test_mode != TICK_BROADCAST_OFF {
        return 1;
    }
    if forced {
        return 0;
    }
    if mask_test_and_clear {
        return 2;
    }
    if in_mask {
        return 3;
    }
    4
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn tick_broadcast_test_enter_action(
    test_mode: c_uint,
    hrtimer: bool,
    force: bool,
    local_earlier: bool,
    moved_to_local: bool,
) -> c_uint {
    if test_mode == TICKDEV_MODE_PERIODIC {
        return if hrtimer { 1 } else { 2 };
    }
    if force {
        return 1;
    }
    if local_earlier {
        return if moved_to_local { 3 } else { 2 };
    }
    0
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn tick_broadcast_test_exit_action(
    was_in_mask: bool,
    pending: bool,
    next_max: bool,
    expired: bool,
) -> c_uint {
    if !was_in_mask || pending || next_max {
        return 0;
    }
    if expired {
        2
    } else {
        3
    }
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn tick_broadcast_test_uses_broadcast_action(
    is_functional: bool,
    test_features: c_uint,
    test_mode: c_uint,
    on_mask: bool,
    hrtimer: bool,
) -> c_uint {
    let _ = test_features;
    if !is_functional {
        return 1;
    }
    if test_mode == TICKDEV_MODE_ONESHOT {
        return 2;
    }
    if test_mode != TICKDEV_MODE_PERIODIC {
        return 0;
    }
    if hrtimer {
        return 0;
    }
    if on_mask {
        3
    } else {
        4
    }
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn tick_broadcast_test_dead_cpu_pull(needs_cpu: bool, _expired: bool) -> bool {
    needs_cpu
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tick_broadcast_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tick_broadcast_test_count(stage: c_uint) -> c_uint {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tick_broadcast_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tick_broadcast_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_tick_broadcast_test_observe_all() {
    for stage in [
        Stage::Install,
        Stage::UsesBroadcast,
        Stage::Control,
        Stage::SuspendResume,
        Stage::OneshotEnter,
        Stage::OneshotExit,
        Stage::Hotplug,
        Stage::Handler,
        Stage::Query,
    ] {
        record(stage);
    }
}
