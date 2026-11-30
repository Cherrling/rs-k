// SPDX-License-Identifier: GPL-2.0-only

//! Native slab cache lifecycle.
//!
//! Rust owns cache creation admission, merge selection, construction rollback,
//! reference-based destruction, and shrink invocation. C retains slab page
//! internals, freelists, per-CPU state, locking primitives, KASAN hooks, sysfs
//! storage, and architecture-specific allocation mechanics.

use crate::bindings;
use core::ffi::{c_int, c_uint, c_void};
use core::ptr;
use macros::export;

type Cache = bindings::kmem_cache;
type CacheArgs = bindings::kmem_cache_args;
type Flags = bindings::slab_flags_t;
type Name = *const u8;

struct CacheCreate {
    cache: *mut Cache,
    error: c_int,
}

impl CacheCreate {
    const fn success(cache: *mut Cache) -> Self {
        Self { cache, error: 0 }
    }

    const fn failure(error: c_int) -> Self {
        Self {
            cache: ptr::null_mut(),
            error,
        }
    }
}

#[cfg(CONFIG_SLAB_CACHE_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped KUnit state.
    unsafe { bindings::rust_helper_slab_test_failure(stage) }
}

#[cfg(not(CONFIG_SLAB_CACHE_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[inline]
fn align_to(value: c_uint, align: c_uint) -> c_uint {
    value.wrapping_add(align - 1) & !(align - 1)
}

/// Applies the slab alignment policy to one object size.
///
/// # Safety
///
/// The helpers read architecture and global slab settings.
unsafe fn calculate_alignment(flags: Flags, align: c_uint, size: c_uint) -> c_uint {
    let mut align = align;

    // SAFETY: This is the configured hardware-cache alignment bit.
    if flags & unsafe { bindings::rust_helper_slab_hwcache_align_flag() } != 0 {
        // SAFETY: The architecture supplies a positive cache-line size.
        let mut cache_line = unsafe { bindings::rust_helper_slab_cache_line_size() };
        while size <= cache_line / 2 {
            cache_line /= 2;
        }
        align = core::cmp::max(align, cache_line);
    }

    // SAFETY: The architecture supplies its minimum slab alignment.
    align = core::cmp::max(align, unsafe { bindings::rust_helper_slab_arch_minalign() });
    align_to(align, core::mem::size_of::<*const c_void>() as c_uint)
}

/// Applies debug flag admission to one cache request.
///
/// # Safety
///
/// Debug helpers change global slab tracing state.
unsafe fn normalize_debug_flags(mut flags: Flags) -> Flags {
    // SAFETY: The helper returns the configured debug flag mask.
    let debug_flags = unsafe { bindings::rust_helper_slab_debug_flags() };
    if cfg!(CONFIG_SLUB_DEBUG) {
        if flags & debug_flags != 0 {
            // SAFETY: Explicit debug flags enable the global tracing branch.
            unsafe { bindings::rust_helper_slab_enable_debug() };
        }
        // SAFETY: This is the configured owner-tracking flag.
        if flags & unsafe { bindings::rust_helper_slab_store_user_flag() } != 0 {
            // SAFETY: Owner tracking uses the global stack depot.
            unsafe { bindings::rust_helper_slab_init_stack_depot() };
        }
    } else {
        flags &= !debug_flags;
    }
    flags
}

