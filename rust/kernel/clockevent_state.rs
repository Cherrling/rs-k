// SPDX-License-Identifier: GPL-2.0-only

//! Native clock-event programming and replacement state.
//!
//! Rust directly defines clock-event conversion, state transitions,
//! shutdown, resume, event programming, minimum-delta retry, registration,
//! replacement, unbinding, frequency updates, exchange, suspend and resume,
//! and CPU offline cleanup. C retains the device and unbind layouts, raw
//! locks, lists, field access, callbacks, CPU and cpumask operations,
//! module references, time conversion, warnings, and logging.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::mem::MaybeUninit;
use core::ptr::null_mut;

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

use macros::export;

type Device = bindings::clock_event_device;
type Unbind = bindings::ce_unbind;

const STATE_DETACHED: c_int = bindings::clock_event_state_CLOCK_EVT_STATE_DETACHED as c_int;
const STATE_SHUTDOWN: c_int = bindings::clock_event_state_CLOCK_EVT_STATE_SHUTDOWN as c_int;
const STATE_PERIODIC: c_int = bindings::clock_event_state_CLOCK_EVT_STATE_PERIODIC as c_int;
const STATE_ONESHOT: c_int = bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT as c_int;
const STATE_ONESHOT_STOPPED: c_int =
    bindings::clock_event_state_CLOCK_EVT_STATE_ONESHOT_STOPPED as c_int;

const FEAT_PERIODIC: c_uint = bindings::CLOCK_EVT_FEAT_PERIODIC;
const FEAT_ONESHOT: c_uint = bindings::CLOCK_EVT_FEAT_ONESHOT;
const FEAT_COUPLED: c_uint = bindings::CLOCK_EVT_FEAT_CLOCKSOURCE_COUPLED;
const FEAT_DUMMY: c_uint = bindings::CLOCK_EVT_FEAT_DUMMY;
const FEAT_HRTIMER: c_uint = bindings::CLOCK_EVT_FEAT_HRTIMER;

const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const ENODEV: c_int = -(bindings::ENODEV as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOSYS: c_int = -(bindings::ENOSYS as c_int);
const ETIME: c_int = -(bindings::ETIME as c_int);

const KTIME_MAX: i64 = i64::MAX;
const UINT_MAX: u64 = u32::MAX as u64;
const MIN_DELTA_FLOOR: u64 = 5000;

#[cfg(CONFIG_GENERIC_CLOCKEVENTS_MIN_ADJUST)]
const MIN_DELTA_LIMIT: u64 = bindings::NSEC_PER_SEC as u64 / bindings::HZ as u64;

const REGISTER_WARN_MULTI: u32 = 1;
const REGISTER_SET_SINGLE: u32 = 2;
const REGISTER_WARN_ALL: u32 = 4;
const REGISTER_SET_POSSIBLE: u32 = 8;

const OFFLINE_SKIP: u32 = 0;
const OFFLINE_DELETE: u32 = 1;
const OFFLINE_WARN_DELETE: u32 = 2;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Delta2N = 1,
    SwitchState = 2,
    Shutdown = 3,
    TickResume = 4,
    ProgramEvent = 5,
    TryUnbind = 6,
    UnbindCallback = 7,
    Unbind = 8,
    UnbindDevice = 9,
    RegisterDevice = 10,
    ConfigAndRegister = 11,
    UpdateFreqInternal = 12,
    UpdateFreq = 13,
    HandleNoop = 14,
    ExchangeInternal = 15,
    ExchangeDevice = 16,
    Suspend = 17,
    Resume = 18,
    OfflineCpu = 19,
}

#[cfg_attr(not(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST), allow(dead_code))]
#[derive(Clone, Copy)]
enum Target {
    Device(*mut Device),
    Unbind(*mut Unbind),
    Global,
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 19;
#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(not(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST), allow(dead_code))]
fn test_active(target: Target) -> bool {
    #[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
    {
        match target {
            Target::Device(dev) => {
                // SAFETY: The control compares the pointer without access.
                unsafe { bindings::clockevent_state_test_active_device(dev) }
            }
            Target::Unbind(cu) => {
                // SAFETY: The control compares the pointer without access.
                unsafe { bindings::clockevent_state_test_active_unbind(cu) }
            }
            Target::Global => {
                // SAFETY: The KUnit control is serialized with tests.
                unsafe { bindings::clockevent_state_test_active_global() }
            }
        }
    }

    #[cfg(not(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST))]
    {
        let _ = target;
        false
    }
}

#[inline]
fn record(entry: Entry, stage: u32, target: Target) {
    #[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
    if test_active(target) {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST))]
    let _ = (entry, stage, target);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, target: Target) -> bool {
    #[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
    {
        if test_active(target)
            && FAIL_STAGE.load(Ordering::Relaxed) == stage
            && FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    #[cfg(not(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage, target);
        false
    }
}

#[inline]
fn check_entry(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_ENTRY, target);
    fail_point(entry, STAGE_ENTRY, target)
}

#[inline]
fn check_progress(entry: Entry, target: Target) -> bool {
    record(entry, STAGE_PROGRESS, target);
    fail_point(entry, STAGE_PROGRESS, target)
}

#[inline]
fn rollback(entry: Entry, target: Target) {
    record(entry, STAGE_ROLLBACK, target);
}

#[inline]
fn complete(entry: Entry, target: Target) {
    record(entry, STAGE_COMPLETE, target);
}

#[inline]
fn injected_result() -> c_int {
    EINVAL
}

fn register_action(has_mask: bool, multiple_cpus: bool, mask_is_all: bool) -> u32 {
    let mut action = 0;
    if !has_mask {
        if multiple_cpus {
            action |= REGISTER_WARN_MULTI;
        }
        action |= REGISTER_SET_SINGLE;
    }
    if mask_is_all {
        action |= REGISTER_WARN_ALL | REGISTER_SET_POSSIBLE;
    }
    action
}

fn unbind_action(detached: bool, current_device: bool) -> c_int {
    if detached {
        0
    } else if current_device {
        EAGAIN
    } else {
        EBUSY
    }
}

fn offline_action(in_cpumask: bool, single_cpu: bool, broadcast: bool, detached: bool) -> u32 {
    if !in_cpumask || !single_cpu || broadcast {
        return OFFLINE_SKIP;
    }
    if detached {
        OFFLINE_DELETE
    } else {
        OFFLINE_WARN_DELETE
    }
}

fn cycles_for_delta(delta: u64, mult: u32, shift: u32) -> c_ulong {
    let product = delta.wrapping_mul(u64::from(mult));
    let cycles = if shift >= 64 { 0 } else { product >> shift };
    cycles as c_ulong
}

