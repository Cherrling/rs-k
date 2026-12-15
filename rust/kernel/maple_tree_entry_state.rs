// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for advanced Maple Tree state operations.
//!
//! Rust owns the public traversal, preallocation, store, erase, and cleanup
//! entries. The existing native Rust strategy modules provide the state
//! transitions. C retains node layout, protected access, locking, allocation
//! primitives, trace delivery, and diagnostics.

use super::maple_tree_core::{
    lock_check, make_walkable, may_init_lock_check, reset, state_walk, MaState, MaWrState,
};
use super::maple_tree_find as find_impl;
use super::maple_tree_next as next_impl;
use super::maple_tree_prealloc as prealloc_impl;
use super::maple_tree_prev as prev_impl;
use super::maple_tree_store as store_impl;
use crate::bindings;
use core::ffi::c_void;
use core::ptr;
#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

const MA_STATE_PREALLOC: u8 = 1;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Next = 1,
    NextRange = 2,
    Prev = 3,
    PrevRange = 4,
    Find = 5,
    FindRange = 6,
    FindRev = 7,
    FindRangeRev = 8,
    Preallocate = 9,
    Store = 10,
    StoreGfp = 11,
    StorePrealloc = 12,
    Erase = 13,
    Destroy = 14,
}

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Complete = 1,
}

#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 14;
#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 2;
#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: Stage) {
    #[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
    }
}

