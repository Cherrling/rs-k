/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_WAIT_CHILD_STATE_RUST_H
#define _LINUX_WAIT_CHILD_STATE_RUST_H

#include <linux/pid.h>
#include <linux/types.h>
#include <linux/uaccess.h>

struct list_head;
struct rusage;
struct task_struct;
struct wait_opts;
struct waitid_info;

#ifdef CONFIG_RUST_WAIT_CHILD_STATE

long kernel_waitid(int which, pid_t upid, struct waitid_info *infop,
		   int options, struct rusage *ru);

struct task_struct *rust_helper_wait_current(void);
void rust_helper_wait_init_opts(struct wait_opts *wo, int type, int flags,
				struct pid *pid, struct waitid_info *infop,
				int stat, struct rusage *ru);
int rust_helper_wait_opts_type(struct wait_opts *wo);
int rust_helper_wait_opts_flags(struct wait_opts *wo);
struct pid *rust_helper_wait_opts_pid(struct wait_opts *wo);
int rust_helper_wait_opts_stat(struct wait_opts *wo);
int rust_helper_wait_opts_notask(struct wait_opts *wo);
void rust_helper_wait_opts_set_notask(struct wait_opts *wo, int error);
void *rust_helper_wait_child_private(struct wait_opts *wo);

int rust_helper_wait_task_exit_state(struct task_struct *task);
int rust_helper_wait_task_exit_signal(struct task_struct *task);
bool rust_helper_wait_task_ptraced(struct task_struct *task);
bool rust_helper_wait_task_ptrace_reparented(struct task_struct *task);
bool rust_helper_wait_delay_group_leader(struct task_struct *task);
struct task_struct *rust_helper_wait_task_parent(struct task_struct *task);
struct task_struct *rust_helper_wait_task_real_parent(struct task_struct *task);
bool rust_helper_wait_same_thread_group(struct task_struct *left,
					struct task_struct *right);
struct pid *rust_helper_wait_task_pid_type(struct task_struct *task, int type);
bool rust_helper_wait_pid_has_task(struct pid *pid, int type);
struct task_struct *rust_helper_wait_pid_task(struct pid *pid, int type);
struct task_struct *rust_helper_wait_next_thread(struct task_struct *task);
struct task_struct *rust_helper_wait_next_child(struct task_struct *task,
						struct list_head **cursor);
struct task_struct *rust_helper_wait_next_ptracee(struct task_struct *task,
						  struct list_head **cursor);

int rust_helper_wait_reap_zombie(struct wait_opts *wo,
				 struct task_struct *task);
int rust_helper_wait_observe_stopped(struct wait_opts *wo, bool ptrace,
				     struct task_struct *task);
int rust_helper_wait_observe_continued(struct wait_opts *wo,
				       struct task_struct *task);

void rust_helper_wait_tasklist_read_lock(void);
void rust_helper_wait_tasklist_read_unlock(void);
void rust_helper_wait_prepare_queue(struct wait_opts *wo);
void rust_helper_wait_remove_queue(struct wait_opts *wo);
bool rust_helper_wait_signal_pending(void);
void rust_helper_wait_schedule(void);
void rust_helper_wait_set_interruptible(void);
void rust_helper_wait_set_running(void);
void rust_helper_wait_trace(struct pid *pid);

struct pid *rust_helper_wait_find_get_pid(pid_t pid);
struct pid *rust_helper_wait_get_task_pid(struct task_struct *task, int type);
struct pid *rust_helper_wait_pidfd_get_pid(int fd, unsigned int *flags);
void rust_helper_wait_put_pid(struct pid *pid);
int rust_helper_wait_put_user_status(int __user *addr, int status);
void rust_helper_wait_store_status(int *addr, int status);

#ifdef CONFIG_WAIT_CHILD_STATE_KUNIT_TEST
#define RUST_WAIT_CHILD_TEST_PREPARE 0
#define RUST_WAIT_CHILD_TEST_WAIT 1
#define RUST_WAIT_CHILD_TEST_SEARCH 2
#define RUST_WAIT_CHILD_TEST_ZOMBIE 3
#define RUST_WAIT_CHILD_TEST_STOPPED 4
#define RUST_WAIT_CHILD_TEST_CONTINUED 5
#define RUST_WAIT_CHILD_TEST_QUEUE 6
#define RUST_WAIT_CHILD_TEST_SCHEDULE 7
#define RUST_WAIT_CHILD_TEST_COMPLETE 8
#define RUST_WAIT_CHILD_TEST_STAGE_COUNT 9

void rust_wait_child_state_test_reset(void);
u32 rust_wait_child_state_test_count(u32 stage);
u32 rust_wait_child_state_test_failure_count(void);
void rust_wait_child_state_test_fail_next(u32 stage);
int rust_wait_child_state_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_WAIT_CHILD_STATE */

#endif /* _LINUX_WAIT_CHILD_STATE_RUST_H */
