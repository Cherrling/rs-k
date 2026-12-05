// SPDX-License-Identifier: GPL-2.0-only

//! Native reclaim, migration, and swap-release state.
//!
//! Rust directly defines `remove_mapping()`, `check_move_unevictable_folios()`,
//! and `folio_free_swap()`. Rust owns lock selection, refcount freezing,
//! dirty rollback, shadow creation, removal order, LRU rescue, and swap-cache
//! release decisions. C retains the folio and mapping layouts, refcounts,
//! locks, xarray and swap-cache primitives, LRU lists, accounting, callbacks,
//! and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_ulong, c_void};
use macros::export;

#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

type Folio = bindings::folio;
type FolioBatch = bindings::folio_batch;
type Mapping = bindings::address_space;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Remove = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE,
    RemoveLock = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_LOCK,
    RemoveFreeze = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_FREEZE,
    RemoveDirty = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_DIRTY,
    RemoveShadow = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_SHADOW,
    RemoveDelete = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_DELETE,
    RemoveUnlock = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_UNLOCK,
    RemoveInode = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_INODE,
    RemoveCallback = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_REMOVE_CALLBACK,
    Scan = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_SCAN,
    ScanIsolate = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_SCAN_ISOLATE,
    ScanLock = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_SCAN_LOCK,
    ScanRescue = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_SCAN_RESCUE,
    ScanEvent = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_SCAN_EVENT,
    #[cfg(CONFIG_SWAP)]
    Free = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE,
    #[cfg(CONFIG_SWAP)]
    FreeCheck = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_CHECK,
    #[cfg(CONFIG_SWAP)]
    FreeSwapped = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_SWAPPED,
    #[cfg(CONFIG_SWAP)]
    FreeCommit = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_FREE_COMMIT,
}

#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_RECLAIM_MIGRATION_WRITEBACK_STAGE_COUNT as usize;

#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
static FORCE_MAYBE_SWAPPED: AtomicBool = AtomicBool::new(false);

fn record(stage: Stage) {
    #[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST))]
    let _ = stage;
}

/// Removes a folio from its mapping under the internal reclaim contract.
///
/// # Safety
///
/// `mapping` and `folio` must belong to the same live mapping. The caller must
/// hold the folio lock and satisfy the single-reference contract.
unsafe fn remove_mapping_core(
    mapping: *mut Mapping,
    folio: *mut Folio,
    reclaimed: bool,
    target_memcg: *mut c_void,
) -> bool {
    record(Stage::Remove);

    // SAFETY: The caller supplies the original locked folio and owner mapping.
    unsafe { bindings::rust_helper_reclaim_assert_owner(mapping, folio) };

    // SAFETY: The caller supplies the original folio contract.
    let swapcache = unsafe { bindings::rust_helper_reclaim_is_swapcache(folio) };
    let mut cluster = core::ptr::null_mut();
    if swapcache {
        // SAFETY: The locked folio is in the swap cache.
        cluster = unsafe { bindings::rust_helper_reclaim_lock_swap_cluster(folio) };
    } else {
        // SAFETY: The caller supplies a valid page-cache mapping.
        unsafe { bindings::rust_helper_reclaim_lock_pagecache(mapping) };
    }
    record(Stage::RemoveLock);

    // SAFETY: The caller supplies a live locked folio.
    let expected = unsafe { bindings::rust_helper_reclaim_expected_refcount(folio) };
    record(Stage::RemoveFreeze);
    // SAFETY: The folio lock and selected mapping lock stabilize the refcount.
    if !unsafe { bindings::rust_helper_reclaim_ref_freeze(folio, expected) } {
        // SAFETY: The selected mapping lock remains held after the freeze fails.
        return unsafe { remove_mapping_cannot_free(mapping, folio, cluster) };
    }
    record(Stage::RemoveDirty);

    // SAFETY: The refcount is frozen and the folio remains live.
    if unsafe { bindings::rust_helper_reclaim_test_dirty(folio) } {
        // SAFETY: The refcount was frozen with the expected value.
        unsafe { bindings::rust_helper_reclaim_ref_unfreeze(folio, expected) };
        // SAFETY: The selected mapping lock remains held after the dirty check.
        return unsafe { remove_mapping_cannot_free(mapping, folio, cluster) };
    }

    let mut shadow = core::ptr::null_mut();
    // SAFETY: The folio lock stabilizes swap-cache membership.
    if unsafe { bindings::rust_helper_reclaim_is_swapcache(folio) } {
        // SAFETY: The caller supplies the original address-space contract.
        if reclaimed && !unsafe { bindings::rust_helper_reclaim_mapping_exiting(mapping) } {
            record(Stage::RemoveShadow);
            // SAFETY: The reclaim path supplies the original folio and memcg.
            shadow = unsafe {
                bindings::rust_helper_reclaim_workingset_eviction(folio, target_memcg.cast())
            };
        }

        record(Stage::RemoveDelete);
        // SAFETY: The caller supplied the locked cluster and swap-cache folio.
        unsafe { bindings::rust_helper_reclaim_del_swap_cache(cluster, folio, shadow) };
        record(Stage::RemoveUnlock);
        // SAFETY: The cluster was locked by this call.
        unsafe { bindings::rust_helper_reclaim_unlock_swap_cluster(cluster) };
        return true;
    }

    let reclaimed_file = if reclaimed {
        // SAFETY: The reclaim path supplies the original folio.
        unsafe { bindings::rust_helper_reclaim_folio_is_file_lru(folio) }
    } else {
        false
    };
    if reclaimed_file
        // SAFETY: The caller supplies the original address-space contract.
        && !unsafe { bindings::rust_helper_reclaim_mapping_exiting(mapping) }
        // SAFETY: The caller supplies the original address-space contract.
        && !unsafe { bindings::rust_helper_reclaim_dax_mapping(mapping) }
    {
        record(Stage::RemoveShadow);
        // SAFETY: The reclaim path supplies the original folio and memcg.
        shadow = unsafe {
            bindings::rust_helper_reclaim_workingset_eviction(folio, target_memcg.cast())
        };
    }

    record(Stage::RemoveDelete);
    // SAFETY: The folio is locked and its page-cache locks are held.
    unsafe { bindings::rust_helper_reclaim_filemap_remove(folio, shadow) };
    // SAFETY: The caller supplied the xarray locked by this call.
    unsafe { bindings::rust_helper_reclaim_unlock_xarray(mapping) };
    // SAFETY: The caller supplies a valid page-cache mapping.
    if unsafe { bindings::rust_helper_reclaim_mapping_shrinkable(mapping) } {
        record(Stage::RemoveInode);
        // SAFETY: The mapping host remains live while its i_lock is held.
        unsafe { bindings::rust_helper_reclaim_inode_lru_add(mapping) };
    }
    // SAFETY: The caller supplied the inode lock acquired by this call.
    unsafe { bindings::rust_helper_reclaim_unlock_inode(mapping) };

    record(Stage::RemoveCallback);
    // SAFETY: The folio was removed and the caller keeps the mapping live.
    unsafe { bindings::rust_helper_reclaim_call_free_folio(mapping, folio) };
    true
}

