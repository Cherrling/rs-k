// SPDX-License-Identifier: GPL-2.0-only

//! Native anonymous page-fault preparation and completion.
//!
//! Rust owns VMA-lock preparation, zero-page selection, page-table allocation
//! ordering, anonymous folio allocation recovery, PTE revalidation,
//! stable-address checks, userfaultfd delivery selection, PTE publication
//! order, and fault completion. C retains fault, VMA, folio, and page-table
//! layouts. C also retains anon_vma locks, allocation and charging, THP order
//! selection, PTE construction, TLB maintenance, userfaultfd callbacks,
//! counters, diagnostics, and the complete fallback implementation.

use crate::bindings;
use core::ffi::c_uint;
#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type AnonVma = bindings::anon_vma;
type Fault = bindings::vm_fault_t;
type Folio = bindings::folio;
type Mm = bindings::mm_struct;
type Vma = bindings::vm_area_struct;
type Vmf = bindings::vm_fault;

const FAULT_FLAG_WRITE: c_uint = bindings::RUST_ANON_FAULT_FLAG_WRITE;
const FAULT_FLAG_VMA_LOCK: c_uint = bindings::RUST_ANON_FAULT_FLAG_VMA_LOCK;
const VM_SHARED: usize = bindings::RUST_ANON_FAULT_VM_SHARED as usize;
const VM_FAULT_OOM: Fault = bindings::RUST_ANON_FAULT_VM_FAULT_OOM;
const VM_FAULT_SIGBUS: Fault = bindings::RUST_ANON_FAULT_VM_FAULT_SIGBUS;
const VM_FAULT_RETRY: Fault = bindings::RUST_ANON_FAULT_VM_FAULT_RETRY;

#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    Shared = bindings::RUST_ANON_FAULT_TEST_SHARED,
    PteAlloc = bindings::RUST_ANON_FAULT_TEST_PTE_ALLOC,
    ZeroLock = bindings::RUST_ANON_FAULT_TEST_ZERO_LOCK,
    ZeroChanged = bindings::RUST_ANON_FAULT_TEST_ZERO_CHANGED,
    ZeroStable = bindings::RUST_ANON_FAULT_TEST_ZERO_STABLE,
    ZeroUffd = bindings::RUST_ANON_FAULT_TEST_ZERO_UFFD,
    AnonPrepare = bindings::RUST_ANON_FAULT_TEST_ANON_PREPARE,
    Alloc = bindings::RUST_ANON_FAULT_TEST_ALLOC,
    MapLock = bindings::RUST_ANON_FAULT_TEST_MAP_LOCK,
    MapChanged = bindings::RUST_ANON_FAULT_TEST_MAP_CHANGED,
    MapStable = bindings::RUST_ANON_FAULT_TEST_MAP_STABLE,
    MapUffd = bindings::RUST_ANON_FAULT_TEST_MAP_UFFD,
    MapPublish = bindings::RUST_ANON_FAULT_TEST_MAP_PUBLISH,
    PrepareVma = bindings::RUST_ANON_FAULT_TEST_PREPARE_VMA,
    PrepareLock = bindings::RUST_ANON_FAULT_TEST_PREPARE_LOCK,
}

#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_ANON_FAULT_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
fn inject_failure(stage: Stage) -> bool {
    // SAFETY: The helper consumes the focused test-only failure state.
    if unsafe { bindings::rust_helper_anon_fault_test_failure(stage as u32) } != 0 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn vma(vmf: *mut Vmf) -> *mut Vma {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_anon_fault_vma(vmf) }
}

#[inline]
fn flags(vmf: *mut Vmf) -> c_uint {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_anon_fault_flags(vmf) }
}

#[inline]
fn address(vmf: *mut Vmf) -> usize {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_anon_fault_address(vmf) }
}

#[inline]
fn vma_anon_vma(vma: *mut Vma) -> *mut AnonVma {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_anon_fault_vma_anon_vma(vma) }
}

#[inline]
fn vma_mm(vma: *mut Vma) -> *mut Mm {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_anon_fault_vma_mm(vma) }
}

#[inline]
fn vma_flags(vma: *mut Vma) -> usize {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_anon_fault_vma_flags(vma) }
}

#[inline]
fn mmap_trylock(mm: *mut Mm) -> bool {
    // SAFETY: The caller holds the original VMA-lock fault context.
    unsafe { bindings::mmap_read_trylock(mm) }
}

#[inline]
fn mmap_unlock(vma: *mut Vma) {
    // SAFETY: This matches a successful `mmap_trylock()` on the same VMA.
    unsafe { bindings::rust_helper_anon_fault_mmap_unlock(vma) };
}

#[inline]
fn anon_vma_prepare(vma: *mut Vma) -> bool {
    // SAFETY: The caller holds the mmap lock or is preparing under the
    // original anonymous-fault contract.
    unsafe { bindings::rust_helper_anon_fault_anon_vma_prepare(vma) }
}

#[inline]
fn pte_alloc(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_anon_fault_pte_alloc(vmf) }
}

#[inline]
fn zero_page_forbidden(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the original fault locks.
    unsafe { bindings::rust_helper_anon_fault_zero_page_forbidden(vmf) }
}

