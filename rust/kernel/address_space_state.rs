// SPDX-License-Identifier: GPL-2.0-only

//! Native address-space initialization, publication, and truncation state.
//!
//! Rust directly defines the address-space initializer, mapped-range
//! publication, page-cache truncation, final truncation, range invalidation,
//! inode-size transition, and hole-punch entries. C retains the address-space
//! and inode layouts, lock and tree primitives, reverse-map traversal,
//! page-cache entry handling, filesystem callbacks, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use macros::export;

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type AddressSpace = bindings::address_space;
type Inode = bindings::inode;
type Lofl = bindings::loff_t;
type Pgoff = c_ulong;
type Uoff = bindings::uoff_t;

const PAGE_SHIFT: u32 = bindings::PAGE_SHIFT;
const PAGE_SIZE: Lofl = bindings::PAGE_SIZE as Lofl;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    InitEntry = 0,
    InitClear = 1,
    InitXarray = 2,
    InitMmapRwsem = 3,
    InitPrivateLock = 4,
    InitImmap = 5,
    UnmapPagesEntry = 6,
    UnmapPagesRange = 7,
    UnmapPagesLock = 8,
    UnmapPagesPublish = 9,
    UnmapRangeEntry = 10,
    UnmapRangeNormalize = 11,
    UnmapRangeClamp = 12,
    UnmapRangePublish = 13,
    TruncatePagesEntry = 14,
    TruncatePagesRange = 15,
    FinalEntry = 16,
    FinalExiting = 17,
    FinalBarrier = 18,
    FinalTruncate = 19,
    InvalidateEntry = 20,
    InvalidateRange = 21,
    PagecacheEntry = 22,
    PagecacheFirstUnmap = 23,
    PagecacheTruncate = 24,
    PagecacheSecondUnmap = 25,
    SetsizeEntry = 26,
    SetsizeRead = 27,
    SetsizeWrite = 28,
    SetsizeExtend = 29,
    SetsizeTruncate = 30,
    RangeEntry = 31,
    RangeNormalize = 32,
    RangeUnmap = 33,
    RangeTruncate = 34,
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 35] = [
    Stage::InitEntry,
    Stage::InitClear,
    Stage::InitXarray,
    Stage::InitMmapRwsem,
    Stage::InitPrivateLock,
    Stage::InitImmap,
    Stage::UnmapPagesEntry,
    Stage::UnmapPagesRange,
    Stage::UnmapPagesLock,
    Stage::UnmapPagesPublish,
    Stage::UnmapRangeEntry,
    Stage::UnmapRangeNormalize,
    Stage::UnmapRangeClamp,
    Stage::UnmapRangePublish,
    Stage::TruncatePagesEntry,
    Stage::TruncatePagesRange,
    Stage::FinalEntry,
    Stage::FinalExiting,
    Stage::FinalBarrier,
    Stage::FinalTruncate,
    Stage::InvalidateEntry,
    Stage::InvalidateRange,
    Stage::PagecacheEntry,
    Stage::PagecacheFirstUnmap,
    Stage::PagecacheTruncate,
    Stage::PagecacheSecondUnmap,
    Stage::SetsizeEntry,
    Stage::SetsizeRead,
    Stage::SetsizeWrite,
    Stage::SetsizeExtend,
    Stage::SetsizeTruncate,
    Stage::RangeEntry,
    Stage::RangeNormalize,
    Stage::RangeUnmap,
    Stage::RangeTruncate,
];

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 35;
#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
fn injected_error() -> c_int {
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_int)
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
fn error(error: u32) -> c_int {
    -(error as c_int)
}

fn page_round_up(value: Lofl) -> Lofl {
    (value.wrapping_sub(1) | PAGE_SIZE.wrapping_sub(1)).wrapping_add(1)
}

fn page_round_down(value: Lofl) -> Lofl {
    value & !PAGE_SIZE.wrapping_sub(1)
}

