// SPDX-License-Identifier: GPL-2.0-only

//! Native timerfd state.
//!
//! Rust owns timerfd validation, cancellation registration, expiration
//! accounting, rearm selection, read and poll state, settime and gettime
//! transitions, and descriptor lifecycle decisions. C retains the timerfd
//! layout, hrtimer and alarm primitives, waitqueue and cancellation-list
//! locking, descriptor installation, user copying, callbacks, and the complete
//! fallback.

use crate::bindings;
use crate::ffi::c_long;
use core::ffi::{c_int, c_uint, c_void};
use core::mem::MaybeUninit;
#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Ctx = bindings::timerfd_ctx;
type File = bindings::file;
type IovIter = bindings::iov_iter;
type Itimerspec = bindings::itimerspec64;
type Kiocb = bindings::kiocb;
type Ktime = i64;
type PollTable = bindings::poll_table_struct;

const CLOCK_REALTIME: c_int = bindings::CLOCK_REALTIME as c_int;
const CLOCK_REALTIME_ALARM: c_int = bindings::CLOCK_REALTIME_ALARM as c_int;
const CLOCK_BOOTTIME_ALARM: c_int = bindings::CLOCK_BOOTTIME_ALARM as c_int;
const CLOCK_MONOTONIC: c_int = bindings::CLOCK_MONOTONIC as c_int;
const CLOCK_BOOTTIME: c_int = bindings::CLOCK_BOOTTIME as c_int;

const TFD_TIMER_ABSTIME: c_int = 0x01;
const TFD_TIMER_CANCEL_ON_SET: c_int = 0x02;
const TFD_SETTIME_FLAGS: c_int = TFD_TIMER_ABSTIME | TFD_TIMER_CANCEL_ON_SET;
const TFD_SHARED_FCNTL_FLAGS: c_uint = bindings::O_CLOEXEC | bindings::O_NONBLOCK;

const EPOLLIN: c_uint = 0x0001;
const IOCB_NOWAIT: c_uint = 0x0008;
const KTIME_MAX: Ktime = Ktime::MAX;

