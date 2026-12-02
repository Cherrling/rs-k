// SPDX-License-Identifier: GPL-2.0-only

//! Native swap and migration page-fault handling.
//!
//! Rust owns swap-entry dispatch, swap device and swapcache acquisition,
//! readahead selection, folio lock and PTE revalidation order, large-folio
//! mapping policy, exclusivity and userfaultfd policy, reverse-map and
//! counter transitions, swapcache release, write-fault fallback, and all
//! rollback paths. C retains swap I/O, page-table encoding, reverse mapping,
//! page and folio lifecycles, architecture hooks, userfaultfd hooks, and the
//! complete fallback implementation.

use crate::bindings;
use core::ffi::{c_int, c_uint};
use core::mem::MaybeUninit;
use core::ptr::null_mut;
#[cfg(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Fault = bindings::vm_fault_t;
type Folio = bindings::folio;
type Page = bindings::page;
type Pte = bindings::pte_t;
type SwapInfo = bindings::swap_info_struct;
type Vma = bindings::vm_area_struct;
type Vmf = bindings::vm_fault;

const FAULT_FLAG_WRITE: c_uint = bindings::RUST_SWAP_FAULT_FLAG_WRITE;
const VM_LOCKED: usize = bindings::RUST_SWAP_FAULT_VM_LOCKED as usize;
const VM_FAULT_OOM: Fault = bindings::RUST_SWAP_FAULT_VM_FAULT_OOM;
const VM_FAULT_SIGBUS: Fault = bindings::RUST_SWAP_FAULT_VM_FAULT_SIGBUS;
const VM_FAULT_MAJOR: Fault = bindings::RUST_SWAP_FAULT_VM_FAULT_MAJOR;
const VM_FAULT_HWPOISON: Fault = bindings::RUST_SWAP_FAULT_VM_FAULT_HWPOISON;
const VM_FAULT_RETRY: Fault = bindings::RUST_SWAP_FAULT_VM_FAULT_RETRY;
const VM_FAULT_ERROR: Fault = bindings::RUST_SWAP_FAULT_VM_FAULT_ERROR;
const RMAP_EXCLUSIVE: c_int = bindings::RUST_SWAP_FAULT_RMAP_EXCLUSIVE as c_int;

#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    PteUnmap = bindings::RUST_SWAP_FAULT_TEST_PTE_UNMAP,
    Migration = bindings::RUST_SWAP_FAULT_TEST_MIGRATION,
    DeviceExclusive = bindings::RUST_SWAP_FAULT_TEST_DEVICE_EXCLUSIVE,
    DevicePrivate = bindings::RUST_SWAP_FAULT_TEST_DEVICE_PRIVATE,
    HwpoisonEntry = bindings::RUST_SWAP_FAULT_TEST_HWPOISON_ENTRY,
    Marker = bindings::RUST_SWAP_FAULT_TEST_MARKER,
    BadEntry = bindings::RUST_SWAP_FAULT_TEST_BAD_ENTRY,
    SwapDevice = bindings::RUST_SWAP_FAULT_TEST_SWAP_DEVICE,
    SwapCache = bindings::RUST_SWAP_FAULT_TEST_SWAP_CACHE,
    Swapin = bindings::RUST_SWAP_FAULT_TEST_SWAPIN,
    SwapinRetry = bindings::RUST_SWAP_FAULT_TEST_SWAPIN_RETRY,
    Major = bindings::RUST_SWAP_FAULT_TEST_MAJOR,
    FolioLock = bindings::RUST_SWAP_FAULT_TEST_FOLIO_LOCK,
    FolioMatch = bindings::RUST_SWAP_FAULT_TEST_FOLIO_MATCH,
    PageHwpoison = bindings::RUST_SWAP_FAULT_TEST_PAGE_HWPOISON,
    KsmCopy = bindings::RUST_SWAP_FAULT_TEST_KSM_COPY,
    Throttle = bindings::RUST_SWAP_FAULT_TEST_THROTTLE,
    PteRelock = bindings::RUST_SWAP_FAULT_TEST_PTE_RELOCK,
    Uptodate = bindings::RUST_SWAP_FAULT_TEST_UPTODATE,
    LargeLayout = bindings::RUST_SWAP_FAULT_TEST_LARGE_LAYOUT,
    Exclusive = bindings::RUST_SWAP_FAULT_TEST_EXCLUSIVE,
    Rmap = bindings::RUST_SWAP_FAULT_TEST_RMAP,
    Install = bindings::RUST_SWAP_FAULT_TEST_INSTALL,
    FreeSwap = bindings::RUST_SWAP_FAULT_TEST_FREE_SWAP,
    Cow = bindings::RUST_SWAP_FAULT_TEST_COW,
}

#[cfg(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SWAP_FAULT_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST)]
fn inject_failure(stage: Stage) -> bool {
    // SAFETY: The helper consumes focused test-only failure state.
    if unsafe { bindings::rust_helper_swap_fault_test_failure(stage as u32) } != 0 {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(not(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST))]
#[inline]
fn inject_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn vma(vmf: *mut Vmf) -> *mut Vma {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_vma(vmf) }
}

