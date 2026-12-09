// SPDX-License-Identifier: GPL-2.0-only

//! Native seccomp filter installation and action-selection state.
//!
//! Rust directly defines the common seccomp operation dispatcher, the prctl
//! mode accessors, and the syscall-entry action selector. C retains seccomp,
//! task, signal, filter, and notification layouts, BPF programs, task and
//! signal locks, syscall register access, capability checks, signal and
//! ptrace delivery, audit output, notification waits, file and descriptor
//! operations, user copying, and the complete fallback.

use crate::bindings;
use crate::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr::null_mut;
use macros::export;

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Filter = bindings::seccomp_filter;
type FilterResult = bindings::rust_seccomp_filter_result;
type Listener = bindings::rust_seccomp_listener;
type SeccompData = bindings::seccomp_data;
type SockFprog = bindings::sock_fprog;

const MODE_STRICT: c_int = bindings::SECCOMP_MODE_STRICT as c_int;
const MODE_FILTER: c_int = bindings::SECCOMP_MODE_FILTER as c_int;
const MODE_DEAD: c_int = bindings::RUST_SECCOMP_MODE_DEAD as c_int;

const OP_STRICT: c_uint = bindings::SECCOMP_SET_MODE_STRICT;
const OP_FILTER: c_uint = bindings::SECCOMP_SET_MODE_FILTER;
const OP_ACTION_AVAIL: c_uint = bindings::SECCOMP_GET_ACTION_AVAIL;
const OP_NOTIF_SIZES: c_uint = bindings::SECCOMP_GET_NOTIF_SIZES;

const FLAG_TSYNC: c_uint = bindings::SECCOMP_FILTER_FLAG_TSYNC as c_uint;
const FLAG_LOG: c_uint = bindings::SECCOMP_FILTER_FLAG_LOG as c_uint;
const FLAG_SPEC_ALLOW: c_uint = bindings::SECCOMP_FILTER_FLAG_SPEC_ALLOW as c_uint;
const FLAG_NEW_LISTENER: c_uint = bindings::SECCOMP_FILTER_FLAG_NEW_LISTENER as c_uint;
const FLAG_TSYNC_ESRCH: c_uint = bindings::SECCOMP_FILTER_FLAG_TSYNC_ESRCH as c_uint;
const FLAG_WAIT_KILLABLE_RECV: c_uint = bindings::SECCOMP_FILTER_FLAG_WAIT_KILLABLE_RECV as c_uint;
const FLAG_MASK: c_uint = FLAG_TSYNC
    | FLAG_LOG
    | FLAG_SPEC_ALLOW
    | FLAG_NEW_LISTENER
    | FLAG_TSYNC_ESRCH
    | FLAG_WAIT_KILLABLE_RECV;

const RET_KILL_PROCESS: u32 = bindings::SECCOMP_RET_KILL_PROCESS;
const RET_KILL_THREAD: u32 = bindings::SECCOMP_RET_KILL_THREAD;
const RET_TRAP: u32 = bindings::SECCOMP_RET_TRAP;
const RET_ERRNO: u32 = bindings::SECCOMP_RET_ERRNO;
const RET_USER_NOTIF: u32 = bindings::SECCOMP_RET_USER_NOTIF;
const RET_TRACE: u32 = bindings::SECCOMP_RET_TRACE;
const RET_LOG: u32 = bindings::SECCOMP_RET_LOG;
const RET_ALLOW: u32 = bindings::SECCOMP_RET_ALLOW;
const RET_ACTION_FULL: u32 = bindings::SECCOMP_RET_ACTION_FULL;
const RET_DATA: u32 = bindings::SECCOMP_RET_DATA;