/// Validates one cache creation request.
///
/// # Safety
///
/// `name` must be NULL or point to a NUL-terminated string.
unsafe fn sanity_check(name: Name, size: c_uint) -> c_int {
    if !cfg!(CONFIG_DEBUG_VM) {
        return 0;
    }

    if name.is_null()
        // SAFETY: This helper samples interrupt context for the caller.
        || unsafe { bindings::rust_helper_slab_in_interrupt() }
        // SAFETY: The helper returns the configured kmalloc object limit.
        || size > unsafe { bindings::rust_helper_slab_kmalloc_max_size() }
    {
        // SAFETY: The helper reports the rejected original name.
        unsafe { bindings::rust_helper_slab_sanity_error(name) };
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The name is valid and the slab lock protects duplicate lookup.
    if unsafe { bindings::rust_helper_slab_name_is_duplicate(name) } {
        // SAFETY: Duplicate cache names confuse slab users.
        unsafe { bindings::rust_helper_slab_warn_duplicate_name(name) };
    }
    // SAFETY: Spaces confuse slab name parsers.
    if unsafe { bindings::rust_helper_slab_name_has_space(name) } {
        // SAFETY: Report the accepted but ambiguous cache name.
        unsafe { bindings::rust_helper_slab_warn_name_space(name) };
    }

    0
}

/// Finds one cache compatible with a requested merge.
///
/// # Safety
///
/// The caller must hold `slab_mutex`. `name` and `args` must be valid.
unsafe fn find_mergeable(
    object_size: c_uint,
    flags: Flags,
    name: Name,
    args: *mut CacheArgs,
) -> *mut Cache {
    // SAFETY: The slab lock is held and all pointers are valid for the search.
    let flags = unsafe { bindings::rust_helper_slab_adjust_flags(flags, name) };
    // SAFETY: The argument block remains valid for the complete search.
    let (has_ctor, usersize) = unsafe { ((*args).ctor.is_some(), (*args).usersize) };
    // SAFETY: The helper reads the live slab merge mode.
    if unsafe { bindings::rust_helper_slab_merge_disabled() }
        || has_ctor
        || (cfg!(CONFIG_HARDENED_USERCOPY) && usersize != 0)
        || flags
            // SAFETY: The helper returns the configured unmergeable mask.
            & unsafe { bindings::rust_helper_slab_never_merge_flags() }
            != 0
    {
        return ptr::null_mut();
    }

    let mut size = align_to(object_size, core::mem::size_of::<*const c_void>() as c_uint);
    // SAFETY: Alignment uses architecture and global slab settings.
    let align = unsafe { calculate_alignment(flags, (*args).align, size) };
    size = align_to(size, align);

    // SAFETY: The helper returns the reverse-list root or NULL.
    let mut cache = unsafe { bindings::rust_helper_slab_cache_last() };
    while !cache.is_null() {
        // SAFETY: The caller holds the slab cache list lock.
        let cache_flags = unsafe { bindings::rust_helper_slab_cache_flags(cache) };
        // SAFETY: The live cache supplies all merge-compatibility fields.
        let (cache_size, cache_refs, has_cache_ctor, cache_usersize) = unsafe {
            (
                bindings::rust_helper_slab_cache_size(cache),
                bindings::rust_helper_slab_cache_refcount(cache),
                bindings::rust_helper_slab_cache_ctor_present(cache),
                bindings::rust_helper_slab_cache_usersize(cache),
            )
        };
        // SAFETY: The helper returns the configured merge compatibility mask.
        let merge_same = unsafe { bindings::rust_helper_slab_merge_same_flags() };

        // SAFETY: The helper returns the configured unmergeable mask.
        let unmergeable = unsafe { bindings::rust_helper_slab_merge_disabled() }
            || cache_flags & unsafe { bindings::rust_helper_slab_never_merge_flags() } != 0
            || has_cache_ctor
            || cache_usersize != 0
            || cache_refs < 0;

        if !unmergeable
            && size <= cache_size
            && flags & merge_same == cache_flags & merge_same
            && cache_size & !(align - 1) == cache_size
            && cache_size - size < core::mem::size_of::<*const c_void>() as c_uint
        {
            // SAFETY: The selected cache and alias name remain live.
            let alias_error = unsafe { bindings::rust_helper_slab_sysfs_alias(cache, name) };
            if alias_error != 0 {
                // SAFETY: The alias name remains live for diagnostics.
                unsafe { bindings::rust_helper_slab_warn_alias(name) };
            }

            // SAFETY: The alias owns one additional reference to the cache.
            unsafe { bindings::rust_helper_slab_cache_add_ref(cache) };
            // SAFETY: The caller holds the slab lock during alias publication.
            let (cache_object_size, cache_inuse) = unsafe {
                (
                    bindings::rust_helper_slab_cache_object_size(cache),
                    bindings::rust_helper_slab_cache_inuse(cache),
                )
            };
            // SAFETY: The alias reference permits the size expansion.
            unsafe {
                bindings::rust_helper_slab_cache_set_object_size(
                    cache,
                    core::cmp::max(cache_object_size, object_size),
                );
                bindings::rust_helper_slab_cache_set_inuse(
                    cache,
                    core::cmp::max(
                        cache_inuse,
                        align_to(object_size, core::mem::size_of::<*const c_void>() as c_uint),
                    ),
                );
            }
            return cache;
        }

        // SAFETY: The helper returns the previous list entry or NULL.
        cache = unsafe { bindings::rust_helper_slab_cache_prev(cache) };
    }

    ptr::null_mut()
}

/// Builds one unmerged cache from already validated arguments.
///
/// # Safety
///
/// The caller must hold `slab_mutex`. `name` and `args` must be valid.
unsafe fn create_cache(
    name: Name,
    object_size: c_uint,
    args: *mut CacheArgs,
    flags: Flags,
) -> CacheCreate {
    // SAFETY: Argument and slab primitive state are valid for the call.
    if unsafe { (*args).use_freeptr_offset } {
        // SAFETY: The argument block remains valid for the complete call.
        let (offset, has_ctor) = unsafe { ((*args).freeptr_offset, (*args).ctor.is_some()) };
        let placement_ok = flags
            // SAFETY: The helper returns the configured RCU cache bit.
            & unsafe { bindings::rust_helper_slab_typesafe_by_rcu_flag() }
            != 0
            || has_ctor;
        // SAFETY: The helper checks the backend free-pointer alignment.
        let aligned = unsafe { bindings::rust_helper_slab_freeptr_alignment_valid(offset) };
        if offset >= object_size || !placement_ok || !aligned {
            return CacheCreate::failure(-(bindings::EINVAL as c_int));
        }
    }

    // SAFETY: The metadata cache is available after slab initialization.
    let cache = unsafe { bindings::rust_helper_slab_cache_meta_alloc() };
    if cache.is_null() {
        return CacheCreate::failure(-(bindings::ENOMEM as c_int));
    }

    // SAFETY: The metadata object is exclusively owned and initialized.
    let error = unsafe {
        bindings::rust_helper_slab_cache_do_create(cache, name, object_size, args, flags)
    };
    if error != 0 {
        // SAFETY: Construction failed and the metadata object is unlinked.
        unsafe { bindings::rust_helper_slab_cache_meta_free(cache) };
        return CacheCreate::failure(error);
    }

    // SAFETY: Construction completed and the cache becomes globally visible.
    unsafe { bindings::rust_helper_slab_cache_publish(cache) };
    CacheCreate::success(cache)
}

/// Creates one slab cache.
///
/// # Safety
///
/// `name` must be a valid NUL-terminated string and `args` must be valid for
/// the complete call. The caller must not be in interrupt context.
#[export]
unsafe extern "C" fn __kmem_cache_create_args(
    name: Name,
    object_size: c_uint,
    args: *mut CacheArgs,
    flags: Flags,
) -> *mut Cache {
    // SAFETY: Debug admission changes global slab tracing state.
    let mut flags = unsafe { normalize_debug_flags(flags) };
    // SAFETY: The argument block remains valid for the complete call.
    if unsafe { (*args).sheaf_capacity } != 0 {
        // SAFETY: Sheaf caches use the backend-provided no-merge bit.
        flags |= unsafe { bindings::rust_helper_slab_no_merge_flag() };
    }

    // SAFETY: The caller supplied the original cache-creation context.
    unsafe { bindings::rust_helper_slab_cache_lock() };

    let mut cache = ptr::null_mut();

    // SAFETY: Validation reads the caller-provided name and size.
    let mut error = unsafe { sanity_check(name, object_size) };
    if error == 0 {
        // SAFETY: The helper returns the configured permitted flag mask.
        let permitted = unsafe { bindings::rust_helper_slab_permitted_flags() };
        if flags & !permitted != 0 {
            error = -(bindings::EINVAL as c_int);
        }
    }

    if error == 0 {
        // SAFETY: The helper checks whether memory-cgroup accounting is active.
        if !unsafe { bindings::rust_helper_slab_memcg_kmem_disabled() } {
            // SAFETY: This is the backend accounting eligibility bit.
            flags |= unsafe { bindings::rust_helper_slab_may_account_flag() };
        }

        // SAFETY: The argument block remains exclusively borrowed for this call.
        let args_ref = unsafe { &mut *args };
        let usercopy_invalid = !cfg!(CONFIG_HARDENED_USERCOPY)
            || (args_ref.usersize == 0 && args_ref.useroffset != 0)
            || object_size < args_ref.usersize
            || object_size - args_ref.usersize < args_ref.useroffset;
        if usercopy_invalid {
            if cfg!(CONFIG_HARDENED_USERCOPY) {
                // SAFETY: Invalid configured usercopy bounds emit one warning.
                unsafe { bindings::rust_helper_slab_warn_usercopy() };
            }
            args_ref.usersize = 0;
            args_ref.useroffset = 0;
        }

        // SAFETY: The slab lock is held for the complete merge search.
        cache = unsafe { find_mergeable(object_size, flags, name, args) };
    }

    if error == 0 && cache.is_null() {
        if injected_failure(bindings::RUST_SLAB_TEST_FAIL_CREATE_NAME) {
            error = -(bindings::ENOMEM as c_int);
        } else {
            // SAFETY: The cache name remains owned until publication or failure.
            let cache_name = unsafe { bindings::rust_helper_slab_strdup_name(name) };
            if cache_name.is_null() {
                error = -(bindings::ENOMEM as c_int);
            } else {
                // SAFETY: Alignment uses validated arguments and slab settings.
                unsafe { (*args).align = calculate_alignment(flags, (*args).align, object_size) };

                let create = if injected_failure(bindings::RUST_SLAB_TEST_FAIL_CREATE_CACHE) {
                    CacheCreate::failure(-(bindings::ENOMEM as c_int))
                } else {
                    // SAFETY: The name and arguments remain live for construction.
                    unsafe { create_cache(cache_name, object_size, args, flags) }
                };
                cache = create.cache;
                error = create.error;
                if cache.is_null() {
                    // SAFETY: Construction did not install the duplicate name.
                    unsafe { bindings::rust_helper_slab_free_name(cache_name) };
                }
            }
        }
    }

    // SAFETY: Unlock the mutex held at the start of creation.
    unsafe { bindings::rust_helper_slab_cache_unlock() };

    if !cache.is_null() {
        return cache;
    }

    if flags
        // SAFETY: The helper returns the configured panic-on-error flag.
        & unsafe { bindings::rust_helper_slab_panic_flag() }
        != 0
    {
        // SAFETY: The caller requested that cache-creation failure is fatal.
        unsafe { bindings::rust_helper_slab_create_panic(name, error) };
    }

    // SAFETY: Reporting uses the original cache name and selected error.
    unsafe { bindings::rust_helper_slab_create_warn(name, error) };
    ptr::null_mut()
}

/// Destroys or drops one reference from a slab cache.
///
/// # Safety
///
/// `cache` must be NULL or point to a live slab cache.
#[export]
unsafe extern "C" fn kmem_cache_destroy(cache: *mut Cache) {
    // SAFETY: The helper rejects NULL and KASAN-invalid cache pointers.
    if !unsafe { bindings::rust_helper_slab_cache_valid(cache) } {
        return;
    }
    if injected_failure(bindings::RUST_SLAB_TEST_FAIL_DESTROY_EARLY) {
        return;
    }

    // SAFETY: The cache is live and owns no in-flight kvfree_rcu work after this doorbell.
    unsafe { bindings::rust_helper_slab_kvfree_rcu_barrier(cache) };

    // SAFETY: The helper reports whether this cache needs the RCU debug barrier.
    if unsafe { bindings::rust_helper_slab_rcu_debug_barrier_needed(cache) } {
        // SAFETY: RCU-debugged type-safe caches must retire callbacks first.
        unsafe { bindings::rust_helper_slab_rcu_barrier() };
    }

    // SAFETY: Deferred kmalloc and kfree workers may reference this cache.
    unsafe { bindings::rust_helper_slab_deferred_work_barrier() };

    // SAFETY: Hotplug exclusion protects the global cache list.
    unsafe {
        bindings::rust_helper_slab_cpus_read_lock();
        bindings::rust_helper_slab_cache_lock();
    }

    // SAFETY: The slab lock makes the reference transition exclusive.
    if unsafe { bindings::rust_helper_slab_cache_drop_ref(cache) } != 0 {
        // SAFETY: Release both locks without changing the live cache.
        unsafe {
            bindings::rust_helper_slab_cache_unlock();
            bindings::rust_helper_slab_cpus_read_unlock();
        }
        return;
    }

    // SAFETY: The final reference permits cache shutdown.
    unsafe { bindings::rust_helper_slab_kasan_cache_shutdown(cache) };
    // SAFETY: The slab backend owns all remaining object and page state.
    let error = unsafe { bindings::rust_helper_slab_cache_backend_shutdown(cache) };
    // SAFETY: Reporting is suppressed inside KUnit by the helper.
    unsafe { bindings::rust_helper_slab_cache_busy_warn(cache, error) };

    // SAFETY: The exclusive final reference permits list removal.
    unsafe { bindings::rust_helper_slab_cache_unlink(cache) };
    // SAFETY: The state is sampled while the slab lock is still held.
    let sysfs_ready = unsafe { bindings::rust_helper_slab_state_is_full() };

    // SAFETY: Both global protections are released before sysfs work.
    unsafe {
        bindings::rust_helper_slab_cache_unlock();
        bindings::rust_helper_slab_cpus_read_unlock();
    }

    if sysfs_ready {
        // SAFETY: The cache was list-linked before sysfs became ready.
        unsafe { bindings::rust_helper_slab_sysfs_unlink(cache) };
    }
    // SAFETY: Debugfs state is independent of the slab mutex.
    unsafe { bindings::rust_helper_slab_debugfs_release(cache) };

    if error != 0 {
        return;
    }

    // SAFETY: The live cache exposes the type-safe cache flag.
    if unsafe { bindings::rust_helper_slab_cache_flags(cache) }
        // SAFETY: The helper returns the configured RCU cache bit.
        & unsafe { bindings::rust_helper_slab_typesafe_by_rcu_flag() }
        != 0
    {
        // SAFETY: Type-safe caches hold slab pages until this RCU grace period.
        unsafe { bindings::rust_helper_slab_rcu_barrier() };
    }

    // SAFETY: Final cache metadata and backend storage are ready to release.
    unsafe { bindings::rust_helper_slab_cache_release(cache, sysfs_ready) };
}

/// Reclaims empty slab pages from one cache.
///
/// # Safety
///
/// `cache` must point to a live slab cache.
#[export]
unsafe extern "C" fn kmem_cache_shrink(cache: *mut Cache) -> c_int {
    if injected_failure(bindings::RUST_SLAB_TEST_FAIL_SHRINK) {
        return -(bindings::EAGAIN as c_int);
    }

    // SAFETY: Slab shutdown owns page selection, isolation, and reclamation.
    unsafe { bindings::rust_helper_slab_cache_shrink_impl(cache) }
}
