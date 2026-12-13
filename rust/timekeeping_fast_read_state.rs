// SPDX-License-Identifier: GPL-2.0-only

//! NMI-safe native timekeeping readers.
//!
//! This crate is compiled without ftrace call sites. The fast readers retain the
//! original `notrace` contract while Rust owns latch retry and readout selection.

#![no_std]

use core::ffi::c_uint;

type Timekeeper = bindings::timekeeper;
type ReadBase = bindings::tk_read_base;

#[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
extern "C" {
    fn rust_timekeeping_read_test_record_stage(stage: c_uint);
    fn rust_timekeeping_read_test_fail_requested(stage: c_uint) -> bool;
    fn rust_timekeeping_read_test_failure(stage: c_uint);
}

fn record(_stage: c_uint) {
    #[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
    // SAFETY: The kernel crate provides the focused test observer.
    unsafe {
        rust_timekeeping_read_test_record_stage(_stage);
    }
}

fn fail_requested(_stage: c_uint) -> bool {
    #[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
    // SAFETY: The kernel crate provides the focused failure selector.
    unsafe {
        return rust_timekeeping_read_test_fail_requested(_stage);
    }

    #[cfg(not(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST))]
    false
}

fn failure(_stage: c_uint) {
    #[cfg(CONFIG_TIMEKEEPING_READ_STATE_KUNIT_TEST)]
    // SAFETY: The kernel crate provides the focused failure counter.
    unsafe {
        rust_timekeeping_read_test_failure(_stage);
    }
}

fn timekeeper() -> *mut Timekeeper {
    // SAFETY: This helper returns the initialized core timekeeper.
    unsafe { bindings::rust_helper_tk_timekeeper() }
}

fn fast_base(raw_clock: bool, seq: c_uint) -> *mut ReadBase {
    // SAFETY: This helper indexes the latch-published readout pair.
    unsafe { bindings::rust_helper_tk_fast_base(raw_clock, seq) }
}

/// Returns nanoseconds from a live readout base.
///
/// # Safety
///
/// `tkr` must point to a readout base protected by the active latch sequence.
unsafe fn timekeeping_get_ns(tkr: *const ReadBase) -> u64 {
    // SAFETY: The caller supplies a live readout base.
    unsafe { bindings::rust_helper_timekeeping_get_ns(tkr) }
}

fn fast_ns(raw_clock: bool, realtime: bool) -> u64 {
    loop {
        // SAFETY: The helper acquires a consistent latch read sequence.
        let seq = unsafe { bindings::rust_helper_tk_fast_seq_begin(raw_clock, realtime) };
        let tkr = fast_base(raw_clock, seq);
        let base = if realtime {
            // SAFETY: The latch protects the published field.
            unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tkr).base_real)) }
        } else {
            // SAFETY: The latch protects the published field.
            unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tkr).base)) as u64 }
        };
        // SAFETY: The latch protects the readout base.
        let nsecs = unsafe { timekeeping_get_ns(tkr) };
        // SAFETY: This helper validates the same latch sequence.
        if !unsafe { bindings::rust_helper_tk_fast_seq_retry(raw_clock, realtime, seq) } {
            return base.wrapping_add(nsecs);
        }
    }
}

/// Reads CLOCK_MONOTONIC through the NMI-safe fast timekeeper.
#[no_mangle]
extern "C" fn ktime_get_mono_fast_ns() -> u64 {
    record(0);
    if fail_requested(0) {
        failure(0);
        return 0;
    }
    fast_ns(false, false)
}

/// Reads CLOCK_MONOTONIC_RAW through the NMI-safe fast timekeeper.
#[no_mangle]
extern "C" fn ktime_get_raw_fast_ns() -> u64 {
    record(0);
    if fail_requested(0) {
        failure(0);
        return 0;
    }
    fast_ns(true, false)
}

/// Reads CLOCK_BOOTTIME with the NMI-safe monotonic reader.
#[no_mangle]
extern "C" fn ktime_get_boot_fast_ns() -> u64 {
    record(0);
    if fail_requested(0) {
        failure(0);
        return 0;
    }
    // SAFETY: The core timekeeper remains initialized for the read.
    let offs = unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*timekeeper()).offs_boot)) };
    fast_ns(false, false).wrapping_add(offs as u64)
}

/// Reads CLOCK_TAI with the NMI-safe monotonic reader.
#[no_mangle]
extern "C" fn ktime_get_tai_fast_ns() -> u64 {
    record(0);
    if fail_requested(0) {
        failure(0);
        return 0;
    }
    let tk = timekeeper();
    // SAFETY: The union starts at the TAI offset in the core timekeeper.
    let offs =
        unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*tk).__bindgen_anon_1.offs_tai)) };
    fast_ns(false, false).wrapping_add(offs as u64)
}

/// Reads CLOCK_REALTIME through the NMI-safe fast timekeeper.
#[no_mangle]
extern "C" fn ktime_get_real_fast_ns() -> u64 {
    record(0);
    if fail_requested(0) {
        failure(0);
        return 0;
    }
    fast_ns(false, true)
}
