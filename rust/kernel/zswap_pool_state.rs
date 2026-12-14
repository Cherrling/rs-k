// SPDX-License-Identifier: GPL-2.0-only

//! Native zswap pool reference, lookup, reuse, and release state.
//!
//! Rust owns pool construction and rollback, initial ownership, reference
//! selection, current-pool lookup, compressor lookup, empty transitions,
//! RCU release ordering, work publication, final reference exit, and final
//! destruction ordering. C retains the pool layout, resource allocators,
//! CPU-hotplug callbacks, percpu references, RCU and list primitives,
//! workqueue storage, crypto and zsmalloc teardown, global tunables, and the
//! complete fallback.

use crate::bindings;
use crate::ffi::{c_char, c_int};
#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type PercpuRef = bindings::percpu_ref;
type WorkStruct = bindings::work_struct;
type ZswapPool = bindings::zswap_pool;

const ZSWAP_POOL_BACKEND_OK: c_int =
    bindings::rust_zswap_pool_backend_result_RUST_ZSWAP_POOL_BACKEND_OK as c_int;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    Create,
    Backend,
    Ref,
}

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_ZSWAP_POOL_TEST_STAGE_COUNT as usize;
#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
    STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);

    #[cfg(not(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
fn inject_index(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    if NEXT_FAILURE
        .compare_exchange(stage, NO_FAILURE, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST))]
#[inline]
fn inject_index(_stage: u32) -> bool {
    false
}

#[inline]
fn injected_failure(stage: Stage) -> bool {
    inject_index(stage as u32)
}

/// Allocates one zeroed pool.
///
/// # Safety
///
/// The caller must treat the returned pool as uninitialized.
#[inline]
unsafe fn pool_alloc() -> *mut ZswapPool {
    // SAFETY: The helper performs the retained zeroed pool allocation.
    unsafe { bindings::rust_helper_zswap_pool_alloc() }
}

/// Frees one pool allocation.
///
/// # Safety
///
/// `pool` must be a live allocation that is no longer published.
#[inline]
unsafe fn pool_free(pool: *mut ZswapPool) {
    // SAFETY: The pointer came from `rust_helper_zswap_pool_alloc`.
    unsafe { bindings::rust_helper_zswap_pool_free(pool) };
}

/// Checks whether zswap has an initialized pool.
#[inline]
fn has_pool() -> bool {
    // SAFETY: The helper reads the retained initialization flag.
    unsafe { bindings::rust_helper_zswap_pool_has_pool() }
}

/// Checks whether a compressor name is unset.
///
/// # Safety
///
/// `compressor` must point to a valid null-terminated string.
#[inline]
unsafe fn compressor_is_empty(compressor: *const c_char) -> bool {
    // SAFETY: The caller supplies a valid null-terminated compressor string.
    unsafe { bindings::rust_helper_zswap_pool_compressor_is_empty(compressor) }
}

/// Prepares crypto, zsmalloc, and CPU-hotplug state.
///
/// # Safety
///
/// `pool` must be zero initialized and `compressor` must be valid.
#[inline]
unsafe fn prepare_backend(pool: *mut ZswapPool, compressor: *const c_char) -> c_int {
    // SAFETY: The pool is zero initialized and the compressor is valid.
    unsafe { bindings::rust_helper_zswap_pool_prepare_backend(pool, compressor) as c_int }
}

/// Removes a pool from CPU-hotplug state.
///
/// # Safety
///
/// `pool` must have a registered CPU-hotplug instance.
#[inline]
unsafe fn remove_cpuhp(pool: *mut ZswapPool) {
    // SAFETY: The CPU-hotplug instance was registered for this pool.
    unsafe { bindings::rust_helper_zswap_pool_remove_cpuhp(pool) };
}

/// Releases all optional backend resources.
///
/// # Safety
///
/// No concurrent user may access the backend state.
#[inline]
unsafe fn destroy_backend(pool: *mut ZswapPool) {
    // SAFETY: The helper releases every optional backend resource.
    unsafe { bindings::rust_helper_zswap_pool_destroy_backend(pool) };
}

