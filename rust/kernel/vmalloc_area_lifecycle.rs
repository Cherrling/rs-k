// SPDX-License-Identifier: GPL-2.0-only

//! Native vmalloc area lifecycle.
//!
//! Rust owns public area creation, lookup, removal, mapping, rollback, null and
//! interrupt dispatch, page ownership transfer, and final release policy. C
//! retains the virtual-address trees, address allocator, page tables, KASAN,
//! debug checks, cache flushing, deferred work, and architecture primitives.

use crate::bindings;
use crate::task::might_sleep;
use core::ffi::{c_uint, c_void};
use macros::export;

type Page = bindings::page;
type VmStruct = bindings::vm_struct;

const NO_GUARD: usize = bindings::VM_NO_GUARD as usize;
const FLUSH_RESET_PERMS: usize = bindings::VM_FLUSH_RESET_PERMS as usize;
const MAP_PUT_PAGES: usize = bindings::VM_MAP_PUT_PAGES as usize;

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
/// Reserves a vmalloc area through the retained address allocator.
///
/// # Safety
///
/// The caller supplies a valid address range and an allocation policy accepted
/// by the virtual-address backend.
unsafe fn get_area(
    size: usize,
    flags: usize,
    start: usize,
    end: usize,
    caller: *const c_void,
) -> *mut VmStruct {
    if injected_failure(bindings::RUST_VMALLOC_AREA_TEST_FAIL_AREA) {
        return core::ptr::null_mut();
    }

    // SAFETY: The caller supplies the virtual-address range and allocation
    // policy accepted by the retained backend.
    unsafe { bindings::rust_helper_vmalloc_area_get(size, flags, start, end, caller) }
}

#[inline]
/// Removes one area from the retained virtual-address trees.
///
/// # Safety
///
/// `addr` must be page-aligned and identify a live area.
unsafe fn remove_area(addr: *const c_void) -> *mut VmStruct {
    // SAFETY: The caller supplies a page-aligned, live area address.
    unsafe { bindings::rust_helper_vmalloc_area_remove(addr) }
}

#[inline]
/// Maps pages into a newly reserved virtual range.
///
/// # Safety
///
/// `pages` must contain enough live page pointers for the requested size.
unsafe fn map_pages(
    addr: usize,
    size: usize,
    prot: bindings::pgprot_t,
    pages: *mut *mut Page,
) -> i32 {
    // SAFETY: The area owns the virtual range and the page array is live for
    // the requested count.
    unsafe { bindings::rust_helper_vmalloc_area_map(addr, size, prot, pages) }
}

#[inline]
fn default_range() -> (usize, usize) {
    // SAFETY: The helpers expose architecture vmalloc range constants.
    unsafe {
        (
            bindings::rust_helper_vmalloc_area_start(),
            bindings::rust_helper_vmalloc_area_end(),
        )
    }
}

/// Reserves a virtual area over the default vmalloc range.
///
/// # Safety
///
/// The returned area must be released with ``free_vm_area()`` or the matching
/// unmap operation.
#[export]
unsafe extern "C" fn get_vm_area(size: usize, flags: usize) -> *mut VmStruct {
    let caller = core::intrinsics::return_address().cast::<c_void>();
    let (start, end) = default_range();
    // SAFETY: The default range and caller follow the original contract.
    unsafe { get_area(size, flags, start, end, caller) }
}

/// Reserves a virtual area over the default vmalloc range with an explicit
/// caller.
///
/// # Safety
///
/// The returned area must be released with ``free_vm_area()`` or the matching
/// unmap operation.
#[export]
unsafe extern "C" fn get_vm_area_caller(
    size: usize,
    flags: usize,
    caller: *const c_void,
) -> *mut VmStruct {
    let (start, end) = default_range();
    // SAFETY: The default range and caller follow the original contract.
    unsafe { get_area(size, flags, start, end, caller) }
}