#[inline]
fn flags(vmf: *mut Vmf) -> c_uint {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_flags(vmf) }
}

#[inline]
fn fault_address(vmf: *mut Vmf) -> usize {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_address(vmf) }
}

#[inline]
fn vma_flags(vma: *mut Vma) -> usize {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_swap_fault_vma_flags(vma) }
}

#[inline]
fn entry(vmf: *mut Vmf) -> usize {
    // SAFETY: The caller supplies the original live fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_entry(vmf) }
}

#[inline]
fn pte_unmap_same(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller supplies the original mapped fault PTE.
    unsafe { bindings::rust_helper_swap_fault_pte_unmap_same(vmf) }
}

#[inline]
fn is_swap(entry: usize) -> bool {
    // SAFETY: The helper only inspects the encoded entry value.
    unsafe { bindings::rust_helper_swap_fault_is_swap(entry) }
}

#[inline]
fn is_migration(entry: usize) -> bool {
    // SAFETY: The helper only inspects the encoded entry value.
    unsafe { bindings::rust_helper_swap_fault_is_migration(entry) }
}

#[inline]
fn is_device_exclusive(entry: usize) -> bool {
    // SAFETY: The helper only inspects the encoded entry value.
    unsafe { bindings::rust_helper_swap_fault_is_device_exclusive(entry) }
}

#[inline]
fn is_device_private(entry: usize) -> bool {
    // SAFETY: The helper only inspects the encoded entry value.
    unsafe { bindings::rust_helper_swap_fault_is_device_private(entry) }
}

#[inline]
fn is_hwpoison(entry: usize) -> bool {
    // SAFETY: The helper only inspects the encoded entry value.
    unsafe { bindings::rust_helper_swap_fault_is_hwpoison(entry) }
}

#[inline]
fn is_marker(entry: usize) -> bool {
    // SAFETY: The helper only inspects the encoded entry value.
    unsafe { bindings::rust_helper_swap_fault_is_marker(entry) }
}

#[inline]
fn wait_migration(vmf: *mut Vmf) {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_swap_fault_wait_migration(vmf) };
}

#[inline]
fn set_page(vmf: *mut Vmf, entry: usize) {
    // SAFETY: The caller identified the entry as a device entry.
    unsafe { bindings::rust_helper_swap_fault_set_page(vmf, entry) };
}

#[inline]
fn remove_device_exclusive(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller identified a live device-exclusive entry.
    unsafe { bindings::rust_helper_swap_fault_remove_device_exclusive(vmf) }
}

#[inline]
fn vma_end_read(vma: *mut Vma) {
    // SAFETY: The caller holds a VMA read lock.
    unsafe { bindings::rust_helper_swap_fault_vma_end_read(vma) };
}

#[inline]
fn lock_pte(vmf: *mut Vmf, addr: usize) -> bool {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_swap_fault_lock_pte(vmf, addr) }
}

#[inline]
fn pte_same(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_swap_fault_pte_same(vmf) }
}

#[inline]
fn trylock_page(page: *mut Page) -> bool {
    // SAFETY: The caller supplies a live device page.
    unsafe { bindings::rust_helper_swap_fault_trylock_page(page) }
}

#[inline]
fn get_page(page: *mut Page) {
    // SAFETY: The caller holds a live device page.
    unsafe { bindings::rust_helper_swap_fault_get_page(page) };
}

#[inline]
fn migrate_device_private(vmf: *mut Vmf, page: *mut Page) -> Fault {
    // SAFETY: The caller locked the page and holds the mapped PTE lock.
    unsafe { bindings::rust_helper_swap_fault_migrate_device_private(vmf, page) }
}

#[inline]
fn wait_locked_entry(vmf: *mut Vmf, entry: usize) {
    // SAFETY: The caller holds the page-table lock for the entry.
    unsafe { bindings::rust_helper_swap_fault_wait_locked_entry(vmf, entry) };
}

#[inline]
fn handle_marker(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller identified a live PTE marker.
    unsafe { bindings::rust_helper_swap_fault_handle_marker(vmf) }
}

#[inline]
fn print_bad_pte(vmf: *mut Vmf) {
    // SAFETY: The caller supplies a live fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_print_bad_pte(vmf) };
}

#[inline]
fn get_device(entry: usize) -> *mut SwapInfo {
    // SAFETY: The caller identified a genuine swap entry.
    unsafe { bindings::rust_helper_swap_fault_get_device(entry) }
}

#[inline]
fn put_device(si: *mut SwapInfo) {
    // SAFETY: The caller owns a swap-device reference.
    unsafe { bindings::rust_helper_swap_fault_put_device(si) };
}

#[inline]
fn cache_get(entry: usize) -> *mut Folio {
    // SAFETY: The caller pinned the swap device.
    unsafe { bindings::rust_helper_swap_fault_cache_get(entry) }
}

#[inline]
fn update_readahead(folio: *mut Folio, vma: *mut Vma, address: usize) {
    // SAFETY: The caller holds a swapcache folio reference.
    unsafe { bindings::rust_helper_swap_fault_update_readahead(folio, vma, address) };
}

