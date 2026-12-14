// SPDX-License-Identifier: GPL-2.0-only

//! Native page-owner allocation, free, migration, and split state.
//!
//! Rust owns owner publication, free-stack and free-task publication,
//! allocation-bit transitions, split-order propagation, migration-handle
//! balancing, migration reasons, recursion fallback, and stack-record page
//! accounting. C retains page-extension storage and traversal, stack capture,
//! stack-depot storage, page and folio layouts, refcount storage, debug output,
//! early lifecycle, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use macros::export;

type Page = bindings::page;
type Folio = bindings::folio;
type PageExt = bindings::page_ext;
type PageExtIter = bindings::page_ext_iter;
type PageOwner = bindings::page_owner;
type DepotStackHandle = bindings::depot_stack_handle_t;
type Gfp = bindings::gfp_t;
type MigrateReason = bindings::migrate_reason;

const OWNER_BIT: c_ulong = bindings::page_ext_flags_PAGE_EXT_OWNER as c_ulong;
const ALLOCATED_BIT: c_ulong = bindings::page_ext_flags_PAGE_EXT_OWNER_ALLOCATED as c_ulong;
const STACK_DEPTH: usize = bindings::RUST_PAGE_OWNER_STACK_DEPTH as usize;
const TRACE_SKIP: c_uint = bindings::RUST_PAGE_OWNER_TRACE_SKIP;
const NOWARN_GFP: Gfp = bindings::__GFP_NOWARN;
const NEVER_MIGRATED: i16 = bindings::migrate_reason_MR_NEVER as i16;
const COMM_LEN: usize = bindings::TASK_COMM_LEN as usize;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Set = bindings::RUST_PAGE_OWNER_TEST_STAGE_SET,
    Reset = bindings::RUST_PAGE_OWNER_TEST_STAGE_RESET,
    MigrateReason = bindings::RUST_PAGE_OWNER_TEST_STAGE_MIGRATE_REASON,
    Split = bindings::RUST_PAGE_OWNER_TEST_STAGE_SPLIT,
    Copy = bindings::RUST_PAGE_OWNER_TEST_STAGE_COPY,
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_PAGE_OWNER_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
fn current_task() -> usize {
    // SAFETY: This helper reads the current task pointer only.
    unsafe { bindings::get_current() as usize }
}

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
    let task = current_task();
    #[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
    if TEST_TASK.load(Ordering::Acquire) == task && CAPTURE_TASK.load(Ordering::Acquire) != task {
        STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
fn inject_index(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    let expected = TEST_TASK.load(Ordering::Acquire);
    if expected == 0 || expected != current_task() {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST))]
#[inline]
fn inject_index(_stage: u32) -> bool {
    false
}

#[inline]
fn injected_failure(stage: Stage) -> bool {
    inject_index(stage as u32)
}

#[derive(Clone, Copy)]
struct OwnerMetadata {
    handle: DepotStackHandle,
    order: u16,
    gfp_mask: Gfp,
    last_migrate_reason: i16,
    ts_nsec: u64,
    pid: c_int,
    tgid: c_int,
    comm: [u8; COMM_LEN],
}

#[inline]
fn current_task_state() -> bindings::rust_page_owner_task {
    let mut task = core::mem::MaybeUninit::<bindings::rust_page_owner_task>::uninit();
    // SAFETY: The helper initializes every field of the supplied snapshot.
    unsafe { bindings::rust_helper_page_owner_current(task.as_mut_ptr()) };
    // SAFETY: The helper initialized the complete snapshot.
    unsafe { task.assume_init() }
}

#[inline]
fn set_in_page_owner(in_page_owner: bool) {
    // SAFETY: The helper updates the current task's recursion flag.
    unsafe { bindings::rust_helper_page_owner_set_in_page_owner(in_page_owner) };
}