const MAX_INSNS_PER_PATH: u64 = bindings::RUST_SECCOMP_MAX_INSNS_PER_PATH as u64;
const MAX_ERRNO: u32 = bindings::RUST_SECCOMP_MAX_ERRNO;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    OpEntry = 0,
    OpStrictFlags = 1,
    OpStrict = 2,
    OpFilter = 3,
    OpActionAvail = 4,
    OpNotifSizes = 5,
    StrictMayAssign = 6,
    StrictAssign = 7,
    FilterFlags = 8,
    FilterTsyncListener = 9,
    FilterWait = 10,
    FilterCopy = 11,
    ListenerPrepare = 12,
    CredGuard = 13,
    SighandLock = 14,
    FilterMayAssign = 15,
    FilterDuplicate = 16,
    FilterPath = 17,
    FilterSyncCheck = 18,
    FilterFlagsStore = 19,
    FilterAttach = 20,
    FilterPublish = 21,
    FilterSync = 22,
    FilterModeAssign = 23,
    ListenerCommit = 24,
    FilterCleanup = 25,
    FilterFree = 26,
    ActionEntry = 27,
    ActionSuspended = 28,
    ActionSyscall = 29,
    ActionStrict = 30,
    ActionFilter = 31,
    ActionRead = 32,
    ActionPopulate = 33,
    ActionRun = 34,
    ActionErrno = 35,
    ActionTrap = 36,
    ActionTraceNoTracer = 37,
    ActionTraceEvent = 38,
    ActionTraceRecheck = 39,
    ActionUserNotif = 40,
    ActionLog = 41,
    ActionAllow = 42,
    ActionKill = 43,
    ActionSkip = 44,
    ActionDead = 45,
    ActionInvalid = 46,
    FilterLength = 47,
    FilterPrivilege = 48,
    FilterBuild = 49,
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 50] = [
    Stage::OpEntry,
    Stage::OpStrictFlags,
    Stage::OpStrict,
    Stage::OpFilter,
    Stage::OpActionAvail,
    Stage::OpNotifSizes,
    Stage::StrictMayAssign,
    Stage::StrictAssign,
    Stage::FilterFlags,
    Stage::FilterTsyncListener,
    Stage::FilterWait,
    Stage::FilterCopy,
    Stage::ListenerPrepare,
    Stage::CredGuard,
    Stage::SighandLock,
    Stage::FilterMayAssign,
    Stage::FilterDuplicate,
    Stage::FilterPath,
    Stage::FilterSyncCheck,
    Stage::FilterFlagsStore,
    Stage::FilterAttach,
    Stage::FilterPublish,
    Stage::FilterSync,
    Stage::FilterModeAssign,
    Stage::ListenerCommit,
    Stage::FilterCleanup,
    Stage::FilterFree,
    Stage::ActionEntry,
    Stage::ActionSuspended,
    Stage::ActionSyscall,
    Stage::ActionStrict,
    Stage::ActionFilter,
    Stage::ActionRead,
    Stage::ActionPopulate,
    Stage::ActionRun,
    Stage::ActionErrno,
    Stage::ActionTrap,
    Stage::ActionTraceNoTracer,
    Stage::ActionTraceEvent,
    Stage::ActionTraceRecheck,
    Stage::ActionUserNotif,
    Stage::ActionLog,
    Stage::ActionAllow,
    Stage::ActionKill,
    Stage::ActionSkip,
    Stage::ActionDead,
    Stage::ActionInvalid,
    Stage::FilterLength,
    Stage::FilterPrivilege,
    Stage::FilterBuild,
];

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 50;
#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn injected_error() -> c_long {
    #[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_long)
}

fn error(error: u32) -> c_long {
    -(error as c_long)
}

#[derive(Clone, Copy)]
enum Action {
    Errno,
    Trap,
    Trace,
    UserNotif,
    Log,
    Allow,
    Kill,
}

fn classify(filter_ret: u32) -> Action {
    match filter_ret & RET_ACTION_FULL {
        RET_ERRNO => Action::Errno,
        RET_TRAP => Action::Trap,
        RET_TRACE => Action::Trace,
        RET_USER_NOTIF => Action::UserNotif,
        RET_LOG => Action::Log,
        RET_ALLOW => Action::Allow,
        RET_KILL_THREAD | RET_KILL_PROCESS => Action::Kill,
        _ => Action::Kill,
    }
}

fn capped_data(data: u32) -> u32 {
    if data > MAX_ERRNO { MAX_ERRNO } else { data }
}

