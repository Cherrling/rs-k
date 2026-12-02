// SPDX-License-Identifier: GPL-2.0-only

//! Native write-protect and copy-on-write page-fault handling.
//!
//! Rust owns userfaultfd write-protect transitions, shared and private
//! mapping selection, anonymous-folio reuse, COW allocation and copy
//! rollback, PTE and reverse-map publication order, and every cleanup path.
//! C retains page, folio, VMA, and page-table layouts, allocation and copy,
//! locks, callbacks, reverse mapping, TLB maintenance, and the complete
//! fallback.

// The safe FFI wrappers below document their callers' invariants next to each
// call. Clippy sees safe wrappers and cannot model those kernel lock contracts.
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
use core::ptr::null_mut;
#[cfg(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Fault = bindings::vm_fault_t;
type Folio = bindings::folio;
type Page = bindings::page;
type Pte = bindings::pte_t;
type Vma = bindings::vm_area_struct;
type Vmf = bindings::vm_fault;

const FAULT_FLAG_UNSHARE: c_uint = bindings::RUST_WP_FAULT_FLAG_UNSHARE;
const VM_FAULT_OOM: Fault = bindings::RUST_WP_FAULT_VM_FAULT_OOM;
const VM_FAULT_HWPOISON: Fault = bindings::RUST_WP_FAULT_VM_FAULT_HWPOISON;
const VM_FAULT_SIGSEGV: Fault = bindings::RUST_WP_FAULT_VM_FAULT_SIGSEGV;
const VM_FAULT_NOPAGE: Fault = bindings::RUST_WP_FAULT_VM_FAULT_NOPAGE;
const VM_FAULT_ERROR: Fault = bindings::RUST_WP_FAULT_VM_FAULT_ERROR;
const EHWPOISON: c_int = bindings::RUST_WP_FAULT_EHWPOISON as c_int;

#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    Userfaultfd = bindings::RUST_WP_FAULT_TEST_USERFAULTFD,
    UserfaultfdClear = bindings::RUST_WP_FAULT_TEST_USERFAULTFD_CLEAR,
    TlbFlush = bindings::RUST_WP_FAULT_TEST_TLB_FLUSH,
    NormalPage = bindings::RUST_WP_FAULT_TEST_NORMAL_PAGE,
    SharedPfn = bindings::RUST_WP_FAULT_TEST_SHARED_PFN,
    PfnMkwrite = bindings::RUST_WP_FAULT_TEST_PFN_MKWRITE,
    PfnFinish = bindings::RUST_WP_FAULT_TEST_PFN_FINISH,
    SharedPage = bindings::RUST_WP_FAULT_TEST_SHARED_PAGE,
    PageMkwrite = bindings::RUST_WP_FAULT_TEST_PAGE_MKWRITE,
    SharedDirty = bindings::RUST_WP_FAULT_TEST_SHARED_DIRTY,
    ReuseCheck = bindings::RUST_WP_FAULT_TEST_REUSE_CHECK,
    Reuse = bindings::RUST_WP_FAULT_TEST_REUSE,
    Unshare = bindings::RUST_WP_FAULT_TEST_UNSHARE,
    CowReference = bindings::RUST_WP_FAULT_TEST_COW_REFERENCE,
    CowUnmap = bindings::RUST_WP_FAULT_TEST_COW_UNMAP,
    CowPrepare = bindings::RUST_WP_FAULT_TEST_COW_PREPARE,
    CowAlloc = bindings::RUST_WP_FAULT_TEST_COW_ALLOC,
    CowCopy = bindings::RUST_WP_FAULT_TEST_COW_COPY,
    CowNotifier = bindings::RUST_WP_FAULT_TEST_COW_NOTIFIER,
    CowRelock = bindings::RUST_WP_FAULT_TEST_COW_RELOCK,
    CowAccount = bindings::RUST_WP_FAULT_TEST_COW_ACCOUNT,
    CowRmap = bindings::RUST_WP_FAULT_TEST_COW_RMAP,
    CowInstall = bindings::RUST_WP_FAULT_TEST_COW_INSTALL,
    CowRelease = bindings::RUST_WP_FAULT_TEST_COW_RELEASE,
}

