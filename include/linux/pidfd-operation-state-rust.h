/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PIDFD_OPERATION_STATE_RUST_H
#define _LINUX_PIDFD_OPERATION_STATE_RUST_H

#include <linux/pid.h>
#include <linux/signal_types.h>
#include <linux/types.h>
#include <linux/uaccess.h>

struct fd;
struct file;
struct pid_namespace;
struct poll_table_struct;
struct task_struct;

int pidfd_create(struct pid *pid, unsigned int flags);
int pidfd_open(pid_t pid, unsigned int flags);
long pidfd_send_signal(int pidfd, int sig, siginfo_t __user *info,
		       unsigned int flags);

#ifdef CONFIG_RUST_PIDFD_OPERATION_STATE

__poll_t pidfd_poll(struct file *file, struct poll_table_struct *pts);

struct file *rust_helper_pidfd_fdget(unsigned int fd, struct fd *out);
void rust_helper_pidfd_fdput(struct fd *out);
unsigned int rust_helper_pidfd_file_flags(const struct file *file);
bool rust_helper_pidfd_file_is_pidfs(const struct file *file);
struct pid *rust_helper_pidfd_file_pid(const struct file *file);
struct pid *rust_helper_pidfd_tgid_to_pid(const struct file *file);

bool rust_helper_pidfd_has_task(struct pid *pid, int type);
struct pid *rust_helper_pidfd_get_pid_ref(struct pid *pid);
struct pid *rust_helper_pidfd_find_get_pid(pid_t pid);
struct pid *rust_helper_pidfd_get_task_pid(struct task_struct *task, int type);
struct pid *rust_helper_pidfd_task_pid(struct task_struct *task);
struct task_struct *rust_helper_pidfd_pid_task(struct pid *pid, int type);
struct task_struct *rust_helper_pidfd_get_pid_task(struct pid *pid, int type);
void rust_helper_pidfd_put_pid(struct pid *pid);
struct task_struct *rust_helper_pidfd_current(void);

void rust_helper_pidfd_wait_lock(struct pid *pid);
void rust_helper_pidfd_wait_unlock(struct pid *pid);
int rust_helper_pidfd_get_unused_fd(void);
void rust_helper_pidfd_put_unused_fd(unsigned int fd);
struct file *rust_helper_pidfd_alloc_file(struct pid *pid, unsigned int flags);
void rust_helper_pidfd_store_file(struct file **ret_file, struct file *file);
void rust_helper_pidfd_put_file(struct file *file);
void rust_helper_pidfd_fd_install(unsigned int fd, struct file *file);

void rust_helper_pidfd_poll_wait(struct file *file, struct pid *pid,
				 struct poll_table_struct *pts);
void rust_helper_pidfd_rcu_read_lock(void);
void rust_helper_pidfd_rcu_read_unlock(void);
int rust_helper_pidfd_task_exit_state(struct task_struct *task);
bool rust_helper_pidfd_delay_group_leader(struct task_struct *task);
void rust_helper_pidfd_warn_not_exited(struct task_struct *task);
void rust_helper_pidfd_wake_notify(struct pid *pid);

int rust_helper_pidfd_copy_siginfo(kernel_siginfo_t *kinfo,
				   siginfo_t __user *info);
bool rust_helper_pidfd_si_code_reserved(int si_code);
bool rust_helper_pidfd_current_pid_is(struct pid *pid);
void rust_helper_pidfd_prepare_kill_siginfo(int sig, kernel_siginfo_t *kinfo,
					    int type);
int rust_helper_pidfd_kill_pgrp_info(int sig, kernel_siginfo_t *kinfo,
				     struct pid *pid);
int rust_helper_pidfd_kill_pid_info_type(int sig, kernel_siginfo_t *kinfo,
					 struct pid *pid, int type);
struct pid_namespace *rust_helper_pidfd_active_ns(void);
struct pid_namespace *rust_helper_pidfd_pid_ns(struct pid *pid);
struct pid_namespace *rust_helper_pidfd_ns_parent(struct pid_namespace *ns);

#ifdef CONFIG_PIDFD_OPERATION_STATE_KUNIT_TEST
#define RUST_PIDFD_TEST_VALIDATE 0
#define RUST_PIDFD_TEST_LOOKUP 1
#define RUST_PIDFD_TEST_PREPARE_LOCK 2
#define RUST_PIDFD_TEST_FD_RESERVE 3
#define RUST_PIDFD_TEST_FILE_ALLOC 4
#define RUST_PIDFD_TEST_INSTALL 5
#define RUST_PIDFD_TEST_GET_DATA 6
#define RUST_PIDFD_TEST_GET_TASK 7
#define RUST_PIDFD_TEST_SIGNAL_LOOKUP 8
#define RUST_PIDFD_TEST_SIGNAL_INFO 9
#define RUST_PIDFD_TEST_SIGNAL_SEND 10
#define RUST_PIDFD_TEST_POLL 11
#define RUST_PIDFD_TEST_NOTIFY 12
#define RUST_PIDFD_TEST_COMPLETE 13
#define RUST_PIDFD_TEST_STAGE_COUNT 14

void rust_pidfd_operation_state_test_reset(void);
u32 rust_pidfd_operation_state_test_count(u32 stage);
u32 rust_pidfd_operation_state_test_failure_count(void);
void rust_pidfd_operation_state_test_fail_next(u32 stage);
int rust_pidfd_operation_state_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_PIDFD_OPERATION_STATE */

#endif /* _LINUX_PIDFD_OPERATION_STATE_RUST_H */