/// Converts one device-tick latch through the retained device scale fields.
///
/// # Safety
///
/// `dev` must point to a live clock-event device.
unsafe fn delta2ns_internal(latch: c_ulong, dev: *mut Device, ismax: bool) -> u64 {
    // SAFETY: The caller supplies a live clock-event device.
    let shift = unsafe { bindings::rust_helper_clockevent_state_shift(dev) };
    let latch64 = latch as u64;
    let mut clc = if shift >= 64 {
        u64::MAX
    } else {
        let shifted = latch64 << shift;
        if (shifted >> shift) != latch64 {
            u64::MAX
        } else {
            shifted
        }
    };

    // SAFETY: The caller supplies a live clock-event device.
    let mut mult = unsafe { bindings::rust_helper_clockevent_state_mult(dev) };
    if mult == 0 {
        // SAFETY: The warning records the retained invalid scale once.
        unsafe { bindings::rust_helper_clockevent_state_warn_no_mult() };
        // SAFETY: The caller supplies a live clock-event device.
        unsafe { bindings::rust_helper_clockevent_state_mult_set(dev, 1) };
        mult = 1;
    }

    let rnd = u64::from(mult) - 1;
    let scale = if shift >= 64 { u64::MAX } else { 1u64 << shift };
    if u64::MAX - clc > rnd && (!ismax || u64::from(mult) <= scale) {
        clc += rnd;
    }

    let delta = clc / u64::from(mult);
    if delta > 1000 {
        delta
    } else {
        1000
    }
}

/// Runs one validated state callback sequence without a public entry hook.
///
/// # Safety
///
/// `dev` must point to a live clock-event device with interrupts disabled.
unsafe fn switch_state_internal(dev: *mut Device, state: c_int) -> c_int {
    // SAFETY: The caller supplies a live clock-event device.
    let features = unsafe { bindings::rust_helper_clockevent_state_features(dev) };
    if features & FEAT_DUMMY != 0 {
        return 0;
    }

    // SAFETY: The caller supplies a live clock-event device.
    unsafe {
        bindings::rust_helper_clockevent_state_next_event_forced_set(dev, 0);
    }

    let mut called = false;
    let ret = match state {
        STATE_DETACHED | STATE_SHUTDOWN => {
            // SAFETY: The caller supplies a live clock-event device.
            unsafe {
                bindings::rust_helper_clockevent_state_call_set_state_shutdown(dev, &mut called)
            }
        }
        STATE_PERIODIC => {
            if features & FEAT_PERIODIC == 0 {
                return ENOSYS;
            }
            // SAFETY: The caller supplies a live clock-event device.
            unsafe {
                bindings::rust_helper_clockevent_state_call_set_state_periodic(dev, &mut called)
            }
        }
        STATE_ONESHOT => {
            if features & FEAT_ONESHOT == 0 {
                return ENOSYS;
            }
            // SAFETY: The caller supplies a live clock-event device.
            unsafe {
                bindings::rust_helper_clockevent_state_call_set_state_oneshot(dev, &mut called)
            }
        }
        STATE_ONESHOT_STOPPED => {
            // SAFETY: The caller supplies a live clock-event device.
            let current = unsafe { bindings::rust_helper_clockevent_state_get_state(dev) };
            if current != STATE_ONESHOT {
                // SAFETY: The state violation is the documented warning case.
                unsafe {
                    bindings::rust_helper_clockevent_state_warn_invalid_oneshot_stopped(current);
                }
                return EINVAL;
            }
            // SAFETY: The caller supplies a live clock-event device.
            let callback_ret = unsafe {
                bindings::rust_helper_clockevent_state_call_set_state_oneshot_stopped(
                    dev,
                    &mut called,
                )
            };
            if !called {
                return ENOSYS;
            }
            return callback_ret;
        }
        _ => return ENOSYS,
    };

    if called {
        ret
    } else {
        0
    }
}

/// Applies the public state transition and final scale repair.
///
/// # Safety
///
/// `dev` must point to a live clock-event device with interrupts disabled.
unsafe fn switch_state_impl(dev: *mut Device, state: c_int) {
    // SAFETY: The caller supplies a live clock-event device.
    if unsafe { bindings::rust_helper_clockevent_state_get_state(dev) } == state {
        return;
    }

    // SAFETY: The caller supplies a live clock-event device.
    if unsafe { switch_state_internal(dev, state) } != 0 {
        return;
    }

    // SAFETY: The caller supplies a live clock-event device.
    unsafe { bindings::rust_helper_clockevent_state_set_state(dev, state) };
    if state == STATE_ONESHOT {
        // SAFETY: The caller supplies a live clock-event device.
        if unsafe { bindings::rust_helper_clockevent_state_mult(dev) } == 0 {
            // SAFETY: The warning records the invalid oneshot scale once.
            unsafe { bindings::rust_helper_clockevent_state_warn_no_mult() };
            // SAFETY: The caller supplies a live clock-event device.
            unsafe {
                bindings::rust_helper_clockevent_state_mult_set(dev, 1);
            }
        }
    }
}

/// Shuts down a live clock-event device without a public entry hook.
///
/// # Safety
///
/// `dev` must point to a live clock-event device with interrupts disabled.
unsafe fn shutdown_impl(dev: *mut Device) {
    // SAFETY: The caller supplies a live clock-event device.
    unsafe { switch_state_impl(dev, STATE_SHUTDOWN) };
    // SAFETY: The caller supplies a live clock-event device.
    unsafe {
        bindings::rust_helper_clockevent_state_next_event_set(dev, KTIME_MAX);
        bindings::rust_helper_clockevent_state_next_event_forced_set(dev, 0);
    }
}

#[cfg(CONFIG_GENERIC_CLOCKEVENTS_MIN_ADJUST)]
/// Raises the minimum programming delta through the retained limit policy.
///
/// # Safety
///
/// `dev` must point to a live clock-event device.
unsafe fn increase_min_delta(dev: *mut Device) -> c_int {
    // SAFETY: The caller supplies a live clock-event device.
    let mut delta = unsafe { bindings::rust_helper_clockevent_state_min_delta_ns(dev) };
    if delta >= MIN_DELTA_LIMIT {
        // SAFETY: The retained diagnostic reports the exhausted retry limit.
        unsafe { bindings::rust_helper_clockevent_state_log_give_up() };
        // SAFETY: The caller supplies a live clock-event device.
        unsafe {
            bindings::rust_helper_clockevent_state_next_event_set(dev, KTIME_MAX);
        }
        return ETIME;
    }

    if delta < MIN_DELTA_FLOOR {
        delta = MIN_DELTA_FLOOR;
    } else {
        delta += delta >> 1;
    }
    if delta > MIN_DELTA_LIMIT {
        delta = MIN_DELTA_LIMIT;
    }

    // SAFETY: The caller supplies a live clock-event device.
    unsafe {
        bindings::rust_helper_clockevent_state_min_delta_ns_set(dev, delta);
        bindings::rust_helper_clockevent_state_log_min_delta(dev);
    }
    0
}