#[cfg(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_WP_FAULT_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST)]
fn inject_failure(stage: Stage) -> bool {
    // SAFETY: The helper consumes focused test-only failure state.
    if unsafe { bindings::rust_helper_wp_fault_test_failure(stage as u32) } != 0 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn vma(vmf: *mut Vmf) -> *mut Vma {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_wp_fault_vma(vmf) }
}

#[inline]
fn flags(vmf: *mut Vmf) -> c_uint {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_wp_fault_flags(vmf) }
}

#[inline]
fn address(vmf: *mut Vmf) -> usize {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_wp_fault_address(vmf) }
}

#[inline]
fn orig_pte(vmf: *mut Vmf) -> Pte {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_wp_fault_orig_pte(vmf) }
}

#[inline]
fn current_pte(vmf: *mut Vmf) -> Pte {
    // SAFETY: The caller holds the original mapped page-table lock.
    unsafe { bindings::rust_helper_wp_fault_current_pte(vmf) }
}

#[inline]
fn page(vmf: *mut Vmf) -> *mut Page {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_wp_fault_page(vmf) }
}

#[inline]
fn set_page(vmf: *mut Vmf, page: *mut Page) {
    // SAFETY: The caller owns the fault descriptor for this transition.
    unsafe { bindings::rust_helper_wp_fault_set_page(vmf, page) };
}

#[inline]
fn unlock_pte(vmf: *mut Vmf) {
    // SAFETY: The caller owns the mapped page-table lock when present.
    unsafe { bindings::rust_helper_wp_fault_unlock_pte(vmf) };
}

#[inline]
fn userfaultfd_pte_wp(vma: *mut Vma, pte: Pte) -> bool {
    // SAFETY: The caller supplies a live VMA and current PTE.
    unsafe { bindings::rust_helper_wp_fault_userfaultfd_pte_wp(vma, pte) }
}

#[inline]
fn userfaultfd_wp_async(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_wp_fault_userfaultfd_wp_async(vma) }
}

#[inline]
fn userfaultfd_wp(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_wp_fault_userfaultfd_wp(vma) }
}

#[inline]
fn tlb_flush_pending(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_wp_fault_tlb_flush_pending(vma) }
}

#[inline]
fn flush_tlb_page(vma: *mut Vma, address: usize) {
    // SAFETY: The caller supplies a live VMA and mapped address.
    unsafe { bindings::rust_helper_wp_fault_flush_tlb_page(vma, address) };
}

#[inline]
fn clear_uffd(vmf: *mut Vmf) {
    // SAFETY: The caller holds the mapped page-table lock.
    unsafe { bindings::rust_helper_wp_fault_clear_uffd(vmf) };
}

#[inline]
fn userfaultfd_wp_reason() -> usize {
    // SAFETY: The helper returns the current userfaultfd write-protect reason.
    unsafe { bindings::rust_helper_wp_fault_uffd_wp_reason() }
}

#[inline]
fn handle_userfault(vmf: *mut Vmf, reason: usize) -> Fault {
    // SAFETY: The caller released the page-table lock and owns the fault.
    unsafe { bindings::rust_helper_wp_fault_handle_userfault(vmf, reason) }
}

#[inline]
fn normal_page(vmf: *mut Vmf, entry: Pte) -> *mut Page {
    // SAFETY: The caller supplies a live fault descriptor and present PTE.
    unsafe { bindings::rust_helper_wp_fault_normal_page(vmf, entry) }
}

#[inline]
fn vma_shared(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_wp_fault_vma_shared(vma) }
}

#[inline]
fn is_fsdax_page(page: *mut Page) -> bool {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_wp_fault_is_fsdax_page(page) }
}

#[inline]
fn has_pfn_mkwrite(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_wp_fault_has_pfn_mkwrite(vma) }
}

#[inline]
fn has_page_mkwrite(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_wp_fault_has_page_mkwrite(vma) }
}

#[inline]
fn can_call_fault(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller released the page-table lock but owns the fault.
    unsafe { bindings::rust_helper_wp_fault_can_call_fault(vmf) }
}

#[inline]
fn pfn_mkwrite(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller released the page-table lock and owns the fault.
    unsafe { bindings::rust_helper_wp_fault_pfn_mkwrite(vmf) }
}