#[inline]
fn inject_failure(entry: Entry) -> bool {
    #[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST))]
    let _ = entry;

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

#[inline]
fn negative(errno: u32) -> i32 {
    -(errno as i32)
}

#[inline]
fn maple_error(errno: i32) -> *mut bindings::maple_enode {
    let encoded = (errno as isize as usize).wrapping_shl(2) | 2;
    encoded as *mut bindings::maple_enode
}

#[inline]
fn is_nomem(mas: *mut MaState) -> bool {
    // SAFETY: The caller supplies a valid initialized state.
    unsafe { (*mas).node == maple_error(negative(bindings::ENOMEM)) }
}

#[inline]
/// Returns whether a Maple Tree uses an external lock.
///
/// # Safety
///
/// `tree` must identify an initialized Maple Tree.
unsafe fn external_lock(tree: *mut bindings::maple_tree) -> bool {
    // SAFETY: The caller supplies a valid initialized tree.
    unsafe { bindings::rust_helper_maple_tree_entry_state_external_lock(tree) }
}

#[inline]
/// Acquires the internal Maple Tree lock.
///
/// # Safety
///
/// `tree` must identify an initialized Maple Tree whose internal lock is
/// available and not already held by the caller.
unsafe fn lock(tree: *mut bindings::maple_tree) {
    // SAFETY: The caller supplies a valid initialized tree.
    unsafe { bindings::rust_helper_maple_tree_entry_state_lock(tree) };
}

#[inline]
/// Releases the internal Maple Tree lock.
///
/// # Safety
///
/// The caller must hold the internal lock for `tree`.
unsafe fn unlock(tree: *mut bindings::maple_tree) {
    // SAFETY: The caller holds the corresponding internal tree lock.
    unsafe { bindings::rust_helper_maple_tree_entry_state_unlock(tree) };
}

#[inline]
fn gfp_allows_blocking(gfp: bindings::gfp_t) -> bool {
    // SAFETY: This helper only inspects the supplied GFP flags.
    unsafe { bindings::rust_helper_maple_tree_entry_state_gfp_allow_blocking(gfp) }
}

#[inline]
fn nofail_gfp() -> bindings::gfp_t {
    // SAFETY: This helper returns an immutable GFP flag combination.
    unsafe { bindings::rust_helper_maple_tree_entry_state_gfp_nofail() }
}

#[inline]
fn might_alloc() {
    // SAFETY: This helper only informs the kernel allocator bookkeeping.
    unsafe { bindings::rust_helper_maple_tree_entry_state_might_alloc() };
}

/// Repeats an allocation with the caller's GFP flags.
///
/// # Safety
///
/// `mas` must identify an unlocked internal tree lock or a protected external
/// lock, as required by the Maple Tree allocation contract.
unsafe fn nomem(mas: *mut MaState, gfp: bindings::gfp_t) -> bool {
    if !is_nomem(mas) {
        return false;
    }

    // SAFETY: The caller supplies a valid initialized state.
    let tree = unsafe { (*mas).tree };
    // SAFETY: `tree` belongs to the initialized state.
    let external = unsafe { external_lock(tree) };
    let blocking = gfp_allows_blocking(gfp);
    // SAFETY: This retained diagnostic preserves the invalid allocation mode.
    unsafe {
        bindings::rust_maple_tree_warn_on_once(!blocking && external);
    }

    if blocking && !external {
        // SAFETY: The caller holds or can acquire the internal tree lock.
        unsafe {
            unlock(tree);
            prealloc_impl::stage_alloc_nodes(mas, gfp);
            lock(tree);
        }
    } else {
        // SAFETY: The allocation strategy has no lock transition.
        unsafe { prealloc_impl::stage_alloc_nodes(mas, gfp) };
    }

    // SAFETY: Allocation updated the initialized state.
    if unsafe { (*mas).sheaf.is_null() && (*mas).alloc.is_null() } {
        return false;
    }

    // SAFETY: A successful allocation requires a restarted protected walk.
    unsafe { reset(mas) };
    true
}

/// Repeats a required allocation with GFP_KERNEL and __GFP_NOFAIL.
///
/// # Safety
///
/// `mas` must identify a valid state protected by the caller. An external
/// lock must permit blocking.
unsafe fn nomem_nofail(mas: *mut MaState, index: usize, last: usize) -> bool {
    if !is_nomem(mas) {
        return false;
    }

    // SAFETY: The caller supplies a valid initialized state.
    let tree = unsafe { (*mas).tree };
    let gfp = nofail_gfp();
    // SAFETY: The caller supplies a valid initialized tree.
    let external = unsafe { external_lock(tree) };

    if !external {
        // SAFETY: The caller holds or can acquire the internal tree lock.
        unsafe {
            unlock(tree);
            prealloc_impl::stage_alloc_nodes(mas, gfp);
            lock(tree);
        }
    } else {
        // SAFETY: The external lock requires the caller to permit blocking.
        unsafe { prealloc_impl::stage_alloc_nodes(mas, gfp) };
    }

    // SAFETY: A required allocation completed or installed a persistent error.
    unsafe {
        reset(mas);
        (*mas).index = index;
        (*mas).last = last;
    }
    true
}

#[inline]
/// Restores a range after an allocation retry.
///
/// # Safety
///
/// `mas` must identify a valid restarted Maple state.
unsafe fn restore_range(mas: *mut MaState, index: usize, last: usize) {
    // SAFETY: The retry reset the state before this range restoration.
    unsafe {
        reset(mas);
        (*mas).index = index;
        (*mas).last = last;
    }
}

#[inline]
/// Releases staged nodes and clears the preallocation flag.
///
/// # Safety
///
/// `mas` must identify a valid writable Maple state.
unsafe fn destroy_state(mas: *mut MaState) {
    // SAFETY: The caller supplies a valid writable state.
    unsafe { (*mas).mas_flags &= !MA_STATE_PREALLOC };
    // SAFETY: The caller supplies a valid state with staged nodes.
    unsafe { bindings::rust_helper_maple_tree_entry_state_destroy(mas) };
}

/// Normalizes the state and stages nodes for one write attempt.
///
/// # Safety
///
/// `wr_mas` and its state must be valid and protected by the tree write lock.
unsafe fn prepare_write(wr_mas: *mut MaWrState, entry: *mut c_void, gfp: bindings::gfp_t) {
    // SAFETY: The caller supplies a valid write state.
    let mas = unsafe { (*wr_mas).mas };
    // SAFETY: The caller supplies a valid locked write state.
    unsafe { prealloc_impl::prealloc_setup(wr_mas) };
    // SAFETY: The caller supplies a valid locked write state.
    let store_type = unsafe { prealloc_impl::store_type(wr_mas) };
    // SAFETY: The caller supplies a valid writable state.
    unsafe { (*mas).store_type = store_type };
    // SAFETY: Write preparation selected a valid store strategy.
    unsafe { prealloc_impl::prealloc_count(wr_mas, entry) };

    // SAFETY: The caller supplies a valid writable state.
    if unsafe { (*mas).node_request } != 0 {
        // SAFETY: The selected request and GFP flags form a valid allocation.
        unsafe { prealloc_impl::stage_alloc_nodes(mas, gfp) };
    }
}

/// Executes the Maple Tree store entry.
///
/// # Safety
///
/// `mas` must identify a valid locked tree and `entry` must be a valid Maple
/// Tree entry.
unsafe fn store(mas: *mut MaState, entry: *mut c_void) -> *mut c_void {
    let mut wr_mas = MaWrState {
        mas,
        entry,
        ..Default::default()
    };

    // SAFETY: The caller supplies a valid locked state.
    unsafe { may_init_lock_check(mas) };
    // SAFETY: The completed mutation trace precedes validation and writes.
    unsafe { bindings::rust_maple_tree_store_trace(mas, 0, entry) };

    #[cfg(CONFIG_DEBUG_MAPLE_TREE)]
    // SAFETY: The caller supplies a valid writable state.
    if unsafe { (*mas).index > (*mas).last } {
        // SAFETY: The diagnostic only observes the invalid range and entry.
        unsafe { bindings::rust_helper_maple_tree_entry_state_bad_store(mas, entry) };
        // SAFETY: The invalid request is rejected before node access.
        unsafe {
            bindings::rust_helper_maple_tree_entry_state_set_error(mas, negative(bindings::EINVAL))
        };
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid locked write state.
    unsafe { prealloc_impl::prealloc_setup(&mut wr_mas) };
    // SAFETY: The caller holds the write lock.
    let store_type = unsafe { prealloc_impl::store_type(&mut wr_mas) };
    // SAFETY: The caller supplies a valid writable state.
    unsafe { (*mas).store_type = store_type };

    // SAFETY: The caller supplies a valid writable state.
    if unsafe { (*mas).mas_flags & MA_STATE_PREALLOC } != 0 {
        // SAFETY: Preallocation selected and staged this store strategy.
        unsafe { store_impl::store_entry(&mut wr_mas) };
        // SAFETY: A preallocated store must finish without allocation error.
        if unsafe { (*mas).status == bindings::maple_status_ma_error } {
            // SAFETY: This is the retained impossible-state invariant.
            unsafe { bindings::BUG() };
        }
        return wr_mas.content;
    }

    // SAFETY: The caller supplies a valid locked write state.
    unsafe { prealloc_impl::prealloc_count(&mut wr_mas, entry) };

    // SAFETY: The caller supplies a valid writable state.
    if unsafe { (*mas).node_request } != 0 {
        // SAFETY: A nonblocking entry uses the retained node allocator.
        unsafe { prealloc_impl::stage_alloc_nodes(mas, bindings::GFP_NOWAIT) };
        // SAFETY: Allocation failure leaves the state in an encoded error.
        if unsafe { (*mas).status == bindings::maple_status_ma_error } {
            return ptr::null_mut();
        }
    }

    // SAFETY: Node staging completed or was unnecessary.
    unsafe { store_impl::store_entry(&mut wr_mas) };
    // SAFETY: The direct entry owns cleanup after an unretained write.
    unsafe { destroy_state(mas) };
    wr_mas.content
}

/// Executes the blocking Maple Tree store entry.
///
/// # Safety
///
/// `mas` must identify a valid tree and the caller must protect it with the
/// required lock and GFP-compatible context.
unsafe fn store_gfp(mas: *mut MaState, entry: *mut c_void, gfp: bindings::gfp_t) -> i32 {
    // SAFETY: The caller supplies a valid initialized state.
    let index = unsafe { (*mas).index };
    // SAFETY: The caller supplies a valid initialized state.
    let last = unsafe { (*mas).last };
    let mut wr_mas = MaWrState {
        mas,
        entry,
        ..Default::default()
    };
    let mut ret = 0;

    // SAFETY: The caller supplies a valid initialized state.
    unsafe { may_init_lock_check(mas) };

    loop {
        // SAFETY: The caller supplies a valid locked write state.
        unsafe { prepare_write(&mut wr_mas, entry, bindings::GFP_NOWAIT) };

        // SAFETY: The state is valid and the caller supplies compatible GFP.
        if unsafe { nomem(mas, gfp) } {
            if entry.is_null() {
                // SAFETY: Allocation retry restarted the null store range.
                unsafe { restore_range(mas, index, last) };
            }
            continue;
        }

        // SAFETY: The caller supplies a valid state.
        if unsafe { (*mas).status == bindings::maple_status_ma_error } {
            // SAFETY: Allocation failure installed an encoded errno.
            ret = unsafe { bindings::rust_maple_tree_error(mas) };
            break;
        }

        // SAFETY: Allocation completed or was unnecessary.
        unsafe { store_impl::store_entry(&mut wr_mas) };
        break;
    }

    // SAFETY: This entry owns cleanup on every completed attempt.
    unsafe { destroy_state(mas) };
    ret
}

/// Executes a store into a fully preallocated Maple Tree state.
///
/// # Safety
///
/// `mas` must describe a prepared locked write.
unsafe fn store_prealloc(mas: *mut MaState, entry: *mut c_void) {
    let mut wr_mas = MaWrState {
        mas,
        entry,
        ..Default::default()
    };

    // SAFETY: The caller supplies a valid locked state.
    unsafe { lock_check(mas) };

    // SAFETY: The prepared state selected a valid strategy.
    if unsafe { (*mas).store_type == bindings::store_type_wr_store_root } {
        // SAFETY: A root store does not descend into a node.
        unsafe { prealloc_impl::prealloc_setup(&mut wr_mas) };
    } else {
        // SAFETY: The prepared state identifies a valid locked node.
        unsafe { bindings::rust_helper_maple_tree_entry_state_descend(&mut wr_mas) };

        // SAFETY: Spanning stores derive their saved content in traversal.
        if unsafe { (*mas).store_type != bindings::store_type_wr_spanning_store } {
            // SAFETY: The descent selected a valid locked slot.
            unsafe {
                wr_mas.content =
                    bindings::rust_maple_tree_store_slot_locked(mas, wr_mas.slots, (*mas).offset)
            };
            // SAFETY: The descent selected a valid locked write range.
            unsafe { bindings::rust_maple_tree_wr_end_piv(&mut wr_mas) };
        }
    }

    // SAFETY: The completed mutation trace precedes the preallocated write.
    unsafe { bindings::rust_maple_tree_store_trace(mas, 0, entry) };
    // SAFETY: Preallocation prepared this strategy and its nodes.
    unsafe { store_impl::store_entry(&mut wr_mas) };

    // SAFETY: A preallocated store must finish without allocation error.
    if unsafe { (*mas).status == bindings::maple_status_ma_error } {
        // SAFETY: This is the retained impossible-state invariant.
        unsafe { bindings::BUG() };
    }
    // SAFETY: The direct entry owns cleanup after the store.
    unsafe { destroy_state(mas) };
}

/// Removes the range containing the requested index.
///
/// # Safety
///
/// `mas` must identify a valid locked tree.
unsafe fn erase(mas: *mut MaState) -> *mut c_void {
    // SAFETY: The caller supplies a valid initialized state.
    let index = unsafe { (*mas).index };
    let mut wr_mas = MaWrState {
        mas,
        entry: ptr::null_mut(),
        ..Default::default()
    };

    // SAFETY: The caller supplies a valid initialized state.
    let tree = unsafe { (*mas).tree };
    // SAFETY: `tree` belongs to the initialized state.
    if unsafe { external_lock(tree) } {
        might_alloc();
    }

    // SAFETY: The caller supplies a valid walkable state.
    unsafe { make_walkable(mas) };

    loop {
        // SAFETY: The state is locked and walkable.
        let entry = unsafe { state_walk(mas) };
        if entry.is_null() {
            // SAFETY: The direct entry owns cleanup when no range exists.
            unsafe { destroy_state(mas) };
            return ptr::null_mut();
        }

        // SAFETY: A spanning erase starts from the tree root.
        unsafe { reset(mas) };
        // SAFETY: The caller supplies a valid locked write state.
        unsafe { prepare_write(&mut wr_mas, ptr::null_mut(), bindings::GFP_NOWAIT) };

        // SAFETY: Erase retries required allocations without failure.
        if unsafe { nomem_nofail(mas, index, index) } {
            continue;
        }

        // SAFETY: Erase preparation selected and staged the null store.
        unsafe { store_impl::store_entry(&mut wr_mas) };
        // SAFETY: The direct entry owns cleanup after the erase.
        unsafe { destroy_state(mas) };
        return entry;
    }
}

/// Advances to the next Maple Tree entry.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_next(mas: *mut MaState, max: usize) -> *mut c_void {
    let entry = Entry::Next;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { next_impl::next(mas, max, false) };
    leave(entry);
    value
}

/// Advances to the next Maple Tree range.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_next_range(mas: *mut MaState, max: usize) -> *mut c_void {
    let entry = Entry::NextRange;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { next_impl::next(mas, max, true) };
    leave(entry);
    value
}