#[inline]
fn trace_save(entries: &mut [c_ulong]) -> u32 {
    // SAFETY: The helper writes at most the supplied array length.
    unsafe {
        bindings::rust_helper_page_owner_trace_save(
            entries.as_mut_ptr(),
            entries.len() as c_uint,
            TRACE_SKIP,
        )
    }
}

#[inline]
fn stack_save(entries: &mut [c_ulong], nr_entries: u32, gfp_mask: Gfp) -> DepotStackHandle {
    // SAFETY: The helper consumes the initialized trace and valid GFP policy.
    unsafe {
        bindings::rust_helper_page_owner_stack_save(entries.as_mut_ptr(), nr_entries, gfp_mask)
    }
}

#[inline]
fn dummy_handle() -> DepotStackHandle {
    // SAFETY: The helper reads the initialized fallback handle.
    unsafe { bindings::rust_helper_page_owner_dummy_handle() }
}

#[inline]
fn failure_handle() -> DepotStackHandle {
    // SAFETY: The helper reads the initialized fallback handle.
    unsafe { bindings::rust_helper_page_owner_failure_handle() }
}

#[inline]
fn early_handle() -> DepotStackHandle {
    // SAFETY: The helper reads the initialized early-allocation handle.
    unsafe { bindings::rust_helper_page_owner_early_handle() }
}

#[inline]
fn stack_inc(handle: DepotStackHandle, gfp_mask: Gfp, nr_base_pages: c_int) {
    // SAFETY: The handle belongs to a page-owner allocation record.
    unsafe { bindings::rust_helper_page_owner_stack_inc(handle, gfp_mask, nr_base_pages) };
}

#[inline]
fn stack_dec(handle: DepotStackHandle, nr_base_pages: c_int) -> bool {
    // SAFETY: The handle belongs to a page-owner allocation record.
    unsafe { bindings::rust_helper_page_owner_stack_dec(handle, nr_base_pages) }
}

#[inline]
fn warn_zero(handle: DepotStackHandle) {
    // SAFETY: The helper emits the original imbalance diagnostic.
    unsafe { bindings::rust_helper_page_owner_warn_zero(handle) };
}

#[inline]
fn local_clock() -> u64 {
    // SAFETY: The helper reads the current local clock.
    unsafe { bindings::rust_helper_page_owner_local_clock() }
}

#[inline]
fn folio_page(folio: *mut Folio) -> *mut Page {
    // SAFETY: The helper performs the retained folio-to-page conversion.
    unsafe { bindings::rust_helper_page_owner_folio_page(folio) }
}

#[inline]
fn owner_from_ext(page_ext: *mut PageExt) -> *mut PageOwner {
    // SAFETY: The helper returns the owner storage for a live page extension.
    unsafe { bindings::rust_helper_page_owner_from_ext(page_ext) }
}

#[inline]
fn page_ext_get(page: *const Page) -> *mut PageExt {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::page_ext_get(page) }
}

#[inline]
fn page_ext_put(page_ext: *mut PageExt) {
    // SAFETY: The pointer came from `page_ext_get`.
    unsafe { bindings::page_ext_put(page_ext) };
}

#[inline]
fn rcu_read_lock() {
    // SAFETY: The caller pairs this operation with `rcu_read_unlock`.
    unsafe { bindings::rcu_read_lock() };
}

#[inline]
fn rcu_read_unlock() {
    // SAFETY: This operation follows `rcu_read_lock`.
    unsafe { bindings::rcu_read_unlock() };
}

/// Captures one allocation or free stack with recursion fallback.
///
/// # Safety
///
/// The caller must be in a context accepted by stack depot for `gfp_mask`.
#[inline(never)]
unsafe fn save_stack(gfp_mask: Gfp) -> DepotStackHandle {
    let task = current_task_state();
    if task.in_page_owner {
        return dummy_handle();
    }

    #[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
    CAPTURE_TASK.store(current_task(), Ordering::Release);
    set_in_page_owner(true);
    let mut entries = [0 as c_ulong; STACK_DEPTH];
    let nr_entries = trace_save(&mut entries);
    let handle = stack_save(&mut entries, nr_entries, gfp_mask);
    set_in_page_owner(false);
    #[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
    CAPTURE_TASK.store(0, Ordering::Release);

    if handle == 0 {
        failure_handle()
    } else {
        handle
    }
}

