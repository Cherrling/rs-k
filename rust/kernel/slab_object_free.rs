// SPDX-License-Identifier: GPL-2.0-only

//! Native slab object free.
//!
//! Rust owns cache ownership validation, null and zero-size handling,
//! large-allocation classification, tracing, and caller propagation.
//! C retains slab lookup, freelists, per-CPU caches, KFENCE, memory-cgroup
//! hooks, KASAN, page classification, and large-allocation release.

use crate::bindings;
use core::ffi::{c_uint, c_void};
use core::ptr;
use macros::export;

type Cache = bindings::kmem_cache;
type Slab = bindings::slab;

#[cfg(CONFIG_SLAB_OBJECT_FREE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_slab_free_test_failure(stage) }
}

#[cfg(not(CONFIG_SLAB_OBJECT_FREE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Frees one object through the selected cache.
///
/// # Safety
///
/// `cache` must remain live. `slab` must describe the page that contains
/// `object`, or be NULL after validation was skipped.
#[inline]
unsafe fn free_to_slab(cache: *mut Cache, slab: *mut Slab, object: *mut c_void, caller: usize) {
    if injected_failure(bindings::RUST_SLAB_FREE_TEST_FAIL_SLAB) {
        return;
    }

    // SAFETY: The caller supplied the cache, slab, and owned object.
    unsafe { bindings::rust_helper_slab_free_slab_object(cache, slab, object, caller) }
}

/// Frees one object through the general kfree classification path.
///
/// # Safety
///
/// `object` must be NULL, `ZERO_SIZE_PTR`, or an owned kmalloc or slab object.
pub(crate) unsafe fn kfree_with_caller(object: *const c_void, caller: usize) {
    // SAFETY: Tracing accepts the original object pointer, including NULL.
    unsafe { bindings::rust_helper_slab_free_trace_kfree(caller, object) };

    // SAFETY: The helper recognizes both kernel free sentinels.
    if unsafe { bindings::rust_helper_slab_free_is_zero_or_null(object) } {
        return;
    }

    // SAFETY: The kernel virtual address belongs to a valid page.
    let page = unsafe { bindings::rust_helper_slab_free_virt_to_page(object) };
    // SAFETY: The helper distinguishes slab pages from large allocations.
    let slab = unsafe { bindings::rust_helper_slab_free_page_slab(page) };
    if slab.is_null() {
        if injected_failure(bindings::RUST_SLAB_FREE_TEST_FAIL_LARGE) {
            return;
        }
        // SAFETY: The page is a live large kmalloc allocation.
        unsafe { bindings::rust_helper_slab_free_large(page, object.cast_mut()) };
        return;
    }

    // SAFETY: The slab page remains valid until the object is returned.
    let cache = unsafe { bindings::rust_helper_slab_free_slab_cache(slab) };
    // SAFETY: The slab owns the object and remains live through the free.
    unsafe { free_to_slab(cache, slab, object.cast_mut(), caller) }
}

/// Frees one object from a cache.
///
/// # Safety
///
/// `cache` must point to a live slab cache. `object` must be NULL or an owned
/// object from this cache.
#[export]
unsafe extern "C" fn kmem_cache_free(cache: *mut Cache, object: *mut c_void) {
    // Preserve the free caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The helper performs the retained page-to-slab lookup.
    let slab = unsafe { bindings::rust_helper_slab_free_virt_to_slab(object) };

    // SAFETY: The helper reports whether the cache requires ownership checks.
    if unsafe { bindings::rust_helper_slab_free_requires_validation(cache) } {
        let owner = if slab.is_null() {
            ptr::null_mut()
        } else {
            // SAFETY: A non-NULL slab identifies the cache that owns the object.
            unsafe { bindings::rust_helper_slab_free_slab_cache(slab) }
        };

        if slab.is_null() || owner != cache {
            // SAFETY: The retained diagnostic leaks the invalid object.
            unsafe { bindings::rust_helper_slab_free_warn_bad(cache, object) };
            return;
        }
    }

    // SAFETY: Trace the original cache, object, and caller.
    unsafe { bindings::rust_helper_slab_free_trace_cache(caller, object, cache) };
    // SAFETY: The caller supplied a live cache and owned object.
    unsafe { free_to_slab(cache, slab, object, caller) }
}

/// Frees memory allocated by kmalloc or a slab cache.
///
/// # Safety
///
/// `object` must be NULL, `ZERO_SIZE_PTR`, or an owned allocation.
#[export]
unsafe extern "C" fn kfree(object: *const c_void) {
    // Preserve the free caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The caller supplies an owned allocation or a free sentinel.
    unsafe { kfree_with_caller(object, caller) }
}
