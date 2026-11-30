/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_TASK_FORK_CONTROL_RUST_H
#define _LINUX_TASK_FORK_CONTROL_RUST_H

#include <linux/err.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/types.h>

struct file;
struct multiprocess_signals;
struct pid;
struct signal_struct;
struct task_struct;

#ifdef CONFIG_RUST_TASK_FORK_CONTROL

struct task_struct *copy_process(struct pid *pid, int trace, int node,
				 struct kernel_clone_args *args);

struct task_struct *rust_helper_task_fork_current(void);
struct pid *rust_helper_task_fork_init_struct_pid(void);
int rust_helper_task_fork_pid_nr(struct pid *pid);
struct pid *rust_helper_task_fork_task_pgrp(struct task_struct *task);
struct pid *rust_helper_task_fork_task_session(struct task_struct *task);
bool rust_helper_task_fork_task_sigpending(void);
bool rust_helper_task_fork_fatal_signal_pending(void);
bool rust_helper_task_fork_active_pid_ns_matches_children(void);
bool rust_helper_task_fork_signal_unkillable(void);
bool rust_helper_task_fork_signal_autoreap(void);
bool rust_helper_task_fork_ns_capable_admin(void);
bool rust_helper_task_fork_nproc_overlimit(struct task_struct *task);
bool rust_helper_task_fork_can_override_nproc(struct task_struct *task);
bool rust_helper_task_fork_thread_limit_reached(void);
void rust_helper_task_fork_prepare_delayed(struct multiprocess_signals *delayed,
					   bool add_multiprocess);
void rust_helper_task_fork_remove_delayed(struct multiprocess_signals *delayed);
void rust_helper_task_fork_clear_nproc_exceeded(void);

void rust_helper_task_fork_init_task_pre_io(struct task_struct *task);
void rust_helper_task_fork_ftrace_graph(struct task_struct *task);
int rust_helper_task_fork_copy_exec_state(u64 clone_flags,
					  struct task_struct *task);
void rust_helper_task_fork_set_name(struct task_struct *task, const char *name);
void rust_helper_task_fork_set_user_worker_blocked(struct task_struct *task);
void rust_helper_task_fork_init_early(struct task_struct *task);
int rust_helper_task_fork_init_io_uring(struct task_struct *task);
void rust_helper_task_fork_init_task_post_io(struct task_struct *task);
int rust_helper_task_fork_init_mempolicy(struct task_struct *task);
void rust_helper_task_fork_init_policy(struct task_struct *task);
void rust_helper_task_fork_shm_init(struct task_struct *task);
int rust_helper_task_fork_perf_event_init(struct task_struct *task,
					  u64 clone_flags);
bool rust_helper_task_fork_set_kthread_struct(struct task_struct *task);
int rust_helper_task_fork_copy_fs(u64 clone_flags, struct task_struct *task,
				  bool umh, bool idle);
int rust_helper_task_fork_copy_files(u64 clone_flags, struct task_struct *task,
				     bool no_files);
int rust_helper_task_fork_copy_sighand(u64 clone_flags,
				       struct task_struct *task);
int rust_helper_task_fork_copy_io(u64 clone_flags, struct task_struct *task);

int rust_helper_task_fork_put_user_pidfd(int pidfd, int __user *uaddr);
void rust_helper_task_fork_init_post_pid(struct task_struct *task,
					 bool reset_sas);
void rust_helper_task_fork_init_post_cgroup(struct task_struct *task);
void rust_helper_task_fork_copy_oom_score_adj(u64 clone_flags,
					      struct task_struct *task);

void rust_helper_task_fork_lock_tasklist(void);
void rust_helper_task_fork_unlock_tasklist(void);
void rust_helper_task_fork_lock_sighand(struct task_struct *task);
void rust_helper_task_fork_unlock_sighand(struct task_struct *task);
void rust_helper_task_fork_klp_copy(struct task_struct *task);
void rust_helper_task_fork_sched_core_fork(struct task_struct *task);
void rust_helper_task_fork_rv_task(struct task_struct *task);
void rust_helper_task_fork_rseq(struct task_struct *task, u64 clone_flags);
bool rust_helper_task_fork_thread_group_leader(struct task_struct *task);
bool rust_helper_task_fork_pid_namespace_active(struct pid *pid);
void rust_helper_task_fork_copy_seccomp(struct task_struct *task);
void rust_helper_task_fork_set_no_new_privs(struct task_struct *task);
void rust_helper_task_fork_init_pid_links(struct task_struct *task);
void rust_helper_task_fork_ptrace_init(struct task_struct *task, bool trace);
void rust_helper_task_fork_init_task_pid(struct task_struct *task,
					 unsigned int type, struct pid *pid);
