// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for page-reclaim admission and scan state.
//!
//! Rust owns scan-control lifetime and policy, scan-cost folding, reclaim
//! admission, throttle and wait decisions, cgroup and node traversal,
//! priority and retry transitions, congestion state, and progress recovery.
//! C retains task, signal, wait-queue, memcg, zonelist, counter, watermark,
//! compaction, LRU, slab, tracing, and accounting primitives.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::ffi::c_void;
use core::ptr;
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Memcg = bindings::mem_cgroup;
type Nodemask = bindings::nodemask_t;
type Pgdat = bindings::pglist_data;
type Scan = bindings::scan_control;
type Zonelist = bindings::zonelist;
type Zoneref = bindings::zoneref;
type Zone = bindings::zone;

const ENTRY_ALLOW: u32 = 1;
const ENTRY_THROTTLE: u32 = 2;
const ENTRY_SHRINK_NODE: u32 = 3;
const ENTRY_SHRINK_ZONES: u32 = 4;
const ENTRY_DO_TRY: u32 = 5;
const ENTRY_TRY_TO: u32 = 6;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
const TEST_ENTRY_COUNT: usize = 6;
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
const TEST_STAGE_COUNT: usize = 4;
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
const TEST_ABORT_RESULT: i64 = -(bindings::EIO as i64);

const FLAG_FORCE_DEACTIVATE: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_FORCE_DEACTIVATE as c_int;
const FLAG_SKIPPED_DEACTIVATE: c_int =
    bindings::RUST_DIRECT_RECLAIM_FLAG_SKIPPED_DEACTIVATE as c_int;
const FLAG_MAY_WRITEPAGE: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MAY_WRITEPAGE as c_int;
const FLAG_MAY_UNMAP: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MAY_UNMAP as c_int;
const FLAG_MAY_SWAP: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MAY_SWAP as c_int;
const FLAG_NO_CACHE_TRIM_MODE: c_int =
    bindings::RUST_DIRECT_RECLAIM_FLAG_NO_CACHE_TRIM_MODE as c_int;
const FLAG_CACHE_TRIM_MODE_FAILED: c_int =
    bindings::RUST_DIRECT_RECLAIM_FLAG_CACHE_TRIM_MODE_FAILED as c_int;
const FLAG_PROACTIVE: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_PROACTIVE as c_int;
const FLAG_MEMCG_LOW_RECLAIM: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MEMCG_LOW_RECLAIM as c_int;
const FLAG_MEMCG_LOW_SKIPPED: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MEMCG_LOW_SKIPPED as c_int;
const FLAG_MEMCG_FULL_WALK: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MEMCG_FULL_WALK as c_int;
const FLAG_HIBERNATION_MODE: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_HIBERNATION_MODE as c_int;
const FLAG_COMPACTION_READY: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_COMPACTION_READY as c_int;
const FLAG_CACHE_TRIM_MODE: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_CACHE_TRIM_MODE as c_int;
const FLAG_FILE_IS_TINY: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_FILE_IS_TINY as c_int;
const FLAG_NO_DEMOTION: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_NO_DEMOTION as c_int;

const FLAGS: [c_int; 16] = [
    FLAG_FORCE_DEACTIVATE,
    FLAG_SKIPPED_DEACTIVATE,
    FLAG_MAY_WRITEPAGE,
    FLAG_MAY_UNMAP,
    FLAG_MAY_SWAP,
    FLAG_NO_CACHE_TRIM_MODE,
    FLAG_CACHE_TRIM_MODE_FAILED,
    FLAG_PROACTIVE,
    FLAG_MEMCG_LOW_RECLAIM,
    FLAG_MEMCG_LOW_SKIPPED,
    FLAG_MEMCG_FULL_WALK,
    FLAG_HIBERNATION_MODE,
    FLAG_COMPACTION_READY,
    FLAG_CACHE_TRIM_MODE,
    FLAG_FILE_IS_TINY,
    FLAG_NO_DEMOTION,
];

const NR_DIRTY: c_int = bindings::RUST_DIRECT_RECLAIM_NR_DIRTY as c_int;
const NR_CONGESTED: c_int = bindings::RUST_DIRECT_RECLAIM_NR_CONGESTED as c_int;
const NR_WRITEBACK: c_int = bindings::RUST_DIRECT_RECLAIM_NR_WRITEBACK as c_int;
const NR_IMMEDIATE: c_int = bindings::RUST_DIRECT_RECLAIM_NR_IMMEDIATE as c_int;
const NR_TAKEN: c_int = bindings::RUST_DIRECT_RECLAIM_NR_TAKEN as c_int;

const SWAP_CLUSTER_MAX: c_ulong = bindings::RUST_DIRECT_RECLAIM_SWAP_CLUSTER_MAX as c_ulong;
const DEF_PRIORITY: c_int = bindings::RUST_DIRECT_RECLAIM_DEF_PRIORITY as c_int;
const PAGE_ALLOC_COSTLY_ORDER: c_int =
    bindings::RUST_DIRECT_RECLAIM_PAGE_ALLOC_COSTLY_ORDER as c_int;
const MAX_PAGE_ORDER: c_int = bindings::RUST_DIRECT_RECLAIM_MAX_PAGE_ORDER as c_int;
const ZONE_NORMAL: c_int = bindings::RUST_DIRECT_RECLAIM_ZONE_NORMAL as c_int;
const MAX_NR_ZONES: c_int = bindings::RUST_DIRECT_RECLAIM_MAX_NR_ZONES as c_int;
const GFP_HIGHMEM: u32 = bindings::RUST_DIRECT_RECLAIM_GFP_HIGHMEM;
const GFP_FS: u32 = bindings::RUST_DIRECT_RECLAIM_GFP_FS;
const DEACTIVATE_ANON: u32 = bindings::RUST_DIRECT_RECLAIM_DEACTIVATE_ANON;
const DEACTIVATE_FILE: u32 = bindings::RUST_DIRECT_RECLAIM_DEACTIVATE_FILE;

const STAT_NR_FREE_PAGES: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_NR_FREE_PAGES as c_int;
const STAT_NR_LRU_BASE: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_NR_LRU_BASE as c_int;
const STAT_NR_ACTIVE_ANON: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_NR_ACTIVE_ANON as c_int;
const STAT_NR_ACTIVE_FILE: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_NR_ACTIVE_FILE as c_int;
const STAT_NR_INACTIVE_ANON: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_NR_INACTIVE_ANON as c_int;
const STAT_NR_INACTIVE_FILE: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_NR_INACTIVE_FILE as c_int;
const STAT_PGROTATE_ANON: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_PGROTATE_ANON as c_int;
const STAT_WORKINGSET_RESTORE_ANON: c_int =
    bindings::RUST_DIRECT_RECLAIM_STAT_WORKINGSET_RESTORE_ANON as c_int;
const STAT_NR_VMSCAN_WRITE: c_int = bindings::RUST_DIRECT_RECLAIM_STAT_NR_VMSCAN_WRITE as c_int;
const STAT_WORKINGSET_ACTIVATE_ANON: c_int =
    bindings::RUST_DIRECT_RECLAIM_STAT_WORKINGSET_ACTIVATE_ANON as c_int;
const STAT_WORKINGSET_ACTIVATE_FILE: c_int =
    bindings::RUST_DIRECT_RECLAIM_STAT_WORKINGSET_ACTIVATE_FILE as c_int;

const WORKINGSET_ANON: usize = bindings::RUST_DIRECT_RECLAIM_WORKINGSET_ANON as usize;
const WORKINGSET_FILE: usize = bindings::RUST_DIRECT_RECLAIM_WORKINGSET_FILE as usize;
const LRU_INACTIVE_ANON: c_int = bindings::RUST_DIRECT_RECLAIM_LRU_INACTIVE_ANON as c_int;
const LRU_INACTIVE_FILE: c_int = bindings::RUST_DIRECT_RECLAIM_LRU_INACTIVE_FILE as c_int;

const THROTTLE_WRITEBACK: c_int = bindings::RUST_DIRECT_RECLAIM_THROTTLE_WRITEBACK as c_int;
const THROTTLE_NOPROGRESS: c_int = bindings::RUST_DIRECT_RECLAIM_THROTTLE_NOPROGRESS as c_int;
const THROTTLE_CONGESTED: c_int = bindings::RUST_DIRECT_RECLAIM_THROTTLE_CONGESTED as c_int;

