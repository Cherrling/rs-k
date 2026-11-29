// SPDX-License-Identifier: GPL-2.0-only

//! Native page-pool creation, allocation, recycling, and destruction policy.
//!
//! Rust owns parameter validation, allocation-cache and recycle-ring policy,
//! NUMA waivers, bulk grouping, fragment accounting, reference transitions,
//! direct-recycling control, delayed release, and final destruction order.
//! C retains layouts, locks, ring and XArray storage, DMA mapping, memory
//! providers, delayed work, page and netmem primitives, statistics, traces,
//! netlink, and ordinary export metadata.

use crate::bindings;
use core::{
    ffi::{c_int, c_uint, c_void},
    ptr,
};
use macros::export;

type Netmem = bindings::netmem_ref;
type Napi = bindings::napi_struct;
type Page = bindings::page;
type Params = bindings::page_pool_params;
type Pool = bindings::page_pool;
type XdpMem = bindings::xdp_mem_info;

const ALLOC_CACHE_REFILL: c_uint = bindings::RUST_PAGE_POOL_ALLOC_CACHE_REFILL;
const ALLOC_CACHE_SIZE: c_uint = bindings::RUST_PAGE_POOL_ALLOC_CACHE_SIZE;
const BIAS_MAX: isize = isize::MAX >> 1;
const BULK: usize = bindings::RUST_PAGE_POOL_BULK as usize;
const DMA_BIDIRECTIONAL: bindings::dma_data_direction =
    bindings::dma_data_direction::DMA_BIDIRECTIONAL;
const DMA_FROM_DEVICE: bindings::dma_data_direction = bindings::dma_data_direction::DMA_FROM_DEVICE;
const FLAG_DMA_MAP: c_uint = 1 << 0;
const FLAG_DMA_SYNC_DEV: c_uint = 1 << 1;
const FLAG_SYSTEM_POOL: c_uint = 1 << 2;
const FLAG_ALLOW_UNREADABLE_NETMEM: c_uint = 1 << 3;
const FLAG_ALL: c_uint =
    FLAG_DMA_MAP | FLAG_DMA_SYNC_DEV | FLAG_SYSTEM_POOL | FLAG_ALLOW_UNREADABLE_NETMEM;
const MAX_PAGE_ORDER: c_uint = bindings::RUST_PAGE_POOL_MAX_PAGE_ORDER;
const MAX_RING_SIZE: c_uint = bindings::RUST_PAGE_POOL_MAX_RING_SIZE;
const NUMA_NO_NODE: c_int = bindings::NUMA_NO_NODE;

const ALLOC_STAT_FAST: c_uint = bindings::RUST_PAGE_POOL_ALLOC_STAT_FAST;
const ALLOC_STAT_SLOW: c_uint = bindings::RUST_PAGE_POOL_ALLOC_STAT_SLOW;
const ALLOC_STAT_SLOW_HIGH_ORDER: c_uint = bindings::RUST_PAGE_POOL_ALLOC_STAT_SLOW_HIGH_ORDER;
const ALLOC_STAT_EMPTY: c_uint = bindings::RUST_PAGE_POOL_ALLOC_STAT_EMPTY;
const ALLOC_STAT_REFILL: c_uint = bindings::RUST_PAGE_POOL_ALLOC_STAT_REFILL;
const ALLOC_STAT_WAIVE: c_uint = bindings::RUST_PAGE_POOL_ALLOC_STAT_WAIVE;

const RECYCLE_STAT_CACHED: c_uint = bindings::RUST_PAGE_POOL_RECYCLE_STAT_CACHED;
const RECYCLE_STAT_CACHE_FULL: c_uint = bindings::RUST_PAGE_POOL_RECYCLE_STAT_CACHE_FULL;
const RECYCLE_STAT_RING: c_uint = bindings::RUST_PAGE_POOL_RECYCLE_STAT_RING;
const RECYCLE_STAT_RING_FULL: c_uint = bindings::RUST_PAGE_POOL_RECYCLE_STAT_RING_FULL;
const RECYCLE_STAT_RELEASED_REFCNT: c_uint = bindings::RUST_PAGE_POOL_RECYCLE_STAT_RELEASED_REFCNT;

#[inline]
const fn negative_errno(error: c_uint) -> c_int {
    -(error as c_int)
}

const STAT_NAME: &[u8] = b"page_pool_create_percpu\0";
const EMPTY_RING_NAME: &[u8] = b"page_pool_empty_ring\0";

#[cfg(CONFIG_PAGE_POOL_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn injected_failure(stage: c_uint) -> bool {
    // SAFETY: The helper reads and consumes task-scoped test state.
    unsafe { bindings::rust_helper_page_pool_test_failure(stage) }
}

#[cfg(not(CONFIG_PAGE_POOL_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: c_uint) -> bool {
    false
}

#[cfg(CONFIG_PAGE_POOL_LIFECYCLE_KUNIT_TEST)]
#[inline]
fn note_destroyed() {
    // SAFETY: The helper increments the test-only destruction counter.
    unsafe { bindings::rust_page_pool_test_destroyed() };
}

#[cfg(not(CONFIG_PAGE_POOL_LIFECYCLE_KUNIT_TEST))]
#[inline]
fn note_destroyed() {}

#[inline]
fn alloc_stat(pool: *mut Pool, stat: c_uint) {
    // SAFETY: The caller owns the pool and the stage is a valid statistic.
    unsafe { bindings::rust_helper_page_pool_alloc_stat_inc(pool, stat) };
}

#[inline]
fn recycle_stat(pool: *mut Pool, stat: c_uint) {
    // SAFETY: The caller owns the pool and the stage is a valid statistic.
    unsafe { bindings::rust_helper_page_pool_recycle_stat_inc(pool, stat) };
}

#[inline]
fn recycle_stat_add(pool: *mut Pool, stat: c_uint, value: u64) {
    // SAFETY: The caller owns the pool and the stage is a valid statistic.
    unsafe { bindings::rust_helper_page_pool_recycle_stat_add(pool, stat, value) };
}

#[inline]
fn flags(pool: *const Pool) -> c_uint {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_flags(pool) }
}

#[inline]
fn order(pool: *const Pool) -> c_uint {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_order(pool) }
}

#[inline]
fn dma_map(pool: *const Pool) -> bool {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_dma_map(pool) }
}

#[inline]
fn dma_sync(pool: *const Pool) -> bool {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_dma_sync(pool) }
}

#[inline]
fn alloc_count(pool: *const Pool) -> c_uint {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_alloc_count(pool) }
}

#[inline]
fn frag_page(pool: *const Pool) -> Netmem {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_frag_page(pool) }
}

#[inline]
fn frag_users(pool: *const Pool) -> isize {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_frag_users(pool) }
}

#[inline]
fn frag_offset(pool: *const Pool) -> c_uint {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_frag_offset(pool) }
}

