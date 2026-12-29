/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_RWSEM_WAKE_RUST_H
#define _LINUX_RWSEM_WAKE_RUST_H

#include <linux/rwsem-rust.h>
#include <linux/types.h>

struct list_head;
struct task_struct;
struct wake_q_head;

#ifdef CONFIG_RUST_RWSEM_WAKE_STATE

#define RUST_RWSEM_WAKE_STATE_STAGE_READ_ENTRY 0U
#define RUST_RWSEM_WAKE_STATE_STAGE_READ_STEAL 1U
#define RUST_RWSEM_WAKE_STATE_STAGE_READ_QUEUE 2U
#define RUST_RWSEM_WAKE_STATE_STAGE_READ_WAKE 3U
#define RUST_RWSEM_WAKE_STATE_STAGE_READ_LOOP 4U
#define RUST_RWSEM_WAKE_STATE_STAGE_READ_CANCEL 5U
#define RUST_RWSEM_WAKE_STATE_STAGE_READ_COMPLETE 6U
#define RUST_RWSEM_WAKE_STATE_STAGE_WRITE_ENTRY 7U
#define RUST_RWSEM_WAKE_STATE_STAGE_WRITE_SPIN 8U
#define RUST_RWSEM_WAKE_STATE_STAGE_WRITE_QUEUE 9U
#define RUST_RWSEM_WAKE_STATE_STAGE_WRITE_LOOP 10U
#define RUST_RWSEM_WAKE_STATE_STAGE_WRITE_HANDOFF 11U
#define RUST_RWSEM_WAKE_STATE_STAGE_WRITE_CANCEL 12U
#define RUST_RWSEM_WAKE_STATE_STAGE_WRITE_COMPLETE 13U
#define RUST_RWSEM_WAKE_STATE_STAGE_WAKE_ENTRY 14U
#define RUST_RWSEM_WAKE_STATE_STAGE_WAKE_MARK 15U
#define RUST_RWSEM_WAKE_STATE_STAGE_WAKE_COMPLETE 16U
#define RUST_RWSEM_WAKE_STATE_STAGE_DOWNGRADE_WAKE 17U

#define RUST_RWSEM_WAKE_STATE_FAILURE_AFTER_WAITER 0U

#define RUST_RWSEM_WAKE_STATE_EVENT_SLEEP_READER 0U
#define RUST_RWSEM_WAKE_STATE_EVENT_SLEEP_WRITER 1U
#define RUST_RWSEM_WAKE_STATE_EVENT_WAKE_READER 2U
#define RUST_RWSEM_WAKE_STATE_EVENT_WAKE_WRITER 3U
#define RUST_RWSEM_WAKE_STATE_EVENT_OPT_LOCK 4U
#define RUST_RWSEM_WAKE_STATE_EVENT_OPT_FAIL 5U
#define RUST_RWSEM_WAKE_STATE_EVENT_OPT_NOSPIN 6U
#define RUST_RWSEM_WAKE_STATE_EVENT_RLOCK 7U
#define RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_STEAL 8U
#define RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_FAST 9U
#define RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_FAIL 10U
#define RUST_RWSEM_WAKE_STATE_EVENT_RLOCK_HANDOFF 11U
#define RUST_RWSEM_WAKE_STATE_EVENT_WLOCK 12U
#define RUST_RWSEM_WAKE_STATE_EVENT_WLOCK_FAIL 13U
#define RUST_RWSEM_WAKE_STATE_EVENT_WLOCK_HANDOFF 14U

bool rust_helper_rwsem_wake_owner_on_cpu(struct task_struct *owner);
bool rust_helper_rwsem_wake_need_resched(void);
bool rust_helper_rwsem_wake_rt_or_dl_task(struct task_struct *task);
bool rust_helper_rwsem_wake_signal_pending(unsigned int state,
					   struct task_struct *task);
void rust_helper_rwsem_wake_schedule_preempt_disabled(void);
void rust_helper_rwsem_wake_set_current_state(unsigned int state);
void rust_helper_rwsem_wake_set_current_running(void);
void rust_helper_rwsem_wake_hung_set(struct rw_semaphore *sem, bool writer);
void rust_helper_rwsem_wake_hung_clear(void);
void rust_helper_rwsem_wake_barrier(void);
void rust_helper_rwsem_wake_cpu_relax(void);
void rust_helper_rwsem_wake_smp_acquire_after_ctrl_dep(void);
u64 rust_helper_rwsem_wake_sched_clock(void);
unsigned long rust_helper_rwsem_wake_waiter_deadline(void);
bool rust_helper_rwsem_wake_time_expired(unsigned long timeout);

void rust_helper_rwsem_wake_lock_wait_irq(struct rw_semaphore *sem);
void rust_helper_rwsem_wake_lock_wait_irqsave(struct rw_semaphore *sem,
					      unsigned long *flags);