const _: () = assert!(MAX_PAGE_ORDER < i8::MAX as c_int);
const _: () = assert!(DEF_PRIORITY <= i8::MAX as c_int);
const _: () = assert!(MAX_NR_ZONES <= i8::MAX as c_int);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Allow = ENTRY_ALLOW,
    Throttle = ENTRY_THROTTLE,
    ShrinkNode = ENTRY_SHRINK_NODE,
    ShrinkZones = ENTRY_SHRINK_ZONES,
    DoTry = ENTRY_DO_TRY,
    TryTo = ENTRY_TRY_TO,
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; TEST_ENTRY_COUNT * TEST_STAGE_COUNT] =
    [const { AtomicU32::new(0) }; TEST_ENTRY_COUNT * TEST_STAGE_COUNT];
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
static ABORT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
static LAST_GFP_MASK: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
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

    #[cfg(not(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST))]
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

#[inline]
fn abort_pending() -> bool {
    #[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
    {
        ABORT.load(Ordering::Relaxed) != 0
    }

    #[cfg(not(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
fn clear_abort() -> bool {
    ABORT.swap(0, Ordering::Relaxed) != 0
}

#[inline]
fn sc_flag(sc: *mut Scan, flag: c_int) -> bool {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_flag(sc, flag) }
}

#[inline]
fn sc_set_flag(sc: *mut Scan, flag: c_int, value: bool) {
    // SAFETY: sc is live and exclusively owned by this reclaim invocation.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_flag(sc, flag, value);
    }
}

#[inline]
fn sc_priority(sc: *mut Scan) -> c_int {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_priority(sc) }
}

#[inline]
fn sc_set_priority(sc: *mut Scan, priority: c_int) {
    // SAFETY: sc is live and exclusively owned by this reclaim invocation.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_priority(sc, priority);
    }
}

#[inline]
fn sc_reclaim_idx(sc: *mut Scan) -> c_int {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_reclaim_idx(sc) }
}

#[inline]
fn sc_set_reclaim_idx(sc: *mut Scan, reclaim_idx: c_int) {
    // SAFETY: sc is live and exclusively owned by this reclaim invocation.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_reclaim_idx(sc, reclaim_idx);
    }
}

#[inline]
fn sc_gfp_mask(sc: *mut Scan) -> u32 {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_gfp_mask(sc) }
}

#[inline]
fn sc_set_gfp_mask(sc: *mut Scan, gfp_mask: u32) {
    // SAFETY: sc is live and exclusively owned by this reclaim invocation.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_gfp_mask(sc, gfp_mask);
    }
}

#[inline]
fn sc_order(sc: *mut Scan) -> c_int {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_order(sc) }
}

#[inline]
fn sc_nr_scanned(sc: *mut Scan) -> c_ulong {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nr_scanned(sc) }
}

#[inline]
fn sc_set_nr_scanned(sc: *mut Scan, value: c_ulong) {
    // SAFETY: sc is live and exclusively owned by this reclaim invocation.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_nr_scanned(sc, value);
    }
}

#[inline]
fn sc_nr_reclaimed(sc: *mut Scan) -> c_ulong {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nr_reclaimed(sc) }
}

#[inline]
fn sc_set_nr_reclaimed(sc: *mut Scan, value: c_ulong) {
    // SAFETY: sc is live and exclusively owned by this reclaim invocation.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_nr_reclaimed(sc, value);
    }
}

#[inline]
fn sc_nr(stat: c_int, sc: *mut Scan) -> u32 {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nr_stat(sc, stat) as u32 }
}

#[inline]
fn sc_target_memcg(sc: *mut Scan) -> *mut Memcg {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_target_memcg(sc) }
}

#[inline]
fn sc_nodemask(sc: *mut Scan) -> *const Nodemask {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nodemask(sc) }
}

#[inline]
fn sc_nr_to_reclaim(sc: *mut Scan) -> c_ulong {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nr_to_reclaim(sc) }
}

#[inline]
fn cgroup_reclaim(sc: *mut Scan) -> bool {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_is_cgroup(sc) }
}

#[inline]
fn root_reclaim(sc: *mut Scan) -> bool {
    // SAFETY: sc is live and protected by the reclaim caller.
    unsafe { bindings::rust_helper_direct_reclaim_sc_is_root(sc) }
}

#[inline]
fn lru_gen_enabled() -> bool {
    // SAFETY: This helper reads a static kernel reclaim mode.
    unsafe { bindings::rust_helper_direct_reclaim_lru_gen_enabled() }
}

#[inline]
fn lru_gen_switching() -> bool {
    // SAFETY: This helper reads a static kernel reclaim mode.
    unsafe { bindings::rust_helper_direct_reclaim_lru_gen_switching() }
}

#[inline]
fn current_is_kswapd() -> bool {
    // SAFETY: This helper reads the current task.
    unsafe { bindings::rust_helper_direct_reclaim_current_is_kswapd() }
}

#[inline]
fn current_is_kthread() -> bool {
    // SAFETY: This helper reads the current task flags.
    unsafe { bindings::rust_helper_direct_reclaim_current_is_kthread() }
}

#[inline]
fn current_may_throttle() -> bool {
    // SAFETY: This helper reads the current task reclaim policy.
    unsafe { bindings::rust_helper_direct_reclaim_current_may_throttle() }
}

#[inline]
fn fatal_signal_pending() -> bool {
    // SAFETY: This helper reads the current task signal state.
    unsafe { bindings::rust_helper_direct_reclaim_fatal_signal_pending() }
}

#[inline]
fn memcg_lruvec(memcg: *mut Memcg, pgdat: *mut Pgdat) -> *mut bindings::lruvec {
    // SAFETY: memcg is valid or null and pgdat is live.
    unsafe { bindings::rust_helper_direct_reclaim_mem_cgroup_lruvec(memcg, pgdat) }
}

#[inline]
fn lruvec_page_state(lruvec: *mut bindings::lruvec, item: c_int) -> c_ulong {
    // SAFETY: lruvec is live and item is a valid node statistic.
    unsafe { bindings::rust_helper_direct_reclaim_lruvec_page_state(lruvec, item) }
}

#[inline]
fn lruvec_page_state_monotonic(lruvec: *mut bindings::lruvec, item: c_int) -> c_ulong {
    // SAFETY: lruvec is live and item is a valid monotonic statistic.
    unsafe { bindings::rust_helper_direct_reclaim_lruvec_page_state_monotonic(lruvec, item) }
}

#[inline]
fn state_refaults(lruvec: *mut bindings::lruvec, file: bool) -> c_ulong {
    // SAFETY: lruvec is live and file selects one of its two entries.
    unsafe { bindings::rust_helper_direct_reclaim_lruvec_get_refaults(lruvec, file) }
}

#[inline]
fn set_state_refaults(lruvec: *mut bindings::lruvec, file: bool, value: c_ulong) {
    // SAFETY: lruvec is live and the reclaim caller owns this snapshot slot.
    unsafe {
        bindings::rust_helper_direct_reclaim_lruvec_set_refaults(lruvec, file, value);
    }
}

#[inline]
fn next_managed_zone(pgdat: *mut Pgdat, index: *mut c_int, highest_zoneidx: c_int) -> *mut Zone {
    // SAFETY: pgdat and index are live and index is valid for iteration.
    unsafe { bindings::rust_helper_direct_reclaim_next_managed_zone(pgdat, index, highest_zoneidx) }
}

#[inline]
fn next_zonelist_zone(
    zonelist: *mut Zonelist,
    cursor: *mut *mut Zoneref,
    highest_zoneidx: c_int,
    nodemask: *const Nodemask,
    first: bool,
) -> *mut Zone {
    // SAFETY: zonelist, cursor, and nodemask follow the C iterator contract.
    unsafe {
        bindings::rust_helper_direct_reclaim_next_zl(
            zonelist,
            cursor,
            highest_zoneidx,
            nodemask,
            first,
        )
    }
}

#[inline]
fn pgdat_node_id(pgdat: *mut Pgdat) -> c_int {
    // SAFETY: pgdat is live.
    unsafe { bindings::rust_helper_direct_reclaim_pgdat_node_id(pgdat) }
}

#[inline]
fn zone_pgdat(zone: *mut Zone) -> *mut Pgdat {
    // SAFETY: zone is live.
    unsafe { bindings::rust_helper_direct_reclaim_zone_pgdat(zone) }
}

#[inline]
fn zone_index(zone: *mut Zone) -> c_int {
    // SAFETY: zone is live.
    unsafe { bindings::rust_helper_direct_reclaim_zone_index(zone) }
}

#[inline]
fn zone_min_wmark(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live.
    unsafe { bindings::rust_helper_direct_reclaim_zone_min_wmark(zone) }
}

#[inline]
fn zone_high_wmark(zone: *mut Zone) -> c_ulong {
    // SAFETY: zone is live.
    unsafe { bindings::rust_helper_direct_reclaim_zone_high_wmark(zone) }
}

