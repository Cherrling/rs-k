// SPDX-License-Identifier: GPL-2.0-only

//! Native cgroup release state.
//!
//! Rust owns rmdir admission, dying and released state transitions, offline
//! confirmation, ancestor accounting, callback order, work publication,
//! cgroup and subsystem-state destruction, hierarchy-root teardown, and final
//! free order. C retains layouts, reference counts, locks, list and RCU
//! mechanics, workqueue and IDR primitives, callback ABI, tracepoints,
//! notifiers, and complete fallback implementations.

// This is a narrow C FFI boundary over validated cgroup and subsystem layouts.
#![allow(clippy::cast_lossless)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::ptr_as_ptr)]
#![allow(clippy::ref_as_ptr)]
#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(clippy::unnecessary_safety_comment)]

use crate::bindings;
use crate::ffi::c_int;
use core::ptr;
use macros::export;

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Cgroup = bindings::cgroup;
type CgroupRoot = bindings::cgroup_root;
type CgroupSubsys = bindings::cgroup_subsys;
type CgroupSubsysState = bindings::cgroup_subsys_state;
type PercpuRef = bindings::percpu_ref;
type Work = bindings::work_struct;

const CGROUP_SUBSYS_COUNT: usize = bindings::cgroup_subsys_id_CGROUP_SUBSYS_COUNT as usize;
const CSS_ONLINE: u32 = bindings::CSS_ONLINE;
const CSS_RELEASED: u32 = bindings::CSS_RELEASED;
const CSS_DYING: u32 = bindings::CSS_DYING;
const CGRP_FROZEN_BIT: u32 = bindings::CGRP_FROZEN;

const EIO: c_int = -(bindings::EIO as c_int);
const EBUSY: c_int = -(bindings::EBUSY as c_int);

const ENTRY_CGROUP_FREE_ROOT: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_FREE_ROOT;
const ENTRY_CGROUP_DESTROY_ROOT: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_DESTROY_ROOT;
const ENTRY_OFFLINE_CSS: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_OFFLINE_CSS;
const ENTRY_CSS_RELEASE: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_RELEASE;
const ENTRY_CSS_KILLED_REF: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_KILLED_REF;
const ENTRY_CSS_KILLED_WORK: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_KILLED_WORK;
const ENTRY_KILL_CSS_SYNC: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_SYNC;
const ENTRY_KILL_CSS_FINISH: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_FINISH;
const ENTRY_KILL_CSS_FINISH_WORK: u32 =
    bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_KILL_CSS_FINISH_WORK;
const ENTRY_CSS_RELEASE_WORK: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_RELEASE_WORK;
const ENTRY_CSS_FREE_WORK: u32 = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CSS_FREE_WORK;
const ENTRY_CGROUP_DESTROY_LOCKED: u32 =
    bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_CGROUP_DESTROY_LOCKED;

const STAGE_ENTRY: u32 = bindings::RUST_CGROUP_RELEASE_TEST_STAGE_ENTRY;
const STAGE_PROGRESS: u32 = bindings::RUST_CGROUP_RELEASE_TEST_STAGE_PROGRESS;
const STAGE_ROLLBACK: u32 = bindings::RUST_CGROUP_RELEASE_TEST_STAGE_ROLLBACK;
const STAGE_COMPLETE: u32 = bindings::RUST_CGROUP_RELEASE_TEST_STAGE_COMPLETE;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    FreeRoot = ENTRY_CGROUP_FREE_ROOT,
    DestroyRoot = ENTRY_CGROUP_DESTROY_ROOT,
    Offline = ENTRY_OFFLINE_CSS,
    Release = ENTRY_CSS_RELEASE,
    KilledRef = ENTRY_CSS_KILLED_REF,
    KilledWork = ENTRY_CSS_KILLED_WORK,
    KillSync = ENTRY_KILL_CSS_SYNC,
    KillFinish = ENTRY_KILL_CSS_FINISH,
    KillFinishWork = ENTRY_KILL_CSS_FINISH_WORK,
    ReleaseWork = ENTRY_CSS_RELEASE_WORK,
    FreeWork = ENTRY_CSS_FREE_WORK,
    DestroyLocked = ENTRY_CGROUP_DESTROY_LOCKED,
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(entry: u32) -> Option<Self> {
        match entry {
            ENTRY_CGROUP_FREE_ROOT => Some(Self::FreeRoot),
            ENTRY_CGROUP_DESTROY_ROOT => Some(Self::DestroyRoot),
            ENTRY_OFFLINE_CSS => Some(Self::Offline),
            ENTRY_CSS_RELEASE => Some(Self::Release),
            ENTRY_CSS_KILLED_REF => Some(Self::KilledRef),
            ENTRY_CSS_KILLED_WORK => Some(Self::KilledWork),
            ENTRY_KILL_CSS_SYNC => Some(Self::KillSync),
            ENTRY_KILL_CSS_FINISH => Some(Self::KillFinish),
            ENTRY_KILL_CSS_FINISH_WORK => Some(Self::KillFinishWork),
            ENTRY_CSS_RELEASE_WORK => Some(Self::ReleaseWork),
            ENTRY_CSS_FREE_WORK => Some(Self::FreeWork),
            ENTRY_CGROUP_DESTROY_LOCKED => Some(Self::DestroyLocked),
            _ => None,
        }
    }

    const fn index(self) -> usize {
        self as usize - 1
    }
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = bindings::RUST_CGROUP_RELEASE_TEST_ENTRY_COUNT as usize;
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return;
    }
    let index = entry.index() * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST))]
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

// SAFETY: The caller must hold the cgroup mutex.
unsafe fn assert_cgroup_mutex() {
    unsafe { bindings::rust_helper_cgroup_release_state_assert_cgroup_mutex() };
}

// SAFETY: The caller must not already hold the cgroup mutex on this CPU.
unsafe fn lock_cgroup() {
    unsafe { bindings::rust_helper_cgroup_release_state_lock_cgroup() };
}

// SAFETY: The caller must hold the cgroup mutex on this CPU.
unsafe fn unlock_cgroup() {
    unsafe { bindings::rust_helper_cgroup_release_state_unlock_cgroup() };
}

