// SPDX-License-Identifier: GPL-2.0-only

//! Native slab object allocation.
//!
//! Rust owns allocation admission, zero-size and large-allocation selection,
//! kmalloc cache selection, tracing, KASAN attachment, and caller propagation.
//! C retains SLUB freelists, per-CPU caches, KFENCE, allocation hooks, cache
//! selection tables, and architecture-specific allocation mechanics.

use crate::bindings;
use core::ffi::{c_int, c_uint, c_void};
use core::ptr;
use macros::export;

type Cache = bindings::kmem_cache;
type Gfp = bindings::gfp_t;
type Lru = bindings::list_lru;

#[cfg(CONFIG_SLAB_OBJECT_ALLOC_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_slab_alloc_test_failure(stage) }
}

#[cfg(not(CONFIG_SLAB_OBJECT_ALLOC_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

/// Allocates one object from a live cache.
///
/// # Safety
///
/// `cache` must point to a live slab cache. `lru` must be NULL or point to a
/// live list lru. The caller must use allocation context flags that are valid
/// for the current context.
#[inline]
unsafe fn alloc_object(
    cache: *mut Cache,
    gfp: Gfp,
    node: c_int,
    size: usize,
    caller: usize,
    lru: *mut Lru,
) -> *mut c_void {
    if injected_failure(bindings::RUST_SLAB_ALLOC_TEST_FAIL_OBJECT) {
        return ptr::null_mut();
    }

    // SAFETY: The cache remains live and the helper performs backend allocation.
    unsafe {
        bindings::rust_helper_slab_alloc_object(
            cache,
            gfp,
            node,
            size,
            caller,
            // SAFETY: The helper returns the ordinary allocation policy.
            bindings::rust_helper_slab_alloc_default_flags(),
            lru,
        )
    }
}

/// Allocates one object and supplies the matching cache trace metadata.
///
/// # Safety
///
/// `cache` must point to a live slab cache. `lru` must be NULL or point to a
/// live list lru. The caller must use allocation context flags that are valid
/// for the current context.
#[inline]
unsafe fn alloc_cache_object(
    cache: *mut Cache,
    gfp: Gfp,
    node: c_int,
    caller: usize,
    lru: *mut Lru,
) -> *mut c_void {
    // SAFETY: The live cache supplies its original object size.
    let size = unsafe { bindings::rust_helper_slab_alloc_cache_object_size(cache) };
    // SAFETY: The caller supplied a live cache and valid allocation context.
    let object = unsafe { alloc_object(cache, gfp, node, size as usize, caller, lru) };

    // SAFETY: The cache and resulting object pointer remain valid for tracing.
    unsafe { bindings::rust_helper_slab_trace_cache_alloc(caller, object, cache, gfp, node) };
    object
}

/// Allocates one object from an explicit kmalloc cache.
///
/// # Safety
///
/// `cache` must point to a live kmalloc-compatible cache. `size` must not
/// exceed the cache object size. The caller must use allocation context flags
/// that are valid for the current context.
#[inline]
unsafe fn alloc_cache_kmalloc(
    cache: *mut Cache,
    gfp: Gfp,
    node: c_int,
    size: usize,
    caller: usize,
) -> *mut c_void {
    // SAFETY: The caller supplied a live cache and valid size.
    let object = unsafe { alloc_object(cache, gfp, node, size, caller, ptr::null_mut()) };
    // SAFETY: The cache and resulting object pointer remain valid for tracing.
    let alloc_size = unsafe { bindings::rust_helper_slab_alloc_cache_size(cache) };
    // SAFETY: Trace the original request and selected cache geometry.
    unsafe {
        bindings::rust_helper_slab_trace_kmalloc(
            caller,
            object,
            size,
            alloc_size as usize,
            gfp,
            node,
        )
    };
    // SAFETY: KASAN attaches the requested object bounds and returns the
    // allocation pointer.
    unsafe { bindings::rust_helper_slab_kasan_kmalloc(cache, object, size, gfp) }
}

