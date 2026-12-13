// SPDX-License-Identifier: GPL-2.0-only

//! Native timekeeping read state.
//!
//! Rust owns fast-reader latch sequencing, protected timekeeper snapshots,
//! offset and coarse selection, aggregate conversion, multigrain floor
//! ordering, and hrtimer offset refresh. C retains the shared timekeeper
//! layouts, clocksource conversion, seqcount primitives, raw atomic access,
//! warning emission, no-instrument scalar reads, and the complete fallback.

use crate::bindings;
use core::ffi::c_uint;
#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Timekeeper = bindings::timekeeper;
type ReadBase = bindings::tk_read_base;
type Timespec = bindings::timespec64;

const NSEC_PER_SEC: u64 = bindings::NSEC_PER_SEC as u64;

#[derive(Clone, Copy)]
enum Stage {
    Realtime = 1,
    Monotonic = 2,
    Offset = 3,
    Raw = 4,
    Seconds = 5,
    Coarse = 6,
    Multigrain = 7,
    Update = 8,
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_TIMEKEEPING_READ_STAGE_COUNT as usize;
#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
    record_stage(_stage as c_uint);
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_record_stage(stage: c_uint) {
    record_stage(stage);
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
fn record_stage(stage: c_uint) {
    if let Some(count) = STAGE_COUNTS.get(stage as usize) {
        count.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
fn fail_requested_stage(stage: c_uint) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    fail_requested_stage(stage as c_uint)
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_fail_requested(stage: c_uint) -> bool {
    fail_requested_stage(stage)
}

#[cfg(not(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn failure() {
    #[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_failure(_stage: c_uint) {
    failure();
}

fn timekeeper() -> *mut Timekeeper {
    // SAFETY: This helper returns the initialized core timekeeper.
    unsafe { bindings::rust_helper_tk_timekeeper() }
}

fn read_base(raw: bool) -> *mut ReadBase {
    // SAFETY: This helper returns an initialized readout base.
    unsafe { bindings::rust_helper_tk_read_base(raw) }
}

/// Returns nanoseconds from a live readout base.
///
/// # Safety
///
/// `tkr` must point to a readout base protected by the active sequence.
unsafe fn timekeeping_get_ns(tkr: *const ReadBase) -> u64 {
    // SAFETY: The caller supplies a live readout base.
    unsafe { bindings::rust_helper_timekeeping_get_ns(tkr) }
}

fn offset(offs: c_uint) -> i64 {
    // SAFETY: The caller supplies a valid timekeeper offset selector.
    unsafe { bindings::rust_helper_tk_offset(offs) }
}

fn warn_suspended() -> bool {
    // SAFETY: This helper reads initialized suspension state.
    unsafe { bindings::rust_helper_timekeeping_suspended() }
}

/// Converts a timespec to ktime.
///
/// # Safety
///
/// The bound scalar conversion helper must receive a normalized timespec.
unsafe fn timespec_to_ktime(ts: Timespec) -> i64 {
    // SAFETY: This helper performs the bounded scalar conversion.
    unsafe { bindings::rust_helper_tk_timespec_to_ktime(ts) }
}

/// Converts ktime to a normalized timespec.
///
/// # Safety
///
/// The bound scalar conversion helper must receive a finite ktime value.
unsafe fn ktime_to_timespec(kt: i64) -> Timespec {
    // SAFETY: This helper performs the bounded scalar conversion.
    unsafe { bindings::rust_helper_tk_ktime_to_timespec(kt) }
}

/// Stores a normalized timespec.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
unsafe fn set_normalized(ts: *mut Timespec, sec: i64, nsec: i64) {
    // SAFETY: The caller supplies writable timespec storage.
    unsafe { bindings::rust_helper_tk_set_normalized_timespec(ts, sec, nsec) };
}

/// Adds nanoseconds to a timespec.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
unsafe fn add_ns(ts: *mut Timespec, nsec: u64) {
    // SAFETY: The caller supplies writable timespec storage.
    unsafe {
        (*ts).tv_sec = (*ts).tv_sec.wrapping_add((nsec / NSEC_PER_SEC) as i64);
    }
    // SAFETY: The caller supplies writable timespec storage.
    unsafe {
        (*ts).tv_nsec = (*ts).tv_nsec.wrapping_add((nsec % NSEC_PER_SEC) as isize);
    }
}

/// Reads CLOCK_REALTIME into a timespec.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn ktime_get_real_ts64(ts: *mut Timespec) {
    record(Stage::Realtime);
    // SAFETY: This helper emits the original suspended-time warning.
    unsafe { bindings::rust_helper_timekeeping_warn(warn_suspended()) };
    if fail_requested(Stage::Realtime) {
        failure();
        return;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tk = timekeeper();
        // SAFETY: The sequence protects this field.
        let sec = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).xtime_sec)) };
        // SAFETY: The sequence protects the readout base.
        let nsecs = unsafe { timekeeping_get_ns(core::ptr::addr_of!((*tk).tkr_mono)) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            // SAFETY: The caller supplies writable storage.
            unsafe {
                (*ts).tv_sec = sec as i64;
                (*ts).tv_nsec = 0;
                add_ns(ts, nsecs);
            }
            return;
        }
    }
}

