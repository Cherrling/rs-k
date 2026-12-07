// SPDX-License-Identifier: GPL-2.0-only

//! Native zone watermark state.
//!
//! Rust directly defines `__zone_watermark_ok()`, `zone_watermark_ok()`, and
//! `zone_watermark_fast()`. Rust owns unusable-page accounting, reserve
//! admission order, low-memory protection, suitable-order selection,
//! CMA/HIGHATOMIC/OOM policy, fast-path clamping, and watermark-boost
//! exceptions.
//!
//! C retains the zone and free-area layouts, zone statistics, atomic
//! highatomic reads, free-list queries, and the complete fallback
//! implementation.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint, c_ulong};
use core::cmp::min;
use macros::export;

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Zone = bindings::zone;

const WMARK_MIN: usize = bindings::zone_watermarks_WMARK_MIN as usize;
const MIGRATE_PCPTYPES: c_int = bindings::migratetype_MIGRATE_PCPTYPES;
const MIGRATE_HIGHATOMIC: c_int = bindings::migratetype_MIGRATE_HIGHATOMIC;
const NR_PAGE_ORDERS: c_uint = bindings::RUST_ZONE_WATERMARK_NR_PAGE_ORDERS as c_uint;

const ALLOC_WMARK_MIN: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_WMARK_MIN as c_uint;
const ALLOC_WMARK_MASK: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_WMARK_MASK as c_uint;
const ALLOC_OOM: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_OOM as c_uint;
const ALLOC_NON_BLOCK: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_NON_BLOCK as c_uint;
const ALLOC_MIN_RESERVE: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_MIN_RESERVE as c_uint;
#[cfg(CONFIG_CMA)]
const ALLOC_CMA: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_CMA as c_uint;
const ALLOC_HIGHATOMIC: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_HIGHATOMIC as c_uint;
const ALLOC_RESERVES: c_uint = bindings::RUST_ZONE_WATERMARK_ALLOC_RESERVES as c_uint;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = bindings::RUST_ZONE_WATERMARK_STAGE_ENTRY,
    UnusableFree = bindings::RUST_ZONE_WATERMARK_STAGE_UNUSABLE_FREE,
    ReserveAdjust = bindings::RUST_ZONE_WATERMARK_STAGE_RESERVE_ADJUST,
    BaseCheck = bindings::RUST_ZONE_WATERMARK_STAGE_BASE_CHECK,
    OrderZero = bindings::RUST_ZONE_WATERMARK_STAGE_ORDER_ZERO,
    AreaCheck = bindings::RUST_ZONE_WATERMARK_STAGE_AREA_CHECK,
    #[cfg(CONFIG_CMA)]
    CmaArea = bindings::RUST_ZONE_WATERMARK_STAGE_CMA_AREA,
    HighatomicArea = bindings::RUST_ZONE_WATERMARK_STAGE_HIGHATOMIC_AREA,
    SuitableOrder = bindings::RUST_ZONE_WATERMARK_STAGE_SUITABLE_ORDER,
    FastEntry = bindings::RUST_ZONE_WATERMARK_STAGE_FAST_ENTRY,
    FastCheck = bindings::RUST_ZONE_WATERMARK_STAGE_FAST_CHECK,
    FastResult = bindings::RUST_ZONE_WATERMARK_STAGE_FAST_RESULT,
    BoostCheck = bindings::RUST_ZONE_WATERMARK_STAGE_BOOST_CHECK,
}

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_ZONE_WATERMARK_STAGE_COUNT as usize;
#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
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
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

fn state_is_valid(zone: *const Zone, order: c_uint, highest_zoneidx: c_int) -> bool {
    if zone.is_null() || order >= NR_PAGE_ORDERS || highest_zoneidx < 0 {
        return false;
    }

    // SAFETY: `zone` is non-null and `lowmem_reserve` has a fixed length.
    (highest_zoneidx as usize) < unsafe { (*zone).lowmem_reserve.len() }
}

