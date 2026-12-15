// SPDX-License-Identifier: GPL-2.0

//! Direct production entries for VMA modification operations.
//!
//! Rust owns the entry symbols, request state, error selection, and operation
//! dispatch. The existing split, shrink, expand, modify, copy, and structural
//! merge modules retain ownership of their lower-level state transitions.

use crate::bindings;
use crate::vma_copy as vma_copy_impl;
use crate::vma_expand as vma_expand_impl;
use crate::vma_merge_commit as vma_merge_commit_impl;
use crate::vma_modify as vma_modify_impl;
use crate::vma_shrink as vma_shrink_impl;
use crate::vma_split as vma_split_impl;
use core::ffi::c_int;
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use macros::export;

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type MergeParams = bindings::vma_merge_struct;
type Vma = bindings::vm_area_struct;
type VmaIterator = bindings::vma_iterator;

#[repr(u32)]
#[derive(Clone, Copy)]
pub(crate) enum Stage {
    Modify = 1,
    Expand,
    Shrink,
    Split,
    Copy,
    Commit,
    #[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
    CopyLink,
}

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 8;

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
static FAIL_NEXT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize - 1].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[inline]
fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
    {
        if FAIL_NEXT
            .compare_exchange(stage as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }

    #[cfg(not(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST))]
    let _ = stage;

    false
}

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
pub(crate) fn inject_internal_failure(stage: Stage) -> bool {
    record(stage);
    inject_failure(stage)
}

fn errno(error: u32) -> c_int {
    error as c_int
}

/// Modifies one VMA range by merging or splitting it.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live merge state.
#[export]
unsafe extern "C" fn vma_modify(vmg: *mut MergeParams) -> *mut Vma {
    record(Stage::Modify);
    if inject_failure(Stage::Modify) {
        // SAFETY: Error-pointer construction does not access live state.
        return unsafe { bindings::rust_helper_vma_modify_error(-errno(bindings::ENOMEM)) };
    }

    // SAFETY: The caller upholds the VMA modification contract.
    unsafe { vma_modify_impl::modify(vmg) }
}

/// Expands one target VMA.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live merge state.
#[export]
unsafe extern "C" fn vma_expand(vmg: *mut MergeParams) -> c_int {
    record(Stage::Expand);
    if inject_failure(Stage::Expand) {
        return -errno(bindings::ENOMEM);
    }

    // SAFETY: The caller upholds the VMA expansion contract.
    unsafe { vma_expand_impl::expand(vmg) }
}

/// Shrinks the end of one VMA.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live VMA and
/// iterator.
#[export]
unsafe extern "C" fn vma_shrink(vmi: *mut VmaIterator, vma: *mut Vma, end: usize) -> c_int {
    record(Stage::Shrink);
    if inject_failure(Stage::Shrink) {
        return -errno(bindings::ENOMEM);
    }

    // SAFETY: The caller upholds the VMA shrink contract.
    unsafe { vma_shrink_impl::shrink(vmi, vma, end) }
}

/// Splits one VMA after enforcing the maximum-map-count limit.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live VMA and
/// iterator.
#[export]
unsafe extern "C" fn split_vma(
    vmi: *mut VmaIterator,
    vma: *mut Vma,
    addr: usize,
    new_below: c_int,
) -> c_int {
    record(Stage::Split);
    if inject_failure(Stage::Split) {
        return -errno(bindings::ENOMEM);
    }

    // SAFETY: The caller upholds the split contract.
    unsafe { vma_split_impl::split(vmi, vma, addr, new_below != 0, true) }
}

/// Splits one VMA without enforcing the maximum-map-count limit.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live VMA and
/// iterator.
#[allow(non_snake_case)]
#[export]
unsafe extern "C" fn __split_vma(
    vmi: *mut VmaIterator,
    vma: *mut Vma,
    addr: usize,
    new_below: c_int,
) -> c_int {
    record(Stage::Split);
    if inject_failure(Stage::Split) {
        return -errno(bindings::ENOMEM);
    }

    // SAFETY: The caller upholds the split contract.
    unsafe { vma_split_impl::split(vmi, vma, addr, new_below != 0, false) }
}

/// Copies one VMA range to a new location in the same address space.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply live source and output
/// pointers.
#[allow(clippy::too_many_arguments)]
#[export]
unsafe extern "C" fn copy_vma(
    vmap: *mut *mut Vma,
    addr: usize,
    len: usize,
    pgoff: usize,
    anon_pgoff: usize,
    need_rmap_locks: *mut bool,
    keep_source: bool,
) -> *mut Vma {
    record(Stage::Copy);
    if inject_failure(Stage::Copy) {
        return null_mut();
    }

    let mut state = MaybeUninit::<bindings::rust_vma_copy_state>::uninit();

    // SAFETY: The helper initializes the retained iterator and merge layout in
    // caller-owned state storage. The storage remains live for the operation.
    unsafe {
        bindings::rust_helper_vma_modify_state_init(
            state.as_mut_ptr(),
            vmap,
            addr,
            len,
            pgoff,
            anon_pgoff,
            need_rmap_locks,
            keep_source,
        );
        vma_copy_impl::copy(state.as_mut_ptr())
    }
}

/// Commits one prepared VMA merge.
///
/// # Safety
///
/// The caller must hold the mmap write lock and supply a live merge state.
#[export]
unsafe extern "C" fn commit_merge(vmg: *mut MergeParams) -> c_int {
    record(Stage::Commit);
    if inject_failure(Stage::Commit) {
        return -errno(bindings::ENOMEM);
    }

    // SAFETY: The caller upholds the structural-commit contract.
    unsafe { vma_merge_commit_impl::commit(vmg) }
}

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_modify_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_NEXT.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_modify_state_test_fail_next(stage: u32) {
    FAIL_NEXT.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_modify_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_VMA_MODIFY_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_vma_modify_state_test_count(stage: u32) -> u32 {
    let Some(index) = (stage as usize).checked_sub(1) else {
        return 0;
    };

    STAGE_COUNTS
        .get(index)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}