/// Reserves a virtual area over an explicit address range.
///
/// # Safety
///
/// The returned area must be released with ``free_vm_area()`` or the matching
/// unmap operation.
#[export]
unsafe extern "C" fn __get_vm_area_caller(
    size: usize,
    flags: usize,
    start: usize,
    end: usize,
    caller: *const c_void,
) -> *mut VmStruct {
    // SAFETY: The caller supplies the address range contract.
    unsafe { get_area(size, flags, start, end, caller) }
}

/// Finds a virtual area by its base address.
///
/// # Safety
///
/// The caller must keep the returned area valid with the original locking
/// contract.
#[export]
unsafe extern "C" fn find_vm_area(addr: *const c_void) -> *mut VmStruct {
    // SAFETY: The helper performs the retained lookup only.
    unsafe { bindings::rust_helper_vmalloc_area_find(addr) }
}

/// Removes a virtual area by its base address.
///
/// # Safety
///
/// ``addr`` must be null or identify a live vmalloc area.
#[export]
unsafe extern "C" fn remove_vm_area(addr: *const c_void) -> *mut VmStruct {
    might_sleep();

    // SAFETY: The helper inspects the pointer value only.
    let aligned = unsafe { bindings::rust_helper_vmalloc_area_page_aligned(addr) };
    if !aligned {
        // SAFETY: The helper emits the original address diagnostic.
        unsafe { bindings::rust_helper_vmalloc_area_warn_bad_address(addr) };
        return core::ptr::null_mut();
    }

    // SAFETY: The address is aligned and must identify a vmalloc area.
    unsafe { remove_area(addr) }
}

/// Releases memory in any non-NMI atomic context.
///
/// # Safety
///
/// ``addr`` must be null or a live vmalloc base address.
#[export]
unsafe extern "C" fn vfree_atomic(addr: *const c_void) {
    // SAFETY: The helper preserves the original NMI assertion.
    unsafe { bindings::rust_helper_vmalloc_area_bug_on_nmi() };
    // SAFETY: The caller transfers the allocation ownership.
    unsafe { bindings::rust_helper_vmalloc_area_kmemleak_free(addr) };
    // SAFETY: The helper queues the address on the current CPU.
    unsafe { bindings::rust_helper_vmalloc_area_defer_free(addr) };
}

/// Releases memory allocated by the vmalloc family.
///
/// # Safety
///
/// ``addr`` must be null or the base of a live vmalloc allocation.
#[export]
unsafe extern "C" fn vfree(addr: *const c_void) {
    // SAFETY: The helper reads interrupt state only.
    if unsafe { bindings::rust_helper_vmalloc_area_in_interrupt() } {
        // SAFETY: Deferred release accepts the original address contract.
        unsafe { vfree_atomic(addr) };
        return;
    }

    // SAFETY: The helper preserves the original NMI assertion.
    unsafe { bindings::rust_helper_vmalloc_area_bug_on_nmi() };
    // SAFETY: The caller transfers the allocation ownership.
    unsafe { bindings::rust_helper_vmalloc_area_kmemleak_free(addr) };
    might_sleep();

    if addr.is_null() {
        return;
    }

    // SAFETY: A non-null vfree address must identify a live area.
    let area = unsafe { remove_vm_area(addr) };
    if area.is_null() {
        // SAFETY: The helper emits the original vfree diagnostic.
        unsafe { bindings::rust_helper_vmalloc_area_warn_missing(addr, false) };
        return;
    }

    // SAFETY: Removal returned the unique owner of the area metadata.
    if unsafe { (*area).flags } & FLUSH_RESET_PERMS != 0 {
        // SAFETY: The area owns live physical pages and direct-map state.
        unsafe { bindings::rust_helper_vmalloc_area_reset_perms(area) };
    }

    // SAFETY: The removed area owns every physical page and page array.
    unsafe { bindings::rust_helper_vmalloc_area_free_pages(area) };
    // SAFETY: The removed area owns the page array storage.
    unsafe { bindings::kvfree((*area).pages.cast()) };
    // SAFETY: The removed area owns the vm_struct allocation.
    unsafe { bindings::kfree(area.cast()) };
}

