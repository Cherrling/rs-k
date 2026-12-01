/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PTRACE_STOP_CONTINUE_RUST_H
#define _LINUX_PTRACE_STOP_CONTINUE_RUST_H

#include <linux/types.h>

struct cred;
struct kernel_siginfo;
struct sighand_struct;
struct task_struct;

#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE

int ptrace_stop(int exit_code, int why, unsigned long message,
		struct kernel_siginfo *info);
int ptrace_notify(int exit_code, unsigned long message);
int ptrace_check_attach(struct task_struct *child, bool ignore_state);
bool ptrace_freeze_traced(struct task_struct *task);
void ptrace_unfreeze_traced(struct task_struct *task);
int ptrace_attach(struct task_struct *task, long request, unsigned long addr,
		  unsigned long flags);
int ptrace_traceme(void);
int ptrace_resume(struct task_struct *child, long request, unsigned long data);
int ptrace_detach(struct task_struct *child, unsigned int data);
bool __ptrace_detach(struct task_struct *tracer, struct task_struct *task);
void __ptrace_unlink(struct task_struct *child);

bool rust_helper_ptrace_arch_stop_needed(void);
void rust_helper_ptrace_arch_stop(void);
void rust_helper_ptrace_lock_current_sighand(void);
void rust_helper_ptrace_unlock_current_sighand(void);
bool rust_helper_ptrace_can_stop_current(void);
void rust_helper_ptrace_set_current_traced(void);
void rust_helper_ptrace_wmb(void);
bool rust_helper_ptrace_participate_group_stop(struct task_struct *task);
void rust_helper_ptrace_notify_parent_stop(struct task_struct *task,
					    bool tracer, int why);
void rust_helper_ptrace_read_lock_tasklist(void);
void rust_helper_ptrace_read_unlock_tasklist(void);
void rust_helper_ptrace_preempt_disable(void);
void rust_helper_ptrace_preempt_enable_no_resched(void);
void rust_helper_ptrace_cgroup_enter_frozen(void);
void rust_helper_ptrace_cgroup_leave_frozen(void);
void rust_helper_ptrace_schedule(void);
void rust_helper_ptrace_recalc_sigpending(void);
void rust_helper_ptrace_fill_notify_info(struct kernel_siginfo *info,
					 int exit_code);
bool rust_helper_ptrace_notify_code_check(int exit_code);
bool rust_helper_ptrace_info_is_stop(struct kernel_siginfo *info);
bool rust_helper_ptrace_task_work_pending(void);
void rust_helper_ptrace_task_work_run(void);

void rust_helper_ptrace_audit(struct task_struct *task);
bool rust_helper_ptrace_is_kthread(struct task_struct *task);
bool rust_helper_ptrace_same_thread_group(struct task_struct *left,
					  struct task_struct *right);
int rust_helper_ptrace_cred_guard_lock(struct task_struct *task);
void rust_helper_ptrace_cred_guard_unlock(struct task_struct *task);
void rust_helper_ptrace_task_lock(struct task_struct *task);
void rust_helper_ptrace_task_unlock(struct task_struct *task);
int rust_helper_ptrace_access_check(struct task_struct *task);
void rust_helper_ptrace_write_lock_tasklist(void);
void rust_helper_ptrace_write_unlock_tasklist(void);
void rust_helper_ptrace_link(struct task_struct *child,
			     struct task_struct *new_parent);
void rust_helper_ptrace_set_stopped(struct task_struct *task, bool seize);
void rust_helper_ptrace_wait_trapping(struct task_struct *task);
void rust_helper_ptrace_connector(struct task_struct *task, long request);
int rust_helper_ptrace_check_options(unsigned long data);
bool rust_helper_ptrace_options_valid(unsigned long data);
u32 rust_helper_ptrace_seize_flags(unsigned long options);
u32 rust_helper_ptrace_ptraced_flag(void);
bool rust_helper_ptrace_ignoring_children(struct sighand_struct *sighand);
bool rust_helper_ptrace_same_thread_group_parent(struct task_struct *task,
						 struct task_struct *tracer);
bool rust_helper_ptrace_thread_group_empty(struct task_struct *task);
bool rust_helper_ptrace_thread_group_leader(struct task_struct *task);
bool rust_helper_ptrace_valid_signal(unsigned int data);
void rust_helper_ptrace_disable(struct task_struct *task);
void rust_helper_ptrace_warn_detach(struct task_struct *task);
void rust_helper_ptrace_clear_syscall_work(struct task_struct *task);
void rust_helper_ptrace_set_syscall_mode(struct task_struct *task,
					 long request);
bool rust_helper_ptrace_is_singleblock(long request);
bool rust_helper_ptrace_is_singlestep(long request);
bool rust_helper_ptrace_is_sysemu(long request);
bool rust_helper_ptrace_is_sysemu_singlestep(long request);
bool rust_helper_ptrace_arch_has_block_step(void);
bool rust_helper_ptrace_arch_has_single_step(void);
bool rust_helper_ptrace_looks_like_spurious_pid(struct task_struct *task);
void rust_helper_ptrace_lock_sighand(struct task_struct *task);
void rust_helper_ptrace_unlock_sighand(struct task_struct *task);
void rust_helper_ptrace_lock_sighand_noirq(struct task_struct *task);
void rust_helper_ptrace_unlock_sighand_noirq(struct task_struct *task);
void rust_helper_ptrace_unlock_task_sighand(struct task_struct *task,
					    unsigned long flags);
bool rust_helper_ptrace_fatal_signal_pending(struct task_struct *task);
bool rust_helper_ptrace_task_is_traced(struct task_struct *task);
bool rust_helper_ptrace_reparented(struct task_struct *task);
void rust_helper_ptrace_put_cred(const struct cred *cred);
void rust_helper_ptrace_del_entry(struct task_struct *task);
void rust_helper_ptrace_set_exit_dead(struct task_struct *task);
bool rust_helper_ptrace_unlink_check(struct task_struct *task);
bool rust_helper_ptrace_wait_task_inactive(struct task_struct *task);

#ifdef CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST
u32 rust_ptrace_stop_continue_test_attach_count(void);
u32 rust_ptrace_stop_continue_test_traceme_count(void);
u32 rust_ptrace_stop_continue_test_check_attach_count(void);
u32 rust_ptrace_stop_continue_test_freeze_count(void);
u32 rust_ptrace_stop_continue_test_unlink_count(void);
u32 rust_ptrace_stop_continue_test_stop_count(void);
u32 rust_ptrace_stop_continue_test_group_stop_count(void);
u32 rust_ptrace_stop_continue_test_resume_count(void);
u32 rust_ptrace_stop_continue_test_detach_count(void);
#endif

#endif /* CONFIG_RUST_PTRACE_STOP_CONTINUE */

#ifdef CONFIG_PTRACE_STOP_CONTINUE_KUNIT_TEST
int ptrace_stop_continue_test_attach(struct task_struct *task, long request,
				     unsigned long addr, unsigned long data);
int ptrace_stop_continue_test_traceme(void);
int ptrace_stop_continue_test_resume(struct task_struct *child, long request,
				     unsigned long data);
int ptrace_stop_continue_test_detach(struct task_struct *child,
				     unsigned int data);
#endif

#endif /* _LINUX_PTRACE_STOP_CONTINUE_RUST_H */