// SAFETY: This call has no memory-validity requirements.
unsafe fn smp_mb() {
    unsafe { bindings::rust_helper_cgroup_release_state_smp_mb() };
}

// SAFETY: The caller must not already hold the css_set lock on this CPU.
unsafe fn lock_cset() {
    unsafe { bindings::rust_helper_cgroup_release_state_lock_cset() };
}

// SAFETY: The caller must hold the css_set lock on this CPU.
unsafe fn unlock_cset() {
    unsafe { bindings::rust_helper_cgroup_release_state_unlock_cset() };
}

// SAFETY: This call has no memory-validity requirements.
unsafe fn warn(condition: bool) {
    unsafe { bindings::rust_helper_cgroup_release_state_warn(condition) };
}

// SAFETY: This call has no memory-validity requirements.
unsafe fn bug(condition: bool) {
    unsafe { bindings::rust_helper_cgroup_release_state_bug(condition) };
}

// SAFETY: `css` must remain live for the duration of the call.
unsafe fn css_is_self(css: *mut CgroupSubsysState) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_css_is_self(css) }
}

// SAFETY: `css` must remain live for the duration of the call.
unsafe fn css_is_dying(css: *mut CgroupSubsysState) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_css_is_dying(css) }
}

// SAFETY: `css` must remain live for the duration of the call.
unsafe fn css_is_online(css: *mut CgroupSubsysState) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_css_is_online(css) }
}

// SAFETY: `css` must remain live for the duration of the call.
unsafe fn css_is_populated(css: *mut CgroupSubsysState) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_css_is_populated(css) }
}

// SAFETY: `css` must remain live for the duration of the call.
unsafe fn css_has_online_children(css: *mut CgroupSubsysState) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_css_has_online_children(css) }
}

// SAFETY: `css` must remain live and own valid directory state.
unsafe fn css_clear_dir(css: *mut CgroupSubsysState) {
    unsafe { bindings::rust_helper_cgroup_release_state_css_clear_dir(css) };
}

// SAFETY: `css` must remain live and own valid rstat state.
unsafe fn css_rstat_exit(css: *mut CgroupSubsysState) {
    unsafe { bindings::rust_helper_cgroup_release_state_css_rstat_exit(css) };
}

// SAFETY: `css` must remain live and own valid rstat state.
unsafe fn css_rstat_flush(css: *mut CgroupSubsysState) {
    unsafe { bindings::rust_helper_cgroup_release_state_css_rstat_flush(css) };
}

// SAFETY: `css` must hold a valid base reference.
unsafe fn css_get(css: *mut CgroupSubsysState) {
    unsafe { bindings::rust_helper_cgroup_release_state_css_get(css) };
}

// SAFETY: The caller must own one reference to `css`.
unsafe fn css_put(css: *mut CgroupSubsysState) {
    unsafe { bindings::rust_helper_cgroup_release_state_css_put(css) };
}

// SAFETY: The caller must own one reference to `cgrp`.
unsafe fn cgroup_put(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_cgroup_put(cgrp) };
}

// SAFETY: `ssid` must be in the configured subsystem range.
unsafe fn css_at(cgrp: *mut Cgroup, ssid: u32) -> *mut CgroupSubsysState {
    unsafe { bindings::rust_helper_cgroup_release_state_css_at(cgrp, ssid) }
}

// SAFETY: `refp` must be embedded in a valid subsystem-state reference.
unsafe fn css_from_ref(refp: *mut PercpuRef) -> *mut CgroupSubsysState {
    unsafe { bindings::rust_helper_cgroup_release_state_css_from_ref(refp) }
}

// SAFETY: `work` must be embedded in a valid destroy work item.
unsafe fn css_from_destroy_work(work: *mut Work) -> *mut CgroupSubsysState {
    unsafe { bindings::rust_helper_cgroup_release_state_css_from_destroy_work(work) }
}

// SAFETY: `work` must be embedded in a valid RCU destroy work item.
unsafe fn css_from_free_work(work: *mut Work) -> *mut CgroupSubsysState {
    unsafe { bindings::rust_helper_cgroup_release_state_css_from_free_work(work) }
}

// SAFETY: `work` must be embedded in a valid finish work item.
unsafe fn css_from_finish_work(work: *mut Work) -> *mut CgroupSubsysState {
    unsafe { bindings::rust_helper_cgroup_release_state_css_from_finish_work(work) }
}

// SAFETY: `cgrp` must remain live for the duration of the call.
unsafe fn cgroup_parent(cgrp: *mut Cgroup) -> *mut Cgroup {
    unsafe { bindings::rust_helper_cgroup_release_state_cgroup_parent(cgrp) }
}

// SAFETY: `cgrp` must remain live for the duration of the call.
unsafe fn on_dfl(cgrp: *mut Cgroup) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_on_dfl(cgrp) }
}

// SAFETY: `cgrp` must remain live for the duration of the call.
unsafe fn is_threaded(cgrp: *mut Cgroup) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_is_threaded(cgrp) }
}

// SAFETY: `css` must have initialized child-list storage.
unsafe fn css_children_empty(css: *mut CgroupSubsysState) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_css_children_empty(css) }
}

// SAFETY: `root` must have initialized root-list storage.
unsafe fn root_list_empty(root: *mut CgroupRoot) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_root_list_empty(root) }
}

// SAFETY: This call has no memory-validity requirements.
unsafe fn have_favordynmods() -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_have_favordynmods() }
}

// SAFETY: The cgroup mutex must be held and `cgrp` must remain live.
unsafe fn has_tasks(cgrp: *mut Cgroup) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_has_tasks(cgrp) }
}

// SAFETY: The css_set lock must be held and cset links must remain live.
unsafe fn mark_csets_dead(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_mark_csets_dead(cgrp) };
}

// SAFETY: The cgroup mutex must be held and `ssid` must be valid.
unsafe fn clear_subsys(cgrp: *mut Cgroup, ssid: u32) {
    unsafe { bindings::rust_helper_cgroup_release_state_clear_subsys(cgrp, ssid) };
}

// SAFETY: `cgrp` must have initialized offline-wait storage.
unsafe fn wake_offline(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_wake_offline(cgrp) };
}

