// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler autogroup state.
//!
//! Rust directly defines initialization, selection, creation, signal-lock
//! publication, thread movement, reference transfer, final destruction,
//! nice updates, proc display, path formatting, and boot policy. C retains
//! shared layouts, reference and rwsem primitives, signal and scheduler
//! locking, frozen task-group operations, security and proc interfaces, RCU
//! free, export metadata, and the complete fallback and C-only state machines.

use crate::bindings;
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
use crate::ffi::c_uint;
use crate::ffi::{c_char, c_int, c_ulong};
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

use core::ptr;
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
use core::sync::atomic::AtomicBool;

type Autogroup = bindings::autogroup;
type SeqFile = bindings::seq_file;
type Signal = bindings::signal_struct;
type Task = bindings::task_struct;
type TaskGroup = bindings::task_group;

const MIN_NICE: c_int = -20;
const MAX_NICE: c_int = 20;
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EAGAIN: c_int = -(bindings::EAGAIN as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const EPERM: c_int = -(bindings::EPERM as c_int);

const STAGE_INIT: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_INIT;
const STAGE_FREE: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_FREE;
const STAGE_SELECT_ENTRY: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_SELECT_ENTRY;
const STAGE_SELECT_DEFAULT: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_SELECT_DEFAULT;
const STAGE_SELECTED: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_SELECTED;
const STAGE_CREATE_ALLOC: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_CREATE_ALLOC;
const STAGE_CREATE_GROUP: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_CREATE_GROUP;
const STAGE_CREATE_ONLINE: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_CREATE_ONLINE;
const STAGE_ATTACH_ENTRY: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_ATTACH_ENTRY;
const STAGE_ATTACH_LOCKED: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_ATTACH_LOCKED;
const STAGE_ATTACH_SAME: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_ATTACH_SAME;
const STAGE_ATTACH_PUBLISHED: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_ATTACH_PUBLISHED;
const STAGE_THREAD_MOVE: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_THREAD_MOVE;
const STAGE_ATTACH_COMPLETE: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_ATTACH_COMPLETE;
const STAGE_ATTACH_ROLLBACK: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_ATTACH_ROLLBACK;
const STAGE_FORK_PUBLISHED: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_FORK_PUBLISHED;
const STAGE_EXIT_DROPPED: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_EXIT_DROPPED;
const STAGE_NICE_COMPLETE: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_NICE_COMPLETE;
const STAGE_NICE_ROLLBACK: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_NICE_ROLLBACK;
const STAGE_SHOW_COMPLETE: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_SHOW_COMPLETE;
const STAGE_PATH_COMPLETE: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_PATH_COMPLETE;
const STAGE_SETUP: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_SETUP;
const STAGE_DESTROY: u32 = bindings::RUST_SCHED_AUTOGROUP_STAGE_DESTROY;

#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_SCHED_AUTOGROUP_STAGE_COUNT as usize;
const FAIL_ALLOC: u32 = bindings::RUST_SCHED_AUTOGROUP_FAIL_ALLOC;
const FAIL_GROUP_CREATE: u32 = bindings::RUST_SCHED_AUTOGROUP_FAIL_GROUP_CREATE;
const FAIL_ATTACH_PUBLISH: u32 = bindings::RUST_SCHED_AUTOGROUP_FAIL_ATTACH_PUBLISH;
const FAIL_THREAD_MOVE: u32 = bindings::RUST_SCHED_AUTOGROUP_FAIL_THREAD_MOVE;
const FAIL_NICE_SHARES: u32 = bindings::RUST_SCHED_AUTOGROUP_FAIL_NICE_SHARES;

#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
const NO_FAILURE: u32 = u32::MAX;

#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(NO_FAILURE);
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
static INITIALIZED: AtomicBool = AtomicBool::new(false);

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

fn record(stage: u32) {
    #[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
    COUNTS[stage as usize].fetch_add(1, Ordering::Relaxed);
    #[cfg(not(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST))]
    let _ = stage;
}

fn inject_failure(failure: u32) -> bool {
    #[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
    {
        if NEXT_FAILURE
            .compare_exchange(failure, NO_FAILURE, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
            return true;
        }
    }
    #[cfg(not(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST))]
    let _ = failure;
    false
}

/// Resets native scheduler autogroup counters and failure selection.
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_autogroup_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(NO_FAILURE, Ordering::Relaxed);
}

