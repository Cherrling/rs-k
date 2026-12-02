// SPDX-License-Identifier: GPL-2.0-only

//! Native reverse-map insertion, removal, and anonymous mapping moves.
//!
//! Rust owns mapcount transitions, exclusive-page state, partial-map
//! detection, statistics ordering, mlock ordering, and deferred-split
//! publication. C retains page, folio, VMA, anon_vma, and page-table layouts.
//! C also retains atomic counters, page flags, reference locks, statistics,
//! mlock and deferred-split primitives, diagnostics, and the complete
//! fallback implementation.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type AnonVma = bindings::anon_vma;
type Folio = bindings::folio;
type Page = bindings::page;
type Vma = bindings::vm_area_struct;

const LEVEL_PTE: c_int = bindings::RUST_RMAP_LEVEL_PTE as c_int;
const LEVEL_PMD: c_int = bindings::RUST_RMAP_LEVEL_PMD as c_int;
#[cfg(all(CONFIG_TRANSPARENT_HUGEPAGE, CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD))]
const LEVEL_PUD: c_int = bindings::RUST_RMAP_LEVEL_PUD as c_int;
const ENTIRELY_MAPPED: c_int = bindings::RUST_RMAP_ENTIRELY_MAPPED as c_int;
const PAGES_MAPPED: c_int = bindings::RUST_RMAP_PAGES_MAPPED as c_int;
const EXCLUSIVE: c_int = bindings::RUST_RMAP_EXCLUSIVE as c_int;

#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    AddAnon = bindings::RUST_RMAP_TEST_FAIL_ADD_ANON,
    AddNew = bindings::RUST_RMAP_TEST_FAIL_ADD_NEW,
    AddFile = bindings::RUST_RMAP_TEST_FAIL_ADD_FILE,
    RemovePte = bindings::RUST_RMAP_TEST_FAIL_REMOVE_PTE,
    RemovePmd = bindings::RUST_RMAP_TEST_FAIL_REMOVE_PMD,
    RemovePud = bindings::RUST_RMAP_TEST_FAIL_REMOVE_PUD,
    Move = bindings::RUST_RMAP_TEST_FAIL_MOVE,
}

const STAGE_COUNT: usize = bindings::RUST_RMAP_TEST_STAGE_COUNT as usize;
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_RMAP_MAP_UNMAP_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_RMAP_MAP_UNMAP_KUNIT_TEST)]
fn inject_failure(stage: Stage) -> bool {
    // SAFETY: The helper consumes the focused test-only failure state.
    if unsafe { bindings::rust_helper_rmap_test_failure(stage as u32) } != 0 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_RMAP_MAP_UNMAP_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn sanity_check(folio: *mut Folio, page: *mut Page, nr_pages: c_int, level: c_int) {
    // SAFETY: The caller supplies the pages and level covered by the original
    // rmap sanity contract.
    unsafe { bindings::rust_helper_rmap_sanity_check(folio, page, nr_pages, level) };
}

#[inline]
fn test_large(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_large(folio) }
}

#[inline]
fn test_anon(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_anon(folio) }
}

#[inline]
fn test_swapbacked(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_swapbacked(folio) }
}

#[inline]
fn test_ksm(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_ksm(folio) }
}

#[inline]
fn test_hugetlb(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_hugetlb(folio) }
}

#[inline]
fn test_pmd_mappable(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_pmd_mappable(folio) }
}

#[inline]
fn test_partially_mapped(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_partially_mapped(folio) }
}

#[inline]
fn is_device_private(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_is_device_private(folio) }
}

#[inline]
fn test_locked(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_test_locked(folio) }
}

#[inline]
fn folio_nr_pages(folio: *mut Folio) -> c_uint {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_folio_nr_pages(folio) }
}

#[inline]
fn large_nr_pages(folio: *mut Folio) -> c_int {
    // SAFETY: The caller supplies a live large folio.
    unsafe { bindings::rust_helper_rmap_folio_large_nr_pages(folio) as c_int }
}

#[inline]
#[cfg(CONFIG_TRANSPARENT_HUGEPAGE)]
fn hpage_pmd_nr() -> c_int {
    // SAFETY: The helper returns the configured PMD mapping size.
    unsafe { bindings::rust_helper_rmap_hpage_pmd_nr() as c_int }
}