/// Programs the event device at the current minimum retry delay.
///
/// # Safety
///
/// `dev` must point to a live event device with an unlocked scale.
unsafe fn program_min_delta(dev: *mut Device) -> c_int {
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_MIN_ADJUST)]
    {
        let mut attempts = 0u32;
        loop {
            // SAFETY: The caller supplies a live event device.
            let delta = unsafe { bindings::rust_helper_clockevent_state_min_delta_ns(dev) };
            // SAFETY: The caller supplies a live event device.
            let next = unsafe { bindings::rust_helper_clockevent_state_now_add_ns(delta) };
            // SAFETY: The caller supplies a live event device.
            unsafe {
                bindings::rust_helper_clockevent_state_next_event_set(dev, next);
            }
            // SAFETY: The caller supplies a live event device.
            if unsafe { bindings::rust_helper_clockevent_state_get_state(dev) } == STATE_SHUTDOWN {
                return 0;
            }
            // SAFETY: The caller supplies a live event device.
            unsafe {
                bindings::rust_helper_clockevent_state_retries_increment(dev);
            }
            // SAFETY: The caller supplies a live event device.
            let shift = unsafe { bindings::rust_helper_clockevent_state_shift(dev) };
            // SAFETY: The caller supplies a live event device.
            let mult = unsafe { bindings::rust_helper_clockevent_state_mult(dev) };
            // SAFETY: The caller supplies a live event device.
            if unsafe {
                bindings::rust_helper_clockevent_state_call_set_next_event(
                    dev,
                    cycles_for_delta(delta, mult, shift),
                )
            } == 0
            {
                return 0;
            }

            attempts += 1;
            if attempts > 2 {
                // SAFETY: The caller supplies a live event device.
                if unsafe { increase_min_delta(dev) } != 0 {
                    return ETIME;
                }
                attempts = 0;
            }
        }
    }

    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_MIN_ADJUST))]
    {
        let mut delta: i64 = 0;
        for _ in 0..10 {
            // SAFETY: The caller supplies a live event device.
            let step = unsafe { bindings::rust_helper_clockevent_state_min_delta_ns(dev) };
            delta = delta.wrapping_add(step as i64);
            // SAFETY: The caller supplies a live event device.
            let next = unsafe { bindings::rust_helper_clockevent_state_now_add_ns(delta as u64) };
            // SAFETY: The caller supplies a live event device.
            unsafe {
                bindings::rust_helper_clockevent_state_next_event_set(dev, next);
            }
            // SAFETY: The caller supplies a live event device.
            if unsafe { bindings::rust_helper_clockevent_state_get_state(dev) } == STATE_SHUTDOWN {
                return 0;
            }
            // SAFETY: The caller supplies a live event device.
            unsafe {
                bindings::rust_helper_clockevent_state_retries_increment(dev);
            }
            // SAFETY: The caller supplies a live event device.
            let shift = unsafe { bindings::rust_helper_clockevent_state_shift(dev) };
            // SAFETY: The caller supplies a live event device.
            let mult = unsafe { bindings::rust_helper_clockevent_state_mult(dev) };
            // SAFETY: The caller supplies a live event device.
            if unsafe {
                bindings::rust_helper_clockevent_state_call_set_next_event(
                    dev,
                    cycles_for_delta(delta as u64, mult, shift),
                )
            } == 0
            {
                return 0;
            }
        }
        ETIME
    }
}

/// Programs an absolute expiry or performs the forced minimum-delay retry.
///
/// # Safety
///
/// `dev` must point to a live clock-event device.
unsafe fn program_event_impl(dev: *mut Device, expires: i64, force: bool) -> c_int {
    if expires < 0 {
        // SAFETY: The negative expiry is the retained warning case.
        unsafe { bindings::rust_helper_clockevent_state_warn_negative_expiry() };
        return ETIME;
    }

    // SAFETY: The caller supplies a live clock-event device.
    unsafe {
        bindings::rust_helper_clockevent_state_next_event_set(dev, expires);
    }
    // SAFETY: The caller supplies a live clock-event device.
    let state = unsafe { bindings::rust_helper_clockevent_state_get_state(dev) };
    if state == STATE_SHUTDOWN {
        return 0;
    }
    if state != STATE_ONESHOT {
        // SAFETY: The invalid state is the retained warning case.
        unsafe {
            bindings::rust_helper_clockevent_state_warn_not_oneshot(state);
        }
    }

    // SAFETY: The caller supplies a live clock-event device.
    let features = unsafe { bindings::rust_helper_clockevent_state_features(dev) };
    if features & FEAT_HRTIMER != 0 {
        // SAFETY: The caller supplies a live clock-event device.
        return unsafe { bindings::rust_helper_clockevent_state_call_set_next_ktime(dev, expires) };
    }
    if features & FEAT_COUPLED != 0 {
        // SAFETY: The caller supplies a live clock-event device.
        if unsafe { bindings::rust_helper_clockevent_state_program_coupled(dev, expires) } {
            return 0;
        }
    }

    // SAFETY: The caller supplies a live clock-event device.
    let mut delta = unsafe { bindings::rust_helper_clockevent_state_delta_from_now(expires) };
    if delta <= 0 && !force {
        return ETIME;
    }

    // SAFETY: The caller supplies a live clock-event device.
    let min_delta = unsafe { bindings::rust_helper_clockevent_state_min_delta_ns(dev) };
    if delta > min_delta as i64 {
        // SAFETY: The caller supplies a live clock-event device.
        let max_delta = unsafe { bindings::rust_helper_clockevent_state_max_delta_ns(dev) };
        delta = core::cmp::min(delta, max_delta as i64);
        // SAFETY: The caller supplies a live clock-event device.
        let shift = unsafe { bindings::rust_helper_clockevent_state_shift(dev) };
        // SAFETY: The caller supplies a live clock-event device.
        let mult = unsafe { bindings::rust_helper_clockevent_state_mult(dev) };
        // SAFETY: The callback belongs to the live event device.
        if unsafe {
            bindings::rust_helper_clockevent_state_call_set_next_event(
                dev,
                cycles_for_delta(delta as u64, mult, shift),
            )
        } == 0
        {
            // SAFETY: The caller supplies a live clock-event device.
            unsafe {
                bindings::rust_helper_clockevent_state_next_event_forced_set(dev, 0);
            }
            return 0;
        }
    }

    // SAFETY: The caller supplies a live clock-event device.
    if unsafe { bindings::rust_helper_clockevent_state_next_event_forced(dev) } != 0 {
        return 0;
    }

    // SAFETY: The caller supplies a live clock-event device.
    let min_delta_ticks = unsafe { bindings::rust_helper_clockevent_state_min_delta_ticks(dev) };
    // SAFETY: The callback belongs to the live event device.
    if unsafe { bindings::rust_helper_clockevent_state_call_set_next_event(dev, min_delta_ticks) }
        != 0
    {
        // SAFETY: The caller supplies a live clock-event device.
        if !force || unsafe { program_min_delta(dev) } != 0 {
            return ETIME;
        }
    }

    // SAFETY: The caller supplies a live clock-event device.
    unsafe {
        bindings::rust_helper_clockevent_state_next_event_forced_set(dev, 1);
    }
    0
}

