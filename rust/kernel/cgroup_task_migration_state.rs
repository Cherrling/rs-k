// SPDX-License-Identifier: GPL-2.0-only

//! Native cgroup task-migration state.
//!
//! Rust owns taskset iteration, destination admission, source and destination
//! preparation, controller and notifier ordering, the atomic commit point,
//! cancellation, rollback, cleanup, top-level task attachment, and locked
//! proc-write lookup state. C retains cgroup and task layouts, locks, list
//! mechanics, css_set lookup and references, callback and notifier ABI, task
//! references, RCU lookup, tracepoints, and complete fallback implementations.

// This is a narrow C FFI boundary over validated cgroup and task layouts.
#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::ref_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use crate::ffi::c_int;
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Cgroup = bindings::cgroup;
type CgroupMgctx = bindings::cgroup_mgctx;
type CgroupSubsys = bindings::cgroup_subsys;
type CgroupTaskset = bindings::cgroup_taskset;
type CssSet = bindings::css_set;
type LockMode = bindings::cgroup_attach_lock_mode;
type Task = bindings::task_struct;

const PF_EXITING: u32 = bindings::PF_EXITING;
const PF_NO_SETAFFINITY: u32 = bindings::PF_NO_SETAFFINITY;

const LINK_MG_NODE: u32 = bindings::RUST_CGROUP_MIGRATION_LINK_MG_NODE;
const LINK_SRC_PRELOAD: u32 = bindings::RUST_CGROUP_MIGRATION_LINK_SRC_PRELOAD;
const LINK_DST_PRELOAD: u32 = bindings::RUST_CGROUP_MIGRATION_LINK_DST_PRELOAD;

const CGROUP_SUBSYS_COUNT: usize = bindings::cgroup_subsys_id_CGROUP_SUBSYS_COUNT as usize;

const EIO: c_int = -(bindings::EIO as c_int);
const ENOMEM: c_int = -(bindings::ENOMEM as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);
const EINVAL: c_int = -(bindings::EINVAL as c_int);
const ESRCH: c_int = -(bindings::ESRCH as c_int);
const EOPNOTSUPP: c_int = -(bindings::EOPNOTSUPP as c_int);

const ATTACH_LOCK_GLOBAL: LockMode = bindings::cgroup_attach_lock_mode_CGRP_ATTACH_LOCK_GLOBAL;
const ATTACH_LOCK_NONE: LockMode = bindings::cgroup_attach_lock_mode_CGRP_ATTACH_LOCK_NONE;
const ATTACH_LOCK_PER_THREADGROUP: LockMode =
    bindings::cgroup_attach_lock_mode_CGRP_ATTACH_LOCK_PER_THREADGROUP;

const ENTRY_ADD_TASK: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_TASK;
const ENTRY_TASKSET_FIRST: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_TASKSET_FIRST;
const ENTRY_TASKSET_NEXT: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_TASKSET_NEXT;
const ENTRY_EXECUTE: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_EXECUTE;
const ENTRY_VET_DST: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_VET_DST;
const ENTRY_FINISH: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_FINISH;
const ENTRY_ADD_SRC: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_ADD_SRC;
const ENTRY_PREPARE_DST: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_PREPARE_DST;
const ENTRY_MIGRATE: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_MIGRATE;
const ENTRY_ATTACH_TASK: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_ATTACH_TASK;
const ENTRY_PROCS_START: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_PROCS_START;
const ENTRY_PROCS_FINISH: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_PROCS_FINISH;

const STAGE_ENTRY: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_CGROUP_MIGRATION_TEST_STAGE_COMPLETE;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    AddTask = ENTRY_ADD_TASK,
    TasksetFirst = ENTRY_TASKSET_FIRST,
    TasksetNext = ENTRY_TASKSET_NEXT,
    Execute = ENTRY_EXECUTE,
    VetDst = ENTRY_VET_DST,
    Finish = ENTRY_FINISH,
    AddSrc = ENTRY_ADD_SRC,
    PrepareDst = ENTRY_PREPARE_DST,
    Migrate = ENTRY_MIGRATE,
    AttachTask = ENTRY_ATTACH_TASK,
    ProcsStart = ENTRY_PROCS_START,
    ProcsFinish = ENTRY_PROCS_FINISH,
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(entry: u32) -> Option<Self> {
        match entry {
            ENTRY_ADD_TASK => Some(Self::AddTask),
            ENTRY_TASKSET_FIRST => Some(Self::TasksetFirst),
            ENTRY_TASKSET_NEXT => Some(Self::TasksetNext),
            ENTRY_EXECUTE => Some(Self::Execute),
            ENTRY_VET_DST => Some(Self::VetDst),
            ENTRY_FINISH => Some(Self::Finish),
            ENTRY_ADD_SRC => Some(Self::AddSrc),
            ENTRY_PREPARE_DST => Some(Self::PrepareDst),
            ENTRY_MIGRATE => Some(Self::Migrate),
            ENTRY_ATTACH_TASK => Some(Self::AttachTask),
            ENTRY_PROCS_START => Some(Self::ProcsStart),
            ENTRY_PROCS_FINISH => Some(Self::ProcsFinish),
            _ => None,
        }
    }

    const fn index(self) -> usize {
        self as usize - 1
    }
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_CGROUP_MIGRATION_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return;
    }
    let index = entry.index() * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return false;
    }
    if FAIL_TASK.load(Ordering::Relaxed) != current_task_address()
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

#[cfg(not(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST))]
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

// SAFETY: The caller supplies valid task and migration-context storage.
unsafe fn init_mgctx(mgctx: *mut CgroupMgctx) {
    unsafe { bindings::rust_helper_cgroup_migration_init_mgctx(mgctx) };
}

// SAFETY: `head` must point to a valid list head.
unsafe fn list_empty(head: *const bindings::list_head) -> bool {
    unsafe { bindings::rust_helper_cgroup_migration_list_empty(head) }
}

// SAFETY: The entry must be unlinked and the head must be valid.
unsafe fn list_add_tail(entry: *mut bindings::list_head, head: *mut bindings::list_head) {
    unsafe { bindings::rust_helper_cgroup_migration_list_add_tail(entry, head) };
}

// SAFETY: The entry must be linked and the destination head must be valid.
unsafe fn list_move_tail(entry: *mut bindings::list_head, head: *mut bindings::list_head) {
    unsafe { bindings::rust_helper_cgroup_migration_list_move_tail(entry, head) };
}

// SAFETY: The entry must be initialized and may be linked.
unsafe fn list_del_init(entry: *mut bindings::list_head) {
    unsafe { bindings::rust_helper_cgroup_migration_list_del_init(entry) };
}

// SAFETY: `list` and `head` must be valid list heads.
unsafe fn list_splice_init(list: *mut bindings::list_head, head: *mut bindings::list_head) {
    unsafe { bindings::rust_helper_cgroup_migration_list_splice_init(list, head) };
}