#[inline]
#[cfg(all(CONFIG_TRANSPARENT_HUGEPAGE, CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD))]
fn hpage_pud_nr() -> c_int {
    // SAFETY: The helper returns the configured PUD mapping size.
    unsafe { bindings::rust_helper_rmap_hpage_pud_nr() as c_int }
}

#[inline]
fn vma_anon_vma(vma: *mut Vma) -> *mut AnonVma {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_rmap_vma_anon_vma(vma) }
}

#[inline]
fn anon_vma_root(anon_vma: *mut AnonVma) -> *mut AnonVma {
    // SAFETY: The caller supplies a live anon_vma.
    unsafe { bindings::rust_helper_rmap_anon_vma_root(anon_vma) }
}

#[inline]
fn vma_droppable(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_rmap_vma_droppable(vma) }
}

#[inline]
fn linear_anon_index(vma: *mut Vma, address: usize) -> usize {
    // SAFETY: The caller supplies a live VMA and an address in its range.
    unsafe { bindings::rust_helper_rmap_linear_anon_index(vma, address) }
}

#[inline]
fn store_anon_mapping(folio: *mut Folio, anon_vma: *mut AnonVma) {
    // SAFETY: The caller supplies a live folio and anon_vma.
    unsafe { bindings::rust_helper_rmap_store_anon_mapping(folio, anon_vma) };
}

#[inline]
fn set_folio_index(folio: *mut Folio, index: usize) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_set_folio_index(folio, index) };
}

#[inline]
fn move_anon_sanity(folio: *mut Folio, vma: *mut Vma) {
    // SAFETY: The move caller supplies the folio and VMA under the original
    // lock and anon_vma contract.
    unsafe { bindings::rust_helper_rmap_move_anon_sanity(folio, vma) };
}

#[inline]
fn set_swapbacked(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio owned by this transition.
    unsafe { bindings::rust_helper_rmap_set_swapbacked(folio) };
}

#[inline]
fn folio_page(folio: *mut Folio, index: c_uint) -> *mut Page {
    // SAFETY: The caller selects an index within the folio.
    unsafe { bindings::rust_helper_rmap_folio_page(folio, index) }
}

#[inline]
fn page_mapcount_inc_and_test(page: *mut Page) -> bool {
    // SAFETY: The caller owns the page mapping transition.
    unsafe { bindings::rust_helper_rmap_page_mapcount_inc_and_test(page) }
}

#[inline]
fn page_mapcount_add_negative(page: *mut Page) -> c_int {
    // SAFETY: The caller owns the page mapping transition.
    unsafe { bindings::rust_helper_rmap_page_mapcount_add_negative(page) as c_int }
}

#[inline]
fn page_mapcount_set_zero(page: *mut Page) {
    // SAFETY: The caller initializes a new anonymous mapping.
    unsafe { bindings::rust_helper_rmap_page_mapcount_set_zero(page) };
}

#[inline]
fn page_set_anon_exclusive(page: *mut Page) {
    // SAFETY: The caller owns the new mapping publication.
    unsafe { bindings::rust_helper_rmap_page_set_anon_exclusive(page) };
}

#[inline]
fn folio_mapcount_inc_and_test(folio: *mut Folio) -> bool {
    // SAFETY: The caller owns the folio mapping transition.
    unsafe { bindings::rust_helper_rmap_folio_mapcount_inc_and_test(folio) }
}

#[inline]
fn folio_mapcount_add_negative(folio: *mut Folio) -> c_int {
    // SAFETY: The caller owns the folio mapping transition.
    unsafe { bindings::rust_helper_rmap_folio_mapcount_add_negative(folio) as c_int }
}

#[inline]
fn folio_mapcount_set_zero(folio: *mut Folio) {
    // SAFETY: The caller initializes a new anonymous mapping.
    unsafe { bindings::rust_helper_rmap_folio_mapcount_set_zero(folio) };
}

#[inline]
fn entire_mapcount_inc_and_test(folio: *mut Folio) -> bool {
    // SAFETY: The caller owns the entire-folio mapping transition.
    unsafe { bindings::rust_helper_rmap_entire_mapcount_inc_and_test(folio) }
}

