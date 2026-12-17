// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for background page-reclaim state.
//!
//! Rust owns kswapd thread lifecycle, balance and priority transitions,
//! watermark and boost decisions, wait and sleep sequencing, hopeless-node
//! recovery, and direct wakeup admission. C retains layout, zone and LRU
//! queries, kthread and wait-queue primitives, scheduler and freezer state,
//! reclaim-engine calls, locks, accounting, and tracing.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_ulong};
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type KswapdWait = bindings::rust_kswapd_wait;
type Lruvec = bindings::lruvec;
type Memcg = bindings::mem_cgroup;
type Pgdat = bindings::pglist_data;
type Scan = bindings::scan_control;
type Zone = bindings::zone;

const ENTRY_WAKEUP: u32 = 1;
const ENTRY_RUN: u32 = 2;
const ENTRY_STOP: u32 = 3;
const ENTRY_CLEAR: u32 = 4;
const ENTRY_TRY_CLEAR: u32 = 5;
const ENTRY_TEST_HOPELESS: u32 = 6;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
const TEST_ENTRY_COUNT: usize = 6;
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
const TEST_STAGE_COUNT: usize = 4;
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
const TEST_ABORT_RESULT: i64 = -(bindings::EIO as i64);

const SWAP_CLUSTER_MAX: c_ulong = bindings::RUST_KSWAPD_SWAP_CLUSTER_MAX as c_ulong;
const DEF_PRIORITY: c_int = bindings::RUST_KSWAPD_DEF_PRIORITY as c_int;
const MAX_NR_ZONES: c_int = bindings::RUST_KSWAPD_MAX_NR_ZONES as c_int;
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
const ZONE_NORMAL: c_int = bindings::RUST_KSWAPD_ZONE_NORMAL as c_int;
const GFP_KERNEL: u32 = bindings::RUST_KSWAPD_GFP_KERNEL;
const GFP_DIRECT_RECLAIM: u32 = bindings::RUST_KSWAPD_GFP_DIRECT_RECLAIM;
const LRU_INACTIVE_ANON: c_int = bindings::RUST_KSWAPD_LRU_INACTIVE_ANON as c_int;
const PAGEOUTRUN: c_int = bindings::RUST_KSWAPD_PAGEOUTRUN as c_int;
const LOW_WMARK_HIT_QUICKLY: c_int = bindings::RUST_KSWAPD_LOW_WMARK_HIT_QUICKLY as c_int;
const HIGH_WMARK_HIT_QUICKLY: c_int = bindings::RUST_KSWAPD_HIGH_WMARK_HIT_QUICKLY as c_int;
const NR_FREE_PAGES: c_int = bindings::RUST_KSWAPD_NR_FREE_PAGES as c_int;
const NR_FREE_PAGES_BLOCKS: c_int = bindings::RUST_KSWAPD_NR_FREE_PAGES_BLOCKS as c_int;
const NUMA_TIERING: c_int = bindings::RUST_KSWAPD_NUMA_TIERING as c_int;
const CLEAR_KSWAPD: c_int = bindings::RUST_KSWAPD_CLEAR_KSWAPD as c_int;
const CLEAR_DIRECT: c_int = bindings::RUST_KSWAPD_CLEAR_DIRECT as c_int;

const FLAG_MAY_WRITEPAGE: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MAY_WRITEPAGE as c_int;
const FLAG_MAY_SWAP: c_int = bindings::RUST_DIRECT_RECLAIM_FLAG_MAY_SWAP as c_int;
const FLAG_NO_CACHE_TRIM_MODE: c_int =
    bindings::RUST_DIRECT_RECLAIM_FLAG_NO_CACHE_TRIM_MODE as c_int;
const FLAG_CACHE_TRIM_MODE_FAILED: c_int =
    bindings::RUST_DIRECT_RECLAIM_FLAG_CACHE_TRIM_MODE_FAILED as c_int;

const ZONE_SLOTS: usize = 8;
const _: () = assert!(MAX_NR_ZONES <= ZONE_SLOTS as c_int);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Wakeup = ENTRY_WAKEUP,
    Run = ENTRY_RUN,
    Stop = ENTRY_STOP,
    Clear = ENTRY_CLEAR,
    TryClear = ENTRY_TRY_CLEAR,
    TestHopeless = ENTRY_TEST_HOPELESS,
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; TEST_ENTRY_COUNT * TEST_STAGE_COUNT] =
    [const { AtomicU32::new(0) }; TEST_ENTRY_COUNT * TEST_STAGE_COUNT];
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
static ABORT: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_KSWAPD_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32) -> bool {
    #[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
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

    #[cfg(not(CONFIG_KSWAPD_STATE_KUNIT_TEST))]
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

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
fn clear_abort() -> bool {
    ABORT.swap(0, Ordering::Relaxed) != 0
}

#[inline]
fn sc_set_priority(sc: *mut Scan, priority: c_int) {
    // SAFETY: sc is live and owned by the current reclaim cycle.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_priority(sc, priority);
    }
}

#[inline]
fn sc_priority(sc: *mut Scan) -> c_int {
    // SAFETY: sc is live.
    unsafe { bindings::rust_helper_direct_reclaim_sc_priority(sc) }
}

#[inline]
fn sc_set_flag(sc: *mut Scan, flag: c_int, value: bool) {
    // SAFETY: sc is live and the flag is one of its retained bit fields.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_flag(sc, flag, value);
    }
}

#[inline]
fn sc_flag(sc: *mut Scan, flag: c_int) -> bool {
    // SAFETY: sc is live.
    unsafe { bindings::rust_helper_direct_reclaim_sc_flag(sc, flag) }
}

#[inline]
fn sc_order(sc: *mut Scan) -> c_int {
    // SAFETY: sc is live.
    unsafe { bindings::rust_helper_direct_reclaim_sc_order(sc) }
}

#[inline]
fn sc_set_order(sc: *mut Scan, order: c_int) {
    // SAFETY: sc is live and owned by this balance cycle.
    unsafe {
        bindings::rust_helper_kswapd_sc_set_order(sc, order);
    }
}

