// SPDX-License-Identifier: GPL-2.0-only
/* Page fragment allocator
 *
 * Page Fragment:
 *  An arbitrary-length arbitrary-offset area of memory which resides within a
 *  0 or higher order page.  Multiple fragments within that page are
 *  individually refcounted, in the page's reference counter.
 *
 * The page_frag functions provide a simple allocation framework for page
 * fragments.  This is used by the network stack and network device drivers to
 * provide a backing region of memory for use as either an sk_buff->head, or to
 * be used in the "frags" portion of skb_shared_info.
 */

#include <linux/build_bug.h>
#include <linux/export.h>
#include <linux/gfp_types.h>
#include <linux/init.h>
#include <linux/mm.h>
#include <linux/page-frag-lifecycle-rust.h>
#include <linux/page_frag_cache.h>
#include <linux/sched.h>
#include "page_alloc.h"

#ifndef CONFIG_RUST_PAGE_FRAG_LIFECYCLE

static unsigned long encoded_page_create(struct page *page, unsigned int order,
					 bool pfmemalloc)
{
	BUILD_BUG_ON(PAGE_FRAG_CACHE_MAX_ORDER > PAGE_FRAG_CACHE_ORDER_MASK);
	BUILD_BUG_ON(PAGE_FRAG_CACHE_PFMEMALLOC_BIT >= PAGE_SIZE);

	return (unsigned long)page_address(page) |
		(order & PAGE_FRAG_CACHE_ORDER_MASK) |
		((unsigned long)pfmemalloc * PAGE_FRAG_CACHE_PFMEMALLOC_BIT);
}

static unsigned long encoded_page_decode_order(unsigned long encoded_page)
{
	return encoded_page & PAGE_FRAG_CACHE_ORDER_MASK;
}

static void *encoded_page_decode_virt(unsigned long encoded_page)
{
	return (void *)(encoded_page & PAGE_MASK);
}

static struct page *encoded_page_decode_page(unsigned long encoded_page)
{
	return virt_to_page((void *)encoded_page);
}

static struct page *__page_frag_cache_refill(struct page_frag_cache *nc,
					     gfp_t gfp_mask)
{
	unsigned long order = PAGE_FRAG_CACHE_MAX_ORDER;
	struct page *page = NULL;
	gfp_t gfp = gfp_mask;

#if (PAGE_SIZE < PAGE_FRAG_CACHE_MAX_SIZE)
	gfp_mask = (gfp_mask & ~__GFP_DIRECT_RECLAIM) |  __GFP_COMP |
		   __GFP_NOWARN | __GFP_NORETRY | __GFP_NOMEMALLOC;
	page = __alloc_pages(gfp_mask, PAGE_FRAG_CACHE_MAX_ORDER,
			     numa_mem_id(), NULL, ALLOC_DEFAULT);
#endif
	if (unlikely(!page)) {
		page = __alloc_pages(gfp, 0, numa_mem_id(), NULL, ALLOC_DEFAULT);
		order = 0;
	}

	nc->encoded_page = page ?
		encoded_page_create(page, order, page_is_pfmemalloc(page)) : 0;

	return page;
}

void page_frag_cache_drain(struct page_frag_cache *nc)
{
	if (!nc->encoded_page)
		return;

	__page_frag_cache_drain(encoded_page_decode_page(nc->encoded_page),
				nc->pagecnt_bias);
	nc->encoded_page = 0;
}
EXPORT_SYMBOL(page_frag_cache_drain);

void __page_frag_cache_drain(struct page *page, unsigned int count)
{
	VM_BUG_ON_PAGE(page_ref_count(page) == 0, page);

	if (page_ref_sub_and_test(page, count))
		free_frozen_pages(page, compound_order(page));
}
EXPORT_SYMBOL(__page_frag_cache_drain);

void *__page_frag_alloc_align(struct page_frag_cache *nc,
			      unsigned int fragsz, gfp_t gfp_mask,
			      unsigned int align_mask)
{
	unsigned long encoded_page = nc->encoded_page;
	unsigned int size, offset;
	struct page *page;

	if (unlikely(!encoded_page)) {
refill:
		page = __page_frag_cache_refill(nc, gfp_mask);
		if (!page)
			return NULL;

		encoded_page = nc->encoded_page;

		/* Even if we own the page, we do not use atomic_set().
		 * This would break get_page_unless_zero() users.
		 */
		page_ref_add(page, PAGE_FRAG_CACHE_MAX_SIZE);

		/* reset page count bias and offset to start of new frag */
		nc->pagecnt_bias = PAGE_FRAG_CACHE_MAX_SIZE + 1;
		nc->offset = 0;
	}

	size = PAGE_SIZE << encoded_page_decode_order(encoded_page);
	offset = __ALIGN_KERNEL_MASK(nc->offset, ~align_mask);
	if (unlikely(offset + fragsz > size)) {
		if (unlikely(fragsz > PAGE_SIZE)) {
			/*
			 * The caller is trying to allocate a fragment
			 * with fragsz > PAGE_SIZE but the cache isn't big
			 * enough to satisfy the request, this may
			 * happen in low memory conditions.
			 * We don't release the cache page because
			 * it could make memory pressure worse
			 * so we simply return NULL here.
			 */
			return NULL;
		}

		page = encoded_page_decode_page(encoded_page);

		if (!page_ref_sub_and_test(page, nc->pagecnt_bias))
			goto refill;

		if (unlikely(encoded_page_decode_pfmemalloc(encoded_page))) {
			free_frozen_pages(page,
					encoded_page_decode_order(encoded_page));
			goto refill;
		}

		/* OK, page count is 0, we can safely set it */
		set_page_count(page, PAGE_FRAG_CACHE_MAX_SIZE + 1);

		/* reset page count bias and offset to start of new frag */
		nc->pagecnt_bias = PAGE_FRAG_CACHE_MAX_SIZE + 1;
		offset = 0;
	}

	nc->pagecnt_bias--;
	nc->offset = offset + fragsz;

	return encoded_page_decode_virt(encoded_page) + offset;
}
EXPORT_SYMBOL(__page_frag_alloc_align);

