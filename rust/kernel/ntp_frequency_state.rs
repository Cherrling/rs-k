// SPDX-License-Identifier: GPL-2.0

//! Native NTP frequency and phase state.
//!
//! Rust directly defines the NTP core state transitions, RTC synchronization
//! callbacks, boot initialization, and boot-parameter state. C retains the
//! shared layouts and storage, timekeeper clock reads, hrtimer and workqueue
//! primitives, RTC hardware boundary, audit and command-line helpers,
//! diagnostics, and the complete fallback implementation.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_uint, c_ulong};
use core::ptr;
use macros::export;

type AuditNtp = bindings::audit_ntp_data;
type NtpData = bindings::ntp_data;
type SyncState = bindings::ntp_sync_state;
type Timespec64 = bindings::timespec64;
type Timex = bindings::__kernel_timex;

#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

const SECS_PER_DAY: i64 = 86400;
const MAX_TICKADJ: i64 = 500;
const NSEC_PER_USEC: i64 = bindings::NSEC_PER_USEC as i64;
const NSEC_PER_SEC: i64 = bindings::NSEC_PER_SEC as i64;
const NTP_SCALE_SHIFT: u32 = bindings::NTP_SCALE_SHIFT;
const NTP_INTERVAL_FREQ: u64 = bindings::NTP_INTERVAL_FREQ as u64;
const ONE_US_NS: i64 = NSEC_PER_USEC.wrapping_shl(NTP_SCALE_SHIFT);
const MAX_TICKADJ_SCALED: i64 =
    (MAX_TICKADJ * NSEC_PER_USEC).wrapping_shl(NTP_SCALE_SHIFT) / NTP_INTERVAL_FREQ as i64;
const MAX_TAI_OFFSET: c_long = 100000;
const PPM_SCALE: i64 = NSEC_PER_USEC.wrapping_shl(NTP_SCALE_SHIFT - 16);
const PPM_SCALE_INV: i64 =
    ((1_i64 << (bindings::PPM_SCALE_INV_SHIFT + NTP_SCALE_SHIFT)) / PPM_SCALE) + 1;
const MAXFREQ_SCALED: i64 = (bindings::MAXFREQ as i64).wrapping_shl(NTP_SCALE_SHIFT);
const MAX_TICK: i64 = bindings::MAXPHASE as i64;
const MAX_ERROR: c_long = bindings::NTP_PHASE_LIMIT as c_long;
const MINSEC: c_long = bindings::MINSEC as c_long;
const MAXSEC: c_long = bindings::MAXSEC as c_long;
const MAXTC: c_long = bindings::MAXTC as c_long;
const SHIFT_PLL: c_long = bindings::SHIFT_PLL as c_long;
const SHIFT_FLL: c_long = bindings::SHIFT_FLL as c_long;
const SYNC_PERIOD_NS: u64 = 11 * 60 * NSEC_PER_SEC as u64;
const TIME64_MAX: i64 = i64::MAX;
const KTIME_MAX: i64 = i64::MAX;
const KTIME_SEC_MAX: i64 = KTIME_MAX / NSEC_PER_SEC;

const TIME_OK: c_int = bindings::TIME_OK as c_int;
const TIME_INS: c_int = bindings::TIME_INS as c_int;
const TIME_DEL: c_int = bindings::TIME_DEL as c_int;
const TIME_OOP: c_int = bindings::TIME_OOP as c_int;
const TIME_WAIT: c_int = bindings::TIME_WAIT as c_int;
const TIME_ERROR: c_int = bindings::TIME_ERROR as c_int;

const STA_PLL: c_int = bindings::STA_PLL as c_int;
const STA_FLL: c_int = bindings::STA_FLL as c_int;
const STA_INS: c_int = bindings::STA_INS as c_int;
const STA_DEL: c_int = bindings::STA_DEL as c_int;
const STA_UNSYNC: c_int = bindings::STA_UNSYNC as c_int;
const STA_FREQHOLD: c_int = bindings::STA_FREQHOLD as c_int;
const STA_CLOCKERR: c_int = bindings::STA_CLOCKERR as c_int;
const STA_NANO: c_int = bindings::STA_NANO as c_int;
const STA_MODE: c_int = bindings::STA_MODE as c_int;
const STA_RONLY: c_int = bindings::STA_RONLY as c_int;

const ADJ_OFFSET: c_uint = bindings::ADJ_OFFSET;
const ADJ_FREQUENCY: c_uint = bindings::ADJ_FREQUENCY;
const ADJ_MAXERROR: c_uint = bindings::ADJ_MAXERROR;
const ADJ_ESTERROR: c_uint = bindings::ADJ_ESTERROR;
const ADJ_STATUS: c_uint = bindings::ADJ_STATUS;
const ADJ_TIMECONST: c_uint = bindings::ADJ_TIMECONST;
const ADJ_TAI: c_uint = bindings::ADJ_TAI;
const ADJ_MICRO: c_uint = bindings::ADJ_MICRO;
const ADJ_NANO: c_uint = bindings::ADJ_NANO;
const ADJ_TICK: c_uint = bindings::ADJ_TICK;
const ADJ_ADJTIME: c_uint = bindings::ADJ_ADJTIME;
const ADJ_OFFSET_READONLY: c_uint = bindings::ADJ_OFFSET_READONLY;

const EIO: c_int = -(bindings::EIO as c_int);
const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const ENODEV: c_int = -(bindings::ENODEV as c_int);

const TIMEKEEPERS_MAX: c_uint = bindings::timekeeper_ids_TIMEKEEPERS_MAX as c_uint;
const TIMEKEEPER_CORE: c_uint = bindings::timekeeper_ids_TIMEKEEPER_CORE as c_uint;