#[inline]
fn sc_reclaim_idx(sc: *mut Scan) -> c_int {
    // SAFETY: sc is live.
    unsafe { bindings::rust_helper_direct_reclaim_sc_reclaim_idx(sc) }
}

#[inline]
fn sc_set_reclaim_idx(sc: *mut Scan, reclaim_idx: c_int) {
    // SAFETY: sc is live and owned by this balance cycle.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_reclaim_idx(sc, reclaim_idx);
    }
}

#[inline]
fn sc_nr_to_reclaim(sc: *mut Scan) -> c_ulong {
    // SAFETY: sc is live.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nr_to_reclaim(sc) }
}

#[inline]
fn sc_set_nr_to_reclaim(sc: *mut Scan, value: c_ulong) {
    // SAFETY: sc is live and owned by this balance cycle.
    unsafe {
        bindings::rust_helper_kswapd_sc_set_nr_to_reclaim(sc, value);
    }
}

#[inline]
fn sc_nr_scanned(sc: *mut Scan) -> c_ulong {
    // SAFETY: sc is live.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nr_scanned(sc) }
}

#[inline]
fn sc_set_nr_scanned(sc: *mut Scan, value: c_ulong) {
    // SAFETY: sc is live and owned by this balance cycle.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_nr_scanned(sc, value);
    }
}

#[inline]
fn sc_nr_reclaimed(sc: *mut Scan) -> c_ulong {
    // SAFETY: sc is live.
    unsafe { bindings::rust_helper_direct_reclaim_sc_nr_reclaimed(sc) }
}

#[inline]
fn sc_set_nr_reclaimed(sc: *mut Scan, value: c_ulong) {
    // SAFETY: sc is live and owned by this balance cycle.
    unsafe {
        bindings::rust_helper_direct_reclaim_sc_set_nr_reclaimed(sc, value);
    }
}

#[inline]
fn current_is_kswapd() -> bool {
    // SAFETY: This queries flags on the current task.
    unsafe { bindings::rust_helper_direct_reclaim_current_is_kswapd() }
}

#[inline]
fn next_zone(pgdat: *mut Pgdat, index: *mut c_int, highest: c_int) -> *mut Zone {
    // SAFETY: pgdat is live and index describes the current managed-zone scan.
    unsafe { bindings::rust_helper_direct_reclaim_next_managed_zone(pgdat, index, highest) }
}

#[inline]
fn lruvec_for(memcg: *mut Memcg, pgdat: *mut Pgdat) -> *mut Lruvec {
    // SAFETY: memcg is null or live, and pgdat is live.
    unsafe { bindings::rust_helper_kswapd_memcg_lruvec(memcg, pgdat) }
}

fn choose_mark(tiering: bool, zone: *mut Zone) -> c_ulong {
    if tiering {
        // SAFETY: zone is live.
        unsafe { bindings::rust_helper_kswapd_zone_promo_wmark(zone) }
    } else {
        // SAFETY: zone is live.
        unsafe { bindings::rust_helper_kswapd_zone_high_wmark(zone) }
    }
}

fn choose_page_item(defrag: bool, order: c_int) -> c_int {
    if defrag && order != 0 {
        NR_FREE_PAGES_BLOCKS
    } else {
        NR_FREE_PAGES
    }
}

fn should_limit_boost(nr_boost: c_ulong, priority: c_int) -> bool {
    nr_boost != 0 && priority == DEF_PRIORITY - 2
}

fn should_raise_priority(raise: bool, reclaimed: c_ulong) -> bool {
    raise || reclaimed == 0
}

fn should_retry_cache(
    reclaimed: c_ulong,
    priority: c_int,
    no_cache_trim: bool,
    cache_trim_failed: bool,
) -> bool {
    reclaimed == 0 && priority < 1 && !no_cache_trim && cache_trim_failed
}

fn should_count_failure(reclaimed: c_ulong, boosted: bool) -> bool {
    reclaimed == 0 && !boosted
}

fn selected_highest(current: c_int, previous: c_int) -> c_int {
    if current == MAX_NR_ZONES {
        previous
    } else {
        current
    }
}

fn fallback_to_sleep(alloc_order: c_int, reclaim_order: c_int) -> bool {
    reclaim_order < alloc_order
}

fn should_full_sleep(remaining: c_long, ready: bool) -> bool {
    remaining == 0 && ready
}

fn should_restore_request(remaining: c_long) -> bool {
    remaining != 0
}

fn wakeup_needs_compaction(gfp_mask: u32) -> bool {
    (gfp_mask & GFP_DIRECT_RECLAIM) == 0
}

fn pgdat_watermark_boosted(pgdat: *mut Pgdat, highest: c_int) -> bool {
    for index in (0..=highest).rev() {
        // SAFETY: index is within the node's managed-zone array.
        let zone = unsafe { ptr::addr_of_mut!((*pgdat).node_zones[index as usize]) };
        // SAFETY: zone refers to a live entry in pgdat.
        if !unsafe { bindings::rust_helper_kswapd_zone_managed(zone) } {
            continue;
        }
        // SAFETY: zone is live and managed.
        if unsafe { bindings::rust_helper_kswapd_watermark_boosted(zone) } {
            return true;
        }
    }

    false
}

fn pgdat_balanced(pgdat: *mut Pgdat, order: c_int, highest: c_int) -> bool {
    let mut index = 0;
    let mut found = false;

    loop {
        let zone = next_zone(pgdat, &mut index, highest);
        if zone.is_null() {
            break;
        }
        found = true;

        // SAFETY: This reads a kernel sysctl value.
        let tiering = unsafe { (bindings::rust_helper_kswapd_numa_mode() & NUMA_TIERING) != 0 };
        // SAFETY: This reads an allocator mode value.
        let defrag = unsafe { bindings::rust_helper_kswapd_defrag_mode() };
        let item = choose_page_item(defrag, order);
        let mark = choose_mark(tiering, zone);
        // SAFETY: zone and item describe a retained zone counter.
        let mut free_pages = unsafe { bindings::rust_helper_kswapd_zone_state(zone, item) };
        // SAFETY: zone is live and drift is a retained threshold.
        let drift = unsafe { bindings::rust_helper_kswapd_zone_drift(zone) };
        if drift != 0 && free_pages < drift {
            // SAFETY: zone and item describe a retained zone counter.
            free_pages = unsafe { bindings::rust_helper_kswapd_zone_state_snapshot(zone, item) };
        }

        // SAFETY: zone, watermark, order, and snapshot describe this check.
        if unsafe {
            bindings::rust_helper_kswapd_zone_watermark_ok(zone, order, mark, highest, free_pages)
        } {
            return true;
        }
        index += 1;
    }

    !found
}

