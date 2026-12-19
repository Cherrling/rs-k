// SPDX-License-Identifier: GPL-2.0-only

//! Native scheduler NUMA balancing state.
//!
//! Rust directly defines NUMA fault admission and accounting, task and group
//! placement, preferred-node migration selection, periodic address-space
//! scanning, and the public NUMA balancing interface. C retains the shared
//! task, memory-map, VMA, runqueue, and group layouts, topology queries, locks
//! and RCU, allocation, migration and page-table primitives, callbacks, and
//! complete fallback implementations.

use crate::bindings;
use crate::ffi::c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
use crate::ffi::{c_long, c_ulong};
#[cfg(CONFIG_NUMA_BALANCING)]
use core::ptr::{addr_of, addr_of_mut};
use macros::export;

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Callback = bindings::callback_head;
type Folio = bindings::folio;
#[cfg(CONFIG_NUMA_BALANCING)]
type Mm = bindings::mm_struct;
#[cfg(CONFIG_NUMA_BALANCING)]
type Pgdat = bindings::pglist_data;
type Rq = bindings::rq;
type Task = bindings::task_struct;
#[cfg(CONFIG_NUMA_BALANCING)]
type Vma = bindings::vm_area_struct;

#[cfg(CONFIG_NUMA_BALANCING)]
type NumaGroup = bindings::numa_group;
#[cfg(CONFIG_NUMA_BALANCING)]
type NumaStats = bindings::numa_stats;
#[cfg(CONFIG_NUMA_BALANCING)]
type TaskNumaEnv = bindings::task_numa_env;

const EINVAL: c_int = -(bindings::EINVAL as c_int);
#[cfg(CONFIG_NUMA_BALANCING)]
const NUMA_NO_NODE: c_int = -1;
#[cfg(CONFIG_NUMA_BALANCING)]
const EAGAIN: c_int = -(bindings::EAGAIN as c_int);

#[cfg(CONFIG_NUMA_BALANCING)]
const FAULT_TYPES: u32 = bindings::RUST_SCHED_NUMA_FAULT_TYPES;
#[cfg(CONFIG_NUMA_BALANCING)]
const FAULT_STATS: u32 = bindings::RUST_SCHED_NUMA_FAULT_STATS;
#[cfg(CONFIG_NUMA_BALANCING)]
const FAULT_BUCKETS: u32 = bindings::RUST_SCHED_NUMA_FAULT_BUCKETS;
#[cfg(CONFIG_NUMA_BALANCING)]
const STAT_MEM: u32 = bindings::RUST_SCHED_NUMA_STAT_MEM;
#[cfg(CONFIG_NUMA_BALANCING)]
const STAT_CPU: u32 = bindings::RUST_SCHED_NUMA_STAT_CPU;
#[cfg(CONFIG_NUMA_BALANCING)]
const STAT_MEMBUF: u32 = bindings::RUST_SCHED_NUMA_STAT_MEMBUF;
#[cfg(CONFIG_NUMA_BALANCING)]
const STAT_CPUBUF: u32 = bindings::RUST_SCHED_NUMA_STAT_CPUBUF;
#[cfg(CONFIG_NUMA_BALANCING)]
const TOPOLOGY_DIRECT: c_int = bindings::RUST_SCHED_NUMA_TOPOLOGY_DIRECT as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const TOPOLOGY_GLUELESS: c_int = bindings::RUST_SCHED_NUMA_TOPOLOGY_GLUELESS as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const TOPOLOGY_BACKPLANE: c_int = bindings::RUST_SCHED_NUMA_TOPOLOGY_BACKPLANE as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const MAX_SCAN_WINDOW: u32 = bindings::RUST_SCHED_NUMA_MAX_SCAN_WINDOW;
#[cfg(CONFIG_NUMA_BALANCING)]
const ACTIVE_NODE_FRACTION: c_ulong = bindings::RUST_SCHED_NUMA_ACTIVE_NODE_FRACTION as c_ulong;
#[cfg(CONFIG_NUMA_BALANCING)]
const PERIOD_SLOTS: u32 = bindings::RUST_SCHED_NUMA_PERIOD_SLOTS;
#[cfg(CONFIG_NUMA_BALANCING)]
const PERIOD_THRESHOLD: c_int = bindings::RUST_SCHED_NUMA_PERIOD_THRESHOLD as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const MIGRATION_ADJUST_STEPS: u32 = bindings::RUST_SCHED_NUMA_MIGRATION_ADJUST_STEPS;
#[cfg(CONFIG_NUMA_BALANCING)]
const SMALLIMP: c_long = bindings::RUST_SCHED_NUMA_SMALLIMP as c_long;
#[cfg(CONFIG_NUMA_BALANCING)]
const TNF_MIGRATED: c_int = bindings::RUST_SCHED_NUMA_TNF_MIGRATED as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const TNF_NO_GROUP: c_int = bindings::RUST_SCHED_NUMA_TNF_NO_GROUP as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const TNF_SHARED: c_int = bindings::RUST_SCHED_NUMA_TNF_SHARED as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const TNF_FAULT_LOCAL: c_int = bindings::RUST_SCHED_NUMA_TNF_FAULT_LOCAL as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const TNF_MIGRATE_FAIL: c_int = bindings::RUST_SCHED_NUMA_TNF_MIGRATE_FAIL as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const SKIP_UNSUITABLE: c_int = bindings::RUST_SCHED_NUMA_SKIP_UNSUITABLE as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const SKIP_SHARED_RO: c_int = bindings::RUST_SCHED_NUMA_SKIP_SHARED_RO as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const SKIP_INACCESSIBLE: c_int = bindings::RUST_SCHED_NUMA_SKIP_INACCESSIBLE as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const SKIP_SCAN_DELAY: c_int = bindings::RUST_SCHED_NUMA_SKIP_SCAN_DELAY as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const SKIP_PID_INACTIVE: c_int = bindings::RUST_SCHED_NUMA_SKIP_PID_INACTIVE as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const SKIP_IGNORE_PID: c_int = bindings::RUST_SCHED_NUMA_SKIP_IGNORE_PID as c_int;
#[cfg(CONFIG_NUMA_BALANCING)]
const SKIP_SEQ_COMPLETED: c_int = bindings::RUST_SCHED_NUMA_SKIP_SEQ_COMPLETED as c_int;

#[cfg(CONFIG_NUMA_BALANCING)]
const LOCAL_DISTANCE: c_ulong = 10;
#[cfg(CONFIG_NUMA_BALANCING)]
const NSEC_PER_MSEC: u64 = bindings::NSEC_PER_MSEC as u64;
#[cfg(CONFIG_NUMA_BALANCING)]
const CLONE_VM: u64 = bindings::CLONE_VM as u64;
#[cfg(CONFIG_NUMA_BALANCING)]
const PF_EXITING: u32 = bindings::PF_EXITING;
#[cfg(CONFIG_NUMA_BALANCING)]
const PF_KTHREAD: u32 = bindings::PF_KTHREAD;
#[cfg(CONFIG_NUMA_BALANCING)]
const MAX_NUMNODES: usize = bindings::MAX_NUMNODES as usize;
#[cfg(CONFIG_NUMA_BALANCING)]
const NODE_HAS_SPARE: bindings::numa_type = bindings::numa_type_node_has_spare;

