// SPDX-License-Identifier: GPL-2.0-only

//! Native slab cache shrink state.
//!
//! Rust directly defines SLUB shrink scanning, partial-slab promotion and
//! discard, shutdown cleanup, final metadata release order, and the empty
//! cache query. C retains slab and node layouts, intrusive-list operations,
//! node locks, per-CPU flushes, barn and partial-slab release primitives,
//! diagnostics, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Cache = bindings::kmem_cache;
type Node = bindings::kmem_cache_node;
type Slab = bindings::slab;
type ListHead = bindings::list_head;

const PROMOTE_MAX: usize = bindings::RUST_SLAB_SHRINK_PROMOTE_MAX as usize;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Entry = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_ENTRY,
    Flush = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_FLUSH,
    Barn = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_BARN,
    NodeLock = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_NODE_LOCK,
    Promote = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_PROMOTE,
    Discard = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_DISCARD,
    Result = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_RESULT,
    ShutdownEntry = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_ENTRY,
    ShutdownFlush = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_FLUSH,
    ShutdownBarrier = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BARRIER,
    ShutdownBarn = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BARN,
    ShutdownPartial = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_PARTIAL,
    ShutdownBusy = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BUSY,
    ReleaseEntry = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_ENTRY,
    ReleaseRandom = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_RANDOM,
    ReleasePcs = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_PCS,
    ReleaseStats = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_STATS,
    ReleaseNodes = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_NODES,
    EmptyEntry = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_EMPTY_ENTRY,
    EmptyNode = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_EMPTY_NODE,
    Done = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_DONE,
}

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SLAB_CACHE_SHRINK_STAGE_COUNT as usize;
#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
static EXPECTED_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
    {
        // SAFETY: This helper only reads the current task pointer in test builds.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

#[inline]
fn init_list(head: *mut ListHead) {
    // SAFETY: The caller supplies writable storage for one list head.
    unsafe { bindings::rust_helper_slab_shrink_list_init(head) };
}

#[inline]
fn init_list_heads(heads: &mut [MaybeUninit<ListHead>]) {
    for head in heads {
        init_list(head.as_mut_ptr());
    }
}

#[inline]
fn pop_list(head: *mut ListHead) -> *mut Slab {
    // SAFETY: The caller supplies an initialized local list.
    unsafe { bindings::rust_helper_slab_shrink_pop(head) }
}

/// Releases empty slabs from one node after the node lock is dropped.
///
/// # Safety
///
/// `cache` and `node` must remain live. The caller must not hold the node lock.
unsafe fn free_partial(cache: *mut Cache, node: *mut Node) {
    // SAFETY: Shutdown and shrink paths require enabled interrupts.
    if unsafe { bindings::rust_helper_slab_shrink_irqs_disabled() } {
        // SAFETY: This preserves the original shutdown IRQ invariant.
        unsafe { bindings::BUG() };
    }

    let mut discard = MaybeUninit::<ListHead>::uninit();
    let discard_head = discard.as_mut_ptr();
    init_list(discard_head);

    let mut flags: c_ulong = 0;
    record(Stage::NodeLock);
    // SAFETY: The caller supplies one live node.
    unsafe { bindings::rust_helper_slab_shrink_node_lock(node, &mut flags) };

    // SAFETY: The node remains live while its list lock is held.
    let mut slab = unsafe { bindings::rust_helper_slab_shrink_partial_first(node) };
    while !slab.is_null() {
        // SAFETY: Capture the successor before moving the current slab.
        let next = unsafe { bindings::rust_helper_slab_shrink_partial_next(node, slab) };
        // SAFETY: The slab is linked on the locked partial list.
        let inuse = unsafe { bindings::rust_helper_slab_shrink_inuse(slab) };
        if inuse == 0 {
            // SAFETY: The slab is empty and linked on the locked partial list.
            unsafe {
                bindings::rust_helper_slab_shrink_remove_partial(node, slab);
                bindings::rust_helper_slab_shrink_add_discard(slab, discard_head);
            }
        } else {
            // SAFETY: The diagnostic helper observes one live partial slab.
            unsafe { bindings::rust_helper_slab_shrink_list_objects(cache, slab) };
        }
        slab = next;
    }

    // SAFETY: This releases the node lock acquired above.
    unsafe { bindings::rust_helper_slab_shrink_node_unlock(node, flags) };

    loop {
        let slab = pop_list(discard_head);
        if slab.is_null() {
            break;
        }
        // SAFETY: The slab was detached from the node and is now exclusively owned.
        unsafe { bindings::rust_helper_slab_shrink_discard_slab(cache, slab) };
    }
}

/// Scans every SLUB node and promotes or discards partial slabs.
///
/// # Safety
///
/// `cache` must remain live. The caller must hold the required slab or CPU
/// hotplug protections for the selected production entry.
#[export]
unsafe extern "C" fn __kmem_cache_do_shrink(cache: *mut Cache) -> c_int {
    record(Stage::Entry);
    if cache.is_null() {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The SLUB node table remains live while the cache is live.
    let node_count = unsafe { bindings::rust_helper_slab_shrink_node_count() };
    for node in 0..node_count {
        // SAFETY: The index is bounded by nr_node_ids.
        if !unsafe { bindings::rust_helper_slab_shrink_node_possible(node) } {
            continue;
        }
        // SAFETY: The cache is live and the node index is bounded by nr_node_ids.
        let barn = unsafe { bindings::rust_helper_slab_shrink_get_barn(cache, node) };
        if !barn.is_null() {
            record(Stage::Barn);
            // SAFETY: The barn belongs to this cache and remains live.
            unsafe { bindings::rust_helper_slab_shrink_barn(cache, barn) };
        }
    }

    let mut result = 0;
    for node_index in 0..node_count {
        // SAFETY: The cache is live and the node index is bounded by nr_node_ids.
        let node = unsafe { bindings::rust_helper_slab_shrink_get_node(cache, node_index) };
        if node.is_null() {
            continue;
        }

        let mut discard = MaybeUninit::<ListHead>::uninit();
        let discard_head = discard.as_mut_ptr();
        init_list(discard_head);

        let mut promote = [const { MaybeUninit::<ListHead>::uninit() }; PROMOTE_MAX];
        init_list_heads(&mut promote);

        let mut flags: c_ulong = 0;
        record(Stage::NodeLock);
        // SAFETY: The caller supplied one live node.
        unsafe { bindings::rust_helper_slab_shrink_node_lock(node, &mut flags) };

        // SAFETY: The node remains live while its list lock is held.
        let mut slab = unsafe { bindings::rust_helper_slab_shrink_partial_first(node) };
        while !slab.is_null() {
            // SAFETY: Capture the successor before moving the current slab.
            let next = unsafe { bindings::rust_helper_slab_shrink_partial_next(node, slab) };
            // SAFETY: These reads observe one slab linked on the locked partial list.
            let (objects, free) = unsafe {
                (
                    bindings::rust_helper_slab_shrink_objects(slab),
                    bindings::rust_helper_slab_shrink_free(slab),
                )
            };

            // SAFETY: The helper only evaluates the value captured above.
            if unsafe { bindings::rust_helper_slab_shrink_invalid_free(free) } {
                // SAFETY: This preserves the original partial-slab invariant.
                unsafe { bindings::BUG() };
            }

            if free == objects as c_int {
                record(Stage::Discard);
                // SAFETY: The empty slab is linked on the locked partial list.
                unsafe {
                    bindings::rust_helper_slab_shrink_move(slab, discard_head);
                    bindings::rust_helper_slab_shrink_clear_partial(node, slab);
                    bindings::rust_helper_slab_shrink_dec_slabs(cache, node_index, objects);
                }
            } else if free <= PROMOTE_MAX as c_int {
                record(Stage::Promote);
                // SAFETY: `free` is in 1..=PROMOTE_MAX and selects one local list.
                unsafe {
                    bindings::rust_helper_slab_shrink_move(
                        slab,
                        promote[free as usize - 1].as_mut_ptr(),
                    )
                };
            }
            slab = next;
        }

        for index in (0..PROMOTE_MAX).rev() {
            // SAFETY: The node lock is held and each source list was initialized.
            unsafe { bindings::rust_helper_slab_shrink_splice(promote[index].as_mut_ptr(), node) };
        }

        // SAFETY: This releases the node lock acquired above.
        unsafe { bindings::rust_helper_slab_shrink_node_unlock(node, flags) };

        loop {
            let slab = pop_list(discard_head);
            if slab.is_null() {
                break;
            }
            // SAFETY: The slab was detached from the node and is exclusively owned.
            unsafe { bindings::rust_helper_slab_shrink_free_slab(cache, slab) };
        }

        // SAFETY: The node remains live for this counter read.
        if unsafe { bindings::rust_helper_slab_shrink_node_slabs(node) } != 0 {
            result = 1;
        }
    }

    record(Stage::Result);
    result
}

/// Shrinks one slab cache after flushing per-CPU state.
///
/// # Safety
///
/// `cache` must remain live and the caller must provide the original shrink
/// concurrency protections.
#[export]
unsafe extern "C" fn __kmem_cache_shrink(cache: *mut Cache) -> c_int {
    record(Stage::Entry);
    if cache.is_null() {
        return -(bindings::EINVAL as c_int);
    }
    if injected_failure(Stage::Entry) {
        return -(bindings::EAGAIN as c_int);
    }

    record(Stage::Flush);
    // SAFETY: The caller supplied the original shrink entry contract.
    unsafe { bindings::rust_helper_slab_shrink_flush_all(cache) };
    // SAFETY: The cache remains live after the per-CPU flush.
    let result = unsafe { __kmem_cache_do_shrink(cache) };
    record(Stage::Done);
    result
}

/// Releases all remaining resources for one slab cache.
///
/// # Safety
///
/// `cache` must remain live and must have completed backend shutdown.
#[export]
unsafe extern "C" fn __kmem_cache_shutdown(cache: *mut Cache) -> c_int {
    record(Stage::ShutdownEntry);
    if cache.is_null() {
        return 1;
    }

    record(Stage::ShutdownFlush);
    // SAFETY: The caller holds CPU hotplug exclusion for the original shutdown.
    unsafe { bindings::rust_helper_slab_shrink_flush_all_cpus_locked(cache) };

    // SAFETY: The helper reports whether RCU sheaf state can be in flight.
    if unsafe { bindings::rust_helper_slab_shrink_cache_has_sheaves(cache) } {
        record(Stage::ShutdownBarrier);
        // SAFETY: All per-CPU sheaf state was flushed before this barrier.
        unsafe { bindings::rust_helper_slab_shrink_rcu_barrier() };
    }

    // SAFETY: The SLUB node table remains live while the cache is live.
    let node_count = unsafe { bindings::rust_helper_slab_shrink_node_count() };
    for node in 0..node_count {
        // SAFETY: The index is bounded by nr_node_ids.
        if !unsafe { bindings::rust_helper_slab_shrink_node_possible(node) } {
            continue;
        }
        // SAFETY: The cache is live and the node index is bounded by nr_node_ids.
        let barn = unsafe { bindings::rust_helper_slab_shrink_get_barn(cache, node) };
        if !barn.is_null() {
            record(Stage::ShutdownBarn);
            // SAFETY: The barn belongs to this cache and remains live.
            unsafe { bindings::rust_helper_slab_shrink_barn(cache, barn) };
        }
    }

    for node_index in 0..node_count {
        // SAFETY: The cache is live and the node index is bounded by nr_node_ids.
        let node = unsafe { bindings::rust_helper_slab_shrink_get_node(cache, node_index) };
        if node.is_null() {
            continue;
        }
        record(Stage::ShutdownPartial);
        // SAFETY: Backend shutdown owns the node and requires no node lock.
        unsafe { free_partial(cache, node) };
        // SAFETY: These counter reads observe the node after partial cleanup.
        let busy = unsafe {
            bindings::rust_helper_slab_shrink_node_partial(node) != 0
                || bindings::rust_helper_slab_shrink_node_slabs(node) != 0
        };
        if busy {
            record(Stage::ShutdownBusy);
            return 1;
        }
    }

    record(Stage::Done);
    0
}

/// Releases backend metadata after successful cache shutdown.
///
/// # Safety
///
/// `cache` must remain live and must not have any remaining slabs or objects.
#[export]
unsafe extern "C" fn __kmem_cache_release(cache: *mut Cache) {
    record(Stage::ReleaseEntry);
    if cache.is_null() {
        return;
    }

    record(Stage::ReleaseRandom);
    // SAFETY: This is the original final-release step order.
    unsafe { bindings::rust_helper_slab_shrink_random_destroy(cache) };
    record(Stage::ReleasePcs);
    // SAFETY: Per-CPU sheaves were flushed and detached during shutdown.
    unsafe { bindings::rust_helper_slab_shrink_pcs_destroy(cache) };
    record(Stage::ReleaseStats);
    // SAFETY: Statistics state is no longer reachable by allocation paths.
    unsafe { bindings::rust_helper_slab_shrink_free_stats(cache) };
    record(Stage::ReleaseNodes);
    // SAFETY: All node and barn entries are empty after successful shutdown.
    unsafe { bindings::rust_helper_slab_shrink_free_nodes(cache) };
    record(Stage::Done);
}

/// Reports whether a cache has no remaining slabs on any node.
///
/// # Safety
///
/// `cache` must remain live for this call.
#[export]
unsafe extern "C" fn __kmem_cache_empty(cache: *mut Cache) -> bool {
    record(Stage::EmptyEntry);
    if cache.is_null() {
        return true;
    }

    // SAFETY: The SLUB node table remains live while the cache is live.
    let node_count = unsafe { bindings::rust_helper_slab_shrink_node_count() };
    for node_index in 0..node_count {
        // SAFETY: The cache is live and the node index is bounded by nr_node_ids.
        let node = unsafe { bindings::rust_helper_slab_shrink_get_node(cache, node_index) };
        if node.is_null() {
            continue;
        }
        record(Stage::EmptyNode);
        // SAFETY: These counter reads observe the live node.
        if unsafe {
            bindings::rust_helper_slab_shrink_node_partial(node) != 0
                || bindings::rust_helper_slab_shrink_node_slabs(node) != 0
        } {
            return false;
        }
    }

    record(Stage::Done);
    true
}

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_cache_shrink_state_test_reset() {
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

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_cache_shrink_state_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_cache_shrink_state_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_slab_cache_shrink_state_test_fail_next(stage: c_uint) {
    // SAFETY: This helper only reads the current task pointer in test builds.
    let current = unsafe { bindings::get_current() } as usize;
    EXPECTED_TASK.store(current, Ordering::Release);
    NEXT_FAILURE.store(stage, Ordering::Release);
}
