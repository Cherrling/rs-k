/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_MUTEX_SLOWPATH_RUST_H
#define _LINUX_MUTEX_SLOWPATH_RUST_H

#include <linux/mutex-rust.h>
#include <linux/types.h>

struct task_struct;
struct wake_q_head;

#ifdef CONFIG_RUST_MUTEX_SLOWPATH_STATE

#define RUST_MUTEX_SLOWPATH_STATE_STAGE_ENTRY 0U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_SPIN_TRY 1U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_SPIN_OWNER_WAIT 2U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_WAIT_LOCK 3U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_WAITER_PUBLISHED 4U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_WAIT_LOOP 5U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_RETRY 6U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_OPTIMISTIC 7U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_REMOVED 8U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_ERROR_CLEANUP 9U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_ACQUIRED 10U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_ENTRY 11U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_PREPARE 12U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_DONOR 13U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_WAITER 14U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_HANDOFF 15U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_WAKE 16U
#define RUST_MUTEX_SLOWPATH_STATE_STAGE_COMPLETE 17U

#define RUST_MUTEX_SLOWPATH_STATE_FAILURE_AFTER_WAITER 0U

bool rust_helper_mutex_slowpath_need_resched(void);
bool rust_helper_mutex_slowpath_owner_on_cpu(struct task_struct *owner);
bool rust_helper_mutex_slowpath_signal_pending(unsigned int state);
bool rust_helper_mutex_slowpath_sched_proxy_exec(void);
void rust_helper_mutex_slowpath_schedule_preempt_disabled(void);
void rust_helper_mutex_slowpath_set_current_state(unsigned int state);
void rust_helper_mutex_slowpath_set_current_state_running(void);
void rust_helper_mutex_slowpath_barrier(void);
void rust_helper_mutex_slowpath_wake_process(struct task_struct *task);
struct task_struct *
rust_helper_mutex_slowpath_get_task(struct task_struct *task);
void rust_helper_mutex_slowpath_put_task(struct task_struct *task);

void rust_helper_mutex_slowpath_lock_wait_irqsave(struct mutex *lock,
						  unsigned long *flags);
void rust_helper_mutex_slowpath_unlock_wait_irqrestore(struct mutex *lock,
						       unsigned long flags);
void rust_helper_mutex_slowpath_unlock_wait_wake(struct mutex *lock,
						 unsigned long flags,
						 struct wake_q_head *wake_q);
void rust_helper_mutex_slowpath_lock_blocked(struct task_struct *task);
void rust_helper_mutex_slowpath_lock_blocked_nested(struct task_struct *task);
void rust_helper_mutex_slowpath_unlock_blocked(struct task_struct *task);
void rust_helper_mutex_slowpath_set_blocker(struct task_struct *task,
					    struct mutex *lock); /* Blocker. */
struct mutex * /* Current blocker. */
rust_helper_mutex_slowpath_get_blocker(struct task_struct *task);
/* clang-format off */
void rust_helper_mutex_slowpath_clear_blocker(struct task_struct *task,
					      struct mutex *lock); /* Blocker. */
void rust_helper_mutex_slowpath_clear_task_blocker(struct task_struct *task,
						   struct mutex *lock); /* Blocker. */
/* clang-format on */
void rust_helper_mutex_slowpath_warn_if_blocker(struct task_struct *task);

void rust_helper_mutex_slowpath_waiter_list_init(struct mutex_waiter *waiter);
void rust_helper_mutex_slowpath_waiter_add_tail(struct mutex_waiter *waiter,
						struct mutex_waiter *pos);
void rust_helper_mutex_slowpath_waiter_list_del(struct mutex_waiter *waiter);
bool rust_helper_mutex_slowpath_waiter_list_empty(struct mutex_waiter *waiter);
struct mutex_waiter *
rust_helper_mutex_slowpath_waiter_list_next(struct mutex_waiter *waiter);
struct mutex_waiter *
rust_helper_mutex_slowpath_read_first_waiter(struct mutex *lock);
struct ww_acquire_ctx *
rust_helper_mutex_slowpath_read_ww_ctx(struct ww_mutex *ww);

void rust_helper_mutex_slowpath_set_owner_waiters(struct mutex *lock);
void rust_helper_mutex_slowpath_clear_owner_flags(struct mutex *lock);
void rust_helper_mutex_slowpath_lock_contended(struct mutex *lock,
					       unsigned long ip);
void rust_helper_mutex_slowpath_mutex_release(struct mutex *lock,
					      unsigned long ip);
void rust_helper_mutex_slowpath_contention_begin(struct mutex *lock);
bool rust_helper_mutex_slowpath_contended_release_enabled(void);
void rust_helper_mutex_slowpath_contended_release(struct mutex *lock);

void rust_helper_mutex_slowpath_debug_lock_common(struct mutex *lock,
						  struct mutex_waiter *waiter);
void rust_helper_mutex_slowpath_debug_add_waiter(struct mutex *lock,
						 struct mutex_waiter *waiter,
						 struct task_struct *task);
void rust_helper_mutex_slowpath_debug_remove_waiter(struct mutex *lock,
						    struct mutex_waiter *waiter,
						    struct task_struct *task);
void rust_helper_mutex_slowpath_debug_free_waiter(struct mutex_waiter *waiter);
void rust_helper_mutex_slowpath_debug_wake_waiter(struct mutex *lock,
						  struct mutex_waiter *waiter);
void rust_helper_mutex_slowpath_debug_unlock(struct mutex *lock);
void rust_helper_mutex_slowpath_hung_task_set(struct mutex *lock);
void rust_helper_mutex_slowpath_hung_task_clear(void);

void rust_helper_mutex_slowpath_wake_q_init(struct wake_q_head *wake_q);

int rust_helper_mutex_slowpath_ww_find_position(struct mutex_waiter *waiter,
						struct mutex *lock,
						struct ww_acquire_ctx *ww_ctx,
						struct wake_q_head *wake_q,
						struct mutex_waiter **pos);
void rust_helper_mutex_slowpath_ww_wound(struct mutex *lock,
					 struct ww_acquire_ctx *ww_ctx,
					 struct wake_q_head *wake_q);
int rust_helper_mutex_slowpath_ww_check_kill(struct mutex *lock,
					     struct mutex_waiter *waiter,
					     struct ww_acquire_ctx *ww_ctx);
void rust_helper_mutex_slowpath_ww_check_waiters(struct mutex *lock,
						 struct ww_acquire_ctx *ww_ctx,
						 struct wake_q_head *wake_q);
void rust_helper_mutex_slowpath_ww_lock_acquired(struct ww_mutex *ww,
						 struct ww_acquire_ctx *ww_ctx);

#endif /* CONFIG_RUST_MUTEX_SLOWPATH_STATE */

#if defined(CONFIG_RUST_MUTEX_SLOWPATH_STATE) && \
	defined(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)

void rust_mutex_slowpath_state_test_reset(void);
unsigned int rust_mutex_slowpath_state_test_count(unsigned int stage);
unsigned int rust_mutex_slowpath_state_test_failure_count(void);
void rust_mutex_slowpath_state_test_fail_next(struct mutex *lock,
					      unsigned int failure);

#endif

#endif /* _LINUX_MUTEX_SLOWPATH_RUST_H */