void rust_helper_task_fork_attach_pid(struct task_struct *task,
				      unsigned int type);
bool rust_helper_task_fork_is_child_reaper(struct pid *pid);
void rust_helper_task_fork_set_child_reaper(struct pid *pid,
					    struct task_struct *child);
struct tty_struct *rust_helper_task_fork_get_parent_tty(void);
struct signal_struct *
rust_helper_task_fork_real_parent_signal(struct task_struct *task);
void rust_helper_task_fork_add_child(struct task_struct *task);
void rust_helper_task_fork_add_task(struct task_struct *task);
void rust_helper_task_fork_inc_process_count(void);
void rust_helper_task_fork_inc_thread_counts(struct signal_struct *signal);
void rust_helper_task_fork_join_group_stop(struct task_struct *task);
void rust_helper_task_fork_add_thread(struct task_struct *task);
void rust_helper_task_fork_inc_total_forks(void);
void rust_helper_task_fork_inc_nr_threads(void);
void rust_helper_task_fork_del_delayed_locked(struct multiprocess_signals *sig);
int rust_helper_task_fork_futex_hash_allocate_default(void);
u64 rust_helper_task_fork_start_time(void);
u64 rust_helper_task_fork_start_boottime(void);
void rust_helper_task_fork_update_syscall_tracepoint(struct task_struct *task);
void rust_helper_task_fork_fd_install(int pidfd, struct file *pidfile);
void rust_helper_task_fork_proc_connector(struct task_struct *task);
void rust_helper_task_fork_perf_fork(struct task_struct *task);
void rust_helper_task_fork_trace_newtask(struct task_struct *task,
					 u64 clone_flags);
void rust_helper_task_fork_uprobe_copy(struct task_struct *task,
				       u64 clone_flags);
void rust_helper_task_fork_user_events(struct task_struct *task,
				       u64 clone_flags);
void rust_helper_task_fork_stackleak_init(struct task_struct *task);

void rust_helper_task_fork_cleanup_core(struct task_struct *task);
void rust_helper_task_fork_cleanup_cgroup(struct task_struct *task,
					  struct kernel_clone_args *args);
void rust_helper_task_fork_cleanup_pidfd(struct file *pidfile, int pidfd);
void rust_helper_task_fork_cleanup_pid(struct pid *pid);
void rust_helper_task_fork_cleanup_thread(struct task_struct *task);
void rust_helper_task_fork_cleanup_io(struct task_struct *task);
void rust_helper_task_fork_cleanup_namespaces(struct task_struct *task);
void rust_helper_task_fork_cleanup_mm(struct task_struct *task);
void rust_helper_task_fork_cleanup_signal(struct task_struct *task,
					  u64 clone_flags);
void rust_helper_task_fork_cleanup_sighand(struct task_struct *task);
void rust_helper_task_fork_cleanup_fs(struct task_struct *task);
void rust_helper_task_fork_cleanup_semundo(struct task_struct *task);
void rust_helper_task_fork_cleanup_security(struct task_struct *task);
void rust_helper_task_fork_cleanup_audit(struct task_struct *task);
void rust_helper_task_fork_cleanup_perf(struct task_struct *task);
void rust_helper_task_fork_cleanup_sched(struct task_struct *task);
void rust_helper_task_fork_cleanup_policy(struct task_struct *task);
void rust_helper_task_fork_cleanup_delayacct(struct task_struct *task);
void rust_helper_task_fork_cleanup_credentials(struct task_struct *task);
void rust_helper_task_fork_cleanup_task(struct task_struct *task);

#ifdef CONFIG_TASK_FORK_CONTROL_KUNIT_TEST
#define RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_TASK 1
#define RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_CREDENTIALS 2
#define RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_SCHED 3
#define RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_SECURITY 4
#define RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_MM 5
#define RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_NAMESPACES 6
#define RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_PID 7

u32 rust_task_fork_control_test_entry_count(void);
u32 rust_task_fork_control_test_complete_count(void);
u32 rust_task_fork_control_test_failure_count(void);
u32 rust_task_fork_control_test_cleanup_count(void);
u32 rust_task_fork_control_test_semundo_cleanup_count(void);
void rust_task_fork_control_test_fail_next(u32 stage);
#endif

#endif /* CONFIG_RUST_TASK_FORK_CONTROL */

#endif /* _LINUX_TASK_FORK_CONTROL_RUST_H */