/// # Safety
///
/// All retained zone and LRU objects reachable through `pgdat` must be live.
unsafe fn clear_pgdat_congested(pgdat: *mut Pgdat) {
    let lruvec = lruvec_for(ptr::null_mut(), pgdat);
    // SAFETY: pgdat owns a live default lruvec.
    unsafe {
        bindings::rust_helper_kswapd_clear_lruvec_congestion(lruvec);
        bindings::rust_helper_kswapd_clear_pgdat_writeback(pgdat);
    }
}

/// # Safety
///
/// `pgdat` must remain live and its managed zones and wait queue valid.
unsafe fn prepare_kswapd_sleep(pgdat: *mut Pgdat, order: c_int, highest: c_int) -> bool {
    // SAFETY: The wait queue belongs to the live node.
    let pfmem_active = unsafe { bindings::rust_helper_kswapd_pfmem_wait_active(pgdat) };
    if pfmem_active {
        // SAFETY: pgdat owns the live pfmemalloc wait queue.
        unsafe {
            bindings::rust_helper_kswapd_wake_pfmem_all(pgdat);
        }
    }

    if hopeless_now(pgdat) {
        return true;
    }

    if pgdat_balanced(pgdat, order, highest) {
        // SAFETY: pgdat and its managed zones and congestion flags are live.
        unsafe {
            clear_pgdat_congested(pgdat);
        }
        return true;
    }

    false
}

/// # Safety
///
/// `pgdat` must be live and `sc` must be initialized by `balance_pgdat`.
unsafe fn kswapd_age_node(pgdat: *mut Pgdat, sc: *mut Scan) {
    // SAFETY: These helpers inspect a statically published LRU mode.
    let lru_gen = unsafe { bindings::rust_helper_direct_reclaim_lru_gen_enabled() };
    // SAFETY: This reads the switching state for the live reclaim cycle.
    let switching = unsafe { bindings::rust_helper_direct_reclaim_lru_gen_switching() };
    if lru_gen || switching {
        // SAFETY: pgdat and sc are live and owned by this background cycle.
        unsafe {
            bindings::rust_helper_kswapd_lru_gen_age(pgdat, sc);
        }
        if !switching {
            return;
        }
    }

    let root_lruvec = lruvec_for(ptr::null_mut(), pgdat);
    // SAFETY: root_lruvec and sc are live.
    if !unsafe { bindings::rust_helper_kswapd_can_age_anon(root_lruvec, sc) } {
        return;
    }
    // SAFETY: root_lruvec is live.
    if !unsafe { bindings::rust_helper_kswapd_inactive_is_low(root_lruvec, LRU_INACTIVE_ANON) } {
        return;
    }

    let mut memcg = // SAFETY: A null root and previous entry start a full walk.
        unsafe { bindings::rust_helper_kswapd_memcg_next(ptr::null_mut(), ptr::null_mut()) };
    loop {
        let lruvec = lruvec_for(memcg, pgdat);
        // SAFETY: lruvec and sc are live and this is the background aging path.
        unsafe {
            bindings::rust_helper_kswapd_shrink_active(lruvec, sc);
            memcg = bindings::rust_helper_kswapd_memcg_next(ptr::null_mut(), memcg);
        }
        if memcg.is_null() {
            break;
        }
    }
}

/// # Safety
///
/// `pgdat` and `sc` must be live and owned by the current balance cycle.
unsafe fn kswapd_shrink_node(pgdat: *mut Pgdat, sc: *mut Scan) -> bool {
    let before = sc_nr_reclaimed(sc);
    sc_set_nr_to_reclaim(sc, 0);
    let mut index = 0;
    let mut target = 0 as c_ulong;

    loop {
        let zone = next_zone(pgdat, &mut index, sc_reclaim_idx(sc));
        if zone.is_null() {
            break;
        }
        let high = // SAFETY: zone is live and managed.
            unsafe { bindings::rust_helper_kswapd_zone_high_wmark(zone) };
        target = target.wrapping_add(core::cmp::max(high, SWAP_CLUSTER_MAX));
        index += 1;
    }
    sc_set_nr_to_reclaim(sc, target);

    let order = sc_order(sc);
    // SAFETY: pgdat and sc are live and satisfy shrink_node's contract.
    unsafe {
        bindings::shrink_node(pgdat, sc);
    }

    if order != 0 {
        let gap = // SAFETY: order is a valid allocation order.
            unsafe {
                bindings::rust_helper_direct_reclaim_compact_gap(order as c_int)
            };
        if sc_nr_reclaimed(sc).wrapping_sub(before) >= gap {
            sc_set_order(sc, 0);
        }
    }

    core::cmp::max(sc_nr_scanned(sc), sc_nr_reclaimed(sc).wrapping_sub(before))
        >= sc_nr_to_reclaim(sc)
}

#[repr(C)]
struct BalanceContext {
    pgdat: *mut Pgdat,
    order: c_int,
    highest: c_int,
    result: c_int,
}

