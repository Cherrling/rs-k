/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native slab sheaf state.
 */

#ifndef _LINUX_SLAB_SHEAF_STATE_RUST_H
#define _LINUX_SLAB_SHEAF_STATE_RUST_H

#include <linux/slab.h>
#include <linux/types.h>

struct node_barn;
struct slab_sheaf;
struct slub_percpu_sheaves;

#define RUST_SLAB_SHEAF_MAX_FULL 10U

#define RUST_SLAB_SHEAF_STAT_PREFILL_OVERSIZE 0
#define RUST_SLAB_SHEAF_STAT_PREFILL_FAST 1
#define RUST_SLAB_SHEAF_STAT_PREFILL_SLOW 2
#define RUST_SLAB_SHEAF_STAT_BARN_GET 3
#define RUST_SLAB_SHEAF_STAT_BARN_GET_FAIL 4
#define RUST_SLAB_SHEAF_STAT_BARN_PUT 5
#define RUST_SLAB_SHEAF_STAT_RETURN_FAST 6
#define RUST_SLAB_SHEAF_STAT_RETURN_SLOW 7

#define RUST_SLAB_SHEAF_TEST_BARN_E2BIG 1U
#define RUST_SLAB_SHEAF_TEST_BARN_ENOMEM 2U
#define RUST_SLAB_SHEAF_TEST_BARN_EBUSY 4U
#define RUST_SLAB_SHEAF_TEST_BARN_PRIORITY 8U

#define RUST_SLAB_SHEAF_STAGE_PREFILL_ENTRY 0
#define RUST_SLAB_SHEAF_STAGE_PREFILL_OVERSIZE 1
#define RUST_SLAB_SHEAF_STAGE_PREFILL_SPARE 2
#define RUST_SLAB_SHEAF_STAGE_PREFILL_BARN 3
#define RUST_SLAB_SHEAF_STAGE_PREFILL_REFILL 4
#define RUST_SLAB_SHEAF_STAGE_RETURN_ENTRY 5
#define RUST_SLAB_SHEAF_STAGE_RETURN_FAST 6
#define RUST_SLAB_SHEAF_STAGE_RETURN_SLOW 7
#define RUST_SLAB_SHEAF_STAGE_REFILL_ENTRY 8
#define RUST_SLAB_SHEAF_STAGE_REFILL_CAPACITY 9
#define RUST_SLAB_SHEAF_STAGE_REFILL_OVERSIZE 10
#define RUST_SLAB_SHEAF_STAGE_ALLOC_ENTRY 11
#define RUST_SLAB_SHEAF_STAGE_ALLOC_POP 12
#define RUST_SLAB_SHEAF_STAGE_BARN_EMPTY 13
#define RUST_SLAB_SHEAF_STAGE_BARN_EITHER 14
#define RUST_SLAB_SHEAF_STAGE_BARN_REPLACE_EMPTY 15
#define RUST_SLAB_SHEAF_STAGE_BARN_REPLACE_FULL 16
#define RUST_SLAB_SHEAF_STAGE_DONE 17
#define RUST_SLAB_SHEAF_STAGE_COUNT 18

#ifdef CONFIG_RUST_SLAB_SHEAF_STATE

struct slab_sheaf *barn_get_empty_sheaf(struct node_barn *barn,
					bool allow_spin);
struct slab_sheaf *barn_get_full_or_empty_sheaf(struct node_barn *barn);
struct slab_sheaf *barn_replace_empty_sheaf(struct node_barn *barn,
					    struct slab_sheaf *empty,
					    bool allow_spin);
struct slab_sheaf *barn_replace_full_sheaf(struct node_barn *barn,
					   struct slab_sheaf *full,
					   bool allow_spin);
int refill_sheaf(struct kmem_cache *s, struct slab_sheaf *sheaf, gfp_t gfp);
int __prefill_sheaf_pfmemalloc(struct kmem_cache *s, struct slab_sheaf *sheaf,
			       gfp_t gfp);

unsigned int rust_helper_slab_sheaf_cache_capacity(struct kmem_cache *s);
unsigned int rust_helper_slab_sheaf_cache_object_size(struct kmem_cache *s);
unsigned int rust_helper_slab_sheaf_default_alloc_flags(void);
bool rust_helper_slab_sheaf_gfp_pfmemalloc_allowed(gfp_t gfp);
gfp_t rust_helper_slab_sheaf_gfp_nomemalloc(void);
gfp_t rust_helper_slab_sheaf_gfp_nowarn(void);

