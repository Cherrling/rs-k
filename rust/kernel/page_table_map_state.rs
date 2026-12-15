// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for page-table mapping.
//!
//! Rust owns range validation, VMA and descriptor transitions, page and PFN
//! selection, batching, partial-failure accounting, mapping preparation,
//! rollback, reference and reverse-map ordering, and TLB and cache update
//! ordering. C retains page-table layout, allocation and locking, PTE
//! construction, architecture predicates, page and folio primitives,
//! reverse-map and counter operations, and PFN cache-mode operations.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::cmp;
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use macros::export;

const PAGE_BYTES: c_ulong = bindings::PAGE_SIZE as c_ulong;
const PAGE_SHIFT: c_ulong = bindings::PAGE_SHIFT as c_ulong;
const EIO: c_int = -(bindings::EIO as c_int);
const EACCES: c_int = -(bindings::EACCES as c_int);
const EFAULT: c_int = -(bindings::EFAULT as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const ENXIO: c_int = -(bindings::ENXIO as c_int);
const VM_FAULT_OOM: bindings::vm_fault_t = bindings::vm_fault_reason_VM_FAULT_OOM;
const VM_FAULT_SIGBUS: bindings::vm_fault_t = bindings::vm_fault_reason_VM_FAULT_SIGBUS;
const VM_FAULT_NOPAGE: bindings::vm_fault_t = bindings::vm_fault_reason_VM_FAULT_NOPAGE;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    KernelPrepare = 1,
    KernelComplete = 2,
    Page = 3,
    Pages = 4,
    Map = 5,
    MapZero = 6,
    PfnProt = 7,
    Pfn = 8,
    PageMkwrite = 9,
    Mixed = 10,
    MixedMkwrite = 11,
    RemapPrepare = 12,
    RemapComplete = 13,
    Remap = 14,
}

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Complete = 1,
}

#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 14;
#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 2;
#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
static FAIL_REMAP_AFTER: AtomicI32 = AtomicI32::new(-1);
#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: Stage) {
    #[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn inject_failure(entry: Entry) -> bool {
    #[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST))]
    let _ = entry;

    false
}

#[inline]
fn inject_remap_failure() -> bool {
    #[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
    {
        let mut remaining = FAIL_REMAP_AFTER.load(Ordering::Relaxed);

        loop {
            if remaining < 0 {
                return false;
            }

            let next = if remaining == 0 { -1 } else { remaining - 1 };
            match FAIL_REMAP_AFTER.compare_exchange(
                remaining,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    if remaining == 0 {
                        FAILURES.fetch_add(1, Ordering::Relaxed);
                        return true;
                    }
                    return false;
                }
                Err(value) => remaining = value,
            }
        }
    }

    #[cfg(not(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST))]
    false
}

#[inline]
fn enter(entry: Entry) -> bool {
    record(entry, Stage::Entry);
    inject_failure(entry)
}

#[inline]
fn leave(entry: Entry) {
    record(entry, Stage::Complete);
}

/// Reads the start of a live VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_start(vma: *const bindings::vm_area_struct) -> c_ulong {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_start(vma) }
}

/// Reads the end of a live VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_end(vma: *const bindings::vm_area_struct) -> c_ulong {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_end(vma) }
}

/// Reads the MM owning a live VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_mm(vma: *const bindings::vm_area_struct) -> *mut bindings::mm_struct {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_mm(vma) }
}

/// Reads the page count of a VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_pages(vma: *const bindings::vm_area_struct) -> c_ulong {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_pages(vma) }
}

/// Reads the start page offset of a VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_start_pgoff(vma: *const bindings::vm_area_struct) -> c_ulong {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_start_pgoff(vma) }
}

/// Reads the protection of a VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_page_prot(vma: *const bindings::vm_area_struct) -> bindings::pgprot_t {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_page_prot(vma) }
}

/// Tests the PFNMAP flag on a VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_is_pfnmap(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_is_pfnmap(vma) }
}

/// Tests the MIXEDMAP flag on a VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_is_mixedmap(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_is_mixedmap(vma) }
}

/// Tests whether a VMA is a copy-on-write mapping.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_is_cow(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_is_cow(vma) }
}

/// Tests the I/O flag on a VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_is_io(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_is_io(vma) }
}

/// Tests whether a VMA is a filesystem DAX mapping.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_is_fsdax(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_is_fsdax(vma) }
}

/// Tests whether a VMA permits writable accesses.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_has_write_or_maywrite(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a valid VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_has_write_or_maywrite(vma) }
}

/// Tests whether a VMA supplies a PFN write callback.
///
/// # Safety
///
/// `vma` and its operations must remain live during the call.
unsafe fn vma_has_pfn_mkwrite(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a live VMA and operations.
    unsafe { bindings::rust_helper_page_table_map_vma_has_pfn_mkwrite(vma) }
}

/// Marks a VMA as a mixed mapping.
///
/// # Safety
///
/// The caller owns the required mapping write lock.
unsafe fn vma_set_mixedmap(vma: *mut bindings::vm_area_struct) {
    // SAFETY: The caller supplies a protected VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_set_mixedmap(vma) }
}

/// Adds the retained remap flags to a VMA.
///
/// # Safety
///
/// The caller owns the required mapping write lock.
unsafe fn vma_set_remap_flags(vma: *mut bindings::vm_area_struct) {
    // SAFETY: The caller supplies a protected VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_set_remap_flags(vma) }
}

/// Sets the page offset of a VMA.
///
/// # Safety
///
/// The caller owns the required mapping write lock.
unsafe fn vma_set_pgoff(vma: *mut bindings::vm_area_struct, pgoff: c_ulong) {
    // SAFETY: The caller supplies a protected VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_set_pgoff(vma, pgoff) }
}

/// Checks whether a range lies inside a VMA.
///
/// # Safety
///
/// `vma` must be non-null and its bounds must remain stable.
unsafe fn range_in_vma(vma: *const bindings::vm_area_struct, start: c_ulong, end: c_ulong) -> bool {
    // SAFETY: The caller supplies a valid VMA and range.
    unsafe { bindings::rust_helper_page_table_map_range_in_vma(vma, start, end) }
}

/// Reads the PFN tracking context from a VMA.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_track_ctx(vma: *const bindings::vm_area_struct) -> *mut bindings::pfnmap_track_ctx {
    // SAFETY: The caller supplies a protected VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_track_ctx(vma) }
}

/// Installs a PFN tracking context in a VMA.
///
/// # Safety
///
/// The caller owns the mapping write lock and transfers `ctx`.
unsafe fn vma_set_track_ctx(
    vma: *mut bindings::vm_area_struct,
    ctx: *mut bindings::pfnmap_track_ctx,
) {
    // SAFETY: The caller supplies a protected VMA and transfers the context.
    unsafe { bindings::rust_helper_page_table_map_vma_set_track_ctx(vma, ctx) }
}

/// Checks whether a VMA has every retained remap flag.
///
/// # Safety
///
/// `vma` must be non-null and protected by the caller.
unsafe fn vma_has_remap_flags(vma: *const bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a protected VMA.
    unsafe { bindings::rust_helper_page_table_map_vma_has_remap_flags(vma) }
}

/// Reads the start of a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and live.
unsafe fn desc_start(desc: *const bindings::vm_area_desc) -> c_ulong {
    // SAFETY: The caller supplies a live descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_start(desc) }
}

/// Reads the end of a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and live.
unsafe fn desc_end(desc: *const bindings::vm_area_desc) -> c_ulong {
    // SAFETY: The caller supplies a live descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_end(desc) }
}

/// Reads the MM of a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and live.
unsafe fn desc_mm(desc: *const bindings::vm_area_desc) -> *mut bindings::mm_struct {
    // SAFETY: The caller supplies a live descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_mm(desc) }
}

/// Tests the PFNMAP flag on a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and live.
unsafe fn desc_is_pfnmap(desc: *const bindings::vm_area_desc) -> bool {
    // SAFETY: The caller supplies a live descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_is_pfnmap(desc) }
}

/// Tests the MIXEDMAP flag on a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and live.
unsafe fn desc_is_mixedmap(desc: *const bindings::vm_area_desc) -> bool {
    // SAFETY: The caller supplies a live descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_is_mixedmap(desc) }
}

/// Tests whether a VMA descriptor is a copy-on-write mapping.
///
/// # Safety
///
/// `desc` must be non-null and live.
unsafe fn desc_is_cow(desc: *const bindings::vm_area_desc) -> bool {
    // SAFETY: The caller supplies a live descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_is_cow(desc) }
}

/// Marks a VMA descriptor as mixed.
///
/// # Safety
///
/// `desc` must be non-null and writable by the caller.
unsafe fn desc_set_mixedmap(desc: *mut bindings::vm_area_desc) {
    // SAFETY: The caller supplies a writable descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_set_mixedmap(desc) }
}

/// Adds the retained remap flags to a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and writable by the caller.
unsafe fn desc_set_remap_flags(desc: *mut bindings::vm_area_desc) {
    // SAFETY: The caller supplies a writable descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_set_remap_flags(desc) }
}

/// Sets the page offset of a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and writable by the caller.
unsafe fn desc_set_pgoff(desc: *mut bindings::vm_area_desc, pgoff: c_ulong) {
    // SAFETY: The caller supplies a writable descriptor.
    unsafe { bindings::rust_helper_page_table_map_desc_set_pgoff(desc, pgoff) }
}

/// Checks whether a range lies inside a VMA descriptor.
///
/// # Safety
///
/// `desc` must be non-null and live.
unsafe fn range_in_desc(desc: *const bindings::vm_area_desc, start: c_ulong, end: c_ulong) -> bool {
    // SAFETY: The caller supplies a live descriptor.
    unsafe { bindings::rust_helper_page_table_map_range_in_desc(desc, start, end) }
}