/// # Safety
///
/// `data` must point to a live `BalanceContext`, and `sc` must be writable
/// stack storage supplied by the direct-reclaim callback runner.
unsafe extern "C" fn balance_callback(data: *mut c_void, sc: *mut Scan) -> c_ulong {
    // SAFETY: balance_pgdat supplies this context for the duration of the call.
    let context = unsafe { &mut *data.cast::<BalanceContext>() };
    let pgdat = context.pgdat;
    let order = context.order;
    let highest = context.highest;

    // SAFETY: sc is owned stack storage and all value arguments are valid.
    unsafe {
        bindings::rust_helper_direct_reclaim_init(
            sc,
            0,
            ptr::null(),
            GFP_KERNEL,
            highest,
            order,
            0,
            false,
            true,
            false,
        );
    }
    // SAFETY: pgdat is live and the balance trace points accept its node id.
    unsafe {
        bindings::rust_helper_kswapd_trace_balance_begin(pgdat, order, highest);
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, true);
    }

    let mut pflags = 0 as c_ulong;
    // SAFETY: pflags provides the retained PSI nesting storage.
    unsafe {
        bindings::rust_helper_kswapd_psi_enter(&mut pflags);
        bindings::rust_helper_kswapd_fs_acquire();
        bindings::rust_helper_kswapd_count_vm_event(PAGEOUTRUN);
    }

    let mut boosts = [0 as c_ulong; ZONE_SLOTS];
    let mut boost_zones = [ptr::null_mut::<Zone>(); ZONE_SLOTS];
    let mut nr_boost = 0 as c_ulong;
    let mut index = 0;
    loop {
        let zone = next_zone(pgdat, &mut index, highest);
        if zone.is_null() {
            break;
        }
        let amount = // SAFETY: zone is live and managed.
            unsafe { bindings::rust_helper_kswapd_watermark_boost(zone) };
        boosts[index as usize] = amount;
        boost_zones[index as usize] = zone;
        nr_boost = nr_boost.wrapping_add(amount);
        index += 1;
    }
    let boosted = nr_boost != 0;

    'restart: loop {
        let mut zone_index = 0;
        loop {
            let zone = next_zone(pgdat, &mut zone_index, highest);
            if zone.is_null() {
                break;
            }
            // SAFETY: zone is live and this balance cycle owns its active bit.
            unsafe {
                bindings::rust_helper_kswapd_zone_reclaim_active(zone, true);
            }
            zone_index += 1;
        }
        sc_set_priority(sc, DEF_PRIORITY);

        let mut at_out = false;
        while sc_priority(sc) >= 1 {
            let before = sc_nr_reclaimed(sc);
            let mut raise_priority = true;
            sc_set_reclaim_idx(sc, highest);

            let buffer_heads = // SAFETY: This reads a retained global limiter.
                unsafe {
                    bindings::rust_helper_direct_reclaim_buffer_heads_over_limit()
                };
            if buffer_heads {
                let zone = // SAFETY: pgdat is live.
                    unsafe {
                        bindings::rust_helper_kswapd_highest_zone(pgdat)
                    };
                if !zone.is_null() {
                    let index = // SAFETY: zone is live.
                        unsafe {
                            bindings::rust_helper_kswapd_zone_index(zone)
                        };
                    sc_set_reclaim_idx(sc, index);
                }
            }

            let balanced = pgdat_balanced(pgdat, sc_order(sc), highest);
            if !balanced && nr_boost != 0 {
                nr_boost = 0;
                continue 'restart;
            }
            if nr_boost == 0 && balanced {
                at_out = true;
                break;
            }
            if should_limit_boost(nr_boost, sc_priority(sc)) {
                raise_priority = false;
            }

            let may_write = nr_boost == 0;
            sc_set_flag(sc, FLAG_MAY_WRITEPAGE, may_write);
            sc_set_flag(sc, FLAG_MAY_SWAP, may_write);

            // SAFETY: pgdat and sc are live in the background aging path.
            unsafe {
                kswapd_age_node(pgdat, sc);
            }

            sc_set_nr_scanned(sc, 0);
            let mut soft_scanned = 0 as c_ulong;
            let soft_reclaimed = // SAFETY: This is the retained soft-limit primitive.
                unsafe {
                    bindings::rust_helper_direct_reclaim_soft_scan(
                        pgdat,
                        sc_order(sc),
                        bindings::rust_helper_direct_reclaim_sc_gfp_mask(sc),
                        &mut soft_scanned,
                    )
                };
            sc_set_nr_scanned(sc, sc_nr_scanned(sc).wrapping_add(soft_scanned));
            sc_set_nr_reclaimed(sc, sc_nr_reclaimed(sc).wrapping_add(soft_reclaimed));

            // SAFETY: pgdat and sc are live and owned by this balance cycle.
            if unsafe { kswapd_shrink_node(pgdat, sc) } {
                raise_priority = false;
            }

            let pfmem_active = // SAFETY: pgdat owns its live wait queue.
                unsafe {
                    bindings::rust_helper_kswapd_pfmem_wait_active(pgdat)
                };
            if pfmem_active {
                // SAFETY: pgdat is live and this checks direct admission.
                let allowed = unsafe { bindings::allow_direct_reclaim(pgdat) };
                if allowed {
                    // SAFETY: The waiters use this live node queue.
                    unsafe {
                        bindings::rust_helper_kswapd_wake_pfmem_all(pgdat);
                    }
                }
            }

            // SAFETY: The balance cycle acquired this lock above.
            unsafe {
                bindings::rust_helper_kswapd_fs_release();
            }
            let mut was_frozen = false;
            // SAFETY: The current task is the kswapd worker.
            let stop =
                unsafe { bindings::rust_helper_kswapd_freezable_should_stop(&mut was_frozen) };
            // SAFETY: The balance cycle resumes its retained lock on all paths.
            unsafe {
                bindings::rust_helper_kswapd_fs_acquire();
            }
            if was_frozen || stop {
                break;
            }

            let reclaimed = sc_nr_reclaimed(sc).wrapping_sub(before);
            nr_boost = nr_boost.saturating_sub(nr_boost.min(reclaimed));
            if nr_boost != 0 && reclaimed == 0 {
                break;
            }
            if should_raise_priority(raise_priority, reclaimed) {
                sc_set_priority(sc, sc_priority(sc) - 1);
            }
        }

        if at_out {
            break;
        }

        let reclaimed = sc_nr_reclaimed(sc);
        if should_retry_cache(
            reclaimed,
            sc_priority(sc),
            sc_flag(sc, FLAG_NO_CACHE_TRIM_MODE),
            sc_flag(sc, FLAG_CACHE_TRIM_MODE_FAILED),
        ) {
            sc_set_flag(sc, FLAG_NO_CACHE_TRIM_MODE, true);
            continue 'restart;
        }
        if should_count_failure(reclaimed, boosted) {
            // SAFETY: pgdat is live and this records a background failure.
            let failures = unsafe { bindings::rust_helper_kswapd_failure_inc(pgdat) };
            // SAFETY: pgdat is live and the trace accepts the failure count.
            unsafe {
                bindings::rust_helper_kswapd_trace_balance_fail(pgdat, failures);
            }
        }
        break;
    }

    let mut zone_index = 0;
    loop {
        let zone = next_zone(pgdat, &mut zone_index, highest);
        if zone.is_null() {
            break;
        }
        // SAFETY: zone is live and this balance cycle owns its active bit.
        unsafe {
            bindings::rust_helper_kswapd_zone_reclaim_active(zone, false);
        }
        zone_index += 1;
    }

    if boosted {
        for index in 0..=highest as usize {
            let saved = boosts[index];
            let zone = boost_zones[index];
            if saved == 0 || zone.is_null() {
                continue;
            }
            let current = // SAFETY: The saved zone remains live with this node.
                unsafe { bindings::rust_helper_kswapd_watermark_boost(zone) };
            // SAFETY: The helper takes the retained zone lock for the update.
            unsafe {
                bindings::rust_helper_kswapd_reduce_boost(zone, current.min(saved));
            }
        }
        // SAFETY: pgdat and its compaction state are live.
        unsafe {
            bindings::rust_helper_kswapd_wakeup_compact_blocks(pgdat, highest);
        }
    }

    // SAFETY: pgdat is live and no target memcg restricts this balance pass.
    unsafe {
        bindings::snapshot_refaults(ptr::null_mut(), pgdat);
    }
    // SAFETY: The balance cycle acquired the retained lock and PSI scope.
    unsafe {
        bindings::rust_helper_kswapd_fs_release();
        bindings::rust_helper_kswapd_psi_leave(&mut pflags);
        bindings::rust_helper_direct_reclaim_task_state_bind(sc, false);
    }

    let order = sc_order(sc);
    context.result = order;
    // SAFETY: pgdat, order, highest, and reclaimed are valid trace values.
    unsafe {
        bindings::rust_helper_kswapd_trace_balance_end(pgdat, order, highest, sc_nr_reclaimed(sc));
    }
    0
}

