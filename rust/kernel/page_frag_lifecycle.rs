// SPDX-License-Identifier: GPL-2.0-only

//! Native page-fragment allocation and recycling policy.
//!
//! Rust owns refill, high-order fallback, reference-bias transitions, aligned
//! allocation, cache drain, fragment release, and final frozen-page release.
//! C retains page addresses, page references, the allocator, frozen-page
//! primitives, and the original ordinary export metadata.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint, c_void},
    ptr,
};
use macros::export;

type Cache = bindings::page_frag_cache;
type Gfp = bindings::gfp_t;
type Page = bindings::page;

const TEST_FAIL_ALLOC: c_uint = 1;
const TEST_FAIL_HIGH_ORDER: c_uint = 2;

#[cfg(CONFIG_PAGE_FRAG_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes the focused test-only state.
    unsafe { bindings::rust_helper_page_frag_test_failure(stage) }
}

#[cfg(not(CONFIG_PAGE_FRAG_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Allocates a page for a cache refill.
///
/// # Safety
///
/// `gfp` and `order` must satisfy the page allocator contract.
#[inline]
unsafe fn allocate(gfp: Gfp, order: c_uint) -> *mut Page {
    if order != 0 && injected_failure(TEST_FAIL_HIGH_ORDER) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies the allocator contract.
    unsafe { bindings::rust_helper_page_frag_alloc_pages(gfp, order) }
}

/// Returns the kernel virtual address of a page.
///
/// # Safety
///
/// `page` must be a live page with a direct-map address.
#[inline]
unsafe fn page_address(page: *mut Page) -> usize {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_page_frag_page_address(page) }
}

/// Returns the pressure-page state of an allocation.
///
/// # Safety
///
/// `page` must be a live allocated page.
#[inline]
unsafe fn page_is_pfmemalloc(page: *mut Page) -> bool {
    // SAFETY: The caller supplies a live allocated page.
    unsafe { bindings::rust_helper_page_frag_page_is_pfmemalloc(page) }
}

/// Adds references to a page.
///
/// # Safety
///
/// `page` must be live and the caller must own the added references.
#[inline]
unsafe fn page_ref_add(page: *mut Page, count: c_int) {
    // SAFETY: The caller owns the page reference transition.
    unsafe { bindings::rust_helper_page_frag_page_ref_add(page, count) };
}

/// Subtracts page references and tests for zero.
///
/// # Safety
///
/// `page` must be live and the caller must own `count` references.
#[inline]
unsafe fn page_ref_sub_and_test(page: *mut Page, count: c_int) -> bool {
    // SAFETY: The caller owns the page reference transition.
    unsafe { bindings::rust_helper_page_frag_page_ref_sub_and_test(page, count) }
}

/// Sets the reference count of a page.
///
/// # Safety
///
/// `page` must be live and its current count must be zero.
#[inline]
unsafe fn set_page_count(page: *mut Page, count: c_int) {
    // SAFETY: The caller proved that the page count is zero.
    unsafe { bindings::rust_helper_page_frag_set_page_count(page, count) };
}

/// Releases a complete frozen page allocation.
///
/// # Safety
///
/// `page` must be a frozen allocation of `order` with no references.
#[inline]
unsafe fn free_frozen_pages(page: *mut Page, order: c_uint) {
    // SAFETY: The caller transferred the final reference to this allocation.
    unsafe { bindings::rust_helper_page_frag_free_frozen_pages(page, order) };
}

/// Translates a direct-map address to a page.
///
/// # Safety
///
/// `address` must belong to a live page allocation.
#[inline]
unsafe fn virt_to_page(address: usize) -> *mut Page {
    // SAFETY: The caller supplies a live page-fragment address.
    unsafe { bindings::rust_helper_page_frag_virt_to_page(address) }
}

/// Returns the head page of a fragment allocation.
///
/// # Safety
///
/// `address` must belong to a live page allocation.
#[inline]
unsafe fn virt_to_head_page(address: *mut c_void) -> *mut Page {
    // SAFETY: The caller supplies a live page-fragment address.
    unsafe { bindings::rust_helper_page_frag_virt_to_head_page(address) }
}

/// Drops one page reference and tests for zero.
///
/// # Safety
///
/// `page` must be live and the caller must own one reference.
#[inline]
unsafe fn put_page_testzero(page: *mut Page) -> bool {
    // SAFETY: The caller transfers one reference to a live page.
    unsafe { bindings::rust_helper_page_frag_put_page_testzero(page) }
}

