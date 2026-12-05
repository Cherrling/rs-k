// SPDX-License-Identifier: GPL-2.0-only

//! Native folio page-cache classification state.
//!
//! Rust directly defines `folio_mapping()`, `folio_flush_mapping()`,
//! `folio_inode()`, `mapping_large_folio_support()`,
//! `mapping_pmd_folio_support()`, and `mapping_max_folio_size()`. Rust owns
//! slab, swap-cache, tagged-mapping, inode, folio-order, and PMD-order
//! classification. C retains the folio and address-space layouts, page flags,
//! swap state, order storage, diagnostics, and architecture page geometry.

use crate::bindings;
use crate::ffi::{c_uint, c_ulong};
use macros::export;

#[cfg(CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Folio = bindings::folio;
type Inode = bindings::inode;
type Mapping = bindings::address_space;

const PAGE_SIZE: usize = bindings::PAGE_SIZE;
const FOLIO_MAPPING_ANON: c_ulong = bindings::FOLIO_MAPPING_ANON as c_ulong;
const FOLIO_MAPPING_FLAGS: c_ulong = bindings::FOLIO_MAPPING_FLAGS as c_ulong;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Mapping = bindings::RUST_FOLIO_PAGE_CACHE_STATE_STAGE_MAPPING,
    Flush = bindings::RUST_FOLIO_PAGE_CACHE_STATE_STAGE_FLUSH,
    Inode = bindings::RUST_FOLIO_PAGE_CACHE_STATE_STAGE_INODE,
    Large = bindings::RUST_FOLIO_PAGE_CACHE_STATE_STAGE_LARGE,
    Pmd = bindings::RUST_FOLIO_PAGE_CACHE_STATE_STAGE_PMD,
    MaxSize = bindings::RUST_FOLIO_PAGE_CACHE_STATE_STAGE_MAX_SIZE,
}

#[cfg(CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_FOLIO_PAGE_CACHE_STATE_STAGE_COUNT as usize;

#[cfg(CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

fn record(stage: Stage) {
    #[cfg(CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST))]
    let _ = stage;
}

/// Tests whether a folio is slab-backed.
///
/// # Safety
///
/// `folio` must point to a live folio.
#[inline]
unsafe fn is_slab(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio or retains the original
    // classification contract.
    unsafe { bindings::rust_helper_folio_page_cache_is_slab(folio) }
}

/// Tests whether a folio is in the swap cache.
///
/// # Safety
///
/// `folio` must point to a live folio.
#[inline]
unsafe fn is_swapcache(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio or retains the original
    // classification contract.
    unsafe { bindings::rust_helper_folio_page_cache_is_swapcache(folio) }
}

/// Reads the untagged mapping field from a folio.
///
/// # Safety
///
/// `folio` must point to a live folio.
#[inline]
unsafe fn raw_mapping(folio: *const Folio) -> *mut Mapping {
    // SAFETY: The caller supplies a live folio or retains the original
    // classification contract.
    unsafe { bindings::rust_helper_folio_page_cache_raw_mapping(folio) }
}

/// Selects the swap address space for a swap-cache folio.
///
/// # Safety
///
/// `folio` must point to a live swap-cache folio.
#[inline]
unsafe fn swap_mapping(folio: *const Folio) -> *mut Mapping {
    // SAFETY: The caller established that the folio is in the swap cache.
    unsafe { bindings::rust_helper_folio_page_cache_swap_mapping(folio) }
}

/// Reads the host inode from a mapping.
///
/// # Safety
///
/// `mapping` must point to a valid address space.
#[inline]
unsafe fn mapping_host(mapping: *const Mapping) -> *mut Inode {
    // SAFETY: The caller supplies a page-cache mapping.
    unsafe { bindings::rust_helper_folio_page_cache_mapping_host(mapping) }
}

/// Reads the maximum folio order from a mapping.
///
/// # Safety
///
/// `mapping` must point to a valid address space.
#[inline]
unsafe fn mapping_max_order(mapping: *const Mapping) -> c_uint {
    // SAFETY: The caller supplies a valid address-space mapping.
    unsafe { bindings::rust_helper_folio_page_cache_max_order(mapping) }
}

/// Reads the minimum folio order from a mapping.
///
/// # Safety
///
/// `mapping` must point to a valid address space.
#[cfg(CONFIG_TRANSPARENT_HUGEPAGE)]
#[inline]
unsafe fn mapping_min_order(mapping: *const Mapping) -> c_uint {
    // SAFETY: The caller supplies a valid address-space mapping.
    unsafe { bindings::rust_helper_folio_page_cache_min_order(mapping) }
}