/// Initializes the pool reference.
///
/// # Safety
///
/// `pool` must have initialized storage and a registered backend.
#[inline]
unsafe fn ref_init(pool: *mut ZswapPool) -> c_int {
    // SAFETY: The pool layout is initialized and the callback is valid.
    unsafe { bindings::rust_helper_zswap_pool_ref_init(pool) as c_int }
}

/// Exits the eliminated pool reference.
///
/// # Safety
///
/// The reference must be zero and no new reference can be acquired.
#[inline]
unsafe fn ref_exit(pool: *mut ZswapPool) {
    // SAFETY: The reference reached zero and all RCU readers have left.
    unsafe { bindings::rust_helper_zswap_pool_ref_exit(pool) };
}

/// Attempts to acquire a pool reference.
///
/// # Safety
///
/// `pool` must be live and protected by RCU or the pools lock.
#[inline]
unsafe fn ref_tryget(pool: *mut ZswapPool) -> bool {
    // SAFETY: The pool pointer is protected by RCU or the pools lock.
    unsafe { bindings::rust_helper_zswap_pool_ref_tryget(pool) != 0 }
}

/// Acquires another pool reference.
///
/// # Safety
///
/// The caller must already own a live reference.
#[inline]
unsafe fn ref_get(pool: *mut ZswapPool) {
    // SAFETY: The caller already owns one live reference.
    unsafe { bindings::rust_helper_zswap_pool_ref_get(pool) };
}

/// Drops one pool reference.
///
/// # Safety
///
/// The caller must own one live reference.
#[inline]
unsafe fn ref_put(pool: *mut ZswapPool) {
    // SAFETY: The caller owns one live reference.
    unsafe { bindings::rust_helper_zswap_pool_ref_put(pool) };
}

/// Initializes the pool list node.
///
/// # Safety
///
/// `pool` must contain initialized list storage.
#[inline]
unsafe fn init_list(pool: *mut ZswapPool) {
    // SAFETY: The list storage belongs to this zeroed pool.
    unsafe { bindings::rust_helper_zswap_pool_init_list(pool) };
}

/// Removes the pool from the RCU list.
///
/// # Safety
///
/// The pools lock must be held and the pool must be linked.
#[inline]
unsafe fn list_del_rcu(pool: *mut ZswapPool) {
    // SAFETY: The pools lock is held and the pool is linked.
    unsafe { bindings::rust_helper_zswap_pool_list_del_rcu(pool) };
}

/// Returns the first RCU pool.
///
/// # Safety
///
/// The caller must hold RCU read protection or the pools lock.
#[inline]
unsafe fn first_rcu() -> *mut ZswapPool {
    // SAFETY: The caller holds RCU read protection or the pools lock.
    unsafe { bindings::rust_helper_zswap_pool_first_rcu() }
}

/// Returns the next RCU pool.
///
/// # Safety
///
/// The caller must hold RCU read protection or the pools lock.
#[inline]
unsafe fn next_rcu(pool: *mut ZswapPool) -> *mut ZswapPool {
    // SAFETY: The caller holds RCU read protection or the pools lock.
    unsafe { bindings::rust_helper_zswap_pool_next_rcu(pool) }
}

/// Asserts that the pools lock is held.
///
/// # Safety
///
/// This operation only checks lock state and has no pointer requirements.
#[inline]
unsafe fn assert_lock() {
    // SAFETY: The helper verifies the lockdep state.
    unsafe { bindings::rust_helper_zswap_pool_assert_lock() };
}

/// Acquires the pools lock.
///
/// # Safety
///
/// The caller must pair this operation with `unlock`.
#[inline]
unsafe fn lock() {
    // SAFETY: The caller pairs this operation with `unlock`.
    unsafe { bindings::rust_helper_zswap_pool_lock() };
}

/// Releases the pools lock.
///
/// # Safety
///
/// The caller must hold the pools lock.
#[inline]
unsafe fn unlock() {
    // SAFETY: This operation follows `lock`.
    unsafe { bindings::rust_helper_zswap_pool_unlock() };
}

/// Initializes delayed release work.
///
/// # Safety
///
/// The pool must have zero references and uninitialized work storage.
#[inline]
unsafe fn init_release_work(pool: *mut ZswapPool) {
    // SAFETY: The work storage belongs to a pool with zero references.
    unsafe { bindings::rust_helper_zswap_pool_init_release_work(pool) };
}

