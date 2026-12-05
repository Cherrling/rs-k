// SPDX-License-Identifier: GPL-2.0-only

//! Native slab object layout state.
//!
//! Rust directly defines `slab_is_available()`, `kfree_sensitive()`,
//! `kfree_nolock()`, and `kmem_cache_free_bulk()`. Rust owns sentinel
//! rejection, sensitive zeroing and release, no-lock hook ordering, sheaf and
//! detached-freelist selection, remote-object partitioning, and bulk-loop
//! termination. C retains slab and cache layouts, detached freelist
//! construction, per-CPU sheaves, sanitizer hooks, statistics, and backend
//! release primitives.

use crate::bindings;
use crate::ffi::{c_uint, c_void};
use core::ptr;
use macros::export;

type Cache = bindings::kmem_cache;
type DetachedFreelist = bindings::rust_slab_detached_freelist;

#[cfg(CONFIG_SLAB_OBJECT_LAYOUT_STATE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_slab_layout_test_failure(stage) }
}

#[cfg(not(CONFIG_SLAB_OBJECT_LAYOUT_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Returns whether slab caches are available to general allocation callers.
#[export]
extern "C" fn slab_is_available() -> bool {
    // SAFETY: The helper reads the retained boot-state storage.
    unsafe { bindings::rust_helper_slab_layout_state() >= bindings::RUST_SLAB_LAYOUT_STATE_UP }
}

/// Clears the complete allocated object before releasing it.
///
/// # Safety
///
/// `object` must be NULL, `ZERO_SIZE_PTR`, or an owned kmalloc allocation.
#[export]
unsafe extern "C" fn kfree_sensitive(object: *const c_void) {
    // Preserve the caller across sensitive clearing and the general free path.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The helper preserves ksize() semantics for free sentinels.
    let size = unsafe { bindings::rust_helper_slab_layout_ksize(object) };

    if size != 0 {
        // SAFETY: The owned allocation covers the complete ksize() range.
        unsafe { bindings::rust_helper_slab_layout_kasan_unpoison(object, size) };
        // SAFETY: KASAN now permits access to the complete allocation.
        unsafe { bindings::rust_helper_slab_layout_memzero_explicit(object.cast_mut(), size) };
    }

    if injected_failure(bindings::RUST_SLAB_LAYOUT_TEST_FAIL_SENSITIVE_RELEASE) {
        return;
    }

    // SAFETY: The caller supplied the original allocation or a free sentinel.
    unsafe { crate::slab_object_free::kfree_with_caller(object, caller) }
}

/// Frees an object that is safe to release from restricted contexts.
///
/// # Safety
///
/// `object` must be NULL, `ZERO_SIZE_PTR`, or an owned `kmalloc_nolock()`
/// allocation.
#[export]
unsafe extern "C" fn kfree_nolock(object: *const c_void) {
    if injected_failure(bindings::RUST_SLAB_LAYOUT_TEST_FAIL_NOLOCK_START) {
        return;
    }

    // SAFETY: The helper recognizes both kernel free sentinels.
    if unsafe { bindings::rust_helper_slab_layout_is_zero_or_null(object) } {
        return;
    }

    // SAFETY: The kernel virtual address belongs to a valid slab or page.
    let slab = unsafe { bindings::rust_helper_slab_layout_virt_to_slab(object) };
    if slab.is_null() {
        // SAFETY: This diagnostic is the retained behavior for unsupported
        // large allocations. The object remains owned by the caller.
        unsafe { bindings::rust_helper_slab_layout_warn_large_kmalloc() };
        return;
    }

    // SAFETY: The slab remains valid until the object returns to the allocator.
    let cache = unsafe { bindings::rust_helper_slab_layout_slab_cache(slab) };
    let mut object_ptr = object.cast_mut().cast::<c_void>();

    // SAFETY: The caller supplied an object allocated without the skipped
    // debug hooks. These are the hooks supported by the no-lock contract.
    unsafe { bindings::rust_helper_slab_layout_memcg_free(cache, slab, &mut object_ptr) };
    // SAFETY: Allocation tagging uses the same slab and object array.
    unsafe { bindings::rust_helper_slab_layout_alloc_tag_free(cache, slab, &mut object_ptr) };
    // SAFETY: KMSAN supports the no-lock allocation path.
    unsafe { bindings::rust_helper_slab_layout_kmsan_free(cache, object_ptr) };
    // SAFETY: KASAN validates the object before any allocator metadata changes.
    if unsafe { bindings::rust_helper_slab_layout_kasan_pre_free(cache, object_ptr) } {
        return;
    }
    // SAFETY: The object passed the pre-free validation. Quarantine exclusion
    // preserves the original no-lock contract.
    unsafe { bindings::rust_helper_slab_layout_kasan_free_noquarantine(cache, object_ptr) };

    // SAFETY: The sanitizer hooks completed for this slab and object.
    if unsafe { bindings::rust_helper_slab_layout_can_free_to_pcs(slab) }
        // SAFETY: No locks are permitted on this no-lock path.
        && unsafe { bindings::rust_helper_slab_layout_free_to_pcs(cache, object_ptr, false) }
    {
        return;
    }

    // SAFETY: The caller owns the sanitized object and restricted contexts
    // require deferred slab release.
    unsafe { bindings::rust_helper_slab_layout_defer_free(cache, object_ptr) };
}