/// Configures conversion fields and both bounded deltas.
///
/// # Safety
///
/// `dev` must point to a live event device.
unsafe fn config_impl(dev: *mut Device, freq: u32) {
    // SAFETY: The caller supplies a live clock-event device.
    let features = unsafe { bindings::rust_helper_clockevent_state_features(dev) };
    if features & FEAT_ONESHOT == 0 {
        return;
    }

    // SAFETY: The caller supplies a live clock-event device.
    let max_delta_ticks = unsafe { bindings::rust_helper_clockevent_state_max_delta_ticks(dev) };
    let mut sec = max_delta_ticks.checked_div(freq as c_ulong).unwrap_or(0) as u64;
    if sec == 0 {
        sec = 1;
    } else if sec > 600 && max_delta_ticks as u64 > UINT_MAX {
        sec = 600;
    }

    // SAFETY: The caller supplies a live clock-event device.
    unsafe {
        bindings::rust_helper_clockevent_state_calc_mult_shift(dev, freq, sec as u32);
    }
    // SAFETY: The caller supplies a live clock-event device.
    let min_ticks = unsafe { bindings::rust_helper_clockevent_state_min_delta_ticks(dev) };
    // SAFETY: The caller supplies a live clock-event device.
    let max_ticks = unsafe { bindings::rust_helper_clockevent_state_max_delta_ticks(dev) };
    // SAFETY: The caller supplies a live clock-event device.
    let min_ns = unsafe { delta2ns_internal(min_ticks, dev, false) };
    // SAFETY: The caller supplies a live clock-event device.
    let max_ns = unsafe { delta2ns_internal(max_ticks, dev, true) };
    // SAFETY: The caller supplies a live clock-event device.
    unsafe {
        bindings::rust_helper_clockevent_state_min_delta_ns_set(dev, min_ns);
        bindings::rust_helper_clockevent_state_max_delta_ns_set(dev, max_ns);
    }
}

/// Updates frequency and applies the resulting state callback.
///
/// # Safety
///
/// `dev` must point to a live clock-event device.
unsafe fn update_freq_internal(dev: *mut Device, freq: u32) -> c_int {
    // SAFETY: The caller supplies a live clock-event device.
    unsafe { config_impl(dev, freq) };

    // SAFETY: The caller supplies a live clock-event device.
    let state = unsafe { bindings::rust_helper_clockevent_state_get_state(dev) };
    if state == STATE_ONESHOT {
        // SAFETY: The caller supplies a live clock-event device.
        let next = unsafe { bindings::rust_helper_clockevent_state_next_event(dev) };
        // SAFETY: The caller supplies a live clock-event device.
        return unsafe { program_event_impl(dev, next, false) };
    }
    if state == STATE_PERIODIC {
        // SAFETY: The caller supplies a live clock-event device.
        return unsafe { switch_state_internal(dev, STATE_PERIODIC) };
    }
    0
}

/// Moves released devices back into the active list and notifies tick core.
///
/// # Safety
///
/// The caller must hold `clockevents_lock`.
unsafe fn notify_released_impl() {
    // SAFETY: The caller holds the global clockevent list lock.
    while !unsafe { bindings::rust_helper_clockevent_state_released_empty() } {
        // SAFETY: The lock protects the released list.
        let dev = unsafe { bindings::rust_helper_clockevent_state_released_first() };
        if dev.is_null() {
            return;
        }
        // SAFETY: The lock protects the device list link.
        unsafe {
            bindings::rust_helper_clockevent_state_list_move_devices(dev);
            bindings::tick_check_new_device(dev);
        }
    }
}

/// Selects and installs the best detached replacement device.
///
/// # Safety
///
/// The caller must hold `clockevents_lock`, and `ced` must be live.
unsafe fn replace_impl(ced: *mut Device) -> c_int {
    let mut newdev: *mut Device = null_mut();
    // SAFETY: The caller holds the global clockevent list lock.
    let mut dev = unsafe { bindings::rust_helper_clockevent_state_devices_first() };

    while !dev.is_null() {
        // SAFETY: The lock keeps the list and the next link live.
        let next = unsafe { bindings::rust_helper_clockevent_state_devices_next(dev) };
        // SAFETY: The list owns live clock-event devices.
        let detached =
            unsafe { bindings::rust_helper_clockevent_state_get_state(dev) } == STATE_DETACHED;
        if dev == ced || !detached {
            dev = next;
            continue;
        }
        // SAFETY: The caller holds the list lock and supplies live devices.
        if !unsafe { bindings::tick_check_replacement(newdev, dev) } {
            dev = next;
            continue;
        }
        // SAFETY: The caller holds the list lock and `dev` is live.
        if !unsafe { bindings::rust_helper_clockevent_state_module_get(dev) } {
            dev = next;
            continue;
        }
        if !newdev.is_null() {
            // SAFETY: `newdev` holds the prior successful module reference.
            unsafe {
                bindings::rust_helper_clockevent_state_module_put(newdev);
            }
        }
        newdev = dev;
        dev = next;
    }

    if newdev.is_null() {
        return EBUSY;
    }

    // SAFETY: `newdev` is a live detached device with one module reference.
    unsafe {
        bindings::tick_install_replacement(newdev);
    }
    // SAFETY: The caller holds the list lock and `ced` is live.
    unsafe {
        bindings::rust_helper_clockevent_state_list_del_init_device(ced);
    }
    0
}

/// Applies the locked unbind decision for one CPU.
///
/// # Safety
///
/// `ced` must be live and the caller must hold `clockevents_lock`.
unsafe fn try_unbind_impl(ced: *mut Device, cpu: u32) -> c_int {
    // SAFETY: The caller supplies a live clock-event device.
    let detached =
        unsafe { bindings::rust_helper_clockevent_state_get_state(ced) } == STATE_DETACHED;
    if detached {
        // SAFETY: The lock protects the device list link.
        unsafe {
            bindings::rust_helper_clockevent_state_list_del_init_device(ced);
        }
        return 0;
    }

    // SAFETY: The caller supplies a live CPU id for per-CPU tick state.
    let current = unsafe { bindings::rust_helper_clockevent_state_cpu_event_device(cpu) };
    unbind_action(false, ced == current)
}

