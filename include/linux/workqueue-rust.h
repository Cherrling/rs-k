/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_WORKQUEUE_RUST_H
#define _LINUX_WORKQUEUE_RUST_H

#include <linux/types.h>
#include <linux/workqueue.h>

struct worker_pool;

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

#endif /* _LINUX_WORKQUEUE_RUST_H */