#[inline]
fn node_page_state(pgdat: *mut Pgdat, item: c_int) -> c_ulong {
    // SAFETY: pgdat is live and item is a valid node statistic.
    unsafe { bindings::rust_helper_direct_reclaim_node_page_state(pgdat, item) }
}

#[inline]
fn can_reclaim_anon_pages(memcg: *mut Memcg, nid: c_int, sc: *mut Scan) -> bool {
    let swap_pages = if memcg.is_null() {
        // SAFETY: This reads the global swap inventory.
        unsafe { bindings::rust_helper_direct_reclaim_get_nr_swap_pages() }
    } else {
        // SAFETY: memcg is live.
        unsafe { bindings::rust_helper_direct_reclaim_cg_swaps(memcg) }
    };

    if swap_pages > 0 {
        return true;
    }

    // SAFETY: nid is valid and sc and memcg follow the demotion contract.
    unsafe { bindings::rust_helper_direct_reclaim_can_demote(nid, sc, memcg) }
}

fn inactive_ratio(inactive: c_ulong, active: c_ulong) -> c_ulong {
    let pages = inactive.wrapping_add(active);
    let gb = pages >> (30 - bindings::PAGE_SHIFT);
    if gb != 0 {
        // SAFETY: This is the architecture-neutral integer square root.
        unsafe {
            bindings::rust_helper_direct_reclaim_int_sqrt(10u64.wrapping_mul(gb as u64) as c_ulong)
        }
    } else {
        1
    }
}

fn inactive_is_low(lruvec: *mut bindings::lruvec, inactive_lru: c_int) -> bool {
    let active_lru = inactive_lru + 1;
    let inactive = lruvec_page_state(lruvec, STAT_NR_LRU_BASE + inactive_lru);
    let active = lruvec_page_state(lruvec, STAT_NR_LRU_BASE + active_lru);
    let ratio = inactive_ratio(inactive, active);
    inactive.wrapping_mul(ratio) < active
}

fn in_reclaim_compaction(gfp_allowed: bool, order: c_int, priority: c_int) -> bool {
    gfp_allowed && order != 0 && (order > PAGE_ALLOC_COSTLY_ORDER || priority < DEF_PRIORITY - 2)
}

fn reclaim_budget_met(reclaimed: c_ulong, target: c_ulong) -> bool {
    reclaimed >= target
}

fn should_wake_noprog(reclaimed: c_ulong, scanned: c_ulong) -> bool {
    reclaimed > (scanned >> 3)
}

fn should_throttle_noprog(kswapd: bool, cgroup: bool, priority: c_int, reclaimed: c_ulong) -> bool {
    !kswapd && !cgroup && priority == 1 && reclaimed == 0
}

fn should_decay_cost(anon: c_ulong, file: c_ulong, lrusize: c_ulong) -> bool {
    anon.wrapping_add(file) > lrusize / 4
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Retry {
    Stop,
    FullWalk,
    ForceDeactivate,
    LowReclaim,
}

fn next_retry(full_walk: bool, skipped_deactivate: bool, low_skipped: bool) -> Retry {
    if !full_walk {
        Retry::FullWalk
    } else if skipped_deactivate {
        Retry::ForceDeactivate
    } else if low_skipped {
        Retry::LowReclaim
    } else {
        Retry::Stop
    }
}

#[derive(Clone, Copy)]
struct ScanSnapshot {
    gfp_mask: u32,
    reclaim_idx: c_int,
    priority: c_int,
    may_deactivate: u32,
    anon_cost: c_ulong,
    file_cost: c_ulong,
    flags: u16,
}

fn save_scan(sc: *mut Scan) -> Option<ScanSnapshot> {
    #[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
    {
        let mut flags = 0u16;
        for (index, flag) in FLAGS.iter().enumerate() {
            if sc_flag(sc, *flag) {
                flags |= 1u16 << index;
            }
        }

        // SAFETY: sc is live and protected by the reclaim caller.
        let may_deactivate = unsafe { bindings::rust_helper_direct_reclaim_sc_may_deactivate(sc) };
        // SAFETY: sc is live and protected by the reclaim caller.
        let anon_cost = unsafe { bindings::rust_helper_direct_reclaim_sc_anon_cost(sc) };
        // SAFETY: sc is live and protected by the reclaim caller.
        let file_cost = unsafe { bindings::rust_helper_direct_reclaim_sc_file_cost(sc) };

        Some(ScanSnapshot {
            gfp_mask: sc_gfp_mask(sc),
            reclaim_idx: sc_reclaim_idx(sc),
            priority: sc_priority(sc),
            may_deactivate,
            anon_cost,
            file_cost,
            flags,
        })
    }

    #[cfg(not(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST))]
    {
        let _ = sc;
        None
    }
}

fn restore_scan(sc: *mut Scan, snapshot: Option<ScanSnapshot>) {
    if let Some(snapshot) = snapshot {
        sc_set_gfp_mask(sc, snapshot.gfp_mask);
        sc_set_reclaim_idx(sc, snapshot.reclaim_idx);
        sc_set_priority(sc, snapshot.priority);
        // SAFETY: sc is live and exclusively owned by this reclaim invocation.
        unsafe {
            bindings::rust_helper_direct_reclaim_sc_set_may_deactivate(sc, snapshot.may_deactivate);
            bindings::rust_helper_direct_reclaim_sc_set_anon_cost(sc, snapshot.anon_cost);
            bindings::rust_helper_direct_reclaim_sc_set_file_cost(sc, snapshot.file_cost);
        }

        for (index, flag) in FLAGS.iter().enumerate() {
            sc_set_flag(sc, *flag, snapshot.flags & (1u16 << index) != 0);
        }
    }
}

/// # Safety
///
/// `pgdat` must be live and `sc` must be an initialized, caller-owned
/// scan-control state.
unsafe fn prepare_scan_control(pgdat: *mut Pgdat, sc: *mut Scan) {
    if lru_gen_enabled() && !lru_gen_switching() {
        return;
    }

    let target_memcg = sc_target_memcg(sc);
    let target_lruvec = memcg_lruvec(target_memcg, pgdat);

    // SAFETY: target_memcg is valid or null and the reclaim caller owns sc.
    unsafe {
        bindings::rust_helper_direct_reclaim_flush_memcg(target_memcg);
        bindings::rust_helper_direct_reclaim_lruvec_cost_lock(target_lruvec);
    }

    for f in 0..2 {
        let rotated = lruvec_page_state_monotonic(target_lruvec, STAT_PGROTATE_ANON + f);
        let mut io = lruvec_page_state_monotonic(target_lruvec, STAT_WORKINGSET_RESTORE_ANON + f);
        if f as usize == WORKINGSET_ANON {
            io = io.wrapping_add(lruvec_page_state_monotonic(
                target_lruvec,
                STAT_NR_VMSCAN_WRITE,
            ));
        }

        // SAFETY: cost_lock protects target_lruvec->cost and all fields are
        // plain unsigned integers.
        unsafe {
            let cost = ptr::addr_of_mut!((*target_lruvec).cost[f as usize]);
            let nr_rotated = rotated.wrapping_sub((*cost).last_rotated);
            let nr_io = io.wrapping_sub((*cost).last_io);
            (*cost).count = (*cost)
                .count
                .wrapping_add(nr_io.wrapping_mul(SWAP_CLUSTER_MAX))
                .wrapping_add(nr_rotated);
            (*cost).last_rotated = rotated;
            (*cost).last_io = io;
        }
    }

    let lrusize = lruvec_page_state(target_lruvec, STAT_NR_INACTIVE_ANON)
        .wrapping_add(lruvec_page_state(target_lruvec, STAT_NR_ACTIVE_ANON))
        .wrapping_add(lruvec_page_state(target_lruvec, STAT_NR_INACTIVE_FILE))
        .wrapping_add(lruvec_page_state(target_lruvec, STAT_NR_ACTIVE_FILE));

    loop {
        // SAFETY: cost_lock protects both cost entries.
        let (anon, file) = unsafe {
            (
                (*target_lruvec).cost[WORKINGSET_ANON].count,
                (*target_lruvec).cost[WORKINGSET_FILE].count,
            )
        };
        if !should_decay_cost(anon, file, lrusize) {
            break;
        }
        // SAFETY: cost_lock protects both cost entries.
        unsafe {
            (*target_lruvec).cost[WORKINGSET_ANON].count /= 2;
            (*target_lruvec).cost[WORKINGSET_FILE].count /= 2;
        }
    }

    // SAFETY: cost_lock protects the cost entries.
    let (anon_cost, file_cost) = unsafe {
        (
            (*target_lruvec).cost[WORKINGSET_ANON].count,
            (*target_lruvec).cost[WORKINGSET_FILE].count,
        )
    };
    // SAFETY: the reclaim caller exclusively owns sc.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_anon_cost(sc, anon_cost);
        bindings::rust_helper_direct_reclaim_sc_set_file_cost(sc, file_cost);
        bindings::rust_helper_direct_reclaim_lruvec_cost_unlock(target_lruvec);
    }

    if !sc_flag(sc, FLAG_FORCE_DEACTIVATE) {
        let mut may_deactivate =
            // SAFETY: sc is live and protected by the reclaim caller.
            unsafe { bindings::rust_helper_direct_reclaim_sc_may_deactivate(sc) };

        let anon_refaults = lruvec_page_state(target_lruvec, STAT_WORKINGSET_ACTIVATE_ANON);
        if anon_refaults != state_refaults(target_lruvec, false)
            || inactive_is_low(target_lruvec, LRU_INACTIVE_ANON)
        {
            may_deactivate |= DEACTIVATE_ANON;
        } else {
            may_deactivate &= !DEACTIVATE_ANON;
        }

        let file_refaults = lruvec_page_state(target_lruvec, STAT_WORKINGSET_ACTIVATE_FILE);
        if file_refaults != state_refaults(target_lruvec, true)
            || inactive_is_low(target_lruvec, LRU_INACTIVE_FILE)
        {
            may_deactivate |= DEACTIVATE_FILE;
        } else {
            may_deactivate &= !DEACTIVATE_FILE;
        }

        // SAFETY: the reclaim caller exclusively owns sc.
        unsafe {
            bindings::rust_helper_direct_reclaim_sc_set_may_deactivate(sc, may_deactivate);
        }
    } else {
        // SAFETY: the reclaim caller exclusively owns sc.
        unsafe {
            bindings::rust_helper_direct_reclaim_sc_set_may_deactivate(
                sc,
                DEACTIVATE_ANON | DEACTIVATE_FILE,
            );
        }
    }

    let file = lruvec_page_state(target_lruvec, STAT_NR_INACTIVE_FILE);
    // SAFETY: sc is live and protected by the reclaim caller.
    let may_deactivate = unsafe { bindings::rust_helper_direct_reclaim_sc_may_deactivate(sc) };
    sc_set_flag(
        sc,
        FLAG_CACHE_TRIM_MODE,
        (file >> sc_priority(sc)) != 0
            && may_deactivate & DEACTIVATE_FILE == 0
            && !sc_flag(sc, FLAG_NO_CACHE_TRIM_MODE),
    );

    if !cgroup_reclaim(sc) {
        let free = {
            // SAFETY: pgdat is live.
            unsafe {
                bindings::rust_helper_direct_reclaim_sum_zone_node_page_state(
                    pgdat,
                    STAT_NR_FREE_PAGES,
                )
            }
        };
        let file = node_page_state(pgdat, STAT_NR_ACTIVE_FILE)
            .wrapping_add(node_page_state(pgdat, STAT_NR_INACTIVE_FILE));

        let mut total_high_wmark = 0u64;
        let mut z = 0 as c_int;
        while z < MAX_NR_ZONES {
            let zone = next_managed_zone(pgdat, &mut z, MAX_NR_ZONES - 1);
            if zone.is_null() {
                break;
            }
            total_high_wmark = total_high_wmark.wrapping_add(zone_high_wmark(zone) as u64);
            z += 1;
        }

        let anon = node_page_state(pgdat, STAT_NR_INACTIVE_ANON);
        sc_set_flag(
            sc,
            FLAG_FILE_IS_TINY,
            file.wrapping_add(free) <= total_high_wmark as c_ulong
                && may_deactivate & DEACTIVATE_ANON == 0
                && (anon >> sc_priority(sc)) != 0,
        );
    }
}