/// Reads CLOCK_MONOTONIC.
#[no_mangle]
extern "C" fn ktime_get() -> i64 {
    record(Stage::Monotonic);
    // SAFETY: This helper emits the original suspended-time warning.
    unsafe { bindings::rust_helper_timekeeping_warn(warn_suspended()) };
    if fail_requested(Stage::Monotonic) {
        failure();
        return 0;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tkr = read_base(false);
        // SAFETY: The sequence protects the readout base.
        let base = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tkr).base)) };
        // SAFETY: The sequence protects the readout base.
        let nsecs = unsafe { timekeeping_get_ns(tkr) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            return base.wrapping_add(nsecs as i64);
        }
    }
}

/// Returns the current monotonic clock resolution in nanoseconds.
#[no_mangle]
extern "C" fn ktime_get_resolution_ns() -> u32 {
    record(Stage::Monotonic);
    // SAFETY: This helper emits the original suspended-time warning.
    unsafe { bindings::rust_helper_timekeeping_warn(warn_suspended()) };
    if fail_requested(Stage::Monotonic) {
        failure();
        return 0;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tkr = read_base(false);
        // SAFETY: The sequence protects these fields.
        let resolution = unsafe { (*tkr).mult >> (*tkr).shift };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            return resolution;
        }
    }
}

/// Reads a monotonic time with one selected wall-clock offset.
#[no_mangle]
extern "C" fn ktime_get_with_offset(offs: c_uint) -> i64 {
    record(Stage::Offset);
    // SAFETY: This helper emits the original suspended-time warning.
    unsafe { bindings::rust_helper_timekeeping_warn(warn_suspended()) };
    if fail_requested(Stage::Offset) {
        failure();
        return 0;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tkr = read_base(false);
        // SAFETY: The sequence protects the readout base and offset.
        let base = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tkr).base)) }
            .wrapping_add(offset(offs));
        // SAFETY: The sequence protects the readout base.
        let nsecs = unsafe { timekeeping_get_ns(tkr) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            return base.wrapping_add(nsecs as i64);
        }
    }
}

/// Reads a coarse monotonic time with one selected wall-clock offset.
#[no_mangle]
extern "C" fn ktime_get_coarse_with_offset(offs: c_uint) -> i64 {
    record(Stage::Coarse);
    // SAFETY: This helper emits the original suspended-time warning.
    unsafe { bindings::rust_helper_timekeeping_warn(warn_suspended()) };
    if fail_requested(Stage::Coarse) {
        failure();
        return 0;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tk = timekeeper();
        // SAFETY: The sequence protects the readout base, offset, and coarse value.
        let base = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).tkr_mono.base)) }
            .wrapping_add(offset(offs));
        // SAFETY: The sequence protects the coarse value.
        let nsecs = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).coarse_nsec)) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            return base.wrapping_add(i64::from(nsecs));
        }
    }
}