const ENTRY_CLEAR: usize = 0;
const ENTRY_TICK_LENGTH: usize = 1;
const ENTRY_SKEW_DELTA: usize = 2;
const ENTRY_DRAIN_SKEW: usize = 3;
const ENTRY_NEXT_LEAP: usize = 4;
const ENTRY_SECOND_OVERFLOW: usize = 5;
const ENTRY_NOTIFY: usize = 6;
const ENTRY_ADJTIMEX: usize = 7;
const ENTRY_INIT: usize = 8;
const ENTRY_SETUP: usize = 9;
const ENTRY_SYNC_WORK: usize = 10;
const ENTRY_SYNC_TIMER: usize = 11;

const STAGE_ENTRY: usize = 0;
const STAGE_PROGRESS: usize = 1;
const STAGE_ROLLBACK: usize = 2;
const STAGE_COMPLETE: usize = 3;
#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
const STAGE_FAILURE_INJECTED: usize = 4;
#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 5;
#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 12;
#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
const STAT_COUNT: usize = ENTRY_COUNT * STAGE_COUNT;

const FAILURE_PARSE: u32 = 0;
const FAILURE_PERSISTENT: u32 = 1;
const FAILURE_RTC: u32 = 2;

#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAT_COUNT] = [const { AtomicU32::new(0) }; STAT_COUNT];
#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[inline(always)]
fn record(_entry: usize, _stage: usize) {
    #[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
    {
        let index = _entry * STAGE_COUNT + _stage;
        if test_active() {
            if let Some(counter) = STAGE_COUNTS.get(index) {
                counter.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[inline(always)]
fn take_failure(_entry: usize, _failure: u32) -> bool {
    #[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
    {
        if test_active() {
            let armed = NEXT_FAILURE.compare_exchange(
                _failure,
                u32::MAX,
                Ordering::AcqRel,
                Ordering::Relaxed,
            );
            if armed.is_ok() {
                FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
                record(_entry, STAGE_FAILURE_INJECTED);
                return true;
            }
        }
        false
    }
    #[cfg(not(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
fn test_active() -> bool {
    // SAFETY: This test-only helper observes the task-owned fake context.
    unsafe { bindings::ntp_frequency_state_test_active() }
}

/// Projects the per-timekeeper NTP data.
///
/// # Safety
///
/// The caller holds the timekeeper lock for the selected live state, or owns
/// the active KUnit fixture.
unsafe fn state(tkid: c_uint) -> &'static mut NtpData {
    // SAFETY: The retained helper returns the live per-timekeeper allocation
    // or the task-owned KUnit fixture for the duration of this call.
    let ptr = unsafe { bindings::rust_helper_ntp_frequency_state_data(tkid) };
    // SAFETY: The caller upholds the exclusive state contract documented above.
    unsafe { &mut *ptr }
}

/// Projects the static NTP synchronization state.
///
/// # Safety
///
/// The caller follows the retained hrtimer/workqueue callback lifetime rules
/// or owns the active KUnit fixture.
unsafe fn sync_state() -> &'static mut SyncState {
    // SAFETY: The retained helper returns the live sync state or fixture.
    let ptr = unsafe { bindings::rust_helper_ntp_frequency_state_sync() };
    // SAFETY: The caller upholds the callback lifetime contract above.
    unsafe { &mut *ptr }
}

/// Borrows a caller-owned timex request.
///
/// # Safety
///
/// `ptr` must point to a live, writable `struct __kernel_timex`.
unsafe fn timex_mut(ptr: *mut Timex) -> &'static mut Timex {
    // SAFETY: The caller guarantees the request remains live and writable.
    unsafe { &mut *ptr }
}

/// Reads a caller-owned timestamp.
///
/// # Safety
///
/// `ptr` must point to a live, readable `struct timespec64`.
unsafe fn timestamp(ptr: *const Timespec64) -> &'static Timespec64 {
    // SAFETY: The caller guarantees the timestamp remains live and readable.
    unsafe { &*ptr }
}

/// Borrows the caller-owned TAI output.
///
/// # Safety
///
/// `ptr` must point to a live, writable `s32`.
unsafe fn tai_mut(ptr: *mut bindings::s32) -> &'static mut bindings::s32 {
    // SAFETY: The caller guarantees the output remains live and writable.
    unsafe { &mut *ptr }
}

/// Borrows the caller-owned audit record.
///
/// # Safety
///
/// `ptr` must point to a live, writable `struct audit_ntp_data`.
unsafe fn audit_mut(ptr: *mut AuditNtp) -> &'static mut AuditNtp {
    // SAFETY: The caller guarantees the audit record remains live and writable.
    unsafe { &mut *ptr }
}

#[inline]
fn shift_right(value: i64, shift: u32) -> i64 {
    if value < 0 {
        -(value.wrapping_neg() >> shift)
    } else {
        value >> shift
    }
}

#[inline]
fn signof(value: i64) -> i64 {
    if value < 0 {
        -1
    } else {
        1
    }
}

#[inline]
fn magnitude(value: i64) -> i64 {
    value.wrapping_abs()
}

#[inline]
fn clamp_i64(value: i64, minimum: i64, maximum: i64) -> i64 {
    value.max(minimum).min(maximum)
}

#[inline]
fn ktime_set(seconds: i64, nanoseconds: c_ulong) -> i64 {
    if seconds >= KTIME_SEC_MAX {
        return KTIME_MAX;
    }
    seconds
        .wrapping_mul(NSEC_PER_SEC)
        .wrapping_add(nanoseconds as i64)
}

#[inline]
fn normalized_sum(left: Timespec64, right: Timespec64) -> Timespec64 {
    let mut seconds = left.tv_sec.wrapping_add(right.tv_sec);
    let mut nanoseconds = left.tv_nsec.wrapping_add(right.tv_nsec);

    if nanoseconds >= NSEC_PER_SEC as c_long {
        seconds = seconds.wrapping_add(1);
        nanoseconds = nanoseconds.wrapping_sub(NSEC_PER_SEC as c_long);
    } else if nanoseconds < 0 {
        seconds = seconds.wrapping_sub(1);
        nanoseconds = nanoseconds.wrapping_add(NSEC_PER_SEC as c_long);
    }

    Timespec64 {
        tv_sec: seconds,
        tv_nsec: nanoseconds,
    }
}