/// # Safety
///
/// `pgdat` must be live and `sc` must remain exclusively owned by this walk.
unsafe fn shrink_node_memcgs(pgdat: *mut Pgdat, sc: *mut Scan) {
    let target = sc_target_memcg(sc);
    let partial = !(current_is_kswapd() || sc_flag(sc, FLAG_MEMCG_FULL_WALK));
    let mut cursor = core::mem::MaybeUninit::<bindings::rust_direct_reclaim_cursor>::uninit();

    // SAFETY: cursor storage is valid and pgdat is live.
    unsafe {
        bindings::rust_helper_direct_reclaim_iter(cursor.as_mut_ptr(), pgdat);
    }

    // SAFETY: cursor was initialized above.
    let mut memcg = unsafe {
        bindings::rust_helper_direct_reclaim_next(
            target,
            ptr::null_mut(),
            partial,
            cursor.as_mut_ptr(),
        )
    };

    loop {
        // SAFETY: This is the C iterator contract; a null memcg denotes the
        // root/no-memcg path and must still be visited once.
        unsafe {
            bindings::rust_helper_direct_reclaim_cond_resched();
            bindings::rust_helper_direct_reclaim_calc_protect(target, memcg);
        }

        let mut visit = true;
        let hard_protected = // SAFETY: target and memcg are valid or null.
            unsafe {
                bindings::rust_helper_direct_reclaim_mem_cgroup_below_min(
                    target, memcg,
                )
            };
        if hard_protected {
            visit = false;
        } else {
            let low_protected = // SAFETY: target and memcg are valid or null.
                unsafe {
                    bindings::rust_helper_direct_reclaim_mem_cgroup_below_low(
                        target, memcg,
                    )
                };
            if low_protected {
                if !sc_flag(sc, FLAG_MEMCG_LOW_RECLAIM) {
                    sc_set_flag(sc, FLAG_MEMCG_LOW_SKIPPED, true);
                    visit = false;
                } else {
                    // SAFETY: memcg is a live reclaim target.
                    unsafe {
                        bindings::rust_helper_direct_reclaim_memcg_memory_event_low(memcg);
                    }
                }
            }
        }

        let mut break_walk = false;
        if visit {
            let lruvec = memcg_lruvec(memcg, pgdat);
            let reclaimed = sc_nr_reclaimed(sc);
            let scanned = sc_nr_scanned(sc);

            // SAFETY: lruvec and sc are live and owned by this walk.
            unsafe {
                bindings::rust_helper_direct_reclaim_shrink_lruvec(lruvec, sc);
                bindings::rust_helper_direct_reclaim_shrink_slab(
                    sc_gfp_mask(sc),
                    pgdat_node_id(pgdat),
                    memcg,
                    sc_priority(sc),
                );
            }

            if !sc_flag(sc, FLAG_PROACTIVE) {
                // SAFETY: The snapshot counters describe this memcg visit.
                unsafe {
                    bindings::rust_helper_direct_reclaim_vmpressure(
                        sc_gfp_mask(sc),
                        sc_order(sc),
                        memcg,
                        false,
                        sc_nr_scanned(sc).wrapping_sub(scanned),
                        sc_nr_reclaimed(sc).wrapping_sub(reclaimed),
                    );
                }
            }

            if partial && reclaim_budget_met(sc_nr_reclaimed(sc), sc_nr_to_reclaim(sc)) {
                // SAFETY: memcg is the previous iterator result.
                unsafe {
                    bindings::rust_helper_direct_reclaim_memcg_iter_break(target, memcg);
                }
                break_walk = true;
            }
        }

        if break_walk || abort_pending() {
            break;
        }

        // SAFETY: cursor is initialized and memcg is the previous entry.
        let next = unsafe {
            bindings::rust_helper_direct_reclaim_next(target, memcg, partial, cursor.as_mut_ptr())
        };
        if next.is_null() {
            break;
        }
        memcg = next;
    }
}