/// Allocates one kmalloc object from a selected cache.
///
/// # Safety
///
/// `cache` must point to a live kmalloc-compatible cache. `size` must not
/// exceed the cache object size. The caller must use allocation context flags
/// that are valid for the current context.
#[inline]
unsafe fn alloc_general_kmalloc(
    cache: *mut Cache,
    gfp: Gfp,
    node: c_int,
    size: usize,
    caller: usize,
) -> *mut c_void {
    // SAFETY: The caller supplied a live cache and valid size.
    let object = unsafe { alloc_object(cache, gfp, node, size, caller, ptr::null_mut()) };
    // SAFETY: The live cache supplies its allocation geometry.
    let alloc_size = unsafe { bindings::rust_helper_slab_alloc_cache_size(cache) };
    // SAFETY: KASAN attaches the requested object bounds and returns the
    // allocation pointer.
    let object = unsafe { bindings::rust_helper_slab_kasan_kmalloc(cache, object, size, gfp) };
    // SAFETY: The selected cache and returned object pointer remain valid for
    // tracing.
    unsafe {
        bindings::rust_helper_slab_trace_kmalloc(
            caller,
            object,
            size,
            alloc_size as usize,
            gfp,
            node,
        )
    };
    object
}

/// Selects the kmalloc cache for one request.
///
/// # Safety
///
/// The kmalloc cache tables must remain valid during the call. The caller must
/// use allocation context flags that are valid for the current context.
#[cfg(not(CONFIG_KMALLOC_PARTITION_CACHES))]
#[inline]
unsafe fn select_cache(size: usize, gfp: Gfp) -> *mut Cache {
    #[cfg(not(CONFIG_SLAB_BUCKETS))]
    // SAFETY: The helper selects a cache from the live kmalloc tables.
    return unsafe {
        bindings::rust_helper_slab_kmalloc_cache(
            size,
            gfp,
            // SAFETY: The helper returns the ordinary allocation policy.
            bindings::rust_helper_slab_alloc_default_flags(),
        )
    };

    #[cfg(CONFIG_SLAB_BUCKETS)]
    // SAFETY: The helper selects a cache from the live kmalloc tables.
    return unsafe {
        bindings::rust_helper_slab_kmalloc_cache(
            size,
            ptr::null_mut(),
            gfp,
            // SAFETY: The helper returns the ordinary allocation policy.
            bindings::rust_helper_slab_alloc_default_flags(),
        )
    };
}

/// Selects the partitioned kmalloc cache for one request.
///
/// # Safety
///
/// The kmalloc cache tables must remain valid during the call. `token` must be
/// valid for the current allocation context. The caller must use allocation
/// context flags that are valid for the current context.
#[cfg(CONFIG_KMALLOC_PARTITION_CACHES)]
#[inline]
unsafe fn select_cache(size: usize, token: bindings::kmalloc_token_t, gfp: Gfp) -> *mut Cache {
    #[cfg(not(CONFIG_SLAB_BUCKETS))]
    // SAFETY: The helper selects a cache from the live kmalloc tables.
    return unsafe {
        bindings::rust_helper_slab_kmalloc_cache(
            size,
            token,
            gfp,
            // SAFETY: The helper returns the ordinary allocation policy.
            bindings::rust_helper_slab_alloc_default_flags(),
        )
    };

    #[cfg(CONFIG_SLAB_BUCKETS)]
    // SAFETY: The helper selects a cache from the live kmalloc tables.
    return unsafe {
        bindings::rust_helper_slab_kmalloc_cache(
            size,
            ptr::null_mut(),
            token,
            gfp,
            // SAFETY: The helper returns the ordinary allocation policy.
            bindings::rust_helper_slab_alloc_default_flags(),
        )
    };
}