/// Performs the per-CPU unbind callback under the raw list lock.
///
/// # Safety
///
/// `cu` must be initialized by the retained unbind helper.
unsafe fn unbind_callback_impl(cu: *mut Unbind) {
    // SAFETY: The caller holds no clockevent lock and `cu` is initialized.
    unsafe { bindings::rust_helper_clockevent_state_lock() };
    // SAFETY: `cu` contains a live device pointer.
    let dev = unsafe { bindings::rust_helper_clockevent_state_unbind_device(cu) };
    // SAFETY: Current CPU id is valid under the raw lock.
    let cpu = unsafe { bindings::rust_helper_clockevent_state_current_cpu() };
    // SAFETY: The raw lock protects the unbind decision.
    let mut result = unsafe { try_unbind_impl(dev, cpu) };
    if result == EAGAIN {
        // SAFETY: The caller holds the list lock.
        result = unsafe { replace_impl(dev) };
    }
    // SAFETY: `cu` is live and holds the callback result slot.
    unsafe {
        bindings::rust_helper_clockevent_state_unbind_result_set(cu, result);
        bindings::rust_helper_clockevent_state_unlock();
    }
}

/// Schedules the retained SMP trampoline and returns its result.
///
/// # Safety
///
/// `ced` must be live; `cpu` must be a valid CPU id.
unsafe fn unbind_impl(ced: *mut Device, cpu: c_int) -> c_int {
    let mut storage = MaybeUninit::<Unbind>::uninit();
    let cu = storage.as_mut_ptr();
    // SAFETY: The retained helper initializes the complete unbind layout.
    unsafe {
        bindings::rust_helper_clockevent_state_unbind_init(cu, ced);
        bindings::rust_helper_clockevent_state_call_unbind_on_cpu(cpu, cu);
    }
    // SAFETY: The call completed before the result read.
    unsafe { bindings::rust_helper_clockevent_state_unbind_result(cu) }
}

/// Performs the complete device registration sequence.
///
/// # Safety
///
/// `dev` must point to a live, unpublished clock-event device.
unsafe fn register_device_impl(dev: *mut Device) {
    // SAFETY: The caller supplies a live device.
    unsafe { bindings::rust_helper_clockevent_state_set_state(dev, STATE_DETACHED) };

    // SAFETY: The caller supplies a live device.
    let mask = unsafe { bindings::rust_helper_clockevent_state_device_cpumask(dev) };
    // SAFETY: The value is used only as a retained mask pointer.
    let all_mask = unsafe { bindings::rust_helper_clockevent_state_all_cpus_mask() };
    // SAFETY: The retained CPU query is valid in process or boot context.
    let multiple = unsafe { bindings::rust_helper_clockevent_state_num_possible_cpus() } > 1;
    let single = if mask.is_null() {
        // SAFETY: The retained CPU query is valid when no mask is supplied.
        let cpu = unsafe { bindings::rust_helper_clockevent_state_current_cpu() };
        // SAFETY: The retained mask pointer covers possible CPU ids.
        unsafe { bindings::rust_helper_clockevent_state_cpumask_single(cpu) }
    } else {
        null_mut()
    };
    let candidate = if mask.is_null() { single } else { mask };
    let action = register_action(!mask.is_null(), multiple, candidate == all_mask);

    if action & REGISTER_WARN_MULTI != 0 {
        // SAFETY: A multi-CPU caller omitted its retained cpumask.
        unsafe {
            bindings::rust_helper_clockevent_state_warn_multi_cpu_no_mask();
        }
    }
    if action & REGISTER_SET_SINGLE != 0 {
        // SAFETY: The caller supplies a live device and single-CPU mask.
        unsafe {
            bindings::rust_helper_clockevent_state_device_cpumask_set(dev, single);
        }
    }
    if action & REGISTER_WARN_ALL != 0 {
        // SAFETY: The pointer equality is the retained warning case.
        unsafe {
            bindings::rust_helper_clockevent_state_warn_all_cpumask(dev);
        }
    }
    if action & REGISTER_SET_POSSIBLE != 0 {
        // SAFETY: The possible-CPU mask is retained by the C core.
        let possible = unsafe { bindings::rust_helper_clockevent_state_possible_cpus_mask() };
        // SAFETY: The caller supplies a live device.
        unsafe {
            bindings::rust_helper_clockevent_state_device_cpumask_set(dev, possible);
        }
    }

    // SAFETY: The raw lock protects both clockevent lists.
    let flags = unsafe { bindings::rust_helper_clockevent_state_lock_irqsave() };
    // SAFETY: The lock protects device publication.
    unsafe {
        bindings::rust_helper_clockevent_state_list_add_devices(dev);
        bindings::tick_check_new_device(dev);
        notify_released_impl();
        bindings::rust_helper_clockevent_state_unlock_irqrestore(flags);
    }
}

/// Configures ticks, conversion, and bounded deltas before registration.
///
/// # Safety
///
/// `dev` must point to a live, unpublished clock-event device.
unsafe fn config_and_register_impl(
    dev: *mut Device,
    freq: u32,
    min_delta: c_ulong,
    max_delta: c_ulong,
) {
    // SAFETY: The caller supplies a live device.
    unsafe {
        bindings::rust_helper_clockevent_state_min_delta_ticks_set(dev, min_delta);
        bindings::rust_helper_clockevent_state_max_delta_ticks_set(dev, max_delta);
    }
    // SAFETY: The caller supplies a live device.
    unsafe { config_impl(dev, freq) };
    // SAFETY: The caller supplies a live, unpublished device.
    unsafe { register_device_impl(dev) };
}

/// Applies a frequency update with the retained broadcast bridge.
///
/// # Safety
///
/// `dev` must point to a live clock-event device.
unsafe fn update_freq_impl(dev: *mut Device, freq: u32) -> c_int {
    // SAFETY: Local IRQ state is saved around the frequency update.
    let flags = unsafe { bindings::rust_helper_clockevent_state_local_irq_save() };
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    let mut ret =
        // SAFETY: The broadcast bridge accepts any live device.
        unsafe { bindings::tick_broadcast_update_freq(dev, freq) };
    #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
    let mut ret = ENODEV;
    if ret == ENODEV {
        // SAFETY: The caller supplies a live device.
        ret = unsafe { update_freq_internal(dev, freq) };
    }
    // SAFETY: Restore the saved local IRQ state.
    unsafe {
        bindings::rust_helper_clockevent_state_local_irq_restore(flags);
    }
    ret
}

/// Releases one old device and shuts down one new device.
///
/// # Safety
///
/// Each non-null pointer must be live and protected by the clockevent lock.
unsafe fn exchange_internal_impl(old: *mut Device, new: *mut Device) {
    if !old.is_null() {
        // SAFETY: The caller supplies a live device under the list lock.
        unsafe { switch_state_impl(old, STATE_DETACHED) };
        // SAFETY: The list lock protects the old device link.
        unsafe {
            bindings::rust_helper_clockevent_state_list_move_released(old);
        }
    }
    if !new.is_null() {
        // SAFETY: The caller supplies a live device.
        if unsafe { bindings::rust_helper_clockevent_state_get_state(new) } != STATE_DETACHED {
            // SAFETY: The retained warning records the invalid new device.
            unsafe {
                bindings::rust_helper_clockevent_state_warn_new_not_detached();
            }
        }
        // SAFETY: The caller supplies a live device.
        unsafe { shutdown_impl(new) };
    }
}