// SAFETY: The cgroup mutex must be held and `ssid` must be valid.
unsafe fn dec_dying_subsys(cgrp: *mut Cgroup, ssid: u32) {
    unsafe { bindings::rust_helper_cgroup_release_state_dec_dying_subsys(cgrp, ssid) };
}

// SAFETY: The cgroup mutex must be held and `ssid` must be valid.
unsafe fn inc_dying_subsys(cgrp: *mut Cgroup, ssid: u32) {
    unsafe { bindings::rust_helper_cgroup_release_state_inc_dying_subsys(cgrp, ssid) };
}

// SAFETY: The cgroup mutex must be held and `cgrp` must remain live.
unsafe fn dec_descendants(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_dec_descendants(cgrp) };
}

// SAFETY: Both the cgroup mutex and css_set lock must be held.
unsafe fn inc_dying_descendants(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_inc_dying_descendants(cgrp) };
}

// SAFETY: Both the cgroup mutex and css_set lock must be held.
unsafe fn dec_dying_descendants(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_dec_dying_descendants(cgrp) };
}

// SAFETY: Both the cgroup mutex and css_set lock must be held.
unsafe fn dec_frozen_descendants(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_dec_frozen_descendants(cgrp) };
}

// SAFETY: The cgroup mutex and css_set lock must be held.
unsafe fn dec_threaded_children(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_dec_threaded_children(cgrp) };
}

// SAFETY: `root` must have an initialized cgroup counter.
unsafe fn root_nr_cgrps_nonzero(root: *mut CgroupRoot) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_root_nr_cgrps_nonzero(root) }
}

// SAFETY: `root` must have an initialized cgroup counter.
unsafe fn dec_root_nr_cgrps(root: *mut CgroupRoot) {
    unsafe { bindings::rust_helper_cgroup_release_state_dec_root_nr_cgrps(root) };
}

// SAFETY: The cgroup mutex must be held and `cgrp->kn` must be live.
unsafe fn clear_kn_priv(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_clear_kn_priv(cgrp) };
}

// SAFETY: `css` must be linked on its parent's RCU sibling list.
unsafe fn list_del_rcu_css(css: *mut CgroupSubsysState) {
    unsafe { bindings::rust_helper_cgroup_release_state_list_del_rcu_css(css) };
}

// SAFETY: `root` must be linked on the RCU hierarchy-root list.
unsafe fn list_del_rcu_root(root: *mut CgroupRoot) {
    unsafe { bindings::rust_helper_cgroup_release_state_list_del_rcu_root(root) };
}

// SAFETY: The cgroup mutex must be held and cset links must remain live.
unsafe fn root_links(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_root_links(cgrp) };
}

// SAFETY: The cgroup mutex must be held and the root count must be nonzero.
unsafe fn root_count_dec() {
    unsafe { bindings::rust_helper_cgroup_release_state_root_count_dec() };
}

// SAFETY: The cgroup mutex must be held and `root` must be live.
unsafe fn exit_root_id(root: *mut CgroupRoot) {
    unsafe { bindings::rust_helper_cgroup_release_state_exit_root_id(root) };
}

// SAFETY: `root` must remain live for the duration of the call.
unsafe fn trace_destroy_root(root: *mut CgroupRoot) {
    unsafe { bindings::rust_helper_cgroup_release_state_trace_destroy_root(root) };
}

// SAFETY: `cgrp` must remain live for the duration of the call.
unsafe fn trace_release(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_trace_release(cgrp) };
}

// SAFETY: The cgroup mutex must be held and `cgrp` must remain live.
unsafe fn lifetime_notifier(cgrp: *mut Cgroup) -> c_int {
    unsafe { bindings::rust_helper_cgroup_release_state_lifetime_notifier(cgrp) }
}

// SAFETY: The cgroup mutex must be held and `root` must remain live.
unsafe fn rebind_root_subsystems(root: *mut CgroupRoot) -> c_int {
    unsafe { bindings::rust_helper_cgroup_release_state_rebind_root_subsystems(root) }
}

// SAFETY: The cgroup mutex must be held and `root` must remain live.
unsafe fn favor_dynmods(root: *mut CgroupRoot, favor: bool) {
    unsafe { bindings::rust_helper_cgroup_release_state_favor_dynmods(root, favor) };
}

// SAFETY: The cgroup mutex is released and acquired before this helper returns.
unsafe fn lock_drain_offline(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_lock_drain_offline(cgrp) };
}

// SAFETY: `refp` must no longer be active and was initialized successfully.
unsafe fn percpu_ref_exit(refp: *mut PercpuRef) {
    unsafe { bindings::rust_helper_cgroup_release_state_percpu_ref_exit(refp) };
}

// SAFETY: `refp` must remain live for the duration of the call.
unsafe fn percpu_ref_dying(refp: *mut PercpuRef) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_percpu_ref_dying(refp) }
}

// SAFETY: `refp` must remain live and `confirm` must be a valid callback.
unsafe fn percpu_ref_kill_confirm(
    refp: *mut PercpuRef,
    confirm: Option<unsafe extern "C" fn(*mut PercpuRef)>,
) {
    unsafe { bindings::rust_helper_cgroup_release_state_percpu_ref_kill_confirm(refp, confirm) };
}

// SAFETY: `refp` must remain live and own its initial reference.
unsafe fn percpu_ref_kill(refp: *mut PercpuRef) {
    unsafe { bindings::rust_helper_cgroup_release_state_percpu_ref_kill(refp) };
}

// SAFETY: The cgroup mutex must be held and `css` must remain live.
unsafe fn atomic_dec_online_cnt(css: *mut CgroupSubsysState) -> bool {
    unsafe { bindings::rust_helper_cgroup_release_state_atomic_dec_online_cnt(css) }
}

// SAFETY: `css` must remain live and `callback` must be a valid work callback.
unsafe fn queue_release_work(
    css: *mut CgroupSubsysState,
    callback: Option<unsafe extern "C" fn(*mut Work)>,
) {
    unsafe { bindings::rust_helper_cgroup_release_state_queue_release_work(css, callback) };
}

