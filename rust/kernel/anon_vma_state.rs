// SPDX-License-Identifier: GPL-2.0-only

//! Native anonymous-VMA construction, reuse, clone, fork, and unlink state.
//!
//! Rust owns the choice to reuse or allocate an anonymous VMA state,
//! initialization and publication order, neighbour-reuse preference, chain
//! construction, lock and interval-tree ordering, fork root pinning and count
//! transitions, partial-clone rollback, and the two-phase unlink lifecycle.
//! C retains the shared layouts, slab and RCU lifetime, locks, VMA map
//! neighbour queries, compatibility predicates, interval-tree primitives,
//! diagnostics, complete fallback, and independent C-only implementation.

use crate::bindings;
use core::ffi::{c_int, c_uint, c_void};
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use macros::export;

type AnonVma = bindings::anon_vma;
type AnonVmaChain = bindings::anon_vma_chain;
type Vma = bindings::vm_area_struct;

const VMA_OP_FORK: c_uint = bindings::RUST_ANON_VMA_STATE_OP_FORK;

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Stage {
    FindEntry = bindings::RUST_ANON_VMA_STATE_STAGE_FIND_ENTRY,
    FindNext = bindings::RUST_ANON_VMA_STATE_STAGE_FIND_NEXT,
    FindPrev = bindings::RUST_ANON_VMA_STATE_STAGE_FIND_PREV,
    PrepareEntry = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_ENTRY,
    PrepareChainAlloc = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_CHAIN_ALLOC,
    PrepareFind = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_FIND,
    PrepareAnonAlloc = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_ANON_ALLOC,
    PrepareLock = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_LOCK,
    PreparePublish = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_PUBLISH,
    PrepareRollback = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_ROLLBACK,
    PrepareDone = bindings::RUST_ANON_VMA_STATE_STAGE_PREPARE_DONE,
    CloneEntry = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_ENTRY,
    CloneCheck = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_CHECK,
    CloneChainAlloc = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_CHAIN_ALLOC,
    CloneChainsAllocated = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_CHAINS_ALLOCATED,
    CloneLock = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_LOCK,
    ClonePublish = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_PUBLISH,
    CloneRollback = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_ROLLBACK,
    CloneDone = bindings::RUST_ANON_VMA_STATE_STAGE_CLONE_DONE,
    ForkEntry = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_ENTRY,
    ForkAnonAlloc = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_ANON_ALLOC,
    ForkChainAlloc = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_CHAIN_ALLOC,
    ForkCloneDone = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_CLONE_DONE,
    ForkReuseCleanup = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_REUSE_CLEANUP,
    ForkNewInit = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_NEW_INIT,
    ForkPublished = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_PUBLISHED,
    ForkDone = bindings::RUST_ANON_VMA_STATE_STAGE_FORK_DONE,
    UnlinkEntry = bindings::RUST_ANON_VMA_STATE_STAGE_UNLINK_ENTRY,
    UnlinkLock = bindings::RUST_ANON_VMA_STATE_STAGE_UNLINK_LOCK,
    UnlinkRemove = bindings::RUST_ANON_VMA_STATE_STAGE_UNLINK_REMOVE,
    UnlinkClear = bindings::RUST_ANON_VMA_STATE_STAGE_UNLINK_CLEAR,
    UnlinkUnlock = bindings::RUST_ANON_VMA_STATE_STAGE_UNLINK_UNLOCK,
    UnlinkRelease = bindings::RUST_ANON_VMA_STATE_STAGE_UNLINK_RELEASE,
    UnlinkDone = bindings::RUST_ANON_VMA_STATE_STAGE_UNLINK_DONE,
}