/// Copies the remap action out of a descriptor union.
///
/// # Safety
///
/// `desc` must contain a live remap action.
unsafe fn remap_action(
    desc: *const bindings::vm_area_desc,
) -> bindings::rust_page_table_map_remap_action {
    let mut action = MaybeUninit::<bindings::rust_page_table_map_remap_action>::uninit();

    // SAFETY: The helper initializes every field for a remap action.
    unsafe { bindings::rust_helper_page_table_map_remap_action(desc, action.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete output.
    unsafe { action.assume_init() }
}

/// Copies the page-array action out of a descriptor union.
///
/// # Safety
///
/// `desc` must contain a live kernel-pages action.
unsafe fn kernel_pages_action(
    desc: *const bindings::vm_area_desc,
) -> bindings::rust_page_table_map_kernel_pages {
    let mut action = MaybeUninit::<bindings::rust_page_table_map_kernel_pages>::uninit();

    // SAFETY: The helper initializes every field for a page-array action.
    unsafe { bindings::rust_helper_page_table_map_kernel_pages_action(desc, action.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete output.
    unsafe { action.assume_init() }
}

/// Tests whether an MM forbids writable mappings of the zero page.
///
/// # Safety
///
/// `mm` must be non-null and live.
unsafe fn mm_forbids_zeropage(mm: *const bindings::mm_struct) -> bool {
    // SAFETY: The caller supplies a live MM.
    unsafe { bindings::rust_helper_page_table_map_mm_forbids_zeropage(mm) }
}

/// Gets the folio containing a page.
///
/// # Safety
///
/// `page` must reference a live page.
unsafe fn page_folio(page: *mut bindings::page) -> *mut bindings::folio {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_page_table_map_page_folio(page) }
}

/// Reads a folio reference count.
///
/// # Safety
///
/// `folio` must reference a live folio.
unsafe fn folio_ref_count(folio: *mut bindings::folio) -> c_int {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_page_table_map_folio_ref_count(folio) }
}

/// Tests whether a folio is the zero folio.
///
/// # Safety
///
/// `folio` must reference a live folio.
unsafe fn is_zero_folio(folio: *const bindings::folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_page_table_map_is_zero_folio(folio) }
}

/// Tests the anonymous flag on a folio.
///
/// # Safety
///
/// `folio` must reference a live folio.
unsafe fn folio_test_anon(folio: *const bindings::folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_page_table_map_folio_test_anon(folio) }
}

/// Tests whether a page has a special type.
///
/// # Safety
///
/// `page` must reference a live page.
unsafe fn page_has_type(page: *const bindings::page) -> bool {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_page_table_map_page_has_type(page) }
}

/// Flushes the data cache for a folio.
///
/// # Safety
///
/// `folio` must reference a live folio.
unsafe fn flush_dcache_folio(folio: *mut bindings::folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_page_table_map_flush_dcache_folio(folio) }
}

/// Acquires a folio reference.
///
/// # Safety
///
/// `folio` must reference a live folio.
unsafe fn folio_get(folio: *mut bindings::folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_page_table_map_folio_get(folio) }
}

/// Converts a page to its PFN.
///
/// # Safety
///
/// `page` must reference a live page.
unsafe fn page_to_pfn(page: *mut bindings::page) -> c_ulong {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_page_table_map_page_to_pfn(page) }
}

/// Converts a valid PFN to a page.
///
/// # Safety
///
/// `pfn` must identify a valid page.
unsafe fn pfn_to_page(pfn: c_ulong) -> *mut bindings::page {
    // SAFETY: The caller supplies a valid PFN.
    unsafe { bindings::rust_helper_page_table_map_pfn_to_page(pfn) }
}

/// Tests whether a PFN maps valid memory.
///
/// # Safety
///
/// No additional caller requirement beyond a valid PFN value.
unsafe fn pfn_valid(pfn: c_ulong) -> bool {
    // SAFETY: The helper accepts any numeric PFN.
    unsafe { bindings::rust_helper_page_table_map_pfn_valid(pfn) }
}

/// Tests whether a PFN is the shared zero-page PFN.
///
/// # Safety
///
/// No additional caller requirement beyond a valid PFN value.
unsafe fn is_zero_pfn(pfn: c_ulong) -> bool {
    // SAFETY: The helper accepts any numeric PFN.
    unsafe { bindings::rust_helper_page_table_map_is_zero_pfn(pfn) }
}

/// Tests whether a protection change is allowed for a PFN.
///
/// # Safety
///
/// The caller must satisfy the retained arch PFN permission contract.
unsafe fn pfn_modify_allowed(pfn: c_ulong, prot: bindings::pgprot_t) -> bool {
    // SAFETY: The caller supplies the PFN and protection.
    unsafe { bindings::rust_helper_page_table_map_pfn_modify_allowed(pfn, prot) }
}

/// Builds a PTE for a page and protection.
///
/// # Safety
///
/// `page` must reference a live page and `prot` must be valid.
unsafe fn mk_pte(page: *mut bindings::page, prot: bindings::pgprot_t) -> bindings::pte_t {
    // SAFETY: The caller supplies live page and protection inputs.
    unsafe { bindings::rust_helper_page_table_map_mk_pte(page, prot) }
}

/// Selects the MM counter for a file-backed folio.
///
/// # Safety
///
/// `folio` must reference a live folio.
unsafe fn mm_counter_file(folio: *mut bindings::folio) -> c_int {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_page_table_map_mm_counter_file(folio) }
}

/// Updates an MM counter.
///
/// # Safety
///
/// The caller must hold the counter update contract and supply a valid ID.
unsafe fn inc_mm_counter(mm: *mut bindings::mm_struct, counter: c_int) {
    // SAFETY: The caller supplies a live MM and a valid counter.
    unsafe { bindings::rust_helper_page_table_map_inc_mm_counter(mm, counter) }
}

/// Adds one file reverse mapping for a page.
///
/// # Safety
///
/// The page-table lock, folio state, and VMA protect the mapping update.
unsafe fn folio_add_file_rmap_pte(
    folio: *mut bindings::folio,
    page: *mut bindings::page,
    vma: *mut bindings::vm_area_struct,
) {
    // SAFETY: The caller supplies stable objects and the required locks.
    unsafe {
        bindings::rust_helper_page_table_map_folio_add_file_rmap_pte(folio, page, vma);
    }
}

/// Resolves the PGD slot for an address.
///
/// # Safety
///
/// `mm` must identify a live protected address space.
unsafe fn pgd_offset(mm: *mut bindings::mm_struct, addr: c_ulong) -> *mut bindings::pgd_t {
    // SAFETY: The caller supplies a live MM and protected address.
    unsafe { bindings::rust_helper_page_table_map_pgd_offset(mm, addr) }
}

/// Returns the end of a PGD slot.
///
/// # Safety
///
/// The address and end must belong to the protected walk.
unsafe fn pgd_addr_end(addr: c_ulong, end: c_ulong) -> c_ulong {
    // SAFETY: The caller supplies the protected range.
    unsafe { bindings::rust_helper_page_table_map_pgd_addr_end(addr, end) }
}

/// Allocates a P4D table when needed.
///
/// # Safety
///
/// The caller must hold the page-table allocation lock contract.
unsafe fn p4d_alloc(
    mm: *mut bindings::mm_struct,
    pgd: *mut bindings::pgd_t,
    addr: c_ulong,
) -> *mut bindings::p4d_t {
    // SAFETY: The caller supplies a protected PGD and MM.
    unsafe { bindings::rust_helper_page_table_map_p4d_alloc(mm, pgd, addr) }
}

/// Returns the end of a P4D slot.
///
/// # Safety
///
/// The address and end must belong to the protected walk.
unsafe fn p4d_addr_end(addr: c_ulong, end: c_ulong) -> c_ulong {
    // SAFETY: The caller supplies the protected range.
    unsafe { bindings::rust_helper_page_table_map_p4d_addr_end(addr, end) }
}

/// Allocates a PUD table when needed.
///
/// # Safety
///
/// The caller must hold the page-table allocation lock contract.
unsafe fn pud_alloc(
    mm: *mut bindings::mm_struct,
    p4d: *mut bindings::p4d_t,
    addr: c_ulong,
) -> *mut bindings::pud_t {
    // SAFETY: The caller supplies a protected P4D and MM.
    unsafe { bindings::rust_helper_page_table_map_pud_alloc(mm, p4d, addr) }
}

/// Returns the end of a PUD slot.
///
/// # Safety
///
/// The address and end must belong to the protected walk.
unsafe fn pud_addr_end(addr: c_ulong, end: c_ulong) -> c_ulong {
    // SAFETY: The caller supplies the protected range.
    unsafe { bindings::rust_helper_page_table_map_pud_addr_end(addr, end) }
}

/// Allocates a PMD table when needed.
///
/// # Safety
///
/// The caller must hold the page-table allocation lock contract.
unsafe fn pmd_alloc(
    mm: *mut bindings::mm_struct,
    pud: *mut bindings::pud_t,
    addr: c_ulong,
) -> *mut bindings::pmd_t {
    // SAFETY: The caller supplies a protected PUD and MM.
    unsafe { bindings::rust_helper_page_table_map_pmd_alloc(mm, pud, addr) }
}

/// Returns the end of a PMD slot.
///
/// # Safety
///
/// The address and end must belong to the protected walk.
unsafe fn pmd_addr_end(addr: c_ulong, end: c_ulong) -> c_ulong {
    // SAFETY: The caller supplies the protected range.
    unsafe { bindings::rust_helper_page_table_map_pmd_addr_end(addr, end) }
}

/// Tests whether a PMD is transparent huge.
///
/// # Safety
///
/// `pmd` must identify a live protected PMD slot.
unsafe fn pmd_trans_huge(pmd: *const bindings::pmd_t) -> bool {
    // SAFETY: The caller supplies a protected PMD.
    unsafe { bindings::rust_helper_page_table_map_pmd_trans_huge(pmd) }
}