#[inline]
fn do_page_mkwrite(vmf: *mut Vmf, folio: *mut Folio) -> Fault {
    // SAFETY: The caller released the PTE lock and owns the source folio.
    unsafe { bindings::rust_helper_wp_fault_do_page_mkwrite(vmf, folio) }
}

#[inline]
fn finish_mkwrite(vmf: *mut Vmf, folio: *mut Folio) -> Fault {
    // SAFETY: The caller owns the fault and protected source page.
    unsafe { bindings::rust_helper_wp_fault_finish_mkwrite(vmf, folio) }
}

#[inline]
fn page_folio(page: *mut Page) -> *mut Folio {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_wp_fault_page_folio(page) }
}

#[inline]
fn folio_get(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio pointer.
    unsafe { bindings::rust_helper_wp_fault_folio_get(folio) };
}

#[inline]
fn folio_put(folio: *mut Folio) {
    // SAFETY: The caller owns a folio reference.
    unsafe { bindings::rust_helper_wp_fault_folio_put(folio) };
}

#[inline]
fn folio_lock(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_wp_fault_folio_lock(folio) };
}

#[inline]
fn folio_unlock(folio: *mut Folio) {
    // SAFETY: The caller owns the folio lock.
    unsafe { bindings::rust_helper_wp_fault_folio_unlock(folio) };
}

#[inline]
fn folio_anon(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_wp_fault_folio_anon(folio) }
}

#[inline]
fn page_exclusive(page: *mut Page) -> bool {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_wp_fault_page_exclusive(page) }
}

#[inline]
fn set_page_exclusive(page: *mut Page) {
    // SAFETY: The caller verified anonymous private ownership.
    unsafe { bindings::rust_helper_wp_fault_set_page_exclusive(page) };
}

#[inline]
fn can_reuse_anon_folio(folio: *mut Folio, vma: *mut Vma) -> bool {
    // SAFETY: The caller owns the fault and supplies a live folio and VMA.
    unsafe { bindings::rust_helper_wp_fault_can_reuse_anon_folio(folio, vma) }
}

#[inline]
fn reuse(vmf: *mut Vmf, folio: *mut Folio) {
    // SAFETY: The caller owns the mapped page-table lock and fault.
    unsafe { bindings::rust_helper_wp_fault_reuse(vmf, folio) };
}

#[inline]
fn count_ksm_cow(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_wp_fault_count_ksm_cow(folio) };
}

#[inline]
fn dirty_shared_page(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller locked the shared folio and owns the fault.
    unsafe { bindings::rust_helper_wp_fault_dirty_shared_page(vmf) }
}

#[inline]
fn delayacct_start() {
    // SAFETY: The caller starts one matched write-protect accounting span.
    unsafe { bindings::rust_helper_wp_fault_delayacct_start() };
}

#[inline]
fn delayacct_end() {
    // SAFETY: The caller ends one matched write-protect accounting span.
    unsafe { bindings::rust_helper_wp_fault_delayacct_end() };
}

#[inline]
fn anon_prepare(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller owns the fault and released the PTE lock.
    unsafe { bindings::rust_helper_wp_fault_anon_prepare(vmf) }
}

#[inline]
fn pfn_is_zero(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller supplies a present fault description.
    unsafe { bindings::rust_helper_wp_fault_pfn_is_zero(vmf) }
}

#[inline]
fn prealloc(vmf: *mut Vmf, zero: bool) -> *mut Folio {
    // SAFETY: The caller owns the fault and released the PTE lock.
    unsafe { bindings::rust_helper_wp_fault_prealloc(vmf, zero) }
}

#[inline]
fn copy_user(new_folio: *mut Folio, old_page: *mut Page, vmf: *mut Vmf) -> c_int {
    // SAFETY: The caller owns a new folio and protected old page.
    unsafe { bindings::rust_helper_wp_fault_copy_user(new_folio, old_page, vmf) }
}

#[inline]
fn copy_meta(new_folio: *mut Folio, old_page: *mut Page) {
    // SAFETY: The caller owns a copied new folio and protected old page.
    unsafe { bindings::rust_helper_wp_fault_copy_meta(new_folio, old_page) };
}

