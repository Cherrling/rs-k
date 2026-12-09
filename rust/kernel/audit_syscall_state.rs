// SPDX-License-Identifier: GPL-2.0-only

//! Native audit syscall-entry and syscall-exit state.
//!
//! Rust directly defines the syscall audit entry and exit operations. C
//! retains the audit context layout, rule and permission classification,
//! timestamp source, filters, record generation, tree references, cleanup,
//! and the complete fallback.

use crate::bindings;
use crate::ffi::{c_int, c_long, c_ulong};
use macros::export;

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

type Context = bindings::audit_context;

const STATE_DISABLED: c_int = bindings::RUST_AUDIT_STATE_DISABLED as c_int;
const STATE_BUILD: c_int = bindings::RUST_AUDIT_STATE_BUILD as c_int;
const STATE_RECORD: c_int = bindings::RUST_AUDIT_STATE_RECORD as c_int;

const CTX_UNUSED: c_int = bindings::RUST_AUDIT_CTX_UNUSED as c_int;
const CTX_SYSCALL: c_int = bindings::RUST_AUDIT_CTX_SYSCALL as c_int;

#[derive(Clone, Copy)]
#[repr(u32)]
enum Stage {
    Entry = 0,
    EntryContext = 1,
    EntryEnabled = 2,
    EntryInvalid = 3,
    EntryState = 4,
    EntryDisabled = 5,
    EntryDummy = 6,
    EntryRules = 7,
    EntryAuditd = 8,
    EntryPrepare = 9,
    Exit = 10,
    ExitContext = 11,
    ExitSkip = 12,
    ExitTrees = 13,
    ExitKillTrees = 14,
    ExitReturnFixup = 15,
    ExitFilterSyscall = 16,
    ExitFilterInodes = 17,
    ExitRecord = 18,
    ExitLog = 19,
    ExitReset = 20,
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
const STAGE_VALUES: [Stage; 21] = [
    Stage::Entry,
    Stage::EntryContext,
    Stage::EntryEnabled,
    Stage::EntryInvalid,
    Stage::EntryState,
    Stage::EntryDisabled,
    Stage::EntryDummy,
    Stage::EntryRules,
    Stage::EntryAuditd,
    Stage::EntryPrepare,
    Stage::Exit,
    Stage::ExitContext,
    Stage::ExitSkip,
    Stage::ExitTrees,
    Stage::ExitKillTrees,
    Stage::ExitReturnFixup,
    Stage::ExitFilterSyscall,
    Stage::ExitFilterInodes,
    Stage::ExitRecord,
    Stage::ExitLog,
    Stage::ExitReset,
];

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
const STAGE_COUNT: usize = 21;
#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
static STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];
#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
static FAILURE_COUNT: AtomicU32 = AtomicU32::new(0);
#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
static NEXT_FAILURE: AtomicU32 = AtomicU32::new(u32::MAX);

