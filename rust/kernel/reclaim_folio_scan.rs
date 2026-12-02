// SPDX-License-Identifier: GPL-2.0-only

//! Native reclaim LRU folio scan and isolation.
//!
//! Rust owns scan-budget selection, zone filtering, skip-list order, LRU
//! removal, folio reference acquisition, per-zone accounting, and the final
//! isolation result. C retains LRU and folio layouts, locks, folio flags and
//! references, list operations, zone counters, vmstat events, tracing, and
//! the complete fallback.

// The helper wrappers document their callers' lock and folio invariants next
// to each call. Clippy cannot model those kernel contracts.
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use core::ffi::c_int;
#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
use core::ffi::c_uint;
use core::mem::MaybeUninit;
#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Folio = bindings::folio;
type Lru = bindings::lru_list;
type LruVec = bindings::lruvec;
type ScanControl = bindings::scan_control;

const NR_ZONES: usize = bindings::MAX_NR_ZONES as usize;
const MAX_SKIPPED: usize = bindings::RUST_RECLAIM_SCAN_MAX_SKIPPED as usize;

#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    Tail = bindings::RUST_RECLAIM_SCAN_TEST_TAIL,
    ZoneSkip = bindings::RUST_RECLAIM_SCAN_TEST_ZONE_SKIP,
    Scan = bindings::RUST_RECLAIM_SCAN_TEST_SCAN,
    LruSkip = bindings::RUST_RECLAIM_SCAN_TEST_LRU_SKIP,
    MappedSkip = bindings::RUST_RECLAIM_SCAN_TEST_MAPPED_SKIP,
    TryGet = bindings::RUST_RECLAIM_SCAN_TEST_TRY_GET,
    ClearLru = bindings::RUST_RECLAIM_SCAN_TEST_CLEAR_LRU,
    Taken = bindings::RUST_RECLAIM_SCAN_TEST_TAKEN,
    Resplice = bindings::RUST_RECLAIM_SCAN_TEST_RESPLICE,
    Trace = bindings::RUST_RECLAIM_SCAN_TEST_TRACE,
    Update = bindings::RUST_RECLAIM_SCAN_TEST_UPDATE,
}