/// Copies one native or compat seccomp filter descriptor from userspace.
///
/// # Safety
///
/// The caller must pass the user pointer supplied to the selected seccomp
/// operation. C performs the user-memory access.
unsafe fn copy_user_filter(user_filter: *const c_char) -> Result<SockFprog, c_long> {
    let mut fprog = MaybeUninit::<SockFprog>::uninit();
    // SAFETY: The output is writable. C owns native and compat user copying.
    let ret =
        unsafe { bindings::rust_helper_seccomp_copy_user_filter(user_filter, fprog.as_mut_ptr()) };
    if ret != 0 {
        return Err(error((-ret) as u32));
    }
    // SAFETY: The helper initialized the structure on success.
    Ok(unsafe { fprog.assume_init() })
}

/// Builds one admitted seccomp filter.
///
/// # Safety
///
/// `fprog` must contain a copied filter descriptor that passed length and
/// privilege admission. The returned filter owns one reference.
unsafe fn build_filter(fprog: &mut SockFprog) -> FilterResult {
    let mut result = MaybeUninit::<FilterResult>::uninit();
    // SAFETY: The output is writable. Rust has completed admission checks.
    // C owns BPF construction and the returned object reference.
    unsafe { bindings::rust_helper_seccomp_build_filter(fprog, result.as_mut_ptr()) };
    // SAFETY: The helper initializes both output fields on every path.
    unsafe { result.assume_init() }
}

/// Releases one prepared seccomp filter reference.
///
/// # Safety
///
/// `filter` must be null or own one prepared filter reference.
unsafe fn free_filter(filter: *mut Filter) {
    if !filter.is_null() {
        // SAFETY: The pointer owns one prepared filter reference.
        unsafe { bindings::rust_helper_seccomp_free_filter(filter) };
    }
}

fn filter_program_len(filter: *const Filter) -> u32 {
    // SAFETY: The caller passes a live prepared or attached filter.
    unsafe { bindings::rust_helper_seccomp_filter_program_len(filter) }
}

fn current_filter() -> *mut Filter {
    // SAFETY: This query reads current task context.
    unsafe { bindings::rust_helper_seccomp_current_filter() }
}

fn filter_prev(filter: *const Filter) -> *mut Filter {
    // SAFETY: The caller passes a live filter.
    unsafe { bindings::rust_helper_seccomp_filter_prev(filter) }
}

fn may_assign_mode(mode: c_ulong) -> bool {
    // SAFETY: The caller holds the current task's sighand lock.
    unsafe { bindings::rust_helper_seccomp_may_assign_mode(mode) }
}

fn assign_mode(mode: c_ulong, flags: c_ulong) {
    // SAFETY: The caller holds the current task's sighand lock.
    unsafe { bindings::rust_helper_seccomp_assign_mode(mode, flags) };
}

fn duplicate_listener(filter: *const Filter) -> bool {
    // SAFETY: The caller holds the current task's sighand lock.
    unsafe { bindings::rust_helper_seccomp_duplicate_listener(filter) }
}

fn can_sync_threads() -> c_long {
    // SAFETY: The caller holds the cred guard mutex and sighand lock.
    unsafe { bindings::rust_helper_seccomp_can_sync_threads() }
}

fn sync_threads(flags: c_uint) {
    // SAFETY: The caller holds the cred guard mutex and sighand lock.
    unsafe { bindings::rust_helper_seccomp_sync_threads(flags as c_ulong) };
}

fn filter_log(filter: *const Filter) -> bool {
    if filter.is_null() {
        return false;
    }
    // SAFETY: The caller passes the live matched filter or a null pointer.
    unsafe { bindings::rust_helper_seccomp_filter_log(filter) }
}

/// Logs one retained seccomp action.
///
/// # Safety
///
/// The caller must run at the current task's syscall-entry boundary. `filter`
/// must be null or remain live for this call.
unsafe fn log_filter(this_syscall: c_int, action: u32, filter: *const Filter) {
    // SAFETY: C owns audit policy and accepts a null match filter.
    unsafe { bindings::rust_helper_seccomp_log(this_syscall, 0, action, filter_log(filter)) };
}