#[inline]
fn is_synchronous(si: *mut SwapInfo) -> bool {
    // SAFETY: The caller holds a live swap-device reference.
    unsafe { bindings::rust_helper_swap_fault_is_synchronous(si) }
}

#[inline]
fn suitable_orders(vmf: *mut Vmf) -> usize {
    // SAFETY: The caller holds the original VMA or mmap lock.
    unsafe { bindings::rust_helper_swap_fault_suitable_orders(vmf) }
}

#[inline]
fn swapin_sync(entry: usize, orders: usize, vmf: *mut Vmf) -> *mut Folio {
    // SAFETY: The caller pinned the swap device and holds the fault locks.
    unsafe { bindings::rust_helper_swap_fault_swapin_sync(entry, orders, vmf) }
}

#[inline]
fn swapin_readahead(entry: usize, vmf: *mut Vmf) -> *mut Folio {
    // SAFETY: The caller pinned the swap device and holds the fault locks.
    unsafe { bindings::rust_helper_swap_fault_swapin_readahead(entry, vmf) }
}

#[inline]
fn folio_invalid(folio: *mut Folio) -> bool {
    // SAFETY: The helper only checks the returned pointer value.
    unsafe { bindings::rust_helper_swap_fault_folio_invalid(folio) }
}

#[inline]
fn count_major(vma: *mut Vma) {
    // SAFETY: The caller holds a live anonymous VMA.
    unsafe { bindings::rust_helper_swap_fault_count_major(vma) };
}

#[inline]
fn folio_lock(folio: *mut Folio, vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller holds a swapcache folio reference.
    unsafe { bindings::rust_helper_swap_fault_folio_lock(folio, vmf) }
}

#[inline]
fn folio_file_page(folio: *mut Folio, entry: usize) -> *mut Page {
    // SAFETY: The caller holds the locked folio and a valid swap entry.
    unsafe { bindings::rust_helper_swap_fault_folio_file_page(folio, entry) }
}

#[inline]
fn folio_matches(folio: *mut Folio, entry: usize) -> bool {
    // SAFETY: The caller holds the locked folio.
    unsafe { bindings::rust_helper_swap_fault_folio_matches(folio, entry) }
}

#[inline]
fn page_hwpoison(page: *mut Page) -> bool {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_swap_fault_page_hwpoison(page) }
}

#[inline]
fn ksm_copy(folio: *mut Folio, vma: *mut Vma, address: usize) -> *mut Folio {
    // SAFETY: The caller holds the locked swapcache folio.
    unsafe { bindings::rust_helper_swap_fault_ksm_copy(folio, vma, address) }
}

#[inline]
fn folio_hwpoison_error(folio: *mut Folio) -> bool {
    // SAFETY: The helper only checks the returned pointer value.
    unsafe { bindings::rust_helper_swap_fault_folio_hwpoison_error(folio) }
}

#[inline]
fn throttle(folio: *mut Folio) {
    // SAFETY: The caller holds a live folio reference.
    unsafe { bindings::rust_helper_swap_fault_throttle(folio) };
}

#[inline]
fn folio_uptodate(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the locked folio.
    unsafe { bindings::rust_helper_swap_fault_folio_uptodate(folio) }
}

#[inline]
fn large_swapcache(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the locked folio.
    unsafe { bindings::rust_helper_swap_fault_large_swapcache(folio) }
}

#[inline]
fn large_layout(
    vmf: *mut Vmf,
    folio: *mut Folio,
    page: *mut Page,
) -> bindings::rust_swap_fault_layout {
    let mut layout = MaybeUninit::uninit();

    // SAFETY: The caller holds the PTE lock and passes a valid folio and page.
    unsafe {
        bindings::rust_helper_swap_fault_large_layout(vmf, folio, page, layout.as_mut_ptr());
        layout.assume_init()
    }
}

#[inline]
fn large_pte_match(vmf: *mut Vmf, page_idx: usize, nr_pages: c_uint) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_swap_fault_large_pte_match(vmf, page_idx, nr_pages) }
}

#[inline]
fn activate_large(vmf: *mut Vmf, page_idx: usize) {
    // SAFETY: The caller validated the complete swap-entry range.
    unsafe { bindings::rust_helper_swap_fault_activate_large(vmf, page_idx) };
}

#[inline]
fn folio_swap(folio: *mut Folio) -> usize {
    // SAFETY: The caller holds a live swapcache folio.
    unsafe { bindings::rust_helper_swap_fault_folio_swap(folio) }
}

#[inline]
fn folio_base_page(folio: *mut Folio) -> *mut Page {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_base_page(folio) }
}

#[inline]
fn folio_anon(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_anon(folio) }
}

#[inline]
fn folio_ksm(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_ksm(folio) }
}

#[inline]
fn folio_large(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_large(folio) }
}

#[inline]
fn folio_writeback(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_writeback(folio) }
}

#[inline]
fn folio_mlocked(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_mlocked(folio) }
}