#[inline]
fn lock_pte(vmf: *mut Vmf, addr: usize) -> bool {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_anon_fault_lock_pte(vmf, addr) }
}

#[inline]
fn pte_changed(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_anon_fault_pte_changed(vmf) }
}

#[inline]
fn range_changed(vmf: *mut Vmf, nr_pages: c_uint) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_anon_fault_range_changed(vmf, nr_pages) }
}

#[inline]
fn update_tlb(vmf: *mut Vmf, addr: usize) {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_anon_fault_update_tlb(vmf, addr) };
}

#[inline]
fn update_tlb_range(vmf: *mut Vmf, addr: usize, nr_pages: c_uint) {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_anon_fault_update_tlb_range(vmf, addr, nr_pages) };
}

#[inline]
fn stable(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_anon_fault_stable(vmf) }
}

#[inline]
fn userfault_missing(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_anon_fault_userfault_missing(vmf) }
}

#[inline]
fn handle_missing(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller has unmapped and unlocked the page table.
    unsafe { bindings::rust_helper_anon_fault_handle_missing(vmf) }
}

#[inline]
fn orig_pte_uffd_wp(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the original fault context.
    unsafe { bindings::rust_helper_anon_fault_orig_pte_uffd_wp(vmf) }
}

#[inline]
fn set_zero_pte(vmf: *mut Vmf, addr: usize, uffd_wp: bool) {
    // SAFETY: The caller holds the page-table lock and owns publication.
    unsafe { bindings::rust_helper_anon_fault_set_zero_pte(vmf, addr, uffd_wp) };
}

#[inline]
fn unlock(vmf: *mut Vmf) {
    // SAFETY: The caller owns a mapped page-table lock when present.
    unsafe { bindings::rust_helper_anon_fault_unlock(vmf) };
}

#[inline]
fn prepare(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_anon_fault_prepare(vmf) }
}

#[inline]
fn alloc(vmf: *mut Vmf) -> *mut Folio {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_anon_fault_alloc(vmf) }
}

#[inline]
fn alloc_retry(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies the allocator result.
    unsafe { bindings::rust_helper_anon_fault_alloc_retry(folio) }
}

#[inline]
fn nr_pages(folio: *mut Folio) -> c_uint {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_anon_fault_nr_pages(folio) }
}

#[inline]
fn align(address: usize, nr_pages: c_uint) -> usize {
    // SAFETY: The helper performs the original page-order alignment.
    unsafe { bindings::rust_helper_anon_fault_align(address, nr_pages) }
}

#[inline]
fn mark_uptodate(folio: *mut Folio) {
    // SAFETY: The caller owns the newly allocated folio.
    unsafe { bindings::rust_helper_anon_fault_mark_uptodate(folio) };
}

#[inline]
fn map_ref(folio: *mut Folio) {
    // SAFETY: The caller owns the newly allocated folio.
    unsafe { bindings::rust_helper_anon_fault_map_ref(folio) };
}

#[inline]
fn map_rmap(folio: *mut Folio, vma: *mut Vma, addr: usize) {
    // SAFETY: The caller owns the new anonymous folio and VMA lock.
    unsafe { bindings::rust_helper_anon_fault_map_rmap(folio, vma, addr) };
}

#[inline]
fn map_lru(folio: *mut Folio, vma: *mut Vma) {
    // SAFETY: The caller published the folio reverse mapping.
    unsafe { bindings::rust_helper_anon_fault_map_lru(folio, vma) };
}

#[inline]
fn publish_pte(vmf: *mut Vmf, folio: *mut Folio, addr: usize, uffd_wp: bool) {
    // SAFETY: The caller holds the page-table lock and validated the range.
    unsafe { bindings::rust_helper_anon_fault_publish_pte(vmf, folio, addr, uffd_wp) };
}

#[inline]
fn account_map(vmf: *mut Vmf, folio: *mut Folio) {
    // SAFETY: The caller published the folio and its page-table range.
    unsafe { bindings::rust_helper_anon_fault_account_map(vmf, folio) };
}

#[inline]
fn folio_put(folio: *mut Folio) {
    // SAFETY: The caller owns the allocation reference.
    unsafe { bindings::rust_helper_anon_fault_folio_put(folio) };
}

#[inline]
fn release_map_failure(vmf: *mut Vmf, folio: *mut Folio) {
    folio_put(folio);
    unlock(vmf);
}

/// Prepares a VMA for an anonymous fault.
///
/// # Safety
///
/// The caller must provide the original `__vmf_anon_prepare()` lock contract.
#[export]
unsafe extern "C" fn __vmf_anon_prepare(vmf: *mut Vmf) -> Fault {
    let vma = vma(vmf);
    let vma_lock = flags(vmf) & FAULT_FLAG_VMA_LOCK != 0;

    record(Stage::PrepareVma);
    if !vma_anon_vma(vma).is_null() {
        return 0;
    }
    if inject_failure(Stage::PrepareVma) {
        return if vma_lock {
            VM_FAULT_RETRY
        } else {
            VM_FAULT_OOM
        };
    }

    record(Stage::PrepareLock);
    if inject_failure(Stage::PrepareLock) {
        return if vma_lock {
            VM_FAULT_RETRY
        } else {
            VM_FAULT_OOM
        };
    }
    if vma_lock && !mmap_trylock(vma_mm(vma)) {
        return VM_FAULT_RETRY;
    }

    let ret = if anon_vma_prepare(vma) {
        VM_FAULT_OOM
    } else {
        0
    };
    if vma_lock {
        mmap_unlock(vma);
    }
    ret
}