/// Releases the locks retained after a failed removal attempt.
///
/// # Safety
///
/// The selected mapping lock must remain held, and `folio` must remain locked
/// with its swap-cache membership unchanged.
unsafe fn remove_mapping_cannot_free(
    mapping: *mut Mapping,
    folio: *mut Folio,
    cluster: *mut c_void,
) -> bool {
    record(Stage::RemoveUnlock);

    // SAFETY: The refcount freeze failed before the folio lock was dropped.
    if unsafe { bindings::rust_helper_reclaim_is_swapcache(folio) } {
        // SAFETY: The cluster was locked by the caller.
        unsafe { bindings::rust_helper_reclaim_unlock_swap_cluster(cluster) };
    } else {
        // SAFETY: The xarray was locked by the caller.
        unsafe { bindings::rust_helper_reclaim_unlock_xarray(mapping) };
        // SAFETY: The inode lock was locked by the caller.
        unsafe { bindings::rust_helper_reclaim_unlock_inode(mapping) };
    }
    false
}

/// Attempts to remove a locked folio from its mapping.
///
/// # Safety
///
/// `mapping` and `folio` must satisfy the original `remove_mapping()` contract.
#[export]
unsafe extern "C" fn remove_mapping(mapping: *mut Mapping, folio: *mut Folio) -> c_long {
    // SAFETY: The caller supplies the original contract.
    if unsafe { remove_mapping_core(mapping, folio, false, core::ptr::null_mut()) } {
        // SAFETY: Success froze the page-cache reference with the expected count.
        unsafe { bindings::rust_helper_reclaim_ref_unfreeze(folio, 1) };
        // SAFETY: The folio remains live after the page-cache reference is dropped.
        unsafe { bindings::rust_helper_reclaim_nr_pages(folio) }
    } else {
        0
    }
}

/// Removes a reclaim candidate from its mapping for the shrinker.
///
/// # Safety
///
/// The caller must satisfy the internal `__remove_mapping()` contract.
#[export]
unsafe extern "C" fn rust_reclaim_migration_writeback_remove_mapping(
    mapping: *mut Mapping,
    folio: *mut Folio,
    reclaimed: bool,
    target_memcg: *mut c_void,
) -> c_int {
    // SAFETY: The caller supplies the internal reclaim contract.
    c_int::from(unsafe { remove_mapping_core(mapping, folio, reclaimed, target_memcg) })
}