#[derive(Clone, Copy)]
#[repr(u32)]
#[allow(dead_code)]
enum Failure {
    PrepareChain = bindings::RUST_ANON_VMA_STATE_FAIL_PREPARE_CHAIN,
    PrepareAnon = bindings::RUST_ANON_VMA_STATE_FAIL_PREPARE_ANON,
    CloneChainFirst = bindings::RUST_ANON_VMA_STATE_FAIL_CLONE_CHAIN_FIRST,
    CloneChainSecond = bindings::RUST_ANON_VMA_STATE_FAIL_CLONE_CHAIN_SECOND,
    ForkAnon = bindings::RUST_ANON_VMA_STATE_FAIL_FORK_ANON,
    ForkChain = bindings::RUST_ANON_VMA_STATE_FAIL_FORK_CHAIN,
}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_ANON_VMA_STATE_STAGE_COUNT as usize;
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
static LAST_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
static LAST_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
const NO_STAGE: u32 = u32::MAX;
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
static ARMED_STAGE: AtomicU32 = AtomicU32::new(NO_STAGE);
#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
static ARMED_SCOPE: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
#[inline]
fn record(stage: Stage) {
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    LAST_STAGE.store(stage as u32, Ordering::Release);
}

#[cfg(not(CONFIG_ANON_VMA_STATE_KUNIT_TEST))]
#[inline]
fn record(_stage: Stage) {}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
fn inject_failure(failure: Failure, scope: *mut c_void) -> bool {
    let armed = ARMED_STAGE.load(Ordering::Acquire);
    let armed_scope = ARMED_SCOPE.load(Ordering::Acquire);
    let failure_id = failure as u32;

    if armed != failure_id || armed_scope != scope {
        return false;
    }
    if ARMED_STAGE
        .compare_exchange(armed, NO_STAGE, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return false;
    }

    ARMED_SCOPE.store(core::ptr::null_mut(), Ordering::Release);
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    LAST_FAILURE.store(failure_id, Ordering::Release);
    true
}

#[cfg(not(CONFIG_ANON_VMA_STATE_KUNIT_TEST))]
#[inline]
fn inject_failure(_failure: Failure, _scope: *mut c_void) -> bool {
    false
}

#[inline]
/// # Safety
///
/// The caller must hold the mmap lock and supply two live VMAs selected by
/// the retained neighbour walk.
unsafe fn anon_vma_compatible(a: *mut Vma, b: *mut Vma) -> bool {
    // SAFETY: The caller holds the mmap lock and supplies the two live VMAs
    // selected by the neighbour walk. The helpers only read their state.
    unsafe {
        if !bindings::rust_helper_anon_vma_state_flags_compatible(a, b) {
            return false;
        }
        if !bindings::rust_helper_anon_vma_state_vmas_adjacent(a, b) {
            return false;
        }
        if !bindings::rust_helper_anon_vma_state_mempolicy_equal(a, b) {
            return false;
        }
        if !bindings::rust_helper_anon_vma_state_file_equal(a, b) {
            return false;
        }
        bindings::rust_helper_anon_vma_state_offsets_compatible(a, b)
    }
}

#[inline]
/// # Safety
///
/// The caller must hold the mmap lock and supply the live old, current, and
/// neighbour VMAs. The retained `READ_ONCE` and chain predicates observe the
/// same release-publication and list state.
unsafe fn reusable_anon_vma(old: *mut Vma, a: *mut Vma, b: *mut Vma) -> *mut AnonVma {
    // SAFETY: The caller holds the mmap lock and all three pointers are live
    // neighbour/current VMAs. The memory barrier pairing is retained in C.
    unsafe {
        if !anon_vma_compatible(a, b) {
            return core::ptr::null_mut();
        }

        let anon_vma = bindings::rust_helper_anon_vma_state_vma_anon_vma_once(old);
        if !anon_vma.is_null() && bindings::rust_helper_anon_vma_state_vma_chain_singular(old) {
            return anon_vma;
        }
        core::ptr::null_mut()
    }
}

/// # Safety
///
/// The caller must hold the mmap lock and supply a live VMA that satisfies
/// the retained neighbour-query contract.
unsafe fn find_mergeable_anon_vma_impl(vma: *mut Vma) -> *mut AnonVma {
    // SAFETY: The caller holds the mmap lock and supplies a live VMA. The C
    // neighbour helpers use the existing maple-tree iterator only.
    unsafe {
        record(Stage::FindEntry);
        record(Stage::FindNext);
        let next = bindings::rust_helper_anon_vma_state_vma_next_neighbor(vma);
        if !next.is_null() {
            let anon_vma = reusable_anon_vma(next, vma, next);
            if !anon_vma.is_null() {
                return anon_vma;
            }
        }

        record(Stage::FindPrev);
        let prev = bindings::rust_helper_anon_vma_state_vma_prev_neighbor(vma);
        if prev.is_null() {
            return core::ptr::null_mut();
        }
        reusable_anon_vma(prev, prev, vma)
    }
}