#[inline]
fn set_frag_page(pool: *mut Pool, netmem: Netmem) {
    // SAFETY: The caller owns the fragment state.
    unsafe { bindings::rust_helper_page_pool_set_frag_page(pool, netmem) };
}

#[inline]
fn set_frag_users(pool: *mut Pool, users: isize) {
    // SAFETY: The caller owns the fragment state.
    unsafe { bindings::rust_helper_page_pool_set_frag_users(pool, users) };
}

#[inline]
fn set_frag_offset(pool: *mut Pool, offset: c_uint) {
    // SAFETY: The caller owns the fragment state.
    unsafe { bindings::rust_helper_page_pool_set_frag_offset(pool, offset) };
}

#[inline]
fn page_to_netmem(page: *mut Page) -> Netmem {
    // SAFETY: The caller supplies a live page.
    unsafe { bindings::rust_helper_page_pool_page_to_netmem(page) }
}

#[inline]
fn netmem_to_page(netmem: Netmem) -> *mut Page {
    // SAFETY: The caller supplies a page-backed netmem.
    unsafe { bindings::rust_helper_page_pool_netmem_to_page(netmem) }
}

#[inline]
fn set_pp_info(pool: *mut Pool, netmem: Netmem) {
    // SAFETY: The caller transfers a fresh netmem into the pool.
    unsafe {
        bindings::rust_helper_page_pool_netmem_set_pp(netmem, pool);
        bindings::rust_helper_page_pool_netmem_or_magic(netmem);
        bindings::rust_helper_page_pool_netmem_fragment(netmem, 1);
        bindings::rust_helper_page_pool_call_init_callback(pool, netmem);
    }
}

#[inline]
fn clear_pp_info(netmem: Netmem) {
    // SAFETY: The caller owns the pool association being cleared.
    unsafe { bindings::rust_helper_page_pool_netmem_clear(netmem) };
}

/// Returns the unsigned distance between two release counters.
#[inline]
fn distance(hold: c_uint, release: c_uint) -> i32 {
    hold.wrapping_sub(release) as i32
}

/// Returns whether a netmem can return directly to the pool caches.
///
/// # Safety
///
/// `netmem` must name a live page-pool allocation.
#[inline]
unsafe fn can_be_recycled(netmem: Netmem) -> bool {
    // SAFETY: The caller supplies a live page-pool allocation.
    unsafe {
        bindings::rust_helper_page_pool_netmem_is_net_iov(netmem)
            || (bindings::rust_helper_page_pool_netmem_ref_count(netmem) == 1
                && !bindings::rust_helper_page_pool_netmem_is_pfmemalloc(netmem))
    }
}

/// Returns whether the current CPU can use lockless direct recycling.
///
/// # Safety
///
/// `pool` must remain live for the duration of the call.
#[inline]
unsafe fn napi_local(pool: *const Pool) -> bool {
    // SAFETY: The helper returns the build-time PREEMPT_RT state.
    if unsafe { bindings::rust_helper_page_pool_preempt_rt() } {
        return false;
    }
    // SAFETY: The helper reads the current execution context.
    if !unsafe { bindings::rust_helper_page_pool_in_softirq() } {
        return false;
    }

    // SAFETY: The helper returns the current CPU identifier.
    let cpuid = unsafe { bindings::rust_helper_page_pool_smp_processor_id() };
    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_cpuid(pool) } as c_uint == cpuid {
        return true;
    }

    // SAFETY: The caller supplies a live pool.
    let napi = unsafe { bindings::rust_helper_page_pool_napi(pool) };
    !napi.is_null() && {
        // SAFETY: A non-null owner remains live while the pool is live.
        unsafe { bindings::rust_helper_page_pool_napi_list_owner(napi.cast_const()) == cpuid }
    }
}

/// Returns one netmem to the memory provider or page allocator.
///
/// # Safety
///
/// `netmem` must be a live page-pool allocation whose final pool reference is
/// owned by this call.
unsafe fn return_netmem(pool: *mut Pool, netmem: Netmem) {
    let mut put = true;
    // SAFETY: The caller supplies a live pool and allocation.
    if unsafe { bindings::rust_helper_page_pool_provider_active(pool) } {
        // SAFETY: The memory provider owns release policy for this allocation.
        put = unsafe { bindings::rust_helper_page_pool_provider_release(pool, netmem) };
    } else {
        // SAFETY: The pool owns the DMA mapping associated with this allocation.
        unsafe { bindings::rust_helper_page_pool_dma_release_netmem(pool, netmem) };
    }

    // SAFETY: The caller transfers the final pool reference.
    let count = unsafe { bindings::rust_helper_page_pool_release_inc(pool) };
    // SAFETY: The pool and allocation remain live for this trace.
    unsafe { bindings::rust_helper_page_pool_trace_release(pool, netmem, count) };

    if put {
        clear_pp_info(netmem);
        // SAFETY: The allocation is page-backed and the reference was transferred.
        unsafe { bindings::rust_helper_page_pool_put_page(netmem_to_page(netmem)) };
    }
}

/// Adds a recycled netmem to the allocation cache.
///
/// # Safety
///
/// The caller must guarantee exclusive allocation-side access.
#[inline]
unsafe fn recycle_in_cache(pool: *mut Pool, netmem: Netmem) -> bool {
    // SAFETY: The caller owns allocation-side state.
    if unsafe { bindings::rust_helper_page_pool_alloc_count(pool) } == ALLOC_CACHE_SIZE {
        recycle_stat(pool, RECYCLE_STAT_CACHE_FULL);
        return false;
    }

    // SAFETY: The caller verified that the cache has room.
    unsafe { bindings::rust_helper_page_pool_alloc_push(pool, netmem) };
    recycle_stat(pool, RECYCLE_STAT_CACHED);
    true
}

/// Adds a recycled netmem to the producer ring.
///
/// # Safety
///
/// `netmem` must be a live page-pool allocation approved for recycling.
#[inline]
unsafe fn recycle_in_ring(pool: *mut Pool, netmem: Netmem) -> bool {
    // SAFETY: The helper selects the context-correct producer lock.
    let in_softirq = unsafe { bindings::rust_helper_page_pool_producer_lock(pool) };
    // SAFETY: The producer lock protects the ring.
    let produced = unsafe { bindings::rust_helper_page_pool_ring_produce(pool, netmem) };
    // SAFETY: This releases the producer lock acquired above.
    unsafe { bindings::rust_helper_page_pool_producer_unlock(pool, in_softirq) };

    let recycled = produced == 0;
    if recycled {
        recycle_stat(pool, RECYCLE_STAT_RING);
    }
    recycled
}