/// Moves newly evictable folios off the unevictable LRU.
///
/// # Safety
///
/// `fbatch` must contain live LRU or isolated folios under the original
/// `check_move_unevictable_folios()` contract.
#[export]
unsafe extern "C" fn check_move_unevictable_folios(fbatch: *mut FolioBatch) {
    record(Stage::Scan);

    // SAFETY: The caller supplies the original folio-batch contract.
    let count = unsafe { bindings::rust_helper_reclaim_batch_count(fbatch) };
    let mut scanned: c_int = 0;
    let mut rescued: c_int = 0;
    let mut lruvec = core::ptr::null_mut();

    for index in 0..count {
        // SAFETY: The index is within the count read from the same batch.
        let folio = unsafe { bindings::rust_helper_reclaim_batch_folio(fbatch, index) };
        // SAFETY: The caller supplies a live folio in the batch.
        let nr_pages = unsafe { bindings::rust_helper_reclaim_int_nr_pages(folio) };
        scanned += nr_pages;

        // SAFETY: The caller permits moving this folio between LRU lists.
        if !unsafe { bindings::rust_helper_reclaim_test_clear_lru(folio) } {
            continue;
        }
        record(Stage::ScanIsolate);

        // SAFETY: The folio is isolated and remains live in the batch.
        lruvec = unsafe { bindings::rust_helper_reclaim_lruvec_relock_irq(folio, lruvec) };
        record(Stage::ScanLock);

        // SAFETY: The LRU lock is held and the folio remains isolated.
        if unsafe { bindings::rust_helper_reclaim_folio_evictable(folio) }
            // SAFETY: The LRU lock is held and the folio remains isolated.
            && unsafe { bindings::rust_helper_reclaim_test_unevictable(folio) }
        {
            record(Stage::ScanRescue);
            // SAFETY: The LRU lock is held and the folio is marked unevictable.
            unsafe { bindings::rust_helper_reclaim_lruvec_del_folio(lruvec, folio) };
            // SAFETY: The folio is isolated under the LRU lock.
            unsafe { bindings::rust_helper_reclaim_clear_unevictable(folio) };
            // SAFETY: The folio is evictable and belongs on the selected LRU.
            unsafe { bindings::rust_helper_reclaim_lruvec_add_folio(lruvec, folio) };
            rescued += nr_pages;
        }

        // SAFETY: The folio remains isolated until this flag is republished.
        unsafe { bindings::rust_helper_reclaim_set_lru(folio) };
    }

    if !lruvec.is_null() {
        record(Stage::ScanEvent);
        // SAFETY: The LRU lock was returned by relock and remains held.
        unsafe {
            bindings::rust_helper_reclaim_count_lruvec_events(
                scanned as c_ulong,
                rescued as c_ulong,
            )
        };
        // SAFETY: This call releases the LRU lock acquired above.
        unsafe { bindings::rust_helper_reclaim_lruvec_unlock_irq(lruvec) };
    } else if scanned != 0 {
        record(Stage::ScanEvent);
        // SAFETY: No LRU lock is held, so the unlocked accounting path applies.
        unsafe { bindings::rust_helper_reclaim_count_scan_event(scanned as c_ulong) };
    }
}

/// Frees the swap entries pinned by a swap-cache folio.
///
/// # Safety
///
/// `folio` must satisfy the original `folio_free_swap()` contract.
#[cfg(CONFIG_SWAP)]
#[export]
unsafe extern "C" fn folio_free_swap(folio: *mut Folio) -> bool {
    record(Stage::Free);
    record(Stage::FreeCheck);

    // SAFETY: The caller supplies the original locked-folio contract.
    unsafe { bindings::rust_helper_reclaim_assert_locked(folio) };
    // SAFETY: The caller supplies a live locked folio.
    if !unsafe { bindings::rust_helper_reclaim_is_swapcache(folio) } {
        return false;
    }
    // SAFETY: The caller supplies a live locked folio.
    if unsafe { bindings::rust_helper_reclaim_is_writeback(folio) } {
        return false;
    }
    // SAFETY: The original caller contract permits this storage-state query.
    if unsafe { bindings::rust_helper_reclaim_pm_suspended_storage() } {
        return false;
    }

    record(Stage::FreeSwapped);
    #[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
    let maybe_swapped = FORCE_MAYBE_SWAPPED.load(Ordering::Acquire);
    #[cfg(not(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST))]
    let maybe_swapped = false;

    // SAFETY: The caller supplies a locked swap-cache folio.
    if maybe_swapped || unsafe { bindings::rust_helper_reclaim_folio_maybe_swapped(folio) } {
        return false;
    }

    record(Stage::FreeCommit);
    // SAFETY: No swap entry has a remaining external reference.
    unsafe { bindings::rust_helper_reclaim_swap_cache_del_folio(folio) };
    // SAFETY: The folio remains live after its swap-cache reference is removed.
    unsafe { bindings::rust_helper_reclaim_set_dirty(folio) };
    true
}

#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_reclaim_migration_writeback_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FORCE_MAYBE_SWAPPED.store(false, Ordering::Release);
}

#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_reclaim_migration_writeback_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }

    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_RECLAIM_MIGRATION_WRITEBACK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_reclaim_migration_writeback_state_test_force_maybe_swapped(forced: bool) {
    FORCE_MAYBE_SWAPPED.store(forced, Ordering::Release);
}
