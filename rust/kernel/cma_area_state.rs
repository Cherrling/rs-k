// SPDX-License-Identifier: GPL-2.0-only

//! Native CMA area state.
//!
//! Rust directly defines CMA area creation, reserved-memory registration,
//! zone validation, activation, early reservation, range intersection,
//! frozen allocation, refcounted allocation, and frozen and refcounted
//! release. C retains memblock and physical-memory discovery, allocator
//! isolation, bitmap and lock primitives, page conversion, diagnostics,
//! tracing, sysfs accounting, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_uint, c_ulong};
use core::ptr;
use macros::export;

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Cma = bindings::cma;
type Page = bindings::page;
type PhysAddr = bindings::phys_addr_t;
type Gfp = bindings::gfp_t;

const PAGE_SHIFT: u32 = bindings::PAGE_SHIFT;
const MAX_RANGES: usize = bindings::RUST_CMA_MAX_RANGES as usize;
const NUMA_NO_NODE: c_int = bindings::NUMA_NO_NODE as c_int;

const FLAG_RESERVE_PAGES_ON_ERROR: c_uint = bindings::RUST_CMA_FLAG_RESERVE_PAGES_ON_ERROR;
const FLAG_ZONES_VALID: c_uint = bindings::RUST_CMA_FLAG_ZONES_VALID;
const FLAG_ZONES_INVALID: c_uint = bindings::RUST_CMA_FLAG_ZONES_INVALID;
const FLAG_ACTIVATED: c_uint = bindings::RUST_CMA_FLAG_ACTIVATED;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Area = bindings::RUST_CMA_STAGE_AREA,
    Bitmap = bindings::RUST_CMA_STAGE_BITMAP,
    Zones = bindings::RUST_CMA_STAGE_ZONES,
    Pageblocks = bindings::RUST_CMA_STAGE_PAGEBLOCKS,
    PhysicalAlloc = bindings::RUST_CMA_STAGE_PHYSICAL_ALLOC,
    ReleasePhysical = bindings::RUST_CMA_STAGE_RELEASE_PHYSICAL,
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_CMA_STAGE_COUNT as usize;
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static ALWAYS_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static ZONE_OVERRIDE: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
static RELEASE_DRY_RUN: AtomicBool = AtomicBool::new(false);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    if ALWAYS_FAILURE.load(Ordering::Acquire) == stage as u32 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }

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