#[inline]
fn entire_mapcount_add_negative(folio: *mut Folio) -> c_int {
    // SAFETY: The caller owns the entire-folio mapping transition.
    unsafe { bindings::rust_helper_rmap_entire_mapcount_add_negative(folio) as c_int }
}

#[inline]
fn mapped_set(folio: *mut Folio, value: c_int) {
    // SAFETY: The caller owns the per-page mapped accounting transition.
    unsafe { bindings::rust_helper_rmap_mapped_set(folio, value) };
}

#[inline]
fn mapped_read(folio: *mut Folio) -> c_int {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_rmap_mapped_read(folio) as c_int }
}

#[inline]
fn mapped_add_return(folio: *mut Folio, value: c_int) -> c_int {
    // SAFETY: The caller owns the per-page mapped accounting transition.
    unsafe { bindings::rust_helper_rmap_mapped_add_return(folio, value) as c_int }
}

#[inline]
fn mapped_sub_return(folio: *mut Folio, value: c_int) -> c_int {
    // SAFETY: The caller owns the per-page mapped accounting transition.
    unsafe { bindings::rust_helper_rmap_mapped_sub_return(folio, value) as c_int }
}

#[inline]
fn entire_mapcount_set(folio: *mut Folio, value: c_int) {
    // SAFETY: The caller initializes a new large-folio mapping.
    unsafe { bindings::rust_helper_rmap_entire_mapcount_set(folio, value) };
}

#[inline]
fn large_add_return(folio: *mut Folio, value: c_int, vma: *mut Vma) -> c_int {
    // SAFETY: The caller owns the large-folio mapcount transition.
    unsafe { bindings::rust_helper_rmap_large_add_return(folio, value, vma) as c_int }
}

#[inline]
fn large_add(folio: *mut Folio, value: c_int, vma: *mut Vma) {
    // SAFETY: The caller owns the large-folio mapcount transition.
    unsafe { bindings::rust_helper_rmap_large_add(folio, value, vma) };
}

#[inline]
fn large_sub_return(folio: *mut Folio, value: c_int, vma: *mut Vma) -> c_int {
    // SAFETY: The caller owns the large-folio mapcount transition.
    unsafe { bindings::rust_helper_rmap_large_sub_return(folio, value, vma) as c_int }
}

#[inline]
fn large_sub(folio: *mut Folio, value: c_int, vma: *mut Vma) {
    // SAFETY: The caller owns the large-folio mapcount transition.
    unsafe { bindings::rust_helper_rmap_large_sub(folio, value, vma) };
}

#[inline]
fn large_set(folio: *mut Folio, value: c_int, vma: *mut Vma) {
    // SAFETY: The caller initializes a new large-folio mapcount.
    unsafe { bindings::rust_helper_rmap_large_set(folio, value, vma) };
}

#[inline]
fn check_anon(folio: *mut Folio, page: *mut Page, vma: *mut Vma, address: usize) {
    // SAFETY: The caller holds the folio and page-table locks required by the
    // original anonymous rmap contract.
    unsafe { bindings::rust_helper_rmap_check_anon(folio, page, vma, address) };
}

#[inline]
fn validate_anon_exclusive(folio: *mut Folio, page: *mut Page, nr_pages: c_int) {
    // SAFETY: The caller has published every exclusive page in the range.
    unsafe { bindings::rust_helper_rmap_validate_anon_exclusive(folio, page, nr_pages) };
}

#[inline]
fn warn_anon_pud() {
    // SAFETY: The helper preserves the original unsupported-level warning.
    unsafe { bindings::rust_helper_rmap_warn_anon_pud() };
}

#[inline]
fn validate_new_address(folio: *mut Folio, vma: *mut Vma, address: usize, nr_pages: c_int) {
    // SAFETY: The helper performs the original range diagnostic.
    unsafe { bindings::rust_helper_rmap_validate_new_address(folio, vma, address, nr_pages) };
}

