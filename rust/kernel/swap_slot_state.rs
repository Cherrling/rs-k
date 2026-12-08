// SPDX-License-Identifier: GPL-2.0-only

//! Native swap slot state.
//!
//! Rust directly defines cluster scan, slot allocation, cluster relocation,
//! swap count decrement, batch release, range accounting, and final cluster
//! release transitions. C retains the swap layouts, locks, table encoding,
//! swap-cache operations, reclaim callbacks, per-CPU storage, list
//! primitives, hardware invalidation, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_uint, c_ulong};
#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
use macros::export;

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Si = bindings::swap_info_struct;
type Ci = bindings::swap_cluster_info;
type Folio = bindings::folio;

const ENTRY_INVALID: c_uint = bindings::RUST_SWAP_SLOT_ENTRY_INVALID;

const CLUSTER_FLAG_FREE: u8 = bindings::RUST_SWAP_SLOT_CLUSTER_FLAG_FREE as u8;
const CLUSTER_FLAG_NONFULL: u8 = bindings::RUST_SWAP_SLOT_CLUSTER_FLAG_NONFULL as u8;
const CLUSTER_FLAG_FRAG: u8 = bindings::RUST_SWAP_SLOT_CLUSTER_FLAG_FRAG as u8;
const CLUSTER_FLAG_FULL: u8 = bindings::RUST_SWAP_SLOT_CLUSTER_FLAG_FULL as u8;

const MOVE_NONFULL: c_uint = bindings::RUST_SWAP_SLOT_MOVE_NONFULL;
const MOVE_FRAG: c_uint = bindings::RUST_SWAP_SLOT_MOVE_FRAG;
const MOVE_FULL: c_uint = bindings::RUST_SWAP_SLOT_MOVE_FULL;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Alloc = bindings::RUST_SWAP_SLOT_STAGE_ALLOC,
    Scan = bindings::RUST_SWAP_SLOT_STAGE_SCAN,
    Relocate = bindings::RUST_SWAP_SLOT_STAGE_RELOCATE,
    Put = bindings::RUST_SWAP_SLOT_STAGE_PUT,
    Release = bindings::RUST_SWAP_SLOT_STAGE_RELEASE,
    Reclaim = bindings::RUST_SWAP_SLOT_STAGE_RECLAIM,
    RangeAlloc = bindings::RUST_SWAP_SLOT_STAGE_RANGE_ALLOC,
    RangeFree = bindings::RUST_SWAP_SLOT_STAGE_RANGE_FREE,
}

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SWAP_SLOT_STAGE_COUNT as usize;
#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn cluster_size() -> c_ulong {
    // SAFETY: The helper returns a compile-time layout constant.
    unsafe { bindings::rust_helper_swap_slot_cluster_size() as c_ulong }
}

#[inline]
fn count_max() -> c_int {
    // SAFETY: The helper returns a compile-time table constant.
    unsafe { bindings::rust_helper_swap_slot_count_max() }
}

#[inline]
fn offlist_bit() -> c_ulong {
    // SAFETY: The helper returns a compile-time counter-bit constant.
    unsafe { bindings::rust_helper_swap_slot_offlist_bit() }
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn writeok(si: *const Si) -> bool {
    // SAFETY: The caller supplies a live swap device.
    unsafe { bindings::rust_helper_swap_slot_writeok(si) }
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn discardable(si: *const Si) -> bool {
    // SAFETY: The caller supplies a live swap device.
    unsafe { bindings::rust_helper_swap_slot_discardable(si) }
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn pages(si: *const Si) -> c_uint {
    // SAFETY: The caller supplies a live swap device.
    unsafe { bindings::rust_helper_swap_slot_pages(si) }
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn swap_type(si: *const Si) -> c_int {
    // SAFETY: The caller supplies a live swap device.
    unsafe { bindings::rust_helper_swap_slot_type(si) }
}

#[inline]
/// # Safety
///
/// `ci` must point to a live cluster with its lock held.
unsafe fn cluster_empty(ci: *const Ci) -> bool {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_cluster_empty(ci) }
}

#[inline]
/// # Safety
///
/// `ci` must point to a live cluster with its lock held.
unsafe fn cluster_usable(ci: *mut Ci, order: c_uint) -> bool {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_cluster_usable(ci, order) }
}

#[inline]
/// # Safety
///
/// `ci` must point to a live cluster with its lock held.
unsafe fn cluster_count(ci: *const Ci) -> u16 {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_cluster_count(ci) }
}

#[inline]
/// # Safety
///
/// `ci` must point to a live cluster with its lock held.
unsafe fn set_cluster_count(ci: *mut Ci, count: u16) {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_set_cluster_count(ci, count) };
}