// SAFETY: `list` and `head` must be valid list heads.
unsafe fn list_splice_tail_init(list: *mut bindings::list_head, head: *mut bindings::list_head) {
    unsafe { bindings::rust_helper_cgroup_migration_list_splice_tail_init(list, head) };
}

// SAFETY: `head` must be a valid list of the selected css_set link.
unsafe fn first_cset(head: *mut bindings::list_head, link: u32) -> *mut CssSet {
    unsafe { bindings::rust_helper_cgroup_migration_first_cset(head, link) }
}

// SAFETY: `cset` must belong to the list selected by `head` and `link`.
unsafe fn next_cset(cset: *mut CssSet, head: *mut bindings::list_head, link: u32) -> *mut CssSet {
    unsafe { bindings::rust_helper_cgroup_migration_next_cset(cset, head, link) }
}

// SAFETY: `cset` must belong to the list selected by `head` and `link`.
unsafe fn prev_cset(cset: *mut CssSet, head: *mut bindings::list_head, link: u32) -> *mut CssSet {
    unsafe { bindings::rust_helper_cgroup_migration_prev_cset(cset, head, link) }
}

// SAFETY: `cset` must have valid migration task-list storage.
unsafe fn first_task(cset: *mut CssSet) -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_first_task(cset) }
}

// SAFETY: `task` must belong to `cset`'s migration task list.
unsafe fn next_task(task: *mut Task, cset: *mut CssSet) -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_next_task(task, cset) }
}

// SAFETY: `task` must belong to `cset`'s migration task list.
unsafe fn prev_task(task: *mut Task, cset: *mut CssSet) -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_prev_task(task, cset) }
}

// SAFETY: `cset` must have valid migration task-list storage.
unsafe fn last_task(cset: *mut CssSet) -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_last_task(cset) }
}

// SAFETY: `task` must be a live thread in its signal's thread list.
unsafe fn next_thread(task: *mut Task) -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_next_thread(task) }
}

// SAFETY: The caller must hold the css_set lock.
unsafe fn assert_css_set_lock() {
    unsafe { bindings::rust_helper_cgroup_migration_assert_css_set_lock() };
}

// SAFETY: The caller must hold the cgroup mutex.
unsafe fn assert_cgroup_mutex() {
    unsafe { bindings::rust_helper_cgroup_migration_assert_cgroup_mutex() };
}

// SAFETY: This call has no memory-validity requirements.
unsafe fn warn_once(condition: bool) {
    unsafe { bindings::rust_helper_cgroup_migration_warn_once(condition) };
}

// SAFETY: The caller must have initialized the css_set lock.
unsafe fn lock_csets() {
    unsafe { bindings::rust_helper_cgroup_migration_lock_csets() };
}

// SAFETY: The caller must hold the css_set lock on this CPU.
unsafe fn unlock_csets() {
    unsafe { bindings::rust_helper_cgroup_migration_unlock_csets() };
}

// SAFETY: `ssid` must be in the configured subsystem range.
unsafe fn subsystem(ssid: u32) -> *mut CgroupSubsys {
    unsafe { bindings::rust_helper_cgroup_migration_subsys(ssid) }
}

// SAFETY: `task` must remain live for the duration of the call.
unsafe fn task_css_set(task: *mut Task) -> *mut CssSet {
    unsafe { bindings::rust_helper_cgroup_migration_task_css_set(task) }
}

// SAFETY: The css_set lock must be held and both pointers must be live.
unsafe fn skip_task_iters(cset: *mut CssSet, task: *mut Task) {
    unsafe { bindings::rust_helper_cgroup_migration_skip_task_iters(cset, task) };
}

// SAFETY: The cgroup mutex must be held and destination storage must be live.
unsafe fn find_css_set(src: *mut CssSet, dst: *mut Cgroup) -> *mut CssSet {
    unsafe { bindings::rust_helper_cgroup_migration_find_css_set(src, dst) }
}

// SAFETY: `cset` must be live.
unsafe fn get_css_set(cset: *mut CssSet) {
    unsafe { bindings::rust_helper_cgroup_migration_get_css_set(cset) };
}

// SAFETY: The css_set lock must be held and `cset` must be live.
unsafe fn put_css_set_locked(cset: *mut CssSet) {
    unsafe { bindings::rust_helper_cgroup_migration_put_css_set_locked(cset) };
}

// SAFETY: `cset` must hold a reference owned by the caller.
unsafe fn put_css_set(cset: *mut CssSet) {
    unsafe { bindings::rust_helper_cgroup_migration_put_css_set(cset) };
}

// SAFETY: The css_set lock must be held and all task and cset pointers live.
unsafe fn move_task(
    task: *mut Task,
    from_cset: *mut CssSet,
    to_cset: *mut CssSet,
    use_mg_tasks: bool,
) {
    unsafe {
        bindings::rust_helper_cgroup_migration_move_task(task, from_cset, to_cset, use_mg_tasks)
    };
}

// SAFETY: `task`, `from`, and `to` must remain live for the call.
unsafe fn freezer_migrate_task(task: *mut Task, from: *mut Cgroup, to: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_migration_freezer_migrate_task(task, from, to) };
}

// SAFETY: All arguments must remain live and describe one migration.
unsafe fn notify_migrating(task: *mut Task, from: *mut Cgroup, to: *mut Cgroup) -> c_int {
    unsafe { bindings::rust_helper_cgroup_migration_notify_migrating(task, from, to) }
}

// SAFETY: No C argument may be dangling; all objects remain live.
unsafe fn notify_canceled(task: *mut Task, from: *mut Cgroup, to: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_migration_notify_canceled(task, from, to) };
}

// SAFETY: `task` and `to` must remain live for the notification chain.
unsafe fn notify_migrated(task: *mut Task, to: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_migration_notify_migrated(task, to) };
}

// SAFETY: The css_set lock and cgroup mutex must be held.
unsafe fn cset_cgroup_from_root(
    cset: *mut CssSet,
    root: *mut bindings::cgroup_root,
) -> *mut Cgroup {
    unsafe { bindings::rust_helper_cgroup_migration_cset_cgroup_from_root(cset, root) }
}

// SAFETY: The successful migration context and objects must remain live.
unsafe fn trace_attach(cgrp: *mut Cgroup, leader: *mut Task, threadgroup: bool) {
    unsafe { bindings::rust_helper_cgroup_migration_trace_attach(cgrp, leader, threadgroup) };
}

// SAFETY: `cgrp` must be valid for the duration of the call.
unsafe fn on_dfl(cgrp: *const Cgroup) -> bool {
    unsafe { bindings::rust_helper_cgroup_migration_on_dfl(cgrp) }
}

// SAFETY: `cgrp` must be valid for the duration of the call.
unsafe fn valid_domain(cgrp: *mut Cgroup) -> bool {
    unsafe { bindings::rust_helper_cgroup_migration_valid_domain(cgrp) }
}