fn update_frequency(ntp: &mut NtpData) {
    let tick_usec = ntp.tick_usec as u64;
    let mut second_length = tick_usec
        .wrapping_mul(NSEC_PER_USEC as u64)
        .wrapping_mul(u64::from(bindings::USER_HZ))
        .wrapping_shl(NTP_SCALE_SHIFT);

    second_length = second_length.wrapping_add(ntp.ntp_tick_adj as u64);
    second_length = second_length.wrapping_add(ntp.cs_tick_adj as u64);
    second_length = second_length.wrapping_add(ntp.time_freq as u64);
    ntp.tick_length = second_length / NTP_INTERVAL_FREQ;
}

fn update_offset_fll(ntp: &mut NtpData, offset: i64, seconds: c_long) -> i64 {
    ntp.time_status &= !STA_MODE;

    if seconds < MINSEC {
        return 0;
    }
    if ntp.time_status & STA_FLL == 0 && seconds <= MAXSEC {
        return 0;
    }

    ntp.time_status |= STA_MODE;
    offset.wrapping_shl(NTP_SCALE_SHIFT - SHIFT_FLL as u32) / seconds as i64
}

fn update_offset(tkid: c_uint, ntp: &mut NtpData, mut offset: c_long) {
    if ntp.time_status & STA_PLL == 0 {
        return;
    }

    if ntp.time_status & STA_NANO == 0 {
        offset = clamp_i64(
            offset as i64,
            -(NSEC_PER_SEC / NSEC_PER_USEC),
            NSEC_PER_SEC / NSEC_PER_USEC,
        ) as c_long;
        offset = offset.wrapping_mul(NSEC_PER_USEC as c_long);
    }

    offset = clamp_i64(offset as i64, -MAX_TICK, MAX_TICK) as c_long;

    // SAFETY: The frozen timekeeping clock read is called under its lock.
    let real_seconds =
        unsafe { bindings::rust_helper_ntp_frequency_state_ntp_seconds(tkid) } as i64;
    let mut seconds = real_seconds.wrapping_sub(ntp.time_reftime) as c_long;
    if ntp.time_status & STA_FREQHOLD != 0 {
        seconds = 0;
    }
    ntp.time_reftime = real_seconds;

    let offset64 = offset as i64;
    let mut frequency_adjust = update_offset_fll(ntp, offset64, seconds);
    let interval_limit = 1_i64 << (SHIFT_PLL + 1 + ntp.time_constant).clamp(0, 30) as u32;
    if seconds as i64 > interval_limit {
        seconds = interval_limit as c_long;
    }

    let shift = i64::from(NTP_SCALE_SHIFT) - 2 * (SHIFT_PLL as i64 + 2 + ntp.time_constant as i64);
    frequency_adjust = frequency_adjust.wrapping_add(
        offset64
            .wrapping_mul(seconds as i64)
            .wrapping_shl(shift.clamp(0, 63) as u32),
    );
    frequency_adjust = frequency_adjust
        .wrapping_add(ntp.time_freq)
        .min(MAXFREQ_SCALED);
    ntp.time_freq = frequency_adjust.max(-MAXFREQ_SCALED);

    ntp.time_offset = offset64.wrapping_shl(NTP_SCALE_SHIFT) / NTP_INTERVAL_FREQ as i64;
}

fn clear_state(ntp: &mut NtpData) {
    ntp.time_adjust = 0;
    ntp.time_adjust_frac = 0;
    ntp.time_status |= STA_UNSYNC;
    ntp.time_maxerror = MAX_ERROR;
    ntp.time_esterror = MAX_ERROR;

    update_frequency(ntp);

    ntp.time_offset = 0;
    ntp.skew_delta = 0;
    ntp.ntp_next_leap_sec = TIME64_MAX;
}

fn drain_time_offset(tkid: c_uint, amount: i64) -> i64 {
    // SAFETY: The public entry holds the caller's external timekeeper lock.
    let ntp = unsafe { state(tkid) };
    if amount == 0 || signof(amount) != signof(ntp.time_offset) {
        return amount;
    }

    if magnitude(amount) > magnitude(ntp.time_offset) {
        let undrained = amount.wrapping_sub(ntp.time_offset);
        ntp.time_offset = 0;
        return undrained;
    }

    ntp.time_offset = ntp.time_offset.wrapping_sub(amount);
    0
}

fn drain_time_adjust(tkid: c_uint, amount: i64, shift: u32) -> i64 {
    // SAFETY: The public entry holds the caller's external timekeeper lock.
    let ntp = unsafe { state(tkid) };
    let reference = if ntp.time_adjust != 0 {
        ntp.time_adjust as i64
    } else {
        ntp.time_adjust_frac
    };

    if amount == 0 || reference == 0 || signof(amount) != signof(reference) {
        return amount;
    }

    let mut deliver = magnitude(amount)
        .wrapping_mul(NTP_INTERVAL_FREQ as i64)
        .min(MAX_TICKADJ_SCALED.wrapping_shl(shift));
    let deficit = deliver.wrapping_sub(magnitude(ntp.time_adjust_frac));

    if deficit > 0 && ntp.time_adjust != 0 {
        let mut borrow = ((deficit.wrapping_add(ONE_US_NS - 1)) / ONE_US_NS) as c_long;
        if ntp.time_adjust > 0 {
            borrow = borrow.min(ntp.time_adjust);
            ntp.time_adjust = ntp.time_adjust.wrapping_sub(borrow);
            ntp.time_adjust_frac = ntp
                .time_adjust_frac
                .wrapping_add((borrow as i64).wrapping_mul(ONE_US_NS));
        } else {
            if ntp.time_adjust > -borrow {
                borrow = ntp.time_adjust.wrapping_neg();
            }
            ntp.time_adjust = ntp.time_adjust.wrapping_add(borrow);
            ntp.time_adjust_frac = ntp
                .time_adjust_frac
                .wrapping_sub((borrow as i64).wrapping_mul(ONE_US_NS));
        }
    }

    deliver = deliver.min(magnitude(ntp.time_adjust_frac));
    if ntp.time_adjust_frac > 0 {
        ntp.time_adjust_frac = ntp.time_adjust_frac.wrapping_sub(deliver);
    } else {
        ntp.time_adjust_frac = ntp.time_adjust_frac.wrapping_add(deliver);
    }

    let claimed = deliver / NTP_INTERVAL_FREQ as i64;
    amount.wrapping_sub(signof(amount).wrapping_mul(claimed))
}

