// SPDX-License-Identifier: GPL-2.0-only

//! Native slab sheaf state.
//!
//! Rust directly defines sheaf prefill, refill, return, allocation, and barn
//! exchange policy. C retains scalar layouts, object arrays, local and barn
//! locks, bulk slab operations, allocation hooks, KFENCE, statistics, RCU
//! callbacks, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use core::ffi::c_void;
use core::ptr;
use macros::export;

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Cache = bindings::kmem_cache;
type Barn = bindings::node_barn;
type Sheaf = bindings::slab_sheaf;

const MAX_FULL_SHEAVES: c_uint = bindings::RUST_SLAB_SHEAF_MAX_FULL;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    PrefillEntry = bindings::RUST_SLAB_SHEAF_STAGE_PREFILL_ENTRY,
    PrefillOversize = bindings::RUST_SLAB_SHEAF_STAGE_PREFILL_OVERSIZE,
    PrefillSpare = bindings::RUST_SLAB_SHEAF_STAGE_PREFILL_SPARE,
    PrefillBarn = bindings::RUST_SLAB_SHEAF_STAGE_PREFILL_BARN,
    PrefillRefill = bindings::RUST_SLAB_SHEAF_STAGE_PREFILL_REFILL,
    ReturnEntry = bindings::RUST_SLAB_SHEAF_STAGE_RETURN_ENTRY,
    ReturnFast = bindings::RUST_SLAB_SHEAF_STAGE_RETURN_FAST,
    ReturnSlow = bindings::RUST_SLAB_SHEAF_STAGE_RETURN_SLOW,
    RefillEntry = bindings::RUST_SLAB_SHEAF_STAGE_REFILL_ENTRY,
    RefillCapacity = bindings::RUST_SLAB_SHEAF_STAGE_REFILL_CAPACITY,
    RefillOversize = bindings::RUST_SLAB_SHEAF_STAGE_REFILL_OVERSIZE,
    AllocEntry = bindings::RUST_SLAB_SHEAF_STAGE_ALLOC_ENTRY,
    AllocPop = bindings::RUST_SLAB_SHEAF_STAGE_ALLOC_POP,
    BarnEmpty = bindings::RUST_SLAB_SHEAF_STAGE_BARN_EMPTY,
    BarnEither = bindings::RUST_SLAB_SHEAF_STAGE_BARN_EITHER,
    BarnReplaceEmpty = bindings::RUST_SLAB_SHEAF_STAGE_BARN_REPLACE_EMPTY,
    BarnReplaceFull = bindings::RUST_SLAB_SHEAF_STAGE_BARN_REPLACE_FULL,
    Done = bindings::RUST_SLAB_SHEAF_STAGE_DONE,
}

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SLAB_SHEAF_STAGE_COUNT as usize;
#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    if EXPECTED_TASK.load(Ordering::Acquire) != current {
        return false;
    }

    if NEXT_FAILURE
        .compare_exchange(
            stage as u32,
            NO_FAILURE,
            Ordering::AcqRel,
            Ordering::Relaxed,
        )
        .is_ok()
    {
        EXPECTED_TASK.store(0, Ordering::Release);
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn error_ptr(error: c_int) -> *mut Sheaf {
    error.wrapping_neg() as usize as *mut Sheaf
}

/// Reads one cache's sheaf capacity.
///
/// # Safety
///
/// `cache` must remain live for this call.
#[inline]
unsafe fn cache_capacity(cache: *mut Cache) -> c_uint {
    // SAFETY: The caller supplies a live cache.
    unsafe { bindings::rust_helper_slab_sheaf_cache_capacity(cache) }
}

/// Exchanges an empty sheaf for a full sheaf from one barn.
///
/// # Safety
///
/// `barn` must remain live for this call. `empty` must be detached from every
/// list. The caller must obey the original barn locking contract.
#[export]
unsafe extern "C" fn barn_replace_empty_sheaf(
    barn: *mut Barn,
    empty: *mut Sheaf,
    allow_spin: bool,
) -> *mut Sheaf {
    record(Stage::BarnReplaceEmpty);
    if barn.is_null() || empty.is_null() || injected_failure(Stage::BarnReplaceEmpty) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live barn.
    if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_full(barn) } == 0 {
        return ptr::null_mut();
    }

    let mut flags: c_ulong = 0;
    if allow_spin {
        // SAFETY: The caller permits interrupt-safe barn locking here.
        unsafe { bindings::rust_helper_slab_sheaf_barn_lock(barn, &mut flags) };
    } else {
        // SAFETY: The caller permits a non-blocking barn lock attempt here.
        if !unsafe { bindings::rust_helper_slab_sheaf_barn_trylock(barn, &mut flags) } {
            return ptr::null_mut();
        }
    }

    // SAFETY: The caller supplies a live barn.
    let full = if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_full(barn) } != 0 {
        // SAFETY: The barn lock is held and the full list is nonempty.
        let full = unsafe { bindings::rust_helper_slab_sheaf_barn_take_full_locked(barn) };
        // SAFETY: The exchange preserves the number of barn entries.
        unsafe { bindings::rust_helper_slab_sheaf_barn_add_empty_locked(barn, empty) };
        full
    } else {
        ptr::null_mut()
    };

    // SAFETY: This helper releases the barn lock acquired above.
    unsafe { bindings::rust_helper_slab_sheaf_barn_unlock(barn, flags) };
    full
}