/// Initializes the invariant fields of an address space.
///
/// # Safety
///
/// `mapping` must point to writable storage that is not live.
#[export]
unsafe extern "C" fn address_space_init_once(mapping: *mut AddressSpace) {
    record(Stage::InitEntry);
    // SAFETY: The caller supplies writable, inactive address-space storage.
    unsafe { bindings::rust_helper_address_space_clear(mapping) };
    record(Stage::InitClear);
    // SAFETY: The mapping is cleared and ready for one-time initialization.
    unsafe { bindings::rust_helper_address_space_init_xarray(mapping) };
    record(Stage::InitXarray);
    // SAFETY: The mapping has cleared lock storage.
    unsafe { bindings::rust_helper_address_space_init_mmap_rwsem(mapping) };
    record(Stage::InitMmapRwsem);
    // SAFETY: The mapping has cleared lock storage.
    unsafe { bindings::rust_helper_address_space_init_private_lock(mapping) };
    record(Stage::InitPrivateLock);
    // SAFETY: The mapping has cleared reverse-map tree storage.
    unsafe { bindings::rust_helper_address_space_init_i_mmap(mapping) };
    record(Stage::InitImmap);
}

/// Unmaps a page-index range from all processes.
///
/// # Safety
///
/// `mapping` must remain live for the call. The caller must follow the
/// original `unmap_mapping_pages()` locking contract.
#[export]
unsafe extern "C" fn unmap_mapping_pages(
    mapping: *mut AddressSpace,
    start: Pgoff,
    nr: Pgoff,
    even_cows: bool,
) {
    record(Stage::UnmapPagesEntry);
    let first = start;
    let mut last = start.wrapping_add(nr).wrapping_sub(1);
    record(Stage::UnmapPagesRange);
    if last < first {
        last = Pgoff::MAX;
    }
    record(Stage::UnmapPagesLock);
    record(Stage::UnmapPagesPublish);
    // SAFETY: The caller supplies a live mapping and the retained reverse-map
    // helper acquires the mapping lock and traverses the normalized range.
    unsafe { bindings::rust_helper_address_space_unmap_pages(mapping, first, last, !even_cows) };
}

/// Unmaps a byte range from all mappings of an address space.
///
/// # Safety
///
/// `mapping` must remain live for the call. The caller must follow the
/// original `unmap_mapping_range()` locking contract.
#[export]
unsafe extern "C" fn unmap_mapping_range(
    mapping: *mut AddressSpace,
    holebegin: Lofl,
    holelen: Lofl,
    even_cows: c_int,
) {
    record(Stage::UnmapRangeEntry);
    let hba = (holebegin as Pgoff) >> PAGE_SHIFT;
    let mut hlen = ((holelen as Pgoff).wrapping_add(PAGE_SIZE as Pgoff - 1)) >> PAGE_SHIFT;
    record(Stage::UnmapRangeNormalize);

    let hole_end =
        (i128::from(holebegin) + i128::from(holelen) + i128::from(PAGE_SIZE) - 1) >> PAGE_SHIFT;
    if hole_end < 0 || hole_end > Pgoff::MAX as i128 {
        hlen = Pgoff::MAX.wrapping_sub(hba).wrapping_add(1);
        record(Stage::UnmapRangeClamp);
    }

    record(Stage::UnmapRangePublish);
    // SAFETY: The normalized range belongs to the live mapping.
    unsafe { unmap_mapping_pages(mapping, hba, hlen, even_cows != 0) };
}

/// Truncates all page-cache entries from an offset.
///
/// # Safety
///
/// `mapping` must remain live and the caller must serialize truncation with
/// the inode and mapping invalidate locks.
#[export]
unsafe extern "C" fn truncate_inode_pages(mapping: *mut AddressSpace, lstart: Lofl) {
    record(Stage::TruncatePagesEntry);
    record(Stage::TruncatePagesRange);
    // SAFETY: The caller supplies the truncation serialization contract.
    unsafe { bindings::truncate_inode_pages_range(mapping, lstart, Uoff::MAX) };
}

/// Truncates all page-cache entries before an address space exits.
///
/// # Safety
///
/// `mapping` must remain live for the call and the caller must hold the inode
/// lock during final teardown.
#[export]
unsafe extern "C" fn truncate_inode_pages_final(mapping: *mut AddressSpace) {
    record(Stage::FinalEntry);
    // SAFETY: The caller owns final address-space teardown.
    unsafe { bindings::rust_helper_address_space_set_exiting(mapping) };
    record(Stage::FinalExiting);
    // SAFETY: The mapping is live and entering final teardown.
    if !unsafe { bindings::rust_helper_address_space_is_empty(mapping) } {
        record(Stage::FinalBarrier);
        // SAFETY: The helper cycles the initialized xarray lock.
        unsafe { bindings::rust_helper_address_space_cycle_xarray_lock(mapping) };
    }
    record(Stage::FinalTruncate);
    // SAFETY: The caller owns final teardown and all cache entries must leave.
    unsafe { truncate_inode_pages(mapping, 0) };
}

