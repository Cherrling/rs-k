// SPDX-License-Identifier: GPL-2.0-only

//! Native page-cache insertion, lookup, and removal policy.
//!
//! Rust owns validation order, reference and accounting transitions, insertion
//! rollback, lookup retry and creation policy, locking decisions, LRU
//! placement, removal ordering, and free-callback sequencing. C retains the
//! address-space and folio layouts, xarray operations, locks, memory-cgroup
//! charging, NUMA allocation, protocols, and statistics and trace primitives.

use crate::bindings;
use crate::ffi::c_long;
use core::ffi::{c_int, c_uint};
use macros::export;

type Folio = bindings::folio;
type Mapping = bindings::address_space;
type Memcg = bindings::mem_cgroup;
type Mempolicy = bindings::mempolicy;

const FGP_ACCESSED: c_uint = bindings::RUST_FILEMAP_FGP_ACCESSED;
const FGP_LOCK: c_uint = bindings::RUST_FILEMAP_FGP_LOCK;
const FGP_CREAT: c_uint = bindings::RUST_FILEMAP_FGP_CREAT;
const FGP_WRITE: c_uint = bindings::RUST_FILEMAP_FGP_WRITE;
const FGP_NOFS: c_uint = bindings::RUST_FILEMAP_FGP_NOFS;
const FGP_NOWAIT: c_uint = bindings::RUST_FILEMAP_FGP_NOWAIT;
const FGP_FOR_MMAP: c_uint = bindings::RUST_FILEMAP_FGP_FOR_MMAP;
const FGP_STABLE: c_uint = bindings::RUST_FILEMAP_FGP_STABLE;
const FGP_DONTCACHE: c_uint = bindings::RUST_FILEMAP_FGP_DONTCACHE;
const FGP_ORDER_SHIFT: c_uint = bindings::RUST_FILEMAP_FGP_ORDER_SHIFT;

#[cfg(CONFIG_FILEMAP_PAGE_CACHE_KUNIT_TEST)]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes the focused test-only state.
    unsafe { bindings::rust_helper_filemap_test_fail(stage) }
}

#[cfg(not(CONFIG_FILEMAP_PAGE_CACHE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

fn error_ptr(error: c_int) -> *mut Folio {
    // SAFETY: Error pointers encode a negative errno in an otherwise unused
    // pointer representation.
    unsafe { bindings::ERR_PTR(error as c_long).cast() }
}

#[inline]
fn bug() {
    // SAFETY: The caller detected a contract violation retained from the C
    // implementation.
    unsafe { bindings::rust_helper_filemap_bug() };
}

#[inline]
fn folio_locked(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_locked(folio) }
}

#[inline]
fn folio_swapbacked(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_swapbacked(folio) }
}

#[inline]
fn folio_order(folio: *mut Folio) -> c_uint {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_order(folio) }
}

#[inline]
fn folio_nr_pages(folio: *mut Folio) -> c_long {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_nr_pages(folio) }
}

#[inline]
fn folio_contains(folio: *mut Folio, index: usize) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_contains(folio, index) }
}

#[inline]
fn folio_mapping(folio: *mut Folio) -> *mut Mapping {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_mapping(folio) }
}

#[inline]
fn set_mapping_index(mapping: *mut Mapping, folio: *mut Folio, index: usize) {
    // SAFETY: The caller supplies live page-cache objects.
    unsafe { bindings::rust_helper_filemap_set_mapping_index(mapping, folio, index) };
}

#[inline]
fn clear_mapping(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_clear_mapping(folio) };
}

#[inline]
fn folio_active(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_active(folio) }
}

#[inline]
fn folio_idle(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_idle(folio) }
}

#[inline]
fn folio_dirty(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_filemap_folio_dirty(folio) }
}

#[inline]
fn folio_ref_add(folio: *mut Folio, nr: c_long) {
    // SAFETY: The caller owns the folio and adds page-cache references.
    unsafe { bindings::rust_helper_filemap_folio_ref_add(folio, nr) };
}

#[inline]
fn folio_ref_sub(folio: *mut Folio, nr: c_long) {
    // SAFETY: The caller owns the references being dropped.
    unsafe { bindings::rust_helper_filemap_folio_ref_sub(folio, nr) };
}