/// Applies exchange ownership and releases the old module reference.
///
/// # Safety
///
/// Each non-null pointer must be live and protected by the clockevent lock.
unsafe fn exchange_device_impl(old: *mut Device, new: *mut Device) {
    // SAFETY: The caller supplies valid device pointers.
    unsafe { exchange_internal_impl(old, new) };
    if !old.is_null() {
        // SAFETY: The old device owns one module reference.
        unsafe {
            bindings::rust_helper_clockevent_state_module_put(old);
        }
    }
}

/// Suspends attached devices in reverse list order.
///
/// # Safety
///
/// The clockevent list and device callbacks must remain live.
unsafe fn suspend_impl() {
    // SAFETY: The global device list owns live attached devices.
    let mut dev = unsafe { bindings::rust_helper_clockevent_state_devices_last() };
    while !dev.is_null() {
        // SAFETY: The list remains live for the reverse scan.
        let prev = unsafe { bindings::rust_helper_clockevent_state_devices_prev(dev) };
        // SAFETY: The device is live.
        let detached =
            unsafe { bindings::rust_helper_clockevent_state_get_state(dev) } == STATE_DETACHED;
        if !detached {
            // SAFETY: The callback boundary checks and invokes suspend.
            unsafe {
                bindings::rust_helper_clockevent_state_call_suspend(dev);
            }
        }
        dev = prev;
    }
}

/// Resumes attached devices in forward list order.
///
/// # Safety
///
/// The clockevent list and device callbacks must remain live.
unsafe fn resume_impl() {
    // SAFETY: The global device list owns live attached devices.
    let mut dev = unsafe { bindings::rust_helper_clockevent_state_devices_first() };
    while !dev.is_null() {
        // SAFETY: The list remains live for the forward scan.
        let next = unsafe { bindings::rust_helper_clockevent_state_devices_next(dev) };
        // SAFETY: The device is live.
        let detached =
            unsafe { bindings::rust_helper_clockevent_state_get_state(dev) } == STATE_DETACHED;
        if !detached {
            // SAFETY: The callback boundary checks and invokes resume.
            unsafe {
                bindings::rust_helper_clockevent_state_call_resume(dev);
            }
        }
        dev = next;
    }
}

/// Stops broadcast and tick core, then removes dead CPU-owned devices.
///
/// # Safety
///
/// `cpu` must identify the dying CPU during hotplug teardown.
#[cfg(CONFIG_HOTPLUG_CPU)]
unsafe fn offline_cpu_impl(cpu: c_uint) {
    // SAFETY: The raw lock protects both clockevent lists and tick teardown.
    unsafe { bindings::rust_helper_clockevent_state_lock() };
    #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
    // SAFETY: The dying CPU is removed from the broadcast state.
    unsafe {
        bindings::tick_broadcast_offline(cpu);
    }
    // SAFETY: Tick core stops local accounting while the raw lock is held.
    unsafe {
        bindings::tick_shutdown();
    }

    // SAFETY: The lock protects the released list.
    while !unsafe { bindings::rust_helper_clockevent_state_released_empty() } {
        // SAFETY: The lock protects the released head.
        let dev = unsafe { bindings::rust_helper_clockevent_state_released_first() };
        if dev.is_null() {
            break;
        }
        // SAFETY: Remove the live released device.
        unsafe {
            bindings::rust_helper_clockevent_state_list_del_device(dev);
        }
    }

    // SAFETY: The lock protects the registered device list.
    let mut dev = unsafe { bindings::rust_helper_clockevent_state_devices_first() };
    while !dev.is_null() {
        // SAFETY: Capture the next link before optional removal.
        let next = unsafe { bindings::rust_helper_clockevent_state_devices_next(dev) };
        // SAFETY: The device cpumask and state are live.
        let in_mask =
            unsafe { bindings::rust_helper_clockevent_state_device_cpumask_test_cpu(dev, cpu) };
        // SAFETY: The device cpumask is live.
        let single =
            unsafe { bindings::rust_helper_clockevent_state_device_cpumask_weight(dev) } == 1;
        #[cfg(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST)]
        let broadcast =
            // SAFETY: The live device is compared to broadcast ownership.
            unsafe { bindings::tick_is_broadcast_device(dev) } != 0;
        #[cfg(not(CONFIG_GENERIC_CLOCKEVENTS_BROADCAST))]
        let broadcast = false;
        // SAFETY: The device state is live.
        let detached =
            unsafe { bindings::rust_helper_clockevent_state_get_state(dev) } == STATE_DETACHED;
        let action = offline_action(in_mask, single, broadcast, detached);
        if action == OFFLINE_WARN_DELETE {
            // SAFETY: The retained warning records the non-detached device.
            unsafe {
                bindings::rust_helper_clockevent_state_warn_unbind_not_detached();
            }
        }
        if action != OFFLINE_SKIP {
            // SAFETY: The lock protects the live device list link.
            unsafe {
                bindings::rust_helper_clockevent_state_list_del_device(dev);
            }
        }
        dev = next;
    }

    // SAFETY: Release the raw lock acquired above.
    unsafe {
        bindings::rust_helper_clockevent_state_unlock();
    }
}

/// Converts a bounded latch value into nanoseconds.
///
/// # Safety
///
/// `evt` must point to a live clock-event device.
#[export]
unsafe extern "C" fn clockevent_delta2ns(latch: c_ulong, evt: *mut Device) -> u64 {
    let target = Target::Device(evt);
    if check_entry(Entry::Delta2N, target) || check_progress(Entry::Delta2N, target) {
        rollback(Entry::Delta2N, target);
        return 1000;
    }
    // SAFETY: The caller supplies a live event device.
    let ret = unsafe { delta2ns_internal(latch, evt, false) };
    complete(Entry::Delta2N, target);
    ret
}

/// Changes one event device's state when its callback accepts the change.
///
/// # Safety
///
/// `dev` must point to a live event device with interrupts disabled.
#[export]
unsafe extern "C" fn clockevents_switch_state(
    dev: *mut Device,
    state: bindings::clock_event_state,
) {
    let target = Target::Device(dev);
    if check_entry(Entry::SwitchState, target) || check_progress(Entry::SwitchState, target) {
        rollback(Entry::SwitchState, target);
        return;
    }
    // SAFETY: The caller supplies a live event device.
    unsafe { switch_state_impl(dev, state as c_int) };
    complete(Entry::SwitchState, target);
}

/// Shuts down one event device and clears its programmed expiry.
///
/// # Safety
///
/// `dev` must point to a live event device with interrupts disabled.
#[export]
unsafe extern "C" fn clockevents_shutdown(dev: *mut Device) {
    let target = Target::Device(dev);
    if check_entry(Entry::Shutdown, target) || check_progress(Entry::Shutdown, target) {
        rollback(Entry::Shutdown, target);
        return;
    }
    // SAFETY: The caller supplies a live event device.
    unsafe { shutdown_impl(dev) };
    complete(Entry::Shutdown, target);
}