/// Schedules delayed release work.
///
/// # Safety
///
/// The release work must be initialized for this pool.
#[inline]
unsafe fn schedule_release(pool: *mut ZswapPool) {
    // SAFETY: The release work belongs to this pool and is initialized.
    unsafe { bindings::rust_helper_zswap_pool_schedule_release(pool) };
}

/// Converts an embedded reference to its pool.
///
/// # Safety
///
/// `reference` must be embedded in a live pool.
#[inline]
unsafe fn from_ref(reference: *mut PercpuRef) -> *mut ZswapPool {
    // SAFETY: The caller passes the embedded reference pointer.
    unsafe { bindings::rust_helper_zswap_pool_from_ref(reference) }
}

/// Converts embedded release work to its pool.
///
/// # Safety
///
/// `work` must be embedded in a live pool.
#[inline]
unsafe fn from_work(work: *mut WorkStruct) -> *mut ZswapPool {
    // SAFETY: The caller passes the embedded release-work pointer.
    unsafe { bindings::rust_helper_zswap_pool_from_work(work) }
}

/// Compares a pool name with a compressor name.
///
/// # Safety
///
/// Both pointers must reference valid null-terminated strings.
#[inline]
unsafe fn name_eq(pool: *const ZswapPool, compressor: *const c_char) -> bool {
    // SAFETY: Both strings belong to live pool or parameter storage.
    unsafe { bindings::rust_helper_zswap_pool_name_eq(pool, compressor) }
}

#[inline]
fn warn_no_pool() {
    // SAFETY: The helper emits the original missing-pool diagnostic.
    unsafe { bindings::rust_helper_zswap_pool_warn_no_pool() };
}

/// Warns when a live pool is current during destruction.
///
/// # Safety
///
/// The pools lock must be held and `pool` must be live.
#[inline]
unsafe fn warn_current(pool: *const ZswapPool) {
    // SAFETY: The helper checks this live pool against the locked current list.
    unsafe { bindings::rust_helper_zswap_pool_warn_current(pool) };
}

/// Warns when the reference is nonzero.
///
/// # Safety
///
/// `pool` must contain a live reference.
#[inline]
unsafe fn warn_nonzero(pool: *mut ZswapPool) {
    // SAFETY: The helper checks the retained reference zero state.
    unsafe { bindings::rust_helper_zswap_pool_warn_nonzero(pool) };
}

/// Emits the created-pool diagnostic.
///
/// # Safety
///
/// `pool` must have an initialized compressor name.
#[inline]
unsafe fn debug_created(pool: *const ZswapPool) {
    // SAFETY: The helper reads the initialized compressor name.
    unsafe { bindings::rust_helper_zswap_pool_debug_created(pool) };
}

/// Emits the destroying-pool diagnostic.
///
/// # Safety
///
/// `pool` must still be allocated and have a valid name.
#[inline]
unsafe fn debug_destroying(pool: *const ZswapPool) {
    // SAFETY: The helper reads the compressor name before final release.
    unsafe { bindings::rust_helper_zswap_pool_debug_destroying(pool) };
}

#[inline]
fn enable_ever() {
    // SAFETY: The helper enables the retained zswap lifetime static branch.
    unsafe { bindings::rust_helper_zswap_pool_enable_ever() };
}

/// Releases a partially initialized backend and the pool allocation.
///
/// # Safety
///
/// The pool must be unpublished and have no remaining references.
#[inline]
unsafe fn discard_backend(pool: *mut ZswapPool) {
    // SAFETY: The helper releases every prepared backend resource.
    unsafe { destroy_backend(pool) };
    // SAFETY: The pool has no remaining references or registered resources.
    unsafe { pool_free(pool) };
}