/// Applies recycling policy to one unreferenced netmem.
///
/// # Safety
///
/// `netmem` must have no page-pool object references left. The caller must own
/// the final pool reference.
#[inline]
unsafe fn put_page(
    pool: *mut Pool,
    netmem: Netmem,
    dma_sync_size: c_uint,
    allow_direct: bool,
) -> Netmem {
    // SAFETY: The lifecycle guarantees that hardirqs cannot access the cache.
    unsafe { bindings::rust_helper_page_pool_assert_no_hardirq() };

    // SAFETY: The caller supplies a live page-pool allocation.
    if unsafe { can_be_recycled(netmem) } {
        // SAFETY: The allocation will be recycled and needs refreshed device visibility.
        unsafe { bindings::rust_helper_page_pool_dma_sync_for_device(pool, netmem, dma_sync_size) };

        // SAFETY: The caller guarantees allocation-side cache safety when allowed.
        if allow_direct && unsafe { recycle_in_cache(pool, netmem) } {
            return 0;
        }
        return netmem;
    }

    recycle_stat(pool, RECYCLE_STAT_RELEASED_REFCNT);
    // SAFETY: An elevated object reference makes the allocation non-recyclable.
    unsafe { return_netmem(pool, netmem) };
    0
}

/// Recycles a group of netmems into the producer ring.
///
/// # Safety
///
/// Every entry must be a live page-pool allocation approved for ring recycling.
unsafe fn recycle_ring_bulk(pool: *mut Pool, data: *mut Netmem, count: u32) {
    // SAFETY: The helper selects the context-correct producer lock.
    let in_softirq = unsafe { bindings::rust_helper_page_pool_producer_lock(pool) };
    let mut recycled = 0;

    while recycled < count {
        // SAFETY: The producer lock protects the ring and the entry is live.
        let produced = unsafe {
            bindings::rust_helper_page_pool_ring_produce(pool, *data.add(recycled as usize))
        };
        if produced != 0 {
            recycle_stat(pool, RECYCLE_STAT_RING_FULL);
            break;
        }
        recycled += 1;
    }

    // SAFETY: This releases the producer lock acquired above.
    unsafe { bindings::rust_helper_page_pool_producer_unlock(pool, in_softirq) };
    recycle_stat_add(pool, RECYCLE_STAT_RING, u64::from(recycled));

    while recycled < count {
        // SAFETY: The remaining entries still own their final pool references.
        unsafe {
            return_netmem(pool, *data.add(recycled as usize));
        }
        recycled += 1;
    }
}

/// Refills the allocation cache from the recycle ring.
///
/// # Safety
///
/// The caller must hold allocation-side exclusivity and `pool` must be live.
unsafe fn refill_alloc_cache(pool: *mut Pool) -> Netmem {
    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_ring_empty(pool) } {
        alloc_stat(pool, ALLOC_STAT_EMPTY);
        return 0;
    }

    // SAFETY: The helper returns the current memory node when no node is pinned.
    let pref_nid = if unsafe { bindings::rust_helper_page_pool_nid(pool) } == NUMA_NO_NODE {
        // SAFETY: The helper reads the current memory node.
        unsafe { bindings::rust_helper_page_pool_numa_mem_id() }
    } else {
        // SAFETY: The caller supplies a live pool.
        unsafe { bindings::rust_helper_page_pool_nid(pool) }
    };

    let mut netmem;
    loop {
        // SAFETY: Allocation-side exclusivity also grants ring consume access.
        netmem = unsafe { bindings::rust_helper_page_pool_ring_consume(pool) };
        if netmem == 0 {
            break;
        }

        // SAFETY: The consumed entry is a live allocation.
        if unsafe { bindings::rust_helper_page_pool_netmem_is_pref_nid(netmem, pref_nid) } {
            // SAFETY: The consumed entry is admitted to the allocation cache.
            unsafe { bindings::rust_helper_page_pool_alloc_push(pool, netmem) };
        } else {
            // SAFETY: The NUMA-mismatched entry owns the final pool reference.
            unsafe { return_netmem(pool, netmem) };
            alloc_stat(pool, ALLOC_STAT_WAIVE);
            netmem = 0;
            break;
        }

        // SAFETY: The caller supplies a live pool.
        if unsafe { bindings::rust_helper_page_pool_alloc_count(pool) } >= ALLOC_CACHE_REFILL {
            break;
        }
    }

    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_alloc_count(pool) } != 0 {
        // SAFETY: Allocation-side exclusivity grants cache pop access.
        netmem = unsafe { bindings::rust_helper_page_pool_alloc_pop(pool) };
        alloc_stat(pool, ALLOC_STAT_REFILL);
    }
    netmem
}

/// Takes an allocation from the cache or ring.
///
/// # Safety
///
/// The caller must hold allocation-side exclusivity and `pool` must be live.
unsafe fn get_cached(pool: *mut Pool) -> Netmem {
    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_alloc_count(pool) } != 0 {
        // SAFETY: The caller owns allocation-side cache state.
        let netmem = unsafe { bindings::rust_helper_page_pool_alloc_pop(pool) };
        alloc_stat(pool, ALLOC_STAT_FAST);
        return netmem;
    }

    // SAFETY: The caller owns allocation-side ring consumption.
    unsafe { refill_alloc_cache(pool) }
}

/// Allocates one high-order page-pool netmem.
///
/// # Safety
///
/// The caller must provide the allocation context required by `gfp`.
unsafe fn alloc_page_order(pool: *mut Pool, gfp: bindings::gfp_t) -> *mut Page {
    if injected_failure(bindings::RUST_PAGE_POOL_TEST_FAIL_ALLOC_PAGES) {
        return ptr::null_mut();
    }

    // SAFETY: The helper adds the original compound allocation flag.
    let page = unsafe { bindings::rust_helper_page_pool_alloc_pages_node(pool, gfp) };
    if page.is_null() {
        return page;
    }

    let netmem = page_to_netmem(page);
    if dma_map(pool) {
        // SAFETY: The pool enables DMA mapping only for valid DMA directions.
        let mapped = unsafe { bindings::rust_helper_page_pool_dma_map_netmem(pool, netmem, gfp) };
        if !mapped {
            // SAFETY: The failed mapping retains the page-allocator reference.
            unsafe { bindings::rust_helper_page_pool_put_page(page) };
            return ptr::null_mut();
        }
    }

    alloc_stat(pool, ALLOC_STAT_SLOW_HIGH_ORDER);
    set_pp_info(pool, netmem);
    // SAFETY: The allocation side is serialized.
    let hold = unsafe { bindings::rust_helper_page_pool_hold_inc(pool) };
    // SAFETY: The allocation is now fully initialized and tracked.
    unsafe { bindings::rust_helper_page_pool_trace_hold(pool, netmem, hold) };
    page
}