#[export]
/// # Safety
///
/// The caller must retain the original production ABI and hold the mmap lock
/// while supplying a live VMA.
unsafe extern "C" fn find_mergeable_anon_vma(vma: *mut Vma) -> *mut AnonVma {
    // SAFETY: The mm and VMA caller ABI retains its existing mmap-lock
    // contract. Rust only composes the retained neighbour predicates.
    unsafe { find_mergeable_anon_vma_impl(vma) }
}

#[inline]
/// # Safety
///
/// The caller must have observed `anon_vma`'s reference count reach zero.
/// No chain or VMA may still reference the object, and its saved root must
/// satisfy the retained RCU-safe final-release contract.
unsafe fn put_anon_vma_last(anon_vma: *mut AnonVma) {
    // SAFETY: The caller observed that anon_vma's count reached zero and no
    // chain or VMA still references it. Reading root before freeing anon_vma
    // preserves the original final-release order. The retained helper forms
    // the RCU-safe free primitive; Rust decides whether and when root also
    // reaches its final reference.
    unsafe {
        let root = bindings::rust_helper_anon_vma_state_anon_vma_root(anon_vma);

        bindings::rust_helper_anon_vma_state_anon_vma_free(anon_vma);
        if root != anon_vma && bindings::rust_helper_anon_vma_state_anon_vma_ref_put(root) {
            bindings::rust_helper_anon_vma_state_anon_vma_free(root);
        }
    }
}

/// # Safety
///
/// The caller must be in a context where the retained `GFP_KERNEL` chain-slab
/// allocation is permitted.
unsafe fn chain_alloc() -> *mut AnonVmaChain {
    // SAFETY: The C helper allocates from the permanent chain slab cache with
    // the accepted GFP_KERNEL contract.
    unsafe { bindings::rust_helper_anon_vma_state_chain_alloc() }
}

/// # Safety
///
/// `anon_vma_chain` must be detached from its list and interval tree and no
/// longer observable by another user before it is freed.
unsafe fn chain_free(anon_vma_chain: *mut AnonVmaChain) {
    // SAFETY: The chain is no longer linked or observable.
    unsafe { bindings::rust_helper_anon_vma_state_chain_free(anon_vma_chain) };
}

/// # Safety
///
/// The caller must hold the mmap and anonymous-VMA root locks required by the
/// live chain and must no longer publish it through the interval tree.
unsafe fn chain_unlink(anon_vma_chain: *mut AnonVmaChain) {
    // SAFETY: The caller holds the mmap/root locks required by the chain.
    unsafe {
        bindings::rust_helper_anon_vma_state_chain_unlink(anon_vma_chain);
    }
}

/// # Safety
///
/// The caller must own the VMA chain-list lock and supply a live entry that
/// belongs to `vma`'s retained list.
unsafe fn chain_next(vma: *mut Vma, anon_vma_chain: *mut AnonVmaChain) -> *mut AnonVmaChain {
    // SAFETY: The caller owns the VMA list lock and supplies a live entry.
    unsafe { bindings::rust_helper_anon_vma_state_chain_next(vma, anon_vma_chain) }
}

/// # Safety
///
/// The caller must own the VMA chain-list lock and supply a live entry that
/// belongs to `vma`'s retained list.
unsafe fn chain_prev(vma: *mut Vma, anon_vma_chain: *mut AnonVmaChain) -> *mut AnonVmaChain {
    // SAFETY: The caller owns the VMA list lock and supplies a live entry.
    unsafe { bindings::rust_helper_anon_vma_state_chain_prev(vma, anon_vma_chain) }
}