/// Creates and initializes one zswap pool.
///
/// # Safety
///
/// `compressor` must point to a valid null-terminated string.
#[inline(never)]
#[export]
unsafe extern "C" fn zswap_pool_create(compressor: *mut c_char) -> *mut ZswapPool {
    record(Stage::Create);
    if injected_failure(Stage::Create) || compressor.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: The caller supplies a valid compressor string.
    if !has_pool() && unsafe { compressor_is_empty(compressor) } {
        return core::ptr::null_mut();
    }

    // SAFETY: The helper allocates the retained pool layout.
    let pool = unsafe { pool_alloc() };
    if pool.is_null() {
        return pool;
    }

    record(Stage::Backend);
    if injected_failure(Stage::Backend) {
        // SAFETY: The zeroed pool has no backend resources.
        unsafe { pool_free(pool) };
        return core::ptr::null_mut();
    }
    // SAFETY: The pool is zero initialized and the name is valid.
    let backend = unsafe { prepare_backend(pool, compressor) };
    if backend != ZSWAP_POOL_BACKEND_OK {
        // SAFETY: The helper releases every resource prepared so far.
        unsafe { discard_backend(pool) };
        return core::ptr::null_mut();
    }

    record(Stage::Ref);
    if injected_failure(Stage::Ref) {
        // SAFETY: The backend was fully registered.
        unsafe {
            remove_cpuhp(pool);
            discard_backend(pool);
        }
        return core::ptr::null_mut();
    }
    // SAFETY: The backend is fully registered.
    if unsafe { ref_init(pool) } != 0 {
        // SAFETY: Reference initialization failed and must not be exited.
        unsafe {
            remove_cpuhp(pool);
            discard_backend(pool);
        }
        return core::ptr::null_mut();
    }

    // SAFETY: The pool owns initialized list storage.
    unsafe { init_list(pool) };
    // SAFETY: The pool is fully initialized.
    unsafe { debug_created(pool) };
    enable_ever();
    pool
}

/// Releases all pool resources after reference exit and RCU grace.
///
/// # Safety
///
/// The pool must be off every list, have zero references, and have exited its
/// per-CPU reference.
#[inline(never)]
#[export]
unsafe extern "C" fn zswap_pool_destroy(pool: *mut ZswapPool) {
    if pool.is_null() {
        return;
    }
    // SAFETY: The pool remains allocated until this function returns.
    unsafe { debug_destroying(pool) };
    // SAFETY: The pool backend is registered while the pool is live.
    unsafe { remove_cpuhp(pool) };
    // SAFETY: No CPU-hotplug callback can reach the backend after removal.
    unsafe { destroy_backend(pool) };
    // SAFETY: The final allocation reference is held by this function.
    unsafe { pool_free(pool) };
}

/// Removes an unreferenced pool and publishes its delayed release.
///
/// # Safety
///
/// `reference` must be the embedded callback pointer of a live zswap pool.
#[inline(never)]
#[export]
unsafe extern "C" fn __zswap_pool_empty(reference: *mut PercpuRef) {
    if reference.is_null() {
        return;
    }
    // SAFETY: The caller passes an embedded reference callback.
    let pool = unsafe { from_ref(reference) };
    if pool.is_null() {
        return;
    }

    // SAFETY: The pools list and current selection use this lock.
    unsafe { lock() };
    // SAFETY: The lock is held while the current pool is checked.
    unsafe {
        warn_current(pool);
        list_del_rcu(pool);
        init_release_work(pool);
        schedule_release(pool);
        unlock();
    }
}

/// Completes the RCU and final reference transaction for a dead pool.
///
/// # Safety
///
/// `work_ptr` must identify the embedded release work of an empty pool.
#[inline(never)]
#[export]
unsafe extern "C" fn __zswap_pool_release(work_ptr: *mut WorkStruct) {
    if work_ptr.is_null() {
        return;
    }
    // SAFETY: The caller passes the embedded release-work pointer.
    let pool = unsafe { from_work(work_ptr) };
    if pool.is_null() {
        return;
    }

    // SAFETY: RCU readers that could observe the list entry have completed.
    unsafe { bindings::synchronize_rcu() };
    // SAFETY: No new reference can be acquired from the removed list entry.
    unsafe { warn_nonzero(pool) };
    // SAFETY: The reference has reached its final zero state. Exit it even
    // after a warning to preserve the original cleanup path.
    unsafe { ref_exit(pool) };
    // SAFETY: The pool is off every list and has no references.
    unsafe { zswap_pool_destroy(pool) };
    #[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
    // SAFETY: The test helper records completion after final destruction.
    unsafe {
        bindings::rust_zswap_pool_test_release_done()
    };
}

