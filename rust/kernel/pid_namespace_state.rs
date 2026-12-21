// SPDX-License-Identifier: GPL-2.0-only

//! Native PID namespace lifecycle state.
//!
//! Rust directly defines namespace creation, deferred work destruction,
//! copy and reference release, process shutdown, reboot control, ancestry
//! checks, and the PID namespace proc callbacks. Rust owns admission,
//! rollback, chain release, visibility, and completion ordering.

use crate::bindings;
use crate::error::Error;
use crate::ffi::{c_int, c_long};
use core::{mem::offset_of, ptr};
use macros::export;

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type NsCommon = bindings::ns_common;
type Nsset = bindings::nsset;
type PidNamespace = bindings::pid_namespace;
type RcuHead = bindings::callback_head;
type Task = bindings::task_struct;
type Ucounts = bindings::ucounts;
type UserNamespace = bindings::user_namespace;
type Work = bindings::work_struct;

const ENTRY_CREATE_NAMESPACE: u32 = 1;
const ENTRY_DELAYED_FREE: u32 = 2;
const ENTRY_DESTROY_NAMESPACE: u32 = 3;
const ENTRY_DESTROY_WORK: u32 = 4;
const ENTRY_COPY: u32 = 5;
const ENTRY_PUT: u32 = 6;
const ENTRY_ZAP: u32 = 7;
const ENTRY_REBOOT: u32 = 8;
const ENTRY_PROCESS_GET: u32 = 9;
const ENTRY_CHILDREN_GET: u32 = 10;
const ENTRY_PROC_PUT: u32 = 11;
const ENTRY_ANCESTOR: u32 = 12;
const ENTRY_INSTALL: u32 = 13;
const ENTRY_PARENT: u32 = 14;
const ENTRY_OWNER: u32 = 15;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
const COPY_SAME: u32 = 1;
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
const COPY_REJECT: u32 = 2;
const COPY_CREATE: u32 = 3;

const INSTALL_BAD_NEW_CAP: u32 = 1;
const INSTALL_BAD_CRED_CAP: u32 = 2;
const INSTALL_BAD_ANCESTOR: u32 = 3;
const INSTALL_OK: u32 = 4;

const REBOOT_NOOP: u32 = 0;
const REBOOT_RESTART: u32 = 1;
const REBOOT_HALT: u32 = 2;
const REBOOT_INVALID: u32 = 3;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    CreateNamespace = ENTRY_CREATE_NAMESPACE,
    DelayedFree = ENTRY_DELAYED_FREE,
    DestroyNamespace = ENTRY_DESTROY_NAMESPACE,
    DestroyWork = ENTRY_DESTROY_WORK,
    Copy = ENTRY_COPY,
    Put = ENTRY_PUT,
    Zap = ENTRY_ZAP,
    Reboot = ENTRY_REBOOT,
    ProcessGet = ENTRY_PROCESS_GET,
    ChildrenGet = ENTRY_CHILDREN_GET,
    ProcPut = ENTRY_PROC_PUT,
    Ancestor = ENTRY_ANCESTOR,
    Install = ENTRY_INSTALL,
    Parent = ENTRY_PARENT,
    Owner = ENTRY_OWNER,
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(entry: u32) -> Option<Self> {
        match entry {
            ENTRY_CREATE_NAMESPACE => Some(Self::CreateNamespace),
            ENTRY_DELAYED_FREE => Some(Self::DelayedFree),
            ENTRY_DESTROY_NAMESPACE => Some(Self::DestroyNamespace),
            ENTRY_DESTROY_WORK => Some(Self::DestroyWork),
            ENTRY_COPY => Some(Self::Copy),
            ENTRY_PUT => Some(Self::Put),
            ENTRY_ZAP => Some(Self::Zap),
            ENTRY_REBOOT => Some(Self::Reboot),
            ENTRY_PROCESS_GET => Some(Self::ProcessGet),
            ENTRY_CHILDREN_GET => Some(Self::ChildrenGet),
            ENTRY_PROC_PUT => Some(Self::ProcPut),
            ENTRY_ANCESTOR => Some(Self::Ancestor),
            ENTRY_INSTALL => Some(Self::Install),
            ENTRY_PARENT => Some(Self::Parent),
            ENTRY_OWNER => Some(Self::Owner),
            _ => None,
        }
    }

    const fn index(self) -> usize {
        self as usize - 1
    }
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 15;
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static DESTROYED: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: This test helper returns the current task address without
    // dereferencing it.
    unsafe { bindings::rust_helper_pid_namespace_current() as usize }
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return;
    }
    let index = entry.index() * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST))]
