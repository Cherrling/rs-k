/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_WORKQUEUE_RUST_H
#define _LINUX_WORKQUEUE_RUST_H

#include <linux/types.h>
#include <linux/workqueue.h>

struct worker_pool;
struct worker;
struct pool_workqueue;

#ifdef CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST
int rust_helper_workqueue_pool_test_cycle(const struct workqueue_attrs *attrs);
#endif

#ifdef CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE

#define RUST_WORKQUEUE_POOL_STAGE_GET_ENTRY 0
#define RUST_WORKQUEUE_POOL_STAGE_HASH 1
#define RUST_WORKQUEUE_POOL_STAGE_REUSE 2
#define RUST_WORKQUEUE_POOL_STAGE_NODE 3
#define RUST_WORKQUEUE_POOL_STAGE_ALLOC 4
#define RUST_WORKQUEUE_POOL_STAGE_INIT 5
#define RUST_WORKQUEUE_POOL_STAGE_ATTRS 6
#define RUST_WORKQUEUE_POOL_STAGE_ASSIGN_ID 7
#define RUST_WORKQUEUE_POOL_STAGE_CREATE_WORKER 8
#define RUST_WORKQUEUE_POOL_STAGE_HASH_ADD 9
#define RUST_WORKQUEUE_POOL_STAGE_GET_COMPLETE 10
#define RUST_WORKQUEUE_POOL_STAGE_PUT_ENTRY 11
#define RUST_WORKQUEUE_POOL_STAGE_REF 12
#define RUST_WORKQUEUE_POOL_STAGE_SANITY 13
#define RUST_WORKQUEUE_POOL_STAGE_UNHASH 14
#define RUST_WORKQUEUE_POOL_STAGE_MANAGER 15
#define RUST_WORKQUEUE_POOL_STAGE_DRAIN_WORKER 16
#define RUST_WORKQUEUE_POOL_STAGE_DETACH 17
#define RUST_WORKQUEUE_POOL_STAGE_REAP 18
#define RUST_WORKQUEUE_POOL_STAGE_TIMERS 19
#define RUST_WORKQUEUE_POOL_STAGE_RCU 20
#define RUST_WORKQUEUE_POOL_STAGE_COUNT 21

struct worker_pool *
rust_workqueue_get_unbound_pool(const struct workqueue_attrs *attrs);
void rust_workqueue_put_unbound_pool(struct worker_pool *pool);

void rust_helper_workqueue_pool_assert_locked(void);
u32 rust_helper_workqueue_attrs_hash(const struct workqueue_attrs *attrs);
struct worker_pool *
rust_helper_workqueue_find_unbound_pool(const struct workqueue_attrs *attrs,
					u32 hash);
void rust_helper_workqueue_pool_get_ref(struct worker_pool *pool);
int rust_helper_workqueue_attrs_node(const struct workqueue_attrs *attrs);
struct worker_pool *rust_helper_workqueue_alloc_pool(int node);
int rust_helper_workqueue_init_pool(struct worker_pool *pool, int node);
void rust_helper_workqueue_copy_attrs(struct worker_pool *pool,
				      const struct workqueue_attrs *attrs);
int rust_helper_workqueue_assign_id(struct worker_pool *pool);
bool rust_helper_workqueue_online(void);
bool rust_helper_workqueue_create_worker(struct worker_pool *pool);
void rust_helper_workqueue_hash_pool(struct worker_pool *pool, u32 hash);

bool rust_helper_workqueue_pool_put_ref(struct worker_pool *pool);
bool rust_helper_workqueue_pool_can_destroy(struct worker_pool *pool);
void rust_helper_workqueue_unhash_pool(struct worker_pool *pool);
void rust_helper_workqueue_wait_for_manager(struct worker_pool *pool);
bool rust_helper_workqueue_try_acquire_manager(struct worker_pool *pool);
void rust_helper_workqueue_cull_init(struct list_head *cull_list);
bool rust_helper_workqueue_steal_idle_worker(struct worker_pool *pool,
					     struct list_head *cull_list);
void rust_helper_workqueue_finish_worker_drain(struct worker_pool *pool);
void rust_helper_workqueue_detach_workers(struct list_head *cull_list);
void rust_helper_workqueue_unlock_attach(void);
void rust_helper_workqueue_reap_workers(struct list_head *cull_list);
void rust_helper_workqueue_sync_pool_timers(struct worker_pool *pool);
void rust_helper_workqueue_rcu_free_pool(struct worker_pool *pool);

#ifdef CONFIG_WORKQUEUE_POOL_LIFECYCLE_KUNIT_TEST
struct worker_pool *
rust_workqueue_pool_test_create(const struct workqueue_attrs *attrs);
int rust_helper_workqueue_pool_test_create_release(
	const struct workqueue_attrs *attrs);
void rust_workqueue_pool_test_reset(void);
unsigned int rust_workqueue_pool_test_count(unsigned int stage);
unsigned int rust_workqueue_pool_test_failure_count(void);
void rust_workqueue_pool_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_WORKQUEUE_POOL_LIFECYCLE */

#ifdef CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE

#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_ENTRY 0
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_WARN 1
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_REJECT 2
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_CPU 3
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_LOOKUP 4
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_LAST_POOL 5
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_LOCK 6
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_READY 7
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_PREPARE 8
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_ACTIVE 9
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_INACTIVE 10
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_KICK 11
#define RUST_WORKQUEUE_WORK_STAGE_QUEUE_COMPLETE 12
#define RUST_WORKQUEUE_WORK_STAGE_PROCESS_ENTRY 13
#define RUST_WORKQUEUE_WORK_STAGE_PROCESS_BEGIN 14
#define RUST_WORKQUEUE_WORK_STAGE_PROCESS_PUBLISH 15
#define RUST_WORKQUEUE_WORK_STAGE_PROCESS_EXECUTE 16
#define RUST_WORKQUEUE_WORK_STAGE_PROCESS_COMPLETE 17
#define RUST_WORKQUEUE_WORK_STAGE_COUNT 18

