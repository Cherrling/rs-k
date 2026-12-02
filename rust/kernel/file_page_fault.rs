// SPDX-License-Identifier: GPL-2.0-only

//! Native file-backed page-fault dispatch and completion.
//!
//! Rust owns read, private COW, and shared-write policy. It also owns PTE-range
//! completion, fault-around fallback, folio lock and reference transitions,
//! mapping bounds, allocation recovery, and preallocated page-table cleanup.
//! C retains file-map callbacks, allocation, page copy, page-table primitives,
//! reverse mapping, accounting, and TLB maintenance.

use crate::bindings;
use core::ffi::{c_int, c_uint};
#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type AddressSpace = bindings::address_space;
type Fault = bindings::vm_fault_t;
type File = bindings::file;
type Folio = bindings::folio;
type Mm = bindings::mm_struct;
type Page = bindings::page;
type Vma = bindings::vm_area_struct;
type Vmf = bindings::vm_fault;

const FAULT_FLAG_WRITE: c_uint = bindings::RUST_FILE_FAULT_FLAG_WRITE;
const VM_SHARED: usize = bindings::RUST_FILE_FAULT_VM_SHARED as usize;
const VM_FAULT_OOM: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_OOM;
const VM_FAULT_SIGBUS: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_SIGBUS;
const VM_FAULT_HWPOISON: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_HWPOISON;
const VM_FAULT_NOPAGE: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_NOPAGE;
const VM_FAULT_RETRY: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_RETRY;
const VM_FAULT_FALLBACK: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_FALLBACK;
const VM_FAULT_DONE_COW: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_DONE_COW;
const VM_FAULT_ERROR: Fault = bindings::RUST_FILE_FAULT_VM_FAULT_ERROR;
const VM_FAULT_FAIL: Fault = VM_FAULT_ERROR | VM_FAULT_NOPAGE | VM_FAULT_RETRY;

#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    MissingOps = bindings::RUST_FILE_FAULT_TEST_MISSING_OPS,
    ReadAround = bindings::RUST_FILE_FAULT_TEST_READ_AROUND,
    ReadCanCall = bindings::RUST_FILE_FAULT_TEST_READ_CAN_CALL,
    ReadDoFault = bindings::RUST_FILE_FAULT_TEST_READ_DO_FAULT,
    CowCanCall = bindings::RUST_FILE_FAULT_TEST_COW_CAN_CALL,
    CowPrepare = bindings::RUST_FILE_FAULT_TEST_COW_PREPARE,
    CowAlloc = bindings::RUST_FILE_FAULT_TEST_COW_ALLOC,
    CowDoFault = bindings::RUST_FILE_FAULT_TEST_COW_DO_FAULT,
    SharedCanCall = bindings::RUST_FILE_FAULT_TEST_SHARED_CAN_CALL,
    SharedDoFault = bindings::RUST_FILE_FAULT_TEST_SHARED_DO_FAULT,
    SharedMkwrite = bindings::RUST_FILE_FAULT_TEST_SHARED_MKWRITE,
    FinishStable = bindings::RUST_FILE_FAULT_TEST_FINISH_STABLE,
    FinishPmd = bindings::RUST_FILE_FAULT_TEST_FINISH_PMD,
    FinishAlloc = bindings::RUST_FILE_FAULT_TEST_FINISH_ALLOC,
    FinishLock = bindings::RUST_FILE_FAULT_TEST_FINISH_LOCK,
    FinishChanged = bindings::RUST_FILE_FAULT_TEST_FINISH_CHANGED,
    FinishPublish = bindings::RUST_FILE_FAULT_TEST_FINISH_PUBLISH,
}

#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_FILE_FAULT_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
fn inject_failure(stage: Stage) -> bool {
    // SAFETY: The helper consumes the focused test-only failure state.
    if unsafe { bindings::rust_helper_file_fault_test_failure(stage as u32) } != 0 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn vma(vmf: *mut Vmf) -> *mut Vma {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_file_fault_vma(vmf) }
}

#[inline]
fn flags(vmf: *mut Vmf) -> c_uint {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_file_fault_flags(vmf) }
}