/// Exchanges a full sheaf for an empty sheaf from one barn.
///
/// # Safety
///
/// `barn` must remain live for this call. `full` must be detached from every
/// list. The caller must obey the original barn locking contract.
#[export]
unsafe extern "C" fn barn_replace_full_sheaf(
    barn: *mut Barn,
    full: *mut Sheaf,
    allow_spin: bool,
) -> *mut Sheaf {
    record(Stage::BarnReplaceFull);
    if barn.is_null() || full.is_null() {
        return error_ptr(bindings::EINVAL as c_int);
    }
    if injected_failure(Stage::BarnReplaceFull) {
        return error_ptr(bindings::ENOMEM as c_int);
    }

    // SAFETY: The caller supplies a live barn.
    if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_full(barn) } >= MAX_FULL_SHEAVES {
        return error_ptr(bindings::E2BIG as c_int);
    }
    // SAFETY: The caller supplies a live barn.
    if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_empty(barn) } == 0 {
        return error_ptr(bindings::ENOMEM as c_int);
    }

    let mut flags: c_ulong = 0;
    if allow_spin {
        // SAFETY: The caller permits interrupt-safe barn locking here.
        unsafe { bindings::rust_helper_slab_sheaf_barn_lock(barn, &mut flags) };
    } else {
        // SAFETY: The caller permits a non-blocking barn lock attempt here.
        if !unsafe { bindings::rust_helper_slab_sheaf_barn_trylock(barn, &mut flags) } {
            return error_ptr(bindings::EBUSY as c_int);
        }
    }

    // SAFETY: The caller supplies a live barn.
    let empty = if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_empty(barn) } != 0 {
        // SAFETY: The barn lock is held and the empty list is nonempty.
        let empty = unsafe { bindings::rust_helper_slab_sheaf_barn_take_empty_locked(barn) };
        // SAFETY: The exchange preserves the number of barn entries.
        unsafe { bindings::rust_helper_slab_sheaf_barn_add_full_locked(barn, full) };
        empty
    } else {
        error_ptr(bindings::ENOMEM as c_int)
    };

    // SAFETY: This helper releases the barn lock acquired above.
    unsafe { bindings::rust_helper_slab_sheaf_barn_unlock(barn, flags) };
    empty
}

/// Takes one empty sheaf from a barn when available.
///
/// # Safety
///
/// `barn` must remain live for this call.
#[export]
unsafe extern "C" fn barn_get_empty_sheaf(barn: *mut Barn, allow_spin: bool) -> *mut Sheaf {
    record(Stage::BarnEmpty);
    if barn.is_null() || injected_failure(Stage::BarnEmpty) {
        return ptr::null_mut();
    }
    // SAFETY: The caller supplies a live barn.
    if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_empty(barn) } == 0 {
        return ptr::null_mut();
    }

    let mut flags: c_ulong = 0;
    if allow_spin {
        // SAFETY: The caller permits interrupt-safe barn locking here.
        unsafe { bindings::rust_helper_slab_sheaf_barn_lock(barn, &mut flags) };
    } else {
        // SAFETY: The caller permits a non-blocking barn lock attempt here.
        if !unsafe { bindings::rust_helper_slab_sheaf_barn_trylock(barn, &mut flags) } {
            return ptr::null_mut();
        }
    }

    // SAFETY: The caller supplies a live barn.
    let empty = if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_empty(barn) } != 0 {
        // SAFETY: The barn lock is held and the empty list is nonempty.
        unsafe { bindings::rust_helper_slab_sheaf_barn_take_empty_locked(barn) }
    } else {
        ptr::null_mut()
    };

    // SAFETY: This helper releases the barn lock acquired above.
    unsafe { bindings::rust_helper_slab_sheaf_barn_unlock(barn, flags) };
    empty
}

