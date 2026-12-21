// SPDX-License-Identifier: GPL-2.0-only

//! Native signal action, job-control, and ptrace request state.
//!
//! Rust owns signal-action validation and publication, handler and mask
//! transitions, job-control pending state, group-stop accounting, and ptrace
//! option and saved-siginfo state. C retains signal locks and queue cleanup,
//! signal classification, thread traversal, capability and seccomp queries,
//! architecture signal ABI, and the complete fallback implementations.

use crate::bindings;
use crate::ffi::{c_int, c_uint, c_ulong};
use crate::signal_task_freezer;
use crate::{signal_pending_recalc, signal_queue_state, signal_retarget};
use core::mem::MaybeUninit;
use core::ptr;
use macros::export;

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

type Handler = bindings::__sighandler_t;
type KernelSiginfo = bindings::kernel_siginfo_t;
type Sigaction = bindings::k_sigaction;
type Sigset = bindings::sigset_t;
type Task = bindings::task_struct;

const JOBCTL_PENDING_MASK: c_ulong = bindings::JOBCTL_PENDING_MASK as c_ulong;
const JOBCTL_STOP_CONSUME: c_ulong = bindings::JOBCTL_STOP_CONSUME as c_ulong;
const JOBCTL_STOP_DEQUEUED: c_ulong = bindings::JOBCTL_STOP_DEQUEUED as c_ulong;
const JOBCTL_STOP_PENDING: c_ulong = bindings::JOBCTL_STOP_PENDING as c_ulong;
const JOBCTL_STOP_SIGMASK: c_ulong = bindings::JOBCTL_STOP_SIGMASK as c_ulong;

const PF_EXITING: c_uint = bindings::PF_EXITING as c_uint;
const SIGNAL_STOP_STOPPED: c_uint = bindings::SIGNAL_STOP_STOPPED as c_uint;

const SA_IMMUTABLE: c_ulong = bindings::SA_IMMUTABLE as c_ulong;
const SA_UNSUPPORTED: c_ulong = bindings::SA_UNSUPPORTED as c_ulong;
const UAPI_SA_FLAGS: c_ulong = bindings::UAPI_SA_FLAGS as c_ulong;

const NSIG: usize = bindings::_NSIG as usize;

const PTRACE_O_MASK: c_ulong = bindings::PTRACE_O_MASK as c_ulong;
const PTRACE_O_SUSPEND_SECCOMP: c_ulong = bindings::PTRACE_O_SUSPEND_SECCOMP as c_ulong;
const PT_OPT_FLAG_SHIFT: c_uint = bindings::PT_OPT_FLAG_SHIFT as c_uint;
const PT_SUSPEND_SECCOMP: c_uint = bindings::PT_SUSPEND_SECCOMP as c_uint;

const SECCOMP_MODE_DISABLED: c_uint = bindings::SECCOMP_MODE_DISABLED as c_uint;
const CAP_SYS_ADMIN: c_int = bindings::CAP_SYS_ADMIN as c_int;

const ENTRY_TASK_SET_JOBCTL_PENDING: u32 = 1;
const ENTRY_TASK_CLEAR_JOBCTL_TRAPPING: u32 = 2;
const ENTRY_TASK_CLEAR_JOBCTL_PENDING: u32 = 3;
const ENTRY_TASK_PARTICIPATE_GROUP_STOP: u32 = 4;
const ENTRY_TASK_JOIN_GROUP_STOP: u32 = 5;
const ENTRY_FLUSH_SIGNALS: u32 = 6;
const ENTRY_IGNORE_SIGNALS: u32 = 7;
const ENTRY_FLUSH_SIGNAL_HANDLERS: u32 = 8;
const ENTRY_KERNEL_SIGACTION: u32 = 9;
const ENTRY_DO_SIGACTION: u32 = 10;
const ENTRY_SET_TASK_BLOCKED: u32 = 11;
const ENTRY_SET_CURRENT_BLOCKED: u32 = 12;
const ENTRY_SET_CURRENT_BLOCKED_RAW: u32 = 13;
const ENTRY_SIGPROCMASK: u32 = 14;
const ENTRY_CHECK_PTRACE_OPTIONS: u32 = 15;
const ENTRY_PTRACE_SETOPTIONS: u32 = 16;
const ENTRY_PTRACE_GETSIGINFO: u32 = 17;
const ENTRY_PTRACE_SETSIGINFO: u32 = 18;