#[inline]
fn mod_stat(folio: *mut Folio, nr: c_int, nr_pmdmapped: c_int) {
    // SAFETY: The caller owns the mapcount transition that produced the deltas.
    unsafe { bindings::rust_helper_rmap_mod_stat(folio, nr, nr_pmdmapped) };
}

#[inline]
fn mlock_vma_folio(folio: *mut Folio, vma: *mut Vma) {
    // SAFETY: The caller holds the locks required by the rmap mlock contract.
    unsafe { bindings::rust_helper_rmap_mlock_vma_folio(folio, vma) };
}

#[inline]
fn munlock_vma_folio(folio: *mut Folio, vma: *mut Vma) {
    // SAFETY: The caller holds the locks required by the rmap munlock contract.
    unsafe { bindings::rust_helper_rmap_munlock_vma_folio(folio, vma) };
}

#[inline]
fn deferred_split_folio(folio: *mut Folio) {
    // SAFETY: The caller established that the folio is an anonymous large folio
    // with both mapped and unmapped pages.
    unsafe { bindings::rust_helper_rmap_deferred_split_folio(folio) };
}

#[inline]
fn mod_mthp_stat(folio: *mut Folio) {
    // SAFETY: The caller published a new anonymous mapping.
    unsafe { bindings::rust_helper_rmap_mod_mthp_stat(folio) };
}

#[inline]
#[cfg(any(
    not(CONFIG_TRANSPARENT_HUGEPAGE),
    not(CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD)
))]
fn warn_thp_disabled() {
    // SAFETY: The helper preserves the original configuration warning.
    unsafe { bindings::rust_helper_rmap_warn_thp_disabled() };
}

/// Updates mapcounts and statistics for one reverse-map addition.
///
/// # Safety
///
/// The caller must satisfy the original `folio_add_*_rmap_*()` lock, folio,
/// page range, and VMA contract. `level` must select PTE, PMD, or PUD.
unsafe fn add_rmap(
    folio: *mut Folio,
    page: *mut Page,
    mut nr_pages: c_int,
    vma: *mut Vma,
    level: c_int,
) {
    let orig_nr_pages = nr_pages;
    let mut first = 0;
    let mut nr = 0;
    let mut nr_pmdmapped = 0;

    sanity_check(folio, page, nr_pages, level);

    if level == LEVEL_PTE {
        if !test_large(folio) {
            nr = c_int::from(folio_mapcount_inc_and_test(folio));
        } else if cfg!(CONFIG_NO_PAGE_MAPCOUNT) {
            nr = large_add_return(folio, orig_nr_pages, vma);
            nr = if nr == orig_nr_pages {
                large_nr_pages(folio)
            } else {
                0
            };
        } else {
            let mut current = page;
            while nr_pages > 0 {
                first += c_int::from(page_mapcount_inc_and_test(current));
                // SAFETY: The page range belongs to the supplied folio.
                current = unsafe { current.add(1) };
                nr_pages -= 1;
            }

            if first != 0 && mapped_add_return(folio, first) < ENTIRELY_MAPPED {
                nr = first;
            }
            large_add(folio, orig_nr_pages, vma);
        }
    } else {
        first = c_int::from(entire_mapcount_inc_and_test(folio));
        if cfg!(CONFIG_NO_PAGE_MAPCOUNT) {
            if level == LEVEL_PMD && first != 0 {
                nr_pmdmapped = large_nr_pages(folio);
            }
            nr = large_add_return(folio, 1, vma);
            nr = if nr == 1 { large_nr_pages(folio) } else { 0 };
        } else {
            if first != 0 {
                nr = mapped_add_return(folio, ENTIRELY_MAPPED);
                if nr < ENTIRELY_MAPPED + ENTIRELY_MAPPED {
                    let folio_pages = large_nr_pages(folio);
                    if level == LEVEL_PMD {
                        nr_pmdmapped = folio_pages;
                    }
                    nr = folio_pages - (nr & PAGES_MAPPED);
                    if nr < 0 {
                        nr = 0;
                    }
                } else {
                    nr = 0;
                }
            }
            large_add(folio, 1, vma);
        }
    }

    mod_stat(folio, nr, nr_pmdmapped);
}

