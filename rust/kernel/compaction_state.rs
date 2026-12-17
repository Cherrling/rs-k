// SPDX-License-Identifier: GPL-2.0

//! Native ownership of compaction policy, scan coordination, and kcompactd.
//!
//! Rust owns deferral lifetime, zone suitability, direct and background scan
//! sequencing, migration calls, rescan and rollback decisions, proactive
//! scoring, and daemon lifecycle. C retains pageblock isolation, migration
//! allocation, watermarks, locks, scheduler state, and accounting primitives.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_ulong};
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type AllocContext = bindings::alloc_context;
type CaptureControl = bindings::capture_control;
type CompactControl = bindings::compact_control;
type Page = bindings::page;
type Pgdat = bindings::pglist_data;
type Task = bindings::task_struct;
type Zone = bindings::zone;

const RESULT_NOT_SUITABLE_ZONE: c_int = bindings::RUST_COMPACTION_NOT_SUITABLE_ZONE as c_int;
const RESULT_SKIPPED: c_int = bindings::RUST_COMPACTION_SKIPPED as c_int;
const RESULT_DEFERRED: c_int = bindings::RUST_COMPACTION_DEFERRED as c_int;
const RESULT_NO_SUITABLE_PAGE: c_int = bindings::RUST_COMPACTION_NO_SUITABLE_PAGE as c_int;
const RESULT_CONTINUE: c_int = bindings::RUST_COMPACTION_CONTINUE as c_int;
const RESULT_COMPLETE: c_int = bindings::RUST_COMPACTION_COMPLETE as c_int;
const RESULT_PARTIAL_SKIPPED: c_int = bindings::RUST_COMPACTION_PARTIAL_SKIPPED as c_int;
const RESULT_CONTENDED: c_int = bindings::RUST_COMPACTION_CONTENDED as c_int;
const RESULT_SUCCESS: c_int = bindings::RUST_COMPACTION_SUCCESS as c_int;

const PRIO_SYNC_FULL: c_int = bindings::RUST_COMPACTION_PRIO_SYNC_FULL as c_int;
const PRIO_ASYNC: c_int = bindings::RUST_COMPACTION_PRIO_ASYNC as c_int;

const MIGRATE_ASYNC: c_int = bindings::RUST_COMPACTION_MIGRATE_ASYNC as c_int;
const MIGRATE_SYNC_LIGHT: c_int = bindings::RUST_COMPACTION_MIGRATE_SYNC_LIGHT as c_int;
const MIGRATE_SYNC: c_int = bindings::RUST_COMPACTION_MIGRATE_SYNC as c_int;

const NR_PAGE_ORDERS: c_int = bindings::RUST_COMPACTION_NR_PAGE_ORDERS as c_int;
const MAX_NR_ZONES: c_int = bindings::RUST_COMPACTION_MAX_NR_ZONES as c_int;
const PAGE_ALLOC_COSTLY_ORDER: c_int = bindings::RUST_COMPACTION_PAGE_ALLOC_COSTLY_ORDER as c_int;
const MAX_DEFER_SHIFT: c_int = bindings::RUST_COMPACTION_COMPACT_MAX_DEFER_SHIFT as c_int;
const FRAG_CHECK_MSEC: c_ulong =
    bindings::RUST_COMPACTION_HPAGE_FRAG_CHECK_INTERVAL_MSEC as c_ulong;
const GFP_KERNEL: u32 = bindings::RUST_COMPACTION_GFP_KERNEL;
const NR_FREE_PAGES: c_int = bindings::RUST_COMPACTION_NR_FREE_PAGES as c_int;
const NR_FREE_PAGES_BLOCKS: c_int = bindings::RUST_COMPACTION_NR_FREE_PAGES_BLOCKS as c_int;

const ENTRY_TRY_COMPACT: u32 = 1;
const ENTRY_RESET_ISOLATION: u32 = 2;
const ENTRY_SUITABLE: u32 = 3;
const ENTRY_DEFER_RESET: u32 = 4;
const ENTRY_ZONELIST_SUITABLE: u32 = 5;
const ENTRY_WAKEUP_KCOMPACTD: u32 = 6;
const ENTRY_KCOMPACTD_RUN: u32 = 7;
const ENTRY_KCOMPACTD_STOP: u32 = 8;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
const TEST_ENTRY_COUNT: usize = 8;
#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
const TEST_STAGE_COUNT: usize = 4;
#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
const TEST_ABORT_RESULT: i64 = -(bindings::EIO as i64);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    TryCompact = ENTRY_TRY_COMPACT,
    ResetIsolation = ENTRY_RESET_ISOLATION,
    Suitable = ENTRY_SUITABLE,
    DeferReset = ENTRY_DEFER_RESET,
    ZonelistSuitable = ENTRY_ZONELIST_SUITABLE,
    WakeupKcompactd = ENTRY_WAKEUP_KCOMPACTD,
    Run = ENTRY_KCOMPACTD_RUN,
    Stop = ENTRY_KCOMPACTD_STOP,
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; TEST_ENTRY_COUNT * TEST_STAGE_COUNT] =
    [const { AtomicU32::new(0) }; TEST_ENTRY_COUNT * TEST_STAGE_COUNT];
#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
static ABORT: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_COMPACTION_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
    {
        if FAIL_STAGE.load(Ordering::Relaxed) != stage
            || FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            false
        } else {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            ABORT.store(1, Ordering::Relaxed);
            true
        }
    }

    #[cfg(not(CONFIG_COMPACTION_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
        false
    }
}

#[inline]
fn enter(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    fail_point(entry, STAGE_ENTRY)
}

#[inline]
fn check_progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    fail_point(entry, STAGE_PROGRESS)
}

#[inline]
fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

#[inline]
fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
fn clear_abort() -> bool {
    ABORT.swap(0, Ordering::Relaxed) != 0
}

#[inline]
fn hpage_order() -> c_int {
    // SAFETY: This reads the compile-time fragmentation target order.
    unsafe { bindings::rust_helper_compaction_hpage_order() }
}

#[inline]
fn alloc_wmark_min() -> u32 {
    // SAFETY: This reads a retained allocator flag constant.
    unsafe { bindings::rust_helper_compaction_alloc_wmark_min() }
}

#[inline]
fn alloc_wmark_high() -> u32 {
    // SAFETY: This reads a retained allocator flag constant.
    unsafe { bindings::rust_helper_compaction_alloc_wmark_high() }
}

#[inline]
fn alloc_wmark_mask() -> u32 {
    // SAFETY: This reads a retained allocator flag constant.
    unsafe { bindings::rust_helper_compaction_alloc_wmark_mask() }
}

#[inline]
fn alloc_cma() -> u32 {
    // SAFETY: This reads a retained allocator flag constant.
    unsafe { bindings::rust_helper_compaction_alloc_cma() }
}

#[inline]
fn max_schedule_timeout() -> c_long {
    // SAFETY: This reads the retained scheduler sentinel.
    unsafe { bindings::rust_helper_compaction_max_schedule_timeout() }
}

#[inline]
fn fragment_timeout() -> c_long {
    // SAFETY: This converts the package timer interval through scheduler units.
    unsafe { bindings::rust_helper_compaction_msecs_to_jiffies(FRAG_CHECK_MSEC as u32) as c_long }
}

#[inline]
fn pageblock_start(pfn: c_ulong) -> c_ulong {
    // SAFETY: The helper rounds a plain PFN down to a pageblock boundary.
    unsafe { bindings::rust_helper_compaction_pageblock_start(pfn) }
}

#[inline]
fn block_start(pfn: c_ulong, order: c_int) -> c_ulong {
    // SAFETY: The helper rounds a PFN down to the requested order boundary.
    unsafe { bindings::rust_helper_compaction_block_start(pfn, order) }
}

#[inline]
fn pageblock_aligned(pfn: c_ulong) -> bool {
    // SAFETY: The helper tests a plain PFN against retained pageblock state.
    unsafe { bindings::rust_helper_compaction_pageblock_aligned(pfn) }
}

#[inline]
fn scanners_met(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_scanners_met(cc) }
}

struct Control {
    storage: MaybeUninit<CompactControl>,
}