/// Converts a monotonic time to another wall-clock domain.
#[no_mangle]
extern "C" fn ktime_mono_to_any(tmono: i64, offs: c_uint) -> i64 {
    record(Stage::Offset);
    if fail_requested(Stage::Offset) {
        failure();
        return 0;
    }

    #[cfg(CONFIG_64BIT)]
    {
        tmono.wrapping_add(offset(offs))
    }

    #[cfg(not(CONFIG_64BIT))]
    {
        loop {
            // SAFETY: The helper starts a protected offset read.
            let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
            let conv = tmono.wrapping_add(offset(offs));
            // SAFETY: The helper validates the same sequence.
            if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
                return conv;
            }
        }
    }
}

/// Reads CLOCK_MONOTONIC_RAW.
#[no_mangle]
extern "C" fn ktime_get_raw() -> i64 {
    record(Stage::Raw);
    if fail_requested(Stage::Raw) {
        failure();
        return 0;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tkr = read_base(true);
        // SAFETY: The sequence protects the readout base.
        let base = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tkr).base)) };
        // SAFETY: The sequence protects the readout base.
        let nsecs = unsafe { timekeeping_get_ns(tkr) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            return base.wrapping_add(nsecs as i64);
        }
    }
}

/// Reads CLOCK_MONOTONIC into a timespec.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn ktime_get_ts64(ts: *mut Timespec) {
    record(Stage::Monotonic);
    // SAFETY: This helper emits the original suspended-time warning.
    unsafe { bindings::rust_helper_timekeeping_warn(warn_suspended()) };
    if fail_requested(Stage::Monotonic) {
        failure();
        return;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tk = timekeeper();
        // SAFETY: The sequence protects these fields.
        let sec = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).xtime_sec)) };
        // SAFETY: The sequence protects the monotonic readout base.
        let nsecs = unsafe { timekeeping_get_ns(core::ptr::addr_of!((*tk).tkr_mono)) };
        // SAFETY: The sequence protects this offset.
        let mono =
            unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).wall_to_monotonic)) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            // SAFETY: The caller supplies writable storage.
            unsafe {
                (*ts).tv_sec = sec as i64 + mono.tv_sec;
                (*ts).tv_nsec = 0;
                add_ns(ts, nsecs.wrapping_add(mono.tv_nsec as u64));
            }
            return;
        }
    }
}

/// Returns the CLOCK_MONOTONIC seconds value.
#[no_mangle]
extern "C" fn ktime_get_seconds() -> i64 {
    record(Stage::Seconds);
    // SAFETY: This helper emits the original suspended-time warning.
    unsafe { bindings::rust_helper_timekeeping_warn(warn_suspended()) };
    if fail_requested(Stage::Seconds) {
        failure();
        return 0;
    }
    let tk = timekeeper();
    // SAFETY: The sequence counter does not protect this single word by design.
    unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).ktime_sec)) as i64 }
}

/// Returns the CLOCK_REALTIME seconds value.
#[no_mangle]
extern "C" fn ktime_get_real_seconds() -> i64 {
    record(Stage::Seconds);
    if fail_requested(Stage::Seconds) {
        failure();
        return 0;
    }

    #[cfg(CONFIG_64BIT)]
    {
        // SAFETY: A 64-bit load is atomic on the supported 64-bit targets.
        unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*timekeeper()).xtime_sec)) as i64 }
    }

    #[cfg(not(CONFIG_64BIT))]
    {
        loop {
            // SAFETY: The helper starts a protected timekeeper read.
            let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
            // SAFETY: The sequence protects this 64-bit value.
            let sec =
                unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*timekeeper()).xtime_sec)) };
            // SAFETY: The helper validates the same sequence.
            if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
                return sec as i64;
            }
        }
    }
}