/// Returns one native scheduler autogroup stage counter.
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_autogroup_test_count(stage: c_uint) -> c_uint {
    if stage as usize >= STAGE_COUNT {
        return 0;
    }
    COUNTS[stage as usize].load(Ordering::Acquire)
}

/// Returns the number of injected scheduler autogroup failures.
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_autogroup_test_failure_count() -> c_uint {
    FAILURE_COUNT.load(Ordering::Acquire)
}

/// Selects one scheduler autogroup failure for the next matching operation.
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_autogroup_test_fail_next(failure: c_uint) {
    NEXT_FAILURE.store(failure, Ordering::Release);
}

/// Reports whether boot initialization entered the native implementation.
#[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_sched_autogroup_test_initialized() -> bool {
    INITIALIZED.load(Ordering::Acquire)
}

/// Returns the permanent default autogroup.
///
/// # Safety
///
/// Boot initialization must have completed. The returned pointer has static
/// storage lifetime but does not acquire a reference.
unsafe fn default_group() -> *mut Autogroup {
    // SAFETY: The permanent default autogroup has static storage lifetime.
    unsafe { bindings::rust_helper_sched_autogroup_default() }
}

/// Acquires one reference to an autogroup.
///
/// # Safety
///
/// `ag` must designate a live autogroup with a positive reference count. A
/// signal-owned pointer must only be read while the signal lifetime and its
/// published pointer are pinned by the established locking protocol.
unsafe fn acquire(ag: *mut Autogroup) {
    // SAFETY: The caller owns a live reference or is reading a signal-owned
    // pointer while the signal lifetime is pinned.
    unsafe { bindings::rust_helper_sched_autogroup_kref_get(ag) };
}

/// Acquires a reference to the permanent default autogroup.
///
/// # Safety
///
/// Boot initialization must have completed and the default autogroup's
/// bootstrap reference must still be live.
unsafe fn fallback_default() -> *mut Autogroup {
    // SAFETY: Boot initialization has completed and the permanent default
    // autogroup has static storage lifetime.
    let default = unsafe { default_group() };
    // SAFETY: The permanent default autogroup keeps its bootstrap reference,
    // and this acquisition creates one additional live reference.
    unsafe { acquire(default) };
    default
}

/// Destroys an autogroup after releasing its final reference.
///
/// # Safety
///
/// The caller must own the final reference to `ag`. Its associated task group
/// must remain live for this call, no reference may be acquired afterward, and
/// the permanent default autogroup's bootstrap reference must never enter
/// this path.
unsafe fn destroy(ag: *mut Autogroup) {
    record(STAGE_DESTROY);
    // SAFETY: This call owns the final reference to ag, so its associated
    // task group remains live until the frozen delayed scheduler destroy.
    let tg = unsafe { bindings::rust_helper_sched_autogroup_autogroup_group(ag) };
    // SAFETY: RT aliases belong to this task group and must be cleared before
    // the frozen release sees it. This helper is a no-op without RT groups.
    unsafe { bindings::rust_helper_sched_autogroup_clear_rt_aliases(tg) };
    // SAFETY: The final autogroup reference makes tg unreachable before this
    // call. The frozen scheduler entry owns unregister ordering and locks.
    unsafe { bindings::rust_helper_sched_autogroup_release_group(tg) };
    // SAFETY: The frozen scheduler entry defers final storage release through
    // its own RCU callback after release has made tg unreachable.
    unsafe { bindings::rust_helper_sched_autogroup_destroy_group(tg) };
}

/// Releases one reference to an autogroup.
///
/// # Safety
///
/// `ag` must designate a live autogroup, and the caller must own exactly one
/// of its accounted references. All accesses that can acquire another
/// reference must honor the original refcount protocol.
unsafe fn drop_reference(ag: *mut Autogroup) {
    // SAFETY: Every non-null pointer passed here owns one reference. C owns
    // the refcount atomic; Rust owns the final-release decision.
    if unsafe { bindings::rust_helper_sched_autogroup_kref_put_dec(ag) } {
        // SAFETY: The successful decrement consumed the caller's final reference,
        // leaving no path that can acquire another reference to ag.
        unsafe { destroy(ag) };
    }
}