/// # Safety
///
/// `pgdat` must be live and `order` and `highest_zoneidx` must describe its
/// managed zones.
unsafe fn balance_pgdat(pgdat: *mut Pgdat, order: c_int, highest: c_int) -> c_int {
    let mut context = BalanceContext {
        pgdat,
        order,
        highest,
        result: order,
    };
    // SAFETY: The callback initializes its own scan storage and context is live.
    unsafe {
        bindings::rust_helper_direct_reclaim_run(
            (ptr::addr_of_mut!(context)).cast(),
            Some(balance_callback),
        );
    }
    context.result
}

/// # Safety
///
/// `pgdat` must be live and retain a valid wait queue and request fields.
unsafe fn kswapd_try_to_sleep(
    pgdat: *mut Pgdat,
    alloc_order: c_int,
    reclaim_order: c_int,
    highest: c_int,
) {
    // SAFETY: These query the current kswapd worker and stop request.
    let freezing = unsafe { bindings::rust_helper_kswapd_freezing() };
    // SAFETY: This queries the current kswapd worker's stop request.
    let stop = unsafe { bindings::rust_helper_kswapd_should_stop() };
    if freezing || stop {
        return;
    }

    let mut wait = MaybeUninit::<KswapdWait>::uninit();
    let wait_ptr = wait.as_mut_ptr();
    // SAFETY: wait_ptr provides uninitialized stack storage for the wait entry.
    unsafe {
        bindings::rust_helper_kswapd_wait_init(wait_ptr);
        bindings::rust_helper_kswapd_prepare_wait(pgdat, wait_ptr);
    }

    let mut remaining = 0 as c_long;
    // SAFETY: pgdat, wait, and the balance outcome are live.
    if unsafe { prepare_kswapd_sleep(pgdat, reclaim_order, highest) } {
        // SAFETY: These reset and notify retained compaction state.
        unsafe {
            bindings::rust_helper_kswapd_reset_isolation(pgdat);
            bindings::rust_helper_kswapd_wakeup_compact(pgdat, alloc_order, highest);
        }
        let ticks = // SAFETY: This reads a kernel timing constant.
            unsafe { bindings::rust_helper_kswapd_short_sleep() };
        remaining =
            // SAFETY: The wait entry is queued and this worker may sleep.
            unsafe {
                bindings::rust_helper_kswapd_schedule_timeout(ticks)
            };

        if should_restore_request(remaining) {
            let current = // SAFETY: pgdat retains its request fields.
                unsafe {
                    bindings::rust_helper_kswapd_read_highest(pgdat)
                };
            let selected = selected_highest(current, highest);
            // SAFETY: pgdat retains its request fields.
            unsafe {
                bindings::rust_helper_kswapd_write_highest(pgdat, selected);
            }
            let current_order = // SAFETY: pgdat retains its request fields.
                unsafe {
                    bindings::rust_helper_kswapd_read_order(pgdat)
                };
            if current_order < reclaim_order {
                // SAFETY: pgdat retains its request fields.
                unsafe {
                    bindings::rust_helper_kswapd_write_order(pgdat, reclaim_order);
                }
            }
        }

        // SAFETY: The wait entry was queued above.
        unsafe {
            bindings::rust_helper_kswapd_finish_wait(pgdat, wait_ptr);
            bindings::rust_helper_kswapd_prepare_wait(pgdat, wait_ptr);
        }
    }

    let ready = if remaining == 0 {
        // SAFETY: pgdat and wait remain live after the short sleep.
        unsafe { prepare_kswapd_sleep(pgdat, reclaim_order, highest) }
    } else {
        false
    };
    if should_full_sleep(remaining, ready) {
        // SAFETY: pgdat is live and this is the background sleep path.
        unsafe {
            bindings::rust_helper_kswapd_trace_sleep(pgdat);
        }
        // SAFETY: This changes the retained per-CPU error thresholds.
        unsafe {
            bindings::rust_helper_kswapd_set_percpu_threshold(pgdat, true);
        }
        let stop = // SAFETY: This queries the current kswapd worker.
            unsafe { bindings::rust_helper_kswapd_should_stop() };
        if !stop {
            // SAFETY: The wait entry remains queued for this scheduler sleep.
            unsafe {
                bindings::rust_helper_kswapd_schedule();
            }
        }
        // SAFETY: Restore the normal per-CPU pressure thresholds.
        unsafe {
            bindings::rust_helper_kswapd_set_percpu_threshold(pgdat, false);
        }
    } else {
        let item = if remaining != 0 {
            LOW_WMARK_HIT_QUICKLY
        } else {
            HIGH_WMARK_HIT_QUICKLY
        };
        // SAFETY: item selects a retained vmstat event.
        unsafe {
            bindings::rust_helper_kswapd_count_vm_event(item);
        }
    }

    // SAFETY: The wait entry was queued on every path reaching this point.
    unsafe {
        bindings::rust_helper_kswapd_finish_wait(pgdat, wait_ptr);
    }
}