/// Returns an unprotected CLOCK_REALTIME seconds snapshot.
#[no_mangle]
#[link_section = ".noinstr.text"]
extern "C" fn __ktime_get_real_seconds() -> i64 {
    // SAFETY: This helper performs the restricted no-instrument racy load.
    unsafe { bindings::rust_helper_tk_real_seconds() as i64 }
}

/// Reads CLOCK_MONOTONIC_RAW into a timespec.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn ktime_get_raw_ts64(ts: *mut Timespec) {
    record(Stage::Raw);
    if fail_requested(Stage::Raw) {
        failure();
        return;
    }

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tk = timekeeper();
        // SAFETY: The sequence protects these fields.
        let sec = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).raw_sec)) };
        // SAFETY: The sequence protects the raw readout base.
        let nsecs = unsafe { timekeeping_get_ns(core::ptr::addr_of!((*tk).tkr_raw)) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            // SAFETY: The caller supplies writable storage.
            unsafe {
                (*ts).tv_sec = sec as i64;
                (*ts).tv_nsec = 0;
                add_ns(ts, nsecs);
            }
            return;
        }
    }
}

/// Reads the real time at system boot.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn getboottime64(ts: *mut Timespec) {
    record(Stage::Offset);
    if fail_requested(Stage::Offset) {
        failure();
        return;
    }
    let tk = timekeeper();
    // SAFETY: These offsets are published as scalar time values.
    let boot = unsafe {
        core::ptr::read_volatile(core::ptr::addr_of!((*tk).offs_real)).wrapping_sub(
            core::ptr::read_volatile(core::ptr::addr_of!((*tk).offs_boot)),
        )
    };
    // SAFETY: The helper performs the scalar conversion.
    unsafe { *ts = ktime_to_timespec(boot) };
}

/// Reads coarse CLOCK_REALTIME into a timespec.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn ktime_get_coarse_real_ts64(ts: *mut Timespec) {
    record(Stage::Coarse);
    if fail_requested(Stage::Coarse) {
        failure();
        return;
    }
    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        // SAFETY: The sequence protects the coarse time snapshot.
        let now = unsafe { bindings::rust_helper_tk_xtime_coarse() };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            // SAFETY: The caller supplies writable storage.
            unsafe { *ts = now };
            return;
        }
    }
}

/// Reads coarse CLOCK_REALTIME or the multigrain floor, whichever is later.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn ktime_get_coarse_real_ts64_mg(ts: *mut Timespec) {
    record(Stage::Multigrain);
    if fail_requested(Stage::Multigrain) {
        failure();
        return;
    }
    // SAFETY: The helper performs the raw atomic floor read.
    let floor = unsafe { bindings::rust_helper_tk_mg_floor_read() };
    let (mut coarse, offset) = loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        // SAFETY: The sequence protects the coarse snapshot and offset.
        let coarse = unsafe { bindings::rust_helper_tk_xtime_coarse() };
        let offset = offset(bindings::tk_offsets_TK_OFFS_REAL);
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            break (coarse, offset);
        }
    };
    // SAFETY: The helper performs the scalar conversion.
    let current = unsafe { timespec_to_ktime(coarse) };
    let floor_real = floor.wrapping_add(offset);
    if floor_real > current {
        // SAFETY: The helper performs the scalar conversion.
        coarse = unsafe { ktime_to_timespec(floor_real) };
    }
    // SAFETY: The caller supplies writable storage.
    unsafe { *ts = coarse };
}