#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_RECLAIM_SCAN_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
fn inject_failure(stage: Stage) -> bool {
    // SAFETY: The helper consumes focused test-only failure state.
    if unsafe { bindings::rust_helper_reclaim_scan_test_failure(stage as u32) } != 0 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn lru_head(lruvec: *mut LruVec, lru: Lru) -> *mut bindings::list_head {
    // SAFETY: The caller holds the lruvec lock and provides a valid LRU id.
    unsafe { bindings::rust_helper_reclaim_scan_lru_head(lruvec, lru) }
}

#[inline]
fn tail(head: *mut bindings::list_head) -> *mut Folio {
    // SAFETY: The caller holds the lruvec lock and ensures the list is nonempty.
    unsafe { bindings::rust_helper_reclaim_scan_tail(head) }
}

#[inline]
fn folio_lru(folio: *mut Folio) -> *mut bindings::list_head {
    // SAFETY: The caller owns a live folio on the locked LRU.
    unsafe { bindings::rust_helper_reclaim_scan_folio_lru(folio) }
}

#[inline]
fn list_init(list: *mut bindings::list_head) {
    // SAFETY: The caller provides uninitialized list storage.
    unsafe { bindings::rust_helper_reclaim_scan_list_init(list) };
}

#[inline]
fn list_empty(list: *mut bindings::list_head) -> bool {
    // SAFETY: The caller provides a live list head.
    unsafe { bindings::rust_helper_reclaim_scan_list_empty(list) }
}

#[inline]
fn list_move(list: *mut bindings::list_head, head: *mut bindings::list_head) {
    // SAFETY: The caller holds the LRU lock and owns both lists.
    unsafe { bindings::rust_helper_reclaim_scan_list_move(list, head) };
}

#[inline]
fn list_splice(list: *mut bindings::list_head, head: *mut bindings::list_head) {
    // SAFETY: The caller holds the LRU lock and owns both lists.
    unsafe { bindings::rust_helper_reclaim_scan_list_splice(list, head) };
}

#[inline]
fn prefetch(folio: *mut Folio, src: *mut bindings::list_head) {
    // SAFETY: The caller holds the lruvec lock and the source list is nonempty.
    unsafe { bindings::rust_helper_reclaim_scan_prefetch(folio, src) };
}

#[inline]
fn nr_pages(folio: *mut Folio) -> usize {
    // SAFETY: The caller holds a live folio reference.
    unsafe { bindings::rust_helper_reclaim_scan_nr_pages(folio) }
}

#[inline]
fn zonenum(folio: *mut Folio) -> c_int {
    // SAFETY: The caller holds a live folio reference.
    unsafe { bindings::rust_helper_reclaim_scan_zonenum(folio) }
}

#[inline]
fn test_lru(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the lruvec lock and a live folio reference.
    unsafe { bindings::rust_helper_reclaim_scan_test_lru(folio) }
}

#[inline]
fn mapped(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio reference.
    unsafe { bindings::rust_helper_reclaim_scan_mapped(folio) }
}

#[inline]
fn try_get(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the lruvec lock and a live folio reference.
    unsafe { bindings::rust_helper_reclaim_scan_try_get(folio) }
}

#[inline]
fn test_clear_lru(folio: *mut Folio) -> bool {
    // SAFETY: The caller owns the reference acquired by `try_get`.
    unsafe { bindings::rust_helper_reclaim_scan_test_clear_lru(folio) }
}

#[inline]
fn put(folio: *mut Folio) {
    // SAFETY: The caller owns the reference acquired by `try_get`.
    unsafe { bindings::rust_helper_reclaim_scan_put(folio) };
}

#[inline]
fn may_unmap(sc: *mut ScanControl) -> bool {
    // SAFETY: The caller provides the live scan control.
    unsafe { bindings::rust_helper_reclaim_scan_may_unmap(sc) }
}

#[inline]
fn reclaim_idx(sc: *mut ScanControl) -> c_int {
    // SAFETY: The caller provides the live scan control.
    unsafe { bindings::rust_helper_reclaim_scan_reclaim_idx(sc) }
}

#[inline]
fn update_lru_sizes(lruvec: *mut LruVec, lru: Lru, nr_zone_taken: *mut usize) {
    // SAFETY: The caller holds the lruvec lock and provides all zone counts.
    unsafe { bindings::rust_helper_reclaim_scan_update_lru_sizes(lruvec, lru, nr_zone_taken) };
}

#[inline]
fn count_skip(zid: c_int, pages: usize) {
    // SAFETY: The caller provides a valid zone id and page count.
    unsafe { bindings::rust_helper_reclaim_scan_count_skip(zid, pages) };
}

#[inline]
fn trace(
    sc: *mut ScanControl,
    lru: Lru,
    nr_to_scan: usize,
    total_scan: usize,
    skipped: usize,
    nr_taken: usize,
) {
    // SAFETY: The caller provides a live scan control and final counters.
    unsafe {
        bindings::rust_helper_reclaim_scan_trace(
            sc,
            lru as c_int,
            nr_to_scan,
            total_scan,
            skipped,
            nr_taken,
        )
    };
}

enum Action {
    ZoneSkip,
    LruSkip,
    MappedSkip,
    TryGetFail,
    ClearLruFail,
    Take,
}

struct FolioDecision {
    action: Action,
    zone: usize,
    pages: usize,
}

/// Classifies one folio and performs its reference and LRU transition.
///
/// # Safety
///
/// The caller must hold the lruvec lock and provide a live folio at the source
/// LRU tail, a live scan control, and the scan count for this invocation.
unsafe fn inspect_folio(
    folio: *mut Folio,
    sc: *mut ScanControl,
    scan: &mut usize,
    can_skip_zone: bool,
) -> FolioDecision {
    let pages = nr_pages(folio);
    let zid = zonenum(folio);
    let zone = zid.max(0) as usize;

    if can_skip_zone && (inject_failure(Stage::ZoneSkip) || zid > reclaim_idx(sc)) {
        record(Stage::ZoneSkip);
        return FolioDecision {
            action: Action::ZoneSkip,
            zone,
            pages,
        };
    }

    *scan = scan.wrapping_add(pages);
    record(Stage::Scan);

    if inject_failure(Stage::LruSkip) || !test_lru(folio) {
        record(Stage::LruSkip);
        return FolioDecision {
            action: Action::LruSkip,
            zone,
            pages,
        };
    }
    if !may_unmap(sc) && (inject_failure(Stage::MappedSkip) || mapped(folio)) {
        record(Stage::MappedSkip);
        return FolioDecision {
            action: Action::MappedSkip,
            zone,
            pages,
        };
    }

    record(Stage::TryGet);
    if inject_failure(Stage::TryGet) || !try_get(folio) {
        return FolioDecision {
            action: Action::TryGetFail,
            zone,
            pages,
        };
    }

    record(Stage::ClearLru);
    if inject_failure(Stage::ClearLru) || !test_clear_lru(folio) {
        put(folio);
        return FolioDecision {
            action: Action::ClearLruFail,
            zone,
            pages,
        };
    }

    record(Stage::Taken);
    FolioDecision {
        action: Action::Take,
        zone,
        pages,
    }
}

/// Isolates eligible folios from one locked LRU list.
///
/// # Safety
///
/// `lruvec` must remain locked until this function returns. `sc`, `dst`, and
/// `nr_scanned` must be live. The caller must initialize `dst` as an empty
/// list and must own every folio isolated onto it.
#[export]
unsafe extern "C" fn isolate_lru_folios(
    nr_to_scan: usize,
    lruvec: *mut LruVec,
    dst: *mut bindings::list_head,
    nr_scanned: *mut usize,
    sc: *mut ScanControl,
    lru: Lru,
) -> usize {
    let src = lru_head(lruvec, lru);
    let mut nr_zone_taken: [usize; NR_ZONES] = [0; NR_ZONES];
    let mut nr_skipped: [usize; NR_ZONES] = [0; NR_ZONES];
    let mut skipped: usize = 0;
    let mut total_scan: usize = 0;
    let mut scan: usize = 0;
    let mut max_nr_skipped: usize = 0;
    let mut nr_taken: usize = 0;
    let mut skipped_folios = MaybeUninit::<bindings::list_head>::uninit();
    let skipped_head = skipped_folios.as_mut_ptr();

    list_init(skipped_head);

    while scan < nr_to_scan && !list_empty(src) {
        let folio = tail(src);
        let mut move_to = src;

        record(Stage::Tail);
        prefetch(folio, src);
        let can_skip_zone = max_nr_skipped < MAX_SKIPPED;
        // SAFETY: The caller holds the LRU lock and the tail folio is live.
        let decision = unsafe { inspect_folio(folio, sc, &mut scan, can_skip_zone) };
        let pages = decision.pages;
        total_scan = total_scan.wrapping_add(pages);

        match decision.action {
            Action::ZoneSkip => {
                nr_skipped[decision.zone] = nr_skipped[decision.zone].wrapping_add(pages);
                move_to = skipped_head;
                max_nr_skipped += 1;
            }
            Action::Take => {
                nr_taken = nr_taken.wrapping_add(pages);
                nr_zone_taken[decision.zone] = nr_zone_taken[decision.zone].wrapping_add(pages);
                move_to = dst;
            }
            Action::LruSkip | Action::MappedSkip | Action::TryGetFail | Action::ClearLruFail => {}
        }

        list_move(folio_lru(folio), move_to);
    }

    if !list_empty(skipped_head) {
        list_splice(skipped_head, src);
        for (zid, pages) in nr_skipped.iter().enumerate() {
            if *pages == 0 {
                continue;
            }
            count_skip(zid as c_int, *pages);
            skipped = skipped.wrapping_add(*pages);
        }
        record(Stage::Resplice);
    }

    // SAFETY: The caller provides output storage for the total scanned pages.
    unsafe { *nr_scanned = total_scan };
    record(Stage::Trace);
    trace(sc, lru, nr_to_scan, total_scan, skipped, nr_taken);
    record(Stage::Update);
    update_lru_sizes(lruvec, lru, nr_zone_taken.as_mut_ptr());
    nr_taken
}

#[cfg(CONFIG_RECLAIM_FOLIO_SCAN_KUNIT_TEST)]
mod tests {
    use super::*;

    #[export]
    extern "C" fn rust_reclaim_folio_scan_test_reset() {
        // SAFETY: The helper resets focused test-only failure control.
        unsafe { bindings::rust_helper_reclaim_scan_test_reset() };
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Release);
        }
        FAILURE_COUNT.store(0, Ordering::Release);
    }

    #[export]
    extern "C" fn rust_reclaim_scan_test_count(stage: c_uint) -> c_int {
        if stage as usize >= STAGE_COUNT {
            return -1;
        }
        STAGE_COUNTS[stage as usize].load(Ordering::Acquire) as c_int
    }

    #[export]
    extern "C" fn rust_reclaim_scan_test_failure_count() -> c_int {
        FAILURE_COUNT.load(Ordering::Acquire) as c_int
    }
}