/// Frees objects first to per-CPU sheaves when available.
///
/// # Safety
///
/// `cache` must remain live. Every entry in `objects` must be an owned object
/// from `cache`, or from the allocator when `cache` is NULL.
unsafe fn free_bulk_to_sheaves(cache: *mut Cache, size: usize, objects: *mut *mut c_void) {
    // SAFETY: The cache remains live for the complete bulk operation.
    let init = unsafe { bindings::rust_helper_slab_layout_want_init_on_free(cache) };
    let base = objects;
    let mut unprocessed = size;
    let mut index = 0;
    let mut remote_count = 0;

    while index < unprocessed {
        // SAFETY: The caller supplied this owned object entry. The object
        // remains allocated until its hook sequence ends.
        let slab = unsafe { bindings::rust_helper_slab_layout_virt_to_slab(*objects.add(index)) };

        // SAFETY: The free hooks receive this single live object.
        unsafe { bindings::rust_helper_slab_layout_memcg_free(cache, slab, objects.add(index)) };
        // SAFETY: Allocation tagging uses the same live slab and entry.
        unsafe {
            bindings::rust_helper_slab_layout_alloc_tag_free(cache, slab, objects.add(index))
        };
        // SAFETY: The free hooks can replace the entry with the object pointer
        // that the remaining release path must use.
        let object = unsafe { *objects.add(index) };
        // SAFETY: The retained hook validates KFENCE, KASAN, and delayed reuse.
        if !unsafe { bindings::rust_helper_slab_layout_slab_free_hook(cache, object, init) } {
            // SAFETY: Replace the consumed entry with the final unprocessed
            // object, preserving the original in-place partition.
            unsafe {
                *objects.add(index) = *objects.add(unprocessed - 1);
            }
            unprocessed -= 1;
            continue;
        }

        // SAFETY: The hook completed and the object still belongs to the slab.
        if !unsafe { bindings::rust_helper_slab_layout_can_free_to_pcs(slab) } {
            if index != remote_count {
                // SAFETY: Both indices address initialized entries in the
                // caller-provided object array.
                unsafe {
                    let remote = objects.add(remote_count);
                    ptr::swap_nonoverlapping(remote, objects.add(index), 1);
                }
            }
            remote_count += 1;
        }

        index += 1;
    }

    let mut local_objects = objects.wrapping_add(remote_count);
    let mut local_size = unprocessed - remote_count;
    while local_size != 0 {
        // SAFETY: The entries completed their free hooks and are ready for one
        // sheaf transfer.
        let batch = unsafe {
            bindings::rust_helper_slab_layout_free_to_pcs_batch(cache, local_size, local_objects)
                as usize
        };

        if batch == 0 {
            // SAFETY: The sheaf fast path declined the complete remaining
            // local batch. The backend owns their final freelist transfer.
            unsafe {
                bindings::rust_helper_slab_layout_free_backend_bulk(
                    cache,
                    local_size,
                    local_objects,
                )
            };
            // SAFETY: Account the objects released through the slow path.
            unsafe { bindings::rust_helper_slab_layout_stat_free_slowpath(cache, local_size) };
            break;
        }

        // SAFETY: The helper reports the exact prefix transferred to a sheaf.
        local_objects = unsafe { local_objects.add(batch) };
        local_size -= batch;
    }

    // Process remote objects last to reduce migration during the local sheaf
    // transfers.
    if remote_count != 0 {
        // SAFETY: The remote prefix is complete and its final release bypasses
        // the local sheaf path.
        unsafe { bindings::rust_helper_slab_layout_free_backend_bulk(cache, remote_count, base) };
        // SAFETY: Account the remote objects released through the slow path.
        unsafe { bindings::rust_helper_slab_layout_stat_free_slowpath(cache, remote_count) };
    }
}

/// Frees one batch of objects through the selected cache or the general path.
///
/// # Safety
///
/// `cache` must remain live. Every entry in `objects` must be an owned object
/// from `cache`, or from the allocator when `cache` is NULL.
#[export]
unsafe extern "C" fn kmem_cache_free_bulk(
    cache: *mut Cache,
    size: usize,
    objects: *mut *mut c_void,
) {
    if size == 0 {
        return;
    }
    if injected_failure(bindings::RUST_SLAB_LAYOUT_TEST_FAIL_BULK_START) {
        return;
    }

    if !cache.is_null() {
        // SAFETY: The caller supplied a live cache.
        if unsafe { bindings::rust_helper_slab_layout_cache_has_sheaves(cache) } {
            // SAFETY: The caller supplied objects from this live cache.
            unsafe { free_bulk_to_sheaves(cache, size, objects) };
            return;
        }
    }

    let caller = core::intrinsics::return_address() as usize;
    let mut remaining = size;
    while remaining != 0 {
        let mut detached = DetachedFreelist {
            slab: ptr::null_mut(),
            tail: ptr::null_mut(),
            freelist: ptr::null_mut(),
            cnt: 0,
            s: ptr::null_mut(),
        };

        // SAFETY: The helper progressively consumes the remaining array and
        // constructs one detached freelist for the next release.
        remaining = unsafe {
            bindings::rust_helper_slab_layout_build_detached_freelist(
                cache,
                remaining,
                objects,
                &mut detached,
            )
        };

        // A NULL slab represents a large kmalloc allocation already released
        // by the retained page-backend helper.
        if detached.slab.is_null() {
            continue;
        }

        // SAFETY: The detached freelist contains objects from this live slab.
        unsafe {
            bindings::rust_helper_slab_layout_slab_free_bulk(
                detached.s,
                detached.slab,
                detached.freelist,
                detached.tail,
                objects.add(remaining),
                detached.cnt,
                caller,
            )
        };
    }
}
