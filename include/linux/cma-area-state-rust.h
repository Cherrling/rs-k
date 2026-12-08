/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Internal helpers and ABI for native CMA area state.
 */

#ifndef _LINUX_CMA_AREA_STATE_RUST_H
#define _LINUX_CMA_AREA_STATE_RUST_H

#include <linux/gfp_types.h>
#include <linux/init.h>
#include <linux/types.h>

struct cma;
struct cma_memrange;
struct page;

#define RUST_CMA_FLAG_RESERVE_PAGES_ON_ERROR 0
#define RUST_CMA_FLAG_ZONES_VALID 1
#define RUST_CMA_FLAG_ZONES_INVALID 2
#define RUST_CMA_FLAG_ACTIVATED 3

#define RUST_CMA_MAX_RANGES 8

#define RUST_CMA_STAGE_AREA 0
#define RUST_CMA_STAGE_BITMAP 1
#define RUST_CMA_STAGE_ZONES 2
#define RUST_CMA_STAGE_PAGEBLOCKS 3
#define RUST_CMA_STAGE_PHYSICAL_ALLOC 4
#define RUST_CMA_STAGE_RELEASE_PHYSICAL 5
#define RUST_CMA_STAGE_COUNT 6

#ifdef CONFIG_CMA_AREA_STATE_KUNIT_TEST
#define RUST_CMA_INIT
#else
#define RUST_CMA_INIT __init
#endif

#ifdef CONFIG_RUST_CMA_AREA_STATE

phys_addr_t cma_get_base(const struct cma *cma);
unsigned long cma_get_size(const struct cma *cma);
int __init cma_new_area(const char *name, phys_addr_t size,
			unsigned int order_per_bit, struct cma **res_cma);
void __init cma_drop_area(struct cma *cma);
int __init cma_init_reserved_mem(phys_addr_t base, phys_addr_t size,
				 unsigned int order_per_bit, const char *name,
				 struct cma **res_cma);
bool cma_validate_zones(struct cma *cma);
void __init cma_activate_area(struct cma *cma);
void __init cma_reserve_pages_on_error(struct cma *cma);
void __init *cma_reserve_early(struct cma *cma, unsigned long size);
bool cma_intersects(struct cma *cma, unsigned long start, unsigned long end);
struct page *cma_alloc_frozen(struct cma *cma, unsigned long count,
			      unsigned int align, bool no_warn);
struct page *cma_alloc_frozen_compound(struct cma *cma, unsigned int order);
struct page *cma_alloc(struct cma *cma, unsigned long count, unsigned int align,
		       bool no_warn);
bool cma_release_frozen(struct cma *cma, const struct page *pages,
			unsigned long count);
bool cma_release(struct cma *cma, const struct page *pages,
		 unsigned long count);

unsigned int rust_helper_cma_area_count(void);
void rust_helper_cma_set_area_count(unsigned int count);
struct cma *rust_helper_cma_area_slot(unsigned int index);
unsigned int rust_helper_cma_area_slots(void);
void rust_helper_cma_no_area_slots(void);
void rust_helper_cma_total_pages_add(unsigned long pages);
void rust_helper_cma_total_pages_sub(unsigned long pages);
void rust_helper_cma_area_set_name(struct cma *cma, const char *name,
				   unsigned int index);
void rust_helper_cma_area_init(struct cma *cma, unsigned long count,
			       unsigned int order_per_bit,
			       struct cma **res_cma);

unsigned long rust_helper_cma_count(const struct cma *cma);
unsigned long rust_helper_cma_available_count(const struct cma *cma);
void rust_helper_cma_set_available_count(struct cma *cma, unsigned long count);
void rust_helper_cma_clear_count(struct cma *cma);
unsigned int rust_helper_cma_order_per_bit(const struct cma *cma);
int rust_helper_cma_nranges(const struct cma *cma);
int rust_helper_cma_nid(const struct cma *cma);
void rust_helper_cma_warn_single_range(void);
bool rust_helper_cma_flag_test(const struct cma *cma, unsigned int flag);
void rust_helper_cma_flag_set(struct cma *cma, unsigned int flag);

unsigned long rust_helper_cma_range_base(const struct cma *cma, int index);
unsigned long rust_helper_cma_range_early(const struct cma *cma, int index);
void rust_helper_cma_range_set_early(struct cma *cma, int index,
				     unsigned long pfn);
unsigned long rust_helper_cma_range_count(const struct cma *cma, int index);
unsigned long *rust_helper_cma_range_bitmap(const struct cma *cma, int index);
void rust_helper_cma_range_set_layout(struct cma *cma, int index,
				      unsigned long base_pfn,
				      unsigned long count);
void rust_helper_cma_set_nranges(struct cma *cma, int nranges);
void rust_helper_cma_set_nid(struct cma *cma, int nid);

bool __init rust_helper_cma_memblock_region_reserved(phys_addr_t base,
						     phys_addr_t size);