#[inline]
fn folio_swapcache(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_swapcache(folio) }
}

#[inline]
fn folio_nr_pages(folio: *mut Folio) -> c_uint {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_folio_nr_pages(folio) }
}

#[inline]
fn remove_swapcache(folio: *mut Folio) {
    // SAFETY: The caller holds the locked large non-anonymous folio.
    unsafe { bindings::rust_helper_swap_fault_remove_swapcache(folio) };
}

#[inline]
fn warn_dirty(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live folio.
    unsafe { bindings::rust_helper_swap_fault_warn_dirty(folio) }
}

#[inline]
fn check_folio(folio: *mut Folio, page: *mut Page) {
    // SAFETY: The caller holds the PTE lock and a locked folio.
    unsafe { bindings::rust_helper_swap_fault_check_folio(folio, page) };
}

#[inline]
fn check_exclusive(folio: *mut Folio, entry: usize, nr_pages: c_uint) {
    // SAFETY: The caller holds the PTE lock and a locked folio.
    unsafe { bindings::rust_helper_swap_fault_check_exclusive(folio, entry, nr_pages) };
}

#[inline]
fn pte_exclusive(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the PTE lock.
    unsafe { bindings::rust_helper_swap_fault_pte_exclusive(vmf) }
}

#[inline]
fn stable_writes(si: *mut SwapInfo) -> bool {
    // SAFETY: The caller holds a live swap-device reference.
    unsafe { bindings::rust_helper_swap_fault_stable_writes(si) }
}

#[inline]
fn arch_restore(entry: usize, folio: *mut Folio) {
    // SAFETY: The caller holds the locked swapcache folio.
    unsafe { bindings::rust_helper_swap_fault_arch_restore(entry, folio) };
}

#[inline]
fn account_swapin(vma: *mut Vma, nr_pages: c_uint) {
    // SAFETY: The caller holds the page-table lock and owns publication.
    unsafe { bindings::rust_helper_swap_fault_account_swapin(vma, nr_pages) };
}

#[inline]
fn make_pte(vma: *mut Vma, page: *mut Page) -> Pte {
    // SAFETY: The caller supplies a live VMA and swapcache page.
    unsafe { bindings::rust_helper_swap_fault_make_pte(vma, page) }
}

#[inline]
fn pte_swp_soft_dirty(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the original fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_pte_swp_soft_dirty(vmf) }
}

#[inline]
fn pte_swp_uffd(vmf: *mut Vmf) -> bool {
    // SAFETY: The caller holds the original fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_pte_swp_uffd(vmf) }
}

#[inline]
fn pte_soft_dirty(pte: Pte) -> Pte {
    // SAFETY: The caller passes a valid swap-in PTE.
    unsafe { bindings::rust_helper_swap_fault_pte_soft_dirty(pte) }
}

#[inline]
fn pte_uffd(pte: Pte) -> Pte {
    // SAFETY: The caller passes a valid swap-in PTE.
    unsafe { bindings::rust_helper_swap_fault_pte_uffd(pte) }
}

#[inline]
fn pte_modify_none(pte: Pte) -> Pte {
    // SAFETY: The caller identified an RWP-restored swap entry.
    unsafe { bindings::rust_helper_swap_fault_pte_modify_none(pte) }
}

#[inline]
fn pte_write(pte: Pte, vma: *mut Vma) -> Pte {
    // SAFETY: The caller verified that the VMA permits writable mappings.
    unsafe { bindings::rust_helper_swap_fault_pte_write(pte, vma) }
}

#[inline]
fn pte_dirty(pte: Pte) -> Pte {
    // SAFETY: The caller handles a write fault.
    unsafe { bindings::rust_helper_swap_fault_pte_dirty(pte) }
}

#[inline]
fn pte_is_write(pte: Pte) -> bool {
    // SAFETY: The caller passes a valid PTE.
    unsafe { bindings::rust_helper_swap_fault_pte_is_write(pte) }
}

#[inline]
fn vma_writable(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_swap_fault_vma_writable(vma) }
}

#[inline]
fn vma_page_wp(vma: *mut Vma, pte: Pte) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_swap_fault_vma_page_wp(vma, pte) }
}

#[inline]
fn pte_needs_softdirty_wp(vma: *mut Vma, pte: Pte) -> bool {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_swap_fault_pte_needs_softdirty_wp(vma, pte) }
}

#[inline]
fn vma_rwp(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_swap_fault_vma_rwp(vma) }
}

#[inline]
fn folio_ref_add(folio: *mut Folio, nr_pages: c_uint) {
    // SAFETY: The caller owns publication of the mapped range.
    unsafe { bindings::rust_helper_swap_fault_folio_ref_add(folio, nr_pages) };
}

#[inline]
fn flush_icache(vma: *mut Vma, page: *mut Page, nr_pages: c_uint) {
    // SAFETY: The caller holds the page-table lock.
    unsafe { bindings::rust_helper_swap_fault_flush_icache(vma, page, nr_pages) };
}