/// # Safety
///
/// `vma` must be a private destination whose chain list contains only
/// partially allocated entries that were never published to an interval tree.
unsafe fn cleanup_partial_anon_vmas(vma: *mut Vma) {
    // SAFETY: Clone allocated only private destination chains and published no
    // interval-tree nodes. Removing and resetting them is the rollback path.
    unsafe {
        let mut avc = bindings::rust_helper_anon_vma_state_chain_first(vma);
        while !avc.is_null() {
            let next = chain_next(vma, avc);
            chain_unlink(avc);
            chain_free(avc);
            avc = next;
        }
        bindings::rust_helper_anon_vma_state_vma_store_anon_vma(vma, core::ptr::null_mut());
    }
}

#[inline]
/// # Safety
///
/// The caller must hold the shared root write lock, supply a private
/// destination VMA, and supply the live anon_vma selected for reuse.
unsafe fn maybe_reuse_anon_vma(dst: *mut Vma, anon_vma: *mut AnonVma) {
    // SAFETY: The caller holds the shared root write lock. All counts and the
    // private destination pointer are protected by that accepted lock.
    unsafe {
        if !bindings::rust_helper_anon_vma_state_vma_anon_vma(dst).is_null() {
            return;
        }
        if bindings::rust_helper_anon_vma_state_anon_vma_active(anon_vma) > 0 {
            return;
        }
        if bindings::rust_helper_anon_vma_state_anon_vma_children(anon_vma) > 1 {
            return;
        }

        bindings::rust_helper_anon_vma_state_vma_store_anon_vma(dst, anon_vma);
        bindings::rust_helper_anon_vma_state_anon_vma_active_inc(anon_vma);
    }
}

/// # Safety
///
/// The caller must retain the clone mmap-lock contract, supply live source
/// and private destination VMAs, and pass one of the retained operation
/// constants. The destination must contain no published state before entry.
unsafe fn anon_vma_clone_impl(dst: *mut Vma, src: *mut Vma, operation: c_uint) -> c_int {
    // SAFETY: The caller retains the established mmap-lock contract, source
    // chains remain live, and destination is private until all allocations
    // complete. The root lock protects every tree and count publication.
    unsafe {
        record(Stage::CloneEntry);
        let active_anon_vma = bindings::rust_helper_anon_vma_state_vma_anon_vma(src);

        record(Stage::CloneCheck);
        bindings::rust_helper_anon_vma_state_check_clone(dst, src, operation);
        if active_anon_vma.is_null() {
            record(Stage::CloneDone);
            return 0;
        }

        let mut pavc = bindings::rust_helper_anon_vma_state_chain_first(src);
        let mut index = 0_u32;
        while !pavc.is_null() {
            record(Stage::CloneChainAlloc);
            let failed = match index {
                0 => inject_failure(Failure::CloneChainFirst, src.cast()),
                1 => inject_failure(Failure::CloneChainSecond, src.cast()),
                _ => false,
            };
            let avc = if failed {
                core::ptr::null_mut()
            } else {
                chain_alloc()
            };
            if avc.is_null() {
                record(Stage::CloneRollback);
                cleanup_partial_anon_vmas(dst);
                return -(bindings::ENOMEM as c_int);
            }

            let next = chain_next(src, pavc);
            let anon_vma = bindings::rust_helper_anon_vma_state_chain_anon_vma(pavc);
            bindings::rust_helper_anon_vma_state_chain_assign(dst, avc, anon_vma);
            pavc = next;
            index += 1;
        }

        record(Stage::CloneChainsAllocated);
        record(Stage::CloneLock);
        bindings::rust_helper_anon_vma_state_anon_vma_lock_write(active_anon_vma);

        let mut avc = bindings::rust_helper_anon_vma_state_chain_last(dst);
        while !avc.is_null() {
            let previous = chain_prev(dst, avc);
            let anon_vma = bindings::rust_helper_anon_vma_state_chain_anon_vma(avc);
            bindings::anon_rmap_tree_insert(avc, anon_vma);
            record(Stage::ClonePublish);
            if operation == VMA_OP_FORK {
                maybe_reuse_anon_vma(dst, anon_vma);
            }
            avc = previous;
        }

        if operation != VMA_OP_FORK {
            let dst_anon_vma = bindings::rust_helper_anon_vma_state_vma_anon_vma(dst);
            bindings::rust_helper_anon_vma_state_anon_vma_active_inc(dst_anon_vma);
        }
        bindings::rust_helper_anon_vma_state_anon_vma_unlock_write(active_anon_vma);
        record(Stage::CloneDone);
        0
    }
}

