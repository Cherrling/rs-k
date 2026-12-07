// SPDX-License-Identifier: GPL-2.0-only

//! Native buddy block selection state.
//!
//! Rust directly defines `__rmqueue_smallest()` and
//! `find_suitable_fallback()`. Rust owns free-list order search, pageblock
//! claim eligibility, fallback migration-type order, empty-area handling, and
//! the selected page or migration type. C retains the free-area and zone
//! layouts, free-list queries, pageblock order, mobility policy, page-list
//! operations, and trace boundary.

use crate::bindings;
use crate::ffi::{c_int, c_uint};
use macros::export;

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type FreeArea = bindings::free_area;
type Page = bindings::page;
type Zone = bindings::zone;

const FALLBACK_FOUND: c_int = bindings::RUST_BUDDY_BLOCK_SELECTION_FOUND as c_int;
const FALLBACK_EMPTY: c_int = bindings::RUST_BUDDY_BLOCK_SELECTION_EMPTY as c_int;
const FALLBACK_NOCLAIM: c_int = bindings::RUST_BUDDY_BLOCK_SELECTION_NOCLAIM as c_int;

const MIGRATE_UNMOVABLE: c_int = bindings::migratetype_MIGRATE_UNMOVABLE;
const MIGRATE_MOVABLE: c_int = bindings::migratetype_MIGRATE_MOVABLE;
const MIGRATE_RECLAIMABLE: c_int = bindings::migratetype_MIGRATE_RECLAIMABLE;
const MIGRATE_PCPTYPES: c_int = bindings::migratetype_MIGRATE_PCPTYPES;
const MIGRATE_TYPES: c_int = bindings::migratetype_MIGRATE_TYPES;
const NR_PAGE_ORDERS: c_uint = bindings::RUST_BUDDY_BLOCK_SELECTION_NR_PAGE_ORDERS as c_uint;

const FALLBACKS: [[c_int; 2]; 3] = [
    [MIGRATE_RECLAIMABLE, MIGRATE_MOVABLE],
    [MIGRATE_RECLAIMABLE, MIGRATE_UNMOVABLE],
    [MIGRATE_UNMOVABLE, MIGRATE_MOVABLE],
];

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_ENTRY,
    ClaimPolicy = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_CLAIM_POLICY,
    AreaEmpty = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_AREA_EMPTY,
    FallbackSearch = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_FALLBACK_SEARCH,
    Found = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_FOUND,
    NoClaim = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_NOCLAIM,
    Empty = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_EMPTY,
    OrderSearch = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_SEARCH,
    OrderFound = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_FOUND,
    OrderEmpty = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_EMPTY,
    PageDetach = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_PAGE_DETACH,
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_BUDDY_BLOCK_SELECTION_STAGE_COUNT as usize;
#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

fn should_try_claim_block(
    order: c_uint,
    start_mt: c_int,
    page_order: c_uint,
    mobility_disabled: bool,
) -> bool {
    if order >= page_order || order >= page_order / 2 {
        return true;
    }

    if start_mt == MIGRATE_UNMOVABLE || start_mt == MIGRATE_RECLAIMABLE {
        return true;
    }

    mobility_disabled
}

fn select_free_page<F>(
    start_order: c_uint,
    end_order: c_uint,
    mut lookup: F,
) -> Option<(c_uint, *mut Page)>
where
    F: FnMut(c_uint) -> *mut Page,
{
    if start_order >= end_order || end_order > NR_PAGE_ORDERS {
        record(Stage::OrderEmpty);
        return None;
    }

    for current_order in start_order..end_order {
        record(Stage::OrderSearch);
        if injected_failure(Stage::OrderSearch) {
            record(Stage::OrderEmpty);
            return None;
        }

        let page = lookup(current_order);
        if !page.is_null() {
            record(Stage::OrderFound);
            return Some((current_order, page));
        }
    }

    record(Stage::OrderEmpty);
    None
}

