// SPDX-License-Identifier: GPL-2.0-only

//! Native dcache shrink state.
//!
//! Rust directly defines superblock LRU shrinking, parent-tree collection,
//! eviction waiting, unmount teardown, and invalidation ordering. C retains
//! dentry-tree traversal, locks, RCU, intrusive lists, mount detachment,
//! unlock-on-kill, reference-drop primitives, and diagnostics.

use crate::bindings;
use core::{
    ffi::{c_int, c_void},
    mem::MaybeUninit,
    ptr,
};
use macros::export;

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type Dentry = bindings::dentry;
type ListHead = bindings::list_head;
type SuperBlock = bindings::super_block;
type Waiter = bindings::completion_list;

const WALK_CONTINUE: c_int = 0;
const WALK_QUIT: c_int = 1;
const WALK_NORETRY: c_int = 2;

const DCACHE_PERSISTENT: u32 = bindings::dentry_flags_DCACHE_PERSISTENT;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    SbEntry = 0,
    SbWalk = 1,
    SbShrinkList = 2,
    ParentEntry = 3,
    FirstCollect = 4,
    FirstDispose = 5,
    Resched = 6,
    SecondCollect = 7,
    Victim = 8,
    VictimWait = 9,
    VictimKill = 10,
    UmountEntry = 11,
    RootDetach = 12,
    SecondaryRoot = 13,
    SecondaryLock = 14,
    SecondaryWait = 15,
    InvalidateEntry = 16,
    InvalidateUnhashed = 17,
    InvalidateDrop = 18,
    InvalidateNegative = 19,
    InvalidateParent = 20,
    InvalidateVictim = 21,
    InvalidateDetach = 22,
    InvalidateFinal = 23,
}

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 24;
#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
static TEST_TASK: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn record(stage: Stage) {
    #[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
    {
        // SAFETY: This test-only observation reads the current task pointer.
        let current = unsafe { bindings::get_current() } as usize;
        if TEST_TASK.load(Ordering::Acquire) == current {
            STAGE_COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
        }
    }

    #[cfg(not(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST))]
    let _ = stage;
}

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
fn injected_failure(stage: Stage) -> bool {
    // SAFETY: This test-only control reads the current task pointer.
    let current = unsafe { bindings::get_current() } as usize;
    if TEST_TASK.load(Ordering::Acquire) != current {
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
        FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
        true
    } else {
        false
    }
}

#[cfg(not(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST))]
#[inline]
fn injected_failure(_stage: Stage) -> bool {
    false
}

fn init_list(head: *mut ListHead) {
    // SAFETY: The caller supplies writable storage for one list head.
    unsafe { bindings::rust_helper_dcache_shrink_list_init(head) };
}

fn list_empty(head: *const ListHead) -> bool {
    // SAFETY: The caller supplies an initialized list head.
    unsafe { bindings::rust_helper_dcache_shrink_list_empty(head) }
}

fn need_resched() -> bool {
    // SAFETY: This helper has no caller preconditions.
    unsafe { bindings::rust_helper_dcache_shrink_need_resched() }
}

fn cond_resched() {
    // SAFETY: This helper has no caller preconditions.
    unsafe { bindings::rust_helper_dcache_shrink_cond_resched() };
}

fn flags(dentry: *mut Dentry) -> u32 {
    // SAFETY: The caller guarantees a live dentry.
    unsafe { bindings::rust_helper_dentry_flags(dentry) }
}

fn count(dentry: *mut Dentry) -> c_int {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dentry_count(dentry) }
}

fn lock(dentry: *mut Dentry) {
    // SAFETY: The caller guarantees a live dentry and lock order.
    unsafe { bindings::rust_helper_dentry_lock(dentry) };
}

fn unlock(dentry: *mut Dentry) {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dentry_unlock(dentry) };
}

fn lockref_dead(dentry: *mut Dentry) -> bool {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dcache_shrink_lockref_dead(dentry) }
}

fn dead_or_zero(dentry: *mut Dentry) -> bool {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dentry_dead_or_zero(dentry) }
}