/// Ensures that a PTE table exists.
///
/// # Safety
///
/// The caller must hold the required page-table lock and allocator contract.
unsafe fn ensure_pte(mm: *mut bindings::mm_struct, pmd: *mut bindings::pmd_t) -> bool {
    // SAFETY: The caller supplies a protected PMD and MM.
    unsafe { bindings::rust_helper_page_table_map_ensure_pte(mm, pmd) }
}

/// Allocates and locks a PTE page, returning its address.
///
/// # Safety
///
/// The caller must hold the page-table allocation lock contract.
unsafe fn pte_alloc_map_lock(
    mm: *mut bindings::mm_struct,
    pmd: *mut bindings::pmd_t,
    addr: c_ulong,
) -> bindings::rust_page_table_map_pte_map {
    // SAFETY: The caller supplies a protected PMD and MM.
    unsafe { bindings::rust_helper_page_table_map_pte_alloc_map_lock(mm, pmd, addr) }
}

/// Maps and locks an existing PTE page.
///
/// # Safety
///
/// The caller must satisfy the retained PTE mapping contract.
unsafe fn pte_offset_map_lock(
    mm: *mut bindings::mm_struct,
    pmd: *mut bindings::pmd_t,
    addr: c_ulong,
) -> bindings::rust_page_table_map_pte_map {
    // SAFETY: The caller supplies a protected PMD and MM.
    unsafe { bindings::rust_helper_page_table_map_pte_offset_map_lock(mm, pmd, addr) }
}

/// Unmaps and unlocks a PTE page.
///
/// # Safety
///
/// `map` must own a successful mapping and lock.
unsafe fn pte_unmap_unlock(map: *mut bindings::rust_page_table_map_pte_map) {
    // SAFETY: The caller transfers a successful mapping and lock.
    unsafe { bindings::rust_helper_page_table_map_pte_unmap_unlock(map) }
}

/// Returns the PTE index of an address.
///
/// # Safety
///
/// No additional caller requirement beyond a valid address value.
unsafe fn pte_index(addr: c_ulong) -> c_ulong {
    // SAFETY: The helper only evaluates the architecture shift.
    unsafe { bindings::rust_helper_page_table_map_pte_index(addr) }
}

/// Returns the number of PTEs in one page.
///
/// # Safety
///
/// No caller requirement.
unsafe fn ptrs_per_pte() -> c_ulong {
    // SAFETY: The helper returns an architecture constant.
    unsafe { bindings::rust_helper_page_table_map_ptrs_per_pte() }
}

/// Reads a protected PTE.
///
/// # Safety
///
/// `pte` must identify a live protected PTE slot.
unsafe fn ptep_get(pte: *const bindings::pte_t) -> bindings::pte_t {
    // SAFETY: The caller supplies a live protected PTE slot.
    unsafe { bindings::rust_helper_page_table_map_ptep_get(pte) }
}

/// Tests whether a PTE is empty.
///
/// # Safety
///
/// `pte` must be a valid architecture PTE value.
unsafe fn pte_none(pte: bindings::pte_t) -> bool {
    // SAFETY: The helper accepts any PTE value.
    unsafe { bindings::rust_helper_page_table_map_pte_none(pte) }
}

/// Extracts the PFN from a present PTE.
///
/// # Safety
///
/// `pte` must be a present mapping.
unsafe fn pte_pfn(pte: bindings::pte_t) -> c_ulong {
    // SAFETY: The caller supplies a present PTE.
    unsafe { bindings::rust_helper_page_table_map_pte_pfn(pte) }
}

/// Installs a PTE.
///
/// # Safety
///
/// The caller owns the PTE lock and supplied live page-table objects.
unsafe fn set_pte_at(
    mm: *mut bindings::mm_struct,
    addr: c_ulong,
    pte: *mut bindings::pte_t,
    value: bindings::pte_t,
) {
    // SAFETY: The caller supplies a locked PTE slot and live MM.
    unsafe { bindings::rust_helper_page_table_map_set_pte_at(mm, addr, pte, value) }
}

/// Updates access flags with the retained architecture contract.
///
/// # Safety
///
/// The caller owns the PTE lock and supplies live mapping objects.
unsafe fn ptep_set_access_flags(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pte: *mut bindings::pte_t,
    value: bindings::pte_t,
    dirty: c_int,
) -> c_int {
    // SAFETY: The caller supplies a locked PTE and valid VMA.
    unsafe {
        bindings::rust_helper_page_table_map_ptep_set_access_flags(vma, addr, pte, value, dirty)
    }
}

/// Updates the retained MMU cache after a PTE change.
///
/// # Safety
///
/// The caller owns the PTE lock and supplies live mapping objects.
unsafe fn update_mmu_cache(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pte: *mut bindings::pte_t,
) {
    // SAFETY: The caller supplies a locked PTE and valid VMA.
    unsafe { bindings::rust_helper_page_table_map_update_mmu_cache(vma, addr, pte) }
}

/// Marks a PTE as special.
///
/// # Safety
///
/// `pte` must be a valid architecture PTE value.
unsafe fn pte_mkspecial(pte: bindings::pte_t) -> bindings::pte_t {
    // SAFETY: The helper accepts any PTE value.
    unsafe { bindings::rust_helper_page_table_map_pte_mkspecial(pte) }
}

/// Builds a PFN PTE.
///
/// # Safety
///
/// `pfn` and `prot` must be valid for the retained architecture contract.
unsafe fn pfn_pte(pfn: c_ulong, prot: bindings::pgprot_t) -> bindings::pte_t {
    // SAFETY: The caller supplies valid PFN and protection inputs.
    unsafe { bindings::rust_helper_page_table_map_pfn_pte(pfn, prot) }
}

/// Marks a PTE young.
///
/// # Safety
///
/// `pte` must be a valid architecture PTE value.
unsafe fn pte_mkyoung(pte: bindings::pte_t) -> bindings::pte_t {
    // SAFETY: The helper accepts any PTE value.
    unsafe { bindings::rust_helper_page_table_map_pte_mkyoung(pte) }
}

/// Makes a PTE writable when the VMA allows it.
///
/// # Safety
///
/// `pte` must be valid and `vma` must remain live.
unsafe fn maybe_mkwrite(
    pte: bindings::pte_t,
    vma: *mut bindings::vm_area_struct,
) -> bindings::pte_t {
    // SAFETY: The caller supplies a valid PTE and live VMA.
    unsafe { bindings::rust_helper_page_table_map_maybe_mkwrite(pte, vma) }
}

/// Marks a PTE dirty.
///
/// # Safety
///
/// `pte` must be a valid architecture PTE value.
unsafe fn pte_mkdirty(pte: bindings::pte_t) -> bindings::pte_t {
    // SAFETY: The helper accepts any PTE value.
    unsafe { bindings::rust_helper_page_table_map_pte_mkdirty(pte) }
}

/// Enables lazy MMU mode.
///
/// # Safety
///
/// The caller must hold the required page-table context.
unsafe fn lazy_mmu_mode_enable() {
    // SAFETY: The caller owns the retained page-table context.
    unsafe { bindings::rust_helper_page_table_map_lazy_mmu_mode_enable() }
}

/// Disables lazy MMU mode.
///
/// # Safety
///
/// The caller must pair this with an earlier enable.
unsafe fn lazy_mmu_mode_disable() {
    // SAFETY: The caller established the matching nesting state.
    unsafe { bindings::rust_helper_page_table_map_lazy_mmu_mode_disable() }
}

/// Flushes the data cache for a protected VMA range.
///
/// # Safety
///
/// `vma` and its MM must remain live for the range.
unsafe fn flush_cache_range(vma: *mut bindings::vm_area_struct, start: c_ulong, end: c_ulong) {
    // SAFETY: The caller supplies a live protected VMA and range.
    unsafe { bindings::rust_helper_page_table_map_flush_cache_range(vma, start, end) }
}

/// Removes mappings from a VMA range.
///
/// # Safety
///
/// The caller must hold the mapping lock and satisfy unmap requirements.
unsafe fn zap_vma_range(vma: *mut bindings::vm_area_struct, start: c_ulong, size: c_ulong) {
    // SAFETY: The caller supplies a protected VMA range.
    unsafe { bindings::rust_helper_page_table_map_zap_vma_range(vma, start, size) }
}

/// Tests whether the architecture supports special PTEs.
///
/// # Safety
///
/// No caller requirement.
unsafe fn pte_special_supported() -> bool {
    // SAFETY: The helper returns a build-time property.
    unsafe { bindings::rust_helper_page_table_map_pte_special_supported() }
}

/// Tracks a full-VMA PFN range.
///
/// # Safety
///
/// The caller must hold the mapping write lock and valid PFN range.
unsafe fn pfnmap_track(pfn: c_ulong, size: c_ulong, prot: *mut bindings::pgprot_t) -> c_int {
    // SAFETY: The caller supplies the retained tracking inputs.
    unsafe { bindings::rust_helper_page_table_map_pfnmap_track(pfn, size, prot) }
}

/// Applies the cache mode of a PFN range.
///
/// # Safety
///
/// The caller must supply a valid PFN range and writable protection.
unsafe fn pfnmap_setup_cachemode(
    pfn: c_ulong,
    size: c_ulong,
    prot: *mut bindings::pgprot_t,
) -> c_int {
    // SAFETY: The caller supplies the retained cache-mode inputs.
    unsafe { bindings::rust_helper_page_table_map_pfnmap_setup_cachemode(pfn, size, prot) }
}

/// Applies the cache mode of one PFN.
///
/// # Safety
///
/// The caller must supply a valid PFN and writable protection.
unsafe fn pfnmap_setup_cachemode_pfn(pfn: c_ulong, prot: *mut bindings::pgprot_t) {
    // SAFETY: The caller supplies the retained cache-mode inputs.
    unsafe { bindings::rust_helper_page_table_map_pfnmap_setup_cachemode_pfn(pfn, prot) }
}