impl Control {
    #[allow(clippy::too_many_arguments)]
    fn new(
        zone: *mut Zone,
        order: c_int,
        search_order: c_int,
        gfp_mask: u32,
        mode: c_int,
        alloc_flags: u32,
        highest: c_int,
        direct: bool,
        proactive: bool,
        whole: bool,
        ignore_skip: bool,
        ignore_block: bool,
    ) -> Self {
        let mut storage = MaybeUninit::<CompactControl>::uninit();
        // SAFETY: storage is writable and helper initializes every field.
        unsafe {
            bindings::rust_helper_compaction_control_init(
                storage.as_mut_ptr(),
                zone,
                order,
                search_order,
                gfp_mask,
                mode,
                alloc_flags,
                highest,
                direct,
                proactive,
                whole,
                ignore_skip,
                ignore_block,
                false,
            );
        }
        Self { storage }
    }

    fn ptr(&mut self) -> *mut CompactControl {
        self.storage.as_mut_ptr()
    }
}

#[inline]
fn control_zone(cc: *const CompactControl) -> *mut Zone {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_zone(cc) }
}

#[inline]
fn set_control_zone(cc: *mut CompactControl, zone: *mut Zone) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_zone(cc, zone);
    }
}

#[inline]
fn control_order(cc: *const CompactControl) -> c_int {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_order(cc) }
}

#[inline]
fn control_mode(cc: *const CompactControl) -> c_int {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_mode(cc) }
}

#[inline]
fn control_gfp(cc: *const CompactControl) -> u32 {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_gfp(cc) }
}

#[inline]
fn control_alloc_flags(cc: *const CompactControl) -> u32 {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_alloc_flags(cc) }
}

#[inline]
fn control_highest(cc: *const CompactControl) -> c_int {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_highest(cc) }
}

#[inline]
fn control_direct(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_direct(cc) }
}

#[inline]
fn control_ignore_skip(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_ignore_skip(cc) }
}

#[inline]
fn control_proactive(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_proactive(cc) }
}

#[inline]
fn control_whole(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_whole(cc) }
}

#[inline]
fn set_control_whole(cc: *mut CompactControl, value: bool) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_whole(cc, value);
    }
}

#[inline]
fn control_finish(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_finish(cc) }
}

#[inline]
fn set_control_finish(cc: *mut CompactControl, value: bool) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_finish(cc, value);
    }
}

#[inline]
fn control_contended(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_contended(cc) }
}

#[inline]
fn control_nr_migrate(cc: *const CompactControl) -> u32 {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_nr_migrate(cc) }
}

#[inline]
fn set_control_nr_migrate(cc: *mut CompactControl, value: u32) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_nr_migrate(cc, value);
    }
}

#[inline]
fn control_nr_free(cc: *const CompactControl) -> u32 {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_nr_free(cc) }
}

#[inline]
fn set_control_nr_free(cc: *mut CompactControl, value: u32) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_nr_free(cc, value);
    }
}

#[inline]
fn control_migrate_pfn(cc: *const CompactControl) -> c_ulong {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_migrate_pfn(cc) }
}

#[inline]
fn set_control_migrate_pfn(cc: *mut CompactControl, pfn: c_ulong) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_migrate_pfn(cc, pfn);
    }
}

#[inline]
fn set_control_free_pfn(cc: *mut CompactControl, pfn: c_ulong) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_free_pfn(cc, pfn);
    }
}

#[inline]
fn control_total_migrate(cc: *const CompactControl) -> c_ulong {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_total_migrate(cc) }
}

#[inline]
fn control_total_free(cc: *const CompactControl) -> c_ulong {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_total_free(cc) }
}

#[inline]
fn set_control_fast_start(cc: *mut CompactControl, pfn: c_ulong) {
    // SAFETY: cc is exclusively owned by this compaction scan.
    unsafe {
        bindings::rust_helper_compaction_set_control_fast_start(cc, pfn);
    }
}

#[inline]
fn control_migratetype(cc: *const CompactControl) -> c_int {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_migratetype(cc) }
}

#[inline]
fn control_migrate_empty(cc: *const CompactControl) -> bool {
    // SAFETY: cc is live for this compaction scan.
    unsafe { bindings::rust_helper_compaction_control_migrate_empty(cc) }
}

#[inline]
fn zone_at(pgdat: *mut Pgdat, index: c_int) -> *mut Zone {
    // SAFETY: index is within MAX_NR_ZONES for a live pgdat.
    unsafe { bindings::rust_helper_compaction_zone_at(pgdat, index) }
}

#[inline]
fn populated_zone(zone: *mut Zone) -> bool {
    // SAFETY: zone is a live zone pointer.
    unsafe { bindings::rust_helper_compaction_populated_zone(zone) }
}

#[inline]
fn zone_start_pfn(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is a live zone pointer.
    unsafe { bindings::rust_helper_compaction_zone_start_pfn(zone) }
}

#[inline]
fn zone_end_pfn(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is a live zone pointer.
    unsafe { bindings::rust_helper_compaction_zone_end_pfn(zone) }
}

#[inline]
fn zone_pgdat(zone: *mut Zone) -> *mut Pgdat {
    // SAFETY: zone is a live zone pointer.
    unsafe { bindings::rust_helper_compaction_zone_pgdat(zone) }
}

#[inline]
fn pgdat_nr_zones(pgdat: *mut Pgdat) -> c_int {
    // SAFETY: pgdat is a live node pointer.
    unsafe { bindings::rust_helper_compaction_pgdat_nr_zones(pgdat) }
}

#[inline]
fn zone_present_pages(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is a live zone pointer.
    unsafe { bindings::rust_helper_compaction_zone_present_pages(zone) }
}

#[inline]
fn node_present_pages(pgdat: *mut Pgdat) -> c_ulong {
    // SAFETY: pgdat is a live node pointer.
    unsafe { bindings::rust_helper_compaction_node_present_pages(pgdat) }
}

#[inline]
fn min_wmark_pages(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live and owns its watermark state.
    unsafe { bindings::rust_helper_compaction_min_wmark_pages(zone) }
}

#[inline]
fn low_wmark_pages(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live and owns its watermark state.
    unsafe { bindings::rust_helper_compaction_low_wmark_pages(zone) }
}

#[inline]
fn high_wmark_pages(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live and owns its watermark state.
    unsafe { bindings::rust_helper_compaction_high_wmark_pages(zone) }
}

#[inline]
fn wmark_pages(zone: *mut Zone, alloc_flags: u32) -> c_ulong {
    // SAFETY: zone is live and alloc_flags contains retained watermark bits.
    unsafe { bindings::rust_helper_compaction_wmark_pages(zone, alloc_flags) }
}

#[inline]
fn zone_watermark_ok(
    zone: *mut Zone,
    order: c_int,
    mark: c_ulong,
    highest: c_int,
    alloc_flags: u32,
    free_pages: c_ulong,
) -> bool {
    // SAFETY: all arguments describe one live zone and allocator snapshot.
    unsafe {
        bindings::rust_helper_compaction_zone_watermark_ok(
            zone,
            order,
            mark,
            highest,
            alloc_flags,
            free_pages,
        )
    }
}

#[inline]
fn zone_page_state(zone: *mut Zone, item: c_int) -> c_ulong {
    // SAFETY: zone is live and item is a retained page-state selector.
    unsafe { bindings::rust_helper_compaction_zone_page_state(zone, item) }
}

#[inline]
fn zone_page_state_snapshot(zone: *mut Zone, item: c_int) -> c_ulong {
    // SAFETY: zone is live and item is a retained page-state selector.
    unsafe { bindings::rust_helper_compaction_zone_page_state_snapshot(zone, item) }
}

#[inline]
fn zone_reclaimable_pages(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live and owns its reclaimable accounting.
    unsafe { bindings::rust_helper_compaction_zone_reclaimable_pages(zone) }
}

#[inline]
fn defrag_mode() -> bool {
    // SAFETY: This reads a retained allocator policy flag.
    unsafe { bindings::rust_helper_compaction_defrag_mode() }
}

#[inline]
fn cpuset_zone_allowed(zone: *mut Zone, alloc_flags: u32, gfp_mask: u32) -> bool {
    // SAFETY: zone and gfp_mask describe one live allocation.
    unsafe { bindings::rust_helper_compaction_cpuset_zone_allowed(zone, alloc_flags, gfp_mask) }
}