/// # Safety
///
/// `data` must point to the live node whose kswapd thread is being started.
unsafe extern "C" fn kswapd_thread(data: *mut c_void) -> c_int {
    let pgdat = data.cast::<Pgdat>();
    // A create/stop rollback can stop a task before it is first woken.
    // SAFETY: This queries the current worker's stop request.
    if unsafe { bindings::rust_helper_kswapd_should_stop() } {
        return 0;
    }
    // SAFETY: This changes the current worker's retained task role.
    unsafe {
        bindings::rust_helper_kswapd_set_task_flags();
        bindings::rust_helper_kswapd_set_freezable();
        bindings::rust_helper_kswapd_write_order(pgdat, 0);
        bindings::rust_helper_kswapd_write_highest(pgdat, MAX_NR_ZONES);
        bindings::rust_helper_kswapd_reset_writeback_throttled(pgdat);
    }

    let mut highest = MAX_NR_ZONES - 1;
    loop {
        let mut alloc_order = // SAFETY: pgdat retains its current request.
            unsafe { bindings::rust_helper_kswapd_read_order(pgdat) };
        let mut reclaim_order = alloc_order;
        let current = // SAFETY: pgdat retains its current request.
            unsafe { bindings::rust_helper_kswapd_read_highest(pgdat) };
        highest = selected_highest(current, highest);
        let mut saw_frozen = false;
        let mut stopped = false;

        loop {
            // SAFETY: pgdat is live and this is the current worker.
            unsafe {
                kswapd_try_to_sleep(pgdat, alloc_order, reclaim_order, highest);
            }

            alloc_order =
                // SAFETY: pgdat retains its current request.
                unsafe {
                    bindings::rust_helper_kswapd_read_order(pgdat)
                };
            let current = // SAFETY: pgdat retains its current request.
                unsafe {
                    bindings::rust_helper_kswapd_read_highest(pgdat)
                };
            highest = selected_highest(current, highest);
            // SAFETY: This consumes the published request.
            unsafe {
                bindings::rust_helper_kswapd_write_order(pgdat, 0);
                bindings::rust_helper_kswapd_write_highest(pgdat, MAX_NR_ZONES);
            }

            let mut was_frozen = false;
            // SAFETY: pgdat is live and the current worker handles freezer stop.
            let stop =
                unsafe { bindings::rust_helper_kswapd_freezable_should_stop(&mut was_frozen) };
            if stop {
                stopped = true;
                break;
            }
            if was_frozen {
                saw_frozen = true;
                break;
            }

            // SAFETY: pgdat is live and the worker is waking to reclaim.
            unsafe {
                bindings::rust_helper_kswapd_trace_wake(pgdat, highest, alloc_order);
            }
            reclaim_order =
                // SAFETY: pgdat and request values are valid.
                unsafe {
                    balance_pgdat(pgdat, alloc_order, highest)
                };
            if !fallback_to_sleep(alloc_order, reclaim_order) {
                break;
            }
        }

        if stopped {
            break;
        }
        if saw_frozen {
            continue;
        }
    }

    // SAFETY: This restores the current worker's retained task role.
    unsafe {
        bindings::rust_helper_kswapd_clear_task_flags();
    }
    0
}

/// # Safety
///
/// `zone` must be live and `gfp_mask`, `order`, and `highest` must describe a
/// valid allocation request. `pgdat` and its wait queue are reached from zone.
#[export]
unsafe extern "C" fn wakeup_kswapd(zone: *mut Zone, gfp_mask: u32, order: c_int, highest: u32) {
    if enter(Entry::Wakeup) {
        return;
    }
    let highest = highest as c_int;

    let managed = // SAFETY: zone is live.
        unsafe { bindings::rust_helper_kswapd_zone_managed(zone) };
    if !managed {
        complete(Entry::Wakeup);
        return;
    }
    let allowed = // SAFETY: zone is live and the retained cpuset check applies.
        unsafe {
            bindings::rust_helper_direct_reclaim_cpuset_zone_allowed(zone)
        };
    if !allowed {
        complete(Entry::Wakeup);
        return;
    }

    let pgdat = // SAFETY: zone is live and refers to its live node.
        unsafe { bindings::rust_helper_kswapd_zone_pgdat(zone) };
    let original_highest = // SAFETY: pgdat retains its request fields.
        unsafe { bindings::rust_helper_kswapd_read_highest(pgdat) };
    let original_order = // SAFETY: pgdat retains its request fields.
        unsafe { bindings::rust_helper_kswapd_read_order(pgdat) };
    if original_highest == MAX_NR_ZONES || original_highest < highest {
        // SAFETY: pgdat retains its request fields.
        unsafe {
            bindings::rust_helper_kswapd_write_highest(pgdat, highest);
        }
    }
    if original_order < order {
        // SAFETY: pgdat retains its request fields.
        unsafe {
            bindings::rust_helper_kswapd_write_order(pgdat, order);
        }
    }

    if check_progress(Entry::Wakeup) {
        // SAFETY: Restore the exact values observed before this wakeup.
        unsafe {
            bindings::rust_helper_kswapd_write_order(pgdat, original_order);
            bindings::rust_helper_kswapd_write_highest(pgdat, original_highest);
        }
        rollback(Entry::Wakeup);
        return;
    }

    let active = // SAFETY: pgdat owns its kswapd wait queue.
        unsafe { bindings::rust_helper_kswapd_wait_active(pgdat) };
    if !active {
        complete(Entry::Wakeup);
        return;
    }

    let hopeless = hopeless_now(pgdat);
    let leave_to_direct = hopeless
        || (pgdat_balanced(pgdat, order, highest) && !pgdat_watermark_boosted(pgdat, highest));
    if leave_to_direct {
        if wakeup_needs_compaction(gfp_mask) {
            // SAFETY: pgdat and compaction state are live.
            unsafe {
                bindings::rust_helper_kswapd_wakeup_compact(pgdat, order, highest);
            }
        }
        complete(Entry::Wakeup);
        return;
    }

    // SAFETY: pgdat, allocation values, and mask are valid trace values.
    unsafe {
        bindings::rust_helper_kswapd_trace_wakeup(pgdat, highest, order, gfp_mask);
        bindings::rust_helper_kswapd_wake_wait(pgdat);
    }
    complete(Entry::Wakeup);
}

