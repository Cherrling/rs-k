// SPDX-License-Identifier: GPL-2.0-only

//! Native cgroup task exit sequence.
//!
//! Rust defines the task exit, dead, release, and free entries. It owns
//! controller callback ordering, synchronous or PREEMPT_RT deferred dead
//! handling, css-set detachment, dying-leader publication, and final css-set
//! release. C helpers retain masks, callback tables, css-set locks, list
//! operations, scheduler queries, and the lazy IRQ-work queue.

use crate::bindings;
use macros::export;

#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Task = bindings::task_struct;

#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static EXIT_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static EXIT_CALLBACK_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static DEAD_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static DEFERRED_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static DEAD_SYNC_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static DYING_PUBLISHED_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static RELEASE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static RELEASE_CALLBACK_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static FREE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
static FREE_LIST_COUNT: AtomicU32 = AtomicU32::new(0);

macro_rules! test_counter {
    ($name:ident, $counter:ident) => {
        /// Returns one native cgroup exit counter.
        #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
        #[export]
        extern "C" fn $name() -> u32 {
            $counter.load(Ordering::Acquire)
        }
    };
}

test_counter!(rust_cgroup_exit_test_exit_count, EXIT_COUNT);
test_counter!(
    rust_cgroup_exit_test_exit_callback_count,
    EXIT_CALLBACK_COUNT
);
test_counter!(rust_cgroup_exit_test_dead_count, DEAD_COUNT);
test_counter!(rust_cgroup_exit_test_deferred_count, DEFERRED_COUNT);
test_counter!(rust_cgroup_exit_test_dead_sync_count, DEAD_SYNC_COUNT);
test_counter!(
    rust_cgroup_exit_test_dying_published_count,
    DYING_PUBLISHED_COUNT
);
test_counter!(rust_cgroup_exit_test_release_count, RELEASE_COUNT);
test_counter!(
    rust_cgroup_exit_test_release_callback_count,
    RELEASE_CALLBACK_COUNT
);
test_counter!(rust_cgroup_exit_test_free_count, FREE_COUNT);
test_counter!(rust_cgroup_exit_test_free_list_count, FREE_LIST_COUNT);

