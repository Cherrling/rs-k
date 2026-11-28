/* SPDX-License-Identifier: GPL-2.0-only */
/*
 * Internal helpers for the native Rust page-fragment lifecycle.
 */

#ifndef _LINUX_PAGE_FRAG_LIFECYCLE_RUST_H
#define _LINUX_PAGE_FRAG_LIFECYCLE_RUST_H

#include <linux/gfp_types.h>
#include <linux/page_frag_cache.h>
#include <linux/types.h>

struct page;

#define RUST_PAGE_FRAG_CACHE_MAX_ORDER		PAGE_FRAG_CACHE_MAX_ORDER
#define RUST_PAGE_FRAG_CACHE_MAX_SIZE		PAGE_FRAG_CACHE_MAX_SIZE
#define RUST_PAGE_FRAG_CACHE_ORDER_MASK		PAGE_FRAG_CACHE_ORDER_MASK
#define RUST_PAGE_FRAG_CACHE_PFMEMALLOC_BIT	PAGE_FRAG_CACHE_PFMEMALLOC_BIT
#define RUST_PAGE_FRAG_CACHE_TRY_MAX_ORDER	(PAGE_SIZE < PAGE_FRAG_CACHE_MAX_SIZE)

#define RUST_PAGE_FRAG_GFP_DIRECT_RECLAIM	__GFP_DIRECT_RECLAIM
#define RUST_PAGE_FRAG_GFP_PRESSURE_SAFE	\
	(__GFP_COMP | __GFP_NOWARN | __GFP_NORETRY | __GFP_NOMEMALLOC)

#ifdef CONFIG_RUST_PAGE_FRAG_LIFECYCLE

void page_frag_cache_drain(struct page_frag_cache *nc);
void __page_frag_cache_drain(struct page *page, unsigned int count);
void *__page_frag_alloc_align(struct page_frag_cache *nc, unsigned int fragsz,
			      gfp_t gfp_mask, unsigned int align_mask);
void page_frag_free(void *addr);

unsigned int rust_helper_page_frag_max_order(void);
unsigned long rust_helper_page_frag_max_size(void);
unsigned long rust_helper_page_frag_order_mask(void);
unsigned long rust_helper_page_frag_pfmemalloc_bit(void);
bool rust_helper_page_frag_try_max_order(void);
gfp_t rust_helper_page_frag_direct_reclaim(void);
gfp_t rust_helper_page_frag_pressure_safe_gfp(void);
struct page *rust_helper_page_frag_alloc_pages(gfp_t gfp, unsigned int order);
unsigned long rust_helper_page_frag_page_address(struct page *page);
struct page *rust_helper_page_frag_virt_to_page(unsigned long address);
bool rust_helper_page_frag_page_is_pfmemalloc(struct page *page);
void rust_helper_page_frag_page_ref_add(struct page *page, int count);
bool rust_helper_page_frag_page_ref_sub_and_test(struct page *page, int count);
void rust_helper_page_frag_set_page_count(struct page *page, int count);
void rust_helper_page_frag_free_frozen_pages(struct page *page,
					     unsigned int order);
struct page *rust_helper_page_frag_virt_to_head_page(void *address);
bool rust_helper_page_frag_put_page_testzero(struct page *page);
unsigned int rust_helper_page_frag_compound_order(struct page *page);
void rust_helper_page_frag_assert_page_ref(struct page *page);

#define RUST_PAGE_FRAG_TEST_FAIL_ALLOC			1
#define RUST_PAGE_FRAG_TEST_FAIL_HIGH_ORDER		2

#ifdef CONFIG_PAGE_FRAG_LIFECYCLE_KUNIT_TEST

bool rust_helper_page_frag_test_failure(unsigned int stage);
void rust_page_frag_test_fail_next(unsigned int stage);
void rust_page_frag_test_reset(void);
unsigned int rust_page_frag_test_failure_count(void);
#endif

#endif /* CONFIG_RUST_PAGE_FRAG_LIFECYCLE */

#endif /* _LINUX_PAGE_FRAG_LIFECYCLE_RUST_H */