#[inline]
fn folio_set_locked(folio: *mut Folio) {
    // SAFETY: The caller owns the folio and owns its lock state transition.
    unsafe { bindings::rust_helper_filemap_folio_set_locked(folio) };
}

#[inline]
fn folio_clear_locked(folio: *mut Folio) {
    // SAFETY: The caller owns the lock state added by insertion.
    unsafe { bindings::rust_helper_filemap_folio_clear_locked(folio) };
}

#[inline]
fn folio_trylock(folio: *mut Folio) -> bool {
    // SAFETY: The caller owns a live folio reference.
    unsafe { bindings::rust_helper_filemap_folio_trylock(folio) }
}

#[inline]
fn folio_lock(folio: *mut Folio) {
    // SAFETY: The caller owns a live folio reference and permits sleep.
    unsafe { bindings::rust_helper_filemap_folio_lock(folio) };
}

#[inline]
fn folio_unlock(folio: *mut Folio) {
    // SAFETY: The caller owns the folio lock.
    unsafe { bindings::rust_helper_filemap_folio_unlock(folio) };
}

#[inline]
fn folio_put(folio: *mut Folio) {
    // SAFETY: The caller transfers one folio reference.
    unsafe { bindings::rust_helper_filemap_folio_put(folio) };
}

#[inline]
fn folio_put_refs(folio: *mut Folio, nr: c_long) {
    // SAFETY: The caller transfers `nr` folio references.
    unsafe { bindings::rust_helper_filemap_folio_put_refs(folio, nr) };
}

#[inline]
fn folio_mark_accessed(folio: *mut Folio) {
    // SAFETY: The caller owns a live folio reference.
    unsafe { bindings::rust_helper_filemap_folio_mark_accessed(folio) };
}

#[inline]
fn folio_clear_idle(folio: *mut Folio) {
    // SAFETY: The caller owns a live folio reference.
    unsafe { bindings::rust_helper_filemap_folio_clear_idle(folio) };
}

#[inline]
fn folio_set_referenced(folio: *mut Folio) {
    // SAFETY: The caller owns a newly allocated folio.
    unsafe { bindings::rust_helper_filemap_folio_set_referenced(folio) };
}

#[inline]
fn folio_set_dropbehind(folio: *mut Folio) {
    // SAFETY: The caller owns a newly allocated folio.
    unsafe { bindings::rust_helper_filemap_folio_set_dropbehind(folio) };
}

#[inline]
fn folio_test_clear_dropbehind(folio: *mut Folio) -> bool {
    // SAFETY: The caller owns a live folio reference.
    unsafe { bindings::rust_helper_filemap_folio_test_clear_dropbehind(folio) }
}

#[inline]
fn folio_wait_stable(folio: *mut Folio) {
    // SAFETY: The caller owns a live folio reference and permits sleep.
    unsafe { bindings::rust_helper_filemap_folio_wait_stable(folio) };
}

#[inline]
fn folio_add_lru(folio: *mut Folio) {
    // SAFETY: The caller inserted the folio into the page cache.
    unsafe { bindings::rust_helper_filemap_folio_add_lru(folio) };
}

#[inline]
fn mapping_min_order(mapping: *const Mapping) -> c_uint {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_helper_filemap_min_order(mapping) }
}

#[inline]
fn mapping_max_order(mapping: *const Mapping) -> c_uint {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_helper_filemap_max_order(mapping) }
}

#[inline]
fn mapping_kernel_file(mapping: *const Mapping) -> bool {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_helper_filemap_kernel_file(mapping) }
}

#[inline]
fn mapping_shrinkable(mapping: *const Mapping) -> bool {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_helper_filemap_shrinkable(mapping) }
}

#[inline]
fn mapping_can_writeback(mapping: *mut Mapping) -> bool {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_helper_filemap_can_writeback(mapping) }
}

#[inline]
fn mapping_align_index(mapping: *const Mapping, index: usize) -> usize {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_helper_filemap_align_index(mapping, index) }
}

#[inline]
fn mask_reclaim(gfp: bindings::gfp_t) -> bindings::gfp_t {
    // SAFETY: The helper only masks allocation policy bits.
    unsafe { bindings::rust_helper_filemap_mask_reclaim(gfp) }
}

#[inline]
fn gfp_set_write(gfp: bindings::gfp_t) -> bindings::gfp_t {
    // SAFETY: The helper only adds one allocation policy bit.
    unsafe { bindings::rust_helper_filemap_gfp_set_write(gfp) }
}