#[inline]
fn kswapd_running(pgdat: *mut Pgdat) -> bool {
    // SAFETY: pgdat is live and the helper takes the retained node lock.
    unsafe { bindings::rust_helper_compaction_kswapd_running(pgdat) }
}

#[inline]
fn zonelist_zone(ac: *const AllocContext, position: u32) -> *mut Zone {
    // SAFETY: ac is live and position selects an entry in its retained list.
    unsafe { bindings::rust_helper_compaction_zonelist_zone(ac, position) }
}

#[inline]
fn alloc_context_highest(ac: *const AllocContext) -> c_int {
    // SAFETY: ac is live and owns its retained highest-zone selector.
    unsafe { bindings::rust_helper_compaction_alloc_context_highest(ac) }
}

#[inline]
fn gfp_allowed(gfp_mask: u32) -> bool {
    // SAFETY: gfp_mask is a valid retained allocation mask.
    unsafe { bindings::rust_helper_compaction_gfp_allowed(gfp_mask) }
}

#[inline]
fn gfp_migratetype(gfp_mask: u32) -> c_int {
    // SAFETY: gfp_mask is a valid retained allocation mask.
    unsafe { bindings::rust_helper_compaction_gfp_migratetype(gfp_mask) }
}

#[inline]
fn need_resched() -> bool {
    // SAFETY: This queries the current task through the scheduler boundary.
    unsafe { bindings::rust_helper_compaction_need_resched() }
}

#[inline]
fn fatal_signal_pending() -> bool {
    // SAFETY: This queries the current task through the signal boundary.
    unsafe { bindings::rust_helper_compaction_fatal_signal_pending() }
}

#[inline]
fn free_area_suitable(zone: *mut Zone, order: c_int, migratetype: c_int) -> bool {
    // SAFETY: zone is live and order is inside its free-area array.
    unsafe { bindings::rust_helper_compaction_free_area_suitable(zone, order, migratetype) }
}

#[inline]
fn fragmentation_index(zone: *mut Zone, order: c_int) -> c_int {
    // SAFETY: zone is live and order selects a retained free-area query.
    unsafe { bindings::rust_helper_compaction_fragmentation_index(zone, order) }
}

#[inline]
fn extfrag_for_order(zone: *mut Zone, order: u32) -> u32 {
    // SAFETY: zone is live and order selects a retained free-area query.
    unsafe { bindings::rust_helper_compaction_extfrag_for_order(zone, order) }
}

#[inline]
fn extfrag_threshold() -> c_int {
    // SAFETY: This reads the retained fragmentation threshold.
    unsafe { bindings::rust_helper_compaction_extfrag_threshold() }
}

#[inline]
fn proactiveness() -> u32 {
    // SAFETY: This reads the retained proactive compaction tunable.
    unsafe { bindings::rust_helper_compaction_proactiveness() }
}

#[inline]
fn compact_considered(zone: *mut Zone) -> c_int {
    // SAFETY: zone is live and owns its deferral state.
    unsafe { bindings::rust_helper_compaction_compact_considered(zone) }
}

#[inline]
fn set_compact_considered(zone: *mut Zone, value: c_int) {
    // SAFETY: zone is live and this helper updates only its scan state.
    unsafe {
        bindings::rust_helper_compaction_set_compact_considered(zone, value);
    }
}

#[inline]
fn compact_defer_shift(zone: *mut Zone) -> c_int {
    // SAFETY: zone is live and owns its deferral state.
    unsafe { bindings::rust_helper_compaction_compact_defer_shift(zone) }
}

#[inline]
fn set_compact_defer_shift(zone: *mut Zone, value: c_int) {
    // SAFETY: zone is live and this helper updates only its scan state.
    unsafe {
        bindings::rust_helper_compaction_set_compact_defer_shift(zone, value);
    }
}

#[inline]
fn compact_order_failed(zone: *mut Zone) -> c_int {
    // SAFETY: zone is live and owns its deferral state.
    unsafe { bindings::rust_helper_compaction_compact_order_failed(zone) }
}

#[inline]
fn set_compact_order_failed(zone: *mut Zone, value: c_int) {
    // SAFETY: zone is live and this helper updates only its scan state.
    unsafe {
        bindings::rust_helper_compaction_set_compact_order_failed(zone, value);
    }
}

#[inline]
fn cached_migrate(zone: *mut Zone, sync: bool) -> c_ulong {
    // SAFETY: zone is live and sync selects one retained cache entry.
    unsafe { bindings::rust_helper_compaction_cached_migrate(zone, sync) }
}

#[inline]
fn set_cached_migrate(zone: *mut Zone, sync: bool, pfn: c_ulong) {
    // SAFETY: zone is live and sync selects one retained cache entry.
    unsafe {
        bindings::rust_helper_compaction_set_cached_migrate(zone, sync, pfn);
    }
}

#[inline]
fn cached_free(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live and owns its retained free-scanner cache.
    unsafe { bindings::rust_helper_compaction_cached_free(zone) }
}

#[inline]
fn set_cached_free(zone: *mut Zone, pfn: c_ulong) {
    // SAFETY: zone is live and this helper updates only its scan cache.
    unsafe {
        bindings::rust_helper_compaction_set_cached_free(zone, pfn);
    }
}

#[inline]
fn init_migrate(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live and owns its retained scanner initialization.
    unsafe { bindings::rust_helper_compaction_init_migrate(zone) }
}

#[inline]
fn blockskip_flush(zone: *mut Zone) -> bool {
    // SAFETY: zone is live and owns its retained pageblock-hint state.
    unsafe { bindings::rust_helper_compaction_blockskip_flush(zone) }
}

#[inline]
fn set_blockskip_flush(zone: *mut Zone, flush: bool) {
    // SAFETY: zone is live and this helper updates only its skip state.
    unsafe {
        bindings::rust_helper_compaction_set_blockskip_flush(zone, flush);
    }
}

#[inline]
fn reset_cached_positions(zone: *mut Zone) {
    // SAFETY: zone is live and the helper resets only scan cache positions.
    unsafe {
        bindings::rust_helper_compaction_reset_cached_positions(zone);
    }
}

fn defer_compaction_op(zone: *mut Zone, order: c_int) {
    set_compact_considered(zone, 0);
    let mut shift = compact_defer_shift(zone);
    shift += 1;
    if order < compact_order_failed(zone) {
        set_compact_order_failed(zone, order);
    }
    if shift > MAX_DEFER_SHIFT {
        shift = MAX_DEFER_SHIFT;
    }
    set_compact_defer_shift(zone, shift);
    // SAFETY: zone and order describe the completed deferral transition.
    unsafe {
        bindings::rust_helper_compaction_trace_defer(zone, order);
    }
}

fn compaction_deferred_op(zone: *mut Zone, order: c_int) -> bool {
    let shift = compact_defer_shift(zone);
    let defer_limit = (1u64 << shift) as c_ulong;

    if order < compact_order_failed(zone) {
        return false;
    }

    let mut considered = compact_considered(zone);
    considered += 1;
    if considered as c_ulong >= defer_limit {
        set_compact_considered(zone, defer_limit as c_int);
        return false;
    }

    set_compact_considered(zone, considered);
    // SAFETY: zone and order describe the retained deferral decision.
    unsafe {
        bindings::rust_helper_compaction_trace_deferred(zone, order);
    }
    true
}

fn compaction_restarting(zone: *mut Zone, order: c_int) -> bool {
    if order < compact_order_failed(zone) {
        return false;
    }

    let shift = compact_defer_shift(zone);
    shift == MAX_DEFER_SHIFT && compact_considered(zone) as c_ulong >= (1u64 << shift) as c_ulong
}

fn compaction_defer_reset_op(zone: *mut Zone, order: c_int, alloc_success: bool) {
    if alloc_success {
        set_compact_considered(zone, 0);
        set_compact_defer_shift(zone, 0);
    }
    if order >= compact_order_failed(zone) {
        set_compact_order_failed(zone, order + 1);
    }
    // SAFETY: zone and order describe the successful deferral transition.
    unsafe {
        bindings::rust_helper_compaction_trace_defer_reset(zone, order);
    }
}