/// Resumes one tick device and propagates its callback result.
///
/// # Safety
///
/// `dev` must point to a live event device.
#[export]
unsafe extern "C" fn clockevents_tick_resume(dev: *mut Device) -> c_int {
    let target = Target::Device(dev);
    if check_entry(Entry::TickResume, target) || check_progress(Entry::TickResume, target) {
        rollback(Entry::TickResume, target);
        return injected_result();
    }
    // SAFETY: The callback belongs to the live event device.
    let ret = unsafe { bindings::rust_helper_clockevent_state_call_tick_resume(dev) };
    complete(Entry::TickResume, target);
    ret
}

/// Reprograms one clock-event device for an absolute expiry.
///
/// # Safety
///
/// `dev` must point to a live event device.
#[export]
unsafe extern "C" fn clockevents_program_event(
    dev: *mut Device,
    expires: i64,
    force: bool,
) -> c_int {
    let target = Target::Device(dev);
    if check_entry(Entry::ProgramEvent, target) || check_progress(Entry::ProgramEvent, target) {
        rollback(Entry::ProgramEvent, target);
        return ETIME;
    }
    // SAFETY: The caller supplies a live event device.
    let ret = unsafe { program_event_impl(dev, expires, force) };
    complete(Entry::ProgramEvent, target);
    ret
}

/// Tries to remove or replace an event device under the list lock.
///
/// # Safety
///
/// The caller must hold `clockevents_lock`, and `ced` must be live.
#[export]
unsafe extern "C" fn __clockevents_try_unbind(ced: *mut Device, cpu: c_int) -> c_int {
    let target = Target::Device(ced);
    if check_entry(Entry::TryUnbind, target) || check_progress(Entry::TryUnbind, target) {
        rollback(Entry::TryUnbind, target);
        return injected_result();
    }
    // SAFETY: The caller supplies a live device and valid CPU id.
    let ret = unsafe { try_unbind_impl(ced, cpu as u32) };
    complete(Entry::TryUnbind, target);
    ret
}

/// Runs the SMP unbind callback on the destination CPU.
///
/// # Safety
///
/// `arg` must point to an initialized retained `ce_unbind` layout.
#[export]
unsafe extern "C" fn __clockevents_unbind(arg: *mut core::ffi::c_void) {
    let cu = arg.cast::<Unbind>();
    let target = Target::Unbind(cu);
    if check_entry(Entry::UnbindCallback, target) || check_progress(Entry::UnbindCallback, target) {
        rollback(Entry::UnbindCallback, target);
        return;
    }
    // SAFETY: The SMP trampoline initializes the callback argument.
    unsafe { unbind_callback_impl(cu) };
    complete(Entry::UnbindCallback, target);
}

/// Sends an unbind request to one CPU.
///
/// # Safety
///
/// `ced` must be live and `cpu` must identify a valid CPU.
#[export]
unsafe extern "C" fn clockevents_unbind(ced: *mut Device, cpu: c_int) -> c_int {
    let target = Target::Device(ced);
    if check_entry(Entry::Unbind, target) || check_progress(Entry::Unbind, target) {
        rollback(Entry::Unbind, target);
        return injected_result();
    }
    // SAFETY: The caller supplies a live device and valid CPU id.
    let ret = unsafe { unbind_impl(ced, cpu) };
    complete(Entry::Unbind, target);
    ret
}

/// Serializes and unbinds one clock-event device.
///
/// # Safety
///
/// `ced` must be live and `cpu` must identify a valid CPU.
#[export]
unsafe extern "C" fn clockevents_unbind_device(ced: *mut Device, cpu: c_int) -> c_int {
    let target = Target::Device(ced);
    if check_entry(Entry::UnbindDevice, target) || check_progress(Entry::UnbindDevice, target) {
        rollback(Entry::UnbindDevice, target);
        return injected_result();
    }
    // SAFETY: The mutex serializes all externally visible unbind operations.
    unsafe { bindings::rust_helper_clockevent_state_mutex_lock() };
    // SAFETY: The caller supplies live unbind arguments.
    let ret = unsafe { unbind_impl(ced, cpu) };
    // SAFETY: Release the mutex acquired above.
    unsafe { bindings::rust_helper_clockevent_state_mutex_unlock() };
    complete(Entry::UnbindDevice, target);
    ret
}

/// Registers one event device and drains released replacements.
///
/// # Safety
///
/// `dev` must point to a live, unpublished event device.
#[export]
unsafe extern "C" fn clockevents_register_device(dev: *mut Device) {
    let target = Target::Device(dev);
    if check_entry(Entry::RegisterDevice, target) || check_progress(Entry::RegisterDevice, target) {
        rollback(Entry::RegisterDevice, target);
        return;
    }
    // SAFETY: The caller supplies a live unpublished device.
    unsafe { register_device_impl(dev) };
    complete(Entry::RegisterDevice, target);
}

/// Configures and registers one event device.
///
/// # Safety
///
/// `dev` must point to a live, unpublished event device.
#[export]
unsafe extern "C" fn clockevents_config_and_register(
    dev: *mut Device,
    freq: u32,
    min_delta: c_ulong,
    max_delta: c_ulong,
) {
    let target = Target::Device(dev);
    if check_entry(Entry::ConfigAndRegister, target)
        || check_progress(Entry::ConfigAndRegister, target)
    {
        rollback(Entry::ConfigAndRegister, target);
        return;
    }
    // SAFETY: The caller supplies a live unpublished device.
    unsafe {
        config_and_register_impl(dev, freq, min_delta, max_delta);
    }
    complete(Entry::ConfigAndRegister, target);
}

/// Applies a frequency change without the broadcast bridge.
///
/// # Safety
///
/// `dev` must point to a live event device.
#[export]
unsafe extern "C" fn __clockevents_update_freq(dev: *mut Device, freq: u32) -> c_int {
    let target = Target::Device(dev);
    if check_entry(Entry::UpdateFreqInternal, target)
        || check_progress(Entry::UpdateFreqInternal, target)
    {
        rollback(Entry::UpdateFreqInternal, target);
        return injected_result();
    }
    // SAFETY: The caller supplies a live event device.
    let ret = unsafe { update_freq_internal(dev, freq) };
    complete(Entry::UpdateFreqInternal, target);
    ret
}

/// Applies a frequency change with the broadcast bridge and IRQ mask.
///
/// # Safety
///
/// `dev` must point to a live event device.
#[export]
unsafe extern "C" fn clockevents_update_freq(dev: *mut Device, freq: u32) -> c_int {
    let target = Target::Device(dev);
    if check_entry(Entry::UpdateFreq, target) || check_progress(Entry::UpdateFreq, target) {
        rollback(Entry::UpdateFreq, target);
        return injected_result();
    }
    // SAFETY: The caller supplies a live event device.
    let ret = unsafe { update_freq_impl(dev, freq) };
    complete(Entry::UpdateFreq, target);
    ret
}