/// Implements the shared kmalloc admission and dispatch path.
///
/// # Safety
///
/// `select` must return a live kmalloc-compatible cache when the request does
/// not use the zero-size or large-allocation path. The caller must use
/// allocation context flags that are valid for the current context.
unsafe fn kmalloc_impl(
    size: usize,
    gfp: Gfp,
    node: c_int,
    caller: usize,
    select: impl FnOnce() -> *mut Cache,
) -> *mut c_void {
    // SAFETY: The helper returns the maximum cache-backed allocation size.
    let max_cache_size = unsafe { bindings::rust_helper_slab_kmalloc_max_cache_size() };
    if size > max_cache_size {
        let object = if injected_failure(bindings::RUST_SLAB_ALLOC_TEST_FAIL_LARGE) {
            ptr::null_mut()
        } else {
            // SAFETY: The page allocator handles this allocation request.
            unsafe { bindings::__kmalloc_large_node_noprof(size, gfp, node) }
        };
        // SAFETY: The helper returns the rounded large-allocation size.
        let alloc_size = unsafe { bindings::rust_helper_slab_large_alloc_size(size) };
        // SAFETY: Tracing uses the original caller and rounded page allocation.
        unsafe {
            bindings::rust_helper_slab_trace_kmalloc(caller, object, size, alloc_size, gfp, node)
        };
        return object;
    }

    if size == 0 {
        // SAFETY: The helper returns the kernel zero-size sentinel.
        return unsafe { bindings::rust_helper_slab_zero_size_ptr() };
    }

    let cache = select();
    // SAFETY: Cache selection produced a live cache for this request.
    unsafe { alloc_general_kmalloc(cache, gfp, node, size, caller) }
}

/// Allocates one object from a cache.
///
/// # Safety
///
/// `cache` must point to a live slab cache.
#[export]
unsafe extern "C" fn kmem_cache_alloc_noprof(cache: *mut Cache, gfp: Gfp) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The caller supplied a live cache and allocation flags.
    unsafe { alloc_cache_object(cache, gfp, bindings::NUMA_NO_NODE, caller, ptr::null_mut()) }
}

/// Allocates one list-LRU-tracked object from a cache.
///
/// # Safety
///
/// `cache` must point to a live slab cache. `lru` must be NULL or valid.
#[export]
unsafe extern "C" fn kmem_cache_alloc_lru_noprof(
    cache: *mut Cache,
    lru: *mut Lru,
    gfp: Gfp,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The caller supplied a live cache, LRU, and allocation flags.
    unsafe { alloc_cache_object(cache, gfp, bindings::NUMA_NO_NODE, caller, lru) }
}

/// Allocates one object from a cache on a selected node.
///
/// # Safety
///
/// `cache` must point to a live slab cache.
#[export]
unsafe extern "C" fn kmem_cache_alloc_node_noprof(
    cache: *mut Cache,
    gfp: Gfp,
    node: c_int,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The caller supplied a live cache, node, and allocation flags.
    unsafe { alloc_cache_object(cache, gfp, node, caller, ptr::null_mut()) }
}

/// Allocates one kmalloc object.
///
/// # Safety
///
/// The caller must use allocation context flags that are valid for the current
/// context.
#[cfg(not(CONFIG_KMALLOC_PARTITION_CACHES))]
#[export]
unsafe extern "C" fn __kmalloc_noprof(size: usize, gfp: Gfp) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The selected cache is derived from the live kmalloc tables.
    unsafe {
        kmalloc_impl(size, gfp, bindings::NUMA_NO_NODE, caller, || {
            select_cache(size, gfp)
        })
    }
}

/// Allocates one partitioned kmalloc object.
///
/// # Safety
///
/// `token` must be valid for the current allocation context. The caller must
/// use allocation context flags that are valid for the current context.
#[cfg(CONFIG_KMALLOC_PARTITION_CACHES)]
#[export]
unsafe extern "C" fn __kmalloc_noprof(
    size: usize,
    token: bindings::kmalloc_token_t,
    gfp: Gfp,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The selected cache is derived from the live kmalloc tables.
    unsafe {
        kmalloc_impl(size, gfp, bindings::NUMA_NO_NODE, caller, || {
            select_cache(size, token, gfp)
        })
    }
}

/// Allocates one kmalloc object on a selected node.
///
/// # Safety
///
/// `node` must be a valid NUMA node or `NUMA_NO_NODE`. The caller must use
/// allocation context flags that are valid for the current context.
#[cfg(all(not(CONFIG_KMALLOC_PARTITION_CACHES), not(CONFIG_SLAB_BUCKETS)))]
#[export]
unsafe extern "C" fn __kmalloc_node_noprof(size: usize, gfp: Gfp, node: c_int) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The selected cache is derived from the live kmalloc tables.
    unsafe {
        kmalloc_impl(size, gfp, node, caller, || {
            bindings::rust_helper_slab_kmalloc_cache(
                size,
                gfp,
                // SAFETY: The helper returns the ordinary allocation policy.
                bindings::rust_helper_slab_alloc_default_flags(),
            )
        })
    }
}