/// # Safety
///
/// `nid` must identify a node installed by the memory-management core.
#[export]
unsafe extern "C" fn kswapd_run(nid: c_int) {
    if enter(Entry::Run) {
        return;
    }

    let pgdat = // SAFETY: nid identifies the node selected by the caller.
        unsafe { bindings::rust_helper_kswapd_node_data(nid) };
    // SAFETY: The node lock coordinates the task publication below.
    unsafe {
        bindings::rust_helper_kswapd_lock(pgdat);
    }
    let existing = // SAFETY: The node lock protects this pointer.
        unsafe { bindings::rust_helper_kswapd_task(pgdat) };
    if !existing.is_null() {
        if check_progress(Entry::Run) {
            // SAFETY: The lock acquired above remains held on this path.
            unsafe {
                bindings::rust_helper_kswapd_unlock(pgdat);
            }
            rollback(Entry::Run);
            return;
        }
        // SAFETY: The lock acquired above remains held on this path.
        unsafe {
            bindings::rust_helper_kswapd_unlock(pgdat);
        }
        complete(Entry::Run);
        return;
    }

    let task = // SAFETY: The helper installs the Rust thread callback on this node.
        unsafe {
            bindings::rust_helper_kswapd_create_task(
                pgdat,
                nid,
                Some(kswapd_thread),
            )
        };
    let is_err = // SAFETY: task is the return value of kthread creation.
        unsafe { bindings::rust_helper_kswapd_task_is_err(task) };
    if is_err {
        // SAFETY: The node remains locked and task holds the error pointer.
        unsafe {
            bindings::rust_helper_kswapd_report_create_error(nid, task);
        }
        let running = // SAFETY: This reads the retained system lifecycle state.
            unsafe { bindings::rust_helper_kswapd_system_running() };
        if !running {
            // SAFETY: This preserves the original fatal boot invariant.
            unsafe {
                bindings::rust_helper_kswapd_bug_boot();
            }
        }
        // SAFETY: The failed task does not remain published.
        unsafe {
            bindings::rust_helper_kswapd_set_task(pgdat, ptr::null_mut());
            bindings::rust_helper_kswapd_unlock(pgdat);
        }
        complete(Entry::Run);
        return;
    }

    // SAFETY: The newly created task is owned by this node.
    unsafe {
        bindings::rust_helper_kswapd_set_task(pgdat, task);
    }
    if check_progress(Entry::Run) {
        // SAFETY: Roll back both publication and the unstarted kthread.
        unsafe {
            bindings::rust_helper_kswapd_set_task(pgdat, ptr::null_mut());
            bindings::rust_helper_kswapd_stop_task(task);
            bindings::rust_helper_kswapd_unlock(pgdat);
        }
        rollback(Entry::Run);
        return;
    }

    // SAFETY: The published task is live and ready to start.
    unsafe {
        bindings::rust_helper_kswapd_wake_task(task);
        bindings::rust_helper_kswapd_unlock(pgdat);
    }
    complete(Entry::Run);
}

/// # Safety
///
/// `nid` must identify a node installed by the memory-management core.
#[export]
unsafe extern "C" fn kswapd_stop(nid: c_int) {
    if enter(Entry::Stop) {
        return;
    }

    let pgdat = // SAFETY: nid identifies the node selected by the caller.
        unsafe { bindings::rust_helper_kswapd_node_data(nid) };
    // SAFETY: The node lock coordinates task removal below.
    unsafe {
        bindings::rust_helper_kswapd_lock(pgdat);
    }
    let task = // SAFETY: The node lock protects this pointer.
        unsafe { bindings::rust_helper_kswapd_task(pgdat) };

    if check_progress(Entry::Stop) {
        // SAFETY: The lock acquired above remains held on this path.
        unsafe {
            bindings::rust_helper_kswapd_unlock(pgdat);
        }
        rollback(Entry::Stop);
        return;
    }

    if !task.is_null() {
        // SAFETY: This is the node-owned kswapd task, protected by the lock.
        unsafe {
            bindings::rust_helper_kswapd_stop_task(task);
            bindings::rust_helper_kswapd_set_task(pgdat, ptr::null_mut());
        }
    }
    // SAFETY: The lock acquired above is released on every normal path.
    unsafe {
        bindings::rust_helper_kswapd_unlock(pgdat);
    }
    complete(Entry::Stop);
}

/// # Safety
///
/// `pgdat` must be live and `reason` must be a valid retained reset reason.
#[export]
unsafe extern "C" fn kswapd_clear_hopeless(pgdat: *mut Pgdat, reason: u32) {
    if enter(Entry::Clear) {
        return;
    }

    if check_progress(Entry::Clear) {
        rollback(Entry::Clear);
        return;
    }

    let previous =
        // SAFETY: pgdat owns its live failure counter.
        unsafe { bindings::rust_helper_kswapd_failure_reset(pgdat) };
    if previous != 0 {
        // SAFETY: pgdat and reason describe the trace event.
        unsafe {
            bindings::rust_helper_kswapd_trace_clear_hopeless(pgdat, reason as c_int);
        }
    }
    complete(Entry::Clear);
}