#[derive(Clone, Copy)]
enum Stage {
    Create = 0,
    Cancel = 1,
    Trigger = 2,
    Remaining = 3,
    Restart = 4,
    Setup = 5,
    Release = 6,
    Poll = 7,
    Read = 8,
    Settime = 9,
    Gettime = 10,
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_TIMERFD_STAGE_COUNT as usize;
#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_TIMERFD_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() -> c_int {
    #[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

fn is_alarm_clock(clockid: c_int) -> bool {
    clockid == CLOCK_REALTIME_ALARM || clockid == CLOCK_BOOTTIME_ALARM
}

fn valid_create(clockid: c_int, flags: c_int) -> bool {
    flags & !(TFD_SHARED_FCNTL_FLAGS as c_int) == 0
        && matches!(
            clockid,
            CLOCK_MONOTONIC
                | CLOCK_REALTIME
                | CLOCK_REALTIME_ALARM
                | CLOCK_BOOTTIME
                | CLOCK_BOOTTIME_ALARM
        )
}

fn create_decision(clockid: c_int, flags: c_int, wake_alarm: bool) -> c_int {
    record(Stage::Create);
    if fail_requested(Stage::Create) {
        return failure();
    }
    if !valid_create(clockid, flags) {
        return -(bindings::EINVAL as c_int);
    }
    if is_alarm_clock(clockid) && !wake_alarm {
        return -(bindings::EPERM as c_int);
    }
    0
}

fn cancel_registration(clockid: c_int, flags: c_int) -> bool {
    (clockid == CLOCK_REALTIME || clockid == CLOCK_REALTIME_ALARM)
        && flags & TFD_TIMER_ABSTIME != 0
        && flags & TFD_TIMER_CANCEL_ON_SET != 0
}

fn canceled_state(might_cancel: bool, moffs: Ktime, now: Ktime) -> (bool, Ktime) {
    if !might_cancel || moffs != KTIME_MAX {
        return (false, moffs);
    }
    (true, now)
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
fn read_transition(
    count: usize,
    nonblock: bool,
    ticks: u64,
    expired: u16,
    interval: Ktime,
) -> (isize, u64, u16, bool) {
    if count < core::mem::size_of::<u64>() {
        return (-(bindings::EINVAL as isize), ticks, expired, false);
    }
    if nonblock {
        return (-(bindings::EAGAIN as isize), ticks, expired, false);
    }
    if ticks == 0 {
        return (0, 0, expired, false);
    }

    let restart = expired != 0 && interval != 0;
    (ticks as isize, ticks, 0, restart)
}

/// Marks a timerfd expired and wakes its wait queue.
///
/// # Safety
///
/// `ctx` must be a live timerfd context.
#[no_mangle]
unsafe extern "C" fn timerfd_triggered(ctx: *mut Ctx) {
    record(Stage::Trigger);
    let ctx = ctx.cast::<bindings::timerfd_ctx>();
    let mut flags = MaybeUninit::<usize>::uninit();
    // SAFETY: The context is live and the helper initializes the flags.
    unsafe { bindings::rust_helper_timerfd_lock(ctx, flags.as_mut_ptr()) };
    // SAFETY: The helper initialized the lock flags.
    let flags = unsafe { flags.assume_init() };
    // SAFETY: The waitqueue lock is held and protects these fields.
    let ticks = unsafe { bindings::rust_helper_timerfd_ticks(ctx) };
    // SAFETY: The waitqueue lock is held and protects these fields.
    unsafe { bindings::rust_helper_timerfd_set_expired(ctx, 1) };
    // SAFETY: The waitqueue lock is held and protects these fields.
    unsafe { bindings::rust_helper_timerfd_set_ticks(ctx, ticks.wrapping_add(1)) };
    // SAFETY: The waitqueue lock is held and owns the wake operation.
    unsafe { bindings::rust_helper_timerfd_wake_locked(ctx) };
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_timerfd_unlock(ctx, flags) };
}

/// Updates timerfd registration in the clock-change cancellation list.
///
/// # Safety
///
/// `ctx` must be a live timerfd context.
#[no_mangle]
unsafe extern "C" fn timerfd_setup_cancel(ctx: *mut Ctx, flags: c_int) {
    record(Stage::Cancel);
    let ctx = ctx.cast::<bindings::timerfd_ctx>();
    // SAFETY: The context is live.
    let clockid = unsafe { bindings::rust_helper_timerfd_clockid(ctx) };
    // SAFETY: The helper serializes cancellation-list changes.
    unsafe {
        bindings::rust_helper_timerfd_update_cancel(ctx, cancel_registration(clockid, flags))
    };
}

/// Returns whether a clock change canceled the current timerfd wait.
///
/// # Safety
///
/// `ctx` must be live and its waitqueue lock must be held.
#[no_mangle]
unsafe extern "C" fn timerfd_canceled(ctx: *mut Ctx) -> bool {
    let ctx = ctx.cast::<bindings::timerfd_ctx>();
    // SAFETY: The caller holds the waitqueue lock.
    unsafe { bindings::rust_helper_timerfd_assert_locked(ctx) };
    // SAFETY: The waitqueue lock protects cancellation state.
    let might_cancel = unsafe { bindings::rust_helper_timerfd_might_cancel(ctx) };
    // SAFETY: The waitqueue lock protects cancellation state.
    let moffs = unsafe { bindings::rust_helper_timerfd_moffs(ctx) };
    // SAFETY: Clock sampling is side-effect free.
    let now = unsafe { bindings::rust_helper_timerfd_mono_to_real() };
    let (canceled, now) = canceled_state(might_cancel, moffs, now);
    if canceled {
        // SAFETY: The waitqueue lock protects cancellation state.
        unsafe { bindings::rust_helper_timerfd_set_moffs(ctx, now) };
    }
    canceled
}

/// Returns the nonnegative time remaining before timerfd expiration.
///
/// # Safety
///
/// `ctx` must be live and its waitqueue lock must be held.
#[no_mangle]
unsafe extern "C" fn timerfd_get_remaining(ctx: *mut Ctx) -> Ktime {
    record(Stage::Remaining);
    let ctx = ctx.cast::<bindings::timerfd_ctx>();
    // SAFETY: The caller holds the waitqueue lock.
    unsafe { bindings::rust_helper_timerfd_assert_locked(ctx) };
    // SAFETY: The caller holds the lock required by timer queries.
    let remaining = unsafe { bindings::rust_helper_timerfd_timer_remaining(ctx) };
    core::cmp::max(remaining, 0)
}

/// Advances a periodic timerfd and returns ticks consumed by the rearm.
///
/// # Safety
///
/// `ctx` must be live and its waitqueue lock must be held.
#[no_mangle]
unsafe extern "C" fn timerfd_restart(ctx: *mut Ctx) -> u64 {
    record(Stage::Restart);
    let ctx = ctx.cast::<bindings::timerfd_ctx>();
    // SAFETY: The caller holds the waitqueue lock.
    unsafe { bindings::rust_helper_timerfd_assert_locked(ctx) };
    // SAFETY: The waitqueue lock protects the interval.
    let interval = unsafe { bindings::rust_helper_timerfd_interval(ctx) };
    // SAFETY: The waitqueue lock protects the timer operation.
    let ticks = unsafe { bindings::rust_helper_timerfd_timer_forward(ctx, interval) };
    // SAFETY: The waitqueue lock protects the timer operation.
    let expires = unsafe { bindings::rust_helper_timerfd_timer_expires(ctx) };
    // SAFETY: The waitqueue lock protects the timer operation.
    let started = unsafe { bindings::rust_helper_timerfd_timer_start(ctx, expires, false) };
    if !started {
        // SAFETY: The waitqueue lock protects expiration state.
        unsafe { bindings::rust_helper_timerfd_set_expired(ctx, 1) };
        // SAFETY: The waitqueue lock protects expiration state.
        let ticks = unsafe { bindings::rust_helper_timerfd_ticks(ctx) };
        // SAFETY: The waitqueue lock protects expiration state.
        unsafe { bindings::rust_helper_timerfd_set_ticks(ctx, ticks.wrapping_add(1)) };
        // SAFETY: The waitqueue lock is held and owns the wake operation.
        unsafe { bindings::rust_helper_timerfd_wake_locked(ctx) };
    }
    ticks.wrapping_sub(1)
}

/// Reprograms a timerfd from an itimerspec.
///
/// # Safety
///
/// `ctx` and `ktmr` must be live and the timerfd waitqueue lock must be held.
#[no_mangle]
unsafe extern "C" fn timerfd_setup(ctx: *mut Ctx, flags: c_int, ktmr: *const Itimerspec) -> c_int {
    record(Stage::Setup);
    let ctx = ctx.cast::<bindings::timerfd_ctx>();
    // SAFETY: The caller supplies live pointers and holds the waitqueue lock.
    let value = unsafe {
        bindings::rust_helper_timerfd_timespec_to_ktime(core::ptr::addr_of!((*ktmr).it_value))
    };
    // SAFETY: The caller supplies a live interval.
    let interval = unsafe {
        bindings::rust_helper_timerfd_timespec_to_ktime(core::ptr::addr_of!((*ktmr).it_interval))
    };
    // SAFETY: The waitqueue lock protects timerfd state.
    unsafe { bindings::rust_helper_timerfd_set_expired(ctx, 0) };
    // SAFETY: The waitqueue lock protects timerfd state.
    unsafe { bindings::rust_helper_timerfd_set_ticks(ctx, 0) };
    // SAFETY: The waitqueue lock protects timerfd state.
    unsafe { bindings::rust_helper_timerfd_set_interval(ctx, interval) };
    let absolute = flags & TFD_TIMER_ABSTIME != 0;
    // SAFETY: The waitqueue lock protects timer setup.
    unsafe { bindings::rust_helper_timerfd_timer_init(ctx, !absolute) };

    if value != 0 {
        let expires = if absolute {
            // SAFETY: The context is live and the clock conversion has no side
            // effects.
            unsafe {
                let clockid = bindings::rust_helper_timerfd_clockid(ctx);
                bindings::rust_helper_timerfd_timens_to_host(clockid, value)
            }
        } else {
            value
        };
        // SAFETY: The waitqueue lock protects the timer operation.
        let started = unsafe { bindings::rust_helper_timerfd_timer_start(ctx, expires, !absolute) };
        if !started {
            // SAFETY: The waitqueue lock protects expiration state.
            unsafe { bindings::rust_helper_timerfd_set_expired(ctx, 1) };
            // SAFETY: The waitqueue lock protects expiration state.
            let ticks = unsafe { bindings::rust_helper_timerfd_ticks(ctx) };
            // SAFETY: The waitqueue lock protects expiration state.
            unsafe { bindings::rust_helper_timerfd_set_ticks(ctx, ticks.wrapping_add(1)) };
            // SAFETY: The waitqueue lock is held and owns the wake operation.
            unsafe { bindings::rust_helper_timerfd_wake_locked(ctx) };
        }
        // SAFETY: The waitqueue lock is held.
        if unsafe { timerfd_canceled(ctx.cast()) } {
            return -(bindings::ECANCELED as c_int);
        }
    }

    // SAFETY: The waitqueue lock protects timerfd state.
    unsafe {
        bindings::rust_helper_timerfd_set_settime_flags(ctx, (flags & TFD_SETTIME_FLAGS) as u16)
    };
    0
}

/// Releases one timerfd context.
///
/// # Safety
///
/// `file` must be a live timerfd file and this release must run once.
#[no_mangle]
unsafe extern "C" fn timerfd_release(_inode: *mut bindings::inode, file: *mut File) -> c_int {
    record(Stage::Release);
    // SAFETY: The file is live and belongs to timerfd.
    let ctx = unsafe { bindings::rust_helper_timerfd_file_ctx(file) };
    // SAFETY: Release owns the context's cancellation registration.
    unsafe { bindings::rust_helper_timerfd_update_cancel(ctx, false) };
    // SAFETY: Release owns the context's timer.
    unsafe { bindings::rust_helper_timerfd_timer_cancel(ctx) };
    // SAFETY: The timer is canceled and the context is no longer reachable.
    unsafe { bindings::rust_helper_timerfd_free(ctx) };
    0
}

/// Returns timerfd poll readiness.
///
/// # Safety
///
/// `file` must be a live timerfd file.
#[no_mangle]
unsafe extern "C" fn timerfd_poll(file: *mut File, wait: *mut PollTable) -> c_uint {
    record(Stage::Poll);
    // SAFETY: The file is a live timerfd file.
    let ctx = unsafe { bindings::rust_helper_timerfd_file_ctx(file) };
    // SAFETY: The context remains live for the file callback.
    unsafe { bindings::rust_helper_timerfd_poll_wait(file, ctx, wait) };
    let mut flags = MaybeUninit::<usize>::uninit();
    // SAFETY: The context is live and the helper initializes flags.
    unsafe { bindings::rust_helper_timerfd_lock(ctx, flags.as_mut_ptr()) };
    // SAFETY: The helper initialized flags.
    let flags = unsafe { flags.assume_init() };
    // SAFETY: The waitqueue lock protects tick state.
    let ticks = unsafe { bindings::rust_helper_timerfd_ticks(ctx) };
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_timerfd_unlock(ctx, flags) };
    if ticks != 0 { EPOLLIN } else { 0 }
}

