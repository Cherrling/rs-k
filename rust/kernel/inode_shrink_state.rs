// SPDX-License-Identifier: GPL-2.0-only

//! Native inode cache shrink state.
//!
//! Rust owns superblock shrinker admission, cache scanning ratios, dentry,
//! inode, and filesystem-cache phase order, superblock locking, cache counts,
//! and superblock inode eviction traversal and rescheduling. C retains list,
//! lock, LRU, page-cache, callback, reference, disposal, and complete
//! fallback boundaries.

#![allow(clippy::missing_safety_doc)]
#![allow(clippy::undocumented_unsafe_blocks)]

use crate::bindings;
use crate::ffi::{c_long, c_uint, c_ulong};
use core::mem::MaybeUninit;
use macros::export;

#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type ListHead = bindings::list_head;
type Shrinker = bindings::shrinker;
type ShrinkControl = bindings::shrink_control;
type SuperBlock = bindings::super_block;

const I_NEW: c_uint = bindings::inode_state_flags_enum_I_NEW as c_uint;
const I_WILL_FREE: c_uint = bindings::inode_state_flags_enum_I_WILL_FREE as c_uint;
const I_FREEING: c_uint = bindings::inode_state_flags_enum_I_FREEING as c_uint;
const EVICT_SKIP_STATES: c_uint = I_NEW | I_FREEING | I_WILL_FREE;

const SHRINK_STOP: c_ulong = c_ulong::MAX;
const SHRINK_EMPTY: c_ulong = c_ulong::MAX - 1;

const STAGE_ENTRY: u32 = bindings::RUST_INODE_SHRINK_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_INODE_SHRINK_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_INODE_SHRINK_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_INODE_SHRINK_TEST_STAGE_COMPLETE;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    CacheCount = bindings::RUST_INODE_SHRINK_TEST_ENTRY_CACHE_COUNT,
    CacheScan = bindings::RUST_INODE_SHRINK_TEST_ENTRY_CACHE_SCAN,
    EvictInodes = bindings::RUST_INODE_SHRINK_TEST_ENTRY_EVICT_INODES,
}

#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_INODE_SHRINK_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: Reading the current task address is valid in task context.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !capture_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !capture_matches()
        || FAIL_TASK.load(Ordering::Relaxed) != current_task_address()
        || FAIL_ENTRY.load(Ordering::Acquire) != entry as u32
    {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: u32) -> bool {
    false
}

fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

fn admit(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    if fail_point(entry, STAGE_ENTRY) {
        rollback(entry);
        return false;
    }
    true
}

fn progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    if fail_point(entry, STAGE_PROGRESS) {
        rollback(entry);
        return false;
    }
    true
}

fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