/// Selects and applies one seccomp filter action.
///
/// # Safety
///
/// This function must run at the syscall-entry boundary for current.
unsafe fn filter_action(this_syscall: c_int, recheck_after_trace: bool) -> bool {
    record(Stage::ActionEntry);

    record(Stage::ActionRead);
    // SAFETY: This is the required syscall-entry ordering barrier.
    unsafe { bindings::rust_helper_seccomp_read_barrier() };

    let mut data = MaybeUninit::<SeccompData>::uninit();
    record(Stage::ActionPopulate);
    // SAFETY: The output is writable for one seccomp data record.
    unsafe { bindings::rust_helper_seccomp_populate_data(data.as_mut_ptr()) };
    // SAFETY: The helper initialized every field.
    let data = unsafe { data.assume_init() };

    let mut matched = null_mut();
    record(Stage::ActionRun);
    // SAFETY: C evaluates the retained BPF programs and returns the matching
    // filter reference without transferring ownership.
    let filter_ret = unsafe { bindings::rust_helper_seccomp_run_filters(&data, &mut matched) };
    let action_data = filter_ret & RET_DATA;
    let action = filter_ret & RET_ACTION_FULL;

    match classify(filter_ret) {
        Action::Errno => {
            record(Stage::ActionErrno);
            let data = capped_data(action_data);
            // SAFETY: The action side effect is a retained syscall-register
            // primitive.
            unsafe { bindings::rust_helper_seccomp_set_errno(data) };
            record(Stage::ActionSkip);
            // SAFETY: The matched filter remains live for this syscall.
            unsafe { log_filter(this_syscall, action, matched) };
            false
        }
        Action::Trap => {
            record(Stage::ActionTrap);
            // SAFETY: C rolls back registers and forces SIGSYS.
            unsafe { bindings::rust_helper_seccomp_force_trap(this_syscall, action_data) };
            record(Stage::ActionSkip);
            // SAFETY: The matched filter remains live for this syscall.
            unsafe { log_filter(this_syscall, action, matched) };
            false
        }
        Action::Trace => {
            if recheck_after_trace {
                record(Stage::ActionTraceRecheck);
                return true;
            }

            let mut next_syscall = this_syscall;
            // SAFETY: C owns ptrace state, event delivery, and register reads.
            let result = unsafe {
                bindings::rust_helper_seccomp_trace(this_syscall, action_data, &mut next_syscall)
            };
            if result == bindings::RUST_SECCOMP_TRACE_RECHECK as c_int {
                record(Stage::ActionTraceEvent);
                // SAFETY: The tracer can change the syscall number. Rechecking
                // reloads all seccomp data with the trace recheck marker set.
                return unsafe { filter_action(next_syscall, true) };
            }
            record(Stage::ActionTraceNoTracer);
            record(Stage::ActionSkip);
            // SAFETY: The matched filter remains live for this syscall.
            unsafe { log_filter(this_syscall, action, matched) };
            false
        }
        Action::UserNotif => {
            record(Stage::ActionUserNotif);
            // SAFETY: C owns notification lookup, waiting, fd operations, and
            // response validation.
            if unsafe {
                bindings::rust_helper_seccomp_user_notification(this_syscall, matched, &data)
            } != 0
            {
                record(Stage::ActionSkip);
                // SAFETY: The matched filter remains live for this syscall.
                unsafe { log_filter(this_syscall, action, matched) };
                return false;
            }
            true
        }
        Action::Log => {
            record(Stage::ActionLog);
            // SAFETY: C owns the audit policy and output.
            unsafe { bindings::rust_helper_seccomp_log(this_syscall, 0, action, true) };
            true
        }
        Action::Allow => {
            record(Stage::ActionAllow);
            true
        }
        Action::Kill => {
            record(Stage::ActionKill);
            // SAFETY: C owns the mode-dead publication, audit record, core
            // dump, and final exit.
            unsafe { bindings::rust_helper_seccomp_kill(this_syscall, action_data, action) };
            false
        }
    }
}