#[inline]
fn mark_uptodate(folio: *mut Folio) {
    // SAFETY: The caller owns the new folio contents.
    unsafe { bindings::rust_helper_wp_fault_mark_uptodate(folio) };
}

#[inline]
fn range_init(vmf: *mut Vmf, range: *mut bindings::mmu_notifier_range) {
    // SAFETY: The caller owns uninitialized range storage and the fault.
    unsafe { bindings::rust_helper_wp_fault_range_init(vmf, range.cast()) };
}

#[inline]
fn range_start(range: *mut bindings::mmu_notifier_range) {
    // SAFETY: The caller initialized the range and owns its lifetime.
    unsafe { bindings::rust_helper_wp_fault_range_start(range.cast()) };
}

#[inline]
fn range_end(range: *mut bindings::mmu_notifier_range) {
    // SAFETY: The caller started the range and owns its lifetime.
    unsafe { bindings::rust_helper_wp_fault_range_end(range.cast()) };
}

#[inline]
fn lock_pte(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller owns the fault and released the original PTE lock.
    unsafe { bindings::rust_helper_wp_fault_lock_pte(vmf) }
}

#[inline]
fn pte_same(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the mapped page-table lock.
    unsafe { bindings::rust_helper_wp_fault_pte_same(vmf) }
}

#[inline]
fn update_tlb(vmf: *mut Vmf) {
    // SAFETY: The caller holds the mapped page-table lock.
    unsafe { bindings::rust_helper_wp_fault_update_tlb(vmf) };
}

#[inline]
fn account_file_to_anon(vmf: *mut Vmf, old_folio: *mut Folio) {
    // SAFETY: The caller holds the PTE lock and owns the replacement.
    unsafe { bindings::rust_helper_wp_fault_account_file_to_anon(vmf, old_folio) };
}

#[inline]
fn account_zero_page(vmf: *mut Vmf) {
    // SAFETY: The caller holds the PTE lock and owns the replacement.
    unsafe { bindings::rust_helper_wp_fault_account_zero_page(vmf) };
}

#[inline]
fn rollback_account(vmf: *mut Vmf, old_folio: *mut Folio) {
    // SAFETY: The caller still holds the PTE lock and the original mapping.
    unsafe { bindings::rust_helper_wp_fault_rollback_account(vmf, old_folio) };
}

#[inline]
fn flush_cache(vmf: *mut Vmf) {
    // SAFETY: The caller holds the PTE lock and old mapping reference.
    unsafe { bindings::rust_helper_wp_fault_flush_cache(vmf) };
}

#[inline]
fn make_copy_pte(vmf: *mut Vmf, new_folio: *mut Folio, unshare: bool) -> Pte {
    // SAFETY: The caller holds the PTE lock and owns the new folio.
    unsafe { bindings::rust_helper_wp_fault_make_copy_pte(vmf, new_folio, unshare) }
}

#[inline]
fn clear_flush(vmf: *mut Vmf) {
    // SAFETY: The caller holds the PTE lock and owns the old mapping.
    unsafe { bindings::rust_helper_wp_fault_clear_flush(vmf) };
}

#[inline]
fn add_new_anon_rmap(vmf: *mut Vmf, new_folio: *mut Folio) {
    // SAFETY: The caller holds the PTE lock and owns the new folio.
    unsafe { bindings::rust_helper_wp_fault_add_new_anon_rmap(vmf, new_folio) };
}

#[inline]
fn add_lru(vmf: *mut Vmf, new_folio: *mut Folio) {
    // SAFETY: The caller holds the PTE lock and owns the new folio.
    unsafe { bindings::rust_helper_wp_fault_add_lru(vmf, new_folio) };
}

#[inline]
fn check_unshare_pte(unshare: bool, entry: Pte) -> bool {
    // SAFETY: The caller constructed the replacement PTE.
    unsafe { bindings::rust_helper_wp_fault_check_unshare_pte(unshare, entry) }
}

#[inline]
fn set_pte(vmf: *mut Vmf, entry: Pte) {
    // SAFETY: The caller holds the PTE lock and completed rmap setup.
    unsafe { bindings::rust_helper_wp_fault_set_pte(vmf, entry) };
}