fn should_continue_reclaim(pgdat: *mut Pgdat, nr_reclaimed: c_ulong, sc: *mut Scan) -> bool {
    let gfp_allowed = // SAFETY: The helper evaluates the GFP compaction rule.
        unsafe {
            bindings::rust_helper_direct_reclaim_gfp_compaction_allowed(
                sc_gfp_mask(sc),
            )
        };
    if !in_reclaim_compaction(gfp_allowed, sc_order(sc), sc_priority(sc)) || nr_reclaimed == 0 {
        return false;
    }

    let mut z = 0 as c_int;
    while z <= sc_reclaim_idx(sc) {
        let zone = next_managed_zone(pgdat, &mut z, sc_reclaim_idx(sc));
        if zone.is_null() {
            break;
        }

        let watermark = zone_min_wmark(zone);
        let allocation_ok = // SAFETY: zone and sc describe a valid allocation.
            unsafe {
                bindings::rust_helper_direct_reclaim_zone_watermark_ok(
                    zone,
                    sc_order(sc),
                    watermark,
                    sc_reclaim_idx(sc),
                )
            };
        if allocation_ok {
            return false;
        }

        let compaction_ok = // SAFETY: zone and sc describe a valid allocation.
            unsafe {
                bindings::rust_helper_direct_reclaim_compaction_suitable(
                    zone,
                    sc_order(sc),
                    watermark,
                    sc_reclaim_idx(sc),
                )
            };
        if compaction_ok {
            return false;
        }
        z += 1;
    }

    let pages_for_compaction = // SAFETY: sc contains a valid allocation order.
        unsafe {
            bindings::rust_helper_direct_reclaim_compact_gap(sc_order(sc))
        };
    let mut inactive = node_page_state(pgdat, STAT_NR_INACTIVE_FILE);
    if can_reclaim_anon_pages(ptr::null_mut(), pgdat_node_id(pgdat), sc) {
        inactive = inactive.wrapping_add(node_page_state(pgdat, STAT_NR_INACTIVE_ANON));
    }
    inactive > pages_for_compaction
}

fn compaction_ready(zone: *mut Zone, sc: *mut Scan) -> bool {
    let allowed = // SAFETY: The helper evaluates the GFP compaction rule.
        unsafe {
            bindings::rust_helper_direct_reclaim_gfp_compaction_allowed(
                sc_gfp_mask(sc),
            )
        };
    if !allowed {
        return false;
    }

    let min_watermark = zone_min_wmark(zone);
    let allocation_ok = // SAFETY: zone and sc describe a valid allocation.
        unsafe {
            bindings::rust_helper_direct_reclaim_zone_watermark_ok(
                zone,
                sc_order(sc),
                min_watermark,
                sc_reclaim_idx(sc),
            )
        };
    if allocation_ok {
        return true;
    }

    let high_watermark = zone_high_wmark(zone);
    // SAFETY: zone and sc describe a valid allocation.
    unsafe {
        bindings::rust_helper_direct_reclaim_compaction_suitable(
            zone,
            sc_order(sc),
            high_watermark,
            sc_reclaim_idx(sc),
        )
    }
}

fn consider_reclaim_throttle(pgdat: *mut Pgdat, sc: *mut Scan) {
    let reclaimed = sc_nr_reclaimed(sc);
    if should_wake_noprog(reclaimed, sc_nr_scanned(sc)) {
        let active = // SAFETY: pgdat is live.
            unsafe {
                bindings::rust_helper_direct_reclaim_noprog_wait_active(pgdat)
            };
        if active {
            // SAFETY: pgdat is live and the wait queue is active.
            unsafe {
                bindings::rust_helper_direct_reclaim_wakeup_noprog_wait(pgdat);
            }
        }
        return;
    }

    if current_is_kswapd() || cgroup_reclaim(sc) {
        return;
    }

    if should_throttle_noprog(false, false, sc_priority(sc), reclaimed) {
        // SAFETY: pgdat is live and the node is in reclaim.
        unsafe {
            bindings::rust_helper_direct_reclaim_reclaim_throttle(pgdat, THROTTLE_NOPROGRESS);
        }
    }
}

/// # Safety
///
/// `target` must be null or a live memcg and `pgdat` must be live.
#[export]
unsafe extern "C" fn snapshot_refaults(target: *mut Memcg, pgdat: *mut Pgdat) {
    if lru_gen_enabled() && !lru_gen_switching() {
        return;
    }

    let lruvec = memcg_lruvec(target, pgdat);
    set_state_refaults(
        lruvec,
        false,
        lruvec_page_state(lruvec, STAT_WORKINGSET_ACTIVATE_ANON),
    );
    set_state_refaults(
        lruvec,
        true,
        lruvec_page_state(lruvec, STAT_WORKINGSET_ACTIVATE_FILE),
    );
}

/// # Safety
///
/// `sc` must be an initialized, caller-owned scan-control state.
#[export]
unsafe extern "C" fn flush_reclaim_state(sc: *mut Scan) {
    let has_reclaim_state = // SAFETY: This inspects the current task state.
        unsafe {
            bindings::rust_helper_direct_reclaim_current_has_reclaim_state()
        };
    if !has_reclaim_state || !root_reclaim(sc) {
        return;
    }

    // SAFETY: The current reclaim_state belongs to this reclaim invocation.
    let reclaimed = unsafe { bindings::rust_helper_direct_reclaim_current_take_reclaimed() };
    sc_set_nr_reclaimed(sc, sc_nr_reclaimed(sc).wrapping_add(reclaimed));
}

#[inline]
fn note_test_gfp_mask(mask: u32) {
    #[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
    LAST_GFP_MASK.store(mask, Ordering::Relaxed);

    #[cfg(not(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST))]
    let _ = mask;
}

/// # Safety
///
/// `pgdat` must be live and `sc` must be initialized and caller-owned.
#[export]
unsafe extern "C" fn shrink_node(pgdat: *mut Pgdat, sc: *mut Scan) {
    if enter(Entry::ShrinkNode) {
        return;
    }

    if (lru_gen_enabled() || lru_gen_switching()) && root_reclaim(sc) {
        if check_progress(Entry::ShrinkNode) {
            rollback(Entry::ShrinkNode);
            return;
        }

        // SAFETY: sc and pgdat are live and owned by this reclaim call.
        unsafe {
            bindings::rust_helper_direct_reclaim_sc_clear_nr_stats(sc);
            bindings::rust_helper_direct_reclaim_lru_gen_shrink_node(pgdat, sc);
        }
        if !lru_gen_switching() {
            complete(Entry::ShrinkNode);
            return;
        }
    }

    let target_memcg = sc_target_memcg(sc);
    let target_lruvec = memcg_lruvec(target_memcg, pgdat);
    let mut reclaimable = false;

    loop {
        // SAFETY: pgdat and sc are live and exclusively owned by this call.
        unsafe {
            bindings::rust_helper_direct_reclaim_sc_clear_nr_stats(sc);
        }
        let nr_reclaimed = sc_nr_reclaimed(sc);
        let nr_scanned = sc_nr_scanned(sc);
        let snapshot = save_scan(sc);

        // SAFETY: pgdat and sc satisfy prepare_scan_control's contract.
        unsafe {
            prepare_scan_control(pgdat, sc);
        }
        if check_progress(Entry::ShrinkNode) {
            restore_scan(sc, snapshot);
            rollback(Entry::ShrinkNode);
            return;
        }

        // SAFETY: pgdat and sc are live and protected by this call.
        unsafe {
            shrink_node_memcgs(pgdat, sc);
        }
        if abort_pending() {
            rollback(Entry::ShrinkNode);
            return;
        }

        // SAFETY: sc is live and current owns its reclaim-state binding.
        unsafe {
            flush_reclaim_state(sc);
        }

        let nr_node_reclaimed = sc_nr_reclaimed(sc).wrapping_sub(nr_reclaimed);
        if !sc_flag(sc, FLAG_PROACTIVE) {
            // SAFETY: The snapshots describe this node walk.
            unsafe {
                bindings::rust_helper_direct_reclaim_vmpressure(
                    sc_gfp_mask(sc),
                    sc_order(sc),
                    target_memcg,
                    true,
                    sc_nr_scanned(sc).wrapping_sub(nr_scanned),
                    nr_node_reclaimed,
                );
            }
        }

        if nr_node_reclaimed != 0 {
            reclaimable = true;
        }

        if current_is_kswapd() {
            if sc_nr(NR_WRITEBACK, sc) != 0 && sc_nr(NR_WRITEBACK, sc) == sc_nr(NR_TAKEN, sc) {
                // SAFETY: pgdat is live and this task is kswapd.
                unsafe {
                    bindings::rust_helper_direct_reclaim_mark_pgdat_writeback(pgdat);
                }
            }

            if sc_nr(NR_IMMEDIATE, sc) != 0 {
                // SAFETY: pgdat is live and this task is kswapd.
                unsafe {
                    bindings::rust_helper_direct_reclaim_reclaim_throttle(
                        pgdat,
                        THROTTLE_WRITEBACK,
                    );
                }
            }
        }

        if sc_nr(NR_DIRTY, sc) != 0 && sc_nr(NR_DIRTY, sc) == sc_nr(NR_CONGESTED, sc) {
            if cgroup_reclaim(sc) {
                let sane = // SAFETY: sc is live.
                    unsafe {
                        bindings::rust_helper_direct_reclaim_wb_sane(
                            sc,
                        )
                    };
                if sane {
                    // SAFETY: target_lruvec is live and owned by this node.
                    unsafe {
                        bindings::rust_helper_direct_reclaim_set_cg_cong(target_lruvec);
                    }
                }
            }

            if current_is_kswapd() {
                // SAFETY: target_lruvec is live and owned by this node.
                unsafe {
                    bindings::rust_helper_direct_reclaim_lruvec_set_node_congested(target_lruvec);
                }
            }
        }

        let cgroup_congested = // SAFETY: target_lruvec is live.
            unsafe {
                bindings::rust_helper_direct_reclaim_test_cg_cong(
                    target_lruvec,
                )
            };
        let node_congested = // SAFETY: target_lruvec is live.
            unsafe {
                bindings::rust_helper_direct_reclaim_test_node_cong(
                    target_lruvec,
                )
            };
        if !current_is_kswapd()
            && current_may_throttle()
            && !sc_flag(sc, FLAG_HIBERNATION_MODE)
            && (cgroup_congested || node_congested)
        {
            // SAFETY: pgdat is live and this direct reclaimer may throttle.
            unsafe {
                bindings::rust_helper_direct_reclaim_reclaim_throttle(pgdat, THROTTLE_CONGESTED);
            }
        }

        if should_continue_reclaim(pgdat, nr_node_reclaimed, sc) {
            continue;
        }

        if reclaimable {
            // SAFETY: pgdat and sc are live and reclaim made progress.
            unsafe {
                bindings::rust_helper_direct_reclaim_kswapd_try_clear_hopeless(
                    pgdat,
                    sc_order(sc) as u32,
                    sc_reclaim_idx(sc),
                );
            }
        } else if sc_flag(sc, FLAG_CACHE_TRIM_MODE) {
            sc_set_flag(sc, FLAG_CACHE_TRIM_MODE_FAILED, true);
        }

        complete(Entry::ShrinkNode);
        return;
    }
}