/// Removes the smallest available page from one migration-type free list.
///
/// # Safety
///
/// `zone` must remain live and `order` must be less than `NR_PAGE_ORDERS`.
/// The zone lock must be held.
#[export]
unsafe extern "C" fn __rmqueue_smallest(
    zone: *mut Zone,
    order: c_uint,
    migratetype: c_int,
) -> *mut Page {
    if zone.is_null() || order >= NR_PAGE_ORDERS || !(0..MIGRATE_TYPES).contains(&migratetype) {
        return core::ptr::null_mut();
    }

    // SAFETY: The caller guarantees a live zone and holds the zone lock.
    let selection = unsafe {
        select_free_page(order, NR_PAGE_ORDERS, |current_order| {
            bindings::rust_helper_buddy_page_from_zone(zone, current_order, migratetype)
        })
    };
    let Some((current_order, page)) = selection else {
        return core::ptr::null_mut();
    };

    record(Stage::PageDetach);
    // SAFETY: The helper performs the original free-list removal and expansion.
    unsafe {
        bindings::rust_helper_buddy_page_del_and_expand(
            zone,
            page,
            order,
            current_order,
            migratetype,
        );
        bindings::rust_helper_buddy_trace_zone_locked(page, order, migratetype);
    }
    page
}

/// Selects a fallback migration type for one free area.
///
/// # Safety
///
/// `area` must remain live for the duration of the call. `mt_out`, when not
/// null, must point to writable storage.
#[export]
unsafe extern "C" fn find_suitable_fallback(
    area: *mut FreeArea,
    order: c_uint,
    migratetype: c_int,
    claimable: bool,
    mt_out: *mut c_int,
) -> c_int {
    record(Stage::Entry);

    if area.is_null() || !(0..MIGRATE_PCPTYPES).contains(&migratetype) {
        record(Stage::Empty);
        return FALLBACK_EMPTY;
    }

    if claimable {
        record(Stage::ClaimPolicy);
        // SAFETY: The helpers only read allocator policy state.
        let pageblock_order = unsafe { bindings::rust_helper_buddy_pageblock_order() };
        // SAFETY: The helper only reads allocator policy state.
        let mobility_disabled = unsafe { bindings::rust_helper_buddy_mobility_disabled() };
        if !should_try_claim_block(order, migratetype, pageblock_order, mobility_disabled) {
            record(Stage::NoClaim);
            return FALLBACK_NOCLAIM;
        }
        if injected_failure(Stage::ClaimPolicy) {
            record(Stage::NoClaim);
            return FALLBACK_NOCLAIM;
        }
    }

    record(Stage::AreaEmpty);
    // SAFETY: The caller guarantees a live free area.
    if injected_failure(Stage::AreaEmpty) || unsafe { (*area).nr_free == 0 } {
        record(Stage::Empty);
        return FALLBACK_EMPTY;
    }

    for fallback_mt in FALLBACKS[migratetype as usize] {
        record(Stage::FallbackSearch);
        if injected_failure(Stage::FallbackSearch) {
            record(Stage::Empty);
            return FALLBACK_EMPTY;
        }

        // SAFETY: The caller guarantees a live free area.
        if !unsafe { bindings::rust_helper_buddy_free_area_empty(area, fallback_mt) } {
            if !mt_out.is_null() {
                // SAFETY: The caller guarantees writable output storage.
                unsafe { *mt_out = fallback_mt };
            }
            record(Stage::Found);
            return FALLBACK_FOUND;
        }
    }

    record(Stage::Empty);
    FALLBACK_EMPTY
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_block_selection_test_should_claim(
    order: c_uint,
    start_mt: c_int,
    page_order: c_uint,
    mobility_disabled: bool,
) -> bool {
    should_try_claim_block(order, start_mt, page_order, mobility_disabled)
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
#[export]
/// Finds the first non-empty order in a test free-area array.
///
/// # Safety
///
/// `areas` must point to `nr_orders` live free areas.
unsafe extern "C" fn rust_buddy_block_selection_test_find_order(
    areas: *mut FreeArea,
    start_order: c_uint,
    nr_orders: c_uint,
    migratetype: c_int,
) -> c_int {
    if areas.is_null() || nr_orders > NR_PAGE_ORDERS || !(0..MIGRATE_TYPES).contains(&migratetype) {
        return -1;
    }

    // SAFETY: The caller supplies `nr_orders` live free areas.
    let selection = unsafe {
        select_free_page(start_order, nr_orders, |current_order| {
            let area = areas.add(current_order as usize);
            if bindings::rust_helper_buddy_free_area_empty(area, migratetype) {
                core::ptr::null_mut()
            } else {
                // Only the nullness of this test sentinel is observed.
                core::ptr::dangling_mut::<Page>()
            }
        })
    };

    selection
        .map(|(current_order, _)| current_order as c_int)
        .unwrap_or(-1)
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_block_selection_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_block_selection_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_block_selection_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_block_selection_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}