fn metadata_from_owner(owner: *const PageOwner) -> OwnerMetadata {
    // SAFETY: The caller supplies a live page-owner record.
    let owner = unsafe { &*owner };
    OwnerMetadata {
        handle: owner.handle,
        order: owner.order,
        gfp_mask: owner.gfp_mask,
        last_migrate_reason: owner.last_migrate_reason,
        ts_nsec: owner.ts_nsec,
        pid: owner.pid,
        tgid: owner.tgid,
        comm: owner.comm,
    }
}

/// Publishes one allocation record across the complete allocation.
///
/// # Safety
///
/// `page` must identify a live allocation of `1 << metadata.order` pages.
unsafe fn update_owner(page: *mut Page, metadata: OwnerMetadata) {
    rcu_read_lock();
    let mut iter = core::mem::MaybeUninit::<PageExtIter>::uninit();
    let count = 1usize << metadata.order;
    // SAFETY: The iterator storage is valid and the allocation is live.
    let mut page_ext = unsafe {
        bindings::rust_helper_page_owner_iter_begin(iter.as_mut_ptr(), page, count as c_ulong)
    };
    while !page_ext.is_null() {
        let owner = owner_from_ext(page_ext);
        // SAFETY: The iterator returned the owner record for this page.
        unsafe {
            (*owner).handle = metadata.handle;
            (*owner).order = metadata.order;
            (*owner).gfp_mask = metadata.gfp_mask;
            (*owner).last_migrate_reason = metadata.last_migrate_reason;
            (*owner).pid = metadata.pid;
            (*owner).tgid = metadata.tgid;
            (*owner).ts_nsec = metadata.ts_nsec;
            core::ptr::copy_nonoverlapping(
                metadata.comm.as_ptr(),
                (*owner).comm.as_mut_ptr(),
                COMM_LEN,
            );
            bindings::__set_bit(OWNER_BIT, core::ptr::addr_of_mut!((*page_ext).flags));
            bindings::__set_bit(ALLOCATED_BIT, core::ptr::addr_of_mut!((*page_ext).flags));
        }
        // SAFETY: The same allocation bounds the retained iterator.
        page_ext = unsafe {
            bindings::rust_helper_page_owner_iter_next(iter.as_mut_ptr(), count as c_ulong)
        };
    }
    rcu_read_unlock();
}

/// Publishes one free record across the complete allocation.
///
/// # Safety
///
/// `page` must identify a live allocation of `1 << order` pages.
unsafe fn update_free(page: *mut Page, handle: DepotStackHandle, order: u16, free_ts_nsec: u64) {
    let task = current_task_state();
    rcu_read_lock();
    let mut iter = core::mem::MaybeUninit::<PageExtIter>::uninit();
    let count = 1usize << order;
    // SAFETY: The iterator storage is valid and the allocation is live.
    let mut page_ext = unsafe {
        bindings::rust_helper_page_owner_iter_begin(iter.as_mut_ptr(), page, count as c_ulong)
    };
    while !page_ext.is_null() {
        let owner = owner_from_ext(page_ext);
        // SAFETY: The iterator returned the owner record for this page.
        unsafe {
            if handle != 0 {
                bindings::__clear_bit(ALLOCATED_BIT, core::ptr::addr_of_mut!((*page_ext).flags));
                (*owner).free_handle = handle;
            }
            (*owner).free_ts_nsec = free_ts_nsec;
            (*owner).free_pid = task.pid;
            (*owner).free_tgid = task.tgid;
        }
        // SAFETY: The same allocation bounds the retained iterator.
        page_ext = unsafe {
            bindings::rust_helper_page_owner_iter_next(iter.as_mut_ptr(), count as c_ulong)
        };
    }
    rcu_read_unlock();
}

