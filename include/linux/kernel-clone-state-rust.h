/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_KERNEL_CLONE_STATE_RUST_H
#define _LINUX_KERNEL_CLONE_STATE_RUST_H

#include <linux/completion.h>
#include <linux/sched/task.h>
#include <linux/types.h>

struct pid;
struct task_struct;

bool clone3_args_valid(struct kernel_clone_args *kargs);

#ifdef CONFIG_RUST_KERNEL_CLONE_STATE

bool rust_helper_kernel_clone_valid_signal(int signal);
bool rust_helper_kernel_clone_access_ok(unsigned long address,
					unsigned long size);
bool rust_helper_kernel_clone_stack_grows_up(void);
bool rust_helper_kernel_clone_ptrace_event_enabled(int event);
struct task_struct *
rust_helper_kernel_clone_copy_process(int trace,
				      struct kernel_clone_args *args);
void rust_helper_kernel_clone_add_latent_entropy(void);
void rust_helper_kernel_clone_trace_process_fork(struct task_struct *task);
struct pid *rust_helper_kernel_clone_get_task_pid(struct task_struct *task);
int rust_helper_kernel_clone_publish_parent_tid(pid_t nr,
						int __user *parent_tid);
void rust_helper_kernel_clone_prepare_vfork(struct task_struct *task,
					    struct completion *vfork);
bool rust_helper_kernel_clone_lru_gen_walks_mmu(void);
void rust_helper_kernel_clone_lru_add_mm(struct task_struct *task);
void rust_helper_kernel_clone_ptrace_event_pid(int event, struct pid *pid);
bool rust_helper_kernel_clone_wait_for_vfork_done(struct task_struct *task,
						  struct completion *vfork);

#ifdef CONFIG_KERNEL_CLONE_STATE_KUNIT_TEST
#define RUST_KERNEL_CLONE_TEST_VALIDATE 1
#define RUST_KERNEL_CLONE_TEST_CONSTRUCT 2
#define RUST_KERNEL_CLONE_TEST_TRACE_FORK 3
#define RUST_KERNEL_CLONE_TEST_PID 4
#define RUST_KERNEL_CLONE_TEST_PARENT_TID 5
#define RUST_KERNEL_CLONE_TEST_VFORK_SETUP 6
#define RUST_KERNEL_CLONE_TEST_LRU_REGISTER 7
#define RUST_KERNEL_CLONE_TEST_PUBLISH 8
#define RUST_KERNEL_CLONE_TEST_VFORK_WAIT 9
#define RUST_KERNEL_CLONE_TEST_COMPLETE 10
#define RUST_KERNEL_CLONE_TEST_STAGE_COUNT 11

void rust_kernel_clone_state_test_reset(void);
u32 rust_kernel_clone_state_test_count(u32 stage);
u32 rust_kernel_clone_state_test_failure_count(void);
u32 rust_kernel_clone_state_test_valid_count(void);
u32 rust_kernel_clone_state_test_invalid_count(void);
void rust_kernel_clone_state_test_fail_next(u32 stage);
int rust_kernel_clone_state_test_simulate_failure(u32 stage);
#endif

#endif /* CONFIG_RUST_KERNEL_CLONE_STATE */

#endif /* _LINUX_KERNEL_CLONE_STATE_RUST_H */