/// Acquires the autogroup reference associated with a task.
///
/// # Safety
///
/// `task` must remain live for the lookup and through any later use of the
/// returned reference. The retained signal-handler locking protocol governs
/// concurrent signal publication and exit.
unsafe fn task_get(task: *mut Task) -> *mut Autogroup {
    let mut flags: c_ulong = 0;
    // SAFETY: task is live for this lookup. The helper applies the original
    // signal-handler locking protocol and reports lock failure explicitly.
    if !unsafe { bindings::rust_helper_sched_autogroup_task_lock(task, &mut flags) } {
        // SAFETY: Boot initialization is complete, and this lookup does not
        // consume the permanent default autogroup's bootstrap reference.
        return unsafe { fallback_default() };
    }
    // SAFETY: task's signal remains live and its autogroup pointer is stable
    // while the signal-handler lock is held.
    let ag = unsafe { bindings::rust_helper_sched_autogroup_task_signal_autogroup(task) };
    // SAFETY: The signal owns ag. Increment before unlocking so ag survives
    // all later signal-pointer replacement.
    unsafe { acquire(ag) };
    // SAFETY: This matches the successful lock acquisition above.
    unsafe { bindings::rust_helper_sched_autogroup_task_unlock(task, flags) };
    ag
}

/// Allocates, initializes, and onlines a fresh autogroup.
///
/// # Safety
///
/// The caller must run in a context that permits `GFP_KERNEL` allocation and
/// scheduler-group operations, without holding a spinlock or a lock that the
/// retained schedulers would acquire. The returned non-null pointer owns one
/// reference.
unsafe fn create() -> *mut Autogroup {
    let ag = if inject_failure(FAIL_ALLOC) {
        ptr::null_mut()
    } else {
        // SAFETY: The retained allocator returns one zeroed C-owned autogroup
        // or null with the original GFP_KERNEL context.
        unsafe { bindings::rust_helper_sched_autogroup_alloc() }
    };
    record(STAGE_CREATE_ALLOC);
    if ag.is_null() {
        // SAFETY: The diagnostic helper only formats/ratelimits this failure.
        unsafe { bindings::rust_helper_sched_autogroup_warn_create(true) };
        // SAFETY: Boot initialization is complete, and no fresh autogroup was
        // published before this allocation failure.
        return unsafe { fallback_default() };
    }

    let tg = if inject_failure(FAIL_GROUP_CREATE) {
        ptr::null_mut()
    } else {
        // SAFETY: The frozen scheduler allocator creates a child of the root
        // task group and normalizes ERR_PTR to null for this failure channel.
        unsafe { bindings::rust_helper_sched_autogroup_create_group() }
    };
    record(STAGE_CREATE_GROUP);
    if tg.is_null() {
        // SAFETY: Group creation failed before publishing tg, and ag owns no
        // scheduler storage yet. Free the partial autogroup before fallback.
        unsafe { bindings::rust_helper_sched_autogroup_free(ag) };
        // SAFETY: The diagnostic helper reports the frozen group-create
        // failure exactly once when its ratelimit permits.
        unsafe { bindings::rust_helper_sched_autogroup_warn_create(false) };
        // SAFETY: The partial autogroup is freed and unpublished, boot
        // initialization is complete, and the default group remains live.
        return unsafe { fallback_default() };
    }

    // SAFETY: ag has freshly allocated zeroed storage and is not published.
    unsafe {
        bindings::rust_helper_sched_autogroup_kref_init(ag);
        bindings::rust_helper_sched_autogroup_lock_init(ag);
    }
    // Preserve the original 32-bit atomic sequence, then widen the id to the
    // C layout's unsigned long field.
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed).wrapping_add(1) as c_ulong;
    // SAFETY: Both fresh objects are unpublished, and each helper stores one
    // named C layout field without selecting state.
    unsafe {
        bindings::rust_helper_sched_autogroup_set_id(ag, id);
        bindings::rust_helper_sched_autogroup_autogroup_set_group(ag, tg);
        bindings::rust_helper_sched_autogroup_attach_rt_resources(tg);
        bindings::rust_helper_sched_autogroup_task_group_set_autogroup(tg, ag);
    }
    // SAFETY: The group is fully initialized and unpublished. The frozen
    // scheduler online entry installs its hierarchy and CPU state in order.
    unsafe { bindings::rust_helper_sched_autogroup_online_group(tg) };
    record(STAGE_CREATE_ONLINE);
    ag
}

