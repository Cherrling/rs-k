// SPDX-License-Identifier: GPL-2.0-only

//! Native per-CPU page-list free, drain, and allocation state.
//!
//! Rust directly defines the production page-list bulk drain, free commit,
//! and allocation pop helpers. Rust owns high-watermark, reclaim, consecutive
//! free, batch, refill, list rotation, and retry decisions.
//!
//! C retains the page, zone, and per-CPU page layout, page-list locks and
//! pinning, buddy allocation, page preparation and checking, list primitives,
//! VM events, tracepoints, watermarks, kswapd recovery, and the complete
//! fallback implementation.

use crate::bindings;
use core::cmp::{max, min};
use core::ffi::{c_int, c_uint};
use core::ptr;
use macros::export;

type Page = bindings::page;
type Pcp = bindings::per_cpu_pages;
type ListHead = bindings::list_head;
type Zone = bindings::zone;

const FPI_NOLOCK: c_int = bindings::RUST_PCP_FPI_NOLOCK as c_int;
const ALLOC_HIGHATOMIC: c_uint = bindings::RUST_PCP_ALLOC_HIGHATOMIC as c_uint;
const LIST_COUNT: c_int = bindings::RUST_PCP_LIST_COUNT as c_int;
const PREV_FREE_HIGH_ORDER: u8 = bindings::RUST_PCP_FLAG_PREV_FREE_HIGH_ORDER as u8;
const FREE_HIGH_BATCH: u8 = bindings::RUST_PCP_FLAG_FREE_HIGH_BATCH as u8;
const BATCH_SCALE: c_int = bindings::CONFIG_PCP_BATCH_SCALE_MAX as c_int;
const COSTLY_ORDER: c_uint = bindings::PAGE_ALLOC_COSTLY_ORDER;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    FreeEntry = 0,
    FreeBatch = 1,
    FreeAdd = 2,
    FreeHigh = 3,
    FreeBelowHigh = 4,
    FreeReclaim = 5,
    FreeDecision = 6,
    FreeDrain = 7,
    FreeDone = 8,
    BulkEntry = 9,
    BulkList = 10,
    BulkPage = 11,
    BulkFree = 12,
    BulkDone = 13,
    AllocEntry = 14,
    AllocEmpty = 15,
    AllocBatch = 16,
    AllocBulk = 17,
    AllocPop = 18,
    AllocCheck = 19,
    AllocRetry = 20,
    AllocDone = 21,
}

#[cfg(CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST)]
const STAGE_COUNT: usize = 22;

#[cfg(CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

fn record(stage: Stage) {
    #[cfg(CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
}

/// Resets native per-CPU page lifecycle counters.
#[cfg(CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pcp_page_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

/// Returns one native per-CPU page lifecycle stage counter.
#[cfg(CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_pcp_page_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Selects the number of pages to free from one over-high PCP.
///
/// # Safety
///
/// `pcp` must remain locked for the duration of this decision.
unsafe fn nr_pcp_free(pcp: *mut Pcp, batch: c_int, high: c_int, free_high: bool) -> c_int {
    // SAFETY: The caller holds the PCP lock.
    let count = unsafe { (*pcp).count };
    if free_high {
        return min(count, batch << BATCH_SCALE);
    }
    if high < batch {
        return 1;
    }

    let min_nr_free = batch;
    let max_nr_free = high - batch;
    // SAFETY: The caller holds the PCP lock.
    let free_count = unsafe { c_int::from((*pcp).free_count) };
    free_count.clamp(min_nr_free, max_nr_free)
}

