// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for GUP acquisition and pin release.
//!
//! Rust owns public argument validation, VMA permission decisions, mmap-lock
//! state, fault retry and partial acquisition, fast-path race detection and
//! slow fallback, long-term retry admission, and page and folio release
//! grouping. C retains page-table traversal, page faults, locking, page and
//! folio reference primitives, cache flushing, and migration primitives.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_ulong};
use core::ptr;
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
use core::sync::atomic::AtomicU64;
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use macros::export;

type Page = bindings::page;
type Folio = bindings::folio;
type Vma = bindings::vm_area_struct;
type Mm = bindings::mm_struct;
type GupFlags = u32;

const PAGE_BYTES: c_ulong = bindings::PAGE_SIZE as c_ulong;
const PAGE_SHIFT: u32 = bindings::PAGE_SHIFT;
const EFAULT: c_long = -(bindings::EFAULT as c_long);
const EINVAL: c_long = -(bindings::EINVAL as c_long);
const EINVAL_INT: c_int = EINVAL as c_int;
const ENOMEM: c_long = -(bindings::ENOMEM as c_long);
const EBUSY: c_long = -(bindings::EBUSY as c_long);
const EAGAIN: c_long = -(bindings::EAGAIN as c_long);
const EEXIST: c_long = -(bindings::EEXIST as c_long);
const EMLINK: c_long = -(bindings::EMLINK as c_long);
const EINTR: c_long = -(bindings::EINTR as c_long);
const EHWPOISON: c_long = -(bindings::EHWPOISON as c_long);
const EOVERFLOW: c_long = -(bindings::EOVERFLOW as c_long);
const EOPNOTSUPP: c_long = -(bindings::EOPNOTSUPP as c_long);
const EIO: c_long = -(bindings::EIO as c_long);

const FOLL_WRITE: GupFlags = bindings::RUST_GUP_PIN_FOLL_WRITE as GupFlags;
const FOLL_GET: GupFlags = bindings::RUST_GUP_PIN_FOLL_GET as GupFlags;
const FOLL_FORCE: GupFlags = bindings::RUST_GUP_PIN_FOLL_FORCE as GupFlags;
const FOLL_NOWAIT: GupFlags = bindings::RUST_GUP_PIN_FOLL_NOWAIT as GupFlags;
const FOLL_NOFAULT: GupFlags = bindings::RUST_GUP_PIN_FOLL_NOFAULT as GupFlags;
const FOLL_ANON: GupFlags = bindings::RUST_GUP_PIN_FOLL_ANON as GupFlags;
const FOLL_LONGTERM: GupFlags = bindings::RUST_GUP_PIN_FOLL_LONGTERM as GupFlags;
const FOLL_SPLIT_PMD: GupFlags = bindings::RUST_GUP_PIN_FOLL_SPLIT_PMD as GupFlags;
const FOLL_PCI_P2PDMA: GupFlags = bindings::RUST_GUP_PIN_FOLL_PCI_P2PDMA as GupFlags;
const FOLL_INTERRUPTIBLE: GupFlags = bindings::RUST_GUP_PIN_FOLL_INTERRUPTIBLE as GupFlags;
const FOLL_HONOR_NUMA_FAULT: GupFlags = bindings::RUST_GUP_PIN_FOLL_HONOR_NUMA_FAULT as GupFlags;
const FOLL_TOUCH: GupFlags = bindings::RUST_GUP_PIN_FOLL_TOUCH as GupFlags;
const FOLL_TRIED: GupFlags = bindings::RUST_GUP_PIN_FOLL_TRIED as GupFlags;
const FOLL_REMOTE: GupFlags = bindings::RUST_GUP_PIN_FOLL_REMOTE as GupFlags;
const FOLL_PIN: GupFlags = bindings::RUST_GUP_PIN_FOLL_PIN as GupFlags;
const FOLL_FAST_ONLY: GupFlags = bindings::RUST_GUP_PIN_FOLL_FAST_ONLY as GupFlags;
const FOLL_UNLOCKABLE: GupFlags = bindings::RUST_GUP_PIN_FOLL_UNLOCKABLE as GupFlags;
const FOLL_MADV_POPULATE: GupFlags = bindings::RUST_GUP_PIN_FOLL_MADV_POPULATE as GupFlags;

const INTERNAL_GUP_FLAGS: GupFlags = FOLL_TOUCH
    | FOLL_TRIED
    | FOLL_REMOTE
    | FOLL_PIN
    | FOLL_FAST_ONLY
    | FOLL_UNLOCKABLE
    | FOLL_MADV_POPULATE;
const FAST_ALLOWED_FLAGS: GupFlags = FOLL_WRITE
    | FOLL_LONGTERM
    | FOLL_FORCE
    | FOLL_PIN
    | FOLL_GET
    | FOLL_FAST_ONLY
    | FOLL_NOFAULT
    | FOLL_PCI_P2PDMA
    | FOLL_HONOR_NUMA_FAULT;
const FAULT_FLAG_WRITE: u32 = bindings::fault_flag_FAULT_FLAG_WRITE;
const FAULT_FLAG_REMOTE: u32 = bindings::fault_flag_FAULT_FLAG_REMOTE;
const FAULT_FLAG_ALLOW_RETRY: u32 = bindings::fault_flag_FAULT_FLAG_ALLOW_RETRY;
const FAULT_FLAG_KILLABLE: u32 = bindings::fault_flag_FAULT_FLAG_KILLABLE;
const FAULT_FLAG_INTERRUPTIBLE: u32 = bindings::fault_flag_FAULT_FLAG_INTERRUPTIBLE;
const FAULT_FLAG_RETRY_NOWAIT: u32 = bindings::fault_flag_FAULT_FLAG_RETRY_NOWAIT;
const FAULT_FLAG_TRIED: u32 = bindings::fault_flag_FAULT_FLAG_TRIED;
const FAULT_FLAG_UNSHARE: u32 = bindings::fault_flag_FAULT_FLAG_UNSHARE;
const VM_FAULT_COMPLETED: u32 = bindings::vm_fault_reason_VM_FAULT_COMPLETED;
const VM_FAULT_ERROR: u32 = bindings::vm_fault_reason_VM_FAULT_OOM
    | bindings::vm_fault_reason_VM_FAULT_SIGBUS
    | bindings::vm_fault_reason_VM_FAULT_SIGSEGV
    | bindings::vm_fault_reason_VM_FAULT_HWPOISON
    | bindings::vm_fault_reason_VM_FAULT_HWPOISON_LARGE
    | bindings::vm_fault_reason_VM_FAULT_FALLBACK;
const VM_FAULT_RETRY: u32 = bindings::vm_fault_reason_VM_FAULT_RETRY;
const VM_IO: bindings::vm_flags_t = bindings::VM_IO;
const VM_PFNMAP: bindings::vm_flags_t = bindings::VM_PFNMAP;
const VM_WRITE: bindings::vm_flags_t = bindings::VM_WRITE;
const VM_READ: bindings::vm_flags_t = bindings::VM_READ;
const VM_MAYREAD: bindings::vm_flags_t = bindings::VM_MAYREAD;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    UnpinPage = 1,
    UnpinDirty = 2,
    UnpinRangeDirty = 3,
    UnpinPages = 4,
    UnpinFolio = 5,
    GetRemote = 6,
    Get = 7,
    GetUnlocked = 8,
    GetFastOnly = 9,
    GetFast = 10,
    PinFast = 11,
    PinRemote = 12,
    Pin = 13,
    PinUnlocked = 14,
}

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Acquired = 1,
    Rollback = 2,
    Complete = 3,
}

