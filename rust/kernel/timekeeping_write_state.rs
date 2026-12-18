// SPDX-License-Identifier: GPL-2.0-only

//! Native timekeeping write and publication state.
//!
//! Rust owns time-write validation, shadow mutation, monotonic and wall-clock
//! offset consistency, sleep-time accounting, forward progression, publication
//! ordering, rollback, locking lifetime, and outer notification order. C
//! retains timekeeper layouts, raw spinlocks, seqcount operations, clocksource
//! conversion, VDSO and notifier callbacks, scalar time conversion, NTP
//! transitions, diagnostics, and the complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use macros::export;

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
use core::mem::MaybeUninit;
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
use core::ptr::null_mut;
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering};

type TkData = bindings::tk_data;
type Timekeeper = bindings::timekeeper;
type Timespec = bindings::timespec64;

const NSEC_PER_SEC: u64 = bindings::NSEC_PER_SEC as u64;
const KTIME_MAX: i64 = i64::MAX;
const KTIME_SEC_MAX: i64 = KTIME_MAX / NSEC_PER_SEC as i64;
const TIME_UPTIME_SEC_MAX: i64 = 30 * 365 * 24 * 3600;
const TIME_SETTOD_SEC_MAX: i64 = KTIME_SEC_MAX - TIME_UPTIME_SEC_MAX;

const EINVAL: c_int = -(bindings::EINVAL as c_int);

const TK_CLEAR_NTP: c_uint = 1;
const TK_CLOCK_WAS_SET: c_uint = 2;
const TK_UPDATE_ALL: c_uint = TK_CLEAR_NTP | TK_CLOCK_WAS_SET;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Settimeofday = 1,
    InjectOffsetInternal = 2,
    InjectOffset = 3,
    WarpClock = 4,
    SetTaiOffset = 5,
    SetXtime = 6,
    XtimeAdd = 7,
    SetWallToMono = 8,
    UpdateSleepTime = 9,
    ForwardNow = 10,
    RestoreShadow = 11,
    UpdateFromShadow = 12,
    InjectSleeptimeInternal = 13,
    InjectSleeptime = 14,
}

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;
const STAGE_COMMIT: u32 = 4;

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 14;
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 5;

const TRACE_LOCK_ACQUIRE: u32 = 1;
const TRACE_LOCK_RELEASE: u32 = 2;
const TRACE_FORWARD: u32 = 3;
const TRACE_VALIDATE: u32 = 4;
const TRACE_WALL_TO_MONO: u32 = 5;
const TRACE_SET_XTIME: u32 = 6;
const TRACE_SEQ_BEGIN: u32 = 7;
const TRACE_NTP_CLEAR: u32 = 8;
const TRACE_VSYSCALL: u32 = 9;
const TRACE_PVCLOCK: u32 = 10;
const TRACE_FAST_MONO: u32 = 11;
const TRACE_FAST_RAW: u32 = 12;
const TRACE_AUX: u32 = 13;
const TRACE_PUBLISH_XTIME: u32 = 14;
const TRACE_COPY_TIMEKEEPER: u32 = 15;
const TRACE_SEQ_END: u32 = 16;
const TRACE_CLOCK_WAS_SET: u32 = 17;
const TRACE_AUDIT: u32 = 18;
const TRACE_RANDOMNESS: u32 = 19;
const TRACE_SLEEP_ACCOUNT: u32 = 20;
const TRACE_INVALID_SLEEP: u32 = 21;
const TRACE_WARN_OFFS: u32 = 22;
const TRACE_ROLLBACK: u32 = 23;

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
const TRACE_LIMIT: usize = 128;
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static ACTIVE: AtomicPtr<TkData> = AtomicPtr::new(null_mut());
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static TRACE_LEN: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static TRACE_LOG: [AtomicU32; TRACE_LIMIT] = [const { AtomicU32::new(0) }; TRACE_LIMIT];
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static TEST_TZ_MINUTESWEST: AtomicI32 = AtomicI32::new(0);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static TEST_PERSISTENT_LOCAL: AtomicI32 = AtomicI32::new(0);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static TEST_SUSPEND_TIMING_NEEDED: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static CRITICAL_LOCKED: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static CRITICAL_SEQ: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
static WALL_AFTER_UNLOCK: AtomicU32 = AtomicU32::new(0);

