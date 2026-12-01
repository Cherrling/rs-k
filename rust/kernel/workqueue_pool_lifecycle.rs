// SPDX-License-Identifier: GPL-2.0-only

//! Native unbound worker-pool lifecycle.
//!
//! Rust directly defines unbound worker-pool acquisition and final release.
//! Rust owns attribute lookup, reuse, NUMA placement, partial-create rollback,
//! reference-count transition, manager acquisition, worker draining, timer
//! synchronization, and RCU handoff.

use crate::bindings;
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
use crate::ffi::c_uint;
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Attrs = bindings::workqueue_attrs;
type Pool = bindings::worker_pool;
type ListHead = bindings::list_head;

#[repr(u32)]
#[derive(Clone, Copy)]
enum Stage {
    GetEntry = 0,
    Hash = 1,
    Reuse = 2,
    Node = 3,
    Alloc = 4,
    Init = 5,
    Attrs = 6,
    AssignId = 7,
    CreateWorker = 8,
    HashAdd = 9,
    GetComplete = 10,
    PutEntry = 11,
    Ref = 12,
    Sanity = 13,
    Unhash = 14,
    Manager = 15,
    DrainWorker = 16,
    Detach = 17,
    Reap = 18,
    Timers = 19,
    Rcu = 20,
}

#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
const STAGE_COUNT: usize = 21;
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);

fn record(stage: Stage) {
    #[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
    {
        COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(stage: Stage) -> bool {
    #[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(
                stage as u32,
                NO_FAILURE,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST))]
    let _ = stage;
    false
}

/// Resets native worker-pool lifecycle counters and failure selection.
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_pool_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native worker-pool lifecycle stage counter.
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_pool_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected worker-pool lifecycle failures.
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_pool_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one worker-pool lifecycle stage for the next injected failure.
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
#[export]
extern "C" fn rust_workqueue_pool_test_fail_next(stage: c_uint) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

/// Defines the production unbound worker-pool acquisition state machine.
///
/// # Safety
///
/// `attrs` must remain valid while `wq_pool_mutex` is held. The caller must
/// hold `wq_pool_mutex` and have completed worker-pool subsystem startup.
#[export]
unsafe extern "C" fn rust_workqueue_get_unbound_pool(attrs: *const Attrs) -> *mut Pool {
    // SAFETY: The caller must hold wq_pool_mutex.
    unsafe { bindings::rust_helper_workqueue_pool_assert_locked() };
    record(Stage::GetEntry);
    if inject_failure(Stage::GetEntry) {
        return core::ptr::null_mut();
    }

    // SAFETY: The caller holds wq_pool_mutex and supplies valid attributes.
    let hash = unsafe { bindings::rust_helper_workqueue_attrs_hash(attrs) };
    record(Stage::Hash);
    if inject_failure(Stage::Hash) {
        return core::ptr::null_mut();
    }

    // SAFETY: Hash lookup is serialized by wq_pool_mutex.
    let pool = unsafe { bindings::rust_helper_workqueue_find_unbound_pool(attrs, hash) };
    if !pool.is_null() {
        // SAFETY: The matched pool is live under wq_pool_mutex.
        unsafe { bindings::rust_helper_workqueue_pool_get_ref(pool) };
        record(Stage::Reuse);
        record(Stage::GetComplete);
        return pool;
    }

    // SAFETY: The caller holds wq_pool_mutex and supplies stable attributes.
    unsafe { create_unbound_pool(attrs, hash) }
}

/// Creates one new unbound worker pool without an attribute-hash lookup.
///
/// # Safety
///
/// `attrs` must remain valid while `wq_pool_mutex` is held. The caller must
/// hold `wq_pool_mutex`.
#[cfg(CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST)]
#[export]
unsafe extern "C" fn rust_workqueue_pool_test_create(attrs: *const Attrs) -> *mut Pool {
    // SAFETY: The caller must hold wq_pool_mutex.
    unsafe { bindings::rust_helper_workqueue_pool_assert_locked() };
    // SAFETY: The caller supplies stable attributes under wq_pool_mutex.
    let hash = unsafe { bindings::rust_helper_workqueue_attrs_hash(attrs) };
    // SAFETY: The test caller holds wq_pool_mutex and supplies stable attributes.
    unsafe { create_unbound_pool(attrs, hash) }
}

