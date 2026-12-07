// SPDX-License-Identifier: GPL-2.0-only

//! Native memory-hotplug section state.
//!
//! Rust directly defines section online and offline publication, present-page
//! accounting, ZONE_DEVICE taint, pageblock isolation ranges, range rollback,
//! and isolation verification. C retains sparse-section, page, zone, and
//! memory-group layouts, low-level pageblock isolation, locks, page flags,
//! hugetlb waiting, tracing, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint, c_ulong};
use macros::export;

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type MemoryGroup = bindings::memory_group;
type Page = bindings::page;

const OFFLINE_MODE: c_uint = bindings::pb_isolate_mode_PB_ISOLATE_MODE_MEM_OFFLINE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    SectionOnlineEntry = bindings::RUST_MHS_STAGE_SECTION_ONLINE_ENTRY,
    SectionOnlineSet = bindings::RUST_MHS_STAGE_SECTION_ONLINE_SET,
    SectionOfflineEntry = bindings::RUST_MHS_STAGE_SECTION_OFFLINE_ENTRY,
    SectionOfflineClear = bindings::RUST_MHS_STAGE_SECTION_OFFLINE_CLEAR,
    PresentEntry = bindings::RUST_MHS_STAGE_PRESENT_ENTRY,
    PresentEarly = bindings::RUST_MHS_STAGE_PRESENT_EARLY,
    PresentZone = bindings::RUST_MHS_STAGE_PRESENT_ZONE,
    PresentNode = bindings::RUST_MHS_STAGE_PRESENT_NODE,
    PresentGroup = bindings::RUST_MHS_STAGE_PRESENT_GROUP,
    TaintEntry = bindings::RUST_MHS_STAGE_TAINT_ENTRY,
    TaintSet = bindings::RUST_MHS_STAGE_TAINT_SET,
    IsolateEntry = bindings::RUST_MHS_STAGE_ISOLATE_ENTRY,
    IsolateFirst = bindings::RUST_MHS_STAGE_ISOLATE_FIRST,
    IsolateMiddle = bindings::RUST_MHS_STAGE_ISOLATE_MIDDLE,
    IsolateLast = bindings::RUST_MHS_STAGE_ISOLATE_LAST,
    IsolateRollback = bindings::RUST_MHS_STAGE_ISOLATE_ROLLBACK,
    UndoEntry = bindings::RUST_MHS_STAGE_UNDO_ENTRY,
    UndoUnset = bindings::RUST_MHS_STAGE_UNDO_UNSET,
    TestEntry = bindings::RUST_MHS_STAGE_TEST_ENTRY,
    TestIsolate = bindings::RUST_MHS_STAGE_TEST_ISOLATE,
    TestScan = bindings::RUST_MHS_STAGE_TEST_SCAN,
    TestBusy = bindings::RUST_MHS_STAGE_TEST_BUSY,
    Done = bindings::RUST_MHS_STAGE_DONE,
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_MHS_STAGE_COUNT as usize;
#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
static TEST_DRY_RUN: AtomicBool = AtomicBool::new(false);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    if EXPECTED_TASK.load(Ordering::Acquire) != current {
        return false;
    }

    if NEXT_FAILURE
        .compare_exchange(
            stage as u32,
            NO_FAILURE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        )
        .is_ok()
    {
        EXPECTED_TASK.store(0, Ordering::Release);
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
fn dry_run() -> bool {
    TEST_DRY_RUN.load(Ordering::Acquire)
}

#[cfg(not(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST))]
#[inline]
fn dry_run() -> bool {
    false
}

/// Publishes the online state of every section in a PFN range.
#[export]
extern "C" fn online_mem_sections(start_pfn: c_ulong, end_pfn: c_ulong) {
    record(Stage::SectionOnlineEntry);
    // SAFETY: The helper reads the architecture section geometry.
    let section_stride = unsafe { bindings::rust_helper_mhs_pages_per_section() };
    // SAFETY: The helper reads the sparse-section online flag.
    let online = unsafe { bindings::rust_helper_mhs_section_online_flag() };
    let mut pfn = start_pfn;

    while pfn < end_pfn {
        // SAFETY: The helper maps a valid PFN to its sparse section.
        let section = unsafe { bindings::rust_helper_mhs_section_from_pfn(pfn) };
        if !section.is_null() {
            // SAFETY: The helper reads one live section-map word.
            let map = unsafe { bindings::rust_helper_mhs_section_map_get(section) };
            // SAFETY: The helper publishes one live section-map word.
            unsafe { bindings::rust_helper_mhs_section_map_set(section, map | online) };
            record(Stage::SectionOnlineSet);
        }
        pfn = pfn.wrapping_add(section_stride);
    }
    record(Stage::Done);
}

/// Publishes the offline state of every section in a PFN range.
#[export]
extern "C" fn offline_mem_sections(start_pfn: c_ulong, end_pfn: c_ulong) {
    record(Stage::SectionOfflineEntry);
    // SAFETY: The helper reads the architecture section geometry.
    let section_stride = unsafe { bindings::rust_helper_mhs_pages_per_section() };
    // SAFETY: The helper reads the sparse-section online flag.
    let online = unsafe { bindings::rust_helper_mhs_section_online_flag() };
    let mut pfn = start_pfn;

    while pfn < end_pfn {
        // SAFETY: The helper maps a valid PFN to its sparse section.
        let section = unsafe { bindings::rust_helper_mhs_section_from_pfn(pfn) };
        if !section.is_null() {
            // SAFETY: The helper reads one live section-map word.
            let map = unsafe { bindings::rust_helper_mhs_section_map_get(section) };
            // SAFETY: The helper publishes one live section-map word.
            unsafe { bindings::rust_helper_mhs_section_map_set(section, map & !online) };
            record(Stage::SectionOfflineClear);
        }
        pfn = pfn.wrapping_add(section_stride);
    }
    record(Stage::Done);
}

/// Updates present-page accounting for one onlined or offlined page.
///
/// # Safety
///
/// `page` must identify a live page in the affected zone. `group`, when
/// non-null, must remain live for this call.
#[export]
unsafe extern "C" fn adjust_present_page_count(
    page: *mut Page,
    group: *mut MemoryGroup,
    nr_pages: c_long,
) {
    record(Stage::PresentEntry);
    if page.is_null() {
        record(Stage::Done);
        return;
    }

    // SAFETY: The caller supplied a live page.
    let zone = unsafe { bindings::rust_helper_mhs_page_zone(page) };
    if zone.is_null() {
        record(Stage::Done);
        return;
    }
    // SAFETY: The helper classifies the live zone.
    let movable = unsafe { bindings::rust_helper_mhs_zone_is_movable(zone) };

    // SAFETY: The page belongs to a live sparse section.
    if unsafe { bindings::rust_helper_mhs_section_early(page) } {
        // SAFETY: The caller supplied a live zone.
        unsafe { bindings::rust_helper_mhs_adjust_early_pages(zone, nr_pages) };
        record(Stage::PresentEarly);
    }
    // SAFETY: The caller supplied a live zone.
    unsafe { bindings::rust_helper_mhs_adjust_zone_present(zone, nr_pages) };
    record(Stage::PresentZone);
    // SAFETY: The caller supplied a live zone with a live pgdat.
    unsafe { bindings::rust_helper_mhs_adjust_node_present(zone, nr_pages) };
    record(Stage::PresentNode);

    if !group.is_null() {
        // SAFETY: The caller supplied a live memory group.
        unsafe { bindings::rust_helper_mhs_adjust_group_pages(group, movable, nr_pages) };
        record(Stage::PresentGroup);
    }
    record(Stage::Done);
}

/// Marks the section containing a PFN as containing ZONE_DEVICE memory.
#[export]
extern "C" fn section_taint_zone_device(pfn: c_ulong) {
    record(Stage::TaintEntry);
    // SAFETY: The helper returns zero when ZONE_DEVICE is disabled.
    let taint = unsafe { bindings::rust_helper_mhs_section_taint_zone_device_flag() };
    if taint != 0 {
        // SAFETY: The helper maps a valid PFN to its sparse section.
        let section = unsafe { bindings::rust_helper_mhs_section_from_pfn(pfn) };
        if !section.is_null() {
            // SAFETY: The helper reads one live section-map word.
            let map = unsafe { bindings::rust_helper_mhs_section_map_get(section) };
            // SAFETY: The helper publishes one live section-map word.
            unsafe { bindings::rust_helper_mhs_section_map_set(section, map | taint) };
            record(Stage::TaintSet);
        }
    }
    record(Stage::Done);
}

#[inline]
fn isolate_single(
    stage: Stage,
    boundary_pfn: c_ulong,
    mode: c_uint,
    isolate_before: bool,
    skip_isolation: bool,
) -> c_int {
    record(stage);
    if injected_failure(stage) {
        return -(bindings::EBUSY as c_int);
    }
    if dry_run() {
        return 0;
    }

    // SAFETY: The helper performs one pageblock-local isolation transition.
    unsafe {
        bindings::rust_helper_mhs_isolate_single_pageblock(
            boundary_pfn,
            mode,
            isolate_before,
            skip_isolation,
        )
    }
}

/// Isolates every pageblock needed to cover a PFN range.
#[export]
extern "C" fn start_isolate_page_range(
    start_pfn: c_ulong,
    end_pfn: c_ulong,
    mode: c_uint,
) -> c_int {
    record(Stage::IsolateEntry);
    // SAFETY: The helper reads the pageblock alignment geometry.
    let block_pages = unsafe { bindings::rust_helper_mhs_pageblock_nr_pages() };
    // SAFETY: The helper performs the original start alignment.
    let isolate_start = unsafe { bindings::rust_helper_mhs_pageblock_start_pfn(start_pfn) };
    // SAFETY: The helper performs the original end alignment.
    let isolate_end = unsafe { bindings::rust_helper_mhs_pageblock_align(end_pfn) };
    let ret = isolate_single(Stage::IsolateFirst, isolate_start, mode, false, false);
    if ret != 0 {
        record(Stage::Done);
        return ret;
    }

    let skip_isolation = isolate_start == isolate_end.wrapping_sub(block_pages);

    let ret = isolate_single(Stage::IsolateLast, isolate_end, mode, true, skip_isolation);
    if ret != 0 {
        // SAFETY: The first operation, if any, is the inverse of this unset.
        unsafe {
            bindings::rust_helper_mhs_unset_migratetype_isolate(
                bindings::rust_helper_mhs_pfn_to_page(isolate_start),
            )
        };
        record(Stage::IsolateRollback);
        record(Stage::Done);
        return ret;
    }

    let mut pfn = isolate_start.wrapping_add(block_pages);
    while pfn < isolate_end.wrapping_sub(block_pages) {
        // SAFETY: The helper applies the original page-validity predicate.
        let page = unsafe { bindings::rust_helper_mhs_first_valid_page(pfn, block_pages) };
        if !page.is_null() {
            record(Stage::IsolateMiddle);
            let ret = if injected_failure(Stage::IsolateMiddle) {
                -(bindings::EBUSY as c_int)
            } else if dry_run() {
                0
            } else {
                // SAFETY: The helper isolates one live middle pageblock.
                unsafe {
                    bindings::rust_helper_mhs_set_migratetype_isolate(
                        page, mode, start_pfn, end_pfn,
                    )
                }
            };
            if ret != 0 {
                undo_isolate_page_range(isolate_start, pfn);
                // SAFETY: The helper releases the last isolated pageblock.
                unsafe {
                    bindings::rust_helper_mhs_unset_migratetype_isolate(
                        bindings::rust_helper_mhs_pfn_to_page(
                            isolate_end.wrapping_sub(block_pages),
                        ),
                    )
                };
                record(Stage::IsolateRollback);
                record(Stage::Done);
                return -(bindings::EBUSY as c_int);
            }
        }
        pfn = pfn.wrapping_add(block_pages);
    }
    record(Stage::Done);
    0
}

/// Releases every isolated pageblock in a PFN range.
#[export]
extern "C" fn undo_isolate_page_range(start_pfn: c_ulong, end_pfn: c_ulong) {
    record(Stage::UndoEntry);
    // SAFETY: The helper reads the pageblock alignment geometry.
    let block_pages = unsafe { bindings::rust_helper_mhs_pageblock_nr_pages() };
    // SAFETY: The helper performs the original start alignment.
    let isolate_start = unsafe { bindings::rust_helper_mhs_pageblock_start_pfn(start_pfn) };
    // SAFETY: The helper performs the original end alignment.
    let isolate_end = unsafe { bindings::rust_helper_mhs_pageblock_align(end_pfn) };
    let mut pfn = isolate_start;

    while pfn < isolate_end {
        // SAFETY: The helper applies the original page-validity predicate.
        let page = unsafe { bindings::rust_helper_mhs_first_valid_page(pfn, block_pages) };
        if !page.is_null() {
            // SAFETY: The helper reads one live pageblock migration type.
            if unsafe { bindings::rust_helper_mhs_is_migrate_isolate_page(page) } {
                // SAFETY: The helper releases one isolated live pageblock.
                unsafe { bindings::rust_helper_mhs_unset_migratetype_isolate(page) };
                record(Stage::UndoUnset);
            }
        }
        pfn = pfn.wrapping_add(block_pages);
    }
    record(Stage::Done);
}

/// Verifies that a PFN range contains only isolated or offlinable pages.
#[export]
extern "C" fn test_pages_isolated(start_pfn: c_ulong, end_pfn: c_ulong, mode: c_uint) -> c_int {
    record(Stage::TestEntry);
    // SAFETY: The helper waits for the original deferred hugetlb release.
    unsafe { bindings::rust_helper_mhs_wait_for_freed_hugetlb_folios() };
    // SAFETY: The helper reads the pageblock alignment geometry.
    let block_pages = unsafe { bindings::rust_helper_mhs_pageblock_nr_pages() };
    let mut pfn = start_pfn;

    while pfn < end_pfn {
        // SAFETY: The helper applies the original page-validity predicate.
        let page = unsafe { bindings::rust_helper_mhs_first_valid_page(pfn, block_pages) };
        if !page.is_null() {
            // SAFETY: The helper reads the pageblock state.
            if unsafe { bindings::rust_helper_mhs_is_migrate_isolate_page(page) } {
                record(Stage::TestIsolate);
            } else {
                break;
            }
        }
        pfn = pfn.wrapping_add(block_pages);
    }

    // SAFETY: The helper applies the original page-validity predicate.
    let page = unsafe {
        bindings::rust_helper_mhs_first_valid_page(start_pfn, end_pfn.wrapping_sub(start_pfn))
    };
    if pfn < end_pfn || page.is_null() {
        record(Stage::TestBusy);
        // SAFETY: The helper emits the original isolation trace event.
        unsafe { bindings::rust_helper_mhs_trace_test_pages_isolated(start_pfn, end_pfn, pfn) };
        record(Stage::Done);
        return -(bindings::EBUSY as c_int);
    }

    // SAFETY: The helper returns the live zone containing the page.
    let zone = unsafe { bindings::rust_helper_mhs_page_zone(page) };
    let mut flags: c_ulong = 0;
    // SAFETY: The helper acquires the original interrupt-safe zone lock.
    unsafe { bindings::rust_helper_mhs_zone_lock(zone, &mut flags) };

    let mut tested_pfn = start_pfn;
    while tested_pfn < end_pfn {
        // SAFETY: The helper maps every PFN in the checked range.
        let page = unsafe { bindings::rust_helper_mhs_pfn_to_page(tested_pfn) };
        // SAFETY: The helper reads one live page flag.
        if unsafe { bindings::rust_helper_mhs_page_buddy(page) } {
            // SAFETY: The helper reads the live buddy order.
            let order = unsafe { bindings::rust_helper_mhs_buddy_order(page) };
            tested_pfn = tested_pfn.wrapping_add(1usize.wrapping_shl(order));
            record(Stage::TestScan);
        } else if mode == OFFLINE_MODE
            && (
                // SAFETY: The helper reads one live page flag.
                unsafe { bindings::rust_helper_mhs_page_hwpoison(page) }
                // SAFETY: The helpers read one live page flag and reference count.
                || (unsafe { bindings::rust_helper_mhs_page_offline(page) }
                    // SAFETY: The helper reads the live page reference count.
                    && unsafe { bindings::rust_helper_mhs_page_count(page) } == 0)
            )
        {
            tested_pfn = tested_pfn.wrapping_add(1);
            record(Stage::TestScan);
        } else {
            break;
        }
    }

    // SAFETY: The helper releases the zone lock with the saved flags.
    unsafe { bindings::rust_helper_mhs_zone_unlock(zone, flags) };
    // SAFETY: The helper emits the original isolation trace event.
    unsafe { bindings::rust_helper_mhs_trace_test_pages_isolated(start_pfn, end_pfn, tested_pfn) };

    if tested_pfn < end_pfn {
        record(Stage::TestBusy);
        record(Stage::Done);
        return -(bindings::EBUSY as c_int);
    }
    record(Stage::Done);
    0
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mhs_test_set_dry_run(enable: bool) {
    TEST_DRY_RUN.store(enable, Ordering::Release);
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mhs_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
    TEST_DRY_RUN.store(false, Ordering::Relaxed);
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mhs_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mhs_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_MEMORY_HOTPLUG_SECTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mhs_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}