#[inline]
fn mapping_is_anon(mapping: *const Mapping) -> bool {
    mapping as c_ulong & FOLIO_MAPPING_ANON != 0
}

/// Finds the address space that contains a folio.
///
/// # Safety
///
/// `folio` must satisfy the original `folio_mapping()` contract.
#[export]
unsafe extern "C" fn folio_mapping(folio: *const Folio) -> *mut Mapping {
    record(Stage::Mapping);

    // SAFETY: The caller supplies the original folio contract.
    if unsafe { is_slab(folio) } {
        return core::ptr::null_mut();
    }

    // SAFETY: The caller supplies the original folio contract.
    if unsafe { is_swapcache(folio) } {
        // SAFETY: The preceding helper established swap-cache state.
        return unsafe { swap_mapping(folio) };
    }

    // SAFETY: The caller supplies the original folio contract.
    let mapping = unsafe { raw_mapping(folio) };
    if mapping as c_ulong & FOLIO_MAPPING_FLAGS != 0 {
        return core::ptr::null_mut();
    }

    mapping
}

/// Finds the file mapping used by architecture cache flushing.
///
/// # Safety
///
/// `folio` must satisfy the original `folio_flush_mapping()` contract.
#[export]
unsafe extern "C" fn folio_flush_mapping(folio: *mut Folio) -> *mut Mapping {
    record(Stage::Flush);

    // SAFETY: The caller supplies the original folio contract.
    if unsafe { is_swapcache(folio) } {
        return core::ptr::null_mut();
    }

    // SAFETY: The caller supplies the original folio contract.
    unsafe { folio_mapping(folio) }
}

/// Finds the host inode of a page-cache folio.
///
/// # Safety
///
/// `folio` must belong to the page cache as required by the original
/// `folio_inode()` contract.
#[export]
unsafe extern "C" fn folio_inode(folio: *mut Folio) -> *mut Inode {
    record(Stage::Inode);

    // SAFETY: The caller supplies the original page-cache contract.
    let mapping = unsafe { raw_mapping(folio) };
    // SAFETY: The caller supplied a page-cache mapping.
    unsafe { mapping_host(mapping) }
}

/// Tests whether a page-cache mapping supports a large folio.
///
/// # Safety
///
/// `mapping` must satisfy the original `mapping_large_folio_support()`
/// contract.
#[export]
unsafe extern "C" fn mapping_large_folio_support(mapping: *const Mapping) -> bool {
    record(Stage::Large);

    if mapping_is_anon(mapping) {
        // SAFETY: The caller supplies the original mapping contract.
        unsafe { bindings::rust_helper_folio_page_cache_warn_large_anon(mapping) };
    }

    // SAFETY: The caller supplies a valid address-space mapping.
    unsafe { mapping_max_order(mapping) > 0 }
}

/// Tests whether a mapping supports a PMD-sized folio.
///
/// # Safety
///
/// `mapping` must satisfy the original `mapping_pmd_folio_support()` contract.
#[export]
unsafe extern "C" fn mapping_pmd_folio_support(mapping: *const Mapping) -> bool {
    record(Stage::Pmd);

    #[cfg(CONFIG_TRANSPARENT_HUGEPAGE)]
    {
        if mapping_is_anon(mapping) {
            // SAFETY: The caller supplies the original mapping contract.
            unsafe { bindings::rust_helper_folio_page_cache_warn_pmd_anon(mapping) };
        }

        // SAFETY: The helper reads architecture page geometry.
        let pmd_order = unsafe { bindings::rust_helper_folio_page_cache_pmd_order() };
        // SAFETY: The caller supplies a valid address-space mapping.
        let min_order = unsafe { mapping_min_order(mapping) };
        // SAFETY: The caller supplies a valid address-space mapping.
        let max_order = unsafe { mapping_max_order(mapping) };
        min_order <= pmd_order && max_order >= pmd_order
    }

    #[cfg(not(CONFIG_TRANSPARENT_HUGEPAGE))]
    {
        let _ = mapping;
        false
    }
}

/// Returns the maximum folio size supported by a mapping.
///
/// # Safety
///
/// `mapping` must satisfy the original `mapping_max_folio_size()` contract.
#[export]
unsafe extern "C" fn mapping_max_folio_size(mapping: *const Mapping) -> usize {
    record(Stage::MaxSize);

    // SAFETY: The caller supplies a valid address-space mapping.
    let order = unsafe { mapping_max_order(mapping) } as usize;
    PAGE_SIZE << order
}

#[cfg(CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_folio_page_cache_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_FOLIO_PAGE_CACHE_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_folio_page_cache_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }

    COUNTS[stage as usize].load(Ordering::Acquire)
}