/// Resets one allocation into free state.
///
/// # Safety
///
/// `page` must identify a live allocation of `1 << order` pages.
#[export]
unsafe extern "C" fn __reset_page_owner(page: *mut Page, order: u16) {
    record(Stage::Reset);
    if injected_failure(Stage::Reset) || page.is_null() {
        return;
    }

    let free_ts_nsec = local_clock();
    let page_ext = page_ext_get(page);
    if page_ext.is_null() {
        return;
    }
    // SAFETY: The extension belongs to the live allocation.
    let alloc_handle = unsafe { owner_from_ext(page_ext).read().handle };
    page_ext_put(page_ext);

    // SAFETY: The allocation remains live and the no-warn policy disables spins.
    let handle = unsafe { save_stack(NOWARN_GFP) };
    // SAFETY: The allocation remains live and has the supplied order.
    unsafe { update_free(page, handle, order, free_ts_nsec) };

    if alloc_handle != early_handle() {
        let nr_pages = 1i32 << order;
        if stack_dec(alloc_handle, nr_pages) {
            warn_zero(alloc_handle);
        }
    }
}

/// Publishes the allocation owner, task, timestamp, and stack handle.
///
/// # Safety
///
/// `page` must identify a live allocation of `1 << order` pages.
#[inline(never)]
#[export]
unsafe extern "C" fn __set_page_owner(page: *mut Page, order: u16, gfp_mask: Gfp) {
    record(Stage::Set);
    if injected_failure(Stage::Set) || page.is_null() {
        return;
    }

    let ts_nsec = local_clock();
    // SAFETY: The caller supplies a context accepted by the allocation GFP mask.
    let handle = unsafe { save_stack(gfp_mask) };
    let task = current_task_state();
    let metadata = OwnerMetadata {
        handle,
        order,
        gfp_mask,
        last_migrate_reason: NEVER_MIGRATED,
        ts_nsec,
        pid: task.pid,
        tgid: task.tgid,
        comm: task.comm,
    };
    // SAFETY: The allocation remains live and has the supplied order.
    unsafe { update_owner(page, metadata) };
    stack_inc(handle, gfp_mask, 1i32 << order);
}

/// Records the last reason that selected a folio for migration.
///
/// # Safety
///
/// `folio` must identify a live folio.
#[export]
unsafe extern "C" fn __folio_set_owner_migrate_reason(folio: *mut Folio, reason: MigrateReason) {
    record(Stage::MigrateReason);
    if injected_failure(Stage::MigrateReason) || folio.is_null() {
        return;
    }

    let page_ext = page_ext_get(folio_page(folio));
    if page_ext.is_null() {
        return;
    }
    let owner = owner_from_ext(page_ext);
    // SAFETY: The extension belongs to the live folio.
    unsafe { (*owner).last_migrate_reason = reason as i16 };
    page_ext_put(page_ext);
}

/// Propagates the new order after splitting one allocation.
///
/// # Safety
///
/// `page` must identify a live allocation that covered `1 << old_order` pages.
#[export]
unsafe extern "C" fn __split_page_owner(page: *mut Page, old_order: c_int, new_order: c_int) {
    record(Stage::Split);
    if injected_failure(Stage::Split) || page.is_null() || old_order < 0 {
        return;
    }

    rcu_read_lock();
    let count = 1usize << old_order;
    let mut iter = core::mem::MaybeUninit::<PageExtIter>::uninit();
    // SAFETY: The iterator storage is valid and the allocation is live.
    let mut page_ext = unsafe {
        bindings::rust_helper_page_owner_iter_begin(iter.as_mut_ptr(), page, count as c_ulong)
    };
    while !page_ext.is_null() {
        let owner = owner_from_ext(page_ext);
        // SAFETY: The iterator returned one owner record from the allocation.
        unsafe { (*owner).order = new_order as u16 };
        // SAFETY: The same allocation bounds the retained iterator.
        page_ext = unsafe {
            bindings::rust_helper_page_owner_iter_next(iter.as_mut_ptr(), count as c_ulong)
        };
    }
    rcu_read_unlock();
}

