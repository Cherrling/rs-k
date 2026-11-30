/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_TASK_FORK_PUBLICATION_RUST_H
#define _LINUX_TASK_FORK_PUBLICATION_RUST_H

#include <linux/types.h>

struct rq;
struct rq_flags;
struct task_struct;

#ifdef CONFIG_RUST_TASK_FORK_PUBLICATION

#ifdef CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST
#define RUST_TASK_FORK_PUBLICATION_TEST_ENTRY 0
#define RUST_TASK_FORK_PUBLICATION_TEST_STATE_RUNNING 1
#define RUST_TASK_FORK_PUBLICATION_TEST_RECENT_CPU 2
#define RUST_TASK_FORK_PUBLICATION_TEST_CPU_SELECTED 3
#define RUST_TASK_FORK_PUBLICATION_TEST_RQ_LOCKED 4
#define RUST_TASK_FORK_PUBLICATION_TEST_CLOCK_UPDATED 5
#define RUST_TASK_FORK_PUBLICATION_TEST_UTIL_AVG_READY 6
#define RUST_TASK_FORK_PUBLICATION_TEST_ACTIVATED 7
#define RUST_TASK_FORK_PUBLICATION_TEST_TRACED 8
#define RUST_TASK_FORK_PUBLICATION_TEST_PREEMPTION 9
#define RUST_TASK_FORK_PUBLICATION_TEST_TASK_WOKEN 10
#define RUST_TASK_FORK_PUBLICATION_TEST_RQ_REPINNED 11
#define RUST_TASK_FORK_PUBLICATION_TEST_COMPLETE 12
#define RUST_TASK_FORK_PUBLICATION_TEST_STAGE_COUNT 13

u32 rust_fork_pub_test_entry_count(void);
u32 rust_fork_pub_test_complete_count(void);
u32 rust_fork_pub_test_stage_count(u32 stage);
#endif /* CONFIG_TASK_FORK_PUBLICATION_KUNIT_TEST */

#define RUST_TASK_FORK_PUBLICATION_WF_FORK 0x04
#define RUST_TASK_FORK_PUBLICATION_ENQUEUE_NOCLOCK 0x0008
#define RUST_TASK_FORK_PUBLICATION_ENQUEUE_INITIAL 0x00080000

void rust_helper_fork_pub_lock_pi(struct task_struct *task,
				  struct rq_flags *rf);
void rust_helper_fork_pub_unlock_pi(struct task_struct *task,
				    struct rq_flags *rf);
int rust_helper_fork_pub_task_cpu(const struct task_struct *task);
void rust_helper_fork_pub_set_cpu(struct task_struct *task, unsigned int cpu);
struct rq *rust_helper_fork_pub_rq_lock(struct task_struct *task,
					struct rq_flags *rf);
void rust_helper_fork_pub_rq_unlock(struct rq *rq, struct task_struct *task,
				    struct rq_flags *rf);
void rust_helper_fork_pub_util_avg(struct task_struct *task);
void rust_helper_fork_pub_trace(struct task_struct *task);
bool rust_helper_fork_pub_has_task_woken(const struct task_struct *task);
void rust_helper_fork_pub_task_woken(struct rq *rq, struct task_struct *task);

#endif /* CONFIG_RUST_TASK_FORK_PUBLICATION */

#endif /* _LINUX_TASK_FORK_PUBLICATION_RUST_H */
