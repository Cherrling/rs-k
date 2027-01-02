/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_SCHED_PROXY_EXEC_STATE_RUST_H
#define _LINUX_SCHED_PROXY_EXEC_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/types.h>

struct mutex;
struct rq;
struct rq_flags;
struct task_struct;

#define RUST_SCHED_PROXY_PLAN_RETURN_TASK 1U
#define RUST_SCHED_PROXY_PLAN_CLEAR_DEACTIVATE 2U
#define RUST_SCHED_PROXY_PLAN_IDLE 3U
#define RUST_SCHED_PROXY_PLAN_MIGRATE 4U
#define RUST_SCHED_PROXY_PLAN_RETRY 5U
#define RUST_SCHED_PROXY_PLAN_PUBLISH 6U

#define RUST_SCHED_PROXY_INPUT_OWNER_PRESENT 0x0001U
#define RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ 0x0002U
#define RUST_SCHED_PROXY_INPUT_OWNER_DELAYED 0x0004U
#define RUST_SCHED_PROXY_INPUT_OWNER_OTHER_CPU 0x0008U
#define RUST_SCHED_PROXY_INPUT_OWNER_MIGRATING 0x0010U
#define RUST_SCHED_PROXY_INPUT_OWNER_QUEUED 0x0020U
#define RUST_SCHED_PROXY_INPUT_OWNER_SELF 0x0040U
#define RUST_SCHED_PROXY_INPUT_CURRENT_IN_CHAIN 0x0080U
#define RUST_SCHED_PROXY_INPUT_OWNER_RACED 0x0100U

#define RUST_SCHED_PROXY_STAGE_ENTRY 0
#define RUST_SCHED_PROXY_STAGE_MISSING 1
#define RUST_SCHED_PROXY_STAGE_CHECKED 2
#define RUST_SCHED_PROXY_STAGE_PUBLISHED 3
#define RUST_SCHED_PROXY_STAGE_IDLE 4
#define RUST_SCHED_PROXY_STAGE_DEACTIVATE 5
#define RUST_SCHED_PROXY_STAGE_MIGRATE 6
#define RUST_SCHED_PROXY_STAGE_RETURN_OWNER 7
#define RUST_SCHED_PROXY_STAGE_RETURN_TASK 8
#define RUST_SCHED_PROXY_STAGE_RETRY 9
#define RUST_SCHED_PROXY_STAGE_ROLLBACK 10
#define RUST_SCHED_PROXY_STAGE_COMPLETE 11
#define RUST_SCHED_PROXY_STAGE_COUNT 12

#define RUST_SCHED_PROXY_FAIL_ADMISSION 0
#define RUST_SCHED_PROXY_FAIL_PUBLISH 1
#define RUST_SCHED_PROXY_FAIL_TRANSITION 2

#ifdef CONFIG_SCHED_PROXY_EXEC
struct task_struct *find_proxy_task(struct rq *rq, struct task_struct *donor,
				    struct rq_flags *rf);
#endif

#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
struct mutex *rust_helper_sched_proxy_get_blocked_on(struct task_struct *task);
void rust_helper_sched_proxy_lock_edge(struct mutex *mutex,
				       struct task_struct *task);
void rust_helper_sched_proxy_unlock_edge(struct mutex *mutex,
					 struct task_struct *task);
struct mutex *
rust_helper_sched_proxy_recheck_blocked_on(struct task_struct *task);
struct task_struct *rust_helper_sched_proxy_get_owner(struct mutex *mutex);
void rust_helper_sched_proxy_clear_blocked_locked(struct task_struct *task);
void rust_helper_sched_proxy_clear_blocked_unlocked(struct task_struct *task);
struct task_struct *
rust_helper_sched_proxy_get_blocked_donor(struct task_struct *task);
void rust_helper_sched_proxy_set_blocked_donor(struct task_struct *task,
					       struct task_struct *donor);
bool rust_helper_sched_proxy_task_is_blocked(struct task_struct *task);
void rust_helper_sched_proxy_set_task_is_blocked(struct task_struct *task,
						 bool blocked);
bool rust_helper_sched_proxy_task_current(struct rq *rq,
					  struct task_struct *task);
bool rust_helper_sched_proxy_owner_on_rq(struct task_struct *task);
bool rust_helper_sched_proxy_owner_delayed(struct task_struct *task);
unsigned int rust_helper_sched_proxy_task_cpu(struct task_struct *task);
bool rust_helper_sched_proxy_task_migrating(struct task_struct *task);
bool rust_helper_sched_proxy_task_queued(struct task_struct *task);
unsigned int rust_helper_sched_proxy_cpu_of(struct rq *rq);
void rust_helper_sched_proxy_put_prev_set_next(struct rq *rq);
void rust_helper_sched_proxy_set_idle_transition(struct rq *rq);
void rust_helper_sched_proxy_mark_idle_resched(struct rq *rq);
struct task_struct *rust_helper_sched_proxy_idle(struct rq *rq);
unsigned long rust_helper_sched_proxy_task_state(struct task_struct *task);
void rust_helper_sched_proxy_warn_running(void);
void rust_helper_sched_proxy_warn_blocked_on(void);
void rust_helper_sched_proxy_warn_owner_not_on_rq(void);
void rust_helper_sched_proxy_block_task(struct rq *rq, struct task_struct *task,
					unsigned long state);
void rust_helper_sched_proxy_assert_migration(struct rq *rq,
					      struct task_struct *task);
void rust_helper_sched_proxy_deactivate(struct rq *rq,
					struct task_struct *task);
struct rq *rust_helper_sched_proxy_cpu_rq(unsigned int cpu);
unsigned int rust_helper_sched_proxy_wake_cpu(struct task_struct *task);
void rust_helper_sched_proxy_set_task_cpu(struct task_struct *task,
					  unsigned int cpu);
void rust_helper_sched_proxy_set_wake_cpu(struct task_struct *task,
					  unsigned int cpu);
void rust_helper_sched_proxy_release_rq_lock(struct rq *rq,
					     struct rq_flags *rf);
void rust_helper_sched_proxy_attach_one_task(struct rq *rq,
					     struct task_struct *task);
void rust_helper_sched_proxy_reacquire_rq_lock(struct rq *rq,
					       struct rq_flags *rf);

#ifdef CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST
void rust_sched_proxy_test_reset(void);
unsigned int rust_sched_proxy_test_count(unsigned int stage);
unsigned int rust_sched_proxy_test_failure_count(void);
void rust_sched_proxy_test_fail_next(unsigned int failure);
unsigned int rust_sched_proxy_test_last_plan(void);
unsigned int rust_sched_proxy_test_ownerless_plan(bool task_current);
unsigned int rust_sched_proxy_test_edge_plan(unsigned int inputs);
#endif

#endif /* CONFIG_RUST_SCHED_PROXY_EXEC_STATE */

#if defined(CONFIG_SCHED_PROXY_EXEC_STATE_KUNIT_TEST) && \
	defined(CONFIG_SCHED_PROXY_EXEC)
struct task_struct *sched_proxy_exec_state_test_call(struct task_struct *donor);
#endif

#endif /* _LINUX_SCHED_PROXY_EXEC_STATE_RUST_H */