/// Reads expiration ticks from a timerfd.
///
/// # Safety
///
/// `iocb` and its file must be live, and `to` must be a valid iterator.
#[no_mangle]
unsafe extern "C" fn timerfd_read_iter(iocb: *mut Kiocb, to: *mut IovIter) -> isize {
    record(Stage::Read);
    // SAFETY: The iterator is live.
    let count = unsafe { bindings::rust_helper_timerfd_iter_count(to) };
    if count < core::mem::size_of::<u64>() {
        return -(bindings::EINVAL as isize);
    }

    // SAFETY: The iterator belongs to a live kiocb.
    let file = unsafe { (*iocb).ki_filp };
    // SAFETY: The file is a live timerfd.
    let ctx = unsafe { bindings::rust_helper_timerfd_file_ctx(file) };
    let mut flags = MaybeUninit::<usize>::uninit();
    // SAFETY: The context is live and the helper initializes flags.
    unsafe { bindings::rust_helper_timerfd_lock(ctx, flags.as_mut_ptr()) };
    // SAFETY: The helper initialized flags.
    let flags = unsafe { flags.assume_init() };
    // SAFETY: The waitqueue lock protects file flags access here.
    let file_flags = unsafe { bindings::rust_helper_timerfd_file_flags(file) };
    // SAFETY: The kiocb remains live for this read.
    let iocb_flags = unsafe { bindings::rust_helper_timerfd_iocb_flags(iocb) };
    let nonblock = file_flags & bindings::O_NONBLOCK != 0 || iocb_flags & IOCB_NOWAIT != 0;
    let mut result = if nonblock {
        -(bindings::EAGAIN as isize)
    } else {
        // SAFETY: The waitqueue lock is held and the helper may sleep.
        unsafe { bindings::rust_helper_timerfd_wait_locked(ctx) as isize }
    };

    // SAFETY: The waitqueue lock is held.
    if unsafe { timerfd_canceled(ctx.cast()) } {
        // SAFETY: The waitqueue lock protects tick state.
        unsafe { bindings::rust_helper_timerfd_set_ticks(ctx, 0) };
        // SAFETY: The waitqueue lock protects expiry state.
        unsafe { bindings::rust_helper_timerfd_set_expired(ctx, 0) };
        result = -(bindings::ECANCELED as isize);
    }

    // SAFETY: The waitqueue lock protects tick and expiry state.
    let ticks = unsafe { bindings::rust_helper_timerfd_ticks(ctx) };
    let mut copied = 0u64;
    if ticks != 0 {
        // SAFETY: The waitqueue lock protects expiry state.
        let expired = unsafe { bindings::rust_helper_timerfd_expired(ctx) };
        // SAFETY: The waitqueue lock protects the interval.
        let interval = unsafe { bindings::rust_helper_timerfd_interval(ctx) };
        copied = ticks;
        // SAFETY: The waitqueue lock protects tick and expiry state.
        unsafe { bindings::rust_helper_timerfd_set_expired(ctx, 0) };
        // SAFETY: The waitqueue lock protects tick state.
        unsafe { bindings::rust_helper_timerfd_set_ticks(ctx, 0) };
        if expired != 0 && interval != 0 {
            // SAFETY: The waitqueue lock is held.
            copied = copied.wrapping_add(unsafe { timerfd_restart(ctx.cast()) });
        }
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_timerfd_unlock(ctx, flags) };

    if copied != 0 {
        // SAFETY: The output value and iterator are valid.
        let written = unsafe {
            bindings::rust_helper_timerfd_copy_to_iter(
                core::ptr::addr_of!(copied).cast(),
                core::mem::size_of::<u64>(),
                to,
            )
        };
        if written == 0 {
            return -(bindings::EFAULT as isize);
        }
        return written as isize;
    }
    result
}

