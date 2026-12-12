// SPDX-License-Identifier: GPL-2.0-only

//! Native alarm timer state.
//!
//! Rust owns alarm initialization, ordered timerqueue and hrtimer transitions,
//! relative expiry conversion, delivery callbacks, cancellation retry, overrun
//! accounting, clock mapping, POSIX timer creation, and timer arming. C retains
//! the alarm and base layouts, spinlocks, hrtimer and timerqueue primitives,
//! tracepoint delivery, RTC and suspend boundaries, POSIX signal delivery,
//! task sleep scheduling, and the complete fallback.

use crate::bindings;
use core::ffi::{c_int, c_uint};
#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Alarm = bindings::alarm;
type AlarmBase = bindings::alarm_base;
type Hrtimer = bindings::hrtimer;
type Itimer = bindings::k_itimer;
type Ktime = bindings::ktime_t;
type Timespec = bindings::timespec64;

const CLOCK_REALTIME_ALARM: c_int = bindings::CLOCK_REALTIME_ALARM as c_int;
const CLOCK_BOOTTIME_ALARM: c_int = bindings::CLOCK_BOOTTIME_ALARM as c_int;
const ALARM_REALTIME: c_int = bindings::alarmtimer_type_ALARM_REALTIME as c_int;
const ALARM_BOOTTIME: c_int = bindings::alarmtimer_type_ALARM_BOOTTIME as c_int;
const ALARMTIMER_STATE_ENQUEUED: c_int = 0x01;