const STAGE_ENTRY: u32 = 0;
const STAGE_PROGRESS: u32 = 1;
const STAGE_ROLLBACK: u32 = 2;
const STAGE_COMPLETE: u32 = 3;

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    TaskSetJobctlPending = ENTRY_TASK_SET_JOBCTL_PENDING,
    TaskClearJobctlTrapping = ENTRY_TASK_CLEAR_JOBCTL_TRAPPING,
    TaskClearJobctlPending = ENTRY_TASK_CLEAR_JOBCTL_PENDING,
    TaskParticipateGroupStop = ENTRY_TASK_PARTICIPATE_GROUP_STOP,
    TaskJoinGroupStop = ENTRY_TASK_JOIN_GROUP_STOP,
    FlushSignals = ENTRY_FLUSH_SIGNALS,
    IgnoreSignals = ENTRY_IGNORE_SIGNALS,
    FlushSignalHandlers = ENTRY_FLUSH_SIGNAL_HANDLERS,
    KernelSigaction = ENTRY_KERNEL_SIGACTION,
    DoSigaction = ENTRY_DO_SIGACTION,
    SetTaskBlocked = ENTRY_SET_TASK_BLOCKED,
    SetCurrentBlocked = ENTRY_SET_CURRENT_BLOCKED,
    SetCurrentBlockedRaw = ENTRY_SET_CURRENT_BLOCKED_RAW,
    Sigprocmask = ENTRY_SIGPROCMASK,
    CheckPtraceOptions = ENTRY_CHECK_PTRACE_OPTIONS,
    PtraceSetoptions = ENTRY_PTRACE_SETOPTIONS,
    PtraceGetsiginfo = ENTRY_PTRACE_GETSIGINFO,
    PtraceSetsiginfo = ENTRY_PTRACE_SETSIGINFO,
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
impl Entry {
    fn from_u32(entry: u32) -> Option<Self> {
        match entry {
            ENTRY_TASK_SET_JOBCTL_PENDING => Some(Self::TaskSetJobctlPending),
            ENTRY_TASK_CLEAR_JOBCTL_TRAPPING => Some(Self::TaskClearJobctlTrapping),
            ENTRY_TASK_CLEAR_JOBCTL_PENDING => Some(Self::TaskClearJobctlPending),
            ENTRY_TASK_PARTICIPATE_GROUP_STOP => Some(Self::TaskParticipateGroupStop),
            ENTRY_TASK_JOIN_GROUP_STOP => Some(Self::TaskJoinGroupStop),
            ENTRY_FLUSH_SIGNALS => Some(Self::FlushSignals),
            ENTRY_IGNORE_SIGNALS => Some(Self::IgnoreSignals),
            ENTRY_FLUSH_SIGNAL_HANDLERS => Some(Self::FlushSignalHandlers),
            ENTRY_KERNEL_SIGACTION => Some(Self::KernelSigaction),
            ENTRY_DO_SIGACTION => Some(Self::DoSigaction),
            ENTRY_SET_TASK_BLOCKED => Some(Self::SetTaskBlocked),
            ENTRY_SET_CURRENT_BLOCKED => Some(Self::SetCurrentBlocked),
            ENTRY_SET_CURRENT_BLOCKED_RAW => Some(Self::SetCurrentBlockedRaw),
            ENTRY_SIGPROCMASK => Some(Self::Sigprocmask),
            ENTRY_CHECK_PTRACE_OPTIONS => Some(Self::CheckPtraceOptions),
            ENTRY_PTRACE_SETOPTIONS => Some(Self::PtraceSetoptions),
            ENTRY_PTRACE_GETSIGINFO => Some(Self::PtraceGetsiginfo),
            ENTRY_PTRACE_SETSIGINFO => Some(Self::PtraceSetsiginfo),
            _ => None,
        }
    }