#[cfg_attr(not(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST), allow(dead_code))]
#[derive(Clone, Copy)]
enum Target {
    TkData(*mut TkData),
    Timekeeper(*mut Timekeeper),
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
fn target_active(target: Target) -> bool {
    let active = ACTIVE.load(Ordering::Acquire);
    if active.is_null() {
        return false;
    }
    match target {
        Target::TkData(tkd) => active == tkd,
        Target::Timekeeper(tk) => {
            // SAFETY: The comparison does not dereference the pointers.
            tk.addr() == active.addr()
                || tk.addr() == unsafe { addr_of_mut!((*active).timekeeper) }.addr()
                || tk.addr() == unsafe { addr_of_mut!((*active).shadow_timekeeper) }.addr()
        }
    }
}

#[cfg(not(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST))]
fn target_active(_target: Target) -> bool {
    false
}

#[inline]
fn record(_entry: Entry, _stage: u32, _target: Target) {
    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
    if target_active(_target) {
        let index = (_entry as usize - 1) * STAGE_COUNT + _stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }
}

#[inline]
fn fail_point(_entry: Entry, _stage: u32, _target: Target) -> bool {
    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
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
fn injected(_entry: Entry, _stage: u32, _target: Target) -> bool {
    record(_entry, _stage, _target);
    fail_point(_entry, _stage, _target)
}

#[inline]
fn rollback(_entry: Entry, _target: Target) {
    record(_entry, STAGE_ROLLBACK, _target);
    trace(_target, TRACE_ROLLBACK);
}

#[inline]
fn complete(_entry: Entry, _target: Target) {
    record(_entry, STAGE_COMPLETE, _target);
}

#[inline]
fn trace(_target: Target, _code: u32) {
    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
    if target_active(_target) {
        let index = TRACE_LEN.fetch_add(1, Ordering::Relaxed) as usize;
        if index < TRACE_LIMIT {
            TRACE_LOG[index].store(_code, Ordering::Relaxed);
        }
    }
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
fn observe_critical(target: Target, tkd: *mut TkData) {
    if !target_active(target) {
        return;
    }
    // SAFETY: A focused test registered this initialized synthetic state.
    if unsafe { bindings::timekeeping_write_test_lock_is_locked(tkd) } {
        CRITICAL_LOCKED.fetch_add(1, Ordering::Relaxed);
    }
    // SAFETY: A focused test registered this initialized synthetic state.
    if unsafe { bindings::timekeeping_write_test_seq_sequence(tkd) } & 1 != 0 {
        CRITICAL_SEQ.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(not(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST))]
fn observe_critical(_target: Target, _tkd: *mut TkData) {}

fn core_tk() -> *mut TkData {
    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
    {
        let active = ACTIVE.load(Ordering::Acquire);
        if !active.is_null() {
            return active;
        }
    }

    // SAFETY: The helper returns the initialized core timekeeper state.
    unsafe { bindings::rust_helper_timekeeping_write_core() }
}

fn lock_tk(tkd: *mut TkData) -> c_ulong {
    // SAFETY: The caller supplies live timekeeper state.
    let flags = unsafe { bindings::rust_helper_timekeeping_write_lock(tkd) };
    let target = Target::TkData(tkd);
    trace(target, TRACE_LOCK_ACQUIRE);
    flags
}

fn unlock_tk(tkd: *mut TkData, flags: c_ulong) {
    // SAFETY: The matching retained lock helper acquired the lock.
    unsafe { bindings::rust_helper_timekeeping_write_unlock(tkd, flags) };
    let target = Target::TkData(tkd);
    trace(target, TRACE_LOCK_RELEASE);
}

struct TkGuard {
    tkd: *mut TkData,
    flags: c_ulong,
}

impl TkGuard {
    fn acquire(tkd: *mut TkData) -> Self {
        Self {
            tkd,
            flags: lock_tk(tkd),
        }
    }
}

impl Drop for TkGuard {
    fn drop(&mut self) {
        unlock_tk(self.tkd, self.flags);
    }
}

fn set_normalized(ts: *mut Timespec, sec: i64, nsec: i64) {
    // SAFETY: The caller supplies writable timespec storage.
    unsafe { bindings::rust_helper_timekeeping_write_set_normalized_timespec(ts, sec, nsec) };
}

fn normalized(sec: i64, nsec: i64) -> Timespec {
    let mut ts = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    set_normalized(&mut ts, sec, nsec);
    ts
}

fn timespec_add(lhs: Timespec, rhs: Timespec) -> Timespec {
    normalized(
        lhs.tv_sec.wrapping_add(rhs.tv_sec),
        lhs.tv_nsec.wrapping_add(rhs.tv_nsec) as i64,
    )
}

fn timespec_sub(lhs: Timespec, rhs: Timespec) -> Timespec {
    normalized(
        lhs.tv_sec.wrapping_sub(rhs.tv_sec),
        lhs.tv_nsec.wrapping_sub(rhs.tv_nsec) as i64,
    )
}

fn timespec_compare(lhs: *const Timespec, rhs: *const Timespec) -> i32 {
    // SAFETY: Both pointers refer to live timespec values.
    let left = unsafe { *lhs };
    // SAFETY: Both pointers refer to live timespec values.
    let right = unsafe { *rhs };
    if left.tv_sec < right.tv_sec {
        -1
    } else if left.tv_sec > right.tv_sec {
        1
    } else {
        (left.tv_nsec - right.tv_nsec) as i32
    }
}

fn timespec_valid_settod(ts: *const Timespec) -> bool {
    // SAFETY: The caller supplies a live timespec pointer.
    let ts = unsafe { *ts };
    ts.tv_sec >= 0
        && (ts.tv_sec as u64) < TIME_SETTOD_SEC_MAX as u64
        && ts.tv_nsec >= 0
        && (ts.tv_nsec as u64) < NSEC_PER_SEC
}

fn timespec_valid_strict(ts: *const Timespec) -> bool {
    // SAFETY: The caller supplies a live timespec pointer.
    let ts = unsafe { *ts };
    ts.tv_sec >= 0
        && (ts.tv_sec as u64) < KTIME_SEC_MAX as u64
        && ts.tv_nsec >= 0
        && (ts.tv_nsec as u64) < NSEC_PER_SEC
}

fn timespec_to_ktime(ts: Timespec) -> i64 {
    // SAFETY: The helper performs the retained scalar conversion.
    unsafe { bindings::rust_helper_timekeeping_write_timespec_to_ktime(ts) }
}

fn ktime_to_timespec(kt: i64) -> Timespec {
    // SAFETY: The helper performs the retained scalar conversion.
    unsafe { bindings::rust_helper_timekeeping_write_ktime_to_timespec(kt) }
}

fn tk_xtime(tk: *const Timekeeper) -> Timespec {
    // SAFETY: The caller supplies live timekeeper state under the write lock.
    let sec = unsafe { read_volatile(addr_of!((*tk).xtime_sec)) };
    // SAFETY: The caller supplies live timekeeper state under the write lock.
    let shifted = unsafe { (*tk).tkr_mono.xtime_nsec };
    // SAFETY: The caller supplies live timekeeper state under the write lock.
    let shift = unsafe { (*tk).tkr_mono.shift };
    Timespec {
        tv_sec: sec as i64,
        tv_nsec: (shifted >> shift) as isize,
    }
}

fn normalize_xtime(tk: *mut Timekeeper) {
    // SAFETY: The caller holds the timekeeper write lock.
    unsafe {
        while (*tk).tkr_mono.xtime_nsec >= NSEC_PER_SEC.wrapping_shl((*tk).tkr_mono.shift) {
            (*tk).tkr_mono.xtime_nsec -= NSEC_PER_SEC.wrapping_shl((*tk).tkr_mono.shift);
            (*tk).xtime_sec = (*tk).xtime_sec.wrapping_add(1);
        }
        while (*tk).tkr_raw.xtime_nsec >= NSEC_PER_SEC.wrapping_shl((*tk).tkr_raw.shift) {
            (*tk).tkr_raw.xtime_nsec -= NSEC_PER_SEC.wrapping_shl((*tk).tkr_raw.shift);
            (*tk).raw_sec = (*tk).raw_sec.wrapping_add(1);
        }
    }
}

fn update_coarse(tk: *mut Timekeeper) {
    // SAFETY: The caller holds the timekeeper write lock.
    unsafe {
        (*tk).coarse_nsec = ((*tk).tkr_mono.xtime_nsec >> (*tk).tkr_mono.shift) as u32;
    }
}

fn target_tk(tk: *mut Timekeeper) -> Target {
    Target::Timekeeper(tk)
}

fn target_tkd(tkd: *mut TkData) -> Target {
    Target::TkData(tkd)
}

fn ntp_clear(tkd: *mut TkData, tk: *mut Timekeeper) {
    let target = target_tk(tk);
    trace(target, TRACE_NTP_CLEAR);
    observe_critical(target, tkd);
    if !target_active(target_tkd(tkd)) {
        // SAFETY: The caller holds the timekeeper lock and supplies live state.
        unsafe { bindings::rust_helper_timekeeping_write_ntp_clear(tk) };
    }
}

fn next_leap(tk: *mut Timekeeper) -> i64 {
    // SAFETY: The caller supplies live timekeeper state.
    unsafe { bindings::rust_helper_timekeeping_write_next_leap(tk) }
}

fn update_ns_to_cyc(shadow: *mut Timekeeper, live: *mut Timekeeper) {
    // SAFETY: Both pointers refer to live timekeeper layouts.
    unsafe { bindings::rust_helper_timekeeping_write_update_ns_to_cyc(shadow, live) };
}

fn update_vsyscall(tkd: *mut TkData, tk: *mut Timekeeper) {
    let target = target_tk(tk);
    trace(target, TRACE_VSYSCALL);
    observe_critical(target, tkd);
    if !target_active(target_tkd(tkd)) {
        // SAFETY: The caller holds the timekeeper lock.
        unsafe { bindings::rust_helper_timekeeping_write_update_vsyscall(tk) };
    }
}

fn update_pvclock(tkd: *mut TkData, tk: *mut Timekeeper, was_set: bool) {
    let target = target_tk(tk);
    trace(target, TRACE_PVCLOCK);
    observe_critical(target, tkd);
    if !target_active(target_tkd(tkd)) {
        // SAFETY: The caller holds the timekeeper lock.
        unsafe { bindings::rust_helper_timekeeping_write_update_pvclock(tk, was_set) };
    }
}

fn update_fast_mono(tkd: *mut TkData, tk: *mut Timekeeper) {
    let target = target_tk(tk);
    trace(target, TRACE_FAST_MONO);
    observe_critical(target, tkd);
    if !target_active(target_tkd(tkd)) {
        // SAFETY: The caller holds the timekeeper lock.
        unsafe { bindings::rust_helper_timekeeping_write_update_fast_mono(tk) };
    }
}

fn update_fast_raw(tkd: *mut TkData, tk: *mut Timekeeper) {
    let target = target_tk(tk);
    trace(target, TRACE_FAST_RAW);
    observe_critical(target, tkd);
    if !target_active(target_tkd(tkd)) {
        // SAFETY: The caller holds the timekeeper lock.
        unsafe { bindings::rust_helper_timekeeping_write_update_fast_raw(tk) };
    }
}

fn update_aux(tkd: *mut TkData, tk: *mut Timekeeper) {
    let target = target_tk(tk);
    trace(target, TRACE_AUX);
    observe_critical(target, tkd);
    if !target_active(target_tkd(tkd)) {
        // SAFETY: The caller holds the timekeeper lock.
        unsafe { bindings::rust_helper_timekeeping_write_update_aux(tk) };
    }
}

fn is_aux(tk: *const Timekeeper) -> bool {
    // SAFETY: The helper reads only the retained timekeeper id.
    unsafe { bindings::rust_helper_timekeeping_write_is_aux(tk) }
}

fn clock_was_set(tkd: *mut TkData, wall_and_boot: bool) {
    let target = target_tkd(tkd);
    trace(target, TRACE_CLOCK_WAS_SET);
    if target_active(target) {
        #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
        {
            // SAFETY: The focused test registered initialized synthetic state.
            if !unsafe { bindings::timekeeping_write_test_lock_is_locked(tkd) } {
                WALL_AFTER_UNLOCK.fetch_add(1, Ordering::Relaxed);
            }
        }
        return;
    }
    if wall_and_boot {
        // SAFETY: The caller invokes the retained notification after unlock.
        unsafe { bindings::rust_helper_timekeeping_write_clock_was_set_wall_boot() };
    } else {
        // SAFETY: The caller invokes the retained notification after unlock.
        unsafe { bindings::rust_helper_timekeeping_write_clock_was_set_wall() };
    }
}

fn audit_offset(tkd: *mut TkData, delta: *const Timespec) {
    let target = target_tkd(tkd);
    trace(target, TRACE_AUDIT);
    if !target_active(target) {
        // SAFETY: The caller supplies a valid delta after publication.
        unsafe { bindings::rust_helper_timekeeping_write_audit_offset(delta) };
    }
}

fn add_device_randomness(tkd: *mut TkData, ts: *const Timespec) {
    let target = target_tkd(tkd);
    trace(target, TRACE_RANDOMNESS);
    if !target_active(target) {
        // SAFETY: The caller supplies the original input timespec.
        unsafe { bindings::rust_helper_timekeeping_write_device_randomness(ts) };
    }
}

fn account_sleep_time(target: Target, delta: *const Timespec) {
    trace(target, TRACE_SLEEP_ACCOUNT);
    if !target_active(target) {
        // SAFETY: The caller supplies a validated sleep interval.
        unsafe { bindings::rust_helper_timekeeping_write_account_sleep_time(delta) };
    }
}

fn warn_invalid_sleep(target: Target, invalid: bool) {
    if !invalid {
        return;
    }
    trace(target, TRACE_INVALID_SLEEP);
    if !target_active(target) {
        // SAFETY: The diagnostic matches the original invalid-delta branch.
        unsafe { bindings::rust_helper_timekeeping_write_warn_invalid_sleep(true) };
    }
}

fn warn_offs_real(target: Target, mismatch: bool) {
    if !mismatch {
        return;
    }
    trace(target, TRACE_WARN_OFFS);
    if !target_active(target) {
        // SAFETY: The diagnostic matches the original consistency check.
        unsafe { bindings::rust_helper_timekeeping_write_warn_offs_real(true) };
    }
}

fn set_suspend_timing_needed(tkd: *mut TkData, needed: bool) {
    let target = target_tkd(tkd);
    if target_active(target) {
        #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
        TEST_SUSPEND_TIMING_NEEDED.store(needed, Ordering::Release);
    } else {
        // SAFETY: The caller supplies the retained suspend timing state.
        unsafe { bindings::rust_helper_timekeeping_write_set_suspend_timing_needed(needed) };
    }
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
fn suspend_timing_needed(tkd: *mut TkData) -> bool {
    let target = target_tkd(tkd);
    if target_active(target) {
        return TEST_SUSPEND_TIMING_NEEDED.load(Ordering::Acquire);
    }
    false
}

fn tz_minuteswest(tkd: *mut TkData) -> i32 {
    let target = target_tkd(tkd);
    if target_active(target) {
        #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
        return TEST_TZ_MINUTESWEST.load(Ordering::Acquire);
    }
    // SAFETY: The helper reads the retained timezone layout.
    unsafe { bindings::rust_helper_timekeeping_write_tz_minuteswest() }
}

fn set_persistent_clock_local(tkd: *mut TkData, local: bool) {
    let target = target_tkd(tkd);
    if target_active(target) {
        #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
        TEST_PERSISTENT_LOCAL.store(i32::from(local), Ordering::Release);
    } else {
        // SAFETY: The helper updates the retained timezone flag.
        unsafe {
            bindings::rust_helper_timekeeping_write_set_persistent_clock_local(local);
        }
    }
}

/// Updates one locked shadow timekeeper and publishes the selected fields.
///
/// # Safety
///
/// `tkd` must be initialized and the caller must hold `tkd->lock`.
unsafe fn update_shadow_impl(
    tkd: *mut TkData,
    action: c_uint,
    checkpoint: Option<(Entry, Target)>,
) -> bool {
    // SAFETY: The caller must hold the raw timekeeper lock.
    unsafe { bindings::rust_helper_timekeeping_write_lock_assert(tkd) };
    // SAFETY: The caller supplies initialized timekeeper state.
    let tk = unsafe { addr_of_mut!((*tkd).shadow_timekeeper) };
    let target = target_tk(tk);

    trace(target, TRACE_SEQ_BEGIN);
    // SAFETY: The caller holds the raw timekeeper lock.
    unsafe { bindings::rust_helper_timekeeping_write_seq_begin(tkd) };
    observe_critical(target, tkd);

    if action & TK_CLEAR_NTP != 0 {
        // SAFETY: The caller holds timekeeper write serialization.
        unsafe { (*tk).ntp_error = 0 };
        ntp_clear(tkd, tk);
    }

    let leap = next_leap(tk);
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe {
        if leap != KTIME_MAX {
            (*tk).next_leap_ktime = leap.wrapping_sub((*tk).offs_real);
        } else {
            (*tk).next_leap_ktime = leap;
        }
    }

    // SAFETY: The caller holds timekeeper write serialization.
    let seconds = unsafe {
        (*tk)
            .xtime_sec
            .wrapping_add((*tk).wall_to_monotonic.tv_sec as u64)
    };
    // SAFETY: The caller holds timekeeper write serialization.
    let mut nsec = unsafe { (*tk).wall_to_monotonic.tv_nsec } as u32;
    let base = seconds
        .wrapping_mul(NSEC_PER_SEC)
        .wrapping_add(u64::from(nsec)) as i64;
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe {
        (*tk).tkr_mono.base = base;
        nsec = nsec.wrapping_add(((*tk).tkr_mono.xtime_nsec >> (*tk).tkr_mono.shift) as u32);
        let mut seconds_ktime = seconds;
        if nsec >= NSEC_PER_SEC as u32 {
            seconds_ktime = seconds_ktime.wrapping_add(1);
        }
        (*tk).ktime_sec = seconds_ktime as c_ulong;
        (*tk).tkr_raw.base = (*tk).raw_sec.wrapping_mul(NSEC_PER_SEC) as i64;
        (*tk).tkr_mono.base_real = base.wrapping_add((*tk).offs_real) as u64;
    }

    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
    if let Some((entry, checkpoint_target)) = checkpoint {
        if injected(entry, STAGE_COMMIT, checkpoint_target) {
            // SAFETY: The caller holds the raw timekeeper lock.
            unsafe {
                copy_timekeeper(
                    addr_of_mut!((*tkd).shadow_timekeeper),
                    addr_of!((*tkd).timekeeper),
                );
            }
            trace(target, TRACE_ROLLBACK);
            trace(target, TRACE_SEQ_END);
            // SAFETY: The write section opened above is still active.
            unsafe { bindings::rust_helper_timekeeping_write_seq_end(tkd) };
            return false;
        }
    }
    let _ = checkpoint;

    // SAFETY: The caller holds timekeeper write serialization.
    let id = unsafe { (*tk).id as c_uint };
    if id == bindings::timekeeper_ids_TIMEKEEPER_CORE as c_uint {
        // SAFETY: The live timekeeper is the corresponding core layout.
        let live = unsafe { addr_of_mut!((*tkd).timekeeper) };
        update_ns_to_cyc(tk, live);
        update_vsyscall(tkd, tk);
        update_pvclock(tkd, tk, action & TK_CLOCK_WAS_SET != 0);
        update_fast_mono(tkd, tk);
        update_fast_raw(tkd, tk);
    } else if is_aux(tk) {
        update_aux(tkd, tk);
    }

    if action & TK_CLOCK_WAS_SET != 0 {
        // SAFETY: The caller holds timekeeper write serialization.
        unsafe {
            (*tk).clock_was_set_seq = (*tk).clock_was_set_seq.wrapping_add(1);
        }
    }

    trace(target, TRACE_PUBLISH_XTIME);
    observe_critical(target, tkd);
    // SAFETY: The caller holds the raw timekeeper lock and publish sequence.
    let xtime_sec = unsafe { (*tk).xtime_sec };
    // SAFETY: The live field is intentionally published before the full copy.
    unsafe { write_volatile(addr_of_mut!((*tkd).timekeeper.xtime_sec), xtime_sec) };
    trace(target, TRACE_COPY_TIMEKEEPER);
    observe_critical(target, tkd);
    // SAFETY: The source and destination are distinct reviewed layouts.
    unsafe { copy_timekeeper(addr_of_mut!((*tkd).timekeeper), tk) };
    trace(target, TRACE_SEQ_END);
    // SAFETY: The write section opened above is still active.
    unsafe { bindings::rust_helper_timekeeping_write_seq_end(tkd) };
    true
}

/// Replaces one timekeeper's realtime fields and refreshes its coarse value.
///
/// # Safety
///
/// `tk` and `ts` must be live and protected from concurrent writers.
unsafe fn set_xtime_impl(tk: *mut Timekeeper, ts: *const Timespec) {
    trace(target_tk(tk), TRACE_SET_XTIME);
    // SAFETY: The caller supplies live timekeeper and timespec storage.
    unsafe {
        (*tk).xtime_sec = (*ts).tv_sec as u64;
        (*tk).tkr_mono.xtime_nsec = ((*ts).tv_nsec as u64).wrapping_shl((*tk).tkr_mono.shift);
    }
    update_coarse(tk);
}

/// Adds one normalized timespec to one timekeeper and refreshes its fields.
///
/// # Safety
///
/// `tk` and `ts` must be live and protected from concurrent writers.
unsafe fn xtime_add_impl(tk: *mut Timekeeper, ts: *const Timespec) {
    trace(target_tk(tk), TRACE_SET_XTIME);
    // SAFETY: The caller supplies live timekeeper and timespec storage.
    unsafe {
        (*tk).xtime_sec = (*tk).xtime_sec.wrapping_add((*ts).tv_sec as u64);
        (*tk).tkr_mono.xtime_nsec = (*tk)
            .tkr_mono
            .xtime_nsec
            .wrapping_add(((*ts).tv_nsec as u64).wrapping_shl((*tk).tkr_mono.shift));
    }
    normalize_xtime(tk);
    update_coarse(tk);
}

/// Updates one wall-to-monotonic value and its derived real and TAI offsets.
///
/// # Safety
///
/// `tk` must be live and protected from concurrent writers.
unsafe fn set_wall_to_mono_impl(tk: *mut Timekeeper, wtm: Timespec) {
    trace(target_tk(tk), TRACE_WALL_TO_MONO);
    // SAFETY: The caller supplies live timekeeper state.
    let old = unsafe { (*tk).wall_to_monotonic };
    let tmp = normalized(old.tv_sec.wrapping_neg(), old.tv_nsec.wrapping_neg() as i64);
    // SAFETY: The caller supplies live timekeeper state.
    let mismatch = unsafe { (*tk).offs_real != timespec_to_ktime(tmp) };
    warn_offs_real(Target::Timekeeper(tk), mismatch);
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { (*tk).wall_to_monotonic = wtm };
    let tmp = normalized(wtm.tv_sec.wrapping_neg(), wtm.tv_nsec.wrapping_neg() as i64);
    let offs_real = timespec_to_ktime(tmp);
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { write_volatile(addr_of_mut!((*tk).offs_real), offs_real) };
    // SAFETY: The caller supplies live timekeeper state.
    let tai = i64::from(unsafe { (*tk).tai_offset });
    let offs_tai = offs_real.wrapping_add(timespec_to_ktime(Timespec {
        tv_sec: tai,
        tv_nsec: 0,
    }));
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe {
        write_volatile(addr_of_mut!((*tk).__bindgen_anon_1.offs_tai), offs_tai);
    }
}

/// Adds one delta to a timekeeper's boot offset and timespec projection.
///
/// # Safety
///
/// `tk` must be live and protected from concurrent writers.
unsafe fn update_sleep_time_impl(tk: *mut Timekeeper, delta: i64) {
    // SAFETY: The caller holds timekeeper write serialization.
    let offs_boot = unsafe { (*tk).offs_boot.wrapping_add(delta) };
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { write_volatile(addr_of_mut!((*tk).offs_boot), offs_boot) };
    let ts = ktime_to_timespec(offs_boot);
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { (*tk).__bindgen_anon_2.monotonic_to_boot = ts };
}

/// Updates one timekeeper's TAI value and derived TAI offset.
///
/// # Safety
///
/// `tk` must be live and protected from concurrent writers.
unsafe fn set_tai_impl(tk: *mut Timekeeper, tai_offset: i32) {
    // SAFETY: The caller supplies live timekeeper state.
    unsafe { (*tk).tai_offset = tai_offset };
    // SAFETY: The caller supplies live timekeeper state.
    let offs_real = unsafe { (*tk).offs_real };
    let offs_tai = offs_real.wrapping_add(timespec_to_ktime(Timespec {
        tv_sec: i64::from(tai_offset),
        tv_nsec: 0,
    }));
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe {
        write_volatile(addr_of_mut!((*tk).__bindgen_anon_1.offs_tai), offs_tai);
    }
}

/// Advances one clocksource-backed timekeeper to the current cycles value.
///
/// # Safety
///
/// `tk` must be live, initialized, clocksource-backed, and write-serialized.
unsafe fn forward_now_impl(tk: *mut Timekeeper) {
    trace(target_tk(tk), TRACE_FORWARD);
    // SAFETY: The caller supplies live timekeeper state under the write lock.
    let cycle_now = unsafe { bindings::rust_helper_timekeeping_write_clock_read(tk) };
    // SAFETY: The caller supplies live timekeeper state under the write lock.
    let mut delta = unsafe { bindings::rust_helper_timekeeping_write_clock_delta(cycle_now, tk) };
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe {
        (*tk).tkr_mono.cycle_last = cycle_now;
        (*tk).tkr_raw.cycle_last = cycle_now;
    }

    while delta > 0 {
        // SAFETY: The caller supplies live clocksource-backed timekeeper state.
        let max = unsafe { (*(*tk).tkr_mono.clock).max_cycles };
        let incr = if delta < max { delta } else { max };
        // SAFETY: The caller holds timekeeper write serialization.
        unsafe {
            (*tk).tkr_mono.xtime_nsec = (*tk)
                .tkr_mono
                .xtime_nsec
                .wrapping_add(incr.wrapping_mul(u64::from((*tk).tkr_mono.mult)));
            (*tk).tkr_raw.xtime_nsec = (*tk)
                .tkr_raw
                .xtime_nsec
                .wrapping_add(incr.wrapping_mul(u64::from((*tk).tkr_raw.mult)));
        }
        normalize_xtime(tk);
        delta -= incr;
    }
    update_coarse(tk);
}

/// Copies one reviewed timekeeper layout into another.
///
/// # Safety
///
/// `dst` and `src` must be nonoverlapping, live, reviewed layouts.
unsafe fn copy_timekeeper(dst: *mut Timekeeper, src: *const Timekeeper) {
    // SAFETY: The retained helper copies only one reviewed layout.
    unsafe { bindings::rust_helper_timekeeping_write_copy_timekeeper(dst, src) };
}

/// Copies one live timekeeper into the matching shadow.
///
/// # Safety
///
/// `tkd` must be initialized and the caller must hold `tkd->lock`.
unsafe fn restore_shadow_impl(tkd: *mut TkData) {
    // SAFETY: The caller holds the raw timekeeper lock.
    unsafe { bindings::rust_helper_timekeeping_write_lock_assert(tkd) };
    // SAFETY: The live and shadow timekeepers are distinct fields.
    unsafe {
        copy_timekeeper(
            addr_of_mut!((*tkd).shadow_timekeeper),
            addr_of!((*tkd).timekeeper),
        );
    }
}

/// Adds or subtracts one offset from a locked shadow timekeeper.
///
/// # Safety
///
/// `tkd` must be initialized, `ts` must be live, and the caller must hold
/// `tkd->lock`.
unsafe fn inject_offset_impl(
    tkd: *mut TkData,
    ts: *const Timespec,
    checkpoint: Option<(Entry, Target)>,
) -> c_int {
    // SAFETY: The caller supplies a live delta value.
    let ts_value = unsafe { *ts };
    if ts_value.tv_nsec < 0 || (ts_value.tv_nsec as u64) >= NSEC_PER_SEC {
        return EINVAL;
    }

    // SAFETY: The caller holds the raw timekeeper lock.
    let tk = unsafe { addr_of_mut!((*tkd).shadow_timekeeper) };
    let target = target_tk(tk);
    // SAFETY: The caller holds the raw timekeeper lock.
    unsafe { forward_now_impl(tk) };

    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
    if let Some((entry, checkpoint_target)) = checkpoint {
        if injected(entry, STAGE_COMMIT, checkpoint_target) {
            // SAFETY: The caller holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            rollback(entry, checkpoint_target);
            return EINVAL;
        }
    }

    // SAFETY: The caller supplies live timekeeper state.
    let id = unsafe { (*tk).id as c_uint };
    let is_core =
        !cfg!(CONFIG_POSIX_AUX_CLOCKS) || id == bindings::timekeeper_ids_TIMEKEEPER_CORE as c_uint;

    if is_core {
        let current = tk_xtime(tk);
        let proposed = timespec_add(current, ts_value);
        // SAFETY: The caller holds timekeeper write serialization.
        let invalid = unsafe {
            timespec_compare(&(*tk).wall_to_monotonic, ts) > 0 || !timespec_valid_settod(&proposed)
        };
        if invalid {
            // SAFETY: The caller holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
            if let Some((entry, checkpoint_target)) = checkpoint {
                rollback(entry, checkpoint_target);
            }
            return EINVAL;
        }
        // SAFETY: The caller holds timekeeper write serialization.
        unsafe { xtime_add_impl(tk, ts) };
        // SAFETY: The caller holds timekeeper write serialization.
        let wtm = unsafe { timespec_sub((*tk).wall_to_monotonic, ts_value) };
        // SAFETY: The caller holds timekeeper write serialization.
        unsafe { set_wall_to_mono_impl(tk, wtm) };
    } else {
        // SAFETY: The caller holds timekeeper write serialization.
        let tkr = unsafe { addr_of_mut!((*tk).tkr_mono) };
        // SAFETY: The retained clocksource helper accepts the live read base.
        let nsecs = unsafe { bindings::rust_helper_timekeeping_write_get_ns(tkr) };
        // SAFETY: The caller holds timekeeper write serialization.
        let now = unsafe { (*tkr).base.wrapping_add(nsecs as i64) };
        // SAFETY: The caller holds timekeeper write serialization.
        let offs_aux = unsafe { (*tk).__bindgen_anon_1.offs_aux };
        let aux_offs = offs_aux.wrapping_add(timespec_to_ktime(ts_value));
        if now.wrapping_add(aux_offs) < 0 {
            // SAFETY: The caller holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
            if let Some((entry, checkpoint_target)) = checkpoint {
                rollback(entry, checkpoint_target);
            }
            return EINVAL;
        }
        // SAFETY: The caller holds timekeeper write serialization.
        unsafe {
            (*tk).__bindgen_anon_1.offs_aux = aux_offs;
            (*tk).__bindgen_anon_2.monotonic_to_aux = ktime_to_timespec(aux_offs);
        }
    }

    // SAFETY: The caller holds the raw timekeeper lock.
    if unsafe { !update_shadow_impl(tkd, TK_UPDATE_ALL, None) } {
        // SAFETY: The caller holds the raw timekeeper lock.
        unsafe { restore_shadow_impl(tkd) };
        #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
        if let Some((entry, checkpoint_target)) = checkpoint {
            rollback(entry, checkpoint_target);
        }
        return EINVAL;
    }
    let _ = (checkpoint, target);
    0
}

/// Serializes one core or auxiliary offset injection.
///
/// # Safety
///
/// `tkd` must be initialized and `ts` must be live.
unsafe fn inject_offset_with_lock(
    tkd: *mut TkData,
    ts: *const Timespec,
    checkpoint: Option<(Entry, Target)>,
) -> c_int {
    let guard = TkGuard::acquire(tkd);
    // SAFETY: The guard holds the raw timekeeper lock.
    let ret = unsafe { inject_offset_impl(tkd, ts, checkpoint) };
    drop(guard);
    if ret == 0 {
        clock_was_set(tkd, false);
    }
    ret
}

/// Sets the wall clock of the initialized core timekeeper.
///
/// # Safety
///
/// `ts` must point to a live timespec value.
unsafe fn settimeofday_impl(ts: *const Timespec) -> c_int {
    if !timespec_valid_settod(ts) {
        return EINVAL;
    }

    let tkd = core_tk();
    let target = target_tkd(tkd);
    let delta;

    {
        let guard = TkGuard::acquire(tkd);
        // SAFETY: The guard holds the raw timekeeper lock.
        let tk = unsafe { addr_of_mut!((*tkd).shadow_timekeeper) };
        // SAFETY: The guard holds the raw timekeeper lock.
        unsafe { forward_now_impl(tk) };

        if injected(Entry::Settimeofday, STAGE_COMMIT, target) {
            // SAFETY: The guard holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            rollback(Entry::Settimeofday, target);
            drop(guard);
            return EINVAL;
        }

        let xt = tk_xtime(tk);
        // SAFETY: The caller supplies a valid target timespec.
        let requested = unsafe { *ts };
        delta = timespec_sub(requested, xt);
        trace(target, TRACE_VALIDATE);
        // SAFETY: The guard holds timekeeper write serialization.
        let invalid = unsafe { timespec_compare(&(*tk).wall_to_monotonic, &delta) > 0 };
        if invalid {
            // SAFETY: The guard holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            rollback(Entry::Settimeofday, target);
            drop(guard);
            return EINVAL;
        }

        // SAFETY: The guard holds timekeeper write serialization.
        let wtm = unsafe { timespec_sub((*tk).wall_to_monotonic, delta) };
        // SAFETY: The guard holds the raw timekeeper lock.
        unsafe { set_wall_to_mono_impl(tk, wtm) };
        // SAFETY: The caller supplies a valid target timespec.
        unsafe { set_xtime_impl(tk, ts) };
        // SAFETY: The guard holds the raw timekeeper lock.
        if unsafe { !update_shadow_impl(tkd, TK_UPDATE_ALL, None) } {
            // SAFETY: The guard holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            rollback(Entry::Settimeofday, target);
            drop(guard);
            return EINVAL;
        }
    }

    clock_was_set(tkd, false);
    audit_offset(tkd, &delta);
    add_device_randomness(tkd, ts);
    0
}

/// Adds one validated suspend interval to a locked shadow timekeeper.
///
/// # Safety
///
/// `tk` and `delta` must be live and protected from concurrent writers.
unsafe fn inject_sleeptime_impl(tk: *mut Timekeeper, delta: *const Timespec) {
    let target = target_tk(tk);
    // SAFETY: The caller supplies a live sleep interval.
    let delta_value = unsafe { *delta };
    let invalid = !timespec_valid_strict(delta);
    if invalid {
        warn_invalid_sleep(target, true);
        return;
    }

    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { xtime_add_impl(tk, delta) };
    // SAFETY: The caller holds timekeeper write serialization.
    let wtm = unsafe { timespec_sub((*tk).wall_to_monotonic, delta_value) };
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { set_wall_to_mono_impl(tk, wtm) };
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { update_sleep_time_impl(tk, timespec_to_ktime(delta_value)) };
    account_sleep_time(target, delta);
}

fn snapshot_timekeeper(tk: *mut Timekeeper) -> Timekeeper {
    // SAFETY: The caller holds timekeeper write serialization.
    unsafe { *tk }
}

fn snapshot_timekeeper_opt(tk: *mut Timekeeper) -> Option<Timekeeper> {
    let target = target_tk(tk);
    if target_active(target) {
        Some(snapshot_timekeeper(tk))
    } else {
        None
    }
}

fn restore_timekeeper(tk: *mut Timekeeper, snapshot: Option<Timekeeper>) {
    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
    if let Some(snapshot) = snapshot {
        // SAFETY: The caller holds timekeeper write serialization.
        unsafe { *tk = snapshot };
    }
    let _ = (tk, snapshot);
}

/// Sets the wall clock and preserves monotonic time.
///
/// # Safety
///
/// `ts` must point to a live timespec value.
#[export]
unsafe extern "C" fn do_settimeofday64(ts: *const Timespec) -> c_int {
    let tkd = core_tk();
    let target = target_tkd(tkd);
    if injected(Entry::Settimeofday, STAGE_ENTRY, target)
        || injected(Entry::Settimeofday, STAGE_PROGRESS, target)
    {
        rollback(Entry::Settimeofday, target);
        return EINVAL;
    }
    // SAFETY: The caller supplies a live timespec pointer.
    let ret = unsafe { settimeofday_impl(ts) };
    if ret == 0 {
        complete(Entry::Settimeofday, target);
    }
    ret
}

/// Adds or subtracts an offset from one timekeeper under its lock.
///
/// # Safety
///
/// The caller must hold `tkd->lock`, and `ts` must be live.
#[export]
unsafe extern "C" fn __timekeeping_inject_offset(tkd: *mut TkData, ts: *const Timespec) -> c_int {
    let target = target_tkd(tkd);
    if injected(Entry::InjectOffsetInternal, STAGE_ENTRY, target)
        || injected(Entry::InjectOffsetInternal, STAGE_PROGRESS, target)
    {
        rollback(Entry::InjectOffsetInternal, target);
        return EINVAL;
    }
    // SAFETY: The caller supplies a locked timekeeper and live delta.
    let ret = unsafe { inject_offset_impl(tkd, ts, Some((Entry::InjectOffsetInternal, target))) };
    if ret == 0 {
        complete(Entry::InjectOffsetInternal, target);
    }
    ret
}

/// Serializes one core target offset injection and signals timers afterward.
///
/// # Safety
///
/// `ts` must point to a live timespec value.
#[export]
unsafe extern "C" fn timekeeping_inject_offset(ts: *const Timespec) -> c_int {
    let tkd = core_tk();
    let target = target_tkd(tkd);
    if injected(Entry::InjectOffset, STAGE_ENTRY, target)
        || injected(Entry::InjectOffset, STAGE_PROGRESS, target)
    {
        rollback(Entry::InjectOffset, target);
        return EINVAL;
    }
    // SAFETY: The wrapper serializes the core target and provides live input.
    let ret = unsafe { inject_offset_with_lock(tkd, ts, Some((Entry::InjectOffset, target))) };
    if ret == 0 {
        complete(Entry::InjectOffset, target);
    }
    ret
}

/// Applies the legacy CMOS timezone offset adjustment.
///
/// # Safety
///
/// The core timekeeper must be initialized.
#[export]
unsafe extern "C" fn timekeeping_warp_clock() {
    let tkd = core_tk();
    let target = target_tkd(tkd);
    if injected(Entry::WarpClock, STAGE_ENTRY, target)
        || injected(Entry::WarpClock, STAGE_PROGRESS, target)
        || injected(Entry::WarpClock, STAGE_COMMIT, target)
    {
        rollback(Entry::WarpClock, target);
        return;
    }

    let minutes = tz_minuteswest(tkd);
    if minutes != 0 {
        let adjust = Timespec {
            tv_sec: i64::from(minutes).wrapping_mul(60),
            tv_nsec: 0,
        };
        set_persistent_clock_local(tkd, true);
        // SAFETY: The adjusted timezone value has no overflow.
        let _ = unsafe { inject_offset_with_lock(tkd, &adjust, None) };
    }
    complete(Entry::WarpClock, target);
}

/// Sets the UTC-to-TAI offset on one timekeeper.
///
/// # Safety
///
/// `tk` must point to a live timekeeper protected from concurrent writers.
#[export]
unsafe extern "C" fn __timekeeping_set_tai_offset(tk: *mut Timekeeper, tai_offset: i32) {
    let target = target_tk(tk);
    if injected(Entry::SetTaiOffset, STAGE_ENTRY, target)
        || injected(Entry::SetTaiOffset, STAGE_PROGRESS, target)
    {
        rollback(Entry::SetTaiOffset, target);
        return;
    }
    let before = snapshot_timekeeper_opt(tk);
    // SAFETY: The caller supplies timekeeper write serialization.
    unsafe { set_tai_impl(tk, tai_offset) };
    if injected(Entry::SetTaiOffset, STAGE_COMMIT, target) {
        restore_timekeeper(tk, before);
        rollback(Entry::SetTaiOffset, target);
        return;
    }
    complete(Entry::SetTaiOffset, target);
}

/// Replaces the realtime seconds and shifted nanoseconds of one timekeeper.
///
/// # Safety
///
/// `tk` and `ts` must be live and protected from concurrent writers.
#[export]
unsafe extern "C" fn tk_set_xtime(tk: *mut Timekeeper, ts: *const Timespec) {
    let target = target_tk(tk);
    if injected(Entry::SetXtime, STAGE_ENTRY, target)
        || injected(Entry::SetXtime, STAGE_PROGRESS, target)
    {
        rollback(Entry::SetXtime, target);
        return;
    }
    let before = snapshot_timekeeper_opt(tk);
    // SAFETY: The caller supplies live timekeeper and timespec storage.
    unsafe { set_xtime_impl(tk, ts) };
    if injected(Entry::SetXtime, STAGE_COMMIT, target) {
        restore_timekeeper(tk, before);
        rollback(Entry::SetXtime, target);
        return;
    }
    complete(Entry::SetXtime, target);
}

/// Adds one normalized timespec to the realtime fields of a timekeeper.
///
/// # Safety
///
/// `tk` and `ts` must be live and protected from concurrent writers.
#[export]
unsafe extern "C" fn tk_xtime_add(tk: *mut Timekeeper, ts: *const Timespec) {
    let target = target_tk(tk);
    if injected(Entry::XtimeAdd, STAGE_ENTRY, target)
        || injected(Entry::XtimeAdd, STAGE_PROGRESS, target)
    {
        rollback(Entry::XtimeAdd, target);
        return;
    }
    let before = snapshot_timekeeper_opt(tk);
    // SAFETY: The caller supplies live timekeeper and timespec storage.
    unsafe { xtime_add_impl(tk, ts) };
    if injected(Entry::XtimeAdd, STAGE_COMMIT, target) {
        restore_timekeeper(tk, before);
        rollback(Entry::XtimeAdd, target);
        return;
    }
    complete(Entry::XtimeAdd, target);
}

/// Updates monotonic, realtime, and TAI offsets from one wall offset.
///
/// # Safety
///
/// `tk` must be live and protected from concurrent writers.
#[export]
unsafe extern "C" fn tk_set_wall_to_mono(tk: *mut Timekeeper, wtm: Timespec) {
    let target = target_tk(tk);
    if injected(Entry::SetWallToMono, STAGE_ENTRY, target)
        || injected(Entry::SetWallToMono, STAGE_PROGRESS, target)
    {
        rollback(Entry::SetWallToMono, target);
        return;
    }
    let before = snapshot_timekeeper_opt(tk);
    // SAFETY: The caller supplies timekeeper write serialization.
    unsafe { set_wall_to_mono_impl(tk, wtm) };
    if injected(Entry::SetWallToMono, STAGE_COMMIT, target) {
        restore_timekeeper(tk, before);
        rollback(Entry::SetWallToMono, target);
        return;
    }
    complete(Entry::SetWallToMono, target);
}

/// Adds one delta to the boot-time offset and its timespec projection.
///
/// # Safety
///
/// `tk` must be live and protected from concurrent writers.
#[export]
unsafe extern "C" fn tk_update_sleep_time(tk: *mut Timekeeper, delta: i64) {
    let target = target_tk(tk);
    if injected(Entry::UpdateSleepTime, STAGE_ENTRY, target)
        || injected(Entry::UpdateSleepTime, STAGE_PROGRESS, target)
    {
        rollback(Entry::UpdateSleepTime, target);
        return;
    }
    let before = snapshot_timekeeper_opt(tk);
    // SAFETY: The caller supplies timekeeper write serialization.
    unsafe { update_sleep_time_impl(tk, delta) };
    if injected(Entry::UpdateSleepTime, STAGE_COMMIT, target) {
        restore_timekeeper(tk, before);
        rollback(Entry::UpdateSleepTime, target);
        return;
    }
    complete(Entry::UpdateSleepTime, target);
}

/// Advances a timekeeper to the current clocksource value.
///
/// # Safety
///
/// `tk` must be live and protected from concurrent writers.
#[export]
unsafe extern "C" fn timekeeping_forward_now(tk: *mut Timekeeper) {
    let target = target_tk(tk);
    if injected(Entry::ForwardNow, STAGE_ENTRY, target)
        || injected(Entry::ForwardNow, STAGE_PROGRESS, target)
    {
        rollback(Entry::ForwardNow, target);
        return;
    }
    let before = snapshot_timekeeper_opt(tk);
    // SAFETY: The caller supplies timekeeper write serialization.
    unsafe { forward_now_impl(tk) };
    if injected(Entry::ForwardNow, STAGE_COMMIT, target) {
        restore_timekeeper(tk, before);
        rollback(Entry::ForwardNow, target);
        return;
    }
    complete(Entry::ForwardNow, target);
}

/// Restores the shadow timekeeper from the published live state.
///
/// # Safety
///
/// The caller must hold `tkd->lock`.
#[export]
unsafe extern "C" fn timekeeping_restore_shadow(tkd: *mut TkData) {
    let target = target_tkd(tkd);
    if injected(Entry::RestoreShadow, STAGE_ENTRY, target)
        || injected(Entry::RestoreShadow, STAGE_PROGRESS, target)
    {
        rollback(Entry::RestoreShadow, target);
        return;
    }
    // SAFETY: The caller holds the raw timekeeper lock.
    let before = unsafe {
        if target_active(target) {
            Some((*tkd).shadow_timekeeper)
        } else {
            None
        }
    };
    // SAFETY: The caller holds the raw timekeeper lock.
    unsafe { restore_shadow_impl(tkd) };
    if injected(Entry::RestoreShadow, STAGE_COMMIT, target) {
        // SAFETY: The caller holds the raw timekeeper lock.
        let shadow = unsafe { addr_of_mut!((*tkd).shadow_timekeeper) };
        restore_timekeeper(shadow, before);
        rollback(Entry::RestoreShadow, target);
        return;
    }
    complete(Entry::RestoreShadow, target);
}

/// Publishes one shadow timekeeper under the raw lock and write sequence.
///
/// # Safety
///
/// The caller must hold `tkd->lock`.
#[export]
unsafe extern "C" fn timekeeping_update_from_shadow(tkd: *mut TkData, action: c_uint) {
    let target = target_tkd(tkd);
    if injected(Entry::UpdateFromShadow, STAGE_ENTRY, target)
        || injected(Entry::UpdateFromShadow, STAGE_PROGRESS, target)
    {
        rollback(Entry::UpdateFromShadow, target);
        return;
    }
    // SAFETY: The caller supplies locked timekeeper state.
    if unsafe { update_shadow_impl(tkd, action, Some((Entry::UpdateFromShadow, target))) } {
        complete(Entry::UpdateFromShadow, target);
    } else {
        rollback(Entry::UpdateFromShadow, target);
    }
}

/// Adds one validated suspend interval to a shadow timekeeper.
///
/// # Safety
///
/// `tk` and `delta` must be live and protected by the timekeeper lock.
#[export]
unsafe extern "C" fn __timekeeping_inject_sleeptime(tk: *mut Timekeeper, delta: *const Timespec) {
    let target = target_tk(tk);
    if injected(Entry::InjectSleeptimeInternal, STAGE_ENTRY, target)
        || injected(Entry::InjectSleeptimeInternal, STAGE_PROGRESS, target)
    {
        rollback(Entry::InjectSleeptimeInternal, target);
        return;
    }
    let before = snapshot_timekeeper_opt(tk);
    // SAFETY: The caller supplies locked shadow state and live delta.
    unsafe { inject_sleeptime_impl(tk, delta) };
    if injected(Entry::InjectSleeptimeInternal, STAGE_COMMIT, target) {
        restore_timekeeper(tk, before);
        rollback(Entry::InjectSleeptimeInternal, target);
        return;
    }
    complete(Entry::InjectSleeptimeInternal, target);
}

/// Serializes one RTC suspend interval and publishes boot and wall updates.
///
/// # Safety
///
/// `delta` must point to a live sleep interval.
#[export]
unsafe extern "C" fn timekeeping_inject_sleeptime64(delta: *const Timespec) {
    let tkd = core_tk();
    let target = target_tkd(tkd);
    if injected(Entry::InjectSleeptime, STAGE_ENTRY, target)
        || injected(Entry::InjectSleeptime, STAGE_PROGRESS, target)
    {
        rollback(Entry::InjectSleeptime, target);
        return;
    }

    #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
    let was_needed = suspend_timing_needed(tkd);

    {
        let guard = TkGuard::acquire(tkd);
        set_suspend_timing_needed(tkd, false);
        // SAFETY: The guard holds the raw timekeeper lock.
        let tk = unsafe { addr_of_mut!((*tkd).shadow_timekeeper) };
        // SAFETY: The guard holds the raw timekeeper lock.
        unsafe { forward_now_impl(tk) };
        // SAFETY: The caller supplies live timekeeper state and delta.
        unsafe { inject_sleeptime_impl(tk, delta) };

        if injected(Entry::InjectSleeptime, STAGE_COMMIT, target) {
            // SAFETY: The guard holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
            set_suspend_timing_needed(tkd, was_needed);
            rollback(Entry::InjectSleeptime, target);
            drop(guard);
            return;
        }

        // SAFETY: The guard holds the raw timekeeper lock.
        if unsafe { !update_shadow_impl(tkd, TK_UPDATE_ALL, None) } {
            // SAFETY: The guard holds the raw timekeeper lock.
            unsafe { restore_shadow_impl(tkd) };
            #[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
            set_suspend_timing_needed(tkd, was_needed);
            rollback(Entry::InjectSleeptime, target);
            drop(guard);
            return;
        }
    }

    clock_was_set(tkd, true);
    complete(Entry::InjectSleeptime, target);
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Resets focused native observation state.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_reset() {
    ACTIVE.store(null_mut(), Ordering::Release);
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TRACE_LEN.store(0, Ordering::Relaxed);
    TEST_TZ_MINUTESWEST.store(0, Ordering::Relaxed);
    TEST_PERSISTENT_LOCAL.store(0, Ordering::Relaxed);
    TEST_SUSPEND_TIMING_NEEDED.store(false, Ordering::Relaxed);
    CRITICAL_LOCKED.store(0, Ordering::Relaxed);
    CRITICAL_SEQ.store(0, Ordering::Relaxed);
    WALL_AFTER_UNLOCK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Registers one synthetic timekeeper target for focused tests.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_set_active(tkd: *mut TkData) {
    ACTIVE.store(tkd, Ordering::Release);
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Arms one entry and stage failure for the active target.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_fail_next(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns the consumed native failure count.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns one entry and stage observation count.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_count(entry: u32, stage: u32) -> u32 {
    let entry_index = match entry.checked_sub(1) {
        Some(index) if (index as usize) < ENTRY_COUNT => index as usize,
        _ => return 0,
    };
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[entry_index * STAGE_COUNT + stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Selects a synthetic timezone minute value.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_set_tz(minuteswest: i32) {
    TEST_TZ_MINUTESWEST.store(minuteswest, Ordering::Release);
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns the synthetic timezone minute value.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_tz() -> i32 {
    TEST_TZ_MINUTESWEST.load(Ordering::Acquire)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns whether a focused warp marked the synthetic persistent clock local.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_persistent_local() -> i32 {
    TEST_PERSISTENT_LOCAL.load(Ordering::Acquire)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Selects the synthetic suspend timing state.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_set_suspend_timing_needed(needed: bool) {
    TEST_SUSPEND_TIMING_NEEDED.store(needed, Ordering::Release);
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns the synthetic suspend timing state.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_suspend_timing_needed() -> bool {
    TEST_SUSPEND_TIMING_NEEDED.load(Ordering::Acquire)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns the number of retained focused trace entries.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_trace_count() -> u32 {
    TRACE_LEN.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns one retained focused trace entry.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_trace_at(index: u32) -> u32 {
    TRACE_LOG
        .get(index as usize)
        .map_or(0, |code| code.load(Ordering::Relaxed))
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns how many traced publication callbacks saw the raw lock held.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_critical_locked() -> u32 {
    CRITICAL_LOCKED.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns how many traced publication callbacks saw an active write sequence.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_critical_seq() -> u32 {
    CRITICAL_SEQ.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Returns how many outer clock notifications ran after lock release.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_wall_after_unlock() -> u32 {
    WALL_AFTER_UNLOCK.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST)]
/// Exercises all fourteen native entries on isolated synthetic state.
#[no_mangle]
extern "C" fn rust_timekeeping_write_test_observe_all() -> bool {
    let previous = ACTIVE.load(Ordering::Acquire);
    let mut storage = MaybeUninit::<TkData>::uninit();
    // SAFETY: The focused C control initializes the complete layout.
    unsafe { bindings::timekeeping_write_test_init(storage.as_mut_ptr()) };
    // SAFETY: The focused C control initialized the complete layout.
    let tkd = core::ptr::from_mut(unsafe { storage.assume_init_mut() });
    ACTIVE.store(tkd, Ordering::Release);

    // SAFETY: The synthetic layout contains the copied live timekeeper.
    let live = unsafe { addr_of_mut!((*tkd).timekeeper) };
    let original_xtime = tk_xtime(live);
    // SAFETY: The synthetic layout contains copied live timekeeper state.
    let wall = unsafe { (*live).wall_to_monotonic };
    // SAFETY: The synthetic layout contains copied live timekeeper state.
    let tai = unsafe { (*live).tai_offset };

    // SAFETY: The active target is the isolated synthetic live layout.
    unsafe { tk_set_xtime(live, &original_xtime) };
    let zero = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: The active target is the isolated synthetic live layout.
    unsafe { tk_xtime_add(live, &zero) };
    // SAFETY: The copied wall offset matches the copied realtime offset.
    unsafe { tk_set_wall_to_mono(live, wall) };
    // SAFETY: The active target is the isolated synthetic live layout.
    unsafe { tk_update_sleep_time(live, 0) };
    // SAFETY: The synthetic target can take its copied TAI offset.
    unsafe { __timekeeping_set_tai_offset(live, tai) };

    let guard = TkGuard::acquire(tkd);
    // SAFETY: The guard holds the synthetic timekeeper lock.
    let shadow = unsafe { addr_of_mut!((*tkd).shadow_timekeeper) };
    // SAFETY: The guard holds the synthetic timekeeper lock.
    unsafe { timekeeping_forward_now(shadow) };
    // SAFETY: The guard holds the synthetic target lock.
    unsafe { timekeeping_restore_shadow(tkd) };
    // SAFETY: The guard holds the synthetic target lock.
    unsafe { timekeeping_update_from_shadow(tkd, TK_UPDATE_ALL) };
    // SAFETY: The guard holds the synthetic target lock.
    unsafe { __timekeeping_inject_offset(tkd, &zero) };
    let one_second = Timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    // SAFETY: The guard holds the synthetic shadow lock.
    unsafe { __timekeeping_inject_sleeptime(shadow, &one_second) };
    // SAFETY: The guard holds the synthetic target lock.
    unsafe { restore_shadow_impl(tkd) };
    drop(guard);

    // SAFETY: The wrapper selects the active synthetic target.
    unsafe { timekeeping_inject_offset(&zero) };
    // SAFETY: The wrapper selects the active synthetic target.
    unsafe { timekeeping_inject_sleeptime64(&one_second) };

    TEST_TZ_MINUTESWEST.store(60, Ordering::Release);
    // SAFETY: The wrapper selects the active synthetic target.
    unsafe { timekeeping_warp_clock() };
    // SAFETY: The synthetic realtime value is valid for settimeofday.
    let target_ts = unsafe {
        Timespec {
            tv_sec: (*live).xtime_sec.wrapping_add(1) as i64,
            tv_nsec: 0,
        }
    };
    // SAFETY: The wrapper selects the active synthetic target.
    unsafe { do_settimeofday64(&target_ts) };

    let mut observed = true;
    for entry in 1..=ENTRY_COUNT {
        observed &= rust_timekeeping_write_test_count(entry as u32, STAGE_COMPLETE) == 1;
    }
    ACTIVE.store(previous, Ordering::Release);
    observed
}