/// Returns the order of a page allocation.
///
/// # Safety
///
/// `page` must be a live allocated page.
#[inline]
unsafe fn compound_order(page: *mut Page) -> c_uint {
    // SAFETY: The caller supplies a live allocated page.
    unsafe { bindings::rust_helper_page_frag_compound_order(page) }
}

/// Verifies that a page allocation has a reference.
///
/// # Safety
///
/// `page` must be a live allocated page.
#[inline]
unsafe fn assert_page_ref(page: *mut Page) {
    // SAFETY: The caller supplies a live allocated page.
    unsafe { bindings::rust_helper_page_frag_assert_page_ref(page) };
}

/// Returns the maximum page-fragment cache size.
#[inline]
fn max_size() -> usize {
    // SAFETY: The helper returns a build-time cache constant.
    unsafe { bindings::rust_helper_page_frag_max_size() }
}

#[inline]
fn decode_order(encoded_page: usize, order_mask: usize) -> c_uint {
    (encoded_page & order_mask) as c_uint
}

#[inline]
fn decode_virt(encoded_page: usize) -> *mut u8 {
    (encoded_page & !(bindings::PAGE_SIZE - 1)) as *mut u8
}

#[inline]
fn decode_pfmemalloc(encoded_page: usize, pfmemalloc_bit: usize) -> bool {
    encoded_page & pfmemalloc_bit != 0
}

/// Encodes an allocated page for the cache.
///
/// # Safety
///
/// `page` must be a live allocated page and the constants must come from the
/// matching page-fragment build configuration.
#[inline]
unsafe fn encode(
    page: *mut Page,
    order: c_uint,
    pfmemalloc: bool,
    order_mask: usize,
    pfmemalloc_bit: usize,
) -> usize {
    // SAFETY: The caller supplies a live allocated page.
    let address = unsafe { page_address(page) };
    address | ((order as usize) & order_mask) | (usize::from(pfmemalloc) * pfmemalloc_bit)
}

/// Refills an empty cache page and records its encoded address and flags.
///
/// # Safety
///
/// `cache` must be live and writable. The caller must own the cache state.
unsafe fn refill(cache: *mut Cache, gfp_mask: Gfp) -> *mut Page {
    if injected_failure(TEST_FAIL_ALLOC) {
        // SAFETY: The caller owns the cache and the failed allocation leaves it empty.
        unsafe { (*cache).encoded_page = 0 };
        return ptr::null_mut();
    }

    let mut page = ptr::null_mut();
    // SAFETY: The helper returns build-time page-fragment constants.
    let try_max_order = unsafe { bindings::rust_helper_page_frag_try_max_order() };
    // SAFETY: The helper returns the build-time maximum cache order.
    let max_order = unsafe { bindings::rust_helper_page_frag_max_order() };

    if try_max_order {
        // SAFETY: The helpers return the build-time GFP mask primitives.
        let direct_reclaim = unsafe { bindings::rust_helper_page_frag_direct_reclaim() };
        // SAFETY: The helpers return the build-time GFP mask primitives.
        let pressure_safe = unsafe { bindings::rust_helper_page_frag_pressure_safe_gfp() };
        let pressure_safe_gfp = (gfp_mask & !direct_reclaim) | pressure_safe;
        // SAFETY: The high-order allocation uses the pressure-safe flags.
        page = unsafe { allocate(pressure_safe_gfp, max_order) };
    }

    let order = if page.is_null() {
        // SAFETY: The fallback uses the caller flags and order zero.
        page = unsafe { allocate(gfp_mask, 0) };
        0
    } else {
        max_order
    };

    // SAFETY: The caller owns the cache and `page` is null or a live allocation.
    unsafe {
        (*cache).encoded_page = if page.is_null() {
            0
        } else {
            // SAFETY: The helpers return build-time encoding constants.
            let order_mask = bindings::rust_helper_page_frag_order_mask();
            // SAFETY: The helpers return build-time encoding constants.
            let pfmemalloc_bit = bindings::rust_helper_page_frag_pfmemalloc_bit();
            encode(
                page,
                order,
                page_is_pfmemalloc(page),
                order_mask,
                pfmemalloc_bit,
            )
        };
    }
    page
}

/// Drains and clears a fragment cache.
///
/// # Safety
///
/// `cache` must be live and writable. The caller must stop all concurrent use.
#[export]
unsafe extern "C" fn page_frag_cache_drain(cache: *mut Cache) {
    // SAFETY: The caller supplies a live cache.
    if unsafe { (*cache).encoded_page } == 0 {
        return;
    }

    // SAFETY: The encoded value names the cache's live page allocation.
    let page = unsafe { virt_to_page((*cache).encoded_page) };
    // SAFETY: The cache owns the bias described by `pagecnt_bias`.
    unsafe {
        __page_frag_cache_drain(page, (*cache).pagecnt_bias);
        (*cache).encoded_page = 0;
    }
}