/// Attempts to acquire a live pool reference.
///
/// # Safety
///
/// `pool` must be protected by RCU or the pools lock while this call runs.
#[export]
unsafe extern "C" fn zswap_pool_tryget(pool: *mut ZswapPool) -> c_int {
    if pool.is_null() {
        return 0;
    }
    // SAFETY: The pool is protected for the duration of the tryget.
    c_int::from(unsafe { ref_tryget(pool) })
}

/// Acquires another reference from one already held by the caller.
///
/// # Safety
///
/// The caller must already own a live reference to `pool`.
#[export]
unsafe extern "C" fn zswap_pool_get(pool: *mut ZswapPool) {
    if !pool.is_null() {
        // SAFETY: The caller owns a live reference.
        unsafe { ref_get(pool) };
    }
}

/// Drops one live pool reference.
///
/// # Safety
///
/// The caller must own one reference to `pool`.
#[export]
unsafe extern "C" fn zswap_pool_put(pool: *mut ZswapPool) {
    if !pool.is_null() {
        // SAFETY: The caller owns one reference.
        unsafe { ref_put(pool) };
    }
}

/// Returns the current pool from the RCU list.
///
/// # Safety
///
/// The caller must hold RCU read protection or the pools lock.
unsafe fn current_lookup() -> *mut ZswapPool {
    // SAFETY: The caller holds RCU read protection or the pools lock.
    let pool = unsafe { first_rcu() };
    if pool.is_null() && has_pool() {
        warn_no_pool();
    }
    pool
}

/// Returns the current pool while the pools lock is held.
///
/// # Safety
///
/// The caller must hold `zswap_pools_lock`.
#[export]
unsafe extern "C" fn zswap_pool_current() -> *mut ZswapPool {
    // SAFETY: The helper verifies the retained lockdep state.
    unsafe { assert_lock() };
    // SAFETY: The lock protects the list head.
    unsafe { current_lookup() }
}

/// Returns the current pool with one acquired reference.
///
/// # Safety
///
/// This entry is called through the C production ABI.
#[export]
unsafe extern "C" fn zswap_pool_current_get() -> *mut ZswapPool {
    // SAFETY: The caller pairs this operation with `rcu_read_unlock`.
    unsafe { bindings::rcu_read_lock() };
    // SAFETY: RCU protects the first list entry.
    let pool = unsafe { current_lookup() };
    // SAFETY: The RCU-protected pool can be tried for a reference.
    let held = if !pool.is_null() && unsafe { ref_tryget(pool) } {
        pool
    } else {
        core::ptr::null_mut()
    };
    // SAFETY: This operation follows `rcu_read_lock`.
    unsafe { bindings::rcu_read_unlock() };
    held
}

/// Finds a pool by compressor name and returns one acquired reference.
///
/// # Safety
///
/// The caller must hold `zswap_pools_lock`.
#[export]
unsafe extern "C" fn zswap_pool_find_get(compressor: *mut c_char) -> *mut ZswapPool {
    if compressor.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: The helper verifies the retained lockdep state.
    unsafe { assert_lock() };
    // SAFETY: The lock protects the list head.
    let mut pool = unsafe { first_rcu() };
    while !pool.is_null() {
        // SAFETY: The pool and compressor strings are live under the lock.
        if unsafe { name_eq(pool, compressor) } && unsafe { ref_tryget(pool) } {
            return pool;
        }
        // SAFETY: The lock also protects each next list entry.
        pool = unsafe { next_rcu(pool) };
    }
    core::ptr::null_mut()
}

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_zswap_pool_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_zswap_pool_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::Relaxed))
}

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_zswap_pool_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_zswap_pool_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_ZSWAP_POOL_STATE_KUNIT_TEST)]
#[no_mangle]
extern "C" fn rust_zswap_pool_test_stage(stage: u32) -> bool {
    if stage as usize >= STAGE_COUNT {
        return false;
    }
    record(match stage {
        bindings::RUST_ZSWAP_POOL_TEST_STAGE_CREATE => Stage::Create,
        bindings::RUST_ZSWAP_POOL_TEST_STAGE_BACKEND => Stage::Backend,
        _ => Stage::Ref,
    });
    inject_index(stage)
}