fn no_inode(dentry: *mut Dentry) -> bool {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dcache_shrink_no_inode(dentry) }
}

fn unhashed(dentry: *mut Dentry) -> bool {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dentry_unhashed(dentry) }
}

fn drop_dentry(dentry: *mut Dentry) {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dentry_drop(dentry) };
}

fn move_to_shrink_list(dentry: *mut Dentry, list: *mut ListHead) -> bool {
    // SAFETY: The caller holds `d_lock` and owns the private list.
    unsafe { bindings::__move_to_shrink_list(dentry, list) }
}

fn shrink_dentry_list(list: *mut ListHead) {
    // SAFETY: The caller owns the private shrink list.
    unsafe { bindings::shrink_dentry_list(list) };
}

fn shrink_kill(dentry: *mut Dentry) {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_dentry_shrink_kill(dentry) };
}

fn walk(
    parent: *mut Dentry,
    data: *mut c_void,
    enter: unsafe extern "C" fn(*mut c_void, *mut Dentry) -> c_int,
) {
    // SAFETY: The callback and data remain live for the complete tree walk.
    unsafe { bindings::rust_helper_dcache_shrink_walk(parent, data, Some(enter)) };
}

fn children_empty(dentry: *mut Dentry) -> bool {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dcache_shrink_children_empty(dentry) }
}

fn mountpoint(dentry: *mut Dentry) -> bool {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dcache_shrink_mountpoint(dentry) }
}

fn warn_busy(dentry: *mut Dentry) {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dcache_shrink_warn_busy(dentry) };
}

fn waiter_push(dentry: *mut Dentry, waiter: *mut Waiter) -> bool {
    // SAFETY: The caller holds `d_lock` and keeps the waiter live.
    unsafe { bindings::rust_helper_dcache_shrink_waiter_push(dentry, waiter) }
}

fn waiter_wait(waiter: *mut Waiter) {
    // SAFETY: The waiter is initialized and linked into a live dentry.
    unsafe { bindings::rust_helper_dcache_shrink_waiter_wait(waiter) };
}

fn clear_persistent(dentry: *mut Dentry) {
    // SAFETY: The caller holds `d_lock` and the persistent reference.
    unsafe { bindings::rust_helper_dcache_shrink_clear_persistent(dentry) };
}

fn dget_dlock(dentry: *mut Dentry) -> *mut Dentry {
    // SAFETY: The caller holds `d_lock`.
    unsafe { bindings::rust_helper_dcache_shrink_dget_dlock(dentry) }
}

fn detach_mounts(dentry: *mut Dentry) {
    // SAFETY: The caller owns one live dentry reference.
    unsafe { bindings::rust_helper_dcache_shrink_detach_mounts(dentry) };
}

fn dput(dentry: *mut Dentry) {
    // SAFETY: The caller owns one live dentry reference.
    unsafe { bindings::dput(dentry) };
}

struct SelectData {
    start: *mut Dentry,
    found: usize,
    victim: *mut Dentry,
    dispose: MaybeUninit<ListHead>,
}

/// Selects one unused dentry for the shrink list.
///
/// # Safety
///
/// `data` must point to a live `SelectData`. `dentry` must be live and locked.
unsafe extern "C" fn select_collect(data: *mut c_void, dentry: *mut Dentry) -> c_int {
    // SAFETY: The tree walker passes the SelectData supplied by its caller.
    let data = unsafe { &mut *data.cast::<SelectData>() };
    if data.start == dentry {
        return WALK_CONTINUE;
    }

    if dead_or_zero(dentry) {
        move_to_shrink_list(dentry, data.dispose.as_mut_ptr());
        data.found += 1;
    }

    if list_empty(data.dispose.as_ptr()) {
        WALK_CONTINUE
    } else if need_resched() {
        WALK_QUIT
    } else {
        WALK_NORETRY
    }
}

/// Selects one unused dentry and clears persistent references.
///
/// # Safety
///
/// `data` must point to a live `SelectData`. `dentry` must be live and locked.
unsafe extern "C" fn select_collect_umount(data: *mut c_void, dentry: *mut Dentry) -> c_int {
    if flags(dentry) & DCACHE_PERSISTENT != 0 {
        clear_persistent(dentry);
    }
    // SAFETY: The tree walker keeps the same lock and data contracts.
    unsafe { select_collect(data, dentry) }
}