/// Moves a folio to the anonymous VMA's anon_vma.
///
/// # Safety
///
/// The caller must hold the folio lock and supply a live VMA with an allocated
/// anon_vma.
#[export]
unsafe extern "C" fn folio_move_anon_rmap(folio: *mut Folio, vma: *mut Vma) {
    record(Stage::Move);
    if inject_failure(Stage::Move) {
        return;
    }
    move_anon_sanity(folio, vma);
    let anon_vma = vma_anon_vma(vma);
    store_anon_mapping(folio, anon_vma);
}

/// Adds PTE mappings to a range of an anonymous folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_add_anon_rmap_ptes()` contract.
#[export]
unsafe extern "C" fn folio_add_anon_rmap_ptes(
    folio: *mut Folio,
    page: *mut Page,
    nr_pages: c_int,
    vma: *mut Vma,
    address: usize,
    flags: c_int,
) {
    record(Stage::AddAnon);
    if inject_failure(Stage::AddAnon) {
        return;
    }
    // SAFETY: The exported function contract delegates the original anon
    // rmap requirements to this transition.
    unsafe { add_anon(folio, page, nr_pages, vma, address, flags, LEVEL_PTE) };
}

/// Adds a PMD mapping to an anonymous folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_add_anon_rmap_pmd()` contract.
#[cfg(CONFIG_TRANSPARENT_HUGEPAGE)]
#[export]
unsafe extern "C" fn folio_add_anon_rmap_pmd(
    folio: *mut Folio,
    page: *mut Page,
    vma: *mut Vma,
    address: usize,
    flags: c_int,
) {
    record(Stage::AddAnon);
    if inject_failure(Stage::AddAnon) {
        return;
    }
    // SAFETY: The exported function contract delegates the original anon
    // PMD rmap requirements to this transition.
    unsafe { add_anon(folio, page, hpage_pmd_nr(), vma, address, flags, LEVEL_PMD) };
}

#[cfg(not(CONFIG_TRANSPARENT_HUGEPAGE))]
/// Warns that anonymous PMD reverse-map accounting is unavailable.
///
/// # Safety
///
/// The caller must provide the original `folio_add_anon_rmap_pmd()` contract.
#[export]
unsafe extern "C" fn folio_add_anon_rmap_pmd(
    _folio: *mut Folio,
    _page: *mut Page,
    _vma: *mut Vma,
    _address: usize,
    _flags: c_int,
) {
    warn_thp_disabled();
}

/// Updates mapcounts and page flags for anonymous additions.
///
/// # Safety
///
/// The caller must satisfy the original anonymous rmap contract.
unsafe fn add_anon(
    folio: *mut Folio,
    page: *mut Page,
    nr_pages: c_int,
    vma: *mut Vma,
    address: usize,
    flags: c_int,
    level: c_int,
) {
    if !test_anon(folio) {
        // SAFETY: The helper preserves the original warning-only behavior.
        unsafe { bindings::rust_helper_rmap_warn_non_anon(folio) };
    }

    // SAFETY: The anonymous rmap caller contract covers this transition.
    unsafe { add_rmap(folio, page, nr_pages, vma, level) };

    if !test_ksm(folio) {
        check_anon(folio, page, vma, address);
    }

    if flags & EXCLUSIVE != 0 {
        if level == LEVEL_PTE {
            for index in 0..nr_pages {
                // SAFETY: `index` selects a page in the supplied range.
                page_set_anon_exclusive(unsafe { page.add(index as usize) });
            }
        } else if level == LEVEL_PMD {
            page_set_anon_exclusive(page);
        } else {
            warn_anon_pud();
        }
    }

    validate_anon_exclusive(folio, page, nr_pages);
    if folio_nr_pages(folio) as c_int == nr_pages {
        mlock_vma_folio(folio, vma);
    }
}