#[inline]
fn gfp_clear_fs(gfp: bindings::gfp_t) -> bindings::gfp_t {
    // SAFETY: The helper only clears one allocation policy bit.
    unsafe { bindings::rust_helper_filemap_gfp_clear_fs(gfp) }
}

#[inline]
fn gfp_nowait(gfp: bindings::gfp_t) -> bindings::gfp_t {
    // SAFETY: The helper applies the established nonblocking policy.
    unsafe { bindings::rust_helper_filemap_gfp_nowait(gfp) }
}

#[inline]
fn gfp_noretry_nowarn(gfp: bindings::gfp_t) -> bindings::gfp_t {
    // SAFETY: The helper applies the established large-folio retry policy.
    unsafe { bindings::rust_helper_filemap_gfp_noretry_nowarn(gfp) }
}

#[inline]
fn gfp_write(gfp: bindings::gfp_t) -> bool {
    // SAFETY: The helper only tests an allocation policy bit.
    unsafe { bindings::rust_helper_filemap_gfp_write(gfp) }
}

#[inline]
fn set_root_memcg() -> *mut Memcg {
    // SAFETY: The helper preserves and returns the previous active context.
    unsafe { bindings::rust_helper_filemap_set_root_memcg() }
}

#[inline]
fn restore_memcg(memcg: *mut Memcg) {
    // SAFETY: The caller supplies the value returned by `set_root_memcg`.
    unsafe { bindings::rust_helper_filemap_restore_memcg(memcg) };
}

#[inline]
fn charge_folio(folio: *mut Folio, gfp: bindings::gfp_t) -> c_int {
    // SAFETY: The caller owns an uncharged live folio.
    unsafe { bindings::rust_helper_filemap_charge_folio(folio, gfp) }
}

#[inline]
fn uncharge_folio(folio: *mut Folio) {
    // SAFETY: The caller charges the folio before this rollback.
    unsafe { bindings::rust_helper_filemap_uncharge_folio(folio) };
}

#[inline]
fn store_folio(
    mapping: *mut Mapping,
    folio: *mut Folio,
    index: usize,
    gfp: bindings::gfp_t,
    shadow: *mut *mut core::ffi::c_void,
) -> c_int {
    // SAFETY: The caller prepared the mapping, folio, index, and shadow slot.
    unsafe { bindings::rust_helper_filemap_store_folio(mapping, folio, index, gfp, shadow) }
}

#[inline]
fn trace_add(folio: *mut Folio) {
    // SAFETY: The folio is now present in the page cache.
    unsafe { bindings::rust_helper_filemap_trace_add(folio) };
}

#[inline]
fn trace_delete(folio: *mut Folio) {
    // SAFETY: The folio is still present and locked in the page cache.
    unsafe { bindings::rust_helper_filemap_trace_delete(folio) };
}

#[inline]
fn unaccount_folio(mapping: *mut Mapping, folio: *mut Folio) {
    // SAFETY: The caller holds the page-cache locks and owns the folio.
    unsafe { bindings::rust_helper_filemap_unaccount_folio(mapping, folio) };
}

#[inline]
fn delete_folio(mapping: *mut Mapping, folio: *mut Folio, shadow: *mut core::ffi::c_void) {
    // SAFETY: The caller holds the page-cache locks and owns the folio.
    unsafe { bindings::rust_helper_filemap_delete_folio(mapping, folio, shadow) };
}

#[inline]
fn workingset_refault(folio: *mut Folio, shadow: *mut core::ffi::c_void) {
    // SAFETY: The caller inserted the folio over the matching shadow entry.
    unsafe { bindings::rust_helper_filemap_workingset_refault(folio, shadow) };
}

#[inline]
fn kernel_file_add(folio: *mut Folio) {
    // SAFETY: The caller inserted a folio into a kernel-file mapping.
    unsafe { bindings::rust_helper_filemap_kernel_file_add(folio) };
}

#[inline]
fn dropbehind_cleanup(mapping: *mut Mapping, folio: *mut Folio) {
    // SAFETY: The caller cleared the dropbehind state on the live folio.
    unsafe { bindings::rust_helper_filemap_dropbehind_cleanup(mapping, folio) };
}