/// Produces the current PCP high watermark and reclaim policy.
///
/// # Safety
///
/// `pcp` and `zone` must remain live, and `pcp` must remain locked.
unsafe fn nr_pcp_high(pcp: *mut Pcp, zone: *mut Zone, batch: c_int, free_high: bool) -> c_int {
    // SAFETY: The caller holds the PCP lock.
    let high_min = unsafe { (*pcp).high_min };
    // SAFETY: The caller holds the PCP lock.
    let high_max = unsafe { (*pcp).high_max };
    // SAFETY: The caller holds the PCP lock.
    let mut high = unsafe {
        let high = (*pcp).high.clamp(high_min, high_max);
        (*pcp).high = high;
        high
    };

    if high == 0 {
        return 0;
    }
    if free_high {
        // SAFETY: The caller holds the PCP lock.
        unsafe {
            (*pcp).high = max(high - (batch << BATCH_SCALE), high_min);
        }
        return 0;
    }

    // SAFETY: The caller guarantees a live zone.
    if unsafe { bindings::rust_helper_pcp_zone_reclaim_active(zone) } {
        // SAFETY: The caller holds the PCP lock.
        let free_count = unsafe { max(c_int::from((*pcp).free_count), batch) };
        // SAFETY: The caller holds the PCP lock.
        unsafe {
            (*pcp).high = max(high - free_count, high_min);
        }
        // SAFETY: The caller holds the PCP lock.
        return min(batch << 2, unsafe { (*pcp).high });
    }
    if high_min == high_max {
        return high;
    }
    // SAFETY: The caller guarantees a live zone.
    if unsafe { bindings::rust_helper_pcp_zone_below_high(zone) } {
        // SAFETY: The caller holds the PCP lock.
        let free_count = unsafe { max(c_int::from((*pcp).free_count), batch) };
        // SAFETY: The caller holds the PCP lock.
        unsafe {
            (*pcp).high = max(high - free_count, high_min);
            high = max((*pcp).count, high_min);
        }
    // SAFETY: The caller holds the PCP lock.
    } else if unsafe { (*pcp).count } >= high {
        // SAFETY: The caller holds the PCP lock.
        let free_count = unsafe { c_int::from((*pcp).free_count) };
        let need_high = free_count + batch;
        // SAFETY: The caller holds the PCP lock.
        if unsafe { (*pcp).high } < need_high {
            // SAFETY: The caller holds the PCP lock.
            unsafe {
                (*pcp).high = need_high.clamp(high_min, high_max);
            }
        }
    }
    high
}

/// Selects the refill batch for one PCP allocation.
///
/// # Safety
///
/// `pcp` and `zone` must remain live, and `pcp` must remain locked.
unsafe fn nr_pcp_alloc(pcp: *mut Pcp, zone: *mut Zone, order: c_uint) -> c_int {
    // SAFETY: The caller holds the PCP lock.
    let base_batch = unsafe { (*pcp).batch };
    // SAFETY: The caller holds the PCP lock.
    let high_min = unsafe { (*pcp).high_min };
    // SAFETY: The caller holds the PCP lock.
    let high_max = unsafe { (*pcp).high_max };
    // SAFETY: The caller holds the PCP lock.
    let mut high = unsafe {
        let high = (*pcp).high.clamp(high_min, high_max);
        (*pcp).high = high;
        high
    };

    if high < base_batch {
        return 1;
    }

    let mut batch = if order != 0 {
        base_batch
    } else {
        // SAFETY: The caller holds the PCP lock.
        base_batch << unsafe { c_int::from((*pcp).alloc_factor) }
    };

    // SAFETY: The caller guarantees a live zone.
    if high_min != high_max && !unsafe { bindings::rust_helper_pcp_zone_below_high(zone) } {
        high = min(high + batch, high_max);
        // SAFETY: The caller holds the PCP lock.
        unsafe { (*pcp).high = high };
    }

    if order == 0 {
        // SAFETY: The caller holds the PCP lock.
        let max_nr_alloc = unsafe { max(high - (*pcp).count - base_batch, base_batch) };
        // SAFETY: The caller holds the PCP lock.
        if batch <= max_nr_alloc && unsafe { c_int::from((*pcp).alloc_factor) } < BATCH_SCALE {
            // SAFETY: The caller holds the PCP lock.
            unsafe { (*pcp).alloc_factor += 1 };
        }
        batch = min(batch, max_nr_alloc);
    }

    if batch > 1 {
        batch = max(batch >> order, 2);
    }
    batch
}

/// Frees pages from one PCP into the buddy allocator.
///
/// The requested migration-type list is drained first. Remaining list types
/// are visited in round-robin order. The caller holds the PCP lock.
///
/// # Safety
///
/// `zone` and `pcp` must remain live, `pcp` must remain locked, and every
/// page on its lists must be in `zone`.
#[export]
unsafe extern "C" fn free_pcppages_bulk(
    zone: *mut Zone,
    count: c_int,
    pcp: *mut Pcp,
    pindex: c_int,
) {
    record(Stage::BulkEntry);
    // SAFETY: The caller holds the PCP lock.
    let mut count = min(count, unsafe { (*pcp).count });
    let mut pindex = pindex - 1;
    // SAFETY: The caller holds the PCP lock and guarantees a live zone.
    let flags = unsafe { bindings::rust_helper_pcp_zone_lock(zone) };

    while count > 0 {
        let mut list;
        loop {
            pindex += 1;
            if pindex > LIST_COUNT - 1 {
                pindex = 0;
            }
            // SAFETY: The selected index is inside the PCP list array.
            list = unsafe { ptr::addr_of_mut!((*pcp).lists[pindex as usize]) };
            // SAFETY: The caller holds the PCP lock.
            if !unsafe { bindings::rust_helper_pcp_list_empty(list) } {
                break;
            }
        }
        record(Stage::BulkList);
        // SAFETY: The selected list and PCP lock are stable.
        let order = unsafe { bindings::rust_helper_pcp_pindex_to_order(pindex as c_uint) };
        let nr_pages = 1 << order;

        loop {
            // SAFETY: The selected list is not empty.
            let page = unsafe { bindings::rust_helper_pcp_list_last(list) };
            let mut pfn = 0usize;
            let mut migratetype = 0;
            // SAFETY: The list page is live and the outputs are writable.
            unsafe {
                bindings::rust_helper_pcp_page_info(page, &mut pfn, &mut migratetype);
                bindings::rust_helper_pcp_list_del(page);
            }
            count -= nr_pages;
            // SAFETY: The caller holds the PCP lock.
            unsafe { (*pcp).count -= nr_pages };
            // SAFETY: The page belongs to the zone and has been removed.
            unsafe {
                bindings::rust_helper_pcp_free_page(zone, page, pfn, order as c_uint, migratetype);
            }
            record(Stage::BulkPage);

            // SAFETY: The caller holds the PCP lock.
            if count <= 0 || unsafe { bindings::rust_helper_pcp_list_empty(list) } {
                break;
            }
        }
    }

    // SAFETY: This releases the zone lock acquired above.
    unsafe { bindings::rust_helper_pcp_zone_unlock(zone, flags) };
    record(Stage::BulkFree);
    record(Stage::BulkDone);
}