/// Adds the first mapping to a new anonymous folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_add_new_anon_rmap()` contract.
#[export]
unsafe extern "C" fn folio_add_new_anon_rmap(
    folio: *mut Folio,
    vma: *mut Vma,
    address: usize,
    flags: c_int,
) {
    record(Stage::AddNew);
    if inject_failure(Stage::AddNew) {
        return;
    }

    let exclusive = flags & EXCLUSIVE != 0;
    let nr;
    let mut nr_pmdmapped = 0;

    if test_hugetlb(folio) {
        // SAFETY: The helper preserves the original warning-only behavior.
        unsafe { bindings::rust_helper_rmap_warn_hugetlb(folio) };
    }
    if !exclusive && !test_locked(folio) {
        // SAFETY: The helper preserves the original warning-only behavior.
        unsafe { bindings::rust_helper_rmap_warn_unlocked(folio) };
    }

    if !test_swapbacked(folio) && !vma_droppable(vma) {
        set_swapbacked(folio);
    }

    let mut anon_vma = vma_anon_vma(vma);
    if !exclusive {
        anon_vma = anon_vma_root(anon_vma);
    }
    store_anon_mapping(folio, anon_vma);
    set_folio_index(folio, linear_anon_index(vma, address));

    if !test_large(folio) {
        folio_mapcount_set_zero(folio);
        if exclusive {
            page_set_anon_exclusive(page_ptr(folio));
        }
        nr = 1;
    } else if !test_pmd_mappable(folio) {
        nr = large_nr_pages(folio);
        for index in 0..nr {
            let page = folio_page(folio, index as c_uint);
            if cfg!(CONFIG_PAGE_MAPCOUNT) {
                page_mapcount_set_zero(page);
            }
            if exclusive {
                page_set_anon_exclusive(page);
            }
        }
        large_set(folio, nr, vma);
        if cfg!(CONFIG_PAGE_MAPCOUNT) {
            mapped_set(folio, nr);
        }
    } else {
        nr = large_nr_pages(folio);
        entire_mapcount_set(folio, 0);
        large_set(folio, 1, vma);
        if cfg!(CONFIG_PAGE_MAPCOUNT) {
            mapped_set(folio, ENTIRELY_MAPPED);
        }
        if exclusive {
            page_set_anon_exclusive(page_ptr(folio));
        }
        nr_pmdmapped = nr;
    }

    validate_new_address(folio, vma, address, nr);
    mod_stat(folio, nr, nr_pmdmapped);
    mod_mthp_stat(folio);
}

#[inline]
fn page_ptr(folio: *mut Folio) -> *mut Page {
    // SAFETY: The head page belongs to the folio.
    unsafe { bindings::rust_helper_rmap_folio_page(folio, 0) }
}

/// Adds PTE mappings to a range of a file-backed folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_add_file_rmap_ptes()` contract.
#[export]
unsafe extern "C" fn folio_add_file_rmap_ptes(
    folio: *mut Folio,
    page: *mut Page,
    nr_pages: c_int,
    vma: *mut Vma,
) {
    record(Stage::AddFile);
    if inject_failure(Stage::AddFile) {
        return;
    }
    // SAFETY: The exported function contract delegates the original file
    // rmap requirements to this transition.
    unsafe { add_file(folio, page, nr_pages, vma, LEVEL_PTE) };
}

/// Adds a PMD mapping to a file-backed folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_add_file_rmap_pmd()` contract.
#[cfg(CONFIG_TRANSPARENT_HUGEPAGE)]
#[export]
unsafe extern "C" fn folio_add_file_rmap_pmd(folio: *mut Folio, page: *mut Page, vma: *mut Vma) {
    record(Stage::AddFile);
    if inject_failure(Stage::AddFile) {
        return;
    }
    // SAFETY: The exported function contract delegates the original file
    // PMD rmap requirements to this transition.
    unsafe { add_file(folio, page, hpage_pmd_nr(), vma, LEVEL_PMD) };
}

#[cfg(not(CONFIG_TRANSPARENT_HUGEPAGE))]
/// Warns that file PMD reverse-map accounting is unavailable.
///
/// # Safety
///
/// The caller must provide the original `folio_add_file_rmap_pmd()` contract.
#[export]
unsafe extern "C" fn folio_add_file_rmap_pmd(_folio: *mut Folio, _page: *mut Page, _vma: *mut Vma) {
    warn_thp_disabled();
}

