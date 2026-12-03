/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PCP_PAGE_LIFECYCLE_RUST_H
#define _LINUX_PCP_PAGE_LIFECYCLE_RUST_H

#include <linux/bits.h>
#include <linux/gfp.h>
#include <linux/mmzone.h>
#include <linux/types.h>

struct list_head;
struct page;
struct per_cpu_pages;
struct zone;

#define RUST_PCP_STAGE_FREE_ENTRY 0
#define RUST_PCP_STAGE_FREE_BATCH 1
#define RUST_PCP_STAGE_FREE_ADD 2
#define RUST_PCP_STAGE_FREE_HIGH 3
#define RUST_PCP_STAGE_FREE_BELOW_HIGH 4
#define RUST_PCP_STAGE_FREE_RECLAIM 5
#define RUST_PCP_STAGE_FREE_DECISION 6
#define RUST_PCP_STAGE_FREE_DRAIN 7
#define RUST_PCP_STAGE_FREE_DONE 8
#define RUST_PCP_STAGE_BULK_ENTRY 9
#define RUST_PCP_STAGE_BULK_LIST 10
#define RUST_PCP_STAGE_BULK_PAGE 11
#define RUST_PCP_STAGE_BULK_FREE 12
#define RUST_PCP_STAGE_BULK_DONE 13
#define RUST_PCP_STAGE_ALLOC_ENTRY 14
#define RUST_PCP_STAGE_ALLOC_EMPTY 15
#define RUST_PCP_STAGE_ALLOC_BATCH 16
#define RUST_PCP_STAGE_ALLOC_BULK 17
#define RUST_PCP_STAGE_ALLOC_POP 18
#define RUST_PCP_STAGE_ALLOC_CHECK 19
#define RUST_PCP_STAGE_ALLOC_RETRY 20
#define RUST_PCP_STAGE_ALLOC_DONE 21
#define RUST_PCP_STAGE_COUNT 22

#ifdef CONFIG_RUST_PCP_PAGE_LIFECYCLE

#define RUST_PCP_FPI_NOLOCK 4
#define RUST_PCP_ALLOC_HIGHATOMIC 0x200
#define RUST_PCP_TEST_FAIL_CHECK 1

enum {
	RUST_PCP_LIST_COUNT = NR_PCP_LISTS,
	RUST_PCP_FLAG_PREV_FREE_HIGH_ORDER = BIT(0),
	RUST_PCP_FLAG_FREE_HIGH_BATCH = BIT(1),
};

void free_pcppages_bulk(struct zone *zone, int count,
			struct per_cpu_pages *pcp, int pindex);
bool free_frozen_page_commit(struct zone *zone,
			     struct per_cpu_pages *pcp, struct page *page,
			     int migratetype, unsigned int order,
			     int fpi_flags);
struct page *__rmqueue_pcplist(struct zone *zone, unsigned int order,
			       int migratetype, unsigned int alloc_flags,
			       struct per_cpu_pages *pcp,
			       struct list_head *list);

unsigned long rust_helper_pcp_zone_lock(struct zone *zone);
void rust_helper_pcp_zone_unlock(struct zone *zone, unsigned long flags);
struct per_cpu_pages *rust_helper_pcp_trylock_zone(struct zone *zone);
void rust_helper_pcp_unlock(struct per_cpu_pages *pcp);
int rust_helper_pcp_cpu(void);
int rust_helper_pcp_order_to_pindex(int migratetype, unsigned int order);
int rust_helper_pcp_pindex_to_order(unsigned int pindex);
void rust_helper_pcp_count_free(unsigned int order);
bool rust_helper_pcp_list_empty(struct list_head *list);
void rust_helper_pcp_list_add(struct page *page, struct list_head *list);
void rust_helper_pcp_list_add_tail(struct page *page,
				   struct list_head *list);
void rust_helper_pcp_list_del(struct page *page);
struct page *rust_helper_pcp_list_first(struct list_head *list);
struct page *rust_helper_pcp_list_last(struct list_head *list);
void rust_helper_pcp_page_info(struct page *page, unsigned long *pfn,
			       int *migratetype);
void rust_helper_pcp_free_page(struct zone *zone, struct page *page,
			       unsigned long pfn, unsigned int order,
			       int migratetype);
bool rust_helper_pcp_zone_below_high(struct zone *zone);
bool rust_helper_pcp_zone_reclaim_active(struct zone *zone);
bool rust_helper_pcp_zone_watermark_ok(struct zone *zone);
void rust_helper_pcp_clear_below_high(struct zone *zone);
void rust_helper_pcp_recover_hopeless(struct zone *zone);
int rust_helper_pcp_rmqueue_bulk(struct zone *zone, unsigned int order,
				 unsigned long count, struct list_head *list,
				 int migratetype, unsigned int alloc_flags);
bool rust_helper_pcp_check_new_pages(struct page *page, unsigned int order);

#ifdef CONFIG_PCP_PAGE_LIFECYCLE_KUNIT_TEST
void rust_pcp_page_test_reset(void);
unsigned int rust_pcp_page_test_count(unsigned int stage);
void rust_pcp_page_test_fail_next(unsigned int stage);
unsigned int rust_pcp_page_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_PCP_PAGE_LIFECYCLE */

#endif /* _LINUX_PCP_PAGE_LIFECYCLE_RUST_H */