const ENTRY_ENQUEUE: u32 = 1;
const ENTRY_DEQUEUE: u32 = 2;
const ENTRY_GROUP_ID: u32 = 3;
const ENTRY_SHOULD_MIGRATE: u32 = 4;
const ENTRY_MIGRATE: u32 = 5;
const ENTRY_MIGRATE_PREFERRED: u32 = 6;
const ENTRY_PLACEMENT: u32 = 7;
const ENTRY_FREE: u32 = 8;
const ENTRY_FAULT: u32 = 9;
const ENTRY_WORK: u32 = 10;
const ENTRY_INIT: u32 = 11;
const ENTRY_TICK: u32 = 12;
const ENTRY_UPDATE_SCAN: u32 = 13;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Enqueue = ENTRY_ENQUEUE,
    Dequeue = ENTRY_DEQUEUE,
    GroupId = ENTRY_GROUP_ID,
    ShouldMigrate = ENTRY_SHOULD_MIGRATE,
    Migrate = ENTRY_MIGRATE,
    MigratePreferred = ENTRY_MIGRATE_PREFERRED,
    Placement = ENTRY_PLACEMENT,
    Free = ENTRY_FREE,
    Fault = ENTRY_FAULT,
    Work = ENTRY_WORK,
    Init = ENTRY_INIT,
    Tick = ENTRY_TICK,
    UpdateScan = ENTRY_UPDATE_SCAN,
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 13;
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
static CAPTURE_CALL: AtomicBool = AtomicBool::new(false);

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
fn failure_task_address() -> usize {
    // SAFETY: The helper returns the remote test task pointer.
    unsafe { bindings::rust_helper_sched_numa_current() as usize }
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, not(CONFIG_NUMA_BALANCING)))]
fn failure_task_address() -> usize {
    0
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
fn failure_context_matches() -> bool {
    // SAFETY: The helper reports interrupt state for the current context.
    let interrupts_enabled = unsafe { !bindings::rust_helper_sched_numa_irqs_disabled() };
    CAPTURE_ISOLATED.load(Ordering::Acquire)
        && CAPTURE_TASK.load(Ordering::Acquire) == failure_task_address()
        && FAIL_TASK.load(Ordering::Acquire) == failure_task_address()
        && interrupts_enabled
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, not(CONFIG_NUMA_BALANCING)))]
fn failure_context_matches() -> bool {
    CAPTURE_ISOLATED.load(Ordering::Acquire)
        && CAPTURE_TASK.load(Ordering::Acquire) == 0
        && FAIL_TASK.load(Ordering::Acquire) == 0
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
fn recording_context_matches() -> bool {
    if !CAPTURE_ISOLATED.load(Ordering::Acquire) {
        return true;
    }
    if !CAPTURE_CALL.load(Ordering::Acquire) {
        return false;
    }
    // SAFETY: The helper reports interrupt state for the current context.
    let interrupts_enabled = unsafe { !bindings::rust_helper_sched_numa_irqs_disabled() };
    CAPTURE_TASK.load(Ordering::Acquire) == failure_task_address() && interrupts_enabled
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, not(CONFIG_NUMA_BALANCING)))]
fn recording_context_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_CALL.load(Ordering::Acquire) && CAPTURE_TASK.load(Ordering::Acquire) == 0)
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !recording_context_matches() {
        return;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
fn fail_point(entry: Entry, stage: u32) -> bool {
    if FAIL_ENTRY.load(Ordering::Acquire) != entry as u32 {
        return false;
    }
    if !failure_context_matches() {
        return false;
    }
    if FAIL_STAGE
        .compare_exchange(stage, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return false;
    }

    FAIL_ENTRY.store(0, Ordering::Release);
    FAIL_TASK.store(0, Ordering::Release);
    FAILURES.fetch_add(1, Ordering::Relaxed);
    true
}

#[cfg(not(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST))]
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

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
impl Entry {
    fn from_u32(value: u32) -> Option<Self> {
        let entry = match value {
            ENTRY_ENQUEUE => Self::Enqueue,
            ENTRY_DEQUEUE => Self::Dequeue,
            ENTRY_GROUP_ID => Self::GroupId,
            ENTRY_SHOULD_MIGRATE => Self::ShouldMigrate,
            ENTRY_MIGRATE => Self::Migrate,
            ENTRY_MIGRATE_PREFERRED => Self::MigratePreferred,
            ENTRY_PLACEMENT => Self::Placement,
            ENTRY_FREE => Self::Free,
            ENTRY_FAULT => Self::Fault,
            ENTRY_WORK => Self::Work,
            ENTRY_INIT => Self::Init,
            ENTRY_TICK => Self::Tick,
            ENTRY_UPDATE_SCAN => Self::UpdateScan,
            _ => return None,
        };
        Some(entry)
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn jiffies() -> c_ulong {
    // SAFETY: The helper returns a snapshot of the global tick counter.
    unsafe { bindings::rust_helper_sched_numa_jiffies() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn msecs_to_jiffies(msecs: u32) -> c_ulong {
    // SAFETY: The helper performs the kernel's millisecond conversion.
    unsafe { bindings::rust_helper_sched_numa_msecs_to_jiffies(msecs) }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn nr_node_ids() -> c_int {
    // SAFETY: The helper returns an immutable configuration count.
    unsafe { bindings::rust_helper_sched_numa_nr_node_ids() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn nr_cpu_ids() -> c_int {
    // SAFETY: The helper returns an immutable configuration count.
    unsafe { bindings::rust_helper_sched_numa_nr_cpu_ids() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scan_period_min() -> u32 {
    // SAFETY: The helper takes a stable scheduler NUMA sysctl snapshot.
    unsafe { bindings::rust_helper_sched_numa_scan_period_min() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scan_period_max() -> u32 {
    // SAFETY: The helper takes a stable scheduler NUMA sysctl snapshot.
    unsafe { bindings::rust_helper_sched_numa_scan_period_max() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scan_size() -> u32 {
    // SAFETY: The helper takes a stable scheduler NUMA sysctl snapshot.
    unsafe { bindings::rust_helper_sched_numa_scan_size() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scan_delay() -> u32 {
    // SAFETY: The helper takes a stable scheduler NUMA sysctl snapshot.
    unsafe { bindings::rust_helper_sched_numa_scan_delay() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn hot_threshold() -> u32 {
    // SAFETY: The helper takes a stable scheduler NUMA sysctl snapshot.
    unsafe { bindings::rust_helper_sched_numa_hot_threshold() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn promote_rate_limit() -> u32 {
    // SAFETY: The helper takes a stable scheduler NUMA sysctl snapshot.
    unsafe { bindings::rust_helper_sched_numa_promote_rate_limit() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn sysctl_mode() -> c_int {
    // SAFETY: The helper takes a stable NUMA mode snapshot.
    unsafe { bindings::rust_helper_sched_numa_mode() }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn fault_index(stat: u32, nid: c_int, priv_fault: u32) -> u32 {
    FAULT_TYPES * (stat * nr_node_ids() as u32 + nid as u32) + priv_fault
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task with allocated fault storage and `index`
/// must identify one slot in that array.
unsafe fn task_fault(p: *const Task, index: u32) -> c_ulong {
    // SAFETY: The caller supplies a live task with allocated fault storage.
    unsafe { bindings::rust_helper_sched_numa_task_fault(p, index) }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task with writable fault storage and `index`
/// must identify one slot in that array.
unsafe fn task_fault_set(p: *mut Task, index: u32, value: c_ulong) {
    // SAFETY: The caller supplies a live task with allocated fault storage.
    unsafe { bindings::rust_helper_sched_numa_task_fault_set(p, index, value) }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `group` must point to a live NUMA group and `index` must identify one
/// initialized fault slot.
unsafe fn group_fault(group: *const NumaGroup, index: u32) -> c_ulong {
    // SAFETY: The caller supplies a live NUMA group.
    unsafe { bindings::rust_helper_sched_numa_group_fault(group, index) }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `group` must point to a live locked NUMA group and `index` must identify
/// one initialized fault slot.
unsafe fn group_fault_set(group: *mut NumaGroup, index: u32, value: c_ulong) {
    // SAFETY: The caller supplies a live NUMA group.
    unsafe { bindings::rust_helper_sched_numa_group_fault_set(group, index, value) }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task with allocated fault storage.
unsafe fn task_faults(p: *const Task, nid: c_int) -> c_ulong {
    // SAFETY: The caller supplies a live task with fault storage.
    if unsafe { (*p).numa_faults.is_null() } {
        return 0;
    }
    // SAFETY: The task fault array covers every online node and statistic.
    unsafe {
        task_fault(p, fault_index(STAT_MEM, nid, 0))
            .wrapping_add(task_fault(p, fault_index(STAT_MEM, nid, 1)))
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live current-group task in an RCU read section.
unsafe fn group_faults(p: *const Task, nid: c_int) -> c_ulong {
    // SAFETY: The caller supplies a live task and permits reading its group.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_rcu(p) };
    if group.is_null() {
        return 0;
    }
    // SAFETY: The non-null group covers every online node and statistic.
    unsafe {
        group_fault(group, fault_index(STAT_MEM, nid, 0))
            .wrapping_add(group_fault(group, fault_index(STAT_MEM, nid, 1)))
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `group` must point to a live NUMA group.
unsafe fn group_faults_cpu(group: *const NumaGroup, nid: c_int) -> c_ulong {
    // SAFETY: The caller supplies a live NUMA group.
    unsafe {
        group_fault(group, fault_index(STAT_CPU, nid, 0))
            .wrapping_add(group_fault(group, fault_index(STAT_CPU, nid, 1)))
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task with a live address space.
unsafe fn task_nr_scan_windows(p: *const Task) -> u32 {
    // SAFETY: The caller supplies a live task with a live address space.
    let mm = unsafe { (*p).mm };
    // SAFETY: The supplied task owns a non-null address space.
    let rss = unsafe { bindings::rust_helper_sched_numa_mm_rss(mm) };
    // SAFETY: The page-shift helper returns the configured shift.
    let page_shift = unsafe { bindings::rust_helper_sched_numa_page_shift() };
    scan_windows_plan_with_rss(scan_size(), rss, page_shift)
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scan_windows_plan_with_rss(scan_size: u32, mut rss: c_ulong, page_shift: u32) -> u32 {
    // C evaluates MB_TO_PAGES() in the width of its unsigned int argument.
    let scan_pages = scan_size.wrapping_shl(20 - page_shift) as c_ulong;
    if rss == 0 {
        rss = scan_pages;
    }
    if scan_pages == 0 {
        return 1;
    }
    // Match round_up() exactly, including its documented power-of-two
    // alignment contract and the resulting behavior for other values.
    rss = (rss.wrapping_sub(1) | scan_pages.wrapping_sub(1)).wrapping_add(1);
    (rss / scan_pages) as u32
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task with a live address space.
unsafe fn task_scan_min(p: *const Task) -> u32 {
    let scan_size = scan_size();
    let mut windows = 1u32;

    if scan_size != 0 && scan_size < MAX_SCAN_WINDOW {
        windows = MAX_SCAN_WINDOW / scan_size;
    }
    let floor = 1000u32.checked_div(windows).unwrap_or(u32::MAX);
    // SAFETY: The caller supplies a live task with an address space.
    let scan = scan_period_min() / unsafe { task_nr_scan_windows(p) };
    floor.max(scan)
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task in an RCU-safe context.
unsafe fn task_scan_start(p: *const Task) -> u32 {
    // SAFETY: The caller supplies a live task.
    let smin = unsafe { task_scan_min(p) };

    // SAFETY: This RCU section protects the task's group pointer.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_lock() };
    // SAFETY: The RCU section permits loading the group pointer.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_rcu(p) };
    let scaled = if !group.is_null() {
        // SAFETY: The non-null group is live under the RCU section above.
        let shared = unsafe { bindings::rust_helper_sched_numa_group_faults_shared(group) };
        // SAFETY: The non-null group is live under the RCU section above.
        let private = unsafe { bindings::rust_helper_sched_numa_group_faults_private(group) };
        // SAFETY: The non-null group supplies its live reference count.
        let refs = unsafe { bindings::rust_helper_sched_numa_refcount_read(group) } as c_ulong;
        scaled_scan_period(smin, refs, shared, private)
    } else {
        smin
    };
    // SAFETY: This releases the RCU section acquired above.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };

    scaled
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scaled_scan_period(base: u32, refs: c_ulong, shared: c_ulong, private: c_ulong) -> u32 {
    let mut period = base as c_ulong;
    let denominator = private.wrapping_add(shared).wrapping_add(1);

    period = period.wrapping_mul(refs);
    period = period.wrapping_mul(shared.wrapping_add(1));
    period = period.checked_div(denominator).unwrap_or(period);
    if period > base as c_ulong {
        period as u32
    } else {
        base
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to the live current task, which owns an address space.
unsafe fn task_scan_max(p: *const Task) -> u32 {
    // SAFETY: The caller supplies a live task with an address space.
    let smin = unsafe { task_scan_min(p) };
    // SAFETY: The caller supplies a live task with an address space.
    let windows = unsafe { task_nr_scan_windows(p) };
    let mut smax = scan_period_max() / windows;
    // SAFETY: The current task context permits reading its group pointer.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_curr(p) };

    if !group.is_null() {
        // SAFETY: The current task's group is live in this context.
        let shared = unsafe { bindings::rust_helper_sched_numa_group_faults_shared(group) };
        // SAFETY: The current task's group is live in this context.
        let private = unsafe { bindings::rust_helper_sched_numa_group_faults_private(group) };
        // SAFETY: The non-null group supplies its live reference count.
        let refs = unsafe { bindings::rust_helper_sched_numa_refcount_read(group) } as c_ulong;
        smax = scaled_scan_period(smax, refs, shared, private);
    }

    smin.max(smax)
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task that remains stable for this query.
unsafe fn score_nearby_nodes(p: *const Task, nid: c_int, lim_dist: c_int, task: bool) -> c_ulong {
    // SAFETY: The topology helper reads immutable configured topology.
    let topology = unsafe { bindings::rust_helper_sched_numa_topology_type() };
    if topology == TOPOLOGY_DIRECT {
        return 0;
    }

    // SAFETY: The topology helper takes a snapshot of the configured distance.
    let max_dist = unsafe { bindings::rust_helper_sched_numa_max_distance() };
    let mut score: c_ulong = 0;

    for node in 0..nr_node_ids() {
        // SAFETY: This queries node bitmaps for a possible node index.
        if !unsafe { bindings::rust_helper_sched_numa_node_online(node) } {
            continue;
        }
        // SAFETY: The topology helper reads the graph for valid node indices.
        let distance = unsafe { bindings::rust_helper_sched_numa_node_distance(nid, node) };
        if distance >= max_dist || node == nid {
            continue;
        }
        if topology == TOPOLOGY_BACKPLANE && distance >= lim_dist {
            continue;
        }
        let mut faults = if task {
            // SAFETY: The caller supplies a live task with fault storage.
            unsafe { task_faults(p, node) }
        } else {
            // SAFETY: The caller supplies a live task and group.
            unsafe { group_faults(p, node) }
        };

        if topology == TOPOLOGY_GLUELESS {
            let numerator = max_dist.wrapping_sub(distance) as c_ulong;
            let denominator = max_dist.wrapping_sub(LOCAL_DISTANCE as c_int) as c_ulong;
            faults = faults.wrapping_mul(numerator);
            faults = faults.checked_div(denominator).unwrap_or(faults);
        }
        score = score.wrapping_add(faults);
    }

    score
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task with allocated fault storage.
unsafe fn task_weight(p: *const Task, nid: c_int, distance: c_int) -> c_ulong {
    // SAFETY: The caller supplies a live task.
    if unsafe { (*p).numa_faults.is_null() } {
        return 0;
    }
    // SAFETY: The caller supplies a live task.
    let total = unsafe { (*p).total_numa_faults };
    if total == 0 {
        return 0;
    }
    // SAFETY: The caller supplies a live task with fault storage.
    let mut faults = unsafe { task_faults(p, nid) };
    // SAFETY: The caller supplies a live task.
    faults = faults.wrapping_add(unsafe { score_nearby_nodes(p, nid, distance, true) });
    faults.wrapping_mul(1000) / total
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p` must point to a live task in an RCU-safe context.
unsafe fn group_weight(p: *const Task, nid: c_int, distance: c_int) -> c_ulong {
    // SAFETY: The caller supplies a context that permits reading its group.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_rcu(p) };
    if group.is_null() {
        return 0;
    }
    // SAFETY: The non-null group is live in the caller's RCU-safe context.
    let total = unsafe { (*group).total_faults };
    if total == 0 {
        return 0;
    }
    // SAFETY: The non-null group is live.
    let mut faults = unsafe { group_faults(p, nid) };
    // SAFETY: The non-null group is live and the caller supplies the task.
    faults = faults.wrapping_add(unsafe { score_nearby_nodes(p, nid, distance, false) });
    faults.wrapping_mul(1000) / total
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `group` must point to a live NUMA group.
unsafe fn numa_is_active_node(nid: c_int, group: *const NumaGroup) -> bool {
    // SAFETY: The caller supplies a live group.
    let faults = unsafe { group_faults_cpu(group, nid) };
    // SAFETY: The caller supplies a live group.
    let maximum = unsafe { (*group).max_faults_cpu };
    faults.wrapping_mul(ACTIVE_NODE_FRACTION) > maximum
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `pgdat` must point to a live node descriptor.
unsafe fn pgdat_free_space_enough(pgdat: *mut Pgdat) -> bool {
    // SAFETY: The caller supplies a live node descriptor.
    let present = unsafe { bindings::rust_helper_sched_numa_pgdat_present_pages(pgdat) };
    // SAFETY: The page-shift helper returns the configured shift.
    let page_shift = unsafe { bindings::rust_helper_sched_numa_page_shift() };
    let one_gib_pages = (1u64 << 30) >> page_shift;
    let enough = one_gib_pages
        .max((present >> 4) as u64)
        .min(c_ulong::MAX as u64) as c_ulong;
    // SAFETY: The node descriptor supplies its live zone count.
    let mut z = unsafe { bindings::rust_helper_sched_numa_pgdat_nr_zones(pgdat) } - 1;

    while z >= 0 {
        // SAFETY: `z` lies within the node descriptor's zone array.
        let zone = unsafe { bindings::rust_helper_sched_numa_pgdat_zone(pgdat, z) };
        // SAFETY: `zone` points into the live node descriptor.
        if !unsafe { bindings::rust_helper_sched_numa_zone_populated(zone) } {
            z -= 1;
            continue;
        }
        // SAFETY: The populated zone supplies its live watermark state.
        if unsafe { bindings::rust_helper_sched_numa_zone_watermark_ok(zone, enough) } {
            return true;
        }
        z -= 1;
    }
    false
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `folio` must point to a live folio that supports access-time exchange.
unsafe fn numa_hint_fault_latency(folio: *mut Folio) -> u32 {
    // SAFETY: The helper reads the configured clock scale.
    let time = unsafe { bindings::rust_helper_sched_numa_jiffies_to_msecs(jiffies()) };
    // SAFETY: The caller supplies a live folio.
    let last =
        unsafe { bindings::rust_helper_sched_numa_folio_xchg_access_time(folio, time as c_int) };
    // SAFETY: The helper returns the configured access-time field mask.
    let mask = unsafe { bindings::rust_helper_sched_numa_page_access_time_mask() };
    (time.wrapping_sub(last as u32)) & mask
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `pgdat` must point to a live node descriptor and `nr` must describe a
/// non-negative folio size.
unsafe fn numa_promotion_rate_limit(pgdat: *mut Pgdat, rate_limit: c_ulong, nr: c_long) -> bool {
    // SAFETY: The helper reads the configured clock scale.
    let now = unsafe { bindings::rust_helper_sched_numa_jiffies_to_msecs(jiffies()) };
    // SAFETY: The caller supplies a live node descriptor.
    unsafe { bindings::rust_helper_sched_numa_mod_promote_candidate(pgdat, nr) };
    // SAFETY: The caller supplies a live node descriptor.
    let nr_candidate = unsafe { bindings::rust_helper_sched_numa_promote_candidate(pgdat) };
    // SAFETY: The caller supplies a live node descriptor.
    let old = unsafe { (*pgdat).nbp_rl_start };
    if now.wrapping_sub(old) > 1000 &&
        // SAFETY: The node descriptor owns this timestamp field.
        unsafe { bindings::rust_helper_sched_numa_cmpxchg_rate_start(pgdat, old, now) } == old
    {
        // SAFETY: This publication is serialized by the successful exchange.
        unsafe { (*pgdat).nbp_rl_nr_cand = nr_candidate };
    }
    // SAFETY: The caller supplies a live node descriptor.
    let previous = unsafe { (*pgdat).nbp_rl_nr_cand };
    nr_candidate.wrapping_sub(previous) >= rate_limit
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `pgdat` must point to a live node descriptor.
unsafe fn numa_promotion_adjust_threshold(pgdat: *mut Pgdat, rate_limit: c_ulong, ref_th: u32) {
    // SAFETY: The helper reads the configured clock scale.
    let now = unsafe { bindings::rust_helper_sched_numa_jiffies_to_msecs(jiffies()) };
    let th_period = scan_period_max();
    // SAFETY: The caller supplies a live node descriptor.
    let old = unsafe { (*pgdat).nbp_th_start };
    if now.wrapping_sub(old) <= th_period {
        return;
    }
    // SAFETY: The node descriptor owns this threshold timestamp field.
    if unsafe { bindings::rust_helper_sched_numa_cmpxchg_threshold_start(pgdat, old, now) } != old {
        return;
    }

    let ref_candidate = rate_limit.wrapping_mul(th_period as c_ulong) / 1000;
    // SAFETY: The caller supplies a live node descriptor.
    let nr_candidate = unsafe { bindings::rust_helper_sched_numa_promote_candidate(pgdat) };
    // SAFETY: The caller supplies a live node descriptor.
    let previous = unsafe { (*pgdat).nbp_th_nr_cand };
    let diff = nr_candidate.wrapping_sub(previous);
    let unit_th = ref_th.wrapping_mul(2) / MIGRATION_ADJUST_STEPS;
    // SAFETY: The caller supplies a live node descriptor.
    let mut threshold = unsafe { (*pgdat).nbp_threshold };
    if threshold == 0 {
        threshold = ref_th;
    }

    if diff > ref_candidate.wrapping_mul(11) / 10 {
        threshold = threshold.wrapping_sub(unit_th).max(unit_th);
    } else if diff < ref_candidate.wrapping_mul(9) / 10 {
        threshold = threshold.wrapping_add(unit_th).min(ref_th.wrapping_mul(2));
    }
    // SAFETY: The successful exchange above serializes this publication.
    unsafe {
        (*pgdat).nbp_th_nr_cand = nr_candidate;
        (*pgdat).nbp_threshold = threshold;
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `p`, `folio`, and `dst_cpu` must describe a live current task, folio, and
/// possible destination CPU.
unsafe fn should_migrate_memory_inner(
    p: *mut Task,
    folio: *mut Folio,
    src_nid: c_int,
    dst_cpu: c_int,
) -> bool {
    // SAFETY: The current task context permits reading its group.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_curr(p) };
    // SAFETY: The CPU is a caller-supplied valid target CPU.
    let dst_nid = unsafe { bindings::rust_helper_sched_numa_cpu_to_node(dst_cpu) };

    // SAFETY: The helper queries node memory state for a possible node.
    if !unsafe { bindings::rust_helper_sched_numa_node_has_memory(dst_nid) } {
        return false;
    }

    // SAFETY: The caller supplies a live folio.
    if unsafe { bindings::rust_helper_sched_numa_folio_access_time(folio) } {
        // SAFETY: The helper returns the node descriptor for `dst_nid`.
        let pgdat = unsafe { bindings::rust_helper_sched_numa_node_data(dst_nid) };
        // SAFETY: The destination has memory and therefore a live descriptor.
        if unsafe { pgdat_free_space_enough(pgdat) } {
            // SAFETY: The live descriptor owns the threshold field.
            unsafe { (*pgdat).nbp_threshold = 0 };
            // SAFETY: The caller supplies a live folio.
            let nr = unsafe { bindings::rust_helper_sched_numa_folio_nr_pages(folio) } as c_long;
            // SAFETY: The destination descriptor is live.
            unsafe { bindings::rust_helper_sched_numa_mod_promote_candidate_nrl(pgdat, nr) };
            return true;
        }

        let default_threshold = hot_threshold();
        // SAFETY: The page-shift helper returns the configured shift.
        let page_shift = unsafe { bindings::rust_helper_sched_numa_page_shift() };
        // C evaluates MB_TO_PAGES() in the width of its unsigned int argument.
        let rate_limit = promote_rate_limit().wrapping_shl(20 - page_shift) as c_ulong;
        // SAFETY: The destination descriptor is live.
        unsafe { numa_promotion_adjust_threshold(pgdat, rate_limit, default_threshold) };
        // SAFETY: The live descriptor owns the threshold.
        let threshold = match unsafe { (*pgdat).nbp_threshold } {
            0 => default_threshold,
            value => value,
        };
        // SAFETY: The caller supplies a live folio.
        let latency = unsafe { numa_hint_fault_latency(folio) };
        if latency >= threshold {
            return false;
        }
        // SAFETY: The caller supplies a live folio.
        let nr = unsafe { bindings::rust_helper_sched_numa_folio_nr_pages(folio) } as c_long;
        // SAFETY: The destination descriptor is live.
        return !unsafe { numa_promotion_rate_limit(pgdat, rate_limit, nr) };
    }

    // SAFETY: The current task supplies its live PID.
    let this_cpupid =
        unsafe { bindings::rust_helper_sched_numa_cpu_pid_to_cpupid(dst_cpu, (*p).pid) };
    // SAFETY: The caller supplies a live folio.
    let last_cpupid =
        unsafe { bindings::rust_helper_sched_numa_folio_xchg_cpupid(folio, this_cpupid) };
    let mode = sysctl_mode() as u32;
    // SAFETY: The helper queries the possible source node.
    let source_top_tier = unsafe { bindings::rust_helper_sched_numa_node_is_toptier(src_nid) };
    // SAFETY: The helper validates the encoded CPU-prefix value.
    let valid = unsafe { bindings::rust_helper_sched_numa_cpupid_valid(last_cpupid) };
    if mode & bindings::NUMA_BALANCING_MEMORY_TIERING == 0 && !source_top_tier && !valid {
        return false;
    }

    // SAFETY: The helper tests the first-fault prefix.
    let unset = unsafe { bindings::rust_helper_sched_numa_cpupid_unset(last_cpupid) };
    // SAFETY: The helper tests the current task's PID.
    let matches = unsafe { bindings::rust_helper_sched_numa_cpupid_matches(p, last_cpupid) };
    // SAFETY: The caller supplies a live task.
    let preferred = unsafe { (*p).numa_preferred_nid };
    // SAFETY: The caller supplies a live task.
    let sequence = unsafe { (*p).numa_scan_seq };
    if (preferred == NUMA_NO_NODE || sequence <= 4) && (unset || matches) {
        return true;
    }

    // SAFETY: The helper tests the first-fault prefix.
    let unset = unsafe { bindings::rust_helper_sched_numa_cpupid_unset(last_cpupid) };
    if !unset {
        // SAFETY: The helper decodes the node from the encoded CPU-prefix.
        if unsafe { bindings::rust_helper_sched_numa_cpupid_node(last_cpupid) } != dst_nid {
            return false;
        }
    }
    // SAFETY: The helper tests the current task's PID.
    if unsafe { bindings::rust_helper_sched_numa_cpupid_matches(p, last_cpupid) } {
        return true;
    }
    if group.is_null() {
        return true;
    }

    // SAFETY: The non-null group is live.
    let dst_cpu_faults = unsafe { group_faults_cpu(group, dst_nid) };
    // SAFETY: The non-null group is live.
    let src_cpu_faults = unsafe { group_faults_cpu(group, src_nid) };
    if dst_cpu_faults > src_cpu_faults.wrapping_mul(ACTIVE_NODE_FRACTION) {
        return true;
    }

    // SAFETY: The caller supplies a live task and group.
    let src_memory = unsafe { group_faults(p, src_nid) };
    // SAFETY: The caller supplies a live task and group.
    let dst_memory = unsafe { group_faults(p, dst_nid) };
    dst_cpu_faults.wrapping_mul(src_memory).wrapping_mul(3)
        > src_cpu_faults.wrapping_mul(dst_memory).wrapping_mul(4)
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn account_plan(preferred: c_int, node: c_int, enqueue: bool) -> (u32, u32) {
    let numa = u32::from(preferred != NUMA_NO_NODE);
    let preferred_node = u32::from(preferred == node);
    if enqueue {
        (numa, preferred_node)
    } else {
        (numa.wrapping_neg(), preferred_node.wrapping_neg())
    }
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any pointers.
unsafe extern "C" fn account_numa_enqueue(_rq: *mut Rq, _p: *mut Task) {
    if !admit(Entry::Enqueue) || !progress(Entry::Enqueue) {
        return;
    }
    complete(Entry::Enqueue);
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `rq` and `p` must identify a live runqueue and enqueueable task.
unsafe extern "C" fn account_numa_enqueue(rq: *mut Rq, p: *mut Task) {
    if !admit(Entry::Enqueue) || !progress(Entry::Enqueue) {
        return;
    }
    // SAFETY: The caller supplies a live runqueue and enqueueable task.
    unsafe {
        let preferred = (*p).numa_preferred_nid;
        let node = bindings::rust_helper_sched_numa_task_node(p);
        let running = bindings::rust_helper_sched_numa_rq_nr_numa_running(rq);
        let preferred_running = bindings::rust_helper_sched_numa_rq_nr_preferred_running(rq);
        let (numa_delta, preferred_delta) = account_plan(preferred, node, true);
        bindings::rust_helper_sched_numa_rq_set_nr_numa_running(
            rq,
            running.wrapping_add(numa_delta),
        );
        bindings::rust_helper_sched_numa_rq_set_nr_preferred_running(
            rq,
            preferred_running.wrapping_add(preferred_delta),
        );
    }
    complete(Entry::Enqueue);
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any pointers.
unsafe extern "C" fn account_numa_dequeue(_rq: *mut Rq, _p: *mut Task) {
    if !admit(Entry::Dequeue) || !progress(Entry::Dequeue) {
        return;
    }
    complete(Entry::Dequeue);
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `rq` and `p` must identify a live runqueue and dequeued task.
unsafe extern "C" fn account_numa_dequeue(rq: *mut Rq, p: *mut Task) {
    if !admit(Entry::Dequeue) || !progress(Entry::Dequeue) {
        return;
    }
    // SAFETY: The caller supplies a live runqueue and dequeued task.
    unsafe {
        let preferred = (*p).numa_preferred_nid;
        let node = bindings::rust_helper_sched_numa_task_node(p);
        let running = bindings::rust_helper_sched_numa_rq_nr_numa_running(rq);
        let preferred_running = bindings::rust_helper_sched_numa_rq_nr_preferred_running(rq);
        let (numa_delta, preferred_delta) = account_plan(preferred, node, false);
        bindings::rust_helper_sched_numa_rq_set_nr_numa_running(
            rq,
            running.wrapping_add(numa_delta),
        );
        bindings::rust_helper_sched_numa_rq_set_nr_preferred_running(
            rq,
            preferred_running.wrapping_add(preferred_delta),
        );
    }
    complete(Entry::Dequeue);
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// `p` must point to a live task.
unsafe extern "C" fn task_numa_group_id(_p: *mut Task) -> bindings::pid_t {
    if !admit(Entry::GroupId) || !progress(Entry::GroupId) {
        return 0;
    }
    complete(Entry::GroupId);
    0
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `p` must point to a live task and remain stable through the RCU read.
unsafe extern "C" fn task_numa_group_id(p: *mut Task) -> bindings::pid_t {
    if !admit(Entry::GroupId) || !progress(Entry::GroupId) {
        return 0;
    }

    // SAFETY: This RCU section protects the task's group pointer.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_lock() };
    // SAFETY: The RCU section permits loading the group pointer.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_rcu(p) };
    let gid = if group.is_null() {
        0
    } else {
        // SAFETY: The non-null group is live under the RCU section above.
        unsafe { (*group).gid }
    };
    // SAFETY: This releases the RCU section acquired above.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
    complete(Entry::GroupId);
    gid
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any pointers.
unsafe extern "C" fn should_numa_migrate_memory(
    _p: *mut Task,
    _folio: *mut Folio,
    _src_nid: c_int,
    _dst_cpu: c_int,
) -> bool {
    if !admit(Entry::ShouldMigrate) || !progress(Entry::ShouldMigrate) {
        return true;
    }
    complete(Entry::ShouldMigrate);
    true
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `p`, `folio`, and `dst_cpu` must identify a live current task, live folio,
/// and possible destination CPU.
unsafe extern "C" fn should_numa_migrate_memory(
    p: *mut Task,
    folio: *mut Folio,
    src_nid: c_int,
    dst_cpu: c_int,
) -> bool {
    if !admit(Entry::ShouldMigrate) || !progress(Entry::ShouldMigrate) {
        return true;
    }
    // SAFETY: The caller supplies live task and folio references.
    let result = unsafe { should_migrate_memory_inner(p, folio, src_nid, dst_cpu) };
    complete(Entry::ShouldMigrate);
    result
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `stats` must point to a live, initialized placement statistics object.
unsafe fn numa_classify(imbalance_pct: c_int, stats: *mut NumaStats) -> bindings::numa_type {
    // SAFETY: The caller supplies a live, initialized statistics object.
    unsafe {
        classify_values(
            (*stats).compute_capacity,
            (*stats).util,
            (*stats).runnable,
            (*stats).nr_running,
            (*stats).weight,
            imbalance_pct as u32 as c_ulong,
        )
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn classify_values(
    compute_capacity: c_ulong,
    util: c_ulong,
    runnable: c_ulong,
    nr_running: u32,
    weight: u32,
    imbalance_pct: c_ulong,
) -> bindings::numa_type {
    if nr_running > weight
        && (compute_capacity.wrapping_mul(100) < util.wrapping_mul(imbalance_pct)
            || compute_capacity.wrapping_mul(imbalance_pct) < runnable.wrapping_mul(100))
    {
        return bindings::numa_type_node_overloaded;
    }
    if nr_running < weight
        || (compute_capacity.wrapping_mul(100) > util.wrapping_mul(imbalance_pct)
            && compute_capacity.wrapping_mul(imbalance_pct) > runnable.wrapping_mul(100))
    {
        return bindings::numa_type_node_has_spare;
    }

    bindings::numa_type_node_fully_busy
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `cpu` must identify a live possible CPU.
unsafe fn numa_idle_core(idle_core: c_int, cpu: c_int) -> c_int {
    // SAFETY: The topology helper takes a stable SMT configuration snapshot.
    let smt_active = unsafe { bindings::rust_helper_sched_numa_smt_active() };
    if !smt_active || idle_core >= 0 {
        return idle_core;
    }
    // SAFETY: The caller supplies a valid possible CPU.
    if !unsafe { bindings::rust_helper_sched_numa_test_idle_cores(cpu) } {
        return idle_core;
    }
    // SAFETY: The caller supplies a valid possible CPU.
    if unsafe { bindings::rust_helper_sched_numa_is_core_idle(cpu) } {
        cpu
    } else {
        idle_core
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `env` and `stats` must describe a live placement environment and writable
/// statistics storage, and `nid` must identify a possible NUMA node.
unsafe fn update_numa_stats(
    env: *mut TaskNumaEnv,
    stats: *mut NumaStats,
    nid: c_int,
    find_idle: bool,
) {
    // SAFETY: The caller supplies live destination statistics storage.
    unsafe {
        (*stats).load = 0;
        (*stats).runnable = 0;
        (*stats).util = 0;
        (*stats).compute_capacity = 0;
        (*stats).nr_running = 0;
        (*stats).weight = 0;
        (*stats).node_type = NODE_HAS_SPARE;
        (*stats).idle_cpu = -1;
    }
    let mut idle_core = -1;

    // SAFETY: The caller supplies a live environment and statistics object.
    let task = unsafe { (*env).p };
    // SAFETY: The caller supplies a live environment.
    let imbalance_pct = unsafe { (*env).imbalance_pct };
    // SAFETY: This RCU section protects CPU runqueues used below.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_lock() };
    // SAFETY: The helper returns the live node CPU mask.
    let node_mask = unsafe { bindings::rust_helper_sched_numa_node_cpumask(nid) };
    for cpu in 0..nr_cpu_ids() {
        // SAFETY: The node mask is live under scheduler execution.
        if !unsafe { bindings::rust_helper_sched_numa_cpumask_test(node_mask, cpu) } {
            continue;
        }
        // SAFETY: The CPU is a live possible CPU under the RCU section.
        let rq = unsafe { bindings::rust_helper_sched_numa_cpu_rq(cpu) };
        // SAFETY: The CPU runqueue is live under the RCU section.
        let load = unsafe { bindings::rust_helper_sched_numa_cpu_load(rq) };
        // SAFETY: The CPU runqueue is live under the RCU section.
        let runnable = unsafe { bindings::rust_helper_sched_numa_cpu_runnable(rq) };
        // SAFETY: The CPU is a possible CPU with live utilization data.
        let util = unsafe { bindings::rust_helper_sched_numa_cpu_util_cfs(cpu) };
        // SAFETY: The CPU runqueue is live under the RCU section.
        let nr_running = unsafe { bindings::rust_helper_sched_numa_rq_h_nr_runnable(rq) };
        // SAFETY: The CPU has a stable configured capacity.
        let capacity = unsafe { bindings::rust_helper_sched_numa_capacity_of(cpu) };
        // SAFETY: The caller supplies live statistics storage.
        unsafe {
            (*stats).load = (*stats).load.wrapping_add(load);
            (*stats).runnable = (*stats).runnable.wrapping_add(runnable);
            (*stats).util = (*stats).util.wrapping_add(util);
            (*stats).nr_running = (*stats).nr_running.wrapping_add(nr_running);
            (*stats).compute_capacity = (*stats).compute_capacity.wrapping_add(capacity);
        }

        // SAFETY: The CPU runqueue is live under the RCU section.
        let raw_nr_running = unsafe { bindings::rust_helper_sched_numa_rq_nr_running(rq) };
        // SAFETY: The CPU has a live idle state.
        let idle = unsafe { bindings::rust_helper_sched_numa_idle_cpu(cpu) };
        if find_idle && idle_core < 0 && raw_nr_running == 0 && idle {
            // SAFETY: The runqueue is live under the RCU section.
            let migrate_on = unsafe { bindings::rust_helper_sched_numa_rq_migrate_on(rq) };
            if migrate_on != 0 {
                continue;
            }
            // SAFETY: The task and CPU are live under the RCU section.
            if !unsafe { bindings::rust_helper_sched_numa_task_can_run(task, cpu) } {
                continue;
            }
            // SAFETY: The caller supplies live statistics storage.
            if unsafe { (*stats).idle_cpu } == -1 {
                // SAFETY: The caller supplies live statistics storage.
                unsafe { (*stats).idle_cpu = cpu };
            }
            // SAFETY: The CPU is a valid possible CPU.
            idle_core = unsafe { numa_idle_core(idle_core, cpu) };
        }
    }
    // SAFETY: This releases the RCU section acquired above.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };

    // SAFETY: The helper returns the live node CPU mask.
    let node_mask = unsafe { bindings::rust_helper_sched_numa_node_cpumask(nid) };
    // SAFETY: The node mask is live configuration data.
    let weight = unsafe { bindings::rust_helper_sched_numa_cpumask_weight(node_mask) };
    // SAFETY: The caller supplies live statistics storage.
    unsafe { (*stats).weight = weight };
    // SAFETY: The caller supplies live statistics storage.
    let node_type = unsafe { numa_classify(imbalance_pct, stats) };
    // SAFETY: The caller supplies live statistics storage.
    unsafe {
        (*stats).node_type = node_type;
        if idle_core >= 0 {
            (*stats).idle_cpu = idle_core;
        }
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `env` must point to a live placement environment. `selected`, when
/// non-null, must be a live task under an RCU read section or reference.
unsafe fn task_numa_assign(env: *mut TaskNumaEnv, selected: *mut Task, importance: c_long) {
    // SAFETY: The caller supplies a live placement environment.
    let dst_nid = unsafe { (*env).dst_nid };
    // SAFETY: The caller supplies a live placement environment.
    let mut dst_cpu = unsafe { (*env).dst_cpu };
    // SAFETY: The selected CPU is a live possible CPU.
    let mut rq = unsafe { bindings::rust_helper_sched_numa_cpu_rq(dst_cpu) };
    let mut assigned = false;

    // SAFETY: The caller supplies a live placement environment.
    let best_before = unsafe { (*env).best_cpu };
    if best_before != dst_cpu {
        // SAFETY: The destination runqueue is live.
        let was_active = unsafe { bindings::rust_helper_sched_numa_xchg_migrate_on(rq, 1) };
        if was_active != 0 {
            // SAFETY: The helper returns the node CPU mask.
            let mask = unsafe { bindings::rust_helper_sched_numa_node_cpumask(dst_nid) };
            let cpu_count = nr_cpu_ids();
            let start = dst_cpu;

            for step in 1..=cpu_count {
                let cpu = (start + step) % cpu_count;
                // SAFETY: The node mask is live configuration data.
                if !unsafe { bindings::rust_helper_sched_numa_cpumask_test(mask, cpu) } {
                    continue;
                }
                // SAFETY: The selected CPU is a possible CPU.
                let idle = unsafe { bindings::rust_helper_sched_numa_idle_cpu(cpu) };
                if cpu == best_before || !idle {
                    continue;
                }
                // SAFETY: The task is live for the caller.
                if !unsafe { bindings::rust_helper_sched_numa_task_can_run((*env).p, cpu) } {
                    continue;
                }

                dst_cpu = cpu;
                // SAFETY: The alternative CPU is a live possible CPU.
                rq = unsafe { bindings::rust_helper_sched_numa_cpu_rq(cpu) };
                // SAFETY: The alternative runqueue is live.
                if unsafe { bindings::rust_helper_sched_numa_xchg_migrate_on(rq, 1) } == 0 {
                    assigned = true;
                    break;
                }
            }
            if !assigned {
                return;
            }
        }
    }

    if best_before != -1 && best_before != dst_cpu {
        // SAFETY: The previous best CPU is a live possible CPU.
        let previous = unsafe { bindings::rust_helper_sched_numa_cpu_rq(best_before) };
        // SAFETY: The previous runqueue is live.
        unsafe { bindings::rust_helper_sched_numa_store_migrate_on(previous, 0) };
    }

    // SAFETY: The placement environment owns the previous best-task reference.
    let previous_task = unsafe { (*env).best_task };
    if !previous_task.is_null() {
        // SAFETY: The stored task owns the acquired reference.
        unsafe { bindings::rust_helper_sched_numa_put_task(previous_task) };
    }
    if !selected.is_null() {
        // SAFETY: The selected task remains live under the caller's RCU scope.
        unsafe { bindings::rust_helper_sched_numa_get_task(selected) };
    }

    // SAFETY: The caller supplies a live placement environment.
    unsafe {
        (*env).dst_cpu = dst_cpu;
        (*env).best_task = selected;
        (*env).best_imp = importance;
        (*env).best_cpu = dst_cpu;
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `env` must point to a live placement environment. `selected`, when
/// non-null, must remain live under the caller's RCU read section.
unsafe fn task_numa_assign_candidate(
    env: *mut TaskNumaEnv,
    selected: *mut Task,
    importance: c_long,
    may_move: bool,
) -> bool {
    let cpu = if selected.is_null() {
        // SAFETY: The caller supplies a live placement environment.
        let mut cpu = unsafe { (*env).dst_stats.idle_cpu };
        if cpu < 0 {
            // SAFETY: The caller supplies a live placement environment.
            cpu = unsafe { (*env).dst_cpu };
        }
        // SAFETY: The caller supplies a live placement environment.
        let best_cpu = unsafe { (*env).best_cpu };
        // SAFETY: The candidate CPU is a possible CPU.
        let candidate_idle = unsafe { bindings::rust_helper_sched_numa_idle_cpu(cpu) };
        let best_idle = if best_cpu >= 0 {
            // SAFETY: The previous best CPU is a live possible CPU.
            unsafe { bindings::rust_helper_sched_numa_idle_cpu(best_cpu) }
        } else {
            false
        };
        cpu = correct_idle_cpu(cpu, best_cpu, candidate_idle, best_idle);
        cpu
    } else {
        // SAFETY: The caller supplies a live placement environment.
        unsafe { (*env).dst_cpu }
    };
    // SAFETY: The corrected destination CPU replaces the trial CPU.
    unsafe { (*env).dst_cpu = cpu };

    // SAFETY: The environment and selected task satisfy the candidate rules.
    unsafe { task_numa_assign(env, selected, importance) };

    // SAFETY: The caller supplies a live placement environment.
    let best_cpu = unsafe { (*env).best_cpu };
    // SAFETY: The caller supplies a live placement environment.
    let best_task = unsafe { (*env).best_task };
    let best_cpu_idle = if may_move && selected.is_null() && best_cpu >= 0 {
        // SAFETY: The selected best CPU is a live possible CPU.
        unsafe { bindings::rust_helper_sched_numa_idle_cpu(best_cpu) }
    } else {
        false
    };
    let best_task_present = !may_move && !best_task.is_null();
    let best_task_preferred = if !best_task_present {
        0
    } else {
        // SAFETY: The stored best task is reference-protected and live.
        unsafe { (*best_task).numa_preferred_nid }
    };

    compare_stop_plan(
        may_move,
        selected.is_null(),
        best_cpu,
        best_cpu_idle,
        best_task_present,
        best_task_preferred,
        // SAFETY: The caller supplies a live placement environment.
        unsafe { (*env).src_nid },
    )
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn correct_idle_cpu(cpu: c_int, best_cpu: c_int, cpu_idle: bool, best_cpu_idle: bool) -> c_int {
    if !cpu_idle && best_cpu >= 0 && best_cpu_idle {
        best_cpu
    } else {
        cpu
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[allow(clippy::too_many_arguments)]
fn compare_stop_plan(
    may_move: bool,
    selected_is_null: bool,
    best_cpu: c_int,
    best_cpu_idle: bool,
    best_task_present: bool,
    best_task_preferred: c_int,
    src_nid: c_int,
) -> bool {
    if may_move {
        selected_is_null && best_cpu >= 0 && best_cpu_idle
    } else {
        best_task_present && best_task_preferred == src_nid
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `env` must point to a live placement environment.
unsafe fn load_too_imbalanced(src_load: c_long, dst_load: c_long, env: *mut TaskNumaEnv) -> bool {
    // SAFETY: The caller supplies a live placement environment.
    let src_capacity = unsafe { (*env).src_stats.compute_capacity } as c_long;
    // SAFETY: The caller supplies a live placement environment.
    let dst_capacity = unsafe { (*env).dst_stats.compute_capacity } as c_long;
    // SAFETY: The caller supplies a live placement environment.
    let original_src = unsafe { (*env).src_stats.load } as c_long;
    // SAFETY: The caller supplies a live placement environment.
    let original_dst = unsafe { (*env).dst_stats.load } as c_long;

    load_too_imbalanced_values(
        src_load,
        dst_load,
        src_capacity,
        dst_capacity,
        original_src,
        original_dst,
    )
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[allow(clippy::too_many_arguments)]
fn load_too_imbalanced_values(
    src_load: c_long,
    dst_load: c_long,
    src_capacity: c_long,
    dst_capacity: c_long,
    original_src_load: c_long,
    original_dst_load: c_long,
) -> bool {
    let imbalance = dst_load
        .wrapping_mul(src_capacity)
        .wrapping_sub(src_load.wrapping_mul(dst_capacity))
        .unsigned_abs();
    let old_imbalance = original_dst_load
        .wrapping_mul(src_capacity)
        .wrapping_sub(original_src_load.wrapping_mul(dst_capacity))
        .unsigned_abs();

    imbalance > old_imbalance
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// The caller must hold an RCU read section. `env` must describe a live
/// placement search and `best_task`, when present, must hold a task reference.
unsafe fn task_numa_compare_rcu(
    env: *mut TaskNumaEnv,
    task_importance: c_long,
    group_importance: c_long,
    may_move: bool,
) -> bool {
    // SAFETY: The caller supplies a live placement environment.
    let task = unsafe { (*env).p };
    // SAFETY: This is the current task, so its group is protected.
    let task_group = unsafe { bindings::rust_helper_sched_numa_task_group_curr(task) };
    // SAFETY: The caller supplies a live placement environment.
    let dst_cpu = unsafe { (*env).dst_cpu };
    // SAFETY: The destination CPU is a live possible CPU.
    let dst_rq = unsafe { bindings::rust_helper_sched_numa_cpu_rq(dst_cpu) };
    let mut importance = if task_group.is_null() {
        task_importance
    } else {
        group_importance
    };

    // SAFETY: This RCU section protects destination task and group pointers.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_lock() };
    // SAFETY: The destination runqueue is live under the RCU section.
    if unsafe { bindings::rust_helper_sched_numa_rq_migrate_on(dst_rq) } != 0 {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return false;
    }
    // SAFETY: The RCU section permits loading the destination current task.
    let mut current = unsafe { bindings::rust_helper_sched_numa_cpu_curr(dst_cpu) };
    if !current.is_null() {
        // SAFETY: The current task pointer is protected by RCU.
        let flags = unsafe { (*current).flags };
        // SAFETY: The current task pointer is protected by RCU.
        let mm = unsafe { (*current).mm };
        if flags & (PF_EXITING | PF_KTHREAD) != 0 || mm.is_null() {
            current = core::ptr::null_mut();
        }
    }
    if current == task {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return true;
    }
    if current.is_null() {
        let move_importance = importance;
        if may_move
            && move_importance
                >=
                    // SAFETY: The caller supplies a live placement environment.
                    unsafe { (*env).best_imp }
        {
            // SAFETY: The environment and null task describe an idle move.
            let stop = unsafe {
                task_numa_assign_candidate(env, core::ptr::null_mut(), importance, may_move)
            };
            // SAFETY: This releases the RCU section acquired above.
            unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
            return stop;
        }
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return false;
    }

    // SAFETY: The destination task is live under the RCU section.
    let src_cpu = unsafe { (*env).src_cpu };
    // SAFETY: The RCU section keeps the current task live.
    if !unsafe { bindings::rust_helper_sched_numa_task_can_run(current, src_cpu) } {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return false;
    }

    // SAFETY: The caller supplies a live placement environment.
    let best = unsafe { (*env).best_task };
    // SAFETY: The pending task's group is protected by the current context.
    let pending_preferred = unsafe { (*task).numa_preferred_nid };
    // SAFETY: The caller supplies a live placement environment.
    let src_nid = unsafe { (*env).src_nid };
    // SAFETY: The RCU section keeps the current task live.
    let current_preferred = unsafe { (*current).numa_preferred_nid };
    if !best.is_null() && pending_preferred == src_nid && current_preferred != src_nid {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return false;
    }

    // SAFETY: The RCU section protects the destination task's group.
    let current_group = unsafe { bindings::rust_helper_sched_numa_task_group_rcu(current) };
    // SAFETY: The caller supplies a live placement environment.
    let distance = unsafe { (*env).dist };
    // SAFETY: The caller supplies a live placement environment.
    let dst_nid = unsafe { (*env).dst_nid };
    if current_group == task_group {
        // SAFETY: The caller supplies a live placement environment.
        if unsafe { (*env).dst_stats.node_type } == NODE_HAS_SPARE {
            // SAFETY: This releases the RCU section acquired above.
            unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
            return false;
        }
        // SAFETY: The RCU section keeps the current task live.
        let src_weight = unsafe { task_weight(current, src_nid, distance) };
        // SAFETY: The RCU section keeps the current task live.
        let dst_weight = unsafe { task_weight(current, dst_nid, distance) };
        importance = task_importance
            .wrapping_add(src_weight as c_long)
            .wrapping_sub(dst_weight as c_long);
        if !current_group.is_null() {
            importance = importance.wrapping_sub(importance / 16);
        }
    } else if !current_group.is_null() && !task_group.is_null() {
        // SAFETY: The current task is live under RCU.
        let src_weight = unsafe { group_weight(current, src_nid, distance) };
        // SAFETY: The current task is live under RCU.
        let dst_weight = unsafe { group_weight(current, dst_nid, distance) };
        importance = importance
            .wrapping_add(src_weight as c_long)
            .wrapping_sub(dst_weight as c_long);
    } else {
        // SAFETY: The current task is live under RCU.
        let src_weight = unsafe { task_weight(current, src_nid, distance) };
        // SAFETY: The current task is live under RCU.
        let dst_weight = unsafe { task_weight(current, dst_nid, distance) };
        importance = importance
            .wrapping_add(src_weight as c_long)
            .wrapping_sub(dst_weight as c_long);
    }

    if current_preferred == dst_nid {
        importance = importance.wrapping_sub(importance / 16);
    }
    if current_preferred == src_nid {
        importance = importance.wrapping_add(importance / 8);
    }

    let move_importance = if task_group.is_null() {
        task_importance
    } else {
        group_importance
    };
    // SAFETY: The caller supplies a live placement environment.
    let best_importance = unsafe { (*env).best_imp };
    let mut assign_current = false;
    if may_move && move_importance > importance && move_importance > best_importance {
        importance = move_importance;
        current = core::ptr::null_mut();
        assign_current = true;
    }

    if !assign_current && !best.is_null() &&
        current_preferred == src_nid &&
        // SAFETY: The stored best task is reference-protected and live.
        unsafe { (*best).numa_preferred_nid } != src_nid
    {
        assign_current = true;
    }

    if !assign_current
        && (importance < SMALLIMP || importance <= best_importance.wrapping_add(SMALLIMP / 2))
    {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return false;
    }

    if !assign_current && !current.is_null() {
        // SAFETY: The pending task is live in the current context.
        let pending_load = unsafe { bindings::rust_helper_sched_numa_task_h_load(task) } as c_long;
        // SAFETY: The RCU section keeps the current task live.
        let current_load =
            unsafe { bindings::rust_helper_sched_numa_task_h_load(current) } as c_long;
        let load = pending_load.wrapping_sub(current_load);
        if load == 0 {
            assign_current = true;
        } else {
            // SAFETY: The caller supplies a live placement environment.
            let dst_load = unsafe { (*env).dst_stats.load } as c_long;
            // SAFETY: The caller supplies a live placement environment.
            let src_load = unsafe { (*env).src_stats.load } as c_long;
            let next_dst = dst_load.wrapping_add(load);
            let next_src = src_load.wrapping_sub(load);
            // SAFETY: The caller supplies a live placement environment.
            if unsafe { load_too_imbalanced(next_src, next_dst, env) } {
                // SAFETY: This releases the RCU section acquired above.
                unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
                return false;
            }
            assign_current = true;
        }
    }

    if assign_current {
        // SAFETY: The environment and selected task are live under RCU.
        let stop = unsafe { task_numa_assign_candidate(env, current, importance, may_move) };
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return stop;
    }

    // SAFETY: This releases the RCU section acquired above.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
    false
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// The caller must supply a live placement environment and hold an RCU read
/// section.
unsafe fn task_numa_compare(
    env: *mut TaskNumaEnv,
    task_importance: c_long,
    group_importance: c_long,
    may_move: bool,
) -> bool {
    // SAFETY: The caller supplies a live placement environment.
    unsafe { task_numa_compare_rcu(env, task_importance, group_importance, may_move) }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `env` must point to a live placement environment and `task` must remain
/// live for the migration search.
unsafe fn task_numa_find_cpu(
    env: *mut TaskNumaEnv,
    task_importance: c_long,
    group_importance: c_long,
) {
    let mut may_move = false;
    // SAFETY: The caller supplies a live placement environment.
    let dst_type = unsafe { (*env).dst_stats.node_type };
    if dst_type == NODE_HAS_SPARE {
        // SAFETY: The caller supplies a live placement environment.
        let src_running = unsafe { (*env).src_stats.nr_running } as c_int - 1;
        // SAFETY: The caller supplies a live placement environment.
        let dst_running = unsafe { (*env).dst_stats.nr_running } as c_int + 1;
        let imbalance = 0.max(dst_running.wrapping_sub(src_running));
        // SAFETY: The placement environment supplies its imbalance threshold.
        let threshold = unsafe { (*env).imb_numa_nr };
        // SAFETY: The helper applies the shared NUMA imbalance policy.
        let imbalance = unsafe {
            bindings::rust_helper_sched_numa_adjust_imbalance(imbalance, dst_running, threshold)
        };
        if imbalance == 0 {
            may_move = true;
            // SAFETY: The caller supplies a live placement environment.
            let idle_cpu = unsafe { (*env).dst_stats.idle_cpu };
            if idle_cpu >= 0 {
                // SAFETY: The caller supplies a live placement environment.
                unsafe { (*env).dst_cpu = idle_cpu };
                // SAFETY: The environment and idle CPU permit task-less move.
                unsafe { task_numa_assign(env, core::ptr::null_mut(), 0) };
                return;
            }
        }
    } else {
        // SAFETY: The placement environment names a live task.
        let task = unsafe { (*env).p };
        // SAFETY: The pending task is live in the current context.
        let load = unsafe { bindings::rust_helper_sched_numa_task_h_load(task) } as c_long;
        // SAFETY: The caller supplies a live placement environment.
        let dst_load = unsafe { (*env).dst_stats.load } as c_long;
        // SAFETY: The caller supplies a live placement environment.
        let src_load = unsafe { (*env).src_stats.load } as c_long;
        let next_dst = dst_load.wrapping_add(load);
        let next_src = src_load.wrapping_sub(load);
        // SAFETY: The load values and environment are live.
        may_move = !unsafe { load_too_imbalanced(next_src, next_dst, env) };
    }

    // SAFETY: The caller supplies a live placement environment.
    let dst_nid = unsafe { (*env).dst_nid };
    // SAFETY: The helper returns the live destination CPU mask.
    let mask = unsafe { bindings::rust_helper_sched_numa_node_cpumask(dst_nid) };
    // SAFETY: The placement environment names a live task.
    let task = unsafe { (*env).p };
    for cpu in 0..nr_cpu_ids() {
        // SAFETY: The destination mask is live configuration data.
        if !unsafe { bindings::rust_helper_sched_numa_cpumask_test(mask, cpu) } {
            continue;
        }
        // SAFETY: The task remains live in the current context.
        if !unsafe { bindings::rust_helper_sched_numa_task_can_run(task, cpu) } {
            continue;
        }
        // SAFETY: The caller supplies a live placement environment.
        unsafe { (*env).dst_cpu = cpu };
        // SAFETY: All pointers and CPU candidates are live.
        if unsafe { task_numa_compare(env, task_importance, group_importance, may_move) } {
            break;
        }
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to a live task permitted to migrate.
unsafe fn task_numa_migrate_inner(task: *mut Task) -> c_int {
    let empty_stats = bindings::numa_stats {
        load: 0,
        runnable: 0,
        util: 0,
        compute_capacity: 0,
        nr_running: 0,
        weight: 0,
        node_type: NODE_HAS_SPARE,
        idle_cpu: 0,
    };
    // SAFETY: The caller supplies a live task.
    let src_cpu = unsafe { bindings::rust_helper_sched_numa_task_cpu(task) };
    // SAFETY: The caller supplies a live task.
    let src_nid = unsafe { bindings::rust_helper_sched_numa_task_node(task) };
    let mut env = bindings::task_numa_env {
        p: task,
        src_cpu,
        src_nid,
        dst_cpu: 0,
        dst_nid: 0,
        imb_numa_nr: 0,
        src_stats: empty_stats,
        dst_stats: empty_stats,
        imbalance_pct: 112,
        dist: 0,
        best_task: core::ptr::null_mut(),
        best_imp: 0,
        best_cpu: -1,
    };

    // SAFETY: This RCU section protects the NUMA scheduler domain.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_lock() };
    // SAFETY: The source CPU is a live possible CPU under RCU.
    let domain = unsafe { bindings::rust_helper_sched_numa_sd((*addr_of!(env)).src_cpu) };
    if !domain.is_null() {
        // SAFETY: The scheduler domain is live under the RCU section.
        let imbalance = unsafe { (*domain).imbalance_pct };
        // SAFETY: The scheduler domain is live under the RCU section.
        let threshold = unsafe { (*domain).imb_numa_nr } as c_int;
        // SAFETY: This is a local environment object.
        unsafe {
            (*addr_of_mut!(env)).imbalance_pct = (100 + imbalance.wrapping_sub(100) / 2) as c_int;
            (*addr_of_mut!(env)).imb_numa_nr = threshold;
        }
    }
    // SAFETY: This releases the RCU section acquired above.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };

    if domain.is_null() {
        // SAFETY: The task is live and its source CPU is a possible CPU.
        unsafe { bindings::rust_helper_sched_numa_set_preferred(task, (*addr_of!(env)).src_nid) };
        return EINVAL;
    }

    // SAFETY: The task is live.
    let preferred = unsafe { (*task).numa_preferred_nid };
    // SAFETY: This is a local environment object.
    unsafe { (*addr_of_mut!(env)).dst_nid = preferred };
    // SAFETY: The source and preferred nodes are live topology indices.
    let distance = unsafe {
        bindings::rust_helper_sched_numa_node_distance((*addr_of!(env)).src_nid, preferred)
    };
    // SAFETY: This is a local environment object.
    unsafe { (*addr_of_mut!(env)).dist = distance };
    // SAFETY: The task is live in the current context.
    let mut source_task_weight =
        unsafe { task_weight(task, (*addr_of!(env)).src_nid, distance) } as c_long;
    // SAFETY: The task is live in the current context.
    let mut source_group_weight =
        unsafe { group_weight(task, (*addr_of!(env)).src_nid, distance) } as c_long;
    // SAFETY: The environment points to live statistics storage.
    unsafe {
        update_numa_stats(
            addr_of_mut!(env),
            addr_of_mut!((*addr_of_mut!(env)).src_stats),
            (*addr_of!(env)).src_nid,
            false,
        )
    };
    // SAFETY: The task and environment are live.
    let destination_weight = unsafe { task_weight(task, preferred, distance) } as c_long;
    // SAFETY: The task and environment are live.
    let destination_group_weight = unsafe { group_weight(task, preferred, distance) } as c_long;
    let mut task_importance = destination_weight.wrapping_sub(source_task_weight);
    let mut group_importance = destination_group_weight.wrapping_sub(source_group_weight);
    // SAFETY: The environment points to live statistics storage.
    unsafe {
        update_numa_stats(
            addr_of_mut!(env),
            addr_of_mut!((*addr_of_mut!(env)).dst_stats),
            preferred,
            true,
        )
    };
    // SAFETY: The initialized environment is live.
    unsafe { task_numa_find_cpu(addr_of_mut!(env), task_importance, group_importance) };

    // SAFETY: The task is current and permits reading its group.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_curr(task) };
    // SAFETY: This is a local environment object.
    let mut best_cpu = unsafe { addr_of!(env).read().best_cpu };
    let multi_node = !group.is_null() &&
        // SAFETY: The non-null group is live in the current task context.
        unsafe { (*group).active_nodes } > 1;
    if best_cpu == -1 || multi_node {
        for nid in 0..nr_node_ids() {
            // SAFETY: The helper queries CPU-node state for a possible node.
            if !unsafe { bindings::rust_helper_sched_numa_node_has_cpu(nid) } {
                continue;
            }
            // SAFETY: This is a local environment object.
            if nid == unsafe { (*addr_of!(env)).src_nid } || nid == preferred {
                continue;
            }
            // SAFETY: The helper queries distances between valid nodes.
            let distance = unsafe {
                bindings::rust_helper_sched_numa_node_distance(
                    (*addr_of!(env)).src_nid,
                    (*addr_of!(env)).dst_nid,
                )
            };
            // SAFETY: The topology helper returns the configured topology.
            let topology = unsafe { bindings::rust_helper_sched_numa_topology_type() };
            // SAFETY: This is a live local environment object.
            let previous_distance = unsafe { (*addr_of!(env)).dist };
            if topology == TOPOLOGY_BACKPLANE && distance != previous_distance {
                // SAFETY: The task is live in the current context.
                source_task_weight =
                    unsafe { task_weight(task, (*addr_of!(env)).src_nid, distance) } as c_long;
                // SAFETY: The task is live in the current context.
                source_group_weight =
                    unsafe { group_weight(task, (*addr_of!(env)).src_nid, distance) } as c_long;
            }

            // SAFETY: The task is live in the current context.
            let node_weight = unsafe { task_weight(task, nid, distance) } as c_long;
            // SAFETY: The task is live in the current context.
            let node_group_weight = unsafe { group_weight(task, nid, distance) } as c_long;
            task_importance = node_weight.wrapping_sub(source_task_weight);
            group_importance = node_group_weight.wrapping_sub(source_group_weight);
            if task_importance < 0 && group_importance < 0 {
                continue;
            }
            // SAFETY: This is a local environment object.
            unsafe {
                (*addr_of_mut!(env)).dist = distance;
                (*addr_of_mut!(env)).dst_nid = nid;
            }
            // SAFETY: The environment points to live statistics storage.
            unsafe {
                update_numa_stats(
                    addr_of_mut!(env),
                    addr_of_mut!((*addr_of_mut!(env)).dst_stats),
                    nid,
                    true,
                )
            };
            // SAFETY: The initialized environment is live.
            unsafe { task_numa_find_cpu(addr_of_mut!(env), task_importance, group_importance) };
            // SAFETY: This is a local environment object.
            best_cpu = unsafe { addr_of!(env).read().best_cpu };
        }
    }

    if !group.is_null() {
        let selected_nid = if best_cpu == -1 {
            // SAFETY: This is a local environment object.
            unsafe { (*addr_of!(env)).src_nid }
        } else {
            // SAFETY: The selected CPU is a valid possible CPU.
            unsafe { bindings::rust_helper_sched_numa_cpu_to_node(best_cpu) }
        };
        if selected_nid != preferred {
            // SAFETY: The task is live and the selected node is valid.
            unsafe { bindings::rust_helper_sched_numa_set_preferred(task, selected_nid) };
        }
    }

    if best_cpu == -1 {
        // SAFETY: The task and source CPU are live.
        unsafe {
            bindings::rust_helper_sched_numa_trace_stick(
                task,
                (*addr_of!(env)).src_cpu,
                core::ptr::null_mut(),
                -1,
            )
        };
        return EAGAIN;
    }

    // SAFETY: The selected best CPU is a valid possible CPU.
    let best_rq = unsafe { bindings::rust_helper_sched_numa_cpu_rq(best_cpu) };
    // SAFETY: This is a local environment object.
    let best_task = unsafe { addr_of!(env).read().best_task };
    let result = if best_task.is_null() {
        // SAFETY: The task and selected CPU are live.
        unsafe { bindings::rust_helper_sched_numa_migrate_task(task, best_cpu) }
    } else {
        // SAFETY: Both tasks and both CPU indices are live.
        unsafe {
            bindings::rust_helper_sched_numa_migrate_swap(
                task,
                best_task,
                best_cpu,
                (*addr_of!(env)).src_cpu,
            )
        }
    };
    // SAFETY: The selected runqueue is live after migration serialization.
    unsafe { bindings::rust_helper_sched_numa_store_migrate_on(best_rq, 0) };

    if result != 0 {
        // SAFETY: The task, optional swap task, and CPU indices are live.
        unsafe {
            bindings::rust_helper_sched_numa_trace_stick(
                task,
                (*addr_of!(env)).src_cpu,
                best_task,
                best_cpu,
            )
        };
    }
    if !best_task.is_null() {
        // SAFETY: The environment owns the acquired best-task reference.
        unsafe { bindings::rust_helper_sched_numa_put_task(best_task) };
    }
    result
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its argument and may be called with any pointer.
unsafe extern "C" fn task_numa_migrate(_p: *mut Task) -> c_int {
    if !admit(Entry::Migrate) || !progress(Entry::Migrate) {
        return EINVAL;
    }
    complete(Entry::Migrate);
    EINVAL
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to a live task permitted to migrate.
unsafe extern "C" fn task_numa_migrate(task: *mut Task) -> c_int {
    if !admit(Entry::Migrate) || !progress(Entry::Migrate) {
        return EINVAL;
    }
    // SAFETY: The caller supplies a live task.
    let result = unsafe { task_numa_migrate_inner(task) };
    complete(Entry::Migrate);
    result
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its argument and may be called with any pointer.
unsafe extern "C" fn numa_migrate_preferred(_p: *mut Task) {
    if !admit(Entry::MigratePreferred) || !progress(Entry::MigratePreferred) {
        return;
    }
    complete(Entry::MigratePreferred);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task.
unsafe fn numa_migrate_preferred_inner(task: *mut Task) {
    // SAFETY: The caller supplies a live task.
    let preferred = unsafe { (*task).numa_preferred_nid };
    // SAFETY: The caller supplies a live task.
    let faults = unsafe { (*task).numa_faults };
    if preferred == NUMA_NO_NODE || faults.is_null() {
        return;
    }

    // SAFETY: The helper returns the configured timer frequency.
    let hz = unsafe { bindings::rust_helper_sched_numa_hz() } as c_ulong;
    // SAFETY: The caller supplies a live task.
    let scan_period = unsafe { (*task).numa_scan_period };
    let interval = hz.min(msecs_to_jiffies(scan_period) / 16);
    // SAFETY: The caller supplies a live task.
    unsafe { (*task).numa_migrate_retry = jiffies().wrapping_add(interval) };

    // SAFETY: The task has a stable scheduler CPU.
    if unsafe { bindings::rust_helper_sched_numa_task_node(task) } == preferred {
        return;
    }
    // SAFETY: The task and preferred node are live.
    let _ = unsafe { task_numa_migrate_inner(task) };
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to the live current task.
unsafe extern "C" fn numa_migrate_preferred(task: *mut Task) {
    if !admit(Entry::MigratePreferred) || !progress(Entry::MigratePreferred) {
        return;
    }
    // SAFETY: The caller supplies a live task.
    unsafe { numa_migrate_preferred_inner(task) };
    complete(Entry::MigratePreferred);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `group` must point to a live locked NUMA group.
unsafe fn numa_group_count_active_nodes(group: *mut NumaGroup) {
    let mut max_faults = 0;
    let mut active_nodes = 0;

    for nid in 0..nr_node_ids() {
        // SAFETY: The helper queries node CPU state for a possible node.
        if !unsafe { bindings::rust_helper_sched_numa_node_has_cpu(nid) } {
            continue;
        }
        // SAFETY: The caller supplies a live group.
        let faults = unsafe { group_faults_cpu(group, nid) };
        if faults > max_faults {
            max_faults = faults;
        }
    }

    for nid in 0..nr_node_ids() {
        // SAFETY: The helper queries node CPU state for a possible node.
        if !unsafe { bindings::rust_helper_sched_numa_node_has_cpu(nid) } {
            continue;
        }
        // SAFETY: The caller supplies a live group.
        let faults = unsafe { group_faults_cpu(group, nid) };
        if faults.wrapping_mul(ACTIVE_NODE_FRACTION) > max_faults {
            active_nodes += 1;
        }
    }

    // SAFETY: The caller supplies a live, locked NUMA group.
    unsafe {
        (*group).max_faults_cpu = max_faults;
        (*group).active_nodes = active_nodes;
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct ScanPeriodPlan {
    period: u32,
    update_deadline: bool,
}

#[cfg(CONFIG_NUMA_BALANCING)]
struct ScanPeriodInput {
    period: u32,
    local: c_ulong,
    remote: c_ulong,
    shared: c_ulong,
    private: c_ulong,
    failed: c_ulong,
    minimum: u32,
    maximum: u32,
    period_maximum: u32,
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scan_period_plan_values(input: ScanPeriodInput) -> ScanPeriodPlan {
    if input.local.wrapping_add(input.shared) == 0 || input.failed != 0 {
        return ScanPeriodPlan {
            period: input.period.wrapping_shl(1).min(input.period_maximum),
            update_deadline: true,
        };
    }

    let period_slot = input.period.wrapping_add(PERIOD_SLOTS - 1) / PERIOD_SLOTS;
    let local_remote = input.local.wrapping_add(input.remote);
    let shared_private = input.private.wrapping_add(input.shared);
    let lr_ratio = input
        .local
        .wrapping_mul(PERIOD_SLOTS as c_ulong)
        .checked_div(local_remote)
        .map_or(0, |value| value as c_int);
    let ps_ratio = input
        .private
        .wrapping_mul(PERIOD_SLOTS as c_ulong)
        .checked_div(shared_private)
        .map_or(0, |value| value as c_int);
    let difference = if ps_ratio >= PERIOD_THRESHOLD {
        let mut slot = ps_ratio - PERIOD_THRESHOLD;
        if slot == 0 {
            slot = 1;
        }
        slot.wrapping_mul(period_slot as c_int)
    } else if lr_ratio >= PERIOD_THRESHOLD {
        let mut slot = lr_ratio - PERIOD_THRESHOLD;
        if slot == 0 {
            slot = 1;
        }
        slot.wrapping_mul(period_slot as c_int)
    } else {
        let ratio = lr_ratio.max(ps_ratio);
        -(PERIOD_THRESHOLD - ratio).wrapping_mul(period_slot as c_int)
    };
    let candidate = input.period.wrapping_add(difference as u32);

    ScanPeriodPlan {
        period: candidate.max(input.minimum).min(input.maximum),
        update_deadline: false,
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task with a live address space.
unsafe fn update_task_scan_period(task: *mut Task, shared: c_ulong, private: c_ulong) {
    // SAFETY: The caller supplies a live task and address space.
    let mm = unsafe { (*task).mm };
    // SAFETY: The caller supplies a live task.
    let remote = unsafe { (*task).numa_faults_locality[0] };
    // SAFETY: The caller supplies a live task.
    let local = unsafe { (*task).numa_faults_locality[1] };
    // SAFETY: The caller supplies a live task.
    let failed = unsafe { (*task).numa_faults_locality[2] };
    // SAFETY: The caller supplies a live task.
    let period = unsafe { (*task).numa_scan_period };
    // SAFETY: The caller supplies a live task.
    let period_maximum = unsafe { (*task).numa_scan_period_max };
    let slow_down = local.wrapping_add(shared) == 0 || failed != 0;
    let (minimum, maximum) = if slow_down {
        (0, 0)
    } else {
        // SAFETY: The caller supplies a live task with an address space.
        let minimum = unsafe { task_scan_min(task) };
        // SAFETY: The caller supplies a live task with an address space.
        let maximum = unsafe { task_scan_max(task) };
        (minimum, maximum)
    };
    let plan = scan_period_plan_values(ScanPeriodInput {
        period,
        local,
        remote,
        shared,
        private,
        failed,
        minimum,
        maximum,
        period_maximum,
    });
    // SAFETY: The caller supplies a live task and address space.
    unsafe {
        (*task).numa_scan_period = plan.period;
        if plan.update_deadline {
            bindings::rust_helper_sched_numa_mm_set_next_scan(
                mm,
                jiffies().wrapping_add(msecs_to_jiffies(plan.period)),
            );
        }
    }

    // SAFETY: The caller supplies a live task.
    unsafe { (*task).numa_faults_locality = [0, 0, 0] };
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task.
unsafe fn numa_get_avg_runtime(task: *mut Task) -> (u64, u64) {
    // SAFETY: The caller supplies a live task.
    let now = unsafe { (*task).se.exec_start };
    // SAFETY: The caller supplies a live task.
    let runtime = unsafe { (*task).se.sum_exec_runtime };
    // SAFETY: The caller supplies a live task.
    let last_placement = unsafe { (*task).last_task_numa_placement };

    let (delta, period) = if last_placement != 0 {
        // SAFETY: The caller supplies a live task.
        let last_runtime = unsafe { (*task).last_sum_exec_runtime };
        let period = now.wrapping_sub(last_placement);
        let period = if (period as i64) < 0 { 0 } else { period };
        (runtime.wrapping_sub(last_runtime), period)
    } else {
        // SAFETY: The caller supplies a live task.
        let delta = unsafe { (*task).se.avg.load_sum };
        // SAFETY: The helper returns the scheduler's configured load average.
        let period = unsafe { bindings::rust_helper_sched_numa_load_avg_max() };
        (delta, period)
    };

    // SAFETY: The caller supplies a live task.
    unsafe {
        (*task).last_sum_exec_runtime = runtime;
        (*task).last_task_numa_placement = now;
    }
    (delta, period)
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn scaled_cpu_faults(
    runtime: u64,
    period: u64,
    buffered_cpu: c_ulong,
    total_faults: c_ulong,
) -> c_ulong {
    let scaled_runtime = runtime.wrapping_shl(16);
    // C stores the u64 quotient in a long before multiplying by an
    // unsigned long. Keep the c_ulong width for 32-bit targets.
    let weight = scaled_runtime
        .checked_div(period.wrapping_add(1))
        .unwrap_or(scaled_runtime) as c_ulong;
    let weighted_numerator = weight.wrapping_mul(buffered_cpu);
    weighted_numerator
        .checked_div(total_faults.wrapping_add(1))
        .unwrap_or(weighted_numerator)
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task.
unsafe fn preferred_group_nid(task: *mut Task, initial_nid: c_int) -> c_int {
    // SAFETY: The topology helper returns the configured topology.
    let topology = unsafe { bindings::rust_helper_sched_numa_topology_type() };
    if topology == TOPOLOGY_DIRECT {
        return initial_nid;
    }
    // SAFETY: The topology helper takes a snapshot of the configured distance.
    let max_distance = unsafe { bindings::rust_helper_sched_numa_max_distance() };

    if topology == TOPOLOGY_GLUELESS {
        let mut maximum = 0;
        let mut best = initial_nid;
        for node in 0..nr_node_ids() {
            // SAFETY: The helper queries node CPU state for a possible node.
            if !unsafe { bindings::rust_helper_sched_numa_node_has_cpu(node) } {
                continue;
            }
            // SAFETY: The task is live in the current context.
            let score = unsafe { group_weight(task, node, max_distance) };
            if score > maximum {
                maximum = score;
                best = node;
            }
        }
        return best;
    }

    let mut nodes = [false; MAX_NUMNODES];
    for node in 0..nr_node_ids() {
        // SAFETY: The helper queries node CPU state for a possible node.
        if unsafe { bindings::rust_helper_sched_numa_node_has_cpu(node) } {
            nodes[node as usize] = true;
        }
    }
    let mut nid = initial_nid;

    for distance in (LOCAL_DISTANCE as c_int + 1..=max_distance).rev() {
        // SAFETY: The topology helper queries a configured distance.
        if !unsafe { bindings::rust_helper_sched_numa_find_distance(distance) } {
            continue;
        }
        let mut maximum = 0;
        let mut best_group = [false; MAX_NUMNODES];

        for first in 0..nr_node_ids() {
            if !nodes[first as usize] {
                continue;
            }
            let mut faults: c_ulong = 0;
            let mut group = [false; MAX_NUMNODES];

            for second in 0..nr_node_ids() {
                if !nodes[second as usize] {
                    continue;
                }
                // SAFETY: The topology helper reads the graph for valid nodes.
                let node_distance =
                    unsafe { bindings::rust_helper_sched_numa_node_distance(first, second) };
                if node_distance < distance {
                    // SAFETY: The task is live in the current context.
                    let node_faults = unsafe { group_faults(task, second) };
                    faults = faults.wrapping_add(node_faults);
                    group[second as usize] = true;
                    nodes[second as usize] = false;
                }
            }
            if faults > maximum {
                maximum = faults;
                best_group = group;
                nid = first;
            }
        }
        if maximum == 0 {
            break;
        }
        nodes = best_group;
    }

    nid
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task with a live address space.
unsafe fn task_numa_placement_inner(task: *mut Task) {
    // SAFETY: The caller supplies a live task and address space.
    let mm = unsafe { (*task).mm };
    // SAFETY: The address space is live and permits a volatile sequence read.
    let sequence = unsafe { bindings::rust_helper_sched_numa_mm_scan_seq(mm) };
    // SAFETY: The caller supplies a live task.
    if unsafe { (*task).numa_scan_seq } == sequence {
        return;
    }
    // SAFETY: The caller supplies a live task.
    unsafe { (*task).numa_scan_seq = sequence };
    // SAFETY: The caller supplies a live task with an address space.
    let scan_max = unsafe { task_scan_max(task) };
    // SAFETY: The caller supplies a live task.
    unsafe { (*task).numa_scan_period_max = scan_max };
    // SAFETY: The caller supplies a live task.
    let total_faults =
        unsafe { (*task).numa_faults_locality[0].wrapping_add((*task).numa_faults_locality[1]) };
    // SAFETY: The caller supplies a live task.
    let (runtime, period) = unsafe { numa_get_avg_runtime(task) };
    // SAFETY: The task is current and permits reading its group.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_curr(task) };
    if !group.is_null() {
        // SAFETY: The current task's group is live.
        unsafe { bindings::rust_helper_sched_numa_group_lock_irq(group) };
    }

    let mut max_nid = NUMA_NO_NODE;
    let mut max_faults = 0;
    let mut fault_types = [0 as c_ulong; FAULT_TYPES as usize];
    for nid in 0..nr_node_ids() {
        // SAFETY: The helper queries online node state for a possible node.
        if !unsafe { bindings::rust_helper_sched_numa_node_online(nid) } {
            continue;
        }
        let mut faults: c_ulong = 0;
        let mut grouped_faults: c_ulong = 0;

        for private in 0..FAULT_TYPES {
            let mem_index = fault_index(STAT_MEM, nid, private);
            let mem_buffer_index = fault_index(STAT_MEMBUF, nid, private);
            let cpu_index = fault_index(STAT_CPU, nid, private);
            let cpu_buffer_index = fault_index(STAT_CPUBUF, nid, private);
            // SAFETY: The task owns the full four-region fault array.
            let mem = unsafe { task_fault(task, mem_index) };
            // SAFETY: The task owns the full four-region fault array.
            let buffered = unsafe { task_fault(task, mem_buffer_index) };
            // SAFETY: The task owns the full four-region fault array.
            let cpu = unsafe { task_fault(task, cpu_index) };
            // SAFETY: The task owns the full four-region fault array.
            let buffered_cpu = unsafe { task_fault(task, cpu_buffer_index) };

            let difference = buffered.wrapping_sub(mem / 2) as c_long;
            fault_types[private as usize] = fault_types[private as usize].wrapping_add(buffered);
            // SAFETY: The task owns the fault storage.
            unsafe {
                task_fault_set(task, mem_buffer_index, 0);
            }

            let weighted_cpu = scaled_cpu_faults(runtime, period, buffered_cpu, total_faults);
            let cpu_difference = weighted_cpu.wrapping_sub(cpu / 2) as c_long;
            // SAFETY: The task owns the fault storage.
            unsafe {
                task_fault_set(task, cpu_buffer_index, 0);
            }

            let new_mem = mem.wrapping_add(difference as c_ulong);
            let new_cpu = cpu.wrapping_add(cpu_difference as c_ulong);
            // SAFETY: The task owns the fault storage.
            unsafe {
                task_fault_set(task, mem_index, new_mem);
                task_fault_set(task, cpu_index, new_cpu);
            }
            faults = faults.wrapping_add(new_mem);
            // SAFETY: The caller supplies a live task.
            unsafe {
                (*task).total_numa_faults = (*task)
                    .total_numa_faults
                    .wrapping_add(difference as c_ulong);
            }
            if !group.is_null() {
                // SAFETY: The group is live and locked.
                let group_mem = unsafe { group_fault(group, mem_index) };
                // SAFETY: The group is live and locked.
                let group_cpu = unsafe { group_fault(group, cpu_index) };
                let updated_group_mem = group_mem.wrapping_add(difference as c_ulong);
                let updated_group_cpu = group_cpu.wrapping_add(cpu_difference as c_ulong);
                // SAFETY: The group owns the full fault array.
                unsafe {
                    group_fault_set(group, mem_index, updated_group_mem);
                    group_fault_set(group, cpu_index, updated_group_cpu);
                    (*group).total_faults =
                        (*group).total_faults.wrapping_add(difference as c_ulong);
                }
                grouped_faults = grouped_faults.wrapping_add(updated_group_mem);
            }
            // SAFETY: The task is live and this side effect is independent.
            unsafe { bindings::rust_helper_sched_numa_update_footprint(task, difference) };
        }

        if group.is_null() {
            if faults > max_faults {
                max_faults = faults;
                max_nid = nid;
            }
        } else if grouped_faults > max_faults {
            max_faults = grouped_faults;
            max_nid = nid;
        }
    }

    // SAFETY: The helper maps an arbitrary node to the nearest CPU node.
    let mut selected_nid = unsafe { bindings::rust_helper_sched_numa_nearest_cpu_node(max_nid) };
    if !group.is_null() {
        // SAFETY: The group is live and locked.
        unsafe { numa_group_count_active_nodes(group) };
        // SAFETY: The group lock is held above.
        unsafe { bindings::rust_helper_sched_numa_group_unlock_irq(group) };
        // SAFETY: The task is live in the current context.
        selected_nid = unsafe { preferred_group_nid(task, selected_nid) };
    }

    if max_faults != 0 &&
        // SAFETY: The caller supplies a live task.
        selected_nid != unsafe { (*task).numa_preferred_nid }
    {
        // SAFETY: The task and selected node are live.
        unsafe { bindings::rust_helper_sched_numa_set_preferred(task, selected_nid) };
    }
    // SAFETY: The task is live.
    unsafe { update_task_scan_period(task, fault_types[0], fault_types[1]) };
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its argument and may be called with any pointer.
unsafe extern "C" fn task_numa_placement(_task: *mut Task) {
    if !admit(Entry::Placement) || !progress(Entry::Placement) {
        return;
    }
    complete(Entry::Placement);
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to the live current task with a live address space.
unsafe extern "C" fn task_numa_placement(task: *mut Task) {
    if !admit(Entry::Placement) || !progress(Entry::Placement) {
        return;
    }
    // SAFETY: The caller supplies a live current task.
    unsafe { task_numa_placement_inner(task) };
    complete(Entry::Placement);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// The caller must transfer one valid reference to a live NUMA group.
unsafe fn put_numa_group(group: *mut NumaGroup) {
    // SAFETY: The caller transfers one live group reference.
    if unsafe { bindings::rust_helper_sched_numa_refcount_dec_and_test(group) } {
        // SAFETY: The zero reference makes the group exclusively releasable.
        unsafe { bindings::rust_helper_sched_numa_free_group_rcu(group) };
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must be the live current task, `cpupid` must encode a possible CPU,
/// and `priv_fault` must point to writable result storage.
unsafe fn task_numa_group_join(
    task: *mut Task,
    cpupid: c_int,
    flags: c_int,
    priv_fault: *mut c_int,
) -> Option<(*mut NumaGroup, *mut NumaGroup)> {
    // SAFETY: The task is current and permits reading its group.
    if unsafe { bindings::rust_helper_sched_numa_task_group_curr(task) }.is_null() {
        let nodes = nr_node_ids() as u32;
        let size = core::mem::size_of::<NumaGroup>() as u32
            + FAULT_STATS
                .wrapping_mul(nodes)
                .wrapping_mul(core::mem::size_of::<c_ulong>() as u32);
        // SAFETY: The allocator returns zeroed storage or null.
        let group = unsafe { bindings::rust_helper_sched_numa_alloc_group(size) };
        if group.is_null() {
            return None;
        }
        let entries = FAULT_STATS.wrapping_mul(nodes);
        // SAFETY: The allocated group owns the initialized layout.
        unsafe {
            bindings::rust_helper_sched_numa_refcount_set(group, 1);
            bindings::rust_helper_sched_numa_group_lock_init(group);
            (*group).active_nodes = 1;
            (*group).max_faults_cpu = 0;
            (*group).gid = (*task).pid;
            (*group).nr_tasks = 1;
            (*group).total_faults = (*task).total_numa_faults;
        }
        for index in 0..entries {
            // SAFETY: The task owns the allocated fault storage.
            let value = unsafe { task_fault(task, index) };
            // SAFETY: The new group owns `entries` fault slots.
            unsafe { group_fault_set(group, index, value) };
        }
        // SAFETY: This publishes the initialized group to the current task.
        unsafe { bindings::rust_helper_sched_numa_task_group_store(task, group) };
    }

    // SAFETY: The helper converts the encoded destination CPU.
    let cpu = unsafe { bindings::rust_helper_sched_numa_cpupid_cpu(cpupid) };
    let mut join;

    // SAFETY: This RCU section protects the destination task and group.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_lock() };
    // SAFETY: The destination runqueue is live under the RCU section.
    let destination = unsafe { bindings::rust_helper_sched_numa_cpu_curr(cpu) };
    // SAFETY: The destination task is live under the RCU section.
    if destination.is_null()
        // SAFETY: The destination task is live under the RCU section.
        || !unsafe { bindings::rust_helper_sched_numa_cpupid_matches(destination, cpupid) }
    {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return None;
    }
    // SAFETY: The RCU section permits reading the destination group.
    let join_target = unsafe { bindings::rust_helper_sched_numa_task_group_rcu(destination) };
    if join_target.is_null() {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return None;
    }
    // SAFETY: The current task permits reading its own group.
    let own = unsafe { bindings::rust_helper_sched_numa_task_group_curr(task) };
    if own.is_null() || own == join_target {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return None;
    }
    // SAFETY: Both groups are live under the RCU section.
    let own_tasks = unsafe { (*own).nr_tasks };
    // SAFETY: Both groups are live under the RCU section.
    let target_tasks = unsafe { (*join_target).nr_tasks };
    if own_tasks > target_tasks
        || (own_tasks == target_tasks && (own as usize) > (join_target as usize))
    {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return None;
    }

    // SAFETY: The helper returns the current task pointer.
    let current = unsafe { bindings::rust_helper_sched_numa_current() };
    // SAFETY: Both tasks are live under the RCU section.
    join = unsafe { bindings::rust_helper_sched_numa_same_mm(destination, current) };
    if flags & TNF_SHARED != 0 {
        join = true;
    }
    // SAFETY: The caller supplies a live private-fault result.
    unsafe { *priv_fault = c_int::from(!join) };
    if join &&
        // SAFETY: The destination group is live under the RCU section.
        !unsafe {
            bindings::rust_helper_sched_numa_refcount_inc(join_target)
        }
    {
        // SAFETY: This releases the RCU section acquired above.
        unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };
        return None;
    }
    // SAFETY: This releases the RCU section acquired above.
    unsafe { bindings::rust_helper_sched_numa_rcu_read_unlock() };

    if join {
        Some((own, join_target))
    } else {
        None
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task`, `cpupid`, and `priv_fault` must satisfy `task_numa_group_join`, and
/// the caller must hold the current task's scheduling context.
unsafe fn task_numa_group_inner(
    task: *mut Task,
    cpupid: c_int,
    flags: c_int,
    priv_fault: *mut c_int,
) {
    // SAFETY: All task, CPU-prefix, and result pointers are live.
    let Some((own, target)) = (unsafe { task_numa_group_join(task, cpupid, flags, priv_fault) })
    else {
        return;
    };
    // SAFETY: This transition is never invoked with interrupts disabled.
    let disabled = unsafe { bindings::rust_helper_sched_numa_irqs_disabled() };
    // SAFETY: The helper records the lock-context violation.
    unsafe { bindings::rust_helper_sched_numa_warn_once(disabled) };

    if (own as usize) < (target as usize) {
        // SAFETY: Acquiring lesser address first preserves lock ordering.
        unsafe { bindings::rust_helper_sched_numa_group_lock_irq(own) };
        // SAFETY: The second group uses a nested lock class.
        unsafe { bindings::rust_helper_sched_numa_group_lock_nested(target) };
    } else {
        // SAFETY: Acquiring lesser address first preserves lock ordering.
        unsafe { bindings::rust_helper_sched_numa_group_lock_irq(target) };
        // SAFETY: The second group uses a nested lock class.
        unsafe { bindings::rust_helper_sched_numa_group_lock_nested(own) };
    }

    let entries = FAULT_STATS.wrapping_mul(nr_node_ids() as u32);
    // SAFETY: Both groups are live and locked.
    let task_total = unsafe { (*task).total_numa_faults };
    for index in 0..entries {
        // SAFETY: The task owns its full fault array.
        let value = unsafe { task_fault(task, index) };
        // SAFETY: Both groups own full fault arrays and are locked.
        unsafe {
            let own_value = group_fault(own, index);
            group_fault_set(own, index, own_value.wrapping_sub(value));
            let target_value = group_fault(target, index);
            group_fault_set(target, index, target_value.wrapping_add(value));
        }
    }
    // SAFETY: Both groups are locked and live.
    unsafe {
        (*own).total_faults = (*own).total_faults.wrapping_sub(task_total);
        (*target).total_faults = (*target).total_faults.wrapping_add(task_total);
        (*own).nr_tasks -= 1;
        (*target).nr_tasks += 1;
    }

    // SAFETY: C releases the previous group first and the target group last.
    unsafe {
        bindings::rust_helper_sched_numa_group_unlock(own);
        bindings::rust_helper_sched_numa_group_unlock_irq(target);
    }

    // SAFETY: Publish the joined group before dropping the old reference.
    unsafe {
        bindings::rust_helper_sched_numa_task_group_store(task, target);
        put_numa_group(own);
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must be the live current task or a task being finalized by current.
unsafe fn task_numa_free_inner(task: *mut Task, final_free: bool) {
    // SAFETY: The caller supplies a live task or a task being finalized.
    let raw_group = unsafe { bindings::rust_helper_sched_numa_task_group_raw(task) };
    // SAFETY: The caller supplies a live task.
    let faults = unsafe { (*task).numa_faults };
    if faults.is_null() {
        return;
    }

    if !raw_group.is_null() {
        let mut flags = 0;
        // SAFETY: The group is live and owns the statistics lock.
        unsafe { bindings::rust_helper_sched_numa_group_lock_irqsave(raw_group, &mut flags) };
        let entries = FAULT_STATS.wrapping_mul(nr_node_ids() as u32);
        for index in 0..entries {
            // SAFETY: The task owns its full fault array.
            let value = unsafe { task_fault(task, index) };
            // SAFETY: The locked group owns a full fault array.
            unsafe {
                let group_value = group_fault(raw_group, index);
                group_fault_set(raw_group, index, group_value.wrapping_sub(value));
            }
        }
        // SAFETY: The group is live and locked.
        unsafe {
            (*raw_group).total_faults = (*raw_group)
                .total_faults
                .wrapping_sub((*task).total_numa_faults);
            (*raw_group).nr_tasks -= 1;
            bindings::rust_helper_sched_numa_group_unlock_irqrestore(raw_group, flags);
            bindings::rust_helper_sched_numa_task_group_clear(task);
        }
        // SAFETY: The task consumed its reference to the group.
        unsafe { put_numa_group(raw_group) };
    }

    if final_free {
        // SAFETY: Finalization owns the fault array and releases it once.
        unsafe {
            (*task).numa_faults = core::ptr::null_mut();
            bindings::rust_helper_sched_numa_free_faults(faults);
        }
    } else {
        // SAFETY: The live task retains its fault array.
        unsafe { (*task).total_numa_faults = 0 };
        let entries = FAULT_STATS.wrapping_mul(nr_node_ids() as u32);
        for index in 0..entries {
            // SAFETY: The retained task array has `entries` slots.
            unsafe { task_fault_set(task, index, 0) };
        }
    }
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any pointers.
unsafe extern "C" fn task_numa_free(_task: *mut Task, _final_free: bool) {
    if !admit(Entry::Free) || !progress(Entry::Free) {
        return;
    }
    complete(Entry::Free);
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must be the live current task or a task being finalized by current.
unsafe extern "C" fn task_numa_free(task: *mut Task, final_free: bool) {
    if !admit(Entry::Free) || !progress(Entry::Free) {
        return;
    }
    // SAFETY: The caller supplies a live task or finalizing task.
    unsafe { task_numa_free_inner(task, final_free) };
    complete(Entry::Free);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// The caller must be in current task context and supply a valid fault
/// classification, memory node, page count, and flag set.
unsafe fn task_numa_fault_inner(last_cpupid: c_int, mem_node: c_int, pages: c_int, flags: c_int) {
    // SAFETY: The helper returns the live current task.
    let task = unsafe { bindings::rust_helper_sched_numa_current() };
    // SAFETY: The helper queries the static branch.
    if !unsafe { bindings::rust_helper_sched_numa_static_enabled() } {
        return;
    }
    // SAFETY: The current task is live.
    if unsafe { (*task).mm.is_null() } {
        return;
    }

    // SAFETY: The helper queries the possible memory node.
    let top_tier = unsafe { bindings::rust_helper_sched_numa_node_is_toptier(mem_node) };
    let mode = sysctl_mode() as u32;
    // SAFETY: The helper validates the encoded CPU-prefix value.
    let valid = unsafe { bindings::rust_helper_sched_numa_cpupid_valid(last_cpupid) };
    if !top_tier && (mode & bindings::NUMA_BALANCING_MEMORY_TIERING != 0 || !valid) {
        return;
    }

    // SAFETY: The current task is live.
    if unsafe { (*task).numa_faults.is_null() } {
        let count = FAULT_BUCKETS.wrapping_mul(nr_node_ids() as u32);
        // SAFETY: The allocator returns zeroed storage or null.
        let faults = unsafe { bindings::rust_helper_sched_numa_alloc_faults(count) };
        if faults.is_null() {
            return;
        }
        // SAFETY: The new allocation is exclusively owned by the current task.
        unsafe {
            (*task).numa_faults = faults;
            (*task).total_numa_faults = 0;
            (*task).numa_faults_locality = [0, 0, 0];
        }
    }

    let mut private_fault;
    // SAFETY: This tests the all-ones first-CPU-prefix sentinel.
    if unsafe { bindings::rust_helper_sched_numa_cpupid_first(last_cpupid) } {
        private_fault = 1;
    } else {
        // SAFETY: The helper compares the prefix with the current PID.
        private_fault = c_int::from(unsafe {
            bindings::rust_helper_sched_numa_cpupid_matches(task, last_cpupid)
        });
        if private_fault == 0 && flags & TNF_NO_GROUP == 0 {
            // SAFETY: All task, prefix, and result arguments are live.
            unsafe { task_numa_group_inner(task, last_cpupid, flags, &mut private_fault) };
        }
    }

    // SAFETY: The current task permits reading its group.
    let group = unsafe { bindings::rust_helper_sched_numa_task_group_curr(task) };
    // SAFETY: The helper returns the task's current CPU node.
    let cpu_node = unsafe { bindings::rust_helper_sched_numa_task_node(task) };
    let mut local = flags & TNF_FAULT_LOCAL != 0;
    if private_fault == 0 && !local && !group.is_null() &&
        // SAFETY: The group is live and locked by group semantics.
        unsafe { (*group).active_nodes } > 1 &&
        // SAFETY: The helper evaluates the active-node predicate.
        unsafe { numa_is_active_node(cpu_node, group) } &&
        // SAFETY: The helper evaluates the active-node predicate.
        unsafe { numa_is_active_node(mem_node, group) }
    {
        local = true;
    }

    // SAFETY: The helper reads the current task's retry timestamp.
    let retry = unsafe { (*task).numa_migrate_retry };
    // SAFETY: The helper implements rollover-safe time comparison.
    if unsafe { bindings::rust_helper_sched_numa_time_after(jiffies(), retry) } {
        // SAFETY: The current task and address space are live.
        unsafe {
            task_numa_placement_inner(task);
            numa_migrate_preferred_inner(task);
        }
    }

    let page_count = pages as c_ulong;
    // SAFETY: The caller supplies a live task.
    unsafe {
        if flags & TNF_MIGRATED != 0 {
            (*task).numa_pages_migrated = (*task).numa_pages_migrated.wrapping_add(page_count);
        }
        if flags & TNF_MIGRATE_FAIL != 0 {
            (*task).numa_faults_locality[2] =
                (*task).numa_faults_locality[2].wrapping_add(page_count);
        }
    }
    let mem_index = fault_index(STAT_MEMBUF, mem_node, private_fault as u32);
    let cpu_index = fault_index(STAT_CPUBUF, cpu_node, private_fault as u32);
    // SAFETY: The current task owns the fault array.
    unsafe {
        let mem_value = task_fault(task, mem_index);
        task_fault_set(task, mem_index, mem_value.wrapping_add(page_count));
        let cpu_value = task_fault(task, cpu_index);
        task_fault_set(task, cpu_index, cpu_value.wrapping_add(page_count));
        let locality_index = usize::from(local);
        (*task).numa_faults_locality[locality_index] =
            (*task).numa_faults_locality[locality_index].wrapping_add(page_count);
    }
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any scalar
/// values.
unsafe extern "C" fn task_numa_fault(
    _last_cpupid: c_int,
    _mem_node: c_int,
    _pages: c_int,
    _flags: c_int,
) {
    if !admit(Entry::Fault) || !progress(Entry::Fault) {
        return;
    }
    complete(Entry::Fault);
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// The caller must be in current task context and supply a valid fault
/// classification, memory node, page count, and flag set.
unsafe extern "C" fn task_numa_fault(
    last_cpupid: c_int,
    mem_node: c_int,
    pages: c_int,
    flags: c_int,
) {
    if !admit(Entry::Fault) || !progress(Entry::Fault) {
        return;
    }
    // SAFETY: The caller supplies a live fault classification.
    unsafe { task_numa_fault_inner(last_cpupid, mem_node, pages, flags) };
    complete(Entry::Fault);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task with a live address space.
unsafe fn reset_ptenuma_scan(task: *mut Task) {
    // SAFETY: The caller supplies a live task and address space.
    let mm = unsafe { (*task).mm };
    // SAFETY: The live address space owns the scan sequence.
    let sequence = unsafe { bindings::rust_helper_sched_numa_mm_scan_seq(mm) };
    // SAFETY: The live address space permits the atomic-style publication.
    unsafe {
        bindings::rust_helper_sched_numa_mm_set_scan_seq(mm, sequence.wrapping_add(1));
        bindings::rust_helper_sched_numa_mm_set_scan_offset(mm, 0);
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// The caller must hold the address-space read lock, and `mm` and `vma` must
/// be live with initialized VMA NUMA state.
unsafe fn vma_is_accessed(mm: *mut Mm, vma: *mut Vma) -> bool {
    // SAFETY: The caller supplies a live VMA with initialized NUMA state.
    let state = unsafe { (*vma).numab_state };
    // SAFETY: The caller guarantees the initialized VMA state is non-null.
    let start_sequence = unsafe { (*state).start_scan_seq };
    // SAFETY: The live address space owns the scan sequence.
    let sequence = unsafe { bindings::rust_helper_sched_numa_mm_scan_seq(mm) };
    if sequence.wrapping_sub(start_sequence) < 2 {
        return true;
    }
    // SAFETY: The address space and VMA are live.
    if unsafe { bindings::rust_helper_sched_numa_vma_pid_active(mm, vma) } {
        return true;
    }
    // SAFETY: The address space exposes its live scan offset.
    let scan_offset = unsafe { bindings::rust_helper_sched_numa_mm_scan_offset(mm) };
    // SAFETY: The VMA exposes its live address range.
    let vma_start = unsafe { bindings::rust_helper_sched_numa_vma_start(vma) };
    if scan_offset > vma_start {
        // SAFETY: The helper invokes the established tracepoint ABI.
        unsafe { bindings::rust_helper_sched_numa_trace_vma_skip(mm, vma, SKIP_IGNORE_PID) };
        return true;
    }
    // SAFETY: The helper returns the current thread count.
    let threads = unsafe { bindings::rust_helper_sched_numa_current_threads() };
    // SAFETY: The VMA state is live.
    let previous = unsafe { (*state).prev_scan_seq };
    sequence > previous.wrapping_add(threads)
}

#[cfg(CONFIG_NUMA_BALANCING)]
fn update_scan_budget(
    pages: c_long,
    virtual_pages: c_long,
    scanned_pages: c_long,
    pte_updates: c_ulong,
) -> (c_long, c_long) {
    let pages = if pte_updates != 0 {
        pages.wrapping_sub(scanned_pages)
    } else {
        pages
    };
    let virtual_pages = virtual_pages.wrapping_sub(scanned_pages);

    (pages, virtual_pages)
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `work` must point to the live callback embedded in the current task.
unsafe fn task_numa_work_inner(work: *mut Callback) {
    // SAFETY: The callback is embedded in a live task.
    let task = unsafe { bindings::rust_helper_sched_numa_task_from_work(work) };
    // SAFETY: The helper returns the live current task.
    let current = unsafe { bindings::rust_helper_sched_numa_current() };
    // C snapshots jiffies before running the callback checks.
    let now = jiffies();
    // SAFETY: The caller supplies a live task.
    let runtime = unsafe { (*task).se.sum_exec_runtime };
    // SAFETY: The caller supplies a live task.
    let mm = unsafe { (*task).mm };
    // SAFETY: The helper records a callback/task mismatch.
    unsafe { bindings::rust_helper_sched_numa_warn_once(task != current) };
    // SAFETY: The callback is exclusively dispatched by task work.
    unsafe { (*work).next = work };

    // SAFETY: The caller supplies a live task.
    let flags = unsafe { (*task).flags };
    if flags & PF_EXITING != 0 {
        return;
    }
    // SAFETY: The helper detects the one-node cpuset case.
    if unsafe { bindings::rust_helper_sched_numa_cpuset_single_node() } {
        // SAFETY: The helper invokes the established tracepoint ABI.
        unsafe { bindings::rust_helper_sched_numa_trace_cpuset_skip() };
        return;
    }

    // SAFETY: The live address space owns its scan deadline.
    if unsafe { bindings::rust_helper_sched_numa_mm_next_scan(mm) } == 0 {
        // SAFETY: The live address space permits deadline publication.
        unsafe {
            bindings::rust_helper_sched_numa_mm_set_next_scan(
                mm,
                now.wrapping_add(msecs_to_jiffies(scan_delay())),
            )
        };
    }

    // SAFETY: The live address space owns the scan deadline.
    let migrate = unsafe { bindings::rust_helper_sched_numa_mm_next_scan(mm) };
    // SAFETY: The helper implements rollover-safe time comparison.
    if unsafe { bindings::rust_helper_sched_numa_time_before(now, migrate) } {
        return;
    }

    // SAFETY: The helper queries and updates the task scan period.
    if unsafe { (*task).numa_scan_period } == 0 {
        // SAFETY: The caller supplies a live task and address space.
        let maximum = unsafe { task_scan_max(task) };
        // SAFETY: The caller supplies a live task and address space.
        let initial = unsafe { task_scan_start(task) };
        // SAFETY: The caller supplies a live task.
        unsafe {
            (*task).numa_scan_period_max = maximum;
            (*task).numa_scan_period = initial;
        }
    }

    // SAFETY: The caller supplies a live task.
    let period = unsafe { (*task).numa_scan_period };
    let next_scan = now.wrapping_add(msecs_to_jiffies(period));
    let mut expected = migrate;
    // SAFETY: The address space owns the deadline field.
    if !unsafe {
        bindings::rust_helper_sched_numa_try_cmpxchg_next_scan(mm, &mut expected, next_scan)
    } {
        return;
    }

    // SAFETY: The helper returns the configured tick interval.
    let tick_nsec = unsafe { bindings::rust_helper_sched_numa_tick_nsec() };
    // SAFETY: The caller supplies a live task.
    unsafe {
        (*task).node_stamp = (*task).node_stamp.wrapping_add(tick_nsec.wrapping_mul(2));
    }

    // SAFETY: The page-shift helper returns the configured shift.
    let page_shift = unsafe { bindings::rust_helper_sched_numa_page_shift() };
    let mut pages = (scan_size() as c_long) << (20 - page_shift);
    let mut virtual_pages = pages.wrapping_mul(8);
    if pages == 0 {
        return;
    }
    // SAFETY: The live address space accepts a read-trylock.
    if !unsafe { bindings::rust_helper_sched_numa_mmap_read_trylock(mm) } {
        return;
    }

    let mut start: c_ulong;
    let mut forced = false;
    let mut skipped = false;
    let mut vma: *mut Vma;
    let mut iterator = core::mem::MaybeUninit::<bindings::vma_iterator>::uninit();

    'retry: loop {
        // SAFETY: The live address space owns its scan offset.
        start = unsafe { bindings::rust_helper_sched_numa_mm_scan_offset(mm) };
        // SAFETY: The uninitialized iterator receives complete state.
        unsafe { bindings::rust_helper_sched_numa_vma_iter_init(iterator.as_mut_ptr(), mm, start) };
        // SAFETY: The iterator was initialized immediately above.
        vma = unsafe { bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr()) };
        if vma.is_null() {
            // SAFETY: The current task and address space are live.
            unsafe { reset_ptenuma_scan(task) };
            start = 0;
            // SAFETY: The iterator remains valid for reset.
            unsafe { bindings::rust_helper_sched_numa_vma_iter_set(iterator.as_mut_ptr(), start) };
            // SAFETY: The initialized iterator yields the next VMA.
            vma = unsafe { bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr()) };
        }

        let mut force_break = false;
        let mut budget_done = false;
        while !vma.is_null() {
            // SAFETY: The VMA is live under the address-space read lock.
            let unsuitable = !unsafe {
                bindings::rust_helper_sched_numa_vma_migratable(vma)
            } ||
                // SAFETY: The VMA is live under the read lock.
                !unsafe {
                    bindings::rust_helper_sched_numa_vma_policy_mof(vma)
                } ||
                // SAFETY: The VMA is live under the read lock.
                unsafe {
                    bindings::rust_helper_sched_numa_vma_is_hugetlb(vma)
                } ||
                // SAFETY: The VMA is live under the read lock.
                unsafe {
                    bindings::rust_helper_sched_numa_vma_mixedmap(vma)
                };
            if unsuitable {
                // SAFETY: The helper invokes the tracepoint ABI.
                unsafe {
                    bindings::rust_helper_sched_numa_trace_vma_skip(mm, vma, SKIP_UNSUITABLE)
                };
                // SAFETY: The initialized iterator yields the next VMA.
                vma = unsafe {
                    bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                };
                continue;
            }
            // SAFETY: The VMA is live under the read lock.
            if unsafe { bindings::rust_helper_sched_numa_vma_shared_readonly(vma) } {
                // SAFETY: The helper invokes the tracepoint ABI.
                unsafe { bindings::rust_helper_sched_numa_trace_vma_skip(mm, vma, SKIP_SHARED_RO) };
                // SAFETY: The initialized iterator yields the next VMA.
                vma = unsafe {
                    bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                };
                continue;
            }
            // SAFETY: The VMA is live under the read lock.
            if !unsafe { bindings::rust_helper_sched_numa_vma_accessible(vma) } {
                // SAFETY: The helper invokes the tracepoint ABI.
                unsafe {
                    bindings::rust_helper_sched_numa_trace_vma_skip(mm, vma, SKIP_INACCESSIBLE)
                };
                // SAFETY: The initialized iterator yields the next VMA.
                vma = unsafe {
                    bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                };
                continue;
            }

            // SAFETY: The VMA is live under the read lock.
            if unsafe { (*vma).numab_state.is_null() } {
                // SAFETY: The helper returns zeroed, unshared storage or null.
                let state = unsafe { bindings::rust_helper_sched_numa_alloc_vma_state() };
                if state.is_null() {
                    // SAFETY: The initialized iterator yields the next VMA.
                    vma = unsafe {
                        bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                    };
                    continue;
                }
                // SAFETY: The VMA state pointer starts null.
                if !unsafe { bindings::rust_helper_sched_numa_cmpxchg_vma_state(vma, state) } {
                    // SAFETY: The failed exchange leaves exclusive ownership.
                    unsafe { bindings::rust_helper_sched_numa_free_vma_state(state) };
                    // SAFETY: The initialized iterator yields the next VMA.
                    vma = unsafe {
                        bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                    };
                    continue;
                }
                // SAFETY: The successful exchange published the new state.
                let sequence = unsafe { bindings::rust_helper_sched_numa_mm_scan_seq(mm) };
                let next_scan = now.wrapping_add(msecs_to_jiffies(scan_delay()));
                let reset_period = scan_delay().wrapping_mul(4);
                // SAFETY: The newly published state is exclusively writable.
                unsafe {
                    (*state).start_scan_seq = sequence;
                    (*state).next_scan = next_scan;
                    (*state).pids_active_reset =
                        next_scan.wrapping_add(msecs_to_jiffies(reset_period));
                    (*state).prev_scan_seq = sequence.wrapping_sub(1);
                }
            }

            // SAFETY: The VMA state is live and initialized.
            let state = unsafe { (*vma).numab_state };
            // SAFETY: The VMA state is live and initialized.
            let next_scan = unsafe { (*state).next_scan };
            // SAFETY: The address space scan sequence is live.
            let sequence = unsafe { bindings::rust_helper_sched_numa_mm_scan_seq(mm) };
            if sequence != 0
                && (
                    // SAFETY: The helper implements rollover-safe time comparison.
                    unsafe { bindings::rust_helper_sched_numa_time_before(jiffies(), next_scan) }
                )
            {
                // SAFETY: The helper invokes the tracepoint ABI.
                unsafe {
                    bindings::rust_helper_sched_numa_trace_vma_skip(mm, vma, SKIP_SCAN_DELAY)
                };
                // SAFETY: The initialized iterator yields the next VMA.
                vma = unsafe {
                    bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                };
                continue;
            }

            // SAFETY: The VMA state is live and initialized.
            let reset_at = unsafe { (*state).pids_active_reset };
            if sequence != 0
                && (
                    // SAFETY: The helper implements rollover-safe time comparison.
                    unsafe { bindings::rust_helper_sched_numa_time_after(jiffies(), reset_at) }
                )
            {
                let reset_period = scan_delay().wrapping_mul(4);
                // SAFETY: The VMA state remains live under the read lock.
                let previous = unsafe { core::ptr::read_volatile(&(*state).pids_active[1]) };
                // SAFETY: The VMA state remains live under the read lock.
                unsafe {
                    (*state).pids_active_reset =
                        reset_at.wrapping_add(msecs_to_jiffies(reset_period));
                    (*state).pids_active[0] = previous;
                    (*state).pids_active[1] = 0;
                }
            }

            // SAFETY: The VMA state is live and initialized.
            if unsafe { (*state).prev_scan_seq } == sequence {
                // SAFETY: The VMA exposes its live end address.
                unsafe {
                    bindings::rust_helper_sched_numa_mm_set_scan_offset(
                        mm,
                        bindings::rust_helper_sched_numa_vma_end(vma),
                    );
                }
                // SAFETY: The helper invokes the tracepoint ABI.
                unsafe {
                    bindings::rust_helper_sched_numa_trace_vma_skip(mm, vma, SKIP_SEQ_COMPLETED)
                };
                // SAFETY: The initialized iterator yields the next VMA.
                vma = unsafe {
                    bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                };
                continue;
            }

            let accessed = if !forced {
                // SAFETY: The VMA state is initialized and live.
                unsafe { vma_is_accessed(mm, vma) }
            } else {
                true
            };
            if !accessed {
                skipped = true;
                // SAFETY: The helper invokes the tracepoint ABI.
                unsafe {
                    bindings::rust_helper_sched_numa_trace_vma_skip(mm, vma, SKIP_PID_INACTIVE)
                };
                // SAFETY: The initialized iterator yields the next VMA.
                vma = unsafe {
                    bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr())
                };
                continue;
            }

            // SAFETY: The VMA exposes its live address range.
            let vma_start = unsafe { bindings::rust_helper_sched_numa_vma_start(vma) };
            // SAFETY: The VMA exposes its live address range.
            let vma_end = unsafe { bindings::rust_helper_sched_numa_vma_end(vma) };
            loop {
                start = start.max(vma_start);
                // SAFETY: The VMA, start, and positive page budget are live.
                let end = unsafe {
                    bindings::rust_helper_sched_numa_scan_end(start, pages as c_ulong, vma_end)
                };
                // SAFETY: The VMA is live under the read lock.
                let updated =
                    unsafe { bindings::rust_helper_sched_numa_change_prot_numa(vma, start, end) };
                let scanned_pages = (end.wrapping_sub(start) >> page_shift) as c_long;
                (pages, virtual_pages) =
                    update_scan_budget(pages, virtual_pages, scanned_pages, updated);
                start = end;
                if pages <= 0 || virtual_pages <= 0 {
                    budget_done = true;
                    break;
                }
                // SAFETY: The helper performs the scheduler yield point.
                unsafe { bindings::rust_helper_sched_numa_cond_resched() };
                if end == vma_end {
                    break;
                }
            }
            if budget_done {
                break;
            }

            // SAFETY: The address space owns its live scan sequence.
            let completed_sequence = unsafe { bindings::rust_helper_sched_numa_mm_scan_seq(mm) };
            // SAFETY: The VMA state is live under the read lock.
            unsafe { (*state).prev_scan_seq = completed_sequence };
            if forced {
                force_break = true;
                break;
            }
            // SAFETY: The initialized iterator yields the next VMA.
            vma = unsafe { bindings::rust_helper_sched_numa_vma_iter_next(iterator.as_mut_ptr()) };
        }

        if force_break {
            break;
        }
        if !vma.is_null() || budget_done {
            break;
        }
        if !forced && skipped {
            forced = true;
            continue 'retry;
        }
        break;
    }

    if !vma.is_null() {
        // SAFETY: The address space owns its scan offset.
        unsafe { bindings::rust_helper_sched_numa_mm_set_scan_offset(mm, start) };
    } else {
        // SAFETY: The current task and address space are live.
        unsafe { reset_ptenuma_scan(task) };
    }
    // SAFETY: This releases the address-space read lock acquired above.
    unsafe { bindings::rust_helper_sched_numa_mmap_read_unlock(mm) };

    // SAFETY: The caller supplies a live task.
    let final_runtime = unsafe { (*task).se.sum_exec_runtime };
    if final_runtime != runtime {
        let difference = final_runtime.wrapping_sub(runtime);
        // SAFETY: The caller supplies a live task.
        unsafe {
            (*task).node_stamp = (*task).node_stamp.wrapping_add(difference.wrapping_mul(32));
        }
    }
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its argument and may be called with any pointer.
unsafe extern "C" fn task_numa_work(_work: *mut Callback) {
    if !admit(Entry::Work) || !progress(Entry::Work) {
        return;
    }
    complete(Entry::Work);
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `work` must point to the live callback embedded in the current task.
unsafe extern "C" fn task_numa_work(work: *mut Callback) {
    if !admit(Entry::Work) || !progress(Entry::Work) {
        return;
    }
    // SAFETY: The caller supplies a live embedded task-work callback.
    unsafe { task_numa_work_inner(work) };
    complete(Entry::Work);
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any pointers.
unsafe extern "C" fn init_numa_balancing(_flags: u64, _task: *mut Task) {
    if !admit(Entry::Init) || !progress(Entry::Init) {
        return;
    }
    complete(Entry::Init);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to newly allocated task storage owned exclusively by the
/// caller.
unsafe fn init_numa_balancing_inner(clone_flags: u64, task: *mut Task) {
    // SAFETY: The caller supplies a live task whose address space is stable.
    let mm = unsafe { (*task).mm };
    let mut mm_users = 0;
    if !mm.is_null() {
        // SAFETY: The live address space supplies its user count.
        mm_users = unsafe { bindings::rust_helper_sched_numa_mm_users(mm) };
        if mm_users == 1 {
            // SAFETY: The new address space owns its scan state.
            unsafe {
                bindings::rust_helper_sched_numa_mm_set_next_scan(
                    mm,
                    jiffies().wrapping_add(msecs_to_jiffies(scan_delay())),
                );
                bindings::rust_helper_sched_numa_mm_set_scan_seq(mm, 0);
            }
        }
    }
    let sequence = if mm.is_null() {
        0
    } else {
        // SAFETY: The live address space owns its scan sequence.
        unsafe { bindings::rust_helper_sched_numa_mm_scan_seq(mm) }
    };
    // SAFETY: The caller supplies exclusive writable task storage.
    unsafe {
        (*task).node_stamp = 0;
        (*task).numa_scan_seq = sequence;
        (*task).numa_scan_period = scan_delay();
        (*task).numa_migrate_retry = 0;
        (*task).numa_work.next = &mut (*task).numa_work;
        (*task).numa_faults = core::ptr::null_mut();
        (*task).numa_pages_migrated = 0;
        (*task).total_numa_faults = 0;
        bindings::rust_helper_sched_numa_task_group_clear(task);
        (*task).last_task_numa_placement = 0;
        (*task).last_sum_exec_runtime = 0;
        bindings::rust_helper_sched_numa_init_task_work(
            &mut (*task).numa_work,
            Some(task_numa_work),
        );
    }

    if clone_flags & CLONE_VM == 0 {
        // SAFETY: The new address space resets its preferred node.
        unsafe { (*task).numa_preferred_nid = NUMA_NO_NODE };
        return;
    }
    if !mm.is_null() {
        // SAFETY: The helper returns the current task pointer.
        let current = unsafe { bindings::rust_helper_sched_numa_current() };
        // SAFETY: The current task is live and has an address space.
        let maximum = unsafe { task_scan_max(current) };
        // SAFETY: The current task is live.
        let current_period = unsafe { (*current).numa_scan_period };
        let period_width = current_period.wrapping_mul(mm_users as u32);
        // The second C multiply uses long on 64-bit targets and
        // unsigned long on 32-bit targets before min_t() casts to uint.
        let scaled_period = (period_width as c_ulong).wrapping_mul(NSEC_PER_MSEC as c_ulong) as u32;
        let delay = maximum.min(scaled_period);
        // SAFETY: The helper returns the configured tick interval.
        let tick_nsec = unsafe { bindings::rust_helper_sched_numa_tick_nsec() };
        let staged = u64::from(delay).wrapping_add(tick_nsec.wrapping_mul(2)) as u32;
        // SAFETY: The task is exclusively initialized by its creator.
        unsafe { (*task).node_stamp = u64::from(staged) };
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to newly allocated task storage owned exclusively by the
/// caller.
unsafe extern "C" fn init_numa_balancing(clone_flags: u64, task: *mut Task) {
    if !admit(Entry::Init) || !progress(Entry::Init) {
        return;
    }
    // SAFETY: The caller supplies newly initialized, exclusively owned task state.
    unsafe { init_numa_balancing_inner(clone_flags, task) };
    complete(Entry::Init);
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any pointers.
unsafe extern "C" fn task_tick_numa(_rq: *mut Rq, _task: *mut Task) {
    if !admit(Entry::Tick) || !progress(Entry::Tick) {
        return;
    }
    complete(Entry::Tick);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task running on the caller's
/// runqueue.
unsafe fn task_tick_numa_inner(task: *mut Task) {
    // SAFETY: The caller supplies a live current task.
    let work = unsafe { addr_of_mut!((*task).numa_work) };
    // SAFETY: The live task owns its address space pointer.
    let mm = unsafe { (*task).mm };
    if mm.is_null() {
        return;
    }
    // SAFETY: The live task exposes its flags.
    let flags = unsafe { (*task).flags };
    if flags & (PF_EXITING | PF_KTHREAD) != 0 {
        return;
    }
    // SAFETY: The callback is embedded in the same task.
    if unsafe { (*work).next } != work {
        return;
    }

    // SAFETY: The caller supplies a live task.
    let now = unsafe { (*task).se.sum_exec_runtime };
    // SAFETY: The caller supplies a live task.
    let period = u64::from(unsafe { (*task).numa_scan_period }) * NSEC_PER_MSEC;
    // SAFETY: The caller supplies a live task.
    let stamp = unsafe { (*task).node_stamp };
    if now > stamp.wrapping_add(period) {
        // SAFETY: The caller supplies a live task.
        if unsafe { (*task).node_stamp } == 0 {
            // SAFETY: The caller supplies a live task.
            let initial = unsafe { task_scan_start(task) };
            // SAFETY: The caller supplies a live task.
            unsafe { (*task).numa_scan_period = initial };
        }
        // SAFETY: The caller supplies a live task.
        unsafe { (*task).node_stamp = (*task).node_stamp.wrapping_add(period) };
        // SAFETY: The live address space exposes its scan deadline.
        let next_scan = unsafe { bindings::rust_helper_sched_numa_mm_next_scan(mm) };
        // SAFETY: The helper implements rollover-safe comparison.
        if !unsafe { bindings::rust_helper_sched_numa_time_before(jiffies(), next_scan) } {
            // SAFETY: The callback and task are live in tick context.
            unsafe { bindings::rust_helper_sched_numa_task_work_add(task, work) };
        }
    }
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to the live current task running on `rq`.
unsafe extern "C" fn task_tick_numa(_rq: *mut Rq, task: *mut Task) {
    if !admit(Entry::Tick) || !progress(Entry::Tick) {
        return;
    }
    // SAFETY: The caller supplies a live current task and runqueue.
    unsafe { task_tick_numa_inner(task) };
    complete(Entry::Tick);
}

#[cfg(not(CONFIG_NUMA_BALANCING))]
#[export]
/// # Safety
///
/// The fallback ignores its arguments and may be called with any values.
unsafe extern "C" fn update_scan_period(_task: *mut Task, _new_cpu: c_int) {
    if !admit(Entry::UpdateScan) || !progress(Entry::UpdateScan) {
        return;
    }
    complete(Entry::UpdateScan);
}

#[cfg(CONFIG_NUMA_BALANCING)]
/// # Safety
///
/// `task` must point to the live current task and `new_cpu` must identify a
/// possible destination CPU.
unsafe fn update_scan_period_inner(task: *mut Task, new_cpu: c_int) {
    // SAFETY: The helper queries the static branch.
    if !unsafe { bindings::rust_helper_sched_numa_static_enabled() } {
        return;
    }
    // SAFETY: The caller supplies a live task.
    let mm = unsafe { (*task).mm };
    // SAFETY: The caller supplies a live task.
    let faults = unsafe { (*task).numa_faults };
    // SAFETY: The caller supplies a live task.
    let flags = unsafe { (*task).flags };
    if mm.is_null() || faults.is_null() || flags & PF_EXITING != 0 {
        return;
    }

    // SAFETY: The task's source CPU is a live possible CPU.
    let source_cpu = unsafe { bindings::rust_helper_sched_numa_task_cpu(task) };
    // SAFETY: The source CPU maps to a live possible node.
    let source_nid = unsafe { bindings::rust_helper_sched_numa_cpu_to_node(source_cpu) };
    // SAFETY: The target CPU maps to a live possible node.
    let destination_nid = unsafe { bindings::rust_helper_sched_numa_cpu_to_node(new_cpu) };
    if source_nid == destination_nid {
        return;
    }

    // SAFETY: The caller supplies a live task.
    let sequence = unsafe { (*task).numa_scan_seq };
    // SAFETY: The caller supplies a live task.
    let preferred = unsafe { (*task).numa_preferred_nid };
    if sequence != 0
        && (destination_nid == preferred || (preferred != NUMA_NO_NODE && source_nid != preferred))
    {
        return;
    }
    // SAFETY: The caller supplies a live task and address space.
    let initial = unsafe { task_scan_start(task) };
    // SAFETY: The caller supplies a live task.
    unsafe { (*task).numa_scan_period = initial };
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to the live current task and `new_cpu` must identify a
/// possible destination CPU.
unsafe extern "C" fn update_scan_period(task: *mut Task, new_cpu: c_int) {
    if !admit(Entry::UpdateScan) || !progress(Entry::UpdateScan) {
        return;
    }
    // SAFETY: The caller supplies a live task and destination CPU.
    unsafe { update_scan_period_inner(task, new_cpu) };
    complete(Entry::UpdateScan);
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to the live current task and `nid` and `distance` must
/// describe valid NUMA topology values.
unsafe extern "C" fn rust_sched_numa_task_weight(
    task: *mut Task,
    nid: c_int,
    distance: c_int,
) -> c_ulong {
    // SAFETY: The adjacent load balancer supplies a live task.
    unsafe { task_weight(task, nid, distance) }
}

#[cfg(CONFIG_NUMA_BALANCING)]
#[export]
/// # Safety
///
/// `task` must point to the live current task and `nid` and `distance` must
/// describe valid NUMA topology values.
unsafe extern "C" fn rust_sched_numa_group_weight(
    task: *mut Task,
    nid: c_int,
    distance: c_int,
) -> c_ulong {
    // SAFETY: The adjacent load balancer supplies a live RCU-safe task.
    unsafe { group_weight(task, nid, distance) }
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Resets focused counters and injected failure state.
#[export]
extern "C" fn rust_sched_numa_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Selects unrestricted capture or isolated capture for the current test.
#[export]
extern "C" fn rust_sched_numa_test_scope(isolated: bool) {
    if isolated {
        CAPTURE_CALL.store(false, Ordering::Release);
        CAPTURE_TASK.store(failure_task_address(), Ordering::Relaxed);
        CAPTURE_ISOLATED.store(true, Ordering::Release);
    } else {
        CAPTURE_CALL.store(false, Ordering::Release);
        CAPTURE_ISOLATED.store(false, Ordering::Release);
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Opens or closes one explicit production-call observation window.
#[export]
extern "C" fn rust_sched_numa_test_capture(active: bool) {
    CAPTURE_CALL.store(active, Ordering::Release);
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Arms one entry or progress failure.
#[export]
extern "C" fn rust_sched_numa_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(failure_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_sched_numa_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_sched_numa_test_count(entry: u32, stage: u32) -> u32 {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Returns whether no injected failure or consumed count remains.
#[export]
extern "C" fn rust_sched_numa_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    CAPTURE_CALL.store(true, Ordering::Release);
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
    CAPTURE_CALL.store(false, Ordering::Release);
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms a failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. The focused
/// path returns before any argument is dereferenced when that failure is
/// consumed.
#[export]
unsafe extern "C" fn rust_sched_numa_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_CALL.store(true, Ordering::Release);
    // SAFETY: The caller arms an early failure before this call. Every path
    // below returns before reading or mutating its null arguments.
    unsafe {
        match entry {
            Entry::Enqueue => account_numa_enqueue(core::ptr::null_mut(), core::ptr::null_mut()),
            Entry::Dequeue => account_numa_dequeue(core::ptr::null_mut(), core::ptr::null_mut()),
            Entry::GroupId => {
                let _ = task_numa_group_id(core::ptr::null_mut());
            }
            Entry::ShouldMigrate => {
                let _ =
                    should_numa_migrate_memory(core::ptr::null_mut(), core::ptr::null_mut(), 0, 0);
            }
            Entry::Migrate => {
                let _ = task_numa_migrate(core::ptr::null_mut());
            }
            Entry::MigratePreferred => numa_migrate_preferred(core::ptr::null_mut()),
            Entry::Placement => task_numa_placement(core::ptr::null_mut()),
            Entry::Free => task_numa_free(core::ptr::null_mut(), false),
            Entry::Fault => task_numa_fault(0, 0, 0, 0),
            Entry::Work => task_numa_work(core::ptr::null_mut()),
            Entry::Init => init_numa_balancing(0, core::ptr::null_mut()),
            Entry::Tick => task_tick_numa(core::ptr::null_mut(), core::ptr::null_mut()),
            Entry::UpdateScan => update_scan_period(core::ptr::null_mut(), 0),
        }
    }
    CAPTURE_CALL.store(false, Ordering::Release);
}

#[cfg(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST)]
/// Exercises every direct-entry stage path with synthetic state.
#[export]
extern "C" fn rust_sched_numa_test_observe_all() {
    for value in 1..=bindings::RUST_SCHED_NUMA_TEST_ENTRY_COUNT {
        if let Some(entry) = Entry::from_u32(value) {
            observe_synthetic(entry);
        }
    }
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Computes the NUMA scan-window count for explicit memory-map values.
#[export]
extern "C" fn rust_sched_numa_test_scan_windows(
    scan_size: u32,
    rss: c_ulong,
    page_shift: u32,
) -> u32 {
    scan_windows_plan_with_rss(scan_size, rss, page_shift)
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Computes a group-scaled scan period from explicit fault counts.
#[export]
extern "C" fn rust_sched_numa_test_scaled_scan_period(
    base: u32,
    refs: c_ulong,
    shared: c_ulong,
    private: c_ulong,
) -> u32 {
    scaled_scan_period(base, refs, shared, private)
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Computes one scan-period adaptation from explicit task state.
#[export]
extern "C" fn rust_sched_numa_test_scan_period(
    input: bindings::rust_sched_numa_test_scan_input,
) -> bindings::rust_sched_numa_test_scan_plan {
    let plan = scan_period_plan_values(ScanPeriodInput {
        period: input.period,
        local: input.local,
        remote: input.remote,
        shared: input.shared,
        private: input.private,
        failed: input.failed,
        minimum: input.minimum,
        maximum: input.maximum,
        period_maximum: input.period_maximum,
    });

    bindings::rust_sched_numa_test_scan_plan {
        period: plan.period,
        update_deadline: plan.update_deadline,
    }
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Computes runqueue-accounting deltas for a task enqueue or dequeue.
#[export]
extern "C" fn rust_sched_numa_test_account_plan(
    preferred: c_int,
    node: c_int,
    enqueue: bool,
) -> bindings::rust_sched_numa_test_account_plan {
    let (numa, preferred_running) = account_plan(preferred, node, enqueue);

    bindings::rust_sched_numa_test_account_plan {
        numa,
        preferred: preferred_running,
    }
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Classifies explicit NUMA placement statistics.
#[export]
extern "C" fn rust_sched_numa_test_classify(
    compute_capacity: c_ulong,
    util: c_ulong,
    runnable: c_ulong,
    nr_running: u32,
    weight: u32,
    imbalance_pct: c_int,
) -> u32 {
    classify_values(
        compute_capacity,
        util,
        runnable,
        nr_running,
        weight,
        imbalance_pct as u32 as c_ulong,
    ) as u32
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Tests whether a proposed task move makes capacity-adjusted load worse.
#[export]
extern "C" fn rust_sched_numa_test_load_too_imbalanced(
    src_load: c_long,
    dst_load: c_long,
    src_capacity: c_long,
    dst_capacity: c_long,
    original_src_load: c_long,
    original_dst_load: c_long,
) -> bool {
    load_too_imbalanced_values(
        src_load,
        dst_load,
        src_capacity,
        dst_capacity,
        original_src_load,
        original_dst_load,
    )
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Computes normalized CPU-buffer faults from explicit runtime and counts.
#[export]
extern "C" fn rust_sched_numa_test_scaled_cpu_faults(
    runtime: u64,
    period: u64,
    buffered_cpu: c_ulong,
    total_faults: c_ulong,
) -> c_ulong {
    scaled_cpu_faults(runtime, period, buffered_cpu, total_faults)
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Applies one PTE scan attempt to the page and virtual-space budgets.
#[export]
extern "C" fn rust_sched_numa_test_update_scan_budget(
    pages: c_long,
    virtual_pages: c_long,
    scanned_pages: c_long,
    pte_updates: c_ulong,
) -> bindings::rust_sched_numa_test_budget {
    let (pages, virtual_pages) =
        update_scan_budget(pages, virtual_pages, scanned_pages, pte_updates);

    bindings::rust_sched_numa_test_budget {
        pages,
        virtual_pages,
    }
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Applies the established idle-CPU correction rule.
#[export]
extern "C" fn rust_sched_numa_test_correct_idle_cpu(
    cpu: c_int,
    best_cpu: c_int,
    cpu_idle: bool,
    best_cpu_idle: bool,
) -> c_int {
    correct_idle_cpu(cpu, best_cpu, cpu_idle, best_cpu_idle)
}

#[cfg(all(CONFIG_SCHED_NUMA_BALANCE_KUNIT_TEST, CONFIG_NUMA_BALANCING))]
/// Evaluates the two NUMA placement-search stop conditions.
#[export]
extern "C" fn rust_sched_numa_test_compare_stop(
    may_move: bool,
    selected_is_null: bool,
    best_cpu: c_int,
    best_cpu_idle: bool,
    best_task_present: bool,
    best_task_preferred: c_int,
    src_nid: c_int,
) -> bool {
    compare_stop_plan(
        may_move,
        selected_is_null,
        best_cpu,
        best_cpu_idle,
        best_task_present,
        best_task_preferred,
        src_nid,
    )
}