/// Removes tracking from a PFN range.
///
/// # Safety
///
/// `pfn` and `size` must match a successful track operation.
unsafe fn pfnmap_untrack(pfn: c_ulong, size: c_ulong) {
    // SAFETY: The caller supplies a previously tracked range.
    unsafe { bindings::rust_helper_page_table_map_pfnmap_untrack(pfn, size) }
}

/// Allocates an empty PFN tracking context.
///
/// # Safety
///
/// No additional caller requirement.
unsafe fn track_ctx_alloc() -> *mut bindings::pfnmap_track_ctx {
    // SAFETY: The helper allocates a new context or returns null.
    unsafe { bindings::rust_helper_page_table_map_track_ctx_alloc() }
}

/// Initializes a PFN tracking context.
///
/// # Safety
///
/// `ctx` must be a live zeroed allocation owned by the caller.
unsafe fn track_ctx_init(ctx: *mut bindings::pfnmap_track_ctx, pfn: c_ulong, size: c_ulong) {
    // SAFETY: The caller supplies a fresh owned context.
    unsafe { bindings::rust_helper_page_table_map_track_ctx_init(ctx, pfn, size) }
}

/// Releases one PFN tracking context reference.
///
/// # Safety
///
/// The caller must own a reference to `ctx`.
unsafe fn track_ctx_put(ctx: *mut bindings::pfnmap_track_ctx) {
    // SAFETY: The caller transfers an owned reference.
    unsafe { bindings::rust_helper_page_table_map_track_ctx_put(ctx) }
}

/// Rounds a size up to a page boundary.
///
/// # Safety
///
/// The caller must preserve the original overflow contract.
unsafe fn page_align(size: c_ulong) -> c_ulong {
    // SAFETY: The helper uses the retained architecture page size.
    unsafe { bindings::rust_helper_page_table_map_page_align(size) }
}

/// Attempts to acquire the retained MM map read lock.
///
/// # Safety
///
/// `mm` must be live and the caller must preserve the original diagnostic.
unsafe fn mmap_read_trylock(mm: *mut bindings::mm_struct) -> bool {
    // SAFETY: The caller supplies a live MM.
    unsafe { bindings::rust_helper_page_table_map_mmap_read_trylock(mm) }
}

/// Emits a retained one-time warning.
///
/// # Safety
///
/// The caller must supply a condition valid for WARN_ON_ONCE.
unsafe fn warn_on_once(condition: bool) {
    // SAFETY: The helper implements the retained warning primitive.
    let _ = unsafe { bindings::rust_helper_page_table_map_warn_on_once(condition) };
}

/// Emits a retained VM one-time warning.
///
/// # Safety
///
/// The caller must supply a condition valid for VM_WARN_ON_ONCE.
unsafe fn vm_warn_on_once(condition: bool) {
    // SAFETY: The helper implements the retained VM warning primitive.
    unsafe { bindings::rust_helper_page_table_map_vm_warn_on_once(condition) };
}

/// Executes a retained BUG_ON assertion.
///
/// # Safety
///
/// A true condition terminates the kernel.
unsafe fn bug_on(condition: bool) {
    // SAFETY: The helper implements the retained assertion primitive.
    unsafe { bindings::rust_helper_page_table_map_bug_on(condition) }
}

#[inline]
/// Tests whether the VMA permits mapping the shared zero page.
///
/// # Safety
///
/// The caller supplies a live, protected VMA and its operations.
unsafe fn vm_mixed_zeropage_allowed(vma: *mut bindings::vm_area_struct) -> bool {
    // SAFETY: The caller supplies a live VMA.
    // SAFETY: The caller supplies a live VMA.
    // SAFETY: The caller supplies a live, protected VMA.
    // SAFETY: The caller supplies a live VMA.
    let mm = unsafe { vma_mm(vma) };

    // SAFETY: The caller supplies a live VMA.
    unsafe { vm_warn_on_once(vma_is_pfnmap(vma)) };
    // SAFETY: The MM belongs to the live, protected VMA.
    if unsafe { mm_forbids_zeropage(mm) } {
        return false;
    }
    // SAFETY: The caller supplies a live, protected VMA.
    if unsafe { vma_is_cow(vma) } {
        return true;
    }
    // SAFETY: The caller supplies a live, protected VMA.
    if !unsafe { vma_has_write_or_maywrite(vma) } {
        return true;
    }

    // SAFETY: The caller supplies live VMA operations.
    (unsafe { vma_has_pfn_mkwrite(vma) })
        // SAFETY: The caller supplies a live, protected VMA.
        && (unsafe { vma_is_fsdax(vma) } || unsafe { vma_is_io(vma) })
}

#[inline]
/// Validates a page before inserting it into the VMA.
///
/// # Safety
///
/// The caller supplies a live VMA and page with stable mapping state.
unsafe fn validate_page_before_insert(
    vma: *mut bindings::vm_area_struct,
    page: *mut bindings::page,
) -> c_int {
    // SAFETY: The caller supplies a live page.
    let folio = unsafe { page_folio(page) };

    // SAFETY: The folio belongs to the live page.
    if unsafe { folio_ref_count(folio) } == 0 {
        return EINVAL;
    }
    // SAFETY: The folio belongs to the live page.
    if unsafe { is_zero_folio(folio) } {
        // SAFETY: The VMA and folio are live.
        if unsafe { vm_mixed_zeropage_allowed(vma) } {
            return 0;
        }
        return EINVAL;
    }
    // SAFETY: The page and its folio remain live.
    if unsafe { folio_test_anon(folio) || page_has_type(page) } {
        return EINVAL;
    }

    // SAFETY: The live folio passed the retained page validation.
    unsafe { flush_dcache_folio(folio) };
    0
}

/// Inserts one page into a locked PTE slot.
///
/// # Safety
///
/// The caller owns the PTE lock and supplied live mapping objects.
unsafe fn insert_page_into_pte_locked(
    vma: *mut bindings::vm_area_struct,
    pte: *mut bindings::pte_t,
    addr: c_ulong,
    page: *mut bindings::page,
    prot: bindings::pgprot_t,
    mkwrite: bool,
) -> c_int {
    // SAFETY: The caller supplies a live page.
    let folio = unsafe { page_folio(page) };
    // SAFETY: The caller owns the PTE lock.
    let mut pteval = unsafe { ptep_get(pte) };

    // SAFETY: The caller owns the PTE lock.
    if !unsafe { pte_none(pteval) } {
        if !mkwrite {
            return EBUSY;
        }

        // SAFETY: The PTE is present and the page is live.
        if unsafe { pte_pfn(pteval) } != unsafe { page_to_pfn(page) } {
            // SAFETY: The existing PTE is present.
            if !unsafe { is_zero_pfn(pte_pfn(pteval)) } {
                // SAFETY: This preserves the retained PFN mismatch diagnostic.
                unsafe { warn_on_once(true) };
            }
            return EFAULT;
        }

        // SAFETY: The PTE and VMA remain protected.
        pteval = unsafe { maybe_mkwrite(pteval, vma) };
        // SAFETY: The PTE value is valid.
        pteval = unsafe { pte_mkyoung(pteval) };
        // SAFETY: The caller owns the PTE lock.
        if unsafe { ptep_set_access_flags(vma, addr, pte, pteval, 1) } != 0 {
            // SAFETY: The caller owns the PTE lock.
            unsafe { update_mmu_cache(vma, addr, pte) };
        }
        return 0;
    }

    // SAFETY: The page and protection are valid.
    pteval = unsafe { mk_pte(page, prot) };
    // SAFETY: The folio belongs to the live page.
    if unsafe { is_zero_folio(folio) } {
        // SAFETY: The architecture PTE value is valid.
        pteval = unsafe { pte_mkspecial(pteval) };
    } else {
        // SAFETY: The folio is live and the caller owns the PTE lock.
        unsafe { folio_get(folio) };
        // SAFETY: The page and protection remain valid.
        pteval = unsafe { mk_pte(page, prot) };
        if mkwrite {
            // SAFETY: The PTE value is valid.
            pteval = unsafe { pte_mkyoung(pteval) };
            // SAFETY: The PTE value is valid.
            pteval = unsafe { pte_mkdirty(pteval) };
            // SAFETY: The VMA permits the selected write state.
            pteval = unsafe { maybe_mkwrite(pteval, vma) };
        }

        // SAFETY: The caller supplies a live VMA.
        let mm = unsafe { vma_mm(vma) };
        // SAFETY: The folio remains live under the PTE lock.
        let counter = unsafe { mm_counter_file(folio) };
        // SAFETY: The caller owns the MM counter update context.
        unsafe { inc_mm_counter(mm, counter) };
        // SAFETY: The page, folio, VMA, and PTE lock are live and protected.
        unsafe { folio_add_file_rmap_pte(folio, page, vma) };
    }

    // SAFETY: The caller supplies a live VMA.
    // SAFETY: The caller supplies a live VMA.
    // SAFETY: The caller supplies a live VMA.
    let mm = unsafe { vma_mm(vma) };
    // SAFETY: The caller owns the PTE lock.
    unsafe { set_pte_at(mm, addr, pte, pteval) };
    0
}