#[inline]
fn address(vmf: *mut Vmf) -> usize {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_file_fault_address(vmf) }
}

#[inline]
fn pgoff(vmf: *mut Vmf) -> usize {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_file_fault_pgoff(vmf) as usize }
}

#[inline]
fn vma_flags(vma: *mut Vma) -> usize {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_file_fault_vma_flags(vma) }
}

#[inline]
fn vma_has_fault(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live file-backed VMA.
    unsafe { bindings::rust_helper_file_fault_vma_has_fault(vma) }
}

#[inline]
fn vma_has_page_mkwrite(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live file-backed VMA.
    unsafe { bindings::rust_helper_file_fault_vma_has_page_mkwrite(vma) }
}

#[inline]
fn vma_file(vma: *mut Vma) -> *mut File {
    // SAFETY: The caller supplies a live file-backed VMA.
    unsafe { bindings::rust_helper_file_fault_vma_file(vma) }
}

#[inline]
fn vma_mm(vma: *mut Vma) -> *mut Mm {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_file_fault_vma_mm(vma) }
}

#[inline]
fn file_mapping(file: *mut File) -> *mut AddressSpace {
    // SAFETY: The caller supplies a live file.
    unsafe { bindings::rust_helper_file_fault_file_mapping(file) }
}

#[inline]
fn mapping_file_end(mapping: *mut AddressSpace) -> usize {
    // SAFETY: The caller supplies a live address space.
    unsafe { bindings::rust_helper_file_fault_mapping_file_end(mapping) as usize }
}

#[inline]
fn mapping_is_shmem(mapping: *mut AddressSpace) -> bool {
    // SAFETY: The caller supplies a live address space.
    unsafe { bindings::rust_helper_file_fault_mapping_is_shmem(mapping) }
}

#[inline]
fn vmf_page(vmf: *mut Vmf) -> *mut Page {
    // SAFETY: The caller supplies a fault descriptor that owns the page.
    unsafe { bindings::rust_helper_file_fault_vmf_page(vmf) }
}

#[inline]
fn vmf_cow_page(vmf: *mut Vmf) -> *mut Page {
    // SAFETY: The caller supplies a COW fault descriptor.
    unsafe { bindings::rust_helper_file_fault_vmf_cow_page(vmf) }
}

#[inline]
fn set_cow_page(vmf: *mut Vmf, folio: *mut Folio) {
    // SAFETY: The caller owns the newly allocated COW folio.
    unsafe { bindings::rust_helper_file_fault_set_cow_page(vmf, folio) };
}

#[inline]
fn page_folio(page: *mut Page) -> *mut Folio {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_file_fault_page_folio(page) }
}

#[inline]
fn folio_page(folio: *mut Folio) -> *mut Page {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_file_fault_folio_page(folio) }
}

#[inline]
fn folio_nr_pages(folio: *mut Folio) -> c_uint {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_file_fault_folio_nr_pages(folio) }
}

#[inline]
fn folio_next_index(folio: *mut Folio) -> usize {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_file_fault_folio_next_index(folio) as usize }
}

#[inline]
fn folio_page_idx(folio: *mut Folio, page: *mut Page) -> usize {
    // SAFETY: The caller supplies a page in the live folio.
    unsafe { bindings::rust_helper_file_fault_folio_page_idx(folio, page) as usize }
}

#[inline]
fn folio_pmd_mappable(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_file_fault_folio_pmd_mappable(folio) }
}

#[inline]
fn stable(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds the page-table lock for a private mapping.
    unsafe { bindings::rust_helper_file_fault_stable(vmf) }
}

#[inline]
fn folio_unlock(folio: *mut Folio) {
    // SAFETY: The caller holds the folio lock.
    unsafe { bindings::rust_helper_file_fault_folio_unlock(folio) };
}

#[inline]
fn folio_put(folio: *mut Folio) {
    // SAFETY: The caller owns a folio reference.
    unsafe { bindings::rust_helper_file_fault_folio_put(folio) };
}