struct rust_workqueue_process_context {
	work_func_t func;
	unsigned long work_data;
#ifdef CONFIG_LOCKDEP
	struct lockdep_map lockdep_map;
#endif
	int lockdep_start_depth;
	int rcu_start_depth;
	bool bh_draining;
};

void __queue_work(int cpu, struct workqueue_struct *wq,
		  struct work_struct *work);
void process_one_work(struct worker *worker, struct work_struct *work);

void rust_helper_workqueue_queue_assert_irqs_disabled(void);
void rust_helper_workqueue_queue_warn_deprecated(struct workqueue_struct *wq,
						 struct work_struct *work);
bool rust_helper_workqueue_queue_rejected(struct workqueue_struct *wq,
					  struct work_struct *work);
int rust_helper_workqueue_select_cpu(int requested_cpu,
				     struct workqueue_struct *wq);
void rust_helper_workqueue_queue_rcu_lock(void);
void rust_helper_workqueue_queue_rcu_unlock(void);
struct pool_workqueue *
rust_helper_workqueue_lookup_pwq(struct workqueue_struct *wq, int cpu);
struct worker_pool *rust_helper_workqueue_pwq_pool(struct pool_workqueue *pwq);
struct worker_pool *rust_helper_workqueue_work_pool(struct work_struct *work);
bool rust_helper_workqueue_is_ordered(struct workqueue_struct *wq);
bool rust_helper_workqueue_is_unbound(struct workqueue_struct *wq);
void rust_helper_workqueue_pool_lock(struct worker_pool *pool);
void rust_helper_workqueue_pool_unlock(struct worker_pool *pool);
struct pool_workqueue *
rust_helper_workqueue_running_pwq_locked(struct worker_pool *pool,
					 struct work_struct *work,
					 struct workqueue_struct *wq);
int rust_helper_workqueue_pwq_refcnt(struct pool_workqueue *pwq);
void rust_helper_workqueue_warn_zero_refcnt(struct workqueue_struct *wq,
					    int cpu);
void rust_helper_workqueue_cpu_relax(void);
bool rust_helper_workqueue_work_entry_empty(struct work_struct *work);
void rust_helper_workqueue_warn_work_queued(struct work_struct *work,
					    struct workqueue_struct *wq);
bool rust_helper_workqueue_pwq_inactive_empty(struct pool_workqueue *pwq);
bool rust_helper_workqueue_pool_worklist_empty(struct worker_pool *pool);
void rust_helper_workqueue_trace_queue(int requested_cpu,
				       struct pool_workqueue *pwq,
				       struct work_struct *work);
unsigned int rust_helper_workqueue_prepare_queue(struct pool_workqueue *pwq);
unsigned int rust_helper_workqueue_inactive_flag(void);
void rust_helper_workqueue_cancel_queue(struct pool_workqueue *pwq,
					struct worker_pool *pool,
					struct work_struct *work);
bool rust_helper_workqueue_pwq_tryinc_nr_active(struct pool_workqueue *pwq);
void rust_helper_workqueue_set_progress(struct worker_pool *pool);
void rust_helper_workqueue_trace_activate(struct work_struct *work);
void rust_helper_workqueue_insert_active(struct pool_workqueue *pwq,
					 struct worker_pool *pool,
					 struct work_struct *work,
					 unsigned int flags);
void rust_helper_workqueue_insert_inactive(struct pool_workqueue *pwq,
					   struct work_struct *work,
					   unsigned int flags);
void rust_helper_workqueue_kick_pool(struct worker_pool *pool,
				     struct task_struct **wake_task);
void rust_helper_workqueue_wake_task(struct task_struct *task);
void rust_helper_workqueue_clear_pending(struct work_struct *work);
void rust_helper_workqueue_clear_pending_for_pool(struct work_struct *work,
						  struct worker_pool *pool);
struct pool_workqueue *
rust_helper_workqueue_process_pwq(struct work_struct *work);
void rust_helper_workqueue_process_prepare(
	struct worker *worker, struct work_struct *work,
	struct pool_workqueue *pwq,
	struct rust_workqueue_process_context *context);
void rust_helper_workqueue_process_publish(struct worker *worker,
					   struct work_struct *work,
					   struct pool_workqueue *pwq,
					   struct task_struct **wake_task);
void rust_helper_workqueue_process_enter(
	struct worker *worker, struct work_struct *work,
	struct pool_workqueue *pwq,
	struct rust_workqueue_process_context *context,
	struct task_struct *wake_task);
void rust_helper_workqueue_process_leave(
	struct worker *worker, struct work_struct *work,
	struct pool_workqueue *pwq,
	struct rust_workqueue_process_context *context);

#ifdef CONFIG_WORKQUEUE_WORK_LIFECYCLE_KUNIT_TEST
void rust_workqueue_work_test_reset(void);
unsigned int rust_workqueue_work_test_count(unsigned int stage);
unsigned int rust_workqueue_work_test_failure_count(void);
void rust_workqueue_work_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_WORKQUEUE_WORK_LIFECYCLE */

#endif /* _LINUX_WORKQUEUE_RUST_H */