void rust_helper_rwsem_wake_unlock_wait_irq(struct rw_semaphore *sem);
void rust_helper_rwsem_wake_unlock_wait_irqrestore(struct rw_semaphore *sem,
						   unsigned long flags);
/* clang-format off */
void rust_helper_rwsem_wake_assert_wait_lock_held(const struct rw_semaphore *sem);
/* clang-format on */

long rust_helper_rwsem_wake_count_fetch_add(struct rw_semaphore *sem,
					    long value);
long rust_helper_rwsem_wake_count_add_return(struct rw_semaphore *sem,
					     long value);
void rust_helper_rwsem_wake_count_add(struct rw_semaphore *sem, long value);
void rust_helper_rwsem_wake_count_or(struct rw_semaphore *sem, long value);
void rust_helper_rwsem_wake_count_andnot(struct rw_semaphore *sem, long value);

void rust_helper_rwsem_wake_waiter_init(struct rwsem_waiter *waiter,
					struct task_struct *task,
					bool is_writer, unsigned long timeout);
/* clang-format off */
void rust_helper_rwsem_wake_waiter_task_store_release
	(struct rwsem_waiter *waiter, struct task_struct *task);
/* clang-format on */
struct task_struct *
rust_helper_rwsem_wake_waiter_task_load_acquire(struct rwsem_waiter *waiter);
struct task_struct *
rust_helper_rwsem_wake_waiter_task(struct rwsem_waiter *waiter);
bool rust_helper_rwsem_wake_waiter_is_writer(struct rwsem_waiter *waiter);
unsigned long
rust_helper_rwsem_wake_waiter_timeout(struct rwsem_waiter *waiter);
bool rust_helper_rwsem_wake_waiter_handoff(struct rwsem_waiter *waiter);
void rust_helper_rwsem_wake_waiter_set_handoff(struct rwsem_waiter *waiter,
					       bool handoff);

void rust_helper_rwsem_wake_list_init(struct list_head *head);
void rust_helper_rwsem_wake_waiter_add_tail(struct rwsem_waiter *waiter,
					    struct rwsem_waiter *first);
bool rust_helper_rwsem_wake_waiter_list_empty(const struct rwsem_waiter *waiter);
struct rwsem_waiter *
rust_helper_rwsem_wake_waiter_list_first(struct rwsem_waiter *waiter);
void rust_helper_rwsem_wake_waiter_del(struct rwsem_waiter *waiter);
bool rust_helper_rwsem_wake_list_empty(const struct list_head *head);
void rust_helper_rwsem_wake_list_move_tail(struct rwsem_waiter *waiter,
					   struct list_head *head);
struct rwsem_waiter *rust_helper_rwsem_wake_list_take(struct list_head *head);

struct rwsem_waiter *
rust_helper_rwsem_wake_first_waiter(struct rw_semaphore *sem);
void rust_helper_rwsem_wake_set_first_waiter(struct rw_semaphore *sem,
					     struct rwsem_waiter *waiter);

struct task_struct *rust_helper_rwsem_wake_task_get(struct task_struct *task);
void rust_helper_rwsem_wake_wake_q_init(struct wake_q_head *wake_q);
bool rust_helper_rwsem_wake_wake_q_empty(struct wake_q_head *wake_q);
void rust_helper_rwsem_wake_wake_q_add(struct wake_q_head *wake_q,
				       struct task_struct *task);
void rust_helper_rwsem_wake_wake_q_add_safe(struct wake_q_head *wake_q,
					    struct task_struct *task);
void rust_helper_rwsem_wake_up_q(struct wake_q_head *wake_q);
void rust_helper_rwsem_wake_assert_preempt_disabled(void);

void rust_helper_rwsem_wake_contention_begin_read(struct rw_semaphore *sem);
void rust_helper_rwsem_wake_contention_begin_write(struct rw_semaphore *sem);
void rust_helper_rwsem_wake_contention_end(struct rw_semaphore *sem, int ret);
void rust_helper_rwsem_wake_event(unsigned int event, unsigned long value);
void rust_helper_rwsem_wake_debug_warn_reader(struct rw_semaphore *sem,
					      bool bad);

#endif /* CONFIG_RUST_RWSEM_WAKE_STATE */

#if defined(CONFIG_RUST_RWSEM_WAKE_STATE) && \
	defined(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)

void rust_rwsem_wake_state_test_reset(void);
unsigned int rust_rwsem_wake_state_test_count(unsigned int stage);
unsigned int rust_rwsem_wake_state_test_failure_count(void);
void rust_rwsem_wake_state_test_fail_next(struct rw_semaphore *sem,
					  unsigned int failure);

#endif

#endif /* _LINUX_RWSEM_WAKE_RUST_H */