/// Refills the cache with an order-0 bulk allocation.
///
/// # Safety
///
/// The caller must provide the allocation context required by `gfp`.
unsafe fn alloc_netmems_slow(pool: *mut Pool, mut gfp: bindings::gfp_t) -> Netmem {
    // SAFETY: The helper tests the caller's GFP policy.
    if unsafe { bindings::rust_helper_page_pool_gfp_is_atomic(gfp) } {
        // SAFETY: The helper adds the original NAPI OOM diagnostic suppression.
        gfp = unsafe { bindings::rust_helper_page_pool_atomic_nowarn(gfp) };
    }

    if order(pool) != 0 {
        // SAFETY: The caller provides the high-order allocation context.
        return page_to_netmem(unsafe { alloc_page_order(pool, gfp) });
    }

    if alloc_count(pool) != 0 {
        // SAFETY: The caller owns allocation-side cache state.
        return unsafe { bindings::rust_helper_page_pool_alloc_pop(pool) };
    }

    // SAFETY: The caller owns allocation-side cache state.
    unsafe {
        bindings::rust_helper_page_pool_alloc_clear(pool, ALLOC_CACHE_REFILL);
    }

    if injected_failure(bindings::RUST_PAGE_POOL_TEST_FAIL_BULK_ALLOC) {
        return 0;
    }

    // SAFETY: The cache array can hold the complete bulk allocation.
    let array = unsafe { bindings::rust_helper_page_pool_alloc_array(pool) };
    // SAFETY: The caller provides the GFP context and exclusive cache access.
    let nr_pages = unsafe {
        bindings::rust_helper_page_pool_alloc_pages_bulk(pool, gfp, ALLOC_CACHE_REFILL, array)
    };
    if nr_pages <= 0 {
        return 0;
    }

    let mut index = 0;
    while index < nr_pages as c_uint {
        // SAFETY: The bulk allocator populated this cache slot.
        let netmem = unsafe { bindings::rust_helper_page_pool_alloc_get(pool, index) };
        if dma_map(pool) {
            // SAFETY: The slot names a live page allocation.
            let mapped =
                unsafe { bindings::rust_helper_page_pool_dma_map_netmem(pool, netmem, gfp) };
            if !mapped {
                // SAFETY: The failed mapping retains the page-allocator reference.
                unsafe { bindings::rust_helper_page_pool_put_page(netmem_to_page(netmem)) };
                index += 1;
                continue;
            }
        }

        set_pp_info(pool, netmem);
        // SAFETY: The caller owns allocation-side cache state.
        unsafe {
            bindings::rust_helper_page_pool_alloc_push(pool, netmem);
        }
        // SAFETY: The allocation side is serialized.
        let hold = unsafe { bindings::rust_helper_page_pool_hold_inc(pool) };
        // SAFETY: The allocation is now fully initialized and tracked.
        unsafe { bindings::rust_helper_page_pool_trace_hold(pool, netmem, hold) };
        index += 1;
    }

    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_alloc_count(pool) } != 0 {
        // SAFETY: The caller owns allocation-side cache state.
        let netmem = unsafe { bindings::rust_helper_page_pool_alloc_pop(pool) };
        alloc_stat(pool, ALLOC_STAT_SLOW);
        netmem
    } else {
        0
    }
}

/// Initializes the dynamic resources of a page pool.
///
/// # Safety
///
/// `pool` must be a zeroed allocation and `params` must remain valid for the
/// duration of the call.
unsafe fn init_pool(pool: *mut Pool, params: *const Params, cpuid: c_int) -> c_int {
    // SAFETY: The caller supplies a zeroed pool and valid parameters.
    unsafe { bindings::rust_helper_page_pool_copy_params(pool, params) };
    // SAFETY: The caller owns the new pool.
    unsafe {
        bindings::rust_helper_page_pool_set_cpuid(pool, cpuid);
        bindings::rust_helper_page_pool_set_sync_for_cpu(pool, true);
    }

    let pool_flags = flags(pool);
    if pool_flags & !FLAG_ALL != 0 {
        return negative_errno(bindings::EINVAL);
    }

    let mut ring_qsize = 1024;
    // SAFETY: The caller supplies a live pool.
    let pool_size = unsafe { bindings::rust_helper_page_pool_pool_size(pool) };
    if pool_size != 0 {
        ring_qsize = pool_size.min(MAX_RING_SIZE);
    }

    if pool_flags & FLAG_DMA_MAP != 0 {
        // SAFETY: The caller supplies a live pool.
        let direction = unsafe { bindings::rust_helper_page_pool_dma_dir(pool) };
        if direction != DMA_FROM_DEVICE && direction != DMA_BIDIRECTIONAL {
            return negative_errno(bindings::EINVAL);
        }
        // SAFETY: The caller owns initialization of the new pool.
        unsafe { bindings::rust_helper_page_pool_set_dma_map(pool, true) };
    }

    if pool_flags & FLAG_DMA_SYNC_DEV != 0 {
        if pool_flags & FLAG_DMA_MAP == 0 {
            return negative_errno(bindings::EINVAL);
        }
        // SAFETY: The caller supplies a live pool.
        if unsafe { bindings::rust_helper_page_pool_max_len(pool) } == 0 {
            return negative_errno(bindings::EINVAL);
        }
        // SAFETY: The caller owns initialization of the new pool.
        unsafe { bindings::rust_helper_page_pool_set_dma_sync(pool, true) };
    }

    // SAFETY: The caller supplies a live pool.
    let has_init = unsafe { bindings::rust_helper_page_pool_init_callback_set(pool) };
    // SAFETY: The callback flag is derived from the copied parameters.
    unsafe { bindings::rust_helper_page_pool_set_has_init(pool, has_init) };

    let system = pool_flags & FLAG_SYSTEM_POOL != 0;
    if injected_failure(bindings::RUST_PAGE_POOL_TEST_FAIL_STATS) {
        return negative_errno(bindings::ENOMEM);
    }
    // SAFETY: The caller owns initialization of the new pool.
    let err = unsafe { bindings::rust_helper_page_pool_stats_init(pool, system) };
    if err != 0 {
        return err;
    }

    if injected_failure(bindings::RUST_PAGE_POOL_TEST_FAIL_RING) {
        // SAFETY: Statistics ownership was established above.
        unsafe { bindings::rust_helper_page_pool_stats_destroy(pool) };
        return negative_errno(bindings::ENOMEM);
    }
    // SAFETY: The caller owns initialization of the new pool.
    if unsafe { bindings::rust_helper_page_pool_ring_init(pool, ring_qsize) } < 0 {
        // SAFETY: Statistics ownership was established above.
        unsafe { bindings::rust_helper_page_pool_stats_destroy(pool) };
        return negative_errno(bindings::ENOMEM);
    }

    // SAFETY: The caller owns initialization of all remaining pool state.
    unsafe {
        bindings::rust_helper_page_pool_init_counts(pool);
        bindings::rust_helper_page_pool_xa_init(pool);
    }

    if pool_flags & FLAG_ALLOW_UNREADABLE_NETMEM != 0 {
        // SAFETY: The original parameter contract requires a locked netdev and valid queue.
        unsafe { bindings::rust_helper_page_pool_bind_provider(pool) };
    }

    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_has_provider(pool) } {
        if !dma_map(pool) || !dma_sync(pool) {
            // SAFETY: All initialized resources are owned by the new pool.
            unsafe {
                bindings::rust_helper_page_pool_ring_cleanup(pool);
                bindings::rust_helper_page_pool_xa_destroy(pool);
                bindings::rust_helper_page_pool_stats_destroy(pool);
            }
            return negative_errno(bindings::EOPNOTSUPP);
        }

        // SAFETY: The pool has a live memory-provider operation table.
        if !unsafe { bindings::rust_helper_page_pool_provider_rodata(pool) } {
            // SAFETY: All initialized resources are owned by the new pool.
            unsafe {
                bindings::rust_helper_page_pool_ring_cleanup(pool);
                bindings::rust_helper_page_pool_xa_destroy(pool);
                bindings::rust_helper_page_pool_stats_destroy(pool);
            }
            return negative_errno(bindings::EFAULT);
        }

        let err = if injected_failure(bindings::RUST_PAGE_POOL_TEST_FAIL_PROVIDER_INIT) {
            negative_errno(bindings::ENOMEM)
        } else {
            // SAFETY: The provider initialized its operation table.
            unsafe { bindings::rust_helper_page_pool_provider_init(pool) }
        };
        if err != 0 {
            // SAFETY: The helper preserves the provider init diagnostic.
            unsafe { bindings::rust_helper_page_pool_provider_warn_init(err) };
            // SAFETY: All initialized resources are owned by the new pool.
            unsafe {
                bindings::rust_helper_page_pool_ring_cleanup(pool);
                bindings::rust_helper_page_pool_xa_destroy(pool);
                bindings::rust_helper_page_pool_stats_destroy(pool);
            }
            return err;
        }

        // SAFETY: The provider is fully initialized and now globally visible.
        unsafe { bindings::rust_helper_page_pool_provider_activate() };
    } else if order(pool) > MAX_PAGE_ORDER {
        // SAFETY: All initialized resources are owned by the new pool.
        unsafe {
            bindings::rust_helper_page_pool_ring_cleanup(pool);
            bindings::rust_helper_page_pool_xa_destroy(pool);
            bindings::rust_helper_page_pool_stats_destroy(pool);
        }
        return negative_errno(bindings::EINVAL);
    }

    0
}