    const fn index(self) -> usize {
        self as usize - 1
    }
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
const ENTRY_COUNT: usize = 18;
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 4;
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static COUNTS: [AtomicU32; ENTRY_COUNT * STAGE_COUNT] =
    [const { AtomicU32::new(0) }; ENTRY_COUNT * STAGE_COUNT];
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static FAIL_ENTRY: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static FAIL_STAGE: AtomicU32 = AtomicU32::new(u32::MAX);
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static FAIL_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static CAPTURE_TASK: AtomicUsize = AtomicUsize::new(0);
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static CAPTURE_ISOLATED: AtomicBool = AtomicBool::new(true);
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
static FAILURES: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
fn current_task_address() -> usize {
    // SAFETY: This function returns the current task address without
    // dereferencing it.
    unsafe { bindings::get_current() as usize }
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
fn capture_matches() -> bool {
    !CAPTURE_ISOLATED.load(Ordering::Acquire)
        || (CAPTURE_ACTIVE.load(Ordering::Acquire)
            && CAPTURE_TASK.load(Ordering::Relaxed) == current_task_address())
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
fn record(entry: Entry, stage: u32) {
    if !CAPTURE_ACTIVE.load(Ordering::Acquire) || !capture_matches() {
        return;
    }
    let index = entry.index() * STAGE_COUNT + stage as usize;
    COUNTS[index].fetch_add(1, Ordering::Relaxed);
}

#[cfg(not(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST))]
fn record(_entry: Entry, _stage: u32) {}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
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

#[cfg(not(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST))]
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

fn sig_ign() -> Handler {
    // SAFETY: The helper returns the retained ignored-signal value.
    unsafe { bindings::rust_helper_signal_control_sig_ign() }
}

fn sig_dfl() -> Handler {
    // SAFETY: The helper returns the retained default-signal value.
    unsafe { bindings::rust_helper_signal_control_sig_dfl() }
}

/// Sets job-control pending bits under the signal-handler lock.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its signal-handler lock.
#[export]
unsafe extern "C" fn task_set_jobctl_pending(task: *mut Task, mask: c_ulong) -> bool {
    let entry = Entry::TaskSetJobctlPending;
    if !admit(entry) || !progress(entry) {
        return false;
    }

    // SAFETY: The caller supplies the original job-control mask contract.
    unsafe { bindings::rust_helper_signal_control_check_set_mask(mask) };

    // SAFETY: The signal-handler lock keeps the task and its state live.
    if unsafe { signal_task_freezer::fatal_signal_pending(task) } != 0
        // SAFETY: The signal-handler lock keeps the task flags stable.
        || unsafe { (*task).flags } & PF_EXITING != 0
    {
        complete(entry);
        return false;
    }

    if mask & JOBCTL_STOP_SIGMASK != 0 {
        // SAFETY: The signal-handler lock protects job-control state.
        unsafe { (*task).jobctl &= !JOBCTL_STOP_SIGMASK };
    }
    // SAFETY: The signal-handler lock protects job-control state.
    unsafe { (*task).jobctl |= mask };
    complete(entry);
    true
}

/// Clears a pending tracing handshake and wakes its waiter.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its signal-handler lock.
#[export]
unsafe extern "C" fn task_clear_jobctl_trapping(task: *mut Task) {
    let entry = Entry::TaskClearJobctlTrapping;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The signal-handler lock protects job-control state.
    if unsafe { (*task).jobctl } & bindings::JOBCTL_TRAPPING as c_ulong != 0 {
        // SAFETY: The signal-handler lock protects job-control state.
        unsafe { (*task).jobctl &= !(bindings::JOBCTL_TRAPPING as c_ulong) };
        // SAFETY: The helper supplies the original memory barrier.
        unsafe { bindings::rust_helper_signal_control_mb() };
        // SAFETY: The task remains live under the signal-handler lock.
        unsafe { bindings::rust_helper_signal_control_wake_jobctl_trapping(task) };
    }
    complete(entry);
}

/// Clears job-control pending bits.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its signal-handler lock.
#[export]
unsafe extern "C" fn task_clear_jobctl_pending(task: *mut Task, mask: c_ulong) {
    let entry = Entry::TaskClearJobctlPending;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The caller supplies the original job-control mask contract.
    unsafe { bindings::rust_helper_signal_control_check_clear_mask(mask) };

    let mut clear = mask;
    if clear & JOBCTL_STOP_PENDING != 0 {
        clear |= JOBCTL_STOP_CONSUME | JOBCTL_STOP_DEQUEUED;
    }
    // SAFETY: The signal-handler lock protects job-control state.
    unsafe { (*task).jobctl &= !clear };

    // SAFETY: The signal-handler lock protects job-control state.
    if unsafe { (*task).jobctl } & JOBCTL_PENDING_MASK == 0 {
        // SAFETY: The task remains live under the signal-handler lock.
        unsafe { task_clear_jobctl_trapping(task) };
    }
    complete(entry);
}

/// Consumes one group-stop participant's pending state.
///
/// # Safety
///
/// `task` must remain live and the caller must hold its signal-handler lock.
#[export]
unsafe extern "C" fn task_participate_group_stop(task: *mut Task) -> bool {
    let entry = Entry::TaskParticipateGroupStop;
    if !admit(entry) || !progress(entry) {
        return false;
    }

    // SAFETY: The signal-handler lock keeps the task and signal live.
    let sig = unsafe { (*task).signal };
    // SAFETY: The signal-handler lock protects job-control state.
    let consume = unsafe { (*task).jobctl } & JOBCTL_STOP_CONSUME != 0;
    // SAFETY: The signal-handler lock protects job-control state.
    let stop_pending = unsafe { (*task).jobctl } & JOBCTL_STOP_PENDING != 0;
    // SAFETY: The helper emits the original one-shot invariant warning.
    unsafe { bindings::rust_helper_signal_control_warn_once(!stop_pending) };

    // SAFETY: The task remains live under the signal-handler lock.
    unsafe { task_clear_jobctl_pending(task, JOBCTL_STOP_PENDING) };
    if !consume {
        complete(entry);
        return false;
    }

    // SAFETY: The signal-handler lock keeps the signal state live.
    let count = unsafe { (*sig).group_stop_count };
    // SAFETY: The helper emits the original one-shot invariant warning.
    unsafe { bindings::rust_helper_signal_control_warn_once(count == 0) };
    if count != 0 {
        // SAFETY: The signal-handler lock protects group-stop accounting.
        unsafe { (*sig).group_stop_count = count - 1 };
    }

    // SAFETY: The signal-handler lock protects group-stop state.
    if unsafe { (*sig).group_stop_count } == 0
        // SAFETY: The signal-handler lock protects signal flags.
        && unsafe { (*sig).flags } & SIGNAL_STOP_STOPPED == 0
    {
        // SAFETY: The helper updates signal flags with the retained ordering.
        unsafe { bindings::rust_helper_signal_control_set_stop_flags(sig, SIGNAL_STOP_STOPPED) };
        complete(entry);
        return true;
    }
    complete(entry);
    false
}

/// Makes a new thread join the current group stop.
///
/// # Safety
///
/// `task` must be the new live thread while `current` is the forking task.
#[export]
unsafe extern "C" fn task_join_group_stop(task: *mut Task) {
    let entry = Entry::TaskJoinGroupStop;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The caller runs in task context.
    let current = unsafe { bindings::get_current() };
    // SAFETY: The forking task keeps its state live.
    let mut mask = unsafe { (*current).jobctl & JOBCTL_STOP_SIGMASK };
    // SAFETY: The forking task keeps its signal live.
    let sig = unsafe { (*current).signal };
    // SAFETY: The signal-handler lock protects group-stop accounting.
    if unsafe { (*sig).group_stop_count } != 0 {
        // SAFETY: The signal-handler lock protects group-stop accounting.
        unsafe { (*sig).group_stop_count += 1 };
        mask |= JOBCTL_STOP_CONSUME;
    // SAFETY: The signal-handler lock protects signal flags.
    } else if unsafe { (*sig).flags } & SIGNAL_STOP_STOPPED == 0 {
        complete(entry);
        return;
    }

    // SAFETY: The new task remains live under the signal-handler lock.
    unsafe { task_set_jobctl_pending(task, mask | JOBCTL_STOP_PENDING) };
    complete(entry);
}

/// Flushes local and shared pending signals for a task.
///
/// # Safety
///
/// `task` must remain live while its signal-handler state is accessed.
#[export]
unsafe extern "C" fn flush_signals(task: *mut Task) {
    let entry = Entry::FlushSignals;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The helper acquires the task's signal-handler lock.
    let flags = unsafe { bindings::rust_helper_signal_control_lock_sighand(task) };
    // SAFETY: The task is live under the signal-handler lock.
    unsafe { bindings::rust_helper_signal_control_clear_sigpending_flag(task) };
    // SAFETY: The signal-handler lock protects the local pending queue.
    unsafe { bindings::flush_sigqueue(ptr::addr_of_mut!((*task).pending)) };
    // SAFETY: The signal-handler lock protects the shared pending queue.
    unsafe { bindings::flush_sigqueue(ptr::addr_of_mut!((*(*task).signal).shared_pending)) };
    // SAFETY: The helper releases the matching signal-handler lock.
    unsafe { bindings::rust_helper_signal_control_unlock_sighand(task, flags) };
    complete(entry);
}

/// Makes every signal use the retained ignored-handler state.
///
/// # Safety
///
/// `task` must remain live while its signal-handler state is accessed.
#[export]
unsafe extern "C" fn ignore_signals(task: *mut Task) {
    let entry = Entry::IgnoreSignals;
    if !admit(entry) || !progress(entry) {
        return;
    }

    let ignored = sig_ign();
    for index in 0..NSIG {
        // SAFETY: The task remains live and `index` is within the action array.
        unsafe {
            (*(*task).sighand).action[index].sa.sa_handler = ignored;
        }
    }
    // SAFETY: The task remains live and owns its pending queues.
    unsafe { flush_signals(task) };
    complete(entry);
}

/// Resets a task's signal actions and clears their masks and restorers.
///
/// # Safety
///
/// `task` must remain live while its signal-handler state is accessed.
#[export]
unsafe extern "C" fn flush_signal_handlers(task: *mut Task, force_default: c_int) {
    let entry = Entry::FlushSignalHandlers;
    if !admit(entry) || !progress(entry) {
        return;
    }

    let default = sig_dfl();
    // SAFETY: The task remains live and its action array is stable.
    let actions = unsafe { ptr::addr_of_mut!((*(*task).sighand).action) };
    for index in (0..NSIG).rev() {
        // SAFETY: `index` is within the signal action array.
        let action = unsafe { ptr::addr_of_mut!((*actions)[index]) };
        // SAFETY: The task remains live while the action is reset.
        if force_default != 0
            // SAFETY: The task remains live while the handler is inspected.
            || !unsafe {
                bindings::rust_helper_signal_control_handler_is_ign(
                    (*action).sa.sa_handler,
                )
            }
        {
            // SAFETY: The task remains live while the action is reset.
            unsafe { (*action).sa.sa_handler = default };
        }
        // SAFETY: The task remains live while the action is reset.
        unsafe { (*action).sa.sa_flags = 0 };
        // SAFETY: The helper clears the architecture restorer when present.
        unsafe { bindings::rust_helper_signal_control_clear_action_restorer(action) };
        // SAFETY: The action mask is live and mutable.
        unsafe {
            bindings::rust_helper_signal_control_sig_empty(ptr::addr_of_mut!((*action).sa.sa_mask))
        };
    }
    complete(entry);
}

/// Changes one signal action on the current task.
///
/// # Safety
///
/// The caller must run in task context with valid signal action storage.
#[export]
unsafe extern "C" fn kernel_sigaction(sig: c_int, action: Handler) {
    let entry = Entry::KernelSigaction;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The caller runs in task context.
    let current = unsafe { bindings::get_current() };
    // SAFETY: This recreates the original spin-lock contract.
    unsafe { bindings::rust_helper_signal_control_lock_current_sighand() };
    // SAFETY: The signal-handler lock protects the action table.
    unsafe {
        (*(*current).sighand).action[(sig - 1) as usize]
            .sa
            .sa_handler = action;
    }
    // SAFETY: The helper performs the original handler comparison.
    if unsafe { bindings::rust_helper_signal_control_handler_is_ign(action) } {
        let mut mask = MaybeUninit::<Sigset>::uninit();
        // SAFETY: `mask` is writable and the helper initializes every word.
        unsafe { bindings::rust_helper_signal_control_sig_empty(mask.as_mut_ptr()) };
        // SAFETY: `mask` was initialized and remains live.
        unsafe { bindings::rust_helper_signal_control_sig_add(mask.as_mut_ptr(), sig) };
        // SAFETY: The signal-handler lock protects the shared pending queue.
        unsafe {
            bindings::rust_helper_signal_control_flush_sigqueue_mask(
                current,
                mask.as_mut_ptr(),
                ptr::addr_of_mut!((*(*current).signal).shared_pending),
            )
        };
        // SAFETY: The signal-handler lock protects the local pending queue.
        unsafe {
            bindings::rust_helper_signal_control_flush_sigqueue_mask(
                current,
                mask.as_mut_ptr(),
                ptr::addr_of_mut!((*current).pending),
            )
        };
        // SAFETY: The signal-handler lock is held and pending state is live.
        unsafe { signal_pending_recalc::recalc_sigpending() };
    }
    // SAFETY: The helper releases the matching current-task spin lock.
    unsafe { bindings::rust_helper_signal_control_unlock_current_sighand() };
    complete(entry);
}

/// Installs or reads one signal action with complete validation and ordering.
///
/// # Safety
///
/// Non-null `act` and `oact` must point to valid live action storage.
#[export]
unsafe extern "C" fn do_sigaction(sig: c_int, act: *mut Sigaction, oact: *mut Sigaction) -> c_int {
    let entry = Entry::DoSigaction;
    if !admit(entry) || !progress(entry) {
        return -(bindings::EINVAL as c_int);
    }

    let valid = signal_queue_state::valid_signal(sig as usize);
    // SAFETY: The helper classifies the signal bit without modification.
    let kernel_only = unsafe { bindings::rust_helper_signal_control_sig_kernel_only(sig) };
    if valid == 0 || sig < 1 || (!act.is_null() && kernel_only) {
        complete(entry);
        return -(bindings::EINVAL as c_int);
    }

    // Keep the original invariant that user-visible flags never claim
    // support for the internal unsupported flag.
    const { assert!(UAPI_SA_FLAGS & SA_UNSUPPORTED == 0) };

    // SAFETY: The caller runs in task context.
    let current = unsafe { bindings::get_current() };
    // SAFETY: Signal validation guarantees an in-bounds action index.
    let action = unsafe { ptr::addr_of_mut!((*(*current).sighand).action[(sig - 1) as usize]) };

    // SAFETY: This recreates the original spin-lock contract.
    unsafe { bindings::rust_helper_signal_control_lock_current_sighand() };
    // SAFETY: The signal-handler lock protects the action flags.
    if unsafe { (*action).sa.sa_flags } & SA_IMMUTABLE != 0 {
        // SAFETY: The helper releases the matching current-task spin lock.
        unsafe { bindings::rust_helper_signal_control_unlock_current_sighand() };
        complete(entry);
        return -(bindings::EINVAL as c_int);
    }
    if !oact.is_null() {
        // SAFETY: `oact` is valid and `action` is live under the lock.
        unsafe { ptr::write(oact, ptr::read(action)) };
    }

    if !act.is_null() {
        // SAFETY: `act` is live and mutable.
        unsafe { (*act).sa.sa_flags &= UAPI_SA_FLAGS };
    }
    if !oact.is_null() {
        // SAFETY: `oact` is live and mutable.
        unsafe { (*oact).sa.sa_flags &= UAPI_SA_FLAGS };
    }
    // SAFETY: The retained architecture ABI callback accepts either pointer.
    unsafe { bindings::sigaction_compat_abi(act, oact) };

    if !act.is_null() {
        // SAFETY: The helper performs the original handler comparison.
        let was_ignored =
            unsafe { bindings::rust_helper_signal_control_handler_is_ign((*action).sa.sa_handler) };
        // SAFETY: The helper removes the two unmaskable signal bits.
        unsafe {
            bindings::rust_helper_signal_control_sig_remove_unblockable(ptr::addr_of_mut!(
                (*act).sa.sa_mask
            ))
        };
        // SAFETY: Both action objects are valid and `action` is mutable.
        unsafe { ptr::write(action, ptr::read(act)) };
        // SAFETY: The signal-handler lock protects the installed action.
        let handler = unsafe { (*action).sa.sa_handler };
        // SAFETY: The helper applies the retained ignored-signal policy.
        if unsafe { bindings::rust_helper_signal_control_sig_handler_ignored(handler, sig) } {
            let mut mask = MaybeUninit::<Sigset>::uninit();
            // SAFETY: `mask` is writable and the helper initializes every word.
            unsafe { bindings::rust_helper_signal_control_sig_empty(mask.as_mut_ptr()) };
            // SAFETY: `mask` was initialized and remains live.
            unsafe { bindings::rust_helper_signal_control_sig_add(mask.as_mut_ptr(), sig) };
            // SAFETY: The signal-handler lock protects the shared queue.
            unsafe {
                bindings::rust_helper_signal_control_flush_sigqueue_mask(
                    current,
                    mask.as_mut_ptr(),
                    ptr::addr_of_mut!((*(*current).signal).shared_pending),
                )
            };
            // SAFETY: The signal-handler lock keeps the group list stable.
            let mut thread =
                unsafe { bindings::rust_helper_signal_control_first_thread((*current).signal) };
            while !thread.is_null() {
                // SAFETY: The group thread remains live under the signal lock.
                unsafe {
                    bindings::rust_helper_signal_control_flush_sigqueue_mask(
                        current,
                        mask.as_mut_ptr(),
                        ptr::addr_of_mut!((*thread).pending),
                    )
                };
                // SAFETY: The group list remains stable under the signal lock.
                thread = unsafe { bindings::rust_helper_signal_control_next_thread(thread) };
            }
        } else if was_ignored {
            // SAFETY: The signal-handler lock is held on the live task.
            unsafe { bindings::rust_helper_signal_control_posix_unignore(current, sig) };
        }
    }

    // SAFETY: The helper releases the matching current-task spin lock.
    unsafe { bindings::rust_helper_signal_control_unlock_current_sighand() };
    complete(entry);
    0
}

/// Replaces a task's blocked mask under its signal-handler lock.
///
/// # Safety
///
/// `task` must be current, both pointers must be valid, and the caller must
/// hold the signal-handler lock.
#[export]
unsafe extern "C" fn __set_task_blocked(task: *mut Task, newset: *const Sigset) {
    let entry = Entry::SetTaskBlocked;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The task remains live under the caller's signal-handler lock.
    let pending = unsafe { signal_task_freezer::task_sigpending(task) } != 0;
    // SAFETY: The task remains live under the caller's signal-handler lock.
    let group_empty = unsafe { bindings::rust_helper_signal_control_thread_group_empty(task) };
    if pending && !group_empty {
        // SAFETY: This entry is called only on current, as retained by C.
        let current = unsafe { bindings::get_current() };
        let mut newblocked = MaybeUninit::<Sigset>::uninit();
        // SAFETY: The helper writes `newset & current->blocked` to the output.
        unsafe {
            bindings::rust_helper_signal_control_sig_andnot(
                newblocked.as_mut_ptr(),
                newset,
                ptr::addr_of!((*current).blocked),
            )
        };
        // SAFETY: The caller holds the signal lock and all signal state is live.
        unsafe { signal_retarget::retarget_shared_pending(task, newblocked.as_mut_ptr()) };
    }
    // SAFETY: The task and replacement mask are live.
    unsafe { ptr::write(ptr::addr_of_mut!((*task).blocked), ptr::read(newset)) };
    // SAFETY: The signal-handler lock is held and pending state is live.
    unsafe { signal_pending_recalc::recalc_sigpending() };
    complete(entry);
}

/// Installs a current-task blocked mask after removing unmaskable signals.
///
/// # Safety
///
/// `newset` must point to valid writable signal-mask storage.
#[export]
unsafe extern "C" fn set_current_blocked(newset: *mut Sigset) {
    let entry = Entry::SetCurrentBlocked;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The helper removes SIGKILL and SIGSTOP from the live mask.
    unsafe { bindings::rust_helper_signal_control_sig_remove_unblockable(newset) };
    // SAFETY: The mask remains live and is read without modification.
    unsafe { __set_current_blocked(newset) };
    complete(entry);
}

/// Installs a current-task blocked mask with the original change test.
///
/// # Safety
///
/// `newset` must point to a live signal mask.
#[export]
unsafe extern "C" fn __set_current_blocked(newset: *const Sigset) {
    let entry = Entry::SetCurrentBlockedRaw;
    if !admit(entry) || !progress(entry) {
        return;
    }

    // SAFETY: The caller runs in task context.
    let task = unsafe { bindings::get_current() };
    // SAFETY: Both masks are live while the task is current.
    if unsafe {
        bindings::rust_helper_signal_control_sig_equal(ptr::addr_of!((*task).blocked), newset)
    } {
        complete(entry);
        return;
    }

    // SAFETY: This recreates the original spin-lock contract.
    unsafe { bindings::rust_helper_signal_control_lock_current_sighand() };
    // SAFETY: The signal-handler lock protects task and pending state.
    unsafe { __set_task_blocked(task, newset) };
    // SAFETY: The helper releases the matching current-task spin lock.
    unsafe { bindings::rust_helper_signal_control_unlock_current_sighand() };
    complete(entry);
}

/// Changes the current task's blocked mask with block, unblock, or replace.
///
/// # Safety
///
/// Non-null `set` and `oldset` must point to valid writable signal masks.
#[export]
unsafe extern "C" fn sigprocmask(how: c_int, set: *mut Sigset, oldset: *mut Sigset) -> c_int {
    let entry = Entry::Sigprocmask;
    if !admit(entry) || !progress(entry) {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: The caller runs in task context.
    let task = unsafe { bindings::get_current() };
    if !oldset.is_null() {
        // SAFETY: `oldset` is writable and the task mask remains live.
        unsafe { ptr::write(oldset, ptr::read(ptr::addr_of!((*task).blocked))) };
    }

    let mut newset = MaybeUninit::<Sigset>::uninit();
    match how as c_uint {
        bindings::SIG_BLOCK => {
            // SAFETY: All three masks are live and non-overlapping.
            unsafe {
                bindings::rust_helper_signal_control_sig_or(
                    newset.as_mut_ptr(),
                    ptr::addr_of!((*task).blocked),
                    set,
                )
            };
        }
        bindings::SIG_UNBLOCK => {
            // SAFETY: All three masks are live and non-overlapping.
            unsafe {
                bindings::rust_helper_signal_control_sig_andnot(
                    newset.as_mut_ptr(),
                    ptr::addr_of!((*task).blocked),
                    set,
                )
            };
        }
        bindings::SIG_SETMASK => {
            // SAFETY: `set` and the output storage are live.
            unsafe { ptr::write(newset.as_mut_ptr(), ptr::read(set)) };
        }
        _ => {
            complete(entry);
            return -(bindings::EINVAL as c_int);
        }
    }

    // SAFETY: The output mask was initialized by the selected operation.
    unsafe { __set_current_blocked(newset.as_ptr()) };
    complete(entry);
    0
}

/// Validates one requested ptrace option mask.
///
/// # Safety
///
/// The function reads only the current task's retained security state.
#[export]
unsafe extern "C" fn check_ptrace_options(data: c_ulong) -> c_int {
    let entry = Entry::CheckPtraceOptions;
    if !admit(entry) || !progress(entry) {
        return -(bindings::EINVAL as c_int);
    }

    if data & !PTRACE_O_MASK != 0 {
        complete(entry);
        return -(bindings::EINVAL as c_int);
    }

    if data & PTRACE_O_SUSPEND_SECCOMP != 0 {
        let seccomp_supported = cfg!(CONFIG_CHECKPOINT_RESTORE) || cfg!(CONFIG_SECCOMP);
        if !seccomp_supported {
            complete(entry);
            return -(bindings::EINVAL as c_int);
        }
        // SAFETY: Capability checking reads the current task credentials.
        if !unsafe { bindings::capable(CAP_SYS_ADMIN) } {
            complete(entry);
            return -(bindings::EPERM as c_int);
        }
        // SAFETY: The helper reads the current task seccomp mode.
        let mode = unsafe { bindings::rust_helper_signal_control_seccomp_mode() };
        // SAFETY: The caller runs in task context.
        let current = unsafe { bindings::get_current() };
        // SAFETY: Seccomp state is live while the task is current.
        if mode != SECCOMP_MODE_DISABLED || unsafe { (*current).ptrace } & PT_SUSPEND_SECCOMP != 0 {
            complete(entry);
            return -(bindings::EPERM as c_int);
        }
    }

    complete(entry);
    0
}

/// Replaces all ptrace option bits in one child state update.
///
/// # Safety
///
/// `child` must remain live while its ptrace flags are updated.
#[export]
unsafe extern "C" fn ptrace_setoptions(child: *mut Task, data: c_ulong) -> c_int {
    let entry = Entry::PtraceSetoptions;
    if !admit(entry) || !progress(entry) {
        return -(bindings::EINVAL as c_int);
    }

    // SAFETY: Option validation reads current security state and task data.
    let ret = unsafe { check_ptrace_options(data) };
    if ret != 0 {
        complete(entry);
        return ret;
    }

    // SAFETY: The child remains live for the complete update.
    let mut flags = unsafe { (*child).ptrace };
    let mask = (PTRACE_O_MASK as c_uint) << PT_OPT_FLAG_SHIFT;
    flags &= !mask;
    flags |= (data as c_uint) << PT_OPT_FLAG_SHIFT;
    // SAFETY: One assignment avoids an intermediate option state.
    unsafe { (*child).ptrace = flags };
    complete(entry);
    0
}

/// Copies a child's saved siginfo into retained test storage.
///
/// # Safety
///
/// `child` must remain live and `info` must point to writable storage.
#[export]
unsafe extern "C" fn ptrace_getsiginfo(child: *mut Task, info: *mut KernelSiginfo) -> c_int {
    let entry = Entry::PtraceGetsiginfo;
    if !admit(entry) || !progress(entry) {
        return -(bindings::ESRCH as c_int);
    }

    let mut flags: c_ulong = 0;
    // SAFETY: This recreates the race-safe task signal-handler lock.
    let inserted = unsafe { bindings::lock_task_sighand(child, &mut flags) };
    if inserted.is_null() {
        complete(entry);
        return -(bindings::ESRCH as c_int);
    }

    // SAFETY: The signal-handler lock keeps the saved pointer stable.
    let source = unsafe { (*child).last_siginfo };
    let error = if source.is_null() {
        -(bindings::EINVAL as c_int)
    } else {
        // SAFETY: Both inputs are live and `info` is writable.
        unsafe { bindings::rust_helper_signal_control_copy_siginfo(info, source) };
        0
    };
    // SAFETY: This releases the lock returned by `lock_task_sighand`.
    unsafe { bindings::rust_helper_signal_control_unlock_task_sighand(child, flags) };
    complete(entry);
    error
}

/// Replaces a child's saved siginfo under its signal-handler lock.
///
/// # Safety
///
/// `child` must remain live and `info` must point to live source storage.
#[export]
unsafe extern "C" fn ptrace_setsiginfo(child: *mut Task, info: *const KernelSiginfo) -> c_int {
    let entry = Entry::PtraceSetsiginfo;
    if !admit(entry) || !progress(entry) {
        return -(bindings::ESRCH as c_int);
    }

    let mut flags: c_ulong = 0;
    // SAFETY: This recreates the race-safe task signal-handler lock.
    let inserted = unsafe { bindings::lock_task_sighand(child, &mut flags) };
    if inserted.is_null() {
        complete(entry);
        return -(bindings::ESRCH as c_int);
    }

    // SAFETY: The signal-handler lock keeps the saved pointer stable.
    let destination = unsafe { (*child).last_siginfo };
    let error = if destination.is_null() {
        -(bindings::EINVAL as c_int)
    } else {
        // SAFETY: Both inputs are live and `destination` is writable.
        unsafe { bindings::rust_helper_signal_control_copy_siginfo(destination, info) };
        0
    };
    // SAFETY: This releases the lock returned by `lock_task_sighand`.
    unsafe { bindings::rust_helper_signal_control_unlock_task_sighand(child, flags) };
    complete(entry);
    error
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
fn observe_synthetic(entry: Entry) {
    CAPTURE_ACTIVE.store(true, Ordering::Release);
    record(entry, STAGE_ENTRY);
    record(entry, STAGE_PROGRESS);
    complete(entry);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Clears focused counters and armed failure state.
#[export]
extern "C" fn rust_signal_control_test_reset() {
    for counter in &COUNTS {
        counter.store(0, Ordering::Relaxed);
    }
    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(u32::MAX, Ordering::Relaxed);
    FAIL_TASK.store(0, Ordering::Relaxed);
    FAILURES.store(0, Ordering::Relaxed);
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Selects unrestricted or current-task-isolated observation.
#[export]
extern "C" fn rust_signal_control_test_scope(isolated: bool) {
    CAPTURE_ACTIVE.store(false, Ordering::Release);
    CAPTURE_ISOLATED.store(isolated, Ordering::Release);
    if isolated {
        CAPTURE_TASK.store(current_task_address(), Ordering::Relaxed);
    } else {
        CAPTURE_TASK.store(0, Ordering::Relaxed);
    }
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Opens or closes an explicit production-call observation window.
#[export]
extern "C" fn rust_signal_control_test_capture(active: bool) {
    CAPTURE_ACTIVE.store(active, Ordering::Release);
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Arms one entry or progress failure for the current task.
#[export]
extern "C" fn rust_signal_control_test_fail_next(entry: u32, stage: u32) {
    if Entry::from_u32(entry).is_none() || stage >= STAGE_COUNT as u32 {
        return;
    }

    FAIL_ENTRY.store(0, Ordering::Relaxed);
    FAIL_STAGE.store(stage, Ordering::Relaxed);
    FAIL_TASK.store(current_task_address(), Ordering::Relaxed);
    FAIL_ENTRY.store(entry, Ordering::Release);
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Returns the number of consumed injected failures.
#[export]
extern "C" fn rust_signal_control_test_failure_count() -> u32 {
    FAILURES.load(Ordering::Acquire)
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Returns one focused entry and stage observation count.
#[export]
extern "C" fn rust_signal_control_test_count(entry: u32, stage: u32) -> u32 {
    let Some(entry) = Entry::from_u32(entry) else {
        return 0;
    };
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    COUNTS[entry.index() * STAGE_COUNT + stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Returns whether no injected failure or observation state remains.
#[export]
extern "C" fn rust_signal_control_test_state_clear() -> bool {
    FAIL_ENTRY.load(Ordering::Acquire) == 0
        && FAIL_STAGE.load(Ordering::Acquire) == u32::MAX
        && FAIL_TASK.load(Ordering::Acquire) == 0
        && FAILURES.load(Ordering::Acquire) == 0
        && !CAPTURE_ACTIVE.load(Ordering::Acquire)
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Drives one direct entry after the caller arms an early failure.
///
/// # Safety
///
/// The caller must arm an entry or progress failure for `entry`. Every path
/// consumes that failure before argument dereference or state mutation.
#[export]
unsafe extern "C" fn rust_signal_control_test_exercise(entry: u32) {
    let Some(entry) = Entry::from_u32(entry) else {
        return;
    };

    CAPTURE_ACTIVE.store(true, Ordering::Release);
    // SAFETY: Each entry is armed to fail before dereferencing invalid
    // arguments or changing live signal state.
    unsafe {
        match entry {
            Entry::TaskSetJobctlPending => {
                let _ = task_set_jobctl_pending(ptr::null_mut(), 0);
            }
            Entry::TaskClearJobctlTrapping => {
                task_clear_jobctl_trapping(ptr::null_mut());
            }
            Entry::TaskClearJobctlPending => {
                task_clear_jobctl_pending(ptr::null_mut(), 0);
            }
            Entry::TaskParticipateGroupStop => {
                let _ = task_participate_group_stop(ptr::null_mut());
            }
            Entry::TaskJoinGroupStop => {
                task_join_group_stop(ptr::null_mut());
            }
            Entry::FlushSignals => {
                flush_signals(ptr::null_mut());
            }
            Entry::IgnoreSignals => {
                ignore_signals(ptr::null_mut());
            }
            Entry::FlushSignalHandlers => {
                flush_signal_handlers(ptr::null_mut(), 0);
            }
            Entry::KernelSigaction => {
                kernel_sigaction(0, sig_ign());
            }
            Entry::DoSigaction => {
                let _ = do_sigaction(0, ptr::null_mut(), ptr::null_mut());
            }
            Entry::SetTaskBlocked => {
                __set_task_blocked(ptr::null_mut(), ptr::null());
            }
            Entry::SetCurrentBlocked => {
                set_current_blocked(ptr::null_mut());
            }
            Entry::SetCurrentBlockedRaw => {
                __set_current_blocked(ptr::null());
            }
            Entry::Sigprocmask => {
                let _ = sigprocmask(0, ptr::null_mut(), ptr::null_mut());
            }
            Entry::CheckPtraceOptions => {
                let _ = check_ptrace_options(0);
            }
            Entry::PtraceSetoptions => {
                let _ = ptrace_setoptions(ptr::null_mut(), 0);
            }
            Entry::PtraceGetsiginfo => {
                let _ = ptrace_getsiginfo(ptr::null_mut(), ptr::null_mut());
            }
            Entry::PtraceSetsiginfo => {
                let _ = ptrace_setsiginfo(ptr::null_mut(), ptr::null());
            }
        }
    }
    CAPTURE_ACTIVE.store(false, Ordering::Release);
}

#[cfg(CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST)]
/// Observes every entry and stage through the shared synthetic state path.
#[export]
extern "C" fn rust_signal_control_test_observe_all() {
    for entry in [
        Entry::TaskSetJobctlPending,
        Entry::TaskClearJobctlTrapping,
        Entry::TaskClearJobctlPending,
        Entry::TaskParticipateGroupStop,
        Entry::TaskJoinGroupStop,
        Entry::FlushSignals,
        Entry::IgnoreSignals,
        Entry::FlushSignalHandlers,
        Entry::KernelSigaction,
        Entry::DoSigaction,
        Entry::SetTaskBlocked,
        Entry::SetCurrentBlocked,
        Entry::SetCurrentBlockedRaw,
        Entry::Sigprocmask,
        Entry::CheckPtraceOptions,
        Entry::PtraceSetoptions,
        Entry::PtraceGetsiginfo,
        Entry::PtraceSetsiginfo,
    ] {
        observe_synthetic(entry);
    }
}

const _: () = {
    assert!(Entry::TaskSetJobctlPending as u32 == 1);
    assert!(Entry::PtraceSetsiginfo as u32 == 18);
    assert!(STAGE_COMPLETE == 3);
};
