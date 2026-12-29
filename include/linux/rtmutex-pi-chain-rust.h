/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_RTMUTEX_PI_CHAIN_RUST_H
#define _LINUX_RTMUTEX_PI_CHAIN_RUST_H

#include <linux/rtmutex.h>
#include <linux/types.h>

struct rt_mutex_waiter;
struct task_struct;

#define RUST_RTMUTEX_PI_CHAIN_MIN 0
#define RUST_RTMUTEX_PI_CHAIN_FULL 1

#ifdef CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE

int rt_mutex_adjust_prio_chain(struct task_struct *task, unsigned int chwalk,
			       struct rt_mutex_base *orig_lock,
			       struct rt_mutex_base *next_lock,
			       struct rt_mutex_waiter *orig_waiter,
			       struct task_struct *top_task, bool use_ww);

void rust_helper_rtmutex_pi_chain_task_pi_lock(struct task_struct *task);
void rust_helper_rtmutex_pi_chain_task_pi_unlock(struct task_struct *task);
void rust_helper_rtmutex_pi_chain_task_pi_unlock_irq(struct task_struct *task);
bool rust_helper_rtmutex_pi_chain_wait_lock_trylock(struct rt_mutex_base *lock);
void rust_helper_rtmutex_pi_chain_wait_lock_unlock(struct rt_mutex_base *lock);
void rust_helper_rtmutex_pi_chain_wait_unlock_irq(struct rt_mutex_base *lock);
struct rt_mutex_waiter *
rust_helper_rtmutex_pi_chain_task_blocked_waiter(struct task_struct *task);
struct rt_mutex_base *
rust_helper_rtmutex_pi_chain_waiter_lock(struct rt_mutex_waiter *waiter);
bool rust_helper_rtmutex_pi_chain_waiter_ww_ctx(struct rt_mutex_waiter *waiter);
struct rt_mutex_waiter *
rust_helper_rtmutex_pi_chain_top_pi_waiter(struct task_struct *task);
int rust_helper_rtmutex_pi_chain_waiter_prio(struct rt_mutex_waiter *waiter);
u64 rust_helper_rtmutex_pi_chain_waiter_deadline(struct rt_mutex_waiter *waiter);
int rust_helper_rtmutex_pi_chain_task_prio(struct task_struct *task);
u64 rust_helper_rtmutex_pi_chain_task_deadline(struct task_struct *task);
void rust_helper_rtmutex_pi_chain_waiter_deq(struct rt_mutex_base *lock,
					     struct rt_mutex_waiter *waiter);
void rust_helper_rtmutex_pi_chain_waiter_update(struct rt_mutex_waiter *waiter,
						struct task_struct *task);
void rust_helper_rtmutex_pi_chain_waiter_enqueue(struct rt_mutex_base *lock,
						 struct rt_mutex_waiter *waiter,
						 bool use_ww);
void rust_helper_rtmutex_pi_chain_pi_deq(struct task_struct *task,
					 struct rt_mutex_waiter *waiter);
void rust_helper_rtmutex_pi_chain_waiter_clone(struct rt_mutex_waiter *waiter,
					       struct task_struct *task);
void rust_helper_rtmutex_pi_chain_pi_enq(struct task_struct *task,
					 struct rt_mutex_waiter *waiter);
void rust_helper_rtmutex_pi_chain_adjust_owner_prio(struct rt_mutex_base *lock,
						    struct task_struct *task);
struct task_struct *
rust_helper_rtmutex_pi_chain_get_task(struct task_struct *task);
void rust_helper_rtmutex_pi_chain_put_task(struct task_struct *task);
struct task_struct *
rust_helper_rtmutex_pi_chain_waiter_task(struct rt_mutex_waiter *waiter);
unsigned int
rust_helper_rtmutex_pi_chain_waiter_wake_state(struct rt_mutex_waiter *waiter);
void rust_helper_rtmutex_pi_chain_wake_up_state(struct task_struct *task,
						unsigned int state);
void rust_helper_rtmutex_pi_chain_relax(void);
int rust_helper_rtmutex_pi_chain_max_depth(void);
void rust_helper_rtmutex_pi_chain_report_depth_limit(struct task_struct *task);
struct task_struct *
rust_helper_rtmutex_pi_chain_owner(struct rt_mutex_base *lock);
struct rt_mutex_waiter *
rust_helper_rtmutex_pi_chain_top_waiter(struct rt_mutex_base *lock);

#ifdef CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST
#define RUST_RT_STAGE_ENTRY 0
#define RUST_RT_STAGE_DEPTH_LIMIT 1
#define RUST_RT_STAGE_TASK_PI_LOCK 2
#define RUST_RT_STAGE_WAITER_LOAD 3
#define RUST_RT_STAGE_CHAIN_CHECK 4
#define RUST_RT_STAGE_PRIORITY_CHECK 5
#define RUST_RT_STAGE_WAIT_LOCK_TRY 6
#define RUST_RT_STAGE_DEADLOCK_CHECK 7
#define RUST_RT_STAGE_WAIT_LOCK_ACQUIRED 8
#define RUST_RT_STAGE_REQUEUE_DEQUEUE 9
#define RUST_RT_STAGE_REQUEUE_UPDATE 10
#define RUST_RT_STAGE_REQUEUE_ENQUEUE 11
#define RUST_RT_STAGE_TASK_RELEASE 12
#define RUST_RT_STAGE_OWNERLESS 13
#define RUST_RT_STAGE_TOP_WAKE 14
#define RUST_RT_STAGE_OWNER_ACQUIRE 15
#define RUST_RT_STAGE_PI_REPUBLISH 16
#define RUST_RT_STAGE_NEXT_CHECK 17
#define RUST_RT_STAGE_COMPLETE 18
#define RUST_RT_STAGE_COUNT 19

#define RUST_RT_FAILURE_EXIT 0

void rust_rtmutex_pi_chain_state_test_reset(void);
u32 rust_rtmutex_pi_chain_state_test_count(u32 stage);
u32 rust_rtmutex_pi_chain_state_test_failure_count(void);
void rust_rtmutex_pi_chain_state_test_fail_next(u32 failure);
#endif /* CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_RTMUTEX_PI_CHAIN_STATE */

#ifdef CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST
int rtmutex_pi_chain_test_run(struct task_struct *task, unsigned int chwalk,
			      struct rt_mutex_base *orig_lock,
			      struct rt_mutex_base *next_lock,
			      struct rt_mutex_waiter *orig_waiter,
			      struct task_struct *top_task);
#endif /* CONFIG_RTMUTEX_PI_CHAIN_STATE_KUNIT_TEST */

#endif /* _LINUX_RTMUTEX_PI_CHAIN_RUST_H */