/// Computes free pages that the request cannot consume.
///
/// # Safety
///
/// `zone` must remain live and `order` must be less than `NR_PAGE_ORDERS`.
unsafe fn unusable_free(zone: *mut Zone, order: c_uint, alloc_flags: c_uint) -> c_long {
    record(Stage::UnusableFree);
    let mut unusable = ((1 as c_long) << order) - 1;

    if alloc_flags & ALLOC_RESERVES == 0 {
        // SAFETY: The caller guarantees a live zone.
        unusable += unsafe { bindings::rust_helper_zone_watermark_highatomic_free(zone) } as c_long;
    }

    #[cfg(CONFIG_CMA)]
    if alloc_flags & ALLOC_CMA == 0 {
        // SAFETY: The caller guarantees a live zone.
        unusable += unsafe { bindings::rust_helper_zone_watermark_free_cma_pages(zone) };
    }

    unusable
}

/// Applies reserve flags to the minimum watermark.
fn reserve_mark(mut min: c_long, alloc_flags: c_uint) -> c_long {
    record(Stage::ReserveAdjust);
    if alloc_flags & ALLOC_MIN_RESERVE != 0 {
        min -= min / 2;
        if alloc_flags & ALLOC_NON_BLOCK != 0 {
            min -= min / 4;
        }
    }
    if alloc_flags & ALLOC_OOM != 0 {
        min -= min / 2;
    }
    min
}

/// Checks whether a suitable free area exists for a high-order request.
///
/// # Safety
///
/// `zone` must remain live and the request indices must be valid.
unsafe fn suitable_area(zone: *mut Zone, order: c_uint, alloc_flags: c_uint) -> bool {
    for candidate in order..NR_PAGE_ORDERS {
        // SAFETY: The caller bounds `candidate` by `NR_PAGE_ORDERS`.
        let area = unsafe { &(*zone).free_area[candidate as usize] };
        if area.nr_free == 0 {
            continue;
        }

        for migratetype in 0..MIGRATE_PCPTYPES {
            record(Stage::AreaCheck);
            if injected_failure(Stage::AreaCheck) {
                return false;
            }
            // SAFETY: The caller guarantees a live zone and valid indices.
            if !unsafe {
                bindings::rust_helper_zone_watermark_free_area_empty(zone, candidate, migratetype)
            } {
                record(Stage::SuitableOrder);
                return true;
            }
        }

        #[cfg(CONFIG_CMA)]
        if alloc_flags & ALLOC_CMA != 0 {
            record(Stage::CmaArea);
            if injected_failure(Stage::CmaArea) {
                return false;
            }
            // SAFETY: The caller guarantees a live zone and CMA is enabled.
            if !unsafe {
                bindings::rust_helper_zone_watermark_free_area_empty(
                    zone,
                    candidate,
                    bindings::migratetype_MIGRATE_CMA,
                )
            } {
                record(Stage::SuitableOrder);
                return true;
            }
        }

        if alloc_flags & (ALLOC_HIGHATOMIC | ALLOC_OOM) != 0 {
            record(Stage::HighatomicArea);
            if injected_failure(Stage::HighatomicArea) {
                return false;
            }
            // SAFETY: The caller guarantees a live zone and valid indices.
            if !unsafe {
                bindings::rust_helper_zone_watermark_free_area_empty(
                    zone,
                    candidate,
                    MIGRATE_HIGHATOMIC,
                )
            } {
                record(Stage::SuitableOrder);
                return true;
            }
        }
    }

    false
}

/// Runs the common watermark state machine after free-page selection.
///
/// # Safety
///
/// `zone` must remain live and the request indices must be valid.
unsafe fn watermark_check(
    zone: *mut Zone,
    order: c_uint,
    mark: c_ulong,
    highest_zoneidx: c_int,
    alloc_flags: c_uint,
    free_pages: c_long,
) -> bool {
    // SAFETY: The caller supplies a valid order and live zone.
    let unusable = unsafe { unusable_free(zone, order, alloc_flags) };
    if injected_failure(Stage::UnusableFree) {
        return false;
    }
    let free_pages = free_pages.wrapping_sub(unusable);
    let min = if alloc_flags & ALLOC_RESERVES != 0 {
        let min = reserve_mark(mark as c_long, alloc_flags);
        if injected_failure(Stage::ReserveAdjust) {
            return false;
        }
        min
    } else {
        mark as c_long
    };

    record(Stage::BaseCheck);
    if injected_failure(Stage::BaseCheck) {
        return false;
    }
    // SAFETY: `state_is_valid()` bounded `highest_zoneidx`.
    let reserve = unsafe { (*zone).lowmem_reserve[highest_zoneidx as usize] };
    if free_pages <= min.wrapping_add(reserve) {
        return false;
    }

    if order == 0 {
        record(Stage::OrderZero);
        return true;
    }

    // SAFETY: The caller supplied valid state.
    unsafe { suitable_area(zone, order, alloc_flags) }
}