#[inline]
fn set_orig_pte(vmf: *mut Vmf, pte: Pte, page_idx: usize) {
    // SAFETY: The caller has advanced all state to the base mapped page.
    unsafe { bindings::rust_helper_swap_fault_set_orig_pte(vmf, pte, page_idx) };
}

#[inline]
fn add_new_anon_rmap(folio: *mut Folio, vma: *mut Vma, address: usize) {
    // SAFETY: The caller owns the new anonymous folio mapping.
    unsafe { bindings::rust_helper_swap_fault_add_new_anon_rmap(folio, vma, address) };
}

#[inline]
fn add_lru(folio: *mut Folio, vma: *mut Vma) {
    // SAFETY: The caller owns the new anonymous folio mapping.
    unsafe { bindings::rust_helper_swap_fault_add_lru(folio, vma) };
}

#[inline]
fn put_swap(folio: *mut Folio, page: *mut Page) {
    // SAFETY: The caller owns the swapcache reference transition.
    unsafe { bindings::rust_helper_swap_fault_put_swap(folio, page) };
}

#[inline]
fn add_new_anon_rmap_flags(folio: *mut Folio, vma: *mut Vma, address: usize, flags: c_int) {
    // SAFETY: The caller owns the new anonymous folio mapping.
    unsafe { bindings::rust_helper_swap_fault_add_new_anon_rmap_flags(folio, vma, address, flags) };
}

#[inline]
fn check_new_anon(folio: *mut Folio, nr_pages: c_uint) {
    // SAFETY: The caller is about to publish the anonymous mapping.
    unsafe { bindings::rust_helper_swap_fault_check_new_anon(folio, nr_pages) };
}

#[inline]
fn add_anon_rmap_ptes(
    folio: *mut Folio,
    page: *mut Page,
    nr_pages: c_uint,
    vma: *mut Vma,
    address: usize,
    flags: c_int,
) {
    // SAFETY: The caller owns the contiguous swap mappings.
    unsafe {
        bindings::rust_helper_swap_fault_add_anon_rmap_ptes(
            folio, page, nr_pages, vma, address, flags,
        )
    };
}

#[inline]
fn check_anon_map(folio: *mut Folio, page: *mut Page, nr_pages: c_uint, pte: Pte) {
    // SAFETY: The caller is about to install the anonymous PTE range.
    unsafe { bindings::rust_helper_swap_fault_check_anon_map(folio, page, nr_pages, pte) };
}

#[inline]
fn install_ptes(vmf: *mut Vmf, pte: Pte, nr_pages: c_uint, address: usize) {
    // SAFETY: The caller completed rmap and counter transitions.
    unsafe { bindings::rust_helper_swap_fault_install_ptes(vmf, pte, nr_pages, address) };
}

#[inline]
fn swap_full(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds a live swapcache folio.
    unsafe { bindings::rust_helper_swap_fault_swap_full(folio) }
}

#[inline]
fn free_swap(folio: *mut Folio) {
    // SAFETY: The caller holds the locked swapcache folio.
    unsafe { bindings::rust_helper_swap_fault_free_swap(folio) };
}

#[inline]
fn folio_unlock(folio: *mut Folio) {
    // SAFETY: The caller owns the folio lock.
    unsafe { bindings::rust_helper_swap_fault_folio_unlock(folio) };
}

#[inline]
fn folio_put(folio: *mut Folio) {
    // SAFETY: The caller owns a folio reference.
    unsafe { bindings::rust_helper_swap_fault_folio_put(folio) };
}

#[inline]
fn cow(vmf: *mut Vmf) -> Fault {
    // SAFETY: The caller installed a non-writable anonymous PTE.
    unsafe { bindings::rust_helper_swap_fault_cow(vmf) }
}

#[inline]
fn update_mmu(vmf: *mut Vmf, pte: Pte, nr_pages: c_uint, address: usize) {
    // SAFETY: The caller installed the PTE range and holds its lock.
    unsafe { bindings::rust_helper_swap_fault_update_mmu(vmf, pte, nr_pages, address) };
}

#[inline]
fn unlock_pte(vmf: *mut Vmf) {
    // SAFETY: The caller owns the mapped page-table lock when present.
    unsafe { bindings::rust_helper_swap_fault_unlock_pte(vmf) };
}

/// Releases an optional swap-device reference.
///
/// # Safety
///
/// `si` must be null or own a reference returned by `get_swap_device()`.
unsafe fn finish_device(si: *mut SwapInfo, ret: Fault) -> Fault {
    if !si.is_null() {
        put_device(si);
    }
    ret
}

/// Releases a referenced folio and optional sibling swapcache folio.
///
/// # Safety
///
/// Each non-null folio must own a reference. `swapcache` must also be locked
/// when it differs from `folio`. `si` follows the `finish_device()` contract.
unsafe fn release_unlocked(
    folio: *mut Folio,
    swapcache: *mut Folio,
    si: *mut SwapInfo,
    ret: Fault,
) -> Fault {
    if !folio.is_null() {
        folio_put(folio);
    }
    if !swapcache.is_null() && swapcache != folio {
        folio_unlock(swapcache);
        folio_put(swapcache);
    }
    // SAFETY: The caller forwards its owned swap-device reference.
    unsafe { finish_device(si, ret) }
}

