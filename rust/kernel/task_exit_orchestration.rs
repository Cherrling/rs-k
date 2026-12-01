// SPDX-License-Identifier: GPL-2.0-only

//! Native task exit orchestration.
//!
//! Rust directly defines `do_exit()` and owns the irreversible ordering of
//! signal, accounting, address-space, file, namespace, task-work, notification,
//! RCU, scheduler, and final scheduling transitions. C retains one primitive
//! or subsystem callback per helper.

use crate::bindings;
use crate::ffi::c_long;
use macros::export;

#[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
use core::sync::atomic::{AtomicU32, Ordering};

const STAGE_ENTRY: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_ENTRY;
const STAGE_CONTEXT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_CONTEXT;
const STAGE_KTHREAD: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_KTHREAD;
const STAGE_KCOV: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_KCOV;
const STAGE_KMSAN: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_KMSAN;
const STAGE_GROUP_SYNC: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_GROUP_SYNC;
const STAGE_PTRACE: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_PTRACE;
const STAGE_USER_EVENTS: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_USER_EVENTS;
const STAGE_IO_URING: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_IO_URING;
const STAGE_MM_CID: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_MM_CID;
const STAGE_SIGNALS: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_SIGNALS;
const STAGE_SECCOMP: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_SECCOMP;
const STAGE_ACCOUNTING: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_ACCOUNTING;
const STAGE_GROUP_DECIDED: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_GROUP_DECIDED;
const STAGE_GROUP_FINALIZED: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_GROUP_FINALIZED;
const STAGE_ACCT_COLLECT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_ACCT_COLLECT;
const STAGE_TTY_AUDIT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TTY_AUDIT;
const STAGE_AUDIT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_AUDIT;
const STAGE_EXIT_CODE: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_EXIT_CODE;
const STAGE_TASKSTATS: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TASKSTATS;
const STAGE_TRACE: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TRACE;
const STAGE_PERF: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_PERF;
const STAGE_UNWIND: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_UNWIND;
const STAGE_MM: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_MM;
const STAGE_PROCESS_ACCT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_PROCESS_ACCT;
const STAGE_SEM: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_SEM;
const STAGE_SHM: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_SHM;
const STAGE_TTY: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TTY;
const STAGE_FILES: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_FILES;
const STAGE_FS: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_FS;
const STAGE_NAMESPACES: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_NAMESPACES;
const STAGE_TASK_WORK: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TASK_WORK;
const STAGE_THREAD: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_THREAD;
const STAGE_AUTOGROUP: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_AUTOGROUP;
const STAGE_CGROUP: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_CGROUP;
const STAGE_HW_BREAKPOINT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_HW_BREAKPOINT;
const STAGE_TASKS_RCU_START: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TASKS_RCU_START;
const STAGE_NOTIFY: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_NOTIFY;
const STAGE_PROC_CONNECTOR: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_PROC_CONNECTOR;
const STAGE_MEMPOLICY: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_MEMPOLICY;
const STAGE_FUTEX: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_FUTEX;
const STAGE_LOCK_CHECK: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_LOCK_CHECK;
const STAGE_IO_CONTEXT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_IO_CONTEXT;
const STAGE_SPLICE: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_SPLICE;
const STAGE_TASK_FRAG: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TASK_FRAG;
const STAGE_STACK_ACCOUNT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_STACK_ACCOUNT;
const STAGE_STACK_USAGE: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_STACK_USAGE;
const STAGE_PREEMPT: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_PREEMPT;
const STAGE_DIRTY: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_DIRTY;
const STAGE_RCU: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_RCU;
const STAGE_TASKS_RCU_FINISH: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_TASKS_RCU_FINISH;
const STAGE_LOCKDEP: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_LOCKDEP;
const STAGE_DEAD: u32 = bindings::RUST_TASK_EXIT_ORCH_STAGE_DEAD;
#[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
const STAGE_COUNT: usize = bindings::RUST_TASK_EXIT_ORCH_STAGE_COUNT as usize;

#[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
static TEST_STAGE_COUNTS: [AtomicU32; STAGE_COUNT] = [const { AtomicU32::new(0) }; STAGE_COUNT];