/// Moves every thread in a locked signal to the published autogroup.
///
/// # Safety
///
/// The caller must hold `task`'s signal-handler lock, keep `task` and its
/// signal live, and keep the locked thread list stable through this call.
/// `allow_injection` selects the test-only failure point and must remain false
/// for rollback movement.
unsafe fn move_threads(task: *mut Task, allow_injection: bool) -> bool {
    let mut current = task;
    loop {
        // SAFETY: The caller holds task's signal-handler lock. current is a
        // live member of that signal's locked thread list, and the frozen
        // scheduler entry owns all task/runqueue locking and migration state.
        unsafe { bindings::rust_helper_sched_autogroup_move_task(current) };
        record(STAGE_THREAD_MOVE);
        if allow_injection && inject_failure(FAIL_THREAD_MOVE) {
            return false;
        }
        // SAFETY: The signal lock prevents this thread list from changing.
        let next = unsafe { bindings::rust_helper_sched_autogroup_next_thread(current) };
        if next == task {
            return true;
        }
        current = next;
    }
}

/// Publishes an autogroup to a task and moves all of its threads.
///
/// # Safety
///
/// `task` and `replacement` must remain live, and the caller must own a
/// reference to `replacement`. The caller must not already hold the task's
/// signal-handler lock. The established scheduler lifetime and ordering rules
/// must prevent a concurrent final task or signal destruction.
unsafe fn move_group(task: *mut Task, replacement: *mut Autogroup) {
    record(STAGE_ATTACH_ENTRY);
    let mut flags: c_ulong = 0;
    // SAFETY: task is live and the retained signal-handler lock establishes
    // the original publication and thread-list ownership contract.
    if !unsafe { bindings::rust_helper_sched_autogroup_task_lock(task, &mut flags) } {
        // SAFETY: The warning helper supplies the original one-shot warning
        // without changing the caller-visible result.
        unsafe { bindings::rust_helper_sched_autogroup_warn_move_lock() };
        return;
    }
    record(STAGE_ATTACH_LOCKED);
    // SAFETY: The signal and its published autogroup pointer are stable under
    // the acquired signal-handler lock.
    let previous = unsafe { bindings::rust_helper_sched_autogroup_task_signal_autogroup(task) };
    if previous == replacement {
        record(STAGE_ATTACH_SAME);
        // SAFETY: Matches the successful lock acquisition above.
        unsafe { bindings::rust_helper_sched_autogroup_task_unlock(task, flags) };
        return;
    }

    // Acquire the replacement before publication so the new signal pointer
    // owns its own reference as soon as it becomes visible.
    // SAFETY: The caller owns a live replacement reference, so its positive
    // reference count remains live through this acquisition.
    unsafe { acquire(replacement) };
    if inject_failure(FAIL_ATTACH_PUBLISH) {
        // SAFETY: replacement has not been published. Release its temporary
        // reference after unlocking; the caller still owns its construction
        // reference until this entry returns.
        unsafe { bindings::rust_helper_sched_autogroup_task_unlock(task, flags) };
        // SAFETY: This releases the temporary reference acquired above while
        // the caller's construction reference still keeps replacement live.
        unsafe { drop_reference(replacement) };
        return;
    }

    // SAFETY: The signal-handler lock pins task's signal. Replacement owns a
    // reference acquired above, so this publication is reversible and live.
    unsafe { bindings::rust_helper_sched_autogroup_task_set_signal_autogroup(task, replacement) };
    record(STAGE_ATTACH_PUBLISHED);
    // SAFETY: The signal-handler lock pins task and its thread list. Any
    // failure has already published a reversible replacement under that lock.
    if !unsafe { move_threads(task, true) } {
        // SAFETY: The previous signal pointer still owns its original
        // reference. Restore it before moving every thread back to its old
        // group and before releasing the unpublished replacement reference.
        unsafe { bindings::rust_helper_sched_autogroup_task_set_signal_autogroup(task, previous) };
        // SAFETY: The signal lock and list stay held throughout rollback.
        let _rolled_back = unsafe { move_threads(task, false) };
        record(STAGE_ATTACH_ROLLBACK);
        // SAFETY: Matches the successful lock acquisition above.
        unsafe { bindings::rust_helper_sched_autogroup_task_unlock(task, flags) };
        // SAFETY: The rollback restored the old signal pointer and the caller
        // still owns the construction reference, so replacement remains live.
        unsafe { drop_reference(replacement) };
        return;
    }

    // The replacement is now signal-owned. Release its task lock before
    // releasing the old signal reference, matching the original lifetime
    // ordering and allowing the old group's delayed scheduler destroy.
    // SAFETY: Matches the successful lock acquisition above.
    unsafe { bindings::rust_helper_sched_autogroup_task_unlock(task, flags) };
    // SAFETY: Publication transferred signal ownership before the task lock
    // was released. The held original reference is therefore releasable.
    unsafe { drop_reference(previous) };
    record(STAGE_ATTACH_COMPLETE);
}

