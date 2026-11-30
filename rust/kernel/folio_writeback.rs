// SPDX-License-Identifier: GPL-2.0

//! Native folio dirty and writeback state transitions.
//!
//! Rust owns dirtying and cancellation decisions, clear-for-I/O policy,
//! redirty handling, writeback tag transitions, completion ordering, and
//! reclaim wakeup decisions. C retains the folio and xarray layouts, flags,
//! locks, filesystem callbacks, inode and BDI accounting, memory-cgroup
//! tracking, tracepoints, architecture access, and reclaim primitives.

use crate::bindings;
use crate::ffi::c_long;
use core::{
    ffi::{c_int, c_uint},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

type Folio = bindings::folio;
type Mapping = bindings::address_space;
type WritebackControl = bindings::writeback_control;
type Wb = bindings::bdi_writeback;
type XaLock = bindings::folio_writeback_xa_lock;
type WbCookie = bindings::folio_writeback_cookie;

#[cfg(CONFIG_FOLIO_WRITEBACK_KUNIT_TEST)]
const BRANCH_MARK_CALLBACK: c_uint = 1 << 0;
#[cfg(CONFIG_FOLIO_WRITEBACK_KUNIT_TEST)]
const BRANCH_MARK_NOOP: c_uint = 1 << 1;
#[cfg(CONFIG_FOLIO_WRITEBACK_KUNIT_TEST)]
const BRANCH_CLEAN_ACCOUNTED: c_uint = 1 << 2;
#[cfg(CONFIG_FOLIO_WRITEBACK_KUNIT_TEST)]
const BRANCH_START_TAGS: c_uint = 1 << 3;
#[cfg(CONFIG_FOLIO_WRITEBACK_KUNIT_TEST)]
const BRANCH_CLEAR_DIRTY_TAG: c_uint = 1 << 4;
#[cfg(CONFIG_FOLIO_WRITEBACK_KUNIT_TEST)]
const BRANCH_CLEAR_TOWRITE: c_uint = 1 << 5;
const PAGECACHE_TAG_DIRTY: c_uint = 0;
const PAGECACHE_TAG_WRITEBACK: c_uint = 1;
const PAGECACHE_TAG_TOWRITE: c_uint = 2;

fn mark_has_mapping(has_mapping: bool) -> bool {
    has_mapping
}

fn clear_is_accounted(has_mapping: bool, can_writeback: bool) -> bool {
    has_mapping && can_writeback
}

fn start_uses_tags(has_mapping: bool, use_tags: bool) -> bool {
    has_mapping && use_tags
}

#[inline]
fn mapping(folio: *const Folio) -> *mut Mapping {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_mapping(folio) }
}

#[inline]
fn nr_pages(folio: *const Folio) -> c_long {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_nr_pages(folio) }
}

#[inline]
fn folio_index(folio: *const Folio) -> usize {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_index(folio) as usize }
}

#[inline]
fn can_writeback(mapping: *mut Mapping) -> bool {
    // SAFETY: The caller supplies the mapping retained by a live folio.
    unsafe { bindings::rust_folio_wb_can_writeback(mapping) }
}

#[inline]
fn use_writeback_tags(mapping: *const Mapping) -> bool {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_folio_wb_uses_tags(mapping) }
}

#[inline]
fn test_reclaim(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_test_reclaim(folio) }
}

#[inline]
fn clear_reclaim(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_clear_reclaim(folio) };
}

#[inline]
fn test_dirty(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_test_dirty(folio) }
}

#[inline]
fn test_clear_dirty(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_test_clear_dirty(folio) }
}

#[inline]
fn clear_dirty(folio: *mut Folio) {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_clear_dirty(folio) };
}

#[inline]
fn test_writeback(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_test_writeback(folio) }
}

#[inline]
fn set_writeback(folio: *mut Folio) {
    // SAFETY: The caller owns the folio and checked the transition.
    unsafe { bindings::rust_helper_folio_writeback_set_writeback(folio) };
}