/// Releases the page-table lock, stale swapcache state, and all references.
///
/// # Safety
///
/// `vmf` must own its page-table lock when mapped. `folio` must be locked.
/// A distinct `swapcache` must remain locked. `si` follows the
/// `finish_device()` contract.
unsafe fn release_locked(
    vmf: *mut Vmf,
    folio: *mut Folio,
    swapcache: *mut Folio,
    si: *mut SwapInfo,
    ret: Fault,
) -> Fault {
    if !vmf.is_null() {
        unlock_pte(vmf);
    }
    if !folio.is_null() {
        if folio_swapcache(folio) {
            free_swap(folio);
        }
        folio_unlock(folio);
    }
    if !folio.is_null() && folio != swapcache {
        folio_unlock(swapcache);
    }
    // SAFETY: The caller forwards all owned references and lock state.
    unsafe { release_unlocked(folio, swapcache, si, ret) }
}

/// Executes one swap fault while the caller owns the original fault locks.
///
/// # Safety
///
/// `vmf` must be live and must own the VMA or mmap lock plus the original
/// mapped page table. The function consumes that lock and all acquired
/// references on every return path.
#[allow(clippy::unnecessary_safety_comment)]
unsafe fn issue_page_fault(vmf: *mut Vmf) -> Fault {
    let vma = vma(vmf);
    let mut ret = 0;
    let mut folio;
    let mut page;
    let mut si = null_mut();
    let mut exclusive = false;
    let mut rwp_restore = false;
    let mut nr_pages = 1;
    let mut page_idx = 0;
    let mut address = fault_address(vmf);
    let mut rmap_flags = 0;

    record(Stage::PteUnmap);
    let same = pte_unmap_same(vmf);
    if inject_failure(Stage::PteUnmap) || !same {
        // SAFETY: No resource has been acquired on this path.
        return unsafe { finish_device(si, ret) };
    }

    let mut entry = entry(vmf);
    if !is_swap(entry) {
        if is_migration(entry) {
            record(Stage::Migration);
            if !inject_failure(Stage::Migration) {
                wait_migration(vmf);
            }
        } else if is_device_exclusive(entry) {
            record(Stage::DeviceExclusive);
            if inject_failure(Stage::DeviceExclusive) {
                ret = VM_FAULT_SIGBUS;
            } else {
                set_page(vmf, entry);
                ret = remove_device_exclusive(vmf);
            }
        } else if is_device_private(entry) {
            record(Stage::DevicePrivate);
            if inject_failure(Stage::DevicePrivate) {
                ret = VM_FAULT_SIGBUS;
            } else if flags(vmf) & bindings::RUST_SWAP_FAULT_FLAG_VMA_LOCK != 0 {
                vma_end_read(vma);
                ret = VM_FAULT_RETRY;
            } else {
                set_page(vmf, entry);
                if !lock_pte(vmf, address) || !pte_same(vmf) {
                    // SAFETY: A mapped PTE lock is released when present.
                    unlock_pte(vmf);
                } else if trylock_page(vmf_page(vmf)) {
                    get_page(vmf_page(vmf));
                    ret = migrate_device_private(vmf, vmf_page(vmf));
                } else {
                    wait_locked_entry(vmf, entry);
                }
            }
        } else if is_hwpoison(entry) {
            record(Stage::HwpoisonEntry);
            ret = VM_FAULT_HWPOISON;
        } else if is_marker(entry) {
            record(Stage::Marker);
            ret = if inject_failure(Stage::Marker) {
                VM_FAULT_SIGBUS
            } else {
                handle_marker(vmf)
            };
        } else {
            record(Stage::BadEntry);
            print_bad_pte(vmf);
            ret = VM_FAULT_SIGBUS;
        }
        // SAFETY: This non-swap path owns no additional resources.
        // SAFETY: This path owns only the swap-device reference.
        return unsafe { finish_device(si, ret) };
    }

    record(Stage::SwapDevice);
    si = get_device(entry);
    if inject_failure(Stage::SwapDevice) || si.is_null() {
        // SAFETY: The failed device lookup owns no extra resource.
        return unsafe { finish_device(si, ret) };
    }

    record(Stage::SwapCache);
    if inject_failure(Stage::SwapCache) {
        // SAFETY: A cache lookup owns no folio on the injected path.
        // SAFETY: The injected cache path owns only the device reference.
        return unsafe { finish_device(si, ret) };
    }
    folio = cache_get(entry);
    if !folio.is_null() {
        update_readahead(folio, vma, address);
    } else {
        record(Stage::Swapin);
        if inject_failure(Stage::Swapin) {
            // SAFETY: No folio reference has been acquired.
            return unsafe { finish_device(si, ret) };
        }
        if is_synchronous(si) {
            folio = swapin_sync(entry, suitable_orders(vmf) | 1, vmf);
        } else {
            folio = swapin_readahead(entry, vmf);
        }

        if folio_invalid(folio) {
            record(Stage::SwapinRetry);
            if !inject_failure(Stage::SwapinRetry) && lock_pte(vmf, address) && pte_same(vmf) {
                ret = VM_FAULT_OOM;
            }
            // SAFETY: The failed swapin returned no valid folio reference.
            unlock_pte(vmf);
            // SAFETY: The failed swapin owns only the device reference.
            return unsafe { finish_device(si, ret) };
        }

        record(Stage::Major);
        ret = VM_FAULT_MAJOR;
        count_major(vma);
    }

    let swapcache = folio;
    record(Stage::FolioLock);
    if inject_failure(Stage::FolioLock) {
        // SAFETY: The swapcache reference is not locked yet.
        // SAFETY: The folio is referenced but not locked.
        return unsafe { release_unlocked(folio, null_mut(), si, VM_FAULT_RETRY) };
    }
    ret |= folio_lock(folio, vmf);
    if ret & VM_FAULT_RETRY != 0 {
        // SAFETY: A retrying folio lock owns only the acquired reference.
        // SAFETY: A retrying lock leaves the folio referenced but not locked.
        return unsafe { release_unlocked(folio, null_mut(), si, ret) };
    }

    page = folio_file_page(folio, entry);
    record(Stage::FolioMatch);
    if inject_failure(Stage::FolioMatch) || !folio_matches(folio, entry) {
        // SAFETY: The folio lock and all references are owned here.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, ret) };
    }

    record(Stage::PageHwpoison);
    if inject_failure(Stage::PageHwpoison) || page_hwpoison(page) {
        // SAFETY: The folio lock and all references are owned here.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, VM_FAULT_HWPOISON) };
    }

    record(Stage::KsmCopy);
    let copy = ksm_copy(folio, vma, address);
    if inject_failure(Stage::KsmCopy) || copy.is_null() {
        // SAFETY: The original swapcache folio remains locked and referenced.
        // SAFETY: The original swapcache folio remains locked.
        return unsafe { release_locked(vmf, swapcache, swapcache, si, VM_FAULT_OOM) };
    }
    if folio_hwpoison_error(copy) {
        // SAFETY: The original swapcache folio remains locked and referenced.
        // SAFETY: The original swapcache folio remains locked.
        return unsafe { release_locked(vmf, swapcache, swapcache, si, VM_FAULT_HWPOISON) };
    }
    if copy != swapcache {
        folio = copy;
        page = folio_base_page(folio);
    }

    record(Stage::Throttle);
    if inject_failure(Stage::Throttle) {
        // SAFETY: The original swapcache remains locked beside a KSM copy.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, VM_FAULT_OOM) };
    }
    throttle(folio);

    record(Stage::PteRelock);
    if inject_failure(Stage::PteRelock) {
        // SAFETY: The helper releases a mapped PTE when present.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, ret | VM_FAULT_SIGBUS) };
    }
    if !lock_pte(vmf, address) || !pte_same(vmf) {
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, ret) };
    }

    record(Stage::Uptodate);
    if inject_failure(Stage::Uptodate) || !folio_uptodate(folio) {
        // SAFETY: The caller owns the PTE lock and folio lifecycle.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, VM_FAULT_SIGBUS) };
    }

    if large_swapcache(folio) {
        record(Stage::LargeLayout);
        let layout = large_layout(vmf, folio, page);
        if !inject_failure(Stage::LargeLayout)
            && layout.start >= layout.low_bound
            && layout.end <= layout.high_bound
            && large_pte_match(vmf, layout.page_idx, layout.nr_pages)
        {
            page_idx = layout.page_idx;
            address = layout.start;
            nr_pages = layout.nr_pages;
            activate_large(vmf, page_idx);
            entry = folio_swap(folio);
            page = folio_base_page(folio);
        }
    }

    check_folio(folio, page);
    if !folio_anon(folio) && folio_large(folio) && nr_pages != folio_nr_pages(folio) {
        if !warn_dirty(folio) {
            remove_swapcache(folio);
        }
        // SAFETY: The stale large swapcache folio still owns its references.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, ret) };
    }

    record(Stage::Exclusive);
    if !folio_ksm(folio) {
        exclusive = pte_exclusive(vmf);
        if exclusive {
            check_exclusive(folio, entry, nr_pages);
        }
        if folio != swapcache {
            exclusive = true;
        } else if exclusive && folio_writeback(folio) && stable_writes(si) {
            exclusive = false;
        }
    }
    if inject_failure(Stage::Exclusive) {
        exclusive = false;
    }

    arch_restore(entry, folio);
    record(Stage::Rmap);
    if inject_failure(Stage::Rmap) {
        // SAFETY: No rmap or counter transition has started.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, VM_FAULT_HWPOISON) };
    }
    record(Stage::Install);
    if inject_failure(Stage::Install) {
        // SAFETY: No accounting or PTE publication has started.
        // SAFETY: The folio is locked and all references are owned.
        return unsafe { release_locked(vmf, folio, swapcache, si, VM_FAULT_SIGBUS) };
    }

    account_swapin(vma, nr_pages);
    let mut pte = make_pte(vma, page);
    if pte_swp_soft_dirty(vmf) {
        pte = pte_soft_dirty(pte);
    }
    if pte_swp_uffd(vmf) {
        pte = pte_uffd(pte);
    }
    if pte_swp_uffd(vmf) && vma_rwp(vma) {
        pte = pte_modify_none(pte);
        rwp_restore = true;
    }

    if exclusive {
        if !rwp_restore
            && vma_writable(vma)
            && !vma_page_wp(vma, pte)
            && !pte_needs_softdirty_wp(vma, pte)
        {
            pte = pte_write(pte, vma);
            if flags(vmf) & FAULT_FLAG_WRITE != 0 {
                pte = pte_dirty(pte);
            }
        }
        rmap_flags |= RMAP_EXCLUSIVE;
    }

    folio_ref_add(folio, nr_pages);
    flush_icache(vma, page, nr_pages);
    set_orig_pte(vmf, pte, page_idx);

    if folio != swapcache {
        add_new_anon_rmap(folio, vma, address);
        add_lru(folio, vma);
        put_swap(swapcache, null_mut());
    } else if !folio_anon(folio) {
        check_new_anon(folio, nr_pages);
        add_new_anon_rmap_flags(folio, vma, address, rmap_flags);
        put_swap(folio, null_mut());
    } else {
        check_anon_map(folio, page, nr_pages, pte);
        add_anon_rmap_ptes(folio, page, nr_pages, vma, address, rmap_flags);
        let swap_page = if nr_pages == 1 { page } else { null_mut() };
        put_swap(folio, swap_page);
    }

    install_ptes(vmf, pte, nr_pages, address);

    record(Stage::FreeSwap);
    let should_free = !inject_failure(Stage::FreeSwap)
        && folio_swapcache(folio)
        && (is_synchronous(si)
            || swap_full(folio)
            || vma_flags(vma) & VM_LOCKED != 0
            || folio_mlocked(folio)
            || (flags(vmf) & FAULT_FLAG_WRITE != 0 && exclusive));
    if should_free {
        // SAFETY: The caller holds the locked, now-mapped swapcache folio.
        free_swap(folio);
    }

    // SAFETY: The caller owns the folio lock and all acquired references.
    folio_unlock(folio);
    if folio != swapcache {
        // SAFETY: The KSM copy path retains the original locked swapcache.
        folio_unlock(swapcache);
        folio_put(swapcache);
    }

    record(Stage::Cow);
    if flags(vmf) & FAULT_FLAG_WRITE != 0 && !pte_is_write(pte) && !rwp_restore {
        if inject_failure(Stage::Cow) {
            // SAFETY: The mapping is complete and only the device ref remains.
            unlock_pte(vmf);
            // SAFETY: The mapping owns only the swap-device reference here.
            return unsafe { finish_device(si, ret) };
        }
        ret |= cow(vmf);
        if ret & VM_FAULT_ERROR != 0 {
            ret &= VM_FAULT_ERROR;
        }
        // SAFETY: do_wp_page() consumed the page-table lock.
        return unsafe { finish_device(si, ret) };
    }

    update_mmu(vmf, pte, nr_pages, address);
    // SAFETY: This path still owns the page-table lock.
    unlock_pte(vmf);
    // SAFETY: This path owns only the swap-device reference now.
    unsafe { finish_device(si, ret) }
}