/// Selects a dead dentry that the shrink list could not retain.
///
/// # Safety
///
/// `data` must point to a live `SelectData`. `dentry` must be live and locked.
unsafe extern "C" fn select_collect2(data: *mut c_void, dentry: *mut Dentry) -> c_int {
    // SAFETY: The tree walker passes the SelectData supplied by its caller.
    let data = unsafe { &mut *data.cast::<SelectData>() };
    if data.start == dentry {
        return WALK_CONTINUE;
    }

    if dead_or_zero(dentry) && !move_to_shrink_list(dentry, data.dispose.as_mut_ptr()) {
        // SAFETY: This RCU section bridges the tree walker into the caller's
        // subsequent `d_lock` scope.
        unsafe { bindings::rcu_read_lock() };
        data.victim = dentry;
        return WALK_QUIT;
    }

    if list_empty(data.dispose.as_ptr()) {
        WALK_CONTINUE
    } else if need_resched() {
        WALK_QUIT
    } else {
        WALK_NORETRY
    }
}

/// Shrinks unused dentries below one parent.
///
/// # Safety
///
/// `parent` must remain live for the duration of the call.
unsafe fn shrink_dcache_tree(parent: *mut Dentry, for_umount: bool) {
    loop {
        let mut waiter = MaybeUninit::<Waiter>::uninit();
        let mut need_wait = false;
        let mut data = SelectData {
            start: parent,
            found: 0,
            victim: ptr::null_mut(),
            dispose: MaybeUninit::uninit(),
        };
        init_list(data.dispose.as_mut_ptr());

        record(Stage::FirstCollect);
        let collect = if for_umount {
            select_collect_umount
        } else {
            select_collect
        };
        walk(parent, ptr::addr_of_mut!(data).cast(), collect);

        if !list_empty(data.dispose.as_ptr()) {
            record(Stage::FirstDispose);
            shrink_dentry_list(data.dispose.as_mut_ptr());
            continue;
        }

        record(Stage::Resched);
        cond_resched();
        if data.found == 0 {
            break;
        }

        data.victim = ptr::null_mut();
        record(Stage::SecondCollect);
        walk(parent, ptr::addr_of_mut!(data).cast(), select_collect2);
        if !data.victim.is_null() {
            record(Stage::Victim);
            let victim = data.victim;
            lock(victim);
            // SAFETY: `select_collect2()` opened this RCU section.
            unsafe { bindings::rcu_read_unlock() };

            if lockref_dead(victim) {
                record(Stage::VictimWait);
                let waiter = waiter.as_mut_ptr();
                need_wait = waiter_push(victim, waiter);
                unlock(victim);
            } else {
                record(Stage::VictimKill);
                shrink_kill(victim);
            }
        }

        shrink_dentry_list(data.dispose.as_mut_ptr());
        if need_wait {
            waiter_wait(waiter.as_mut_ptr());
        }
    }
}

/// Shrinks the cached dentries for a superblock.
///
/// # Safety
///
/// `sb` must remain live and its dentry LRU must be initialized.
#[export]
unsafe extern "C" fn shrink_dcache_sb(sb: *mut SuperBlock) {
    record(Stage::SbEntry);
    if injected_failure(Stage::SbEntry) {
        return;
    }

    loop {
        let mut dispose = MaybeUninit::<ListHead>::uninit();
        init_list(dispose.as_mut_ptr());
        record(Stage::SbWalk);
        // SAFETY: The superblock owns the LRU and the callback owns one walk.
        unsafe {
            bindings::rust_helper_dcache_lru_walk(
                sb,
                Some(bindings::rust_dentry_lru_isolate_shrink),
                dispose.as_mut_ptr().cast(),
                1024,
            )
        };
        record(Stage::SbShrinkList);
        shrink_dentry_list(dispose.as_mut_ptr());

        // SAFETY: The superblock remains live after releasing the private list.
        if unsafe { bindings::rust_helper_dcache_shrink_lru_count(sb) } == 0 {
            break;
        }
    }
}