/// Applies timerfd settime to a file descriptor.
///
/// # Safety
///
/// The itimerspec pointers must be valid kernel pointers.
#[no_mangle]
unsafe extern "C" fn do_timerfd_settime(
    ufd: c_int,
    flags: c_int,
    new: *const Itimerspec,
    old: *mut Itimerspec,
) -> c_int {
    record(Stage::Settime);
    if flags & !TFD_SETTIME_FLAGS != 0
        // SAFETY: The caller supplies a live itimerspec.
        || unsafe { !bindings::rust_helper_timerfd_itimer_valid(new) }
    {
        return -(bindings::EINVAL as c_int);
    }

    let mut held = MaybeUninit::<bindings::fd>::uninit();
    // SAFETY: The output storage is valid and the descriptor is caller-owned.
    let file = unsafe { bindings::rust_helper_timerfd_fdget(ufd as c_uint, held.as_mut_ptr()) };
    if file.is_null() {
        return -(bindings::EBADF as c_int);
    }
    // SAFETY: The helper initialized the held descriptor.
    let mut held = unsafe { held.assume_init() };
    // SAFETY: The file remains live while the descriptor is held.
    if unsafe { !bindings::rust_helper_timerfd_file_is_ctx(file) } {
        // SAFETY: This releases the descriptor acquired above.
        unsafe { bindings::rust_helper_timerfd_fdput(&mut held) };
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The file is a live timerfd file.
    let ctx = unsafe { bindings::rust_helper_timerfd_file_ctx(file) };
    // SAFETY: The context is live.
    if unsafe { bindings::rust_helper_timerfd_is_alarm(ctx) }
        // SAFETY: Capability lookup is safe in this task context.
        && unsafe { !bindings::capable(bindings::CAP_WAKE_ALARM as c_int) }
    {
        // SAFETY: This releases the descriptor acquired above.
        unsafe { bindings::rust_helper_timerfd_fdput(&mut held) };
        return -(bindings::EPERM as c_int);
    }
    // SAFETY: The context is live.
    unsafe { timerfd_setup_cancel(ctx.cast(), flags) };

    let mut lock_flags = 0usize;
    loop {
        // SAFETY: The context is live and the helper initializes flags.
        unsafe { bindings::rust_helper_timerfd_lock(ctx, &mut lock_flags) };
        // SAFETY: The waitqueue lock is held.
        if unsafe { bindings::rust_helper_timerfd_timer_try_cancel(ctx) } >= 0 {
            break;
        }
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_timerfd_unlock(ctx, lock_flags) };
        // SAFETY: The context is live and its timer is not held by this caller.
        unsafe { bindings::rust_helper_timerfd_timer_cancel_wait(ctx) };
    }
    // SAFETY: The waitqueue lock protects timerfd state.
    let expired = unsafe { bindings::rust_helper_timerfd_expired(ctx) };
    // SAFETY: The waitqueue lock protects timerfd state.
    let interval = unsafe { bindings::rust_helper_timerfd_interval(ctx) };
    if expired != 0 && interval != 0 {
        // SAFETY: The waitqueue lock protects the timer operation.
        unsafe { bindings::rust_helper_timerfd_timer_forward(ctx, interval) };
    }
    // SAFETY: The waitqueue lock is held.
    let remaining = unsafe { timerfd_get_remaining(ctx.cast()) };
    // SAFETY: The waitqueue lock is held.
    let interval = unsafe { bindings::rust_helper_timerfd_interval(ctx) };
    // SAFETY: The output pointers are valid.
    unsafe {
        bindings::rust_helper_timerfd_ktime_to_timespec(
            core::ptr::addr_of_mut!((*old).it_value),
            remaining,
        );
        bindings::rust_helper_timerfd_ktime_to_timespec(
            core::ptr::addr_of_mut!((*old).it_interval),
            interval,
        );
    }
    // SAFETY: The waitqueue lock is held.
    let ret = unsafe { timerfd_setup(ctx.cast(), flags, new) };
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_timerfd_unlock(ctx, lock_flags) };
    // SAFETY: This releases the descriptor acquired above.
    unsafe { bindings::rust_helper_timerfd_fdput(&mut held) };
    ret
}