/// Implements the syscall-entry seccomp gate.
///
/// # Safety
///
/// This entry point must run in current task context after syscall-work
/// admission.
#[export]
unsafe extern "C" fn __seccomp_permit_syscall() -> bool {
    record(Stage::ActionEntry);
    // SAFETY: This entry point runs in current task context at syscall entry.
    if unsafe { bindings::rust_helper_seccomp_ptrace_suspended() } {
        record(Stage::ActionSuspended);
        return true;
    }

    record(Stage::ActionSyscall);
    // SAFETY: The current task has valid syscall registers at this boundary.
    let this_syscall = unsafe { bindings::rust_helper_seccomp_syscall_number() };
    // SAFETY: This query reads the current task's seccomp mode.
    let mode = unsafe { bindings::rust_helper_seccomp_mode() };
    match mode {
        MODE_STRICT => {
            record(Stage::ActionStrict);
            // SAFETY: C owns strict-mode syscall tables, logging, and exit.
            unsafe { bindings::rust_helper_seccomp_strict(this_syscall) };
            true
        }
        MODE_FILTER => {
            record(Stage::ActionFilter);
            // SAFETY: The syscall boundary and active filter state are valid.
            unsafe { filter_action(this_syscall, false) }
        }
        MODE_DEAD => {
            record(Stage::ActionDead);
            // SAFETY: C emits the diagnostic and terminates current.
            unsafe { bindings::rust_helper_seccomp_dead_mode() }
        }
        _ => {
            record(Stage::ActionInvalid);
            // SAFETY: C retains the original invariant check.
            unsafe { bindings::rust_helper_seccomp_invalid_mode() }
        }
    }
}

/// Applies an admitted strict-mode transition to current.
///
/// # Safety
///
/// This function must run for current with no seccomp-related lock held.
unsafe fn strict_mode() -> c_long {
    // SAFETY: C owns the current task's signal-handler lock.
    unsafe { bindings::rust_helper_seccomp_sighand_lock() };

    record(Stage::StrictMayAssign);
    let allowed = may_assign_mode(MODE_STRICT as c_ulong);
    if fail_requested(Stage::StrictMayAssign) {
        // SAFETY: The lock is held by this transition.
        unsafe { bindings::rust_helper_seccomp_sighand_unlock() };
        return injected_error();
    }
    if !allowed {
        // SAFETY: The lock is held by this transition.
        unsafe { bindings::rust_helper_seccomp_sighand_unlock() };
        return error(bindings::EINVAL);
    }

    record(Stage::StrictAssign);
    if fail_requested(Stage::StrictAssign) {
        // SAFETY: The lock is held by this transition.
        unsafe { bindings::rust_helper_seccomp_sighand_unlock() };
        return injected_error();
    }
    // SAFETY: Rust selected strict mode while C held the sighand lock. The
    // helper applies the architecture side effect before publishing the mode.
    unsafe { bindings::rust_helper_seccomp_assign_strict_mode() };
    // SAFETY: The lock is held by this transition.
    unsafe { bindings::rust_helper_seccomp_sighand_unlock() };
    0
}

fn path_instruction_count(prepared: *const Filter) -> u64 {
    let mut total = u64::from(filter_program_len(prepared));
    let mut walker = current_filter();

    while !walker.is_null() {
        total = total.saturating_add(u64::from(filter_program_len(walker)) + 4);
        walker = filter_prev(walker);
    }

    total
}

/// Validates, attaches, publishes, synchronizes, and activates one prepared
/// filter while the caller holds the sighand lock.
///
/// # Safety
///
/// The caller must hold the current task's sighand lock. `prepared` must own
/// one private filter reference, and `owns_prepared` must track that ownership.
///
/// Returns ``true`` when the prepared filter ownership moved to current.
unsafe fn attach_and_assign(
    flags: c_uint,
    prepared: *mut Filter,
    owns_prepared: &mut bool,
) -> c_long {
    record(Stage::FilterMayAssign);
    if fail_requested(Stage::FilterMayAssign) {
        return injected_error();
    }
    if !may_assign_mode(MODE_FILTER as c_ulong) {
        return error(bindings::EINVAL);
    }

    record(Stage::FilterDuplicate);
    if fail_requested(Stage::FilterDuplicate) {
        return injected_error();
    }
    if duplicate_listener(prepared) {
        return error(bindings::EBUSY);
    }

    record(Stage::FilterPath);
    if fail_requested(Stage::FilterPath) {
        return injected_error();
    }
    if path_instruction_count(prepared) > MAX_INSNS_PER_PATH {
        return error(bindings::ENOMEM);
    }

    if flags & FLAG_TSYNC != 0 {
        record(Stage::FilterSyncCheck);
        if fail_requested(Stage::FilterSyncCheck) {
            return injected_error();
        }
        let ret = can_sync_threads();
        if ret != 0 {
            if flags & FLAG_TSYNC_ESRCH != 0 {
                return error(bindings::ESRCH);
            }
            return ret;
        }
    }

    record(Stage::FilterFlagsStore);
    if fail_requested(Stage::FilterFlagsStore) {
        return injected_error();
    }
    // SAFETY: The prepared filter is private and writable.
    unsafe {
        bindings::rust_helper_seccomp_filter_set_flags(
            prepared,
            flags & FLAG_LOG != 0,
            flags & FLAG_WAIT_KILLABLE_RECV != 0,
        )
    };

    record(Stage::FilterAttach);
    if fail_requested(Stage::FilterAttach) {
        return injected_error();
    }
    // SAFETY: The sighand lock protects the current filter chain. C assigns
    // prev and computes the retained action cache.
    unsafe { bindings::rust_helper_seccomp_filter_attach_prepare(prepared, current_filter()) };

    record(Stage::FilterPublish);
    if fail_requested(Stage::FilterPublish) {
        // SAFETY: The filter was not published and remains privately owned.
        unsafe { bindings::rust_helper_seccomp_filter_attach_cancel(prepared) };
        return injected_error();
    }
    // SAFETY: The sighand lock protects task publication and count ordering.
    unsafe { bindings::rust_helper_seccomp_filter_publish(prepared) };
    *owns_prepared = false;

    if flags & FLAG_TSYNC != 0 {
        record(Stage::FilterSync);
        sync_threads(flags);
    }

    record(Stage::FilterModeAssign);
    assign_mode(MODE_FILTER as c_ulong, flags as c_ulong);
    0
}