#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 14;
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
static FAIL_AFTER_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
static FAIL_AFTER_REMAINING: AtomicI32 = AtomicI32::new(-1);
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
static TEST_ABORT: AtomicU64 = AtomicU64::new(0);

#[inline]
fn record(entry: Entry, stage: Stage) {
    #[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_GUP_PIN_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn enter(entry: Entry) -> bool {
    record(entry, Stage::Entry);
    #[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    false
}

#[inline]
fn leave(entry: Entry) {
    record(entry, Stage::Complete);
}

#[inline]
fn inject_after(entry: Entry, progress: c_ulong) -> bool {
    #[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
    {
        if FAIL_AFTER_ENTRY.load(Ordering::Relaxed) != entry as u32 {
            return false;
        }
        let remaining = FAIL_AFTER_REMAINING.load(Ordering::Relaxed);
        if remaining < 0 || progress < remaining as c_ulong {
            return false;
        }
        if FAIL_AFTER_REMAINING
            .compare_exchange(remaining, -1, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            TEST_ABORT.store(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_GUP_PIN_STATE_KUNIT_TEST))]
    let _ = (entry, progress);
    false
}

#[inline]
fn test_abort() -> c_long {
    #[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
    {
        if TEST_ABORT.swap(0, Ordering::Relaxed) != 0 {
            return EIO;
        }
    }
    0
}