/// Checks a zone watermark with an explicitly supplied free-page count.
///
/// # Safety
///
/// `zone` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn __zone_watermark_ok(
    zone: *mut Zone,
    order: c_uint,
    mark: c_ulong,
    highest_zoneidx: c_int,
    alloc_flags: c_uint,
    free_pages: c_long,
) -> bool {
    record(Stage::Entry);
    if !state_is_valid(zone, order, highest_zoneidx) {
        return false;
    }

    // SAFETY: The caller guarantees a live zone and valid request state.
    unsafe { watermark_check(zone, order, mark, highest_zoneidx, alloc_flags, free_pages) }
}

/// Checks a zone watermark from the current free-page state.
///
/// # Safety
///
/// `zone` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn zone_watermark_ok(
    zone: *mut Zone,
    order: c_uint,
    mark: c_ulong,
    highest_zoneidx: c_int,
    alloc_flags: c_uint,
) -> bool {
    record(Stage::Entry);
    if !state_is_valid(zone, order, highest_zoneidx) {
        return false;
    }

    // SAFETY: The caller guarantees a live zone.
    let free_pages = unsafe { bindings::rust_helper_zone_watermark_free_pages(zone) };
    // SAFETY: The same live zone and valid request state are supplied.
    unsafe { watermark_check(zone, order, mark, highest_zoneidx, alloc_flags, free_pages) }
}

/// Checks the order-zero fast path before the full watermark state machine.
///
/// # Safety
///
/// `zone` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn zone_watermark_fast(
    zone: *mut Zone,
    order: c_uint,
    mark: c_ulong,
    highest_zoneidx: c_int,
    alloc_flags: c_uint,
    _gfp_mask: bindings::gfp_t,
) -> bool {
    record(Stage::FastEntry);
    if !state_is_valid(zone, order, highest_zoneidx) {
        return false;
    }

    // SAFETY: The caller guarantees a live zone.
    let free_pages = unsafe { bindings::rust_helper_zone_watermark_free_pages(zone) };

    if order == 0 {
        record(Stage::FastCheck);
        // SAFETY: Order zero and a live zone are valid inputs.
        let reserved = unsafe { unusable_free(zone, 0, alloc_flags) };
        if injected_failure(Stage::UnusableFree) {
            return false;
        }
        let usable_free = free_pages.wrapping_sub(min(free_pages, reserved));
        // SAFETY: `state_is_valid()` bounded `highest_zoneidx`.
        let reserve = unsafe { (*zone).lowmem_reserve[highest_zoneidx as usize] };
        if usable_free > (mark as c_long).wrapping_add(reserve) {
            record(Stage::FastResult);
            return !injected_failure(Stage::FastResult);
        }
    }

    // SAFETY: The caller guarantees a live zone and valid request state.
    if unsafe { watermark_check(zone, order, mark, highest_zoneidx, alloc_flags, free_pages) } {
        return true;
    }

    // SAFETY: The caller guarantees a live zone.
    let boosted = unsafe {
        order == 0
            && alloc_flags & ALLOC_MIN_RESERVE != 0
            && (*zone).watermark_boost != 0
            && alloc_flags & ALLOC_WMARK_MASK == ALLOC_WMARK_MIN
    };
    if boosted {
        record(Stage::BoostCheck);
        if injected_failure(Stage::BoostCheck) {
            return false;
        }
        // SAFETY: The caller guarantees a live zone.
        let min_mark = unsafe { (*zone)._watermark[WMARK_MIN] };
        // SAFETY: The same live zone and valid request state are supplied.
        return unsafe {
            watermark_check(
                zone,
                order,
                min_mark,
                highest_zoneidx,
                alloc_flags,
                free_pages,
            )
        };
    }

    false
}

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_zone_watermark_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_zone_watermark_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_zone_watermark_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_zone_watermark_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}
