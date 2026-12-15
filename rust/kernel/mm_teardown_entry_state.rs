// SPDX-License-Identifier: GPL-2.0

//! Direct production entry for final address-space teardown.
//!
//! Rust owns the `__mmput()` symbol, final-reference precondition, teardown
//! ordering, conditional cleanup, and final `mmdrop()` decision. The existing
//! teardown module retains the subsystem and primitive calls.

use crate::bindings;
use crate::mm_teardown as mm_teardown_impl;
#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Mm = bindings::mm_struct;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 1,
    Complete = 2,
}

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 2;

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize - 1].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(stage as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST))]
    let _ = stage;

    false
}

/// Performs final address-space teardown through the direct Rust entry.
///
/// # Safety
///
/// `mm` must have no `mm_users`, the caller must own the final user
/// reference, and the synchronous call must occur in sleepable context.
pub(crate) unsafe fn run(mm: *mut Mm) {
    record(Stage::Entry);

    if inject_failure(Stage::Entry) {
        return;
    }

    // SAFETY: The caller transferred the final user reference and supplies a
    // live address space whose teardown sequence must finish.
    unsafe { mm_teardown_impl::run(mm) };
    record(Stage::Complete);
}

/// Finalizes one address space after its last user reference is released.
///
/// # Safety
///
/// The same requirements as [`run`] apply.
#[export]
unsafe extern "C" fn __mmput(mm: *mut Mm) {
    // SAFETY: The caller upholds the final-reference and context contracts.
    unsafe { run(mm) };
}

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mm_teardown_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mm_teardown_state_test_fail_next(stage: u32) {
    FAIL_NEXT.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mm_teardown_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_MM_TEARDOWN_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mm_teardown_state_test_count(stage: u32) -> u32 {
    let Some(index) = (stage as usize).checked_sub(1) else {
        return 0;
    };

    STAGE_COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
