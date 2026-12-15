// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for XArray state operations.
//!
//! Rust owns public load, search, store, mark, split, order, preallocation, and
//! teardown entries. Existing native XArray modules provide the state
//! transitions. C retains locking primitives, node layout, protected slot
//! access, tagged-entry encoding, allocation, RCU publication, and export
//! metadata.

use super::{
    xarray_create_range, xarray_destroy, xarray_find, xarray_find_conflict, xarray_find_marked,
    xarray_load, xarray_marks, xarray_next_prev, xarray_nomem, xarray_pause, xarray_range_store,
    xarray_split, xarray_store,
};
use crate::bindings;
use crate::ffi::{c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type XArray = bindings::xarray;
type XaMark = bindings::xa_mark_t;
type XaState = bindings::xa_state;
type Gfp = bindings::gfp_t;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    Load = 1,
    LoadAdvanced = 2,
    Destroy = 3,
    Nomem = 4,
    CreateRange = 5,
    Store = 6,
    GetMark = 7,
    SetMark = 8,
    ClearMark = 9,
    InitMarks = 10,
    SplitAlloc = 11,
    Split = 12,
    TrySplitMinOrder = 13,
    TrySplit = 14,
    Pause = 15,
    Prev = 16,
    Next = 17,
    Find = 18,
    FindMarked = 19,
    FindConflict = 20,
    StoreRange = 21,
    XasGetOrder = 22,
    XaGetOrder = 23,
    DestroyTree = 24,
}

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = 0,
    Complete = 1,
}

#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 24;
#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 2;
#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: Stage) {
    #[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage);
    }
}

