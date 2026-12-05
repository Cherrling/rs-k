// SPDX-License-Identifier: GPL-2.0-only

//! Native address-space flag state.
//!
//! Rust directly defines `mm_flags_test()`, `mm_flags_test_and_set()`,
//! `mm_flags_test_and_clear()`, `mm_flags_set()`, `mm_flags_clear()`, and
//! `mm_flags_clear_all()`. It owns flag transitions, atomic exchange
//! decisions, word clearing, and final publication order. C retains the
//! `mm_struct` layout, private bitmap storage, architecture bit operations,
//! instrumentation, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::ptr;
use macros::export;

#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Mm = bindings::mm_struct;
type Word = c_ulong;

const BITS: usize = bindings::BITS_PER_LONG as usize;
const WORDS: usize = bindings::NUM_MM_FLAG_BITS as usize / BITS;

const _: () = assert!(
    bindings::NUM_MM_FLAG_BITS as usize % BITS == 0,
    "MM flag bitmap must contain complete words",
);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    TestEntry = 0,
    TestReturn = 1,
    TestAndSetEntry = 2,
    TestAndSetReturn = 3,
    SetEntry = 4,
    SetReturn = 5,
    ClearEntry = 6,
    ClearReturn = 7,
    TestAndClearEntry = 8,
    TestAndClearReturn = 9,
    ClearAllEntry = 10,
    ClearAllReturn = 11,
}

#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 12;
#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST))]
    let _ = stage;
}

/// Returns the mutable address-space flag bitmap.
///
/// # Safety
///
/// `mm` must remain writable and live for the duration of the returned
/// pointer's use.
unsafe fn bitmap(mm: *mut Mm) -> *mut Word {
    // SAFETY: The caller provides writable live mm storage.
    unsafe { bindings::mm_flags_bitmap(mm) }
}

/// Returns the immutable address-space flag bitmap.
///
/// # Safety
///
/// `mm` must remain live for the duration of the returned pointer's use.
unsafe fn bitmap_const(mm: *const Mm) -> *const Word {
    // SAFETY: The caller provides live mm storage.
    unsafe { bindings::mm_flags_bitmap_const(mm) }
}

/// Tests one address-space flag.
///
/// # Safety
///
/// `mm` must point to live `struct mm_struct` storage.
#[export]
unsafe extern "C" fn mm_flags_test(flag: c_int, mm: *const Mm) -> bool {
    record(Stage::TestEntry);
    // SAFETY: The caller supplies live mm storage and a valid flag index.
    let result = unsafe { bindings::test_bit(flag as c_ulong, bitmap_const(mm)) };
    record(Stage::TestReturn);
    result
}

/// Sets one address-space flag and returns its previous state.
///
/// # Safety
///
/// `mm` must point to live `struct mm_struct` storage.
#[export]
unsafe extern "C" fn mm_flags_test_and_set(flag: c_int, mm: *mut Mm) -> bool {
    record(Stage::TestAndSetEntry);
    // SAFETY: The caller supplies live mm storage and a valid flag index.
    let result = unsafe { bindings::test_and_set_bit(flag as c_ulong, bitmap(mm)) };
    record(Stage::TestAndSetReturn);
    result
}

/// Clears one address-space flag and returns its previous state.
///
/// # Safety
///
/// `mm` must point to live `struct mm_struct` storage.
#[export]
unsafe extern "C" fn mm_flags_test_and_clear(flag: c_int, mm: *mut Mm) -> bool {
    record(Stage::TestAndClearEntry);
    // SAFETY: The caller supplies live mm storage and a valid flag index.
    let result = unsafe { bindings::test_and_clear_bit(flag as c_ulong, bitmap(mm)) };
    record(Stage::TestAndClearReturn);
    result
}

/// Sets one address-space flag.
///
/// # Safety
///
/// `mm` must point to live `struct mm_struct` storage.
#[export]
unsafe extern "C" fn mm_flags_set(flag: c_int, mm: *mut Mm) {
    record(Stage::SetEntry);
    // SAFETY: The caller supplies live mm storage and a valid flag index.
    unsafe { bindings::set_bit(flag as c_ulong, bitmap(mm)) };
    record(Stage::SetReturn);
}

/// Clears one address-space flag.
///
/// # Safety
///
/// `mm` must point to live `struct mm_struct` storage.
#[export]
unsafe extern "C" fn mm_flags_clear(flag: c_int, mm: *mut Mm) {
    record(Stage::ClearEntry);
    // SAFETY: The caller supplies live mm storage and a valid flag index.
    unsafe { bindings::clear_bit(flag as c_ulong, bitmap(mm)) };
    record(Stage::ClearReturn);
}

/// Clears every address-space flag.
///
/// # Safety
///
/// `mm` must point to live writable `struct mm_struct` storage.
#[export]
unsafe extern "C" fn mm_flags_clear_all(mm: *mut Mm) {
    record(Stage::ClearAllEntry);
    // SAFETY: The caller provides writable live mm storage. The helper
    // returns the complete private flag bitmap.
    let words = unsafe { bitmap(mm) };
    for index in 0..WORDS {
        // SAFETY: The loop bound matches the complete bitmap storage.
        unsafe { ptr::write_volatile(words.add(index), 0) };
    }
    record(Stage::ClearAllReturn);
}

#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mm_lifetime_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mm_lifetime_state_test_count(stage: u32) -> u32 {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }

    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mm_lifetime_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_MM_LIFETIME_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mm_lifetime_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}