fn wants_state(task: *mut Task, tg: *mut TaskGroup) -> bool {
    // SAFETY: The frozen scheduler root group has static storage lifetime.
    let root = unsafe { bindings::rust_helper_sched_autogroup_root_group() };
    if tg != root {
        return false;
    }
    // SAFETY: The caller holds the task lifetime. The helper reads the named
    // PF_EXITING field exactly as the original selector did.
    !unsafe { bindings::rust_helper_sched_autogroup_task_exiting(task) }
}

/// Initializes the permanent default autogroup for the initial task.
///
/// # Safety
///
/// Boot must call this once after the root task group is initialized and before
/// concurrent autogroup use. `init_task` and its signal must remain live and
/// exclusively owned by boot initialization for this call.
#[export]
#[link_section = ".init.text"]
unsafe extern "C" fn autogroup_init(init_task: *mut Task) {
    // SAFETY: Boot calls this once after the root scheduler group exists.
    // Each helper initializes one retained C layout field or enters the
    // original early sysctl registration boundary.
    unsafe {
        let default = bindings::rust_helper_sched_autogroup_default();
        let root = bindings::rust_helper_sched_autogroup_root_group();
        bindings::rust_helper_sched_autogroup_autogroup_set_group(default, root);
        bindings::rust_helper_sched_autogroup_kref_init(default);
        bindings::rust_helper_sched_autogroup_lock_init(default);
        bindings::rust_helper_sched_autogroup_task_set_signal_autogroup(init_task, default);
        bindings::rust_helper_sched_autogroup_sysctl_init();
    }
    #[cfg(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST)]
    INITIALIZED.store(true, Ordering::Release);
    record(STAGE_INIT);
}

/// Frees an autogroup after the frozen task-group RCU free has retired it.
///
/// # Safety
///
/// `tg` must be the task group passed to its final C free callback. The group
/// must already be retired, with no reader or reference holder able to access
/// its autogroup pointer during this free.
#[export]
unsafe extern "C" fn autogroup_free(tg: *mut TaskGroup) {
    // SAFETY: The task group is live in its final C free callback.
    let ag = unsafe { bindings::rust_helper_sched_autogroup_task_group_autogroup(tg) };
    if ag.is_null() {
        return;
    }
    record(STAGE_FREE);
    // SAFETY: The scheduler has already retired the group and no reference
    // can acquire this non-null autogroup. This is its final storage free.
    unsafe { bindings::rust_helper_sched_autogroup_free(ag) };
}

/// Reports whether a task can use an autogroup at the supplied base group.
///
/// # Safety
///
/// `task` and `tg` must remain live for their flag and pointer reads. The
/// caller must follow the original scheduler protocol that stabilizes the
/// task's signal-owned autogroup while this selector is used.
#[export]
unsafe extern "C" fn task_wants_autogroup(task: *mut Task, tg: *mut TaskGroup) -> bool {
    wants_state(task, tg)
}

/// Selects the autogroup task group for fork and scheduler-move paths.
///
/// # Safety
///
/// `task` and `tg` must remain live for the selection. The caller must follow
/// the original scheduler locking protocol, which makes the selected task
/// group reachable through the task's stable autogroup for as long as the
/// returned pointer is used.
#[export]
unsafe extern "C" fn autogroup_task_group(task: *mut Task, tg: *mut TaskGroup) -> *mut TaskGroup {
    record(STAGE_SELECT_ENTRY);
    // SAFETY: The policy variable is C-owned and read with its established
    // READ_ONCE synchronization by the retained projection helper.
    if !unsafe { bindings::rust_helper_sched_autogroup_get_enabled() } {
        record(STAGE_SELECT_DEFAULT);
        return tg;
    }
    if !wants_state(task, tg) {
        record(STAGE_SELECT_DEFAULT);
        return tg;
    }
    // SAFETY: An enabled, non-exiting task at the root base group has a live
    // signal-owned autogroup. The helper only projects its task-group pointer.
    let selected = unsafe { bindings::rust_helper_sched_autogroup_task_autogroup_group(task) };
    record(STAGE_SELECTED);
    selected
}