#[inline]
fn update_mmu(vmf: *mut Vmf) {
    // SAFETY: The caller installed the replacement PTE under lock.
    unsafe { bindings::rust_helper_wp_fault_update_mmu(vmf) };
}

#[inline]
fn remove_rmap(vmf: *mut Vmf, old_folio: *mut Folio) {
    // SAFETY: The caller replaced the PTE and owns the old folio reference.
    unsafe { bindings::rust_helper_wp_fault_remove_rmap(vmf, old_folio) };
}

#[inline]
fn free_swap_cache(folio: *mut Folio) {
    // SAFETY: The caller replaced all mappings of the old folio.
    unsafe { bindings::rust_helper_wp_fault_free_swap_cache(folio) };
}

fn returns_error_or_nopage(ret: Fault) -> bool {
    ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE) != 0
}

/// Handles the shared PFN write-fault transition.
///
/// # Safety
///
/// `vmf` must own the original page-table lock. This function consumes the
/// lock and any callback-side state on every return path.
unsafe fn shared_pfn(vmf: *mut Vmf) -> Fault {
    let vma = vma(vmf);

    record(Stage::SharedPfn);
    if inject_failure(Stage::SharedPfn) {
        // SAFETY: The original page-table lock is still owned.
        unlock_pte(vmf);
        return 0;
    }
    if !has_pfn_mkwrite(vma) {
        // SAFETY: The caller owns the original page-table lock.
        reuse(vmf, null_mut());
        return 0;
    }

    // SAFETY: The caller owns the original page-table lock.
    unlock_pte(vmf);
    record(Stage::PfnMkwrite);
    // SAFETY: The callback path requires the page-table lock to be released.
    let ret = can_call_fault(vmf);
    if ret != 0 || inject_failure(Stage::PfnMkwrite) {
        return ret;
    }

    // SAFETY: The caller released the page-table lock and owns the fault.
    let ret = pfn_mkwrite(vmf);
    if returns_error_or_nopage(ret) {
        return ret;
    }

    record(Stage::PfnFinish);
    // SAFETY: The pfn_mkwrite callback completed for the current page.
    finish_mkwrite(vmf, null_mut())
}

/// Handles a shared mapped page write fault.
///
/// # Safety
///
/// `vmf` must own the original page-table lock and a live shared folio.
unsafe fn shared_page(vmf: *mut Vmf, folio: *mut Folio) -> Fault {
    let vma = vma(vmf);

    record(Stage::SharedPage);
    if inject_failure(Stage::SharedPage) {
        // SAFETY: The original page-table lock is still owned.
        unlock_pte(vmf);
        return 0;
    }
    // SAFETY: The caller identified a live shared folio.
    folio_get(folio);

    if has_page_mkwrite(vma) {
        // SAFETY: The callback path requires the page-table lock to be released.
        unlock_pte(vmf);
        // SAFETY: The callback path requires the page-table lock to be released.
        let mut ret = can_call_fault(vmf);
        if ret != 0 {
            // SAFETY: This path owns the extra folio reference.
            folio_put(folio);
            return ret;
        }

        record(Stage::PageMkwrite);
        if inject_failure(Stage::PageMkwrite) {
            // SAFETY: The callback path owns the extra folio reference.
            folio_put(folio);
            return 0;
        }
        // SAFETY: The caller released the PTE lock and owns the source folio.
        ret = do_page_mkwrite(vmf, folio);
        if ret == 0 || returns_error_or_nopage(ret) {
            // SAFETY: The callback path owns the extra folio reference.
            folio_put(folio);
            return ret;
        }
        // SAFETY: The caller owns the source folio and its lock.
        ret = finish_mkwrite(vmf, folio);
        if ret & (VM_FAULT_ERROR | VM_FAULT_NOPAGE) != 0 {
            // SAFETY: A failed completion still owns the source folio lock.
            folio_unlock(folio);
            // SAFETY: The callback path owns the extra folio reference.
            folio_put(folio);
            return ret;
        }
    } else {
        // SAFETY: The caller owns the original page-table lock.
        reuse(vmf, folio);
        // SAFETY: The shared mapping must hold the folio lock for dirtying.
        folio_lock(folio);
    }

    record(Stage::SharedDirty);
    // SAFETY: The caller owns the shared folio lock and reference.
    let ret = dirty_shared_page(vmf);
    // SAFETY: The dirty-page transition owns the extra folio reference.
    folio_put(folio);
    ret
}