// SAFETY: `css` must remain live and `callback` must be a valid RCU work callback.
unsafe fn queue_killed_work(
    css: *mut CgroupSubsysState,
    callback: Option<unsafe extern "C" fn(*mut Work)>,
) {
    unsafe { bindings::rust_helper_cgroup_release_state_queue_killed_work(css, callback) };
}

// SAFETY: `css` must remain live and `callback` must be a valid RCU work callback.
unsafe fn queue_free_work(
    css: *mut CgroupSubsysState,
    callback: Option<unsafe extern "C" fn(*mut Work)>,
) {
    unsafe { bindings::rust_helper_cgroup_release_state_queue_free_work(css, callback) };
}

// SAFETY: The cgroup mutex must be held and `ss` must remain live.
unsafe fn css_idr_remove(ss: *mut CgroupSubsys, id: c_int) {
    unsafe { bindings::rust_helper_cgroup_release_state_css_idr_remove(ss, id) };
}

// SAFETY: The cgroup mutex must be held and `ss` must remain live.
unsafe fn css_idr_replace(ss: *mut CgroupSubsys, id: c_int) {
    unsafe { bindings::rust_helper_cgroup_release_state_css_idr_replace(ss, id) };
}

// SAFETY: The cgroup mutex must be held and `cgrp` must remain live.
unsafe fn check_for_release(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_check_for_release(cgrp) };
}

// SAFETY: `cgrp` must no longer be visible and retain valid cgroup1 state.
unsafe fn cgroup1_pidlist_destroy(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_cgroup1_pidlist_destroy(cgrp) };
}

// SAFETY: `cgrp` must have initialized release-agent work.
unsafe fn cancel_release_agent(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_cancel_release_agent(cgrp) };
}

// SAFETY: `cgrp` must have initialized BPF storage state.
unsafe fn bpf_cgrp_storage(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_bpf_cgrp_storage(cgrp) };
}

// SAFETY: The caller must own the kernfs-node reference.
unsafe fn kernfs_put(kn: *mut bindings::kernfs_node) {
    unsafe { bindings::rust_helper_cgroup_release_state_kernfs_put(kn) };
}

// SAFETY: `kn` must be live and owned by the caller.
unsafe fn kernfs_remove(kn: *mut bindings::kernfs_node) {
    unsafe { bindings::rust_helper_cgroup_release_state_kernfs_remove(kn) };
}

// SAFETY: `root` must no longer be active and remain live.
unsafe fn kernfs_destroy_root(root: *mut bindings::kernfs_root) {
    unsafe { bindings::rust_helper_cgroup_release_state_kernfs_destroy_root(root) };
}

// SAFETY: `cgrp` must no longer be visible and retain valid PSI state.
unsafe fn psi_cgroup(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_psi_cgroup(cgrp) };
}

// SAFETY: The caller must own the last reference to a non-root cgroup.
unsafe fn kfree_cgroup(cgrp: *mut Cgroup) {
    unsafe { bindings::rust_helper_cgroup_release_state_kfree_cgroup(cgrp) };
}

// SAFETY: The caller must own the last reference to a cgroup root.
unsafe fn kfree_rcu_root(root: *mut CgroupRoot) {
    unsafe { bindings::rust_helper_cgroup_release_state_kfree_rcu_root(root) };
}

/// Frees one cgroup root through the retained RCU primitive.
///
/// # Safety
///
/// `root` must be the last reference to a detached cgroup hierarchy root.
#[export]
unsafe extern "C" fn cgroup_free_root(root: *mut CgroupRoot) {
    if !admit(Entry::FreeRoot) {
        return;
    }
    if !progress(Entry::FreeRoot) {
        return;
    }

    // SAFETY: The root is detached and owned by this release path.
    unsafe { kfree_rcu_root(root) };
    complete(Entry::FreeRoot);
}

/// Releases one cgroup hierarchy root after its last reference drops.
///
/// # Safety
///
/// `root` must be the detached root being freed and the caller must not hold
/// the cgroup mutex.
#[export]
unsafe extern "C" fn cgroup_destroy_root(root: *mut CgroupRoot) {
    if !admit(Entry::DestroyRoot) {
        return;
    }
    if !progress(Entry::DestroyRoot) {
        return;
    }

    // SAFETY: The tracepoint accepts the live hierarchy root.
    unsafe { trace_destroy_root(root) };
    // SAFETY: The helper acquires cgroup_mutex and waits for default-root CSS
    // offline work, returning with cgroup_mutex held.
    unsafe {
        lock_drain_offline(ptr::addr_of_mut!(bindings::cgrp_dfl_root.cgrp));
    }

    // SAFETY: The caller owns the last root reference.
    let cgrp = unsafe { ptr::addr_of_mut!((*root).cgrp) };
    // SAFETY: A live root must contain no cgroups when destroyed.
    let nonempty = unsafe { root_nr_cgrps_nonzero(root) };
    // SAFETY: This preserves the fatal root invariant.
    unsafe { bug(nonempty) };
    // SAFETY: The root CSS must have no remaining child CSSes.
    let has_children = unsafe { !css_children_empty(ptr::addr_of_mut!((*cgrp).self_)) };
    // SAFETY: This preserves the fatal child invariant.
    unsafe { bug(has_children) };

    // SAFETY: The cgroup mutex protects the lifetime notifier transition.
    let ret = unsafe { lifetime_notifier(cgrp) };
    // SAFETY: Report a notifier error without changing teardown progress.
    unsafe { warn(ret != 0) };

    // SAFETY: Rebind runs under the held cgroup mutex.
    let ret = unsafe { rebind_root_subsystems(root) };
    // SAFETY: Preserve the retained rebind diagnostic.
    unsafe { warn(ret != 0) };

    // SAFETY: Root cset links are released under both retained locks.
    unsafe { root_links(cgrp) };

    // SAFETY: The root list node must remain linked before removal.
    let empty = unsafe { root_list_empty(root) };
    // SAFETY: Preserve the retained root-list diagnostic.
    unsafe { warn(empty) };
    // SAFETY: The cgroup mutex protects the root-list removal.
    unsafe { list_del_rcu_root(root) };
    // SAFETY: Removing this root reduces the active root count.
    unsafe { root_count_dec() };

    // SAFETY: Read the global dynmods preference under the cgroup mutex.
    if unsafe { !have_favordynmods() } {
        // SAFETY: The root is live and the cgroup mutex is held.
        unsafe { favor_dynmods(root, false) };
    }
    // SAFETY: The root ID is live and the cgroup mutex is held.
    unsafe { exit_root_id(root) };
    // SAFETY: Only root accounting needs the cgroup mutex.
    unsafe { unlock_cgroup() };

    // SAFETY: The root is no longer visible and owns its kernfs root.
    unsafe { kernfs_destroy_root((*root).kf_root) };
    // SAFETY: The hierarchy root is now detached and ready for RCU free.
    unsafe { cgroup_free_root(root) };
    complete(Entry::DestroyRoot);
}