/// Releases transition resources and commits or aborts a prepared listener.
///
/// # Safety
///
/// The lock flags must describe locks acquired by this transition. `prepared`
/// must be private while `owns_prepared` is true. An active listener must own a
/// prepared descriptor and filter reference.
unsafe fn cleanup_filter(
    prepared: *mut Filter,
    owns_prepared: bool,
    listener: *mut Listener,
    listener_active: bool,
    cred_guard_held: bool,
    sighand_held: bool,
    mut ret: c_long,
) -> c_long {
    if sighand_held {
        // SAFETY: This transition acquired the sighand lock.
        unsafe { bindings::rust_helper_seccomp_sighand_unlock() };
    }
    if cred_guard_held {
        // SAFETY: This transition acquired the credential-guard mutex.
        unsafe { bindings::rust_helper_seccomp_cred_guard_unlock() };
    }

    if listener_active {
        if ret == 0 {
            record(Stage::ListenerCommit);
            // SAFETY: The listener remains private until fd installation.
            ret = unsafe { bindings::rust_helper_seccomp_commit_listener(listener) };
        } else {
            // SAFETY: C detaches the listener and drops its filter reference.
            unsafe { bindings::rust_helper_seccomp_abort_listener(listener, prepared) };
        }
    }

    record(Stage::FilterCleanup);
    if owns_prepared {
        record(Stage::FilterFree);
        // SAFETY: A failed transition still owns every un-attached filter.
        unsafe { free_filter(prepared) };
    }
    ret
}