#[inline]
fn inject_failure(entry: Entry) -> bool {
    #[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST))]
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
/// Acquires the XArray lock with interrupts disabled.
///
/// # Safety
///
/// `xa` must identify an initialized XArray whose lock is available, and
/// `flags` must point to writable storage for the interrupt state.
unsafe fn lock(xa: *mut XArray, flags: *mut c_ulong) {
    // SAFETY: The caller provides a valid XArray and flag storage.
    unsafe { bindings::rust_helper_xarray_entry_state_lock(xa, flags) };
}

#[inline]
/// Releases the XArray lock and restores the supplied interrupt state.
///
/// # Safety
///
/// The caller must hold the lock for `xa` and pass the flags saved by the
/// matching lock helper.
unsafe fn unlock(xa: *mut XArray, flags: c_ulong) {
    // SAFETY: The caller holds the matching lock and saved interrupt state.
    unsafe { bindings::rust_helper_xarray_entry_state_unlock(xa, flags) };
}

/// Loads an entry through the basic XArray API.
///
/// # Safety
///
/// `xa` must identify an initialized XArray.
#[export]
unsafe extern "C" fn xa_load(xa: *mut XArray, index: usize) -> *mut c_void {
    let id = Entry::Load;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid XArray.
    let entry = unsafe { xarray_load::load(xa, index) };
    leave(id);
    entry
}

/// Loads an entry through the advanced XArray API.
///
/// # Safety
///
/// `xas` must identify a valid state under RCU or XArray lock protection.
#[export]
unsafe extern "C" fn xas_load(xas: *mut XaState) -> *mut c_void {
    let id = Entry::LoadAdvanced;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let entry = unsafe { xarray_load::load_advanced(xas) };
    leave(id);
    entry
}

/// Releases pending XArray operation preallocations.
///
/// # Safety
///
/// `xas` must identify a valid writable state.
#[export]
unsafe extern "C" fn xas_destroy(xas: *mut XaState) {
    let id = Entry::Destroy;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid writable state.
    unsafe { xarray_nomem::destroy(xas) };
    leave(id);
}

/// Allocates one node after an XArray operation reports ENOMEM.
///
/// # Safety
///
/// `xas` must identify a valid writable state.
#[export]
unsafe extern "C" fn xas_nomem(xas: *mut XaState, gfp: Gfp) -> bool {
    let id = Entry::Nomem;
    if enter(id) {
        return false;
    }

    // SAFETY: The caller supplies a valid writable state.
    let value = unsafe { xarray_nomem::nomem(xas, gfp) };
    leave(id);
    value
}

/// Creates all nodes needed for the current multi-index range.
///
/// # Safety
///
/// `xas` must identify a valid locked state.
#[export]
unsafe extern "C" fn xas_create_range(xas: *mut XaState) {
    let id = Entry::CreateRange;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid locked state.
    unsafe { xarray_create_range::create_range(xas) };
    leave(id);
}

/// Stores an entry through the advanced XArray API.
///
/// # Safety
///
/// `xas` must identify a valid locked state and `entry` must be a valid
/// XArray entry.
#[export]
unsafe extern "C" fn xas_store(xas: *mut XaState, entry: *mut c_void) -> *mut c_void {
    let id = Entry::Store;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid locked state and entry.
    let value = unsafe { xarray_store::store(xas, entry) };
    leave(id);
    value
}

/// Returns the state of a mark on the current cursor entry.
///
/// # Safety
///
/// `xas` must identify a valid state under RCU or XArray lock protection.
#[export]
unsafe extern "C" fn xas_get_mark(xas: *const XaState, mark: XaMark) -> bool {
    let id = Entry::GetMark;
    if enter(id) {
        return false;
    }

    // SAFETY: The caller supplies a valid protected state.
    let value = unsafe { xarray_marks::mark_get(xas, mark) };
    leave(id);
    value
}

/// Sets a mark on the current cursor entry and its ancestors.
///
/// # Safety
///
/// `xas` must identify a valid state and the caller must hold the XArray lock.
#[export]
unsafe extern "C" fn xas_set_mark(xas: *const XaState, mark: XaMark) {
    let id = Entry::SetMark;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid locked state.
    unsafe { xarray_marks::mark_set(xas, mark) };
    leave(id);
}

/// Clears a mark from the current cursor entry and its ancestors.
///
/// # Safety
///
/// `xas` must identify a valid state and the caller must hold the XArray lock.
#[export]
unsafe extern "C" fn xas_clear_mark(xas: *const XaState, mark: XaMark) {
    let id = Entry::ClearMark;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid locked state.
    unsafe { xarray_marks::mark_clear(xas, mark) };
    leave(id);
}

/// Initializes every XArray mark for the current cursor entry.
///
/// # Safety
///
/// `xas` must identify a valid state and the caller must hold the XArray lock.
#[export]
unsafe extern "C" fn xas_init_marks(xas: *const XaState) {
    let id = Entry::InitMarks;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid locked state.
    unsafe { xarray_marks::marks_init(xas) };
    leave(id);
}

/// Allocates nodes for a multi-index entry split.
///
/// # Safety
///
/// `xas` must identify a valid state and `entry` a valid XArray entry.
#[export]
unsafe extern "C" fn xas_split_alloc(xas: *mut XaState, entry: *mut c_void, order: u32, gfp: Gfp) {
    let id = Entry::SplitAlloc;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid state, entry, and flags.
    unsafe { xarray_split::split_alloc(xas, entry, order, gfp) };
    leave(id);
}

/// Splits a prepared multi-index entry.
///
/// # Safety
///
/// `xas` must identify a valid locked state and `entry` a valid entry.
#[export]
unsafe extern "C" fn xas_split(xas: *mut XaState, entry: *mut c_void, order: u32) {
    let id = Entry::Split;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid locked state and entry.
    unsafe { xarray_split::split(xas, entry, order) };
    leave(id);
}

/// Returns the minimum split order supported by the retained allocator.
#[export]
extern "C" fn xas_try_split_min_order(order: u32) -> u32 {
    let id = Entry::TrySplitMinOrder;
    if enter(id) {
        return 0;
    }

    let value = xarray_split::try_split_min_order(order);
    leave(id);
    value
}

/// Splits a multi-index entry using at most one allocated node.
///
/// # Safety
///
/// `xas` must identify a valid locked state and `entry` a valid entry.
#[export]
unsafe extern "C" fn xas_try_split(xas: *mut XaState, entry: *mut c_void, order: u32) {
    let id = Entry::TrySplit;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid locked state and entry.
    unsafe { xarray_split::try_split(xas, entry, order) };
    leave(id);
}

/// Advances the current forward iterator.
///
/// # Safety
///
/// `xas` must identify a valid state under RCU or XArray lock protection.
#[export]
unsafe extern "C" fn xas_pause(xas: *mut XaState) {
    let id = Entry::Pause;
    if enter(id) {
        return;
    }

    // SAFETY: The caller supplies a valid protected state.
    unsafe { xarray_pause::pause(xas) };
    leave(id);
}

/// Moves to the previous XArray entry.
///
/// # Safety
///
/// `xas` must identify a valid state under RCU or XArray lock protection.
#[export]
unsafe extern "C" fn __xas_prev(xas: *mut XaState) -> *mut c_void {
    let id = Entry::Prev;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let entry = unsafe { xarray_next_prev::prev(xas) };
    leave(id);
    entry
}

/// Moves to the next XArray entry.
///
/// # Safety
///
/// `xas` must identify a valid state under RCU or XArray lock protection.
#[export]
unsafe extern "C" fn __xas_next(xas: *mut XaState) -> *mut c_void {
    let id = Entry::Next;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let entry = unsafe { xarray_next_prev::next(xas) };
    leave(id);
    entry
}

/// Finds the next present XArray entry.
///
/// # Safety
///
/// `xas` must identify a valid state under RCU or XArray lock protection.
#[export]
unsafe extern "C" fn xas_find(xas: *mut XaState, max: usize) -> *mut c_void {
    let id = Entry::Find;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let entry = unsafe { xarray_find::find(xas, max) };
    leave(id);
    entry
}

/// Finds the next marked XArray entry.
///
/// # Safety
///
/// `xas` must identify a valid state under RCU or XArray lock protection.
#[export]
unsafe extern "C" fn xas_find_marked(xas: *mut XaState, max: usize, mark: XaMark) -> *mut c_void {
    let id = Entry::FindMarked;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid protected state.
    let entry = unsafe { xarray_find_marked::find(xas, max, mark) };
    leave(id);
    entry
}

/// Finds the next entry within the cursor's multi-index range.
///
/// # Safety
///
/// `xas` must identify a valid state and the caller must hold the XArray lock.
#[export]
unsafe extern "C" fn xas_find_conflict(xas: *mut XaState) -> *mut c_void {
    let id = Entry::FindConflict;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid locked state.
    let entry = unsafe { xarray_find_conflict::find_conflict(xas) };
    leave(id);
    entry
}

/// Stores an entry across an inclusive index range.
///
/// # Safety
///
/// `xa` must identify an initialized XArray and `entry` a valid entry.
#[export]
unsafe extern "C" fn xa_store_range(
    xa: *mut XArray,
    first: usize,
    last: usize,
    entry: *mut c_void,
    gfp: Gfp,
) -> *mut c_void {
    let id = Entry::StoreRange;
    if enter(id) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a valid XArray, entry, and flags.
    let value = unsafe { xarray_range_store::store_range(xa, first, last, entry, gfp) };
    leave(id);
    value
}

/// Returns the order of the entry selected by a loaded cursor.
///
/// # Safety
///
/// `xas` must identify a valid loaded cursor under the caller's protection.
#[export]
unsafe extern "C" fn xas_get_order(xas: *mut XaState) -> i32 {
    let id = Entry::XasGetOrder;
    if enter(id) {
        return 0;
    }

    // SAFETY: The caller supplies a valid loaded cursor.
    let order = unsafe { xarray_range_store::cursor_order(xas.cast_const()) };
    leave(id);
    order
}

/// Returns the order at one XArray index.
///
/// # Safety
///
/// `xa` must identify an initialized XArray.
#[export]
unsafe extern "C" fn xa_get_order(xa: *mut XArray, index: usize) -> i32 {
    let id = Entry::XaGetOrder;
    if enter(id) {
        return 0;
    }

    // SAFETY: The caller supplies a valid XArray.
    let order = unsafe { xarray_range_store::public_order(xa.cast_const(), index) };
    leave(id);
    order
}

/// Frees all internal XArray data and restores the array's root marks.
///
/// # Safety
///
/// `xa` must identify an initialized XArray.
#[export]
unsafe extern "C" fn xa_destroy(xa: *mut XArray) {
    let id = Entry::DestroyTree;
    if enter(id) {
        return;
    }

    let mut state = MaybeUninit::<XaState>::uninit();
    let xas = state.as_mut_ptr();
    // SAFETY: `xas` points to writable storage and `xa` is valid.
    unsafe { bindings::xarray_state_init(xas, xa, 0) };
    // SAFETY: The initialized state is writable and starts at the root.
    unsafe { (*xas).xa_node = ptr::null_mut() };

    let mut flags: c_ulong = 0;
    // SAFETY: The XArray lock is available and flags is writable.
    unsafe {
        lock(xa, &mut flags);
        xarray_destroy::destroy_tree(xas);
        unlock(xa, flags);
    };
    leave(id);
}

#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_xarray_entry_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_xarray_entry_state_test_fail_next(entry: u32) {
    FAIL_NEXT.store(entry, Ordering::Relaxed);
}

#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_xarray_entry_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_XARRAY_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_xarray_entry_state_test_count(entry: u32, stage: u32) -> u32 {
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