/*
 * Frees a page fragment allocated out of either a compound or order 0 page.
 */
void page_frag_free(void *addr)
{
	struct page *page = virt_to_head_page(addr);

	if (unlikely(put_page_testzero(page)))
		free_frozen_pages(page, compound_order(page));
}
EXPORT_SYMBOL(page_frag_free);

#else /* CONFIG_RUST_PAGE_FRAG_LIFECYCLE */

void page_frag_cache_drain(struct page_frag_cache *nc);
EXPORT_SYMBOL(page_frag_cache_drain);

void __page_frag_cache_drain(struct page *page, unsigned int count);
EXPORT_SYMBOL(__page_frag_cache_drain);

void *__page_frag_alloc_align(struct page_frag_cache *nc, unsigned int fragsz,
			      gfp_t gfp_mask, unsigned int align_mask);
EXPORT_SYMBOL(__page_frag_alloc_align);

void page_frag_free(void *addr);
EXPORT_SYMBOL(page_frag_free);

unsigned int rust_helper_page_frag_max_order(void)
{
	return PAGE_FRAG_CACHE_MAX_ORDER;
}

unsigned long rust_helper_page_frag_max_size(void)
{
	return PAGE_FRAG_CACHE_MAX_SIZE;
}

unsigned long rust_helper_page_frag_order_mask(void)
{
	return PAGE_FRAG_CACHE_ORDER_MASK;
}

unsigned long rust_helper_page_frag_pfmemalloc_bit(void)
{
	return PAGE_FRAG_CACHE_PFMEMALLOC_BIT;
}

bool rust_helper_page_frag_try_max_order(void)
{
	return PAGE_SIZE < PAGE_FRAG_CACHE_MAX_SIZE;
}

gfp_t rust_helper_page_frag_direct_reclaim(void)
{
	return __GFP_DIRECT_RECLAIM;
}

gfp_t rust_helper_page_frag_pressure_safe_gfp(void)
{
	return __GFP_COMP | __GFP_NOWARN | __GFP_NORETRY | __GFP_NOMEMALLOC;
}

struct page *rust_helper_page_frag_alloc_pages(gfp_t gfp, unsigned int order)
{
	return __alloc_pages(gfp, order, numa_mem_id(), NULL, ALLOC_DEFAULT);
}

unsigned long rust_helper_page_frag_page_address(struct page *page)
{
	return (unsigned long)page_address(page);
}

struct page *rust_helper_page_frag_virt_to_page(unsigned long address)
{
	return virt_to_page((void *)address);
}

bool rust_helper_page_frag_page_is_pfmemalloc(struct page *page)
{
	return page_is_pfmemalloc(page);
}

void rust_helper_page_frag_page_ref_add(struct page *page, int count)
{
	page_ref_add(page, count);
}

bool rust_helper_page_frag_page_ref_sub_and_test(struct page *page, int count)
{
	return page_ref_sub_and_test(page, count);
}

void rust_helper_page_frag_set_page_count(struct page *page, int count)
{
	set_page_count(page, count);
}

void rust_helper_page_frag_free_frozen_pages(struct page *page,
					     unsigned int order)
{
	free_frozen_pages(page, order);
}

struct page *rust_helper_page_frag_virt_to_head_page(void *address)
{
	return virt_to_head_page(address);
}

bool rust_helper_page_frag_put_page_testzero(struct page *page)
{
	return put_page_testzero(page);
}

unsigned int rust_helper_page_frag_compound_order(struct page *page)
{
	return compound_order(page);
}

void rust_helper_page_frag_assert_page_ref(struct page *page)
{
	VM_BUG_ON_PAGE(page_ref_count(page) == 0, page);
}

#ifdef CONFIG_PAGE_FRAG_LIFECYCLE_KUNIT_TEST
static atomic_t page_frag_test_stage = ATOMIC_INIT(0);
static atomic_t page_frag_test_failures = ATOMIC_INIT(0);
static struct task_struct *page_frag_test_owner;

bool rust_helper_page_frag_test_failure(unsigned int stage)
{
	if (READ_ONCE(page_frag_test_owner) != current)
		return false;
	if (atomic_cmpxchg(&page_frag_test_stage, stage, 0) != stage)
		return false;

	WRITE_ONCE(page_frag_test_owner, NULL);
	atomic_inc(&page_frag_test_failures);
	return true;
}

void rust_page_frag_test_fail_next(unsigned int stage)
{
	WARN_ON_ONCE(!stage);
	WRITE_ONCE(page_frag_test_owner, current);
	atomic_set(&page_frag_test_stage, stage);
}

void rust_page_frag_test_reset(void)
{
	WRITE_ONCE(page_frag_test_owner, NULL);
	atomic_set(&page_frag_test_stage, 0);
	atomic_set(&page_frag_test_failures, 0);
}

unsigned int rust_page_frag_test_failure_count(void)
{
	return atomic_read(&page_frag_test_failures);
}
#endif /* CONFIG_PAGE_FRAG_LIFECYCLE_KUNIT_TEST */

#endif /* CONFIG_RUST_PAGE_FRAG_LIFECYCLE */