#[cfg(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state.
unsafe fn available(cma: *const Cma) -> c_ulong {
    // SAFETY: The caller supplies live CMA state.
    unsafe { bindings::rust_helper_cma_available_count(cma) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state.
unsafe fn count(cma: *const Cma) -> c_ulong {
    // SAFETY: The caller supplies live CMA state.
    unsafe { bindings::rust_helper_cma_count(cma) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state.
unsafe fn order_per_bit(cma: *const Cma) -> c_uint {
    // SAFETY: The caller supplies live CMA state.
    unsafe { bindings::rust_helper_cma_order_per_bit(cma) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state.
unsafe fn nranges(cma: *const Cma) -> c_int {
    // SAFETY: The caller supplies live CMA state.
    unsafe { bindings::rust_helper_cma_nranges(cma) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state and `flag` must name a CMA flag.
unsafe fn flag_test(cma: *const Cma, flag: c_uint) -> bool {
    // SAFETY: The caller supplies live CMA state and a valid flag.
    unsafe { bindings::rust_helper_cma_flag_test(cma, flag) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state and `flag` must name a CMA flag.
unsafe fn flag_set(cma: *mut Cma, flag: c_uint) {
    // SAFETY: The caller supplies live CMA state and a valid flag.
    unsafe { bindings::rust_helper_cma_flag_set(cma, flag) };
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state and `index` must name a live range.
unsafe fn range_early(cma: *const Cma, index: c_int) -> c_ulong {
    // SAFETY: The caller supplies a live range index.
    unsafe { bindings::rust_helper_cma_range_early(cma, index) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state and `index` must name a live range.
unsafe fn range_count(cma: *const Cma, index: c_int) -> c_ulong {
    // SAFETY: The caller supplies a live range index.
    unsafe { bindings::rust_helper_cma_range_count(cma, index) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state and `index` must name a live range.
unsafe fn range_base(cma: *const Cma, index: c_int) -> c_ulong {
    // SAFETY: The caller supplies a live range index.
    unsafe { bindings::rust_helper_cma_range_base(cma, index) }
}

#[inline]
/// # Safety
///
/// `cma` must point to live CMA state and `index` must name a live range.
unsafe fn range_bitmap(cma: *const Cma, index: c_int) -> *mut c_ulong {
    // SAFETY: The caller supplies a live range index.
    unsafe { bindings::rust_helper_cma_range_bitmap(cma, index) }
}

fn bitmap_pages_to_bits(cma: *const Cma, pages: c_ulong) -> c_ulong {
    // SAFETY: The caller supplies live CMA state.
    let order = unsafe { order_per_bit(cma) };
    pages
        .wrapping_add((1usize << order) - 1)
        .wrapping_shr(order)
}

fn bitmap_aligned_mask(cma: *const Cma, align: c_uint) -> c_ulong {
    // SAFETY: The caller supplies live CMA state.
    let order = unsafe { order_per_bit(cma) };
    if align <= order {
        0
    } else {
        (1usize << (align - order)) - 1
    }
}

fn bitmap_aligned_offset(cma: *const Cma, cmr: c_int, align: c_uint) -> c_ulong {
    // SAFETY: The caller supplies live CMA state and range.
    let base = unsafe { range_base(cma, cmr) };
    // SAFETY: The caller supplies live CMA state.
    let order = unsafe { order_per_bit(cma) };
    (base & ((1usize << align) - 1)) >> order
}

fn clear_bitmap(cma: *mut Cma, cmr: c_int, pfn: c_ulong, pages: c_ulong) {
    // SAFETY: The caller supplies live CMA state and range.
    let base = unsafe { range_base(cma, cmr) };
    // SAFETY: The caller supplies live CMA state.
    let order = unsafe { order_per_bit(cma) };
    let bitmap_no = pfn.wrapping_sub(base).wrapping_shr(order);
    let bitmap_count = bitmap_pages_to_bits(cma, pages);
    // SAFETY: The caller supplies live state and the bitmap belongs to it.
    let bitmap = unsafe { range_bitmap(cma, cmr) };
    // SAFETY: The CMA lock serializes this bitmap update.
    let flags = unsafe { bindings::rust_helper_cma_lock_irqsave(cma) };
    // SAFETY: The bitmap is live and protected by the CMA lock.
    unsafe { bindings::rust_helper_cma_bitmap_clear(bitmap, bitmap_no, bitmap_count) };
    // SAFETY: The CMA state is live and protected by the lock.
    let available_count = unsafe { available(cma) };
    // SAFETY: The caller supplies live CMA state.
    unsafe {
        bindings::rust_helper_cma_set_available_count(cma, available_count.wrapping_add(pages))
    };
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_cma_unlock_irqrestore(cma, flags) };
}

/// Returns the base address of a single-range CMA area.
///
/// # Safety
///
/// `cma` must point to live CMA state.
#[export]
unsafe extern "C" fn cma_get_base(cma: *const Cma) -> PhysAddr {
    // SAFETY: The caller supplies live CMA state.
    if unsafe { nranges(cma) } != 1 {
        // SAFETY: The helper only emits the original warning.
        unsafe { bindings::rust_helper_cma_warn_single_range() };
    }
    // SAFETY: The caller supplies a live range.
    ((unsafe { range_base(cma, 0) }) << PAGE_SHIFT) as PhysAddr
}

/// Returns the size of a CMA area in bytes.
///
/// # Safety
///
/// `cma` must point to live CMA state.
#[export]
unsafe extern "C" fn cma_get_size(cma: *const Cma) -> c_ulong {
    // SAFETY: The caller supplies live CMA state.
    (unsafe { count(cma) }) << PAGE_SHIFT
}

/// Creates one CMA area metadata slot during early boot.
///
/// # Safety
///
/// `res_cma` must be writable and the caller must serialize early allocation.
#[cfg_attr(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST), link_section = ".init.text")]
#[export]
unsafe extern "C" fn cma_new_area(
    name: *const c_char,
    size: PhysAddr,
    order: c_uint,
    res_cma: *mut *mut Cma,
) -> c_int {
    record(Stage::Area);
    if injected_failure(Stage::Area) {
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The helper reads the early CMA slot count.
    let index = unsafe { bindings::rust_helper_cma_area_count() };
    // SAFETY: The helper reads the fixed CMA slot capacity.
    if index == unsafe { bindings::rust_helper_cma_area_slots() } {
        // SAFETY: The helper only prints the original allocation failure.
        unsafe { bindings::rust_helper_cma_no_area_slots() };
        return -(bindings::ENOSPC as c_int);
    }

    // SAFETY: The index was checked against the fixed CMA slot capacity.
    let cma = unsafe { bindings::rust_helper_cma_area_slot(index) };
    if cma.is_null() || res_cma.is_null() {
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The caller serializes early CMA slot publication.
    unsafe { bindings::rust_helper_cma_set_area_count(index + 1) };
    // SAFETY: The selected CMA slot is live.
    unsafe { bindings::rust_helper_cma_area_set_name(cma, name, index + 1) };
    let pages = (size >> PAGE_SHIFT) as c_ulong;
    // SAFETY: The selected CMA slot and result pointer are writable.
    unsafe { bindings::rust_helper_cma_area_init(cma, pages, order, res_cma) };
    // SAFETY: The early CMA accounting is serialized by the caller.
    unsafe { bindings::rust_helper_cma_total_pages_add(pages) };

    0
}

/// Releases one CMA metadata slot after failed early reservation.
///
/// # Safety
///
/// `cma` must identify the most recently created live CMA slot.
#[cfg_attr(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST), link_section = ".init.text")]
#[export]
unsafe extern "C" fn cma_drop_area(cma: *mut Cma) {
    // SAFETY: The caller supplies a live CMA slot.
    let pages = unsafe { count(cma) };
    // SAFETY: The caller serializes early CMA slot removal.
    unsafe { bindings::rust_helper_cma_total_pages_sub(pages) };
    // SAFETY: The helper reads the live slot count.
    let areas = unsafe { bindings::rust_helper_cma_area_count() };
    // SAFETY: The caller serializes early CMA slot removal.
    unsafe { bindings::rust_helper_cma_set_area_count(areas.saturating_sub(1)) };
}

/// Creates a custom CMA area from memory reserved by memblock.
///
/// # Safety
///
/// The caller must satisfy the original early-boot reservation contract.
#[link_section = ".init.text"]
#[export]
unsafe extern "C" fn cma_init_reserved_mem(
    base: PhysAddr,
    size: PhysAddr,
    order: c_uint,
    name: *const c_char,
    res_cma: *mut *mut Cma,
) -> c_int {
    if size == 0 {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The caller supplies an early memblock reservation.
    if !unsafe { bindings::rust_helper_cma_memblock_region_reserved(base, size) } {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The helper reads the pageblock geometry initialized by now.
    if unsafe { bindings::rust_helper_cma_pageblock_order() } == 0 {
        // SAFETY: The helper only emits the original early-boot diagnostic.
        unsafe { bindings::rust_helper_cma_pageblock_order_missing() };
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The helper evaluates the retained CMA alignment rule.
    if !unsafe { bindings::rust_helper_cma_min_alignment_valid(base, size) } {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The caller supplies writable result storage.
    let ret = unsafe { cma_new_area(name, size, order, res_cma) };
    if ret != 0 {
        return ret;
    }

    // SAFETY: The allocation helper published a live CMA area.
    let cma = unsafe { *res_cma };
    let pages = (size >> PAGE_SHIFT) as c_ulong;
    // SAFETY: The selected CMA area is live.
    unsafe {
        bindings::rust_helper_cma_range_set_layout(cma, 0, (base >> PAGE_SHIFT) as c_ulong, pages)
    };
    // SAFETY: The selected CMA area is live.
    unsafe { bindings::rust_helper_cma_set_nranges(cma, 1) };
    // SAFETY: The selected CMA area is live.
    unsafe { bindings::rust_helper_cma_set_nid(cma, NUMA_NO_NODE) };

    0
}

/// Validates and caches whether all CMA ranges stay within one zone.
///
/// # Safety
///
/// `cma` must point to live CMA state.
#[export]
unsafe extern "C" fn cma_validate_zones(cma: *mut Cma) -> bool {
    record(Stage::Zones);

    // SAFETY: The caller supplies live CMA state.
    let valid = unsafe { flag_test(cma, FLAG_ZONES_VALID) };
    // SAFETY: The caller supplies live CMA state.
    if valid || unsafe { flag_test(cma, FLAG_ZONES_INVALID) } {
        return valid;
    }

    // SAFETY: The caller supplies live CMA state.
    let ranges = unsafe { nranges(cma) };
    for index in 0..ranges {
        // SAFETY: The index is below the live range count.
        let base = unsafe { range_base(cma, index) };
        // SAFETY: The index is below the live range count.
        let pages = unsafe { range_count(cma, index) };

        #[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
        let intersects = match ZONE_OVERRIDE.load(Ordering::Acquire) {
            1 => false,
            2 => true,
            _ => {
                // SAFETY: The live CMA range is queried through the retained helper.
                unsafe { bindings::rust_helper_cma_range_intersects_zones(cma, base, pages) }
            }
        };
        #[cfg(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST))]
        // SAFETY: The live CMA range is queried through the retained helper.
        let intersects =
            unsafe { bindings::rust_helper_cma_range_intersects_zones(cma, base, pages) };

        if intersects {
            // SAFETY: The caller supplies live CMA state.
            unsafe { flag_set(cma, FLAG_ZONES_INVALID) };
            return false;
        }
    }

    // SAFETY: The caller supplies live CMA state.
    unsafe { flag_set(cma, FLAG_ZONES_VALID) };
    true
}

/// Releases activation resources after a failed CMA area activation.
///
/// # Safety
///
/// The caller must own the reserved ranges and serialize early CMA accounting.
#[link_section = ".init.text"]
unsafe fn cleanup_activation(
    cma: *mut Cma,
    allocrange: usize,
    early: &[c_ulong; MAX_RANGES],
    ranges: usize,
) {
    for index in 0..allocrange {
        // SAFETY: The index has an allocated bitmap.
        let bitmap = unsafe { range_bitmap(cma, index as c_int) };
        // SAFETY: The bitmap was allocated by the activation path.
        unsafe { bindings::rust_helper_cma_bitmap_free(bitmap) };
    }

    // SAFETY: The caller supplies live CMA state.
    if !unsafe { flag_test(cma, FLAG_RESERVE_PAGES_ON_ERROR) } {
        for (index, &recorded_early) in early.iter().enumerate().take(ranges) {
            let start = if index <= allocrange {
                recorded_early
            } else {
                // SAFETY: The index is below the live range count.
                unsafe { range_early(cma, index as c_int) }
            };
            // SAFETY: The index is below the live range count.
            let end = unsafe { range_base(cma, index as c_int) + range_count(cma, index as c_int) };
            let mut pfn = start;
            while pfn < end {
                // SAFETY: The activation path owns these reserved PFNs.
                unsafe { bindings::rust_helper_cma_free_reserved_pfn(pfn) };
                pfn += 1;
            }
        }
    }

    // SAFETY: The caller supplies live CMA state.
    let pages = unsafe { count(cma) };
    // SAFETY: Early CMA accounting is still serialized during activation.
    unsafe { bindings::rust_helper_cma_total_pages_sub(pages) };
    // SAFETY: The caller supplies live CMA state.
    unsafe { bindings::rust_helper_cma_clear_count(cma) };
    // SAFETY: The CMA area remains live for the diagnostic.
    unsafe { bindings::rust_helper_cma_activation_failed(cma) };
}

/// Activates one reserved CMA area.
///
/// # Safety
///
/// The caller must invoke this during the original CMA core-init sequence.
#[link_section = ".init.text"]
#[export]
unsafe extern "C" fn cma_activate_area(cma: *mut Cma) {
    // SAFETY: The caller supplies live CMA state.
    let ranges = unsafe { nranges(cma) } as usize;
    let mut early = [0; MAX_RANGES];
    let mut allocrange = 0usize;

    while allocrange < ranges {
        // SAFETY: The index is below the live range count.
        early[allocrange] = unsafe { range_early(cma, allocrange as c_int) };
        record(Stage::Bitmap);
        if injected_failure(Stage::Bitmap) {
            break;
        }
        // SAFETY: The index is below the live range count.
        let bitmap = unsafe { bindings::rust_helper_cma_bitmap_alloc(cma, allocrange as c_int) };
        if bitmap.is_null() {
            break;
        }
        allocrange += 1;
    }

    if allocrange != ranges {
        // SAFETY: The cleanup uses the recorded early reservation prefixes.
        unsafe { cleanup_activation(cma, allocrange, &early, ranges) };
        return;
    }

    // SAFETY: The caller supplies live CMA state.
    if !unsafe { cma_validate_zones(cma) } {
        // SAFETY: The cleanup uses the recorded early reservation prefixes.
        unsafe { cleanup_activation(cma, allocrange, &early, ranges) };
        return;
    }

    for index in 0..ranges {
        // SAFETY: The index is below the live range count.
        let base = unsafe { range_base(cma, index as c_int) };
        // SAFETY: The index is below the live range count.
        let pages = unsafe { range_count(cma, index as c_int) };
        if early[index] != base {
            let prefix_pages = early[index].wrapping_sub(base);
            let prefix_bits = bitmap_pages_to_bits(cma, prefix_pages);
            // SAFETY: The index has an allocated bitmap.
            let bitmap = unsafe { range_bitmap(cma, index as c_int) };
            // SAFETY: The bitmap is live.
            unsafe { bindings::rust_helper_cma_bitmap_set(bitmap, 0, prefix_bits) };
        }

        record(Stage::Pageblocks);
        if injected_failure(Stage::Pageblocks) {
            // SAFETY: The cleanup owns every reserved range page.
            unsafe { cleanup_activation(cma, allocrange, &early, ranges) };
            return;
        }
        // SAFETY: The helper checks the live range base PFN.
        if !unsafe { bindings::rust_helper_cma_pfn_valid(base) } {
            // SAFETY: The helper only emits the original warning.
            unsafe { bindings::rust_helper_cma_warn_single_range() };
        }

        // SAFETY: The helper reads the fixed pageblock size.
        let block = unsafe { bindings::rust_helper_cma_pageblock_pages() };
        let end = base.wrapping_add(pages);
        let mut pfn = early[index];
        while pfn < end {
            // SAFETY: The activation path owns this reserved pageblock.
            unsafe { bindings::rust_helper_cma_init_pageblock(pfn) };
            pfn = pfn.wrapping_add(block);
        }
    }

    // SAFETY: The CMA area is fully initialized.
    unsafe { bindings::rust_helper_cma_init_locks(cma) };
    // SAFETY: The CMA area is fully initialized.
    unsafe { bindings::rust_helper_cma_init_debugfs(cma) };
    // SAFETY: The CMA area is live and activation completed.
    unsafe { flag_set(cma, FLAG_ACTIVATED) };
}

/// Enables reservation-preserving CMA activation failure behavior.
///
/// # Safety
///
/// `cma` must point to live CMA state during early boot.
#[cfg_attr(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST), link_section = ".init.text")]
#[export]
unsafe extern "C" fn cma_reserve_pages_on_error(cma: *mut Cma) {
    // SAFETY: The caller supplies early-boot CMA state.
    unsafe { flag_set(cma, FLAG_RESERVE_PAGES_ON_ERROR) };
}

/// Reserves memory from a CMA area before activation.
///
/// # Safety
///
/// The caller must invoke this from the original single-threaded early path.
#[cfg_attr(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST), link_section = ".init.text")]
#[export]
unsafe extern "C" fn cma_reserve_early(cma: *mut Cma, size: c_ulong) -> *mut core::ffi::c_void {
    if cma.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller supplies live CMA state.
    if unsafe { count(cma) } == 0 || unsafe { flag_test(cma, FLAG_ACTIVATED) } {
        return ptr::null_mut();
    }
    // SAFETY: The helper checks the retained minimum alignment.
    if !unsafe { bindings::rust_helper_cma_min_alignment_valid(0, size as PhysAddr) } {
        return ptr::null_mut();
    }
    // SAFETY: The caller supplies live CMA state.
    let order = unsafe { order_per_bit(cma) };
    let chunks = 1usize << (PAGE_SHIFT + order);
    if size == 0 || size & (chunks - 1) != 0 {
        return ptr::null_mut();
    }

    let pages = size >> PAGE_SHIFT;
    // SAFETY: The caller supplies live CMA state.
    if pages > unsafe { available(cma) } {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies live CMA state.
    let ranges = unsafe { nranges(cma) };
    for index in 0..ranges {
        // SAFETY: The index is below the live range count.
        let base = unsafe { range_base(cma, index) };
        // SAFETY: The index is below the live range count.
        let range_pages = unsafe { range_count(cma, index) };
        // SAFETY: The index is below the live range count.
        let early = unsafe { range_early(cma, index) };
        let free_pages = range_pages.wrapping_sub(early.wrapping_sub(base));
        if pages <= free_pages {
            // SAFETY: The selected prefix is live and unreserved.
            let result = unsafe { bindings::rust_helper_cma_pfn_to_virt(early) };
            // SAFETY: The caller owns this early reservation transition.
            unsafe {
                bindings::rust_helper_cma_range_set_early(cma, index, early.wrapping_add(pages))
            };
            // SAFETY: The caller supplies live CMA state.
            let available_count = unsafe { available(cma) };
            // SAFETY: The caller owns this early reservation transition.
            unsafe {
                bindings::rust_helper_cma_set_available_count(
                    cma,
                    available_count.wrapping_sub(pages),
                )
            };
            return result;
        }
    }

    ptr::null_mut()
}

/// Tests whether a physical byte range intersects a CMA area.
///
/// # Safety
///
/// `cma` must point to live CMA state.
#[export]
unsafe extern "C" fn cma_intersects(cma: *mut Cma, start: c_ulong, end: c_ulong) -> bool {
    // SAFETY: The caller supplies live CMA state.
    let ranges = unsafe { nranges(cma) };
    for index in 0..ranges {
        // SAFETY: The index is below the live range count.
        let rstart = unsafe { range_base(cma, index) } << PAGE_SHIFT;
        // SAFETY: The index is below the live range count.
        let rend = (unsafe { range_base(cma, index) + range_count(cma, index) }) << PAGE_SHIFT;
        if end < rstart || start >= rend {
            continue;
        }
        return true;
    }
    false
}

/// Allocates a frozen page range from one live CMA memrange.
///
/// # Safety
///
/// `cma` and `index` must identify a live CMA range.
unsafe fn range_alloc(
    cma: *mut Cma,
    index: c_int,
    pages: c_ulong,
    align: c_uint,
    gfp: Gfp,
) -> (c_int, *mut Page) {
    // SAFETY: The caller supplies a live CMA range.
    let bitmap = unsafe { range_bitmap(cma, index) };
    // SAFETY: The index is below the live range count.
    let maxno = (unsafe { range_count(cma, index) }) >> unsafe { order_per_bit(cma) };
    let mask = bitmap_aligned_mask(cma, align);
    let offset = bitmap_aligned_offset(cma, index, align);
    let bitmap_count = bitmap_pages_to_bits(cma, pages);
    if bitmap_count > maxno {
        return (-(bindings::EBUSY as c_int), ptr::null_mut());
    }

    let mut start = 0;
    let mut ret = -(bindings::EBUSY as c_int);
    loop {
        // SAFETY: The CMA lock protects the shared bitmap and count.
        let flags = unsafe { bindings::rust_helper_cma_lock_irqsave(cma) };
        // SAFETY: The lock is held.
        if pages > unsafe { available(cma) } {
            // SAFETY: This releases the lock acquired above.
            unsafe { bindings::rust_helper_cma_unlock_irqrestore(cma, flags) };
            break;
        }
        // SAFETY: The bitmap and bounds belong to this locked CMA range.
        let bitmap_no = unsafe {
            bindings::rust_helper_cma_bitmap_find(bitmap, maxno, start, bitmap_count, mask, offset)
        };
        if bitmap_no >= maxno {
            // SAFETY: This releases the lock acquired above.
            unsafe { bindings::rust_helper_cma_unlock_irqrestore(cma, flags) };
            break;
        }

        // SAFETY: The caller supplies a live CMA range.
        let base = unsafe { range_base(cma, index) };
        // SAFETY: The caller supplies live CMA state.
        let left = bitmap_no << unsafe { order_per_bit(cma) };
        let pfn = base.wrapping_add(left);
        // SAFETY: The pfn identifies the candidate CMA range.
        let page = unsafe { bindings::rust_helper_cma_pfn_to_page(pfn) };
        // SAFETY: The page range belongs to the locked CMA range.
        if !unsafe { bindings::rust_helper_cma_page_range_contiguous(page, pages) } {
            // SAFETY: This releases the lock acquired above.
            unsafe { bindings::rust_helper_cma_unlock_irqrestore(cma, flags) };
            // SAFETY: The caller supplies live CMA state and range bounds.
            unsafe { bindings::rust_helper_cma_alloc_incompatible(cma, pfn, pages) };
            start = bitmap_no.wrapping_add(mask).wrapping_add(1);
            continue;
        }

        // SAFETY: The candidate bitmap was found under the CMA lock.
        unsafe { bindings::rust_helper_cma_bitmap_set(bitmap, bitmap_no, bitmap_count) };
        // SAFETY: The lock protects the availability count.
        let available_count = unsafe { available(cma) };
        // SAFETY: The lock protects the availability count.
        unsafe {
            bindings::rust_helper_cma_set_available_count(cma, available_count.wrapping_sub(pages))
        };
        // SAFETY: This releases the lock acquired above.
        unsafe { bindings::rust_helper_cma_unlock_irqrestore(cma, flags) };

        // SAFETY: The allocator mutex serializes physical CMA isolation.
        unsafe { bindings::rust_helper_cma_alloc_mutex_lock(cma) };
        record(Stage::PhysicalAlloc);
        ret = if injected_failure(Stage::PhysicalAlloc) {
            -(bindings::ENOMEM as c_int)
        } else {
            // SAFETY: The selected PFN range is reserved in the bitmap.
            unsafe {
                bindings::rust_helper_cma_alloc_contig_range(pfn, pfn.wrapping_add(pages), gfp)
            }
        };
        // SAFETY: This releases the allocator mutex acquired above.
        unsafe { bindings::rust_helper_cma_alloc_mutex_unlock(cma) };
        if ret == 0 {
            return (0, page);
        }

        clear_bitmap(cma, index, pfn, pages);
        if ret != -(bindings::EBUSY as c_int) {
            break;
        }
        // SAFETY: The caller supplies live CMA state.
        unsafe { bindings::rust_helper_cma_alloc_busy_retry(cma, pfn, page, pages, align) };
        start = bitmap_no.wrapping_add(mask).wrapping_add(1);
    }

    (ret, ptr::null_mut())
}

/// Allocates and accounts a frozen range from a live CMA area.
///
/// # Safety
///
/// `cma` must point to live CMA state.
unsafe fn alloc_frozen(cma: *mut Cma, pages: c_ulong, align: c_uint, gfp: Gfp) -> *mut Page {
    if cma.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller supplies live CMA state.
    if unsafe { count(cma) } == 0 || pages == 0 {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies live CMA state.
    unsafe { bindings::rust_helper_cma_trace_alloc_start(cma, pages, align) };

    let mut result = ptr::null_mut();
    let mut ret = -(bindings::ENOMEM as c_int);
    // SAFETY: The caller supplies live CMA state.
    let ranges = unsafe { nranges(cma) };
    for index in 0..ranges {
        // SAFETY: The index is below the live range count.
        let (range_ret, page) = unsafe { range_alloc(cma, index, pages, align, gfp) };
        ret = range_ret;
        if ret != -(bindings::EBUSY as c_int) || !page.is_null() {
            result = page;
            break;
        }
    }

    if !result.is_null() {
        // SAFETY: The allocation helper returned the requested frozen range.
        unsafe { bindings::rust_helper_cma_reset_page_tags(result, pages) };
    } else if ret != 0 {
        // SAFETY: The failure remains inside the original CMA diagnostic path.
        unsafe { bindings::rust_helper_cma_alloc_failed(cma, pages, ret, gfp) };
    }

    // SAFETY: The caller supplies live CMA state and the result is owned here.
    unsafe { bindings::rust_helper_cma_trace_alloc_finish(cma, result, pages, align, ret) };
    if result.is_null() {
        // SAFETY: The caller supplies live CMA state.
        unsafe { bindings::rust_helper_cma_account_alloc_fail(cma, pages) };
    } else {
        // SAFETY: The caller supplies live CMA state.
        unsafe { bindings::rust_helper_cma_account_alloc_success(cma, pages) };
    }
    result
}

/// Allocates a frozen range from a CMA area.
///
/// # Safety
///
/// `cma` must point to live CMA state.
#[export]
unsafe extern "C" fn cma_alloc_frozen(
    cma: *mut Cma,
    pages: c_ulong,
    align: c_uint,
    no_warn: bool,
) -> *mut Page {
    let mut gfp = bindings::GFP_KERNEL as Gfp;
    if no_warn {
        gfp |= bindings::__GFP_NOWARN;
    }
    // SAFETY: The caller supplies live CMA state.
    unsafe { alloc_frozen(cma, pages, align, gfp) }
}

/// Allocates a frozen compound range from a CMA area.
///
/// # Safety
///
/// `cma` must point to live CMA state.
#[export]
unsafe extern "C" fn cma_alloc_frozen_compound(cma: *mut Cma, order: c_uint) -> *mut Page {
    // SAFETY: The helper returns the original compound-allocation policy.
    let gfp = unsafe { bindings::rust_helper_cma_compound_gfp() };
    // SAFETY: The caller supplies live CMA state.
    unsafe { alloc_frozen(cma, 1usize << order, order, gfp) }
}

/// Allocates refcounted pages from a CMA area.
///
/// # Safety
///
/// `cma` must point to live CMA state.
#[export]
unsafe extern "C" fn cma_alloc(
    cma: *mut Cma,
    pages: c_ulong,
    align: c_uint,
    no_warn: bool,
) -> *mut Page {
    // SAFETY: The caller supplies live CMA state.
    let page = unsafe { cma_alloc_frozen(cma, pages, align, no_warn) };
    if !page.is_null() {
        // SAFETY: The allocation returned this exact live page range.
        unsafe { bindings::rust_helper_cma_set_pages_refcounted(page, pages) };
    }
    page
}

/// Finds the CMA range that contains a page range.
///
/// # Safety
///
/// `cma` must point to live CMA state and `pages` must identify live pages.
unsafe fn find_range(cma: *mut Cma, pages: *const Page, nr: c_ulong) -> (c_int, c_ulong) {
    if cma.is_null() || pages.is_null() {
        return (-1, 0);
    }
    // SAFETY: The caller supplies live CMA state.
    if nr > unsafe { count(cma) } {
        return (-1, 0);
    }

    // SAFETY: The caller supplies a live page pointer.
    let pfn = unsafe { bindings::rust_helper_cma_page_to_pfn(pages) };
    // SAFETY: The caller supplies live CMA state.
    let ranges = unsafe { nranges(cma) };
    for index in 0..ranges {
        // SAFETY: The index is below the live range count.
        let base = unsafe { range_base(cma, index) };
        // SAFETY: The index is below the live range count.
        let end = base.wrapping_add(unsafe { range_count(cma, index) });
        if pfn >= base && pfn < end {
            if pfn.wrapping_add(nr) <= end {
                return (index, pfn);
            }
            // SAFETY: The helper only emits the original range warning.
            unsafe { bindings::rust_helper_cma_warn_single_range() };
        }
    }

    (-1, pfn)
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
fn release_is_dry_run() -> bool {
    RELEASE_DRY_RUN.load(Ordering::Acquire)
}

#[cfg(not(CONFIG_CMA_AREA_STATE_KUNIT_TEST))]
#[inline]
fn release_is_dry_run() -> bool {
    false
}

/// Releases a frozen page range from a live CMA area.
///
/// # Safety
///
/// `pages` must identify a live frozen allocation from `cma`.
unsafe fn release_frozen(cma: *mut Cma, pages: *const Page, nr: c_ulong) -> bool {
    // SAFETY: The caller supplies loadable CMA state.
    let (range, pfn) = unsafe { find_range(cma, pages, nr) };
    if range < 0 {
        return false;
    }

    record(Stage::ReleasePhysical);
    if !release_is_dry_run() && !injected_failure(Stage::ReleasePhysical) {
        // SAFETY: The caller owns the frozen range being released.
        unsafe { bindings::rust_helper_cma_free_contig_range(pfn, nr) };
    }
    clear_bitmap(cma, range, pfn, nr);
    // SAFETY: The caller supplies live CMA state.
    unsafe { bindings::rust_helper_cma_account_release(cma, nr) };
    // SAFETY: The caller supplies live CMA state and the released range.
    unsafe { bindings::rust_helper_cma_trace_release(cma, pfn, pages, nr) };
    true
}

/// Releases frozen pages from a CMA area.
///
/// # Safety
///
/// `pages` must identify a live allocation from `cma`.
#[export]
unsafe extern "C" fn cma_release_frozen(cma: *mut Cma, pages: *const Page, nr: c_ulong) -> bool {
    // SAFETY: The caller owns the frozen range.
    unsafe { release_frozen(cma, pages, nr) }
}

/// Releases refcounted pages from a CMA area.
///
/// # Safety
///
/// `pages` must identify a live refcounted allocation from `cma`.
#[export]
unsafe extern "C" fn cma_release(cma: *mut Cma, pages: *const Page, nr: c_ulong) -> bool {
    // SAFETY: The caller supplies loadable CMA state.
    let (range, pfn) = unsafe { find_range(cma, pages, nr) };
    if range < 0 {
        return false;
    }

    let mut in_use = 0;
    for offset in 0..nr {
        // SAFETY: The range lookup verified all pages belong to the CMA range.
        let page = unsafe { bindings::rust_helper_cma_pfn_to_page(pfn.wrapping_add(offset)) };
        // SAFETY: The caller owns each page reference.
        if !unsafe { bindings::rust_helper_cma_put_page_testzero(page) } {
            in_use += 1;
        }
    }
    if in_use != 0 {
        // SAFETY: The helper only emits the original reference warning.
        unsafe { bindings::rust_helper_cma_warn_pages_in_use(in_use) };
    }

    // SAFETY: The page references have been dropped.
    unsafe { release_frozen(cma, pages, nr) }
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_cma_area_state_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    ALWAYS_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
    ZONE_OVERRIDE.store(0, Ordering::Relaxed);
    RELEASE_DRY_RUN.store(false, Ordering::Release);
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_cma_area_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_cma_area_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_cma_area_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_cma_area_state_test_fail_always(stage: c_uint) {
    ALWAYS_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_cma_area_state_test_set_zone_override(value: c_uint) {
    ZONE_OVERRIDE.store(value, Ordering::Release);
}

#[cfg(CONFIG_CMA_AREA_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_cma_area_state_test_set_release_dry_run(value: bool) {
    RELEASE_DRY_RUN.store(value, Ordering::Release);
}