fn transfer_offset_adjust(ntp: &mut NtpData, mut amount: i64) {
    if magnitude(amount) > magnitude(ntp.time_offset) {
        amount = ntp.time_offset;
    }
    if amount == 0 {
        return;
    }

    let fractional_delta = amount.wrapping_mul(NTP_INTERVAL_FREQ as i64);
    ntp.time_offset = ntp.time_offset.wrapping_sub(amount);
    ntp.time_adjust_frac = ntp.time_adjust_frac.wrapping_add(fractional_delta);

    if ntp.time_adjust_frac >= ONE_US_NS || ntp.time_adjust_frac <= -ONE_US_NS {
        let carry = ntp.time_adjust_frac / ONE_US_NS;
        ntp.time_adjust = ntp.time_adjust.wrapping_add(carry as c_long);
        ntp.time_adjust_frac = ntp
            .time_adjust_frac
            .wrapping_sub(carry.wrapping_mul(ONE_US_NS));
    }

    if ntp.time_adjust > 0 && ntp.time_adjust_frac < 0 {
        ntp.time_adjust -= 1;
        ntp.time_adjust_frac = ntp.time_adjust_frac.wrapping_add(ONE_US_NS);
    } else if ntp.time_adjust < 0 && ntp.time_adjust_frac > 0 {
        ntp.time_adjust += 1;
        ntp.time_adjust_frac = ntp.time_adjust_frac.wrapping_sub(ONE_US_NS);
    }
}

#[inline]
fn error_status(status: c_int) -> bool {
    status & (STA_UNSYNC | STA_CLOCKERR) != 0
}

fn process_status(tkid: c_uint, ntp: &mut NtpData, txc: &Timex) {
    if ntp.time_status & STA_PLL != 0 && txc.status & STA_PLL == 0 {
        ntp.time_state = TIME_OK;
        ntp.time_status = STA_UNSYNC;
        ntp.ntp_next_leap_sec = TIME64_MAX;
    }

    if ntp.time_status & STA_PLL == 0 && txc.status & STA_PLL != 0 {
        // SAFETY: The caller holds the external timekeeper lock.
        ntp.time_reftime =
            unsafe { bindings::rust_helper_ntp_frequency_state_ntp_seconds(tkid) } as i64;
    }

    ntp.time_status &= STA_RONLY;
    ntp.time_status |= txc.status & !STA_RONLY;
}

fn process_timex_modes(tkid: c_uint, ntp: &mut NtpData, txc: &Timex, time_tai: &mut bindings::s32) {
    if txc.modes & ADJ_STATUS != 0 {
        process_status(tkid, ntp, txc);
    }

    if txc.modes & ADJ_NANO != 0 {
        ntp.time_status |= STA_NANO;
    }
    if txc.modes & ADJ_MICRO != 0 {
        ntp.time_status &= !STA_NANO;
    }

    if txc.modes & ADJ_FREQUENCY != 0 {
        ntp.time_freq = txc
            .freq
            .wrapping_mul(PPM_SCALE)
            .clamp(-MAXFREQ_SCALED, MAXFREQ_SCALED);
    }

    if txc.modes & ADJ_MAXERROR != 0 {
        ntp.time_maxerror = clamp_i64(txc.maxerror, 0, MAX_ERROR as i64) as c_long;
    }

    if txc.modes & ADJ_ESTERROR != 0 {
        ntp.time_esterror = clamp_i64(txc.esterror, 0, MAX_ERROR as i64) as c_long;
    }

    if txc.modes & ADJ_TIMECONST != 0 {
        ntp.time_constant = clamp_i64(txc.constant, 0, MAXTC as i64) as c_long;
        if ntp.time_status & STA_NANO == 0 {
            ntp.time_constant += 4;
        }
        ntp.time_constant = clamp_i64(ntp.time_constant as i64, 0, MAXTC as i64) as c_long;
    }

    if txc.modes & ADJ_TAI != 0 && txc.constant >= 0 && txc.constant <= MAX_TAI_OFFSET as i64 {
        *time_tai = txc.constant as bindings::s32;
    }

    if txc.modes & ADJ_OFFSET != 0 {
        update_offset(tkid, ntp, txc.offset as c_long);
    }

    if txc.modes & ADJ_TICK != 0 {
        ntp.tick_usec = txc.tick as c_ulong;
    }

    if txc.modes & (ADJ_TICK | ADJ_FREQUENCY | ADJ_OFFSET) != 0 {
        update_frequency(ntp);
    }
}

fn audit_old(ad: &mut AuditNtp, kind: bindings::audit_ntp_type, value: i64) {
    // SAFETY: The retained helper writes one field in the live audit record.
    unsafe {
        bindings::rust_helper_ntp_frequency_state_audit_old(ptr::from_mut(ad), kind, value);
    }
}

fn audit_new(ad: &mut AuditNtp, kind: bindings::audit_ntp_type, value: i64) {
    // SAFETY: The retained helper writes one field in the live audit record.
    unsafe {
        bindings::rust_helper_ntp_frequency_state_audit_new(ptr::from_mut(ad), kind, value);
    }
}