#[derive(Clone, Copy)]
enum Stage {
    Init = 0,
    Start = 1,
    Cancel = 2,
    Fired = 3,
    Forward = 4,
    Remain = 5,
    Clock = 6,
    Create = 7,
    Arm = 8,
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_ALARMTIMER_STAGE_COUNT as usize;
#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_ALARMTIMER_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() {
    #[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

fn type_valid(alarm_type: c_int) -> bool {
    matches!(alarm_type, ALARM_REALTIME | ALARM_BOOTTIME)
}

fn clock_type(clockid: c_int) -> Option<c_int> {
    match clockid {
        CLOCK_REALTIME_ALARM => Some(ALARM_REALTIME),
        CLOCK_BOOTTIME_ALARM => Some(ALARM_BOOTTIME),
        _ => None,
    }
}

fn ktime_add_safe(lhs: Ktime, rhs: Ktime) -> Ktime {
    // SAFETY: This helper uses only scalar ktime values.
    unsafe { bindings::ktime_add_safe(lhs, rhs) }
}

fn is_enqueued(state: c_int) -> bool {
    state & ALARMTIMER_STATE_ENQUEUED != 0
}

/// Adds one alarm to a base queue while its lock is held.
///
/// # Safety
///
/// `base` and `alarm` must be live and `base` must be locked.
unsafe fn enqueue(base: *mut AlarmBase, alarm: *mut Alarm) {
    // SAFETY: The caller guarantees that `alarm` is live.
    let state = unsafe { bindings::rust_helper_alarmtimer_state(alarm) };
    if is_enqueued(state) {
        // SAFETY: The caller holds the base lock and the alarm is queued.
        unsafe { bindings::rust_helper_alarmtimer_queue_del(base, alarm) };
    }
    // SAFETY: The caller holds the base lock and the alarm is live.
    unsafe { bindings::rust_helper_alarmtimer_queue_add(base, alarm) };
    // SAFETY: The caller holds the base lock.
    unsafe { bindings::rust_helper_alarmtimer_set_state(alarm, state | ALARMTIMER_STATE_ENQUEUED) };
}

/// Removes one alarm from a base queue while its lock is held.
///
/// # Safety
///
/// `base` and `alarm` must be live and `base` must be locked.
unsafe fn dequeue(base: *mut AlarmBase, alarm: *mut Alarm) {
    // SAFETY: The caller guarantees that `alarm` is live.
    let state = unsafe { bindings::rust_helper_alarmtimer_state(alarm) };
    if !is_enqueued(state) {
        return;
    }
    // SAFETY: The caller holds the base lock and the alarm is queued.
    unsafe { bindings::rust_helper_alarmtimer_queue_del(base, alarm) };
    // SAFETY: The caller holds the base lock.
    unsafe {
        bindings::rust_helper_alarmtimer_set_state(alarm, state & !ALARMTIMER_STATE_ENQUEUED)
    };
}

/// Initializes an alarm and its hrtimer callback.
///
/// # Safety
///
/// `alarm` must point to writable, inactive storage.
#[no_mangle]
unsafe extern "C" fn alarm_init(
    alarm: *mut Alarm,
    alarm_type: c_int,
    function: Option<unsafe extern "C" fn(*mut Alarm, Ktime)>,
) {
    record(Stage::Init);
    if !type_valid(alarm_type) {
        return;
    }
    // SAFETY: The caller supplies writable alarm storage.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type as c_uint) };
    if base.is_null() {
        return;
    }
    // SAFETY: The caller supplies writable alarm storage.
    let timer = unsafe { bindings::rust_helper_alarmtimer_timer(alarm) };
    // SAFETY: The base is live and owns the configured clock identifier.
    let clock_id = unsafe { bindings::rust_helper_alarmtimer_base_clockid(base) };
    // SAFETY: The caller supplies inactive timer storage.
    unsafe {
        bindings::hrtimer_setup(
            timer,
            Some(alarmtimer_fired),
            clock_id,
            bindings::hrtimer_mode_HRTIMER_MODE_ABS,
        )
    };
    // SAFETY: The caller supplies writable alarm storage.
    unsafe { bindings::rust_helper_alarmtimer_init_node(alarm) };
    // SAFETY: The caller supplies writable alarm storage.
    unsafe {
        bindings::rust_helper_alarmtimer_set_function(alarm, function);
        bindings::rust_helper_alarmtimer_set_type(alarm, alarm_type as c_uint);
        bindings::rust_helper_alarmtimer_set_state(alarm, 0);
    }
}

/// Starts an alarm at an absolute or relative expiry.
///
/// # Safety
///
/// `alarm` must be initialized and remain live during the call.
#[no_mangle]
unsafe extern "C" fn alarm_start_timer(alarm: *mut Alarm, expires: Ktime, relative: bool) -> bool {
    record(Stage::Start);
    if fail_requested(Stage::Start) {
        failure();
        return false;
    }

    // SAFETY: The caller supplies a live initialized alarm.
    let alarm_type = unsafe { bindings::rust_helper_alarmtimer_type(alarm) };
    if !type_valid(alarm_type as c_int) {
        return false;
    }
    // SAFETY: The caller supplies a live initialized alarm.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type) };
    if base.is_null() {
        return false;
    }
    // SAFETY: A non-null base returned for a live alarm is valid.
    let now = unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) };
    let expires = if relative {
        ktime_add_safe(expires, now)
    } else {
        expires
    };
    // SAFETY: The base is live.
    let trace_now = unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) };
    // SAFETY: The base is live.
    unsafe { bindings::rust_helper_alarmtimer_trace_start(alarm, trace_now) };

    let mut flags = 0usize;
    // SAFETY: The base is live and owned by the alarm.
    unsafe { bindings::rust_helper_alarmtimer_lock(base, &mut flags) };
    // SAFETY: The base lock protects the alarm queue node.
    unsafe {
        bindings::rust_helper_alarmtimer_set_expires(alarm, expires);
        enqueue(base, alarm);
    }
    // SAFETY: The caller supplies a live initialized alarm and the base is locked.
    let started = unsafe {
        bindings::hrtimer_start_range_ns_user(
            bindings::rust_helper_alarmtimer_timer(alarm),
            expires,
            0,
            bindings::hrtimer_mode_HRTIMER_MODE_ABS,
        )
    };
    if !started {
        // SAFETY: The lock is held and the expired alarm is queued.
        unsafe { dequeue(base, alarm) };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_alarmtimer_unlock(base, flags) };
    started
}