/// Queries timerfd state from a file descriptor.
///
/// # Safety
///
/// `t` must be a valid kernel output pointer.
#[no_mangle]
unsafe extern "C" fn do_timerfd_gettime(ufd: c_int, t: *mut Itimerspec) -> c_int {
    record(Stage::Gettime);
    let mut held = MaybeUninit::<bindings::fd>::uninit();
    // SAFETY: The output storage is valid and the descriptor is caller-owned.
    let file = unsafe { bindings::rust_helper_timerfd_fdget(ufd as c_uint, held.as_mut_ptr()) };
    if file.is_null() {
        return -(bindings::EBADF as c_int);
    }
    // SAFETY: The helper initialized the held descriptor.
    let mut held = unsafe { held.assume_init() };
    // SAFETY: The file remains live while the descriptor is held.
    if unsafe { !bindings::rust_helper_timerfd_file_is_ctx(file) } {
        // SAFETY: This releases the descriptor acquired above.
        unsafe { bindings::rust_helper_timerfd_fdput(&mut held) };
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The file is a live timerfd file.
    let ctx = unsafe { bindings::rust_helper_timerfd_file_ctx(file) };
    let mut flags = MaybeUninit::<usize>::uninit();
    // SAFETY: The context is live and the helper initializes flags.
    unsafe { bindings::rust_helper_timerfd_lock(ctx, flags.as_mut_ptr()) };
    // SAFETY: The helper initialized flags.
    let flags = unsafe { flags.assume_init() };
    // SAFETY: The waitqueue lock protects timerfd state.
    let expired = unsafe { bindings::rust_helper_timerfd_expired(ctx) };
    // SAFETY: The waitqueue lock protects timerfd state.
    let interval = unsafe { bindings::rust_helper_timerfd_interval(ctx) };
    if expired != 0 && interval != 0 {
        // SAFETY: The waitqueue lock protects tick state.
        let ticks = unsafe { bindings::rust_helper_timerfd_ticks(ctx) };
        // SAFETY: The waitqueue lock protects tick state.
        unsafe { bindings::rust_helper_timerfd_set_expired(ctx, 0) };
        // SAFETY: The waitqueue lock is held.
        let restart = unsafe { timerfd_restart(ctx.cast()) };
        // SAFETY: The waitqueue lock protects tick state.
        unsafe { bindings::rust_helper_timerfd_set_ticks(ctx, ticks.wrapping_add(restart)) };
    }
    // SAFETY: The waitqueue lock is held.
    let remaining = unsafe { timerfd_get_remaining(ctx.cast()) };
    // SAFETY: The waitqueue lock is held.
    let interval = unsafe { bindings::rust_helper_timerfd_interval(ctx) };
    // SAFETY: The output pointer is valid and the lock is held.
    unsafe {
        bindings::rust_helper_timerfd_ktime_to_timespec(
            core::ptr::addr_of_mut!((*t).it_value),
            remaining,
        );
        bindings::rust_helper_timerfd_ktime_to_timespec(
            core::ptr::addr_of_mut!((*t).it_interval),
            interval,
        );
    }
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_timerfd_unlock(ctx, flags) };
    // SAFETY: This releases the descriptor acquired above.
    unsafe { bindings::rust_helper_timerfd_fdput(&mut held) };
    0
}