/// Offlines one online subsystem state and wakes offline waiters.
///
/// # Safety
///
/// `css` must remain live and the caller must hold the cgroup mutex.
#[export]
unsafe extern "C" fn offline_css(css: *mut CgroupSubsysState) {
    if !admit(Entry::Offline) {
        return;
    }
    if !progress(Entry::Offline) {
        return;
    }

    // SAFETY: The caller holds the cgroup mutex.
    unsafe { assert_cgroup_mutex() };
    // SAFETY: The online state is protected by the cgroup mutex.
    if unsafe { !css_is_online(css) } {
        complete(Entry::Offline);
        return;
    }

    // SAFETY: Only an online CSS has a valid subsystem and cgroup.
    let ss = unsafe { (*css).ss };
    // SAFETY: Invoke the retained callback before clearing online state.
    if let Some(callback) = unsafe { (*ss).css_offline } {
        // SAFETY: The callback follows the retained CSS ABI.
        unsafe { callback(css) };
    }

    // SAFETY: The cgroup mutex excludes competing transition writers.
    unsafe {
        (*css).flags &= !CSS_ONLINE;
    };
    // SAFETY: The subsystem identifier is stable for this live CSS.
    let ssid = unsafe { (*ss).id as u32 };
    let cgrp = unsafe { (*css).cgroup };
    // SAFETY: The cgroup mutex protects subsystem publication.
    unsafe { clear_subsys(cgrp, ssid) };
    // SAFETY: Clearing subsystem publication wakes offline waiters.
    unsafe { wake_offline(cgrp) };
    complete(Entry::Offline);
}

/// Schedules the RCU-safe release stage for a zeroed subsystem reference.
///
/// # Safety
///
/// `refp` must be the embedded reference of a valid dying CSS.
#[export]
unsafe extern "C" fn css_release(refp: *mut PercpuRef) {
    if !admit(Entry::Release) {
        return;
    }
    if !progress(Entry::Release) {
        return;
    }

    // SAFETY: The reference is embedded in a live subsystem state.
    let css = unsafe { css_from_ref(refp) };
    // SAFETY: Initialize the work item with this Rust callback and queue it.
    unsafe { queue_release_work(css, Some(css_release_work_fn)) };
    complete(Entry::Release);
}

/// Confirms one subsystem reference kill and queues offline work when last.
///
/// # Safety
///
/// `refp` must be the embedded reference of a valid dying CSS.
#[export]
unsafe extern "C" fn css_killed_ref_fn(refp: *mut PercpuRef) {
    if !admit(Entry::KilledRef) {
        return;
    }
    if !progress(Entry::KilledRef) {
        return;
    }

    // SAFETY: The reference is embedded in a live subsystem state.
    let css = unsafe { css_from_ref(refp) };
    // SAFETY: The atomic online count has independent synchronization.
    if unsafe { atomic_dec_online_cnt(css) } {
        // SAFETY: The work item is initialized with this Rust callback and
        // published through the retained offline workqueue.
        unsafe { queue_killed_work(css, Some(css_killed_work_fn)) };
    }
    complete(Entry::KilledRef);
}

/// Offlines a CSS and its online parents after reference confirmation.
///
/// # Safety
///
/// `work` must be the embedded RCU destroy work of a valid live CSS.
#[export]
unsafe extern "C" fn css_killed_work_fn(work: *mut Work) {
    if !admit(Entry::KilledWork) {
        return;
    }
    if !progress(Entry::KilledWork) {
        return;
    }

    // SAFETY: The RCU work item is embedded in the dying CSS.
    let mut css = unsafe { css_from_free_work(work) };
    // SAFETY: The callback acquires the mutex protecting parent links.
    unsafe { lock_cgroup() };
    loop {
        // SAFETY: The caller owns the base reference from kill_css_finish().
        unsafe { offline_css(css) };
        // SAFETY: This consumes the base reference acquired for this CSS.
        unsafe { css_put(css) };
        // SAFETY: The cgroup mutex keeps the parent alive through this read.
        let parent = unsafe { (*css).parent };
        if parent.is_null() {
            break;
        }
        // SAFETY: Each online parent contributes one online counter.
        if !unsafe { atomic_dec_online_cnt(parent) } {
            break;
        }
        css = parent;
    }
    // SAFETY: Balance the callback's cgroup mutex.
    unsafe { unlock_cgroup() };
    complete(Entry::KilledWork);
}