#[inline]
fn untagged_addr(addr: c_ulong) -> c_ulong {
    // SAFETY: The helper only applies the architecture address-tag mask.
    unsafe { bindings::rust_helper_gup_pin_untagged_addr(addr) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn untagged_addr_remote(mm: *mut Mm, addr: c_ulong) -> c_ulong {
    // SAFETY: The caller supplies the target mm and user address.
    unsafe { bindings::rust_helper_gup_pin_untagged_addr_remote(mm, addr) }
}

#[inline]
fn current_mm() -> *mut Mm {
    // SAFETY: The helper reads current->mm.
    unsafe { bindings::rust_helper_gup_pin_current_mm() }
}

#[inline]
fn fatal_signal_pending() -> bool {
    // SAFETY: The helper reads the current task signal state.
    unsafe { bindings::rust_helper_gup_pin_fatal_signal_pending() }
}

#[inline]
fn signal_pending() -> bool {
    // SAFETY: The helper reads the current task signal state.
    unsafe { bindings::rust_helper_gup_pin_signal_pending() }
}

#[inline]
fn cond_resched() {
    // SAFETY: This is the standard kernel reschedule point.
    unsafe { bindings::rust_helper_gup_pin_cond_resched() }
}

#[inline]
fn warn_once(condition: bool) -> bool {
    // SAFETY: The helper only records the diagnostic when the condition is true.
    unsafe { bindings::rust_helper_gup_pin_warn_on_once(condition) }
}

#[inline]
fn vm_warn_once(condition: bool) -> bool {
    // SAFETY: The helper only records the diagnostic when the condition is true.
    unsafe { bindings::rust_helper_gup_pin_vm_warn_on_once(condition) }
}

#[inline]
fn bug_on(condition: bool) {
    // SAFETY: The helper preserves a fatal kernel invariant check.
    unsafe { bindings::rust_helper_gup_pin_bug_on(condition) }
}

#[inline]
fn is_err_value(value: c_ulong) -> bool {
    // SAFETY: The helper evaluates IS_ERR_VALUE without dereferencing.
    unsafe { bindings::rust_helper_gup_pin_is_err_value(value) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_lookup(mm: *mut Mm, addr: c_ulong) -> *mut Vma {
    // SAFETY: The caller holds the mapping lock protecting mm.
    unsafe { bindings::rust_helper_gup_pin_vma_lookup(mm, addr) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn madv_vma_lookup(mm: *mut Mm, addr: c_ulong) -> *mut Vma {
    // SAFETY: The caller holds the mapping lock protecting mm.
    unsafe { bindings::rust_helper_gup_pin_madv_vma_lookup(mm, addr) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_end(vma: *mut Vma) -> c_ulong {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_end(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_flags(vma: *mut Vma) -> bindings::vm_flags_t {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_flags(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_is_anonymous(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_is_anonymous(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_is_fsdax(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_is_fsdax(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_is_hugetlb(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_is_hugetlb(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_is_secretmem(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_is_secretmem(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_needs_dirty_tracking(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_needs_dirty_tracking(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vma_is_cow(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_is_cow(vma) }
}

#[inline]
/// # Safety
///
/// `vma` must be live and protected by the mapping lock.
unsafe fn vma_is_shadow_stack(vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live, protected VMA.
    unsafe { bindings::rust_helper_gup_pin_vma_is_shadow_stack(vma) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn arch_vma_access_permitted(
    vma: *mut Vma,
    write: bool,
    execute: bool,
    foreign: bool,
) -> bool {
    // SAFETY: The caller supplies a live VMA and valid access attributes.
    unsafe { bindings::rust_helper_gup_pin_arch_vma_access_permitted(vma, write, execute, foreign) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn in_gate_area(mm: *mut Mm, addr: c_ulong) -> bool {
    // SAFETY: The caller supplies the target mm and user address.
    unsafe { bindings::rust_helper_gup_pin_in_gate_area(mm, addr) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn get_gate_page(
    mm: *mut Mm,
    addr: c_ulong,
    flags: GupFlags,
    vma: *mut *mut Vma,
    page: *mut *mut Page,
) -> c_int {
    // SAFETY: All output pointers are valid for this lookup.
    unsafe { bindings::rust_helper_gup_pin_get_gate_page(mm, addr, flags, vma, page) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn mmap_read_lock_killable(mm: *mut Mm) -> c_int {
    // SAFETY: The caller manages the mmap lock state.
    unsafe { bindings::rust_helper_gup_pin_mmap_read_lock_killable(mm) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn mmap_read_unlock(mm: *mut Mm) {
    // SAFETY: The caller owns the matching mmap read lock.
    unsafe { bindings::rust_helper_gup_pin_mmap_read_unlock(mm) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn mmap_assert_locked(mm: *const Mm) {
    // SAFETY: The helper only performs a lock-state assertion.
    unsafe { bindings::rust_helper_gup_pin_mmap_assert_locked(mm) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn mm_set_has_pinned(mm: *mut Mm) {
    // SAFETY: The caller supplies the target mm.
    unsafe { bindings::rust_helper_gup_pin_mm_set_has_pinned(mm) }
}

#[inline]
fn memalloc_pin_save() -> u32 {
    // SAFETY: The helper saves the current task allocation state.
    unsafe { bindings::rust_helper_gup_pin_memalloc_pin_save() }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn memalloc_pin_restore(flags: u32) {
    // SAFETY: `flags` came from the matching save helper in this task.
    unsafe { bindings::rust_helper_gup_pin_memalloc_pin_restore(flags) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn might_lock_mmap(mm: *mut Mm) {
    // SAFETY: The helper only records lockdep dependency state.
    unsafe { bindings::rust_helper_gup_pin_might_lock_mmap(mm) }
}

#[inline]
fn task_size_max() -> c_ulong {
    // SAFETY: The helper returns the architecture address limit.
    unsafe { bindings::rust_helper_gup_pin_task_size_max() }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn follow_page(
    vma: *mut Vma,
    addr: c_ulong,
    flags: GupFlags,
    page_mask: *mut c_ulong,
) -> *mut Page {
    // SAFETY: The caller holds the mapping lock and supplies live objects.
    unsafe { bindings::rust_helper_gup_pin_follow_page(vma, addr, flags, page_mask) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn handle_mm_fault(vma: *mut Vma, addr: c_ulong, flags: u32) -> u32 {
    // SAFETY: The caller holds the mapping lock and supplies a live VMA.
    unsafe { bindings::rust_helper_gup_pin_handle_mm_fault(vma, addr, flags) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn vm_fault_to_errno(fault: u32, flags: GupFlags) -> c_int {
    // SAFETY: The helper only translates a fault result.
    unsafe { bindings::rust_helper_gup_pin_vm_fault_to_errno(fault, flags) }
}

#[inline]
fn page_error_code(page: *const Page) -> c_long {
    // SAFETY: The helper only decodes an ERR_PTR-like page result.
    unsafe { bindings::rust_helper_gup_pin_page_error_code(page) as c_long }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn try_grab_folio(folio: *mut Folio, refs: c_int, flags: GupFlags) -> c_int {
    // SAFETY: The caller supplies a stable folio and valid reference count.
    unsafe { bindings::rust_helper_gup_pin_try_grab_folio(folio, refs, flags) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn put_folio(folio: *mut Folio, refs: c_int, flags: GupFlags) {
    // SAFETY: The caller owns the corresponding references on the folio.
    unsafe { bindings::rust_helper_gup_pin_put_folio(folio, refs, flags) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn page_folio(page: *mut Page) -> *mut Folio {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_gup_pin_page_folio(page) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn flush_page(vma: *mut Vma, page: *mut Page, addr: c_ulong) {
    // SAFETY: The caller supplies a protected VMA and acquired page.
    unsafe { bindings::rust_helper_gup_pin_flush_page(vma, page, addr) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn migrate_longterm(nr_pages: c_ulong, pages: *mut *mut Page) -> c_long {
    // SAFETY: The caller supplies pinned pages from the current mm.
    unsafe { bindings::rust_helper_gup_pin_migrate_longterm(nr_pages, pages) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn fast_seq_begin(mm: *mut Mm, seq: *mut u32) -> bool {
    // SAFETY: The caller supplies the target mm and a valid sequence slot.
    unsafe { bindings::rust_helper_gup_pin_gup_fast_seq_begin(mm, seq) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn fast_seq_retry(mm: *mut Mm, seq: u32) -> bool {
    // SAFETY: `seq` came from the matching begin helper for this mm.
    unsafe { bindings::rust_helper_gup_pin_gup_fast_seq_retry(mm, seq) }
}

#[inline]
fn local_irq_save() -> c_ulong {
    // SAFETY: The caller restores interrupts with the returned flags.
    unsafe { bindings::rust_helper_gup_pin_local_irq_save() }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn local_irq_restore(flags: c_ulong) {
    // SAFETY: `flags` came from the matching save helper on this CPU.
    unsafe { bindings::rust_helper_gup_pin_local_irq_restore(flags) }
}

#[inline]
fn fast_permitted(start: c_ulong, end: c_ulong) -> bool {
    // SAFETY: The helper only evaluates the architecture address rule.
    unsafe { bindings::rust_helper_gup_pin_fast_permitted(start, end) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn fast_walk(
    start: c_ulong,
    end: c_ulong,
    flags: GupFlags,
    pages: *mut *mut Page,
    nr: *mut c_int,
) {
    // SAFETY: The caller holds interrupts disabled around the walker.
    unsafe { bindings::rust_helper_gup_pin_fast_walk(start, end, flags, pages, nr) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn sanity_check_pages(pages: *mut *mut Page, npages: c_ulong) {
    // SAFETY: The caller supplies its pinned page array.
    unsafe { bindings::rust_helper_gup_pin_sanity_check_pages(pages, npages) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn folio_is_dirty(folio: *const Folio) -> bool {
    // SAFETY: The caller holds a stable folio reference.
    unsafe { bindings::rust_helper_gup_pin_folio_is_dirty(folio) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn folio_lock_mark_dirty_unlock(folio: *mut Folio) {
    // SAFETY: The caller holds reference and write permissions for dirtying.
    unsafe { bindings::rust_helper_gup_pin_folio_lock_mark_dirty_unlock(folio) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn range_folio(
    page: *mut Page,
    npages: c_ulong,
    index: c_ulong,
    ntails: *mut u32,
) -> *mut Folio {
    // SAFETY: The caller supplies its contiguous pinned page range.
    unsafe { bindings::rust_helper_gup_pin_range_folio(page, npages, index, ntails) }
}

#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn page_range_contiguous(page: *mut Page, npages: c_ulong) -> bool {
    // SAFETY: The helper only inspects the supplied page range.
    unsafe { bindings::rust_helper_gup_pin_page_range_contiguous(page, npages) }
}

/// Validate public GUP arguments and add the flags required by the entry.
///
/// # Safety
///
/// `pages` and `locked` must satisfy the corresponding public GUP contract.
unsafe fn is_valid_gup_args(
    pages: *mut *mut Page,
    locked: *mut c_int,
    gup_flags: &mut GupFlags,
    to_set: GupFlags,
) -> bool {
    let mut flags = *gup_flags;

    if warn_once(flags & INTERNAL_GUP_FLAGS != 0) {
        return false;
    }

    flags |= to_set;
    if !locked.is_null() {
        // SAFETY: Non-null `locked` points to the caller's lock-state int.
        if unsafe { locked.read() } != 1 {
            warn_once(true);
            return false;
        }
        flags |= FOLL_UNLOCKABLE;
    }

    if warn_once((flags & (FOLL_PIN | FOLL_GET)) == (FOLL_PIN | FOLL_GET)) {
        return false;
    }

    if warn_once(flags & FOLL_PIN == 0 && flags & FOLL_LONGTERM != 0) {
        return false;
    }

    if warn_once(flags & (FOLL_GET | FOLL_PIN) != 0 && pages.is_null()) {
        return false;
    }

    if warn_once(flags & FOLL_LONGTERM != 0 && flags & FOLL_PCI_P2PDMA != 0) {
        return false;
    }

    *gup_flags = flags;
    true
}

/// Decide whether a writable file mapping is valid for this GUP call.
///
/// # Safety
///
/// `vma` must be live and protected by the mapping lock.
unsafe fn writable_file_mapping_allowed(vma: *mut Vma, flags: GupFlags) -> bool {
    if flags & (FOLL_PIN | FOLL_LONGTERM) != (FOLL_PIN | FOLL_LONGTERM) {
        return true;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    !unsafe { vma_needs_dirty_tracking(vma) }
}

/// Validate VMA access and GUP mode flags.
///
/// # Safety
///
/// `vma` must be live and protected by the mapping lock.
unsafe fn check_vma_flags(vma: *mut Vma, flags: GupFlags) -> c_long {
    // SAFETY: The caller supplies a live, protected VMA.
    let vm_flags = unsafe { vma_flags(vma) };
    let write = flags & FOLL_WRITE != 0;
    let foreign = flags & FOLL_REMOTE != 0;
    // SAFETY: The caller supplies a live, protected VMA.
    let anon = unsafe { vma_is_anonymous(vma) };

    if vm_flags & (VM_IO | VM_PFNMAP) != 0 {
        return EFAULT;
    }

    if flags & FOLL_ANON != 0 && !anon {
        return EFAULT;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    let fsdax = unsafe { vma_is_fsdax(vma) };
    if flags & FOLL_LONGTERM != 0 && fsdax {
        return EOPNOTSUPP;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    let hugetlb = unsafe { vma_is_hugetlb(vma) };
    if flags & FOLL_SPLIT_PMD != 0 && hugetlb {
        return EOPNOTSUPP;
    }

    // SAFETY: The caller supplies a live, protected VMA.
    let secretmem = unsafe { vma_is_secretmem(vma) };
    if secretmem {
        return EFAULT;
    }

    if write {
        // SAFETY: The caller supplies a live, protected VMA.
        let file_mapping_allowed = unsafe { writable_file_mapping_allowed(vma, flags) };
        if !anon && !file_mapping_allowed {
            return EFAULT;
        }

        // SAFETY: The caller supplies a live, protected VMA.
        let shadow_stack = unsafe { vma_is_shadow_stack(vma) };
        if vm_flags & VM_WRITE == 0 || shadow_stack {
            if flags & FOLL_FORCE == 0 {
                return EFAULT;
            }
            // SAFETY: The caller supplies a live, protected VMA.
            if !unsafe { vma_is_cow(vma) } {
                return EFAULT;
            }
        }
    } else if vm_flags & VM_READ == 0 {
        if flags & FOLL_FORCE == 0 || vm_flags & VM_MAYREAD == 0 {
            return EFAULT;
        }
    }

    // SAFETY: The caller supplies a live, protected VMA.
    if !unsafe { arch_vma_access_permitted(vma, write, false, foreign) } {
        return EFAULT;
    }
    0
}

/// Report whether GUP must stop for an applicable pending signal.
#[inline]
/// # Safety
///
/// The caller must satisfy the corresponding C helper contract.
unsafe fn gup_signal_pending(flags: GupFlags) -> bool {
    if fatal_signal_pending() {
        return true;
    }
    if flags & FOLL_INTERRUPTIBLE == 0 {
        return false;
    }
    signal_pending()
}

/// Resolve one missing or unshare-requested user page.
///
/// # Safety
///
/// The caller holds the mapping lock and `locked` must be valid.
unsafe fn faultin_page(
    vma: *mut Vma,
    address: c_ulong,
    flags: GupFlags,
    unshare: bool,
    locked: *mut c_int,
) -> c_long {
    let mut fault_flags = 0;

    if flags & FOLL_NOFAULT != 0 {
        return EFAULT;
    }
    if flags & FOLL_WRITE != 0 {
        fault_flags |= FAULT_FLAG_WRITE;
    }
    if flags & FOLL_REMOTE != 0 {
        fault_flags |= FAULT_FLAG_REMOTE;
    }
    if flags & FOLL_UNLOCKABLE != 0 {
        fault_flags |= FAULT_FLAG_ALLOW_RETRY | FAULT_FLAG_KILLABLE;
        if flags & FOLL_INTERRUPTIBLE != 0 {
            fault_flags |= FAULT_FLAG_INTERRUPTIBLE;
        }
    }
    if flags & FOLL_NOWAIT != 0 {
        fault_flags |= FAULT_FLAG_ALLOW_RETRY | FAULT_FLAG_RETRY_NOWAIT;
    }
    if flags & FOLL_TRIED != 0 {
        fault_flags |= FAULT_FLAG_TRIED;
    }
    if unshare {
        fault_flags |= FAULT_FLAG_UNSHARE;
        vm_warn_once(fault_flags & FAULT_FLAG_WRITE != 0);
    }

    // SAFETY: The caller supplies a live VMA and valid mmap-lock state.
    let ret = unsafe { handle_mm_fault(vma, address, fault_flags) };

    if ret & VM_FAULT_COMPLETED != 0 {
        warn_once(fault_flags & FAULT_FLAG_RETRY_NOWAIT != 0);
        // SAFETY: The fault dropped the mmap lock as documented.
        unsafe { locked.write(0) };
        return EAGAIN;
    }

    if ret & VM_FAULT_ERROR != 0 {
        // SAFETY: The helper translates a VM_FAULT_ERROR result.
        let err = unsafe { vm_fault_to_errno(ret, flags) } as c_long;
        if err != 0 {
            return err;
        }
        bug_on(true);
        return EFAULT;
    }

    if ret & VM_FAULT_RETRY != 0 {
        if fault_flags & FAULT_FLAG_RETRY_NOWAIT == 0 {
            // SAFETY: The fault dropped the mmap lock before retrying.
            unsafe { locked.write(0) };
        }
        return EBUSY;
    }

    0
}

/// Release acquired references after a test-injected partial acquisition.
///
/// # Safety
///
/// `pages[0..count]` must contain the references acquired for this call.
unsafe fn rollback_acquired(pages: *mut *mut Page, count: c_ulong, flags: GupFlags) {
    if flags & (FOLL_PIN | FOLL_GET) == 0 {
        return;
    }

    for index in 0..count {
        // SAFETY: This is inside the acquired portion of the page array.
        let page = unsafe { pages.add(index).read() };
        // SAFETY: Every acquired slot contains a live referenced page.
        let folio = unsafe { page_folio(page) };
        // SAFETY: One page reference was acquired for this slot.
        unsafe { put_folio(folio, 1, flags) };
    }
}

/// Acquire references or fault a range with the slow GUP state machine.
///
/// # Safety
///
/// The caller holds the mapping lock. The arrays and lock-state pointer must
/// satisfy the original internal `__get_user_pages()` contract.
unsafe fn get_user_pages_slow_internal(
    entry: Entry,
    mm: *mut Mm,
    mut start: c_ulong,
    mut nr_pages: c_ulong,
    flags: GupFlags,
    pages: *mut *mut Page,
    locked: *mut c_int,
) -> c_long {
    let mut ret: c_long = 0;
    let mut i: c_ulong = 0;
    let mut vma: *mut Vma = ptr::null_mut();
    let mut page_mask: c_ulong = 0;
    let mut recorded_partial = false;

    if nr_pages == 0 {
        return 0;
    }

    // SAFETY: `mm` is the target mm and `start` is a tagged user address.
    start = unsafe { untagged_addr_remote(mm, start) };

    vm_warn_once(pages.is_null() != (flags & (FOLL_GET | FOLL_PIN) == 0));
    vm_warn_once((flags & (FOLL_PIN | FOLL_GET)) == (FOLL_PIN | FOLL_GET));

    loop {
        let mut page: *mut Page = ptr::null_mut();
        let mut page_ready = false;

        // SAFETY: `vma`, when non-null, is live under the mapping lock.
        if vma.is_null() || start >= unsafe { vma_end(vma) } {
            if flags & FOLL_MADV_POPULATE != 0 {
                // SAFETY: The mapping lock protects the VMA tree.
                vma = unsafe { madv_vma_lookup(mm, start) };
                if vma.is_null() {
                    ret = ENOMEM;
                    break;
                }
                // SAFETY: `vma` is a live, protected VMA.
                if unsafe { check_vma_flags(vma, flags) } != 0 {
                    ret = EINVAL;
                    break;
                }
                continue;
            }

            // SAFETY: The mapping lock protects the supplied mm.
            vma = unsafe { vma_lookup(mm, start) };
            if vma.is_null() {
                // SAFETY: The helper checks the architecture gate area.
                if unsafe { in_gate_area(mm, start) } {
                    let mut gate_vma = ptr::null_mut();
                    let mut gate_page = ptr::null_mut();
                    let page_ptr = if pages.is_null() {
                        ptr::null_mut()
                    } else {
                        &mut gate_page
                    };
                    // SAFETY: All live output pointers have just been set.
                    ret = unsafe {
                        get_gate_page(
                            mm,
                            start & !(PAGE_BYTES - 1),
                            flags,
                            &mut gate_vma,
                            page_ptr,
                        )
                    } as c_long;
                    if ret != 0 {
                        break;
                    }
                    vma = gate_vma;
                    page = gate_page;
                    page_mask = 0;
                    page_ready = true;
                }

                if !page_ready {
                    ret = EFAULT;
                    break;
                }
            }
            if !page_ready {
                // SAFETY: `vma` is a live, protected VMA.
                ret = unsafe { check_vma_flags(vma, flags) };
                if ret != 0 {
                    break;
                }
            }
        }

        if !page_ready {
            if fatal_signal_pending() {
                ret = EINTR;
                break;
            }
            cond_resched();

            // SAFETY: The mapping lock protects the VMA and page tables.
            page = unsafe { follow_page(vma, start, flags, &mut page_mask) };
            let page_errno = page_error_code(page);

            if page.is_null() || page_errno == EMLINK {
                let unshare = page_errno == EMLINK;
                // SAFETY: The caller holds the mapping lock and lock pointer.
                ret = unsafe { faultin_page(vma, start, flags, unshare, locked) };
                if ret == 0 {
                    continue;
                }
                if ret == EBUSY || ret == EAGAIN {
                    ret = 0;
                    break;
                }
                if ret == EFAULT || ret == ENOMEM || ret == EHWPOISON {
                    break;
                }
                bug_on(true);
                ret = EFAULT;
                break;
            } else if page_errno == EEXIST {
                if !pages.is_null() {
                    ret = page_errno;
                    break;
                }
            } else if page_errno != 0 {
                ret = page_errno;
                break;
            }
        }

        let increm = 1 + ((!(start >> PAGE_SHIFT as c_ulong)) & page_mask);
        let page_increm = increm.min(nr_pages);

        if !pages.is_null() {
            if page_increm > 1 {
                // SAFETY: The acquired page belongs to a stable folio.
                let folio = unsafe { page_folio(page) };
                // SAFETY: The folio already has its first page reference.
                let grab = unsafe { try_grab_folio(folio, (page_increm - 1) as c_int, flags) };
                if grab != 0 {
                    // SAFETY: Undo the first reference from follow_page().
                    unsafe { put_folio(folio, 1, flags) };
                    ret = EFAULT;
                    break;
                }
            }

            for offset in 0..page_increm {
                // SAFETY: `page_increm` stays within the acquired folio.
                let subpage = unsafe { page.add(offset) };
                // SAFETY: The output slot stays within the caller array.
                unsafe { pages.add(i + offset).write(subpage) };
                // SAFETY: The page is now held for the requested GUP access.
                unsafe { flush_page(vma, subpage, start.wrapping_add(offset * PAGE_BYTES)) };
            }
        }

        i += page_increm;
        start = start.wrapping_add(page_increm * PAGE_BYTES);
        nr_pages -= page_increm;
        if !recorded_partial {
            record(entry, Stage::Acquired);
            recorded_partial = true;
        }

        if inject_after(entry, i) {
            if !pages.is_null() {
                // SAFETY: `pages[0..i]` contains all acquired slots.
                unsafe { rollback_acquired(pages, i, flags) };
            }
            record(entry, Stage::Rollback);
            return EIO;
        }

        if nr_pages == 0 {
            break;
        }
    }

    if i != 0 {
        i as c_long
    } else {
        ret
    }
}

/// Own mmap-lock state and retry state across slow GUP acquisitions.
///
/// # Safety
///
/// `locked` must point to the caller's lock-state int. Other arguments must
/// satisfy the original internal `__get_user_pages_locked()` contract.
unsafe fn get_user_pages_locked_internal(
    entry: Entry,
    mm: *mut Mm,
    mut start: c_ulong,
    mut nr_pages: c_ulong,
    mut pages: *mut *mut Page,
    locked: *mut c_int,
    mut flags: GupFlags,
) -> c_long {
    let mut ret: c_long;
    let mut pages_done: c_long = 0;
    let mut must_unlock = false;

    if nr_pages == 0 {
        return 0;
    }

    // SAFETY: The public and internal callers supply a valid lock-state slot.
    let mut is_locked = unsafe { locked.read() };
    if is_locked == 0 {
        // SAFETY: The caller selected unlocked acquisition for this mm.
        if unsafe { mmap_read_lock_killable(mm) } != 0 {
            return EAGAIN;
        }
        must_unlock = true;
        // SAFETY: The lock was just acquired and must be recorded.
        unsafe { locked.write(1) };
    } else {
        // SAFETY: A non-zero initial state promises that the lock is held.
        unsafe { mmap_assert_locked(mm) };
    }

    if flags & FOLL_PIN != 0 {
        // SAFETY: The target mm remains live while the lock is held or pinned.
        unsafe { mm_set_has_pinned(mm) };
    }

    if !pages.is_null() && flags & FOLL_PIN == 0 {
        flags |= FOLL_GET;
    }

    'outer: loop {
        // SAFETY: The mapping lock and output state satisfy the slow contract.
        ret = unsafe {
            get_user_pages_slow_internal(entry, mm, start, nr_pages, flags, pages, locked)
        };
        let forced = test_abort();
        if forced != 0 {
            if must_unlock {
                // SAFETY: This call acquired the still-held mapping lock.
                if unsafe { locked.read() } != 0 {
                    // SAFETY: The lock is held and the state slot is valid.
                    unsafe {
                        mmap_read_unlock(mm);
                        locked.write(0);
                    }
                }
            }
            return forced;
        }

        if flags & FOLL_UNLOCKABLE == 0 {
            pages_done = ret;
            break 'outer;
        }

        // SAFETY: The caller supplied a valid lock-state slot.
        is_locked = unsafe { locked.read() };
        vm_warn_once(is_locked == 0 && (ret < 0 || ret as c_ulong >= nr_pages));

        if ret > 0 {
            nr_pages -= ret as c_ulong;
            pages_done = pages_done.wrapping_add(ret);
            if nr_pages == 0 {
                break 'outer;
            }
        }

        if is_locked != 0 {
            if pages_done == 0 {
                pages_done = ret;
            }
            break 'outer;
        }

        if !pages.is_null() {
            // SAFETY: Ret is the positive number of completed page slots.
            pages = unsafe { pages.add(ret as usize) };
        }
        start = start.wrapping_add((ret as c_ulong) << PAGE_SHIFT);
        must_unlock = true;

        'retry: loop {
            // SAFETY: This checks only the current task and requested flags.
            if unsafe { gup_signal_pending(flags) } {
                if pages_done == 0 {
                    pages_done = EINTR;
                }
                break 'outer;
            }

            // SAFETY: The fault path released the mapping lock.
            if unsafe { mmap_read_lock_killable(mm) } != 0 {
                if pages_done == 0 {
                    pages_done = EAGAIN;
                }
                break 'outer;
            }
            // SAFETY: The lock was just reacquired.
            unsafe { locked.write(1) };

            // SAFETY: Retrying the exact fault address under the held lock.
            ret = unsafe {
                get_user_pages_slow_internal(entry, mm, start, 1, flags | FOLL_TRIED, pages, locked)
            };
            let forced = test_abort();
            if forced != 0 {
                // SAFETY: The lock-state slot is valid for this retry.
                if unsafe { locked.read() } != 0 {
                    // SAFETY: The lock is held and must be released.
                    unsafe {
                        mmap_read_unlock(mm);
                        locked.write(0);
                    }
                }
                return forced;
            }
            // SAFETY: The caller supplied a valid lock-state slot.
            if unsafe { locked.read() } == 0 {
                vm_warn_once(ret != 0);
                continue 'retry;
            }
            if ret != 1 {
                vm_warn_once(ret > 1);
                if pages_done == 0 {
                    pages_done = ret;
                }
                break 'outer;
            }

            nr_pages -= 1;
            pages_done += 1;
            if nr_pages == 0 {
                break 'outer;
            }
            if !pages.is_null() {
                // SAFETY: One more output slot was completed.
                pages = unsafe { pages.add(1) };
            }
            start = start.wrapping_add(PAGE_BYTES);
            continue 'outer;
        }
    }

    // SAFETY: The caller supplied a valid lock-state slot.
    is_locked = unsafe { locked.read() };
    if must_unlock && is_locked != 0 {
        // SAFETY: This call acquired the still-held mapping lock.
        unsafe {
            mmap_read_unlock(mm);
            locked.write(0);
        }
    }

    if warn_once(pages_done == 0 && flags & FOLL_NOWAIT == 0) {
        return EFAULT;
    }

    pages_done
}

/// Acquire pages while applying long-term pin migration admission.
///
/// # Safety
///
/// All pointers and lock state must satisfy the original internal GUP
/// contract. Long-term calls must use `FOLL_PIN`.
unsafe fn gup_longterm_locked(
    entry: Entry,
    mm: *mut Mm,
    start: c_ulong,
    nr_pages: c_ulong,
    pages: *mut *mut Page,
    locked: *mut c_int,
    flags: GupFlags,
) -> c_long {
    if flags & FOLL_LONGTERM == 0 {
        // SAFETY: The caller supplies the original internal GUP contract.
        return unsafe {
            get_user_pages_locked_internal(entry, mm, start, nr_pages, pages, locked, flags)
        };
    }

    let memalloc_flags = memalloc_pin_save();
    let (rc, nr_pinned_pages) = loop {
        // SAFETY: The caller supplies the original internal GUP contract.
        let nr_pinned_pages = unsafe {
            get_user_pages_locked_internal(entry, mm, start, nr_pages, pages, locked, flags)
        };
        if nr_pinned_pages <= 0 {
            break (nr_pinned_pages, nr_pinned_pages);
        }

        // SAFETY: These are acquired pages from this call. The helper owns
        // the migration-subsystem decisions and returns the retry result.
        let rc = unsafe { migrate_longterm(nr_pinned_pages as c_ulong, pages) };
        if rc != EAGAIN {
            break (rc, nr_pinned_pages);
        }
    };

    // SAFETY: This restores the context saved by the matching helper.
    unsafe { memalloc_pin_restore(memalloc_flags) };
    if rc != 0 {
        rc
    } else {
        nr_pinned_pages
    }
}

/// Perform the lockless page-table walk under Rust-owned race protection.
///
/// # Safety
///
/// The caller must have validated the public fast GUP arguments. `pages` must
/// point to at least `(end - start) / PAGE_SIZE` output slots.
unsafe fn gup_fast_internal(
    entry: Entry,
    start: c_ulong,
    end: c_ulong,
    flags: GupFlags,
    pages: *mut *mut Page,
) -> c_ulong {
    let mm = current_mm();

    if !fast_permitted(start, end) {
        return 0;
    }

    let mut seq = 0;
    if flags & FOLL_PIN != 0 {
        // SAFETY: The sequence protects fork-time write protection changes.
        if !unsafe { fast_seq_begin(mm, &mut seq) } {
            return 0;
        }
    }

    let irq_flags = local_irq_save();
    let mut nr_pinned: c_int = 0;
    // SAFETY: Interrupts remain disabled across the lockless page-table walk.
    unsafe {
        fast_walk(start, end, flags, pages, &mut nr_pinned);
        local_irq_restore(irq_flags);
    }

    if nr_pinned > 0 {
        record(entry, Stage::Acquired);
        if inject_after(entry, nr_pinned as c_ulong) {
            // SAFETY: These slots contain references acquired by the walker.
            unsafe { rollback_acquired(pages, nr_pinned as c_ulong, flags) };
            record(entry, Stage::Rollback);
            return 0;
        }
    }

    if flags & FOLL_PIN != 0 {
        // SAFETY: `seq` came from the matching begin for current->mm.
        if unsafe { fast_seq_retry(mm, seq) } {
            // SAFETY: A concurrent write-protect change requires releasing
            // every reference gathered by this failed walk.
            unsafe { rollback_acquired(pages, nr_pinned as c_ulong, flags) };
            record(entry, Stage::Rollback);
            return 0;
        }

        // SAFETY: The pin invariants must still hold after sequence checking.
        unsafe { sanity_check_pages(pages, nr_pinned as c_ulong) };
    }

    nr_pinned as c_ulong
}

/// Run fast GUP and fall back to the Rust slow-path state for remaining pages.
///
/// # Safety
///
/// `pages` must satisfy the public fast GUP contract.
unsafe fn gup_fast_fallback(
    entry: Entry,
    mut start: c_ulong,
    nr_pages: c_ulong,
    flags: GupFlags,
    mut pages: *mut *mut Page,
) -> c_int {
    if warn_once(flags & !FAST_ALLOWED_FLAGS != 0) {
        return EINVAL_INT;
    }

    let mm = current_mm();
    if flags & FOLL_PIN != 0 {
        // SAFETY: This is the mm whose pages can become pinned.
        unsafe { mm_set_has_pinned(mm) };
    }

    if flags & FOLL_FAST_ONLY == 0 {
        // SAFETY: This preserves the slow-fallback lockdep dependency.
        unsafe { might_lock_mmap(mm) };
    }

    start = untagged_addr(start) & !(PAGE_BYTES - 1);
    let len = nr_pages.wrapping_shl(PAGE_SHIFT);
    let Some(end) = start.checked_add(len) else {
        return EOVERFLOW as c_int;
    };
    if end > task_size_max() {
        return EFAULT as c_int;
    }

    // SAFETY: The aligned bounds and output array are valid for fast GUP.
    let nr_pinned = unsafe { gup_fast_internal(entry, start, end, flags, pages) };
    let forced = test_abort();
    if forced != 0 {
        return forced as c_int;
    }
    if nr_pinned == nr_pages || flags & FOLL_FAST_ONLY != 0 {
        return nr_pinned as c_int;
    }

    start = start.wrapping_add(nr_pinned.wrapping_shl(PAGE_SHIFT));
    // SAFETY: The first `nr_pinned` slots were completed by the fast walker.
    pages = unsafe { pages.add(nr_pinned as usize) };
    let mut locked = 0;
    // SAFETY: If fast GUP made partial progress, returning an error would lose
    // those references. The slow state acquires only the remaining range.
    let ret = unsafe {
        gup_longterm_locked(
            entry,
            mm,
            start,
            nr_pages - nr_pinned,
            pages,
            &mut locked,
            flags | FOLL_TOUCH | FOLL_UNLOCKABLE,
        )
    };
    if ret < 0 {
        if nr_pinned != 0 {
            return nr_pinned as c_int;
        }
        return ret as c_int;
    }

    (ret as c_ulong).wrapping_add(nr_pinned) as c_int
}

/// Release an array without running the top-level entry instrumentation.
///
/// # Safety
///
/// `pages[0..npages]` must contain references acquired by pin GUP. Null slots
/// are ignored, matching `unpin_user_pages()`.
unsafe fn unpin_pages_impl(pages: *mut *mut Page, npages: c_ulong) {
    if is_err_value(npages) {
        warn_once(true);
        return;
    }

    // SAFETY: The caller supplies its pinned array.
    unsafe { sanity_check_pages(pages, npages) };

    let mut index: c_ulong = 0;
    while index < npages {
        // SAFETY: `index` is within the caller's array.
        let page = unsafe { pages.add(index as usize).read() };
        if page.is_null() {
            index += 1;
            continue;
        }

        // SAFETY: The slot contains a live pinned page.
        let folio = unsafe { page_folio(page) };
        let mut next = index + 1;
        while next < npages {
            // SAFETY: `next` is within the caller's array.
            let candidate = unsafe { pages.add(next as usize).read() };
            // SAFETY: Null is handled by the helper and matches no folio.
            let candidate_folio = unsafe { page_folio(candidate) };
            if candidate_folio != folio {
                break;
            }
            next += 1;
        }

        // SAFETY: The group contains one acquired pin reference per page.
        unsafe { put_folio(folio, (next - index) as c_int, FOLL_PIN) };
        index = next;
    }
}

/// Release a page array, optionally dirtying clean folios first.
///
/// # Safety
///
/// `pages[0..npages]` must contain references acquired by pin GUP.
unsafe fn unpin_user_pages_dirty_lock_impl(
    pages: *mut *mut Page,
    npages: c_ulong,
    make_dirty: bool,
) {
    if !make_dirty {
        // SAFETY: The array satisfies the non-dirty release contract.
        unsafe { unpin_pages_impl(pages, npages) };
        return;
    }

    // SAFETY: The caller supplies its pinned array.
    unsafe { sanity_check_pages(pages, npages) };

    let mut index: c_ulong = 0;
    while index < npages {
        // SAFETY: `index` is within the caller's array.
        let page = unsafe { pages.add(index as usize).read() };
        // SAFETY: The dirty-lock API requires non-null pinned pages.
        let folio = unsafe { page_folio(page) };
        let mut next = index + 1;
        while next < npages {
            // SAFETY: `next` is within the caller's array.
            let candidate = unsafe { pages.add(next as usize).read() };
            // SAFETY: The dirty-lock contract supplies live pages.
            if unsafe { page_folio(candidate) } != folio {
                break;
            }
            next += 1;
        }

        // SAFETY: The folio is stable through the acquired pin reference.
        if !unsafe { folio_is_dirty(folio) } {
            // SAFETY: Dirtying requires and takes the folio lock.
            unsafe { folio_lock_mark_dirty_unlock(folio) };
        }
        // SAFETY: The group contains one acquired pin reference per page.
        unsafe { put_folio(folio, (next - index) as c_int, FOLL_PIN) };
        index = next;
    }
}

/// Release a physically contiguous page range with optional dirtying.
///
/// # Safety
///
/// `page[0..npages]` must describe pinned pages from one contiguous range.
unsafe fn unpin_range_dirty_impl(page: *mut Page, npages: c_ulong, make_dirty: bool) {
    // SAFETY: The helper checks the physical-contiguity diagnostic.
    if !unsafe { page_range_contiguous(page, npages) } {
        vm_warn_once(true);
    }

    let mut index: c_ulong = 0;
    while index < npages {
        let mut ntails = 0;
        // SAFETY: The helper derives folio boundaries for this pinned range.
        let folio = unsafe { range_folio(page, npages, index, &mut ntails) };
        // SAFETY: The folio is stable through the acquired pin reference.
        if make_dirty && !unsafe { folio_is_dirty(folio) } {
            // SAFETY: Dirtying requires and takes the folio lock.
            unsafe { folio_lock_mark_dirty_unlock(folio) };
        }
        // SAFETY: The group contains one acquired pin reference per page.
        unsafe { put_folio(folio, ntails as c_int, FOLL_PIN) };
        index += ntails as c_ulong;
    }
}

/// Release one page acquired by pin GUP.
///
/// # Safety
///
/// `page` must have been acquired by a pin GUP variant.
#[export]
unsafe extern "C" fn unpin_user_page(page: *mut Page) {
    let id = Entry::UnpinPage;
    if enter(id) {
        return;
    }

    let mut pages = [page];
    // SAFETY: This local array describes the one pin being released.
    unsafe { sanity_check_pages(pages.as_mut_ptr(), 1) };
    // SAFETY: The caller transfers one pin reference on this page.
    let folio = unsafe { page_folio(page) };
    // SAFETY: The matching pin reference is being released.
    unsafe { put_folio(folio, 1, FOLL_PIN) };
    leave(id);
}

/// Release an array of pin GUP pages and optionally dirty clean folios.
///
/// # Safety
///
/// `pages[0..npages]` must satisfy the original dirty-lock contract.
#[export]
unsafe extern "C" fn unpin_user_pages_dirty_lock(
    pages: *mut *mut Page,
    npages: c_ulong,
    make_dirty: bool,
) {
    let id = Entry::UnpinDirty;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies the original dirty-lock contract.
    unsafe { unpin_user_pages_dirty_lock_impl(pages, npages, make_dirty) };
    leave(id);
}

/// Release a pin GUP range and optionally dirty clean folios.
///
/// # Safety
///
/// `page[0..npages]` must satisfy the original contiguous-range contract.
#[export]
unsafe extern "C" fn unpin_user_page_range_dirty_lock(
    page: *mut Page,
    npages: c_ulong,
    make_dirty: bool,
) {
    let id = Entry::UnpinRangeDirty;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies the original contiguous-range contract.
    unsafe { unpin_range_dirty_impl(page, npages, make_dirty) };
    leave(id);
}

/// Release an array of pin GUP pages.
///
/// # Safety
///
/// `pages[0..npages]` must satisfy the original pin-array contract.
#[export]
unsafe extern "C" fn unpin_user_pages(pages: *mut *mut Page, npages: c_ulong) {
    let id = Entry::UnpinPages;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies the original pin-array contract.
    unsafe { unpin_pages_impl(pages, npages) };
    leave(id);
}

/// Release a count of pages from one pinned folio.
///
/// # Safety
///
/// `folio` must carry `npages` matching pin references.
#[export]
unsafe extern "C" fn unpin_user_folio(folio: *mut Folio, npages: c_ulong) {
    let id = Entry::UnpinFolio;
    if enter(id) {
        return;
    }

    // SAFETY: The caller transfers the matching folio pin count.
    unsafe { put_folio(folio, npages as c_int, FOLL_PIN) };
    leave(id);
}

/// Acquire pages from a remote mm under caller-managed mmap-lock state.
///
/// # Safety
///
/// All arguments must satisfy the original `get_user_pages_remote()` contract.
#[export]
unsafe extern "C" fn get_user_pages_remote(
    mm: *mut Mm,
    start: c_ulong,
    nr_pages: c_ulong,
    mut gup_flags: GupFlags,
    pages: *mut *mut Page,
    locked: *mut c_int,
) -> c_long {
    let id = Entry::GetRemote;
    if enter(id) {
        return EIO;
    }

    let mut local_locked = 1;
    // SAFETY: The public remote-GUP contract covers all supplied state.
    if !unsafe { is_valid_gup_args(pages, locked, &mut gup_flags, FOLL_TOUCH | FOLL_REMOTE) } {
        leave(id);
        return EINVAL;
    }

    let lock_ptr = if locked.is_null() {
        ptr::from_mut(&mut local_locked)
    } else {
        locked
    };
    // SAFETY: The validated arguments now satisfy slow GUP.
    let ret = unsafe {
        get_user_pages_locked_internal(id, mm, start, nr_pages, pages, lock_ptr, gup_flags)
    };
    leave(id);
    ret
}

/// Acquire pages from current->mm with the caller-held mmap lock.
///
/// # Safety
///
/// All arguments must satisfy the original `get_user_pages()` contract.
#[export]
unsafe extern "C" fn get_user_pages(
    start: c_ulong,
    nr_pages: c_ulong,
    mut gup_flags: GupFlags,
    pages: *mut *mut Page,
) -> c_long {
    let id = Entry::Get;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The public contract covers the supplied array.
    if !unsafe { is_valid_gup_args(pages, ptr::null_mut(), &mut gup_flags, FOLL_TOUCH) } {
        leave(id);
        return EINVAL;
    }

    let mut locked = 1;
    // SAFETY: The public contract requires the caller to hold mmap_lock.
    let ret = unsafe {
        get_user_pages_locked_internal(
            id,
            current_mm(),
            start,
            nr_pages,
            pages,
            &mut locked,
            gup_flags,
        )
    };
    leave(id);
    ret
}

/// Acquire pages from current->mm while managing the mmap lock internally.
///
/// # Safety
///
/// All arguments must satisfy the original `get_user_pages_unlocked()` contract.
#[export]
unsafe extern "C" fn get_user_pages_unlocked(
    start: c_ulong,
    nr_pages: c_ulong,
    pages: *mut *mut Page,
    mut gup_flags: GupFlags,
) -> c_long {
    let id = Entry::GetUnlocked;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The public contract covers the supplied array.
    if !unsafe {
        is_valid_gup_args(
            pages,
            ptr::null_mut(),
            &mut gup_flags,
            FOLL_TOUCH | FOLL_UNLOCKABLE,
        )
    } {
        leave(id);
        return EINVAL;
    }

    let mut locked = 0;
    // SAFETY: The internal state acquires and releases mmap_lock itself.
    let ret = unsafe {
        get_user_pages_locked_internal(
            id,
            current_mm(),
            start,
            nr_pages,
            pages,
            &mut locked,
            gup_flags,
        )
    };
    leave(id);
    ret
}

/// Acquire pages only from the lockless fast path.
///
/// # Safety
///
/// All arguments must satisfy the original `get_user_pages_fast_only()`
/// contract.
#[export]
unsafe extern "C" fn get_user_pages_fast_only(
    start: c_ulong,
    nr_pages: c_int,
    mut gup_flags: GupFlags,
    pages: *mut *mut Page,
) -> c_int {
    let id = Entry::GetFastOnly;
    if enter(id) {
        return EIO as c_int;
    }

    // SAFETY: The public contract covers the supplied array.
    if !unsafe {
        is_valid_gup_args(
            pages,
            ptr::null_mut(),
            &mut gup_flags,
            FOLL_GET | FOLL_FAST_ONLY,
        )
    } {
        leave(id);
        return EINVAL_INT;
    }

    // SAFETY: Fast fallback validates range and mode without ever falling
    // back because FOLL_FAST_ONLY is set.
    let ret = unsafe { gup_fast_fallback(id, start, nr_pages as c_ulong, gup_flags, pages) };
    leave(id);
    ret
}

/// Acquire pages through fast GUP, then fall back to slow GUP as needed.
///
/// # Safety
///
/// All arguments must satisfy the original `get_user_pages_fast()` contract.
#[export]
unsafe extern "C" fn get_user_pages_fast(
    start: c_ulong,
    nr_pages: c_int,
    mut gup_flags: GupFlags,
    pages: *mut *mut Page,
) -> c_int {
    let id = Entry::GetFast;
    if enter(id) {
        return EIO as c_int;
    }

    // SAFETY: The public contract covers the supplied array.
    if !unsafe { is_valid_gup_args(pages, ptr::null_mut(), &mut gup_flags, FOLL_GET) } {
        leave(id);
        return EINVAL_INT;
    }

    // SAFETY: Fast fallback owns fast-to-slow continuation.
    let ret = unsafe { gup_fast_fallback(id, start, nr_pages as c_ulong, gup_flags, pages) };
    leave(id);
    ret
}

/// Pin pages through fast GUP, then fall back to slow pin GUP as needed.
///
/// # Safety
///
/// All arguments must satisfy the original `pin_user_pages_fast()` contract.
#[export]
unsafe extern "C" fn pin_user_pages_fast(
    start: c_ulong,
    nr_pages: c_int,
    mut gup_flags: GupFlags,
    pages: *mut *mut Page,
) -> c_int {
    let id = Entry::PinFast;
    if enter(id) {
        return EIO as c_int;
    }

    // SAFETY: The public contract covers the supplied array.
    if !unsafe { is_valid_gup_args(pages, ptr::null_mut(), &mut gup_flags, FOLL_PIN) } {
        leave(id);
        return EINVAL_INT;
    }

    // SAFETY: Fast fallback owns fast-to-slow continuation.
    let ret = unsafe { gup_fast_fallback(id, start, nr_pages as c_ulong, gup_flags, pages) };
    leave(id);
    ret
}

/// Pin pages from a remote mm under caller-managed mmap-lock state.
///
/// # Safety
///
/// All arguments must satisfy the original `pin_user_pages_remote()` contract.
#[export]
unsafe extern "C" fn pin_user_pages_remote(
    mm: *mut Mm,
    start: c_ulong,
    nr_pages: c_ulong,
    mut gup_flags: GupFlags,
    pages: *mut *mut Page,
    locked: *mut c_int,
) -> c_long {
    let id = Entry::PinRemote;
    if enter(id) {
        return EIO;
    }

    let mut local_locked = 1;
    // SAFETY: The public remote-pin contract covers all supplied state.
    if !unsafe {
        is_valid_gup_args(
            pages,
            locked,
            &mut gup_flags,
            FOLL_PIN | FOLL_TOUCH | FOLL_REMOTE,
        )
    } {
        leave(id);
        return 0;
    }

    let lock_ptr = if locked.is_null() {
        ptr::from_mut(&mut local_locked)
    } else {
        locked
    };
    // SAFETY: The validated arguments now satisfy long-term GUP.
    let ret = unsafe { gup_longterm_locked(id, mm, start, nr_pages, pages, lock_ptr, gup_flags) };
    leave(id);
    ret
}

/// Pin pages from current->mm with the caller-held mmap lock.
///
/// # Safety
///
/// All arguments must satisfy the original `pin_user_pages()` contract.
#[export]
unsafe extern "C" fn pin_user_pages(
    start: c_ulong,
    nr_pages: c_ulong,
    mut gup_flags: GupFlags,
    pages: *mut *mut Page,
) -> c_long {
    let id = Entry::Pin;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The public contract covers the supplied array.
    if !unsafe { is_valid_gup_args(pages, ptr::null_mut(), &mut gup_flags, FOLL_PIN) } {
        leave(id);
        return 0;
    }

    let mut locked = 1;
    // SAFETY: The public contract requires the caller to hold mmap_lock.
    let ret = unsafe {
        gup_longterm_locked(
            id,
            current_mm(),
            start,
            nr_pages,
            pages,
            &mut locked,
            gup_flags,
        )
    };
    leave(id);
    ret
}

/// Pin pages from current->mm while managing the mmap lock internally.
///
/// # Safety
///
/// All arguments must satisfy the original `pin_user_pages_unlocked()`
/// contract.
#[export]
unsafe extern "C" fn pin_user_pages_unlocked(
    start: c_ulong,
    nr_pages: c_ulong,
    pages: *mut *mut Page,
    mut gup_flags: GupFlags,
) -> c_long {
    let id = Entry::PinUnlocked;
    if enter(id) {
        return EIO;
    }

    // SAFETY: The public contract covers the supplied array.
    if !unsafe {
        is_valid_gup_args(
            pages,
            ptr::null_mut(),
            &mut gup_flags,
            FOLL_PIN | FOLL_TOUCH | FOLL_UNLOCKABLE,
        )
    } {
        leave(id);
        return 0;
    }

    let mut locked = 0;
    // SAFETY: The internal state acquires and releases mmap_lock itself.
    let ret = unsafe {
        gup_longterm_locked(
            id,
            current_mm(),
            start,
            nr_pages,
            pages,
            &mut locked,
            gup_flags,
        )
    };
    leave(id);
    ret
}

#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_gup_pin_state_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAIL_AFTER_ENTRY.store(0, Ordering::Relaxed);
    FAIL_AFTER_REMAINING.store(-1, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    TEST_ABORT.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_gup_pin_state_test_fail_next(entry: u32) {
    FAIL_NEXT.store(entry, Ordering::Relaxed);
}

#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_gup_pin_state_test_fail_after(entry: u32, after: u32) {
    FAIL_AFTER_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_AFTER_REMAINING.store(after as i32, Ordering::Relaxed);
}

#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_gup_pin_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_GUP_PIN_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_gup_pin_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry > ENTRY_COUNT as u32 || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}