/// Updates the multigrain floor and returns the selected CLOCK_REALTIME value.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn ktime_get_real_ts64_mg(ts: *mut Timespec) {
    record(Stage::Multigrain);
    if fail_requested(Stage::Multigrain) {
        failure();
        return;
    }
    // SAFETY: The helper performs the raw atomic floor read.
    let mut old = unsafe { bindings::rust_helper_tk_mg_floor_read() };
    let (sec, mono, nsecs, offs) = loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tk = timekeeper();
        // SAFETY: The sequence protects these fields.
        let sec = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).xtime_sec)) };
        // SAFETY: The sequence protects the monotonic readout base.
        let mono = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).tkr_mono.base)) };
        // SAFETY: The sequence protects the monotonic readout base.
        let nsecs = unsafe { timekeeping_get_ns(core::ptr::addr_of!((*tk).tkr_mono)) };
        let offs = offset(bindings::tk_offsets_TK_OFFS_REAL);
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            break (sec, mono, nsecs, offs);
        }
    };

    let mono = mono.wrapping_add(nsecs as i64);
    // SAFETY: The helper performs the atomic compare-and-swap.
    if unsafe { bindings::rust_helper_tk_mg_floor_try_update(&mut old, mono) } {
        // SAFETY: The caller supplies writable storage.
        unsafe {
            (*ts).tv_sec = sec as i64;
            (*ts).tv_nsec = 0;
            add_ns(ts, nsecs);
            bindings::rust_helper_timekeeping_inc_mg_floor_swaps();
        }
    } else {
        // SAFETY: The failed compare-and-swap updated `old` with the published floor.
        unsafe { *ts = ktime_to_timespec(old.wrapping_add(offs)) };
    }
}

/// Reads coarse CLOCK_MONOTONIC into a timespec.
///
/// # Safety
///
/// `ts` must point to writable timespec storage.
#[no_mangle]
unsafe extern "C" fn ktime_get_coarse_ts64(ts: *mut Timespec) {
    record(Stage::Coarse);
    if fail_requested(Stage::Coarse) {
        failure();
        return;
    }
    let (now, mono) = loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tk = timekeeper();
        // SAFETY: The sequence protects the coarse snapshot and offset.
        let now = unsafe { bindings::rust_helper_tk_xtime_coarse() };
        // SAFETY: The sequence protects the monotonic offset.
        let mono =
            unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).wall_to_monotonic)) };
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            break (now, mono);
        }
    };
    // SAFETY: The caller supplies writable storage.
    unsafe {
        set_normalized(
            ts,
            now.tv_sec.wrapping_add(mono.tv_sec),
            now.tv_nsec.wrapping_add(mono.tv_nsec) as i64,
        );
    }
}

/// Returns monotonic time and conditionally refreshes hrtimer wall offsets.
///
/// # Safety
///
/// All output pointers must remain writable for the duration of the call.
#[no_mangle]
unsafe extern "C" fn ktime_get_update_offsets_now(
    cwsseq: *mut u32,
    offs_real: *mut i64,
    offs_boot: *mut i64,
    offs_tai: *mut i64,
) -> i64 {
    record(Stage::Update);
    if fail_requested(Stage::Update) {
        failure();
        return 0;
    }
    // SAFETY: The caller supplies a readable sequence value.
    let original = unsafe { core::ptr::read_volatile(cwsseq) };

    loop {
        // SAFETY: The helper starts a protected timekeeper read.
        let seq = unsafe { bindings::rust_helper_tk_seq_begin() };
        let tk = timekeeper();
        // SAFETY: The sequence protects these fields.
        let mut base = unsafe {
            core::ptr::read_volatile(core::ptr::addr_of!((*tk).tkr_mono.base))
                .wrapping_add(timekeeping_get_ns(core::ptr::addr_of!((*tk).tkr_mono)) as i64)
        };
        // SAFETY: The sequence protects the clock-was-set sequence.
        let current_seq =
            unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).clock_was_set_seq)) };
        // SAFETY: The sequence protects the next leap threshold.
        let next_leap =
            unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).next_leap_ktime)) };
        if original != current_seq {
            // SAFETY: The caller supplies writable output pointers.
            unsafe {
                *cwsseq = current_seq;
                *offs_real = (*tk).offs_real;
                *offs_boot = (*tk).offs_boot;
                *offs_tai = (*tk).__bindgen_anon_1.offs_tai;
            }
        }
        if base >= next_leap {
            // SAFETY: The caller supplies writable output storage.
            unsafe { *offs_real = (*tk).offs_real.wrapping_sub(NSEC_PER_SEC as i64) };
        }
        // SAFETY: The helper validates the same sequence.
        if !unsafe { bindings::rust_helper_tk_seq_retry(seq) } {
            return base;
        }
        base = 0;
    }
}

