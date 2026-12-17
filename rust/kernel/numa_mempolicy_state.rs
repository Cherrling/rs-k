// SPDX-License-Identifier: GPL-2.0

//! Native ownership of NUMA memory-policy lookup, fallback, and rebinding.
//!
//! Rust owns task and VMA policy fallback, interleave-index adjustment,
//! task and address-space rebind sequencing, nodemask policy selection, zone
//! eligibility, OOM-domain intersection, and current-task nodemask recovery.
//! C retains task, VMA, mempolicy and nodemask layout, locks, iteration,
//! callback ABI, node distance, and bug checks.

use crate::bindings;
use crate::ffi::{c_int, c_ulong};
use core::mem::MaybeUninit;
use core::ptr;
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};
use macros::export;

type Mempolicy = bindings::mempolicy;
type Mm = bindings::mm_struct;
type Nodemask = bindings::nodemask_t;
type Task = bindings::task_struct;
type Vma = bindings::vm_area_struct;
type VmaIterator = bindings::vma_iterator;

const MODE_DEFAULT: u16 = bindings::RUST_MEMPOLICY_DEFAULT as u16;
const MODE_PREFERRED: u16 = bindings::RUST_MEMPOLICY_PREFERRED as u16;
const MODE_BIND: u16 = bindings::RUST_MEMPOLICY_BIND as u16;
const MODE_INTERLEAVE: u16 = bindings::RUST_MEMPOLICY_INTERLEAVE as u16;
const MODE_LOCAL: u16 = bindings::RUST_MEMPOLICY_LOCAL as u16;
const MODE_PREFERRED_MANY: u16 = bindings::RUST_MEMPOLICY_PREFERRED_MANY as u16;
const MODE_WEIGHTED_INTERLEAVE: u16 = bindings::RUST_MEMPOLICY_WEIGHTED_INTERLEAVE as u16;
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
const MODE_MAX: u16 = bindings::RUST_MEMPOLICY_MAX as u16;
const FLAG_STATIC_NODES: u16 = bindings::RUST_MEMPOLICY_F_STATIC_NODES as u16;
const FLAG_RELATIVE_NODES: u16 = bindings::RUST_MEMPOLICY_F_RELATIVE_NODES as u16;
const ZONE_MOVABLE: u32 = bindings::RUST_MEMPOLICY_ZONE_MOVABLE as u32;
const NUMA_NO_NODE: c_int = bindings::RUST_MEMPOLICY_NUMA_NO_NODE as c_int;

const ENTRY_GET_TASK: u32 = 1;
const ENTRY_GET_VMA_RAW: u32 = 2;
const ENTRY_GET_VMA: u32 = 3;
const ENTRY_REBIND_TASK: u32 = 4;
const ENTRY_REBIND_MM: u32 = 5;
const ENTRY_APPLY_ZONE: u32 = 6;
const ENTRY_OOM_DOMAIN: u32 = 7;
const ENTRY_INIT_NODEMASK: u32 = 8;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
const TEST_ENTRY_COUNT: usize = 8;
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
const TEST_STAGE_COUNT: usize = 4;
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
const TEST_ABORT_RESULT: i64 = -(bindings::EIO as i64);