#[inline]
fn locked(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_locked(folio) }
}

#[inline]
fn uptodate(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_uptodate(folio) }
}

#[inline]
fn swapcache(folio: *const Folio) -> bool {
    // SAFETY: The caller supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_swapcache(folio) }
}

#[inline]
fn is_shmem_mapping(mapping: *const Mapping) -> bool {
    // SAFETY: The caller supplies a live mapping.
    unsafe { bindings::rust_folio_wb_shmem(mapping) }
}

#[inline]
fn lock_folio(folio: *mut Folio) {
    // SAFETY: The caller permits sleep and owns a live folio.
    unsafe { bindings::rust_helper_folio_writeback_lock_folio(folio) };
}

#[inline]
fn unlock_folio(folio: *mut Folio) {
    // SAFETY: The caller owns the folio lock.
    unsafe { bindings::rust_helper_folio_writeback_unlock_folio(folio) };
}

#[inline]
fn mkclean(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the folio lock.
    unsafe { bindings::rust_helper_folio_writeback_mkclean(folio) }
}

#[inline]
fn dirty_folio(mapping: *mut Mapping, folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live mapped folio.
    unsafe { bindings::rust_helper_folio_writeback_dirty_folio(mapping, folio) }
}

#[inline]
fn noop_dirty_folio(folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies a live folio without a mapping.
    unsafe { bindings::rust_helper_folio_writeback_noop_dirty_folio(folio) }
}

#[inline]
fn filemap_dirty_folio(mapping: *mut Mapping, folio: *mut Folio) -> bool {
    // SAFETY: The caller supplies the mapping retained by the folio.
    unsafe { bindings::rust_folio_wb_filemap_dirty(mapping, folio) }
}

#[inline]
fn xa_lock(mapping: *mut Mapping) -> XaLock {
    let mut lock = MaybeUninit::<XaLock>::uninit();
    // SAFETY: The helper initializes interrupt state and acquires the mapping
    // xarray lock.
    unsafe { bindings::rust_helper_folio_writeback_xa_lock(mapping, lock.as_mut_ptr()) };
    // SAFETY: The helper initialized every field.
    unsafe { lock.assume_init() }
}

#[inline]
fn xa_unlock(mapping: *mut Mapping, lock: *const XaLock) {
    // SAFETY: The matching helper acquired the xarray lock.
    unsafe { bindings::rust_folio_wb_xa_unlock(mapping, lock) };
}

#[inline]
fn mapping_live(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the mapping xarray lock and supplies a live folio.
    unsafe { bindings::rust_helper_folio_writeback_mapping_live(folio) }
}

#[inline]
fn warn_swapcache() {
    // SAFETY: This preserves the original state invariant diagnostic.
    unsafe { bindings::rust_helper_folio_writeback_warn_swapcache() };
}

#[inline]
fn warn_not_uptodate() {
    // SAFETY: This preserves the original state invariant diagnostic.
    unsafe { bindings::rust_helper_folio_writeback_warn_not_uptodate() };
}

#[inline]
fn account_dirtied(mapping: *mut Mapping, folio: *mut Folio) {
    // SAFETY: The caller holds the mapping xarray lock.
    unsafe { bindings::rust_helper_folio_writeback_account_dirtied(mapping, folio) };
}

#[inline]
fn set_xa_mark(mapping: *mut Mapping, index: usize, mark: c_uint) {
    // SAFETY: The caller holds the mapping xarray lock.
    unsafe { bindings::rust_helper_folio_writeback_set_xa_mark(mapping, index, mark) };
}

#[inline]
fn clear_xa_mark(mapping: *mut Mapping, index: usize, mark: c_uint) {
    // SAFETY: The caller holds the mapping xarray lock.
    unsafe { bindings::rust_helper_folio_writeback_clear_xa_mark(mapping, index, mark) };
}

#[inline]
fn mapping_tagged(mapping: *const Mapping, mark: c_uint) -> bool {
    // SAFETY: The caller holds the mapping xarray lock.
    unsafe { bindings::rust_folio_wb_mapping_tagged(mapping, mark) }
}