/// Leaves the exiting task in its selected scheduler group before retirement.
///
/// # Safety
///
/// `task` must be a live exiting task whose removal from the signal thread list
/// is serialized with this call. The caller must follow the frozen scheduler's
/// runqueue and task lifecycle locking rules.
#[export]
unsafe extern "C" fn sched_autogroup_exit_task(task: *mut Task) {
    // SAFETY: The exit owner supplies a live task and serializes removal from
    // the thread list. The frozen scheduler entry owns runqueue migration.
    unsafe { bindings::rust_helper_sched_autogroup_move_task(task) };
}

/// Creates and publishes a fresh autogroup to every thread of a task.
///
/// # Safety
///
/// `task` must remain live through publication and movement. The caller must
/// run in a context that permits `GFP_KERNEL` allocation, must not hold a
/// spinlock or the task's signal-handler lock, and must follow the established
/// scheduler lifetime protocol.
#[export]
unsafe extern "C" fn sched_autogroup_create_attach(task: *mut Task) {
    // SAFETY: The caller permits the allocator and scheduler operations and
    // pins task lifetime across create and publication.
    let ag = unsafe { create() };
    // SAFETY: create returns a live reference. The signal move acquires its
    // own signal-owned reference when it publishes this replacement.
    unsafe { move_group(task, ag) };
    // SAFETY: This releases only the construction reference returned by
    // create. Normal publication leaves the signal reference live.
    unsafe { drop_reference(ag) };
}

/// Detaches a task's signal from its current autogroup.
///
/// # Safety
///
/// `task` and its signal must remain live through publication and movement.
/// The caller must not hold the task's signal-handler lock and must follow the
/// established scheduler lifetime protocol.
#[export]
unsafe extern "C" fn sched_autogroup_detach(task: *mut Task) {
    // SAFETY: The permanent default group is live. move_group acquires the
    // signal-owned reference before publication when the pointer changes.
    let default = unsafe { default_group() };
    // SAFETY: task is live, the caller does not hold its signal-handler lock,
    // and the initialized permanent default group remains live with a
    // reference.
    unsafe { move_group(task, default) };
}

/// Pins the current signal's autogroup into a newly constructed signal.
///
/// # Safety
///
/// `signal` must be a live signal under exclusive construction by fork, and
/// must remain unpublished until the assignment completes. The current task
/// and its signal must remain live throughout the reference lookup.
#[export]
unsafe extern "C" fn sched_autogroup_fork(signal: *mut Signal) {
    // SAFETY: Fork owns signal while attaching it to the new task and the
    // current task remains live throughout this copy.
    let current = unsafe { bindings::rust_helper_sched_autogroup_current() };
    // SAFETY: current is live during fork, and task_get follows the retained
    // signal-handler locking protocol.
    let ag = unsafe { task_get(current) };
    // SAFETY: The newly constructed signal owns the reference just acquired.
    unsafe { bindings::rust_helper_sched_autogroup_signal_set_autogroup(signal, ag) };
    record(STAGE_FORK_PUBLISHED);
}

/// Releases the autogroup reference owned by a final signal.
///
/// # Safety
///
/// `signal` must be live and in its final signal destructor, with no concurrent
/// reader or writer able to access or replace its autogroup. The signal must
/// own exactly the one reference to the autogroup selected by this call.
#[export]
unsafe extern "C" fn sched_autogroup_exit(signal: *mut Signal) {
    // SAFETY: The final signal still contains the reference published by
    // sched_autogroup_fork() or the permanent default signal reference.
    let ag = unsafe { bindings::rust_helper_sched_autogroup_signal_autogroup(signal) };
    // SAFETY: The final signal owns one live reference to ag, and no other path
    // can acquire a reference after the destructor reaches this point.
    unsafe { drop_reference(ag) };
    record(STAGE_EXIT_DROPPED);
}