/// Releases every resource owned by an initialized page pool.
///
/// # Safety
///
/// The pool must not be reachable and must own all initialized resources.
unsafe fn uninit_pool(pool: *mut Pool) {
    // SAFETY: The caller transferred exclusive teardown ownership.
    unsafe {
        bindings::rust_helper_page_pool_ring_cleanup(pool);
        bindings::rust_helper_page_pool_xa_destroy(pool);
        bindings::rust_helper_page_pool_stats_destroy(pool);
    }

    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_has_provider(pool) } {
        // SAFETY: The memory provider completed successful initialization.
        unsafe {
            bindings::rust_helper_page_pool_provider_destroy(pool);
            bindings::rust_helper_page_pool_provider_deactivate();
        }
    }
}

/// Creates a page pool for one CPU.
///
/// # Safety
///
/// `params` must point to valid page-pool parameters.
#[export]
unsafe extern "C" fn page_pool_create_percpu(params: *const Params, cpuid: c_int) -> *mut Pool {
    // SAFETY: The caller supplies valid parameters.
    let pool = unsafe { bindings::rust_helper_page_pool_alloc(params) };
    if pool.is_null() {
        // SAFETY: The helper constructs the kernel error pointer.
        return unsafe {
            bindings::rust_helper_page_pool_err_ptr(negative_errno(bindings::ENOMEM))
        };
    }

    // SAFETY: The allocation is zeroed and parameters are valid.
    let err = unsafe { init_pool(pool, params, cpuid) };
    if err != 0 {
        // SAFETY: The helper preserves the original creation diagnostic.
        unsafe { bindings::rust_helper_page_pool_warn_create(STAT_NAME.as_ptr(), cpuid, err) };
        // SAFETY: Initialization either rolled back all resources or did not acquire any.
        unsafe { bindings::rust_helper_page_pool_free(pool) };
        // SAFETY: The helper constructs the kernel error pointer.
        return unsafe { bindings::rust_helper_page_pool_err_ptr(err) };
    }

    if injected_failure(bindings::RUST_PAGE_POOL_TEST_FAIL_LIST) {
        // SAFETY: Initialization completed and owns all resources.
        unsafe { uninit_pool(pool) };
        // SAFETY: The pool is detached and has no external users.
        unsafe { bindings::rust_helper_page_pool_free(pool) };
        // SAFETY: The helper constructs the kernel error pointer.
        return unsafe {
            bindings::rust_helper_page_pool_err_ptr(negative_errno(bindings::ENOMEM))
        };
    }

    // SAFETY: Initialization completed and the pool is ready for publication.
    let list_err = unsafe { bindings::rust_helper_page_pool_list(pool) };
    if list_err != 0 {
        // SAFETY: Listing failed before publication became visible.
        unsafe { uninit_pool(pool) };
        // SAFETY: The pool is detached and has no external users.
        unsafe { bindings::rust_helper_page_pool_free(pool) };
        // SAFETY: The helper constructs the kernel error pointer.
        return unsafe { bindings::rust_helper_page_pool_err_ptr(list_err) };
    }

    pool
}

/// Creates a page pool without a pinned CPU.
///
/// # Safety
///
/// `params` must point to valid page-pool parameters.
#[export]
unsafe extern "C" fn page_pool_create(params: *const Params) -> *mut Pool {
    // SAFETY: Forward the parameter contract.
    unsafe { page_pool_create_percpu(params, -1) }
}

/// Allocates a page-pool netmem.
///
/// # Safety
///
/// `pool` must be live and the caller must provide allocation-side exclusivity.
#[export]
unsafe extern "C" fn page_pool_alloc_netmems(pool: *mut Pool, gfp: bindings::gfp_t) -> Netmem {
    // SAFETY: The caller owns allocation-side cache state.
    let netmem = unsafe { get_cached(pool) };
    if netmem != 0 {
        return netmem;
    }

    // SAFETY: The caller supplies the allocation context for both slow paths.
    unsafe {
        if bindings::rust_helper_page_pool_provider_active(pool) {
            bindings::rust_helper_page_pool_provider_alloc(pool, gfp)
        } else {
            alloc_netmems_slow(pool, gfp)
        }
    }
}