/// Marks one subsystem CSS dying and updates hierarchical counters.
///
/// # Safety
///
/// `css` must remain live and the caller must hold the cgroup mutex.
#[export]
unsafe extern "C" fn kill_css_sync(css: *mut CgroupSubsysState) {
    if !admit(Entry::KillSync) {
        return;
    }
    if !progress(Entry::KillSync) {
        return;
    }

    // SAFETY: The caller holds the cgroup mutex.
    unsafe { assert_cgroup_mutex() };
    // SAFETY: Re-entry leaves the existing dying transition untouched.
    if unsafe { css_is_dying(css) } {
        complete(Entry::KillSync);
        return;
    }

    // SAFETY: A non-dying subsystem CSS has an immutable subsystem pointer.
    let ss = unsafe { (*css).ss };
    // SAFETY: Invoke the retained killed callback before publishing CSS_DYING.
    if let Some(callback) = unsafe { (*ss).css_killed } {
        // SAFETY: The callback follows the retained CSS ABI.
        unsafe { callback(css) };
    }
    // SAFETY: The cgroup mutex excludes competing transition writers.
    unsafe {
        (*css).flags |= CSS_DYING;
    };
    // SAFETY: Pair with the populated-walker ordering protocol.
    unsafe { smp_mb() };
    // SAFETY: Remove the directory before disassociating the CSS.
    unsafe { css_clear_dir(css) };

    // SAFETY: The subsystem identifier is stable for this live CSS.
    let ssid = unsafe { (*ss).id as u32 };
    // SAFETY: The cgroup mutex protects hierarchical dying counters.
    unsafe {
        inc_dying_subsys((*css).cgroup, ssid);
    };
    // SAFETY: Parent CSSes and cgroups remain live under cgroup_mutex.
    let mut parent = unsafe { (*css).parent };
    while !parent.is_null() {
        // SAFETY: A dying child removes one visible descendant from its parent.
        unsafe {
            (*parent).nr_descendants -= 1;
        };
        // SAFETY: Record the dying child at every ancestor cgroup.
        unsafe { inc_dying_subsys((*parent).cgroup, ssid) };
        // SAFETY: The parent chain is stable under the held mutex.
        parent = unsafe { (*parent).parent };
    }
    complete(Entry::KillSync);
}

/// Initiates the confirmed per-CPU reference kill for one CSS.
///
/// # Safety
///
/// `css` must remain live and the caller must hold the cgroup mutex.
#[export]
unsafe extern "C" fn kill_css_finish(css: *mut CgroupSubsysState) {
    if !admit(Entry::KillFinish) {
        return;
    }
    if !progress(Entry::KillFinish) {
        return;
    }

    // SAFETY: The caller holds the cgroup mutex.
    unsafe { assert_cgroup_mutex() };
    // SAFETY: Re-entry leaves an already-killed reference untouched.
    if unsafe { percpu_ref_dying(ptr::addr_of_mut!((*css).refcnt)) } {
        complete(Entry::KillFinish);
        return;
    }

    // SAFETY: The caller owns one additional base reference for offlining.
    unsafe { css_get(css) };
    // SAFETY: Confirmation directly selects this Rust callback.
    unsafe {
        percpu_ref_kill_confirm(ptr::addr_of_mut!((*css).refcnt), Some(css_killed_ref_fn));
    }
    complete(Entry::KillFinish);
}

/// Runs the deferred finish stage and drops its pinning reference.
///
/// # Safety
///
/// `work` must be the embedded finish work of a valid live CSS.
#[export]
unsafe extern "C" fn kill_css_finish_work_fn(work: *mut Work) {
    if !admit(Entry::KillFinishWork) {
        return;
    }
    if !progress(Entry::KillFinishWork) {
        return;
    }

    // SAFETY: The work item is embedded in the live CSS it was queued for.
    let css = unsafe { css_from_finish_work(work) };
    // SAFETY: The finish transition requires the cgroup mutex.
    unsafe { lock_cgroup() };
    // SAFETY: This is the production kill-finish transition.
    unsafe { kill_css_finish(css) };
    // SAFETY: The transition no longer needs the cgroup mutex.
    unsafe { unlock_cgroup() };
    // SAFETY: This drops the pin taken by css_update_populated().
    unsafe { css_put(css) };
    complete(Entry::KillFinishWork);
}

/// Publishes release state, updates accounting, and schedules RCU free work.
///
/// # Safety
///
/// `work` must be the embedded destroy work of a valid dying CSS.
#[export]
unsafe extern "C" fn css_release_work_fn(work: *mut Work) {
    if !admit(Entry::ReleaseWork) {
        return;
    }
    if !progress(Entry::ReleaseWork) {
        return;
    }

    // SAFETY: The work item is embedded in the live CSS it was queued for.
    let css = unsafe { css_from_destroy_work(work) };
    // SAFETY: A dying subsystem or cgroup CSS has stable owners.
    let ss = unsafe { (*css).ss };
    let cgrp = unsafe { (*css).cgroup };

    // SAFETY: Release work acquires the mutex protecting CSS state.
    unsafe { lock_cgroup() };
    // SAFETY: No other release path can set this state concurrently.
    unsafe {
        (*css).flags |= CSS_RELEASED;
    };
    // SAFETY: The cgroup mutex protects sibling-list removal.
    unsafe { list_del_rcu_css(css) };

    // SAFETY: Only subsystem CSSes have a non-null subsystem owner.
    if unsafe { !css_is_self(css) } {
        // SAFETY: Flush retained rstat state before publishing the callback.
        unsafe { css_rstat_flush(css) };
        // SAFETY: The subsystem IDR and CSS identifier are live.
        unsafe { css_idr_replace(ss, (*css).id) };
        // SAFETY: Invoke the retained released callback after IDR clearing.
        if let Some(callback) = unsafe { (*ss).css_released } {
            // SAFETY: The callback follows the retained CSS ABI.
            unsafe { callback(css) };
        }

        // SAFETY: The subsystem identifier is stable for this live CSS.
        let ssid = unsafe { (*ss).id as u32 };
        // SAFETY: Drop the dying count from this cgroup first.
        unsafe { dec_dying_subsys(cgrp, ssid) };
        // SAFETY: No visible descendants may remain at this release point.
        let descendants = unsafe { (*css).nr_descendants };
        unsafe { warn(descendants != 0) };
        // SAFETY: Every ancestor cgroup records the same dying CSS.
        let mut parent_cgrp = unsafe { cgroup_parent(cgrp) };
        while !parent_cgrp.is_null() {
            // SAFETY: The ancestor count was incremented by kill_css_sync().
            unsafe { dec_dying_subsys(parent_cgrp, ssid) };
            // SAFETY: The hierarchy chain is stable under cgroup_mutex.
            parent_cgrp = unsafe { cgroup_parent(parent_cgrp) };
        }
    } else {
        // SAFETY: Trace the retained cgroup release transition.
        unsafe { trace_release(cgrp) };
        // SAFETY: Flush retained rstat state for the cgroup self CSS.
        unsafe {
            css_rstat_flush(ptr::addr_of_mut!((*cgrp).self_));
        }

        // SAFETY: The css_set lock protects dying descendant counters.
        unsafe { lock_cset() };
        // SAFETY: Remove one dying descendant from every ancestor.
        let mut parent_cgrp = unsafe { cgroup_parent(cgrp) };
        while !parent_cgrp.is_null() {
            // SAFETY: kill handling incremented this ancestor's counter.
            unsafe { dec_dying_descendants(parent_cgrp) };
            // SAFETY: The hierarchy chain remains stable under cgroup_mutex.
            parent_cgrp = unsafe { cgroup_parent(parent_cgrp) };
        }
        // SAFETY: Balance the css_set lock.
        unsafe { unlock_cset() };

        // SAFETY: Existing kernfs users rely on RCU observation of this clear.
        let kn = unsafe { (*cgrp).kn };
        if !kn.is_null() {
            // SAFETY: The cgroup mutex owns the live kernfs private pointer.
            unsafe { clear_kn_priv(cgrp) };
        }
    }

    // SAFETY: Only state publication and accounting need cgroup_mutex.
    unsafe { unlock_cgroup() };
    // SAFETY: Initialize the RCU work with this Rust callback and queue it.
    unsafe { queue_free_work(css, Some(css_free_rwork_fn)) };
    complete(Entry::ReleaseWork);
}