/// # Safety
///
/// `pgdat` must be live and `order` and `highest` must describe an allocation.
#[export]
unsafe extern "C" fn kswapd_try_clear_hopeless(pgdat: *mut Pgdat, order: u32, highest: c_int) {
    if enter(Entry::TryClear) {
        return;
    }

    if check_progress(Entry::TryClear) {
        rollback(Entry::TryClear);
        return;
    }

    if pgdat_balanced(pgdat, order as c_int, highest) {
        let reason = if current_is_kswapd() {
            CLEAR_KSWAPD
        } else {
            CLEAR_DIRECT
        };
        let previous = // SAFETY: pgdat owns its live failure counter.
            unsafe { bindings::rust_helper_kswapd_failure_reset(pgdat) };
        if previous != 0 {
            // SAFETY: pgdat and reason describe the trace event.
            unsafe {
                bindings::rust_helper_kswapd_trace_clear_hopeless(pgdat, reason);
            }
        }
    }
    complete(Entry::TryClear);
}

/// # Safety
///
/// `pgdat` must be live and retain its failure counter.
#[export]
unsafe extern "C" fn kswapd_test_hopeless(pgdat: *mut Pgdat) -> bool {
    if enter(Entry::TestHopeless) {
        return false;
    }
    if check_progress(Entry::TestHopeless) {
        rollback(Entry::TestHopeless);
        return false;
    }
    complete(Entry::TestHopeless);
    hopeless_now(pgdat)
}

fn hopeless_now(pgdat: *mut Pgdat) -> bool {
    // SAFETY: pgdat owns its live failure and limit state.
    let failures = unsafe { bindings::rust_helper_kswapd_failure_count(pgdat) };
    // SAFETY: This reads the retained reclaim retry limit.
    let limit = unsafe { bindings::rust_helper_kswapd_max_retries() };
    failures >= limit
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
fn test_run_stop(nid: c_int, pgdat: *mut Pgdat) {
    // SAFETY: Test-owned node manipulation is serialized by kswapd_lock.
    let saved = unsafe {
        bindings::rust_helper_kswapd_lock(pgdat);
        let task = bindings::rust_helper_kswapd_task(pgdat);
        bindings::rust_helper_kswapd_set_task(pgdat, ptr::null_mut());
        bindings::rust_helper_kswapd_unlock(pgdat);
        task
    };
    // SAFETY: nid and pgdat are supplied by the live KUnit fixture.
    unsafe {
        kswapd_stop(nid);
        bindings::rust_helper_kswapd_lock(pgdat);
        bindings::rust_helper_kswapd_set_task(pgdat, saved);
        bindings::rust_helper_kswapd_unlock(pgdat);
    }
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    ABORT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_fail_next(entry: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_fail_stage(entry: u32, stage: u32) {
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry > TEST_ENTRY_COUNT as u32 || stage >= TEST_STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_run(
    entry: u32,
    nid: c_int,
    pgdat: *mut Pgdat,
    zone: *mut Zone,
    order: c_int,
    gfp_mask: u32,
    highest: c_int,
    reason: c_int,
) -> i64 {
    match entry {
        ENTRY_WAKEUP => {
            // SAFETY: The KUnit fixture supplies live allocation objects.
            unsafe {
                wakeup_kswapd(zone, gfp_mask, order, highest as u32);
            }
        }
        ENTRY_RUN => {
            // SAFETY: The KUnit fixture supplies the live node id.
            unsafe {
                kswapd_run(nid);
            }
        }
        ENTRY_STOP => test_run_stop(nid, pgdat),
        ENTRY_CLEAR => {
            // SAFETY: The KUnit fixture supplies a live node and reason.
            unsafe {
                kswapd_clear_hopeless(pgdat, reason as u32);
            }
        }
        ENTRY_TRY_CLEAR => {
            // SAFETY: The KUnit fixture supplies a live node and request.
            unsafe {
                kswapd_try_clear_hopeless(pgdat, order as u32, highest);
            }
        }
        ENTRY_TEST_HOPELESS => {
            // SAFETY: The KUnit fixture supplies a live node.
            let _ = unsafe { kswapd_test_hopeless(pgdat) };
        }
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

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_policy() -> bool {
    choose_page_item(true, 1) == NR_FREE_PAGES_BLOCKS
        && choose_page_item(true, 0) == NR_FREE_PAGES
        && choose_page_item(false, 1) == NR_FREE_PAGES
        && should_limit_boost(1, DEF_PRIORITY - 2)
        && !should_limit_boost(0, DEF_PRIORITY - 2)
        && should_raise_priority(true, 1)
        && should_raise_priority(false, 0)
        && !should_raise_priority(false, 1)
        && should_retry_cache(0, 0, false, true)
        && !should_retry_cache(1, 0, false, true)
        && !should_retry_cache(0, 1, false, true)
        && !should_retry_cache(0, 0, true, true)
        && !should_retry_cache(0, 0, false, false)
        && should_count_failure(0, false)
        && !should_count_failure(0, true)
        && !should_count_failure(1, false)
        && selected_highest(MAX_NR_ZONES, ZONE_NORMAL) == ZONE_NORMAL
        && selected_highest(2, ZONE_NORMAL) == 2
        && fallback_to_sleep(2, 0)
        && !fallback_to_sleep(0, 0)
        && should_full_sleep(0, true)
        && !should_full_sleep(1, true)
        && !should_full_sleep(0, false)
        && should_restore_request(1)
        && !should_restore_request(0)
        && wakeup_needs_compaction(GFP_KERNEL & !GFP_DIRECT_RECLAIM)
        && !wakeup_needs_compaction(GFP_KERNEL)
}

#[cfg(CONFIG_KSWAPD_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_kswapd_state_test_task_state_clear() -> bool {
    // SAFETY: This only tests the current task's reclaim-state pointer.
    !unsafe { bindings::rust_helper_direct_reclaim_current_has_reclaim_state() }
}