/// # Safety
///
/// `zonelist` must be live and `sc` must be initialized and caller-owned.
#[export]
unsafe extern "C" fn shrink_zones(zonelist: *mut Zonelist, sc: *mut Scan) {
    if enter(Entry::ShrinkZones) {
        return;
    }

    let original_mask = sc_gfp_mask(sc);
    let original_idx = sc_reclaim_idx(sc);
    // SAFETY: This reads a statically published reclaim hint.
    let buffer_heads_over_limit =
        unsafe { bindings::rust_helper_direct_reclaim_buffer_heads_over_limit() };
    if buffer_heads_over_limit {
        let promoted = original_mask | GFP_HIGHMEM;
        sc_set_gfp_mask(sc, promoted);
        // SAFETY: The helper maps a valid GFP mask to its highest zone.
        sc_set_reclaim_idx(sc, unsafe {
            bindings::rust_helper_direct_reclaim_gfp_zone(promoted)
        });
    }

    if check_progress(Entry::ShrinkZones) {
        sc_set_gfp_mask(sc, original_mask);
        sc_set_reclaim_idx(sc, original_idx);
        rollback(Entry::ShrinkZones);
        return;
    }

    let nodemask = sc_nodemask(sc);
    let mut cursor: *mut Zoneref = ptr::null_mut();
    let mut first = true;
    let mut first_pgdat: *mut Pgdat = ptr::null_mut();
    let mut last_pgdat: *mut Pgdat = ptr::null_mut();

    loop {
        let zone = next_zonelist_zone(zonelist, &mut cursor, sc_reclaim_idx(sc), nodemask, first);
        first = false;
        if zone.is_null() {
            break;
        }

        if !cgroup_reclaim(sc) {
            // SAFETY: zone is live and the helper applies cpuset policy.
            let allowed = unsafe { bindings::rust_helper_direct_reclaim_cpuset_zone_allowed(zone) };
            if !allowed {
                continue;
            }

            if cfg!(CONFIG_COMPACTION)
                && sc_order(sc) > PAGE_ALLOC_COSTLY_ORDER
                && compaction_ready(zone, sc)
            {
                sc_set_flag(sc, FLAG_COMPACTION_READY, true);
                continue;
            }

            let node = zone_pgdat(zone);
            if node == last_pgdat {
                continue;
            }

            let mut soft_scanned = 0 as c_ulong;
            // SAFETY: node, sc, and soft_scanned describe a valid soft-limit
            // reclaim request.
            let soft_reclaimed = unsafe {
                bindings::rust_helper_direct_reclaim_soft_scan(
                    node,
                    sc_order(sc),
                    sc_gfp_mask(sc),
                    &mut soft_scanned,
                )
            };
            sc_set_nr_reclaimed(sc, sc_nr_reclaimed(sc).wrapping_add(soft_reclaimed));
            sc_set_nr_scanned(sc, sc_nr_scanned(sc).wrapping_add(soft_scanned));
        }

        let node = zone_pgdat(zone);
        if first_pgdat.is_null() {
            first_pgdat = node;
        }

        if node == last_pgdat {
            continue;
        }
        last_pgdat = node;

        // SAFETY: node and sc are live and owned by this zone scan.
        unsafe {
            shrink_node(node, sc);
        }
        if abort_pending() {
            sc_set_gfp_mask(sc, original_mask);
            sc_set_reclaim_idx(sc, original_idx);
            rollback(Entry::ShrinkZones);
            return;
        }
    }

    if !first_pgdat.is_null() {
        consider_reclaim_throttle(first_pgdat, sc);
    }

    sc_set_gfp_mask(sc, original_mask);
    note_test_gfp_mask(original_mask);
    complete(Entry::ShrinkZones);
}

/// # Safety
///
/// `zonelist` must be live and `sc` must be initialized and caller-owned.
#[export]
unsafe extern "C" fn do_try_to_free_pages(zonelist: *mut Zonelist, sc: *mut Scan) -> c_ulong {
    if enter(Entry::DoTry) {
        return 0;
    }

    if check_progress(Entry::DoTry) {
        rollback(Entry::DoTry);
        return 0;
    }

    let initial_priority = sc_priority(sc);

    loop {
        // SAFETY: This enters the current task's reclaim accounting scope.
        unsafe {
            bindings::rust_helper_direct_reclaim_delayacct_start();
        }

        if !cgroup_reclaim(sc) {
            // SAFETY: sc describes this direct-reclaim zone index.
            unsafe {
                bindings::rust_helper_direct_reclaim_account_allocstall(sc);
            }
        }

        loop {
            if !sc_flag(sc, FLAG_PROACTIVE) {
                // SAFETY: sc describes the current pressure sample.
                unsafe {
                    bindings::rust_helper_direct_reclaim_vmpressure_prio(sc);
                }
            }

            sc_set_nr_scanned(sc, 0);
            // SAFETY: zonelist and sc are live and owned by this call.
            unsafe {
                shrink_zones(zonelist, sc);
            }
            if abort_pending() {
                sc_set_priority(sc, initial_priority);
                // SAFETY: delayacct_start succeeded above.
                unsafe {
                    bindings::rust_helper_direct_reclaim_delayacct_end();
                }
                rollback(Entry::DoTry);
                return 0;
            }

            if reclaim_budget_met(sc_nr_reclaimed(sc), sc_nr_to_reclaim(sc))
                || sc_flag(sc, FLAG_COMPACTION_READY)
            {
                break;
            }

            let next_priority = sc_priority(sc) - 1;
            sc_set_priority(sc, next_priority);
            if next_priority < 0 {
                break;
            }
        }

        let target = sc_target_memcg(sc);
        let nodemask = sc_nodemask(sc);
        let mut cursor: *mut Zoneref = ptr::null_mut();
        let mut first = true;
        let mut last_pgdat: *mut Pgdat = ptr::null_mut();

        loop {
            let zone =
                next_zonelist_zone(zonelist, &mut cursor, sc_reclaim_idx(sc), nodemask, first);
            first = false;
            if zone.is_null() {
                break;
            }

            let node = zone_pgdat(zone);
            if node == last_pgdat {
                continue;
            }
            last_pgdat = node;

            // SAFETY: target is null or a live memcg and node is live.
            unsafe {
                snapshot_refaults(target, node);
            }

            if cgroup_reclaim(sc) {
                let lruvec = memcg_lruvec(target, node);
                // SAFETY: lruvec is live and cgroup reclaim owns this clear.
                unsafe {
                    bindings::rust_helper_direct_reclaim_clear_cg_cong(lruvec);
                }
            }
        }

        // SAFETY: delayacct_start succeeded above.
        unsafe {
            bindings::rust_helper_direct_reclaim_delayacct_end();
        }

        let reclaimed = sc_nr_reclaimed(sc);
        if reclaimed != 0 {
            complete(Entry::DoTry);
            return reclaimed;
        }

        if sc_flag(sc, FLAG_COMPACTION_READY) {
            complete(Entry::DoTry);
            return 1;
        }

        match next_retry(
            sc_flag(sc, FLAG_MEMCG_FULL_WALK),
            sc_flag(sc, FLAG_SKIPPED_DEACTIVATE),
            sc_flag(sc, FLAG_MEMCG_LOW_SKIPPED),
        ) {
            Retry::FullWalk => {
                sc_set_priority(sc, initial_priority);
                sc_set_flag(sc, FLAG_MEMCG_FULL_WALK, true);
            }
            Retry::ForceDeactivate => {
                sc_set_priority(sc, initial_priority);
                sc_set_flag(sc, FLAG_FORCE_DEACTIVATE, true);
                sc_set_flag(sc, FLAG_SKIPPED_DEACTIVATE, false);
            }
            Retry::LowReclaim => {
                sc_set_priority(sc, initial_priority);
                sc_set_flag(sc, FLAG_FORCE_DEACTIVATE, false);
                sc_set_flag(sc, FLAG_MEMCG_LOW_RECLAIM, true);
                sc_set_flag(sc, FLAG_MEMCG_LOW_SKIPPED, false);
            }
            Retry::Stop => {
                complete(Entry::DoTry);
                return 0;
            }
        }
    }
}