/// Serves as the no-op handler for a shutdown event device.
///
/// # Safety
///
/// `dev` must be a valid opaque callback pointer.
#[export]
unsafe extern "C" fn clockevents_handle_noop(dev: *mut Device) {
    let target = Target::Device(dev);
    if check_entry(Entry::HandleNoop, target) || check_progress(Entry::HandleNoop, target) {
        rollback(Entry::HandleNoop, target);
        return;
    }
    let _ = dev;
    complete(Entry::HandleNoop, target);
}

/// Releases an old device and requests shutdown of a new one.
///
/// # Safety
///
/// Non-null device pointers must be live and protected by the clockevent lock.
#[export]
unsafe extern "C" fn __clockevents_exchange_device(old: *mut Device, new: *mut Device) {
    let target = Target::Device(if new.is_null() { old } else { new });
    if check_entry(Entry::ExchangeInternal, target)
        || check_progress(Entry::ExchangeInternal, target)
    {
        rollback(Entry::ExchangeInternal, target);
        return;
    }
    // SAFETY: The caller supplies valid device pointers.
    unsafe { exchange_internal_impl(old, new) };
    complete(Entry::ExchangeInternal, target);
}

/// Exchanges devices and drops the released device's module reference.
///
/// # Safety
///
/// Non-null device pointers must be live and protected by the clockevent lock.
#[export]
unsafe extern "C" fn clockevents_exchange_device(old: *mut Device, new: *mut Device) {
    let target = Target::Device(if new.is_null() { old } else { new });
    if check_entry(Entry::ExchangeDevice, target) || check_progress(Entry::ExchangeDevice, target) {
        rollback(Entry::ExchangeDevice, target);
        return;
    }
    // SAFETY: The caller supplies valid device pointers.
    unsafe { exchange_device_impl(old, new) };
    complete(Entry::ExchangeDevice, target);
}

/// Suspends attached clock-event devices in reverse registration order.
///
/// # Safety
///
/// Call only in the kernel suspend phase while device callbacks remain valid.
#[export]
unsafe extern "C" fn clockevents_suspend() {
    let target = Target::Global;
    if check_entry(Entry::Suspend, target) || check_progress(Entry::Suspend, target) {
        rollback(Entry::Suspend, target);
        return;
    }
    // SAFETY: Suspend owns the required global sequence.
    unsafe { suspend_impl() };
    complete(Entry::Suspend, target);
}

/// Resumes attached clock-event devices in registration order.
///
/// # Safety
///
/// Call only in the kernel resume phase while device callbacks remain valid.
#[export]
unsafe extern "C" fn clockevents_resume() {
    let target = Target::Global;
    if check_entry(Entry::Resume, target) || check_progress(Entry::Resume, target) {
        rollback(Entry::Resume, target);
        return;
    }
    // SAFETY: Resume owns the required global sequence.
    unsafe { resume_impl() };
    complete(Entry::Resume, target);
}

/// Removes tick and per-CPU clock-event state for a dying CPU.
///
/// # Safety
///
/// Call only from CPU hotplug teardown for the dying CPU.
#[cfg(CONFIG_HOTPLUG_CPU)]
#[export]
unsafe extern "C" fn tick_offline_cpu(cpu: c_uint) {
    let target = Target::Global;
    if check_entry(Entry::OfflineCpu, target) || check_progress(Entry::OfflineCpu, target) {
        rollback(Entry::OfflineCpu, target);
        return;
    }
    // SAFETY: Hotplug teardown supplies the dying CPU id.
    unsafe { offline_cpu_impl(cpu) };
    complete(Entry::OfflineCpu, target);
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Evaluates the shared registration cpumask policy.
///
/// # Safety
///
/// The callback uses scalar registered policy inputs only.
#[export]
unsafe extern "C" fn clockevent_state_test_register_action(
    has_mask: bool,
    multiple_cpus: bool,
    mask_is_all: bool,
) -> u32 {
    register_action(has_mask, multiple_cpus, mask_is_all)
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Evaluates the shared unbind decision.
///
/// # Safety
///
/// The callback uses scalar registered policy inputs only.
#[export]
unsafe extern "C" fn clockevent_state_test_unbind_action(
    detached: bool,
    current_device: bool,
) -> c_int {
    unbind_action(detached, current_device)
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Evaluates the shared offline-device removal policy.
///
/// # Safety
///
/// The callback uses scalar registered policy inputs only.
#[export]
unsafe extern "C" fn clockevent_state_test_offline_action(
    in_cpumask: bool,
    single_cpu: bool,
    broadcast: bool,
    detached: bool,
) -> u32 {
    offline_action(in_cpumask, single_cpu, broadcast, detached)
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Resets native clock-event state-test observations.
///
/// # Safety
///
/// KUnit must call this while no observed event operation is active.
#[export]
unsafe extern "C" fn rust_clockevent_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    // SAFETY: No observed event test is active during reset.
    unsafe {
        bindings::clockevent_state_test_set_active_device(null_mut());
        bindings::clockevent_state_test_set_active_unbind(null_mut());
        bindings::clockevent_state_test_set_active_global(false);
    }
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Selects one direct-entry stage failure.
///
/// # Safety
///
/// `entry` must use a documented entry value.
#[export]
unsafe extern "C" fn rust_clockevent_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Selects one injected entry-stage pair.
///
/// # Safety
///
/// `entry` and `stage` must use documented values.
#[export]
unsafe extern "C" fn rust_clockevent_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Returns the injected-failure count.
///
/// # Safety
///
/// KUnit serializes reads with test setup and observation.
#[export]
unsafe extern "C" fn rust_clockevent_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Returns one entry-stage counter.
///
/// # Safety
///
/// `entry` and `stage` must use documented values.
#[export]
unsafe extern "C" fn rust_clockevent_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Checks that no injected failure remains pending.
///
/// # Safety
///
/// KUnit serializes reads and injections.
#[export]
unsafe extern "C" fn rust_clockevent_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

#[cfg(CONFIG_CLOCKEVENT_STATE_KUNIT_TEST)]
/// Checks that every direct entry observed its entry or completion stage.
///
/// # Safety
///
/// KUnit invokes every direct entry before the observation.
#[export]
unsafe extern "C" fn rust_clockevent_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let entry_index = (entry - 1) * STAGE_COUNT;
        let completed = COUNTS[entry_index + STAGE_COMPLETE as usize].load(Ordering::Acquire);
        let rolled_back = COUNTS[entry_index + STAGE_ROLLBACK as usize].load(Ordering::Acquire);
        if completed == 0 && rolled_back == 0 {
            return false;
        }
    }
    true
}