/// Validates and installs one seccomp filter.
///
/// # Safety
///
/// This function must run in current task context. `user_filter` must be the
/// user pointer supplied to the selected seccomp operation.
unsafe fn filter_mode(flags: c_uint, user_filter: *const c_char) -> c_long {
    record(Stage::FilterFlags);
    if flags & !FLAG_MASK != 0 {
        return error(bindings::EINVAL);
    }

    record(Stage::FilterTsyncListener);
    if flags & FLAG_TSYNC != 0 && flags & FLAG_NEW_LISTENER != 0 && flags & FLAG_TSYNC_ESRCH == 0 {
        return error(bindings::EINVAL);
    }

    record(Stage::FilterWait);
    if flags & FLAG_WAIT_KILLABLE_RECV != 0 && flags & FLAG_NEW_LISTENER == 0 {
        return error(bindings::EINVAL);
    }

    record(Stage::FilterCopy);
    if fail_requested(Stage::FilterCopy) {
        return injected_error();
    }
    // SAFETY: The seccomp entry point supplies a current-task user pointer.
    let mut fprog = match unsafe { copy_user_filter(user_filter) } {
        Ok(fprog) => fprog,
        Err(ret) => return ret,
    };

    record(Stage::FilterLength);
    if fail_requested(Stage::FilterLength) {
        return injected_error();
    }
    if fprog.len == 0 || u32::from(fprog.len) > bindings::BPF_MAXINSNS {
        return error(bindings::EINVAL);
    }

    record(Stage::FilterPrivilege);
    if fail_requested(Stage::FilterPrivilege) {
        return injected_error();
    }
    // SAFETY: C retains the no-new-privileges and namespace capability query.
    if !unsafe { bindings::rust_helper_seccomp_filter_allowed() } {
        return error(bindings::EACCES);
    }

    record(Stage::FilterBuild);
    if fail_requested(Stage::FilterBuild) {
        return injected_error();
    }
    // SAFETY: Length and privilege admission completed for `fprog`.
    let result = unsafe { build_filter(&mut fprog) };
    if result.error != 0 {
        return result.error;
    }

    let mut prepared = result.filter;
    let mut owns_prepared = true;
    let mut listener = MaybeUninit::<Listener>::zeroed();
    let listener_ptr = listener.as_mut_ptr();
    let mut listener_active = false;
    let mut cred_guard_held = false;
    let mut ret = error(bindings::EINVAL);

    if flags & FLAG_NEW_LISTENER != 0 {
        record(Stage::ListenerPrepare);
        // SAFETY: The prepared filter is private and the output is writable.
        unsafe { bindings::rust_helper_seccomp_prepare_listener(prepared, listener_ptr) };
        // SAFETY: The helper initialized every listener field.
        let listener_value = unsafe { listener_ptr.read() };
        if fail_requested(Stage::ListenerPrepare) {
            let active = listener_value.error == 0;
            // SAFETY: This transition owns the private filter and listener
            // state passed to cleanup.
            return unsafe {
                cleanup_filter(
                    prepared,
                    owns_prepared,
                    listener_ptr,
                    active,
                    false,
                    false,
                    injected_error(),
                )
            };
        }
        if listener_value.error != 0 {
            ret = listener_value.error;
            // SAFETY: This transition owns the private filter and listener
            // state passed to cleanup.
            return unsafe {
                cleanup_filter(
                    prepared,
                    owns_prepared,
                    listener_ptr,
                    false,
                    false,
                    false,
                    ret,
                )
            };
        }
        listener_active = true;
    }

    if flags & FLAG_TSYNC != 0 {
        record(Stage::CredGuard);
        if fail_requested(Stage::CredGuard) {
            // SAFETY: This transition owns the private filter and listener
            // state passed to cleanup.
            return unsafe {
                cleanup_filter(
                    prepared,
                    owns_prepared,
                    listener_ptr,
                    listener_active,
                    false,
                    false,
                    injected_error(),
                )
            };
        }
        // SAFETY: C performs the killable credential-guard lock.
        if unsafe { bindings::rust_helper_seccomp_cred_guard_lock() } != 0 {
            // SAFETY: This transition owns the private filter and listener
            // state passed to cleanup.
            return unsafe {
                cleanup_filter(
                    prepared,
                    owns_prepared,
                    listener_ptr,
                    listener_active,
                    false,
                    false,
                    ret,
                )
            };
        }
        cred_guard_held = true;
    }

    record(Stage::SighandLock);
    if fail_requested(Stage::SighandLock) {
        // SAFETY: This transition owns the private filter and listener state,
        // and the credential-guard lock state is accurate.
        return unsafe {
            cleanup_filter(
                prepared,
                owns_prepared,
                listener_ptr,
                listener_active,
                cred_guard_held,
                false,
                injected_error(),
            )
        };
    }
    // SAFETY: C owns the signal-handler lock primitive.
    unsafe { bindings::rust_helper_seccomp_sighand_lock() };
    // SAFETY: The sighand lock is held and the prepared filter is private.
    ret = unsafe { attach_and_assign(flags, prepared, &mut owns_prepared) };
    prepared = if owns_prepared { prepared } else { null_mut() };

    // SAFETY: The sighand lock is held. All ownership and listener state below
    // describes resources prepared by this transition.
    unsafe {
        cleanup_filter(
            prepared,
            owns_prepared,
            listener_ptr,
            listener_active,
            cred_guard_held,
            true,
            ret,
        )
    }
}