#[inline]
fn record(_stage: Stage) {
    #[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
    STAGE_COUNTS[_stage as usize].fetch_add(1, Ordering::Relaxed);
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
fn fail_requested(stage: Stage) -> bool {
    NEXT_FAILURE
        .compare_exchange(stage as u32, u32::MAX, Ordering::AcqRel, Ordering::Relaxed)
        .is_ok()
}

#[cfg(not(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST))]
fn fail_requested(_stage: Stage) -> bool {
    false
}

fn injected_error() -> c_long {
    #[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
    FAILURE_COUNT.fetch_add(1, Ordering::Relaxed);
    -(bindings::ENOMEM as c_long)
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
fn error(error: u32) -> c_long {
    -(error as c_long)
}

/// Returns the current task's audit context.
///
/// # Safety
///
/// The caller must run in current task context.
unsafe fn current_context() -> *mut Context {
    // SAFETY: This query reads the current task's audit context.
    unsafe { bindings::rust_helper_audit_current_context() }
}

/// Implements syscall audit entry.
///
/// # Safety
///
/// This function must run in current task context at the syscall-entry
/// boundary.
#[export]
unsafe extern "C" fn __audit_syscall_entry(
    major: c_int,
    a1: c_ulong,
    a2: c_ulong,
    a3: c_ulong,
    a4: c_ulong,
) {
    record(Stage::Entry);

    record(Stage::EntryContext);
    // SAFETY: Syscall audit entry runs in current task context.
    let context = unsafe { current_context() };
    if context.is_null() {
        return;
    }

    record(Stage::EntryEnabled);
    // SAFETY: This query reads the global audit enable state.
    if !unsafe { bindings::rust_helper_audit_enabled() } {
        return;
    }

    record(Stage::EntryInvalid);
    // SAFETY: The context is live for this syscall-entry transition.
    let invalid = unsafe {
        bindings::rust_helper_audit_context_kind(context) != CTX_UNUSED
            || bindings::rust_helper_audit_context_name_count(context) != 0
    };
    if invalid {
        // SAFETY: C emits the retained invariant diagnostics and panic.
        unsafe { bindings::rust_helper_audit_invalid_entry() };
        return;
    }

    record(Stage::EntryState);
    // SAFETY: The context is live and initialized.
    let state = unsafe { bindings::rust_helper_audit_context_state(context) };
    if state == STATE_DISABLED {
        record(Stage::EntryDisabled);
        return;
    }

    record(Stage::EntryDummy);
    if fail_requested(Stage::EntryDummy) {
        let _ = injected_error();
        return;
    }
    record(Stage::EntryRules);
    // SAFETY: The global rule count is the retained audit admission input.
    let rules = unsafe { bindings::rust_helper_audit_rule_count() };
    if fail_requested(Stage::EntryRules) {
        let _ = injected_error();
        return;
    }
    let dummy = rules == 0;
    // SAFETY: The context is private to current at syscall entry.
    unsafe { bindings::rust_helper_audit_context_set_dummy(context, dummy) };

    if !dummy && state == STATE_BUILD {
        // SAFETY: The context is private to current at syscall entry.
        unsafe { bindings::rust_helper_audit_context_clear_prio(context) };
        record(Stage::EntryAuditd);
        if fail_requested(Stage::EntryAuditd) {
            let _ = injected_error();
            return;
        }
        // SAFETY: This queries whether current is the audit daemon.
        if unsafe { bindings::rust_helper_auditd_test_current() } {
            return;
        }
    }

    record(Stage::EntryPrepare);
    if fail_requested(Stage::EntryPrepare) {
        let _ = injected_error();
        return;
    }
    // SAFETY: Rust completed admission and C fills the retained context
    // fields, architecture, and timestamp.
    unsafe { bindings::rust_helper_audit_prepare_entry(context, major, a1, a2, a3, a4, state) };
}

/// Implements syscall audit exit.
///
/// # Safety
///
/// This function must run in current task context at the syscall-exit
/// boundary.
#[export]
unsafe extern "C" fn __audit_syscall_exit(success: c_int, return_code: c_long) {
    record(Stage::Exit);

    record(Stage::ExitContext);
    // SAFETY: Syscall audit exit runs in current task context.
    let context = unsafe { current_context() };
    if context.is_null() {
        record(Stage::ExitReset);
        // SAFETY: The retained reset operation accepts a null context.
        unsafe { bindings::rust_helper_audit_reset_context(context) };
        return;
    }

    // SAFETY: The context is live for this syscall-exit transition.
    let skip = unsafe {
        bindings::rust_helper_audit_context_dummy(context)
            || bindings::rust_helper_audit_context_kind(context) != CTX_SYSCALL
    };
    if skip {
        record(Stage::ExitSkip);
        record(Stage::ExitReset);
        // SAFETY: The context remains owned by current.
        unsafe { bindings::rust_helper_audit_reset_context(context) };
        return;
    }

    record(Stage::ExitTrees);
    // SAFETY: The context is live and its killed-tree list is initialized.
    let killed_trees = unsafe { bindings::rust_helper_audit_context_killed_trees(context) };
    if killed_trees {
        record(Stage::ExitKillTrees);
        if fail_requested(Stage::ExitKillTrees) {
            let _ = injected_error();
        } else {
            // SAFETY: C retains killed-tree reference release and logging.
            unsafe { bindings::rust_helper_audit_kill_trees(context) };
        }
    }

    record(Stage::ExitReturnFixup);
    // SAFETY: C retains restart-code normalization and return publication.
    unsafe { bindings::rust_helper_audit_return_fixup(context, success, return_code) };

    record(Stage::ExitFilterSyscall);
    // SAFETY: C retains syscall rule and permission classification.
    unsafe { bindings::rust_helper_audit_filter_syscall(context) };

    record(Stage::ExitFilterInodes);
    // SAFETY: C retains inode and file rule classification.
    unsafe { bindings::rust_helper_audit_filter_inodes(context) };

    record(Stage::ExitRecord);
    // SAFETY: The context is live and owned by current.
    let current_state = unsafe { bindings::rust_helper_audit_context_current_state(context) };
    if current_state == STATE_RECORD {
        record(Stage::ExitLog);
        if fail_requested(Stage::ExitLog) {
            let _ = injected_error();
        } else {
            // SAFETY: C retains audit record generation and delivery.
            unsafe { bindings::rust_helper_audit_log_exit() };
        }
    }

    record(Stage::ExitReset);
    // SAFETY: C retains context cleanup and reusable-state publication.
    unsafe { bindings::rust_helper_audit_reset_context(context) };
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
/// Resets all native stage and failure counters.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_syscall_state_test_reset() {
    for count in &STAGE_COUNTS {
        count.store(0, Ordering::Relaxed);
    }
    FAILURE_COUNT.store(0, Ordering::Relaxed);
    NEXT_FAILURE.store(u32::MAX, Ordering::Relaxed);
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
/// Returns the observation count for one operation stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_syscall_state_test_count(stage: u32) -> u32 {
    if stage >= STAGE_COUNT as u32 {
        return 0;
    }
    STAGE_COUNTS[stage as usize].load(Ordering::Relaxed)
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
/// Returns the number of injected failures.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_syscall_state_test_failure_count() -> u32 {
    FAILURE_COUNT.load(Ordering::Relaxed)
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
/// Requests one failure at a state-machine stage.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_syscall_state_test_fail_next(stage: u32) {
    NEXT_FAILURE.store(stage, Ordering::Release);
}

#[cfg(CONFIG_AUDIT_SYSCALL_STATE_KUNIT_TEST)]
/// Simulates one state-machine-stage failure.
///
/// # Safety
///
/// This test control has no additional preconditions.
#[export]
unsafe extern "C" fn rust_audit_syscall_state_test_simulate_failure(stage: u32) -> c_int {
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