#[inline]
fn remove_lock(mapping: *mut Mapping) {
    // SAFETY: The caller supplies a live mapping with a locked folio.
    unsafe { bindings::rust_helper_filemap_remove_lock(mapping) };
}

#[inline]
fn remove_unlock(mapping: *mut Mapping) {
    // SAFETY: The caller acquired the matching xarray lock.
    unsafe { bindings::rust_helper_filemap_remove_unlock(mapping) };
}

#[inline]
fn remove_host_unlock(mapping: *mut Mapping) {
    // SAFETY: The caller acquired the matching inode lock.
    unsafe { bindings::rust_helper_filemap_remove_host_unlock(mapping) };
}

#[inline]
fn inode_lru_add(mapping: *mut Mapping) {
    // SAFETY: The caller holds the inode lock and mapping is shrinkable.
    unsafe { bindings::rust_helper_filemap_inode_lru_add(mapping) };
}

#[inline]
fn free_callback(mapping: *mut Mapping, folio: *mut Folio) {
    // SAFETY: The folio is removed from the mapping and still owns its refs.
    unsafe { bindings::rust_helper_filemap_free_callback(mapping, folio) };
}

#[inline]
fn get_entry(mapping: *mut Mapping, index: usize) -> *mut core::ffi::c_void {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_helper_filemap_get_entry(mapping, index) }
}

#[inline]
fn entry_is_value(entry: *const core::ffi::c_void) -> bool {
    // SAFETY: The caller supplies an entry returned by `get_entry`.
    unsafe { bindings::rust_helper_filemap_entry_is_value(entry) }
}

#[inline]
fn is_error(value: *const core::ffi::c_void) -> bool {
    // SAFETY: The caller supplies an error or normal pointer.
    unsafe { bindings::rust_helper_filemap_is_error(value) }
}

#[inline]
fn alloc_folio(gfp: bindings::gfp_t, order: c_uint, policy: *mut Mempolicy) -> *mut Folio {
    // SAFETY: The caller supplies the established allocation policy.
    unsafe { bindings::rust_helper_filemap_alloc_folio(gfp, order, policy) }
}

#[inline]
fn warn_missing_lock() {
    // SAFETY: The helper preserves the original diagnostics.
    unsafe { bindings::rust_helper_filemap_warn_missing_lock() };
}

#[inline]
fn warn_active(folio: *mut Folio) {
    // SAFETY: The helper preserves the original diagnostics.
    unsafe { bindings::rust_helper_filemap_warn_active(folio) };
}

/// Inserts a folio into a page-cache mapping.
///
/// # Safety
///
/// `mapping` and `folio` must be live. The caller must hold the folio lock.
unsafe fn add_folio_raw(
    mapping: *mut Mapping,
    folio: *mut Folio,
    index: usize,
    gfp: bindings::gfp_t,
    shadow: *mut *mut core::ffi::c_void,
) -> c_int {
    let order = folio_order(folio);
    let nr = folio_nr_pages(folio);

    if !folio_locked(folio)
        || folio_swapbacked(folio)
        || order < mapping_min_order(mapping)
        || index & (nr as usize - 1) != 0
    {
        bug();
    }

    let gfp = mask_reclaim(gfp);
    folio_ref_add(folio, nr);
    set_mapping_index(mapping, folio, index);

    if injected_failure(bindings::RUST_FILEMAP_TEST_FAIL_STORE) {
        clear_mapping(folio);
        folio_ref_sub(folio, nr);
        return -(bindings::ENOMEM as c_int);
    }

    let ret = store_folio(mapping, folio, index, gfp, shadow);
    if ret != 0 {
        clear_mapping(folio);
        folio_ref_sub(folio, nr);
        return ret;
    }

    trace_add(folio);
    0
}

/// Inserts a folio into the page cache.
///
/// # Safety
///
/// `mapping` and `folio` must be live and `folio` must be locked.
#[export]
unsafe extern "C" fn __filemap_add_folio(
    mapping: *mut Mapping,
    folio: *mut Folio,
    index: usize,
    gfp: bindings::gfp_t,
    shadow: *mut *mut core::ffi::c_void,
) -> c_int {
    // SAFETY: The caller satisfies the raw insertion contract.
    unsafe { add_folio_raw(mapping, folio, index, gfp, shadow) }
}

