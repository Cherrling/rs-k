/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SIGNAL_CONTROL_STATE_RUST_H
#define _LINUX_SIGNAL_CONTROL_STATE_RUST_H

#include <linux/signal_types.h>
#include <linux/types.h>

struct signal_struct;
struct sigpending;
struct task_struct;

#define RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_SET_JOBCTL_PENDING 1
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_CLEAR_JOBCTL_TRAPPING 2
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_CLEAR_JOBCTL_PENDING 3
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_PARTICIPATE_GROUP_STOP 4
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_TASK_JOIN_GROUP_STOP 5
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_FLUSH_SIGNALS 6
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_IGNORE_SIGNALS 7
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_FLUSH_SIGNAL_HANDLERS 8
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_KERNEL_SIGACTION 9
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_DO_SIGACTION 10
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_SET_TASK_BLOCKED 11
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_SET_CURRENT_BLOCKED 12
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_SET_CURRENT_BLOCKED_RAW 13
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_SIGPROCMASK 14
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_CHECK_PTRACE_OPTIONS 15
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_PTRACE_SETOPTIONS 16
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_PTRACE_GETSIGINFO 17
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_PTRACE_SETSIGINFO 18
#define RUST_SIGNAL_CONTROL_TEST_ENTRY_COUNT 18

#define RUST_SIGNAL_CONTROL_TEST_STAGE_ENTRY 0
#define RUST_SIGNAL_CONTROL_TEST_STAGE_PROGRESS 1
#define RUST_SIGNAL_CONTROL_TEST_STAGE_ROLLBACK 2
#define RUST_SIGNAL_CONTROL_TEST_STAGE_COMPLETE 3

bool task_participate_group_stop(struct task_struct *task);
void __set_task_blocked(struct task_struct *task, const sigset_t *newset);
int check_ptrace_options(unsigned long data);
int ptrace_setoptions(struct task_struct *child, unsigned long data);
int ptrace_getsiginfo(struct task_struct *child, kernel_siginfo_t *info);
int ptrace_setsiginfo(struct task_struct *child, const kernel_siginfo_t *info);

#ifdef CONFIG_RUST_SIGNAL_CONTROL_STATE

void rust_helper_signal_control_check_set_mask(unsigned long mask);
void rust_helper_signal_control_check_clear_mask(unsigned long mask);
void rust_helper_signal_control_mb(void);
void rust_helper_signal_control_wake_jobctl_trapping(struct task_struct *task);
void rust_helper_signal_control_warn_once(bool condition);
void rust_helper_signal_control_set_stop_flags(struct signal_struct *signal,
					       unsigned int flags);
void rust_helper_signal_control_lock_current_sighand(void);
void rust_helper_signal_control_unlock_current_sighand(void);
unsigned long rust_helper_signal_control_lock_sighand(struct task_struct *task);
void rust_helper_signal_control_unlock_sighand(struct task_struct *task,
					       unsigned long flags);
void rust_helper_signal_control_unlock_task_sighand(struct task_struct *task,
						    unsigned long flags);
void rust_helper_signal_control_clear_sigpending_flag(struct task_struct *task);
void rust_helper_signal_control_flush_sigqueue_mask(struct task_struct *task,
						    sigset_t *mask,
						    struct sigpending *pending);
bool rust_helper_signal_control_sig_kernel_only(int sig);
bool rust_helper_signal_control_handler_is_ign(__sighandler_t handler);
bool rust_helper_signal_control_sig_handler_ignored(__sighandler_t handler,
						    int sig);
__sighandler_t rust_helper_signal_control_sig_ign(void);
__sighandler_t rust_helper_signal_control_sig_dfl(void);
void rust_helper_signal_control_sig_empty(sigset_t *set);
void rust_helper_signal_control_sig_add(sigset_t *set, int sig);
void rust_helper_signal_control_sig_remove_unblockable(sigset_t *set);
bool rust_helper_signal_control_sig_equal(const sigset_t *left,
					  const sigset_t *right);
void rust_helper_signal_control_sig_or(sigset_t *dest, const sigset_t *left,
				       const sigset_t *right);
void rust_helper_signal_control_sig_andnot(sigset_t *dest, const sigset_t *left,
					   const sigset_t *right);
void rust_helper_signal_control_clear_action_restorer(
	struct k_sigaction *action);
struct task_struct *
rust_helper_signal_control_first_thread(struct signal_struct *signal);
struct task_struct *
rust_helper_signal_control_next_thread(struct task_struct *task);
bool rust_helper_signal_control_thread_group_empty(struct task_struct *task);
void rust_helper_signal_control_posix_unignore(struct task_struct *task,
					       int sig);
unsigned int rust_helper_signal_control_seccomp_mode(void);
void rust_helper_signal_control_copy_siginfo(kernel_siginfo_t *dest,
					     const kernel_siginfo_t *source);

#ifdef CONFIG_SIGNAL_CONTROL_STATE_KUNIT_TEST
void rust_signal_control_test_reset(void);
void rust_signal_control_test_scope(bool isolated);
void rust_signal_control_test_capture(bool active);
void rust_signal_control_test_fail_next(u32 entry, u32 stage);
u32 rust_signal_control_test_failure_count(void);
u32 rust_signal_control_test_count(u32 entry, u32 stage);
bool rust_signal_control_test_state_clear(void);
void rust_signal_control_test_exercise(u32 entry);
void rust_signal_control_test_observe_all(void);
#endif

#endif /* CONFIG_RUST_SIGNAL_CONTROL_STATE */

#endif /* _LINUX_SIGNAL_CONTROL_STATE_RUST_H */