/// Reports one remaining busy or unreferenced unmount dentry.
///
/// # Safety
///
/// `root` must identify the tree root. `dentry` must be live and locked.
unsafe extern "C" fn umount_check(root: *mut c_void, dentry: *mut Dentry) -> c_int {
    if !children_empty(dentry) {
        return WALK_CONTINUE;
    }
    if dentry == root.cast() && count(dentry) == 1 {
        return WALK_CONTINUE;
    }

    warn_busy(dentry);
    WALK_CONTINUE
}

/// Destroys one root dentry tree during unmount.
///
/// # Safety
///
/// `dentry` must be the live root of a superblock under teardown.
unsafe fn do_one_tree(dentry: *mut Dentry) {
    // SAFETY: The caller supplies a live unmount root.
    unsafe { shrink_dcache_tree(dentry, true) };
    walk(dentry, dentry.cast(), umount_check);
    lock(dentry);
    drop_dentry(dentry);
    record(Stage::RootDetach);
    // SAFETY: The root dentry remains live and locked.
    if !unsafe { bindings::rust_helper_dcache_secondary_root_unhashed(dentry) } {
        // SAFETY: The root dentry remains locked while its secondary-root
        // entry is detached.
        unsafe { bindings::rust_helper_dcache_shrink_unlink_secondary_root(dentry) };
    }
    unlock(dentry);
    dput(dentry);
}

/// Destroys every root dentry tree for an unmounting superblock.
///
/// # Safety
///
/// `sb` must remain live and its write lock must be held.
#[export]
unsafe extern "C" fn shrink_dcache_for_umount(sb: *mut SuperBlock) {
    record(Stage::UmountEntry);
    if injected_failure(Stage::UmountEntry) {
        return;
    }

    // SAFETY: The caller holds the superblock write lock.
    unsafe { bindings::rust_helper_dcache_shrink_assert_umount_write(sb) };
    // SAFETY: The caller supplies a live unmounting superblock.
    let mut dentry = unsafe { bindings::rust_helper_dcache_shrink_root(sb) };
    // SAFETY: The caller owns root teardown.
    unsafe { bindings::rust_helper_dcache_shrink_set_root_null(sb) };
    // SAFETY: The removed root remains live until this function releases it.
    unsafe { do_one_tree(dentry) };

    loop {
        // SAFETY: The superblock remains live during unmount teardown.
        unsafe { bindings::rust_helper_dcache_shrink_roots_lock(sb) };
        // SAFETY: The root list lock is held.
        dentry = unsafe { bindings::rust_helper_dcache_shrink_first_secondary_root(sb) };
        if dentry.is_null() {
            // SAFETY: This releases the root list lock acquired above.
            unsafe { bindings::rust_helper_dcache_shrink_roots_unlock(sb) };
            break;
        }

        record(Stage::SecondaryRoot);
        // SAFETY: The secondary root remains reachable from the locked list.
        unsafe { bindings::rcu_read_lock() };
        // SAFETY: This releases the root list lock acquired above.
        unsafe { bindings::rust_helper_dcache_shrink_roots_unlock(sb) };
        record(Stage::SecondaryLock);
        lock(dentry);
        // SAFETY: This closes the RCU section before using `d_lock`.
        unsafe { bindings::rcu_read_unlock() };

        if lockref_dead(dentry) {
            record(Stage::SecondaryWait);
            let mut waiter = MaybeUninit::<Waiter>::uninit();
            let waiter = waiter.as_mut_ptr();
            let need_wait = waiter_push(dentry, waiter);
            unlock(dentry);
            if need_wait {
                waiter_wait(waiter);
            }
        } else {
            dget_dlock(dentry);
            unlock(dentry);
            // SAFETY: This function now owns the secondary-root reference.
            unsafe { do_one_tree(dentry) };
        }
    }
}