/// Commits one prepared page to a locked PCP.
///
/// Returns true with the PCP still locked. Returns false with the PCP
/// unlocked after a concurrent drain or CPU migration.
///
/// # Safety
///
/// `zone` and `pcp` must remain live, `pcp` must be locked, and `page` must be
/// prepared for insertion into `zone`.
#[export]
unsafe extern "C" fn free_frozen_page_commit(
    zone: *mut Zone,
    pcp: *mut Pcp,
    page: *mut Page,
    migratetype: c_int,
    order: c_uint,
    fpi_flags: c_int,
) -> bool {
    record(Stage::FreeEntry);
    let mut pcp = pcp;
    // SAFETY: The helper reads the current CPU while the PCP lock pins it.
    let cpu = unsafe { bindings::rust_helper_pcp_cpu() };
    let mut ret = true;

    // SAFETY: The caller holds the PCP lock.
    unsafe {
        (*pcp).alloc_factor >>= 1;
    }
    // SAFETY: The page is being committed to its owning zone.
    unsafe { bindings::rust_helper_pcp_count_free(order) };
    // SAFETY: The caller supplies a valid migration type and page.
    let pindex = unsafe { bindings::rust_helper_pcp_order_to_pindex(migratetype, order) };
    // SAFETY: The PCP lock protects the list and the page is detached.
    unsafe {
        let list = ptr::addr_of_mut!((*pcp).lists[pindex as usize]);
        bindings::rust_helper_pcp_list_add(page, list);
        (*pcp).count += 1 << order;
    }
    record(Stage::FreeAdd);

    // SAFETY: The caller holds the PCP lock.
    let batch = unsafe { (*pcp).batch };
    let mut free_high = false;
    // SAFETY: The caller holds the PCP lock.
    if order != 0 && order <= COSTLY_ORDER {
        // SAFETY: All PCP fields are protected by its lock.
        free_high = unsafe {
            c_int::from((*pcp).free_count) >= batch + (*pcp).high_min / 2
                && (*pcp).flags & PREV_FREE_HIGH_ORDER != 0
                && ((*pcp).flags & FREE_HIGH_BATCH == 0 || (*pcp).count >= batch)
        };
        // SAFETY: All PCP fields are protected by its lock.
        unsafe {
            (*pcp).flags |= PREV_FREE_HIGH_ORDER;
        }
    // SAFETY: All PCP fields are protected by its lock.
    } else if unsafe { (*pcp).flags & PREV_FREE_HIGH_ORDER != 0 } {
        // SAFETY: All PCP fields are protected by its lock.
        unsafe {
            (*pcp).flags &= !PREV_FREE_HIGH_ORDER;
        }
    }
    record(Stage::FreeHigh);

    // SAFETY: All PCP fields are protected by its lock.
    if unsafe { c_int::from((*pcp).free_count) } < batch << BATCH_SCALE {
        // SAFETY: All PCP fields are protected by its lock.
        unsafe {
            (*pcp).free_count += (1 << order) as i16;
        }
    }

    if fpi_flags & FPI_NOLOCK != 0 {
        record(Stage::FreeDecision);
        record(Stage::FreeDone);
        return true;
    }

    // SAFETY: The caller holds the PCP lock and supplies a live zone.
    let high = unsafe { nr_pcp_high(pcp, zone, batch, free_high) };
    // SAFETY: The caller holds the PCP lock.
    if unsafe { (*pcp).count } < high {
        record(Stage::FreeDecision);
        record(Stage::FreeDone);
        return true;
    }

    // SAFETY: The caller holds the PCP lock.
    let mut to_free = unsafe { nr_pcp_free(pcp, batch, high, free_high) };
    record(Stage::FreeBatch);
    // SAFETY: The caller holds the PCP lock while Rust drains the count.
    while to_free > 0 && unsafe { (*pcp).count } > 0 {
        let to_free_batched = min(to_free, batch);
        // SAFETY: The PCP remains locked and owns every list page.
        unsafe { free_pcppages_bulk(zone, to_free_batched, pcp, pindex) };
        record(Stage::FreeDrain);
        to_free -= to_free_batched;

        // SAFETY: The drain preserves the locked PCP contract.
        if to_free == 0 || unsafe { (*pcp).count } == 0 {
            break;
        }

        // SAFETY: This releases the caller-held PCP lock.
        unsafe { bindings::rust_helper_pcp_unlock(pcp) };
        // SAFETY: The zone owns the per-CPU page-list pointer.
        pcp = unsafe { bindings::rust_helper_pcp_trylock_zone(zone) };
        if pcp.is_null() {
            ret = false;
            break;
        }

        // SAFETY: The reacquired lock pins the current CPU.
        if unsafe { bindings::rust_helper_pcp_cpu() } != cpu {
            // SAFETY: This releases the newly acquired PCP lock.
            unsafe { bindings::rust_helper_pcp_unlock(pcp) };
            ret = false;
            break;
        }
    }

    // SAFETY: The zone remains live for watermark policy.
    if unsafe { bindings::rust_helper_pcp_zone_below_high(zone) } {
        record(Stage::FreeBelowHigh);
        // SAFETY: The zone remains live for watermark policy.
        if unsafe { bindings::rust_helper_pcp_zone_watermark_ok(zone) } {
            record(Stage::FreeReclaim);
            // SAFETY: The zone lock protects the flag.
            unsafe {
                bindings::rust_helper_pcp_clear_below_high(zone);
                bindings::rust_helper_pcp_recover_hopeless(zone);
            }
        }
    }

    record(Stage::FreeDecision);
    record(Stage::FreeDone);
    ret
}