/// Copies owner and free records between a migration source and destination.
///
/// # Safety
///
/// Both folios must identify live allocations that are valid migration
/// counterparts.
#[export]
unsafe extern "C" fn __folio_copy_owner(newfolio: *mut Folio, old: *mut Folio) {
    record(Stage::Copy);
    if injected_failure(Stage::Copy) || newfolio.is_null() || old.is_null() {
        return;
    }

    let old_page_ext = page_ext_get(folio_page(old));
    if old_page_ext.is_null() {
        return;
    }
    let old_owner = owner_from_ext(old_page_ext);
    let old_metadata = metadata_from_owner(old_owner);
    let old_free_ts_nsec = {
        // SAFETY: The extension remains associated with the live source folio.
        unsafe { (*old_owner).free_ts_nsec }
    };
    page_ext_put(old_page_ext);

    let new_page_ext = page_ext_get(folio_page(newfolio));
    if new_page_ext.is_null() {
        return;
    }
    let new_owner = owner_from_ext(new_page_ext);
    let migrate_handle = {
        // SAFETY: The extension belongs to the live destination folio.
        unsafe { (*new_owner).handle }
    };
    let replacement_order = {
        // SAFETY: The extension belongs to the live destination folio.
        unsafe { (*new_owner).order }
    };
    page_ext_put(new_page_ext);

    // SAFETY: The destination remains a live migration allocation.
    unsafe { update_owner(folio_page(newfolio), old_metadata) };
    // The destination inherits free history while preserving its original
    // allocation handle for the source-side balance.
    // SAFETY: The destination matches the source allocation order.
    unsafe {
        update_free(
            folio_page(newfolio),
            0,
            old_metadata.order,
            old_free_ts_nsec,
        )
    };
    rcu_read_lock();
    let count = 1usize << replacement_order;
    let mut iter = core::mem::MaybeUninit::<PageExtIter>::uninit();
    // SAFETY: The source remains live for the migration handoff.
    let mut page_ext = unsafe {
        bindings::rust_helper_page_owner_iter_begin(
            iter.as_mut_ptr(),
            folio_page(old),
            count as c_ulong,
        )
    };
    while !page_ext.is_null() {
        let owner = owner_from_ext(page_ext);
        // SAFETY: The iterator returned one source owner record.
        unsafe { (*owner).handle = migrate_handle };
        // SAFETY: The source allocation bounds the retained iterator.
        page_ext = unsafe {
            bindings::rust_helper_page_owner_iter_next(iter.as_mut_ptr(), count as c_ulong)
        };
    }
    rcu_read_unlock();
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_owner_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    TEST_TASK.store(current_task(), Ordering::Release);
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_owner_test_stop() {
    CAPTURE_TASK.store(0, Ordering::Release);
    TEST_TASK.store(0, Ordering::Release);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Release);
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_owner_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_owner_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_owner_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_owner_test_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    record(match stage {
        bindings::RUST_PAGE_OWNER_TEST_STAGE_SET => Stage::Set,
        bindings::RUST_PAGE_OWNER_TEST_STAGE_RESET => Stage::Reset,
        bindings::RUST_PAGE_OWNER_TEST_STAGE_MIGRATE_REASON => Stage::MigrateReason,
        bindings::RUST_PAGE_OWNER_TEST_STAGE_SPLIT => Stage::Split,
        _ => Stage::Copy,
    });
    inject_index(stage)
}

#[cfg(CONFIG_PAGE_OWNER_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_page_owner_test_observe_concurrent() {
    for count in &STAGE_COUNTS {
        count.fetch_add(1, Ordering::Relaxed);
    }
}