fn wb_begin(mapping: *mut Mapping) -> (*mut Wb, WbCookie) {
    let mut cookie = MaybeUninit::<WbCookie>::uninit();
    // SAFETY: The helper initializes the cookie and returns the stable inode
    // writeback association.
    let wb =
        unsafe { bindings::rust_helper_folio_writeback_wb_begin(mapping, cookie.as_mut_ptr()) };
    // SAFETY: The helper initialized every field.
    (wb, unsafe { cookie.assume_init() })
}

#[inline]
fn wb_end(mapping: *mut Mapping, cookie: *mut WbCookie) {
    // SAFETY: `cookie` comes from a matching begin helper.
    unsafe { bindings::rust_helper_folio_writeback_wb_end(mapping, cookie) };
}

#[inline]
fn account_cleaned(folio: *mut Folio, wb: *mut Wb) {
    // SAFETY: The caller holds the matching writeback association.
    unsafe { bindings::rust_helper_folio_writeback_account_cleaned(folio, wb) };
}

#[inline]
fn account_cleared_io(folio: *mut Folio, wb: *mut Wb) {
    // SAFETY: The caller holds the matching writeback association.
    unsafe { bindings::rust_helper_folio_writeback_account_cleared_io(folio, wb) };
}

#[inline]
fn adjust_redirty(folio: *mut Folio, wb: *mut Wb, nr: c_long) {
    // SAFETY: The caller holds the matching writeback association.
    unsafe { bindings::rust_helper_folio_writeback_adjust_redirty(folio, wb, nr) };
}

#[inline]
fn wbc_skip(wbc: *mut WritebackControl, nr: c_long) {
    // SAFETY: The caller supplies a live writeback control.
    unsafe { bindings::rust_helper_folio_writeback_wbc_skip(wbc, nr) };
}

#[inline]
fn start_account(mapping: *mut Mapping, folio: *mut Folio, on_wblist: bool) {
    // SAFETY: The caller holds the mapping xarray lock.
    unsafe { bindings::rust_helper_folio_writeback_start_account(mapping, folio, on_wblist) };
}

#[inline]
fn start_stats(folio: *mut Folio) {
    // SAFETY: The caller transitioned the folio into writeback.
    unsafe { bindings::rust_helper_folio_writeback_start_stats(folio) };
}

#[inline]
fn end_account(mapping: *mut Mapping, folio: *mut Folio) {
    // SAFETY: The caller holds the mapping xarray lock.
    unsafe { bindings::rust_helper_folio_writeback_end_account(mapping, folio) };
}

#[inline]
fn end_stats(folio: *mut Folio) {
    // SAFETY: The caller transitioned the folio out of writeback.
    unsafe { bindings::rust_helper_folio_writeback_end_stats(folio) };
}

#[inline]
fn xor_writeback(folio: *mut Folio) -> bool {
    // SAFETY: The caller holds the folio lock state required by the flag helper.
    unsafe { bindings::rust_helper_folio_writeback_xor_writeback(folio) }
}

#[inline]
fn make_accessible(folio: *mut Folio) -> c_int {
    // SAFETY: The caller supplies a live folio entering writeback.
    unsafe { bindings::rust_helper_folio_writeback_make_accessible(folio) }
}

#[inline]
fn vm_bug_if(condition: bool, folio: *mut Folio) {
    // SAFETY: The caller detected the original state invariant condition.
    unsafe { bindings::rust_helper_folio_writeback_vm_bug_if(condition, folio) };
}

#[inline]
fn rotate_reclaimable(folio: *mut Folio) {
    // SAFETY: The caller cleared reclaim on a live writeback folio.
    unsafe { bindings::rust_helper_folio_writeback_rotate_reclaimable(folio) };
}

#[inline]
fn wake_writeback(folio: *mut Folio) {
    // SAFETY: The caller cleared writeback and observed waiters.
    unsafe { bindings::rust_helper_folio_writeback_wake(folio) };
}