/// Resets all KUnit state.
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_inode_shrink_test_reset() {
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    CAPTURE_TASK.store(0, Ordering::Relaxed);
    CAPTURE_ISOLATED.store(true, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
}

/// Selects task isolation and capture state for the KUnit harness.
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_inode_shrink_test_scope(isolated: bool) {
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
}

/// Starts or stops records for the current KUnit task.
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_inode_shrink_test_capture(active: bool) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

/// Arms one entry and stage failure for the current KUnit task.
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_inode_shrink_test_fail_next(entry: u32, stage: u32) {
    CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

/// Returns the number of consumed injected failures.
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_inode_shrink_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

/// Returns one entry and stage counter.
#[cfg(CONFIG_INODE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_inode_shrink_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry as usize > ENTRY_COUNT || stage as usize >= STAGE_COUNT {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

/// Counts all cache objects for one superblock without locking it.
///
/// # Safety
///
/// `shrink` must belong to a live superblock and `sc` must be valid.
#[export]
unsafe extern "C" fn super_cache_count(shrink: *mut Shrinker, sc: *mut ShrinkControl) -> c_ulong {
    let entry = Entry::CacheCount;
    if !admit(entry) || !progress(entry) {
        return 0;
    }
    if shrink.is_null() || sc.is_null() {
        rollback(entry);
        return 0;
    }

    // SAFETY: The shrinker is live and owns its private superblock pointer.
    let superblock = unsafe { bindings::rust_helper_inode_shrink_super(shrink) };
    if superblock.is_null() {
        rollback(entry);
        return 0;
    }
    // SAFETY: The superblock remains live through the shrinker reference.
    if !unsafe { bindings::rust_helper_inode_shrink_born(superblock) } {
        complete(entry);
        return 0;
    }
    // SAFETY: This barrier pairs with superblock publication.
    unsafe { bindings::rust_helper_inode_shrink_read_barrier() };

    let mut total_objects: c_long = 0;
    // SAFETY: The callback table and shrinker control are valid.
    if unsafe { bindings::rust_helper_inode_shrink_has_nr_cached_objects(superblock) } {
        // SAFETY: A filesystem count callback exists.
        total_objects =
            unsafe { bindings::rust_helper_inode_shrink_nr_cached_objects(superblock, sc) };
    }
    // SAFETY: The superblock LRUs remain live through the shrinker reference.
    total_objects += unsafe { bindings::rust_helper_inode_shrink_dentry_count(superblock, sc) };
    // SAFETY: The superblock LRUs remain live through the shrinker reference.
    total_objects += unsafe { bindings::rust_helper_inode_shrink_inode_count(superblock, sc) };

    if total_objects == 0 {
        complete(entry);
        return SHRINK_EMPTY;
    }

    // SAFETY: The kernel cache pressure primitives are initialized.
    let result = unsafe { bindings::rust_helper_inode_shrink_pressure_ratio(total_objects) };
    complete(entry);
    result
}

/// Scans the dentry, inode, and filesystem caches for one superblock.
///
/// # Safety
///
/// `shrink` must belong to a live superblock and `sc` must be valid.
#[export]
unsafe extern "C" fn super_cache_scan(shrink: *mut Shrinker, sc: *mut ShrinkControl) -> c_ulong {
    let entry = Entry::CacheScan;
    if !admit(entry) || !progress(entry) {
        return SHRINK_STOP;
    }
    if shrink.is_null() || sc.is_null() {
        rollback(entry);
        return SHRINK_STOP;
    }

    // SAFETY: The shrinker is live and owns its private superblock pointer.
    let superblock = unsafe { bindings::rust_helper_inode_shrink_super(shrink) };
    if superblock.is_null() {
        rollback(entry);
        return SHRINK_STOP;
    }
    // SAFETY: The shrinker control is valid for this call.
    if !unsafe { bindings::rust_helper_inode_shrink_reclaim_allowed(sc) } {
        complete(entry);
        return SHRINK_STOP;
    }
    // SAFETY: The superblock remains live through the shrinker reference.
    if !unsafe { bindings::rust_helper_inode_shrink_trylock_shared(superblock) } {
        complete(entry);
        return SHRINK_STOP;
    }

    let mut fs_objects: c_long = 0;
    // SAFETY: The filesystem callback table and shrinker control are valid.
    if unsafe { bindings::rust_helper_inode_shrink_has_nr_cached_objects(superblock) } {
        // SAFETY: A filesystem count callback exists.
        fs_objects =
            unsafe { bindings::rust_helper_inode_shrink_nr_cached_objects(superblock, sc) };
    }
    // SAFETY: The superblock LRUs are live under the shared lock.
    let mut dentries = unsafe { bindings::rust_helper_inode_shrink_dentry_count(superblock, sc) };
    // SAFETY: The superblock LRUs are live under the shared lock.
    let mut inodes = unsafe { bindings::rust_helper_inode_shrink_inode_count(superblock, sc) };
    let mut total_objects = dentries + inodes + fs_objects;
    if total_objects == 0 {
        total_objects = 1;
    }

    // SAFETY: The shrinker control is live for this scan.
    let nr_to_scan = unsafe { bindings::rust_helper_inode_shrink_nr_to_scan(sc) };
    // SAFETY: The arithmetic helper preserves the original mult_frac contract.
    dentries =
        unsafe { bindings::rust_helper_inode_shrink_share(nr_to_scan, dentries, total_objects) }
            as c_long;
    // SAFETY: The arithmetic helper preserves the original mult_frac contract.
    inodes = unsafe { bindings::rust_helper_inode_shrink_share(nr_to_scan, inodes, total_objects) }
        as c_long;
    // SAFETY: The arithmetic helper preserves the original mult_frac contract.
    fs_objects =
        unsafe { bindings::rust_helper_inode_shrink_share(nr_to_scan, fs_objects, total_objects) }
            as c_long;

    // SAFETY: The shared superblock lock is held during all cache scans.
    unsafe {
        bindings::rust_helper_inode_shrink_set_nr_to_scan(sc, (dentries as c_ulong).wrapping_add(1))
    };
    // SAFETY: The shared lock keeps the superblock and dentry cache live.
    let mut freed = unsafe { bindings::rust_helper_inode_shrink_scan_dcache(superblock, sc) };
    // SAFETY: The shared lock keeps the superblock and inode cache live.
    unsafe {
        bindings::rust_helper_inode_shrink_set_nr_to_scan(sc, (inodes as c_ulong).wrapping_add(1))
    };
    // SAFETY: The shared lock keeps the superblock and inode cache live.
    freed += unsafe { bindings::rust_helper_inode_shrink_scan_icache(superblock, sc) };

    if fs_objects != 0 {
        // SAFETY: A nonzero count callback result requires the matching free
        // callback under the original superblock shrinker contract.
        unsafe {
            bindings::rust_helper_inode_shrink_set_nr_to_scan(
                sc,
                (fs_objects as c_ulong).wrapping_add(1),
            );
            freed += bindings::rust_helper_inode_shrink_free_cached_objects(superblock, sc);
        }
    }

    // SAFETY: This path acquired the shared superblock lock above.
    unsafe { bindings::rust_helper_inode_shrink_unlock_shared(superblock) };
    complete(entry);
    freed as c_ulong
}

/// Evicts every unreferenced inode while retaining traversal progress.
///
/// # Safety
///
/// `sb` must be a live superblock in shutdown and not held on `s_inode_list_lock`.
#[export]
unsafe extern "C" fn evict_inodes(sb: *mut SuperBlock) {
    let entry = Entry::EvictInodes;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if sb.is_null() {
        rollback(entry);
        return;
    }

    let mut dispose = MaybeUninit::<ListHead>::uninit();
    // SAFETY: The uninitialized storage can hold one list head.
    unsafe { bindings::rust_helper_inode_list_init(dispose.as_mut_ptr()) };
    let dispose = dispose.as_mut_ptr();

    // SAFETY: The caller supplies a live superblock and does not hold the lock.
    unsafe { bindings::rust_helper_inode_shrink_lock_sb_inodes(sb) };
    // SAFETY: The superblock inode list lock is held.
    let mut inode = unsafe { bindings::rust_helper_inode_shrink_first_sb_inode(sb) };

    while !inode.is_null() {
        // SAFETY: The inode is linked from the locked superblock list.
        if unsafe { bindings::rust_helper_inode_count_read_once(inode) } == 0 {
            // SAFETY: The superblock list lock keeps the inode live.
            unsafe { bindings::rust_helper_inode_lock(inode) };
            // SAFETY: This path holds `i_lock`.
            let count = unsafe { bindings::rust_helper_inode_count_read(inode) };
            // SAFETY: This path holds `i_lock`.
            let state = unsafe { bindings::rust_helper_inode_state_read(inode) };
            if count == 0 && state & EVICT_SKIP_STATES == 0 {
                // SAFETY: This path holds `i_lock` and owns the final ref.
                unsafe { bindings::rust_helper_inode_state_set(inode, I_FREEING) };
                // SAFETY: This path holds `i_lock`; inode lifecycle owns LRU removal.
                unsafe { bindings::rust_inode_lru_list_del(inode) };
                // SAFETY: It releases the `i_lock` acquired above.
                unsafe { bindings::rust_helper_inode_unlock(inode) };

                // SAFETY: The inode remains on the superblock list while the
                // list lock is released, preserving the walk cursor.
                if unsafe { bindings::rust_helper_inode_shrink_need_resched() } {
                    // SAFETY: This path owns the superblock list lock.
                    unsafe { bindings::rust_helper_inode_shrink_unlock_sb_inodes(sb) };
                    // SAFETY: Rescheduling is permitted after dropping the lock.
                    unsafe { bindings::rust_helper_inode_cond_resched() };
                    // SAFETY: The private list owns isolated inodes.
                    unsafe { bindings::rust_inode_dispose_list(dispose) };
                    // SAFETY: Traversal resumes from the current inode.
                    unsafe { bindings::rust_helper_inode_shrink_lock_sb_inodes(sb) };
                }
                // SAFETY: The current inode stays live on the superblock list.
                unsafe { bindings::rust_helper_inode_shrink_dispose_add(inode, dispose) };
            } else {
                // SAFETY: It releases the `i_lock` acquired above.
                unsafe { bindings::rust_helper_inode_unlock(inode) };
            }
        }

        // SAFETY: The superblock list lock is held and the current inode
        // retains its list node across any rescheduling handoff.
        inode = unsafe { bindings::rust_helper_inode_shrink_next_sb_inode(inode) };
    }

    // SAFETY: This path acquired the superblock list lock.
    unsafe { bindings::rust_helper_inode_shrink_unlock_sb_inodes(sb) };
    // SAFETY: The private list contains inodes marked `I_FREEING`.
    unsafe { bindings::rust_inode_dispose_list(dispose) };
    complete(entry);
}