/// Attempts to cancel an alarm.
///
/// # Safety
///
/// `alarm` must be initialized and remain live during the call.
#[no_mangle]
unsafe extern "C" fn alarm_try_to_cancel(alarm: *mut Alarm) -> c_int {
    record(Stage::Cancel);
    // SAFETY: The caller supplies a live initialized alarm.
    let alarm_type = unsafe { bindings::rust_helper_alarmtimer_type(alarm) };
    if !type_valid(alarm_type as c_int) {
        return -1;
    }
    // SAFETY: The caller supplies a live initialized alarm.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type) };
    if base.is_null() {
        return -1;
    }
    let mut flags = 0usize;
    // SAFETY: The base is live.
    unsafe { bindings::rust_helper_alarmtimer_lock(base, &mut flags) };
    // SAFETY: The lock serializes the alarm queue and hrtimer.
    let ret =
        unsafe { bindings::hrtimer_try_to_cancel(bindings::rust_helper_alarmtimer_timer(alarm)) };
    if ret >= 0 {
        // SAFETY: The lock is held and the timer is no longer running.
        unsafe { dequeue(base, alarm) };
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_alarmtimer_unlock(base, flags) };

    // SAFETY: A non-null base returned for a live alarm is valid.
    let now = unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) };
    // SAFETY: The alarm remains live.
    unsafe { bindings::rust_helper_alarmtimer_trace_cancel(alarm, now) };
    ret
}

/// Cancels an alarm and waits for a running callback to finish.
///
/// # Safety
///
/// `alarm` must be initialized and remain live during the call.
#[no_mangle]
unsafe extern "C" fn alarm_cancel(alarm: *mut Alarm) -> c_int {
    loop {
        // SAFETY: The caller guarantees that alarm remains live.
        let ret = unsafe { alarm_try_to_cancel(alarm) };
        if ret >= 0 {
            return ret;
        }
        // SAFETY: The callback owns the hrtimer and alarm remains live.
        unsafe {
            bindings::rust_helper_hrtimer_cancel_wait_running(
                bindings::rust_helper_alarmtimer_timer(alarm),
            )
        };
    }
}

/// Advances an alarm past `now` by a whole number of intervals.
///
/// # Safety
///
/// `alarm` must be initialized and remain live during the call.
#[no_mangle]
unsafe extern "C" fn alarm_forward(alarm: *mut Alarm, now: Ktime, interval: Ktime) -> u64 {
    record(Stage::Forward);
    // SAFETY: The caller supplies a live initialized alarm.
    let expires = unsafe { bindings::rust_helper_alarmtimer_expires(alarm) };
    let delta = now.wrapping_sub(expires);
    if delta < 0 {
        return 0;
    }

    let mut overrun = 1u64;
    if delta >= interval {
        // SAFETY: This helper uses only scalar ktime values.
        let overrun_signed = unsafe { bindings::rust_helper_alarmtimer_divns(delta, interval) };
        let advanced = expires.wrapping_add(interval.wrapping_mul(overrun_signed));
        // SAFETY: The caller supplies writable alarm storage.
        unsafe { bindings::rust_helper_alarmtimer_set_expires(alarm, advanced) };
        if advanced > now {
            return overrun_signed as u64;
        }
        overrun = overrun_signed.wrapping_add(1) as u64;
        // SAFETY: The caller supplies writable alarm storage.
        unsafe {
            bindings::rust_helper_alarmtimer_set_expires(alarm, ktime_add_safe(advanced, interval))
        };
        return overrun;
    }

    // SAFETY: The caller supplies writable alarm storage.
    unsafe {
        bindings::rust_helper_alarmtimer_set_expires(alarm, ktime_add_safe(expires, interval))
    };
    overrun
}

/// Advances an alarm relative to its base's current time.
///
/// # Safety
///
/// `alarm` must be initialized and remain live during the call.
#[no_mangle]
unsafe extern "C" fn alarm_forward_now(alarm: *mut Alarm, interval: Ktime) -> u64 {
    // SAFETY: The caller supplies a live initialized alarm.
    let alarm_type = unsafe { bindings::rust_helper_alarmtimer_type(alarm) };
    // SAFETY: The caller supplies a live initialized alarm.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type) };
    if base.is_null() {
        return 0;
    }
    // SAFETY: A non-null base returned for a live alarm is valid.
    let now = unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) };
    // SAFETY: The caller guarantees that alarm remains live.
    unsafe { alarm_forward(alarm, now, interval) }
}

/// Returns the signed remaining time until an alarm expiration.
///
/// # Safety
///
/// `alarm` must be initialized and remain live during the call.
#[no_mangle]
unsafe extern "C" fn alarm_expires_remaining(alarm: *const Alarm) -> Ktime {
    record(Stage::Remain);
    // SAFETY: The caller supplies a live initialized alarm.
    let alarm_type = unsafe { bindings::rust_helper_alarmtimer_type(alarm.cast_mut()) };
    // SAFETY: The caller supplies a live initialized alarm.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type) };
    if base.is_null() {
        return 0;
    }
    // SAFETY: The alarm remains live.
    let expires = unsafe { bindings::rust_helper_alarmtimer_expires(alarm.cast_mut()) };
    // SAFETY: A non-null base returned for a live alarm is valid.
    let now = unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) };
    expires.wrapping_sub(now)
}

