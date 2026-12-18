// SPDX-License-Identifier: GPL-2.0-only

//! Native POSIX timer clock selection and expiry state.
//!
//! Rust owns clock-table selection, shared timer creation, clock migration,
//! cancellation, remaining-time and periodic-forward calculations, expiry
//! publication, signal queue transitions, delivery, periodic rearming, and
//! timer state rollback. C retains the timer and clock layouts, spinlocks,
//! hrtimer queue operations, signal delivery, user copies, allocation,
//! hashing, diagnostics, and the complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::ptr::null;
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
use core::ptr::null_mut;
use macros::export;

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Hrtimer = bindings::hrtimer;
type HrtimerMode = bindings::hrtimer_mode;
type Itimer = bindings::k_itimer;
type ItimerSpec = bindings::itimerspec64;
type KClock = bindings::k_clock;
type Ktime = bindings::ktime_t;
type Siginfo = bindings::kernel_siginfo;
type Sigqueue = bindings::sigqueue;
type Timespec = bindings::timespec64;

const CLOCK_REALTIME_ID: c_int = bindings::CLOCK_REALTIME as c_int;
const CLOCKFD_ID: u32 = bindings::CLOCKFD;
const CLOCKFD_MASK_ID: u32 = bindings::CLOCKFD_MASK;
const SIGEV_NONE_ID: c_int = bindings::SIGEV_NONE as c_int;
const TIMER_ABSTIME_FLAG: c_int = bindings::TIMER_ABSTIME as c_int;

const HRTIMER_ABS: HrtimerMode = bindings::hrtimer_mode_HRTIMER_MODE_ABS;
const HRTIMER_REL: HrtimerMode = bindings::hrtimer_mode_HRTIMER_MODE_REL;

const TIMER_RETRY: c_int = 1;
const TIMER_DISARMED: c_int = 0;
const TIMER_ARMED: c_int = 1;
const TIMER_REQUEUE_PENDING: c_int = 2;

const EIO: c_int = -(bindings::EIO as c_int);
const INT_MAX: i64 = i32::MAX as i64;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

const TRACE_LOCK_ACQUIRE: u32 = 1;
const TRACE_LOCK_RELEASE: u32 = 2;
const TRACE_SELECT: u32 = 3;
const TRACE_CREATE: u32 = 4;
const TRACE_QUEUE_CHECK: u32 = 5;
const TRACE_QUEUE_STATUS: u32 = 6;
const TRACE_QUEUE_SEND: u32 = 7;
const TRACE_DELIVER_LOCK: u32 = 8;
const TRACE_DELIVER_REARM: u32 = 9;
const TRACE_DELIVER_PUBLISH: u32 = 10;
const TRACE_RESTORE: u32 = 11;
const TRACE_COMPLETE: u32 = 12;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Select = 1,
    Create = 2,
    Expire = 3,
    Queue = 4,
    DeliverInner = 5,
    DeliverOuter = 6,
    Rearm = 7,
    Remaining = 8,
    Forward = 9,
    Get = 10,
    Arm = 11,
    TryCancel = 12,
    WaitHrtimer = 13,
    WaitClock = 14,
    SetCommon = 15,
    Set = 16,
    Delete = 17,
}

