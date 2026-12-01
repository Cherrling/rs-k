/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_TASK_EXIT_ORCHESTRATION_RUST_H
#define _LINUX_TASK_EXIT_ORCHESTRATION_RUST_H

#include <linux/types.h>

struct kthread;
struct task_struct;

#ifdef CONFIG_RUST_TASK_EXIT_ORCHESTRATION

#define RUST_TASK_EXIT_ORCH_STAGE_ENTRY			0
#define RUST_TASK_EXIT_ORCH_STAGE_CONTEXT		1
#define RUST_TASK_EXIT_ORCH_STAGE_KTHREAD		2
#define RUST_TASK_EXIT_ORCH_STAGE_KCOV			3
#define RUST_TASK_EXIT_ORCH_STAGE_KMSAN			4
#define RUST_TASK_EXIT_ORCH_STAGE_GROUP_SYNC		5
#define RUST_TASK_EXIT_ORCH_STAGE_PTRACE		6
#define RUST_TASK_EXIT_ORCH_STAGE_USER_EVENTS		7
#define RUST_TASK_EXIT_ORCH_STAGE_IO_URING		8
#define RUST_TASK_EXIT_ORCH_STAGE_MM_CID		9
#define RUST_TASK_EXIT_ORCH_STAGE_SIGNALS		10
#define RUST_TASK_EXIT_ORCH_STAGE_SECCOMP		11
#define RUST_TASK_EXIT_ORCH_STAGE_ACCOUNTING		12
#define RUST_TASK_EXIT_ORCH_STAGE_GROUP_DECIDED		13
#define RUST_TASK_EXIT_ORCH_STAGE_GROUP_FINALIZED	14
#define RUST_TASK_EXIT_ORCH_STAGE_ACCT_COLLECT		15
#define RUST_TASK_EXIT_ORCH_STAGE_TTY_AUDIT		16
#define RUST_TASK_EXIT_ORCH_STAGE_AUDIT			17
#define RUST_TASK_EXIT_ORCH_STAGE_EXIT_CODE		18
#define RUST_TASK_EXIT_ORCH_STAGE_TASKSTATS		19
#define RUST_TASK_EXIT_ORCH_STAGE_TRACE			20
#define RUST_TASK_EXIT_ORCH_STAGE_PERF			21
#define RUST_TASK_EXIT_ORCH_STAGE_UNWIND		22
#define RUST_TASK_EXIT_ORCH_STAGE_MM			23
#define RUST_TASK_EXIT_ORCH_STAGE_PROCESS_ACCT		24
#define RUST_TASK_EXIT_ORCH_STAGE_SEM			25
#define RUST_TASK_EXIT_ORCH_STAGE_SHM			26
#define RUST_TASK_EXIT_ORCH_STAGE_TTY			27
#define RUST_TASK_EXIT_ORCH_STAGE_FILES			28
#define RUST_TASK_EXIT_ORCH_STAGE_FS			29
#define RUST_TASK_EXIT_ORCH_STAGE_NAMESPACES		30
#define RUST_TASK_EXIT_ORCH_STAGE_TASK_WORK		31
#define RUST_TASK_EXIT_ORCH_STAGE_THREAD		32
#define RUST_TASK_EXIT_ORCH_STAGE_AUTOGROUP		33
#define RUST_TASK_EXIT_ORCH_STAGE_CGROUP		34
#define RUST_TASK_EXIT_ORCH_STAGE_HW_BREAKPOINT		35
#define RUST_TASK_EXIT_ORCH_STAGE_TASKS_RCU_START	36
#define RUST_TASK_EXIT_ORCH_STAGE_NOTIFY		37
#define RUST_TASK_EXIT_ORCH_STAGE_PROC_CONNECTOR	38
#define RUST_TASK_EXIT_ORCH_STAGE_MEMPOLICY		39
#define RUST_TASK_EXIT_ORCH_STAGE_FUTEX			40
#define RUST_TASK_EXIT_ORCH_STAGE_LOCK_CHECK		41
#define RUST_TASK_EXIT_ORCH_STAGE_IO_CONTEXT		42
#define RUST_TASK_EXIT_ORCH_STAGE_SPLICE		43
#define RUST_TASK_EXIT_ORCH_STAGE_TASK_FRAG		44
#define RUST_TASK_EXIT_ORCH_STAGE_STACK_ACCOUNT		45
#define RUST_TASK_EXIT_ORCH_STAGE_STACK_USAGE		46
#define RUST_TASK_EXIT_ORCH_STAGE_PREEMPT		47
#define RUST_TASK_EXIT_ORCH_STAGE_DIRTY			48
#define RUST_TASK_EXIT_ORCH_STAGE_RCU			49
#define RUST_TASK_EXIT_ORCH_STAGE_TASKS_RCU_FINISH	50
#define RUST_TASK_EXIT_ORCH_STAGE_LOCKDEP		51
#define RUST_TASK_EXIT_ORCH_STAGE_DEAD			52
#define RUST_TASK_EXIT_ORCH_STAGE_COUNT			53