/// Delivers one expired alarm.
///
/// # Safety
///
/// `timer` belongs to a live initialized alarm.
#[no_mangle]
unsafe extern "C" fn alarmtimer_fired(timer: *mut Hrtimer) -> bindings::hrtimer_restart {
    record(Stage::Fired);
    // SAFETY: The callback is installed on alarm-owned hrtimer storage.
    let alarm = unsafe { bindings::rust_helper_alarmtimer_from_timer(timer) };
    // SAFETY: The alarm is live during its callback.
    let alarm_type = unsafe { bindings::rust_helper_alarmtimer_type(alarm) };
    // SAFETY: The alarm is live during its callback.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type) };
    // SAFETY: The alarm is live during its callback.
    let now = unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) };

    let mut flags = 0usize;
    // SAFETY: The alarm callback owns a live base.
    unsafe { bindings::rust_helper_alarmtimer_lock(base, &mut flags) };
    // SAFETY: The base lock is held and the alarm is queued.
    unsafe { dequeue(base, alarm) };
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_alarmtimer_unlock(base, flags) };

    // SAFETY: The alarm remains live and owns its callback and data.
    unsafe { bindings::rust_helper_alarmtimer_call(alarm, now) };
    // SAFETY: The alarm remains live.
    unsafe { bindings::rust_helper_alarmtimer_trace_fired(alarm, now) };
    bindings::hrtimer_restart::HRTIMER_NORESTART
}

/// Returns the alarm clock granularity.
///
/// # Safety
///
/// `tp` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn alarm_clock_getres(_which_clock: c_int, tp: *mut Timespec) -> c_int {
    record(Stage::Clock);
    // SAFETY: The helper checks the live RTC alarm boundary.
    if unsafe { !bindings::rust_helper_alarmtimer_rtc_available() } {
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The caller supplies writable output storage.
    unsafe {
        (*tp).tv_sec = 0;
        (*tp).tv_nsec = bindings::hrtimer_resolution as isize;
    }
    0
}

/// Returns the root-namespace alarm clock time.
///
/// # Safety
///
/// This function has no pointer arguments.
#[no_mangle]
unsafe extern "C" fn alarm_clock_get_ktime(which_clock: c_int) -> Ktime {
    record(Stage::Clock);
    let Some(alarm_type) = clock_type(which_clock) else {
        return -Ktime::from(bindings::EINVAL);
    };
    // SAFETY: The helper checks the live RTC alarm boundary.
    if unsafe { !bindings::rust_helper_alarmtimer_rtc_available() } {
        return -Ktime::from(bindings::EINVAL);
    }
    // SAFETY: The mapped alarm type selects a live global base.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type as c_uint) };
    if base.is_null() {
        return -Ktime::from(bindings::EINVAL);
    }
    // SAFETY: The base is live.
    unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) }
}

/// Returns the namespace alarm clock time.
///
/// # Safety
///
/// `tp` must point to writable output storage.
#[no_mangle]
unsafe extern "C" fn alarm_clock_timespec(which_clock: c_int, tp: *mut Timespec) -> c_int {
    record(Stage::Clock);
    let Some(alarm_type) = clock_type(which_clock) else {
        return -(bindings::EINVAL as c_int);
    };
    // SAFETY: The helper checks the live RTC alarm boundary.
    if unsafe { !bindings::rust_helper_alarmtimer_rtc_available() } {
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The mapped alarm type selects a live global base.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type as c_uint) };
    if base.is_null() {
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The base and output are live.
    unsafe { bindings::rust_helper_alarmtimer_base_timespec(base, tp) };
    0
}