#[inline]
fn folio_mark_uptodate(folio: *mut Folio) {
    // SAFETY: The caller owns the newly prepared folio.
    unsafe { bindings::rust_helper_file_fault_folio_mark_uptodate(folio) };
}

#[inline]
fn pmd_none(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the original fault locks.
    unsafe { bindings::rust_helper_file_fault_pmd_none(vmf) }
}

#[inline]
fn try_pmd(vmf: *mut Vmf, folio: *mut Folio, page: *mut Page) -> Fault {
    // SAFETY: The caller owns the fault descriptor and prepared folio.
    unsafe { bindings::rust_helper_file_fault_try_pmd(vmf, folio, page) }
}

#[inline]
fn install_pte(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the original fault locks and PMD is empty.
    unsafe { bindings::rust_helper_file_fault_install_pte(vmf) }
}

#[inline]
fn userfaultfd_armed(vma: *mut Vma) -> bool {
    // SAFETY: The caller holds a live VMA.
    unsafe { bindings::rust_helper_file_fault_userfaultfd_armed(vma) }
}

#[inline]
fn vma_start_pgoff(vma: *mut Vma) -> usize {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_file_fault_vma_start_pgoff(vma) as usize }
}

#[inline]
fn vma_pages(vma: *mut Vma) -> usize {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_file_fault_vma_pages(vma) }
}

#[inline]
fn pte_index(address: usize) -> usize {
    // SAFETY: The helper performs the original page-table index calculation.
    unsafe { bindings::rust_helper_file_fault_pte_index(address) }
}

#[inline]
fn ptrs_per_pte() -> usize {
    // SAFETY: This helper returns an architecture constant.
    unsafe { bindings::rust_helper_file_fault_ptrs_per_pte() }
}

#[inline]
fn page_size() -> usize {
    // SAFETY: This helper returns an architecture constant.
    unsafe { bindings::rust_helper_file_fault_page_size() }
}

#[inline]
fn lock_pte(vmf: *mut Vmf, addr: usize) -> bool {
    // SAFETY: The caller holds the original fault locks.
    unsafe { bindings::rust_helper_file_fault_lock_pte(vmf, addr) }
}

#[inline]
fn pte_changed(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_file_fault_pte_changed(vmf) }
}

#[inline]
fn pte_range_none(vmf: *mut Vmf, nr_pages: c_uint) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_file_fault_pte_range_none(vmf, nr_pages) }
}

#[inline]
fn pte_none(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_file_fault_pte_none(vmf) }
}

#[inline]
fn update_tlb(vmf: *mut Vmf, addr: usize) {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_file_fault_update_tlb(vmf, addr) };
}

#[inline]
fn unlock_pte(vmf: *mut Vmf) {
    // SAFETY: The caller holds a mapped page-table lock.
    unsafe { bindings::rust_helper_file_fault_unlock_pte(vmf) };
}

#[inline]
fn map_ref(folio: *mut Folio, nr_pages: c_uint) {
    // SAFETY: The caller owns the folio reference for the new mapping.
    unsafe { bindings::rust_helper_file_fault_map_ref(folio, nr_pages) };
}

#[inline]
fn set_pte_range(vmf: *mut Vmf, folio: *mut Folio, page: *mut Page, nr_pages: c_uint, addr: usize) {
    // SAFETY: The caller holds the page-table lock and prepared the folio.
    unsafe {
        bindings::rust_helper_file_fault_set_pte_range(vmf, folio, page, nr_pages, addr);
    }
}

#[inline]
fn account_map(vmf: *mut Vmf, is_cow: bool, nr_pages: c_uint) {
    // SAFETY: The caller published the mapped range.
    unsafe { bindings::rust_helper_file_fault_account_map(vmf, is_cow, nr_pages) };
}

#[inline]
fn can_call(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds the original file-fault lock contract.
    unsafe { bindings::rust_helper_file_fault_can_call(vmf) }
}

#[inline]
fn anon_prepare(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds the original COW-fault lock contract.
    unsafe { bindings::rust_helper_file_fault_anon_prepare(vmf) }
}

#[inline]
fn read_page(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds the original file-fault lock contract.
    unsafe { bindings::rust_helper_file_fault_read_page(vmf) }
}

