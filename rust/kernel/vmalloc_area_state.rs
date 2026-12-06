// SPDX-License-Identifier: GPL-2.0-only

//! Native vmalloc sparse-area state.
//!
//! Rust owns sparse-area flag validation, range admission, total-page
//! admission, mapping failure recovery, and map/unmap dispatch. C retains the
//! area and page layouts, page-table traversal, protection changes, range
//! invalidation, cache flushing, and TLB maintenance.

use crate::bindings;
use crate::task::might_sleep;
use core::ffi::{c_int, c_uint};
use macros::export;

type Page = bindings::page;
type VmStruct = bindings::vm_struct;

#[cfg(CONFIG_VMALLOC_AREA_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_vmalloc_area_test_failure(stage) }
}

#[cfg(not(CONFIG_VMALLOC_AREA_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn invalid(error: c_int) -> c_int {
    -error
}

/// Validates one operation against a sparse vmalloc area.
///
/// # Safety
///
/// `area` must identify a live vm_struct for the duration of this call.
unsafe fn validate(area: *mut VmStruct, start: usize, end: usize) -> c_int {
    might_sleep();

    // SAFETY: The caller supplied a live area.
    if unsafe { bindings::rust_helper_vmalloc_area_state_warn_reset(area) } {
        return invalid(bindings::EINVAL as c_int);
    }
    // SAFETY: The caller supplied a live area.
    if unsafe { bindings::rust_helper_vmalloc_area_state_warn_no_guard(area) } {
        return invalid(bindings::EINVAL as c_int);
    }
    // SAFETY: The caller supplied a live area.
    if unsafe { bindings::rust_helper_vmalloc_area_state_warn_not_sparse(area) } {
        return invalid(bindings::EINVAL as c_int);
    }

    let count = end.wrapping_sub(start) >> bindings::PAGE_SHIFT;
    // SAFETY: The helper reads the current total page count.
    if count > unsafe { bindings::rust_helper_vmalloc_area_state_total_pages() } {
        return invalid(bindings::E2BIG as c_int);
    }

    // SAFETY: The helper compares the range with the live area bounds.
    if !unsafe { bindings::rust_helper_vmalloc_area_state_range_valid(area, start, end) } {
        return invalid(bindings::ERANGE as c_int);
    }

    0
}

/// Maps pages into a sparse vmalloc area.
///
/// # Safety
///
/// `area` must be live. `pages` must contain one live page for each page in
/// the requested range. The caller transfers no page ownership.
#[export]
unsafe extern "C" fn vm_area_map_pages(
    area: *mut VmStruct,
    start: usize,
    end: usize,
    pages: *mut *mut Page,
) -> c_int {
    // SAFETY: The caller supplied the public function contract.
    let ret = unsafe { validate(area, start, end) };
    if ret != 0 {
        return ret;
    }

    if injected_failure(bindings::RUST_VMALLOC_AREA_TEST_FAIL_STATE_MAP) {
        return invalid(bindings::ENOMEM as c_int);
    }

    // SAFETY: The range is valid and the page array is live.
    unsafe { bindings::rust_helper_vmalloc_area_state_map(start, end, pages) }
}

/// Unmaps pages from a sparse vmalloc area.
///
/// # Safety
///
/// `area` must be live. The requested range must identify the original
/// mapping contract.
#[export]
unsafe extern "C" fn vm_area_unmap_pages(area: *mut VmStruct, start: usize, end: usize) {
    // SAFETY: The caller supplied the public function contract.
    if unsafe { validate(area, start, end) } != 0 {
        return;
    }

    // SAFETY: The range is valid and identifies an area mapping.
    unsafe { bindings::rust_helper_vmalloc_area_state_unmap(start, end) };
}