/// Allocates a page-backed page-pool allocation.
///
/// # Safety
///
/// `pool` must be live and the caller must provide allocation-side exclusivity.
#[export]
unsafe extern "C" fn page_pool_alloc_pages(pool: *mut Pool, gfp: bindings::gfp_t) -> *mut Page {
    // SAFETY: Forward the netmem allocation contract.
    netmem_to_page(unsafe { page_pool_alloc_netmems(pool, gfp) })
}

/// Releases one unreferenced page-pool netmem.
///
/// # Safety
///
/// The caller must own the final page-pool object reference on `netmem`.
#[export]
unsafe extern "C" fn page_pool_put_unrefed_netmem(
    pool: *mut Pool,
    netmem: Netmem,
    dma_sync_size: c_uint,
    mut allow_direct: bool,
) {
    if !allow_direct {
        // SAFETY: The caller provides a live pool and valid recycle context.
        allow_direct = unsafe { napi_local(pool) };
    }

    // SAFETY: The caller transferred the final object reference.
    let netmem = unsafe { put_page(pool, netmem, dma_sync_size, allow_direct) };
    if netmem != 0 {
        // SAFETY: A nonzero result is approved for ring recycling.
        if !unsafe { recycle_in_ring(pool, netmem) } {
            recycle_stat(pool, RECYCLE_STAT_RING_FULL);
            // SAFETY: A full ring returns the final pool reference here.
            unsafe { return_netmem(pool, netmem) };
        }
    }
}

/// Releases one unreferenced page-backed allocation.
///
/// # Safety
///
/// The caller must own the final page-pool object reference on `page`.
#[export]
unsafe extern "C" fn page_pool_put_unrefed_page(
    pool: *mut Pool,
    page: *mut Page,
    dma_sync_size: c_uint,
    allow_direct: bool,
) {
    // SAFETY: Forward the netmem recycle contract.
    unsafe {
        page_pool_put_unrefed_netmem(pool, page_to_netmem(page), dma_sync_size, allow_direct)
    };
}

/// Releases multiple unreferenced netmems.
///
/// # Safety
///
/// Every entry must be a live allocation whose final page-pool reference the
/// caller transfers. The data array must remain writable for this call.
#[export]
unsafe extern "C" fn page_pool_put_netmem_bulk(data: *mut Netmem, count: u32) {
    let mut bulk_len = 0;
    let mut index = 0;
    while index < count {
        // SAFETY: The caller supplies `count` live entries.
        let netmem = unsafe {
            bindings::rust_helper_page_pool_netmem_compound_head(*data.add(index as usize))
        };
        // SAFETY: The head owns the final object reference being released.
        if unsafe { bindings::rust_helper_page_pool_netmem_unref(netmem, 1) == 0 } {
            // SAFETY: Compact the admitted entries into the caller's array.
            unsafe { data.add(bulk_len).write(netmem) };
            bulk_len += 1;
        }
        index += 1;
    }

    let mut live_count = bulk_len;
    while live_count != 0 {
        let mut bulk = [0 as Netmem; BULK];
        let mut pool: *mut Pool = ptr::null_mut();
        let mut allow_direct = false;
        let mut foreign = 0;
        let mut index = 0;
        let mut approved = 0;

        while index < live_count {
            // SAFETY: The compacted array contains `live_count` live entries.
            let netmem = unsafe { *data.add(index) };
            // SAFETY: Every live entry retains its pool association.
            let netmem_pool = unsafe { bindings::rust_helper_page_pool_netmem_pp(netmem) };
            if pool.is_null() {
                pool = netmem_pool;
                // SAFETY: The pool is live because its allocation is live.
                allow_direct = unsafe { napi_local(pool) };
            } else if netmem_pool != pool {
                // SAFETY: Preserve a different pool's allocation for another round.
                unsafe { data.add(foreign).write(netmem) };
                foreign += 1;
                index += 1;
                continue;
            }

            // SAFETY: The caller transfers each netmem's final object reference.
            let recycled = unsafe { put_page(pool, netmem, c_uint::MAX, allow_direct) };
            if recycled != 0 {
                bulk[approved] = recycled;
                approved += 1;
            }
            index += 1;
        }

        if approved != 0 {
            // SAFETY: The local bulk array contains approved ring candidates.
            unsafe { recycle_ring_bulk(pool, bulk.as_mut_ptr(), approved as u32) };
        }
        live_count = foreign;
    }
}

/// Drains or recycles the current fragment page.
///
/// # Safety
///
/// The caller owns allocation-side fragment state.
unsafe fn drain_frag(pool: *mut Pool, netmem: Netmem) -> Netmem {
    let drain_count = BIAS_MAX - frag_users(pool);
    // SAFETY: The caller owns all remaining fragment bias.
    if unsafe { bindings::rust_helper_page_pool_netmem_unref(netmem, drain_count) } != 0 {
        return 0;
    }

    // SAFETY: The drained allocation is still live.
    if unsafe { can_be_recycled(netmem) } {
        // SAFETY: Recycled data must be visible to the device.
        unsafe { bindings::rust_helper_page_pool_dma_sync_for_device(pool, netmem, c_uint::MAX) };
        return netmem;
    }

    // SAFETY: The allocation owns the final page-pool reference.
    unsafe { return_netmem(pool, netmem) };
    0
}

/// Releases all remaining references on the current fragment page.
///
/// # Safety
///
/// The caller must own fragment teardown and stop allocation-side users.
unsafe fn free_frag(pool: *mut Pool) {
    let drain_count = BIAS_MAX - frag_users(pool);
    let netmem = frag_page(pool);
    set_frag_page(pool, 0);

    if netmem == 0 {
        return;
    }
    // SAFETY: The caller owns all remaining fragment bias.
    if unsafe { bindings::rust_helper_page_pool_netmem_unref(netmem, drain_count) } != 0 {
        return;
    }
    // SAFETY: The allocation owns the final page-pool reference.
    unsafe { return_netmem(pool, netmem) };
}