#[inline]
fn fault_around(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds a read-fault VMA with map_pages support.
    unsafe { bindings::rust_helper_file_fault_around(vmf) }
}

#[inline]
fn should_around(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds a read-fault VMA.
    unsafe { bindings::rust_helper_file_fault_should_around(vmf) }
}

#[inline]
fn prealloc(vmf: *mut Vmf) -> *mut Folio {
    // SAFETY: The caller holds the original COW-fault lock contract.
    unsafe { bindings::rust_helper_file_fault_prealloc(vmf) }
}

#[inline]
fn copy_page(vmf: *mut Vmf, folio: *mut Folio) -> c_int {
    // SAFETY: The caller owns the COW page and source page.
    unsafe { bindings::rust_helper_file_fault_copy_page(vmf, folio) }
}

#[inline]
fn page_mkwrite(vmf: *mut Vmf, folio: *mut Folio) -> Fault {
    // SAFETY: The caller unlocked the folio and owns the fault locks.
    unsafe { bindings::rust_helper_file_fault_page_mkwrite(vmf, folio) }
}

#[inline]
fn dirty_shared(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller published the shared fault mapping.
    unsafe { bindings::rust_helper_file_fault_dirty_shared(vmf) }
}

#[inline]
fn put_page(page: *mut Page) {
    // SAFETY: The caller owns a page reference.
    unsafe { bindings::rust_helper_file_fault_put_page(page) };
}

#[inline]
fn unlock_page(page: *mut Page) {
    // SAFETY: The caller holds the page lock.
    unsafe { bindings::rust_helper_file_fault_unlock_page(page) };
}

#[inline]
fn free_prealloc(mm: *mut Mm, vmf: *mut Vmf) {
    // SAFETY: The caller owns any unused preallocated page table.
    unsafe { bindings::rust_helper_file_fault_free_prealloc(mm, vmf) };
}

/// Completes a file-backed fault after the backing page is prepared.
///
/// # Safety
///
/// The caller must provide the original `finish_fault()` lock and reference
/// ownership contract.
#[export]
unsafe extern "C" fn finish_fault(vmf: *mut Vmf) -> Fault {
    let vma = vma(vmf);
    let is_cow = flags(vmf) & FAULT_FLAG_WRITE != 0 && vma_flags(vma) & VM_SHARED == 0;
    let mut needs_fallback = false;

    loop {
        let mut addr = address(vmf);
        let mut page = if is_cow {
            vmf_cow_page(vmf)
        } else {
            vmf_page(vmf)
        };
        let folio = page_folio(page);

        record(Stage::FinishStable);
        if vma_flags(vma) & VM_SHARED == 0 {
            if inject_failure(Stage::FinishStable) {
                return VM_FAULT_SIGBUS;
            }
            let ret = stable(vmf);
            if ret != 0 {
                return ret;
            }
        }

        if !needs_fallback {
            let file = vma_file(vma);
            if !file.is_null() {
                let mapping = file_mapping(file);
                let file_end = mapping_file_end(mapping);

                needs_fallback = !mapping_is_shmem(mapping) && file_end < folio_next_index(folio);
            }
        }

        if pmd_none(vmf) {
            record(Stage::FinishPmd);
            let forced_fallback = inject_failure(Stage::FinishPmd);
            if !needs_fallback && !forced_fallback && folio_pmd_mappable(folio) {
                let ret = try_pmd(vmf, folio, page);
                if ret != VM_FAULT_FALLBACK {
                    return ret;
                }
            }

            record(Stage::FinishAlloc);
            if inject_failure(Stage::FinishAlloc) || install_pte(vmf) {
                return VM_FAULT_OOM;
            }
        }

        let mut nr_pages = folio_nr_pages(folio);
        if userfaultfd_armed(vma) || needs_fallback {
            nr_pages = 1;
        } else if nr_pages > 1 {
            let idx = folio_page_idx(folio, page);
            let vma_off = pgoff(vmf) - vma_start_pgoff(vma);
            let pte_off = pte_index(address(vmf));

            if vma_off < idx
                || vma_off + (nr_pages as usize - idx) > vma_pages(vma)
                || pte_off < idx
                || pte_off + (nr_pages as usize - idx) > ptrs_per_pte()
            {
                nr_pages = 1;
            } else {
                addr = address(vmf) - idx * page_size();
                page = folio_page(folio);
            }
        }

        record(Stage::FinishLock);
        if inject_failure(Stage::FinishLock) || !lock_pte(vmf, addr) {
            return VM_FAULT_NOPAGE;
        }

        if nr_pages == 1 {
            record(Stage::FinishChanged);
            if pte_changed(vmf) || inject_failure(Stage::FinishChanged) {
                update_tlb(vmf, addr);
                unlock_pte(vmf);
                return VM_FAULT_NOPAGE;
            }
        } else if !pte_range_none(vmf, nr_pages) {
            needs_fallback = true;
            unlock_pte(vmf);
            continue;
        }

        record(Stage::FinishPublish);
        if inject_failure(Stage::FinishPublish) {
            unlock_pte(vmf);
            return VM_FAULT_NOPAGE;
        }
        map_ref(folio, nr_pages);
        set_pte_range(vmf, folio, page, nr_pages, addr);
        account_map(vmf, is_cow, nr_pages);
        unlock_pte(vmf);
        return 0;
    }
}