/// Returns one offset-adjusted synthetic timestamp for focused tests.
#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn timekeeping_read_test_offset_time(base: u64, offs: i64) -> u64 {
    base.wrapping_add(offs as u64)
}

/// Returns the leap-second-adjusted realtime offset for focused tests.
#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn timekeeping_read_test_leap_offset(base: i64, next_leap: i64, offs_real: i64) -> i64 {
    if base >= next_leap {
        offs_real.wrapping_sub(NSEC_PER_SEC as i64)
    } else {
        offs_real
    }
}

/// Returns the later multigrain candidate for focused tests.
#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn timekeeping_read_test_multigrain_pick(
    floor: i64,
    offs: i64,
    coarse: Timespec,
) -> i64 {
    // SAFETY: The helper performs the scalar conversion.
    let current = unsafe { timespec_to_ktime(coarse) };
    let floor_real = floor.wrapping_add(offs);
    if floor_real > current {
        floor_real
    } else {
        current
    }
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
/// Resets focused native counters.
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
/// Returns one focused native stage count.
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_count(stage: c_uint) -> c_uint {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
/// Returns the consumed failure count.
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
/// Arms one focused native failure.
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
/// Exercises every native production read stage.
#[no_mangle]
extern "C" fn rust_timekeeping_read_test_observe_all() {
    let mut ts = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let mut seq = 0;
    let mut real = 0;
    let mut boot = 0;
    let mut tai = 0;

    // SAFETY: The fast readers have no pointer arguments and are initialized.
    unsafe {
        let _ = bindings::ktime_get_mono_fast_ns();
        let _ = bindings::ktime_get_raw_fast_ns();
        let _ = bindings::ktime_get_boot_fast_ns();
        let _ = bindings::ktime_get_tai_fast_ns();
        let _ = bindings::ktime_get_real_fast_ns();
    }
    // SAFETY: `ts` is writable stack storage.
    unsafe { ktime_get_real_ts64(&mut ts) };
    let _ = ktime_get();
    let _ = ktime_get_resolution_ns();
    let _ = ktime_get_with_offset(bindings::tk_offsets_TK_OFFS_REAL);
    let _ = ktime_get_coarse_with_offset(bindings::tk_offsets_TK_OFFS_REAL);
    let _ = ktime_mono_to_any(0, bindings::tk_offsets_TK_OFFS_REAL);
    let _ = ktime_get_raw();
    // SAFETY: `ts` is writable stack storage.
    unsafe { ktime_get_ts64(&mut ts) };
    let _ = ktime_get_seconds();
    let _ = ktime_get_real_seconds();
    // SAFETY: This restricted read has no side effects.
    let _ = __ktime_get_real_seconds();
    // SAFETY: `ts` is writable stack storage.
    unsafe { ktime_get_raw_ts64(&mut ts) };
    // SAFETY: `ts` is writable stack storage.
    unsafe { getboottime64(&mut ts) };
    // SAFETY: `ts` is writable stack storage.
    unsafe { ktime_get_coarse_real_ts64(&mut ts) };
    // SAFETY: `ts` is writable stack storage.
    unsafe { ktime_get_coarse_real_ts64_mg(&mut ts) };
    // SAFETY: `ts` is writable stack storage.
    unsafe { ktime_get_real_ts64_mg(&mut ts) };
    // SAFETY: `ts` is writable stack storage.
    unsafe { ktime_get_coarse_ts64(&mut ts) };
    // SAFETY: All output locations are writable stack storage.
    unsafe { ktime_get_update_offsets_now(&mut seq, &mut real, &mut boot, &mut tai) };
}