/// Charges and inserts a folio into the page cache.
///
/// # Safety
///
/// `mapping` and `folio` must be live and the folio must be unlocked.
#[export]
unsafe extern "C" fn filemap_add_folio(
    mapping: *mut Mapping,
    folio: *mut Folio,
    index: usize,
    gfp: bindings::gfp_t,
) -> c_int {
    let kernel_file = mapping_kernel_file(mapping);

    if injected_failure(bindings::RUST_FILEMAP_TEST_FAIL_ADD) {
        return -(bindings::ENOMEM as c_int);
    }

    let old_memcg = if kernel_file {
        set_root_memcg()
    } else {
        core::ptr::null_mut()
    };
    let ret = charge_folio(folio, gfp);
    if kernel_file {
        restore_memcg(old_memcg);
    }
    if ret != 0 {
        return ret;
    }

    folio_set_locked(folio);
    let mut shadow = core::ptr::null_mut();
    // SAFETY: `folio` is live, charged, locked, and has no mapping.
    let ret = unsafe { add_folio_raw(mapping, folio, index, gfp, &mut shadow) };
    if ret != 0 {
        uncharge_folio(folio);
        folio_clear_locked(folio);
        return ret;
    }

    if folio_active(folio) {
        warn_active(folio);
    }
    if !gfp_write(gfp) && !shadow.is_null() {
        workingset_refault(folio, shadow);
    }
    folio_add_lru(folio);
    if kernel_file {
        kernel_file_add(folio);
    }
    0
}

/// Removes a folio from its page cache under caller-owned locks.
///
/// # Safety
///
/// The folio must be live, locked, and present in the page cache. The caller
/// must hold the inode and xarray locks required by the original contract.
#[export]
unsafe extern "C" fn __filemap_remove_folio(folio: *mut Folio, shadow: *mut core::ffi::c_void) {
    let mapping = folio_mapping(folio);

    trace_delete(folio);
    unaccount_folio(mapping, folio);
    delete_folio(mapping, folio, shadow);
}

/// Removes a locked folio from the page cache and releases its cache refs.
///
/// # Safety
///
/// `folio` must be live, locked, and verified as present in the page cache.
#[export]
unsafe extern "C" fn filemap_remove_folio(folio: *mut Folio) {
    if !folio_locked(folio) {
        bug();
    }

    let mapping = folio_mapping(folio);
    remove_lock(mapping);
    // SAFETY: The caller owns the locked page-cache folio and both locks.
    unsafe { __filemap_remove_folio(folio, core::ptr::null_mut()) };
    remove_unlock(mapping);
    if mapping_shrinkable(mapping) {
        inode_lru_add(mapping);
    }
    remove_host_unlock(mapping);
    free_callback(mapping, folio);
    let nr = folio_nr_pages(folio);
    folio_put_refs(folio, nr);
}

/// Looks up an existing page-cache entry and applies lookup flags.
///
/// # Safety
///
/// `mapping` must remain live for the call and follow the lookup contract.
unsafe fn lookup_existing(
    mapping: *mut Mapping,
    index: usize,
    flags: c_uint,
) -> Option<*mut Folio> {
    loop {
        let mut entry = get_entry(mapping, index);
        if entry_is_value(entry) {
            entry = core::ptr::null_mut();
        }
        let folio = entry.cast::<Folio>();
        if folio.is_null() {
            return None;
        }

        if flags & FGP_LOCK != 0 {
            if flags & FGP_NOWAIT != 0 {
                if !folio_trylock(folio) {
                    folio_put(folio);
                    return Some(error_ptr(-(bindings::EAGAIN as c_int)));
                }
            } else {
                folio_lock(folio);
            }

            if folio_mapping(folio) != mapping {
                folio_unlock(folio);
                folio_put(folio);
                continue;
            }
            if !folio_contains(folio, index) {
                bug();
            }
        }

        if flags & FGP_ACCESSED != 0 {
            folio_mark_accessed(folio);
        } else if flags & FGP_WRITE != 0 && folio_idle(folio) {
            folio_clear_idle(folio);
        }

        if flags & FGP_STABLE != 0 {
            folio_wait_stable(folio);
        }
        return Some(folio);
    }
}