/// Advances to the previous Maple Tree entry.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_prev(mas: *mut MaState, min: usize) -> *mut c_void {
    let entry = Entry::Prev;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { prev_impl::prev(mas, min, false) };
    leave(entry);
    value
}

/// Advances to the previous Maple Tree range.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_prev_range(mas: *mut MaState, min: usize) -> *mut c_void {
    let entry = Entry::PrevRange;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { prev_impl::prev(mas, min, true) };
    leave(entry);
    value
}

/// Finds the first Maple Tree entry at or after an index.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_find(mas: *mut MaState, max: usize) -> *mut c_void {
    let entry = Entry::Find;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { find_impl::find(mas, max, false) };
    leave(entry);
    value
}

/// Finds the first Maple Tree range at or after an index.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_find_range(mas: *mut MaState, max: usize) -> *mut c_void {
    let entry = Entry::FindRange;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { find_impl::find(mas, max, true) };
    leave(entry);
    value
}

/// Finds the first Maple Tree entry at or before an index.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_find_rev(mas: *mut MaState, min: usize) -> *mut c_void {
    let entry = Entry::FindRev;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { prev_impl::find_rev(mas, min, false) };
    leave(entry);
    value
}

/// Finds the first Maple Tree range at or before an index.
///
/// # Safety
///
/// The caller must provide a valid state and protection.
#[export]
unsafe extern "C" fn mas_find_range_rev(mas: *mut MaState, min: usize) -> *mut c_void {
    let entry = Entry::FindRangeRev;
    if enter(entry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { prev_impl::find_rev(mas, min, true) };
    leave(entry);
    value
}

/// Preallocates nodes for a later Maple Tree store.
///
/// # Safety
///
/// The caller must provide a valid state and entry.
#[export]
unsafe extern "C" fn mas_preallocate(
    mas: *mut MaState,
    entry: *mut c_void,
    gfp: bindings::gfp_t,
) -> i32 {
    let id = Entry::Preallocate;
    if enter(id) {
        return negative(bindings::EIO);
    }

    // SAFETY: The caller supplies a valid state and entry.
    let value = unsafe { prealloc_impl::preallocate(mas, entry, gfp) };
    leave(id);
    value
}

/// Stores an entry without blocking allocation.
///
/// # Safety
///
/// The caller must provide a valid locked state and entry.
#[export]
unsafe extern "C" fn mas_store(mas: *mut MaState, entry: *mut c_void) -> *mut c_void {
    let id = Entry::Store;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid locked state and entry.
    let value = unsafe { store(mas, entry) };
    leave(id);
    value
}

/// Stores an entry with blocking allocation retry.
///
/// # Safety
///
/// The caller must provide a valid protected state, entry, and GFP flags.
#[export]
unsafe extern "C" fn mas_store_gfp(
    mas: *mut MaState,
    entry: *mut c_void,
    gfp: bindings::gfp_t,
) -> i32 {
    let id = Entry::StoreGfp;
    if enter(id) {
        return negative(bindings::EIO);
    }

    // SAFETY: The caller supplies a valid state, entry, and GFP flags.
    let value = unsafe { store_gfp(mas, entry, gfp) };
    leave(id);
    value
}

/// Stores an entry using nodes allocated by a prior preallocation.
///
/// # Safety
///
/// The caller must provide a prepared and locked state.
#[export]
unsafe extern "C" fn mas_store_prealloc(mas: *mut MaState, entry: *mut c_void) {
    let id = Entry::StorePrealloc;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a prepared locked state.
    unsafe { store_prealloc(mas, entry) };
    leave(id);
}

/// Erases the complete range containing an index.
///
/// # Safety
///
/// The caller must provide a valid locked state.
#[export]
unsafe extern "C" fn mas_erase(mas: *mut MaState) -> *mut c_void {
    let id = Entry::Erase;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid locked state.
    let value = unsafe { erase(mas) };
    leave(id);
    value
}

/// Releases nodes staged for one Maple Tree operation.
///
/// # Safety
///
/// The caller must provide a valid writable state.
#[export]
unsafe extern "C" fn mas_destroy(mas: *mut MaState) {
    let id = Entry::Destroy;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid writable state.
    unsafe { destroy_state(mas) };
    leave(id);
}

#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_maple_tree_entry_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_maple_tree_entry_state_test_fail_next(entry: u32) {
    FAIL_NEXT.store(entry, Ordering::Relaxed);
}

#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_maple_tree_entry_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_MAPLE_TREE_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_maple_tree_entry_state_test_count(entry: u32, stage: u32) -> u32 {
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