/// Handles one anonymous missing-page fault.
///
/// # Safety
///
/// The caller must provide the original `do_anonymous_page()` lock ownership.
#[export]
unsafe extern "C" fn do_anonymous_page(vmf: *mut Vmf) -> Fault {
    let vma = vma(vmf);

    record(Stage::Shared);
    if vma_flags(vma) & VM_SHARED != 0 || inject_failure(Stage::Shared) {
        return VM_FAULT_SIGBUS;
    }

    record(Stage::PteAlloc);
    if inject_failure(Stage::PteAlloc) || pte_alloc(vmf) {
        return VM_FAULT_OOM;
    }

    let fault_address = address(vmf);
    if flags(vmf) & FAULT_FLAG_WRITE == 0 && !zero_page_forbidden(vmf) {
        record(Stage::ZeroLock);
        if inject_failure(Stage::ZeroLock) {
            return 0;
        }
        if !lock_pte(vmf, fault_address) {
            unlock(vmf);
            return 0;
        }

        record(Stage::ZeroChanged);
        if pte_changed(vmf) || inject_failure(Stage::ZeroChanged) {
            update_tlb(vmf, fault_address);
            unlock(vmf);
            return 0;
        }

        record(Stage::ZeroStable);
        if inject_failure(Stage::ZeroStable) {
            unlock(vmf);
            return VM_FAULT_SIGBUS;
        }
        let ret = stable(vmf);
        if ret != 0 {
            unlock(vmf);
            return ret;
        }

        record(Stage::ZeroUffd);
        if userfault_missing(vmf) {
            unlock(vmf);
            let _ = inject_failure(Stage::ZeroUffd);
            return handle_missing(vmf);
        }
        set_zero_pte(vmf, fault_address, orig_pte_uffd_wp(vmf));
        unlock(vmf);
        return 0;
    }

    record(Stage::AnonPrepare);
    if inject_failure(Stage::AnonPrepare) {
        return VM_FAULT_OOM;
    }
    let ret = prepare(vmf);
    if ret != 0 {
        return ret;
    }

    record(Stage::Alloc);
    if inject_failure(Stage::Alloc) {
        return VM_FAULT_OOM;
    }
    let folio = alloc(vmf);
    if alloc_retry(folio) {
        return 0;
    }
    if folio.is_null() {
        return VM_FAULT_OOM;
    }

    let pages = nr_pages(folio);
    let aligned = align(fault_address, pages);
    mark_uptodate(folio);

    record(Stage::MapLock);
    if inject_failure(Stage::MapLock) {
        release_map_failure(vmf, folio);
        return 0;
    }
    if !lock_pte(vmf, aligned) {
        release_map_failure(vmf, folio);
        return 0;
    }

    record(Stage::MapChanged);
    if range_changed(vmf, pages) || inject_failure(Stage::MapChanged) {
        update_tlb_range(vmf, aligned, pages);
        release_map_failure(vmf, folio);
        return 0;
    }

    record(Stage::MapStable);
    if inject_failure(Stage::MapStable) {
        release_map_failure(vmf, folio);
        return VM_FAULT_SIGBUS;
    }
    let ret = stable(vmf);
    if ret != 0 {
        release_map_failure(vmf, folio);
        return ret;
    }

    record(Stage::MapUffd);
    if userfault_missing(vmf) {
        unlock(vmf);
        folio_put(folio);
        let _ = inject_failure(Stage::MapUffd);
        return handle_missing(vmf);
    }

    record(Stage::MapPublish);
    if inject_failure(Stage::MapPublish) {
        release_map_failure(vmf, folio);
        return 0;
    }
    map_ref(folio);
    map_rmap(folio, vma, aligned);
    map_lru(folio, vma);
    publish_pte(vmf, folio, aligned, orig_pte_uffd_wp(vmf));
    account_map(vmf, folio);
    unlock(vmf);
    0
}

#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
mod tests {
    use super::*;

    #[export]
    extern "C" fn rust_anon_page_fault_test_reset() {
        // SAFETY: The helper resets the focused test-only failure control.
        unsafe { bindings::rust_helper_anon_fault_test_reset() };
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Release);
        }
        FAILURE_COUNT.store(0, Ordering::Release);
    }

    #[export]
    extern "C" fn rust_anon_page_fault_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |count| count.load(Ordering::Acquire))
    }

    #[export]
    extern "C" fn rust_anon_page_fault_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Acquire)
    }
}

#[cfg(CONFIG_ANON_PAGE_FAULT_KUNIT_TEST)]
const _: () = {
    assert!(STAGE_COUNT == 15);
};
