// SPDX-License-Identifier: GPL-2.0-only

//! Native pending-signal delivery loop.
//!
//! Rust owns notification retries, terminal group-exit detection, job-control
//! handling, ptrace dispatch, action selection, group-stop entry, fatal-signal
//! handling, and the final tagged-address decision. C retains signal queues,
//! locks, scheduling, ptrace stop, coredump, and architecture primitives.

use crate::bindings;
use crate::ffi::c_int;
use core::ptr;
use macros::export;

#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type KernelSignal = bindings::ksignal;

enum Delivery {
    Signal(c_int),
    UserWorker,
}

const CLD_CONTINUED: c_int = bindings::CLD_CONTINUED as c_int;
const CLD_STOPPED: c_int = bindings::CLD_STOPPED as c_int;
const PIDTYPE_PID: u32 = bindings::pid_type_PIDTYPE_PID;
const SIGKILL: c_int = bindings::SIGKILL as c_int;
const SIGSTOP: c_int = bindings::SIGSTOP as c_int;
const SIGNAL_CLD_CONTINUED: u32 = bindings::SIGNAL_CLD_CONTINUED;

#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static INITIAL_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static CLD_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static TERMINAL_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static STOP_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static TRAP_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static FREEZE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static DEQUEUE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static PTRACE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static ACTION_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static IGNORE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static HANDLER_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static DEFAULT_IGNORE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static GROUP_STOP_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static FATAL_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static EMPTY_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
static DELIVERY_COUNT: AtomicU32 = AtomicU32::new(0);

#[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
#[export]
extern "C" fn rust_signal_delivery_test_reset() {
    INITIAL_COUNT.store(0, Ordering::Relaxed);
    CLD_COUNT.store(0, Ordering::Relaxed);
    TERMINAL_COUNT.store(0, Ordering::Relaxed);
    STOP_COUNT.store(0, Ordering::Relaxed);
    TRAP_COUNT.store(0, Ordering::Relaxed);
    FREEZE_COUNT.store(0, Ordering::Relaxed);
    DEQUEUE_COUNT.store(0, Ordering::Relaxed);
    PTRACE_COUNT.store(0, Ordering::Relaxed);
    ACTION_COUNT.store(0, Ordering::Relaxed);
    IGNORE_COUNT.store(0, Ordering::Relaxed);
    HANDLER_COUNT.store(0, Ordering::Relaxed);
    DEFAULT_IGNORE_COUNT.store(0, Ordering::Relaxed);
    GROUP_STOP_COUNT.store(0, Ordering::Relaxed);
    FATAL_COUNT.store(0, Ordering::Relaxed);
    EMPTY_COUNT.store(0, Ordering::Relaxed);
    DELIVERY_COUNT.store(0, Ordering::Relaxed);
}

macro_rules! test_counter {
    ($name:ident, $counter:ident) => {
        /// Returns one native signal-delivery state counter.
        #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
        #[export]
        extern "C" fn $name() -> u32 {
            $counter.load(Ordering::Acquire)
        }
    };
}

test_counter!(rust_signal_delivery_test_initial_count, INITIAL_COUNT);
test_counter!(rust_signal_delivery_test_cld_count, CLD_COUNT);
test_counter!(rust_signal_delivery_test_terminal_count, TERMINAL_COUNT);
test_counter!(rust_signal_delivery_test_stop_count, STOP_COUNT);
test_counter!(rust_signal_delivery_test_trap_count, TRAP_COUNT);
test_counter!(rust_signal_delivery_test_freeze_count, FREEZE_COUNT);
test_counter!(rust_signal_delivery_test_dequeue_count, DEQUEUE_COUNT);
test_counter!(rust_signal_delivery_test_ptrace_count, PTRACE_COUNT);
test_counter!(rust_signal_delivery_test_action_count, ACTION_COUNT);
test_counter!(rust_signal_delivery_test_ignore_count, IGNORE_COUNT);
test_counter!(rust_signal_delivery_test_handler_count, HANDLER_COUNT);
test_counter!(
    rust_signal_delivery_test_default_ignore_count,
    DEFAULT_IGNORE_COUNT
);
test_counter!(rust_signal_delivery_test_group_stop_count, GROUP_STOP_COUNT);
test_counter!(rust_signal_delivery_test_fatal_count, FATAL_COUNT);
test_counter!(rust_signal_delivery_test_empty_count, EMPTY_COUNT);
test_counter!(rust_signal_delivery_test_delivery_count, DELIVERY_COUNT);

