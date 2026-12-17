// SPDX-License-Identifier: GPL-2.0

//! Native ownership of OOM victim selection, exclusion, and reaping.
//!
//! Rust owns killer enable and disable state, candidate scoring and
//! selection, global and memory-cgroup scan policy, allocation-constraint
//! classification, victim marking, victim killing, process-mrelease
//! ordering, and the OOM reaper thread and timer state.
//! C retains task, process, MM, VMA, and control layouts, locks, references,
//! RCU traversal, callbacks, node and cpuset queries, memory-cgroup
//! operations, diagnostics, and page-table reaping primitives.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_ulong};
use crate::str::CStrExt as _;
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type MaState = bindings::ma_state;
type Memcg = bindings::mem_cgroup;
type Mm = bindings::mm_struct;
type Nodemask = bindings::nodemask_t;
type Notifier = bindings::notifier_block;
type Oc = bindings::oom_control;
type PtRegs = bindings::pt_regs;
type Task = bindings::task_struct;
type Timer = bindings::timer_list;
type Vma = bindings::vm_area_struct;
type Zonelist = bindings::zonelist;

const MMF_OOM_SKIP: u32 = bindings::RUST_OOM_MMF_OOM_SKIP;
const MMF_OOM_REAP_QUEUED: u32 = bindings::RUST_OOM_MMF_OOM_REAP_QUEUED;
const MMF_UNSTABLE: u32 = bindings::RUST_OOM_MMF_UNSTABLE;
const VM_HUGETLB: c_ulong = bindings::RUST_OOM_VM_HUGETLB as c_ulong;
const VM_PFNMAP: c_ulong = bindings::RUST_OOM_VM_PFNMAP as c_ulong;
const VM_SHARED: c_ulong = bindings::RUST_OOM_VM_SHARED as c_ulong;
const CONSTRAINT_NONE: u32 = bindings::RUST_OOM_CONSTRAINT_NONE;
const CONSTRAINT_CPUSET: u32 = bindings::RUST_OOM_CONSTRAINT_CPUSET;
const CONSTRAINT_MEMORY_POLICY: u32 = bindings::RUST_OOM_CONSTRAINT_MEMORY_POLICY;
const CONSTRAINT_MEMCG: u32 = bindings::RUST_OOM_CONSTRAINT_MEMCG;

const ENTRY_FIND_TASK_MM: u32 = 1;
const ENTRY_BADNESS: u32 = 2;
const ENTRY_EXIT_VICTIM: u32 = 3;
const ENTRY_KILLER_ENABLE: u32 = 4;
const ENTRY_KILLER_DISABLE: u32 = 5;
const ENTRY_REGISTER_NOTIFIER: u32 = 6;
const ENTRY_UNREGISTER_NOTIFIER: u32 = 7;
const ENTRY_OUT_OF_MEMORY: u32 = 8;
const ENTRY_PAGEFAULT: u32 = 9;
const ENTRY_PROCESS_MRELEASE_X64: u32 = 10;
const ENTRY_PROCESS_MRELEASE_IA32: u32 = 11;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

const MAX_REAP_RETRIES: u32 = 10;
const ABORT_CHOSEN: *mut Task = usize::MAX as *mut Task;

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
const TEST_ENTRY_COUNT: usize = 11;
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
const TEST_STAGE_COUNT: usize = 4;
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
const TEST_ABORT_RESULT: i64 = -(bindings::EIO as i64);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    FindTaskMm = ENTRY_FIND_TASK_MM,
    Badness = ENTRY_BADNESS,
    ExitVictim = ENTRY_EXIT_VICTIM,
    KillerEnable = ENTRY_KILLER_ENABLE,
    KillerDisable = ENTRY_KILLER_DISABLE,
    RegisterNotifier = ENTRY_REGISTER_NOTIFIER,
    UnregisterNotifier = ENTRY_UNREGISTER_NOTIFIER,
    OutOfMemory = ENTRY_OUT_OF_MEMORY,
    Pagefault = ENTRY_PAGEFAULT,
    ProcessMreleaseX64 = ENTRY_PROCESS_MRELEASE_X64,
    ProcessMreleaseIa32 = ENTRY_PROCESS_MRELEASE_IA32,
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; TEST_ENTRY_COUNT * TEST_STAGE_COUNT] =
    [const { AtomicU32::new(0) }; TEST_ENTRY_COUNT * TEST_STAGE_COUNT];
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
static ABORT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
static BYPASS: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
static WORKER_ONLY: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_OOM_KILL_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, arm_bypass: bool) -> bool {
    #[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
    {
        if FAIL_STAGE.load(Ordering::Relaxed) != stage
            || FAIL_ENTRY
                .compare_exchange(entry as u32, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            false
        } else {
            FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
            FAILURES.fetch_add(1, Ordering::Relaxed);
            ABORT.store(1, Ordering::Relaxed);
            if arm_bypass {
                BYPASS.store(1, Ordering::Relaxed);
            }
            true
        }
    }

    #[cfg(not(CONFIG_OOM_KILL_STATE_KUNIT_TEST))]
    {
        let _ = (entry, stage, arm_bypass);
        false
    }
}

#[inline]
fn enter(entry: Entry) -> bool {
    record(entry, STAGE_ENTRY);
    fail_point(entry, STAGE_ENTRY, false)
}

#[inline]
fn check_progress(entry: Entry) -> bool {
    record(entry, STAGE_PROGRESS);
    fail_point(entry, STAGE_PROGRESS, true)
}

#[inline]
fn rollback(entry: Entry) {
    record(entry, STAGE_ROLLBACK);
}

#[inline]
fn complete(entry: Entry) {
    record(entry, STAGE_COMPLETE);
}