/// Releases references owned by a copy-on-write transition.
///
/// # Safety
///
/// `copied` must be true only after the new PTE and reverse map are published.
/// The caller must own one pre-copy reference to `old_folio`. On failure, the
/// caller must also own the allocation reference to `new_folio`.
unsafe fn release_cow(old_folio: *mut Folio, new_folio: *mut Folio, copied: bool) {
    if copied {
        if !old_folio.is_null() {
            // SAFETY: The caller owns the pre-copy folio reference.
            folio_put(old_folio);
            // SAFETY: The PTE no longer references the old folio.
            free_swap_cache(old_folio);
            // SAFETY: The replaced PTE owned the second old folio reference.
            folio_put(old_folio);
        }
    } else {
        if !new_folio.is_null() {
            // SAFETY: The failed publication owns the new allocation reference.
            folio_put(new_folio);
        }
        if !old_folio.is_null() {
            // SAFETY: The caller owns the pre-copy folio reference.
            folio_put(old_folio);
        }
    }
}

/// Copies and publishes one private anonymous page.
///
/// # Safety
///
/// `vmf` must have its original page-table lock released. A live page in
/// `vmf` must have an extra reference owned by the caller.
unsafe fn copy_page(vmf: *mut Vmf) -> Fault {
    let unshare = flags(vmf) & FAULT_FLAG_UNSHARE != 0;
    let old_page = page(vmf);
    let old_folio = if old_page.is_null() {
        null_mut()
    } else {
        page_folio(old_page)
    };
    let mut new_folio = null_mut();
    let mut copied = false;
    let mut result = 0;
    let mut range = MaybeUninit::<bindings::mmu_notifier_range>::uninit();
    let range_ptr = range.as_mut_ptr();

    delayacct_start();

    record(Stage::CowPrepare);
    let ret = if inject_failure(Stage::CowPrepare) {
        VM_FAULT_OOM
    } else {
        // SAFETY: The caller released the PTE lock and owns the fault.
        anon_prepare(vmf)
    };
    if ret != 0 {
        // SAFETY: The failed preparation owns only the pre-copy reference.
        unsafe { release_cow(old_folio, null_mut(), false) };
        delayacct_end();
        return ret;
    }

    let zero = pfn_is_zero(vmf);
    record(Stage::CowAlloc);
    if !inject_failure(Stage::CowAlloc) {
        // SAFETY: Anonymous VMA preparation completed for this fault.
        new_folio = prealloc(vmf, zero);
    }
    if new_folio.is_null() {
        // SAFETY: An allocation failure owns only the pre-copy reference.
        unsafe { release_cow(old_folio, null_mut(), false) };
        delayacct_end();
        return VM_FAULT_OOM;
    }

    if !zero {
        record(Stage::CowCopy);
        let err = if inject_failure(Stage::CowCopy) {
            -1
        } else {
            // SAFETY: The caller owns the new folio and protected old page.
            copy_user(new_folio, old_page, vmf)
        };
        if err != 0 {
            // SAFETY: The failed copy owns the new folio reference.
            unsafe { release_cow(old_folio, new_folio, false) };
            delayacct_end();
            return if err == EHWPOISON {
                VM_FAULT_HWPOISON
            } else {
                0
            };
        }
        // SAFETY: Copying completed with a live source page.
        copy_meta(new_folio, old_page);
    }
    // SAFETY: The new folio contents are complete.
    mark_uptodate(new_folio);

    record(Stage::CowNotifier);
    if inject_failure(Stage::CowNotifier) {
        // SAFETY: The failed publication owns the new folio reference.
        unsafe { release_cow(old_folio, new_folio, false) };
        delayacct_end();
        return 0;
    }
    // SAFETY: The range storage is valid for this function.
    range_init(vmf, range_ptr);
    // SAFETY: The caller initialized the notifier range.
    range_start(range_ptr);

    record(Stage::CowRelock);
    let has_pte = if inject_failure(Stage::CowRelock) {
        false
    } else {
        // SAFETY: The caller released the original page-table lock.
        lock_pte(vmf)
    };
    if has_pte && pte_same(vmf) {
        record(Stage::CowAccount);
        if inject_failure(Stage::CowAccount) {
            // SAFETY: The relocked PTE remains owned by this path.
            unlock_pte(vmf);
        } else {
            if old_folio.is_null() {
                // SAFETY: The fault replaced a zero page.
                account_zero_page(vmf);
            } else if !folio_anon(old_folio) {
                // SAFETY: The fault replaced a file page with an anon folio.
                account_file_to_anon(vmf, old_folio);
            }
            // SAFETY: The caller holds the PTE lock and old mapping.
            flush_cache(vmf);
            let entry = make_copy_pte(vmf, new_folio, unshare);

            record(Stage::CowRmap);
            let valid_unshare = check_unshare_pte(unshare, entry);
            if inject_failure(Stage::CowRmap) || !valid_unshare {
                // SAFETY: No page-table or rmap transition has started.
                rollback_account(vmf, old_folio);
                // SAFETY: The caller owns the relocked PTE.
                unlock_pte(vmf);
                if !valid_unshare {
                    result = VM_FAULT_SIGSEGV;
                }
            } else {
                // SAFETY: The caller owns the relocked PTE and new folio.
                clear_flush(vmf);
                // SAFETY: The caller owns the new anonymous folio.
                add_new_anon_rmap(vmf, new_folio);
                // SAFETY: The caller owns the new anonymous folio.
                add_lru(vmf, new_folio);
                // SAFETY: The caller completed rmap setup for the new folio.
                set_pte(vmf, entry);
                // SAFETY: The replacement PTE is installed under lock.
                update_mmu(vmf);
                if !old_folio.is_null() {
                    record(Stage::CowInstall);
                    // SAFETY: The PTE replacement owns the old mapping ref.
                    remove_rmap(vmf, old_folio);
                }
                copied = true;
                // SAFETY: The caller owns the relocked PTE.
                unlock_pte(vmf);
            }
        }
    } else if has_pte {
        // SAFETY: The relocked PTE changed before publication.
        update_tlb(vmf);
        // SAFETY: The caller owns the relocked PTE.
        unlock_pte(vmf);
    }

    // SAFETY: The caller started this notifier range.
    range_end(range_ptr);
    record(Stage::CowRelease);
    // SAFETY: The copy transition owns every remaining reference.
    unsafe { release_cow(old_folio, new_folio, copied) };
    delayacct_end();
    result
}