// SAFETY: `cgrp` must be valid for the duration of the call.
unsafe fn can_be_thread_root(cgrp: *mut Cgroup) -> bool {
    unsafe { bindings::rust_helper_cgroup_migration_can_be_thread_root(cgrp) }
}

// SAFETY: `cgrp` must be valid for the duration of the call.
unsafe fn is_threaded(cgrp: *mut Cgroup) -> bool {
    unsafe { bindings::rust_helper_cgroup_migration_is_threaded(cgrp) }
}

// SAFETY: This call has no memory-validity requirements.
unsafe fn per_threadgroup_enabled() -> bool {
    unsafe { bindings::rust_helper_cgroup_migration_per_threadgroup_enabled() }
}

// SAFETY: `task` must remain live for the duration of the call.
unsafe fn thread_group_leader(task: *mut Task) -> bool {
    unsafe { bindings::rust_helper_cgroup_migration_thread_group_leader(task) }
}

// SAFETY: `buf` and `pid` must be valid for writes.
unsafe fn parse_pid(buf: *mut crate::ffi::c_char, pid: *mut c_int) -> c_int {
    unsafe { bindings::rust_helper_cgroup_migration_parse_pid(buf, pid) }
}

// SAFETY: This call establishes an RCU read-side critical section.
unsafe fn rcu_read_lock() {
    unsafe { bindings::rust_helper_cgroup_migration_rcu_read_lock() };
}

// SAFETY: The caller must hold the matching RCU read-side critical section.
unsafe fn rcu_read_unlock() {
    unsafe { bindings::rust_helper_cgroup_migration_rcu_read_unlock() };
}

// SAFETY: The RCU read-side critical section must be active.
unsafe fn find_task_by_vpid(pid: c_int) -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_find_task_by_vpid(pid) }
}

// SAFETY: The returned pointer is the live current task.
unsafe fn current_task() -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_current_task() }
}

// SAFETY: `task` must be a live task.
unsafe fn get_task(task: *mut Task) {
    unsafe { bindings::rust_helper_cgroup_migration_get_task(task) };
}

// SAFETY: The caller must own one matching task reference.
unsafe fn put_task(task: *mut Task) {
    unsafe { bindings::rust_helper_cgroup_migration_put_task(task) };
}

// SAFETY: `err` must be a negative errno.
unsafe fn error_task(err: c_int) -> *mut Task {
    unsafe { bindings::rust_helper_cgroup_migration_error_task(err) }
}

// SAFETY: `mode` must be a valid attach lock mode and locked objects live.
unsafe fn attach_lock(mode: LockMode, task: *mut Task) {
    unsafe { bindings::rust_helper_cgroup_migration_attach_lock(mode as c_int, task) };
}

// SAFETY: The caller must hold the matching attach lock mode.
unsafe fn attach_unlock(mode: LockMode, task: *mut Task) {
    unsafe { bindings::rust_helper_cgroup_migration_attach_unlock(mode as c_int, task) };
}

/// Adds one eligible migration task and its source and destination css_sets.
///
/// # Safety
///
/// `task` and `mgctx` must be valid and the css_set lock must be held.
#[export]
unsafe extern "C" fn cgroup_migrate_add_task(task: *mut Task, mgctx: *mut CgroupMgctx) {
    if !admit(Entry::AddTask) {
        return;
    }
    if !progress(Entry::AddTask) {
        return;
    }

    // SAFETY: The caller holds the css_set lock.
    unsafe { assert_css_set_lock() };
    // SAFETY: The caller supplies a live task.
    if unsafe { (*task).flags } & PF_EXITING != 0 {
        complete(Entry::AddTask);
        return;
    }

    // SAFETY: A linked task has initialized cg_list storage.
    let empty = unsafe { list_empty(ptr::addr_of!((*task).cg_list)) };
    // SAFETY: This preserves the original alignment invariant warning.
    unsafe { warn_once(empty) };

    // SAFETY: The live task has a stable css_set under the held lock.
    let cset = unsafe { task_css_set(task) };
    // SAFETY: The css_set lock protects the source selection field.
    if unsafe { (*cset).mg_src_cgrp.is_null() } {
        complete(Entry::AddTask);
        return;
    }

    // SAFETY: The caller provides valid migration-context storage.
    unsafe { (*mgctx).tset.nr_tasks += 1 };
    // SAFETY: Both objects are live under the css_set lock.
    unsafe { skip_task_iters(cset, task) };
    // SAFETY: The task is linked and the cset's migration list is valid.
    unsafe {
        list_move_tail(
            ptr::addr_of_mut!((*task).cg_list),
            ptr::addr_of_mut!((*cset).mg_tasks),
        )
    };

    // SAFETY: Both list heads are initialized under the css_set lock.
    if unsafe { list_empty(ptr::addr_of!((*cset).mg_node)) } {
        // SAFETY: The source list accepts this unlinked node.
        unsafe {
            list_add_tail(
                ptr::addr_of_mut!((*cset).mg_node),
                ptr::addr_of_mut!((*mgctx).tset.src_csets),
            )
        };
    }

    // SAFETY: A migration source has a prepared destination css_set.
    let dst_cset = unsafe { (*cset).mg_dst_cset };
    // SAFETY: The destination node is initialized under the cgroup mutex.
    if unsafe { list_empty(ptr::addr_of!((*dst_cset).mg_node)) } {
        // SAFETY: The destination list accepts this unlinked node.
        unsafe {
            list_add_tail(
                ptr::addr_of_mut!((*dst_cset).mg_node),
                ptr::addr_of_mut!((*mgctx).tset.dst_csets),
            )
        };
    }
    complete(Entry::AddTask);
}