#[inline]
fn acct_reclaim(folio: *mut Folio) {
    // SAFETY: The caller completed writeback on a live folio.
    unsafe { bindings::rust_helper_folio_writeback_acct_reclaim(folio) };
}

/// Marks a mapped folio dirty through its filesystem callback.
fn mark_dirty_core(folio: *mut Folio) -> bool {
    let mapping = mapping(folio);
    if mark_has_mapping(!mapping.is_null()) {
        if test_reclaim(folio) {
            clear_reclaim(folio);
        }
        dirty_folio(mapping, folio)
    } else {
        noop_dirty_folio(folio)
    }
}

/// Marks a folio dirty.
///
/// # Safety
///
/// `folio` must remain live and protected from truncation.
#[export]
unsafe extern "C" fn rust_folio_mark_dirty_core(folio: *mut Folio) -> bool {
    mark_dirty_core(folio)
}

/// Locks a folio, marks it dirty, and unlocks it.
///
/// # Safety
///
/// `folio` must remain live for the call.
#[export]
unsafe extern "C" fn rust_folio_mark_dirty_lock_core(folio: *mut Folio) -> bool {
    lock_folio(folio);
    let ret = mark_dirty_core(folio);
    unlock_folio(folio);
    ret
}

/// Marks a folio and page-cache dirty after writeback declined it.
///
/// # Safety
///
/// `wbc` and `folio` must be live and `folio` must belong to its mapping.
#[export]
unsafe extern "C" fn rust_folio_redirty_for_writepage_core(
    wbc: *mut WritebackControl,
    folio: *mut Folio,
) -> bool {
    let mapping = mapping(folio);
    let nr = nr_pages(folio);

    wbc_skip(wbc, nr);
    let ret = filemap_dirty_folio(mapping, folio);
    if !mapping.is_null() && can_writeback(mapping) {
        let (wb, mut cookie) = wb_begin(mapping);
        adjust_redirty(folio, wb, nr);
        wb_end(mapping, ptr::from_mut(&mut cookie));
    }
    ret
}

/// Marks the folio and page-cache dirty.
///
/// # Safety
///
/// `folio` and `mapping` must be live and protected from truncation.
#[export]
unsafe extern "C" fn __folio_mark_dirty(folio: *mut Folio, mapping: *mut Mapping, warn: c_int) {
    if swapcache(folio) || is_shmem_mapping(mapping) {
        warn_swapcache();
    }

    let lock = xa_lock(mapping);
    if mapping_live(folio) {
        if warn != 0 && !uptodate(folio) {
            warn_not_uptodate();
        }
        account_dirtied(mapping, folio);
        set_xa_mark(mapping, folio_index(folio), PAGECACHE_TAG_DIRTY);
    }
    xa_unlock(mapping, ptr::from_ref(&lock));
}

/// Cancels the folio dirty bit and its accounting.
///
/// # Safety
///
/// `folio` must remain live and protected from truncation.
#[export]
unsafe extern "C" fn rust_folio_cancel_dirty_core(folio: *mut Folio) {
    let mapping = mapping(folio);
    if can_writeback(mapping) {
        let (wb, mut cookie) = wb_begin(mapping);
        if test_clear_dirty(folio) {
            account_cleaned(folio, wb);
        }
        wb_end(mapping, ptr::from_mut(&mut cookie));
    } else {
        clear_dirty(folio);
    }
}

/// Clears dirty state while preparing a locked folio for writeout.
///
/// # Safety
///
/// `folio` must be live and locked.
#[export]
unsafe extern "C" fn rust_folio_clear_dirty_for_io_core(folio: *mut Folio) -> bool {
    vm_bug_if(!locked(folio), folio);

    let mapping = mapping(folio);
    if clear_is_accounted(
        !mapping.is_null(),
        !mapping.is_null() && can_writeback(mapping),
    ) {
        if mkclean(folio) {
            mark_dirty_core(folio);
        }

        let (wb, mut cookie) = wb_begin(mapping);
        let ret = if test_clear_dirty(folio) {
            account_cleared_io(folio, wb);
            true
        } else {
            false
        };
        wb_end(mapping, ptr::from_mut(&mut cookie));
        ret
    } else {
        test_clear_dirty(folio)
    }
}