#[export]
/// # Safety
///
/// The caller must retain the existing clone ABI and mmap-lock contract,
/// supply live source and private destination VMAs, and pass one of the
/// retained operation constants.
unsafe extern "C" fn anon_vma_clone(dst: *mut Vma, src: *mut Vma, operation: c_uint) -> c_int {
    // SAFETY: The caller retains the existing clone ABI and mmap-lock
    // contract. Rust selects the state and orders all retained primitives.
    unsafe { anon_vma_clone_impl(dst, src, operation) }
}

/// # Safety
///
/// The caller must supply a live parent VMA and a private destination VMA
/// with the established source mmap-lock contract. The destination must not
/// already own active anonymous-VMA state.
unsafe fn anon_vma_fork_impl(vma: *mut Vma, pvma: *mut Vma) -> c_int {
    // SAFETY: The caller supplies the live parent and private destination VMA
    // with their existing mmap-lock contract. The newly allocated object is
    // private until every root field and reference pin are established.
    unsafe {
        record(Stage::ForkEntry);
        let parent_anon_vma = bindings::rust_helper_anon_vma_state_vma_anon_vma(pvma);
        if parent_anon_vma.is_null() {
            record(Stage::ForkDone);
            return 0;
        }

        bindings::rust_helper_anon_vma_state_vma_store_anon_vma(vma, core::ptr::null_mut());

        record(Stage::ForkAnonAlloc);
        let anon_vma = if inject_failure(Failure::ForkAnon, pvma.cast()) {
            core::ptr::null_mut()
        } else {
            bindings::rust_helper_anon_vma_state_anon_vma_alloc_raw()
        };
        if anon_vma.is_null() {
            return -(bindings::ENOMEM as c_int);
        }
        bindings::rust_helper_anon_vma_state_anon_vma_init_fields(anon_vma);

        record(Stage::ForkChainAlloc);
        let avc = if inject_failure(Failure::ForkChain, pvma.cast()) {
            core::ptr::null_mut()
        } else {
            chain_alloc()
        };
        if avc.is_null() {
            if bindings::rust_helper_anon_vma_state_anon_vma_ref_put(anon_vma) {
                put_anon_vma_last(anon_vma);
            }
            return -(bindings::ENOMEM as c_int);
        }

        let rc = anon_vma_clone_impl(vma, pvma, VMA_OP_FORK);
        record(Stage::ForkCloneDone);
        let selected = bindings::rust_helper_anon_vma_state_vma_anon_vma(vma);
        if rc != 0 || !selected.is_null() {
            record(Stage::ForkReuseCleanup);
            if bindings::rust_helper_anon_vma_state_anon_vma_ref_put(anon_vma) {
                put_anon_vma_last(anon_vma);
            }
            chain_free(avc);
            record(Stage::ForkDone);
            return rc;
        }

        record(Stage::ForkNewInit);
        bindings::rust_helper_anon_vma_state_anon_vma_active_inc(anon_vma);
        let root = bindings::rust_helper_anon_vma_state_anon_vma_root(parent_anon_vma);
        bindings::rust_helper_anon_vma_state_anon_vma_set_root(anon_vma, root);
        bindings::rust_helper_anon_vma_state_anon_vma_set_parent(anon_vma, parent_anon_vma);
        bindings::rust_helper_anon_vma_state_anon_vma_ref_get(root);
        bindings::rust_helper_anon_vma_state_vma_store_anon_vma(vma, anon_vma);
        bindings::rust_helper_anon_vma_state_chain_assign(vma, avc, anon_vma);

        bindings::rust_helper_anon_vma_state_anon_vma_lock_write(anon_vma);
        bindings::anon_rmap_tree_insert(avc, anon_vma);
        bindings::rust_helper_anon_vma_state_anon_vma_children_inc(parent_anon_vma);
        bindings::rust_helper_anon_vma_state_anon_vma_unlock_write(anon_vma);
        record(Stage::ForkPublished);
        record(Stage::ForkDone);
        0
    }
}