fn fail_point(_entry: Entry, _stage: u32) -> bool {
    false
}

fn injected_error() -> c_int {
    -(bindings::ENOMEM as c_int)
}

fn error_ptr<T>(error: c_int) -> *mut T {
    Error::from_errno(error).to_ptr()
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

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
fn copy_plan(flags: u64, active_matches: bool) -> u32 {
    if flags & u64::from(bindings::CLONE_NEWPID) == 0 {
        COPY_SAME
    } else if active_matches {
        COPY_CREATE
    } else {
        COPY_REJECT
    }
}

fn install_plan(new_capable: bool, cred_capable: bool, ancestor: bool) -> u32 {
    if !new_capable {
        INSTALL_BAD_NEW_CAP
    } else if !cred_capable {
        INSTALL_BAD_CRED_CAP
    } else if !ancestor {
        INSTALL_BAD_ANCESTOR
    } else {
        INSTALL_OK
    }
}

fn reboot_plan(is_init: bool, cmd: c_int) -> u32 {
    if is_init {
        return REBOOT_NOOP;
    }

    match cmd as u32 {
        bindings::RUST_PID_NAMESPACE_REBOOT_RESTART
        | bindings::RUST_PID_NAMESPACE_REBOOT_RESTART2 => REBOOT_RESTART,
        bindings::RUST_PID_NAMESPACE_REBOOT_HALT
        | bindings::RUST_PID_NAMESPACE_REBOOT_POWER_OFF => REBOOT_HALT,
        _ => REBOOT_INVALID,
    }
}

/// Converts an `ns_common` pointer back to its containing PID namespace.
///
/// # Safety
///
/// `common` must point to the embedded `ns` field of a live PID namespace.
unsafe fn to_pid_namespace(common: *mut NsCommon) -> *mut PidNamespace {
    // SAFETY: The caller guarantees the embedded field relationship.
    unsafe {
        common
            .cast::<u8>()
            .sub(offset_of!(PidNamespace, ns))
            .cast::<PidNamespace>()
    }
}

/// Rolls back a partially created PID namespace.
///
/// # Safety
///
/// `ns` and `ucounts` must be in the selected creation stages.
unsafe fn abort_creation(ns: *mut PidNamespace, ucounts: *mut Ucounts, common_initialized: bool) {
    if !ns.is_null() {
        if common_initialized {
            // SAFETY: Common namespace initialization completed for `ns`.
            unsafe { bindings::rust_helper_pid_namespace_common_free(ns) };
        }
        // SAFETY: `ns` owns one initialized IDR.
        unsafe { bindings::rust_helper_pid_namespace_idr_destroy(ns) };
        // SAFETY: `ns` came from the PID namespace cache.
        unsafe { bindings::rust_helper_pid_namespace_cache_free(ns) };
    }
    if !ucounts.is_null() {
        // SAFETY: Creation acquired one PID namespace ucount reference.
        unsafe { bindings::rust_helper_pid_namespace_dec_ucount(ucounts) };
    }
}

/// Creates one PID namespace and publishes its initial state.
///
/// # Safety
///
/// `user_ns` and `parent_pid_ns` must be live when creation advances past
/// admission.
#[export]
unsafe extern "C" fn create_pid_namespace(
    user_ns: *mut UserNamespace,
    parent_pid_ns: *mut PidNamespace,
) -> *mut PidNamespace {
    let entry = Entry::CreateNamespace;
    if !admit(entry) {
        return error_ptr(injected_error());
    }
    if user_ns.is_null() || parent_pid_ns.is_null() {
        rollback(entry);
        return error_ptr(-(bindings::EINVAL as c_int));
    }

    // SAFETY: Admission guarantees both namespace pointers are live.
    let (parent_user_ns, level) = unsafe {
        let parent = &*parent_pid_ns;
        (parent.user_ns, parent.level + 1)
    };
    // SAFETY: Both user namespace pointers are live during validation.
    if !unsafe { bindings::rust_helper_pid_namespace_in_userns(parent_user_ns, user_ns) } {
        rollback(entry);
        return error_ptr(-(bindings::EINVAL as c_int));
    }
    if level > bindings::MAX_PID_NS_LEVEL {
        rollback(entry);
        return error_ptr(-(bindings::ENOSPC as c_int));
    }

    // SAFETY: The user namespace is live.
    let ucounts = unsafe { bindings::rust_helper_pid_namespace_inc_ucount(user_ns) };
    if !progress(entry) {
        if !ucounts.is_null() {
            // SAFETY: This balances the ucount reference acquired above.
            unsafe { bindings::rust_helper_pid_namespace_dec_ucount(ucounts) };
        }
        return error_ptr(injected_error());
    }
    if ucounts.is_null() {
        rollback(entry);
        return error_ptr(-(bindings::ENOSPC as c_int));
    }

    // SAFETY: The PID namespace cache is initialized.
    let ns = unsafe { bindings::rust_helper_pid_namespace_alloc() };
    if ns.is_null() {
        rollback(entry);
        // SAFETY: This balances the ucount reference acquired above.
        unsafe { bindings::rust_helper_pid_namespace_dec_ucount(ucounts) };
        return error_ptr(-(bindings::ENOMEM as c_int));
    }

    // SAFETY: `ns` is a newly allocated PID namespace.
    unsafe { bindings::rust_helper_pid_namespace_idr_init(ns) };

    // SAFETY: The PID namespace cache is initialized for this level.
    let cache = unsafe { bindings::rust_helper_pid_namespace_create_cache(level) };
    if cache.is_null() {
        rollback(entry);
        // SAFETY: `ns` owns an initialized IDR and an acquired ucount.
        unsafe { abort_creation(ns, ucounts, false) };
        return error_ptr(-(bindings::ENOMEM as c_int));
    }

    // SAFETY: `ns` is a newly allocated PID namespace.
    unsafe { (*ns).pid_cachep = cache };

    // SAFETY: The common namespace fields are initialized and valid.
    let common_error = unsafe { bindings::rust_helper_pid_namespace_common_init(ns) };
    if common_error != 0 {
        rollback(entry);
        // SAFETY: Common initialization failed; `ns` still owns its IDR.
        unsafe { abort_creation(ns, ucounts, false) };
        return error_ptr(common_error);
    }

    // SAFETY: Common initialization completed for `ns`.
    unsafe { bindings::rust_helper_pid_namespace_set_default_pid_max(ns) };

    // SAFETY: The namespace is ready to register its sysctl table.
    let sysctl_error = unsafe { bindings::rust_helper_pid_namespace_register_sysctls(ns) };
    if sysctl_error != 0 {
        rollback(entry);
        // SAFETY: Common initialization completed and no refs were published.
        unsafe { abort_creation(ns, ucounts, true) };
        return error_ptr(sysctl_error);
    }

    // SAFETY: `ns` is live and not yet published to namespace trees.
    unsafe {
        let parent = bindings::rust_helper_pid_namespace_get_ref(parent_pid_ns);
        let owner = bindings::rust_helper_pid_namespace_get_user_ns(user_ns);
        (*ns).level = level;
        (*ns).parent = parent;
        (*ns).user_ns = owner;
        (*ns).ucounts = ucounts;
        (*ns).pid_allocated = bindings::PIDNS_ADDING;
        bindings::rust_helper_pid_namespace_init_work(ns, Some(destroy_pid_namespace_work));
    }

    // SAFETY: The parent and child layouts are initialized.
    unsafe {
        bindings::rust_helper_pid_namespace_inherit_memfd_scope(parent_pid_ns, ns);
        bindings::rust_helper_pid_namespace_tree_add(ns);
    }

    complete(entry);
    ns
}

/// Frees the delayed PIDs namespace allocation after one RCU grace period.
///
/// # Safety
///
/// `head` must be embedded in a PID namespace removed from all trees when
/// the function advances past admission.
#[export]
unsafe extern "C" fn delayed_free_pidns(head: *mut RcuHead) {
    let entry = Entry::DelayedFree;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if head.is_null() {
        rollback(entry);
        return;
    }

    // SAFETY: `head` is the embedded RCU head of the destroyed namespace.
    let ns = unsafe { bindings::rust_helper_pid_namespace_from_rcu(head) };
    if ns.is_null() {
        rollback(entry);
        return;
    }

    // SAFETY: `ns` is live while its deferred release runs.
    let (ucounts, user_ns) = unsafe { ((*ns).ucounts, (*ns).user_ns) };
    if !ucounts.is_null() {
        // SAFETY: The namespace owns one PID namespace ucount reference.
        unsafe { bindings::rust_helper_pid_namespace_dec_ucount(ucounts) };
    }
    if !user_ns.is_null() {
        // SAFETY: The namespace owns one user namespace reference.
        unsafe { bindings::rust_helper_pid_namespace_put_user_ns(user_ns) };
    }

    // SAFETY: The namespace owns the cache allocation being released.
    unsafe { bindings::rust_helper_pid_namespace_cache_free(ns) };
    complete(entry);
    #[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
    DESTROYED.fetch_add(1, Ordering::Release);
}

/// Destroys one unreferenced PID namespace and queues its RCU release.
///
/// # Safety
///
/// `ns` must have no remaining ordinary references when the function
/// advances past admission.
#[export]
unsafe extern "C" fn destroy_pid_namespace(ns: *mut PidNamespace) {
    let entry = Entry::DestroyNamespace;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if ns.is_null() {
        rollback(entry);
        return;
    }

    // SAFETY: `ns` is unreferenced and ready to leave all namespace trees.
    unsafe {
        bindings::rust_helper_pid_namespace_tree_remove(ns);
        bindings::rust_helper_pid_namespace_unregister_sysctls(ns);
        bindings::rust_helper_pid_namespace_common_free(ns);
        bindings::rust_helper_pid_namespace_idr_destroy(ns);
        bindings::rust_helper_pid_namespace_call_rcu(ns, Some(delayed_free_pidns));
    }
    complete(entry);
}

/// Releases a chain of final-reference PID namespaces.
///
/// # Safety
///
/// `work` must be the embedded work item of a dead PID namespace.
#[export]
unsafe extern "C" fn destroy_pid_namespace_work(work: *mut Work) {
    let entry = Entry::DestroyWork;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if work.is_null() {
        rollback(entry);
        return;
    }

    // SAFETY: `work` is the embedded work item of a dead namespace.
    let mut ns = unsafe { bindings::rust_helper_pid_namespace_from_work(work) };
    if ns.is_null() {
        rollback(entry);
        return;
    }

    loop {
        // SAFETY: The namespace is dead and its layout remains live.
        let parent = unsafe { (*ns).parent };
        // SAFETY: This namespace owns the final ordinary reference.
        unsafe { destroy_pid_namespace(ns) };

        // SAFETY: `parent` is either live or NULL, which the helper accepts.
        if unsafe { bindings::rust_helper_pid_namespace_is_init(parent) } {
            break;
        }
        // SAFETY: `parent` is either live or NULL; the helper accepts NULL.
        if !unsafe { bindings::rust_helper_pid_namespace_ref_put(parent) } {
            break;
        }
        ns = parent;
    }
    complete(Entry::DestroyWork);
}

/// Copies or reuses one PID namespace for a namespace proxy.
///
/// # Safety
///
/// `user_ns` and `old_ns` must be live when the function advances past
/// admission.
#[export]
unsafe extern "C" fn copy_pid_ns(
    flags: u64,
    user_ns: *mut UserNamespace,
    old_ns: *mut PidNamespace,
) -> *mut PidNamespace {
    let entry = Entry::Copy;
    if !admit(entry) || !progress(entry) {
        return error_ptr(injected_error());
    }

    if flags & u64::from(bindings::CLONE_NEWPID) == 0 {
        // SAFETY: The caller supplies a live old namespace.
        let ns = unsafe { bindings::rust_helper_pid_namespace_get_ref(old_ns) };
        complete(entry);
        return ns;
    }

    // SAFETY: The current task is live.
    let active = unsafe { bindings::rust_helper_pid_namespace_current_active() };
    if active != old_ns {
        rollback(entry);
        return error_ptr(-(bindings::EINVAL as c_int));
    }

    // SAFETY: Admission checks and live pointers satisfy creation contracts.
    let ns = unsafe { create_pid_namespace(user_ns, old_ns) };
    complete(entry);
    ns
}

/// Releases one PID namespace reference.
///
/// # Safety
///
/// A non-NULL `ns` must own one ordinary reference.
#[export]
unsafe extern "C" fn put_pid_ns(ns: *mut PidNamespace) {
    let entry = Entry::Put;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if ns.is_null() {
        complete(entry);
        return;
    }

    // SAFETY: The caller owns the reference being released.
    if unsafe { bindings::rust_helper_pid_namespace_ref_put(ns) } {
        // SAFETY: This is the final reference and the work item is armed.
        unsafe { bindings::rust_helper_pid_namespace_schedule_destroy(ns) };
    }
    complete(entry);
}

/// Kills and waits for all remaining processes in an exiting namespace.
///
/// # Safety
///
/// `pid_ns` must be the active PID namespace of the exiting group leader.
#[export]
unsafe extern "C" fn zap_pid_ns_processes(pid_ns: *mut PidNamespace) {
    let entry = Entry::Zap;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if pid_ns.is_null() {
        rollback(entry);
        return;
    }

    // SAFETY: Disabling allocation is a retained atomic counter transition.
    unsafe { bindings::disable_pid_allocation(pid_ns) };
    // SAFETY: The current task owns one live signal handler structure.
    unsafe { bindings::rust_helper_pid_namespace_ignore_sigchld() };

    // SAFETY: These locks protect PID task links and namespace IDR traversal.
    unsafe {
        bindings::rust_helper_pid_namespace_rcu_read_lock();
        bindings::rust_helper_pid_namespace_tasklist_read_lock();
    }

    let mut nr: c_int = 2;
    loop {
        // SAFETY: The namespace IDR and its cursor are live under the locks.
        let pid = unsafe { bindings::rust_helper_pid_namespace_idr_next(pid_ns, &mut nr) };
        if pid.is_null() {
            break;
        }
        // SAFETY: `pid` is a live IDR entry under the held locks.
        let task = unsafe { bindings::rust_helper_pid_namespace_pid_task(pid) };
        if !task.is_null() {
            // SAFETY: `task` is a live task pointer returned under the held
            // locks.
            if !unsafe { bindings::rust_helper_pid_namespace_fatal_signal_pending(task) } {
                // SAFETY: `task` is live and lacks a fatal pending signal.
                unsafe { bindings::rust_helper_pid_namespace_group_kill(task) };
            }
        }
    }

    // SAFETY: These balance the read locks acquired above.
    unsafe {
        bindings::rust_helper_pid_namespace_tasklist_read_unlock();
        bindings::rust_helper_pid_namespace_rcu_read_unlock();
    }

    // SAFETY: The return value restores the current task flags below.
    let saved_flags = unsafe { bindings::rust_helper_pid_namespace_no_notify_save() };
    loop {
        // SAFETY: The current task is live.
        unsafe { bindings::rust_helper_pid_namespace_clear_sigpending() };
        // SAFETY: This waits for the active namespace's children to reap.
        let rc = unsafe { bindings::rust_helper_pid_namespace_reap_one() };
        if rc == -(bindings::ECHILD as c_long) {
            break;
        }
    }
    // SAFETY: This restores the state saved before the reaping loop.
    unsafe { bindings::rust_helper_pid_namespace_no_notify_restore(saved_flags) };

    // SAFETY: The current task is live.
    let me = unsafe { bindings::rust_helper_pid_namespace_current() };
    // SAFETY: The current task pointer `me` remains live.
    let group_leader = unsafe { bindings::rust_helper_pid_namespace_thread_group_leader(me) };
    let init_pids = if group_leader { 1 } else { 2 };

    loop {
        // SAFETY: `me` is live and is the namespace reaper.
        unsafe {
            bindings::rust_helper_pid_namespace_set_current_state(
                (bindings::TASK_IDLE | bindings::TASK_FREEZABLE) as c_long,
            )
        };
        // SAFETY: The namespace remains live until the reaper exits.
        if unsafe { (*pid_ns).pid_allocated } == init_pids {
            break;
        }
        // SAFETY: This yields until the last namespace PID wakes the reaper.
        unsafe { bindings::schedule() };
    }
    // SAFETY: The final wait loop completed.
    unsafe {
        bindings::rust_helper_pid_namespace_set_current_state(bindings::TASK_RUNNING as c_long)
    };

    // SAFETY: The namespace remains live through accounting cleanup.
    let reboot = unsafe { (*pid_ns).reboot };
    if reboot != 0 {
        // SAFETY: `me` owns its live signal structure and is exiting.
        unsafe { bindings::rust_helper_pid_namespace_set_group_exit_code(me, reboot) };
    }
    // SAFETY: All namespace processes are gone or at their final release.
    unsafe { bindings::rust_helper_pid_namespace_acct_exit(pid_ns) };
    complete(entry);
}

/// Requests namespace-local reboot handling.
///
/// # Safety
///
/// `pid_ns` must be live when the function advances past admission.
#[export]
unsafe extern "C" fn reboot_pid_ns(pid_ns: *mut PidNamespace, cmd: c_int) -> c_int {
    let entry = Entry::Reboot;
    if !admit(entry) || !progress(entry) {
        return injected_error();
    }
    if pid_ns.is_null() {
        rollback(entry);
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: `pid_ns` is live after the admission and null checks.
    if unsafe { bindings::rust_helper_pid_namespace_is_init(pid_ns) } {
        complete(entry);
        return 0;
    }

    let code = match reboot_plan(false, cmd) {
        REBOOT_RESTART => bindings::SIGHUP as c_int,
        REBOOT_HALT => bindings::SIGINT as c_int,
        REBOOT_INVALID => {
            rollback(entry);
            return -(bindings::EINVAL as c_int);
        }
        _ => unreachable!(),
    };

    // SAFETY: The namespace is live and this function wants its local reboot
    // code.
    unsafe { (*pid_ns).reboot = code };

    // SAFETY: The child-reaper pointer is stable under tasklist_lock.
    unsafe {
        bindings::rust_helper_pid_namespace_tasklist_read_lock();
        let reaper = (*pid_ns).child_reaper;
        if !reaper.is_null() {
            bindings::rust_helper_pid_namespace_send_signal(reaper);
        }
        bindings::rust_helper_pid_namespace_tasklist_read_unlock();
    }
    complete(entry);

    // SAFETY: The current task exits with the namespace-local reboot code.
    unsafe { bindings::do_exit(0) };
}

/// Reads the active PID namespace of one task.
///
/// # Safety
///
/// `task` must be live while the function advances past admission.
#[export]
unsafe extern "C" fn pidns_get(task: *mut Task) -> *mut NsCommon {
    let entry = Entry::ProcessGet;
    if !admit(entry) || !progress(entry) {
        return ptr::null_mut();
    }
    if task.is_null() {
        rollback(entry);
        return ptr::null_mut();
    }

    // SAFETY: The task remains live under the RCU read lock.
    unsafe {
        bindings::rust_helper_pid_namespace_rcu_read_lock();
        let ns = bindings::task_active_pid_ns(task);
        if !ns.is_null() {
            bindings::rust_helper_pid_namespace_get_ref(ns);
        }
        bindings::rust_helper_pid_namespace_rcu_read_unlock();

        if ns.is_null() {
            complete(entry);
            return ptr::null_mut();
        }
        complete(entry);
        ptr::addr_of_mut!((*ns).ns)
    }
}

/// Reads and references one task's future-child PID namespace.
///
/// # Safety
///
/// `task` must be live while the function advances past admission.
#[export]
unsafe extern "C" fn pidns_for_children_get(task: *mut Task) -> *mut NsCommon {
    let entry = Entry::ChildrenGet;
    if !admit(entry) || !progress(entry) {
        return ptr::null_mut();
    }
    if task.is_null() {
        rollback(entry);
        return ptr::null_mut();
    }

    // SAFETY: `task_lock` stabilizes the nsproxy pointer while referenced.
    unsafe {
        bindings::rust_helper_pid_namespace_task_lock(task);
        let proxy = (*task).nsproxy;
        let ns = if proxy.is_null() {
            ptr::null_mut()
        } else {
            bindings::rust_helper_pid_namespace_get_ref((*proxy).pid_ns_for_children)
        };
        bindings::rust_helper_pid_namespace_task_unlock(task);

        if ns.is_null() {
            complete(entry);
            return ptr::null_mut();
        }
        complete(entry);
        ptr::addr_of_mut!((*ns).ns)
    }
}

/// Releases one PID namespace proc-namespace reference.
///
/// # Safety
///
/// `ns` must point to the embedded common header of a live namespace.
#[export]
unsafe extern "C" fn pidns_put(ns: *mut NsCommon) {
    let entry = Entry::ProcPut;
    if !admit(entry) || !progress(entry) {
        return;
    }
    if ns.is_null() {
        complete(entry);
        return;
    }

    // SAFETY: `ns` is the embedded common header of one live namespace.
    let pid_ns = unsafe { to_pid_namespace(ns) };
    // SAFETY: The common header owns one ordinary namespace reference.
    unsafe { put_pid_ns(pid_ns) };
    complete(entry);
}

/// Tests whether one PID namespace is an ancestor of another.
///
/// # Safety
///
/// Both namespace pointers must be live while traversal advances past
/// admission.
#[export]
unsafe extern "C" fn pidns_is_ancestor(
    child: *mut PidNamespace,
    ancestor: *mut PidNamespace,
) -> bool {
    let entry = Entry::Ancestor;
    if !admit(entry) || !progress(entry) {
        return false;
    }
    if child.is_null() || ancestor.is_null() {
        rollback(entry);
        return false;
    }

    // SAFETY: Both namespaces remain live for the complete traversal.
    unsafe {
        let ancestor_level = (*ancestor).level;
        if (*child).level < ancestor_level {
            complete(entry);
            return false;
        }
        let mut ns = child;
        while (*ns).level > ancestor_level {
            ns = (*ns).parent;
        }
        complete(entry);
        ns == ancestor
    }
}

/// Installs a validated PID namespace in one namespace set.
///
/// # Safety
///
/// The namespace set and target namespace must be live while validation
/// advances past admission.
#[export]
unsafe extern "C" fn pidns_install(nsset: *mut Nsset, ns: *mut NsCommon) -> c_int {
    let entry = Entry::Install;
    if !admit(entry) || !progress(entry) {
        return injected_error();
    }
    if nsset.is_null() || ns.is_null() {
        rollback(entry);
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: `nsset` is live and owns one namespace proxy and credential.
    let (proxy, cred_user_ns, new) = unsafe {
        (
            (*nsset).nsproxy,
            (*(*nsset).cred).user_ns,
            to_pid_namespace(ns),
        )
    };
    if proxy.is_null() || cred_user_ns.is_null() || new.is_null() {
        rollback(entry);
        return -(bindings::EINVAL as c_int);
    }
    // SAFETY: The new namespace is live through this validation.
    let new_user_ns = unsafe { (*new).user_ns };

    // SAFETY: Both user namespaces remain live during capability checks.
    let (new_capable, cred_capable) = unsafe {
        (
            bindings::rust_helper_pid_namespace_ns_capable(new_user_ns),
            bindings::rust_helper_pid_namespace_ns_capable(cred_user_ns),
        )
    };
    let plan = install_plan(new_capable, cred_capable, false);
    if plan == INSTALL_BAD_NEW_CAP || plan == INSTALL_BAD_CRED_CAP {
        rollback(entry);
        return -(bindings::EPERM as c_int);
    }

    // SAFETY: The current task is live.
    let active = unsafe { bindings::rust_helper_pid_namespace_current_active() };
    // SAFETY: Both namespace roots remain live during ancestry validation.
    let ancestor = unsafe { pidns_is_ancestor(new, active) };
    if install_plan(true, true, ancestor) == INSTALL_BAD_ANCESTOR {
        rollback(entry);
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The proxy remains owned by the live namespace set.
    unsafe {
        let old = (*proxy).pid_ns_for_children;
        put_pid_ns(old);
        (*proxy).pid_ns_for_children = bindings::rust_helper_pid_namespace_get_ref(new);
    }
    complete(entry);
    0
}

/// Returns the visible parent PID namespace.
///
/// # Safety
///
/// `ns` must point to the embedded common header of a live namespace.
#[export]
unsafe extern "C" fn pidns_get_parent(ns: *mut NsCommon) -> *mut NsCommon {
    let entry = Entry::Parent;
    if !admit(entry) || !progress(entry) {
        return error_ptr(injected_error());
    }
    if ns.is_null() {
        rollback(entry);
        return error_ptr(-(bindings::EINVAL as c_int));
    }

    // SAFETY: The converted namespace is live and current task is live.
    unsafe {
        let active = bindings::rust_helper_pid_namespace_current_active();
        let pid_ns = to_pid_namespace(ns);
        let parent = (*pid_ns).parent;
        let mut cursor = parent;
        loop {
            if cursor.is_null() {
                complete(entry);
                return error_ptr(-(bindings::EPERM as c_int));
            }
            if cursor == active {
                break;
            }
            cursor = (*cursor).parent;
        }
        let parent = bindings::rust_helper_pid_namespace_get_ref(parent);
        complete(entry);
        ptr::addr_of_mut!((*parent).ns)
    }
}

/// Returns the owning user namespace of one PID namespace.
///
/// # Safety
///
/// `ns` must point to the embedded common header of a live namespace.
#[export]
unsafe extern "C" fn pidns_owner(ns: *mut NsCommon) -> *mut UserNamespace {
    let entry = Entry::Owner;
    if !admit(entry) || !progress(entry) {
        return ptr::null_mut();
    }
    if ns.is_null() {
        rollback(entry);
        return ptr::null_mut();
    }

    // SAFETY: The common header is embedded in one live PID namespace.
    let owner = unsafe { (*to_pid_namespace(ns)).user_ns };
    complete(entry);
    owner
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    CAPTURE_ACTIVE.store(true, Ordering::Release);
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Clears focused counters and armed failure state.
#[export]
extern "C" fn rust_pid_namespace_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    DESTROYED.store(0, Ordering::Relaxed);
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Selects unrestricted or current-task-isolated observation.
#[export]
extern "C" fn rust_pid_namespace_test_scope(isolated: bool) {
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
    if isolated {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    } else {
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Opens or closes an explicit production-call observation window.
#[export]
extern "C" fn rust_pid_namespace_test_capture(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure for the current task.
#[export]
extern "C" fn rust_pid_namespace_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_pid_namespace_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_pid_namespace_test_count(entry: u32, stage: u32) -> u32 {
    let Some(entry) = Entry::from_u32(entry) else {
        return 0;
    };
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    COUNTS[entry.index() * STAGE_COUNT + stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or observation state remains.
#[export]
extern "C" fn rust_pid_namespace_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
        && !CAPTURE_ACTIVE.load(Ordering::Acquire)
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. Every path
/// consumes that failure before argument dereference or state mutation.
#[export]
unsafe extern "C" fn rust_pid_namespace_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_ACTIVE.store(true, Ordering::Release);
    // SAFETY: Each entry is armed to fail before dereferencing invalid
    // arguments. Creation uses valid init namespace pointers for a progress
    // failure and balances its acquired ucount reference.
    unsafe {
        match entry {
            Entry::CreateNamespace => {
                let _ = create_pid_namespace(
                    ptr::addr_of_mut!(bindings::init_user_ns),
                    ptr::addr_of_mut!(bindings::init_pid_ns),
                );
            }
            Entry::DelayedFree => delayed_free_pidns(ptr::null_mut()),
            Entry::DestroyNamespace => destroy_pid_namespace(ptr::null_mut()),
            Entry::DestroyWork => destroy_pid_namespace_work(ptr::null_mut()),
            Entry::Copy => {
                let _ = copy_pid_ns(
                    u64::from(bindings::CLONE_NEWPID),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
            }
            Entry::Put => put_pid_ns(ptr::null_mut()),
            Entry::Zap => zap_pid_ns_processes(ptr::null_mut()),
            Entry::Reboot => {
                let _ = reboot_pid_ns(ptr::null_mut(), 0);
            }
            Entry::ProcessGet => {
                let _ = pidns_get(ptr::null_mut());
            }
            Entry::ChildrenGet => {
                let _ = pidns_for_children_get(ptr::null_mut());
            }
            Entry::ProcPut => pidns_put(ptr::null_mut()),
            Entry::Ancestor => {
                let _ = pidns_is_ancestor(ptr::null_mut(), ptr::null_mut());
            }
            Entry::Install => {
                let _ = pidns_install(ptr::null_mut(), ptr::null_mut());
            }
            Entry::Parent => {
                let _ = pidns_get_parent(ptr::null_mut());
            }
            Entry::Owner => {
                let _ = pidns_owner(ptr::null_mut());
            }
        }
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Observes every entry and stage through the shared synthetic state path.
#[export]
extern "C" fn rust_pid_namespace_test_observe_all() {
    for entry in [
        Entry::CreateNamespace,
        Entry::DelayedFree,
        Entry::DestroyNamespace,
        Entry::DestroyWork,
        Entry::Copy,
        Entry::Put,
        Entry::Zap,
        Entry::Reboot,
        Entry::ProcessGet,
        Entry::ChildrenGet,
        Entry::ProcPut,
        Entry::Ancestor,
        Entry::Install,
        Entry::Parent,
        Entry::Owner,
    ] {
        observe_synthetic(entry);
    }
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Returns the number of deferred namespace frees completed in tests.
#[export]
extern "C" fn rust_pid_namespace_test_destroyed_count() -> u32 {
    DESTROYED.load(Ordering::Acquire)
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Computes the PID namespace copy plan.
#[export]
extern "C" fn rust_pid_namespace_test_copy_plan(flags: u64, active_matches: bool) -> u32 {
    copy_plan(flags, active_matches)
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Computes the PID namespace installation validation plan.
#[export]
extern "C" fn rust_pid_namespace_test_install_plan(
    new_capable: bool,
    cred_capable: bool,
    ancestor: bool,
) -> u32 {
    install_plan(new_capable, cred_capable, ancestor)
}

#[cfg(CONFIG_PID_NAMESPACE_STATE_KUNIT_TEST)]
/// Computes namespace-local reboot command selection.
#[export]
extern "C" fn rust_pid_namespace_test_reboot_plan(is_init: bool, cmd: c_int) -> u32 {
    reboot_plan(is_init, cmd)
}

const _: () = {
    assert!(Entry::CreateNamespace as u32 == 1);
    assert!(Entry::Owner as u32 == 15);
    assert!(STAGE_COMPLETE == 3);
    assert!(COPY_CREATE == 3);
    assert!(INSTALL_OK == 4);
    assert!(REBOOT_NOOP == 0);
};