/// Allocates and inserts a new page-cache folio.
///
/// # Safety
///
/// `mapping` and optional `policy` must remain live for the call.
unsafe fn create_folio(
    mapping: *mut Mapping,
    mut index: usize,
    mut flags: c_uint,
    mut gfp: bindings::gfp_t,
    policy: *mut Mempolicy,
) -> *mut Folio {
    let min_order = mapping_min_order(mapping);
    let requested_order = (flags >> FGP_ORDER_SHIFT) as c_uint;
    let mut order = core::cmp::max(min_order, requested_order);
    index = mapping_align_index(mapping, index);

    if flags & FGP_WRITE != 0 && mapping_can_writeback(mapping) {
        gfp = gfp_set_write(gfp);
    }
    if flags & FGP_NOFS != 0 {
        gfp = gfp_clear_fs(gfp);
    }
    if flags & FGP_NOWAIT != 0 {
        gfp = gfp_nowait(gfp);
    }
    if flags & (FGP_LOCK | FGP_FOR_MMAP) == 0 {
        warn_missing_lock();
        flags |= FGP_LOCK;
    }

    if order > mapping_max_order(mapping) {
        order = mapping_max_order(mapping);
    }
    if index & ((1usize << order) - 1) != 0 {
        order = index.trailing_zeros();
    }

    let mut error = -(bindings::ENOMEM as c_int);
    loop {
        let alloc_gfp = if order > min_order {
            gfp_noretry_nowarn(gfp)
        } else {
            gfp
        };
        let folio = alloc_folio(alloc_gfp, order, policy);
        if !folio.is_null() {
            if flags & FGP_ACCESSED != 0 {
                folio_set_referenced(folio);
            }
            if flags & FGP_DONTCACHE != 0 {
                folio_set_dropbehind(folio);
            }

            // SAFETY: The newly allocated folio satisfies insertion.
            error = unsafe { filemap_add_folio(mapping, folio, index, gfp) };
            if error == 0 {
                if flags & FGP_FOR_MMAP != 0 {
                    folio_unlock(folio);
                }
                return folio;
            }
            folio_put(folio);
        }

        if order == min_order {
            break;
        }
        order -= 1;
    }

    if error == -(bindings::EEXIST as c_int) {
        // SAFETY: The mapping remains live and the caller owns the lookup.
        return unsafe { get_folio(mapping, index, flags, gfp, policy) };
    }
    if flags & FGP_NOWAIT != 0 && error == -(bindings::ENOMEM as c_int) {
        error = -(bindings::EAGAIN as c_int);
    }
    error_ptr(error)
}

/// Implements lookup and creation for a page-cache entry.
///
/// # Safety
///
/// `mapping` and optional `policy` must remain live for the call.
unsafe fn get_folio(
    mapping: *mut Mapping,
    mut index: usize,
    flags: c_uint,
    gfp: bindings::gfp_t,
    policy: *mut Mempolicy,
) -> *mut Folio {
    loop {
        // SAFETY: The caller supplies a live mapping and lookup policy.
        if let Some(folio) = unsafe { lookup_existing(mapping, index, flags) } {
            return folio;
        }
        if flags & FGP_CREAT == 0 {
            return error_ptr(-(bindings::ENOENT as c_int));
        }

        // SAFETY: The caller supplies the create policy and live mapping.
        let folio = unsafe { create_folio(mapping, index, flags, gfp, policy) };
        if folio == error_ptr(-(bindings::EEXIST as c_int)) {
            index = mapping_align_index(mapping, index);
            continue;
        }
        return folio;
    }
}

/// Finds or creates a folio in a page-cache mapping.
///
/// # Safety
///
/// `mapping` and optional `policy` must remain live for the call. Callers must
/// satisfy the original `__filemap_get_folio_mpol()` locking contract.
#[export]
unsafe extern "C" fn __filemap_get_folio_mpol(
    mapping: *mut Mapping,
    index: usize,
    flags: c_uint,
    gfp: bindings::gfp_t,
    policy: *mut Mempolicy,
) -> *mut Folio {
    // SAFETY: The caller supplies the page-cache lookup contract.
    let folio = unsafe { get_folio(mapping, index, flags, gfp, policy) };
    if folio.is_null() {
        return error_ptr(-(bindings::ENOENT as c_int));
    }
    if is_error(folio.cast()) {
        return folio;
    }

    if flags & FGP_DONTCACHE == 0 && folio_test_clear_dropbehind(folio) {
        if folio_dirty(folio) && mapping_can_writeback(mapping) {
            dropbehind_cleanup(mapping, folio);
        }
    }
    folio
}