/// Takes a full sheaf before falling back to an empty sheaf.
///
/// # Safety
///
/// `barn` must remain live for this call.
#[export]
unsafe extern "C" fn barn_get_full_or_empty_sheaf(barn: *mut Barn) -> *mut Sheaf {
    record(Stage::BarnEither);
    if barn.is_null() || injected_failure(Stage::BarnEither) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies a live barn.
    let full_count = unsafe { bindings::rust_helper_slab_sheaf_barn_nr_full(barn) };
    // SAFETY: The caller supplies a live barn.
    let empty_count = unsafe { bindings::rust_helper_slab_sheaf_barn_nr_empty(barn) };
    if full_count == 0 && empty_count == 0 {
        return ptr::null_mut();
    }

    let mut flags: c_ulong = 0;
    // SAFETY: The original prefill path permits interrupt-safe barn locking.
    unsafe { bindings::rust_helper_slab_sheaf_barn_lock(barn, &mut flags) };

    // SAFETY: The caller supplies a live barn.
    let sheaf = if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_full(barn) } != 0 {
        // SAFETY: The barn lock is held and the full list is nonempty.
        unsafe { bindings::rust_helper_slab_sheaf_barn_take_full_locked(barn) }
    // SAFETY: The caller supplies a live barn.
    } else if unsafe { bindings::rust_helper_slab_sheaf_barn_nr_empty(barn) } != 0 {
        // SAFETY: The barn lock is held and the empty list is nonempty.
        unsafe { bindings::rust_helper_slab_sheaf_barn_take_empty_locked(barn) }
    } else {
        ptr::null_mut()
    };

    // SAFETY: This helper releases the barn lock acquired above.
    unsafe { bindings::rust_helper_slab_sheaf_barn_unlock(barn, flags) };
    sheaf
}

