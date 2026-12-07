/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers and ABI for native buddy block selection state.
 */

#ifndef _LINUX_BUDDY_BLOCK_SELECTION_STATE_RUST_H
#define _LINUX_BUDDY_BLOCK_SELECTION_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/mmzone.h>
#include <linux/types.h>

/* Found suitable migratetype, *mt_out is valid. */
#define RUST_BUDDY_BLOCK_SELECTION_FOUND 0
/* No fallback found in requested order. */
#define RUST_BUDDY_BLOCK_SELECTION_EMPTY 1
/* Passed @claimable, but claiming whole block is a bad idea. */
#define RUST_BUDDY_BLOCK_SELECTION_NOCLAIM 2

#define FALLBACK_FOUND RUST_BUDDY_BLOCK_SELECTION_FOUND
#define FALLBACK_EMPTY RUST_BUDDY_BLOCK_SELECTION_EMPTY
#define FALLBACK_NOCLAIM RUST_BUDDY_BLOCK_SELECTION_NOCLAIM

#define RUST_BUDDY_BLOCK_SELECTION_STAGE_ENTRY 0
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_CLAIM_POLICY 1
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_AREA_EMPTY 2
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_FALLBACK_SEARCH 3
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_FOUND 4
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_NOCLAIM 5
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_EMPTY 6
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_SEARCH 7
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_FOUND 8
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_EMPTY 9
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_PAGE_DETACH 10
#define RUST_BUDDY_BLOCK_SELECTION_STAGE_COUNT 11

#define RUST_BUDDY_BLOCK_SELECTION_NR_PAGE_ORDERS NR_PAGE_ORDERS

int find_suitable_fallback(struct free_area *area, unsigned int order,
			   int migratetype, bool claimable, int *mt_out);

#ifdef CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE

struct page *__rmqueue_smallest(struct zone *zone, unsigned int order,
				int migratetype);

struct page *rust_helper_buddy_page_from_zone(struct zone *zone,
					      unsigned int order,
					      int migratetype);
void rust_helper_buddy_page_del_and_expand(struct zone *zone, struct page *page,
					   unsigned int order,
					   unsigned int current_order,
					   int migratetype);
void rust_helper_buddy_trace_zone_locked(struct page *page, unsigned int order,
					 int migratetype);
bool rust_helper_buddy_free_area_empty(struct free_area *area, int migratetype);
unsigned int rust_helper_buddy_pageblock_order(void);
bool rust_helper_buddy_mobility_disabled(void);

#ifdef CONFIG_BUDDY_BLOCK_SELECTION_STATE_KUNIT_TEST
bool rust_buddy_block_selection_test_should_claim(unsigned int order,
						  int start_mt,
						  unsigned int page_order,
						  bool mobility_disabled);
int rust_buddy_block_selection_test_find_order(struct free_area *areas,
					       unsigned int start_order,
					       unsigned int nr_orders,
					       int migratetype);
void rust_buddy_block_selection_test_reset(void);
unsigned int rust_buddy_block_selection_test_count(unsigned int stage);
unsigned int rust_buddy_block_selection_test_failure_count(void);
void rust_buddy_block_selection_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE */

#endif /* _LINUX_BUDDY_BLOCK_SELECTION_STATE_RUST_H */