#[inline]
/// # Safety
///
/// `ci` must point to a live cluster with its lock held.
unsafe fn cluster_flags(ci: *const Ci) -> u8 {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_cluster_flags(ci) }
}

#[inline]
/// # Safety
///
/// `ci` must point to a live cluster with its lock held.
unsafe fn cluster_order(ci: *const Ci) -> u8 {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_cluster_order(ci) }
}

#[inline]
/// # Safety
///
/// `ci` must point to a live cluster with its lock held.
unsafe fn set_cluster_order(ci: *mut Ci, order: u8) {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_set_cluster_order(ci, order) };
}

#[inline]
/// # Safety
///
/// `si` and `ci` must identify the same live swap device and cluster.
unsafe fn cluster_offset(si: *mut Si, ci: *mut Ci) -> c_uint {
    // SAFETY: The caller supplies matching live objects.
    unsafe { bindings::rust_helper_swap_slot_cluster_offset(si, ci) }
}

#[inline]
/// # Safety
///
/// `folio` must point to a live folio.
unsafe fn folio_order(folio: *const Folio) -> c_uint {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_swap_slot_folio_order(folio) }
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and the cluster must be empty in the
/// selected range.
unsafe fn assert_empty(ci: *mut Ci, ci_off: c_uint, nr_pages: c_uint) {
    // SAFETY: The caller supplies a live locked cluster and empty range.
    unsafe { bindings::rust_helper_swap_slot_assert_empty(ci, ci_off, nr_pages) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and satisfy the swap-cache contract.
unsafe fn cache_add_folio(ci: *mut Ci, folio: *mut Folio, ty: c_int, offset: c_ulong) {
    // SAFETY: The caller supplies live locked state and a valid swap entry.
    unsafe { bindings::rust_helper_swap_slot_cache_add_folio(ci, folio, ty, offset) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and the slot must be empty.
unsafe fn cache_add_hibernation(ci: *mut Ci, ci_off: c_uint) {
    // SAFETY: The caller supplies a live locked cluster and empty slot.
    unsafe { bindings::rust_helper_swap_slot_cache_add_hibernation(ci, ci_off) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn table_get(ci: *mut Ci, ci_off: c_uint) -> c_ulong {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_table_get(ci, ci_off) }
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn table_set_count(ci: *mut Ci, ci_off: c_uint, count: c_int) {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_table_set_count(ci, ci_off, count) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn table_clear(ci: *mut Ci, ci_off: c_uint) {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_table_clear(ci, ci_off) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn tb_count(value: c_ulong) -> c_int {
    // SAFETY: This helper only inspects the supplied table value.
    unsafe { bindings::rust_helper_swap_slot_tb_count(value) }
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn tb_null(value: c_ulong) -> bool {
    // SAFETY: This helper only inspects the supplied table value.
    unsafe { bindings::rust_helper_swap_slot_tb_null(value) }
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn tb_folio(value: c_ulong) -> bool {
    // SAFETY: This helper only inspects the supplied table value.
    unsafe { bindings::rust_helper_swap_slot_tb_folio(value) }
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn warn_count(value: c_ulong) {
    // SAFETY: The caller supplies a live table entry.
    unsafe { bindings::rust_helper_swap_slot_warn_count(value) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn warn_release(value: c_ulong) {
    // SAFETY: The caller supplies a live table entry.
    unsafe { bindings::rust_helper_swap_slot_warn_release(value) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and an extended count.
unsafe fn warn_extend_count(count: c_uint) {
    // SAFETY: The caller supplies an extended counter entry.
    unsafe { bindings::rust_helper_swap_slot_warn_extend_count(count) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn clear_zero(ci: *mut Ci, ci_off: c_uint) {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_clear_zero(ci, ci_off) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn clear_memcg(ci: *mut Ci, ci_off: c_uint) -> u16 {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_clear_memcg(ci, ci_off) }
}

#[inline]
fn uncharge_memcg(id: u16, nr_pages: c_uint) {
    // SAFETY: The identifier came from a live swap slot.
    unsafe { bindings::rust_helper_swap_slot_uncharge_memcg(id, nr_pages) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and the extended table must exist.
unsafe fn extend(ci: *const Ci, ci_off: c_uint) -> c_uint {
    // SAFETY: The caller supplies a live locked cluster and extended table.
    unsafe { bindings::rust_helper_swap_slot_extend(ci, ci_off) }
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and the extended table must exist.
unsafe fn set_extend(ci: *mut Ci, ci_off: c_uint, count: c_uint) {
    // SAFETY: The caller supplies a live locked cluster and extended table.
    unsafe { bindings::rust_helper_swap_slot_set_extend(ci, ci_off, count) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn try_free_extend(ci: *mut Ci) {
    // SAFETY: The caller supplies a live locked cluster.
    unsafe { bindings::rust_helper_swap_slot_try_free_extend(ci) };
}

#[inline]
/// # Safety
///
/// `si` must identify a live swap device and `offset` a pinned slot.
unsafe fn try_reclaim(si: *mut Si, offset: c_ulong) -> c_int {
    // SAFETY: The caller supplies a live swap device and pinned slot.
    unsafe { bindings::rust_helper_swap_slot_try_reclaim(si, offset) }
}

#[inline]
/// # Safety
///
/// `si` must identify a live swap device and `offset` a pinned slot.
unsafe fn try_reclaim_unmapped(si: *mut Si, offset: c_ulong) -> c_int {
    // SAFETY: The caller supplies a live swap device and pinned slot.
    unsafe { bindings::rust_helper_swap_slot_try_reclaim_unmapped(si, offset) }
}

#[inline]
fn vm_full() -> bool {
    // SAFETY: The helper only reads the global swap usage state.
    unsafe { bindings::rust_helper_swap_slot_vm_full() }
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn schedule_reclaim(si: *mut Si) {
    // SAFETY: The caller supplies a live swap device.
    unsafe { bindings::rust_helper_swap_slot_schedule_reclaim(si) };
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn inuse_add(si: *mut Si, nr_entries: c_uint) -> c_long {
    // SAFETY: The caller supplies a live swap device.
    unsafe { bindings::rust_helper_swap_slot_inuse_add(si, nr_entries) }
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn inuse_sub(si: *mut Si, nr_entries: c_uint) -> c_long {
    // SAFETY: The caller supplies a live swap device.
    unsafe { bindings::rust_helper_swap_slot_inuse_sub(si, nr_entries) }
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn remove_avail(si: *mut Si) {
    // SAFETY: The caller supplies a live swap device and holds the original
    // device lock contract.
    unsafe { bindings::rust_helper_swap_slot_remove_avail(si) };
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device.
unsafe fn add_avail(si: *mut Si) {
    // SAFETY: The caller supplies a live swap device and holds the original
    // device lock contract.
    unsafe { bindings::rust_helper_swap_slot_add_avail(si) };
}

#[inline]
fn pages_add(nr_entries: c_uint) {
    // SAFETY: The helper only updates the global swap page counter.
    unsafe { bindings::rust_helper_swap_slot_pages_add(nr_entries) };
}

#[inline]
fn pages_sub(nr_entries: c_uint) {
    // SAFETY: The helper only updates the global swap page counter.
    unsafe { bindings::rust_helper_swap_slot_pages_sub(nr_entries) };
}

#[inline]
/// # Safety
///
/// `si` must point to a live swap device and the range must satisfy the
/// original release contract.
unsafe fn range_cleanup(si: *mut Si, offset: c_ulong, nr_entries: c_uint) {
    // SAFETY: The caller supplies a live device and valid released range.
    unsafe { bindings::rust_helper_swap_slot_range_cleanup(si, offset, nr_entries) };
}

#[inline]
fn free_barrier() {
    // SAFETY: This helper only issues the required memory barrier.
    unsafe { bindings::rust_helper_swap_slot_free_barrier() };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock.
unsafe fn move_cluster(si: *mut Si, ci: *mut Ci, target: c_uint, order: c_uint) {
    // SAFETY: The caller supplies live state and the cluster lock.
    unsafe { bindings::rust_helper_swap_slot_move_cluster(si, ci, target, order) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and satisfy the discard contract.
unsafe fn schedule_discard(si: *mut Si, ci: *mut Ci) {
    // SAFETY: The caller supplies live state and the cluster lock.
    unsafe { bindings::rust_helper_swap_slot_schedule_discard(si, ci) };
}

#[inline]
/// # Safety
///
/// The caller must hold the cluster lock and the cluster must be empty.
unsafe fn free_cluster(si: *mut Si, ci: *mut Ci) {
    // SAFETY: The caller supplies live state and the cluster lock.
    unsafe { bindings::rust_helper_swap_slot_free_cluster(si, ci) };
}

/// Releases one empty cluster or schedules its discard.
///
/// # Safety
///
/// `si` and `ci` must be live and the cluster lock must be held.
unsafe fn release_empty_cluster(si: *mut Si, ci: *mut Ci) {
    // SAFETY: The caller supplies a live device.
    if unsafe { discardable(si) } {
        // SAFETY: The caller holds the cluster lock.
        unsafe { schedule_discard(si, ci) };
    } else {
        // SAFETY: The caller holds the cluster lock.
        unsafe { free_cluster(si, ci) };
    }
}

/// Adds one used range to global swap availability state.
///
/// # Safety
///
/// `si` must identify a live swap device and the range must belong to it.
unsafe fn swap_usage_add_impl(si: *mut Si, nr_entries: c_uint) -> bool {
    // SAFETY: The caller supplies a live swap device.
    let value = unsafe { inuse_add(si, nr_entries) };
    // SAFETY: The caller supplies a live swap device.
    if value == unsafe { pages(si) } as c_long {
        // SAFETY: The caller supplies a live swap device.
        unsafe { remove_avail(si) };
        true
    } else {
        false
    }
}

/// Removes one released range from global swap availability state.
///
/// # Safety
///
/// `si` must identify a live swap device and the range must belong to it.
unsafe fn swap_usage_sub_impl(si: *mut Si, nr_entries: c_uint) {
    // SAFETY: The caller supplies a live swap device.
    let value = unsafe { inuse_sub(si, nr_entries) } as c_ulong;
    if value & offlist_bit() != 0 {
        // SAFETY: The caller supplies a live swap device.
        unsafe { add_avail(si) };
    }
}

/// Tests whether one slot range can be allocated.
///
/// # Safety
///
/// The cluster lock must be held and all pointers must remain live.
unsafe fn scan_range(ci: *mut Ci, offset: c_ulong, nr_pages: c_uint) -> (bool, bool) {
    let size = cluster_size();
    let mut ci_off = (offset % size) as c_uint;
    let ci_end = ci_off + nr_pages;
    let mut need_reclaim = false;

    loop {
        // SAFETY: The caller holds the cluster lock.
        let value = unsafe { table_get(ci, ci_off) };
        // SAFETY: The cluster lock is held.
        if unsafe { tb_null(value) } {
            ci_off += 1;
            if ci_off >= ci_end {
                break;
            }
            continue;
        }

        // SAFETY: The cluster lock is held.
        if unsafe { tb_folio(value) } && unsafe { tb_count(value) } == 0 {
            if !vm_full() {
                return (false, need_reclaim);
            }
            need_reclaim = true;
            ci_off += 1;
            if ci_off >= ci_end {
                break;
            }
            continue;
        }

        // SAFETY: The cluster lock is held.
        unsafe { warn_count(value) };
        return (false, need_reclaim);
    }

    (true, need_reclaim)
}

/// Tries to reclaim cached folios that occupy a candidate range.
///
/// # Safety
///
/// The cluster lock must be held and all pointers must remain live.
unsafe fn reclaim_range(si: *mut Si, ci: *mut Ci, start: c_ulong, order: c_uint) -> (bool, bool) {
    let nr_pages = 1usize << order;
    let end = start + nr_pages;
    let mut offset = start;
    let size = cluster_size();

    // SAFETY: The caller holds the cluster lock.
    unsafe { bindings::rust_helper_swap_slot_cluster_unlock(ci) };
    loop {
        // SAFETY: The device reference remains live during reclaim.
        let value =
            unsafe { bindings::rust_helper_swap_slot_table_get_rcu(ci, (offset % size) as c_uint) };
        // SAFETY: The helper only inspects the table value.
        if unsafe { tb_count(value) } != 0 {
            break;
        }
        // SAFETY: The helper only inspects the table value.
        if unsafe { tb_folio(value) } {
            record(Stage::Reclaim);
            // SAFETY: The caller supplied a pinned swap range.
            if unsafe { try_reclaim(si, offset) } < 0 {
                break;
            }
        }
        offset += 1;
        if offset >= end {
            break;
        }
    }
    // SAFETY: The caller owns the cluster lock.
    unsafe { bindings::rust_helper_swap_slot_lock_cluster(ci) };

    // SAFETY: The cluster lock is held again.
    if !unsafe { cluster_usable(ci, order) } {
        return (false, false);
    }
    // SAFETY: The cluster lock is held.
    if unsafe { cluster_empty(ci) } {
        return (true, true);
    }

    offset = start;
    while offset < end {
        // SAFETY: The cluster lock is held.
        let value = unsafe { table_get(ci, (offset % size) as c_uint) };
        // SAFETY: The helper only inspects the table value.
        if !unsafe { tb_null(value) } {
            return (false, true);
        }
        offset += 1;
    }

    (true, true)
}

/// Allocates one slot range from a locked cluster.
///
/// # Safety
///
/// The cluster lock must be held and all pointers must remain live.
#[no_mangle]
unsafe extern "C" fn __swap_cluster_alloc_entries(
    si: *mut Si,
    ci: *mut Ci,
    folio: *mut Folio,
    ci_off: c_uint,
) -> bool {
    record(Stage::Alloc);
    if injected_failure(Stage::Alloc) {
        return false;
    }

    // SAFETY: The caller supplies a live swap device.
    if !unsafe { writeok(si) } {
        return false;
    }

    let (order, nr_pages) = if !folio.is_null() {
        // SAFETY: The caller supplies a live folio.
        let order = unsafe { folio_order(folio) };
        let nr_pages = 1u32 << order;
        // SAFETY: The caller holds the cluster lock and selected range.
        unsafe { assert_empty(ci, ci_off, nr_pages) };
        // SAFETY: The cluster offset is computed from matching live objects.
        let offset = ci_off as c_ulong + unsafe { cluster_offset(si, ci) } as c_ulong;
        // SAFETY: The caller supplies a live swap device.
        unsafe { cache_add_folio(ci, folio, swap_type(si), offset) };
        (order, nr_pages)
    } else {
        #[cfg(CONFIG_HIBERNATION)]
        {
            // SAFETY: The caller holds the cluster lock and selected slot.
            unsafe { assert_empty(ci, ci_off, 1) };
            // SAFETY: The caller holds the cluster lock and selected slot.
            unsafe { cache_add_hibernation(ci, ci_off) };
            (0, 1)
        }
        #[cfg(not(CONFIG_HIBERNATION))]
        {
            // SAFETY: The helper only emits the original invalid-path warning.
            unsafe { bindings::rust_helper_swap_slot_invalid_alloc() };
            return false;
        }
    };

    // SAFETY: The cluster lock is held.
    let empty = unsafe { cluster_empty(ci) };
    if empty {
        // SAFETY: The cluster lock is held.
        unsafe { set_cluster_order(ci, order as u8) };
    }
    // SAFETY: The cluster lock is held.
    let count = unsafe { cluster_count(ci) };
    // SAFETY: The cluster lock is held and the count was range checked.
    unsafe { set_cluster_count(ci, count.wrapping_add(nr_pages as u16)) };
    // SAFETY: The caller supplied a live swap device.
    unsafe { swap_range_alloc(si, nr_pages) };
    true
}

/// Scans one cluster and allocates a fitting slot range.
///
/// # Safety
///
/// The cluster lock must be held and all pointers must remain live.
#[no_mangle]
unsafe extern "C" fn alloc_swap_scan_cluster(
    si: *mut Si,
    ci: *mut Ci,
    folio: *mut Folio,
    mut offset: c_ulong,
) -> c_uint {
    record(Stage::Scan);
    if injected_failure(Stage::Scan) {
        // SAFETY: The caller holds the cluster lock.
        unsafe { bindings::rust_helper_swap_slot_cluster_unlock(ci) };
        return ENTRY_INVALID;
    }

    let size = cluster_size();
    let start = offset & !(size - 1);
    let mut end = start + size;
    let order = if folio.is_null() {
        0
    } else {
        // SAFETY: The caller supplied a live folio.
        unsafe { folio_order(folio) }
    };
    let nr_pages = 1usize << order;
    let mut found = ENTRY_INVALID;
    let mut next = ENTRY_INVALID;

    // SAFETY: The caller holds the cluster lock.
    if !unsafe { cluster_usable(ci, order) } {
        // SAFETY: The caller holds the cluster lock.
        unsafe { relocate_cluster(si, ci) };
        // SAFETY: The caller holds the cluster lock.
        unsafe { bindings::rust_helper_swap_slot_cluster_unlock(ci) };
        return ENTRY_INVALID;
    }

    // SAFETY: The caller holds the cluster lock.
    let count = unsafe { cluster_count(ci) } as usize;
    if end < nr_pages || count + nr_pages > size {
        // SAFETY: The caller holds the cluster lock.
        unsafe { relocate_cluster(si, ci) };
        // SAFETY: The caller holds the cluster lock.
        unsafe { bindings::rust_helper_swap_slot_cluster_unlock(ci) };
        return ENTRY_INVALID;
    }
    end -= nr_pages;

    while offset <= end {
        // SAFETY: The caller holds the cluster lock.
        let (scanned, need_reclaim) = unsafe { scan_range(ci, offset, nr_pages as c_uint) };
        if !scanned {
            offset += nr_pages;
            continue;
        }

        if need_reclaim {
            // SAFETY: The caller holds the cluster lock.
            let (reclaimed, usable) = unsafe { reclaim_range(si, ci, offset, order) };
            if !usable {
                break;
            }
            // SAFETY: The cluster lock is held again.
            if unsafe { cluster_empty(ci) } {
                offset = start;
            }
            if !reclaimed {
                offset += nr_pages;
                continue;
            }
        }

        // SAFETY: The caller holds the cluster lock.
        if !unsafe { __swap_cluster_alloc_entries(si, ci, folio, (offset % size) as c_uint) } {
            break;
        }
        found = offset as c_uint;
        offset += nr_pages;
        // SAFETY: The caller holds the cluster lock.
        if (unsafe { cluster_count(ci) } as usize) < size && offset <= end {
            next = offset as c_uint;
        }
        break;
    }

    // SAFETY: The caller holds the cluster lock.
    unsafe { relocate_cluster(si, ci) };
    // SAFETY: This releases the caller's cluster lock.
    unsafe { bindings::rust_helper_swap_slot_cluster_unlock(ci) };
    // SAFETY: The caller supplied a live swap device.
    unsafe { bindings::rust_helper_swap_slot_set_next(si, order, next) };
    found
}

/// Decreases one swap slot count.
///
/// # Safety
///
/// The cluster lock must be held and `ci_off` must identify its slot.
#[no_mangle]
unsafe extern "C" fn __swap_cluster_put_entry(ci: *mut Ci, ci_off: c_uint) {
    record(Stage::Put);
    if injected_failure(Stage::Put) {
        return;
    }

    // SAFETY: The caller holds the cluster lock.
    let value = unsafe { table_get(ci, ci_off) };
    // SAFETY: The caller holds the cluster lock.
    let mut count = unsafe { tb_count(value) };
    // SAFETY: The caller holds the cluster lock.
    unsafe { warn_count(value) };
    let max_count = count_max();

    if count == max_count {
        // SAFETY: The caller holds the cluster lock.
        count = unsafe { extend(ci, ci_off) } as c_int;
        // SAFETY: The caller holds the cluster lock.
        unsafe { warn_extend_count(count as c_uint) };
        count -= 1;
        if count == max_count - 1 {
            // SAFETY: The caller holds the cluster lock.
            unsafe { set_extend(ci, ci_off, 0) };
            // SAFETY: The caller holds the cluster lock.
            unsafe { table_set_count(ci, ci_off, count) };
        } else {
            // SAFETY: The caller holds the cluster lock.
            unsafe { set_extend(ci, ci_off, count as c_uint) };
        }
    } else {
        count -= 1;
        // SAFETY: The caller holds the cluster lock.
        unsafe { table_set_count(ci, ci_off, count) };
    }

    if count == max_count - 2 || count == max_count - 1 {
        // SAFETY: The caller holds the cluster lock.
        unsafe { try_free_extend(ci) };
    }
}

/// Releases a contiguous set of slots from one cluster.
///
/// # Safety
///
/// The cluster lock must be held and the range must satisfy the original
/// release contract.
#[no_mangle]
unsafe extern "C" fn __swap_cluster_free_entries(
    si: *mut Si,
    ci: *mut Ci,
    ci_start: c_uint,
    nr_pages: c_uint,
) {
    record(Stage::Release);
    if injected_failure(Stage::Release) {
        return;
    }

    // SAFETY: The caller holds the cluster lock.
    let count = unsafe { cluster_count(ci) };
    // SAFETY: The caller holds the cluster lock.
    unsafe { bindings::rust_helper_swap_slot_warn_release_count(c_uint::from(count), nr_pages) };
    // SAFETY: The caller holds the cluster lock.
    unsafe { set_cluster_count(ci, count.wrapping_sub(nr_pages as u16)) };

    let mut ci_off = ci_start;
    let ci_end = ci_start + nr_pages;
    let mut batch_id = 0u16;
    let mut batch_off = ci_off;
    let mut have_batch = false;
    // SAFETY: The caller supplies matching live objects.
    let ci_head = unsafe { cluster_offset(si, ci) } as c_ulong;

    while ci_off < ci_end {
        // SAFETY: The caller holds the cluster lock.
        let value = unsafe { table_get(ci, ci_off) };
        // SAFETY: The caller holds the cluster lock.
        unsafe { warn_release(value) };
        // SAFETY: The caller holds the cluster lock.
        unsafe { table_clear(ci, ci_off) };
        // SAFETY: The caller holds the cluster lock.
        unsafe { clear_zero(ci, ci_off) };
        // SAFETY: The caller holds the cluster lock.
        let id = unsafe { clear_memcg(ci, ci_off) };
        if batch_id != id {
            if have_batch && batch_id != 0 {
                uncharge_memcg(batch_id, ci_off - batch_off);
            }
            batch_id = id;
            batch_off = ci_off;
            have_batch = true;
        }
        ci_off += 1;
    }

    if have_batch && batch_id != 0 {
        uncharge_memcg(batch_id, ci_off - batch_off);
    }

    // SAFETY: The caller supplied a live device and valid released range.
    unsafe { swap_range_free(si, ci_head + ci_start as c_ulong, nr_pages) };
    // SAFETY: The caller holds the cluster lock.
    unsafe { assert_empty(ci, ci_start, nr_pages) };

    // SAFETY: The caller holds the cluster lock.
    if unsafe { cluster_count(ci) } == 0 {
        // SAFETY: The caller holds the cluster lock.
        unsafe { release_empty_cluster(si, ci) };
    } else {
        // SAFETY: The caller holds the cluster lock.
        let order = c_uint::from(unsafe { cluster_order(ci) });
        // SAFETY: The caller holds the cluster lock.
        if unsafe { cluster_flags(ci) } != CLUSTER_FLAG_NONFULL {
            // SAFETY: The caller holds the cluster lock.
            unsafe { move_cluster(si, ci, MOVE_NONFULL, order) };
        }
    }
}

/// Decreases or releases a contiguous set of swap slots.
///
/// # Safety
///
/// `si` must identify a live swap device and `offset` a pinned range.
#[no_mangle]
unsafe extern "C" fn swap_put_entries_cluster(
    si: *mut Si,
    mut offset: c_ulong,
    nr: c_int,
    reclaim_cache: bool,
) {
    record(Stage::Put);
    if injected_failure(Stage::Put) {
        return;
    }

    // SAFETY: The caller supplied a live device and pinned range.
    let ci = unsafe { bindings::rust_helper_swap_slot_cluster_lock(si, offset) };
    let size = cluster_size();
    let mut ci_off = (offset % size) as c_uint;
    let ci_end = ci_off + nr as c_uint;
    let end = offset + nr as c_ulong;
    let mut need_reclaim = false;
    let mut batch: Option<c_uint> = None;

    loop {
        // SAFETY: The cluster lock is held.
        let value = unsafe { table_get(ci, ci_off) };
        // SAFETY: The cluster lock is held.
        let count = unsafe { tb_count(value) };
        if count == 1 {
            // SAFETY: The cluster lock is held.
            if !unsafe { tb_folio(value) } {
                if batch.is_none() {
                    batch = Some(ci_off);
                }
                ci_off += 1;
                if ci_off >= ci_end {
                    break;
                }
                continue;
            }
            need_reclaim = true;
        }

        // SAFETY: The cluster lock is held.
        unsafe { __swap_cluster_put_entry(ci, ci_off) };
        if let Some(batch_off) = batch.take() {
            // SAFETY: The cluster lock is held.
            unsafe { __swap_cluster_free_entries(si, ci, batch_off, ci_off - batch_off) };
        }
        ci_off += 1;
        if ci_off >= ci_end {
            break;
        }
    }

    if let Some(batch_off) = batch {
        // SAFETY: The cluster lock is held.
        unsafe { __swap_cluster_free_entries(si, ci, batch_off, ci_off - batch_off) };
    }
    // SAFETY: This releases the cluster lock acquired above.
    unsafe { bindings::rust_helper_swap_slot_cluster_unlock(ci) };

    if !need_reclaim || !reclaim_cache {
        return;
    }

    while offset < end {
        // SAFETY: The caller supplied a live device and pinned range.
        let reclaimed = unsafe { try_reclaim_unmapped(si, offset) };
        offset += 1;
        if reclaimed != 0 {
            let step = reclaimed.unsigned_abs() as c_ulong;
            offset = offset.div_ceil(step) * step;
        }
    }
}

/// Moves one cluster to the list selected by its current state.
///
/// # Safety
///
/// The cluster lock must be held and both pointers must remain live.
#[no_mangle]
unsafe extern "C" fn relocate_cluster(si: *mut Si, ci: *mut Ci) {
    record(Stage::Relocate);
    // SAFETY: The cluster lock is held.
    if unsafe { bindings::rust_helper_swap_slot_cluster_discard(ci) } {
        return;
    }

    // SAFETY: The cluster lock is held.
    let count = unsafe { cluster_count(ci) };
    // SAFETY: The cluster lock is held.
    let flags = unsafe { cluster_flags(ci) };
    // SAFETY: The cluster lock is held.
    let order = c_uint::from(unsafe { cluster_order(ci) });
    let size = cluster_size() as u16;

    if count == 0 {
        if flags != CLUSTER_FLAG_FREE {
            // SAFETY: The cluster lock is held.
            unsafe { release_empty_cluster(si, ci) };
        }
    } else if count != size {
        if flags != CLUSTER_FLAG_FRAG {
            // SAFETY: The cluster lock is held.
            unsafe { move_cluster(si, ci, MOVE_FRAG, order) };
        }
    } else if flags != CLUSTER_FLAG_FULL {
        // SAFETY: The cluster lock is held.
        unsafe { move_cluster(si, ci, MOVE_FULL, order) };
    }
}

/// Adds one used range to swap availability state.
///
/// # Safety
///
/// `si` must point to a live swap device and the range must belong to it.
#[no_mangle]
unsafe extern "C" fn swap_usage_add(si: *mut Si, nr_entries: c_uint) -> bool {
    // SAFETY: The caller supplies a live swap device.
    unsafe { swap_usage_add_impl(si, nr_entries) }
}

/// Removes one released range from swap availability state.
///
/// # Safety
///
/// `si` must point to a live swap device and the range must belong to it.
#[no_mangle]
unsafe extern "C" fn swap_usage_sub(si: *mut Si, nr_entries: c_uint) {
    // SAFETY: The caller supplies a live swap device.
    unsafe { swap_usage_sub_impl(si, nr_entries) };
}

/// Accounts allocation of a swap page range.
///
/// # Safety
///
/// `si` must point to a live swap device.
#[no_mangle]
unsafe extern "C" fn swap_range_alloc(si: *mut Si, nr_entries: c_uint) {
    record(Stage::RangeAlloc);
    // SAFETY: The caller supplies a live swap device.
    if unsafe { swap_usage_add_impl(si, nr_entries) } && vm_full() {
        // SAFETY: The caller supplies a live swap device.
        unsafe { schedule_reclaim(si) };
    }
    pages_sub(nr_entries);
}

/// Accounts release of a swap page range.
///
/// # Safety
///
/// `si` and the released range must satisfy the original lifetime contract.
#[no_mangle]
unsafe extern "C" fn swap_range_free(si: *mut Si, offset: c_ulong, nr_entries: c_uint) {
    record(Stage::RangeFree);
    // SAFETY: The caller supplies a live device and valid released range.
    unsafe { range_cleanup(si, offset, nr_entries) };
    free_barrier();
    pages_add(nr_entries);
    // SAFETY: The caller supplies a live swap device.
    unsafe { swap_usage_sub_impl(si, nr_entries) };
}

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_swap_slot_state_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_swap_slot_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_swap_slot_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SWAP_SLOT_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_swap_slot_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}