/// Shrinks all unused children of one dentry.
///
/// # Safety
///
/// `parent` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn shrink_dcache_parent(parent: *mut Dentry) {
    record(Stage::ParentEntry);
    if injected_failure(Stage::ParentEntry) {
        return;
    }
    // SAFETY: The caller supplies a live parent.
    unsafe { shrink_dcache_tree(parent, false) };
}

/// Finds and references the first submount dentry.
///
/// # Safety
///
/// `data` must point to writable victim storage. `dentry` must be live and
/// locked.
unsafe extern "C" fn find_submount(data: *mut c_void, dentry: *mut Dentry) -> c_int {
    if mountpoint(dentry) {
        let victim = dget_dlock(dentry);
        // SAFETY: The caller passes writable victim storage.
        unsafe { *data.cast::<*mut Dentry>() = victim };
        return WALK_QUIT;
    }
    WALK_CONTINUE
}

/// Detaches submounts, shrinks children, and drops one dentry.
///
/// # Safety
///
/// `dentry` must remain live and the caller must own one reference.
#[export]
unsafe extern "C" fn d_invalidate(dentry: *mut Dentry) {
    record(Stage::InvalidateEntry);
    if injected_failure(Stage::InvalidateEntry) {
        return;
    }

    let mut had_submounts = false;
    lock(dentry);
    if unhashed(dentry) {
        record(Stage::InvalidateUnhashed);
        unlock(dentry);
        return;
    }
    drop_dentry(dentry);
    record(Stage::InvalidateDrop);
    unlock(dentry);

    if !no_inode(dentry) {
        record(Stage::InvalidateParent);
        // SAFETY: The caller owns one live positive dentry reference.
        unsafe { shrink_dcache_tree(dentry, false) };
    } else {
        record(Stage::InvalidateNegative);
        return;
    }

    loop {
        let mut victim: *mut Dentry = ptr::null_mut();
        record(Stage::InvalidateVictim);
        walk(dentry, ptr::addr_of_mut!(victim).cast(), find_submount);
        if victim.is_null() {
            if had_submounts {
                record(Stage::InvalidateFinal);
                // SAFETY: The caller still owns the positive dentry.
                unsafe { shrink_dcache_tree(dentry, false) };
            }
            return;
        }

        had_submounts = true;
        record(Stage::InvalidateDetach);
        detach_mounts(victim);
        dput(victim);
    }
}

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
fn stage_from_index(stage: u32) -> Option<Stage> {
    if stage >= STAGE_COUNT as u32 {
        return None;
    }
    Some(match stage {
        0 => Stage::SbEntry,
        1 => Stage::SbWalk,
        2 => Stage::SbShrinkList,
        3 => Stage::ParentEntry,
        4 => Stage::FirstCollect,
        5 => Stage::FirstDispose,
        6 => Stage::Resched,
        7 => Stage::SecondCollect,
        8 => Stage::Victim,
        9 => Stage::VictimWait,
        10 => Stage::VictimKill,
        11 => Stage::UmountEntry,
        12 => Stage::RootDetach,
        13 => Stage::SecondaryRoot,
        14 => Stage::SecondaryLock,
        15 => Stage::SecondaryWait,
        16 => Stage::InvalidateEntry,
        17 => Stage::InvalidateUnhashed,
        18 => Stage::InvalidateDrop,
        19 => Stage::InvalidateNegative,
        20 => Stage::InvalidateParent,
        21 => Stage::InvalidateVictim,
        22 => Stage::InvalidateDetach,
        23 => Stage::InvalidateFinal,
        _ => return None,
    })
}

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_dcache_shrink_test_reset() {
    // SAFETY: This test-only control reads the current task pointer.
    let current = unsafe { bindings::get_current() } as usize;
    TEST_TASK.store(current, Ordering::Release);
    for counter in &STAGE_COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_dcache_shrink_test_count(stage: u32) -> u32 {
    STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |counter| counter.load(Ordering::Acquire))
}

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_dcache_shrink_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Acquire)
}

#[cfg(CONFIG_DCACHE_SHRINK_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_dcache_shrink_test_fail_next(stage: u32) {
    if stage_from_index(stage).is_some() {
        NEXT_FAILURE.store(stage, Ordering::Release);
    }
}