struct task_struct *rust_helper_task_exit_current(void);
void rust_helper_task_exit_check(struct task_struct *task);
struct kthread *rust_helper_task_exit_kthread(struct task_struct *task);
void rust_helper_task_exit_kthread_do(struct kthread *kthread, long code);
void rust_helper_task_exit_kcov(struct task_struct *task);
void rust_helper_task_exit_kmsan(struct task_struct *task);
void rust_helper_task_exit_group_sync(struct task_struct *task, long code);
void rust_helper_task_exit_ptrace(struct task_struct *task, long code);
void rust_helper_task_exit_user_events(struct task_struct *task);
void rust_helper_task_exit_io_uring_cancel(void);
void rust_helper_task_exit_sched_mm_cid(struct task_struct *task);
void rust_helper_task_exit_signals(struct task_struct *task);
void rust_helper_task_exit_seccomp(struct task_struct *task);
void rust_helper_task_exit_account_integrals(struct task_struct *task);
bool rust_helper_task_exit_dec_live(struct task_struct *task);
void rust_helper_task_exit_finalize_group(struct task_struct *task, long code);
void rust_helper_task_exit_collect_accounting(long code, bool group_dead);
void rust_helper_task_exit_tty_audit(void);
void rust_helper_task_exit_audit(struct task_struct *task);
void rust_helper_task_exit_taskstats(struct task_struct *task, bool group_dead);
void rust_helper_task_exit_trace(struct task_struct *task, bool group_dead);
void rust_helper_task_exit_perf(struct task_struct *task);
void rust_helper_task_exit_unwind(struct task_struct *task);
void rust_helper_task_exit_mm(void);
void rust_helper_task_exit_process_accounting(void);
void rust_helper_task_exit_sem(struct task_struct *task);
void rust_helper_task_exit_shm(struct task_struct *task);
void rust_helper_task_exit_disassociate_ctty(void);
void rust_helper_task_exit_files(struct task_struct *task);
void rust_helper_task_exit_fs(struct task_struct *task);
void rust_helper_task_exit_namespaces(struct task_struct *task);
void rust_helper_task_exit_task_work(struct task_struct *task);
void rust_helper_task_exit_thread(struct task_struct *task);
void rust_helper_task_exit_autogroup(struct task_struct *task);
void rust_helper_task_exit_cgroup(struct task_struct *task);
void rust_helper_task_exit_hw_breakpoint(struct task_struct *task);
void rust_helper_task_exit_tasks_rcu_start(void);
void rust_helper_task_exit_notify(struct task_struct *task, bool group_dead);
void rust_helper_task_exit_proc_connector(struct task_struct *task);
void rust_helper_task_exit_mempolicy(struct task_struct *task);
bool rust_helper_task_exit_has_futex_cache(struct task_struct *task);
void rust_helper_task_exit_free_futex_cache(struct task_struct *task);
void rust_helper_task_exit_lock_check(void);
void rust_helper_task_exit_io_context(struct task_struct *task);
bool rust_helper_task_exit_has_splice_pipe(struct task_struct *task);
void rust_helper_task_exit_splice_pipe(struct task_struct *task);
bool rust_helper_task_exit_has_task_frag(struct task_struct *task);
void rust_helper_task_exit_task_frag(struct task_struct *task);
void rust_helper_task_exit_stack_account(struct task_struct *task);
void rust_helper_task_exit_stack_usage(void);
void rust_helper_task_exit_preempt_disable(void);
void rust_helper_task_exit_dirty_leaks(struct task_struct *task);
void rust_helper_task_exit_rcu(void);
void rust_helper_task_exit_tasks_rcu_finish(void);
void rust_helper_task_exit_lockdep(struct task_struct *task);
void __noreturn rust_helper_task_exit_dead(void);

#ifdef CONFIG_TASK_EXIT_ORCHESTRATION_KUNIT_TEST
u32 rust_task_exit_orch_test_entry_count(void);
u32 rust_task_exit_orch_test_dead_count(void);
u32 rust_task_exit_orch_test_stage_count(u32 stage);
#endif

#endif /* CONFIG_RUST_TASK_EXIT_ORCHESTRATION */

#endif /* _LINUX_TASK_EXIT_ORCHESTRATION_RUST_H */
