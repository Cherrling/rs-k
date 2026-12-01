/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_RTMUTEX_RUST_H
#define _LINUX_RTMUTEX_RUST_H

#include <linux/compiler_types.h>
#include <linux/rtmutex.h>
#include <linux/types.h>

struct task_struct;

#ifdef CONFIG_RUST_RTMUTEX_PI_TRANSITION

#define RUST_RTMUTEX_TAKE_FAILED 0
#define RUST_RTMUTEX_TAKE_ACQUIRED 1

#define RUST_RTMUTEX_STAGE_ENTRY 0
#define RUST_RTMUTEX_STAGE_MARK_WAITERS 1
#define RUST_RTMUTEX_STAGE_OWNER 2
#define RUST_RTMUTEX_STAGE_QUEUED 3
#define RUST_RTMUTEX_STAGE_TRYLOCK 4
#define RUST_RTMUTEX_STAGE_DEQUEUE 5
#define RUST_RTMUTEX_STAGE_TASK_LOCK 6
#define RUST_RTMUTEX_STAGE_CLEAR_BLOCKED 7
#define RUST_RTMUTEX_STAGE_ENQUEUE_PI 8
#define RUST_RTMUTEX_STAGE_SET_OWNER 9
#define RUST_RTMUTEX_STAGE_COMPLETE 10
#define RUST_RTMUTEX_STAGE_COUNT 11

int rust_rtmutex_try_to_take_transition(struct rt_mutex_base *lock,
					struct task_struct *task,
					struct rt_mutex_waiter *waiter,
					bool allow_lateral_steal);

void rust_helper_rtmutex_mark_waiters(struct rt_mutex_base *lock);
struct task_struct *rust_helper_rtmutex_owner(struct rt_mutex_base *lock);
bool rust_helper_rtmutex_has_waiters(struct rt_mutex_base *lock);
struct rt_mutex_waiter *
rust_helper_rtmutex_top_waiter(struct rt_mutex_base *lock);
int rust_helper_rtmutex_waiter_prio(struct rt_mutex_waiter *waiter);
u64 rust_helper_rtmutex_waiter_deadline(struct rt_mutex_waiter *waiter);
int rust_helper_rtmutex_task_prio(struct task_struct *task);
u64 rust_helper_rtmutex_task_deadline(struct task_struct *task);
void rust_helper_rtmutex_dequeue_waiter(struct rt_mutex_base *lock,
					struct rt_mutex_waiter *waiter);
void rust_helper_rtmutex_task_pi_lock(struct task_struct *task);
void rust_helper_rtmutex_task_pi_unlock(struct task_struct *task);
void rust_helper_rtmutex_clear_blocked(struct task_struct *task);
void rust_helper_rtmutex_enqueue_pi(struct task_struct *task,
				    struct rt_mutex_waiter *waiter);
void rust_helper_rtmutex_set_owner(struct rt_mutex_base *lock,
				   struct task_struct *task);

#ifdef CONFIG_RTMUTEX_PI_TRANSITION_KUNIT_TEST
int rust_helper_rtmutex_pi_transition_test_run(struct rt_mutex_base *lock,
					       struct task_struct *task,
					       bool allow_lateral_steal);
bool rust_rtmutex_pi_transition_test_steal_action(int waiter_prio,
						  u64 waiter_deadline,
						  int top_prio,
						  u64 top_deadline,
						  bool allow_lateral_steal);
void rust_rtmutex_pi_transition_test_reset(void);
unsigned int rust_rtmutex_pi_transition_test_count(unsigned int stage);
unsigned int rust_rtmutex_pi_transition_test_failure_count(void);
void rust_rtmutex_pi_transition_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_RTMUTEX_PI_TRANSITION */

#endif /* _LINUX_RTMUTEX_RUST_H */