/// Handles a present non-write PTE write or unshare fault.
///
/// # Safety
///
/// `vmf` must be live and must own the VMA or mmap lock plus the original
/// mapped page-table lock. The function consumes the page-table lock and all
/// acquired references on every return path.
#[allow(clippy::unnecessary_safety_comment)]
unsafe fn issue_write_protect(vmf: *mut Vmf) -> Fault {
    let unshare = flags(vmf) & FAULT_FLAG_UNSHARE != 0;
    let vma = vma(vmf);

    if !unshare {
        if userfaultfd_pte_wp(vma, current_pte(vmf)) {
            record(Stage::Userfaultfd);
            if inject_failure(Stage::Userfaultfd) {
                // SAFETY: The original page-table lock is still owned.
                unlock_pte(vmf);
                return 0;
            }
            if !userfaultfd_wp_async(vma) {
                // SAFETY: Userfaultfd delivery requires the PTE lock released.
                unlock_pte(vmf);
                // SAFETY: The caller released the PTE lock and owns the fault.
                return handle_userfault(vmf, userfaultfd_wp_reason());
            }

            record(Stage::UserfaultfdClear);
            if inject_failure(Stage::UserfaultfdClear) {
                // SAFETY: The original page-table lock is still owned.
                unlock_pte(vmf);
                return 0;
            }
            // SAFETY: The caller holds the original page-table lock.
            clear_uffd(vmf);
        }

        if userfaultfd_wp(vma) && tlb_flush_pending(vma) {
            record(Stage::TlbFlush);
            if inject_failure(Stage::TlbFlush) {
                // SAFETY: The original page-table lock is still owned.
                unlock_pte(vmf);
                return 0;
            }
            // SAFETY: A deferred userfaultfd flush requires an explicit flush.
            flush_tlb_page(vma, address(vmf));
        }
    }

    record(Stage::NormalPage);
    let mut page = normal_page(vmf, orig_pte(vmf));
    if inject_failure(Stage::NormalPage) {
        // SAFETY: The original page-table lock is still owned.
        unlock_pte(vmf);
        return 0;
    }
    set_page(vmf, page);
    let folio = if page.is_null() {
        null_mut()
    } else {
        page_folio(page)
    };

    if vma_shared(vma) {
        if page.is_null() || is_fsdax_page(page) {
            page = null_mut();
            set_page(vmf, page);
            // SAFETY: The caller owns the original page-table lock.
            // SAFETY: The private path selected the shared PFN transition.
            return unsafe { shared_pfn(vmf) };
        }
        // SAFETY: The caller identified a live shared mapping.
        return unsafe { shared_page(vmf, folio) };
    }

    record(Stage::ReuseCheck);
    let reusable = if inject_failure(Stage::ReuseCheck) {
        false
    } else if !folio.is_null() && folio_anon(folio) {
        page_exclusive(page) || can_reuse_anon_folio(folio, vma)
    } else {
        false
    };
    if reusable {
        record(Stage::Reuse);
        if inject_failure(Stage::Reuse) {
            // SAFETY: The original page-table lock is still owned.
            unlock_pte(vmf);
            return 0;
        }
        if !page_exclusive(page) {
            set_page_exclusive(page);
        }
        if unshare {
            record(Stage::Unshare);
            // SAFETY: The original page-table lock is still owned.
            unlock_pte(vmf);
            return 0;
        }
        // SAFETY: The caller owns the original page-table lock and folio.
        reuse(vmf, folio);
        return 0;
    }

    record(Stage::CowReference);
    if inject_failure(Stage::CowReference) {
        // SAFETY: The original page-table lock is still owned.
        unlock_pte(vmf);
        return 0;
    }
    if !folio.is_null() {
        // SAFETY: The COW path needs one reference beyond the page table.
        folio_get(folio);
    }

    record(Stage::CowUnmap);
    if inject_failure(Stage::CowUnmap) {
        if !folio.is_null() {
            // SAFETY: The failed COW path owns its extra folio reference.
            folio_put(folio);
        }
        // SAFETY: The original page-table lock is still owned.
        unlock_pte(vmf);
        return 0;
    }
    // SAFETY: Copying requires the original page-table lock released.
    unlock_pte(vmf);
    if !folio.is_null() {
        // SAFETY: The caller retained a live folio reference.
        count_ksm_cow(folio);
    }
    // SAFETY: The caller owns the pre-copy folio reference.
    unsafe { copy_page(vmf) }
}

/// Handles a present write-protected PTE.
///
/// # Safety
///
/// `vmf` must be the original live fault descriptor. The caller must hold the
/// VMA or mmap lock and must own the mapped page table that contains the PTE.
#[export]
unsafe extern "C" fn do_wp_page(vmf: *mut Vmf) -> Fault {
    // SAFETY: The exported caller provides the complete write-fault lock
    // contract. Rust owns every subsequent resource and rollback decision.
    unsafe { issue_write_protect(vmf) }
}

#[cfg(CONFIG_WRITE_PROTECT_FAULT_KUNIT_TEST)]
mod tests {
    use super::*;

    #[export]
    extern "C" fn rust_write_protect_fault_test_reset() {
        // SAFETY: The helper resets focused test-only failure control.
        unsafe { bindings::rust_helper_wp_fault_test_reset() };
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Release);
        }
        FAILURE_COUNT.store(0, Ordering::Release);
    }

    #[export]
    extern "C" fn rust_wp_fault_test_count(stage: c_uint) -> c_int {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |count| count.load(Ordering::Acquire) as c_int)
    }

    #[export]
    extern "C" fn rust_wp_fault_test_failure_count() -> c_int {
        FAILURE_COUNT.load(Ordering::Acquire) as c_int
    }
}