/// Removes one page from a locked PCP allocation list.
///
/// An empty list is refilled from buddy allocation unless the request is a
/// high-atomic allocation under pressure. Prepared pages that fail validation
/// are discarded and the next page is selected.
///
/// # Safety
///
/// `zone`, `pcp`, and `list` must remain live, and `pcp` must remain locked.
#[export]
unsafe extern "C" fn __rmqueue_pcplist(
    zone: *mut Zone,
    order: c_uint,
    migratetype: c_int,
    alloc_flags: c_uint,
    pcp: *mut Pcp,
    list: *mut ListHead,
) -> *mut Page {
    record(Stage::AllocEntry);
    loop {
        // SAFETY: The caller holds the PCP lock and supplies a live list.
        if unsafe { bindings::rust_helper_pcp_list_empty(list) } {
            record(Stage::AllocEmpty);
            // SAFETY: The caller holds the PCP lock.
            let batch = unsafe { nr_pcp_alloc(pcp, zone, order) };
            record(Stage::AllocBatch);
            if alloc_flags & ALLOC_HIGHATOMIC != 0 {
                record(Stage::AllocDone);
                return ptr::null_mut();
            }

            // SAFETY: The zone and PCP remain live and locked.
            let alloced = unsafe {
                bindings::rust_helper_pcp_rmqueue_bulk(
                    zone,
                    order,
                    batch as usize,
                    list,
                    migratetype,
                    alloc_flags,
                )
            };
            record(Stage::AllocBulk);
            // SAFETY: The caller holds the PCP lock.
            unsafe {
                (*pcp).count += alloced << order;
            }
            // SAFETY: The caller holds the PCP lock.
            if unsafe { bindings::rust_helper_pcp_list_empty(list) } {
                record(Stage::AllocDone);
                return ptr::null_mut();
            }
        }

        // SAFETY: The list is not empty and remains protected by the PCP.
        let page = unsafe { bindings::rust_helper_pcp_list_first(list) };
        // SAFETY: The selected page is live and on this list.
        unsafe {
            bindings::rust_helper_pcp_list_del(page);
            (*pcp).count -= 1 << order;
        }
        record(Stage::AllocPop);
        record(Stage::AllocCheck);
        // SAFETY: The page remains live while it is validated.
        if !unsafe { bindings::rust_helper_pcp_check_new_pages(page, order) } {
            record(Stage::AllocDone);
            return page;
        }
        record(Stage::AllocRetry);
    }
}
