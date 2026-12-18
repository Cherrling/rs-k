/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_WORKQUEUE_RESCUER_STATE_RUST_H
#define _LINUX_WORKQUEUE_RESCUER_STATE_RUST_H

#include <linux/types.h>

struct cpumask;
struct pool_workqueue;
struct task_struct;
struct timer_list;
struct work_struct;
struct workqueue_struct;
struct worker;
struct worker_pool;

int init_rescuer(struct workqueue_struct *wq);
void release_rescuer(struct workqueue_struct *wq);
void rescuer_rebind(struct workqueue_struct *wq);
void send_mayday(struct pool_workqueue *pwq);
void pool_mayday_timeout(struct timer_list *t);
bool assign_rescuer_work(struct pool_workqueue *pwq, struct worker *rescuer);
int rescuer_thread(void *__rescuer);

#ifdef CONFIG_RUST_WORKQUEUE_RESCUER_STATE

#ifdef CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST
enum {
	RUST_WORKQUEUE_RESCUER_ENTRY_INIT = 1,
	RUST_WORKQUEUE_RESCUER_ENTRY_RELEASE = 2,
	RUST_WORKQUEUE_RESCUER_ENTRY_REBIND = 3,
	RUST_WORKQUEUE_RESCUER_ENTRY_MAYDAY = 4,
	RUST_WORKQUEUE_RESCUER_ENTRY_TIMER = 5,
	RUST_WORKQUEUE_RESCUER_ENTRY_ASSIGN = 6,
	RUST_WORKQUEUE_RESCUER_ENTRY_THREAD = 7,
	RUST_WORKQUEUE_RESCUER_STAGE_ENTRY = 0,
	RUST_WORKQUEUE_RESCUER_STAGE_PROGRESS = 1,
	RUST_WORKQUEUE_RESCUER_STAGE_ROLLBACK = 2,
	RUST_WORKQUEUE_RESCUER_STAGE_COMPLETE = 3,
};

void rust_workqueue_rescuer_state_test_reset(void);
void rust_workqueue_rescuer_state_test_fail_next(u32 entry);
void rust_workqueue_rescuer_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_workqueue_rescuer_state_test_failures(void);
u32 rust_workqueue_rescuer_state_test_count(u32 entry, u32 stage);
bool rust_workqueue_rescuer_state_test_state_clear(void);
bool rust_workqueue_rescuer_state_test_observe_all(void);
#endif /* CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST */

void rust_helper_workqueue_rescuer_assert_pool_mutex(void);
bool rust_helper_workqueue_rescuer_wq_mem_reclaim(
	const struct workqueue_struct *wq);

struct worker *rust_helper_workqueue_rescuer_alloc_worker(int node);
void rust_helper_workqueue_rescuer_set_rescue_wq(struct worker *worker,
						 struct workqueue_struct *wq);
int rust_helper_workqueue_rescuer_format_id(struct worker *worker, char *buf,
					    size_t size);
struct task_struct *rust_helper_workqueue_rescuer_create_task(
	struct worker *worker, int (*threadfn)(void *), const char *name);
void rust_helper_workqueue_rescuer_set_task(struct worker *worker,
					    struct task_struct *task);
void rust_helper_workqueue_rescuer_publish(struct workqueue_struct *wq,
					   struct worker *rescuer);
const struct cpumask *rust_helper_workqueue_rescuer_unbound_mask(void);
const struct cpumask *rust_helper_workqueue_rescuer_active_mask(void);
const struct cpumask *rust_helper_workqueue_rescuer_possible_mask(void);
bool rust_helper_workqueue_rescuer_mask_intersects(const struct cpumask *left,
						   const struct cpumask *right);
void rust_helper_workqueue_rescuer_bind_task(struct task_struct *task,
					     const struct cpumask *mask);
void rust_helper_workqueue_rescuer_log_alloc_failed(
	const struct workqueue_struct *wq);
void rust_helper_workqueue_rescuer_log_task_failed(
	const struct workqueue_struct *wq, const struct task_struct *task);

struct worker *
rust_helper_workqueue_rescuer_wq_rescuer(const struct workqueue_struct *wq);
struct task_struct *
rust_helper_workqueue_rescuer_worker_task(const struct worker *worker);
struct workqueue_struct *
rust_helper_workqueue_rescuer_worker_rescue_wq(const struct worker *worker);
struct worker_pool *
rust_helper_workqueue_rescuer_worker_pool(const struct worker *worker);
struct workqueue_struct *
rust_helper_workqueue_rescuer_pwq_wq(const struct pool_workqueue *pwq);
struct worker_pool *
rust_helper_workqueue_rescuer_pwq_pool(const struct pool_workqueue *pwq);
int rust_helper_workqueue_rescuer_pwq_nr_active(
	const struct pool_workqueue *pwq);
bool rust_helper_workqueue_rescuer_wq_maydays_empty(
	const struct workqueue_struct *wq);