fn rtc_time_in_window(set_offset_nsec: c_ulong, to_set: &mut Timespec64, now: &Timespec64) -> bool {
    let delay = Timespec64 {
        tv_sec: -1,
        tv_nsec: set_offset_nsec as c_long,
    };
    let sum = normalized_sum(*now, delay);
    *to_set = sum;

    // SAFETY: The retained helper returns the configured tick length.
    let fuzz = unsafe { bindings::rust_helper_ntp_frequency_state_tick_nsec() } as c_long * 5;
    if to_set.tv_nsec < fuzz {
        to_set.tv_nsec = 0;
        return true;
    }
    if to_set.tv_nsec > NSEC_PER_SEC as c_long - fuzz {
        to_set.tv_sec = to_set.tv_sec.wrapping_add(1);
        to_set.tv_nsec = 0;
        return true;
    }
    false
}

fn schedule_sync_hw_clock(offset_nsec: c_ulong, retry: bool) {
    // SAFETY: The retained clock read follows the frozen timekeeping contract.
    let now = unsafe { bindings::rust_helper_ntp_frequency_state_real_seconds() };
    let mut expiry = ktime_set(now, 0);
    let delay = if retry {
        (2 * NSEC_PER_SEC as u64).wrapping_sub(offset_nsec as u64)
    } else {
        SYNC_PERIOD_NS.wrapping_sub(offset_nsec as u64)
    };
    expiry = expiry.wrapping_add(delay as i64);
    // SAFETY: The retained hrtimer helper operates on the owned sync timer.
    unsafe { bindings::rust_helper_ntp_frequency_state_sync_start(expiry) };
}

fn core_is_synced() -> bool {
    // SAFETY: The retained helper uses a reviewed READ_ONCE of core status.
    let status = unsafe { bindings::rust_helper_ntp_frequency_state_core_status() };
    status & STA_UNSYNC == 0
}

fn sync_is_queued() -> bool {
    // SAFETY: The retained helper follows the frozen hrtimer contract.
    unsafe { bindings::rust_helper_ntp_frequency_state_sync_is_queued() }
}

/// Clears the selected NTP state and installs its clocksource adjustment.
///
/// # Safety
///
/// `tkid` must identify a live timekeeper and the caller must hold that
/// timekeeper's raw lock.
#[export]
unsafe extern "C" fn ntp_clear(tkid: c_uint, cs_tick_adj: i64) {
    record(ENTRY_CLEAR, STAGE_ENTRY);
    // SAFETY: The caller holds the external timekeeper lock.
    let ntp = unsafe { state(tkid) };
    ntp.cs_tick_adj = cs_tick_adj;
    clear_state(ntp);
    record(ENTRY_CLEAR, STAGE_COMPLETE);
}

/// Returns the current scaled NTP tick length.
///
/// # Safety
///
/// `tkid` must identify a live timekeeper and the caller must hold that
/// timekeeper's raw lock.
#[export]
unsafe extern "C" fn ntp_tick_length(tkid: c_uint) -> u64 {
    record(ENTRY_TICK_LENGTH, STAGE_ENTRY);
    // SAFETY: The caller holds the external timekeeper lock.
    let value = unsafe { state(tkid) }.tick_length;
    record(ENTRY_TICK_LENGTH, STAGE_COMPLETE);
    value
}

/// Returns the current per-tick skew rate.
///
/// # Safety
///
/// `tkid` must identify a live timekeeper and the caller must hold that
/// timekeeper's raw lock.
#[export]
unsafe extern "C" fn ntp_get_skew_delta(tkid: c_uint) -> i64 {
    record(ENTRY_SKEW_DELTA, STAGE_ENTRY);
    // SAFETY: The caller holds the external timekeeper lock.
    let value = unsafe { state(tkid) }.skew_delta;
    record(ENTRY_SKEW_DELTA, STAGE_COMPLETE);
    value
}

/// Drains intentional skew from adjtime() and the exponential offset.
///
/// # Safety
///
/// `tkid` must identify a live timekeeper, the caller must hold its raw lock,
/// and `shift` must be the accumulation shift whose drain is being claimed.
#[export]
unsafe extern "C" fn ntp_drain_skew(tkid: c_uint, amount: i64, shift: c_uint) -> i64 {
    record(ENTRY_DRAIN_SKEW, STAGE_ENTRY);
    let unclaimed = drain_time_adjust(tkid, amount, shift);
    let unclaimed = drain_time_offset(tkid, unclaimed);
    record(ENTRY_DRAIN_SKEW, STAGE_PROGRESS);
    record(ENTRY_DRAIN_SKEW, STAGE_COMPLETE);
    amount.wrapping_sub(unclaimed)
}

/// Returns the next pending leap second in the core realtime timebase.
///
/// # Safety
///
/// `tkid` must be a bounded timekeeper identifier and the caller must hold
/// the core timekeeper's raw lock.
#[export]
unsafe extern "C" fn ntp_get_next_leap(tkid: c_uint) -> i64 {
    record(ENTRY_NEXT_LEAP, STAGE_ENTRY);
    if tkid != TIMEKEEPER_CORE {
        record(ENTRY_NEXT_LEAP, STAGE_COMPLETE);
        return KTIME_MAX;
    }

    // SAFETY: The caller holds the external timekeeper lock.
    let ntp = unsafe { state(TIMEKEEPER_CORE) };
    let result = if ntp.time_state == TIME_INS && ntp.time_status & STA_INS != 0 {
        ktime_set(ntp.ntp_next_leap_sec, 0)
    } else {
        KTIME_MAX
    };
    record(ENTRY_NEXT_LEAP, STAGE_COMPLETE);
    result
}