/// Dispatches one seccomp operation.
///
/// # Safety
///
/// This entry point must run in current task context with a valid user
/// argument for the selected operation.
#[export]
unsafe extern "C" fn do_seccomp(op: c_uint, flags: c_uint, uargs: *mut c_void) -> c_long {
    record(Stage::OpEntry);
    if fail_requested(Stage::OpEntry) {
        return injected_error();
    }

    match op {
        OP_STRICT => {
            record(Stage::OpStrictFlags);
            if flags != 0 || !uargs.is_null() {
                return error(bindings::EINVAL);
            }
            record(Stage::OpStrict);
            // SAFETY: Strict-mode operation admission completed in current
            // task context.
            unsafe { strict_mode() }
        }
        OP_FILTER => {
            record(Stage::OpFilter);
            // SAFETY: Filter operation admission completed and `uargs` is the
            // original user argument.
            unsafe { filter_mode(flags, uargs.cast::<c_char>()) }
        }
        OP_ACTION_AVAIL => {
            record(Stage::OpActionAvail);
            if flags != 0 {
                return error(bindings::EINVAL);
            }
            // SAFETY: C retains action ABI decoding and user copying.
            unsafe { bindings::rust_helper_seccomp_get_action_avail(uargs) }
        }
        OP_NOTIF_SIZES => {
            record(Stage::OpNotifSizes);
            if flags != 0 {
                return error(bindings::EINVAL);
            }
            // SAFETY: C retains notification-size ABI copying.
            unsafe { bindings::rust_helper_seccomp_get_notif_sizes(uargs) }
        }
        _ => error(bindings::EINVAL),
    }
}

/// Returns the current task's seccomp mode.
///
/// # Safety
///
/// This entry point must run in current task context.
#[export]
unsafe extern "C" fn prctl_get_seccomp() -> c_long {
    // SAFETY: This query reads current task context.
    unsafe { bindings::rust_helper_seccomp_mode() as c_long }
}

/// Maps the legacy prctl interface to the common seccomp dispatcher.
///
/// # Safety
///
/// This entry point must run in current task context.
#[export]
unsafe extern "C" fn prctl_set_seccomp(seccomp_mode: c_ulong, filter: *mut c_void) -> c_long {
    let (op, uargs) = match seccomp_mode {
        mode if mode == MODE_STRICT as c_ulong => (OP_STRICT, null_mut()),
        mode if mode == MODE_FILTER as c_ulong => (OP_FILTER, filter),
        _ => return error(bindings::EINVAL),
    };

    // SAFETY: The selected operation validates its own user argument.
    unsafe { do_seccomp(op, 0, uargs) }
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_seccomp_filter_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_seccomp_filter_state_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_seccomp_filter_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_seccomp_filter_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_seccomp_filter_state_test_simulate_failure(stage: u32) -> c_int {
    let Some(stage) = STAGE_VALUES.get(stage as usize).copied() else {
        return error(bindings::EINVAL) as c_int;
    };
    record(stage);
    if fail_requested(stage) {
        injected_error() as c_int
    } else {
        error(bindings::EINVAL) as c_int
    }
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
/// Classifies one seccomp action using the production selector.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_seccomp_filter_state_test_classify(action: u32) -> u32 {
    match classify(action) {
        Action::Errno => bindings::RUST_SECCOMP_TEST_ACTION_ERRNO_CLASS,
        Action::Trap => bindings::RUST_SECCOMP_TEST_ACTION_TRAP_CLASS,
        Action::Trace => bindings::RUST_SECCOMP_TEST_ACTION_TRACE_CLASS,
        Action::UserNotif => bindings::RUST_SECCOMP_TEST_ACTION_USER_NOTIF_CLASS,
        Action::Log => bindings::RUST_SECCOMP_TEST_ACTION_LOG_CLASS,
        Action::Allow => bindings::RUST_SECCOMP_TEST_ACTION_ALLOW_CLASS,
        Action::Kill => bindings::RUST_SECCOMP_TEST_ACTION_KILL_CLASS,
    }
}

#[cfg(CONFIG_SECCOMP_FILTER_STATE_KUNIT_TEST)]
/// Applies the production errno-data cap.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_seccomp_filter_state_test_filter_data(data: u32) -> u32 {
    capped_data(data)
}