/// Refills one regular sheaf to the cache's sheaf capacity.
///
/// # Safety
///
/// `cache` and `sheaf` must remain live for this call. `sheaf` must belong to
/// `cache` and must not be concurrently modified.
#[export]
unsafe extern "C" fn refill_sheaf(
    cache: *mut Cache,
    sheaf: *mut Sheaf,
    gfp: bindings::gfp_t,
) -> c_int {
    record(Stage::RefillEntry);
    if cache.is_null() || sheaf.is_null() {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The caller supplies a live cache and its sheaf.
    let capacity = unsafe { cache_capacity(cache) };
    // SAFETY: The caller supplies a live sheaf.
    let size = unsafe { bindings::rust_helper_slab_sheaf_size(sheaf) };
    if size >= capacity {
        return 0;
    }

    let to_fill = capacity - size;
    let filled = if injected_failure(Stage::RefillCapacity) {
        0
    } else {
        // SAFETY: The helper fills the retained object array through the bulk
        // slab allocator.
        unsafe { bindings::rust_helper_slab_sheaf_refill_objects(cache, sheaf, gfp, to_fill) }
    };

    // SAFETY: The helper reports the exact number of appended objects.
    unsafe { bindings::rust_helper_slab_sheaf_set_size(sheaf, size + filled) };
    // SAFETY: The retained statistics helper records the refill count.
    unsafe { bindings::rust_helper_slab_sheaf_stat_refill(cache, filled) };

    if filled < to_fill {
        -(bindings::ENOMEM as c_int)
    } else {
        0
    }
}

/// Refills a sheaf and retries with pfmemalloc objects when permitted.
///
/// # Safety
///
/// `cache` and `sheaf` must satisfy the `refill_sheaf()` contract.
#[export]
unsafe extern "C" fn __prefill_sheaf_pfmemalloc(
    cache: *mut Cache,
    sheaf: *mut Sheaf,
    gfp: bindings::gfp_t,
) -> c_int {
    record(Stage::PrefillRefill);
    if cache.is_null() || sheaf.is_null() {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: These helpers return the original GFP policy bits.
    let nomemalloc = unsafe { bindings::rust_helper_slab_sheaf_gfp_nomemalloc() };
    // SAFETY: These helpers return the original GFP policy bits.
    let nowarn = unsafe { bindings::rust_helper_slab_sheaf_gfp_nowarn() };
    // SAFETY: The helper reads the retained GFP policy.
    let allow_pfmemalloc = unsafe { bindings::rust_helper_slab_sheaf_gfp_pfmemalloc_allowed(gfp) };
    let gfp_nomemalloc = gfp | nomemalloc | if allow_pfmemalloc { nowarn } else { 0 };

    // SAFETY: The caller supplied a live cache and sheaf.
    let ret = unsafe { refill_sheaf(cache, sheaf, gfp_nomemalloc) };
    if ret == 0 || !allow_pfmemalloc {
        return ret;
    }

    // SAFETY: The caller permits the emergency reserve on this retry.
    let ret = unsafe { refill_sheaf(cache, sheaf, gfp) };
    // SAFETY: The caller supplied a live sheaf.
    unsafe { bindings::rust_helper_slab_sheaf_set_pfmemalloc(sheaf, true) };
    ret
}

/// Obtains a sheaf with at least the requested object count.
///
/// # Safety
///
/// `cache` must remain live and the allocation flags must be valid for the
/// current context.
#[export]
unsafe extern "C" fn kmem_cache_prefill_sheaf(
    cache: *mut Cache,
    gfp: bindings::gfp_t,
    requested: c_uint,
) -> *mut Sheaf {
    record(Stage::PrefillEntry);
    if cache.is_null() || requested == 0 {
        return ptr::null_mut();
    }
    if injected_failure(Stage::PrefillEntry) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplied a live cache.
    let default_flags = unsafe { bindings::rust_helper_slab_sheaf_default_alloc_flags() };
    // SAFETY: The caller supplied a live cache.
    let capacity = unsafe { cache_capacity(cache) };
    let mut sheaf;

    if requested > capacity {
        record(Stage::PrefillOversize);
        if injected_failure(Stage::PrefillOversize) {
            return ptr::null_mut();
        }

        // SAFETY: The helper allocates one detached oversize sheaf.
        sheaf = unsafe {
            bindings::rust_helper_slab_sheaf_alloc_oversize(cache, gfp, default_flags, requested)
        };
        if sheaf.is_null() {
            return ptr::null_mut();
        }

        // SAFETY: The result is a newly allocated oversize sheaf.
        unsafe {
            bindings::rust_helper_slab_sheaf_stat(
                cache,
                bindings::RUST_SLAB_SHEAF_STAT_PREFILL_OVERSIZE,
            )
        };
        // SAFETY: The sheaf is private to this call.
        unsafe { bindings::rust_helper_slab_sheaf_set_capacity(sheaf, requested) };

        // SAFETY: The helper bulk-allocates exactly the retained capacity.
        if !unsafe { bindings::rust_helper_slab_sheaf_alloc_bulk(cache, gfp, requested, 0, sheaf) }
        {
            // SAFETY: The failed bulk allocation left the sheaf empty.
            unsafe { bindings::rust_helper_slab_sheaf_free_empty(cache, sheaf) };
            return ptr::null_mut();
        }

        // SAFETY: The bulk allocator filled the complete object array.
        unsafe { bindings::rust_helper_slab_sheaf_set_size(sheaf, requested) };
        record(Stage::Done);
        return sheaf;
    }

    // SAFETY: The caller supplied a live cache.
    unsafe { bindings::rust_helper_slab_sheaf_local_lock(cache) };
    // SAFETY: The local lock pins the per-CPU sheaf state.
    let pcs = unsafe { bindings::rust_helper_slab_sheaf_current_pcs(cache) };
    // SAFETY: The per-CPU state remains live while its lock is held.
    let spare = unsafe { bindings::rust_helper_slab_sheaf_pcs_spare(pcs) };

    if !spare.is_null() {
        sheaf = spare;
        // SAFETY: The local lock is held for this ownership transfer.
        unsafe { bindings::rust_helper_slab_sheaf_set_pcs_spare(pcs, ptr::null_mut()) };
        // SAFETY: The retained statistics helper records the fast path.
        unsafe {
            bindings::rust_helper_slab_sheaf_stat(
                cache,
                bindings::RUST_SLAB_SHEAF_STAT_PREFILL_FAST,
            )
        };
        record(Stage::PrefillSpare);
    } else {
        record(Stage::PrefillBarn);
        // SAFETY: The local lock pins the current NUMA node.
        let barn = unsafe { bindings::rust_helper_slab_sheaf_get_barn(cache) };
        // SAFETY: The retained statistics helper records the slow path.
        unsafe {
            bindings::rust_helper_slab_sheaf_stat(
                cache,
                bindings::RUST_SLAB_SHEAF_STAT_PREFILL_SLOW,
            )
        };
        sheaf = if !barn.is_null() && !injected_failure(Stage::PrefillBarn) {
            // SAFETY: The barn remains live and prefers full sheaves.
            unsafe { barn_get_full_or_empty_sheaf(barn) }
        } else {
            ptr::null_mut()
        };
        // SAFETY: The caller supplied a live cache and nonzero sheaf.
        let stat =
            if !sheaf.is_null() && unsafe { bindings::rust_helper_slab_sheaf_size(sheaf) } != 0 {
                bindings::RUST_SLAB_SHEAF_STAT_BARN_GET
            } else {
                bindings::RUST_SLAB_SHEAF_STAT_BARN_GET_FAIL
            };
        // SAFETY: The retained statistics helper records the barn result.
        unsafe { bindings::rust_helper_slab_sheaf_stat(cache, stat) };
    }

    // SAFETY: The helper releases the local lock acquired above.
    unsafe { bindings::rust_helper_slab_sheaf_local_unlock(cache) };

    if sheaf.is_null() {
        // SAFETY: The helper allocates one regular detached sheaf.
        sheaf = unsafe { bindings::rust_helper_slab_sheaf_alloc_empty(cache, gfp, default_flags) };
    }

    if !sheaf.is_null() {
        // SAFETY: The sheaf is owned by this call and not linked to a barn.
        unsafe { bindings::rust_helper_slab_sheaf_set_capacity(sheaf, capacity) };
        // SAFETY: The sheaf is owned by this call and not linked to a barn.
        unsafe { bindings::rust_helper_slab_sheaf_set_pfmemalloc(sheaf, false) };

        // SAFETY: The caller supplied a live sheaf.
        if unsafe { bindings::rust_helper_slab_sheaf_size(sheaf) } < requested {
            let failed = injected_failure(Stage::PrefillRefill)
                // SAFETY: The caller supplied a live cache and owned sheaf.
                || unsafe { __prefill_sheaf_pfmemalloc(cache, sheaf, gfp) } != 0;
            if failed {
                // SAFETY: The sheaf is owned by this call and partially filled.
                unsafe { bindings::rust_helper_slab_sheaf_flush_unused(cache, sheaf) };
                // SAFETY: The sheaf is empty and can be released.
                unsafe { bindings::rust_helper_slab_sheaf_free_empty(cache, sheaf) };
                sheaf = ptr::null_mut();
            }
        }
    }

    record(Stage::Done);
    sheaf
}

/// Returns a sheaf to the per-CPU spare slot or a node barn.
///
/// # Safety
///
/// `cache` must remain live. `sheaf` must be owned by the caller and detached
/// from every list.
#[export]
unsafe extern "C" fn kmem_cache_return_sheaf(
    cache: *mut Cache,
    gfp: bindings::gfp_t,
    mut sheaf: *mut Sheaf,
) {
    record(Stage::ReturnEntry);
    if cache.is_null() || sheaf.is_null() {
        return;
    }

    // SAFETY: The caller supplied a live cache.
    let capacity = unsafe { cache_capacity(cache) };
    // SAFETY: The caller supplied a live sheaf.
    let sheaf_capacity = unsafe { bindings::rust_helper_slab_sheaf_capacity(sheaf) };
    // SAFETY: The caller supplied a live sheaf.
    let pfmemalloc = unsafe { bindings::rust_helper_slab_sheaf_pfmemalloc(sheaf) };
    if sheaf_capacity != capacity || pfmemalloc {
        // SAFETY: The sheaf is owned and detached.
        unsafe { bindings::rust_helper_slab_sheaf_flush_unused(cache, sheaf) };
        // SAFETY: The sheaf is empty and can be released.
        unsafe { bindings::rust_helper_slab_sheaf_free_empty(cache, sheaf) };
        record(Stage::Done);
        return;
    }

    // SAFETY: The caller supplied a live cache.
    unsafe { bindings::rust_helper_slab_sheaf_local_lock(cache) };
    // SAFETY: The local lock pins the per-CPU sheaf state.
    let pcs = unsafe { bindings::rust_helper_slab_sheaf_current_pcs(cache) };
    // SAFETY: The local lock pins the current NUMA node.
    let barn = unsafe { bindings::rust_helper_slab_sheaf_get_barn(cache) };
    // SAFETY: The per-CPU state remains live while its lock is held.
    if unsafe { bindings::rust_helper_slab_sheaf_pcs_spare(pcs) }.is_null() {
        // SAFETY: The local lock is held for this ownership transfer.
        unsafe { bindings::rust_helper_slab_sheaf_set_pcs_spare(pcs, sheaf) };
        sheaf = ptr::null_mut();
        // SAFETY: The retained statistics helper records the fast path.
        unsafe {
            bindings::rust_helper_slab_sheaf_stat(cache, bindings::RUST_SLAB_SHEAF_STAT_RETURN_FAST)
        };
        record(Stage::ReturnFast);
    }
    // SAFETY: The helper releases the local lock acquired above.
    unsafe { bindings::rust_helper_slab_sheaf_local_unlock(cache) };

    if sheaf.is_null() {
        record(Stage::Done);
        return;
    }

    // SAFETY: The sheaf remains detached and owned by this call.
    unsafe {
        bindings::rust_helper_slab_sheaf_stat(cache, bindings::RUST_SLAB_SHEAF_STAT_RETURN_SLOW)
    };
    record(Stage::ReturnSlow);

    // SAFETY: These helpers return the original GFP policy bits.
    let nomemalloc = unsafe { bindings::rust_helper_slab_sheaf_gfp_nomemalloc() };
    // SAFETY: These helpers return the original GFP policy bits.
    let nowarn = unsafe { bindings::rust_helper_slab_sheaf_gfp_nowarn() };
    let full_count = if barn.is_null() {
        MAX_FULL_SHEAVES
    } else {
        // SAFETY: The barn remains live after the local lock is released.
        unsafe { bindings::rust_helper_slab_sheaf_barn_nr_full(barn) }
    };
    let refill_failed = if barn.is_null() || full_count >= MAX_FULL_SHEAVES {
        false
    } else {
        injected_failure(Stage::ReturnSlow)
                // SAFETY: The sheaf is detached and owned by this call.
                || unsafe { refill_sheaf(cache, sheaf, gfp | nomemalloc | nowarn) } != 0
    };

    if barn.is_null() || full_count >= MAX_FULL_SHEAVES || refill_failed {
        // SAFETY: The sheaf is owned and detached.
        unsafe { bindings::rust_helper_slab_sheaf_flush_unused(cache, sheaf) };
        // SAFETY: The sheaf is empty and can be released.
        unsafe { bindings::rust_helper_slab_sheaf_free_empty(cache, sheaf) };
    } else {
        // SAFETY: The barn remains live and accepts one full sheaf.
        unsafe { bindings::rust_helper_slab_sheaf_barn_put_full(barn, sheaf) };
        // SAFETY: The retained statistics helper records the barn insert.
        unsafe {
            bindings::rust_helper_slab_sheaf_stat(cache, bindings::RUST_SLAB_SHEAF_STAT_BARN_PUT)
        };
    }

    record(Stage::Done);
}

/// Refills or replaces a sheaf to provide at least the requested count.
///
/// # Safety
///
/// `sheafp` must point to a live sheaf pointer, and that sheaf must belong to
/// `cache`. The allocation flags must be valid for the current context.
#[export]
unsafe extern "C" fn kmem_cache_refill_sheaf(
    cache: *mut Cache,
    gfp: bindings::gfp_t,
    sheafp: *mut *mut Sheaf,
    requested: c_uint,
) -> c_int {
    record(Stage::RefillEntry);
    if cache.is_null() || sheafp.is_null() {
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The caller supplied a pointer to a live sheaf pointer.
    let old = unsafe { *sheafp };
    if old.is_null() {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The caller supplied a live sheaf.
    let size = unsafe { bindings::rust_helper_slab_sheaf_size(old) };
    if size >= requested {
        return 0;
    }

    // SAFETY: The caller supplied a live sheaf.
    let capacity = unsafe { bindings::rust_helper_slab_sheaf_capacity(old) };
    // SAFETY: The caller supplied a live cache.
    let cache_capacity = unsafe { cache_capacity(cache) };
    if capacity >= requested {
        record(Stage::RefillCapacity);
        if capacity == cache_capacity {
            // SAFETY: The sheaf belongs to this live cache.
            return unsafe { __prefill_sheaf_pfmemalloc(cache, old, gfp) };
        }

        if injected_failure(Stage::RefillOversize)
            // SAFETY: The helper bulk-fills the existing oversize sheaf.
            || !unsafe {
                bindings::rust_helper_slab_sheaf_alloc_bulk(
                    cache,
                    gfp,
                    capacity - size,
                    size,
                    old,
                )
            }
        {
            return -(bindings::ENOMEM as c_int);
        }
        // SAFETY: The bulk allocator filled the sheaf to capacity.
        unsafe { bindings::rust_helper_slab_sheaf_set_size(old, capacity) };
        return 0;
    }

    record(Stage::RefillOversize);
    // SAFETY: This entry allocates and owns a replacement sheaf.
    let replacement = unsafe { kmem_cache_prefill_sheaf(cache, gfp, requested) };
    if replacement.is_null() {
        return -(bindings::ENOMEM as c_int);
    }

    // SAFETY: The old sheaf remains owned by the caller.
    unsafe { kmem_cache_return_sheaf(cache, gfp, old) };
    // SAFETY: The caller supplied storage for the sheaf pointer.
    unsafe { *sheafp = replacement };
    0
}

/// Allocates one object from a prefilled sheaf.
///
/// # Safety
///
/// `cache` must remain live. `sheaf` must be a prefilled sheaf from `cache`.
/// The caller must use allocation context flags valid for the current context.
#[export]
unsafe extern "C" fn kmem_cache_alloc_from_sheaf_noprof(
    cache: *mut Cache,
    gfp: bindings::gfp_t,
    sheaf: *mut Sheaf,
) -> *mut c_void {
    record(Stage::AllocEntry);
    let mut object = ptr::null_mut();

    if !cache.is_null() && !sheaf.is_null()
        // SAFETY: The caller supplied a live sheaf.
        && unsafe { bindings::rust_helper_slab_sheaf_size(sheaf) } != 0
        && !injected_failure(Stage::AllocEntry)
    {
        // SAFETY: The caller supplied a live cache.
        let object_size = unsafe { bindings::rust_helper_slab_sheaf_cache_object_size(cache) };
        // SAFETY: The helper performs the retained KFENCE allocation check.
        object = unsafe { bindings::rust_helper_slab_sheaf_kfence_alloc(cache, object_size, gfp) };

        if object.is_null() {
            record(Stage::AllocPop);
            if !injected_failure(Stage::AllocPop) {
                // SAFETY: The helper pops one object and updates the size.
                object = unsafe { bindings::rust_helper_slab_sheaf_pop(sheaf) };
            }
        }

        if !object.is_null() {
            // SAFETY: The hook may update the pointer and always gets a live
            // object from this cache.
            unsafe { bindings::rust_helper_slab_sheaf_post_alloc(cache, gfp, &mut object) };
        }
    }

    // Preserve the allocation caller address across the Rust entry.
    let caller = core::intrinsics::return_address() as c_ulong;
    // SAFETY: The helper emits the retained allocation trace with the original
    // caller and allocation result.
    unsafe { bindings::rust_helper_slab_sheaf_trace_alloc(caller, object, cache, gfp) };
    record(Stage::Done);
    object
}

/// Returns the current object count of one live sheaf.
/// A null pointer returns zero.
#[export]
extern "C" fn kmem_cache_sheaf_size(sheaf: *mut Sheaf) -> c_uint {
    if sheaf.is_null() {
        return 0;
    }
    // SAFETY: The caller supplied a live sheaf.
    unsafe { bindings::rust_helper_slab_sheaf_size(sheaf) }
}

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_sheaf_state_test_reset() {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
    EXPECTED_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_sheaf_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_sheaf_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_sheaf_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}