/// Advances NTP error, leap, and next-second skew state.
///
/// # Safety
///
/// `tkid` must identify a live timekeeper and the caller must hold that
/// timekeeper's raw lock.
#[export]
unsafe extern "C" fn second_overflow(tkid: c_uint, seconds: i64) -> c_int {
    record(ENTRY_SECOND_OVERFLOW, STAGE_ENTRY);
    // SAFETY: The caller holds the external timekeeper lock.
    let ntp = unsafe { state(tkid) };
    let mut leap = 0;

    match ntp.time_state {
        TIME_OK => {
            if ntp.time_status & STA_INS != 0 {
                ntp.time_state = TIME_INS;
                let remainder = seconds % SECS_PER_DAY;
                ntp.ntp_next_leap_sec = seconds.wrapping_add(SECS_PER_DAY).wrapping_sub(remainder);
            } else if ntp.time_status & STA_DEL != 0 {
                ntp.time_state = TIME_DEL;
                let remainder = seconds.wrapping_add(1) % SECS_PER_DAY;
                ntp.ntp_next_leap_sec = seconds.wrapping_add(SECS_PER_DAY).wrapping_sub(remainder);
            }
        }
        TIME_INS => {
            if ntp.time_status & STA_INS == 0 {
                ntp.ntp_next_leap_sec = TIME64_MAX;
                ntp.time_state = TIME_OK;
            } else if seconds == ntp.ntp_next_leap_sec {
                leap = -1;
                ntp.time_state = TIME_OOP;
                // SAFETY: The retained logger emits the original diagnostic.
                unsafe { bindings::rust_helper_ntp_frequency_state_log_leap_insert() };
            }
        }
        TIME_DEL => {
            if ntp.time_status & STA_DEL == 0 {
                ntp.ntp_next_leap_sec = TIME64_MAX;
                ntp.time_state = TIME_OK;
            } else if seconds == ntp.ntp_next_leap_sec {
                leap = 1;
                ntp.ntp_next_leap_sec = TIME64_MAX;
                ntp.time_state = TIME_WAIT;
                // SAFETY: The retained logger emits the original diagnostic.
                unsafe { bindings::rust_helper_ntp_frequency_state_log_leap_delete() };
            }
        }
        TIME_OOP => {
            ntp.ntp_next_leap_sec = TIME64_MAX;
            ntp.time_state = TIME_WAIT;
        }
        TIME_WAIT => {
            if ntp.time_status & (STA_INS | STA_DEL) == 0 {
                ntp.time_state = TIME_OK;
            }
        }
        _ => {}
    }

    ntp.time_maxerror += (bindings::MAXFREQ / bindings::NSEC_PER_USEC) as c_long;
    if ntp.time_maxerror > MAX_ERROR {
        ntp.time_maxerror = MAX_ERROR;
        ntp.time_status |= STA_UNSYNC;
    }

    if ntp.time_offset != 0 || ntp.time_adjust != 0 || ntp.time_adjust_frac != 0 {
        let mut offset_chunk = shift_right(
            ntp.time_offset,
            (SHIFT_PLL + ntp.time_constant).clamp(0, 63) as u32,
        );
        let mut adjust_chunk = 0;

        if offset_chunk == 0 {
            offset_chunk = ntp.time_offset;
        }

        if ntp.time_adjust != 0 || ntp.time_adjust_frac != 0 {
            let adjust = if ntp.time_adjust >= MAX_TICKADJ as c_long {
                MAX_TICKADJ.wrapping_mul(ONE_US_NS)
            } else if ntp.time_adjust <= -(MAX_TICKADJ as c_long) {
                -MAX_TICKADJ.wrapping_mul(ONE_US_NS)
            } else {
                (ntp.time_adjust as i64)
                    .wrapping_mul(ONE_US_NS)
                    .wrapping_add(ntp.time_adjust_frac)
            };

            adjust_chunk = adjust / NTP_INTERVAL_FREQ as i64;
            if adjust_chunk == 0 {
                adjust_chunk = signof(ntp.time_adjust_frac);
            }
        }

        if offset_chunk != 0 && adjust_chunk != 0 && signof(offset_chunk) != signof(adjust_chunk) {
            let conflict = magnitude(offset_chunk).min(magnitude(adjust_chunk));
            transfer_offset_adjust(ntp, signof(offset_chunk).wrapping_mul(conflict));
        }

        let net = offset_chunk.wrapping_add(adjust_chunk);
        ntp.skew_delta = net / NTP_INTERVAL_FREQ as i64;
        if ntp.skew_delta == 0 && net != 0 {
            ntp.skew_delta = signof(net);
        }
    } else {
        ntp.skew_delta = 0;
    }

    record(ENTRY_SECOND_OVERFLOW, STAGE_PROGRESS);
    record(ENTRY_SECOND_OVERFLOW, STAGE_COMPLETE);
    leap
}

/// Cancels or queues the RTC synchronization callback after a time change.
///
/// # Safety
///
/// The caller must follow the frozen timekeeping publication order and the
/// synchronization timer and work item must remain live.
#[export]
unsafe extern "C" fn ntp_notify_cmos_timer(offset_set: bool) {
    record(ENTRY_NOTIFY, STAGE_ENTRY);

    if offset_set {
        // SAFETY: The retained helper cancels the owned sync timer.
        unsafe { bindings::rust_helper_ntp_frequency_state_sync_cancel() };
    }

    if core_is_synced() && !sync_is_queued() {
        // SAFETY: The retained helper queues the owned sync work.
        unsafe { bindings::rust_helper_ntp_frequency_state_queue_work() };
    }

    record(ENTRY_NOTIFY, STAGE_COMPLETE);
}

