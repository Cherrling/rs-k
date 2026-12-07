/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native slab cache shrink state.
 */

#ifndef _LINUX_SLAB_CACHE_SHRINK_STATE_RUST_H
#define _LINUX_SLAB_CACHE_SHRINK_STATE_RUST_H

#include <linux/list.h>
#include <linux/slab.h>
#include <linux/types.h>

struct kmem_cache_node;
struct node_barn;
struct slab;

#define RUST_SLAB_SHRINK_PROMOTE_MAX 32U

#define RUST_SLAB_CACHE_SHRINK_STAGE_ENTRY 0
#define RUST_SLAB_CACHE_SHRINK_STAGE_FLUSH 1
#define RUST_SLAB_CACHE_SHRINK_STAGE_BARN 2
#define RUST_SLAB_CACHE_SHRINK_STAGE_NODE_LOCK 3
#define RUST_SLAB_CACHE_SHRINK_STAGE_PROMOTE 4
#define RUST_SLAB_CACHE_SHRINK_STAGE_DISCARD 5
#define RUST_SLAB_CACHE_SHRINK_STAGE_RESULT 6
#define RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_ENTRY 7
#define RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_FLUSH 8
#define RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BARRIER 9
#define RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BARN 10
#define RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_PARTIAL 11
#define RUST_SLAB_CACHE_SHRINK_STAGE_SHUTDOWN_BUSY 12
#define RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_ENTRY 13
#define RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_RANDOM 14
#define RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_PCS 15
#define RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_STATS 16
#define RUST_SLAB_CACHE_SHRINK_STAGE_RELEASE_NODES 17
#define RUST_SLAB_CACHE_SHRINK_STAGE_EMPTY_ENTRY 18
#define RUST_SLAB_CACHE_SHRINK_STAGE_EMPTY_NODE 19
#define RUST_SLAB_CACHE_SHRINK_STAGE_DONE 20
#define RUST_SLAB_CACHE_SHRINK_STAGE_COUNT 21

#ifdef CONFIG_RUST_SLAB_CACHE_SHRINK_STATE

bool __kmem_cache_empty(struct kmem_cache *s);
int __kmem_cache_shutdown(struct kmem_cache *s);
void __kmem_cache_release(struct kmem_cache *s);
int __kmem_cache_shrink(struct kmem_cache *s);
int __kmem_cache_do_shrink(struct kmem_cache *s);

void rust_helper_slab_shrink_flush_all(struct kmem_cache *s);
void rust_helper_slab_shrink_flush_all_cpus_locked(struct kmem_cache *s);
bool rust_helper_slab_shrink_cache_has_sheaves(struct kmem_cache *s);
void rust_helper_slab_shrink_rcu_barrier(void);
void rust_helper_slab_shrink_random_destroy(struct kmem_cache *s);
void rust_helper_slab_shrink_pcs_destroy(struct kmem_cache *s);
void rust_helper_slab_shrink_free_stats(struct kmem_cache *s);
void rust_helper_slab_shrink_free_nodes(struct kmem_cache *s);

unsigned int rust_helper_slab_shrink_node_count(void);
bool rust_helper_slab_shrink_node_possible(unsigned int node);
struct kmem_cache_node *rust_helper_slab_shrink_get_node(struct kmem_cache *s,
							 unsigned int node);
struct node_barn *rust_helper_slab_shrink_get_barn(struct kmem_cache *s,
						   unsigned int node);
void rust_helper_slab_shrink_barn(struct kmem_cache *s, struct node_barn *barn);
unsigned long rust_helper_slab_shrink_node_partial(struct kmem_cache_node *n);
unsigned long rust_helper_slab_shrink_node_slabs(struct kmem_cache_node *n);

void rust_helper_slab_shrink_list_init(struct list_head *head);
struct slab *rust_helper_slab_shrink_partial_first(struct kmem_cache_node *n);
struct slab *rust_helper_slab_shrink_partial_next(struct kmem_cache_node *n,
						  struct slab *slab);
void rust_helper_slab_shrink_move(struct slab *slab, struct list_head *head);
void rust_helper_slab_shrink_splice(struct list_head *head,
				    struct kmem_cache_node *n);
struct slab *rust_helper_slab_shrink_pop(struct list_head *head);
void rust_helper_slab_shrink_node_lock(struct kmem_cache_node *n,
				       unsigned long *flags);
void rust_helper_slab_shrink_node_unlock(struct kmem_cache_node *n,
					 unsigned long flags);
bool rust_helper_slab_shrink_irqs_disabled(void);
bool rust_helper_slab_shrink_invalid_free(int free);
int rust_helper_slab_shrink_free(struct slab *slab);
unsigned int rust_helper_slab_shrink_objects(struct slab *slab);
unsigned int rust_helper_slab_shrink_inuse(struct slab *slab);
void rust_helper_slab_shrink_remove_partial(struct kmem_cache_node *n,
					    struct slab *slab);
void rust_helper_slab_shrink_add_discard(struct slab *slab,
					 struct list_head *head);
void rust_helper_slab_shrink_list_objects(struct kmem_cache *s,
					  struct slab *slab);
void rust_helper_slab_shrink_clear_partial(struct kmem_cache_node *n,
					   struct slab *slab);
void rust_helper_slab_shrink_dec_slabs(struct kmem_cache *s, unsigned int node,
				       unsigned int objects);
void rust_helper_slab_shrink_discard_slab(struct kmem_cache *s,
					  struct slab *slab);
void rust_helper_slab_shrink_free_slab(struct kmem_cache *s, struct slab *slab);

#ifdef CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST

void rust_slab_cache_shrink_state_test_reset(void);
unsigned int rust_slab_cache_shrink_state_test_count(unsigned int stage);
unsigned int rust_slab_cache_shrink_state_test_failure_count(void);
void rust_slab_cache_shrink_state_test_fail_next(unsigned int stage);

#endif /* CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SLAB_CACHE_SHRINK_STATE */

#ifdef CONFIG_SLAB_CACHE_SHRINK_STATE_KUNIT_TEST
int rust_slab_shrink_test_shutdown(struct kmem_cache *s);
#endif

#endif /* _LINUX_SLAB_CACHE_SHRINK_STATE_RUST_H */