/// Runs the non-blocking entry checks before signal-lock acquisition.
///
/// # Safety
///
/// The caller must run in the current task's sleepable signal-delivery context.
unsafe fn prepare() -> bool {
    #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
    INITIAL_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: The current task owns its notify-signal state.
    unsafe { bindings::rust_helper_signal_delivery_clear_notify() };
    // SAFETY: Task work belongs to the current task.
    if unsafe { bindings::rust_helper_signal_delivery_task_work_pending() } {
        // SAFETY: The current task runs its own task work.
        unsafe { bindings::rust_helper_signal_delivery_task_work_run() };
    }
    // SAFETY: The signal state belongs to the current task.
    if !unsafe { bindings::rust_helper_signal_delivery_task_sigpending() } {
        return false;
    }
    // SAFETY: Uprobe policy is valid in task context.
    if unsafe { bindings::rust_helper_signal_delivery_uprobe_deny() } {
        return false;
    }
    // SAFETY: The caller is in a sleepable task context.
    unsafe { bindings::rust_helper_signal_delivery_try_to_freeze() };
    true
}

/// Reports the completed group stop or continue transition.
///
/// # Safety
///
/// The caller must hold the current task's signal lock. This function releases
/// that lock before it returns true.
unsafe fn notify_cld() -> bool {
    // SAFETY: The signal lock protects the CLD state.
    let cld = unsafe { bindings::rust_helper_signal_delivery_clear_cld() };
    if cld == 0 {
        return false;
    }

    let why = if cld & SIGNAL_CLD_CONTINUED != 0 {
        CLD_CONTINUED
    } else {
        CLD_STOPPED
    };

    // SAFETY: The caller holds the signal lock.
    unsafe { bindings::rust_helper_signal_delivery_unlock_sighand() };
    // SAFETY: The caller permits task-list read locking.
    unsafe { bindings::rust_helper_signal_delivery_read_lock_tasklist() };
    // SAFETY: The task and tracer relationship are stable under tasklist_lock.
    unsafe { bindings::rust_helper_signal_delivery_notify_parent(false, why) };
    // SAFETY: The group leader remains live under tasklist_lock.
    if unsafe { bindings::rust_helper_signal_delivery_leader_reparented() } {
        // SAFETY: The group leader remains live under tasklist_lock.
        unsafe { bindings::rust_helper_signal_delivery_notify_leader(true, why) };
    }
    // SAFETY: This releases the matching task-list read lock.
    unsafe { bindings::rust_helper_signal_delivery_read_unlock_tasklist() };

    #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
    CLD_COUNT.fetch_add(1, Ordering::Relaxed);
    true
}

/// Handles the irreversible terminal group-exit path.
///
/// # Safety
///
/// The caller must hold the current task's signal lock. `ksig` must be writable.
unsafe fn fatal(signr: c_int, ksig: *mut KernelSignal) -> bool {
    #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
    FATAL_COUNT.fetch_add(1, Ordering::Relaxed);

    // SAFETY: The caller holds the signal lock.
    unsafe { bindings::rust_helper_signal_delivery_unlock_sighand() };
    // SAFETY: The current task's freeze state is stable in task context.
    if unsafe { bindings::rust_helper_signal_delivery_cgroup_frozen() } {
        // SAFETY: A fatal exit leaves frozen accounting in fatal mode.
        unsafe { bindings::rust_helper_signal_delivery_leave_frozen(true) };
    }

    // SAFETY: The current task commits to fatal signal termination.
    unsafe { bindings::rust_helper_signal_delivery_set_signaled() };
    // SAFETY: Signal classification does not access caller-owned state.
    if unsafe { bindings::rust_helper_signal_delivery_kernel_coredump(signr) } {
        // SAFETY: The fatal-signal print policy is global and read-only here.
        if unsafe { bindings::rust_helper_signal_delivery_print_fatal() } {
            // SAFETY: The selected signal is a valid coredump signal.
            unsafe { bindings::rust_helper_signal_delivery_print_fatal_signal(signr) };
        }
        // SAFETY: The current task owns its coredump connector state.
        unsafe { bindings::rust_helper_signal_delivery_coredump_connector() };
        // SAFETY: The caller supplied writable live signal information.
        unsafe { bindings::rust_helper_signal_delivery_coredump(ksig) };
    }

    // SAFETY: User-worker cleanup requires returning to its worker loop.
    if unsafe { bindings::rust_helper_signal_delivery_user_worker() } {
        return true;
    }

    // SAFETY: A non-worker fatal signal exits the complete thread group.
    unsafe { bindings::rust_helper_signal_delivery_group_exit(signr) }
}