unsigned int rust_helper_cma_pageblock_order(void);
bool rust_helper_cma_min_alignment_valid(phys_addr_t base, phys_addr_t size);
unsigned long rust_helper_cma_pageblock_pages(void);
bool rust_helper_cma_pfn_valid(unsigned long pfn);
void __init rust_helper_cma_init_pageblock(unsigned long pfn);
void rust_helper_cma_free_reserved_pfn(unsigned long pfn);
void rust_helper_cma_pageblock_order_missing(void);
void RUST_CMA_INIT rust_helper_cma_init_locks(struct cma *cma);
void RUST_CMA_INIT rust_helper_cma_init_debugfs(struct cma *cma);
void RUST_CMA_INIT rust_helper_cma_activation_failed(const struct cma *cma);

unsigned long *RUST_CMA_INIT rust_helper_cma_bitmap_alloc(struct cma *cma,
							  int index);
void RUST_CMA_INIT rust_helper_cma_bitmap_free(unsigned long *bitmap);
void rust_helper_cma_bitmap_set(unsigned long *bitmap, unsigned long start,
				unsigned long count);
void rust_helper_cma_bitmap_clear(unsigned long *bitmap, unsigned long start,
				  unsigned long count);
unsigned long
rust_helper_cma_bitmap_find(unsigned long *bitmap, unsigned long maxno,
			    unsigned long start, unsigned long count,
			    unsigned long mask, unsigned long offset);
unsigned long rust_helper_cma_lock_irqsave(struct cma *cma);
void rust_helper_cma_unlock_irqrestore(struct cma *cma, unsigned long flags);
void rust_helper_cma_alloc_mutex_lock(struct cma *cma);
void rust_helper_cma_alloc_mutex_unlock(struct cma *cma);
bool rust_helper_cma_range_intersects_zones(const struct cma *cma,
					    unsigned long base_pfn,
					    unsigned long count);

struct page *rust_helper_cma_pfn_to_page(unsigned long pfn);
unsigned long rust_helper_cma_page_to_pfn(const struct page *page);
bool rust_helper_cma_page_range_contiguous(const struct page *page,
					   unsigned long count);
int rust_helper_cma_alloc_contig_range(unsigned long start, unsigned long end,
				       gfp_t gfp);
gfp_t rust_helper_cma_compound_gfp(void);
void rust_helper_cma_reset_page_tags(struct page *page, unsigned long count);
void rust_helper_cma_set_pages_refcounted(struct page *page,
					  unsigned long count);
bool rust_helper_cma_put_page_testzero(struct page *page);
void rust_helper_cma_warn_pages_in_use(unsigned long count);
void rust_helper_cma_free_contig_range(unsigned long pfn, unsigned long count);
void *rust_helper_cma_pfn_to_virt(unsigned long pfn);

void rust_helper_cma_alloc_incompatible(const struct cma *cma,
					unsigned long pfn, unsigned long count);
void rust_helper_cma_alloc_busy_retry(const struct cma *cma, unsigned long pfn,
				      const struct page *page,
				      unsigned long count, unsigned int align);
void rust_helper_cma_alloc_failed(const struct cma *cma, unsigned long count,
				  int ret, gfp_t gfp);
void rust_helper_cma_trace_alloc_start(const struct cma *cma,
				       unsigned long count, unsigned int align);
void rust_helper_cma_trace_alloc_finish(const struct cma *cma,
					const struct page *page,
					unsigned long count, unsigned int align,
					int ret);
void rust_helper_cma_trace_release(const struct cma *cma, unsigned long pfn,
				   const struct page *page,
				   unsigned long count);
void rust_helper_cma_account_alloc_success(struct cma *cma,
					   unsigned long count);
void rust_helper_cma_account_alloc_fail(struct cma *cma, unsigned long count);
void rust_helper_cma_account_release(struct cma *cma, unsigned long count);

#endif /* CONFIG_RUST_CMA_AREA_STATE */

#ifdef CONFIG_CMA_AREA_STATE_KUNIT_TEST

void rust_cma_area_state_test_reset(void);
void rust_cma_area_state_test_fail_next(unsigned int stage);
void rust_cma_area_state_test_fail_always(unsigned int stage);
unsigned int rust_cma_area_state_test_count(unsigned int stage);
unsigned int rust_cma_area_state_test_failure_count(void);
void rust_cma_area_state_test_set_zone_override(unsigned int value);
void rust_cma_area_state_test_set_release_dry_run(bool value);

void cma_area_state_test_reset(void);
void cma_area_state_test_fail_next(unsigned int stage);
void cma_area_state_test_fail_always(unsigned int stage);
unsigned int cma_area_state_test_count(unsigned int stage);
unsigned int cma_area_state_test_failure_count(void);
void cma_area_state_test_set_zone_override(int value);
void cma_area_state_test_set_release_dry_run(bool value);

#endif /* CONFIG_CMA_AREA_STATE_KUNIT_TEST */

#endif /* _LINUX_CMA_AREA_STATE_RUST_H */