/// Looks up a locked PTE, allocating missing page-table levels.
///
/// # Safety
///
/// The caller must hold the required mapping and page-table locks.
unsafe fn get_locked_pte(
    mm: *mut bindings::mm_struct,
    addr: c_ulong,
) -> bindings::rust_page_table_map_pte_map {
    // SAFETY: The caller supplies a protected address space.
    let pgd = unsafe { pgd_offset(mm, addr) };
    // SAFETY: The caller owns the page-table allocation contract.
    let p4d = unsafe { p4d_alloc(mm, pgd, addr) };
    if p4d.is_null() {
        return bindings::rust_page_table_map_pte_map {
            pte: ptr::null_mut(),
            ptl: ptr::null_mut(),
        };
    }
    // SAFETY: The caller owns the page-table allocation contract.
    let pud = unsafe { pud_alloc(mm, p4d, addr) };
    if pud.is_null() {
        return bindings::rust_page_table_map_pte_map {
            pte: ptr::null_mut(),
            ptl: ptr::null_mut(),
        };
    }
    // SAFETY: The caller owns the page-table allocation contract.
    let pmd = unsafe { pmd_alloc(mm, pud, addr) };
    if pmd.is_null() {
        return bindings::rust_page_table_map_pte_map {
            pte: ptr::null_mut(),
            ptl: ptr::null_mut(),
        };
    }
    // SAFETY: The PMD slot is live and protected.
    unsafe { bug_on(pmd_trans_huge(pmd)) };
    // SAFETY: The caller satisfies the PTE allocation and lock contract.
    unsafe { pte_alloc_map_lock(mm, pmd, addr) }
}