#[inline]
fn record_stage(_stage: u32) {
    #[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
    if let Some(count) = TEST_STAGE_COUNTS.get(_stage as usize) {
        count.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
fn test_stage_count(stage: u32) -> u32 {
    TEST_STAGE_COUNTS
        .get(stage as usize)
        .map_or(0, |count| count.load(Ordering::SeqCst))
}

/// Returns the number of native exit orchestration entries observed.
#[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_exit_orch_test_entry_count() -> u32 {
    test_stage_count(STAGE_ENTRY)
}

/// Returns the number of native final-death handoffs observed.
#[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_exit_orch_test_dead_count() -> u32 {
    test_stage_count(STAGE_DEAD)
}

/// Returns the number of observations for one native exit stage.
#[cfg(CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST)]
#[export]
extern "C" fn rust_task_exit_orch_test_stage_count(stage: u32) -> u32 {
    test_stage_count(stage)
}

/// Runs the irreversible production exit sequence.
///
/// # Safety
///
/// This must run for the current task, in task context, with interrupts
/// enabled and with the task plumbing constraints required by `do_exit()`.
unsafe fn run(code: c_long) -> ! {
    record_stage(STAGE_ENTRY);

    // SAFETY: The current task is live and this is the exit path for it.
    let task = unsafe { bindings::rust_helper_task_exit_current() };
    // SAFETY: Exit begins only with the current task free of interrupt and
    // block-plug context errors. The helper retains the corresponding WARN_ONs.
    unsafe { bindings::rust_helper_task_exit_check(task) };
    record_stage(STAGE_CONTEXT);

    // SAFETY: The current task remains live throughout its exit sequence.
    let kthread = unsafe { bindings::rust_helper_task_exit_kthread(task) };
    if !kthread.is_null() {
        // SAFETY: The task is a kernel thread and owns the live kthread state.
        unsafe { bindings::rust_helper_task_exit_kthread_do(kthread, code) };
        record_stage(STAGE_KTHREAD);
    }

    // SAFETY: The current task is entering its final exit sequence.
    unsafe { bindings::rust_helper_task_exit_kcov(task) };
    record_stage(STAGE_KCOV);
    // SAFETY: The current task is entering its final exit sequence.
    unsafe { bindings::rust_helper_task_exit_kmsan(task) };
    record_stage(STAGE_KMSAN);

    // SAFETY: Group synchronization precedes signal-state publication.
    unsafe { bindings::rust_helper_task_exit_group_sync(task, code) };
    record_stage(STAGE_GROUP_SYNC);
    // SAFETY: The task signal state is coherent after group synchronization.
    unsafe { bindings::rust_helper_task_exit_ptrace(task, code) };
    record_stage(STAGE_PTRACE);
    // SAFETY: The current task remains live and owns its user-event state.
    unsafe { bindings::rust_helper_task_exit_user_events(task) };
    record_stage(STAGE_USER_EVENTS);

    // SAFETY: The current task owns its io_uring file cancellation scope.
    unsafe { bindings::rust_helper_task_exit_io_uring_cancel() };
    record_stage(STAGE_IO_URING);
    // SAFETY: MM CID exit precedes signal and address-space teardown.
    unsafe { bindings::rust_helper_task_exit_sched_mm_cid(task) };
    record_stage(STAGE_MM_CID);
    // SAFETY: The signal structures remain live for their own exit transition.
    unsafe { bindings::rust_helper_task_exit_signals(task) };
    record_stage(STAGE_SIGNALS);
    // SAFETY: The task owns its live seccomp filter reference.
    unsafe { bindings::rust_helper_task_exit_seccomp(task) };
    record_stage(STAGE_SECCOMP);

    // SAFETY: The current task owns the accounting state being flushed.
    unsafe { bindings::rust_helper_task_exit_account_integrals(task) };
    record_stage(STAGE_ACCOUNTING);
    // SAFETY: The task signal structure remains live and this is its final
    // live-thread decrement decision.
    let group_dead = unsafe { bindings::rust_helper_task_exit_dec_live(task) };
    record_stage(STAGE_GROUP_DECIDED);
    if group_dead {
        // SAFETY: Rust selected the final live thread of this thread group.
        // The helper keeps the global-init panic and timer/system primitives.
        unsafe { bindings::rust_helper_task_exit_finalize_group(task, code) };
        record_stage(STAGE_GROUP_FINALIZED);
    }

    // SAFETY: Group-death selection determines whether process accounting is
    // collected for the whole group.
    unsafe {
        bindings::rust_helper_task_exit_collect_accounting(code, group_dead);
    }
    record_stage(STAGE_ACCT_COLLECT);
    if group_dead {
        // SAFETY: This is the final live thread of the thread group.
        unsafe { bindings::rust_helper_task_exit_tty_audit() };
        record_stage(STAGE_TTY_AUDIT);
    }
    // SAFETY: Audit state is per-task and remains live until this point.
    unsafe { bindings::rust_helper_task_exit_audit(task) };
    record_stage(STAGE_AUDIT);

    // SAFETY: The exit code is published before accounting and trace events.
    unsafe { core::ptr::addr_of_mut!((*task).exit_code).write(code as i32) };
    record_stage(STAGE_EXIT_CODE);
    // SAFETY: The task and group-death decision remain valid.
    unsafe { bindings::rust_helper_task_exit_taskstats(task, group_dead) };
    record_stage(STAGE_TASKSTATS);
    // SAFETY: The exit code and group-death state are published.
    unsafe { bindings::rust_helper_task_exit_trace(task, group_dead) };
    record_stage(STAGE_TRACE);

    // SAFETY: Sampling teardown must precede address-space destruction.
    unsafe { bindings::rust_helper_task_exit_perf(task) };
    record_stage(STAGE_PERF);
    // SAFETY: No new unwind work can be added after this task began exiting.
    unsafe { bindings::rust_helper_task_exit_unwind(task) };
    record_stage(STAGE_UNWIND);
    // SAFETY: This is the current task's irreversible address-space exit.
    unsafe { bindings::rust_helper_task_exit_mm() };
    record_stage(STAGE_MM);

    if group_dead {
        // SAFETY: The final group thread owns process-accounting collection.
        unsafe { bindings::rust_helper_task_exit_process_accounting() };
        record_stage(STAGE_PROCESS_ACCT);
    }

    // SAFETY: The current task owns these remaining subsystem references.
    unsafe { bindings::rust_helper_task_exit_sem(task) };
    record_stage(STAGE_SEM);
    // SAFETY: The current task owns its live SysV shared-memory state.
    unsafe { bindings::rust_helper_task_exit_shm(task) };
    record_stage(STAGE_SHM);
    if group_dead {
        // SAFETY: The final group thread disassociates the controlling tty.
        unsafe { bindings::rust_helper_task_exit_disassociate_ctty() };
        record_stage(STAGE_TTY);
    }

    // SAFETY: The current task owns each of these exiting resource scopes.
    unsafe {
        bindings::rust_helper_task_exit_files(task);
        bindings::rust_helper_task_exit_fs(task);
        bindings::rust_helper_task_exit_namespaces(task);
        bindings::rust_helper_task_exit_task_work(task);
        bindings::rust_helper_task_exit_thread(task);
    }
    record_stage(STAGE_FILES);
    record_stage(STAGE_FS);
    record_stage(STAGE_NAMESPACES);
    record_stage(STAGE_TASK_WORK);
    record_stage(STAGE_THREAD);

    // SAFETY: The current task owns the autogroup and cgroup exit scopes.
    unsafe {
        bindings::rust_helper_task_exit_autogroup(task);
        bindings::rust_helper_task_exit_cgroup(task);
    }
    record_stage(STAGE_AUTOGROUP);
    record_stage(STAGE_CGROUP);
    // SAFETY: Hardware breakpoints remain private to the current task.
    unsafe { bindings::rust_helper_task_exit_hw_breakpoint(task) };
    record_stage(STAGE_HW_BREAKPOINT);
    // SAFETY: The task is about to become unreachable to RCU readers.
    unsafe { bindings::rust_helper_task_exit_tasks_rcu_start() };
    record_stage(STAGE_TASKS_RCU_START);

    // SAFETY: Parent notification follows signal and resource teardown.
    unsafe { bindings::rust_helper_task_exit_notify(task, group_dead) };
    record_stage(STAGE_NOTIFY);
    // SAFETY: The task remains live for process-exit notification.
    unsafe { bindings::rust_helper_task_exit_proc_connector(task) };
    record_stage(STAGE_PROC_CONNECTOR);
    // SAFETY: The current task owns its memory-policy reference.
    unsafe { bindings::rust_helper_task_exit_mempolicy(task) };
    record_stage(STAGE_MEMPOLICY);

    // SAFETY: The cache pointer belongs to this exiting task.
    if unsafe { bindings::rust_helper_task_exit_has_futex_cache(task) } {
        // SAFETY: Rust observed the live cache pointer before freeing it.
        unsafe { bindings::rust_helper_task_exit_free_futex_cache(task) };
        record_stage(STAGE_FUTEX);
    }
    // SAFETY: No lock may remain held through final subsystem teardown.
    unsafe { bindings::rust_helper_task_exit_lock_check() };
    record_stage(STAGE_LOCK_CHECK);

    // SAFETY: The pointer is owned by this task and is read only to select exit.
    if !unsafe { (*task).io_context }.is_null() {
        // SAFETY: Rust observed a live task-owned I/O context.
        unsafe { bindings::rust_helper_task_exit_io_context(task) };
        record_stage(STAGE_IO_CONTEXT);
    }
    // SAFETY: The helper observes the task-owned splice pipe pointer.
    if unsafe { bindings::rust_helper_task_exit_has_splice_pipe(task) } {
        // SAFETY: Rust selected the live task-owned splice pipe.
        unsafe { bindings::rust_helper_task_exit_splice_pipe(task) };
        record_stage(STAGE_SPLICE);
    }
    // SAFETY: The helper observes the task-owned page-fragment reference.
    if unsafe { bindings::rust_helper_task_exit_has_task_frag(task) } {
        // SAFETY: Rust selected the live task-owned page fragment.
        unsafe { bindings::rust_helper_task_exit_task_frag(task) };
        record_stage(STAGE_TASK_FRAG);
    }

    // SAFETY: Stack accounting and diagnostics run before final RCU exit.
    unsafe {
        bindings::rust_helper_task_exit_stack_account(task);
        bindings::rust_helper_task_exit_stack_usage();
    }
    record_stage(STAGE_STACK_ACCOUNT);
    record_stage(STAGE_STACK_USAGE);

    // SAFETY: The remaining per-CPU accounting must run with preemption off.
    unsafe { bindings::rust_helper_task_exit_preempt_disable() };
    record_stage(STAGE_PREEMPT);
    // SAFETY: The task field is live while preemption is disabled.
    if unsafe { (*task).nr_dirtied } != 0 {
        // SAFETY: Preemption is disabled and this is the last task-owning run.
        unsafe { bindings::rust_helper_task_exit_dirty_leaks(task) };
        record_stage(STAGE_DIRTY);
    }
    // SAFETY: The task is leaving all RCU-protected task contexts.
    unsafe { bindings::rust_helper_task_exit_rcu() };
    record_stage(STAGE_RCU);
    // SAFETY: Tasks-RCU removal follows the main RCU exit primitive.
    unsafe { bindings::rust_helper_task_exit_tasks_rcu_finish() };
    record_stage(STAGE_TASKS_RCU_FINISH);
    // SAFETY: The task has released all resources tracked by lockdep.
    unsafe { bindings::rust_helper_task_exit_lockdep(task) };
    record_stage(STAGE_LOCKDEP);
    record_stage(STAGE_DEAD);

    // SAFETY: All irreversible cleanup is complete and this task must never
    // return to its caller.
    unsafe { bindings::rust_helper_task_exit_dead() }
}

/// Terminates the current task and releases its exit-time resources.
///
/// # Safety
///
/// `code` must be the task exit status supplied by the production exit path.
#[export]
unsafe extern "C" fn do_exit(code: c_long) -> ! {
    // SAFETY: The production caller supplies a task-context exit request.
    unsafe { run(code) }
}