#[export]
/// # Safety
///
/// The caller must retain the existing fork ABI, source mmap-lock contract,
/// live parent VMA, and private destination VMA with no active state.
unsafe extern "C" fn anon_vma_fork(vma: *mut Vma, pvma: *mut Vma) -> c_int {
    // SAFETY: The caller retains the existing fork ABI, private destination,
    // and source mmap-lock contract. Rust owns every lifetime transition.
    unsafe { anon_vma_fork_impl(vma, pvma) }
}

#[export]
/// # Safety
///
/// The caller must hold the mmap lock, supply a live unfaulted VMA, and be
/// in the original sleeping context required by the retained allocation and
/// root/page-table lock primitives.
unsafe extern "C" fn __anon_vma_prepare(vma: *mut Vma) -> c_int {
    // SAFETY: The VMA is live under the caller's mmap lock. C retains the
    // shared page-table lock, root lock, slab and interval-tree primitives.
    unsafe {
        record(Stage::PrepareEntry);
        bindings::rust_helper_anon_vma_state_mmap_assert_locked(vma);
        bindings::rust_helper_anon_vma_state_might_sleep();

        record(Stage::PrepareChainAlloc);
        let avc = if inject_failure(Failure::PrepareChain, vma.cast()) {
            core::ptr::null_mut()
        } else {
            chain_alloc()
        };
        if avc.is_null() {
            record(Stage::PrepareRollback);
            return -(bindings::ENOMEM as c_int);
        }

        record(Stage::PrepareFind);
        let mut anon_vma = find_mergeable_anon_vma_impl(vma);
        let mut allocated = core::ptr::null_mut();
        if anon_vma.is_null() {
            record(Stage::PrepareAnonAlloc);
            if !inject_failure(Failure::PrepareAnon, vma.cast()) {
                anon_vma = bindings::rust_helper_anon_vma_state_anon_vma_alloc_raw();
            }
            if anon_vma.is_null() {
                record(Stage::PrepareRollback);
                chain_free(avc);
                return -(bindings::ENOMEM as c_int);
            }

            bindings::rust_helper_anon_vma_state_anon_vma_init_fields(anon_vma);
            bindings::rust_helper_anon_vma_state_anon_vma_children_inc(anon_vma);
            allocated = anon_vma;
        }

        record(Stage::PrepareLock);
        bindings::rust_helper_anon_vma_state_anon_vma_lock_write(anon_vma);
        bindings::rust_helper_anon_vma_state_page_table_lock(vma);

        let mut chain = avc;
        let mut allocated_to_release = allocated;
        if bindings::rust_helper_anon_vma_state_vma_anon_vma(vma).is_null() {
            bindings::rust_helper_anon_vma_state_vma_store_release_anon_vma(vma, anon_vma);
            bindings::rust_helper_anon_vma_state_chain_assign(vma, chain, anon_vma);
            bindings::anon_rmap_tree_insert(chain, anon_vma);
            bindings::rust_helper_anon_vma_state_anon_vma_active_inc(anon_vma);
            allocated_to_release = core::ptr::null_mut();
            chain = core::ptr::null_mut();
            record(Stage::PreparePublish);
        }

        bindings::rust_helper_anon_vma_state_page_table_unlock(vma);
        bindings::rust_helper_anon_vma_state_anon_vma_unlock_write(anon_vma);

        if !allocated_to_release.is_null() {
            record(Stage::PrepareRollback);
            if bindings::rust_helper_anon_vma_state_anon_vma_ref_put(allocated_to_release) {
                put_anon_vma_last(allocated_to_release);
            }
        }
        if !chain.is_null() {
            chain_free(chain);
        }

        record(Stage::PrepareDone);
        0
    }
}