fn reset_isolation_op(pgdat: *mut Pgdat) {
    for zoneid in 0..MAX_NR_ZONES {
        let zone = zone_at(pgdat, zoneid);
        if !populated_zone(zone) || !blockskip_flush(zone) {
            continue;
        }
        set_blockskip_flush(zone, false);
        // SAFETY: zone is live and Rust selected its reset transition.
        unsafe {
            bindings::rust_helper_compaction_reset_zone_isolation(zone);
        }
    }
}

fn compaction_suitable_op(
    zone: *mut Zone,
    order: c_int,
    watermark: c_ulong,
    highest: c_int,
    free_pages: c_ulong,
) -> (bool, c_int) {
    let mut watermark = watermark;
    // SAFETY: order is a retained allocation order.
    watermark += unsafe { bindings::rust_helper_compaction_compact_gap(order) };
    if order > PAGE_ALLOC_COSTLY_ORDER {
        watermark += low_wmark_pages(zone) - min_wmark_pages(zone);
    }

    let suitable = zone_watermark_ok(zone, 0, watermark, highest, alloc_cma(), free_pages);
    if suitable {
        if order > PAGE_ALLOC_COSTLY_ORDER {
            let fragindex = fragmentation_index(zone, order);
            if fragindex >= 0 && fragindex <= extfrag_threshold() {
                return (false, RESULT_NOT_SUITABLE_ZONE);
            }
        }
        (true, RESULT_CONTINUE)
    } else {
        (false, RESULT_SKIPPED)
    }
}

fn compaction_suit_allocation_order(
    zone: *mut Zone,
    order: c_int,
    highest: c_int,
    alloc_flags: u32,
    async_mode: bool,
    kcompactd: bool,
) -> c_int {
    let free_pages = if kcompactd && defrag_mode() {
        zone_page_state(zone, NR_FREE_PAGES_BLOCKS)
    } else {
        zone_page_state(zone, NR_FREE_PAGES)
    };
    let watermark = wmark_pages(zone, alloc_flags & alloc_wmark_mask());

    if zone_watermark_ok(zone, order, watermark, highest, alloc_flags, free_pages) {
        return RESULT_SUCCESS;
    }

    if order > PAGE_ALLOC_COSTLY_ORDER && async_mode && alloc_flags & alloc_cma() == 0 {
        // SAFETY: order is a retained allocation order.
        let gap = unsafe { bindings::rust_helper_compaction_compact_gap(order) };
        if !zone_watermark_ok(
            zone,
            0,
            watermark + gap,
            highest,
            0,
            zone_page_state(zone, NR_FREE_PAGES),
        ) {
            return RESULT_SKIPPED;
        }
    }

    let (suitable, result) = compaction_suitable_op(zone, order, watermark, highest, free_pages);
    trace_suitable(zone, order, result);
    if suitable {
        RESULT_CONTINUE
    } else {
        RESULT_SKIPPED
    }
}

fn prepare_scan(cc: *mut CompactControl, zone: *mut Zone, migratetype: c_int) {
    // SAFETY: cc is uninitialized scan state and zone is live.
    unsafe {
        bindings::rust_helper_compaction_prepare_scan(cc, zone, migratetype);
    }
}

fn isolate_migrate(cc: *mut CompactControl) -> c_int {
    // SAFETY: cc is initialized and exclusively owned by this scan.
    unsafe { bindings::rust_helper_compaction_isolate_migrate(cc) }
}

fn migrate_pages(cc: *mut CompactControl, nr_succeeded: &mut u32) -> c_int {
    // SAFETY: cc owns live migration lists and nr_succeeded is writable.
    unsafe { bindings::rust_helper_compaction_migrate_pages(cc, nr_succeeded) }
}

fn putback_pages(cc: *mut CompactControl) {
    // SAFETY: cc owns the isolated migration pages.
    unsafe {
        bindings::rust_helper_compaction_putback_pages(cc);
    }
}

fn release_free_pages(cc: *mut CompactControl) -> c_ulong {
    // SAFETY: cc owns every isolated free page and releases all of them.
    unsafe { bindings::rust_helper_compaction_release_free_pages(cc) }
}

fn vm_bug_on(condition: bool) {
    // SAFETY: This preserves the retained allocator invariant check.
    unsafe {
        bindings::rust_helper_compaction_vm_bug_on(condition);
    }
}

fn lru_add_drain() {
    // SAFETY: This drains local retained LRU batches.
    unsafe {
        bindings::rust_helper_compaction_lru_add_drain();
    }
}

fn lru_add_drain_zone(zone: *mut Zone) {
    // SAFETY: zone is live and the helper drains its local CPU batches.
    unsafe {
        bindings::rust_helper_compaction_lru_add_drain_zone(zone);
    }
}

fn drain_all_pages(zone: *mut Zone) {
    // SAFETY: zone is live and the helper drains its retained per-CPU lists.
    unsafe {
        bindings::rust_helper_compaction_drain_all_pages(zone);
    }
}

fn set_capture_zone(capc: *mut CaptureControl, zone: *mut Zone) {
    // SAFETY: capc is live and the helper preserves the release/acquire pair.
    unsafe {
        bindings::rust_helper_compaction_set_capture_zone(capc, zone);
    }
}

fn capture_page(capc: *const CaptureControl) -> *mut Page {
    // SAFETY: capc is live and the helper preserves its acquire ordering.
    unsafe { bindings::rust_helper_compaction_capture_page(capc) }
}

fn count_migrate_scanned(delta: c_ulong) {
    // SAFETY: delta is a completed scan count.
    unsafe {
        bindings::rust_helper_compaction_count_migrate_scanned(delta);
    }
}

fn count_free_scanned(delta: c_ulong) {
    // SAFETY: delta is a completed scan count.
    unsafe {
        bindings::rust_helper_compaction_count_free_scanned(delta);
    }
}

fn count_kcompactd_wake() {
    // SAFETY: The helper updates a retained vm event.
    unsafe {
        bindings::rust_helper_compaction_count_kcompactd_wake();
    }
}

fn count_kcompactd_migrate(delta: c_ulong) {
    // SAFETY: delta is a completed background scan count.
    unsafe {
        bindings::rust_helper_compaction_count_kcompactd_migrate(delta);
    }
}

fn count_kcompactd_free(delta: c_ulong) {
    // SAFETY: delta is a completed background scan count.
    unsafe {
        bindings::rust_helper_compaction_count_kcompactd_free(delta);
    }
}

fn trace_begin(cc: *mut CompactControl, start: c_ulong, end: c_ulong, sync: bool) {
    // SAFETY: cc and the zone bounds describe one live scan.
    unsafe {
        bindings::rust_helper_compaction_trace_begin(cc, start, end, sync);
    }
}

fn trace_end(cc: *mut CompactControl, start: c_ulong, end: c_ulong, sync: bool, result: c_int) {
    // SAFETY: cc and the zone bounds describe the completed scan.
    unsafe {
        bindings::rust_helper_compaction_trace_end(cc, start, end, sync, result);
    }
}

fn trace_migrate(nr_migratepages: u32, nr_succeeded: u32) {
    // SAFETY: Both counts describe one migration call.
    unsafe {
        bindings::rust_helper_compaction_trace_migrate(nr_migratepages, nr_succeeded);
    }
}

fn trace_finished(zone: *mut Zone, order: c_int, result: c_int) {
    // SAFETY: zone, order, and result describe one scan outcome.
    unsafe {
        bindings::rust_helper_compaction_trace_finished(zone, order, result);
    }
}

fn trace_suitable(zone: *mut Zone, order: c_int, result: c_int) {
    // SAFETY: zone, order, and result describe one suitability query.
    unsafe {
        bindings::rust_helper_compaction_trace_suitable(zone, order, result);
    }
}

fn trace_try(order: c_int, gfp_mask: u32, priority: c_int) {
    // SAFETY: All arguments describe one retained allocation request.
    unsafe {
        bindings::rust_helper_compaction_trace_try(order, gfp_mask, priority);
    }
}

fn mul_div(value: c_ulong, factor: c_ulong, divisor: c_ulong) -> c_ulong {
    // SAFETY: The helper performs the retained kernel 64-bit division.
    unsafe { bindings::rust_helper_compaction_mul_div(value, factor, divisor) }
}

