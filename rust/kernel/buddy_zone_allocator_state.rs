// SPDX-License-Identifier: GPL-2.0-only

//! Native buddy and zone allocator state.
//!
//! Rust directly defines `get_free_pages_noprof()`,
//! `get_zeroed_page_noprof()`, and `free_pages_exact()`. Rust owns
//! high-memory request filtering, zeroed-page policy, allocation-result
//! conversion, page-size rounding, exact-release iteration order, and
//! allocation rollback. C retains the buddy allocator, per-CPU page lists,
//! watermarks, reclaim, page layouts, and address translation.

use crate::bindings;
use crate::ffi::{c_uint, c_ulong};
use macros::export;

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Page = bindings::page;

const PAGE_SIZE: usize = bindings::PAGE_SIZE;

const _: () = assert!(PAGE_SIZE.is_power_of_two());

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    GetFreeEntry = bindings::RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_GET_FREE_ENTRY,
    GetFreeReturn = bindings::RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_GET_FREE_RETURN,
    ZeroedEntry = bindings::RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_ZEROED_ENTRY,
    ZeroedReturn = bindings::RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_ZEROED_RETURN,
    ExactEntry = bindings::RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_EXACT_ENTRY,
    ExactReturn = bindings::RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_EXACT_RETURN,
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_COUNT as usize;
#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
static LAST_GFP: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
static LAST_ORDER: AtomicU32 = AtomicU32::new(0);

fn record(stage: Stage) {
    #[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    if NEXT_FAILURE
        .compare_exchange(
            stage as u32,
            NO_FAILURE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        )
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
fn observe_allocation(gfp: bindings::gfp_t, order: c_uint) {
    LAST_GFP.store(gfp, Ordering::Relaxed);
    LAST_ORDER.store(order, Ordering::Relaxed);
}

#[cfg(not(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST))]
#[inline]
fn observe_allocation(_gfp: bindings::gfp_t, _order: c_uint) {}

/// Requests a live page tree from the existing allocator primitive.
///
/// # Safety
///
/// The GFP flags and order must satisfy the original `alloc_pages_noprof()`
/// contract.
unsafe fn allocate_pages(gfp: bindings::gfp_t, order: c_uint) -> *mut Page {
    #[cfg(CONFIG_NUMA)]
    {
        // SAFETY: The caller supplies the allocator contract.
        unsafe { bindings::alloc_pages_noprof(gfp, order) }
    }

    #[cfg(not(CONFIG_NUMA))]
    {
        // SAFETY: Non-NUMA systems map the original allocation path to node
        // zero. The caller supplies the allocator contract.
        unsafe { bindings::alloc_pages_node_noprof(0, gfp, order) }
    }
}

/// Converts an allocated page to its kernel virtual address.
///
/// # Safety
///
/// `page` must be a live allocated page whose address is representable.
unsafe fn page_address(page: *const Page) -> c_ulong {
    // SAFETY: The helper retains the original address-translation contract.
    unsafe { bindings::rust_helper_buddy_zone_allocator_page_address(page) }
}

/// Returns the C `PAGE_ALIGN()` result for a byte size.
#[inline]
fn page_align(size: usize) -> usize {
    size.wrapping_add(PAGE_SIZE - 1) & !(PAGE_SIZE - 1)
}

/// Allocates contiguous pages and returns their kernel virtual address.
///
/// # Safety
///
/// The GFP flags and order must satisfy the original allocation contract.
unsafe fn allocate_contiguous(gfp: bindings::gfp_t, order: c_uint) -> c_ulong {
    observe_allocation(gfp, order);

    // SAFETY: The caller supplies the allocator contract.
    let page = unsafe { allocate_pages(gfp, order) };
    if page.is_null() {
        return 0;
    }

    // SAFETY: The allocator returned a live page whose address must be
    // representable because `get_free_pages_noprof()` removed HIGHMEM.
    let address = unsafe { page_address(page) };

    if injected_failure(Stage::GetFreeReturn) {
        // SAFETY: The failed result still owns the complete page allocation.
        unsafe { bindings::__free_pages(page, order) };
        return 0;
    }

    address
}

/// Allocates physically contiguous pages and returns their virtual address.
///
/// High-memory requests are filtered because the return type cannot represent
/// a high-memory page.
///
/// # Safety
///
/// The selected GFP flags and order must be valid for page allocation.
#[export]
unsafe extern "C" fn get_free_pages_noprof(gfp_mask: bindings::gfp_t, order: c_uint) -> c_ulong {
    record(Stage::GetFreeEntry);
    let gfp = gfp_mask & !bindings::__GFP_HIGHMEM;
    // SAFETY: The caller supplies the allocation contract.
    let address = unsafe { allocate_contiguous(gfp, order) };
    record(Stage::GetFreeReturn);
    address
}

/// Allocates and clears one page.
///
/// # Safety
///
/// The selected GFP flags must be valid for page allocation.
#[export]
unsafe extern "C" fn get_zeroed_page_noprof(gfp_mask: bindings::gfp_t) -> c_ulong {
    record(Stage::ZeroedEntry);
    // SAFETY: Adding the zero policy preserves the allocation contract.
    let address = unsafe { get_free_pages_noprof(gfp_mask | bindings::__GFP_ZERO, 0) };
    record(Stage::ZeroedReturn);
    address
}

/// Releases every page covered by an exact-size allocation.
///
/// # Safety
///
/// `virt` must be null with a zero size, or the result of
/// `alloc_pages_exact()` with the matching allocation size.
#[export]
unsafe extern "C" fn free_pages_exact(virt: *mut core::ffi::c_void, size: usize) {
    record(Stage::ExactEntry);

    let mut address = virt as c_ulong;
    let end = address.wrapping_add(page_align(size) as c_ulong);

    while address < end {
        // SAFETY: The caller supplies a matching exact allocation. Each
        // iteration releases one page in ascending address order.
        unsafe { bindings::free_pages(address, 0) };
        address = address.wrapping_add(PAGE_SIZE as c_ulong);
    }

    record(Stage::ExactReturn);
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_zone_allocator_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    LAST_GFP.store(0, Ordering::Relaxed);
    LAST_ORDER.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_zone_allocator_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }

    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_zone_allocator_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_zone_allocator_state_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_zone_allocator_state_test_last_gfp() -> c_uint {
    LAST_GFP.load(Ordering::Acquire)
}

#[cfg(CONFIG_BUDDY_ZONE_ALLOCATOR_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_buddy_zone_allocator_state_test_last_order() -> c_uint {
    LAST_ORDER.load(Ordering::Acquire)
}