/// Publishes the boot-time noautogroup switch.
///
/// # Safety
///
/// Boot setup must call this once before concurrent policy readers. `_str` must
/// be valid according to the kernel setup-handler ABI for the duration of the
/// call; this implementation does not dereference it.
#[cfg_attr(
    not(CONFIG_SCHED_AUTOGROUP_STATE_KUNIT_TEST),
    link_section = ".init.text"
)]
#[export]
unsafe extern "C" fn setup_autogroup(_str: *mut c_char) -> c_int {
    // SAFETY: Linux calls setup handlers once before concurrent runtime readers
    // use this retained policy variable.
    unsafe { bindings::rust_helper_sched_autogroup_set_enabled_zero() };
    record(STAGE_SETUP);
    1
}

/// Updates an autogroup's nice policy with authorization and rollback.
///
/// # Safety
///
/// `task` must remain live through lookup, validation, and release. This entry
/// must run in a sleepable proc-write context for the current task's
/// credentials, without already holding `task`'s signal-handler lock, its
/// autogroup rwsem, or another lock that the retained scheduler operation
/// would acquire.
#[cfg(CONFIG_PROC_FS)]
#[export]
unsafe extern "C" fn proc_sched_autogroup_set_nice(task: *mut Task, nice: c_int) -> c_int {
    if !(MIN_NICE..=MAX_NICE).contains(&nice) {
        return EINVAL;
    }
    // SAFETY: The proc write owner supplies current with stable credentials
    // and task lifetime. This retained security hook is the original ABI.
    let err = unsafe { bindings::rust_helper_sched_autogroup_security_setnice(nice) };
    if err != 0 {
        return err;
    }
    if nice < 0 {
        // SAFETY: Lowering nice remains subject to the frozen scheduler's
        // capability and resource-limit predicate.
        let allowed = unsafe { bindings::rust_helper_sched_autogroup_can_nice(nice) };
        if !allowed {
            return EPERM;
        }
    }

    // SAFETY: These retained policy primitives read the C-owned admin
    // capability, clock-domain values, and previous throttling timestamp.
    let admin = unsafe { bindings::rust_helper_sched_autogroup_capable_admin() };
    if !admin {
        // SAFETY: The retained helper reads jiffies in the caller's clock
        // domain; no pointer or lock precondition applies.
        let now = unsafe { bindings::rust_helper_sched_autogroup_jiffies() };
        // SAFETY: The retained helper reads the protected C-owned throttle
        // timestamp; jiffies supplies its matching unsigned-long clock domain.
        let next = unsafe { bindings::rust_helper_sched_autogroup_rate_next() };
        // SAFETY: time_before() is the retained wrap-safe comparison primitive
        // for the unsigned-long jiffies domain.
        if unsafe { bindings::rust_helper_sched_autogroup_time_before(now, next) } {
            return EAGAIN;
        }
    }

    // Rust owns the throttle interval arithmetic and update timing. Jiffies
    // is read again because the original publishes a fresh next timestamp
    // only after all authorization checks have passed.
    // SAFETY: The retained helper reads jiffies in the caller's clock domain;
    // no pointer or lock precondition applies.
    let now = unsafe { bindings::rust_helper_sched_autogroup_jiffies() };
    // SAFETY: The retained helper returns the compile-time HZ policy constant.
    let hz = unsafe { bindings::rust_helper_sched_autogroup_hz() };
    let next = now.wrapping_add(hz / 10);
    // SAFETY: This helper updates the retained unsigned-long timestamp.
    unsafe { bindings::rust_helper_sched_autogroup_rate_set(next) };

    // SAFETY: task is live and task_get increments the group reference before
    // unlocking the signal-handler lock.
    let ag = unsafe { task_get(task) };
    // SAFETY: The retained selector performs the exact random-access
    // speculation barrier and scheduler weight scaling for this validated
    // nice value.
    let shares = unsafe { bindings::rust_helper_sched_autogroup_shares_for_nice(nice) };
    // SAFETY: ag owns a reference, so its retained rwsem remains live.
    unsafe { bindings::rust_helper_sched_autogroup_write_lock(ag) };
    // SAFETY: The write lock stabilizes ag's task-group field. The shares
    // helper enters the frozen scheduler transaction and returns its error
    // without changing ag's Rust-owned nice field.
    let tg = unsafe { bindings::rust_helper_sched_autogroup_autogroup_group(ag) };
    let err = if inject_failure(FAIL_NICE_SHARES) {
        ENOMEM
    } else {
        // SAFETY: ag's held write lock stabilizes tg, and the proc-write
        // context permits the frozen scheduler share transaction.
        unsafe { bindings::rust_helper_sched_autogroup_set_shares(tg, shares) }
    };
    if err == 0 {
        // SAFETY: The group write lock is held and the share transaction
        // succeeded. Publish the matching nice value before unlock.
        unsafe { bindings::rust_helper_sched_autogroup_set_nice(ag, nice) };
        record(STAGE_NICE_COMPLETE);
    } else {
        record(STAGE_NICE_ROLLBACK);
    }
    // SAFETY: This matches the successful write lock above.
    unsafe { bindings::rust_helper_sched_autogroup_write_unlock(ag) };
    // SAFETY: This releases the reference acquired by task_get.
    unsafe { drop_reference(ag) };
    err
}