/// Applies adjtimex modes and publishes the complete timex response.
///
/// # Safety
///
/// `tkid` must identify a live timekeeper under its caller-held raw lock.
/// Every pointer must be non-null and point to a live object of its declared
/// type for the entire transaction; writable objects must be exclusive.
#[export]
unsafe extern "C" fn ntp_adjtimex(
    tkid: c_uint,
    txc_ptr: *mut Timex,
    ts_ptr: *const Timespec64,
    time_tai_ptr: *mut bindings::s32,
    ad_ptr: *mut AuditNtp,
) -> c_int {
    record(ENTRY_ADJTIMEX, STAGE_ENTRY);
    // SAFETY: The caller supplies live request, timestamp, output, and audit
    // objects for the full adjtimex transaction.
    let txc = unsafe { timex_mut(txc_ptr) };
    // SAFETY: The timestamp remains live for this transaction.
    let timestamp = unsafe { timestamp(ts_ptr) };
    // SAFETY: The TAI output remains live for this transaction.
    let time_tai = unsafe { tai_mut(time_tai_ptr) };
    // SAFETY: The audit record remains live for this transaction.
    let audit = unsafe { audit_mut(ad_ptr) };
    // SAFETY: The caller holds the external timekeeper lock.
    let ntp = unsafe { state(tkid) };
    let mut result;

    if txc.modes & ADJ_ADJTIME != 0 {
        let saved_adjust = ntp.time_adjust;

        if txc.modes & ADJ_OFFSET_READONLY == 0 {
            ntp.time_adjust = txc.offset as c_long;
            ntp.time_adjust_frac = 0;
            update_frequency(ntp);

            audit_old(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_ADJUST,
                saved_adjust as i64,
            );
            audit_new(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_ADJUST,
                ntp.time_adjust as i64,
            );
        }
        txc.offset = saved_adjust as i64;
    } else {
        if txc.modes != 0 {
            audit_old(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_OFFSET,
                ntp.time_offset,
            );
            audit_old(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_FREQ,
                ntp.time_freq,
            );
            audit_old(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_STATUS,
                i64::from(ntp.time_status),
            );
            audit_old(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_TAI,
                i64::from(*time_tai),
            );
            audit_old(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_TICK,
                ntp.tick_usec as i64,
            );

            process_timex_modes(tkid, ntp, txc, time_tai);

            audit_new(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_OFFSET,
                ntp.time_offset,
            );
            audit_new(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_FREQ,
                ntp.time_freq,
            );
            audit_new(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_STATUS,
                i64::from(ntp.time_status),
            );
            audit_new(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_TAI,
                i64::from(*time_tai),
            );
            audit_new(
                audit,
                bindings::audit_ntp_type_AUDIT_NTP_TICK,
                ntp.tick_usec as i64,
            );
        }

        txc.offset = shift_right(
            ntp.time_offset.wrapping_mul(NTP_INTERVAL_FREQ as i64),
            NTP_SCALE_SHIFT,
        );
        if ntp.time_status & STA_NANO == 0 {
            txc.offset /= NSEC_PER_USEC;
        }
    }

    result = ntp.time_state;
    if error_status(ntp.time_status) {
        result = TIME_ERROR;
    }

    txc.freq = shift_right(
        (ntp.time_freq >> bindings::PPM_SCALE_INV_SHIFT).wrapping_mul(PPM_SCALE_INV),
        NTP_SCALE_SHIFT,
    );
    txc.maxerror = ntp.time_maxerror as i64;
    txc.esterror = ntp.time_esterror as i64;
    txc.status = ntp.time_status;
    txc.constant = ntp.time_constant as i64;
    txc.precision = 1;
    txc.tolerance = MAXFREQ_SCALED / PPM_SCALE;
    txc.tick = ntp.tick_usec as i64;

    /*
     * This package deliberately selects only the !NTP_PPS fallback. Match
     * pps_fill_timex(), which publishes zeros for the entire PPS response
     * view instead of preserving caller-supplied fields.
     */
    txc.ppsfreq = 0;
    txc.jitter = 0;
    txc.shift = 0;
    txc.stabil = 0;
    txc.jitcnt = 0;
    txc.calcnt = 0;
    txc.errcnt = 0;
    txc.stbcnt = 0;
    txc.tai = *time_tai;

    txc.time.tv_sec = timestamp.tv_sec;
    txc.time.tv_usec = timestamp.tv_nsec as i64;
    if ntp.time_status & STA_NANO == 0 {
        txc.time.tv_usec /= NSEC_PER_USEC;
    }

    if timestamp.tv_sec >= ntp.ntp_next_leap_sec {
        if ntp.time_state == TIME_INS && ntp.time_status & STA_INS != 0 {
            result = TIME_OOP;
            txc.tai += 1;
            txc.time.tv_sec = txc.time.tv_sec.wrapping_sub(1);
        }
        if ntp.time_state == TIME_DEL && ntp.time_status & STA_DEL != 0 {
            result = TIME_WAIT;
            txc.tai -= 1;
            txc.time.tv_sec = txc.time.tv_sec.wrapping_add(1);
        }
        if ntp.time_state == TIME_OOP && timestamp.tv_sec == ntp.ntp_next_leap_sec {
            result = TIME_WAIT;
        }
    }

    record(ENTRY_ADJTIMEX, STAGE_PROGRESS);
    record(ENTRY_ADJTIMEX, STAGE_COMPLETE);
    result
}

/// Queues RTC synchronization work from the synchronization hrtimer.
///
/// # Safety
///
/// This must run from the initialized synchronization hrtimer callback ABI
/// with the work item's normal workqueue lifetime.
#[export]
unsafe extern "C" fn sync_timer_callback(
    _timer: *mut bindings::hrtimer,
) -> bindings::hrtimer_restart {
    record(ENTRY_SYNC_TIMER, STAGE_ENTRY);
    // SAFETY: The retained helper queues the owned work item.
    unsafe { bindings::rust_helper_ntp_frequency_state_queue_work() };
    record(ENTRY_SYNC_TIMER, STAGE_COMPLETE);
    bindings::hrtimer_restart::HRTIMER_NORESTART
}