/// Initializes taskset iteration and returns its first task.
///
/// # Safety
///
/// `tset` and `dst_cssp` must be valid and iteration must not be active.
#[export]
unsafe extern "C" fn cgroup_taskset_first(
    tset: *mut CgroupTaskset,
    dst_cssp: *mut *mut bindings::cgroup_subsys_state,
) -> *mut Task {
    if !admit(Entry::TasksetFirst) {
        return ptr::null_mut();
    }
    if !progress(Entry::TasksetFirst) {
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies initialized taskset storage.
    let csets = unsafe { (*tset).csets };
    // SAFETY: `csets` points to a valid list head.
    let cset = unsafe { first_cset(csets, LINK_MG_NODE) };
    // SAFETY: The taskset layout is valid.
    unsafe {
        (*tset).cur_cset = cset;
        (*tset).cur_task = ptr::null_mut();
    }
    // SAFETY: The refreshed taskset is valid and the output pointer is live.
    let task = unsafe { cgroup_taskset_next(tset, dst_cssp) };
    complete(Entry::TasksetFirst);
    task
}

/// Returns the next task in an initialized migration taskset.
///
/// # Safety
///
/// `tset` and `dst_cssp` must be valid and iteration must have started.
#[export]
unsafe extern "C" fn cgroup_taskset_next(
    tset: *mut CgroupTaskset,
    dst_cssp: *mut *mut bindings::cgroup_subsys_state,
) -> *mut Task {
    if !admit(Entry::TasksetNext) {
        return ptr::null_mut();
    }
    if !progress(Entry::TasksetNext) {
        return ptr::null_mut();
    }
    if CGROUP_SUBSYS_COUNT == 0 {
        complete(Entry::TasksetNext);
        return ptr::null_mut();
    }

    // SAFETY: The caller supplies valid iteration state.
    let mut cset = unsafe { (*tset).cur_cset };
    let mut task = unsafe { (*tset).cur_task };
    let csets = unsafe { (*tset).csets };

    while !cset.is_null() {
        // SAFETY: `task` is either NULL or belongs to `cset`'s mg_tasks.
        task = unsafe {
            if task.is_null() {
                first_task(cset)
            } else {
                next_task(task, cset)
            }
        };
        if !task.is_null() {
            // SAFETY: The taskset and selected task are live.
            unsafe {
                (*tset).cur_cset = cset;
                (*tset).cur_task = task;
            }

            // SAFETY: The taskset selects a valid destination and subsystem.
            let dst = unsafe { (*cset).mg_dst_cset };
            // SAFETY: `ssid` was selected by a valid subsystem callback.
            let ssid = unsafe { (*tset).ssid as usize };
            // SAFETY: Both css_set subsystem arrays are valid and `ssid` is
            // within CGROUP_SUBSYS_COUNT.
            let css = unsafe {
                if dst.is_null() {
                    *(*cset).subsys.get_unchecked(ssid)
                } else {
                    *(*dst).subsys.get_unchecked(ssid)
                }
            };
            // SAFETY: The caller supplies a writable output pointer.
            unsafe { *dst_cssp = css };
            complete(Entry::TasksetNext);
            return task;
        }

        // SAFETY: `cset` belongs to the selected taskset cset list.
        cset = unsafe { next_cset(cset, csets, LINK_MG_NODE) };
    }

    complete(Entry::TasksetNext);
    ptr::null_mut()
}

// SAFETY: The caller must supply valid migration context and callback inputs.
unsafe fn cancel_subsystems(mgctx: *mut CgroupMgctx, failed_ssid: usize) {
    // SAFETY: The migration context supplies the valid callback mask.
    let mut mask = unsafe { (*mgctx).ss_mask };
    let tset = unsafe { ptr::addr_of_mut!((*mgctx).tset) };

    while mask != 0 {
        let ssid = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        if ssid >= failed_ssid {
            break;
        }
        // SAFETY: `ssid` was present in the validated callback mask.
        let ss = unsafe { subsystem(ssid as u32) };
        if ss.is_null() {
            continue;
        }
        // SAFETY: The subsystem table remains registered during migration.
        if let Some(callback) = unsafe { (*ss).cancel_attach } {
            // SAFETY: The selected taskset is still live before release.
            unsafe {
                (*tset).ssid = ssid as c_int;
                callback(tset);
            };
        }
    }
}

// SAFETY: The failed task and cset cursors describe a live notification
// traversal, and all earlier tasks remain linked in their cset lists.
unsafe fn cancel_notifications(
    src_head: *mut bindings::list_head,
    failed_cset: *mut CssSet,
    failed_task: *mut Task,
) {
    // SAFETY: The current task's robust notifier call already canceled this
    // task. Continue with earlier tasks in the same css_set.
    let mut task = unsafe { prev_task(failed_task, failed_cset) };
    while !task.is_null() {
        // SAFETY: Both default cgroups are live during the notifier window.
        unsafe {
            notify_canceled(
                task,
                (*failed_cset).dfl_cgrp,
                (*(*failed_cset).mg_dst_cset).dfl_cgrp,
            )
        };
        // SAFETY: `task` is linked in `failed_cset`'s migration list.
        task = unsafe { prev_task(task, failed_cset) };
    }

    // Continue with all earlier css_sets in reverse migration order.
    let mut cset = unsafe { prev_cset(failed_cset, src_head, LINK_MG_NODE) };
    while !cset.is_null() {
        let dst = unsafe { (*cset).mg_dst_cset };
        // SAFETY: A default migration records each task in reverse order.
        unsafe {
            if (*cset).dfl_cgrp != (*dst).dfl_cgrp {
                let mut cset_task = last_task(cset);
                while !cset_task.is_null() {
                    notify_canceled(cset_task, (*cset).dfl_cgrp, (*dst).dfl_cgrp);
                    cset_task = prev_task(cset_task, cset);
                }
            }
        };
        // SAFETY: `cset` belongs to the source list.
        cset = unsafe { prev_cset(cset, src_head, LINK_MG_NODE) };
    }
}

// SAFETY: `mgctx` must be valid and its taskset lists must describe a
// prepared and either committed, failed, or unused migration.
unsafe fn release_taskset(mgctx: *mut CgroupMgctx) {
    let tset = unsafe { ptr::addr_of_mut!((*mgctx).tset) };
    // SAFETY: Both taskset lists are initialized and owned by this context.
    unsafe {
        list_splice_init(
            ptr::addr_of_mut!((*tset).dst_csets),
            ptr::addr_of_mut!((*tset).src_csets),
        );
        lock_csets();
    }

    // SAFETY: The csets on src_csets remain referenced until their turn.
    let mut cset = unsafe { first_cset(ptr::addr_of_mut!((*tset).src_csets), LINK_MG_NODE) };
    while !cset.is_null() {
        // SAFETY: Compute the next linked cset before removing this node.
        let next = unsafe { next_cset(cset, ptr::addr_of_mut!((*tset).src_csets), LINK_MG_NODE) };
        // SAFETY: Migration tasks move back to the ordinary task list.
        unsafe {
            list_splice_tail_init(
                ptr::addr_of_mut!((*cset).mg_tasks),
                ptr::addr_of_mut!((*cset).tasks),
            );
            list_del_init(ptr::addr_of_mut!((*cset).mg_node));
        };
        cset = next;
    }
    // SAFETY: The caller's css_set lock is balanced here.
    unsafe { unlock_csets() };

    // SAFETY: The taskset is now reusable from an empty source set.
    unsafe {
        (*tset).nr_tasks = 0;
        (*tset).csets = ptr::addr_of_mut!((*tset).src_csets);
    }
}

/// Executes, commits, or rolls back one prepared migration context.
///
/// # Safety
///
/// `mgctx` must contain a valid prepared migration and the cgroup mutex must
/// be held.
#[export]
unsafe extern "C" fn cgroup_migrate_execute(mgctx: *mut CgroupMgctx) -> c_int {
    if !admit(Entry::Execute) {
        return EIO;
    }
    if !progress(Entry::Execute) {
        return EIO;
    }

    let tset = unsafe { ptr::addr_of_mut!((*mgctx).tset) };
    let nr_tasks = unsafe { (*tset).nr_tasks };
    let mut dfl_migration = false;
    let mut ret = 0;

    if nr_tasks != 0 {
        let mut mask = unsafe { (*mgctx).ss_mask };
        while mask != 0 {
            let ssid = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            // SAFETY: The mask contains configured subsystem IDs.
            let ss = unsafe { subsystem(ssid as u32) };
            if ss.is_null() {
                continue;
            }
            // SAFETY: The registered controller callback accepts this taskset.
            if let Some(callback) = unsafe { (*ss).can_attach } {
                // SAFETY: The taskset remains live before the commit point.
                let callback_ret = unsafe {
                    (*tset).ssid = ssid as c_int;
                    callback(tset)
                };
                if callback_ret != 0 {
                    ret = callback_ret;
                    rollback(Entry::Execute);
                    // SAFETY: Failed controllers need no cancellation.
                    unsafe { cancel_subsystems(mgctx, ssid) };
                    // SAFETY: No target task was committed.
                    unsafe { release_taskset(mgctx) };
                    complete(Entry::Execute);
                    return ret;
                }
            }
        }
    }

    // SAFETY: The source css_set list is valid and every prepared pair has a
    // non-NULL destination css_set.
    let src_head = unsafe { ptr::addr_of_mut!((*tset).src_csets) };
    let mut cset = unsafe { first_cset(src_head, LINK_MG_NODE) };
    while !cset.is_null() {
        let dst = unsafe { (*cset).mg_dst_cset };
        // SAFETY: Both default cgroups are valid under the cgroup mutex.
        if unsafe { (*cset).dfl_cgrp != (*dst).dfl_cgrp } {
            dfl_migration = true;
            // SAFETY: Tasks in this cset are migration targets.
            let mut task = unsafe { first_task(cset) };
            while !task.is_null() {
                // SAFETY: All arguments describe a prepared migration.
                let notify_ret =
                    unsafe { notify_migrating(task, (*cset).dfl_cgrp, (*dst).dfl_cgrp) };
                if notify_ret != 0 {
                    ret = notify_ret;
                    rollback(Entry::Execute);
                    // SAFETY: This cancels only tasks and csets earlier in the
                    // forward notification order.
                    unsafe { cancel_notifications(src_head, cset, task) };
                    // SAFETY: Roll back any controller admission before commit.
                    unsafe { cancel_subsystems(mgctx, CGROUP_SUBSYS_COUNT) };
                    // SAFETY: No target task was committed.
                    unsafe { release_taskset(mgctx) };
                    complete(Entry::Execute);
                    return ret;
                }
                // SAFETY: `task` belongs to this cset's migration list.
                task = unsafe { next_task(task, cset) };
            }
        }
        // SAFETY: `cset` belongs to the source list.
        cset = unsafe { next_cset(cset, src_head, LINK_MG_NODE) };
    }

    // SAFETY: The css_set lock protects the atomic commit transition.
    unsafe { lock_csets() };
    let mut cset = unsafe { first_cset(src_head, LINK_MG_NODE) };
    while !cset.is_null() {
        // SAFETY: The next cset is stable until release_taskset().
        let next_cset = unsafe { next_cset(cset, src_head, LINK_MG_NODE) };
        // SAFETY: Tasks on mg_tasks are migrated to the prepared destination.
        let mut task = unsafe { first_task(cset) };
        let dst = unsafe { (*cset).mg_dst_cset };
        while !task.is_null() {
            // SAFETY: Save the successor before moving this task out of the
            // source migration list.
            let next = unsafe { next_task(task, cset) };
            // SAFETY: The task cgroups pointer is stable under css_set_lock.
            let from = unsafe { task_css_set(task) };
            // SAFETY: The destination reference pins the destination cset.
            unsafe { get_css_set(dst) };
            // SAFETY: Migration owns the destination task count update.
            let dst_count = unsafe { ptr::addr_of_mut!((*dst).nr_tasks) };
            unsafe { *dst_count += 1 };
            // SAFETY: The lock protects both task lists and css_set links.
            unsafe { move_task(task, from, dst, true) };
            // SAFETY: Migration owns the source task count update.
            let from_count = unsafe { ptr::addr_of_mut!((*from).nr_tasks) };
            unsafe { *from_count -= 1 };
            // SAFETY: Both default cgroups remain live during commit.
            unsafe { freezer_migrate_task(task, (*from).dfl_cgrp, (*dst).dfl_cgrp) };
            // SAFETY: The migration consumed the source reference.
            unsafe { put_css_set_locked(from) };
            task = next;
        }
        cset = next_cset;
    }
    // SAFETY: Balance the atomic commit critical section.
    unsafe { unlock_csets() };

    // SAFETY: Migration is committed, so iteration now reads dst_csets.
    unsafe {
        (*tset).csets = ptr::addr_of_mut!((*tset).dst_csets);
    }

    if nr_tasks != 0 {
        let mut mask = unsafe { (*mgctx).ss_mask };
        while mask != 0 {
            let ssid = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            // SAFETY: The mask contains configured subsystem IDs.
            let ss = unsafe { subsystem(ssid as u32) };
            if ss.is_null() {
                continue;
            }
            // SAFETY: Committed tasks remain valid for controller callbacks.
            if let Some(callback) = unsafe { (*ss).attach } {
                // SAFETY: The taskset now exposes destination associations.
                unsafe {
                    (*tset).ssid = ssid as c_int;
                    callback(tset);
                };
            }
        }
    }

    if dfl_migration {
        // SAFETY: Destination cssets own the committed migration tasks.
        let dst_head = unsafe { ptr::addr_of_mut!((*tset).dst_csets) };
        let mut cset = unsafe { first_cset(dst_head, LINK_MG_NODE) };
        while !cset.is_null() {
            // SAFETY: `cset` belongs to the destination list.
            let next_cset = unsafe { next_cset(cset, dst_head, LINK_MG_NODE) };
            // SAFETY: Migrated tasks remain on each cset's mg_tasks.
            let mut task = unsafe { first_task(cset) };
            while !task.is_null() {
                // SAFETY: A successful migration publishes its destination.
                unsafe { notify_migrated(task, (*cset).dfl_cgrp) };
                // SAFETY: `task` belongs to this cset's migration list.
                task = unsafe { next_task(task, cset) };
            }
            cset = next_cset;
        }
    }

    // SAFETY: All migration state is released and ready for reuse.
    unsafe { release_taskset(mgctx) };
    complete(Entry::Execute);
    ret
}

/// Validates whether a cgroup can accept migrated tasks.
///
/// # Safety
///
/// `dst_cgrp` must remain live for the duration of the call.
#[export]
unsafe extern "C" fn cgroup_migrate_vet_dst(dst_cgrp: *mut Cgroup) -> c_int {
    if !admit(Entry::VetDst) {
        return EIO;
    }
    if !progress(Entry::VetDst) {
        return EIO;
    }

    // SAFETY: The caller supplies a live cgroup.
    if unsafe { !on_dfl(dst_cgrp) } {
        complete(Entry::VetDst);
        return 0;
    }

    // SAFETY: The default hierarchy always has a valid domain pointer.
    let domain = unsafe { (*dst_cgrp).dom_cgrp };
    // SAFETY: The domain pointer refers to a live cgroup.
    if unsafe { !valid_domain(domain) } {
        complete(Entry::VetDst);
        return EOPNOTSUPP;
    }

    // SAFETY: Both predicates accept the same live destination.
    if unsafe { can_be_thread_root(dst_cgrp) || is_threaded(dst_cgrp) } {
        complete(Entry::VetDst);
        return 0;
    }

    // SAFETY: The destination remains live under cgroup_mutex.
    let blocked = unsafe { (*dst_cgrp).subtree_control != 0 };
    let result = if blocked { EBUSY } else { 0 };
    complete(Entry::VetDst);
    result
}

/// Releases preloaded source and destination css_set references.
///
/// # Safety
///
/// `mgctx` must be valid and the cgroup mutex must be held.
#[export]
unsafe extern "C" fn cgroup_migrate_finish(mgctx: *mut CgroupMgctx) {
    if !admit(Entry::Finish) {
        return;
    }
    if !progress(Entry::Finish) {
        return;
    }

    // SAFETY: The migration lifecycle requires the cgroup mutex.
    unsafe { assert_cgroup_mutex() };
    // SAFETY: The css_set lock protects every preload field and reference.
    unsafe { lock_csets() };

    // SAFETY: Both preload lists and their selected links are valid.
    let src_head = unsafe { ptr::addr_of_mut!((*mgctx).preloaded_src_csets) };
    let mut cset = unsafe { first_cset(src_head, LINK_SRC_PRELOAD) };
    while !cset.is_null() {
        // SAFETY: Save the successor before consuming this cset reference.
        let next = unsafe { next_cset(cset, src_head, LINK_SRC_PRELOAD) };
        // SAFETY: The lock protects every migration field.
        unsafe {
            (*cset).mg_src_cgrp = ptr::null_mut();
            (*cset).mg_dst_cgrp = ptr::null_mut();
            (*cset).mg_dst_cset = ptr::null_mut();
            list_del_init(ptr::addr_of_mut!((*cset).mg_src_preload_node));
            put_css_set_locked(cset);
        };
        cset = next;
    }

    let dst_head = unsafe { ptr::addr_of_mut!((*mgctx).preloaded_dst_csets) };
    let mut cset = unsafe { first_cset(dst_head, LINK_DST_PRELOAD) };
    while !cset.is_null() {
        // SAFETY: Save the successor before consuming this cset reference.
        let next = unsafe { next_cset(cset, dst_head, LINK_DST_PRELOAD) };
        // SAFETY: The lock protects every migration field.
        unsafe {
            (*cset).mg_src_cgrp = ptr::null_mut();
            (*cset).mg_dst_cgrp = ptr::null_mut();
            (*cset).mg_dst_cset = ptr::null_mut();
            list_del_init(ptr::addr_of_mut!((*cset).mg_dst_preload_node));
            put_css_set_locked(cset);
        };
        cset = next;
    }

    // SAFETY: Balance the migration cleanup critical section.
    unsafe { unlock_csets() };
    complete(Entry::Finish);
}

/// Pins one source css_set and records its destination cgroup.
///
/// # Safety
///
/// `src_cset`, `dst_cgrp`, and `mgctx` must be valid. The cgroup mutex and
/// css_set lock must be held.
#[export]
unsafe extern "C" fn cgroup_migrate_add_src(
    src_cset: *mut CssSet,
    dst_cgrp: *mut Cgroup,
    mgctx: *mut CgroupMgctx,
) {
    if !admit(Entry::AddSrc) {
        return;
    }
    if !progress(Entry::AddSrc) {
        return;
    }

    // SAFETY: The caller holds both migration locks.
    unsafe {
        assert_cgroup_mutex();
        assert_css_set_lock();
    }

    // SAFETY: The css_set lock protects the dead flag and preload node.
    if unsafe { (*src_cset).dead } {
        complete(Entry::AddSrc);
        return;
    }
    // SAFETY: The preload node is initialized while under the css_set lock.
    if unsafe { !list_empty(ptr::addr_of!((*src_cset).mg_src_preload_node)) } {
        complete(Entry::AddSrc);
        return;
    }

    // SAFETY: The destination cgroup supplies a live hierarchy root.
    let dst_root = unsafe { (*dst_cgrp).root };
    // SAFETY: The css_set lock and cgroup mutex protect hierarchy links.
    let src_cgrp = unsafe { cset_cgroup_from_root(src_cset, dst_root) };

    // SAFETY: These checks preserve the original overlap diagnostics.
    let invalid = unsafe {
        !(*src_cset).mg_src_cgrp.is_null()
            || !(*src_cset).mg_dst_cgrp.is_null()
            || !list_empty(ptr::addr_of!((*src_cset).mg_tasks))
            || !list_empty(ptr::addr_of!((*src_cset).mg_node))
    };
    // SAFETY: Report an overlapping migration source without dereference.
    unsafe { warn_once(invalid) };

    // SAFETY: The cgroup mutex owns all source migration fields.
    unsafe {
        (*src_cset).mg_src_cgrp = src_cgrp;
        (*src_cset).mg_dst_cgrp = dst_cgrp;
        get_css_set(src_cset);
        list_add_tail(
            ptr::addr_of_mut!((*src_cset).mg_src_preload_node),
            ptr::addr_of_mut!((*mgctx).preloaded_src_csets),
        );
    };
    complete(Entry::AddSrc);
}

/// Resolves and pins all destination css_sets for a migration context.
///
/// # Safety
///
/// `mgctx` must contain only valid preloaded sources and the cgroup mutex
/// must be held.
#[export]
unsafe extern "C" fn cgroup_migrate_prepare_dst(mgctx: *mut CgroupMgctx) -> c_int {
    if !admit(Entry::PrepareDst) {
        return EIO;
    }
    if !progress(Entry::PrepareDst) {
        return EIO;
    }

    // SAFETY: Destination lookup requires the cgroup mutex.
    unsafe { assert_cgroup_mutex() };
    let src_head = unsafe { ptr::addr_of_mut!((*mgctx).preloaded_src_csets) };
    let mut src_cset = unsafe { first_cset(src_head, LINK_SRC_PRELOAD) };
    while !src_cset.is_null() {
        // SAFETY: Save the source successor before a no-op source may drop
        // its reference and disappear from the preload list.
        let next = unsafe { next_cset(src_cset, src_head, LINK_SRC_PRELOAD) };
        // SAFETY: The source records a live destination under cgroup_mutex.
        let dst_cgrp = unsafe { (*src_cset).mg_dst_cgrp };
        // SAFETY: The helper resolves and pins a matching css_set.
        let dst_cset = unsafe { find_css_set(src_cset, dst_cgrp) };
        if dst_cset.is_null() {
            complete(Entry::PrepareDst);
            return ENOMEM;
        }

        // SAFETY: The cgroup mutex protects both destination links.
        let invalid =
            unsafe { !(*src_cset).mg_dst_cset.is_null() || !(*dst_cset).mg_dst_cset.is_null() };
        // SAFETY: Report overlap without dereference beyond valid fields.
        unsafe { warn_once(invalid) };

        if src_cset == dst_cset {
            // SAFETY: A no-op migration drops both source and lookup refs.
            unsafe {
                (*src_cset).mg_src_cgrp = ptr::null_mut();
                (*src_cset).mg_dst_cgrp = ptr::null_mut();
                list_del_init(ptr::addr_of_mut!((*src_cset).mg_src_preload_node));
                put_css_set(src_cset);
                put_css_set(dst_cset);
            };
            src_cset = next;
            continue;
        }

        // SAFETY: The cgroup mutex owns the destination link and list.
        unsafe {
            (*src_cset).mg_dst_cset = dst_cset;
            if list_empty(ptr::addr_of!((*dst_cset).mg_dst_preload_node)) {
                list_add_tail(
                    ptr::addr_of_mut!((*dst_cset).mg_dst_preload_node),
                    ptr::addr_of_mut!((*mgctx).preloaded_dst_csets),
                );
            } else {
                put_css_set(dst_cset);
            }
        };

        for ssid in 0..CGROUP_SUBSYS_COUNT {
            // SAFETY: Both arrays have CGROUP_SUBSYS_COUNT entries.
            let changed = unsafe {
                *(*src_cset).subsys.get_unchecked(ssid) != *(*dst_cset).subsys.get_unchecked(ssid)
            };
            if changed {
                // SAFETY: The subsystem count stays at or below 32.
                unsafe {
                    (*mgctx).ss_mask |= 1u32 << ssid;
                };
            }
        }
        src_cset = next;
    }

    complete(Entry::PrepareDst);
    0
}

/// Snapshots a process or task and executes its migration.
///
/// # Safety
///
/// `leader` and `mgctx` must be valid, prepared, and live. Callers migrating
/// more than one thread must hold cgroup_threadgroup_rwsem.
#[export]
unsafe extern "C" fn cgroup_migrate(
    leader: *mut Task,
    threadgroup: bool,
    mgctx: *mut CgroupMgctx,
) -> c_int {
    if !admit(Entry::Migrate) {
        return EIO;
    }
    if !progress(Entry::Migrate) {
        return EIO;
    }

    // SAFETY: The snapshot and source selection require css_set_lock.
    unsafe { lock_csets() };
    let mut task = leader;
    loop {
        // SAFETY: The caller and held lock keep the task and context live.
        unsafe { cgroup_migrate_add_task(task, mgctx) };
        if !threadgroup {
            break;
        }
        // SAFETY: A live threadgroup exposes a stable thread list.
        task = unsafe { next_thread(task) };
        if task.is_null() {
            break;
        }
    }
    // SAFETY: Balance the snapshot critical section before callbacks.
    unsafe { unlock_csets() };

    // SAFETY: The prepared context is valid for one execute transition.
    let ret = unsafe { cgroup_migrate_execute(mgctx) };
    if ret != 0 {
        rollback(Entry::Migrate);
        return ret;
    }
    complete(Entry::Migrate);
    ret
}

/// Attaches a task or threadgroup by preparing and executing one migration.
///
/// # Safety
///
/// `dst_cgrp` and `leader` must remain live, and the cgroup mutex and
/// cgroup_threadgroup_rwsem must be held according to the original contract.
#[export]
unsafe extern "C" fn cgroup_attach_task(
    dst_cgrp: *mut Cgroup,
    leader: *mut Task,
    threadgroup: bool,
) -> c_int {
    if !admit(Entry::AttachTask) {
        return EIO;
    }
    if !progress(Entry::AttachTask) {
        return EIO;
    }

    let mut mgctx = MaybeUninit::<CgroupMgctx>::uninit();
    // SAFETY: The local storage is writable by the initializer.
    unsafe { init_mgctx(mgctx.as_mut_ptr()) };

    // SAFETY: Source discovery requires the css_set lock.
    unsafe { lock_csets() };
    let mut task = leader;
    loop {
        // SAFETY: The task and destination are live under both locks.
        let cset = unsafe { task_css_set(task) };
        // SAFETY: The migration context is initialized and all objects live.
        unsafe { cgroup_migrate_add_src(cset, dst_cgrp, mgctx.as_mut_ptr()) };
        if !threadgroup {
            break;
        }
        // SAFETY: Threadgroup migration holds the threadgroup rwsem.
        task = unsafe { next_thread(task) };
        if task.is_null() {
            break;
        }
    }
    // SAFETY: Balance source discovery before destination lookup.
    unsafe { unlock_csets() };

    // SAFETY: The initialized context contains only valid preloaded sources.
    let mut ret = unsafe { cgroup_migrate_prepare_dst(mgctx.as_mut_ptr()) };
    if ret == 0 {
        // SAFETY: Every prepared destination is pinned and ready to execute.
        ret = unsafe { cgroup_migrate(leader, threadgroup, mgctx.as_mut_ptr()) };
    }
    // SAFETY: Cleanup consumes every preload in both success and failure.
    unsafe { cgroup_migrate_finish(mgctx.as_mut_ptr()) };

    if ret == 0 {
        // SAFETY: The migration is committed and all objects remain live.
        unsafe { trace_attach(dst_cgrp, leader, threadgroup) };
        complete(Entry::AttachTask);
    } else {
        rollback(Entry::AttachTask);
    }
    ret
}

/// Resolves a PID, rejects forbidden tasks, and locks the migration window.
///
/// # Safety
///
/// `buf` and `lock_mode` must be valid, the cgroup mutex must be held, and
/// the caller must release the returned task with
/// `cgroup_procs_write_finish()`.
#[export]
unsafe extern "C" fn cgroup_procs_write_start(
    buf: *mut crate::ffi::c_char,
    threadgroup: bool,
    lock_mode: *mut LockMode,
) -> *mut Task {
    if !admit(Entry::ProcsStart) {
        // SAFETY: `-EIO` is a valid negative errno pointer.
        return unsafe { error_task(EIO) };
    }
    if !progress(Entry::ProcsStart) {
        // SAFETY: `-EIO` is a valid negative errno pointer.
        return unsafe { error_task(EIO) };
    }

    let mut pid = 0;
    // SAFETY: The caller supplies mutable input storage.
    if unsafe { parse_pid(buf, &mut pid) } != 0 || pid < 0 {
        complete(Entry::ProcsStart);
        // SAFETY: `-EINVAL` is a valid negative errno pointer.
        return unsafe { error_task(EINVAL) };
    }

    loop {
        // SAFETY: RCU protects task lookup through the reference acquisition.
        unsafe { rcu_read_lock() };
        let mut task = if pid != 0 {
            // SAFETY: This runs inside the RCU read-side critical section.
            let found = unsafe { find_task_by_vpid(pid) };
            if found.is_null() {
                // SAFETY: Balance the RCU read-side critical section.
                unsafe { rcu_read_unlock() };
                complete(Entry::ProcsStart);
                // SAFETY: `-ESRCH` is a valid negative errno pointer.
                return unsafe { error_task(ESRCH) };
            }
            found
        } else {
            // SAFETY: The current task is live for this RCU critical section.
            unsafe { current_task() }
        };

        if threadgroup {
            // SAFETY: Threadgroup lookup pins the group leader under RCU.
            task = unsafe { (*task).group_leader };
        }

        // SAFETY: The live task's migration-forbidden fields are stable here.
        let forbidden = unsafe {
            (*task).no_cgroup_migration() != 0 || ((*task).flags & PF_NO_SETAFFINITY) != 0
        };
        if forbidden {
            // SAFETY: Balance the RCU critical section before returning.
            unsafe { rcu_read_unlock() };
            complete(Entry::ProcsStart);
            // SAFETY: `-EINVAL` is a valid negative errno pointer.
            return unsafe { error_task(EINVAL) };
        }
        // SAFETY: RCU keeps the task live while its reference is acquired.
        unsafe { get_task(task) };
        // SAFETY: The reference now keeps the task live after RCU unlock.
        unsafe { rcu_read_unlock() };

        // SAFETY: The caller holds cgroup_mutex as required by the original.
        unsafe { assert_cgroup_mutex() };
        // SAFETY: Lock selection is stable for the live task.
        let mode = if pid != 0 || threadgroup {
            // SAFETY: This read observes the global feature flag.
            if unsafe { per_threadgroup_enabled() } {
                ATTACH_LOCK_PER_THREADGROUP
            } else {
                ATTACH_LOCK_GLOBAL
            }
        } else {
            ATTACH_LOCK_NONE
        };
        // SAFETY: The caller supplies writable lock-mode storage.
        unsafe { *lock_mode = mode };
        // SAFETY: The task reference and caller locks allow this acquisition.
        unsafe { attach_lock(mode, task) };

        if threadgroup {
            // SAFETY: The selected task is locked against exec and fork.
            if unsafe { !thread_group_leader(task) } {
                // SAFETY: Undo the rejected task's lock and reference.
                unsafe {
                    attach_unlock(mode, task);
                    put_task(task);
                };
                continue;
            }
        }

        complete(Entry::ProcsStart);
        return task;
    }
}

/// Releases the task reference and attach lock acquired by proc-write setup.
///
/// # Safety
///
/// `task` must be the exact successful result of
/// `cgroup_procs_write_start()` with the same `lock_mode`.
#[export]
unsafe extern "C" fn cgroup_procs_write_finish(task: *mut Task, lock_mode: LockMode) {
    if !admit(Entry::ProcsFinish) {
        return;
    }
    if !progress(Entry::ProcsFinish) {
        return;
    }

    // SAFETY: The caller holds the exact attach lock selected for `task`.
    unsafe { attach_unlock(lock_mode, task) };
    // SAFETY: The caller owns the exact task reference from start.
    unsafe { put_task(task) };
    complete(Entry::ProcsFinish);
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Resets focused counters and armed failure state.
#[export]
extern "C" fn rust_cgroup_migration_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Selects unrestricted or current-task-isolated observation.
#[export]
extern "C" fn rust_cgroup_migration_test_scope(isolated: bool) {
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
    if isolated {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    } else {
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Opens or closes an explicit production-call observation window.
#[export]
extern "C" fn rust_cgroup_migration_test_capture(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure for the current task.
#[export]
extern "C" fn rust_cgroup_migration_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_cgroup_migration_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_cgroup_migration_test_count(entry: u32, stage: u32) -> u32 {
    let Some(entry) = Entry::from_u32(entry) else {
        return 0;
    };
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    COUNTS[entry.index() * STAGE_COUNT + stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or observation state remains.
#[export]
extern "C" fn rust_cgroup_migration_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
        && !CAPTURE_ACTIVE.load(Ordering::Acquire)
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. Every path
/// consumes that failure before argument dereference or state mutation.
#[export]
unsafe extern "C" fn rust_cgroup_migration_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_ACTIVE.store(true, Ordering::Release);
    let mut lock_mode = ATTACH_LOCK_NONE;
    // SAFETY: The armed failure returns before each direct entry dereferences
    // the invalid arguments below or changes live migration state.
    unsafe {
        match entry {
            Entry::AddTask => {
                cgroup_migrate_add_task(ptr::null_mut(), ptr::null_mut());
            }
            Entry::TasksetFirst => {
                let _ = cgroup_taskset_first(ptr::null_mut(), ptr::null_mut());
            }
            Entry::TasksetNext => {
                let _ = cgroup_taskset_next(ptr::null_mut(), ptr::null_mut());
            }
            Entry::Execute => {
                let _ = cgroup_migrate_execute(ptr::null_mut());
            }
            Entry::VetDst => {
                let _ = cgroup_migrate_vet_dst(ptr::null_mut());
            }
            Entry::Finish => {
                cgroup_migrate_finish(ptr::null_mut());
            }
            Entry::AddSrc => {
                cgroup_migrate_add_src(ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
            }
            Entry::PrepareDst => {
                let _ = cgroup_migrate_prepare_dst(ptr::null_mut());
            }
            Entry::Migrate => {
                let _ = cgroup_migrate(ptr::null_mut(), false, ptr::null_mut());
            }
            Entry::AttachTask => {
                let _ = cgroup_attach_task(ptr::null_mut(), ptr::null_mut(), false);
            }
            Entry::ProcsStart => {
                let _ = cgroup_procs_write_start(ptr::null_mut(), false, &mut lock_mode);
            }
            Entry::ProcsFinish => {
                cgroup_procs_write_finish(ptr::null_mut(), ATTACH_LOCK_NONE);
            }
        }
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_TASK_MIGRATION_STATE_KUNIT_TEST)]
/// Observes every entry and stage through the shared synthetic state path.
#[export]
extern "C" fn rust_cgroup_migration_test_observe_all() {
    CAPTURE_ACTIVE.store(true, Ordering::Release);
    for entry in [
        Entry::AddTask,
        Entry::TasksetFirst,
        Entry::TasksetNext,
        Entry::Execute,
        Entry::VetDst,
        Entry::Finish,
        Entry::AddSrc,
        Entry::PrepareDst,
        Entry::Migrate,
        Entry::AttachTask,
        Entry::ProcsStart,
        Entry::ProcsFinish,
    ] {
        observe_synthetic(entry);
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

const _: () = {
    assert!(Entry::AddTask as u32 == 1);
    assert!(Entry::ProcsFinish as u32 == 12);
    assert!(STAGE_COMPLETE == 3);
};