/// Frees a subsystem CSS or a cgroup after an RCU grace period.
///
/// # Safety
///
/// `work` must be the embedded RCU destroy work of a valid dead CSS.
#[export]
unsafe extern "C" fn css_free_rwork_fn(work: *mut Work) {
    if !admit(Entry::FreeWork) {
        return;
    }
    if !progress(Entry::FreeWork) {
        return;
    }

    // SAFETY: The RCU work item is embedded in the dead CSS.
    let css = unsafe { css_from_free_work(work) };
    // SAFETY: The dead CSS retains subsystem and cgroup owners through free.
    let ss = unsafe { (*css).ss };
    let cgrp = unsafe { (*css).cgroup };

    // SAFETY: The per-CPU reference is dead and no longer active.
    unsafe { percpu_ref_exit(ptr::addr_of_mut!((*css).refcnt)) };
    // SAFETY: The dead CSS no longer has live rstat users.
    unsafe { css_rstat_exit(css) };

    // SAFETY: Only subsystem CSSes have a valid subsystem owner.
    if unsafe { !css_is_self(css) } {
        // SAFETY: Save the parent and ID before the free callback can destroy
        // subsystem-private state.
        let parent = unsafe { (*css).parent };
        let id = unsafe { (*css).id };
        // SAFETY: Invoke the retained free callback for the final subsystem
        // object release.
        if let Some(callback) = unsafe { (*ss).css_free } {
            // SAFETY: The callback follows the retained CSS ABI.
            unsafe { callback(css) };
        }
        // SAFETY: The subsystem IDR still contains this CSS identifier.
        unsafe { css_idr_remove(ss, id) };
        // SAFETY: Drop the cgroup reference held by this CSS.
        unsafe { cgroup_put(cgrp) };
        if !parent.is_null() {
            // SAFETY: Drop the parent-CSS reference retained by this child.
            unsafe { css_put(parent) };
        }
    } else {
        // SAFETY: The cgroup root owns the hierarchy cgroup count.
        unsafe { dec_root_nr_cgrps((*cgrp).root) };
        // SAFETY: Only legacy hierarchies own cgroup1 pidlists.
        if unsafe { !on_dfl(cgrp) } {
            // SAFETY: The cgroup is dead and all pidlists can be destroyed.
            unsafe { cgroup1_pidlist_destroy(cgrp) };
        }
        // SAFETY: No release-agent work may remain after cgroup death.
        unsafe { cancel_release_agent(cgrp) };
        // SAFETY: Release retained BPF storage tied to this cgroup.
        unsafe { bpf_cgrp_storage(cgrp) };

        // SAFETY: The cgroup mutex is not held, and only the parent pointer
        // is read to choose the free path.
        let parent = unsafe { cgroup_parent(cgrp) };
        if !parent.is_null() {
            // SAFETY: Drop the parent-cgroup reference retained by this child.
            unsafe { cgroup_put(parent) };
            // SAFETY: The child owns its extra working kernfs reference.
            let kn = unsafe { (*cgrp).kn };
            unsafe { kernfs_put(kn) };
            // SAFETY: The cgroup is dead and its PSI group is no longer live.
            unsafe { psi_cgroup(cgrp) };
            // SAFETY: All child references and owned resources are gone.
            unsafe { kfree_cgroup(cgrp) };
        } else {
            // SAFETY: The root cgroup's zero reference starts root teardown.
            unsafe { cgroup_destroy_root((*cgrp).root) };
        }
    }
    complete(Entry::FreeWork);
}