/// Allocates a page-pool fragment.
///
/// # Safety
///
/// The caller must provide allocation-side exclusivity. `offset` must be
/// writable.
#[export]
unsafe extern "C" fn page_pool_alloc_frag_netmem(
    pool: *mut Pool,
    offset: *mut c_uint,
    size: c_uint,
    gfp: bindings::gfp_t,
) -> Netmem {
    let max_size = (bindings::PAGE_SIZE as c_uint).wrapping_shl(order(pool));
    // SAFETY: The helper preserves the original size diagnostic.
    unsafe { bindings::rust_helper_page_pool_warn_frag_size(size, max_size) };
    if size > max_size {
        return 0;
    }
    // SAFETY: The alignment helper uses the architecture and skb alignment.
    let size = unsafe { bindings::rust_helper_page_pool_frag_align(size) };
    let mut netmem = frag_page(pool);
    // SAFETY: The allocation API requires a writable output pointer.
    unsafe { *offset = frag_offset(pool) };

    let mut reset = netmem == 0;
    // SAFETY: The output offset was initialized above.
    if netmem != 0 && unsafe { *offset }.wrapping_add(size) > max_size {
        // SAFETY: The caller owns fragment state and the current allocation.
        netmem = unsafe { drain_frag(pool, netmem) };
        if netmem != 0 {
            recycle_stat(pool, RECYCLE_STAT_CACHED);
            alloc_stat(pool, ALLOC_STAT_FAST);
            reset = true;
        }
    }

    if netmem == 0 {
        // SAFETY: Forward the allocation contract.
        netmem = unsafe { page_pool_alloc_netmems(pool, gfp) };
        if netmem == 0 {
            set_frag_page(pool, 0);
            return 0;
        }
        set_frag_page(pool, netmem);
        reset = true;
    }

    if reset {
        set_frag_users(pool, 1);
        // SAFETY: The fragment starts at offset zero.
        unsafe { *offset = 0 };
        set_frag_offset(pool, size);
        // SAFETY: The netmem begins as one fragment.
        unsafe { bindings::rust_helper_page_pool_netmem_fragment(netmem, BIAS_MAX) };
        return netmem;
    }

    let users = frag_users(pool);
    set_frag_users(pool, users.wrapping_add(1));
    // SAFETY: The output offset was read at function entry.
    set_frag_offset(pool, unsafe { *offset }.wrapping_add(size));
    netmem
}

/// Allocates a page-backed page-pool fragment.
///
/// # Safety
///
/// The caller must provide allocation-side exclusivity. `offset` must be
/// writable.
#[export]
unsafe extern "C" fn page_pool_alloc_frag(
    pool: *mut Pool,
    offset: *mut c_uint,
    size: c_uint,
    gfp: bindings::gfp_t,
) -> *mut Page {
    // SAFETY: Forward the fragment allocation contract.
    netmem_to_page(unsafe { page_pool_alloc_frag_netmem(pool, offset, size, gfp) })
}

/// Returns the current in-flight page count.
///
/// # Safety
///
/// `pool` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn page_pool_inflight(pool: *const Pool, strict: bool) -> i32 {
    // SAFETY: The caller supplies a live pool.
    let release = unsafe { bindings::rust_helper_page_pool_release_read(pool) };
    // SAFETY: The caller supplies a live pool.
    let hold = unsafe { bindings::rust_helper_page_pool_hold_read(pool) };
    let inflight = distance(hold, release);

    if strict {
        // SAFETY: The pool remains live for this trace.
        unsafe {
            bindings::rust_helper_page_pool_trace_release_stats(pool, inflight, hold, release)
        };
        if inflight < 0 {
            // SAFETY: The helper preserves the strict negative counter warning.
            unsafe { bindings::rust_helper_page_pool_warn_inflight(inflight) };
        }
        inflight
    } else {
        inflight.max(0)
    }
}

/// Associates a fresh allocation with its page pool.
///
/// # Safety
///
/// `netmem` must be freshly allocated and not yet visible outside the pool.
#[export]
unsafe extern "C" fn page_pool_set_pp_info(pool: *mut Pool, netmem: Netmem) {
    set_pp_info(pool, netmem);
}

/// Clears a page-pool allocation signature and owner.
///
/// # Safety
///
/// `netmem` must be detached from all pool users.
#[export]
unsafe extern "C" fn page_pool_clear_pp_info(netmem: Netmem) {
    clear_pp_info(netmem);
}

/// Drains the allocation cache before the first teardown pass.
///
/// # Safety
///
/// The caller must own exclusive teardown.
unsafe fn empty_alloc_cache_once(pool: *mut Pool) {
    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_destroy_count(pool) } != 0 {
        return;
    }

    while alloc_count(pool) != 0 {
        // SAFETY: The caller stopped allocation-side users.
        let netmem = unsafe { bindings::rust_helper_page_pool_alloc_pop(pool) };
        // SAFETY: The cache owns the final pool reference.
        unsafe { return_netmem(pool, netmem) };
    }
}

/// Scrub DMA mappings and recycled entries before checking in-flight users.
///
/// # Safety
///
/// The caller must own release-side teardown.
unsafe fn scrub(pool: *mut Pool) {
    // SAFETY: The caller owns release-side teardown.
    unsafe { empty_alloc_cache_once(pool) };

    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_destroy_count(pool) } == 0 && dma_map(pool) {
        if dma_sync(pool) {
            // SAFETY: Teardown disables future device synchronization.
            unsafe { bindings::rust_helper_page_pool_set_dma_sync(pool, false) };

            // SAFETY: Device synchronization and outstanding mappings require a fence.
            if unsafe {
                bindings::rust_helper_page_pool_dma_dev_need_sync(pool)
                    && !bindings::rust_helper_page_pool_xa_empty(pool)
            } {
                // SAFETY: Wait for concurrent RCU-protected synchronization users.
                unsafe { bindings::rust_helper_page_pool_synchronize_net() };
            }
        }

        // SAFETY: No page references remain for DMA-only unmapping.
        unsafe { bindings::rust_helper_page_pool_unmap_all_dma(pool) };
    }

    // SAFETY: The caller supplies a live pool.
    let count = unsafe { bindings::rust_helper_page_pool_destroy_count(pool) };
    // SAFETY: The caller owns the monotonic destroy counter.
    unsafe { bindings::rust_helper_page_pool_set_destroy_count(pool, count.wrapping_add(1)) };

    loop {
        // SAFETY: The caller owns BH-safe recycle-ring consumption.
        let netmem = unsafe { bindings::rust_helper_page_pool_ring_consume_bh(pool) };
        if netmem == 0 {
            break;
        }
        // SAFETY: The ring entry remains live until it is returned.
        let refcount = unsafe { bindings::rust_helper_page_pool_netmem_ref_count(netmem) };
        if refcount != 1 {
            // SAFETY: Preserve the original critical invariant diagnostic.
            unsafe {
                bindings::rust_helper_page_pool_warn_refcount(EMPTY_RING_NAME.as_ptr(), refcount)
            };
        }
        // SAFETY: The ring owns the final pool reference.
        unsafe { return_netmem(pool, netmem) };
    }
}