/// Returns the next signal action in the delivery loop.
///
/// # Safety
///
/// The caller must hold the current task's signal lock. `ksig` must be live.
unsafe fn get_signal_locked(ksig: *mut KernelSignal) -> Delivery {
    'relock: loop {
        // SAFETY: The caller permits signal-lock acquisition.
        unsafe { bindings::rust_helper_signal_delivery_lock_sighand() };

        // SAFETY: The caller now holds the signal lock.
        if unsafe { notify_cld() } {
            continue 'relock;
        }

        let delivered_signr;
        loop {
            // SAFETY: The signal lock protects the terminal group state.
            if unsafe { bindings::rust_helper_signal_delivery_group_terminal() } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                TERMINAL_COUNT.fetch_add(1, Ordering::Relaxed);

                // SAFETY: The signal lock protects the local pending set.
                unsafe { bindings::rust_helper_signal_delivery_remove_pending(SIGKILL) };
                // SAFETY: The signal lock protects the action table.
                unsafe { bindings::rust_helper_signal_delivery_trace(SIGKILL, ptr::null_mut()) };
                // SAFETY: The current task owns its pending-signal state.
                unsafe { bindings::rust_helper_signal_delivery_recalc() };
                // SAFETY: The caller supplied writable signal storage.
                return if unsafe { fatal(SIGKILL, ksig) } {
                    Delivery::UserWorker
                } else {
                    Delivery::Signal(0)
                };
            }

            // SAFETY: The signal lock protects job-control state.
            if unsafe { bindings::rust_helper_signal_delivery_stop_pending() } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                STOP_COUNT.fetch_add(1, Ordering::Relaxed);
                // SAFETY: Zero selects an existing group stop.
                if unsafe { bindings::rust_helper_signal_delivery_do_stop(0) } {
                    continue 'relock;
                }
            }

            // SAFETY: The signal lock protects job-control trap state.
            if unsafe { bindings::rust_helper_signal_delivery_has_trap() } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                TRAP_COUNT.fetch_add(1, Ordering::Relaxed);
                // SAFETY: The caller holds the signal lock.
                unsafe { bindings::rust_helper_signal_delivery_do_trap() };
                // SAFETY: This releases the signal lock after the trap.
                unsafe { bindings::rust_helper_signal_delivery_unlock_sighand() };
                continue 'relock;
            // SAFETY: The signal lock protects job-control trap state.
            } else if unsafe { bindings::rust_helper_signal_delivery_has_freeze_trap() } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                FREEZE_COUNT.fetch_add(1, Ordering::Relaxed);
                // SAFETY: The freeze helper releases the signal lock.
                unsafe { bindings::rust_helper_signal_delivery_do_freeze_trap() };
                continue 'relock;
            }

            // SAFETY: Freeze accounting belongs to the current task.
            if unsafe { bindings::rust_helper_signal_delivery_cgroup_frozen() } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                FREEZE_COUNT.fetch_add(1, Ordering::Relaxed);
                // SAFETY: Frozen accounting is updated without the signal lock.
                unsafe { bindings::rust_helper_signal_delivery_unlock_sighand() };
                // SAFETY: The current task leaves non-fatal frozen accounting.
                unsafe { bindings::rust_helper_signal_delivery_leave_frozen(false) };
                continue 'relock;
            }

            #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
            DEQUEUE_COUNT.fetch_add(1, Ordering::Relaxed);
            let mut pid_type = PIDTYPE_PID;
            // SAFETY: The signal lock protects the current task queues.
            let mut signr =
                unsafe { bindings::dequeue_synchronous_signal(ptr::addr_of_mut!((*ksig).info)) };
            if signr == 0 {
                // SAFETY: The signal lock protects the queue and destination.
                signr = unsafe {
                    bindings::dequeue_signal(
                        bindings::rust_helper_signal_delivery_blocked().cast(),
                        ptr::addr_of_mut!((*ksig).info),
                        &mut pid_type,
                    )
                };
            }

            if signr == 0 {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                EMPTY_COUNT.fetch_add(1, Ordering::Relaxed);
                // SAFETY: This releases the held signal lock.
                unsafe { bindings::rust_helper_signal_delivery_unlock_sighand() };
                return Delivery::Signal(0);
            }

            // SAFETY: The current task ptrace state is stable under the lock.
            if unsafe { bindings::rust_helper_signal_delivery_ptraced() }
                && signr != SIGKILL
                // SAFETY: The action flags are stable under the signal lock.
                && !unsafe { bindings::rust_helper_signal_delivery_action_immutable(signr) }
            {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                PTRACE_COUNT.fetch_add(1, Ordering::Relaxed);
                // SAFETY: The queue, information, and tracer state are locked.
                signr = unsafe {
                    bindings::rust_helper_signal_delivery_ptrace_signal(
                        signr,
                        ptr::addr_of_mut!((*ksig).info),
                        pid_type,
                    )
                };
                if signr == 0 {
                    continue;
                }
            }

            #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
            ACTION_COUNT.fetch_add(1, Ordering::Relaxed);
            // SAFETY: The action table is protected by the signal lock.
            unsafe {
                bindings::rust_helper_signal_delivery_trace(signr, ptr::addr_of_mut!((*ksig).info))
            };

            // SAFETY: The action table is protected by the signal lock.
            if unsafe { bindings::rust_helper_signal_delivery_action_ignored(signr) } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                IGNORE_COUNT.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            // SAFETY: The action table is protected by the signal lock.
            if !unsafe { bindings::rust_helper_signal_delivery_action_default(signr) } {
                // SAFETY: The action and caller-owned signal storage are live.
                unsafe { bindings::rust_helper_signal_delivery_copy_action(signr, ksig) };
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                HANDLER_COUNT.fetch_add(1, Ordering::Relaxed);
                delivered_signr = signr;
                break;
            }

            // SAFETY: Signal classification has no caller-owned state.
            if unsafe { bindings::rust_helper_signal_delivery_ignored_signal(signr) } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                DEFAULT_IGNORE_COUNT.fetch_add(1, Ordering::Relaxed);
                continue;
            }

            // SAFETY: The signal structure is stable under the signal lock.
            if unsafe { bindings::rust_helper_signal_delivery_unkillable() }
                // SAFETY: Signal classification has no caller-owned state.
                && !unsafe { bindings::rust_helper_signal_delivery_kernel_only(signr) }
            {
                continue;
            }

            // SAFETY: Signal classification has no caller-owned state.
            if unsafe { bindings::rust_helper_signal_delivery_kernel_stop(signr) } {
                #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
                GROUP_STOP_COUNT.fetch_add(1, Ordering::Relaxed);
                if signr != SIGSTOP {
                    // SAFETY: Orphan checking requires tasklist_lock order.
                    unsafe { bindings::rust_helper_signal_delivery_unlock_sighand() };
                    // SAFETY: The caller permits orphaned-process-group lookup.
                    if unsafe { bindings::rust_helper_signal_delivery_orphaned_pgrp() } {
                        continue 'relock;
                    }
                    // SAFETY: Signal processing resumes after the lookup.
                    unsafe { bindings::rust_helper_signal_delivery_lock_sighand() };
                }

                // SAFETY: The signal lock protects group-stop entry.
                if unsafe { bindings::rust_helper_signal_delivery_do_stop(signr) } {
                    continue 'relock;
                }
                continue;
            }

            // SAFETY: The signal lock is held and `ksig` is live.
            return if unsafe { fatal(signr, ksig) } {
                Delivery::UserWorker
            } else {
                Delivery::Signal(0)
            };
        }

        // SAFETY: This releases the signal lock before delivery result setup.
        unsafe { bindings::rust_helper_signal_delivery_unlock_sighand() };

        // SAFETY: The caller supplied writable signal storage.
        unsafe { (*ksig).sig = delivered_signr };
        // SAFETY: A handled signal has a copied ksignal action.
        if !unsafe { bindings::rust_helper_signal_delivery_action_exposes_tags(ksig) } {
            // SAFETY: The caller supplied writable live signal information.
            unsafe { bindings::rust_helper_signal_delivery_hide_tags(ksig) };
        }
        #[cfg(CONFIG_SIGNAL_DELIVERY_KUNIT_TEST)]
        DELIVERY_COUNT.fetch_add(1, Ordering::Relaxed);
        return Delivery::Signal(delivered_signr);
    }
}

/// Returns the next pending signal for the current task.
///
/// # Safety
///
/// `ksig` must point to writable live signal storage. The caller must be in a
/// task context that is allowed to handle signals.
#[export]
unsafe extern "C" fn get_signal(ksig: *mut KernelSignal) -> bool {
    // SAFETY: The caller upholds the function requirements.
    if !unsafe { prepare() } {
        return false;
    }

    // SAFETY: The entry checks completed and the storage is live.
    match unsafe { get_signal_locked(ksig) } {
        Delivery::UserWorker => true,
        Delivery::Signal(signr) => {
            // SAFETY: The caller supplied writable signal storage.
            unsafe { (*ksig).sig = signr };
            signr > 0
        }
    }
}