/// Invalidates all page-cache entries from an address space.
///
/// # Safety
///
/// `mapping` must remain live and the caller must follow the original
/// invalidation contract.
#[export]
unsafe extern "C" fn invalidate_inode_pages2(mapping: *mut AddressSpace) -> c_int {
    record(Stage::InvalidateEntry);
    record(Stage::InvalidateRange);
    // SAFETY: The caller supplies the range-invalidation contract.
    unsafe { bindings::invalidate_inode_pages2_range(mapping, 0, Pgoff::MAX) }
}

/// Removes page cache outside a new inode size and unmaps it twice.
///
/// # Safety
///
/// `inode` must remain live for the call. The caller must update i_size before
/// this call and serialize truncation.
#[export]
unsafe extern "C" fn truncate_pagecache(inode: *mut Inode, newsize: Lofl) {
    record(Stage::PagecacheEntry);
    // SAFETY: The caller supplies a live inode.
    let mapping = unsafe { bindings::rust_helper_address_space_inode_mapping(inode) };
    let holebegin = page_round_up(newsize);

    record(Stage::PagecacheFirstUnmap);
    // SAFETY: The mapping belongs to the live inode and the caller serializes
    // truncation.
    unsafe { unmap_mapping_range(mapping, holebegin, 0, 1) };
    record(Stage::PagecacheTruncate);
    // SAFETY: The inode mapping is live and truncation is serialized.
    unsafe { truncate_inode_pages(mapping, newsize) };
    record(Stage::PagecacheSecondUnmap);
    // SAFETY: A private page can be COWed after the first unmap, so the
    // correctness unmap must run again after page-cache truncation.
    unsafe { unmap_mapping_range(mapping, holebegin, 0, 1) };
}

/// Updates i_size and truncates page cache for the new size.
///
/// # Safety
///
/// `inode` must remain live and its size and truncation locks must be held by
/// the caller.
#[export]
unsafe extern "C" fn truncate_setsize(inode: *mut Inode, newsize: Lofl) {
    record(Stage::SetsizeEntry);
    record(Stage::SetsizeRead);
    // SAFETY: The caller supplies a live inode.
    let oldsize = unsafe { bindings::rust_helper_address_space_i_size_read(inode) };
    record(Stage::SetsizeWrite);
    // SAFETY: The caller serializes writes to this inode size.
    unsafe { bindings::rust_helper_address_space_i_size_write(inode, newsize) };
    if newsize > oldsize {
        record(Stage::SetsizeExtend);
        // SAFETY: The new size is now published and the caller holds i_rwsem.
        unsafe {
            bindings::rust_helper_address_space_pagecache_isize_extended(inode, oldsize, newsize)
        };
    }
    record(Stage::SetsizeTruncate);
    // SAFETY: The caller serializes truncation and i_size is already published.
    unsafe { truncate_pagecache(inode, newsize) };
}

/// Removes and unmaps an inode's hole-punched byte range.
///
/// # Safety
///
/// `inode` must remain live for the call. The caller must serialize
/// truncation and filesystem range updates.
#[export]
unsafe extern "C" fn truncate_pagecache_range(inode: *mut Inode, lstart: Lofl, lend: Lofl) {
    record(Stage::RangeEntry);
    // SAFETY: The caller supplies a live inode.
    let mapping = unsafe { bindings::rust_helper_address_space_inode_mapping(inode) };
    let unmap_start = page_round_up(lstart);
    let unmap_end = page_round_down(lend.wrapping_add(1)).wrapping_sub(1);
    record(Stage::RangeNormalize);

    if unmap_end as u64 > unmap_start as u64 {
        record(Stage::RangeUnmap);
        // SAFETY: The normalized range belongs to the live inode mapping.
        unsafe {
            unmap_mapping_range(
                mapping,
                unmap_start,
                unmap_end.wrapping_sub(unmap_start).wrapping_add(1),
                0,
            )
        };
    }
    record(Stage::RangeTruncate);
    // SAFETY: The caller serializes page-cache removal for this range.
    unsafe { bindings::truncate_inode_pages_range(mapping, lstart, lend as Uoff) };
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
/// Resets the native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_address_space_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
/// Returns the observation count for one state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_address_space_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_address_space_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_address_space_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_ADDRESS_SPACE_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_address_space_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return error(bindings::EINVAL);
    };
    record(stage);
    if fail_requested(stage) {
        injected_error()
    } else {
        error(bindings::EINVAL)
    }
}