/// # Safety
///
/// `pgdat` must be a live node used by the current direct reclaim.
#[export]
unsafe extern "C" fn allow_direct_reclaim(pgdat: *mut Pgdat) -> bool {
    if enter(Entry::Allow) {
        return false;
    }

    let hopeless = // SAFETY: pgdat is live.
        unsafe {
            bindings::rust_helper_direct_reclaim_kswapd_test_hopeless(pgdat)
        };
    if hopeless {
        complete(Entry::Allow);
        return true;
    }

    let mut reserve = 0u64;
    let mut free_pages = 0u64;
    let mut index = 0 as c_int;
    while index <= ZONE_NORMAL {
        let zone = next_managed_zone(pgdat, &mut index, ZONE_NORMAL);
        if zone.is_null() {
            break;
        }

        let free = // SAFETY: zone is live.
            unsafe {
                bindings::rust_helper_direct_reclaim_zone_free_snapshot(zone)
            };
        let reclaimable = // SAFETY: zone is live.
            unsafe {
                bindings::rust_helper_direct_reclaim_zone_reclaimable_pages(
                    zone,
                )
            };
        if reclaimable != 0 || free == 0 {
            reserve = reserve.wrapping_add(zone_min_wmark(zone) as u64);
            free_pages = free_pages.wrapping_add(free as u64);
        }
        index += 1;
    }

    if check_progress(Entry::Allow) {
        rollback(Entry::Allow);
        return false;
    }

    if reserve == 0 {
        complete(Entry::Allow);
        return true;
    }

    let wmark_ok = free_pages > reserve / 2;
    if !wmark_ok {
        let active = // SAFETY: pgdat is live.
            unsafe {
                bindings::rust_helper_direct_reclaim_kswapd_wait_active(pgdat)
            };
        if active {
            let highest = // SAFETY: pgdat is live.
                unsafe {
                    bindings::rust_helper_direct_reclaim_kswapd_highest_zoneidx(
                        pgdat,
                    )
                };
            if highest > ZONE_NORMAL {
                // SAFETY: pgdat is live and this raises the kswapd wakeup zone.
                unsafe {
                    bindings::rust_helper_direct_reclaim_set_kswapd_highest_zoneidx(
                        pgdat,
                        ZONE_NORMAL,
                    );
                    bindings::rust_helper_direct_reclaim_wakeup_kswapd_wait(pgdat);
                }
            }
        }
    }

    complete(Entry::Allow);
    wmark_ok
}

/// # Safety
///
/// `pgdat` must remain live for the entire wait-queue condition check.
unsafe extern "C" fn allow_wait_callback(pgdat: *mut Pgdat) -> bool {
    // SAFETY: The wait helper supplies a live pgdat.
    unsafe { allow_direct_reclaim(pgdat) }
}

/// # Safety
///
/// `zonelist` must be live, `gfp_mask` must be valid, and `nodemask` must be
/// null or point to a valid node mask.
#[export]
unsafe extern "C" fn throttle_direct_reclaim(
    gfp_mask: u32,
    zonelist: *mut Zonelist,
    nodemask: *const Nodemask,
) -> bool {
    if enter(Entry::Throttle) {
        return false;
    }

    if check_progress(Entry::Throttle) {
        rollback(Entry::Throttle);
        return false;
    }

    if current_is_kthread() || fatal_signal_pending() {
        complete(Entry::Throttle);
        return false;
    }

    let highest = // SAFETY: gfp_mask is a valid allocation mask.
        unsafe {
            bindings::rust_helper_direct_reclaim_gfp_zone(gfp_mask)
        };
    let mut cursor: *mut Zoneref = ptr::null_mut();
    let mut first = true;
    let mut pgdat: *mut Pgdat = ptr::null_mut();

    loop {
        let zone = next_zonelist_zone(zonelist, &mut cursor, highest, nodemask, first);
        first = false;
        if zone.is_null() {
            break;
        }

        if zone_index(zone) > ZONE_NORMAL {
            continue;
        }

        pgdat = zone_pgdat(zone);
        // SAFETY: pgdat is live and owned by this throttle check.
        let allowed = unsafe { allow_direct_reclaim(pgdat) };
        if abort_pending() {
            rollback(Entry::Throttle);
            return false;
        }
        if allowed {
            complete(Entry::Throttle);
            return false;
        }
        break;
    }

    if pgdat.is_null() {
        complete(Entry::Throttle);
        return false;
    }

    // SAFETY: This update records the direct throttling decision.
    unsafe {
        bindings::rust_helper_direct_reclaim_count_direct_throttle_event();
    }

    let timeout = gfp_mask & GFP_FS == 0;
    // SAFETY: pgdat is live and allow_wait_callback follows its contract.
    unsafe {
        bindings::rust_helper_direct_reclaim_wait(pgdat, timeout, Some(allow_wait_callback));
    }
    if abort_pending() {
        rollback(Entry::Throttle);
        return false;
    }

    let fatal = fatal_signal_pending();
    complete(Entry::Throttle);
    fatal
}

#[repr(C)]
struct TryScan {
    zonelist: *mut Zonelist,
    nodemask: *const Nodemask,
    order: c_int,
    gfp_mask: u32,
    reclaim_idx: c_int,
    nr_reclaimed: c_ulong,
}

/// # Safety
///
/// `data` must point to a live `TryScan`, and `sc` must provide the stack
/// storage required by the scan initializer.
unsafe extern "C" fn try_scan_callback(data: *mut c_void, sc: *mut Scan) -> c_ulong {
    // SAFETY: with_scan_control passes the TryScan supplied by this module.
    let context = unsafe { &mut *data.cast::<TryScan>() };

    // SAFETY: sc points to the helper's initialized stack storage.
    unsafe {
        bindings::rust_helper_direct_reclaim_init(
            sc,
            SWAP_CLUSTER_MAX,
            context.nodemask,
            context.gfp_mask,
            context.reclaim_idx,
            context.order,
            DEF_PRIORITY,
            true,
            true,
            true,
        );
    }
    note_test_gfp_mask(context.gfp_mask);

    if check_progress(Entry::TryTo) {
        return 0;
    }

    // SAFETY: sc and context describe a live direct-reclaim request.
    let fatal =
        unsafe { throttle_direct_reclaim(sc_gfp_mask(sc), context.zonelist, context.nodemask) };
    if abort_pending() {
        return 0;
    }
    if fatal {
        return 1;
    }

    // SAFETY: sc is live and current has no conflicting reclaim state.
    unsafe {
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, true);
        bindings::rust_helper_direct_reclaim_trace_begin(sc, context.order);
    }

    // SAFETY: sc is initialized and current owns its reclaim state.
    let reclaimed = unsafe { do_try_to_free_pages(context.zonelist, sc) };

    // SAFETY: The trace event and task reclaim state were installed above.
    unsafe {
        bindings::rust_helper_direct_reclaim_trace_end(reclaimed);
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, false);
    }
    context.nr_reclaimed = reclaimed;
    reclaimed
}