fn fragmentation_score_node(pgdat: *mut Pgdat) -> u32 {
    let mut score = 0u32;
    let target_order = hpage_order() as u32;
    let node_pages = node_present_pages(pgdat) + 1;

    for zoneid in 0..MAX_NR_ZONES {
        let zone = zone_at(pgdat, zoneid);
        if !populated_zone(zone) {
            continue;
        }
        let zone_score = extfrag_for_order(zone, target_order);
        let weighted = mul_div(zone_present_pages(zone), zone_score as c_ulong, node_pages);
        score = score.wrapping_add(weighted as u32);
    }
    score
}

fn fragmentation_score_wmark(low: bool) -> u32 {
    let proactiveness = proactiveness();
    let wmark_low = 100u32.wrapping_sub(proactiveness);
    let leeway = core::cmp::min(10, wmark_low / 2);
    if low {
        wmark_low
    } else {
        core::cmp::min(wmark_low + leeway, 100)
    }
}

fn should_proactive_compact(pgdat: *mut Pgdat) -> bool {
    if proactiveness() == 0 || kswapd_running(pgdat) {
        return false;
    }

    fragmentation_score_node(pgdat) > fragmentation_score_wmark(false)
}

fn __compact_finished(cc: *mut CompactControl) -> c_int {
    let zone = control_zone(cc);
    let order = control_order(cc);
    let migratetype = control_migratetype(cc);

    if scanners_met(cc) {
        reset_cached_positions(zone);
        if control_direct(cc) {
            set_blockskip_flush(zone, true);
        }
        return if control_whole(cc) {
            RESULT_COMPLETE
        } else {
            RESULT_PARTIAL_SKIPPED
        };
    }

    if control_proactive(cc) {
        let pgdat = zone_pgdat(zone);
        if kswapd_running(pgdat) {
            return RESULT_PARTIAL_SKIPPED;
        }

        let score = extfrag_for_order(zone, hpage_order() as u32);
        let result = if score > fragmentation_score_wmark(true) {
            RESULT_CONTINUE
        } else {
            RESULT_SUCCESS
        };
        return if control_contended(cc) || fatal_signal_pending() {
            RESULT_CONTENDED
        } else {
            result
        };
    }

    if order == -1 {
        return RESULT_CONTINUE;
    }

    if !pageblock_aligned(control_migrate_pfn(cc)) {
        return RESULT_CONTINUE;
    }

    if defrag_mode() && !control_direct(cc) {
        return if zone_watermark_ok(
            zone,
            order,
            high_wmark_pages(zone),
            control_highest(cc),
            control_alloc_flags(cc),
            zone_page_state(zone, NR_FREE_PAGES_BLOCKS),
        ) {
            RESULT_SUCCESS
        } else {
            RESULT_CONTINUE
        };
    }

    for scan_order in order..NR_PAGE_ORDERS {
        if free_area_suitable(zone, scan_order, migratetype) {
            return RESULT_SUCCESS;
        }
    }

    if control_contended(cc) || fatal_signal_pending() {
        RESULT_CONTENDED
    } else {
        RESULT_NO_SUITABLE_PAGE
    }
}

fn compact_finished(cc: *mut CompactControl) -> c_int {
    let mut result = __compact_finished(cc);
    trace_finished(control_zone(cc), control_order(cc), result);
    if result == RESULT_NO_SUITABLE_PAGE {
        result = RESULT_CONTINUE;
    }
    result
}

fn compact_zone(cc: *mut CompactControl, capc: *mut CaptureControl) -> c_int {
    let zone = control_zone(cc);
    let order = control_order(cc);
    let gfp_mask = control_gfp(cc);
    let migratetype = gfp_migratetype(gfp_mask);
    prepare_scan(cc, zone, migratetype);

    let mut result;
    if order != -1 {
        result = compaction_suit_allocation_order(
            zone,
            order,
            control_highest(cc),
            control_alloc_flags(cc),
            control_mode(cc) == MIGRATE_ASYNC,
            !control_direct(cc),
        );
        if result != RESULT_CONTINUE {
            return result;
        }
    }

    if compaction_restarting(zone, order) && blockskip_flush(zone) {
        set_blockskip_flush(zone, false);
        // SAFETY: zone is live and Rust selected the restart reset.
        unsafe {
            bindings::rust_helper_compaction_reset_zone_isolation(zone);
        }
    }

    let start_pfn = zone_start_pfn(zone);
    let end_pfn = zone_end_pfn(zone);
    let sync = control_mode(cc) != MIGRATE_ASYNC;
    set_control_fast_start(cc, 0);

    if control_whole(cc) {
        set_control_migrate_pfn(cc, start_pfn);
        set_control_free_pfn(cc, pageblock_start(end_pfn - 1));
    } else {
        let mut migrate_pfn = cached_migrate(zone, sync);
        let mut free_pfn = cached_free(zone);

        if free_pfn < start_pfn || free_pfn >= end_pfn {
            free_pfn = pageblock_start(end_pfn - 1);
            set_cached_free(zone, free_pfn);
        }
        if migrate_pfn < start_pfn || migrate_pfn >= end_pfn {
            migrate_pfn = start_pfn;
            set_cached_migrate(zone, false, migrate_pfn);
            set_cached_migrate(zone, true, migrate_pfn);
        }
        set_control_migrate_pfn(cc, migrate_pfn);
        set_control_free_pfn(cc, free_pfn);

        if migrate_pfn <= init_migrate(zone) {
            set_control_whole(cc, true);
        }
    }

    let mut last_migrated_pfn = 0;
    let mut update_cached = !sync && cached_migrate(zone, false) == cached_migrate(zone, true);

    trace_begin(cc, start_pfn, end_pfn, sync);
    lru_add_drain();

    'scan: loop {
        result = compact_finished(cc);
        if result != RESULT_CONTINUE {
            break;
        }

        let iteration_start = control_migrate_pfn(cc);
        let finish = pageblock_start(last_migrated_pfn) == pageblock_start(iteration_start);
        set_control_finish(cc, finish);

        'rescan: loop {
            let isolate_status = isolate_migrate(cc);
            if isolate_status == 0 {
                result = RESULT_CONTENDED;
                putback_pages(cc);
                set_control_nr_migrate(cc, 0);
                break 'scan;
            }

            if isolate_status == 1 {
                if update_cached {
                    let async_pfn = cached_migrate(zone, false);
                    set_cached_migrate(zone, true, async_pfn);
                }
            } else {
                update_cached = false;
                let migrated_at = pageblock_start(control_migrate_pfn(cc) - 1);
                last_migrated_pfn = if migrated_at > start_pfn {
                    migrated_at
                } else {
                    start_pfn
                };
            }

            if isolate_status != 1 {
                let nr_migratepages = control_nr_migrate(cc);
                let mut nr_succeeded = 0u32;
                let migrate_err = migrate_pages(cc, &mut nr_succeeded);
                trace_migrate(nr_migratepages, nr_succeeded);
                set_control_nr_migrate(cc, 0);

                if migrate_err != 0 {
                    putback_pages(cc);
                    if migrate_err == -(bindings::ENOMEM as c_int) && !scanners_met(cc) {
                        result = RESULT_CONTENDED;
                        break 'scan;
                    }

                    if !pageblock_aligned(control_migrate_pfn(cc))
                        && !control_ignore_skip(cc)
                        && !control_finish(cc)
                        && control_mode(cc) < MIGRATE_SYNC
                    {
                        set_control_finish(cc, true);
                        if control_order(cc) == hpage_order() {
                            last_migrated_pfn = 0;
                        }
                        continue 'rescan;
                    }
                }

                if !capc.is_null() && !capture_page(capc).is_null() {
                    result = RESULT_SUCCESS;
                    break 'scan;
                }
            }

            if control_order(cc) > 0 && last_migrated_pfn != 0 {
                let current_block = block_start(control_migrate_pfn(cc), control_order(cc));
                if last_migrated_pfn < current_block {
                    lru_add_drain_zone(zone);
                    last_migrated_pfn = 0;
                }
            }
            break 'rescan;
        }
    }

    if control_nr_free(cc) > 0 {
        let free_pfn = release_free_pages(cc);
        set_control_nr_free(cc, 0);
        vm_bug_on(free_pfn == 0);
        let aligned = pageblock_start(free_pfn);
        if aligned > cached_free(zone) {
            set_cached_free(zone, aligned);
        }
    }

    count_migrate_scanned(control_total_migrate(cc));
    count_free_scanned(control_total_free(cc));
    trace_end(cc, start_pfn, end_pfn, sync, result);
    vm_bug_on(!control_migrate_empty(cc));
    result
}