/// Drops a caller-provided fragment page reference bias.
///
/// # Safety
///
/// `page` must be a live page allocation. `count` must match the references
/// owned by the caller.
#[export]
unsafe extern "C" fn __page_frag_cache_drain(page: *mut Page, count: c_uint) {
    // SAFETY: The caller supplies the original reference-bias contract.
    unsafe { assert_page_ref(page) };
    // SAFETY: The caller owns `count` references to this page.
    if unsafe { page_ref_sub_and_test(page, count as c_int) } {
        // SAFETY: The final reference releases the complete frozen allocation.
        unsafe { free_frozen_pages(page, compound_order(page)) };
    }
}

/// Allocates one aligned page fragment.
///
/// # Safety
///
/// `cache` must be live and externally synchronized. The returned allocation
/// must be released with `page_frag_free()`.
#[export]
unsafe extern "C" fn __page_frag_alloc_align(
    cache: *mut Cache,
    fragsz: c_uint,
    gfp_mask: Gfp,
    align_mask: c_uint,
) -> *mut c_void {
    let max_size = max_size();
    // SAFETY: The helper returns the build-time order mask.
    let order_mask = unsafe { bindings::rust_helper_page_frag_order_mask() };
    // SAFETY: The helper returns the build-time pressure-page bit.
    let pfmemalloc_bit = unsafe { bindings::rust_helper_page_frag_pfmemalloc_bit() };

    loop {
        // SAFETY: The caller supplies a live, externally synchronized cache.
        let mut encoded_page = unsafe { (*cache).encoded_page };

        if encoded_page == 0 {
            // SAFETY: The caller owns the cache and its allocation flags.
            let page = unsafe { refill(cache, gfp_mask) };
            if page.is_null() {
                return ptr::null_mut();
            }

            // SAFETY: The refill installed the encoded page value.
            encoded_page = unsafe { (*cache).encoded_page };
            // SAFETY: The refill returned a live allocated page.
            unsafe { page_ref_add(page, max_size as c_int) };
            // SAFETY: The caller owns the cache during this allocation.
            unsafe {
                (*cache).pagecnt_bias = (max_size + 1) as u32;
                (*cache).offset = 0;
            }
        }

        let size =
            (bindings::PAGE_SIZE as c_uint).wrapping_shl(decode_order(encoded_page, order_mask));
        // SAFETY: The caller supplies a live, externally synchronized cache.
        let mut offset = unsafe { (*cache).offset }.wrapping_add(!align_mask) & align_mask;

        if offset.wrapping_add(fragsz) > size {
            if fragsz > bindings::PAGE_SIZE as c_uint {
                return ptr::null_mut();
            }

            // SAFETY: The encoded page names the cache's live allocation.
            let page = unsafe { virt_to_page(encoded_page) };
            // SAFETY: The cache owns its remaining bias on this page.
            if !unsafe { page_ref_sub_and_test(page, (*cache).pagecnt_bias as c_int) } {
                continue;
            }

            if decode_pfmemalloc(encoded_page, pfmemalloc_bit) {
                // SAFETY: The cache owns the final reference to this pressure page.
                unsafe { free_frozen_pages(page, decode_order(encoded_page, order_mask)) };
                continue;
            }

            // SAFETY: The successful reference decrement left a zero page count.
            unsafe { set_page_count(page, (max_size + 1) as c_int) };
            // SAFETY: The caller owns the cache during this allocation.
            unsafe {
                (*cache).pagecnt_bias = (max_size + 1) as u32;
                offset = 0;
            }
        }

        // SAFETY: The caller owns the cache during this allocation.
        unsafe {
            (*cache).pagecnt_bias -= 1;
            (*cache).offset = offset.wrapping_add(fragsz);
        }

        // SAFETY: The encoded page address covers the complete allocation.
        return unsafe { decode_virt(encoded_page).add(offset as usize).cast() };
    }
}
/// Releases one page fragment.
///
/// # Safety
///
/// `address` must be a live fragment returned by this allocator.
#[export]
unsafe extern "C" fn page_frag_free(address: *mut c_void) {
    // SAFETY: The caller supplies a live fragment address.
    let page = unsafe { virt_to_head_page(address) };
    // SAFETY: The caller transfers one reference through the fragment.
    if unsafe { put_page_testzero(page) } {
        // SAFETY: The final reference releases the complete frozen allocation.
        unsafe { free_frozen_pages(page, compound_order(page)) };
    }
}