/// Reclaims a pool when all in-flight users have returned.
///
/// # Safety
///
/// The caller owns release-side teardown and stops new users.
unsafe fn release(pool: *mut Pool) -> c_int {
    // SAFETY: The caller owns release-side teardown.
    unsafe { scrub(pool) };
    // SAFETY: The strict check validates the hold/release invariants.
    let inflight = unsafe { page_pool_inflight(pool, true) };

    // SAFETY: The producer lock excludes in-flight ring producers.
    let in_softirq = unsafe { bindings::rust_helper_page_pool_producer_lock(pool) };
    // SAFETY: This releases the lock acquired above.
    unsafe { bindings::rust_helper_page_pool_producer_unlock(pool, in_softirq) };

    if inflight == 0 {
        // SAFETY: All users have returned and teardown is exclusive.
        unsafe {
            bindings::rust_helper_page_pool_disconnect(pool);
            bindings::rust_helper_page_pool_unlist(pool);
            uninit_pool(pool);
            note_destroyed();
            bindings::rust_helper_page_pool_free(pool);
        }
    }
    inflight
}

/// Retries delayed page-pool release.
///
/// # Safety
///
/// `work` must be the delayed release work embedded in a live page pool.
#[export]
unsafe extern "C" fn rust_page_pool_release_retry(work: *mut bindings::work_struct) {
    // SAFETY: The delayed work is embedded in its page pool.
    let pool = unsafe { bindings::rust_helper_page_pool_from_release_work(work) };
    // SAFETY: The delayed work owns the release-side teardown lock.
    let inflight = unsafe { release(pool) };
    if inflight <= 0 {
        return;
    }

    // SAFETY: The pool remains live while in-flight users keep it scheduled.
    let netdev = unsafe { bindings::rust_helper_page_pool_netdev(pool) };
    // SAFETY: Compare against the kernel pointee poison value.
    let poison = unsafe { bindings::rust_helper_page_pool_netdev_poison() };
    // SAFETY: The pool remains live while release is delayed.
    if unsafe { bindings::rust_helper_page_pool_defer_warn_due(pool) }
        && (netdev.is_null() || netdev == poison)
    {
        // SAFETY: The delayed release owns the warning timestamp.
        let seconds = unsafe { bindings::rust_helper_page_pool_defer_seconds(pool) };
        // SAFETY: The pool remains live while release is delayed.
        unsafe { bindings::rust_helper_page_pool_warn_stalled(pool, inflight, seconds) };
        // SAFETY: This records the next periodic warning.
        unsafe { bindings::rust_helper_page_pool_defer_warn_again(pool) };
    }

    // SAFETY: In-flight users keep the pool alive for another retry.
    unsafe { bindings::rust_helper_page_pool_schedule_release_work(pool) };
}

/// Adds an XDP-memory user to a page pool.
///
/// # Safety
///
/// `pool` and `mem` must satisfy the XDP memory-provider contract.
#[export]
unsafe extern "C" fn page_pool_use_xdp_mem(
    pool: *mut Pool,
    disconnect: Option<unsafe extern "C" fn(*mut c_void)>,
    mem: *const XdpMem,
) {
    // SAFETY: The caller extends the pool's user lifetime.
    unsafe { bindings::rust_helper_page_pool_set_xdp_mem(pool, disconnect, mem) };
}

/// Enables direct recycling for a NAPI owner.
///
/// # Safety
///
/// `pool` must be live and the caller must serialize ownership handoff.
#[export]
unsafe extern "C" fn page_pool_enable_direct_recycling(pool: *mut Pool, napi: *mut Napi) {
    // SAFETY: The caller supplies a live pool.
    if unsafe { bindings::rust_helper_page_pool_napi_equal(pool, napi) } {
        return;
    }
    // SAFETY: The caller supplies a live pool.
    if napi.is_null() || unsafe { bindings::rust_helper_page_pool_napi_set(pool) } {
        // SAFETY: Preserve the original invalid handoff diagnostic.
        unsafe { bindings::rust_helper_page_pool_warn_napi_assignment() };
    }
    // SAFETY: The caller serializes the NAPI field update.
    unsafe { bindings::rust_helper_page_pool_set_napi(pool, napi) };
}

/// Disables direct recycling.
///
/// # Safety
///
/// `pool` must be live and no new NAPI handoff may race this call.
#[export]
unsafe extern "C" fn page_pool_disable_direct_recycling(pool: *mut Pool) {
    // SAFETY: A negative CPU identifier disables the fast ownership check.
    unsafe { bindings::rust_helper_page_pool_set_cpuid(pool, -1) };
    // SAFETY: The caller supplies a live pool.
    if !unsafe { bindings::rust_helper_page_pool_napi_set(pool) } {
        return;
    }
    // SAFETY: The caller guarantees no concurrent NAPI teardown.
    unsafe { bindings::rust_helper_page_pool_assert_napi_no_race(pool) };
    // SAFETY: Clearing the NAPI field is serialized by the page-pool lock.
    unsafe { bindings::rust_helper_page_pool_set_napi(pool, ptr::null_mut()) };
}

/// Destroys a page pool or schedules delayed release for in-flight users.
///
/// # Safety
///
/// The caller must relinquish its page-pool user reference.
#[export]
unsafe extern "C" fn page_pool_destroy(pool: *mut Pool) {
    if pool.is_null() {
        return;
    }
    // SAFETY: The caller relinquishes its user reference.
    if !unsafe { bindings::rust_helper_page_pool_user_put(pool) } {
        return;
    }

    // SAFETY: The final user reference disables direct recycling.
    unsafe { page_pool_disable_direct_recycling(pool) };
    // SAFETY: Allocation-side users have stopped.
    unsafe { free_frag(pool) };
    // SAFETY: The caller owns release-side teardown.
    if unsafe { release(pool) } == 0 {
        return;
    }

    // SAFETY: The page pool remains live while in-flight users exist.
    unsafe { bindings::rust_helper_page_pool_detached(pool) };
    // SAFETY: The caller owns the initial delay timestamps.
    unsafe { bindings::rust_helper_page_pool_set_defer_times(pool) };
    // SAFETY: The Rust retry callback owns release policy.
    unsafe {
        bindings::rust_helper_page_pool_init_release_work(pool, Some(rust_page_pool_release_retry))
    };
    // SAFETY: The pool is now detached and release can be retried.
    unsafe { bindings::rust_helper_page_pool_schedule_release_work(pool) };
}

/// Updates a pool's NUMA allocation node and flushes stale cached allocations.
///
/// # Safety
///
/// The caller must provide allocation-side exclusivity, such as NAPI context.
#[export]
unsafe extern "C" fn page_pool_update_nid(pool: *mut Pool, new_nid: c_int) {
    // SAFETY: The caller supplies a live pool.
    unsafe { bindings::rust_helper_page_pool_trace_update_nid(pool, new_nid) };
    // SAFETY: The caller owns allocation-side state.
    unsafe { bindings::rust_helper_page_pool_set_nid(pool, new_nid) };

    while alloc_count(pool) != 0 {
        // SAFETY: The caller owns allocation-side cache state.
        let netmem = unsafe { bindings::rust_helper_page_pool_alloc_pop(pool) };
        // SAFETY: The cache owns the final pool reference.
        unsafe { return_netmem(pool, netmem) };
    }
}