/// Handles a read fault and publishes the requested page.
///
/// # Safety
///
/// `vmf` must be the original file fault descriptor and must retain the lock
/// ownership required by `do_fault()`.
unsafe fn do_read_fault(vmf: *mut Vmf) -> Fault {
    let mut ret;

    record(Stage::ReadAround);
    if inject_failure(Stage::ReadAround) {
        return VM_FAULT_SIGBUS;
    }
    if should_around(vmf) {
        ret = fault_around(vmf);
        if ret != 0 {
            return ret;
        }
    }

    record(Stage::ReadCanCall);
    if inject_failure(Stage::ReadCanCall) {
        return VM_FAULT_SIGBUS;
    }
    ret = can_call(vmf);
    if ret != 0 {
        return ret;
    }

    record(Stage::ReadDoFault);
    if inject_failure(Stage::ReadDoFault) {
        return VM_FAULT_SIGBUS;
    }
    ret = read_page(vmf);
    if ret & VM_FAULT_FAIL != 0 {
        return ret;
    }

    // SAFETY: The read path retains the lock ownership required by finish_fault().
    ret |= unsafe { finish_fault(vmf) };
    let folio = page_folio(vmf_page(vmf));
    folio_unlock(folio);
    if ret & VM_FAULT_FAIL != 0 {
        folio_put(folio);
    }
    ret
}

/// Handles a private write fault and publishes the copied page.
///
/// # Safety
///
/// `vmf` must be the original private file fault descriptor and must retain
/// the lock ownership required by `do_fault()`.
unsafe fn do_cow_fault(vmf: *mut Vmf) -> Fault {
    record(Stage::CowCanCall);
    if inject_failure(Stage::CowCanCall) {
        return VM_FAULT_OOM;
    }
    let mut ret = can_call(vmf);
    if ret == 0 {
        record(Stage::CowPrepare);
        ret = if inject_failure(Stage::CowPrepare) {
            VM_FAULT_OOM
        } else {
            anon_prepare(vmf)
        };
    }
    if ret != 0 {
        return ret;
    }

    record(Stage::CowAlloc);
    if inject_failure(Stage::CowAlloc) {
        return VM_FAULT_OOM;
    }
    let folio = prealloc(vmf);
    if folio.is_null() {
        return VM_FAULT_OOM;
    }
    set_cow_page(vmf, folio);

    record(Stage::CowDoFault);
    ret = if inject_failure(Stage::CowDoFault) {
        VM_FAULT_OOM
    } else {
        read_page(vmf)
    };
    if ret & VM_FAULT_FAIL != 0 {
        folio_put(folio);
        return ret;
    }
    if ret & VM_FAULT_DONE_COW != 0 {
        return ret;
    }

    ret = if copy_page(vmf, folio) != 0 {
        VM_FAULT_HWPOISON
    } else {
        folio_mark_uptodate(folio);
        // SAFETY: The COW path retains the lock ownership required by finish_fault().
        unsafe { finish_fault(vmf) }
    };

    unlock_page(vmf_page(vmf));
    put_page(vmf_page(vmf));
    if ret & VM_FAULT_FAIL != 0 {
        folio_put(folio);
    }
    ret
}