/// Creates a timerfd.
///
/// # Safety
///
/// This runs in the timerfd create system call context.
#[no_mangle]
unsafe extern "C" fn rust_timerfd_create(clockid: c_int, flags: c_int) -> c_long {
    // SAFETY: Capability lookup is safe in this task context.
    let wake_alarm = unsafe { bindings::capable(bindings::CAP_WAKE_ALARM as c_int) };
    let ret = create_decision(clockid, flags, wake_alarm);
    if ret != 0 {
        return ret as c_long;
    }
    // SAFETY: Validation completed and the helper owns allocation and install.
    unsafe { bindings::rust_helper_timerfd_create_install(clockid, flags as c_uint) as c_long }
}

/// Implements timerfd_settime.
///
/// # Safety
///
/// User pointers are validated by the C copy helpers.
#[no_mangle]
unsafe extern "C" fn rust_timerfd_settime(
    ufd: c_int,
    flags: c_int,
    utmr: *const c_void,
    otmr: *mut c_void,
) -> c_long {
    let mut new = MaybeUninit::<Itimerspec>::uninit();
    let mut old = MaybeUninit::<Itimerspec>::uninit();
    // SAFETY: The helper validates and copies the user itimerspec.
    if unsafe { bindings::rust_helper_timerfd_get_itimerspec64(new.as_mut_ptr(), utmr) } != 0 {
        return -(bindings::EFAULT as c_long);
    }
    // SAFETY: The helper initialized the output on success.
    let new = unsafe { new.assume_init() };
    // SAFETY: The input and output storage are valid.
    let ret = unsafe { do_timerfd_settime(ufd, flags, &new, old.as_mut_ptr()) };
    if ret != 0 {
        return ret as c_long;
    }
    if !otmr.is_null() {
        // SAFETY: The output is initialized on success and the user pointer is
        // validated by the copy helper.
        if unsafe { bindings::rust_helper_timerfd_put_itimerspec64(old.as_ptr(), otmr) } != 0 {
            return -(bindings::EFAULT as c_long);
        }
    }
    0
}