fn compact_zone_order(
    zone: *mut Zone,
    order: c_int,
    gfp_mask: u32,
    priority: c_int,
    alloc_flags: u32,
    highest: c_int,
    capc: *mut CaptureControl,
) -> c_int {
    let mode = if priority == PRIO_ASYNC {
        MIGRATE_ASYNC
    } else {
        MIGRATE_SYNC_LIGHT
    };
    let whole = priority == PRIO_SYNC_FULL;
    let mut control = Control::new(
        zone,
        order,
        order,
        gfp_mask,
        mode,
        alloc_flags,
        highest,
        true,
        false,
        whole,
        whole,
        whole,
    );
    compact_zone(control.ptr(), capc)
}

fn try_to_compact_pages_op(
    gfp_mask: u32,
    order: c_int,
    alloc_flags: u32,
    ac: *const AllocContext,
    priority: c_int,
    capc: *mut CaptureControl,
) -> c_int {
    if !gfp_allowed(gfp_mask) {
        return RESULT_SKIPPED;
    }

    let highest = alloc_context_highest(ac);
    trace_try(order, gfp_mask, priority);
    let mut result = RESULT_SKIPPED;
    let mut position = 0u32;

    loop {
        let zone = zonelist_zone(ac, position);
        if zone.is_null() {
            break;
        }
        position += 1;

        if !cpuset_zone_allowed(zone, alloc_flags, gfp_mask) {
            continue;
        }

        if priority > PRIO_SYNC_FULL && compaction_deferred_op(zone, order) {
            if RESULT_DEFERRED > result {
                result = RESULT_DEFERRED;
            }
            continue;
        }

        if !capc.is_null() {
            set_capture_zone(capc, zone);
        }

        let mut status =
            compact_zone_order(zone, order, gfp_mask, priority, alloc_flags, highest, capc);

        if !capc.is_null() {
            set_capture_zone(capc, ptr::null_mut());
            if !capture_page(capc).is_null() {
                status = RESULT_SUCCESS;
            }
        }

        if status > result {
            result = status;
        }

        if status == RESULT_SUCCESS {
            compaction_defer_reset_op(zone, order, false);
            break;
        }

        if priority != PRIO_ASYNC && (status == RESULT_COMPLETE || status == RESULT_PARTIAL_SKIPPED)
        {
            defer_compaction_op(zone, order);
        }

        if (priority == PRIO_ASYNC && need_resched()) || fatal_signal_pending() {
            break;
        }
    }

    result
}

/// # Safety
///
/// `gfp_mask`, `order`, `alloc_flags`, `ac`, `priority`, and `capc` must
/// match the allocation request and its live capture context.
#[export]
unsafe extern "C" fn try_to_compact_pages(
    gfp_mask: u32,
    order: u32,
    alloc_flags: u32,
    ac: *const AllocContext,
    priority: u32,
    capc: *mut CaptureControl,
) -> u32 {
    if enter(Entry::TryCompact) {
        return RESULT_SKIPPED as u32;
    }

    if check_progress(Entry::TryCompact) {
        rollback(Entry::TryCompact);
        return RESULT_SKIPPED as u32;
    }

    let result = if ac.is_null() {
        RESULT_SKIPPED
    } else {
        try_to_compact_pages_op(
            gfp_mask,
            order as c_int,
            alloc_flags,
            ac,
            priority as c_int,
            capc,
        )
    };
    complete(Entry::TryCompact);
    result as u32
}

/// # Safety
///
/// `pgdat` must remain live through the retained zone traversal.
#[export]
unsafe extern "C" fn reset_isolation_suitable(pgdat: *mut Pgdat) {
    if enter(Entry::ResetIsolation) {
        return;
    }
    if check_progress(Entry::ResetIsolation) {
        rollback(Entry::ResetIsolation);
        return;
    }
    reset_isolation_op(pgdat);
    complete(Entry::ResetIsolation);
}

/// # Safety
///
/// `zone` must remain live and `highest` must select one of its zones.
#[export]
unsafe extern "C" fn compaction_suitable(
    zone: *mut Zone,
    order: c_int,
    watermark: c_ulong,
    highest: c_int,
) -> bool {
    if enter(Entry::Suitable) {
        return false;
    }
    if check_progress(Entry::Suitable) {
        rollback(Entry::Suitable);
        return false;
    }

    let free_pages = zone_page_state(zone, NR_FREE_PAGES);
    let (suitable, result) = compaction_suitable_op(zone, order, watermark, highest, free_pages);
    trace_suitable(zone, order, result);
    complete(Entry::Suitable);
    suitable
}

/// # Safety
///
/// `zone` must remain live and `order` must be a valid allocation order.
#[export]
unsafe extern "C" fn compaction_defer_reset(zone: *mut Zone, order: c_int, alloc_success: bool) {
    if enter(Entry::DeferReset) {
        return;
    }
    if check_progress(Entry::DeferReset) {
        rollback(Entry::DeferReset);
        return;
    }
    compaction_defer_reset_op(zone, order, alloc_success);
    complete(Entry::DeferReset);
}

/// # Safety
///
/// `ac` must remain live and `order` and `gfp_mask` must match its list.
#[export]
unsafe extern "C" fn compaction_zonelist_suitable(
    ac: *mut AllocContext,
    order: c_int,
    alloc_flags: c_int,
    gfp_mask: u32,
) -> bool {
    if enter(Entry::ZonelistSuitable) {
        return false;
    }
    if check_progress(Entry::ZonelistSuitable) {
        rollback(Entry::ZonelistSuitable);
        return false;
    }

    if ac.is_null() || order <= 0 {
        complete(Entry::ZonelistSuitable);
        return false;
    }

    let highest = alloc_context_highest(ac);
    let mut position = 0u32;
    loop {
        let zone = zonelist_zone(ac, position);
        if zone.is_null() {
            break;
        }
        position += 1;

        if !cpuset_zone_allowed(zone, alloc_flags as u32, gfp_mask) {
            continue;
        }

        let available = zone_reclaimable_pages(zone) / order as c_ulong
            + zone_page_state_snapshot(zone, NR_FREE_PAGES);
        if compaction_suitable_op(zone, order, min_wmark_pages(zone), highest, available).0 {
            complete(Entry::ZonelistSuitable);
            return true;
        }
    }

    complete(Entry::ZonelistSuitable);
    false
}

#[inline]
fn request_order(pgdat: *mut Pgdat) -> c_int {
    // SAFETY: pgdat is live and owns its retained request fields.
    unsafe { bindings::rust_helper_compaction_request_order(pgdat) }
}

#[inline]
fn set_request_order(pgdat: *mut Pgdat, order: c_int) {
    // SAFETY: pgdat is live and this helper updates only its request field.
    unsafe {
        bindings::rust_helper_compaction_set_request_order(pgdat, order);
    }
}

#[inline]
fn request_highest(pgdat: *mut Pgdat) -> c_int {
    // SAFETY: pgdat is live and owns its retained request fields.
    unsafe { bindings::rust_helper_compaction_request_highest(pgdat) }
}

#[inline]
fn set_request_highest(pgdat: *mut Pgdat, highest: c_int) {
    // SAFETY: pgdat is live and this helper updates only its request field.
    unsafe {
        bindings::rust_helper_compaction_set_request_highest(pgdat, highest);
    }
}

#[inline]
fn request_trigger(pgdat: *mut Pgdat) -> bool {
    // SAFETY: pgdat is live and owns its retained trigger field.
    unsafe { bindings::rust_helper_compaction_request_trigger(pgdat) }
}

#[inline]
fn set_request_trigger(pgdat: *mut Pgdat, trigger: bool) {
    // SAFETY: pgdat is live and this helper updates only its trigger field.
    unsafe {
        bindings::rust_helper_compaction_set_request_trigger(pgdat, trigger);
    }
}

