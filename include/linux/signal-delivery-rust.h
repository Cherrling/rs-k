/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SIGNAL_DELIVERY_RUST_H
#define _LINUX_SIGNAL_DELIVERY_RUST_H

#include <linux/types.h>

struct kernel_siginfo;
struct ksignal;
struct k_sigaction;
struct task_struct;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
void rust_helper_signal_delivery_clear_notify(void);
bool rust_helper_signal_delivery_task_work_pending(void);
void rust_helper_signal_delivery_task_work_run(void);
bool rust_helper_signal_delivery_task_sigpending(void);
void *rust_helper_signal_delivery_blocked(void);
bool rust_helper_signal_delivery_uprobe_deny(void);
void rust_helper_signal_delivery_try_to_freeze(void);
void rust_helper_signal_delivery_lock_sighand(void);
void rust_helper_signal_delivery_unlock_sighand(void);
unsigned int rust_helper_signal_delivery_clear_cld(void);
bool rust_helper_signal_delivery_group_terminal(void);
void rust_helper_signal_delivery_remove_pending(int sig);
void rust_helper_signal_delivery_trace(int sig, struct kernel_siginfo *info);
void rust_helper_signal_delivery_recalc(void);
bool rust_helper_signal_delivery_stop_pending(void);
bool rust_helper_signal_delivery_do_stop(int signr);
bool rust_helper_signal_delivery_has_trap(void);
bool rust_helper_signal_delivery_has_freeze_trap(void);
void rust_helper_signal_delivery_do_trap(void);
void rust_helper_signal_delivery_do_freeze_trap(void);
bool rust_helper_signal_delivery_cgroup_frozen(void);
void rust_helper_signal_delivery_leave_frozen(bool fatal);
bool rust_helper_signal_delivery_ptraced(void);
bool rust_helper_signal_delivery_action_immutable(int sig);
int rust_helper_signal_delivery_ptrace_signal(int sig,
					      struct kernel_siginfo *info,
					      unsigned int pid_type);
bool rust_helper_signal_delivery_action_ignored(int sig);
bool rust_helper_signal_delivery_action_default(int sig);
void rust_helper_signal_delivery_copy_action(int sig, struct ksignal *ksig);
bool rust_helper_signal_delivery_action_exposes_tags(struct ksignal *ksig);
bool rust_helper_signal_delivery_ignored_signal(int sig);
bool rust_helper_signal_delivery_kernel_only(int sig);
bool rust_helper_signal_delivery_kernel_stop(int sig);
bool rust_helper_signal_delivery_kernel_coredump(int sig);
bool rust_helper_signal_delivery_unkillable(void);
bool rust_helper_signal_delivery_orphaned_pgrp(void);
void rust_helper_signal_delivery_read_lock_tasklist(void);
void rust_helper_signal_delivery_read_unlock_tasklist(void);
void rust_helper_signal_delivery_notify_parent(bool tracer, int why);
bool rust_helper_signal_delivery_leader_reparented(void);
void rust_helper_signal_delivery_notify_leader(bool tracer, int why);
void rust_helper_signal_delivery_set_signaled(void);
bool rust_helper_signal_delivery_print_fatal(void);
void rust_helper_signal_delivery_print_fatal_signal(int sig);
void rust_helper_signal_delivery_coredump_connector(void);
void rust_helper_signal_delivery_coredump(struct ksignal *ksig);
bool rust_helper_signal_delivery_user_worker(void);
__noreturn void rust_helper_signal_delivery_group_exit(int sig);
void rust_helper_signal_delivery_hide_tags(struct ksignal *ksig);

#ifdef CONFIG_SIGNAL_DELIVERY_KUNIT_TEST
void rust_signal_delivery_test_reset(void);
u32 rust_signal_delivery_test_initial_count(void);
u32 rust_signal_delivery_test_cld_count(void);
u32 rust_signal_delivery_test_terminal_count(void);
u32 rust_signal_delivery_test_stop_count(void);
u32 rust_signal_delivery_test_trap_count(void);
u32 rust_signal_delivery_test_freeze_count(void);
u32 rust_signal_delivery_test_dequeue_count(void);
u32 rust_signal_delivery_test_ptrace_count(void);
u32 rust_signal_delivery_test_action_count(void);
u32 rust_signal_delivery_test_ignore_count(void);
u32 rust_signal_delivery_test_handler_count(void);
u32 rust_signal_delivery_test_default_ignore_count(void);
u32 rust_signal_delivery_test_group_stop_count(void);
u32 rust_signal_delivery_test_fatal_count(void);
u32 rust_signal_delivery_test_empty_count(void);
u32 rust_signal_delivery_test_delivery_count(void);
#endif
#endif /* CONFIG_RUST_SIGNAL_DELIVERY */

#ifdef CONFIG_SIGNAL_DELIVERY_KUNIT_TEST
void signal_delivery_test_set_action(int sig, void (*handler)(int),
				     unsigned long flags);
void signal_delivery_test_save_action(int sig, struct k_sigaction *saved);
void signal_delivery_test_restore_action(int sig,
					 const struct k_sigaction *saved);
void signal_delivery_test_set_blocked(int sig, bool blocked);
int signal_delivery_test_send(int sig);
int signal_delivery_test_set_group_exit(int sig);
#endif

#endif /* _LINUX_SIGNAL_DELIVERY_RUST_H */