/// Handles a shared write fault and completes any page_mkwrite transition.
///
/// # Safety
///
/// `vmf` must be the original shared file fault descriptor and must retain the
/// lock ownership required by `do_fault()`.
unsafe fn do_shared_fault(vmf: *mut Vmf) -> Fault {
    record(Stage::SharedCanCall);
    if inject_failure(Stage::SharedCanCall) {
        return VM_FAULT_OOM;
    }
    let mut ret = can_call(vmf);
    if ret != 0 {
        return ret;
    }

    record(Stage::SharedDoFault);
    ret = if inject_failure(Stage::SharedDoFault) {
        VM_FAULT_OOM
    } else {
        read_page(vmf)
    };
    if ret & VM_FAULT_FAIL != 0 {
        return ret;
    }

    let folio = page_folio(vmf_page(vmf));
    let vma = vma(vmf);
    if vma_has_page_mkwrite(vma) {
        folio_unlock(folio);
        record(Stage::SharedMkwrite);
        let tmp = if inject_failure(Stage::SharedMkwrite) {
            VM_FAULT_SIGBUS
        } else {
            page_mkwrite(vmf, folio)
        };
        if tmp == 0 || tmp & (VM_FAULT_ERROR | VM_FAULT_NOPAGE) != 0 {
            folio_put(folio);
            return tmp;
        }
    }

    // SAFETY: The shared path retains the lock ownership required by finish_fault().
    ret |= unsafe { finish_fault(vmf) };
    if ret & VM_FAULT_FAIL != 0 {
        folio_unlock(folio);
        folio_put(folio);
        return ret;
    }

    ret | dirty_shared(vmf)
}

/// Handles a file-backed missing-page fault.
///
/// # Safety
///
/// The caller must provide the original `do_fault()` lock ownership.
#[export]
unsafe extern "C" fn do_fault(vmf: *mut Vmf) -> Fault {
    let vma = vma(vmf);
    let mm = vma_mm(vma);
    let ret;

    if !vma_has_fault(vma) {
        record(Stage::MissingOps);
        if inject_failure(Stage::MissingOps) || !lock_pte(vmf, address(vmf)) {
            ret = VM_FAULT_SIGBUS;
        } else {
            ret = if pte_none(vmf) {
                VM_FAULT_SIGBUS
            } else {
                VM_FAULT_NOPAGE
            };
            unlock_pte(vmf);
        }
    } else if flags(vmf) & FAULT_FLAG_WRITE == 0 {
        // SAFETY: vmf retains the original file-fault lock ownership.
        ret = unsafe { do_read_fault(vmf) };
    } else if vma_flags(vma) & VM_SHARED == 0 {
        // SAFETY: vmf retains the original file-fault lock ownership.
        ret = unsafe { do_cow_fault(vmf) };
    } else {
        // SAFETY: vmf retains the original file-fault lock ownership.
        ret = unsafe { do_shared_fault(vmf) };
    }

    free_prealloc(mm, vmf);
    ret
}

#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
mod tests {
    use super::*;

    #[export]
    extern "C" fn rust_file_page_fault_test_reset() {
        // SAFETY: The helper resets the focused test-only failure control.
        unsafe { bindings::rust_helper_file_fault_test_reset() };
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Release);
        }
        FAILURE_COUNT.store(0, Ordering::Release);
    }

    #[export]
    extern "C" fn rust_file_page_fault_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |count| count.load(Ordering::Acquire))
    }

    #[export]
    extern "C" fn rust_file_page_fault_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Acquire)
    }
}

#[cfg(CONFIG_FILE_PAGE_FAULT_KUNIT_TEST)]
const _: () = {
    assert!(STAGE_COUNT == 17);
};