#[inline]
fn task(pgdat: *mut Pgdat) -> *mut Task {
    // SAFETY: pgdat is live and owns its retained daemon pointer.
    unsafe { bindings::rust_helper_compaction_task(pgdat) }
}

#[inline]
fn set_task(pgdat: *mut Pgdat, task: *mut Task) {
    // SAFETY: pgdat is live and the caller owns the task transition.
    unsafe {
        bindings::rust_helper_compaction_set_task(pgdat, task);
    }
}

#[inline]
fn node_data(nid: c_int) -> *mut Pgdat {
    // SAFETY: nid identifies a node installed by memory management.
    unsafe { bindings::rust_helper_compaction_node_data(nid) }
}

fn create_task(
    pgdat: *mut Pgdat,
    nid: c_int,
    threadfn: unsafe extern "C" fn(*mut c_void) -> c_int,
) -> *mut Task {
    // SAFETY: pgdat is live and threadfn is a valid callback for the task.
    unsafe { bindings::rust_helper_compaction_create_task(pgdat, nid, Some(threadfn)) }
}

#[inline]
fn wake_task(task: *mut Task) {
    // SAFETY: task is a live newly created task.
    unsafe {
        bindings::rust_helper_compaction_wake_task(task);
    }
}

#[inline]
fn stop_task(task: *mut Task) {
    // SAFETY: task is a live daemon owned by the stopped node.
    unsafe {
        bindings::rust_helper_compaction_stop_task(task);
    }
}

#[inline]
fn task_is_err(task: *const Task) -> bool {
    // SAFETY: task is the result of retained kthread creation.
    unsafe { bindings::rust_helper_compaction_task_is_err(task) }
}

#[inline]
fn report_create_error(nid: c_int, task: *const Task) {
    // SAFETY: task is the failed creation result for nid.
    unsafe {
        bindings::rust_helper_compaction_report_create_error(nid, task);
    }
}

fn set_task_flags() {
    // SAFETY: The helper marks only the current daemon task.
    unsafe {
        bindings::rust_helper_compaction_set_task_flags();
    }
}