/// Runs the exit callbacks selected by the current callback mask.
///
/// # Safety
///
/// `task` must be the current task entering cgroup exit. Subsystem exit
/// callbacks must accept a live task in the original exit context.
unsafe fn run_exit_callbacks(task: *mut Task) {
    // SAFETY: Subsystem registration publishes the exit callback mask.
    let mut mask = unsafe { bindings::rust_helper_cgroup_exit_mask() };

    while mask != 0 {
        let ssid = mask.trailing_zeros();
        mask &= mask - 1;
        // SAFETY: The mask is built from registered subsystem IDs.
        let ss = unsafe { bindings::rust_helper_cgroup_subsys(ssid) };
        if ss.is_null() {
            continue;
        }
        // SAFETY: The subsystem remains registered for the kernel lifetime.
        if let Some(callback) = unsafe { (*ss).exit } {
            // SAFETY: The mask selected this callback for the exiting task.
            unsafe { callback(task) };
            #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
            EXIT_CALLBACK_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Runs the release callbacks selected by the current callback mask.
///
/// # Safety
///
/// `task` must be a dead task in the original cgroup release context.
unsafe fn run_release_callbacks(task: *mut Task) {
    // SAFETY: Subsystem registration publishes the release callback mask.
    let mut mask = unsafe { bindings::rust_helper_cgroup_release_mask() };

    while mask != 0 {
        let ssid = mask.trailing_zeros();
        mask &= mask - 1;
        // SAFETY: The mask is built from registered subsystem IDs.
        let ss = unsafe { bindings::rust_helper_cgroup_subsys(ssid) };
        if ss.is_null() {
            continue;
        }
        // SAFETY: The subsystem remains registered for the kernel lifetime.
        if let Some(callback) = unsafe { (*ss).release } {
            // SAFETY: The mask selected this callback for the dead task.
            unsafe { callback(task) };
            #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
            RELEASE_CALLBACK_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Performs the synchronous cgroup dead transition.
///
/// # Safety
///
/// `task` must have completed its final scheduler switch or be drained from
/// the PREEMPT_RT deferred list. The caller must own the corresponding task
/// reference until this function returns.
unsafe fn run_dead_sync(task: *mut Task) {
    #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
    DEAD_SYNC_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: This helper retains the original css-set lock region.
    let flags = unsafe { bindings::rust_helper_cgroup_dead_lock() };
    // SAFETY: The original invariant requires a linked cgroup task.
    unsafe { bindings::rust_helper_cgroup_dead_list_empty(task) };

    // SAFETY: The task remains live under the css-set lock.
    let cset = unsafe { bindings::rust_helper_cgroup_task_css_set(task) };
    // SAFETY: The lock protects movement from live to dead task lists.
    unsafe { bindings::rust_helper_cgroup_css_set_move_task(task, cset) };
    // SAFETY: The lock protects the css-set task count.
    unsafe { bindings::rust_helper_cgroup_css_set_dec_tasks(cset) };

    // SAFETY: The task and signal remain live under the css-set lock.
    let leader = unsafe { bindings::rust_helper_cgroup_thread_group_leader(task) };
    // SAFETY: The task and signal remain live under the css-set lock.
    let live = unsafe { bindings::rust_helper_cgroup_signal_live(task) };
    if leader && live {
        // SAFETY: The lock protects the dying-task list.
        unsafe { bindings::rust_helper_cgroup_add_dying(task, cset) };
        #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
        DYING_PUBLISHED_COUNT.fetch_add(1, Ordering::Relaxed);
    }

    // SAFETY: The scheduler state remains queryable for the dead task.
    if unsafe { bindings::rust_helper_cgroup_dl_task(task) } {
        // SAFETY: The lock protects deadline cgroup accounting.
        unsafe { bindings::rust_helper_cgroup_dec_dl_tasks(task) };
    }
    // SAFETY: This preserves the original frozen-task diagnostic.
    unsafe { bindings::rust_helper_cgroup_warn_frozen(task) };

    // SAFETY: The task flags and default cgroup remain live under the lock.
    let kthread = unsafe { bindings::rust_helper_cgroup_is_kthread(task) };
    // SAFETY: The task default cgroup remains live under the lock.
    let frozen = unsafe { bindings::rust_helper_cgroup_default_frozen(task) };
    if !kthread && frozen {
        // SAFETY: The css-set lock serializes task removal and freeze updates.
        unsafe { bindings::rust_helper_cgroup_update_frozen(task) };
    }

    // SAFETY: This releases the helper's saved css-set interrupt state.
    unsafe { bindings::rust_helper_cgroup_dead_unlock(flags) };
}

/// Removes a task from cgroup exit, dead, release, or free state.
///
/// # Safety
///
/// `task` must be the current task entering cgroup exit.
#[export]
unsafe extern "C" fn cgroup_task_exit(task: *mut Task) {
    #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
    EXIT_COUNT.fetch_add(1, Ordering::Relaxed);
    // SAFETY: The production exit path supplies a live current task.
    unsafe { run_exit_callbacks(task) };
}

/// Completes the cgroup dead transition for one task.
///
/// # Safety
///
/// `task` must have completed its final scheduler switch and remain live until
/// this call returns.
#[export]
unsafe extern "C" fn cgroup_task_dead(task: *mut Task) {
    #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
    DEAD_COUNT.fetch_add(1, Ordering::Relaxed);

    #[cfg(CONFIG_PREEMPT_RT)]
    {
        // SAFETY: The deferred path owns one task reference while queued.
        unsafe { bindings::rust_helper_cgroup_get_task(task) };
        // SAFETY: The current CPU owns the deferred llists.
        unsafe { bindings::rust_helper_cgroup_dead_enqueue(task) };
        // SAFETY: The lazy IRQ work drains the selected CPU list.
        unsafe { bindings::rust_helper_cgroup_dead_queue() };
        #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
        DEFERRED_COUNT.fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_PREEMPT_RT))]
    // SAFETY: Non-RT finish-task-switch context accepts the css-set lock.
    unsafe {
        run_dead_sync(task)
    }
}

/// Drains one PREEMPT_RT deferred cgroup dead entry.
///
/// # Safety
///
/// The C lazy IRQ-work drainer must own one task reference and pass a task
/// removed from its per-CPU deferred list.
#[export]
unsafe extern "C" fn rust_cgroup_task_dead_sync(task: *mut Task) {
    // SAFETY: The caller upholds the deferred dead requirements.
    unsafe { run_dead_sync(task) };
}

/// Runs cgroup release callbacks for a dead task.
///
/// # Safety
///
/// `task` must satisfy the original cgroup release context.
#[export]
unsafe extern "C" fn cgroup_task_release(task: *mut Task) {
    #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
    RELEASE_COUNT.fetch_add(1, Ordering::Relaxed);
    // SAFETY: The caller supplies a dead task in release context.
    unsafe { run_release_callbacks(task) };
}

/// Releases the task's final cgroup css-set reference.
///
/// # Safety
///
/// `task` must have zero task references and satisfy the original final
/// cgroup task-free context.
#[export]
unsafe extern "C" fn cgroup_task_free(task: *mut Task) {
    #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
    FREE_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: The task remains live until its css-set reference is released.
    let cset = unsafe { bindings::rust_helper_cgroup_task_css_set(task) };
    // SAFETY: The helper queries the final task's cgroup list.
    if unsafe { bindings::rust_helper_cgroup_free_list_empty(task) } {
        // SAFETY: No list iterator can observe this task.
    } else {
        // SAFETY: The css-set lock protects task iteration and list removal.
        unsafe { bindings::rust_helper_cgroup_free_lock() };
        // SAFETY: The lock protects all active css-task iterators.
        unsafe { bindings::rust_helper_cgroup_free_skip_task_iters(task) };
        // SAFETY: The lock protects the linked cgroup list node.
        unsafe { bindings::rust_helper_cgroup_free_list_del(task) };
        // SAFETY: This releases the free-path css-set lock.
        unsafe { bindings::rust_helper_cgroup_free_unlock() };
        #[cfg(CONFIG_CGROUP_EXIT_SEQUENCE_KUNIT_TEST)]
        FREE_LIST_COUNT.fetch_add(1, Ordering::Relaxed);
    }

    // SAFETY: This consumes the task's final css-set reference.
    unsafe { bindings::rust_helper_cgroup_put_css_set(cset) };
}