/// Adds a PUD mapping to a file-backed folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_add_file_rmap_pud()` contract.
#[cfg(all(CONFIG_TRANSPARENT_HUGEPAGE, CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD))]
#[export]
unsafe extern "C" fn folio_add_file_rmap_pud(folio: *mut Folio, page: *mut Page, vma: *mut Vma) {
    record(Stage::AddFile);
    if inject_failure(Stage::AddFile) {
        return;
    }
    // SAFETY: The exported function contract delegates the original file
    // PUD rmap requirements to this transition.
    unsafe { add_file(folio, page, hpage_pud_nr(), vma, LEVEL_PUD) };
}

#[cfg(not(all(CONFIG_TRANSPARENT_HUGEPAGE, CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD)))]
/// Warns that file PUD reverse-map accounting is unavailable.
///
/// # Safety
///
/// The caller must provide the original `folio_add_file_rmap_pud()` contract.
#[export]
unsafe extern "C" fn folio_add_file_rmap_pud(_folio: *mut Folio, _page: *mut Page, _vma: *mut Vma) {
    warn_thp_disabled();
}

/// Updates mapcounts and page flags for file additions.
///
/// # Safety
///
/// The caller must satisfy the original file rmap contract.
unsafe fn add_file(
    folio: *mut Folio,
    page: *mut Page,
    nr_pages: c_int,
    vma: *mut Vma,
    level: c_int,
) {
    if test_anon(folio) {
        // SAFETY: The helper preserves the original warning-only behavior.
        unsafe { bindings::rust_helper_rmap_warn_anon(folio) };
    }
    // SAFETY: The file rmap caller contract covers this transition.
    unsafe { add_rmap(folio, page, nr_pages, vma, level) };
    if folio_nr_pages(folio) as c_int == nr_pages {
        mlock_vma_folio(folio, vma);
    }
}

/// Updates mapcounts, partial-map state, statistics, and mlock state for one
/// reverse-map removal.
///
/// # Safety
///
/// The caller must satisfy the original `folio_remove_rmap_*()` contract.
unsafe fn remove_rmap(
    folio: *mut Folio,
    page: *mut Page,
    mut nr_pages: c_int,
    vma: *mut Vma,
    level: c_int,
) {
    let mut last = 0;
    let mut nr = 0;
    let mut nr_pmdmapped = 0;
    let mut partially_mapped = false;

    sanity_check(folio, page, nr_pages, level);

    if level == LEVEL_PTE {
        if !test_large(folio) {
            nr = folio_mapcount_add_negative(folio);
        } else if cfg!(CONFIG_NO_PAGE_MAPCOUNT) {
            nr = large_sub_return(folio, nr_pages, vma);
            if nr == 0 {
                nr = large_nr_pages(folio);
            } else {
                partially_mapped = nr < large_nr_pages(folio) && entire_mapcount_read(folio) == 0;
                nr = 0;
            }
        } else {
            large_sub(folio, nr_pages, vma);
            let mut current = page;
            while nr_pages > 0 {
                last += page_mapcount_add_negative(current);
                // SAFETY: The page range belongs to the supplied folio.
                current = unsafe { current.add(1) };
                nr_pages -= 1;
            }
            if last != 0 && mapped_sub_return(folio, last) < ENTIRELY_MAPPED {
                nr = last;
            }
            partially_mapped = nr != 0 && mapped_read(folio) != 0;
        }
    } else if cfg!(CONFIG_NO_PAGE_MAPCOUNT) {
        last = entire_mapcount_add_negative(folio);
        if level == LEVEL_PMD && last != 0 {
            nr_pmdmapped = large_nr_pages(folio);
        }
        nr = large_sub_return(folio, 1, vma);
        if nr == 0 {
            nr = large_nr_pages(folio);
        } else {
            partially_mapped = last != 0 && nr < large_nr_pages(folio);
            nr = 0;
        }
    } else {
        large_sub(folio, 1, vma);
        last = entire_mapcount_add_negative(folio);
        if last != 0 {
            nr = mapped_sub_return(folio, ENTIRELY_MAPPED);
            if nr < ENTIRELY_MAPPED {
                let folio_pages = large_nr_pages(folio);
                if level == LEVEL_PMD {
                    nr_pmdmapped = folio_pages;
                }
                nr = folio_pages - nr;
                if nr < 0 {
                    nr = 0;
                }
            } else {
                nr = 0;
            }
        }
        partially_mapped = nr != 0 && nr < nr_pmdmapped;
    }

    if partially_mapped
        && test_anon(folio)
        && !test_partially_mapped(folio)
        && !is_device_private(folio)
    {
        deferred_split_folio(folio);
    }

    mod_stat(folio, -nr, -nr_pmdmapped);
    munlock_vma_folio(folio, vma);
}