/// Starts writeback on a locked folio.
///
/// # Safety
///
/// `folio` must be live, locked, and not already under writeback.
#[export]
unsafe extern "C" fn rust_folio_start_writeback_core(folio: *mut Folio, keep_write: bool) {
    vm_bug_if(test_writeback(folio) || !locked(folio), folio);

    let mapping = mapping(folio);
    let has_mapping = !mapping.is_null();
    if start_uses_tags(has_mapping, has_mapping && use_writeback_tags(mapping)) {
        let lock = xa_lock(mapping);
        set_writeback(folio);
        let on_wblist = mapping_tagged(mapping, PAGECACHE_TAG_WRITEBACK);
        set_xa_mark(mapping, folio_index(folio), PAGECACHE_TAG_WRITEBACK);
        start_account(mapping, folio, on_wblist);
        if !test_dirty(folio) {
            clear_xa_mark(mapping, folio_index(folio), PAGECACHE_TAG_DIRTY);
        }
        if !keep_write {
            clear_xa_mark(mapping, folio_index(folio), PAGECACHE_TAG_TOWRITE);
        }
        xa_unlock(mapping, ptr::from_ref(&lock));
    } else {
        set_writeback(folio);
    }

    start_stats(folio);
    vm_bug_if(make_accessible(folio) != 0, folio);
}

/// Ends writeback state and accounting for a folio.
///
/// # Safety
///
/// `folio` must be live and currently under writeback.
#[export]
unsafe extern "C" fn __folio_end_writeback(folio: *mut Folio) -> bool {
    let mapping = mapping(folio);
    let has_mapping = !mapping.is_null();
    let ret = if start_uses_tags(has_mapping, has_mapping && use_writeback_tags(mapping)) {
        let lock = xa_lock(mapping);
        let ret = xor_writeback(folio);
        end_account(mapping, folio);
        xa_unlock(mapping, ptr::from_ref(&lock));
        ret
    } else {
        xor_writeback(folio)
    };

    end_stats(folio);
    ret
}

/// Ends writeback without the optional dropbehind cleanup.
///
/// # Safety
///
/// `folio` must be live and currently under writeback.
#[export]
unsafe extern "C" fn folio_end_writeback_no_dropbehind(folio: *mut Folio) {
    vm_bug_if(!test_writeback(folio), folio);

    if test_reclaim(folio) {
        clear_reclaim(folio);
        rotate_reclaimable(folio);
    }

    // SAFETY: The caller supplied a live writeback folio.
    if unsafe { __folio_end_writeback(folio) } {
        wake_writeback(folio);
    }
    acct_reclaim(folio);
}

/// Returns the branch decisions used by the dirty and writeback state machine.
#[cfg(CONFIG_FOLIO_WRITEBACK_KUNIT_TEST)]
#[export]
extern "C" fn rust_folio_writeback_test_branch_mask(
    has_mapping: bool,
    can_writeback: bool,
    use_tags: bool,
    dirty: bool,
    keep_write: bool,
) -> c_uint {
    let mut mask = 0;
    if mark_has_mapping(has_mapping) {
        mask |= BRANCH_MARK_CALLBACK;
    } else {
        mask |= BRANCH_MARK_NOOP;
    }
    if clear_is_accounted(has_mapping, can_writeback) {
        mask |= BRANCH_CLEAN_ACCOUNTED;
    }
    if start_uses_tags(has_mapping, use_tags) {
        mask |= BRANCH_START_TAGS;
    }
    if !dirty {
        mask |= BRANCH_CLEAR_DIRTY_TAG;
    }
    if !keep_write {
        mask |= BRANCH_CLEAR_TOWRITE;
    }
    mask
}