/// Initializes one POSIX alarm timer.
///
/// # Safety
///
/// `timer` must point to live POSIX timer storage.
#[no_mangle]
unsafe extern "C" fn alarm_timer_create(timer: *mut Itimer) -> c_int {
    record(Stage::Create);
    if fail_requested(Stage::Create) {
        failure();
        return -(bindings::ENOMEM as c_int);
    }
    // SAFETY: The caller supplies live POSIX timer storage.
    let clock_id = unsafe { bindings::rust_helper_alarmtimer_itimer_clock(timer) };
    let Some(alarm_type) = clock_type(clock_id as c_int) else {
        return -(bindings::EINVAL as c_int);
    };
    // SAFETY: The helper checks the live RTC alarm boundary.
    if unsafe { !bindings::rust_helper_alarmtimer_rtc_available() } {
        return -(bindings::EOPNOTSUPP as c_int);
    }
    // SAFETY: Capability lookup is valid in this task context.
    if unsafe { !bindings::capable(bindings::CAP_WAKE_ALARM as c_int) } {
        return -(bindings::EPERM as c_int);
    }
    // SAFETY: The caller supplies live POSIX timer storage.
    let alarm = unsafe { bindings::rust_helper_alarmtimer_itimer_alarm(timer) };
    // SAFETY: The POSIX timer storage is live and remains live.
    unsafe { alarm_init(alarm, alarm_type, Some(alarm_handle_timer)) };
    0
}

/// Arms one POSIX alarm timer.
///
/// # Safety
///
/// `timer` must point to a live initialized POSIX alarm timer.
#[no_mangle]
unsafe extern "C" fn alarm_timer_arm(
    timer: *mut Itimer,
    expires: Ktime,
    absolute: bool,
    sigev_none: bool,
) -> bool {
    record(Stage::Arm);
    if fail_requested(Stage::Arm) {
        failure();
        return false;
    }
    // SAFETY: The caller supplies a live initialized POSIX alarm timer.
    let alarm = unsafe { bindings::rust_helper_alarmtimer_itimer_alarm(timer) };
    // SAFETY: The caller supplies a live initialized POSIX alarm timer.
    let alarm_type = unsafe { bindings::rust_helper_alarmtimer_type(alarm) };
    // SAFETY: The caller supplies a live initialized POSIX alarm timer.
    let base = unsafe { bindings::rust_helper_alarmtimer_base(alarm_type) };
    if base.is_null() {
        return false;
    }
    // SAFETY: The base is live and valid for the caller-owned alarm.
    let now = unsafe { bindings::rust_helper_alarmtimer_base_ktime(base) };
    let expires = if absolute {
        expires
    } else {
        ktime_add_safe(expires, now)
    };

    if sigev_none {
        // SAFETY: The caller supplies live alarm storage.
        unsafe { bindings::rust_helper_alarmtimer_set_expires(alarm, expires) };
        return true;
    }
    // SAFETY: The caller supplies live initialized alarm storage.
    unsafe { alarm_start_timer(alarm, expires, false) }
}

/// Delivers one POSIX alarm timer signal.
///
/// # Safety
///
/// `alarm` must belong to a live POSIX timer during its callback.
unsafe extern "C" fn alarm_handle_timer(alarm: *mut Alarm, _now: Ktime) {
    // SAFETY: The callback is installed on alarm-owned hrtimer storage.
    let timer = unsafe { bindings::rust_helper_alarmtimer_posix_timer(alarm) };
    // SAFETY: The POSIX timer remains live while the alarm callback runs.
    unsafe { bindings::rust_helper_alarmtimer_queue_signal(timer) };
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_clock_type(clockid: c_int) -> c_int {
    clock_type(clockid).unwrap_or(-1)
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_type_valid(alarm_type: c_int) -> bool {
    type_valid(alarm_type)
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_arm(
    expires: Ktime,
    absolute: bool,
    sigev_none: bool,
    now: Ktime,
) -> bindings::rust_alarmtimer_arm_result {
    if fail_requested(Stage::Arm) {
        failure();
        return bindings::rust_alarmtimer_arm_result {
            expires,
            starts: false,
        };
    }
    let expires = if absolute {
        expires
    } else {
        ktime_add_safe(expires, now)
    };
    bindings::rust_alarmtimer_arm_result {
        expires,
        starts: !sigev_none,
    }
}

#[cfg(CONFIG_ALARMTIMER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_alarmtimer_state_test_observe_all() {
    for stage in [
        Stage::Init,
        Stage::Start,
        Stage::Cancel,
        Stage::Fired,
        Stage::Forward,
        Stage::Remain,
        Stage::Clock,
        Stage::Create,
        Stage::Arm,
    ] {
        record(stage);
    }
}