/// Shows the current autogroup state for a proc task read.
///
/// # Safety
///
/// `task` and `m` must remain live for the complete proc read. This entry must
/// run in a sleepable proc-read context without already holding `task`'s
/// signal-handler lock or its autogroup rwsem.
#[cfg(CONFIG_PROC_FS)]
#[export]
unsafe extern "C" fn proc_sched_autogroup_show_task(task: *mut Task, m: *mut SeqFile) {
    // SAFETY: The proc read owner pins task and supplies a live seq_file.
    let ag = unsafe { task_get(task) };
    // SAFETY: The group reference pins ag while the retained layout helper
    // projects its associated task group.
    let tg = unsafe { bindings::rust_helper_sched_autogroup_autogroup_group(ag) };
    // SAFETY: The task group remains live through ag's reference. A non-null
    // autogroup field identifies an actual autogroup rather than the root.
    let linked = unsafe { bindings::rust_helper_sched_autogroup_task_group_autogroup(tg) };
    if linked.is_null() {
        // SAFETY: ag holds the reference acquired by task_get above and has not
        // been published to any other owner during this read.
        unsafe { drop_reference(ag) };
        return;
    }

    // SAFETY: ag stays live through its reference and the rwsem pairs with
    // the same read guard used by the original proc display.
    unsafe { bindings::rust_helper_sched_autogroup_read_lock(ag) };
    // SAFETY: Both fields are stable under this read lock.
    let id = unsafe { bindings::rust_helper_sched_autogroup_id(ag) };
    // SAFETY: The read lock stabilizes the C layout's nice field.
    let nice = unsafe { bindings::rust_helper_sched_autogroup_nice(ag) };
    // SAFETY: m is live and seq_printf is the retained seq_file formatting
    // ABI. Rust owns whether, when, and in what lock scope this call runs.
    unsafe { bindings::rust_helper_sched_autogroup_seq_show(m, id, nice) };
    // SAFETY: This matches the successful read lock above.
    unsafe { bindings::rust_helper_sched_autogroup_read_unlock(ag) };
    // SAFETY: This releases the reference acquired by task_get after every
    // access through that reference and its read lock has completed.
    unsafe { drop_reference(ag) };
    record(STAGE_SHOW_COMPLETE);
}

/// Formats an autogroup path for scheduler debug output.
///
/// # Safety
///
/// `tg` must remain live for the linked-autogroup read. If `buflen` is
/// positive, `buf` must be writable for the required path characters and
/// `buflen` bytes; the standard zero-length formatting contract applies when
/// `buflen` is zero.
#[export]
unsafe extern "C" fn autogroup_path(tg: *mut TaskGroup, buf: *mut c_char, buflen: c_int) -> c_int {
    // SAFETY: The debug caller supplies a live task group. A non-null
    // autogroup link identifies the selected path format.
    let ag = unsafe { bindings::rust_helper_sched_autogroup_task_group_autogroup(tg) };
    if ag.is_null() {
        return 0;
    }
    // SAFETY: ag is linked by the live task group. The helper formats only
    // its stable published id into the caller-owned path buffer.
    let id = unsafe { bindings::rust_helper_sched_autogroup_id(ag) };
    // SAFETY: buf and buflen follow the original scheduler debug contract.
    let ret = unsafe { bindings::rust_helper_sched_autogroup_format_path(buf, buflen, id) };
    record(STAGE_PATH_COMPLETE);
    ret
}