#[export]
/// # Safety
///
/// The caller must hold at least the mmap read lock and supply a live VMA at
/// the original unlink point. The retained root and chain primitives consume
/// only the state owned by that caller contract.
unsafe extern "C" fn unlink_anon_vmas(vma: *mut Vma) {
    // SAFETY: The caller holds at least the mmap read lock. The root write
    // lock protects tree removal and counts, and is released before any
    // reference drop or slab free can synchronize against a reader.
    unsafe {
        record(Stage::UnlinkEntry);
        bindings::rust_helper_anon_vma_state_mmap_assert_locked(vma);
        let active_anon_vma = bindings::rust_helper_anon_vma_state_vma_anon_vma(vma);
        if active_anon_vma.is_null() {
            bindings::rust_helper_anon_vma_state_warn_unfaulted_chain(vma);
            record(Stage::UnlinkDone);
            return;
        }

        record(Stage::UnlinkLock);
        bindings::rust_helper_anon_vma_state_anon_vma_lock_write(active_anon_vma);

        let mut avc = bindings::rust_helper_anon_vma_state_chain_first(vma);
        while !avc.is_null() {
            let next = chain_next(vma, avc);
            let anon_vma = bindings::rust_helper_anon_vma_state_chain_anon_vma(avc);
            bindings::anon_rmap_tree_remove(avc, anon_vma);
            record(Stage::UnlinkRemove);

            if bindings::rust_helper_anon_vma_state_anon_vma_tree_empty(anon_vma) {
                let parent = bindings::rust_helper_anon_vma_state_anon_vma_parent(anon_vma);
                bindings::rust_helper_anon_vma_state_anon_vma_children_dec(parent);
            } else {
                chain_unlink(avc);
                chain_free(avc);
            }
            avc = next;
        }

        bindings::rust_helper_anon_vma_state_anon_vma_active_dec(active_anon_vma);
        bindings::rust_helper_anon_vma_state_vma_store_anon_vma(vma, core::ptr::null_mut());
        record(Stage::UnlinkClear);
        bindings::rust_helper_anon_vma_state_anon_vma_unlock_write(active_anon_vma);
        record(Stage::UnlinkUnlock);

        avc = bindings::rust_helper_anon_vma_state_chain_first(vma);
        while !avc.is_null() {
            let next = chain_next(vma, avc);
            let anon_vma = bindings::rust_helper_anon_vma_state_chain_anon_vma(avc);

            bindings::rust_helper_anon_vma_state_warn_unlink_counts(anon_vma);
            if bindings::rust_helper_anon_vma_state_anon_vma_ref_put(anon_vma) {
                put_anon_vma_last(anon_vma);
            }
            chain_unlink(avc);
            chain_free(avc);
            record(Stage::UnlinkRelease);
            avc = next;
        }
        record(Stage::UnlinkDone);
    }
}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
#[export]
/// # Safety
///
/// The focused Native test bridge must serialize control calls between armed
/// operations and invoke this entry only within the initialized KUnit scope.
unsafe extern "C" fn rust_anon_vma_state_test_reset() {
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    LAST_STAGE.store(u32::MAX, Ordering::Release);
    LAST_FAILURE.store(u32::MAX, Ordering::Release);
    ARMED_STAGE.store(NO_STAGE, Ordering::Release);
    ARMED_SCOPE.store(core::ptr::null_mut(), Ordering::Release);
}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
#[export]
/// # Safety
///
/// The focused Native test bridge must pass a stage from the closed retained
/// control vocabulary during the initialized KUnit scope.
unsafe extern "C" fn rust_anon_vma_state_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
#[export]
/// # Safety
///
/// The focused Native test bridge must invoke this observer only during the
/// initialized KUnit scope.
unsafe extern "C" fn rust_anon_vma_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
#[export]
/// # Safety
///
/// The focused Native test bridge must pass one closed failure identifier
/// and an optional test-owned scope pointer used only for identity compare.
unsafe extern "C" fn rust_anon_vma_state_test_fail_next(failure: u32, scope: *mut c_void) {
    ARMED_SCOPE.store(scope, Ordering::Release);
    ARMED_STAGE.store(failure, Ordering::Release);
}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
#[export]
/// # Safety
///
/// The focused Native test bridge must invoke this observer only during the
/// initialized KUnit scope.
unsafe extern "C" fn rust_anon_vma_state_test_last_stage() -> u32 {
    LAST_STAGE.load(Ordering::Acquire)
}

#[cfg(CONFIG_ANON_VMA_STATE_KUNIT_TEST)]
#[export]
/// # Safety
///
/// The focused Native test bridge must invoke this observer only during the
/// initialized KUnit scope.
unsafe extern "C" fn rust_anon_vma_state_test_last_failure() -> u32 {
    LAST_FAILURE.load(Ordering::Acquire)
}