/// Performs synchronous rmdir teardown and starts the per-CSS kill chain.
///
/// # Safety
///
/// `cgrp` must remain live and the caller must hold the cgroup mutex and own
/// the rmdir-owned kernfs and task constraints.
#[export]
unsafe extern "C" fn cgroup_destroy_locked(cgrp: *mut Cgroup) -> c_int {
    if !admit(Entry::DestroyLocked) {
        return EIO;
    }
    if !progress(Entry::DestroyLocked) {
        return EIO;
    }

    // SAFETY: The caller holds the cgroup mutex.
    unsafe { assert_cgroup_mutex() };
    // SAFETY: A visible task keeps the cgroup busy.
    if unsafe { has_tasks(cgrp) } {
        complete(Entry::DestroyLocked);
        return EBUSY;
    }

    // SAFETY: Any online child keeps the cgroup busy.
    let self_css = unsafe { ptr::addr_of_mut!((*cgrp).self_) };
    if unsafe { css_has_online_children(self_css) } {
        complete(Entry::DestroyLocked);
        return EBUSY;
    }

    // SAFETY: No task or child remains, so the cgroup can stop accepting
    // migration and creation.
    unsafe {
        (*cgrp).self_.flags &= !CSS_ONLINE;
    };
    // SAFETY: Mark every linked css_set dead under the retained lock helper.
    unsafe { mark_csets_dead(cgrp) };

    // SAFETY: The cgroup mutex lets this snapshot walk every enabled CSS.
    for ssid in 0..CGROUP_SUBSYS_COUNT {
        // SAFETY: The index is within the configured subsystem array.
        let css = unsafe { css_at(cgrp, ssid as u32) };
        if !css.is_null() {
            // SAFETY: The cgroup mutex protects the dying transition.
            unsafe { kill_css_sync(css) };
        }
    }

    // SAFETY: Remove the cgroup and its base directory while mutex-held.
    unsafe { css_clear_dir(self_css) };
    // SAFETY: The parent holds the cgroup's kernfs node.
    let kn = unsafe { (*cgrp).kn };
    unsafe { kernfs_remove(kn) };

    // SAFETY: A threaded cgroup is always a child cgroup.
    let parent = unsafe { cgroup_parent(cgrp) };
    if unsafe { is_threaded(cgrp) } {
        // SAFETY: Count the removal from the parent's threaded child total.
        unsafe { dec_threaded_children(parent) };
    }

    // SAFETY: Update all ancestor retirement counters atomically to readers.
    unsafe { lock_cset() };
    // SAFETY: A dying cgroup can be frozen and change ancestor frozen totals.
    let frozen = unsafe { ((*cgrp).flags & (1 << CGRP_FROZEN_BIT)) != 0 };
    let mut ancestor = parent;
    while !ancestor.is_null() {
        // SAFETY: The dying cgroup is no longer visible to users.
        unsafe { dec_descendants(ancestor) };
        // SAFETY: Record the death before asynchronous references drop.
        unsafe { inc_dying_descendants(ancestor) };
        if frozen {
            // SAFETY: A frozen child was counted in every ancestor.
            unsafe { dec_frozen_descendants(ancestor) };
        }
        // SAFETY: The hierarchy chain is stable under cgroup_mutex.
        ancestor = unsafe { cgroup_parent(ancestor) };
    }
    // SAFETY: Balance the css_set lock.
    unsafe { unlock_cset() };

    // SAFETY: The parent may now satisfy a legacy release condition.
    unsafe { check_for_release(parent) };

    // SAFETY: The cgroup mutex protects the lifetime transition.
    let ret = unsafe { lifetime_notifier(cgrp) };
    // SAFETY: Report a notifier error without changing teardown progress.
    unsafe { warn(ret != 0) };

    // SAFETY: Drop the cgroup's base reference holding its self CSS.
    unsafe { percpu_ref_kill(ptr::addr_of_mut!((*cgrp).self_.refcnt)) };

    // SAFETY: All remaining subsystem CSSes are pinned by their cgroup.
    for ssid in 0..CGROUP_SUBSYS_COUNT {
        // SAFETY: The index is within the configured subsystem array.
        let css = unsafe { css_at(cgrp, ssid as u32) };
        if !css.is_null() && unsafe { !css_is_populated(css) } {
            // SAFETY: Empty subtrees begin their deferred kill immediately.
            unsafe { kill_css_finish(css) };
        }
    }
    complete(Entry::DestroyLocked);
    0
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Resets focused counters and armed failure state.
#[export]
extern "C" fn rust_cgroup_release_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Selects unrestricted or current-task-isolated observation.
#[export]
extern "C" fn rust_cgroup_release_test_scope(isolated: bool) {
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
    if isolated {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    } else {
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Opens or closes an explicit production-call observation window.
#[export]
extern "C" fn rust_cgroup_release_test_capture(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure for the current task.
#[export]
extern "C" fn rust_cgroup_release_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_cgroup_release_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_cgroup_release_test_count(entry: u32, stage: u32) -> u32 {
    let Some(entry) = Entry::from_u32(entry) else {
        return 0;
    };
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    COUNTS[entry.index() * STAGE_COUNT + stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or observation state remains.
#[export]
extern "C" fn rust_cgroup_release_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
        && !CAPTURE_ACTIVE.load(Ordering::Acquire)
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. Every path
/// consumes that failure before argument dereference or state mutation.
#[export]
unsafe extern "C" fn rust_cgroup_release_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_ACTIVE.store(true, Ordering::Release);
    // SAFETY: The armed failure returns before each direct entry dereferences
    // the invalid arguments below or changes live kernel state.
    unsafe {
        match entry {
            Entry::FreeRoot => cgroup_free_root(ptr::null_mut()),
            Entry::DestroyRoot => cgroup_destroy_root(ptr::null_mut()),
            Entry::Offline => offline_css(ptr::null_mut()),
            Entry::Release => css_release(ptr::null_mut()),
            Entry::KilledRef => css_killed_ref_fn(ptr::null_mut()),
            Entry::KilledWork => css_killed_work_fn(ptr::null_mut()),
            Entry::KillSync => kill_css_sync(ptr::null_mut()),
            Entry::KillFinish => kill_css_finish(ptr::null_mut()),
            Entry::KillFinishWork => kill_css_finish_work_fn(ptr::null_mut()),
            Entry::ReleaseWork => css_release_work_fn(ptr::null_mut()),
            Entry::FreeWork => css_free_rwork_fn(ptr::null_mut()),
            Entry::DestroyLocked => {
                let _ = cgroup_destroy_locked(ptr::null_mut());
            }
        }
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_CGROUP_RELEASE_STATE_KUNIT_TEST)]
/// Observes every entry and stage through the shared synthetic state path.
#[export]
extern "C" fn rust_cgroup_release_test_observe_all() {
    CAPTURE_ACTIVE.store(true, Ordering::Release);
    for entry in [
        Entry::FreeRoot,
        Entry::DestroyRoot,
        Entry::Offline,
        Entry::Release,
        Entry::KilledRef,
        Entry::KilledWork,
        Entry::KillSync,
        Entry::KillFinish,
        Entry::KillFinishWork,
        Entry::ReleaseWork,
        Entry::FreeWork,
        Entry::DestroyLocked,
    ] {
        observe_synthetic(entry);
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

const _: () = {
    assert!(Entry::FreeRoot as u32 == 1);
    assert!(Entry::DestroyLocked as u32 == 12);
    assert!(STAGE_COMPLETE == 3);
};