#[inline]
fn take_bypass() -> bool {
    #[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
    {
        if BYPASS.load(Ordering::Relaxed) == 0 {
            return false;
        }
        if WORKER_ONLY.load(Ordering::Relaxed) != 0 {
            // SAFETY: This only reads a live current task name in test builds.
            if !unsafe { bindings::rust_oom_kill_state_test_current_thread() } {
                return false;
            }
        }

        loop {
            let count = BYPASS.load(Ordering::Relaxed);
            if count == 0 {
                return false;
            }
            if BYPASS
                .compare_exchange(count, count - 1, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return true;
            }
        }
    }

    #[cfg(not(CONFIG_OOM_KILL_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
fn clear_abort() -> bool {
    ABORT.swap(0, Ordering::Relaxed) != 0
}

#[inline]
fn is_unkillable(is_global_init: bool, is_kthread: bool) -> bool {
    is_global_init || is_kthread
}

#[inline]
fn discard_score(adj: c_int, adj_min: c_int, oom_skip: bool, vfork: bool) -> bool {
    adj == adj_min || oom_skip || vfork
}

#[inline]
fn badness_points(pages: c_ulong, totalpages: c_ulong, adj: c_int) -> c_long {
    let usage = pages as c_long;
    let normalization = (totalpages / 1000) as c_long;
    let adjustment = (adj as c_long).wrapping_mul(normalization);

    usage.wrapping_add(adjustment)
}

#[inline]
fn badness_pages(
    rss: c_ulong,
    swapents: c_ulong,
    pgtables: c_ulong,
    page_size: c_ulong,
) -> c_ulong {
    rss.wrapping_add(swapents)
        .wrapping_add(pgtables / page_size)
}

#[inline]
fn signal_will_free_mem(
    has_core_state: bool,
    group_exit: bool,
    group_empty: bool,
    pf_exiting: bool,
) -> bool {
    !has_core_state && (group_exit || (group_empty && pf_exiting))
}

#[inline]
fn sysrq_oom(order: c_int) -> bool {
    order == -1
}

#[inline]
fn should_return_no_fs(has_fs: bool, is_memcg: bool) -> bool {
    !has_fs && !is_memcg
}

#[inline]
fn should_panic_on_oom(sysctl: c_int, constraint: u32, order: c_int) -> bool {
    if sysctl == 0 {
        return false;
    }
    if sysctl != 2 && constraint != CONSTRAINT_NONE {
        return false;
    }
    !sysrq_oom(order)
}

#[inline]
fn should_kill_allocating_task(
    is_memcg: bool,
    sysctl: c_int,
    has_mm: bool,
    unkillable: bool,
    eligible: bool,
    score_adj: c_int,
    adj_min: c_int,
) -> bool {
    !is_memcg && sysctl != 0 && has_mm && !unkillable && eligible && score_adj != adj_min
}

#[inline]
fn should_reap_vma(vm_flags: c_ulong, is_anonymous: bool) -> bool {
    if vm_flags & (VM_HUGETLB | VM_PFNMAP) != 0 {
        return false;
    }
    is_anonymous || vm_flags & VM_SHARED == 0
}

#[inline]
fn reaper_attempt_finished(attempts: u32, oom_skip: bool) -> bool {
    attempts <= MAX_REAP_RETRIES || oom_skip
}

#[inline]
fn current_task() -> *mut Task {
    // SAFETY: This reads the retained current task pointer.
    unsafe { bindings::rust_helper_oom_current() }
}

#[inline]
fn task_mm(task: *const Task) -> *mut Mm {
    // SAFETY: The live task supplies its retained MM field.
    unsafe { bindings::rust_helper_oom_task_mm(task) }
}

#[inline]
fn task_lock(task: *mut Task) {
    // SAFETY: The caller holds no competing task lock.
    unsafe { bindings::rust_helper_oom_task_lock(task) }
}

#[inline]
fn task_unlock(task: *mut Task) {
    // SAFETY: The caller acquired the matching task lock.
    unsafe { bindings::rust_helper_oom_task_unlock(task) }
}

#[inline]
fn task_oom_score_adj(task: *const Task) -> c_int {
    // SAFETY: The live task supplies its retained signal state.
    unsafe { bindings::rust_helper_oom_task_oom_score_adj(task) }
}

#[inline]
fn task_oom_mm(task: *const Task) -> *mut Mm {
    // SAFETY: The live task supplies its retained OOM MM field.
    unsafe { bindings::rust_helper_oom_task_oom_mm(task) }
}

#[inline]
fn task_has_core_state(task: *const Task) -> bool {
    // SAFETY: The live task supplies its retained signal state.
    unsafe { bindings::rust_helper_oom_task_has_core_state(task) }
}

#[inline]
fn task_group_exit(task: *const Task) -> bool {
    // SAFETY: The live task supplies its retained signal flags.
    unsafe { bindings::rust_helper_oom_task_group_exit(task) }
}

#[inline]
fn thread_group_empty(task: *const Task) -> bool {
    // SAFETY: The live task supplies its retained signal thread list.
    unsafe { bindings::rust_helper_oom_thread_group_empty(task) }
}

#[inline]
fn task_pf_exiting(task: *const Task) -> bool {
    // SAFETY: The live task supplies its retained task flags.
    unsafe { bindings::rust_helper_oom_task_pf_exiting(task) }
}

#[inline]
fn task_oom_origin(task: *const Task) -> bool {
    // SAFETY: The live task supplies its retained OOM origin state.
    unsafe { bindings::rust_helper_oom_task_oom_origin(task) }
}

#[inline]
fn task_is_global_init(task: *const Task) -> bool {
    // SAFETY: This compares the live task with retained global init state.
    unsafe { bindings::rust_helper_oom_task_is_global_init(task) }
}

#[inline]
fn task_is_kthread(task: *const Task) -> bool {
    // SAFETY: The live task supplies its retained task flags.
    unsafe { bindings::rust_helper_oom_task_is_kthread(task) }
}

#[inline]
fn task_in_vfork(task: *const Task) -> bool {
    // SAFETY: The live task supplies its retained vfork state.
    unsafe { bindings::rust_helper_oom_task_in_vfork(task) }
}

#[inline]
fn task_test_set_tif_memdie(task: *mut Task) -> bool {
    // SAFETY: This atomically sets the retained OOM thread flag.
    unsafe { bindings::rust_helper_oom_task_test_set_tif_memdie(task) }
}

#[inline]
fn task_clear_tif_memdie(task: *mut Task) {
    // SAFETY: This clears the retained OOM thread flag.
    unsafe { bindings::rust_helper_oom_task_clear_tif_memdie(task) }
}

#[inline]
fn task_bind_oom_mm(task: *mut Task, mm: *mut Mm) {
    // SAFETY: The live signal retains the victim MM reference.
    unsafe { bindings::rust_helper_oom_task_bind_oom_mm(task, mm) }
}

#[inline]
fn task_get(task: *mut Task) {
    // SAFETY: The caller owns one reference with an incremented count left.
    unsafe { bindings::rust_helper_oom_task_get(task) }
}

#[inline]
fn task_put(task: *mut Task) {
    // SAFETY: The caller owns the matching task reference.
    unsafe { bindings::rust_helper_oom_task_put(task) }
}

#[inline]
fn same_thread_group(left: *const Task, right: *const Task) -> bool {
    // SAFETY: Both live tasks supply valid signal groups.
    unsafe { bindings::rust_helper_oom_same_thread_group(left, right) }
}

#[inline]
fn process_shares_mm(task: *const Task, mm: *const Mm) -> bool {
    // SAFETY: The caller holds RCU and supplies a live process and MM.
    unsafe { bindings::rust_helper_oom_process_shares_mm(task, mm) }
}

#[inline]
fn task_cpuset_eligible(task: *mut Task, oc: *mut Oc) -> bool {
    // SAFETY: The live task and OOM control retain cpuset and policy state.
    unsafe { bindings::rust_helper_oom_task_cpuset_eligible(task, oc) }
}

#[inline]
fn rcu_read_lock() {
    // SAFETY: The caller enters a matching RCU read-side section.
    unsafe { bindings::rust_helper_oom_rcu_read_lock() }
}

#[inline]
fn rcu_read_unlock() {
    // SAFETY: The caller leaves the matching RCU read-side section.
    unsafe { bindings::rust_helper_oom_rcu_read_unlock() }
}

#[inline]
fn thread_first(task: *mut Task) -> *mut Task {
    // SAFETY: The caller holds RCU and the task signal list remains live.
    unsafe { bindings::rust_helper_oom_thread_first(task) }
}

#[inline]
fn thread_next_after(task: *mut Task) -> *mut Task {
    // SAFETY: The caller holds RCU and task remains in its signal list.
    unsafe { bindings::rust_helper_oom_thread_next_after(task) }
}

#[inline]
fn process_head() -> *mut Task {
    // SAFETY: This returns the retained process-list sentinel.
    unsafe { bindings::rust_helper_oom_process_head() }
}

#[inline]
fn process_next(task: *mut Task) -> *mut Task {
    // SAFETY: The caller holds RCU and task remains in the process list.
    unsafe { bindings::rust_helper_oom_process_next(task) }
}

#[inline]
fn fatal_signal_pending_current() -> bool {
    // SAFETY: This reads the current task's retained signal state.
    unsafe { bindings::rust_helper_oom_fatal_signal_pending_current() }
}

#[inline]
fn task_thaw(task: *mut Task) {
    // SAFETY: The live victim task retains freezer state.
    unsafe { bindings::rust_helper_oom_task_thaw(task) }
}

#[inline]
fn trace_mark_victim(task: *mut Task) {
    // SAFETY: The live task retains credentials and tracing state.
    unsafe { bindings::rust_helper_oom_trace_mark_victim(task) }
}

#[inline]
fn send_sigkill(task: *mut Task) {
    // SAFETY: The live task retains signal ownership.
    unsafe { bindings::rust_helper_oom_send_sigkill(task) }
}

#[inline]
fn mm_get(mm: *mut Mm) {
    // SAFETY: The live MM reference receives an additional grab.
    unsafe { bindings::rust_helper_oom_mm_get(mm) }
}

#[inline]
fn mm_put(mm: *mut Mm) {
    // SAFETY: The caller owns the matching MM grab.
    unsafe { bindings::rust_helper_oom_mm_put(mm) }
}

#[inline]
fn mm_users(mm: *const Mm) -> c_int {
    // SAFETY: The live MM retains its atomic user count.
    unsafe { bindings::rust_helper_oom_mm_users(mm) }
}

#[inline]
fn mm_flags_test(mm: *const Mm, flag: u32) -> bool {
    // SAFETY: The live MM retains its atomic state flags.
    unsafe { bindings::rust_helper_oom_mm_flags_test(mm, flag) }
}

#[inline]
fn mm_flags_set(mm: *mut Mm, flag: u32) {
    // SAFETY: The live MM retains its atomic state flags.
    unsafe { bindings::rust_helper_oom_mm_flags_set(mm, flag) }
}

#[inline]
fn mm_flags_test_and_set(mm: *mut Mm, flag: u32) -> bool {
    // SAFETY: The live MM retains its atomic state flags.
    unsafe { bindings::rust_helper_oom_mm_flags_test_and_set(mm, flag) }
}

#[inline]
fn mm_rss_sum(mm: *const Mm) -> c_ulong {
    // SAFETY: The live MM retains its page counters.
    unsafe { bindings::rust_helper_oom_mm_rss_sum(mm) }
}

#[inline]
fn mm_swapents(mm: *const Mm) -> c_ulong {
    // SAFETY: The live MM retains its swap counter.
    unsafe { bindings::rust_helper_oom_mm_swapents(mm) }
}

#[inline]
fn mm_pgtables_bytes(mm: *const Mm) -> c_ulong {
    // SAFETY: The live MM retains its page-table accounting.
    unsafe { bindings::rust_helper_oom_mm_pgtables_bytes(mm) }
}

#[inline]
fn page_size() -> c_ulong {
    // SAFETY: This reads the retained page-size constant.
    unsafe { bindings::rust_helper_oom_page_size() }
}

#[inline]
fn mmap_read_trylock(mm: *mut Mm) -> bool {
    // SAFETY: The caller does not hold this MM's retained mmap read lock.
    unsafe { bindings::rust_helper_oom_mmap_read_trylock(mm) }
}

#[inline]
fn mmap_read_lock_killable(mm: *mut Mm) -> bool {
    // SAFETY: The caller does not hold this MM's retained mmap read lock.
    unsafe { bindings::rust_helper_oom_mmap_read_lock_killable(mm) }
}

#[inline]
fn mmap_read_unlock(mm: *mut Mm) {
    // SAFETY: The caller acquired the matching mmap read lock.
    unsafe { bindings::rust_helper_oom_mmap_read_unlock(mm) }
}

#[inline]
fn mas_rev_init(mas: *mut MaState, mm: *mut Mm) {
    // SAFETY: mas points to writable storage owned by this walk.
    unsafe { bindings::rust_helper_oom_mas_rev_init(mas, mm) }
}

#[inline]
fn mas_rev_next(mas: *mut MaState) -> *mut Vma {
    // SAFETY: mas was initialized for the live MM and remains exclusive.
    unsafe { bindings::rust_helper_oom_mas_rev_next(mas) }
}

#[inline]
fn vma_flags(vma: *const Vma) -> c_ulong {
    // SAFETY: The live VMA supplies its retained flags.
    unsafe { bindings::rust_helper_oom_vma_flags(vma) }
}

#[inline]
fn vma_is_anonymous(vma: *const Vma) -> bool {
    // SAFETY: The live VMA supplies its retained mapping state.
    unsafe { bindings::rust_helper_oom_vma_is_anonymous(vma) }
}

#[inline]
fn zap_vma(vma: *mut Vma) -> bool {
    // SAFETY: The caller holds the retained mapping and MM protection.
    unsafe { bindings::rust_helper_oom_zap_vma(vma) }
}

#[inline]
fn killer_disabled() -> bool {
    // SAFETY: This reads the retained global killer state.
    unsafe { bindings::rust_helper_oom_killer_disabled() }
}

#[inline]
fn killer_set_disabled(disabled: bool) {
    // SAFETY: Rust owns the retained killer-state publication.
    unsafe { bindings::rust_helper_oom_killer_set_disabled(disabled) }
}

#[inline]
fn oom_mutex_lock_killable() -> bool {
    // SAFETY: The caller does not hold the retained OOM serialization lock.
    unsafe { bindings::rust_helper_oom_mutex_lock_killable() }
}

#[inline]
fn oom_mutex_unlock() {
    // SAFETY: The caller acquired the matching OOM serialization lock.
    unsafe { bindings::rust_helper_oom_mutex_unlock() }
}

#[inline]
fn victims_inc() {
    // SAFETY: This increments the retained in-flight victim count.
    unsafe { bindings::rust_helper_oom_victims_inc() }
}

#[inline]
fn victims_dec_return() -> c_int {
    // SAFETY: The caller owns one in-flight victim count.
    unsafe { bindings::rust_helper_oom_victims_dec_return() }
}

#[inline]
fn victims_wake_all() {
    // SAFETY: This wakes the retained victim wait queue.
    unsafe { bindings::rust_helper_oom_victims_wake_all() }
}

#[inline]
fn victims_wait(timeout: c_long) -> c_long {
    // SAFETY: The caller waits with the retained victim wait queue.
    unsafe { bindings::rust_helper_oom_victims_wait(timeout) }
}

#[inline]
fn call_notifiers(freed: *mut c_ulong) {
    // SAFETY: freed points to writable local storage.
    unsafe { bindings::rust_helper_oom_call_notifiers(freed) }
}

#[inline]
fn register_notifier(nb: *mut Notifier) -> c_int {
    // SAFETY: The caller supplies a notifier with retained chain lifetime.
    unsafe { bindings::rust_helper_oom_register_notifier(nb) }
}

#[inline]
fn unregister_notifier(nb: *mut Notifier) -> c_int {
    // SAFETY: The caller supplies a registered retained notifier.
    unsafe { bindings::rust_helper_oom_unregister_notifier(nb) }
}

#[inline]
fn sysctl_panic() -> c_int {
    // SAFETY: This reads the retained OOM panic sysctl.
    unsafe { bindings::rust_helper_oom_sysctl_panic() }
}

#[inline]
fn sysctl_allocating_task() -> c_int {
    // SAFETY: This reads the retained allocating-task OOM sysctl.
    unsafe { bindings::rust_helper_oom_sysctl_allocating_task() }
}

#[inline]
fn warn_if_disabled() {
    // SAFETY: This checks the retained killer-disabled invariant.
    unsafe { bindings::rust_helper_oom_warn_if_disabled() }
}

#[inline]
fn oc_memcg(oc: *const Oc) -> *mut Memcg {
    // SAFETY: The live control retains its memory-cgroup pointer.
    unsafe { bindings::rust_helper_oom_oc_memcg(oc) }
}

#[inline]
fn oc_zonelist(oc: *const Oc) -> *mut Zonelist {
    // SAFETY: The live control retains its zonelist pointer.
    unsafe { bindings::rust_helper_oom_oc_zonelist(oc) }
}

#[inline]
fn oc_nodemask(oc: *const Oc) -> *const Nodemask {
    // SAFETY: The live control retains its nodemask pointer.
    unsafe { bindings::rust_helper_oom_oc_nodemask(oc) }
}

#[inline]
fn oc_set_nodemask(oc: *mut Oc, nodemask: *const Nodemask) {
    // SAFETY: Rust owns this retained OOM constraint transition.
    unsafe { bindings::rust_helper_oom_oc_set_nodemask(oc, nodemask) }
}

#[inline]
fn oc_gfp_mask(oc: *const Oc) -> u32 {
    // SAFETY: The live control retains its allocation flags.
    unsafe { bindings::rust_helper_oom_oc_gfp_mask(oc) }
}

#[inline]
fn oc_order(oc: *const Oc) -> c_int {
    // SAFETY: The live control retains its allocation order.
    unsafe { bindings::rust_helper_oom_oc_order(oc) }
}

#[inline]
fn oc_totalpages(oc: *const Oc) -> c_ulong {
    // SAFETY: The live control retains its available-page count.
    unsafe { bindings::rust_helper_oom_oc_totalpages(oc) }
}

#[inline]
fn oc_set_totalpages(oc: *mut Oc, totalpages: c_ulong) {
    // SAFETY: Rust owns this retained OOM constraint transition.
    unsafe { bindings::rust_helper_oom_oc_set_totalpages(oc, totalpages) }
}

#[inline]
fn oc_chosen(oc: *const Oc) -> *mut Task {
    // SAFETY: The live control retains its selected victim pointer.
    unsafe { bindings::rust_helper_oom_oc_chosen(oc) }
}

#[inline]
fn oc_set_chosen(oc: *mut Oc, chosen: *mut Task) {
    // SAFETY: Rust owns this retained victim-selection publication.
    unsafe { bindings::rust_helper_oom_oc_set_chosen(oc, chosen) }
}

#[inline]
fn oc_chosen_points(oc: *const Oc) -> c_long {
    // SAFETY: The live control retains its selected score.
    unsafe { bindings::rust_helper_oom_oc_chosen_points(oc) }
}

#[inline]
fn oc_set_chosen_points(oc: *mut Oc, points: c_long) {
    // SAFETY: Rust owns this retained victim-score publication.
    unsafe { bindings::rust_helper_oom_oc_set_chosen_points(oc, points) }
}

#[inline]
fn oc_constraint(oc: *const Oc) -> u32 {
    // SAFETY: The live control retains its classified constraint.
    unsafe { bindings::rust_helper_oom_oc_constraint(oc) }
}

#[inline]
fn oc_set_constraint(oc: *mut Oc, constraint: u32) {
    // SAFETY: Rust owns this retained constraint publication.
    unsafe { bindings::rust_helper_oom_oc_set_constraint(oc, constraint) }
}

#[inline]
fn memcg_max(memcg: *mut Memcg) -> c_ulong {
    // SAFETY: The live memory cgroup supplies its retained limit.
    unsafe { bindings::rust_helper_oom_memcg_max(memcg) }
}

#[inline]
fn totalram_pages() -> c_ulong {
    // SAFETY: This reads the retained global page count.
    unsafe { bindings::rust_helper_oom_totalram_pages() }
}

#[inline]
fn total_swap_pages() -> c_ulong {
    // SAFETY: This reads the retained global swap count.
    unsafe { bindings::rust_helper_oom_total_swap_pages() }
}

#[inline]
fn gfp_zone(gfp_mask: u32) -> u32 {
    // SAFETY: This classifies the supplied retained GFP bitmask.
    unsafe { bindings::rust_helper_oom_gfp_zone(gfp_mask) }
}

#[inline]
fn gfp_has_fs(gfp_mask: u32) -> bool {
    // SAFETY: This tests the supplied retained GFP bitmask.
    unsafe { bindings::rust_helper_oom_gfp_has_fs(gfp_mask) }
}

#[inline]
fn gfp_thisnode(gfp_mask: u32) -> bool {
    // SAFETY: This tests the supplied retained GFP bitmask.
    unsafe { bindings::rust_helper_oom_gfp_thisnode(gfp_mask) }
}

#[inline]
fn memory_nodes_subset(mask: *const Nodemask) -> bool {
    // SAFETY: mask is a live retained nodemask.
    unsafe { bindings::rust_helper_oom_memory_nodes_subset(mask) }
}

#[inline]
fn nodemask_present_pages(mask: *const Nodemask) -> c_ulong {
    // SAFETY: mask is a live retained nodemask.
    unsafe { bindings::rust_helper_oom_nodemask_present_pages(mask) }
}

#[inline]
fn zonelist_cpuset_limited(
    zonelist: *mut Zonelist,
    highest_zoneidx: u32,
    nodemask: *const Nodemask,
    gfp_mask: u32,
) -> bool {
    // SAFETY: zonelist and nodemask use retained allocation state.
    unsafe {
        bindings::rust_helper_oom_zonelist_cpuset_limited(
            zonelist,
            highest_zoneidx,
            nodemask,
            gfp_mask,
        )
    }
}

#[inline]
fn cpuset_current_present_pages() -> c_ulong {
    // SAFETY: This sums the current task's retained cpuset nodes.
    unsafe { bindings::rust_helper_oom_cpuset_current_present_pages() }
}

#[inline]
fn score_adj_min() -> c_int {
    // SAFETY: This reads the retained OOM score sentinel.
    unsafe { bindings::rust_helper_oom_score_adj_min() }
}

#[inline]
fn memcg_scan_tasks(
    memcg: *mut Memcg,
    visitor: unsafe extern "C" fn(*mut Task, *mut c_void) -> c_int,
    arg: *mut c_void,
) {
    // SAFETY: The callback ABI and retained memcg scan remain live.
    unsafe { bindings::rust_helper_oom_memcg_scan_tasks(memcg, Some(visitor), arg) }
}

#[inline]
fn memcg_get_oom_group(victim: *mut Task, memcg: *mut Memcg) -> *mut Memcg {
    // SAFETY: The live victim and OOM control retain memcg state.
    unsafe { bindings::rust_helper_oom_memcg_get_oom_group(victim, memcg) }
}

#[inline]
fn memcg_put(memcg: *mut Memcg) {
    // SAFETY: The caller owns the matching memory-cgroup reference.
    unsafe { bindings::rust_helper_oom_memcg_put(memcg) }
}

#[inline]
fn memcg_group_kill_event(memcg: *mut Memcg) {
    // SAFETY: The live memory cgroup retains event accounting.
    unsafe { bindings::rust_helper_oom_memcg_group_kill_event(memcg) }
}

#[inline]
fn memcg_print_group(memcg: *mut Memcg) {
    // SAFETY: The live memory cgroup retains its diagnostic state.
    unsafe { bindings::rust_helper_oom_memcg_print_group(memcg) }
}

#[inline]
fn count_kill(mm: *mut Mm) {
    // SAFETY: The grabbed MM and live memcg retain event accounting.
    unsafe { bindings::rust_helper_oom_count_kill(mm) }
}

#[inline]
fn memcg_synchronize() -> bool {
    // SAFETY: This runs the retained memory-cgroup OOM synchronization.
    unsafe { bindings::rust_helper_oom_memcg_synchronize() }
}

#[inline]
fn task_ratelimit() -> bool {
    // SAFETY: This updates the retained OOM diagnostic ratelimit state.
    unsafe { bindings::rust_helper_oom_task_ratelimit() }
}

#[inline]
fn dump_header(oc: *mut Oc) {
    // SAFETY: The live control retains its diagnostic inputs.
    unsafe { bindings::rust_helper_oom_dump_header(oc) }
}

#[inline]
fn dump_victim(oc: *mut Oc, victim: *mut Task) {
    // SAFETY: The live control and victim retain diagnostic inputs.
    unsafe { bindings::rust_helper_oom_dump_victim(oc, victim) }
}

#[inline]
fn log_victim_exiting(message: *const c_char, victim: *const Task) {
    // SAFETY: message is a static C string and victim remains live.
    unsafe { bindings::rust_helper_oom_log_victim_exiting(message, victim) }
}

#[inline]
fn log_killed(message: *const c_char, victim: *const Task, mm: *const Mm) {
    // SAFETY: message is static and the grabbed victim and MM remain live.
    unsafe { bindings::rust_helper_oom_log_killed(message, victim, mm) }
}

#[inline]
fn log_mm_pinned(victim: *const Task, pinned: *const Task) {
    // SAFETY: Both live tasks retain their diagnostic identity.
    unsafe { bindings::rust_helper_oom_log_mm_pinned(victim, pinned) }
}

#[inline]
fn log_no_killable() {
    // SAFETY: This emits the retained OOM diagnostic.
    unsafe { bindings::rust_helper_oom_log_no_killable() }
}

#[inline]
fn panic_oom(compulsory: bool) -> ! {
    // SAFETY: This invokes the retained fatal OOM panic.
    unsafe { bindings::rust_helper_oom_panic(compulsory) }
}

#[inline]
fn panic_deadlock() -> ! {
    // SAFETY: This invokes the retained fatal memory-deadlock panic.
    unsafe { bindings::rust_helper_oom_panic_deadlock() }
}

#[inline]
fn log_enabled() {
    // SAFETY: This emits the retained OOM lifecycle diagnostic.
    unsafe { bindings::rust_helper_oom_log_enabled() }
}

#[inline]
fn log_disabled() {
    // SAFETY: This emits the retained OOM lifecycle diagnostic.
    unsafe { bindings::rust_helper_oom_log_disabled() }
}

#[inline]
fn pagefault_log() {
    // SAFETY: This updates the retained page-fault OOM ratelimit state.
    unsafe { bindings::rust_helper_oom_pagefault_log() }
}

#[inline]
fn reaper_set_freezable() {
    // SAFETY: This sets the current reaper thread's retained freezer state.
    unsafe { bindings::rust_helper_oom_reaper_set_freezable() }
}

#[inline]
fn reaper_wait() {
    // SAFETY: The reaper thread waits with the retained queue condition.
    unsafe { bindings::rust_helper_oom_reaper_wait() }
}

#[inline]
fn reaper_lock_irq() {
    // SAFETY: The caller holds no competing reaper-list lock.
    unsafe { bindings::rust_helper_oom_reaper_lock_irq() }
}

#[inline]
fn reaper_unlock_irq() {
    // SAFETY: The caller acquired the matching reaper-list lock.
    unsafe { bindings::rust_helper_oom_reaper_unlock_irq() }
}

#[inline]
fn reaper_lock_irqsave() -> c_ulong {
    // SAFETY: The caller holds no competing reaper-list lock.
    unsafe { bindings::rust_helper_oom_reaper_lock_irqsave() }
}

#[inline]
fn reaper_unlock_irqrestore(flags: c_ulong) {
    // SAFETY: flags came from the matching reaper-list acquisition.
    unsafe { bindings::rust_helper_oom_reaper_unlock_irqrestore(flags) }
}

#[inline]
fn reaper_list() -> *mut Task {
    // SAFETY: The caller holds the retained reaper-list lock.
    unsafe { bindings::rust_helper_oom_reaper_list() }
}

#[inline]
fn reaper_list_set(task: *mut Task) {
    // SAFETY: The caller holds the retained reaper-list lock.
    unsafe { bindings::rust_helper_oom_reaper_list_set(task) }
}

#[inline]
fn task_reaper_next(task: *const Task) -> *mut Task {
    // SAFETY: The live task retains its reaper-list link.
    unsafe { bindings::rust_helper_oom_task_reaper_next(task) }
}

#[inline]
fn task_reaper_next_set(task: *mut Task, next: *mut Task) {
    // SAFETY: The live task owns its reaper-list link update.
    unsafe { bindings::rust_helper_oom_task_reaper_next_set(task, next) }
}

#[inline]
fn reaper_wake_up() {
    // SAFETY: This wakes the retained reaper wait queue.
    unsafe { bindings::rust_helper_oom_reaper_wake_up() }
}

#[inline]
fn reaper_trace_wake(task: *mut Task) {
    // SAFETY: The live queued victim retains tracing state.
    unsafe { bindings::rust_helper_oom_reaper_trace_wake(task) }
}

#[inline]
fn task_from_timer(timer: *mut Timer) -> *mut Task {
    // SAFETY: timer belongs to the retained victim timer storage.
    unsafe { bindings::rust_helper_oom_task_from_timer(timer) }
}

#[inline]
fn reaper_timer_start(task: *mut Task, callback: unsafe extern "C" fn(*mut Timer)) {
    // SAFETY: The victim retains the timer and matching callback ABI.
    unsafe {
        bindings::rust_helper_oom_reaper_timer_start(task, Some(callback));
    }
}

#[inline]
fn reaper_schedule_retry() {
    // SAFETY: This schedules the retained idle retry delay.
    unsafe { bindings::rust_helper_oom_reaper_schedule_retry() }
}

#[inline]
fn reaper_trace_skip(task: *mut Task) {
    // SAFETY: The live victim retains reaping trace state.
    unsafe { bindings::rust_helper_oom_reaper_trace_skip(task) }
}

#[inline]
fn reaper_trace_start(task: *mut Task) {
    // SAFETY: The live victim retains reaping trace state.
    unsafe { bindings::rust_helper_oom_reaper_trace_start(task) }
}

#[inline]
fn reaper_trace_finish(task: *mut Task) {
    // SAFETY: The live victim retains reaping trace state.
    unsafe { bindings::rust_helper_oom_reaper_trace_finish(task) }
}

#[inline]
fn log_reap_success(task: *const Task, mm: *const Mm) {
    // SAFETY: The live victim and locked MM retain diagnostic counters.
    unsafe { bindings::rust_helper_oom_log_reap_success(task, mm) }
}

#[inline]
fn log_reap_failed(task: *mut Task) {
    // SAFETY: The live victim retains its task diagnostic state.
    unsafe { bindings::rust_helper_oom_log_reap_failed(task) }
}

#[inline]
fn pidfd_get_task(pidfd: c_int, task: *mut *mut Task) -> c_long {
    let mut flags = 0u32;

    // SAFETY: flags and task point to writable local storage.
    unsafe { bindings::rust_helper_oom_pidfd_get_task(pidfd, &mut flags, task) }
}

fn oom_unkillable(task: *const Task) -> bool {
    is_unkillable(task_is_global_init(task), task_is_kthread(task))
}

fn find_lock_task_mm_inner(task: *mut Task) -> *mut Task {
    rcu_read_lock();
    let mut thread = thread_first(task);

    while !thread.is_null() {
        task_lock(thread);
        if !task_mm(thread).is_null() {
            rcu_read_unlock();
            return thread;
        }
        task_unlock(thread);
        thread = thread_next_after(thread);
    }

    rcu_read_unlock();
    ptr::null_mut()
}

fn oom_badness_raw(task: *mut Task, totalpages: c_ulong) -> c_long {
    if oom_unkillable(task) {
        return c_long::MIN;
    }

    let locked = find_lock_task_mm_inner(task);
    if locked.is_null() {
        return c_long::MIN;
    }

    let mm = task_mm(locked);
    let adj = task_oom_score_adj(locked);
    if discard_score(
        adj,
        score_adj_min(),
        mm_flags_test(mm, MMF_OOM_SKIP),
        task_in_vfork(locked),
    ) {
        task_unlock(locked);
        return c_long::MIN;
    }

    let pages = badness_pages(
        mm_rss_sum(mm),
        mm_swapents(mm),
        mm_pgtables_bytes(mm),
        page_size(),
    );
    task_unlock(locked);

    badness_points(pages, totalpages, adj)
}

fn signal_will_free_mem_for_task(task: *const Task) -> bool {
    signal_will_free_mem(
        task_has_core_state(task),
        task_group_exit(task),
        thread_group_empty(task),
        task_pf_exiting(task),
    )
}

fn task_will_free_mem_inner(task: *mut Task) -> bool {
    let mm = task_mm(task);
    if mm.is_null() {
        return false;
    }
    if !signal_will_free_mem_for_task(task) || mm_flags_test(mm, MMF_OOM_SKIP) {
        return false;
    }
    if mm_users(mm) <= 1 {
        return true;
    }

    let head = process_head();
    let mut current_process = head;
    let mut result = true;

    rcu_read_lock();
    loop {
        current_process = process_next(current_process);
        if current_process == head {
            break;
        }
        if !process_shares_mm(current_process, mm) || same_thread_group(task, current_process) {
            continue;
        }
        if !signal_will_free_mem_for_task(current_process) {
            result = false;
            break;
        }
    }
    rcu_read_unlock();
    result
}

fn mark_oom_victim_inner(task: *mut Task) {
    warn_if_disabled();
    if task_test_set_tif_memdie(task) {
        return;
    }

    task_bind_oom_mm(task, task_mm(task));
    task_thaw(task);
    victims_inc();
    trace_mark_victim(task);
}

fn reaper_wake(task: *mut Task) {
    let mm = task_oom_mm(task);
    if mm_flags_test(mm, MMF_OOM_SKIP) {
        task_put(task);
        return;
    }

    let flags = reaper_lock_irqsave();
    let next = reaper_list();
    task_reaper_next_set(task, next);
    reaper_list_set(task);
    reaper_unlock_irqrestore(flags);

    reaper_trace_wake(task);
    reaper_wake_up();
}

fn queue_oom_reaper_inner(task: *mut Task) {
    let mm = task_oom_mm(task);
    if mm_flags_test_and_set(mm, MMF_OOM_REAP_QUEUED) {
        return;
    }

    task_get(task);
    reaper_timer_start(task, rust_oom_wake_reaper);
}

fn constrained_alloc_raw(oc: *mut Oc) -> u32 {
    let memcg = oc_memcg(oc);
    if !memcg.is_null() {
        let max_pages = memcg_max(memcg);
        oc_set_totalpages(oc, if max_pages == 0 { 1 } else { max_pages });
        return CONSTRAINT_MEMCG;
    }

    oc_set_totalpages(oc, totalram_pages().wrapping_add(total_swap_pages()));

    let zonelist = oc_zonelist(oc);
    if zonelist.is_null() {
        return CONSTRAINT_NONE;
    }

    let gfp_mask = oc_gfp_mask(oc);
    if gfp_thisnode(gfp_mask) {
        return CONSTRAINT_NONE;
    }

    let nodemask = oc_nodemask(oc);
    if !nodemask.is_null() && !memory_nodes_subset(nodemask) {
        oc_set_totalpages(
            oc,
            total_swap_pages().wrapping_add(nodemask_present_pages(nodemask)),
        );
        return CONSTRAINT_MEMORY_POLICY;
    }

    let highest_zoneidx = gfp_zone(gfp_mask);
    if zonelist_cpuset_limited(zonelist, highest_zoneidx, nodemask, gfp_mask) {
        oc_set_totalpages(
            oc,
            total_swap_pages().wrapping_add(cpuset_current_present_pages()),
        );
        return CONSTRAINT_CPUSET;
    }

    CONSTRAINT_NONE
}

fn oom_evaluate_task_inner(task: *mut Task, oc: *mut Oc) -> c_int {
    if oom_unkillable(task) {
        return 0;
    }

    let is_memcg = !oc_memcg(oc).is_null();
    if !is_memcg && !task_cpuset_eligible(task, oc) {
        return 0;
    }

    if !sysrq_oom(oc_order(oc)) {
        let oom_mm = task_oom_mm(task);
        if !oom_mm.is_null() {
            if mm_flags_test(oom_mm, MMF_OOM_SKIP) {
                return 0;
            }

            let chosen = oc_chosen(oc);
            if !chosen.is_null() {
                task_put(chosen);
            }
            oc_set_chosen(oc, ABORT_CHOSEN);
            return 1;
        }
    }

    let points = if task_oom_origin(task) {
        c_long::MAX
    } else {
        let points = oom_badness_raw(task, oc_totalpages(oc));
        if points == c_long::MIN || points < oc_chosen_points(oc) {
            return 0;
        }
        points
    };

    let chosen = oc_chosen(oc);
    if !chosen.is_null() {
        task_put(chosen);
    }
    task_get(task);
    oc_set_chosen(oc, task);
    oc_set_chosen_points(oc, points);
    0
}

fn select_bad_process_raw(oc: *mut Oc) {
    oc_set_chosen_points(oc, c_long::MIN);

    let memcg = oc_memcg(oc);
    if !memcg.is_null() {
        memcg_scan_tasks(memcg, rust_oom_evaluate_task, oc.cast::<c_void>());
        return;
    }

    let head = process_head();
    let mut task = head;
    rcu_read_lock();
    loop {
        task = process_next(task);
        if task == head {
            break;
        }
        if oom_evaluate_task_inner(task, oc) != 0 {
            break;
        }
    }
    rcu_read_unlock();
}

fn reap_mm_raw(mm: *mut Mm) -> bool {
    mm_flags_set(mm, MMF_UNSTABLE);

    let mut storage = MaybeUninit::<MaState>::uninit();
    mas_rev_init(storage.as_mut_ptr(), mm);

    let mut result = true;
    loop {
        let vma = mas_rev_next(storage.as_mut_ptr());
        if vma.is_null() {
            break;
        }
        let flags = vma_flags(vma);
        if should_reap_vma(flags, vma_is_anonymous(vma)) && !zap_vma(vma) {
            result = false;
        }
    }
    result
}

fn reap_task_mm_raw(task: *mut Task, mm: *mut Mm) -> bool {
    if !mmap_read_trylock(mm) {
        reaper_trace_skip(task);
        return false;
    }

    if mm_flags_test(mm, MMF_OOM_SKIP) {
        reaper_trace_skip(task);
        mmap_read_unlock(mm);
        return false;
    }

    reaper_trace_start(task);
    let result = reap_mm_raw(mm);
    if result {
        log_reap_success(task, mm);
    }
    reaper_trace_finish(task);
    mmap_read_unlock(mm);
    result
}

fn reap_task_raw(task: *mut Task) {
    let mut attempts = 0u32;
    let mm = task_oom_mm(task);

    loop {
        let previous = attempts;
        attempts = attempts.wrapping_add(1);
        if previous >= MAX_REAP_RETRIES {
            break;
        }
        if reap_task_mm_raw(task, mm) {
            break;
        }
        reaper_schedule_retry();
    }

    if !reaper_attempt_finished(attempts, mm_flags_test(mm, MMF_OOM_SKIP)) {
        log_reap_failed(task);
    }

    task_reaper_next_set(task, ptr::null_mut());
    mm_flags_set(mm, MMF_OOM_SKIP);
    task_put(task);
}

fn __oom_kill_process_raw(victim: *mut Task, message: *const c_char) {
    let mut victim = victim;
    let thread = find_lock_task_mm_inner(victim);

    if thread.is_null() {
        log_victim_exiting(message, victim);
        task_put(victim);
        return;
    }

    if victim != thread {
        task_get(thread);
        task_put(victim);
        victim = thread;
    }

    let mm = task_mm(victim);
    mm_get(mm);
    count_kill(mm);
    send_sigkill(victim);
    mark_oom_victim_inner(victim);
    log_killed(message, victim, mm);
    task_unlock(victim);

    let head = process_head();
    let mut other = head;
    let mut can_reap = true;
    rcu_read_lock();
    loop {
        other = process_next(other);
        if other == head {
            break;
        }
        if !process_shares_mm(other, mm) || same_thread_group(other, victim) {
            continue;
        }
        if task_is_global_init(other) {
            can_reap = false;
            mm_flags_set(mm, MMF_OOM_SKIP);
            log_mm_pinned(victim, other);
            continue;
        }
        if task_is_kthread(other) {
            continue;
        }
        send_sigkill(other);
    }
    rcu_read_unlock();

    if can_reap {
        queue_oom_reaper_inner(victim);
    }
    mm_put(mm);
    task_put(victim);
}

fn oom_kill_process_raw(oc: *mut Oc, message: *const c_char) {
    let victim = oc_chosen(oc);

    task_lock(victim);
    if task_will_free_mem_inner(victim) {
        mark_oom_victim_inner(victim);
        queue_oom_reaper_inner(victim);
        task_unlock(victim);
        task_put(victim);
        return;
    }
    task_unlock(victim);

    if task_ratelimit() {
        dump_header(oc);
        dump_victim(oc, victim);
    }

    let oom_group = memcg_get_oom_group(victim, oc_memcg(oc));
    __oom_kill_process_raw(victim, message);

    if !oom_group.is_null() {
        memcg_group_kill_event(oom_group);
        memcg_print_group(oom_group);
        memcg_scan_tasks(
            oom_group,
            rust_oom_kill_memcg_member,
            message as *mut c_void,
        );
        memcg_put(oom_group);
    }
}

fn check_panic_on_oom_raw(oc: *mut Oc) {
    let sysctl = sysctl_panic();
    if !should_panic_on_oom(sysctl, oc_constraint(oc), oc_order(oc)) {
        return;
    }

    dump_header(oc);
    panic_oom(sysctl == 2);
}

fn out_of_memory_raw(oc: *mut Oc) -> bool {
    if killer_disabled() {
        return false;
    }

    let is_memcg = !oc_memcg(oc).is_null();
    if !is_memcg {
        let mut freed = 0;
        call_notifiers(&mut freed);
        if freed > 0 && !sysrq_oom(oc_order(oc)) {
            return true;
        }
    }

    let current = current_task();
    if task_will_free_mem_inner(current) {
        mark_oom_victim_inner(current);
        queue_oom_reaper_inner(current);
        return true;
    }

    if should_return_no_fs(gfp_has_fs(oc_gfp_mask(oc)), is_memcg) {
        return true;
    }

    let constraint = constrained_alloc_raw(oc);
    oc_set_constraint(oc, constraint);
    if constraint != CONSTRAINT_MEMORY_POLICY {
        oc_set_nodemask(oc, ptr::null());
    }
    check_panic_on_oom_raw(oc);

    let sysctl = if is_memcg {
        0
    } else {
        sysctl_allocating_task()
    };
    let mut has_mm = false;
    let mut unkillable = true;
    let mut eligible = false;
    let mut score_adj = score_adj_min();
    if sysctl != 0 {
        has_mm = !task_mm(current).is_null();
        if has_mm {
            unkillable = oom_unkillable(current);
            if !unkillable {
                eligible = task_cpuset_eligible(current, oc);
                if eligible {
                    score_adj = task_oom_score_adj(current);
                }
            }
        }
    }
    let allocating = should_kill_allocating_task(
        is_memcg,
        sysctl,
        has_mm,
        unkillable,
        eligible,
        score_adj,
        score_adj_min(),
    );
    if allocating {
        task_get(current);
        oc_set_chosen(oc, current);
        oom_kill_process_raw(
            oc,
            c"Out of memory (oom_kill_allocating_task)".as_char_ptr(),
        );
        return true;
    }

    select_bad_process_raw(oc);
    let chosen = oc_chosen(oc);
    if chosen.is_null() {
        dump_header(oc);
        log_no_killable();
        if !sysrq_oom(oc_order(oc)) && !is_memcg {
            panic_deadlock();
        }
    }

    if !chosen.is_null() && chosen != ABORT_CHOSEN {
        let message = if !is_memcg {
            c"Out of memory".as_char_ptr()
        } else {
            c"Memory cgroup out of memory".as_char_ptr()
        };
        oom_kill_process_raw(oc, message);
    }
    !chosen.is_null()
}

fn pagefault_out_of_memory_raw() {
    if memcg_synchronize() {
        return;
    }
    if fatal_signal_pending_current() {
        return;
    }
    pagefault_log();
}

fn process_mrelease_raw(pidfd: c_int, flags: u32) -> c_long {
    if flags != 0 {
        return -(bindings::EINVAL as c_long);
    }

    let mut task = ptr::null_mut();
    let error = pidfd_get_task(pidfd, &mut task);
    if error != 0 {
        return error;
    }

    let thread = find_lock_task_mm_inner(task);
    if thread.is_null() {
        task_put(task);
        return -(bindings::ESRCH as c_long);
    }

    let mm = task_mm(thread);
    mm_get(mm);

    let mut reap = false;
    let mut ret = 0;
    if task_will_free_mem_inner(thread) {
        reap = true;
    } else if !mm_flags_test(mm, MMF_OOM_SKIP) {
        ret = -(bindings::EINVAL as c_long);
    }
    task_unlock(thread);

    if reap {
        if mmap_read_lock_killable(mm) {
            ret = -(bindings::EINTR as c_long);
        } else {
            if !mm_flags_test(mm, MMF_OOM_SKIP) && !reap_mm_raw(mm) {
                ret = -(bindings::EAGAIN as c_long);
            }
            mmap_read_unlock(mm);
        }
    }

    mm_put(mm);
    task_put(task);
    ret
}

/// # Safety
///
/// `p` must remain live under the retained RCU protection.
#[export]
unsafe extern "C" fn find_lock_task_mm(p: *mut Task) -> *mut Task {
    if enter(Entry::FindTaskMm) {
        return ptr::null_mut();
    }

    rcu_read_lock();
    if check_progress(Entry::FindTaskMm) {
        rcu_read_unlock();
        rollback(Entry::FindTaskMm);
        return ptr::null_mut();
    }
    if take_bypass() {
        rcu_read_unlock();
        complete(Entry::FindTaskMm);
        return ptr::null_mut();
    }

    let mut thread = thread_first(p);
    while !thread.is_null() {
        task_lock(thread);
        if !task_mm(thread).is_null() {
            rcu_read_unlock();
            complete(Entry::FindTaskMm);
            return thread;
        }
        task_unlock(thread);
        thread = thread_next_after(thread);
    }

    rcu_read_unlock();
    complete(Entry::FindTaskMm);
    ptr::null_mut()
}

/// # Safety
///
/// `task` and `totalpages` must describe a live OOM candidate.
#[export]
unsafe extern "C" fn oom_badness(task: *mut Task, totalpages: c_ulong) -> c_long {
    if enter(Entry::Badness) {
        return 0;
    }
    if check_progress(Entry::Badness) {
        rollback(Entry::Badness);
        return 0;
    }
    if take_bypass() {
        complete(Entry::Badness);
        return c_long::MIN;
    }

    let result = oom_badness_raw(task, totalpages);
    complete(Entry::Badness);
    result
}

/// # Safety
///
/// The caller owns one retained in-flight victim count.
#[export]
unsafe extern "C" fn exit_oom_victim() {
    if enter(Entry::ExitVictim) {
        return;
    }
    if check_progress(Entry::ExitVictim) {
        rollback(Entry::ExitVictim);
        return;
    }
    if take_bypass() {
        complete(Entry::ExitVictim);
        return;
    }

    let current = current_task();
    task_clear_tif_memdie(current);
    if victims_dec_return() == 0 {
        victims_wake_all();
    }
    complete(Entry::ExitVictim);
}

/// # Safety
///
/// The caller coordinates the retained global OOM lifecycle.
#[export]
unsafe extern "C" fn oom_killer_enable() {
    if enter(Entry::KillerEnable) {
        return;
    }
    if check_progress(Entry::KillerEnable) {
        rollback(Entry::KillerEnable);
        return;
    }
    if take_bypass() {
        complete(Entry::KillerEnable);
        return;
    }

    killer_set_disabled(false);
    log_enabled();
    complete(Entry::KillerEnable);
}

/// # Safety
///
/// The caller must not hold the retained OOM serialization lock.
#[export]
unsafe extern "C" fn oom_killer_disable(timeout: c_long) -> bool {
    if enter(Entry::KillerDisable) {
        return false;
    }
    if oom_mutex_lock_killable() {
        return false;
    }
    if check_progress(Entry::KillerDisable) {
        oom_mutex_unlock();
        rollback(Entry::KillerDisable);
        return false;
    }
    if take_bypass() {
        oom_mutex_unlock();
        complete(Entry::KillerDisable);
        return false;
    }

    killer_set_disabled(true);
    oom_mutex_unlock();

    let result = victims_wait(timeout);
    if result <= 0 {
        killer_set_disabled(false);
        log_enabled();
        complete(Entry::KillerDisable);
        return false;
    }

    log_disabled();
    complete(Entry::KillerDisable);
    true
}

/// # Safety
///
/// `nb` must remain live while the retained OOM notifier chain owns it.
#[export]
unsafe extern "C" fn register_oom_notifier(nb: *mut Notifier) -> c_int {
    if enter(Entry::RegisterNotifier) {
        return 0;
    }
    if check_progress(Entry::RegisterNotifier) {
        rollback(Entry::RegisterNotifier);
        return 0;
    }
    if take_bypass() {
        complete(Entry::RegisterNotifier);
        return 0;
    }

    let result = register_notifier(nb);
    complete(Entry::RegisterNotifier);
    result
}

/// # Safety
///
/// `nb` must identify a live registration in the retained OOM chain.
#[export]
unsafe extern "C" fn unregister_oom_notifier(nb: *mut Notifier) -> c_int {
    if enter(Entry::UnregisterNotifier) {
        return 0;
    }
    if check_progress(Entry::UnregisterNotifier) {
        rollback(Entry::UnregisterNotifier);
        return 0;
    }
    if take_bypass() {
        complete(Entry::UnregisterNotifier);
        return 0;
    }

    let result = unregister_notifier(nb);
    complete(Entry::UnregisterNotifier);
    result
}

/// # Safety
///
/// `oc` must remain live for the complete retained OOM transition.
#[export]
unsafe extern "C" fn out_of_memory(oc: *mut Oc) -> bool {
    if enter(Entry::OutOfMemory) {
        return false;
    }
    if check_progress(Entry::OutOfMemory) {
        rollback(Entry::OutOfMemory);
        return false;
    }
    if take_bypass() {
        complete(Entry::OutOfMemory);
        return false;
    }

    let result = out_of_memory_raw(oc);
    complete(Entry::OutOfMemory);
    result
}

/// # Safety
///
/// No retained state is accessed before an injected test failure returns.
#[export]
unsafe extern "C" fn pagefault_out_of_memory() {
    if enter(Entry::Pagefault) {
        return;
    }
    if check_progress(Entry::Pagefault) {
        rollback(Entry::Pagefault);
        return;
    }
    if take_bypass() {
        complete(Entry::Pagefault);
        return;
    }

    pagefault_out_of_memory_raw();
    complete(Entry::Pagefault);
}

/// # Safety
///
/// `regs` must point to a live x86_64 syscall register frame.
#[export]
unsafe extern "C" fn __x64_sys_process_mrelease(regs: *const PtRegs) -> c_long {
    if enter(Entry::ProcessMreleaseX64) {
        return 0;
    }
    if check_progress(Entry::ProcessMreleaseX64) {
        rollback(Entry::ProcessMreleaseX64);
        return 0;
    }
    if take_bypass() {
        complete(Entry::ProcessMreleaseX64);
        return 0;
    }

    // SAFETY: The syscall dispatcher supplies a live register frame.
    let result = unsafe { process_mrelease_raw((*regs).di as c_int, (*regs).si as u32) };
    complete(Entry::ProcessMreleaseX64);
    result
}

/// Native ILP32 syscall state.
///
/// # Safety
///
/// `regs` must point to a live IA32 syscall register frame.
#[cfg(CONFIG_IA32_EMULATION)]
#[export]
unsafe extern "C" fn __ia32_sys_process_mrelease(regs: *const PtRegs) -> c_long {
    if enter(Entry::ProcessMreleaseIa32) {
        return 0;
    }
    if check_progress(Entry::ProcessMreleaseIa32) {
        rollback(Entry::ProcessMreleaseIa32);
        return 0;
    }
    if take_bypass() {
        complete(Entry::ProcessMreleaseIa32);
        return 0;
    }

    // SAFETY: The syscall dispatcher supplies a live register frame.
    let result = unsafe { process_mrelease_raw((*regs).bx as u32 as c_int, (*regs).cx as u32) };
    complete(Entry::ProcessMreleaseIa32);
    result
}

/// # Safety
///
/// `unused` is unused; this function owns the retained reaper thread loop.
#[export]
unsafe extern "C" fn rust_oom_reaper(unused: *mut c_void) -> c_int {
    let _ = unused;
    reaper_set_freezable();

    loop {
        reaper_wait();
        reaper_lock_irq();
        let task = reaper_list();
        if !task.is_null() {
            reaper_list_set(task_reaper_next(task));
        }
        reaper_unlock_irq();

        if !task.is_null() {
            reap_task_raw(task);
        }
    }
}

/// # Safety
///
/// `timer` belongs to a victim whose task reference remains queued.
#[export]
unsafe extern "C" fn rust_oom_wake_reaper(timer: *mut Timer) {
    reaper_wake(task_from_timer(timer));
}

/// # Safety
///
/// `task` and `arg` must match the retained memory-cgroup scan ABI.
#[export]
unsafe extern "C" fn rust_oom_evaluate_task(task: *mut Task, arg: *mut c_void) -> c_int {
    oom_evaluate_task_inner(task, arg.cast::<Oc>())
}

/// # Safety
///
/// `task` and `message` must match the retained memory-cgroup scan ABI.
#[export]
unsafe extern "C" fn rust_oom_kill_memcg_member(task: *mut Task, message: *mut c_void) -> c_int {
    if task_oom_score_adj(task) != score_adj_min() && !task_is_global_init(task) {
        task_get(task);
        __oom_kill_process_raw(task, message as *const c_char);
    }
    0
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_reset() {
    for count in &COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    ABORT.store(0, Ordering::Relaxed);
    BYPASS.store(0, Ordering::Relaxed);
    WORKER_ONLY.store(0, Ordering::Relaxed);
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_schedule_bypass(count: u32) {
    WORKER_ONLY.store(1, Ordering::Relaxed);
    BYPASS.store(count, Ordering::Relaxed);
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_fail_next(entry: u32) {
    WORKER_ONLY.store(0, Ordering::Relaxed);
    BYPASS.store(0, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_fail_stage(entry: u32, stage: u32) {
    WORKER_ONLY.store(0, Ordering::Relaxed);
    BYPASS.store(0, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry > TEST_ENTRY_COUNT as u32 || stage >= TEST_STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_run(entry: u32) -> i64 {
    if FAIL_ENTRY.load(Ordering::Relaxed) != entry && BYPASS.load(Ordering::Relaxed) == 0 {
        FAILURES.fetch_add(1, Ordering::Relaxed);
        return -1;
    }

    match entry {
        ENTRY_FIND_TASK_MM => {
            // SAFETY: Injection returns before the null task is read.
            unsafe {
                let _ = find_lock_task_mm(ptr::null_mut());
            }
        }
        ENTRY_BADNESS => {
            // SAFETY: Injection returns before the null candidate is read.
            unsafe {
                let _ = oom_badness(ptr::null_mut(), 0);
            }
        }
        ENTRY_EXIT_VICTIM => {
            // SAFETY: Injection returns before current state changes.
            unsafe {
                exit_oom_victim();
            }
        }
        ENTRY_KILLER_ENABLE => {
            // SAFETY: Injection returns before global state changes.
            unsafe {
                oom_killer_enable();
            }
        }
        ENTRY_KILLER_DISABLE => {
            // SAFETY: Injection releases the acquired mutex before return.
            unsafe {
                let _ = oom_killer_disable(0);
            }
        }
        ENTRY_REGISTER_NOTIFIER => {
            // SAFETY: Injection returns before notifier access.
            unsafe {
                let _ = register_oom_notifier(ptr::null_mut());
            }
        }
        ENTRY_UNREGISTER_NOTIFIER => {
            // SAFETY: Injection returns before notifier access.
            unsafe {
                let _ = unregister_oom_notifier(ptr::null_mut());
            }
        }
        ENTRY_OUT_OF_MEMORY => {
            // SAFETY: Injection returns before control access.
            unsafe {
                let _ = out_of_memory(ptr::null_mut());
            }
        }
        ENTRY_PAGEFAULT => {
            // SAFETY: Injection returns before retained state changes.
            unsafe {
                pagefault_out_of_memory();
            }
        }
        ENTRY_PROCESS_MRELEASE_X64 => {
            // SAFETY: Injection returns before register-frame access.
            unsafe {
                let _ = __x64_sys_process_mrelease(ptr::null());
            }
        }
        #[cfg(CONFIG_IA32_EMULATION)]
        ENTRY_PROCESS_MRELEASE_IA32 => {
            // SAFETY: Injection returns before register-frame access.
            unsafe {
                let _ = __ia32_sys_process_mrelease(ptr::null());
            }
        }
        _ => {
            FAILURES.fetch_add(1, Ordering::Relaxed);
            return -1;
        }
    }

    if clear_abort() {
        TEST_ABORT_RESULT
    } else {
        0
    }
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_policy() -> bool {
    let flags = VM_HUGETLB | VM_PFNMAP;
    is_unkillable(true, false)
        && is_unkillable(false, true)
        && !is_unkillable(false, false)
        && discard_score(-1000, -1000, false, false)
        && discard_score(0, -1000, true, false)
        && discard_score(0, -1000, false, true)
        && !discard_score(0, -1000, false, false)
        && signal_will_free_mem(false, true, false, false)
        && signal_will_free_mem(false, false, true, true)
        && !signal_will_free_mem(true, true, true, true)
        && sysrq_oom(-1)
        && !sysrq_oom(0)
        && should_return_no_fs(false, false)
        && !should_return_no_fs(true, false)
        && !should_return_no_fs(false, true)
        && should_panic_on_oom(2, CONSTRAINT_CPUSET, 0)
        && !should_panic_on_oom(1, CONSTRAINT_MEMCG, 0)
        && !should_panic_on_oom(2, CONSTRAINT_NONE, -1)
        && should_kill_allocating_task(false, 1, true, false, true, 0, -1000)
        && !should_kill_allocating_task(true, 1, true, false, true, 0, -1000)
        && !should_reap_vma(flags, true)
        && should_reap_vma(VM_SHARED, true)
        && !should_reap_vma(VM_SHARED, false)
        && reaper_attempt_finished(10, false)
        && !reaper_attempt_finished(11, false)
        && reaper_attempt_finished(11, true)
        && CONSTRAINT_MEMCG > CONSTRAINT_MEMORY_POLICY
}

#[cfg(CONFIG_OOM_KILL_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_oom_kill_state_test_state_clear() -> bool {
    ABORT.load(Ordering::Relaxed) == 0 && BYPASS.load(Ordering::Relaxed) == 0
}