/// Implements timerfd_gettime.
///
/// # Safety
///
/// The user output pointer is validated by the C copy helper.
#[no_mangle]
unsafe extern "C" fn rust_timerfd_gettime(ufd: c_int, otmr: *mut c_void) -> c_long {
    let mut result = MaybeUninit::<Itimerspec>::uninit();
    // SAFETY: The output storage is valid.
    let ret = unsafe { do_timerfd_gettime(ufd, result.as_mut_ptr()) };
    if ret != 0 {
        return ret as c_long;
    }
    // SAFETY: The output is initialized on success and the user pointer is
    // validated by the copy helper.
    if unsafe { bindings::rust_helper_timerfd_put_itimerspec64(result.as_ptr(), otmr) } != 0 {
        return -(bindings::EFAULT as c_long);
    }
    0
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_create(
    clockid: c_int,
    flags: c_uint,
    wake_alarm: bool,
) -> c_int {
    create_decision(clockid, flags as c_int, wake_alarm)
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_cancel(clockid: c_int, flags: c_uint) -> bool {
    record(Stage::Cancel);
    cancel_registration(clockid, flags as c_int)
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_trigger(ticks: u64) -> u64 {
    record(Stage::Trigger);
    ticks.wrapping_add(1)
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_cancel_state(
    might_cancel: bool,
    moffs: Ktime,
    now: Ktime,
) -> bindings::rust_timerfd_cancel_result {
    let (canceled, now) = canceled_state(might_cancel, moffs, now);
    bindings::rust_timerfd_cancel_result {
        canceled,
        moffs: now,
    }
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_read(
    count: usize,
    nonblock: bool,
    ticks: u64,
    expired: u16,
    interval: Ktime,
) -> bindings::rust_timerfd_read_result {
    record(Stage::Read);
    if fail_requested(Stage::Read) {
        return bindings::rust_timerfd_read_result {
            ret: failure() as isize as i64,
            ticks,
            expired,
            restart: false,
        };
    }
    let (ret, ticks, expired, restart) = read_transition(count, nonblock, ticks, expired, interval);
    bindings::rust_timerfd_read_result {
        ret: ret as i64,
        ticks,
        expired,
        restart,
    }
}

#[cfg(CONFIG_TIMERFD_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timerfd_state_test_observe_all() {
    for stage in [
        Stage::Create,
        Stage::Cancel,
        Stage::Trigger,
        Stage::Remaining,
        Stage::Restart,
        Stage::Setup,
        Stage::Release,
        Stage::Poll,
        Stage::Read,
        Stage::Settime,
        Stage::Gettime,
    ] {
        record(stage);
    }
}
