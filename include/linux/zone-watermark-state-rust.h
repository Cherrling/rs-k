/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for native zone watermark state.
 */

#ifndef _LINUX_ZONE_WATERMARK_STATE_RUST_H
#define _LINUX_ZONE_WATERMARK_STATE_RUST_H

#include <linux/compiler_types.h>
#include <linux/mmzone.h>
#include <linux/types.h>

#define RUST_ZONE_WATERMARK_STAGE_ENTRY 0
#define RUST_ZONE_WATERMARK_STAGE_UNUSABLE_FREE 1
#define RUST_ZONE_WATERMARK_STAGE_RESERVE_ADJUST 2
#define RUST_ZONE_WATERMARK_STAGE_BASE_CHECK 3
#define RUST_ZONE_WATERMARK_STAGE_ORDER_ZERO 4
#define RUST_ZONE_WATERMARK_STAGE_AREA_CHECK 5
#define RUST_ZONE_WATERMARK_STAGE_CMA_AREA 6
#define RUST_ZONE_WATERMARK_STAGE_HIGHATOMIC_AREA 7
#define RUST_ZONE_WATERMARK_STAGE_SUITABLE_ORDER 8
#define RUST_ZONE_WATERMARK_STAGE_FAST_ENTRY 9
#define RUST_ZONE_WATERMARK_STAGE_FAST_CHECK 10
#define RUST_ZONE_WATERMARK_STAGE_FAST_RESULT 11
#define RUST_ZONE_WATERMARK_STAGE_BOOST_CHECK 12
#define RUST_ZONE_WATERMARK_STAGE_COUNT 13

#define RUST_ZONE_WATERMARK_WMARK_MIN WMARK_MIN
#define RUST_ZONE_WATERMARK_MIGRATE_PCPTYPES MIGRATE_PCPTYPES
#define RUST_ZONE_WATERMARK_MIGRATE_HIGHATOMIC MIGRATE_HIGHATOMIC
#define RUST_ZONE_WATERMARK_NR_PAGE_ORDERS NR_PAGE_ORDERS

#define RUST_ZONE_WATERMARK_ALLOC_WMARK_MIN 0
#define RUST_ZONE_WATERMARK_ALLOC_WMARK_MASK 0x03
#define RUST_ZONE_WATERMARK_ALLOC_NO_WATERMARKS 0x04
#ifdef CONFIG_MMU
#define RUST_ZONE_WATERMARK_ALLOC_OOM 0x08
#else
#define RUST_ZONE_WATERMARK_ALLOC_OOM RUST_ZONE_WATERMARK_ALLOC_NO_WATERMARKS
#endif
#define RUST_ZONE_WATERMARK_ALLOC_NON_BLOCK 0x10
#define RUST_ZONE_WATERMARK_ALLOC_MIN_RESERVE 0x20
#define RUST_ZONE_WATERMARK_ALLOC_CMA 0x80
#define RUST_ZONE_WATERMARK_ALLOC_HIGHATOMIC 0x200
#define RUST_ZONE_WATERMARK_ALLOC_RESERVES       \
	(RUST_ZONE_WATERMARK_ALLOC_NON_BLOCK |   \
	 RUST_ZONE_WATERMARK_ALLOC_MIN_RESERVE | \
	 RUST_ZONE_WATERMARK_ALLOC_HIGHATOMIC | RUST_ZONE_WATERMARK_ALLOC_OOM)

#ifdef CONFIG_RUST_ZONE_WATERMARK_STATE

bool zone_watermark_fast(struct zone *z, unsigned int order, unsigned long mark,
			 int highest_zoneidx, unsigned int alloc_flags,
			 gfp_t gfp_mask);

long rust_helper_zone_watermark_free_pages(struct zone *zone);
unsigned long rust_helper_zone_watermark_highatomic_free(struct zone *zone);
#ifdef CONFIG_CMA
long rust_helper_zone_watermark_free_cma_pages(struct zone *zone);
#endif
bool rust_helper_zone_watermark_free_area_empty(struct zone *zone,
						unsigned int order,
						int migratetype);

#ifdef CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST
void rust_zone_watermark_state_test_reset(void);
unsigned int rust_zone_watermark_state_test_count(unsigned int stage);
unsigned int rust_zone_watermark_state_test_failure_count(void);
void rust_zone_watermark_state_test_fail_next(unsigned int stage);
#endif

#endif /* CONFIG_RUST_ZONE_WATERMARK_STATE */

#ifdef CONFIG_ZONE_WATERMARK_STATE_KUNIT_TEST
bool zone_watermark_fast_for_test(struct zone *z, unsigned int order,
				  unsigned long mark, int highest_zoneidx,
				  unsigned int alloc_flags, gfp_t gfp_mask);
#endif

#endif /* _LINUX_ZONE_WATERMARK_STATE_RUST_H */