/// Creates, initializes, publishes, and on failure rolls back one new pool.
///
/// # Safety
///
/// `attrs` must remain valid while `wq_pool_mutex` is held. The caller must
/// hold `wq_pool_mutex`.
unsafe fn create_unbound_pool(attrs: *const Attrs, hash: u32) -> *mut Pool {
    // SAFETY: The attribute topology is stable under wq_pool_mutex.
    let node = unsafe { bindings::rust_helper_workqueue_attrs_node(attrs) };
    record(Stage::Node);
    if inject_failure(Stage::Node) {
        return core::ptr::null_mut();
    }

    if inject_failure(Stage::Alloc) {
        record(Stage::Alloc);
        return core::ptr::null_mut();
    }
    // SAFETY: The allocator returns an uninitialized pool or NULL.
    let pool = unsafe { bindings::rust_helper_workqueue_alloc_pool(node) };
    record(Stage::Alloc);
    if pool.is_null() {
        return core::ptr::null_mut();
    }

    // SAFETY: `pool` is uninitialized storage owned by this transition.
    if unsafe { bindings::rust_helper_workqueue_init_pool(pool, node) } < 0 {
        // SAFETY: Initialization is safe to roll back through the normal put.
        unsafe { rust_workqueue_put_unbound_pool(pool) };
        return core::ptr::null_mut();
    }
    record(Stage::Init);
    if inject_failure(Stage::Init) {
        // SAFETY: The initialized pool uses the normal rollback path.
        unsafe { rust_workqueue_put_unbound_pool(pool) };
        return core::ptr::null_mut();
    }

    // SAFETY: The pool has initialized attributes and remains private.
    unsafe { bindings::rust_helper_workqueue_copy_attrs(pool, attrs) };
    record(Stage::Attrs);
    if inject_failure(Stage::Attrs) {
        // SAFETY: The initialized pool uses the normal rollback path.
        unsafe { rust_workqueue_put_unbound_pool(pool) };
        return core::ptr::null_mut();
    }

    // SAFETY: The initialized pool has a live worker ID allocator.
    if unsafe { bindings::rust_helper_workqueue_assign_id(pool) } < 0 {
        // SAFETY: A partially created pool uses the normal rollback path.
        unsafe { rust_workqueue_put_unbound_pool(pool) };
        return core::ptr::null_mut();
    }
    record(Stage::AssignId);
    if inject_failure(Stage::AssignId) {
        // SAFETY: Roll back the initialized pool and assigned ID.
        unsafe { rust_workqueue_put_unbound_pool(pool) };
        return core::ptr::null_mut();
    }

    // SAFETY: The pool is initialized and online state is protected by the
    // caller's workqueue pool mutex.
    if unsafe { bindings::rust_helper_workqueue_online() } {
        record(Stage::CreateWorker);
        // SAFETY: The initialized pool and caller's mutex permit worker creation.
        let worker_ok = !inject_failure(Stage::CreateWorker)
            && unsafe { bindings::rust_helper_workqueue_create_worker(pool) };
        if !worker_ok {
            // SAFETY: Roll back the assigned ID and initialized pool.
            unsafe { rust_workqueue_put_unbound_pool(pool) };
            return core::ptr::null_mut();
        }
    }
    if inject_failure(Stage::HashAdd) {
        // SAFETY: The pool is private and uses the normal rollback path.
        unsafe { rust_workqueue_put_unbound_pool(pool) };
        return core::ptr::null_mut();
    }

    // SAFETY: The new pool is fully initialized and not yet discoverable.
    unsafe { bindings::rust_helper_workqueue_hash_pool(pool, hash) };
    record(Stage::HashAdd);
    record(Stage::GetComplete);
    pool
}

/// Defines the production unbound worker-pool release state machine.
///
/// # Safety
///
/// `pool` must have been initialized by the unbound-pool create path or be
/// safely releasable after partial initialization. The caller must hold
/// `wq_pool_mutex`.
#[export]
unsafe extern "C" fn rust_workqueue_put_unbound_pool(pool: *mut Pool) {
    // SAFETY: The caller must hold wq_pool_mutex.
    unsafe { bindings::rust_helper_workqueue_pool_assert_locked() };
    record(Stage::PutEntry);

    // SAFETY: wq_pool_mutex serializes unbound-pool reference updates.
    if !unsafe { bindings::rust_helper_workqueue_pool_put_ref(pool) } {
        return;
    }
    record(Stage::Ref);

    // SAFETY: The pool is initialized and still owned by lifecycle code.
    if !unsafe { bindings::rust_helper_workqueue_pool_can_destroy(pool) } {
        return;
    }
    record(Stage::Sanity);

    // SAFETY: The pool is no longer discoverable after its last reference.
    unsafe { bindings::rust_helper_workqueue_unhash_pool(pool) };
    record(Stage::Unhash);

    loop {
        // SAFETY: A manager wakeup is serialized by the global manager wait.
        unsafe { bindings::rust_helper_workqueue_wait_for_manager(pool) };
        // SAFETY: The helper either acquires both lifecycle locks or releases
        // them before returning false.
        if unsafe { bindings::rust_helper_workqueue_try_acquire_manager(pool) } {
            break;
        }
    }
    record(Stage::Manager);

    let mut cull = MaybeUninit::<ListHead>::uninit();
    // SAFETY: cull_list points to local storage owned by this transition.
    unsafe { bindings::rust_helper_workqueue_cull_init(cull.as_mut_ptr()) };

    // SAFETY: The manager holds pool->lock and wq_pool_attach_mutex.
    while unsafe { bindings::rust_helper_workqueue_steal_idle_worker(pool, cull.as_mut_ptr()) } {
        record(Stage::DrainWorker);
    }
    // SAFETY: The helper validates counts and releases pool->lock.
    unsafe { bindings::rust_helper_workqueue_finish_worker_drain(pool) };

    // SAFETY: The attach mutex is held and cull owns all dying workers.
    unsafe { bindings::rust_helper_workqueue_detach_workers(cull.as_mut_ptr()) };
    record(Stage::Detach);
    // SAFETY: Release the attach mutex held by manager acquisition.
    unsafe { bindings::rust_helper_workqueue_unlock_attach() };
    // SAFETY: Dying workers are detached and can now be stopped and freed.
    unsafe { bindings::rust_helper_workqueue_reap_workers(cull.as_mut_ptr()) };
    record(Stage::Reap);

    // SAFETY: All workers are gone, so timers and queued cleanup can stop.
    unsafe { bindings::rust_helper_workqueue_sync_pool_timers(pool) };
    record(Stage::Timers);

    // SAFETY: The pool remains valid until the RCU callback releases it.
    unsafe { bindings::rust_helper_workqueue_rcu_free_pool(pool) };
    record(Stage::Rcu);
}