fn clear_task_flags() {
    // SAFETY: The helper clears only the current daemon task marker.
    unsafe {
        bindings::rust_helper_compaction_clear_task_flags();
    }
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
fn task_has_flags() -> bool {
    // SAFETY: This queries the current task through retained task layout.
    unsafe { bindings::rust_helper_compaction_task_has_flags() }
}

fn set_freezable() {
    // SAFETY: The helper marks the current daemon task freezable.
    unsafe {
        bindings::rust_helper_compaction_set_freezable();
    }
}

#[inline]
fn should_stop() -> bool {
    // SAFETY: This queries the current daemon's retained kthread state.
    unsafe { bindings::rust_helper_compaction_should_stop() }
}

fn wait_freezable(
    pgdat: *mut Pgdat,
    timeout: c_long,
    condition: unsafe extern "C" fn(*mut c_void) -> bool,
) -> c_long {
    // SAFETY: pgdat is live and condition accepts its back-pointer.
    unsafe {
        bindings::rust_helper_compaction_wait_freezable(
            pgdat,
            timeout,
            Some(condition),
            pgdat.cast::<c_void>(),
        )
    }
}

#[inline]
fn wait_has_sleeper(pgdat: *mut Pgdat) -> bool {
    // SAFETY: pgdat is live and owns the retained wait queue.
    unsafe { bindings::rust_helper_compaction_wait_has_sleeper(pgdat) }
}

#[inline]
fn wake_wait(pgdat: *mut Pgdat) {
    // SAFETY: pgdat is live and owns the retained wait queue.
    unsafe {
        bindings::rust_helper_compaction_wake_wait(pgdat);
    }
}

#[inline]
fn psi_enter(flags: &mut c_ulong) {
    // SAFETY: flags is writable storage for the PSI nesting state.
    unsafe {
        bindings::rust_helper_compaction_psi_enter(flags);
    }
}

#[inline]
fn psi_leave(flags: &mut c_ulong) {
    // SAFETY: flags contains the matching PSI nesting state.
    unsafe {
        bindings::rust_helper_compaction_psi_leave(flags);
    }
}

fn trace_kcompactd_wake(nid: c_int, order: c_int, highest: c_int) {
    // SAFETY: The arguments describe one background request.
    unsafe {
        bindings::rust_helper_compaction_trace_kcompactd_wake(nid, order, highest);
    }
}

fn trace_kcompactd_sleep(nid: c_int) {
    // SAFETY: nid identifies the sleeping node daemon.
    unsafe {
        bindings::rust_helper_compaction_trace_kcompactd_sleep(nid);
    }
}

fn trace_wakeup_kcompactd(nid: c_int, order: c_int, highest: c_int) {
    // SAFETY: The arguments describe one accepted wake request.
    unsafe {
        bindings::rust_helper_compaction_trace_wakeup_kcompactd(nid, order, highest);
    }
}

/// # Safety
///
/// `data` must point to the live memory node used for wait and request state.
unsafe extern "C" fn work_requested_callback(data: *mut c_void) -> bool {
    let pgdat = data.cast::<Pgdat>();
    // SAFETY: The wait helper passes the live pgdat supplied to it.
    let order = unsafe { bindings::rust_helper_compaction_request_order(pgdat) };
    if order > 0 {
        return true;
    }
    // SAFETY: This queries the current daemon's retained kthread state.
    if unsafe { bindings::rust_helper_compaction_should_stop() } {
        return true;
    }
    // SAFETY: pgdat remains live while the wait condition is evaluated.
    unsafe { bindings::rust_helper_compaction_request_trigger(pgdat) }
}

fn kcompactd_node_suitable(pgdat: *mut Pgdat) -> bool {
    let order = request_order(pgdat);
    let highest = request_highest(pgdat);
    let alloc_flags = if defrag_mode() {
        alloc_wmark_high()
    } else {
        alloc_wmark_min()
    };

    for zoneid in 0..=highest {
        let zone = zone_at(pgdat, zoneid);
        if !populated_zone(zone) {
            continue;
        }
        if compaction_suit_allocation_order(zone, order, highest, alloc_flags, false, true)
            == RESULT_CONTINUE
        {
            return true;
        }
    }
    false
}

fn kcompactd_do_work(pgdat: *mut Pgdat) {
    let order = request_order(pgdat);
    let highest = request_highest(pgdat);
    let alloc_flags = if defrag_mode() {
        alloc_wmark_high()
    } else {
        alloc_wmark_min()
    };
    let mut control = Control::new(
        ptr::null_mut(),
        order,
        order,
        GFP_KERNEL,
        MIGRATE_SYNC_LIGHT,
        alloc_flags,
        highest,
        false,
        false,
        false,
        false,
        false,
    );

    trace_kcompactd_wake(pgdat_id(pgdat), order, highest);
    count_kcompactd_wake();

    for zoneid in 0..=highest {
        let zone = zone_at(pgdat, zoneid);
        if !populated_zone(zone) || compaction_deferred_op(zone, order) {
            continue;
        }

        if compaction_suit_allocation_order(zone, order, zoneid, alloc_flags, false, true)
            != RESULT_CONTINUE
        {
            continue;
        }

        if should_stop() {
            return;
        }

        set_control_zone(control.ptr(), zone);
        let status = compact_zone(control.ptr(), ptr::null_mut());

        if status == RESULT_SUCCESS {
            compaction_defer_reset_op(zone, order, false);
        } else if status == RESULT_PARTIAL_SKIPPED || status == RESULT_COMPLETE {
            drain_all_pages(zone);
            defer_compaction_op(zone, order);
        }

        count_kcompactd_migrate(control_total_migrate(control.ptr()));
        count_kcompactd_free(control_total_free(control.ptr()));
    }

    if request_order(pgdat) <= order {
        set_request_order(pgdat, 0);
    }
    if request_highest(pgdat) >= highest {
        set_request_highest(pgdat, pgdat_nr_zones(pgdat) - 1);
    }
}

fn pgdat_id(pgdat: *mut Pgdat) -> c_int {
    // SAFETY: pgdat is live and owns its retained node id.
    unsafe { bindings::rust_helper_compaction_pgdat_id(pgdat) }
}

fn compact_node_internal(pgdat: *mut Pgdat, proactive: bool) -> c_int {
    let mode = if proactive {
        MIGRATE_SYNC_LIGHT
    } else {
        MIGRATE_SYNC
    };
    let mut control = Control::new(
        ptr::null_mut(),
        -1,
        0,
        GFP_KERNEL,
        mode,
        0,
        0,
        false,
        proactive,
        true,
        true,
        false,
    );

    for zoneid in 0..MAX_NR_ZONES {
        let zone = zone_at(pgdat, zoneid);
        if !populated_zone(zone) {
            continue;
        }
        if fatal_signal_pending() {
            return -(bindings::EINTR as c_int);
        }

        set_control_zone(control.ptr(), zone);
        compact_zone(control.ptr(), ptr::null_mut());

        if proactive {
            count_kcompactd_migrate(control_total_migrate(control.ptr()));
            count_kcompactd_free(control_total_free(control.ptr()));
        }
    }
    0
}

/// # Safety
///
/// `pgdat` must remain live while Rust compacts all populated zones.
#[export]
unsafe extern "C" fn rust_compaction_compact_node(pgdat: *mut Pgdat, proactive: bool) -> c_int {
    compact_node_internal(pgdat, proactive)
}

fn wakeup_kcompactd_op(pgdat: *mut Pgdat, order: c_int, highest: c_int) {
    if order == 0 {
        return;
    }

    if request_order(pgdat) < order {
        set_request_order(pgdat, order);
    }
    if request_highest(pgdat) > highest {
        set_request_highest(pgdat, highest);
    }

    if !wait_has_sleeper(pgdat) || !kcompactd_node_suitable(pgdat) {
        return;
    }

    let nid = pgdat_id(pgdat);
    trace_wakeup_kcompactd(nid, order, highest);
    wake_wait(pgdat);
}

/// # Safety
///
/// `data` must point to the live memory node published to the kthread.
unsafe extern "C" fn kcompactd_worker(data: *mut c_void) -> c_int {
    let pgdat = data.cast::<Pgdat>();
    let default_timeout = fragment_timeout();
    let mut timeout = default_timeout;

    set_task_flags();
    set_freezable();

    // SAFETY: The kthread passes the live pgdat supplied at creation.
    unsafe {
        bindings::rust_helper_compaction_set_request_order(pgdat, 0);
        let highest = bindings::rust_helper_compaction_pgdat_nr_zones(pgdat) - 1;
        bindings::rust_helper_compaction_set_request_highest(pgdat, highest);
    }

    while !should_stop() {
        if proactiveness() == 0 {
            timeout = max_schedule_timeout();
        }

        let nid = pgdat_id(pgdat);
        trace_kcompactd_sleep(nid);

        let waited = wait_freezable(pgdat, timeout, work_requested_callback);
        if waited != 0 && !request_trigger(pgdat) {
            let mut flags = 0;
            psi_enter(&mut flags);
            kcompactd_do_work(pgdat);
            psi_leave(&mut flags);
            timeout = default_timeout;
            continue;
        }

        timeout = default_timeout;
        if should_proactive_compact(pgdat) {
            let previous = fragmentation_score_node(pgdat);
            compact_node_internal(pgdat, true);
            let current = fragmentation_score_node(pgdat);
            if current >= previous {
                timeout = default_timeout << MAX_DEFER_SHIFT;
            }
        }

        if request_trigger(pgdat) {
            set_request_trigger(pgdat, false);
        }
    }

    clear_task_flags();
    0
}

/// # Safety
///
/// `pgdat` must remain live while its request is published to the daemon.
#[export]
unsafe extern "C" fn wakeup_kcompactd(pgdat: *mut Pgdat, order: c_int, highest: c_int) {
    if enter(Entry::WakeupKcompactd) {
        return;
    }
    if check_progress(Entry::WakeupKcompactd) {
        rollback(Entry::WakeupKcompactd);
        return;
    }
    wakeup_kcompactd_op(pgdat, order, highest);
    complete(Entry::WakeupKcompactd);
}

/// # Safety
///
/// `nid` must identify a node installed by memory management.
#[export]
unsafe extern "C" fn kcompactd_run(nid: c_int) {
    if enter(Entry::Run) {
        return;
    }
    if check_progress(Entry::Run) {
        rollback(Entry::Run);
        return;
    }

    let pgdat = node_data(nid);
    if !task(pgdat).is_null() {
        complete(Entry::Run);
        return;
    }

    let created = create_task(pgdat, nid, kcompactd_worker);
    set_task(pgdat, created);
    if task_is_err(created) {
        report_create_error(nid, created);
        set_task(pgdat, ptr::null_mut());
    } else {
        wake_task(created);
    }
    complete(Entry::Run);
}

/// # Safety
///
/// `nid` must identify a node whose daemon lifecycle is being stopped.
#[export]
unsafe extern "C" fn kcompactd_stop(nid: c_int) {
    if enter(Entry::Stop) {
        return;
    }
    if check_progress(Entry::Stop) {
        rollback(Entry::Stop);
        return;
    }

    let pgdat = node_data(nid);
    let daemon = task(pgdat);
    if !daemon.is_null() {
        stop_task(daemon);
        set_task(pgdat, ptr::null_mut());
    }
    complete(Entry::Stop);
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
fn test_run_stop(nid: c_int, pgdat: *mut Pgdat) {
    let saved = task(pgdat);
    set_task(pgdat, ptr::null_mut());
    // SAFETY: The synchronized test fixture temporarily replaces its task.
    unsafe {
        kcompactd_stop(nid);
    }
    set_task(pgdat, saved);
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    ABORT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry > TEST_ENTRY_COUNT as u32 || stage >= TEST_STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_run(
    entry: u32,
    nid: c_int,
    pgdat: *mut Pgdat,
    zone: *mut Zone,
    order: c_int,
    gfp_mask: u32,
    alloc_flags: c_int,
    highest: c_int,
    alloc_success: bool,
) -> i64 {
    match entry {
        ENTRY_TRY_COMPACT => {
            // SAFETY: Test runs use a disallowed GFP mask before any context
            // dereference, so null ac and capc are intentionally accepted.
            unsafe {
                let _ = try_to_compact_pages(
                    0,
                    order as u32,
                    alloc_flags as u32,
                    ptr::null(),
                    PRIO_ASYNC as u32,
                    ptr::null_mut(),
                );
            }
        }
        ENTRY_RESET_ISOLATION => {
            // SAFETY: The KUnit fixture supplies a live node.
            unsafe {
                reset_isolation_suitable(pgdat);
            }
        }
        ENTRY_SUITABLE => {
            // SAFETY: The KUnit fixture supplies a live zone.
            unsafe {
                let _ = compaction_suitable(zone, order, min_wmark_pages(zone), highest);
            }
        }
        ENTRY_DEFER_RESET => {
            // SAFETY: The KUnit fixture supplies a live zone.
            unsafe {
                compaction_defer_reset(zone, order, alloc_success);
            }
        }
        ENTRY_ZONELIST_SUITABLE => {
            // SAFETY: Null ac is handled as an empty zonelist by the entry.
            unsafe {
                let _ = compaction_zonelist_suitable(ptr::null_mut(), order, alloc_flags, gfp_mask);
            }
        }
        ENTRY_WAKEUP_KCOMPACTD => {
            // SAFETY: Order zero leaves request and wait state unchanged.
            unsafe {
                wakeup_kcompactd(pgdat, 0, highest);
            }
        }
        ENTRY_KCOMPACTD_RUN => {
            // SAFETY: The test node already owns a live daemon.
            unsafe {
                kcompactd_run(nid);
            }
        }
        ENTRY_KCOMPACTD_STOP => test_run_stop(nid, pgdat),
        _ => {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return -1;
        }
    }

    if clear_abort() {
        TEST_ABORT_RESULT
    } else {
        0
    }
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_policy() -> bool {
    let hpage = hpage_order();
    hpage >= 0
        && MAX_DEFER_SHIFT > 0
        && alloc_wmark_min() != alloc_wmark_high()
        && alloc_wmark_mask() != 0
}

#[cfg(CONFIG_COMPACTION_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_compaction_state_test_task_state_clear() -> bool {
    !task_has_flags()
}