/// Runs one serialized RTC synchronization attempt.
///
/// # Safety
///
/// This must run from the synchronization workqueue callback ABI; the same
/// work item must not execute concurrently.
#[export]
unsafe extern "C" fn sync_hw_clock(_work: *mut bindings::work_struct) {
    record(ENTRY_SYNC_WORK, STAGE_ENTRY);
    // SAFETY: The work callback owns the live sync state until completion.
    let state = unsafe { sync_state() };
    let offset_nsec = state.offset_nsec;
    let mut now = Timespec64::default();
    let mut to_set = Timespec64::default();
    let mut persistent_result = EAGAIN;

    if !core_is_synced() || sync_is_queued() {
        record(ENTRY_SYNC_WORK, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The retained clock read follows the frozen timekeeping contract.
    unsafe {
        bindings::rust_helper_ntp_frequency_state_real_ts64(&mut now);
    }

    if !rtc_time_in_window(offset_nsec, &mut to_set, &now) {
        schedule_sync_hw_clock(offset_nsec, persistent_result != 0);
        record(ENTRY_SYNC_WORK, STAGE_COMPLETE);
        return;
    }

    // SAFETY: The retained helper returns the local persistent-clock policy.
    if unsafe { bindings::rust_helper_ntp_frequency_state_persistent_is_local() } {
        // SAFETY: The retained helper returns the fixed timezone offset.
        let timezone = unsafe { bindings::rust_helper_ntp_frequency_state_timezone_seconds() };
        to_set.tv_sec = to_set.tv_sec.wrapping_sub(timezone as i64);
    }

    persistent_result = if take_failure(ENTRY_SYNC_WORK, FAILURE_PERSISTENT) {
        EIO
    } else {
        // SAFETY: The retained persistent-clock boundary consumes one value.
        unsafe { bindings::rust_helper_ntp_frequency_state_persistent_update(to_set) }
    };
    if persistent_result != ENODEV {
        schedule_sync_hw_clock(offset_nsec, persistent_result != 0);
        record(ENTRY_SYNC_WORK, STAGE_PROGRESS);
        record(ENTRY_SYNC_WORK, STAGE_COMPLETE);
        return;
    }

    let rtc_result = if take_failure(ENTRY_SYNC_WORK, FAILURE_RTC) {
        EIO
    } else {
        // SAFETY: The retained RTC boundary reads and may update the C-owned
        // persistent offset storage.
        unsafe {
            bindings::rust_helper_ntp_frequency_state_rtc_update(
                &mut to_set,
                ptr::addr_of_mut!(state.offset_nsec),
            )
        }
    };

    if rtc_result == ENODEV {
        record(ENTRY_SYNC_WORK, STAGE_COMPLETE);
        return;
    }

    schedule_sync_hw_clock(state.offset_nsec, rtc_result != 0);
    record(ENTRY_SYNC_WORK, STAGE_PROGRESS);
    record(ENTRY_SYNC_WORK, STAGE_COMPLETE);
}

/// Initializes every timekeeper's NTP state and synchronization objects.
///
/// # Safety
///
/// This runs only from single-threaded timekeeping boot initialization before
/// the synchronization callbacks are published.
#[export]
#[link_section = ".init.text"]
unsafe extern "C" fn ntp_init() {
    record(ENTRY_INIT, STAGE_ENTRY);
    for id in 0..TIMEKEEPERS_MAX {
        // SAFETY: Timekeeping initialization holds the core lock.
        let ntp = unsafe { state(id) };
        clear_state(ntp);
    }
    // SAFETY: The retained helper initializes the owned timer and work layouts.
    unsafe { bindings::rust_helper_ntp_frequency_state_init_sync() };
    record(ENTRY_INIT, STAGE_COMPLETE);
}

/// Parses and installs the permanent NTP tick adjustment.
///
/// # Safety
///
/// The boot parameter parser must pass a live NUL-terminated string while
/// init memory and single-threaded boot state remain valid.
#[export]
#[link_section = ".init.text"]
unsafe extern "C" fn ntp_tick_adj_setup(str_ptr: *mut c_char) -> c_int {
    record(ENTRY_SETUP, STAGE_ENTRY);
    if take_failure(ENTRY_SETUP, FAILURE_PARSE) {
        record(ENTRY_SETUP, STAGE_ROLLBACK);
        record(ENTRY_SETUP, STAGE_COMPLETE);
        return -(bindings::EINVAL as c_int);
    }

    let mut parsed: i64 = 0;
    // SAFETY: The boot parser supplies a NUL-terminated live argument and
    // the output is a live stack scalar.
    let result =
        unsafe { bindings::rust_helper_ntp_frequency_state_parse_s64(str_ptr, 0, &mut parsed) };
    if result != 0 {
        record(ENTRY_SETUP, STAGE_ROLLBACK);
        record(ENTRY_SETUP, STAGE_COMPLETE);
        return result;
    }

    // SAFETY: Boot initialization is single-threaded.
    let ntp = unsafe { state(TIMEKEEPER_CORE) };
    ntp.ntp_tick_adj = parsed.wrapping_shl(NTP_SCALE_SHIFT);
    record(ENTRY_SETUP, STAGE_PROGRESS);
    record(ENTRY_SETUP, STAGE_COMPLETE);
    1
}

#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
/// Resets the serialized KUnit observation and failure controls.
///
/// # Safety
///
/// The caller must own the active KUnit fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_ntp_frequency_state_test_reset() {
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
/// Arms one KUnit failure injection point.
///
/// # Safety
///
/// The caller must own the active KUnit fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_ntp_frequency_state_test_fail_next(failure: c_uint) {
    NEXT_FAILURE.store(failure, Ordering::Release);
}

#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
/// Returns the number of consumed KUnit failure injections.
///
/// # Safety
///
/// The caller must own the active KUnit fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_ntp_frequency_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)]
/// Returns one entry-stage observation count.
///
/// # Safety
///
/// The caller must own the active KUnit fixture and serialize these controls.
#[export]
unsafe extern "C" fn rust_ntp_frequency_state_test_count(entry: c_uint, stage: c_uint) -> c_uint {
    let index = entry as usize * STAGE_COUNT + stage as usize;
    STAGE_COUNTS
        .get(index)
        .map_or(0, |counter| counter.load(Ordering::Relaxed))
}
