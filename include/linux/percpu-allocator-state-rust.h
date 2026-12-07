/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native per-CPU allocator state.
 */

#ifndef _LINUX_PERCPU_ALLOCATOR_STATE_RUST_H
#define _LINUX_PERCPU_ALLOCATOR_STATE_RUST_H

#include <linux/mmzone.h>
#include <linux/types.h>

struct page;
struct per_cpu_pages;
struct zone;
struct list_head;

#define RUST_PERCPU_ALLOC_ALLOC_NOLOCK 0x400UL
#define RUST_PERCPU_ALLOC_RMQUEUE_NORMAL 0

#define RUST_PERCPU_ALLOC_STAGE_BULK_ENTRY 0
#define RUST_PERCPU_ALLOC_STAGE_BULK_LOCK 1
#define RUST_PERCPU_ALLOC_STAGE_BULK_ALLOCATE 2
#define RUST_PERCPU_ALLOC_STAGE_BULK_ADD 3
#define RUST_PERCPU_ALLOC_STAGE_BULK_EMPTY 4
#define RUST_PERCPU_ALLOC_STAGE_BULK_DONE 5
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_ENTRY 6
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_TRY_LOCK 7
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_LOCK 8
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_LIST 9
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_REFILL 10
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_MISS 11
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_ACCOUNT 12
#define RUST_PERCPU_ALLOC_STAGE_ALLOC_DONE 13
#define RUST_PERCPU_ALLOC_STAGE_DECAY_ENTRY 14
#define RUST_PERCPU_ALLOC_STAGE_DECAY_HIGH 15
#define RUST_PERCPU_ALLOC_STAGE_DECAY_DRAIN 16
#define RUST_PERCPU_ALLOC_STAGE_DECAY_DONE 17
#define RUST_PERCPU_ALLOC_STAGE_ZONE_ENTRY 18
#define RUST_PERCPU_ALLOC_STAGE_ZONE_DRAIN 19
#define RUST_PERCPU_ALLOC_STAGE_ZONE_DONE 20
#define RUST_PERCPU_ALLOC_STAGE_CPU_ENTRY 21
#define RUST_PERCPU_ALLOC_STAGE_CPU_DRAIN 22
#define RUST_PERCPU_ALLOC_STAGE_CPU_DONE 23
#define RUST_PERCPU_ALLOC_STAGE_COUNT 24

#ifdef CONFIG_RUST_PERCPU_ALLOCATOR_STATE

enum {
	RUST_PERCPU_ALLOC_LIST_COUNT = NR_PCP_LISTS,
};

int rmqueue_bulk(struct zone *zone, unsigned int order, unsigned long count,
		 struct list_head *list, int migratetype,
		 unsigned int alloc_flags);
struct page *rmqueue_pcplist(struct zone *preferred_zone, struct zone *zone,
			     unsigned int order, int migratetype,
			     unsigned int alloc_flags);
bool decay_pcp_high(struct zone *zone, struct per_cpu_pages *pcp);
#ifdef CONFIG_NUMA
void drain_zone_pages(struct zone *zone, struct per_cpu_pages *pcp);
#endif
void drain_pages_zone(unsigned int cpu, struct zone *zone);

unsigned long rust_helper_percpu_zone_lock(struct zone *zone);
bool rust_helper_percpu_zone_trylock(struct zone *zone, unsigned long *flags);
void rust_helper_percpu_zone_unlock(struct zone *zone, unsigned long flags);
struct page *rust_helper_percpu_rmqueue_one(struct zone *zone,
					    unsigned int order, int migratetype,
					    unsigned int alloc_flags,
					    int *mode);
void rust_helper_percpu_list_add_tail(struct page *page,
				      struct list_head *list);
struct per_cpu_pages *rust_helper_percpu_pcp_trylock_zone(struct zone *zone);
void rust_helper_percpu_pcp_unlock(struct per_cpu_pages *pcp);
void rust_helper_percpu_pcp_lock_nopin(struct per_cpu_pages *pcp);
void rust_helper_percpu_pcp_unlock_nopin(struct per_cpu_pages *pcp);
struct per_cpu_pages *rust_helper_percpu_pcp_for_cpu(struct zone *zone,
						     unsigned int cpu);
int rust_helper_percpu_order_to_pindex(int migratetype, unsigned int order);
struct page *rust_helper_percpu_rmqueue_pcplist_raw(struct zone *zone,
						    unsigned int order,
						    int migratetype,
						    unsigned int alloc_flags,
						    struct per_cpu_pages *pcp,
						    struct list_head *list);
void rust_helper_percpu_account_alloc(struct zone *preferred_zone,
				      struct zone *zone, struct page *page,
				      unsigned int order);
void rust_helper_percpu_free_bulk(struct zone *zone, int count,
				  struct per_cpu_pages *pcp, int pindex);
int rust_helper_percpu_read_int(const int *value);
#endif /* CONFIG_RUST_PERCPU_ALLOCATOR_STATE */

#ifdef CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST
struct page *percpu_allocator_state_test_acquire(struct zone *zone,
						 unsigned int order,
						 int migratetype,
						 unsigned int alloc_flags);
int percpu_allocator_state_test_bulk(struct zone *zone, unsigned int order,
				     unsigned long count,
				     struct list_head *list, int migratetype,
				     unsigned int alloc_flags);
void percpu_allocator_state_test_drain_pages_zone(unsigned int cpu,
						  struct zone *zone);
#ifdef CONFIG_RUST_PERCPU_ALLOCATOR_STATE
void rust_percpu_allocator_state_test_reset(void);
unsigned int rust_percpu_allocator_state_test_count(unsigned int stage);
unsigned int rust_percpu_allocator_state_test_failure_count(void);
void rust_percpu_allocator_state_test_fail_next(unsigned int stage);
#endif /* CONFIG_RUST_PERCPU_ALLOCATOR_STATE */
#endif /* CONFIG_PERCPU_ALLOCATOR_STATE_KUNIT_TEST */

#endif /* _LINUX_PERCPU_ALLOCATOR_STATE_RUST_H */