unsigned int rust_helper_slab_sheaf_size(struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_set_size(struct slab_sheaf *sheaf,
				     unsigned int size);
unsigned int rust_helper_slab_sheaf_capacity(struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_set_capacity(struct slab_sheaf *sheaf,
					 unsigned int capacity);
bool rust_helper_slab_sheaf_pfmemalloc(struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_set_pfmemalloc(struct slab_sheaf *sheaf,
					   bool pfmemalloc);

struct slab_sheaf *rust_helper_slab_sheaf_alloc_empty(struct kmem_cache *s,
						      gfp_t gfp,
						      unsigned int alloc_flags);
struct slab_sheaf *
rust_helper_slab_sheaf_alloc_oversize(struct kmem_cache *s, gfp_t gfp,
				      unsigned int alloc_flags,
				      unsigned int capacity);
void rust_helper_slab_sheaf_flush_unused(struct kmem_cache *s,
					 struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_free_empty(struct kmem_cache *s,
				       struct slab_sheaf *sheaf);
unsigned int rust_helper_slab_sheaf_refill_objects(struct kmem_cache *s,
						   struct slab_sheaf *sheaf,
						   gfp_t gfp,
						   unsigned int count);
bool rust_helper_slab_sheaf_alloc_bulk(struct kmem_cache *s, gfp_t gfp,
				       unsigned int count, unsigned int offset,
				       struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_stat(struct kmem_cache *s, unsigned int site);
void rust_helper_slab_sheaf_stat_refill(struct kmem_cache *s,
					unsigned int count);

void rust_helper_slab_sheaf_local_lock(struct kmem_cache *s);
void rust_helper_slab_sheaf_local_unlock(struct kmem_cache *s);
struct slub_percpu_sheaves *
rust_helper_slab_sheaf_current_pcs(struct kmem_cache *s);
struct slab_sheaf *
rust_helper_slab_sheaf_pcs_spare(struct slub_percpu_sheaves *pcs);
void rust_helper_slab_sheaf_set_pcs_spare(struct slub_percpu_sheaves *pcs,
					  struct slab_sheaf *sheaf);

struct node_barn *rust_helper_slab_sheaf_get_barn(struct kmem_cache *s);
unsigned int rust_helper_slab_sheaf_barn_nr_full(struct node_barn *barn);
unsigned int rust_helper_slab_sheaf_barn_nr_empty(struct node_barn *barn);
void rust_helper_slab_sheaf_barn_lock(struct node_barn *barn,
				      unsigned long *flags);
bool rust_helper_slab_sheaf_barn_trylock(struct node_barn *barn,
					 unsigned long *flags);
void rust_helper_slab_sheaf_barn_unlock(struct node_barn *barn,
					unsigned long flags);
struct slab_sheaf *
rust_helper_slab_sheaf_barn_take_empty_locked(struct node_barn *barn);
struct slab_sheaf *
rust_helper_slab_sheaf_barn_take_full_locked(struct node_barn *barn);
void rust_helper_slab_sheaf_barn_add_empty_locked(struct node_barn *barn,
						  struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_barn_add_full_locked(struct node_barn *barn,
						 struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_barn_put_full(struct node_barn *barn,
					  struct slab_sheaf *sheaf);

void *rust_helper_slab_sheaf_kfence_alloc(struct kmem_cache *s,
					  unsigned int size, gfp_t gfp);
void *rust_helper_slab_sheaf_pop(struct slab_sheaf *sheaf);
void rust_helper_slab_sheaf_post_alloc(struct kmem_cache *s, gfp_t gfp,
				       void **object);
void rust_helper_slab_sheaf_trace_alloc(unsigned long caller, void *object,
					struct kmem_cache *s, gfp_t gfp);

#ifdef CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST

void rust_slab_sheaf_state_test_reset(void);
unsigned int rust_slab_sheaf_state_test_count(unsigned int stage);
unsigned int rust_slab_sheaf_state_test_failure_count(void);
void rust_slab_sheaf_state_test_fail_next(unsigned int stage);
unsigned int rust_slab_sheaf_test_barn_exchange(struct kmem_cache *s);
void *rust_slab_sheaf_test_object(struct slab_sheaf *sheaf, unsigned int index);

#endif /* CONFIG_SLAB_SHEAF_STATE_KUNIT_TEST */

#endif /* CONFIG_RUST_SLAB_SHEAF_STATE */

#endif /* _LINUX_SLAB_SHEAF_STATE_RUST_H */