/// Releases a virtual mapping created by ``vmap()``.
///
/// # Safety
///
/// ``addr`` must be null or a live vmap base address.
#[export]
unsafe extern "C" fn vunmap(addr: *const c_void) {
    // SAFETY: The helper preserves the original interrupt assertion.
    unsafe { bindings::rust_helper_vmalloc_area_bug_on_interrupt() };
    might_sleep();

    if addr.is_null() {
        return;
    }

    // SAFETY: A non-null vunmap address must identify a live area.
    let area = unsafe { remove_vm_area(addr) };
    if area.is_null() {
        // SAFETY: The helper emits the original vunmap diagnostic.
        unsafe { bindings::rust_helper_vmalloc_area_warn_missing(addr, true) };
        return;
    }

    // SAFETY: Removal returned the unique owner of the area metadata.
    unsafe { bindings::kfree(area.cast()) };
}

/// Maps a page array into a new virtual area.
///
/// # Safety
///
/// ``pages`` must contain ``count`` live page pointers. With
/// ``VM_MAP_PUT_PAGES`` the caller transfers the page array and one reference
/// per page to the returned area.
#[export]
unsafe extern "C" fn vmap(
    pages: *mut *mut Page,
    count: c_uint,
    mut flags: usize,
    prot: bindings::pgprot_t,
) -> *mut c_void {
    might_sleep();

    // SAFETY: The helper emits the original unsupported-flag warning.
    if unsafe { bindings::rust_helper_vmalloc_area_warn_reset_perms(flags) } {
        return core::ptr::null_mut();
    }

    // SAFETY: The helper emits the original guard warning.
    if unsafe { bindings::rust_helper_vmalloc_area_warn_no_guard(flags) } {
        flags &= !NO_GUARD;
    }

    // SAFETY: The helper compares against the live total page count.
    if !unsafe { bindings::rust_helper_vmalloc_area_count_valid(count) } {
        return core::ptr::null_mut();
    }

    let size = (count as usize).wrapping_shl(bindings::PAGE_SHIFT);
    let caller = core::intrinsics::return_address().cast::<c_void>();
    let (start, end) = default_range();
    // SAFETY: vmap uses the default vmalloc range and transferred page array.
    let area = unsafe { get_area(size, flags, start, end, caller) };
    if area.is_null() {
        return core::ptr::null_mut();
    }

    // SAFETY: The backend returned a live area owned by this call.
    let addr = unsafe { (*area).addr } as usize;
    let map_failed = injected_failure(bindings::RUST_VMALLOC_AREA_TEST_FAIL_MAP);
    let map_result = if map_failed {
        -1
    } else {
        // SAFETY: The caller supplied the pages for the live area range.
        unsafe { map_pages(addr, size, prot, pages) }
    };
    if map_result < 0 {
        // SAFETY: The newly created area has no published user.
        unsafe { vunmap(addr as *const c_void) };
        return core::ptr::null_mut();
    }

    if flags & MAP_PUT_PAGES != 0 {
        // SAFETY: The caller transferred the page array and its references.
        unsafe {
            (*area).pages = pages;
            (*area).nr_pages = count as usize;
        }
    }

    // SAFETY: The area is published and owned by the returned address.
    unsafe { (*area).addr }
}

/// Releases a reserved area description.
///
/// # Safety
///
/// ``area`` must be a live reserved area without underlying page mappings.
#[export]
unsafe extern "C" fn free_vm_area(area: *mut VmStruct) {
    // SAFETY: The caller supplies a live area.
    let addr = unsafe { (*area).addr }.cast_const();
    // SAFETY: The area identifies its own reserved virtual range.
    let removed = unsafe { remove_vm_area(addr) };
    // SAFETY: The retained assertion preserves the original identity rule.
    unsafe {
        bindings::rust_helper_vmalloc_area_bug_on_mismatch(removed != area);
    }
    // SAFETY: The caller transferred the area metadata to this entry.
    unsafe { bindings::kfree(area.cast()) };
}