#[repr(u32)]
#[derive(Clone, Copy)]
enum Entry {
    GetTask = ENTRY_GET_TASK,
    GetVmaRaw = ENTRY_GET_VMA_RAW,
    GetVma = ENTRY_GET_VMA,
    RebindTask = ENTRY_REBIND_TASK,
    RebindMm = ENTRY_REBIND_MM,
    ApplyZone = ENTRY_APPLY_ZONE,
    OomDomain = ENTRY_OOM_DOMAIN,
    InitNodemask = ENTRY_INIT_NODEMASK,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskPolicyChoice {
    Task,
    Preferred,
    Default,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VmaPolicyChoice {
    Callback,
    Direct,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NodemaskKind {
    Static,
    Relative,
    Remap,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RebindAction {
    Keep,
    Nodemask(NodemaskKind),
    Preferred,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InitMaskAction {
    CopyNodes,
    LocalNode,
    Invalid,
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; TEST_ENTRY_COUNT * TEST_STAGE_COUNT] =
    [const { AtomicU32::new(0) }; TEST_ENTRY_COUNT * TEST_STAGE_COUNT];
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
static ABORT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
static BYPASS: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
static WORKER_ONLY: AtomicU32 = AtomicU32::new(0);

#[inline]
fn record(entry: Entry, stage: u32) {
    #[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
    {
        let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
        COUNTS[index].fetch_add(1, Ordering::Relaxed);
    }

    #[cfg(not(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST))]
    let _ = (entry, stage);
}

#[inline]
fn fail_point(entry: Entry, stage: u32, arm_bypass: bool) -> bool {
    #[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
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

    #[cfg(not(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST))]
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
    #[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
    {
        if WORKER_ONLY.load(Ordering::Relaxed) != 0 {
            // SAFETY: This only reads a live current task name in test builds.
            if !unsafe { bindings::rust_mempolicy_state_test_current_thread() } {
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

    #[cfg(not(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST))]
    {
        false
    }
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
fn clear_abort() -> bool {
    ABORT.swap(0, Ordering::Relaxed) != 0
}

#[inline]
fn task_policy_choice(
    has_task_policy: bool,
    node_valid: bool,
    preferred_initialized: bool,
) -> TaskPolicyChoice {
    if has_task_policy {
        TaskPolicyChoice::Task
    } else if node_valid && preferred_initialized {
        TaskPolicyChoice::Preferred
    } else {
        TaskPolicyChoice::Default
    }
}

#[inline]
fn vma_policy_choice(has_callback: bool) -> VmaPolicyChoice {
    if has_callback {
        VmaPolicyChoice::Callback
    } else {
        VmaPolicyChoice::Direct
    }
}

#[inline]
fn nodemask_kind(flags: u16) -> NodemaskKind {
    if flags & FLAG_STATIC_NODES != 0 {
        NodemaskKind::Static
    } else if flags & FLAG_RELATIVE_NODES != 0 {
        NodemaskKind::Relative
    } else {
        NodemaskKind::Remap
    }
}

#[inline]
fn rebind_action(mode: u16, flags: u16) -> RebindAction {
    match mode {
        MODE_DEFAULT | MODE_LOCAL => RebindAction::Keep,
        MODE_INTERLEAVE | MODE_BIND | MODE_WEIGHTED_INTERLEAVE => {
            RebindAction::Nodemask(nodemask_kind(flags))
        }
        MODE_PREFERRED | MODE_PREFERRED_MANY => RebindAction::Preferred,
        _ => RebindAction::Keep,
    }
}

#[inline]
fn policy_zone_applies(zone: u32, policy_zone: u32, intersects_high: bool) -> bool {
    let dynamic_policy_zone = if intersects_high {
        policy_zone
    } else {
        ZONE_MOVABLE
    };
    zone >= dynamic_policy_zone
}

#[inline]
fn oom_domain_allowed(mode: u16, intersects: bool) -> bool {
    mode != MODE_BIND || intersects
}

#[inline]
fn init_mask_action(mode: u16) -> InitMaskAction {
    match mode {
        MODE_PREFERRED
        | MODE_PREFERRED_MANY
        | MODE_BIND
        | MODE_INTERLEAVE
        | MODE_WEIGHTED_INTERLEAVE => InitMaskAction::CopyNodes,
        MODE_LOCAL => InitMaskAction::LocalNode,
        _ => InitMaskAction::Invalid,
    }
}

#[inline]
fn policy_interleaves(mode: u16) -> bool {
    mode == MODE_INTERLEAVE || mode == MODE_WEIGHTED_INTERLEAVE
}

#[inline]
fn should_fallback_task(policy_is_null: bool) -> bool {
    policy_is_null
}

#[inline]
fn task_policy(task: *mut Task) -> *mut Mempolicy {
    // SAFETY: The caller supplies a live task whose policy field is read.
    unsafe { bindings::rust_helper_mempolicy_task_policy(task) }
}

#[inline]
fn current_task() -> *mut Task {
    // SAFETY: This reads the current task with retained scheduler ownership.
    unsafe { bindings::rust_helper_mempolicy_current() }
}

#[inline]
fn numa_node_id() -> c_int {
    // SAFETY: This reads the current CPU's retained NUMA node mapping.
    unsafe { bindings::rust_helper_mempolicy_numa_node_id() }
}

#[inline]
fn preferred_policy(node: c_int) -> *mut Mempolicy {
    // SAFETY: The caller supplies a valid node index.
    unsafe { bindings::rust_helper_mempolicy_preferred_policy(node) }
}

#[inline]
fn default_policy() -> *mut Mempolicy {
    // SAFETY: This returns the retained system default policy storage.
    unsafe { bindings::rust_helper_mempolicy_default_policy() }
}

#[inline]
fn policy_mode(policy: *const Mempolicy) -> u16 {
    // SAFETY: The policy remains live during this state classification.
    unsafe { bindings::rust_helper_mempolicy_mode(policy) }
}

#[inline]
fn policy_flags(policy: *const Mempolicy) -> u16 {
    // SAFETY: The policy remains live during this state classification.
    unsafe { bindings::rust_helper_mempolicy_flags(policy) }
}

#[inline]
fn store_user_nodemask(policy: *const Mempolicy) -> bool {
    // SAFETY: The policy remains live during this flag classification.
    unsafe { bindings::rust_helper_mempolicy_store_user_nodemask(policy) }
}

#[inline]
fn vma_policy(vma: *const Vma) -> *mut Mempolicy {
    // SAFETY: The caller owns the live VMA and its policy reference.
    unsafe { bindings::rust_helper_mempolicy_vma_policy(vma) }
}

#[inline]
fn vma_has_get_policy(vma: *const Vma) -> bool {
    // SAFETY: The live VMA supplies its retained vm_ops callback ABI.
    unsafe { bindings::rust_helper_mempolicy_vma_has_get_policy(vma) }
}

#[inline]
fn vma_call_get_policy(vma: *mut Vma, addr: c_ulong, ilx: *mut c_ulong) -> *mut Mempolicy {
    // SAFETY: The callback ABI is retained and ilx is a live output.
    unsafe { bindings::rust_helper_mempolicy_vma_call_get_policy(vma, addr, ilx) }
}

#[inline]
fn vma_start_pgoff(vma: *const Vma) -> c_ulong {
    // SAFETY: The live VMA supplies its retained start offset.
    unsafe { bindings::rust_helper_mempolicy_vma_start_pgoff(vma) }
}

#[inline]
fn linear_page_delta(vma: *const Vma, addr: c_ulong) -> c_ulong {
    // SAFETY: addr is inside the live VMA passed by the caller.
    unsafe { bindings::rust_helper_mempolicy_linear_page_delta(vma, addr) }
}

#[inline]
fn vma_start_write(vma: *mut Vma) {
    // SAFETY: The caller holds the retained mmap write lock.
    unsafe { bindings::rust_helper_mempolicy_vma_start_write(vma) }
}

#[inline]
fn mmap_write_lock(mm: *mut Mm) {
    // SAFETY: The caller has not acquired this mm's retained mmap write lock.
    unsafe { bindings::rust_helper_mempolicy_mmap_write_lock(mm) }
}

#[inline]
fn mmap_write_unlock(mm: *mut Mm) {
    // SAFETY: The caller acquired the matching retained mmap write lock.
    unsafe { bindings::rust_helper_mempolicy_mmap_write_unlock(mm) }
}

#[inline]
fn vma_iter_init(iter: *mut VmaIterator, mm: *mut Mm, addr: c_ulong) {
    // SAFETY: iter points to writable storage owned by this rebind walk.
    unsafe { bindings::rust_helper_mempolicy_vma_iter_init(iter, mm, addr) }
}

#[inline]
fn vma_iter_next(iter: *mut VmaIterator) -> *mut Vma {
    // SAFETY: iter was initialized for a live mm and remains exclusively used.
    unsafe { bindings::rust_helper_mempolicy_vma_iter_next(iter) }
}

#[inline]
fn task_lock(task: *mut Task) {
    // SAFETY: The caller has not acquired this task's retained alloc lock.
    unsafe { bindings::rust_helper_mempolicy_task_lock(task) }
}

#[inline]
fn task_unlock(task: *mut Task) {
    // SAFETY: The caller acquired the matching retained task alloc lock.
    unsafe { bindings::rust_helper_mempolicy_task_unlock(task) }
}

#[inline]
fn policy_nodes(policy: *mut Mempolicy) -> *mut Nodemask {
    // SAFETY: The policy remains live during its retained layout access.
    unsafe { bindings::rust_helper_mempolicy_nodes(policy) }
}

#[inline]
fn policy_user_nodes(policy: *mut Mempolicy) -> *mut Nodemask {
    // SAFETY: The policy remains live during its retained layout access.
    unsafe { bindings::rust_helper_mempolicy_user_nodes(policy) }
}

#[inline]
fn policy_cpuset_nodes(policy: *mut Mempolicy) -> *mut Nodemask {
    // SAFETY: The policy remains live during its retained layout access.
    unsafe { bindings::rust_helper_mempolicy_cpuset_nodes(policy) }
}

#[inline]
fn set_policy_nodes(policy: *mut Mempolicy, nodes: *const Nodemask) {
    // SAFETY: The policy remains live and Rust owns this field transition.
    unsafe { bindings::rust_helper_mempolicy_set_nodes(policy, nodes) }
}

#[inline]
fn set_policy_cpuset(policy: *mut Mempolicy, nodes: *const Nodemask) {
    // SAFETY: The policy remains live and Rust owns this field transition.
    unsafe { bindings::rust_helper_mempolicy_set_cpuset(policy, nodes) }
}

#[inline]
fn nodes_empty(nodes: *const Nodemask) -> bool {
    // SAFETY: nodes is a live retained nodemask.
    unsafe { bindings::rust_helper_mempolicy_nodes_empty(nodes) }
}

#[inline]
fn nodes_equal(left: *const Nodemask, right: *const Nodemask) -> bool {
    // SAFETY: Both live nodemasks use the retained layout.
    unsafe { bindings::rust_helper_mempolicy_nodes_equal(left, right) }
}

#[inline]
fn nodes_intersects(left: *const Nodemask, right: *const Nodemask) -> bool {
    // SAFETY: Both live nodemasks use the retained layout.
    unsafe { bindings::rust_helper_mempolicy_nodes_intersects(left, right) }
}

#[inline]
fn nodes_copy(dest: *mut Nodemask, src: *const Nodemask) {
    // SAFETY: dest is writable and src is a live nodemask.
    unsafe { bindings::rust_helper_mempolicy_nodes_copy(dest, src) }
}

#[inline]
fn nodes_and(dest: *mut Nodemask, left: *const Nodemask, right: *const Nodemask) {
    // SAFETY: dest is writable and both inputs are live nodemasks.
    unsafe { bindings::rust_helper_mempolicy_nodes_and(dest, left, right) }
}

#[inline]
fn nodes_remap(
    dest: *mut Nodemask,
    nodes: *const Nodemask,
    oldmask: *const Nodemask,
    newmask: *const Nodemask,
) {
    // SAFETY: dest is writable and all inputs are live nodemasks.
    unsafe {
        bindings::rust_helper_mempolicy_nodes_remap(dest, nodes, oldmask, newmask);
    }
}

#[inline]
fn relative_nodemask(dest: *mut Nodemask, user: *const Nodemask, allowed: *const Nodemask) {
    // SAFETY: dest is writable and both inputs are live nodemasks.
    unsafe {
        bindings::rust_helper_mempolicy_relative_nodemask(dest, user, allowed);
    }
}

#[inline]
fn init_nodemask_node(mask: *mut Nodemask, node: c_int) {
    // SAFETY: mask is writable and node is the retained current node.
    unsafe { bindings::rust_helper_mempolicy_init_nodemask_node(mask, node) }
}

#[inline]
fn high_memory_nodes() -> *const Nodemask {
    // SAFETY: This returns the retained global high-memory node state.
    unsafe { bindings::rust_helper_mempolicy_high_memory_nodes() }
}

#[inline]
fn policy_zone() -> u32 {
    // SAFETY: This reads the retained global policy zone.
    unsafe { bindings::rust_helper_mempolicy_policy_zone() }
}

#[inline]
fn bug_on_zone_movable(zone: u32) {
    // SAFETY: This runs the retained invariant check for the policy zone.
    unsafe { bindings::rust_helper_mempolicy_bug_on_zone_movable(zone) }
}

#[inline]
fn policy_bug() {
    // SAFETY: This runs the retained invariant check for an invalid mode.
    unsafe { bindings::rust_helper_mempolicy_bug() }
}

fn get_task_policy_raw(task: *mut Task) -> *mut Mempolicy {
    let task_policy = task_policy(task);
    if !task_policy.is_null() {
        return task_policy;
    }

    let node = numa_node_id();
    if node != NUMA_NO_NODE {
        let preferred = preferred_policy(node);
        let initialized = policy_mode(preferred) != 0;
        if task_policy_choice(false, true, initialized) == TaskPolicyChoice::Preferred {
            return preferred;
        }
    }
    default_policy()
}

fn get_vma_policy_raw(vma: *mut Vma, addr: c_ulong, ilx: *mut c_ulong) -> *mut Mempolicy {
    // SAFETY: The caller supplies the retained ilx output pointer.
    unsafe {
        ptr::write(ilx, 0);
    }
    match vma_policy_choice(vma_has_get_policy(vma)) {
        VmaPolicyChoice::Callback => vma_call_get_policy(vma, addr, ilx),
        VmaPolicyChoice::Direct => vma_policy(vma),
    }
}

fn get_effective_vma_policy_raw(
    vma: *mut Vma,
    addr: c_ulong,
    order: c_int,
    ilx: *mut c_ulong,
) -> *mut Mempolicy {
    let mut policy = get_vma_policy_raw(vma, addr, ilx);
    if should_fallback_task(policy.is_null()) {
        policy = get_task_policy_raw(current_task());
    }
    if policy_interleaves(policy_mode(policy)) {
        let shift = order as u32;
        let start = vma_start_pgoff(vma) >> shift;
        let delta = linear_page_delta(vma, addr) >> shift;
        // SAFETY: The caller supplies the live retained ilx output pointer.
        unsafe {
            let index = ptr::read(ilx);
            ptr::write(ilx, index.wrapping_add(start).wrapping_add(delta));
        }
    }
    policy
}

fn rebind_policy_raw(policy: *mut Mempolicy, newmask: *const Nodemask) {
    if policy.is_null() || policy_mode(policy) == MODE_LOCAL {
        return;
    }
    if !store_user_nodemask(policy) && nodes_equal(policy_cpuset_nodes(policy), newmask) {
        return;
    }

    match rebind_action(policy_mode(policy), policy_flags(policy)) {
        RebindAction::Keep => {}
        RebindAction::Preferred => set_policy_cpuset(policy, newmask),
        RebindAction::Nodemask(kind) => {
            let mut tmp = core::mem::MaybeUninit::<Nodemask>::uninit();
            match kind {
                NodemaskKind::Static => {
                    nodes_and(tmp.as_mut_ptr(), policy_user_nodes(policy), newmask);
                }
                NodemaskKind::Relative => {
                    relative_nodemask(tmp.as_mut_ptr(), policy_user_nodes(policy), newmask);
                }
                NodemaskKind::Remap => {
                    nodes_remap(
                        tmp.as_mut_ptr(),
                        policy_nodes(policy),
                        policy_cpuset_nodes(policy),
                        newmask,
                    );
                    set_policy_cpuset(policy, newmask);
                }
            }

            if nodes_empty(tmp.as_ptr()) {
                nodes_copy(tmp.as_mut_ptr(), newmask);
            }
            set_policy_nodes(policy, tmp.as_ptr());
        }
    }
}

fn rebind_task_raw(task: *mut Task, newmask: *const Nodemask) {
    rebind_policy_raw(task_policy(task), newmask);
}

fn rebind_mm_raw(mm: *mut Mm, newmask: *const Nodemask) {
    mmap_write_lock(mm);
    let mut iter = MaybeUninit::<VmaIterator>::uninit();
    vma_iter_init(iter.as_mut_ptr(), mm, 0);

    loop {
        let vma = vma_iter_next(iter.as_mut_ptr());
        if vma.is_null() {
            break;
        }
        vma_start_write(vma);
        rebind_policy_raw(vma_policy(vma), newmask);
    }

    mmap_write_unlock(mm);
}

fn apply_policy_zone_raw(policy: *mut Mempolicy, zone: u32) -> bool {
    let dynamic_policy_zone = policy_zone();
    bug_on_zone_movable(dynamic_policy_zone);
    let intersects_high = nodes_intersects(policy_nodes(policy), high_memory_nodes());
    policy_zone_applies(zone, dynamic_policy_zone, intersects_high)
}

fn mempolicy_in_oom_domain_raw(task: *mut Task, mask: *const Nodemask) -> bool {
    if mask.is_null() {
        return true;
    }

    task_lock(task);
    let policy = task_policy(task);
    let result = if policy.is_null() {
        true
    } else {
        let mode = policy_mode(policy);
        let intersects = mode == MODE_BIND && nodes_intersects(policy_nodes(policy), mask);
        oom_domain_allowed(mode, intersects)
    };
    task_unlock(task);
    result
}

fn init_nodemask_raw(mask: *mut Nodemask) -> bool {
    let current = current_task();
    if mask.is_null() || task_policy(current).is_null() {
        return false;
    }

    task_lock(current);
    let policy = task_policy(current);
    match init_mask_action(policy_mode(policy)) {
        InitMaskAction::CopyNodes => nodes_copy(mask, policy_nodes(policy)),
        InitMaskAction::LocalNode => init_nodemask_node(mask, numa_node_id()),
        InitMaskAction::Invalid => policy_bug(),
    }
    task_unlock(current);
    true
}

/// # Safety
///
/// `policy` and `newmask` must remain live through the retained rebind.
#[export]
unsafe extern "C" fn rust_mempolicy_rebind_policy(
    policy: *mut Mempolicy,
    newmask: *const Nodemask,
) {
    rebind_policy_raw(policy, newmask);
}

/// # Safety
///
/// `task` must remain live while its retained policy reference is read.
#[export]
unsafe extern "C" fn get_task_policy(task: *mut Task) -> *mut Mempolicy {
    if enter(Entry::GetTask) {
        return ptr::null_mut();
    }
    if check_progress(Entry::GetTask) {
        rollback(Entry::GetTask);
        return ptr::null_mut();
    }
    if take_bypass() {
        complete(Entry::GetTask);
        return ptr::null_mut();
    }

    let result = get_task_policy_raw(task);
    complete(Entry::GetTask);
    result
}

/// # Safety
///
/// `vma`, `addr`, and `ilx` must match the live VMA lookup and output.
#[export]
unsafe extern "C" fn __get_vma_policy(
    vma: *mut Vma,
    addr: c_ulong,
    ilx: *mut c_ulong,
) -> *mut Mempolicy {
    if enter(Entry::GetVmaRaw) {
        return ptr::null_mut();
    }
    if check_progress(Entry::GetVmaRaw) {
        rollback(Entry::GetVmaRaw);
        return ptr::null_mut();
    }
    if take_bypass() {
        complete(Entry::GetVmaRaw);
        return ptr::null_mut();
    }

    let result = get_vma_policy_raw(vma, addr, ilx);
    complete(Entry::GetVmaRaw);
    result
}

/// # Safety
///
/// `vma`, `addr`, `order`, and `ilx` must match the live VMA lookup.
#[export]
unsafe extern "C" fn get_vma_policy(
    vma: *mut Vma,
    addr: c_ulong,
    order: c_int,
    ilx: *mut c_ulong,
) -> *mut Mempolicy {
    if enter(Entry::GetVma) {
        return ptr::null_mut();
    }
    if check_progress(Entry::GetVma) {
        rollback(Entry::GetVma);
        return ptr::null_mut();
    }
    if take_bypass() {
        complete(Entry::GetVma);
        return ptr::null_mut();
    }

    let result = get_effective_vma_policy_raw(vma, addr, order, ilx);
    complete(Entry::GetVma);
    result
}

/// # Safety
///
/// `task` and `newmask` must remain live while the policy is rebound.
#[export]
unsafe extern "C" fn mpol_rebind_task(task: *mut Task, newmask: *const Nodemask) {
    if enter(Entry::RebindTask) {
        return;
    }
    if check_progress(Entry::RebindTask) {
        rollback(Entry::RebindTask);
        return;
    }
    if take_bypass() {
        complete(Entry::RebindTask);
        return;
    }

    rebind_task_raw(task, newmask);
    complete(Entry::RebindTask);
}

/// # Safety
///
/// `mm` and `newmask` must remain live while all VMA policies are rebound.
#[export]
unsafe extern "C" fn mpol_rebind_mm(mm: *mut Mm, newmask: *mut Nodemask) {
    if enter(Entry::RebindMm) {
        return;
    }
    if check_progress(Entry::RebindMm) {
        rollback(Entry::RebindMm);
        return;
    }
    if take_bypass() {
        complete(Entry::RebindMm);
        return;
    }

    rebind_mm_raw(mm, newmask);
    complete(Entry::RebindMm);
}

/// # Safety
///
/// `policy` must remain live and `zone` must be a valid zone type.
#[export]
unsafe extern "C" fn apply_policy_zone(policy: *mut Mempolicy, zone: u32) -> bool {
    if enter(Entry::ApplyZone) {
        return false;
    }
    if check_progress(Entry::ApplyZone) {
        rollback(Entry::ApplyZone);
        return false;
    }
    if take_bypass() {
        complete(Entry::ApplyZone);
        return false;
    }

    let result = apply_policy_zone_raw(policy, zone);
    complete(Entry::ApplyZone);
    result
}

/// # Safety
///
/// `task` and `mask` must remain live through the retained task-lock lookup.
#[export]
unsafe extern "C" fn mempolicy_in_oom_domain(task: *mut Task, mask: *const Nodemask) -> bool {
    if enter(Entry::OomDomain) {
        return false;
    }
    if check_progress(Entry::OomDomain) {
        rollback(Entry::OomDomain);
        return false;
    }
    if take_bypass() {
        complete(Entry::OomDomain);
        return false;
    }

    let result = mempolicy_in_oom_domain_raw(task, mask);
    complete(Entry::OomDomain);
    result
}

/// # Safety
///
/// `mask` must be writable and the current task policy must remain live.
#[export]
unsafe extern "C" fn init_nodemask_of_mempolicy(mask: *mut Nodemask) -> bool {
    if enter(Entry::InitNodemask) {
        return false;
    }
    if check_progress(Entry::InitNodemask) {
        rollback(Entry::InitNodemask);
        return false;
    }
    if take_bypass() {
        complete(Entry::InitNodemask);
        return false;
    }

    let result = init_nodemask_raw(mask);
    complete(Entry::InitNodemask);
    result
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_reset() {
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

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_schedule_bypass(count: u32) {
    WORKER_ONLY.store(1, Ordering::Relaxed);
    BYPASS.store(count, Ordering::Relaxed);
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_fail_next(entry: u32) {
    WORKER_ONLY.store(0, Ordering::Relaxed);
    BYPASS.store(0, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(STAGE_ENTRY, Ordering::Relaxed);
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_fail_stage(entry: u32, stage: u32) {
    WORKER_ONLY.store(0, Ordering::Relaxed);
    BYPASS.store(0, Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_failures() -> u32 {
    FAILURES.load(Ordering::Relaxed)
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_count(entry: u32, stage: u32) -> u32 {
    if entry == 0 || entry > TEST_ENTRY_COUNT as u32 || stage >= TEST_STAGE_COUNT as u32 {
        return 0;
    }
    let index = (entry as usize - 1) * TEST_STAGE_COUNT + stage as usize;
    COUNTS[index].load(Ordering::Relaxed)
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_run(entry: u32) -> i64 {
    if FAIL_ENTRY.load(Ordering::Relaxed) != entry && BYPASS.load(Ordering::Relaxed) == 0 {
        FAILURES.fetch_add(1, Ordering::Relaxed);
        return -1;
    }

    match entry {
        ENTRY_GET_TASK => {
            // SAFETY: Failure injection returns before the task lookup.
            unsafe {
                let _ = get_task_policy(ptr::null_mut());
            }
        }
        ENTRY_GET_VMA_RAW => {
            // SAFETY: Failure injection returns before the VMA lookup.
            unsafe {
                let _ = __get_vma_policy(ptr::null_mut(), 0, ptr::null_mut());
            }
        }
        ENTRY_GET_VMA => {
            // SAFETY: Failure injection returns before the VMA lookup.
            unsafe {
                let _ = get_vma_policy(ptr::null_mut(), 0, 0, ptr::null_mut());
            }
        }
        ENTRY_REBIND_TASK => {
            // SAFETY: Failure injection returns before the task lookup.
            unsafe {
                mpol_rebind_task(ptr::null_mut(), ptr::null());
            }
        }
        ENTRY_REBIND_MM => {
            // SAFETY: Failure injection returns before the mmap lock.
            unsafe {
                mpol_rebind_mm(ptr::null_mut(), ptr::null_mut());
            }
        }
        ENTRY_APPLY_ZONE => {
            // SAFETY: Failure injection returns before the policy lookup.
            unsafe {
                let _ = apply_policy_zone(ptr::null_mut(), 0);
            }
        }
        ENTRY_OOM_DOMAIN => {
            // SAFETY: Failure injection returns before the task lock.
            unsafe {
                let _ = mempolicy_in_oom_domain(ptr::null_mut(), ptr::null());
            }
        }
        ENTRY_INIT_NODEMASK => {
            // SAFETY: Failure injection returns before the current lookup.
            unsafe {
                let _ = init_nodemask_of_mempolicy(ptr::null_mut());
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

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_policy() -> bool {
    let flags_both = FLAG_STATIC_NODES | FLAG_RELATIVE_NODES;
    !high_memory_nodes().is_null()
        && policy_zone() != ZONE_MOVABLE
        && MODE_MAX > MODE_LOCAL
        && task_policy_choice(true, false, false) == TaskPolicyChoice::Task
        && task_policy_choice(false, true, true) == TaskPolicyChoice::Preferred
        && task_policy_choice(false, true, false) == TaskPolicyChoice::Default
        && vma_policy_choice(true) == VmaPolicyChoice::Callback
        && vma_policy_choice(false) == VmaPolicyChoice::Direct
        && should_fallback_task(true)
        && !should_fallback_task(false)
        && nodemask_kind(flags_both) == NodemaskKind::Static
        && nodemask_kind(FLAG_RELATIVE_NODES) == NodemaskKind::Relative
        && nodemask_kind(0) == NodemaskKind::Remap
        && rebind_action(MODE_BIND, flags_both) == RebindAction::Nodemask(NodemaskKind::Static)
        && rebind_action(MODE_INTERLEAVE, 0) == RebindAction::Nodemask(NodemaskKind::Remap)
        && rebind_action(MODE_PREFERRED, 0) == RebindAction::Preferred
        && rebind_action(MODE_LOCAL, flags_both) == RebindAction::Keep
        && policy_zone_applies(ZONE_MOVABLE, ZONE_MOVABLE, true)
        && policy_zone_applies(ZONE_MOVABLE, 0, false)
        && !policy_zone_applies(0, ZONE_MOVABLE, false)
        && !oom_domain_allowed(MODE_BIND, false)
        && oom_domain_allowed(MODE_BIND, true)
        && oom_domain_allowed(MODE_INTERLEAVE, false)
        && init_mask_action(MODE_BIND) == InitMaskAction::CopyNodes
        && init_mask_action(MODE_LOCAL) == InitMaskAction::LocalNode
        && init_mask_action(MODE_DEFAULT) == InitMaskAction::Invalid
        && policy_interleaves(MODE_INTERLEAVE)
        && policy_interleaves(MODE_WEIGHTED_INTERLEAVE)
        && !policy_interleaves(MODE_BIND)
}

#[cfg(CONFIG_NUMA_MEMPOLICY_STATE_KUNIT_TEST)]
#[export]
extern "C" fn rust_mempolicy_state_test_state_clear() -> bool {
    ABORT.load(Ordering::Relaxed) == 0 && BYPASS.load(Ordering::Relaxed) == 0
}