/// Inserts one validated page.
///
/// # Safety
///
/// The caller must hold the mapping write lock and supply live objects.
unsafe fn insert_page(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    page: *mut bindings::page,
    prot: bindings::pgprot_t,
    mkwrite: bool,
) -> c_int {
    // SAFETY: The caller supplies live mapping objects.
    let ret = unsafe { validate_page_before_insert(vma, page) };
    if ret != 0 {
        return ret;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    let mm = unsafe { vma_mm(vma) };
    // SAFETY: The caller holds the mapping lock.
    let mut map = unsafe { get_locked_pte(mm, addr) };
    if map.pte.is_null() {
        return ENOMEM;
    }
    // SAFETY: The map owns the PTE lock.
    let ret = unsafe { insert_page_into_pte_locked(vma, map.pte, addr, page, prot, mkwrite) };
    // SAFETY: The map owns a successful PTE mapping and lock.
    unsafe { pte_unmap_unlock(&mut map) };
    ret
}

/// Inserts a contiguous array of kernel pages.
///
/// # Safety
///
/// The caller must hold the mapping write lock and supply live pages.
unsafe fn insert_pages(
    vma: *mut bindings::vm_area_struct,
    mut addr: c_ulong,
    pages: *mut *mut bindings::page,
    num: *mut c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    // SAFETY: The API requires a writable page count.
    let mut remaining = unsafe { *num };
    let mut current = 0usize;
    // SAFETY: The caller supplies a live VMA.
    let mm = unsafe { vma_mm(vma) };

    loop {
        // SAFETY: The caller holds the mapping lock.
        let pmd = unsafe { walk_to_pmd(mm, addr) };
        if pmd.is_null() {
            // SAFETY: The caller supplies a writable page count.
            unsafe { *num = remaining };
            return EFAULT;
        }

        // SAFETY: The address and PMD geometry belong to the protected walk.
        let mut in_pmd = cmp::min(
            remaining,
            unsafe { ptrs_per_pte() }.wrapping_sub(unsafe { pte_index(addr) }),
        );
        // SAFETY: The caller holds the mapping lock.
        if unsafe { ensure_pte(mm, pmd) } {
            // SAFETY: The caller supplies a writable page count.
            unsafe { *num = remaining };
            return ENOMEM;
        }

        while in_pmd != 0 {
            let batch = cmp::min(in_pmd, 8);
            // SAFETY: The caller holds the mapping lock and PTE was ensured.
            let mut map = unsafe { pte_offset_map_lock(mm, pmd, addr) };
            if map.pte.is_null() {
                // SAFETY: The caller supplies a writable page count.
                unsafe { *num = remaining };
                return EFAULT;
            }

            let mut index = 0usize;
            while index < batch {
                // SAFETY: The caller supplies `remaining` live pages.
                let page = unsafe { *pages.add(current) };
                // SAFETY: The caller supplies live mapping objects.
                let ret = unsafe { validate_page_before_insert(vma, page) };
                let ret = if ret != 0 {
                    ret
                } else {
                    // SAFETY: The map owns the PTE lock.
                    unsafe {
                        insert_page_into_pte_locked(
                            vma,
                            map.pte.add(index),
                            addr,
                            page,
                            prot,
                            false,
                        )
                    }
                };
                if ret != 0 {
                    // SAFETY: The map owns a successful PTE mapping and lock.
                    unsafe { pte_unmap_unlock(&mut map) };
                    // SAFETY: Earlier pages in this batch were mapped.
                    unsafe { *num = remaining.wrapping_sub(index as c_ulong) };
                    return ret;
                }

                addr = addr.wrapping_add(PAGE_BYTES);
                current += 1;
                index += 1;
            }

            // SAFETY: The map owns a successful PTE mapping and lock.
            unsafe { pte_unmap_unlock(&mut map) };
            in_pmd -= batch;
            remaining = remaining.wrapping_sub(batch as c_ulong);
        }

        if remaining == 0 {
            // SAFETY: The caller supplies a writable page count.
            unsafe { *num = 0 };
            return 0;
        }
    }
}

/// Inserts one PFN into a locked PTE.
///
/// # Safety
///
/// The caller must satisfy the PFN mapping and locking contract.
unsafe fn insert_pfn(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    prot: bindings::pgprot_t,
    mkwrite: bool,
) -> bindings::vm_fault_t {
    // SAFETY: The caller supplies a live VMA.
    let mm = unsafe { vma_mm(vma) };
    // SAFETY: The caller supplies the protected mapping state.
    let mut map = unsafe { get_locked_pte(mm, addr) };
    if map.pte.is_null() {
        return VM_FAULT_OOM;
    }

    // SAFETY: The map owns the PTE lock.
    let mut entry = unsafe { ptep_get(map.pte) };
    // SAFETY: The caller owns the PTE lock.
    if !unsafe { pte_none(entry) } {
        if mkwrite {
            // SAFETY: The PTE is present.
            if unsafe { pte_pfn(entry) } != pfn {
                // SAFETY: The existing PTE is present.
                if !unsafe { is_zero_pfn(pte_pfn(entry)) } {
                    // SAFETY: This preserves the retained PFN mismatch diagnostic.
                    unsafe { warn_on_once(true) };
                }
                // SAFETY: The map owns a successful PTE mapping and lock.
                unsafe { pte_unmap_unlock(&mut map) };
                return VM_FAULT_NOPAGE;
            }

            // SAFETY: The PTE value is valid.
            entry = unsafe { pte_mkyoung(entry) };
            // SAFETY: The PTE value is valid.
            entry = unsafe { pte_mkdirty(entry) };
            // SAFETY: The VMA permits the selected write state.
            entry = unsafe { maybe_mkwrite(entry, vma) };
            // SAFETY: The map owns the PTE lock.
            if unsafe { ptep_set_access_flags(vma, addr, map.pte, entry, 1) } != 0 {
                // SAFETY: The map owns the PTE lock.
                unsafe { update_mmu_cache(vma, addr, map.pte) };
            }
        }

        // SAFETY: The map owns a successful PTE mapping and lock.
        unsafe { pte_unmap_unlock(&mut map) };
        return VM_FAULT_NOPAGE;
    }

    // SAFETY: The PFN and protection are valid.
    entry = unsafe { pfn_pte(pfn, prot) };
    // SAFETY: The PFN PTE is valid.
    entry = unsafe { pte_mkspecial(entry) };
    if mkwrite {
        // SAFETY: The PTE value is valid.
        entry = unsafe { pte_mkyoung(entry) };
        // SAFETY: The PTE value is valid.
        entry = unsafe { pte_mkdirty(entry) };
        // SAFETY: The VMA permits the selected write state.
        entry = unsafe { maybe_mkwrite(entry, vma) };
    }

    // SAFETY: The caller supplies a live VMA.
    let mm = unsafe { vma_mm(vma) };
    // SAFETY: The map owns the PTE lock.
    unsafe { set_pte_at(mm, addr, map.pte, entry) };
    // SAFETY: The map owns the PTE lock.
    unsafe { update_mmu_cache(vma, addr, map.pte) };
    // SAFETY: The map owns a successful PTE mapping and lock.
    unsafe { pte_unmap_unlock(&mut map) };
    VM_FAULT_NOPAGE
}

#[inline]
fn fault_from_error(error: c_int) -> bindings::vm_fault_t {
    if error == ENOMEM {
        VM_FAULT_OOM
    } else if error < 0 && error != EBUSY {
        VM_FAULT_SIGBUS
    } else {
        VM_FAULT_NOPAGE
    }
}

/// Inserts one PFN after checking the PFNMAP and protection invariants.
///
/// # Safety
///
/// The caller supplies the contract of `vmf_insert_pfn_prot()`.
unsafe fn insert_pfn_prot_impl(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    mut prot: bindings::pgprot_t,
) -> bindings::vm_fault_t {
    // SAFETY: The caller supplies a live, protected VMA.
    let pfnmap = unsafe { vma_is_pfnmap(vma) };
    // SAFETY: The caller supplies a live, protected VMA.
    let mixedmap = unsafe { vma_is_mixedmap(vma) };

    // SAFETY: These preserve the original PFNMAP invariants.
    unsafe { bug_on(!(pfnmap || mixedmap)) };
    // SAFETY: These preserve the original exclusive-flag invariant.
    unsafe { bug_on(pfnmap && mixedmap) };
    // SAFETY: This preserves the original copy-on-write invariant.
    unsafe { bug_on(pfnmap && vma_is_cow(vma)) };
    // SAFETY: This preserves the original MIXEDMAP PFN invariant.
    unsafe { bug_on(mixedmap && pfn_valid(pfn)) };

    // SAFETY: The caller supplies a protected VMA.
    if addr < unsafe { vma_start(vma) } || addr >= unsafe { vma_end(vma) } {
        return VM_FAULT_SIGBUS;
    }
    // SAFETY: The caller supplies the existing protection contract.
    if !unsafe { pfn_modify_allowed(pfn, prot) } {
        return VM_FAULT_SIGBUS;
    }
    // SAFETY: The PFN and protection are valid.
    unsafe { pfnmap_setup_cachemode_pfn(pfn, &mut prot) };
    // SAFETY: The caller supplies a protected VMA and valid PFN.
    unsafe { insert_pfn(vma, addr, pfn, prot, false) }
}

/// Walks to a PMD, allocating upper page-table levels.
///
/// # Safety
///
/// The caller must hold the mapping and page-table locks.
unsafe fn walk_to_pmd(mm: *mut bindings::mm_struct, addr: c_ulong) -> *mut bindings::pmd_t {
    // SAFETY: The caller supplies a protected address space.
    let pgd = unsafe { pgd_offset(mm, addr) };
    // SAFETY: The caller owns the allocation contract.
    let p4d = unsafe { p4d_alloc(mm, pgd, addr) };
    if p4d.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller owns the allocation contract.
    let pud = unsafe { pud_alloc(mm, p4d, addr) };
    if pud.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: The caller owns the allocation contract.
    let pmd = unsafe { pmd_alloc(mm, pud, addr) };
    if pmd.is_null() {
        return ptr::null_mut();
    }

    // SAFETY: The PMD is live and protected.
    unsafe { bug_on(pmd_trans_huge(pmd)) };
    pmd
}

/// Tests whether a PFN can be used by a mixed mapping.
///
/// # Safety
///
/// The caller supplies a live VMA.
unsafe fn vm_mixed_ok(vma: *mut bindings::vm_area_struct, pfn: c_ulong, mkwrite: bool) -> bool {
    // SAFETY: The helper accepts any numeric PFN.
    if unsafe { is_zero_pfn(pfn) }
        // SAFETY: The caller supplies a live, protected VMA.
        && (mkwrite || !unsafe { vm_mixed_zeropage_allowed(vma) })
    {
        return false;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    (unsafe { vma_is_mixedmap(vma) }) || unsafe { is_zero_pfn(pfn) }
}

/// Implements the common mixed-mapping action.
///
/// # Safety
///
/// The caller supplies a protected VMA and valid PFN.
unsafe fn insert_mixed(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    mkwrite: bool,
) -> bindings::vm_fault_t {
    // SAFETY: The caller supplies a live, protected VMA and valid PFN.
    if !unsafe { vm_mixed_ok(vma, pfn, mkwrite) } {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The caller supplies a protected VMA.
    if addr < unsafe { vma_start(vma) } || addr >= unsafe { vma_end(vma) } {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    let mut prot = unsafe { vma_page_prot(vma) };
    // SAFETY: The PFN and protection are valid.
    unsafe { pfnmap_setup_cachemode_pfn(pfn, &mut prot) };
    // SAFETY: The PFN and protection are valid.
    if !unsafe { pfn_modify_allowed(pfn, prot) } {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The retained architecture hook reports whether page refs are needed.
    if !unsafe { pte_special_supported() } && unsafe { pfn_valid(pfn) } {
        // SAFETY: The PFN is valid.
        let page = unsafe { pfn_to_page(pfn) };
        // SAFETY: The caller supplies a protected VMA and live page.
        let err = unsafe { insert_page(vma, addr, page, prot, mkwrite) };
        fault_from_error(err)
    } else {
        // SAFETY: The caller supplies a protected VMA and valid PFN.
        unsafe { insert_pfn(vma, addr, pfn, prot, mkwrite) }
    }
}

/// Implements common inserting of a page array into a VMA.
///
/// # Safety
///
/// The caller must hold the mapping write lock and supply live objects.
unsafe fn vm_insert_pages_impl(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pages: *mut *mut bindings::page,
    num: *mut c_ulong,
) -> c_int {
    // SAFETY: The caller supplies a writable page count.
    let nr_pages = unsafe { *num };
    let end = addr.wrapping_add(PAGE_BYTES.wrapping_mul(nr_pages));

    // SAFETY: The caller supplies a protected VMA.
    if !unsafe { range_in_vma(vma, addr, end) } {
        return EFAULT;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    if !unsafe { vma_is_mixedmap(vma) } {
        // SAFETY: The caller supplies a live, protected VMA.
        let mm = unsafe { vma_mm(vma) };
        // SAFETY: This preserves the retained lock diagnostic.
        let locked = unsafe { mmap_read_trylock(mm) };
        // SAFETY: This preserves the retained VM warning.
        unsafe { vm_warn_on_once(locked) };
        // SAFETY: This preserves the retained VM warning.
        unsafe { vm_warn_on_once(vma_is_pfnmap(vma)) };
        // SAFETY: The caller holds the mapping write lock.
        unsafe { vma_set_mixedmap(vma) };
    }

    // SAFETY: The caller supplies a live, protected VMA.
    let prot = unsafe { vma_page_prot(vma) };
    // SAFETY: The caller holds the mapping write lock and supplies live pages.
    unsafe { insert_pages(vma, addr, pages, num, prot) }
}

/// Implements one page remap with tracking and rollback.
///
/// # Safety
///
/// The caller must hold the mapping write lock and live range.
unsafe fn do_remap_pfn_range(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    size: c_ulong,
    mut prot: bindings::pgprot_t,
) -> c_int {
    // SAFETY: The retained x86 PFN range contract requires page alignment.
    let size = unsafe { page_align(size) };
    // SAFETY: The caller supplies a live, protected VMA.
    let start = unsafe { vma_start(vma) };
    // SAFETY: The caller supplies a live, protected VMA.
    let end = unsafe { vma_end(vma) };
    let full = addr == start && addr.wrapping_add(size) == end;
    let mut ctx = ptr::null_mut();

    if full {
        // SAFETY: The caller supplies a live, protected VMA.
        if !unsafe { vma_track_ctx(vma) }.is_null() {
            return EINVAL;
        }
        // SAFETY: The caller supplies a full valid PFN range.
        if unsafe { pfnmap_track(pfn, size, &mut prot) } != 0 {
            return EINVAL;
        }
        // SAFETY: No caller requirement beyond allocation.
        ctx = unsafe { track_ctx_alloc() };
        if ctx.is_null() {
            // SAFETY: Tracking succeeded immediately above.
            unsafe { pfnmap_untrack(pfn, size) };
            return ENOMEM;
        }
        // SAFETY: The context is fresh and uniquely owned.
        unsafe { track_ctx_init(ctx, pfn, size) };
    } else {
        // SAFETY: The caller supplies a valid partial PFN range.
        if unsafe { pfnmap_setup_cachemode(pfn, size, &mut prot) } != 0 {
            return EINVAL;
        }
    }

    // SAFETY: The caller holds the mapping write lock.
    let err = unsafe { remap_pfn_range_notrack(vma, addr, pfn, size, prot) };
    if !ctx.is_null() {
        if err != 0 {
            // SAFETY: The caller still owns the context reference.
            unsafe { track_ctx_put(ctx) };
        } else {
            // SAFETY: The caller holds the mapping write lock and transfers ctx.
            unsafe { vma_set_track_ctx(vma, ctx) };
        }
    }
    err
}

/// Clears a partial PFN mapping after failure.
///
/// # Safety
///
/// The caller must hold the mapping write lock and live VMA range.
unsafe fn remap_pfn_range_notrack(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    size: c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    // SAFETY: The caller supplies a protected mapping range.
    let error = unsafe { remap_pfn_range_internal(vma, addr, pfn, size, prot) };
    if error == 0 {
        return 0;
    }

    // SAFETY: The caller holds the mapping write lock.
    unsafe { zap_vma_range(vma, addr, size) };
    error
}

/// Maps a complete PTE range.
///
/// # Safety
///
/// The caller owns the retained lazy-MMU and PTE lock contracts.
unsafe fn remap_pte_range(
    mm: *mut bindings::mm_struct,
    pmd: *mut bindings::pmd_t,
    mut addr: c_ulong,
    end: c_ulong,
    mut pfn: c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    // SAFETY: The caller supplies a protected PMD.
    let mut map = unsafe { pte_alloc_map_lock(mm, pmd, addr) };
    if map.pte.is_null() {
        return ENOMEM;
    }

    // SAFETY: The caller owns the retained lazy-MMU context.
    unsafe { lazy_mmu_mode_enable() };
    let mut err = 0;
    let mut pte = map.pte;

    loop {
        // SAFETY: The map owns the PTE lock.
        if !unsafe { pte_none(ptep_get(pte)) } {
            // SAFETY: This preserves the retained overwrite assertion.
            unsafe { bug_on(true) };
        }
        if inject_remap_failure() {
            err = EACCES;
            break;
        }
        // SAFETY: The PFN and protection are valid.
        if !unsafe { pfn_modify_allowed(pfn, prot) } {
            err = EACCES;
            break;
        }

        // SAFETY: The PFN and protection are valid.
        let entry = unsafe { pfn_pte(pfn, prot) };
        // SAFETY: The PFN PTE is valid.
        let entry = unsafe { pte_mkspecial(entry) };
        // SAFETY: The map owns the PTE lock.
        unsafe { set_pte_at(mm, addr, pte, entry) };

        pfn = pfn.wrapping_add(1);
        if addr.wrapping_add(PAGE_BYTES) == end {
            break;
        }
        addr = addr.wrapping_add(PAGE_BYTES);
        // SAFETY: `addr` remains within the mapped PTE page.
        pte = unsafe { pte.add(1) };
    }

    // SAFETY: The earlier enable has not been paired yet.
    unsafe { lazy_mmu_mode_disable() };
    // SAFETY: The map owns a successful PTE mapping and lock.
    unsafe { pte_unmap_unlock(&mut map) };
    err
}

/// Maps a PMD range.
///
/// # Safety
///
/// The caller supplies a protected PUD and range.
unsafe fn remap_pmd_range(
    mm: *mut bindings::mm_struct,
    pud: *mut bindings::pud_t,
    mut addr: c_ulong,
    end: c_ulong,
    mut pfn: c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    pfn = pfn.wrapping_sub(addr >> PAGE_SHIFT);
    // SAFETY: The caller owns the page-table allocation contract.
    let mut pmd = unsafe { pmd_alloc(mm, pud, addr) };
    if pmd.is_null() {
        return ENOMEM;
    }
    // SAFETY: The PMD is live and protected.
    unsafe { bug_on(pmd_trans_huge(pmd)) };

    loop {
        // SAFETY: The caller supplies a protected PMD range.
        let next = unsafe { pmd_addr_end(addr, end) };
        // SAFETY: The caller supplies a protected PMD and range.
        let err = unsafe {
            remap_pte_range(
                mm,
                pmd,
                addr,
                next,
                pfn.wrapping_add(addr >> PAGE_SHIFT),
                prot,
            )
        };
        if err != 0 {
            return err;
        }
        if next == end {
            break;
        }
        addr = next;
        // SAFETY: `addr` still selects this PMD table.
        pmd = unsafe { pmd.add(1) };
    }
    0
}

/// Maps a PUD range.
///
/// # Safety
///
/// The caller supplies a protected P4D and range.
unsafe fn remap_pud_range(
    mm: *mut bindings::mm_struct,
    p4d: *mut bindings::p4d_t,
    mut addr: c_ulong,
    end: c_ulong,
    mut pfn: c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    pfn = pfn.wrapping_sub(addr >> PAGE_SHIFT);
    // SAFETY: The caller owns the page-table allocation contract.
    let mut pud = unsafe { pud_alloc(mm, p4d, addr) };
    if pud.is_null() {
        return ENOMEM;
    }

    loop {
        // SAFETY: The caller supplies a protected PUD range.
        let next = unsafe { pud_addr_end(addr, end) };
        // SAFETY: The caller supplies a protected PUD and range.
        let err = unsafe {
            remap_pmd_range(
                mm,
                pud,
                addr,
                next,
                pfn.wrapping_add(addr >> PAGE_SHIFT),
                prot,
            )
        };
        if err != 0 {
            return err;
        }
        if next == end {
            break;
        }
        addr = next;
        // SAFETY: `addr` still selects this PUD table.
        pud = unsafe { pud.add(1) };
    }
    0
}

/// Maps a P4D range.
///
/// # Safety
///
/// The caller supplies a protected PGD and range.
unsafe fn remap_p4d_range(
    mm: *mut bindings::mm_struct,
    pgd: *mut bindings::pgd_t,
    mut addr: c_ulong,
    end: c_ulong,
    mut pfn: c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    pfn = pfn.wrapping_sub(addr >> PAGE_SHIFT);
    // SAFETY: The caller owns the page-table allocation contract.
    let mut p4d = unsafe { p4d_alloc(mm, pgd, addr) };
    if p4d.is_null() {
        return ENOMEM;
    }

    loop {
        // SAFETY: The caller supplies a protected P4D range.
        let next = unsafe { p4d_addr_end(addr, end) };
        // SAFETY: The caller supplies a protected P4D and range.
        let err = unsafe {
            remap_pud_range(
                mm,
                p4d,
                addr,
                next,
                pfn.wrapping_add(addr >> PAGE_SHIFT),
                prot,
            )
        };
        if err != 0 {
            return err;
        }
        if next == end {
            break;
        }
        addr = next;
        // SAFETY: `addr` still selects this P4D table.
        p4d = unsafe { p4d.add(1) };
    }
    0
}

/// Maps a complete PFN range in the page tables.
///
/// # Safety
///
/// The caller must hold the mapping write lock and a live VMA range.
unsafe fn remap_pfn_range_internal(
    vma: *mut bindings::vm_area_struct,
    mut addr: c_ulong,
    mut pfn: c_ulong,
    size: c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    // SAFETY: The retained range contract aligns the size.
    let end = addr.wrapping_add(unsafe { page_align(size) });
    if addr & (PAGE_BYTES - 1) != 0 {
        // SAFETY: This preserves the retained alignment warning.
        unsafe { warn_on_once(true) };
        return EINVAL;
    }
    // SAFETY: This preserves the retained remap flag warning.
    unsafe { vm_warn_on_once(!vma_has_remap_flags(vma)) };
    // SAFETY: This preserves the retained range assertion.
    unsafe { bug_on(addr >= end) };

    pfn = pfn.wrapping_sub(addr >> PAGE_SHIFT);
    // SAFETY: The caller supplies a live, protected VMA.
    let mm = unsafe { vma_mm(vma) };
    // SAFETY: The caller supplies a protected address space.
    let mut pgd = unsafe { pgd_offset(mm, addr) };
    // SAFETY: The caller holds the mapping write lock.
    unsafe { flush_cache_range(vma, addr, end) };

    loop {
        // SAFETY: The caller supplies a protected PGD range.
        let next = unsafe { pgd_addr_end(addr, end) };
        // SAFETY: The caller supplies a protected PGD and range.
        let err = unsafe {
            remap_p4d_range(
                mm,
                pgd,
                addr,
                next,
                pfn.wrapping_add(addr >> PAGE_SHIFT),
                prot,
            )
        };
        if err != 0 {
            return err;
        }
        if next == end {
            break;
        }
        addr = next;
        // SAFETY: `addr` still selects this PGD table.
        pgd = unsafe { pgd.add(1) };
    }
    0
}

/// Validates and applies the page offset of a PFN remap.
///
/// # Safety
///
/// The caller supplies a live VMA and valid remap range.
unsafe fn prepare_vma_remap(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    size: c_ulong,
) -> c_int {
    // SAFETY: The retained range contract aligns the size.
    let end = addr.wrapping_add(unsafe { page_align(size) });
    // SAFETY: The caller supplies a live, protected VMA.
    let is_cow = unsafe { vma_is_cow(vma) };
    // SAFETY: The caller supplies a live, protected VMA.
    let vm_start = unsafe { vma_start(vma) };
    // SAFETY: The caller supplies a live, protected VMA.
    let vm_end = unsafe { vma_end(vma) };
    if is_cow && (addr != vm_start || end != vm_end) {
        return EINVAL;
    }
    if is_cow {
        // SAFETY: The caller holds the mapping write lock.
        unsafe { vma_set_pgoff(vma, pfn) };
    }
    // SAFETY: The caller holds the mapping write lock.
    unsafe { vma_set_remap_flags(vma) };
    0
}

/// Walk a page-table mapping range with caller-selected pages.
///
/// # Safety
///
/// `vma` and `pages` must satisfy the original `vm_insert_pages()` contract.
#[export]
unsafe extern "C" fn vm_insert_pages(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pages: *mut *mut bindings::page,
    num: *mut c_ulong,
) -> c_int {
    let id = Entry::Pages;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies the original public contract.
    let ret = unsafe { vm_insert_pages_impl(vma, addr, pages, num) };
    leave(id);
    ret
}

/// Prepare a descriptor for mapping a caller-selected page array.
///
/// # Safety
///
/// `desc` must satisfy the original `map_kernel_pages_prepare()` contract.
#[export]
unsafe extern "C" fn map_kernel_pages_prepare(desc: *mut bindings::vm_area_desc) -> c_int {
    let id = Entry::KernelPrepare;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The descriptor contains a valid map-kernel action.
    let action = unsafe { kernel_pages_action(desc) };
    let end = action
        .start
        .wrapping_add(PAGE_BYTES.wrapping_mul(action.nr_pages));

    // SAFETY: The descriptor remains live and writable.
    if !unsafe { desc_is_mixedmap(desc) } {
        // SAFETY: The descriptor remains live.
        let mm = unsafe { desc_mm(desc) };
        // SAFETY: This preserves the retained lock diagnostic.
        let locked = unsafe { mmap_read_trylock(mm) };
        // SAFETY: This preserves the retained VM warning.
        unsafe { vm_warn_on_once(locked) };
        // SAFETY: This preserves the retained descriptor warning.
        unsafe { vm_warn_on_once(desc_is_pfnmap(desc)) };
        // SAFETY: The descriptor belongs to this prepare operation.
        unsafe { desc_set_mixedmap(desc) };
    }

    // SAFETY: The descriptor supplies its own range.
    let ret = if unsafe { range_in_desc(desc, action.start, end) } {
        0
    } else {
        EFAULT
    };
    leave(id);
    ret
}

/// Complete mapping of a page array described by an mmap action.
///
/// # Safety
///
/// `vma` and `action` must satisfy the original completion contract.
#[export]
unsafe extern "C" fn map_kernel_pages_complete(
    vma: *mut bindings::vm_area_struct,
    action: *mut bindings::mmap_action,
) -> c_int {
    let id = Entry::KernelComplete;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The action is a live kernel-pages action from mmap preparation.
    let pages: *mut bindings::mmap_action__bindgen_ty_1__bindgen_ty_3 =
        unsafe { ptr::addr_of!((*action).__bindgen_anon_1.map_kernel).cast_mut() };
    // SAFETY: The caller supplies a writable local action projection.
    let mut remaining = unsafe { (*pages).nr_pages };
    // SAFETY: The caller supplies a live, protected VMA.
    let prot = unsafe { vma_page_prot(vma) };
    // SAFETY: The caller owns the mapping write lock and live pages.
    let ret = unsafe { insert_pages(vma, (*pages).start, (*pages).pages, &mut remaining, prot) };
    leave(id);
    ret
}

/// Insert one kernel page into a user mapping.
///
/// # Safety
///
/// `vma` and `page` must satisfy the original `vm_insert_page()` contract.
#[export]
unsafe extern "C" fn vm_insert_page(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    page: *mut bindings::page,
) -> c_int {
    let id = Entry::Page;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies a protected VMA.
    let ret = if addr < unsafe { vma_start(vma) } || addr >= unsafe { vma_end(vma) } {
        EFAULT
    } else {
        // SAFETY: The caller supplies a live, protected VMA.
        if !unsafe { vma_is_mixedmap(vma) } {
            // SAFETY: The caller supplies a live, protected VMA.
            let mm = unsafe { vma_mm(vma) };
            // SAFETY: This preserves the retained lock assertion.
            let locked = unsafe { mmap_read_trylock(mm) };
            // SAFETY: This preserves the retained assertion.
            unsafe { bug_on(locked) };
            // SAFETY: This preserves the retained flag assertion.
            unsafe { bug_on(vma_is_pfnmap(vma)) };
            // SAFETY: The caller holds the mapping write lock.
            unsafe { vma_set_mixedmap(vma) };
        }

        // SAFETY: The caller supplies a live, protected VMA.
        let prot = unsafe { vma_page_prot(vma) };
        // SAFETY: The caller supplies a protected VMA and live page.
        unsafe { insert_page(vma, addr, page, prot, false) }
    };
    leave(id);
    ret
}

/// Map a VMA-described array of kernel pages at its page offset.
///
/// # Safety
///
/// `vma` and `pages` must satisfy the original `vm_map_pages()` contract.
#[export]
unsafe extern "C" fn vm_map_pages(
    vma: *mut bindings::vm_area_struct,
    pages: *mut *mut bindings::page,
    num: c_ulong,
) -> c_int {
    let id = Entry::Map;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies a protected VMA.
    let offset = unsafe { vma_start_pgoff(vma) };
    // SAFETY: The caller supplies a protected VMA.
    let mut count = unsafe { vma_pages(vma) };
    let ret = if offset >= num || count > num.wrapping_sub(offset) {
        ENXIO
    } else {
        // SAFETY: The offset was checked against the caller-supplied array.
        let selected = unsafe { pages.add(offset as usize) };
        // SAFETY: The caller supplies a protected VMA and live page count.
        unsafe { vm_insert_pages_impl(vma, vma_start(vma), selected, &mut count) }
    };
    leave(id);
    ret
}

/// Map a VMA-described array of kernel pages from offset zero.
///
/// # Safety
///
/// `vma` and `pages` must satisfy the original `vm_map_pages_zero()` contract.
#[export]
unsafe extern "C" fn vm_map_pages_zero(
    vma: *mut bindings::vm_area_struct,
    pages: *mut *mut bindings::page,
    num: c_ulong,
) -> c_int {
    let id = Entry::MapZero;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies a protected VMA.
    let mut count = unsafe { vma_pages(vma) };
    let ret = if num == 0 || count > num {
        ENXIO
    } else {
        // SAFETY: The caller supplies a protected VMA and live count.
        unsafe { vm_insert_pages_impl(vma, vma_start(vma), pages, &mut count) }
    };
    leave(id);
    ret
}

/// Insert one PFN using an explicit protection.
///
/// # Safety
///
/// `vma` and `pfn` must satisfy the original `vmf_insert_pfn_prot()` contract.
#[export]
unsafe extern "C" fn vmf_insert_pfn_prot(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    prot: bindings::pgprot_t,
) -> bindings::vm_fault_t {
    let id = Entry::PfnProt;
    if enter(id) {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The caller supplies the original explicit-protection contract.
    let ret = unsafe { insert_pfn_prot_impl(vma, addr, pfn, prot) };
    leave(id);
    ret
}

/// Insert one PFN using the VMA protection.
///
/// # Safety
///
/// `vma` and `pfn` must satisfy the original `vmf_insert_pfn()` contract.
#[export]
unsafe extern "C" fn vmf_insert_pfn(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
) -> bindings::vm_fault_t {
    let id = Entry::Pfn;
    if enter(id) {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    let prot = unsafe { vma_page_prot(vma) };
    // SAFETY: The caller supplies the original implicit-protection contract.
    let ret = unsafe { insert_pfn_prot_impl(vma, addr, pfn, prot) };
    leave(id);
    ret
}

/// Insert one page and optionally make it writable.
///
/// # Safety
///
/// `vmf` and `page` must satisfy the original write-fault contract.
#[export]
unsafe extern "C" fn vmf_insert_page_mkwrite(
    vmf: *mut bindings::vm_fault,
    page: *mut bindings::page,
    write: bool,
) -> bindings::vm_fault_t {
    let id = Entry::PageMkwrite;
    if enter(id) {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The caller supplies a live fault and VMA.
    let vma = unsafe { bindings::rust_helper_page_table_map_vmf_vma(vmf) };
    // SAFETY: The caller supplies a live fault.
    let addr = unsafe { bindings::rust_helper_page_table_map_vmf_address(vmf) };
    // SAFETY: The caller supplies a protected VMA.
    let ret = if addr < unsafe { vma_start(vma) } || addr >= unsafe { vma_end(vma) } {
        VM_FAULT_SIGBUS
    } else {
        // SAFETY: The caller supplies a live, protected VMA.
        let prot = unsafe { vma_page_prot(vma) };
        // SAFETY: The caller supplies a protected VMA and live page.
        let err = unsafe { insert_page(vma, addr, page, prot, write) };
        fault_from_error(err)
    };
    leave(id);
    ret
}

/// Insert a mixed PFN.
///
/// # Safety
///
/// `vma` and `pfn` must satisfy the original `vmf_insert_mixed()` contract.
#[export]
unsafe extern "C" fn vmf_insert_mixed(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
) -> bindings::vm_fault_t {
    let id = Entry::Mixed;
    if enter(id) {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The caller supplies the original mixed mapping contract.
    let ret = unsafe { insert_mixed(vma, addr, pfn, false) };
    leave(id);
    ret
}

/// Insert and write-enable a mixed PFN.
///
/// # Safety
///
/// `vma` and `pfn` must satisfy the original mixed write contract.
#[export]
unsafe extern "C" fn vmf_insert_mixed_mkwrite(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
) -> bindings::vm_fault_t {
    let id = Entry::MixedMkwrite;
    if enter(id) {
        return VM_FAULT_SIGBUS;
    }

    // SAFETY: The caller supplies the original mixed write contract.
    let ret = unsafe { insert_mixed(vma, addr, pfn, true) };
    leave(id);
    ret
}

/// Prepare a descriptor for PFN remapping.
///
/// # Safety
///
/// `desc` must satisfy the original remap preparation contract.
#[export]
unsafe extern "C" fn remap_pfn_range_prepare(desc: *mut bindings::vm_area_desc) -> c_int {
    let id = Entry::RemapPrepare;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The descriptor contains a valid remap action.
    let action = unsafe { remap_action(desc) };
    let end = action.start.wrapping_add(action.size);

    // SAFETY: The descriptor remains live and writable.
    let ret = if !unsafe { range_in_desc(desc, action.start, end) } {
        EFAULT
    } else {
        // SAFETY: The descriptor remains live and writable.
        let is_cow = unsafe { desc_is_cow(desc) };
        // SAFETY: The descriptor remains live and writable.
        let start = unsafe { desc_start(desc) };
        // SAFETY: The descriptor remains live and writable.
        let vm_end = unsafe { desc_end(desc) };
        if is_cow && (action.start != start || end != vm_end) {
            EINVAL
        } else {
            if is_cow {
                // SAFETY: The descriptor is writable.
                unsafe { desc_set_pgoff(desc, action.pfn) };
            }
            // SAFETY: The descriptor is writable.
            unsafe { desc_set_remap_flags(desc) };
            0
        }
    };
    leave(id);
    ret
}

/// Complete a prepared PFN remap.
///
/// # Safety
///
/// `vma` and `action` must satisfy the original completion contract.
#[export]
unsafe extern "C" fn remap_pfn_range_complete(
    vma: *mut bindings::vm_area_struct,
    action: *mut bindings::mmap_action,
) -> c_int {
    let id = Entry::RemapComplete;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The action is a live remap action from mmap preparation.
    let remap = unsafe { &(*action).__bindgen_anon_1.remap };
    // SAFETY: The caller holds the mapping write lock.
    let ret =
        unsafe { do_remap_pfn_range(vma, remap.start, remap.start_pfn, remap.size, remap.pgprot) };
    leave(id);
    ret
}

/// Remap one physical range into user page tables.
///
/// # Safety
///
/// `vma` and the requested range must satisfy the original contract.
#[export]
unsafe extern "C" fn remap_pfn_range(
    vma: *mut bindings::vm_area_struct,
    addr: c_ulong,
    pfn: c_ulong,
    size: c_ulong,
    prot: bindings::pgprot_t,
) -> c_int {
    let id = Entry::Remap;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The caller supplies the original remap contract.
    let ret = unsafe { prepare_vma_remap(vma, addr, pfn, size) };
    let ret = if ret != 0 {
        ret
    } else {
        // SAFETY: Preparation completed on a protected VMA.
        unsafe { do_remap_pfn_range(vma, addr, pfn, size, prot) }
    };
    leave(id);
    ret
}

#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_map_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAIL_REMAP_AFTER.store(-1, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_map_state_test_fail_next(entry: u32) {
    FAIL_NEXT.store(entry, Ordering::Relaxed);
}

#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_map_state_test_fail_remap_after(count: u32) {
    FAIL_REMAP_AFTER.store(count as i32, Ordering::Relaxed);
}

#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_map_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_PAGE_TABLE_MAP_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_table_map_state_test_count(entry: u32, stage: u32) -> u32 {
    let Some(entry) = (entry as usize).checked_sub(1) else {
        return 0;
    };
    let Some(index) = entry
        .checked_mul(STAGE_COUNT)
        .and_then(|index| index.checked_add(stage as usize))
    else {
        return 0;
    };
    COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
