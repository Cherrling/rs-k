// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for `mremap` operations.
//!
//! Rust owns the entry symbols, request state construction, and result
//! propagation. The existing copy, move, destination, resize, batch,
//! page-table, and syscall-entry modules retain ownership of their lower-level
//! state transitions.

use crate::bindings;
use crate::move_page_tables as move_page_tables_impl;
use crate::move_pgt_entry as move_pgt_entry_impl;
use crate::mremap_batch as mremap_batch_impl;
use crate::mremap_copy as mremap_copy_impl;
use crate::mremap_entry as mremap_entry_impl;
use crate::mremap_move as mremap_move_impl;
use crate::mremap_resize as mremap_resize_impl;
use crate::mremap_to as mremap_to_impl;
use core::ffi::{c_int, c_void};
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use macros::export;

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type PageTableControl = bindings::pagetable_move_control;
type Vma = bindings::vm_area_struct;
type VmaRemap = bindings::vma_remap_struct;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Copy = 1,
    MovePgtEntry,
    MovePageTables,
    MoveVma,
    MremapTo,
    MremapAt,
    RemapMove,
    DoMremap,
}

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 8;

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize - 1].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(stage as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST))]
    let _ = stage;

    false
}

fn errno(error: u32) -> c_int {
    error as c_int
}

fn error_value(error: c_int) -> usize {
    error as usize
}

/// Copies one VMA and moves its page tables to the destination range.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live remap state and
/// output pointer.
#[export]
unsafe extern "C" fn copy_vma_and_data(vrm: *mut VmaRemap, new_vma_ptr: *mut *mut Vma) -> c_int {
    record(Stage::Copy);
    if inject_failure(Stage::Copy) {
        // SAFETY: The caller supplies a live output pointer.
        unsafe { *new_vma_ptr = null_mut() };
        return -errno(bindings::ENOMEM);
    }

    let mut state = MaybeUninit::<bindings::rust_mremap_copy_state>::uninit();

    // SAFETY: The helper initializes the retained layout in caller-owned
    // storage. That storage remains live for the state-machine call.
    unsafe {
        bindings::rust_helper_mremap_entry_state_copy(state.as_mut_ptr(), vrm, new_vma_ptr);
        mremap_copy_impl::copy_vma_and_data(state.as_mut_ptr())
    }
}

/// Moves one prepared VMA and releases or preserves its source as required.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live remap state.
#[export]
unsafe extern "C" fn move_vma(vrm: *mut VmaRemap) -> usize {
    record(Stage::MoveVma);
    if inject_failure(Stage::MoveVma) {
        return error_value(-errno(bindings::ENOMEM));
    }

    let mut state = bindings::rust_mremap_move_state {
        vrm,
        new_vma: null_mut(),
    };

    // SAFETY: The caller upholds the mremap move contract.
    unsafe { mremap_move_impl::move_vma(&mut state) }
}

/// Moves one page-table entry and applies the required rmap locking.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply live page-table state
/// and entries.
#[export]
unsafe extern "C" fn move_pgt_entry(
    pmc: *mut PageTableControl,
    entry: u32,
    old_entry: *mut c_void,
    new_entry: *mut c_void,
) -> bool {
    record(Stage::MovePgtEntry);
    if inject_failure(Stage::MovePgtEntry) {
        return false;
    }

    let mut state = bindings::rust_move_pgt_entry_state { pmc };

    // SAFETY: The caller upholds the page-table entry move contract.
    unsafe { move_pgt_entry_impl::move_pgt_entry(&mut state, entry, old_entry, new_entry) }
}

/// Moves all reachable page-table entries in one page-table move range.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live page-table move
/// control.
#[export]
unsafe extern "C" fn move_page_tables(pmc: *mut PageTableControl) -> usize {
    record(Stage::MovePageTables);
    if inject_failure(Stage::MovePageTables) {
        return 0;
    }

    let mut state = MaybeUninit::<bindings::rust_move_page_tables_state>::uninit();

    // SAFETY: The helper initializes the retained layout in caller-owned
    // storage. That storage remains live for the state-machine call.
    unsafe {
        bindings::rust_helper_mremap_entry_state_pt(state.as_mut_ptr(), pmc);
        move_page_tables_impl::move_page_tables(state.as_mut_ptr())
    }
}

/// Moves one prepared VMA to its destination.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live remap state.
#[export]
unsafe extern "C" fn mremap_to(vrm: *mut VmaRemap) -> usize {
    record(Stage::MremapTo);
    if inject_failure(Stage::MremapTo) {
        return error_value(-errno(bindings::ENOMEM));
    }

    let mut state = bindings::rust_mremap_to_state { vrm };

    // SAFETY: The caller upholds the mremap destination contract.
    unsafe { mremap_to_impl::mremap_to(&mut state) }
}

/// Resizes one prepared mapping and returns its address or an error.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live remap state.
#[export]
unsafe extern "C" fn mremap_at(vrm: *mut VmaRemap) -> usize {
    record(Stage::MremapAt);
    if inject_failure(Stage::MremapAt) {
        return error_value(-errno(bindings::ENOMEM));
    }

    let mut state = bindings::rust_mremap_resize_state { vrm };

    // SAFETY: The caller upholds the mremap resize contract.
    unsafe { mremap_resize_impl::mremap_at(&mut state) }
}

/// Moves all VMAs in one fixed-address remap range.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live remap state.
#[export]
unsafe extern "C" fn remap_move(vrm: *mut VmaRemap) -> usize {
    record(Stage::RemapMove);
    if inject_failure(Stage::RemapMove) {
        return error_value(-errno(bindings::ENOMEM));
    }

    let mut state = MaybeUninit::<bindings::rust_mremap_batch_state>::zeroed();

    // SAFETY: The helper initializes the iterator and range layout in
    // caller-owned storage. That storage remains live for the state-machine
    // call.
    unsafe {
        bindings::rust_helper_mremap_batch_state_init(state.as_mut_ptr(), vrm);
        mremap_batch_impl::remap_move(state.as_mut_ptr())
    }
}

/// Validates and executes one remap request.
///
/// # Safety
///
/// The caller supplies a live remap state and current address space.
#[export]
unsafe extern "C" fn do_mremap(vrm: *mut VmaRemap) -> usize {
    record(Stage::DoMremap);
    if inject_failure(Stage::DoMremap) {
        return error_value(-errno(bindings::ENOMEM));
    }

    let mut state = bindings::rust_mremap_entry_state { vrm };

    // SAFETY: The caller upholds the mremap entry contract.
    unsafe { mremap_entry_impl::do_mremap(&mut state) }
}

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mremap_entry_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mremap_entry_state_test_fail_next(stage: u32) {
    FAIL_NEXT.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mremap_entry_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_MREMAP_ENTRY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_mremap_entry_state_test_count(stage: u32) -> u32 {
    let Some(index) = (stage as usize).checked_sub(1) else {
        return 0;
    };

    STAGE_COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