/// # Safety
///
/// `zonelist` must be live, `gfp_mask` must be valid, and `nodemask` must be
/// null or point to a valid node mask.
#[export]
unsafe extern "C" fn try_to_free_pages(
    zonelist: *mut Zonelist,
    order: c_int,
    gfp_mask: u32,
    nodemask: *const Nodemask,
) -> c_ulong {
    if enter(Entry::TryTo) {
        return 0;
    }

    let context_gfp = // SAFETY: gfp_mask is a valid allocation mask.
        unsafe {
            bindings::rust_helper_direct_reclaim_current_gfp_context(gfp_mask)
        };
    let reclaim_idx = // SAFETY: gfp_mask is a valid allocation mask.
        unsafe {
            bindings::rust_helper_direct_reclaim_gfp_zone(gfp_mask)
        };
    let mut context = TryScan {
        zonelist,
        nodemask,
        order,
        gfp_mask: context_gfp,
        reclaim_idx,
        nr_reclaimed: 0,
    };

    // SAFETY: context is live for this call and the callback initializes sc.
    let reclaimed = unsafe {
        bindings::rust_helper_direct_reclaim_run(
            ptr::from_mut(&mut context).cast(),
            Some(try_scan_callback),
        )
    };

    if abort_pending() {
        rollback(Entry::TryTo);
        return 0;
    }
    complete(Entry::TryTo);
    reclaimed
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[repr(C)]
struct TestNodeScan {
    pgdat: *mut Pgdat,
    order: c_int,
    gfp_mask: u32,
    reclaim_idx: c_int,
    priority: c_int,
    nr_to_reclaim: c_ulong,
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
/// # Safety
///
/// `data` must point to a live `TestNodeScan`, and `sc` must be initialized
/// stack storage supplied by `with_scan_control`.
unsafe extern "C" fn test_node_callback(data: *mut c_void, sc: *mut Scan) -> c_ulong {
    // SAFETY: test_run supplies a live TestNodeScan to this callback.
    let context = unsafe { &mut *data.cast::<TestNodeScan>() };

    // SAFETY: sc points to stack storage owned by with_scan_control.
    unsafe {
        bindings::rust_helper_direct_reclaim_init(
            sc,
            context.nr_to_reclaim,
            ptr::null(),
            context.gfp_mask,
            context.reclaim_idx,
            context.order,
            context.priority,
            true,
            true,
            true,
        );
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, true);
    }
    // SAFETY: pgdat and sc satisfy shrink_node's contract.
    unsafe {
        shrink_node(context.pgdat, sc);
    }
    // SAFETY: task_state_bind(true) installed sc above.
    unsafe {
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, false);
    }
    note_test_gfp_mask(sc_gfp_mask(sc));
    0
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[repr(C)]
struct TestZoneScan {
    zonelist: *mut Zonelist,
    order: c_int,
    gfp_mask: u32,
    reclaim_idx: c_int,
    priority: c_int,
    nr_to_reclaim: c_ulong,
    result: c_ulong,
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
/// # Safety
///
/// `data` must point to a live `TestZoneScan`, and `sc` must be initialized
/// stack storage supplied by `with_scan_control`.
unsafe extern "C" fn test_zone_callback(data: *mut c_void, sc: *mut Scan) -> c_ulong {
    // SAFETY: test_run supplies a live TestZoneScan to this callback.
    let context = unsafe { &mut *data.cast::<TestZoneScan>() };

    // SAFETY: sc points to stack storage owned by with_scan_control.
    unsafe {
        bindings::rust_helper_direct_reclaim_init(
            sc,
            context.nr_to_reclaim,
            ptr::null(),
            context.gfp_mask,
            context.reclaim_idx,
            context.order,
            context.priority,
            true,
            true,
            true,
        );
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, true);
    }

    if context.result == 0 {
        // SAFETY: zonelist and sc satisfy shrink_zones's contract.
        unsafe {
            shrink_zones(context.zonelist, sc);
        }
    } else {
        // SAFETY: zonelist and sc satisfy do_try_to_free_pages's contract.
        context.result = unsafe { do_try_to_free_pages(context.zonelist, sc) };
    }

    // SAFETY: task_state_bind(true) installed sc above.
    unsafe {
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, false);
    }
    context.result
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    ABORT.store(0, Ordering::Relaxed);
    LAST_GFP_MASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry > TEST_ENTRY_COUNT as u32 || stage >= TEST_STAGE_COUNT as u32 {
        return 0;
    }

    let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_run(
    entry: u32,
    zonelist: *mut Zonelist,
    pgdat: *mut Pgdat,
    order: c_int,
    gfp_mask: u32,
    nr_to_reclaim: c_ulong,
    priority: c_int,
) -> i64 {
    let mut result: c_ulong = 0;

    match entry {
        ENTRY_ALLOW => {
            // SAFETY: pgdat is live and supplied by the KUnit fixture.
            result = c_ulong::from(unsafe { allow_direct_reclaim(pgdat) });
        }
        ENTRY_THROTTLE => {
            // SAFETY: zonelist and gfp_mask are supplied by the fixture.
            result =
                c_ulong::from(unsafe { throttle_direct_reclaim(gfp_mask, zonelist, ptr::null()) });
        }
        ENTRY_SHRINK_NODE => {
            let mut context = TestNodeScan {
                pgdat,
                order,
                gfp_mask,
                reclaim_idx: // SAFETY: This maps the supplied mask.
                    unsafe {
                        bindings::rust_helper_direct_reclaim_gfp_zone(gfp_mask)
                    },
                priority,
                nr_to_reclaim,
            };
            // SAFETY: context is live and the callback initializes sc.
            unsafe {
                bindings::rust_helper_direct_reclaim_run(
                    ptr::from_mut(&mut context).cast(),
                    Some(test_node_callback),
                );
            }
        }
        ENTRY_SHRINK_ZONES | ENTRY_DO_TRY => {
            let reclaim_idx = // SAFETY: This maps the supplied mask.
                unsafe {
                    bindings::rust_helper_direct_reclaim_gfp_zone(gfp_mask)
                };
            let mut context = TestZoneScan {
                zonelist,
                order,
                gfp_mask,
                reclaim_idx,
                priority,
                nr_to_reclaim,
                result: u64::from(entry != ENTRY_SHRINK_ZONES) as c_ulong,
            };
            result =
                // SAFETY: context is live and the callback initializes sc.
                unsafe {
                    bindings::rust_helper_direct_reclaim_run(
                        ptr::from_mut(&mut context).cast(),
                        Some(test_zone_callback),
                    )
                };
        }
        ENTRY_TRY_TO => {
            note_test_gfp_mask(gfp_mask);
            // SAFETY: zonelist and gfp_mask are supplied by the fixture.
            result = unsafe { try_to_free_pages(zonelist, order, gfp_mask, ptr::null()) };
        }
        _ => {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return -1;
        }
    }

    if clear_abort() {
        TEST_ABORT_RESULT
    } else {
        result as i64
    }
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_policy() -> bool {
    let allowed = in_reclaim_compaction(true, 1, DEF_PRIORITY);
    let priority_forced = in_reclaim_compaction(true, 1, DEF_PRIORITY - 3);
    let final_priority = in_reclaim_compaction(true, 1, DEF_PRIORITY - 2);
    let disabled = in_reclaim_compaction(false, 1, DEF_PRIORITY - 3);
    let zero_order = in_reclaim_compaction(true, 0, DEF_PRIORITY - 3);
    let costly_order = in_reclaim_compaction(true, PAGE_ALLOC_COSTLY_ORDER + 1, DEF_PRIORITY);

    !allowed
        && priority_forced
        && !final_priority
        && !disabled
        && !zero_order
        && costly_order
        && reclaim_budget_met(4, 4)
        && !reclaim_budget_met(3, 4)
        && should_wake_noprog(2, 8)
        && !should_wake_noprog(1, 8)
        && should_throttle_noprog(false, false, 1, 0)
        && !should_throttle_noprog(true, false, 1, 0)
        && !should_throttle_noprog(false, true, 1, 0)
        && !should_throttle_noprog(false, false, 2, 0)
        && should_decay_cost(3, 2, 16)
        && !should_decay_cost(2, 2, 16)
        && next_retry(false, false, false) == Retry::FullWalk
        && next_retry(true, true, false) == Retry::ForceDeactivate
        && next_retry(true, false, true) == Retry::LowReclaim
        && next_retry(true, false, false) == Retry::Stop
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_last_gfp_mask() -> u32 {
    LAST_GFP_MASK.load(Ordering::Relaxed)
}

#[cfg(CONFIG_DIRECT_RECLAIM_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_direct_reclaim_state_test_task_state_clear() -> bool {
    // SAFETY: This only tests the current task's reclaim-state pointer.
    !unsafe { bindings::rust_helper_direct_reclaim_current_has_reclaim_state() }
}