bool rust_helper_workqueue_rescuer_pwq_mayday_empty(
	const struct pool_workqueue *pwq);
bool rust_helper_workqueue_rescuer_pwq_cursor_empty(
	const struct pool_workqueue *pwq);

void rust_helper_workqueue_rescuer_pwq_mayday_get_ref(
	struct pool_workqueue *pwq);
void rust_helper_workqueue_rescuer_pwq_mayday_enqueue(
	struct pool_workqueue *pwq);
struct pool_workqueue *
rust_helper_workqueue_rescuer_first_mayday(struct workqueue_struct *wq);
void rust_helper_workqueue_rescuer_pwq_mayday_dequeue(
	struct pool_workqueue *pwq);
void rust_helper_workqueue_rescuer_pwq_cursor_clear(struct pool_workqueue *pwq);
void rust_helper_workqueue_rescuer_pwq_cursor_move(struct pool_workqueue *pwq,
						   struct work_struct *next);
struct work_struct *
rust_helper_workqueue_rescuer_pwq_cursor_next(struct pool_workqueue *pwq,
					      struct worker_pool *pool);
struct work_struct *
rust_helper_workqueue_rescuer_pool_first_work(struct worker_pool *pool);
struct work_struct *
rust_helper_workqueue_rescuer_pool_next_work(struct worker_pool *pool,
					     struct work_struct *work);
bool rust_helper_workqueue_rescuer_work_at_end(const struct worker_pool *pool,
					       const struct work_struct *work);
struct pool_workqueue *
rust_helper_workqueue_rescuer_work_pwq(struct work_struct *work);
bool rust_helper_workqueue_rescuer_assign_work(struct work_struct *work,
					       struct worker *rescuer,
					       struct work_struct **next);
void rust_helper_workqueue_rescuer_record_mayday(struct pool_workqueue *pwq);
void rust_helper_workqueue_rescuer_record_rescued(struct pool_workqueue *pwq);

bool rust_helper_workqueue_rescuer_need_create_worker(
	const struct worker_pool *pool);
bool rust_helper_workqueue_rescuer_manager_active(
	const struct worker_pool *pool);
unsigned int rust_helper_workqueue_rescuer_batch_limit(void);

void rust_helper_workqueue_rescuer_mayday_assert_locked(void);
void rust_helper_workqueue_rescuer_mayday_lock_irq(void);
void rust_helper_workqueue_rescuer_mayday_unlock_irq(void);
void rust_helper_workqueue_rescuer_mayday_lock(void);
void rust_helper_workqueue_rescuer_mayday_unlock(void);
void rust_helper_workqueue_rescuer_pool_lock_irq(struct worker_pool *pool);
void rust_helper_workqueue_rescuer_pool_unlock_irq(struct worker_pool *pool);
struct worker_pool *
rust_helper_workqueue_rescuer_pool_from_timer(struct timer_list *t);
void rust_helper_workqueue_rescuer_rearm_timer(struct worker_pool *pool);

void rust_helper_workqueue_rescuer_set_current_state(unsigned int state);
void rust_helper_workqueue_rescuer_set_nice(void);
void rust_helper_workqueue_rescuer_set_pf_worker(bool enabled);
void rust_helper_workqueue_rescuer_warn_scheduled(const struct worker *rescuer);
void rust_helper_workqueue_rescuer_warn_running(const struct worker *rescuer);
void rust_helper_workqueue_rescuer_attach(struct worker *rescuer,
					  struct worker_pool *pool);
void rust_helper_workqueue_rescuer_detach(struct worker *rescuer);
void rust_helper_workqueue_rescuer_process_scheduled(struct worker *rescuer);
void rust_helper_workqueue_rescuer_kick_pool(struct worker_pool *pool);
void rust_helper_workqueue_rescuer_put_pwq(struct pool_workqueue *pwq);
void rust_helper_workqueue_rescuer_unbind(struct worker *rescuer);

#endif /* CONFIG_RUST_WORKQUEUE_RESCUER_STATE */

#ifdef CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST

bool workqueue_rescuer_state_test_active(const struct workqueue_struct *wq,
					 const struct worker_pool *pool);
bool workqueue_rescuer_state_test_has_rescuer(struct workqueue_struct *wq);
int workqueue_rescuer_state_test_send_mayday(struct workqueue_struct *wq);
int workqueue_rescuer_state_test_run_timer(void);
int workqueue_rescuer_state_test_rebind(struct workqueue_struct *wq);
void workqueue_rescuer_state_test_release(struct workqueue_struct *wq);
int workqueue_rescuer_state_test_pwq_refcnt(struct workqueue_struct *wq);
bool workqueue_rescuer_state_test_drained(struct workqueue_struct *wq);

#endif /* CONFIG_WORKQUEUE_RESCUER_STATE_KUNIT_TEST */

#endif /* _LINUX_WORKQUEUE_RESCUER_STATE_RUST_H */