#[inline]
fn entire_mapcount_read(folio: *mut Folio) -> c_int {
    // SAFETY: The caller supplies a live large folio.
    unsafe { bindings::rust_helper_rmap_entire_mapcount_read(folio) as c_int }
}

/// Removes PTE mappings from a range of a folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_remove_rmap_ptes()` contract.
#[export]
unsafe extern "C" fn folio_remove_rmap_ptes(
    folio: *mut Folio,
    page: *mut Page,
    nr_pages: c_int,
    vma: *mut Vma,
) {
    record(Stage::RemovePte);
    if inject_failure(Stage::RemovePte) {
        return;
    }
    // SAFETY: The exported function contract delegates the original rmap
    // removal requirements to this transition.
    unsafe { remove_rmap(folio, page, nr_pages, vma, LEVEL_PTE) };
}

/// Removes a PMD mapping from a folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_remove_rmap_pmd()` contract.
#[cfg(CONFIG_TRANSPARENT_HUGEPAGE)]
#[export]
unsafe extern "C" fn folio_remove_rmap_pmd(folio: *mut Folio, page: *mut Page, vma: *mut Vma) {
    record(Stage::RemovePmd);
    if inject_failure(Stage::RemovePmd) {
        return;
    }
    // SAFETY: The exported function contract delegates the original rmap
    // PMD removal requirements to this transition.
    unsafe { remove_rmap(folio, page, hpage_pmd_nr(), vma, LEVEL_PMD) };
}

#[cfg(not(CONFIG_TRANSPARENT_HUGEPAGE))]
/// Warns that PMD reverse-map accounting is unavailable.
///
/// # Safety
///
/// The caller must provide the original `folio_remove_rmap_pmd()` contract.
#[export]
unsafe extern "C" fn folio_remove_rmap_pmd(_folio: *mut Folio, _page: *mut Page, _vma: *mut Vma) {
    warn_thp_disabled();
}

/// Removes a PUD mapping from a folio.
///
/// # Safety
///
/// The caller must satisfy the original `folio_remove_rmap_pud()` contract.
#[cfg(all(CONFIG_TRANSPARENT_HUGEPAGE, CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD))]
#[export]
unsafe extern "C" fn folio_remove_rmap_pud(folio: *mut Folio, page: *mut Page, vma: *mut Vma) {
    record(Stage::RemovePud);
    if inject_failure(Stage::RemovePud) {
        return;
    }
    // SAFETY: The exported function contract delegates the original rmap
    // PUD removal requirements to this transition.
    unsafe { remove_rmap(folio, page, hpage_pud_nr(), vma, LEVEL_PUD) };
}

#[cfg(not(all(CONFIG_TRANSPARENT_HUGEPAGE, CONFIG_HAVE_ARCH_TRANSPARENT_HUGEPAGE_PUD)))]
/// Warns that PUD reverse-map accounting is unavailable.
///
/// # Safety
///
/// The caller must provide the original `folio_remove_rmap_pud()` contract.
#[export]
unsafe extern "C" fn folio_remove_rmap_pud(_folio: *mut Folio, _page: *mut Page, _vma: *mut Vma) {
    warn_thp_disabled();
}

#[cfg(CONFIG_RMAP_MAP_UNMAP_KUNIT_TEST)]
mod tests {
    use super::*;

    #[export]
    extern "C" fn rust_rmap_map_unmap_test_reset() {
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Release);
        }
        FAILURE_COUNT.store(0, Ordering::Release);
    }

    #[export]
    extern "C" fn rust_rmap_map_unmap_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |count| count.load(Ordering::Acquire))
    }

    #[export]
    extern "C" fn rust_rmap_map_unmap_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Acquire)
    }
}

const _: () = {
    assert!(STAGE_COUNT == 7);
};