fn vmf_page(vmf: *mut Vmf) -> *mut Page {
    // SAFETY: The caller set a live device page on the fault descriptor.
    unsafe { bindings::rust_helper_swap_fault_vmf_page(vmf) }
}

/// Handles a non-present swap or migration page fault.
///
/// # Safety
///
/// `vmf` must be the original live fault descriptor. The caller must hold the
/// VMA or mmap lock and must own the page table that contains `orig_pte`.
#[export]
unsafe extern "C" fn do_swap_page(vmf: *mut Vmf) -> Fault {
    // SAFETY: The exported caller provides the complete swap-fault lock
    // contract. Rust owns every subsequent resource and rollback decision.
    unsafe { issue_page_fault(vmf) }
}

#[cfg(CONFIG_SWAP_PAGE_FAULT_KUNIT_TEST)]
mod tests {
    use super::*;

    #[export]
    extern "C" fn rust_swap_page_fault_test_reset() {
        // SAFETY: The helper resets focused test-only failure control.
        unsafe { bindings::rust_helper_swap_fault_test_reset() };
        for count in &STAGE_COUNTS {
            count.store(0, Ordering::Release);
        }
        FAILURE_COUNT.store(0, Ordering::Release);
    }

    #[export]
    extern "C" fn rust_swap_page_fault_test_count(stage: c_uint) -> c_uint {
        STAGE_COUNTS
            .get(stage as usize)
            .map_or(0, |count| count.load(Ordering::Acquire))
    }

    #[export]
    extern "C" fn rust_swap_page_fault_test_failure_count() -> c_uint {
        FAILURE_COUNT.load(Ordering::Acquire)
    }
}