/// Allocates one bucketed kmalloc object on a selected node.
///
/// # Safety
///
/// `buckets` must be NULL or point to valid kmalloc buckets. `node` must be a
/// valid NUMA node or `NUMA_NO_NODE`. The caller must use allocation context
/// flags that are valid for the current context.
#[cfg(all(not(CONFIG_KMALLOC_PARTITION_CACHES), CONFIG_SLAB_BUCKETS))]
#[export]
unsafe extern "C" fn __kmalloc_node_noprof(
    size: usize,
    buckets: *mut bindings::kmem_buckets,
    gfp: Gfp,
    node: c_int,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The selected cache is derived from the live kmalloc tables.
    unsafe {
        kmalloc_impl(size, gfp, node, caller, || {
            bindings::rust_helper_slab_kmalloc_cache(
                size,
                buckets,
                gfp,
                // SAFETY: The helper returns the ordinary allocation policy.
                bindings::rust_helper_slab_alloc_default_flags(),
            )
        })
    }
}

/// Allocates one partitioned kmalloc object on a selected node.
///
/// # Safety
///
/// `token` must be valid for the current allocation context. `node` must be a
/// valid NUMA node or `NUMA_NO_NODE`. The caller must use allocation context
/// flags that are valid for the current context.
#[cfg(all(CONFIG_KMALLOC_PARTITION_CACHES, not(CONFIG_SLAB_BUCKETS)))]
#[export]
unsafe extern "C" fn __kmalloc_node_noprof(
    size: usize,
    token: bindings::kmalloc_token_t,
    gfp: Gfp,
    node: c_int,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The selected cache is derived from the live kmalloc tables.
    unsafe {
        kmalloc_impl(size, gfp, node, caller, || {
            bindings::rust_helper_slab_kmalloc_cache(
                size,
                token,
                gfp,
                // SAFETY: The helper returns the ordinary allocation policy.
                bindings::rust_helper_slab_alloc_default_flags(),
            )
        })
    }
}

/// Allocates one bucketed and partitioned kmalloc object on a selected node.
///
/// # Safety
///
/// `buckets` must be NULL or point to valid kmalloc buckets. `token` must be
/// valid for the current allocation context. `node` must be a valid NUMA node
/// or `NUMA_NO_NODE`. The caller must use allocation context flags that are
/// valid for the current context.
#[cfg(all(CONFIG_KMALLOC_PARTITION_CACHES, CONFIG_SLAB_BUCKETS))]
#[export]
unsafe extern "C" fn __kmalloc_node_noprof(
    size: usize,
    buckets: *mut bindings::kmem_buckets,
    token: bindings::kmalloc_token_t,
    gfp: Gfp,
    node: c_int,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The selected cache is derived from the live kmalloc tables.
    unsafe {
        kmalloc_impl(size, gfp, node, caller, || {
            bindings::rust_helper_slab_kmalloc_cache(
                size,
                buckets,
                token,
                gfp,
                // SAFETY: The helper returns the ordinary allocation policy.
                bindings::rust_helper_slab_alloc_default_flags(),
            )
        })
    }
}

/// Allocates from one explicit kmalloc-compatible cache.
///
/// # Safety
///
/// `cache` must point to a live kmalloc-compatible cache.
#[export]
unsafe extern "C" fn __kmalloc_cache_noprof(
    cache: *mut Cache,
    gfp: Gfp,
    size: usize,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The caller supplied a live cache and valid allocation size.
    unsafe { alloc_cache_kmalloc(cache, gfp, bindings::NUMA_NO_NODE, size, caller) }
}

/// Allocates from one explicit cache on a selected node.
///
/// # Safety
///
/// `cache` must point to a live kmalloc-compatible cache.
#[export]
unsafe extern "C" fn __kmalloc_cache_node_noprof(
    cache: *mut Cache,
    gfp: Gfp,
    node: c_int,
    size: usize,
) -> *mut c_void {
    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as usize;
    // SAFETY: The caller supplied a live cache, node, and valid size.
    unsafe { alloc_cache_kmalloc(cache, gfp, node, size, caller) }
}