#[cfg_attr(not(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST), allow(dead_code))]
#[derive(Clone, Copy)]
enum Target {
    Timer(*mut Itimer),
    Global,
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 17;
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 128;
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
static CRITICAL_LOCKED: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
fn target_active(target: Target) -> bool {
    match target {
        Target::Timer(timer) => {
            // SAFETY: The KUnit control compares the pointer without a dereference.
            unsafe { bindings::posix_timer_clock_state_test_active_timer(timer) }
        }
        Target::Global => {
            // SAFETY: The KUnit control reads the active target pointer only.
            unsafe { bindings::posix_timer_clock_state_test_active_any() }
        }
    }
}

#[cfg(not(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST))]
fn target_active(_target: Target) -> bool {
    false
}

#[inline]
fn record(_entry: Entry, _stage: u32, _target: Target) {
    #[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
    if target_active(_target) {
        let index = (_entry as usize - 1) * STAGE_COUNT + _stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }
}

#[inline]
fn fail_point(_entry: Entry, _stage: u32, _target: Target) -> bool {
    #[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
    {
        if target_active(_target)
            && FAIL_ENTRY.load(Ordering::Relaxed) == _entry as u32
            && FAIL_STAGE
                .compare_exchange(_stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            FAIL_ENTRY.store(0, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    false
}

#[inline]
fn check_entry(_entry: Entry, _target: Target) -> bool {
    record(_entry, STAGE_ENTRY, _target);
    fail_point(_entry, STAGE_ENTRY, _target)
}

#[inline]
fn check_progress(_entry: Entry, _target: Target) -> bool {
    record(_entry, STAGE_PROGRESS, _target);
    fail_point(_entry, STAGE_PROGRESS, _target)
}

#[inline]
fn rollback(_entry: Entry, _target: Target) {
    record(_entry, STAGE_ROLLBACK, _target);
    trace(_target, TRACE_RESTORE);
}

#[inline]
fn complete(_entry: Entry, _target: Target) {
    record(_entry, STAGE_COMPLETE, _target);
    trace(_target, TRACE_COMPLETE);
}

#[inline]
fn trace(_target: Target, _code: u32) {
    #[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
    if target_active(_target) {
        let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE_LOG[index].store(_code, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
fn observe_locked(timer: *mut Itimer, target: Target) {
    if !target_active(target) {
        return;
    }
    // SAFETY: A focused test registered this initialized synthetic timer.
    if unsafe { bindings::posix_timer_clock_state_test_lock_is_locked(timer) } {
        CRITICAL_LOCKED.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST))]
fn observe_locked(_timer: *mut Itimer, _target: Target) {}

fn timer_target(timer: *mut Itimer) -> Target {
    Target::Timer(timer)
}

fn hrtimer_of(timer: *mut Itimer) -> *mut Hrtimer {
    // SAFETY: The caller supplies live POSIX timer state.
    unsafe { bindings::rust_helper_posix_timer_to_hrtimer(timer) }
}

fn timer_from_hrtimer(timer: *mut Hrtimer) -> *mut Itimer {
    // SAFETY: The caller supplies a live embedded POSIX timer hrtimer.
    unsafe { bindings::rust_helper_posix_timer_from_hrtimer(timer) }
}

fn timer_from_sigqueue(sigqueue: *mut Sigqueue) -> *mut Itimer {
    // SAFETY: The caller supplies a live embedded POSIX timer sigqueue.
    unsafe { bindings::rust_helper_posix_timer_from_sigqueue(sigqueue) }
}

fn timer_valid(timer: *mut Itimer) -> bool {
    // SAFETY: The helper reads the retained validity marker.
    unsafe { bindings::rust_helper_posix_timer_valid(timer) }
}

fn timer_lock_assert(timer: *mut Itimer) {
    // SAFETY: The caller supplies a live timer lock.
    unsafe { bindings::rust_helper_posix_timer_lock_assert(timer) };
}

fn timer_lock(timer: *mut Itimer) -> c_ulong {
    let target = timer_target(timer);
    // SAFETY: The caller supplies a live timer lock.
    let flags = unsafe { bindings::rust_helper_posix_timer_lock_irqsave(timer) };
    trace(target, TRACE_LOCK_ACQUIRE);
    flags
}

fn timer_unlock(timer: *mut Itimer, flags: c_ulong) {
    // SAFETY: The matching retained lock helper acquired this timer lock.
    unsafe { bindings::rust_helper_posix_timer_unlock_irqrestore(timer, flags) };
    trace(timer_target(timer), TRACE_LOCK_RELEASE);
}

fn timespec_to_ktime(timespec: *const Timespec) -> Ktime {
    // SAFETY: The caller supplies a live timespec.
    unsafe { bindings::rust_helper_posix_timer_timespec_to_ktime(timespec) }
}

fn ktime_to_timespec(ktime: Ktime) -> Timespec {
    // SAFETY: The helper performs the retained scalar conversion.
    unsafe { bindings::rust_helper_posix_timer_ktime_to_timespec(ktime) }
}

fn timens_to_host(clock: c_int, expires: Ktime) -> Ktime {
    // SAFETY: The helper reads the current time namespace through the kernel API.
    unsafe { bindings::rust_helper_posix_timer_timens_to_host(clock, expires) }
}

fn hrtimer_start_expires_user(timer: *mut Hrtimer, mode: HrtimerMode) -> bool {
    // SAFETY: The caller supplies an initialized live hrtimer.
    let soft = unsafe { bindings::hrtimer_get_softexpires(timer) };
    // SAFETY: The caller supplies an initialized live hrtimer.
    let hard = unsafe { bindings::hrtimer_get_expires(timer) };
    let delta = hard.wrapping_sub(soft) as u64;
    // SAFETY: The caller supplies an initialized live hrtimer and expiry.
    unsafe { bindings::hrtimer_start_range_ns_user(timer, soft, delta, mode) }
}

fn clock_get_ktime(kclock: *const KClock, clock: c_int) -> Ktime {
    // SAFETY: The caller selected a live clock with this callback.
    unsafe { bindings::rust_helper_posix_timer_clock_get_ktime(kclock, clock) }
}

fn clock_forward(kclock: *const KClock, timer: *mut Itimer, now: Ktime, target: Target) -> i64 {
    if target_active(target) {
        return 1;
    }
    // SAFETY: The caller selected a live clock with this callback.
    unsafe { bindings::rust_helper_posix_timer_clock_forward(kclock, timer, now) }
}

fn clock_remaining(kclock: *const KClock, timer: *mut Itimer, now: Ktime, target: Target) -> Ktime {
    if target_active(target) {
        return 1;
    }
    // SAFETY: The caller selected a live clock with this callback.
    unsafe { bindings::rust_helper_posix_timer_clock_remaining(kclock, timer, now) }
}

fn clock_rearm(kclock: *const KClock, timer: *mut Itimer, target: Target) -> bool {
    if target_active(target) {
        return true;
    }
    // SAFETY: The caller selected a live clock with this callback.
    unsafe { bindings::rust_helper_posix_timer_clock_rearm(kclock, timer) }
}

fn clock_try_to_cancel(kclock: *const KClock, timer: *mut Itimer, target: Target) -> c_int {
    if target_active(target) {
        return 0;
    }
    // SAFETY: The caller selected a live clock with this callback.
    unsafe { bindings::rust_helper_posix_timer_clock_try_to_cancel(kclock, timer) }
}

fn clock_arm(
    kclock: *const KClock,
    timer: *mut Itimer,
    expires: Ktime,
    absolute: bool,
    sigev_none: bool,
    target: Target,
) -> bool {
    if target_active(target) {
        return true;
    }
    // SAFETY: The caller selected a live clock with this callback.
    unsafe {
        bindings::rust_helper_posix_timer_clock_arm(kclock, timer, expires, absolute, sigev_none)
    }
}

fn clock_wait_running(kclock: *const KClock, timer: *mut Itimer, target: Target) {
    if target_active(target) {
        return;
    }
    // SAFETY: The caller selected a live clock with this callback.
    unsafe { bindings::rust_helper_posix_timer_clock_wait_running(kclock, timer) };
}

fn overrun_to_int(overrun: i64) -> c_int {
    if overrun > INT_MAX {
        i32::MAX
    } else {
        overrun as c_int
    }
}

fn queue_signal_core(timer: *mut Itimer, target: Target) {
    trace(target, TRACE_QUEUE_CHECK);
    if !timer_valid(timer) {
        return;
    }

    trace(target, TRACE_QUEUE_STATUS);
    // SAFETY: The caller owns the serialized live POSIX timer.
    let interval = unsafe { (*timer).it_interval };
    let status = if interval != 0 {
        TIMER_REQUEUE_PENDING
    } else {
        TIMER_DISARMED
    };
    // SAFETY: The caller owns the serialized live POSIX timer.
    unsafe { (*timer).it_status = status };

    trace(target, TRACE_QUEUE_SEND);
    if !target_active(target) {
        // SAFETY: The caller holds the timer lock and keeps the timer alive.
        unsafe { bindings::rust_helper_posix_timer_queue_signal(timer) };
    }
}

fn timer_get_core(timer: *mut Itimer, output: *mut ItimerSpec, target: Target) {
    // SAFETY: The caller supplies a live serialized timer.
    let notify = unsafe { (*timer).it_sigev_notify };
    // SAFETY: The caller supplies a live serialized timer.
    let interval = unsafe { (*timer).it_interval };
    // SAFETY: The caller supplies a live serialized timer.
    let status = unsafe { (*timer).it_status };
    // SAFETY: The caller supplies a live serialized timer.
    let kclock = unsafe { (*timer).kclock };
    // SAFETY: The caller supplies a live serialized timer.
    let clock = unsafe { (*timer).it_clock };
    let sigev_none = notify == SIGEV_NONE_ID;

    if interval != 0 {
        // SAFETY: The caller supplies writable output storage.
        unsafe {
            (*output).it_interval = ktime_to_timespec(interval);
        }
    } else if status == TIMER_DISARMED {
        return;
    }

    let now = clock_get_ktime(kclock, clock);
    if interval != 0 && (sigev_none || status != TIMER_ARMED) {
        let overruns = clock_forward(kclock, timer, now, target);
        // SAFETY: The caller owns the serialized timer.
        unsafe {
            (*timer).it_overrun = (*timer).it_overrun.wrapping_add(overruns);
        }
    }

    let remaining = clock_remaining(kclock, timer, now, target);
    if remaining <= 0 {
        if !sigev_none {
            // SAFETY: The caller supplies writable output storage.
            unsafe {
                (*output).it_value.tv_nsec = 1;
            }
        }
    } else {
        // SAFETY: The caller supplies writable output storage.
        unsafe {
            (*output).it_value = ktime_to_timespec(remaining);
        }
    }
}

fn set_common_core(timer: *mut Itimer, setting: *mut ItimerSpec) {
    // SAFETY: The caller supplies a live timer and setting.
    let set = unsafe { (*setting).it_value.tv_sec != 0 || (*setting).it_value.tv_nsec != 0 };
    let interval = if set {
        // SAFETY: The caller supplies a live setting.
        let value = unsafe { (*setting).it_interval };
        timespec_to_ktime(&value)
    } else {
        0
    };
    // SAFETY: The caller owns the serialized timer.
    unsafe {
        (*timer).it_interval = interval;
        (*timer).it_overrun_last = 0;
        (*timer).it_overrun = -1;
    }
}

fn deliver_inner_core(timer: *mut Itimer, info: *mut Siginfo) -> (bool, bool) {
    let target = timer_target(timer);
    let flags = timer_lock(timer);
    trace(target, TRACE_DELIVER_LOCK);
    observe_locked(timer, target);

    // SAFETY: The caller supplies a live locked timer.
    let signal_seq = unsafe { (*timer).it_signal_seq };
    // SAFETY: The caller supplies a live locked timer.
    let sigqueue_seq = unsafe { (*timer).it_sigqueue_seq };
    if signal_seq != sigqueue_seq {
        timer_unlock(timer, flags);
        return (false, false);
    }

    let valid = timer_valid(timer);
    if !valid && !target_active(target) {
        // SAFETY: The diagnostic matches the retained validity check.
        unsafe { bindings::rust_helper_posix_timer_warn_invalid() };
    }
    if !valid {
        timer_unlock(timer, flags);
        return (false, false);
    }

    // SAFETY: The caller supplies a live locked timer.
    let interval = unsafe { (*timer).it_interval };
    if interval == 0 {
        timer_unlock(timer, flags);
        return (true, false);
    }

    // SAFETY: The caller supplies a live locked timer.
    let status = unsafe { (*timer).it_status };
    if status != TIMER_REQUEUE_PENDING && !target_active(target) {
        // SAFETY: The diagnostic matches the retained status check.
        unsafe { bindings::rust_helper_posix_timer_warn_not_requeue() };
    }
    if status != TIMER_REQUEUE_PENDING {
        timer_unlock(timer, flags);
        return (true, false);
    }

    // SAFETY: The caller supplies a live locked timer.
    let kclock = unsafe { (*timer).kclock };
    // SAFETY: The caller supplies a live locked timer.
    let overrun_last = unsafe { (*timer).it_overrun_last };
    // SAFETY: The caller supplies a live locked timer.
    let overrun = unsafe { (*timer).it_overrun };
    // SAFETY: The caller supplies a live locked timer.
    let old_status = unsafe { (*timer).it_status };
    let old_signal_seq = signal_seq;

    trace(target, TRACE_DELIVER_REARM);
    let queued = clock_rearm(kclock, timer, target);
    if check_progress(Entry::DeliverInner, target) {
        // SAFETY: Roll back the observed publication state.
        unsafe {
            (*timer).it_overrun_last = overrun_last;
            (*timer).it_overrun = overrun;
            (*timer).it_status = old_status;
            (*timer).it_signal_seq = old_signal_seq;
        }
        rollback(Entry::DeliverInner, target);
        timer_unlock(timer, flags);
        return (false, true);
    }

    trace(target, TRACE_DELIVER_PUBLISH);
    // SAFETY: The caller owns the serialized timer and signal info.
    unsafe {
        (*timer).it_overrun_last = (*timer).it_overrun;
        (*timer).it_overrun = -1;
        (*timer).it_signal_seq = (*timer).it_signal_seq.wrapping_add(1);
        (*info).__bindgen_anon_1._sifields._timer._overrun =
            overrun_to_int((*timer).it_overrun_last);
    }

    if queued {
        // SAFETY: The caller owns the serialized timer.
        unsafe { (*timer).it_status = TIMER_ARMED };
    } else {
        queue_signal_core(timer, target);
    }

    timer_unlock(timer, flags);
    (true, false)
}

fn hrtimer_setup_abs(timer: *mut Itimer) {
    let hrtimer = hrtimer_of(timer);
    // SAFETY: The caller supplies live timer storage and a direct callback.
    let clock = unsafe { (*timer).it_clock };
    // SAFETY: The caller supplies live timer storage and a compatible callback ABI.
    unsafe {
        bindings::hrtimer_setup(hrtimer, Some(posix_timer_fn), clock, HRTIMER_ABS);
    }
}

/// Selects the production clock implementation for a clock ID.
///
/// # Safety
///
/// The clock ID is an ABI value. The returned pointer references retained
/// immutable clock state.
#[export]
unsafe extern "C" fn clockid_to_kclock(id: c_int) -> *const KClock {
    let target = Target::Global;
    if check_entry(Entry::Select, target) {
        rollback(Entry::Select, target);
        return null();
    }

    trace(target, TRACE_SELECT);
    let result = if id < 0 {
        if (id as u32) & CLOCKFD_MASK_ID == CLOCKFD_ID {
            // SAFETY: This helper returns retained immutable clock state.
            unsafe { bindings::rust_helper_posix_timer_clock_dynamic() }
        } else {
            // SAFETY: This helper returns retained immutable clock state.
            unsafe { bindings::rust_helper_posix_timer_clock_cpu() }
        }
    } else {
        // SAFETY: This helper returns the retained immutable table size.
        let count = unsafe { bindings::rust_helper_posix_timer_clock_count() };
        if id as u32 >= count {
            null()
        } else {
            // SAFETY: The index was bounded by the retained table size.
            let index = unsafe { bindings::rust_helper_posix_timer_clock_array_index(id, count) };
            // SAFETY: The index is bounded and the table is immutable.
            unsafe { bindings::rust_helper_posix_timer_clock_table(index) }
        }
    };

    complete(Entry::Select, target);
    result
}

/// Initializes the hrtimer embedded in one POSIX timer.
///
/// # Safety
///
/// `timer` must point to writable, live POSIX timer storage.
#[export]
unsafe extern "C" fn common_timer_create(timer: *mut Itimer) -> c_int {
    let target = timer_target(timer);
    if check_entry(Entry::Create, target) {
        rollback(Entry::Create, target);
        return EIO;
    }

    trace(target, TRACE_CREATE);
    hrtimer_setup_abs(timer);
    complete(Entry::Create, target);
    0
}

/// Handles the shared hrtimer expiry callback for a POSIX timer.
///
/// # Safety
///
/// `timer` must point to the live hrtimer embedded in a POSIX timer.
#[export]
unsafe extern "C" fn posix_timer_fn(timer: *mut Hrtimer) -> bindings::hrtimer_restart {
    let posix_timer = timer_from_hrtimer(timer);
    let target = timer_target(posix_timer);
    if check_entry(Entry::Expire, target) {
        rollback(Entry::Expire, target);
        return bindings::hrtimer_restart::HRTIMER_NORESTART;
    }

    let flags = timer_lock(posix_timer);
    observe_locked(posix_timer, target);
    queue_signal_core(posix_timer, target);
    timer_unlock(posix_timer, flags);
    complete(Entry::Expire, target);
    bindings::hrtimer_restart::HRTIMER_NORESTART
}

/// Publishes one POSIX timer queue transition and sends its signal.
///
/// # Safety
///
/// `timer` must be live and protected by its timer lock.
#[export]
unsafe extern "C" fn posix_timer_queue_signal(timer: *mut Itimer) {
    let target = timer_target(timer);
    timer_lock_assert(timer);
    if check_entry(Entry::Queue, target) {
        rollback(Entry::Queue, target);
        return;
    }

    queue_signal_core(timer, target);
    complete(Entry::Queue, target);
}

/// Consumes one timer signal and rearms an interval timer when required.
///
/// # Safety
///
/// `info` and `timer` must be live. The caller holds the timer reference used
/// by the signal queue.
#[export]
unsafe extern "C" fn __posixtimer_deliver_signal(info: *mut Siginfo, timer: *mut Itimer) -> bool {
    let target = timer_target(timer);
    if check_entry(Entry::DeliverInner, target) {
        rollback(Entry::DeliverInner, target);
        return false;
    }

    let (result, rolled_back) = deliver_inner_core(timer, info);
    if !rolled_back {
        complete(Entry::DeliverInner, target);
    }
    result
}

/// Delivers one queued POSIX timer signal across the sighand lock boundary.
///
/// # Safety
///
/// `sigqueue` must be embedded in a live POSIX timer with a signal reference.
/// The caller must hold the current task sighand lock.
#[export]
unsafe extern "C" fn posixtimer_deliver_signal(
    info: *mut Siginfo,
    sigqueue: *mut Sigqueue,
) -> bool {
    let timer = timer_from_sigqueue(sigqueue);
    let target = timer_target(timer);
    if check_entry(Entry::DeliverOuter, target) {
        rollback(Entry::DeliverOuter, target);
        return false;
    }

    // SAFETY: The caller holds the current task sighand lock.
    unsafe { bindings::rust_helper_posix_timer_deliver_unlock() };
    let (result, _) = deliver_inner_core(timer, info);
    if !target_active(target) {
        // SAFETY: The signal reference is owned by this delivery path.
        unsafe { bindings::rust_helper_posix_timer_putref(timer) };
    }
    // SAFETY: Signal delivery resumes with the sighand lock held.
    unsafe { bindings::rust_helper_posix_timer_deliver_lock() };
    complete(Entry::DeliverOuter, target);
    result
}

/// Rearms a periodic POSIX timer from its current expiry.
///
/// # Safety
///
/// `timer` must be live and protected by its timer lock.
#[export]
unsafe extern "C" fn common_hrtimer_rearm(timer: *mut Itimer) -> bool {
    let target = timer_target(timer);
    if check_entry(Entry::Rearm, target) {
        rollback(Entry::Rearm, target);
        return false;
    }

    let hrtimer = hrtimer_of(timer);
    // SAFETY: The caller supplies a live locked timer.
    let interval = unsafe { (*timer).it_interval };
    // SAFETY: The caller supplies an initialized live hrtimer.
    let now = unsafe { bindings::hrtimer_cb_get_time(hrtimer) };
    // SAFETY: The caller supplies an initialized live hrtimer.
    let overruns = unsafe { bindings::hrtimer_forward(hrtimer, now, interval) };
    // SAFETY: The caller owns the serialized timer.
    unsafe {
        (*timer).it_overrun = (*timer).it_overrun.wrapping_add(overruns as i64);
    }
    let queued = hrtimer_start_expires_user(hrtimer, HRTIMER_ABS);
    complete(Entry::Rearm, target);
    queued
}

/// Returns the adjusted remaining time for the shared timer hrtimer.
///
/// # Safety
///
/// `timer` must be live and its hrtimer initialized. `now` uses the same clock.
#[export]
unsafe extern "C" fn common_hrtimer_remaining(timer: *mut Itimer, now: i64) -> Ktime {
    let target = timer_target(timer);
    if check_entry(Entry::Remaining, target) {
        rollback(Entry::Remaining, target);
        return 0;
    }

    let hrtimer = hrtimer_of(timer);
    // SAFETY: The caller supplies a live initialized hrtimer.
    let expires = unsafe { bindings::hrtimer_get_expires(hrtimer) };
    // SAFETY: The helper reads the retained relative-timer flag and resolution.
    let adjust =
        unsafe { bindings::rust_helper_posix_timer_hrtimer_remaining_adjust((*hrtimer).is_rel) };
    let remaining = expires.wrapping_sub(now).wrapping_sub(adjust as i64);
    complete(Entry::Remaining, target);
    remaining
}

/// Advances a periodic timer's expiry beyond the supplied current time.
///
/// # Safety
///
/// `timer` must be live and its hrtimer initialized.
#[export]
unsafe extern "C" fn common_hrtimer_forward(timer: *mut Itimer, now: i64) -> i64 {
    let target = timer_target(timer);
    if check_entry(Entry::Forward, target) {
        rollback(Entry::Forward, target);
        return 0;
    }

    let hrtimer = hrtimer_of(timer);
    // SAFETY: The caller supplies a live locked timer.
    let interval = unsafe { (*timer).it_interval };
    // SAFETY: The caller supplies an initialized live hrtimer.
    let overruns = unsafe { bindings::hrtimer_forward(hrtimer, now, interval) };
    complete(Entry::Forward, target);
    overruns as i64
}

/// Returns the current POSIX timer value and remaining interval.
///
/// # Safety
///
/// `timer` must be live and protected by its lock. `cur_setting` must point to
/// writable timer-specification storage.
#[export]
unsafe extern "C" fn common_timer_get(timer: *mut Itimer, cur_setting: *mut ItimerSpec) {
    let target = timer_target(timer);
    if check_entry(Entry::Get, target) {
        rollback(Entry::Get, target);
        return;
    }

    timer_get_core(timer, cur_setting, target);
    complete(Entry::Get, target);
}

/// Arms a POSIX timer and migrates relative realtime timers to monotonic.
///
/// # Safety
///
/// `timer` must be live, initialized, and protected by its lock.
#[export]
unsafe extern "C" fn common_hrtimer_arm(
    timer: *mut Itimer,
    expires: Ktime,
    absolute: bool,
    sigev_none: bool,
) -> bool {
    let target = timer_target(timer);
    if check_entry(Entry::Arm, target) {
        rollback(Entry::Arm, target);
        return false;
    }

    let mode = if absolute { HRTIMER_ABS } else { HRTIMER_REL };
    // SAFETY: The caller supplies a live serialized timer.
    if unsafe { (*timer).it_clock } == CLOCK_REALTIME_ID {
        // SAFETY: The helpers return retained immutable clock state.
        let selected = unsafe {
            if absolute {
                bindings::rust_helper_posix_timer_clock_realtime()
            } else {
                bindings::rust_helper_posix_timer_clock_monotonic()
            }
        };
        // SAFETY: The caller owns the serialized timer.
        unsafe { (*timer).kclock = selected.cast_mut() };
    }

    let hrtimer = hrtimer_of(timer);
    // SAFETY: The caller supplies live timer storage and a direct callback.
    let clock = unsafe { (*timer).it_clock };
    // SAFETY: The caller supplies live timer storage and a compatible callback ABI.
    unsafe {
        bindings::hrtimer_setup(hrtimer, Some(posix_timer_fn), clock, mode);
    }

    let expires = if !absolute {
        // SAFETY: The initialized hrtimer provides the callback clock time.
        let now = unsafe { bindings::hrtimer_cb_get_time(hrtimer) };
        // SAFETY: The scalar helper saturates on overflow.
        unsafe { bindings::ktime_add_safe(expires, now) }
    } else {
        expires
    };

    // SAFETY: The hrtimer was initialized above.
    unsafe { bindings::hrtimer_set_expires(hrtimer, expires) };
    let queued = if sigev_none {
        true
    } else {
        hrtimer_start_expires_user(hrtimer, HRTIMER_ABS)
    };

    complete(Entry::Arm, target);
    queued
}

/// Attempts to cancel the hrtimer embedded in a POSIX timer.
///
/// # Safety
///
/// `timer` must be live and protected by its lock.
#[export]
unsafe extern "C" fn common_hrtimer_try_to_cancel(timer: *mut Itimer) -> c_int {
    let target = timer_target(timer);
    if check_entry(Entry::TryCancel, target) {
        rollback(Entry::TryCancel, target);
        return 0;
    }

    let hrtimer = hrtimer_of(timer);
    // SAFETY: The caller supplies a live initialized hrtimer.
    let result = unsafe { bindings::hrtimer_try_to_cancel(hrtimer) };
    complete(Entry::TryCancel, target);
    result
}

/// Waits for a running shared POSIX timer callback to leave its critical path.
///
/// # Safety
///
/// `timer` must be live and protected by its lock.
#[export]
unsafe extern "C" fn common_timer_wait_running(timer: *mut Itimer) {
    let target = timer_target(timer);
    if check_entry(Entry::WaitHrtimer, target) {
        rollback(Entry::WaitHrtimer, target);
        return;
    }

    if !target_active(target) {
        let hrtimer = hrtimer_of(timer);
        // SAFETY: The helper applies the retained scheduler cancellation wait.
        unsafe {
            bindings::rust_helper_posix_timer_hrtimer_cancel_wait_running(hrtimer);
        }
    }
    complete(Entry::WaitHrtimer, target);
}

/// Dispatches a cancellation wait through the selected clock callback.
///
/// # Safety
///
/// `timer` must be live and have a selected clock callback.
#[export]
unsafe extern "C" fn timer_wait_running(timer: *mut Itimer) {
    let target = timer_target(timer);
    if check_entry(Entry::WaitClock, target) {
        rollback(Entry::WaitClock, target);
        return;
    }

    // SAFETY: The caller supplies a live selected clock.
    let kclock = unsafe { (*timer).kclock };
    clock_wait_running(kclock, timer, target);
    complete(Entry::WaitClock, target);
}

/// Resets the shared interval and overrun fields of one POSIX timer.
///
/// # Safety
///
/// `timer` must be live and protected by its lock. `new_setting` must be live.
#[export]
unsafe extern "C" fn posix_timer_set_common(timer: *mut Itimer, new_setting: *mut ItimerSpec) {
    let target = timer_target(timer);
    if check_entry(Entry::SetCommon, target) {
        rollback(Entry::SetCommon, target);
        return;
    }

    set_common_core(timer, new_setting);
    complete(Entry::SetCommon, target);
}

/// Replaces one POSIX timer specification and arms or fires its new expiry.
///
/// # Safety
///
/// `timer` must be live and protected by its lock. `new_setting` and optional
/// `old_setting` must point to valid timer-specification storage.
#[export]
unsafe extern "C" fn common_timer_set(
    timer: *mut Itimer,
    flags: c_int,
    new_setting: *mut ItimerSpec,
    old_setting: *mut ItimerSpec,
) -> c_int {
    let target = timer_target(timer);
    if check_entry(Entry::Set, target) {
        rollback(Entry::Set, target);
        return TIMER_RETRY;
    }

    // SAFETY: The caller supplies a live locked timer.
    let old_status = unsafe { (*timer).it_status };
    // SAFETY: The caller supplies a live locked timer.
    let old_interval = unsafe { (*timer).it_interval };
    // SAFETY: The caller supplies a live locked timer.
    let old_overrun = unsafe { (*timer).it_overrun };
    // SAFETY: The caller supplies a live locked timer.
    let old_overrun_last = unsafe { (*timer).it_overrun_last };
    // SAFETY: The caller supplies a live locked timer.
    let kclock = unsafe { (*timer).kclock };

    if !old_setting.is_null() {
        timer_get_core(timer, old_setting, target);
    }

    let cancel = clock_try_to_cancel(kclock, timer, target);
    if cancel < 0 {
        complete(Entry::Set, target);
        return TIMER_RETRY;
    }

    // SAFETY: The caller owns the serialized timer.
    unsafe { (*timer).it_status = TIMER_DISARMED };
    set_common_core(timer, new_setting);

    if check_progress(Entry::Set, target) {
        // SAFETY: Restore the rejected replacement before returning retry.
        unsafe {
            (*timer).it_status = old_status;
            (*timer).it_interval = old_interval;
            (*timer).it_overrun = old_overrun;
            (*timer).it_overrun_last = old_overrun_last;
        }
        rollback(Entry::Set, target);
        return TIMER_RETRY;
    }

    // SAFETY: The caller supplies a live setting.
    let value = unsafe { (*new_setting).it_value };
    if value.tv_sec == 0 && value.tv_nsec == 0 {
        complete(Entry::Set, target);
        return 0;
    }

    let mut expires = timespec_to_ktime(&value);
    if flags & TIMER_ABSTIME_FLAG != 0 {
        // SAFETY: The helper applies the current time namespace.
        let clock = unsafe { (*timer).it_clock };
        expires = timens_to_host(clock, expires);
    }
    // SAFETY: The caller supplies a live serialized timer.
    let sigev_none = unsafe { (*timer).it_sigev_notify == SIGEV_NONE_ID };
    let absolute = flags & TIMER_ABSTIME_FLAG != 0;

    if clock_arm(kclock, timer, expires, absolute, sigev_none, target) {
        // SAFETY: The caller owns the serialized timer.
        unsafe { (*timer).it_status = TIMER_ARMED };
    } else {
        queue_signal_core(timer, target);
    }

    complete(Entry::Set, target);
    0
}

/// Cancels one POSIX timer as part of deletion.
///
/// # Safety
///
/// `timer` must be live and protected by its lock.
#[export]
unsafe extern "C" fn common_timer_del(timer: *mut Itimer) -> c_int {
    let target = timer_target(timer);
    if check_entry(Entry::Delete, target) {
        rollback(Entry::Delete, target);
        return TIMER_RETRY;
    }

    // SAFETY: The caller supplies a live selected clock.
    let kclock = unsafe { (*timer).kclock };
    if clock_try_to_cancel(kclock, timer, target) < 0 {
        complete(Entry::Delete, target);
        return TIMER_RETRY;
    }
    // SAFETY: The caller owns the serialized timer.
    unsafe { (*timer).it_status = TIMER_DISARMED };
    complete(Entry::Delete, target);
    0
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Resets native POSIX timer clock-state test observations.
///
/// # Safety
///
/// KUnit must call this while no observed timer operation is active.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
    CRITICAL_LOCKED.store(0, Ordering::Relaxed);
    // SAFETY: No observed timer test is active during reset.
    unsafe {
        bindings::posix_timer_clock_state_test_set_active_timer(null_mut());
    }
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Selects one direct-entry failure pair.
///
/// # Safety
///
/// `entry` and `stage` must use documented values.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_fail_next(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// KUnit serializes reads with injections.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Returns one entry-stage observation counter.
///
/// # Safety
///
/// `entry` and `stage` must use documented values.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[(entry as usize - 1) * STAGE_COUNT + stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Checks that no injected failure remains pending.
///
/// # Safety
///
/// KUnit serializes reads and injections.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Relaxed) == 0 && FAIL_STAGE.load(Ordering::Relaxed) == u32::MAX
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Checks that every direct entry observed a completed or rolled-back path.
///
/// # Safety
///
/// KUnit invokes every direct entry before this observation.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_observe_all() -> bool {
    for entry in 1..=ENTRY_COUNT {
        let base = (entry - 1) * STAGE_COUNT;
        let completed = COUNTS[base + STAGE_COMPLETE as usize].load(Ordering::Acquire);
        let rolled_back = COUNTS[base + STAGE_ROLLBACK as usize].load(Ordering::Acquire);
        if completed == 0 && rolled_back == 0 {
            return false;
        }
    }
    true
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Returns the number of active-target trace records.
///
/// # Safety
///
/// KUnit serializes reads with traced operations.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Relaxed)
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Returns one active-target trace record.
///
/// # Safety
///
/// `index` is an observation index. No pointer is dereferenced.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_trace_at(index: u32) -> u32 {
    if index as usize >= TRACE_LIMIT {
        return 0;
    }
    TRACE_LOG[index as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST)]
/// Returns the number of observed points with the timer lock held.
///
/// # Safety
///
/// KUnit serializes reads with traced operations.
#[export]
unsafe extern "C" fn rust_posix_timer_clock_state_test_critical_locked() -> u32 {
    CRITICAL_LOCKED.load(Ordering::Relaxed)
}
