// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/mmzone.h>
#include <linux/pcp-page-lifecycle-rust.h>
#include <linux/sched.h>

#include "../mm/page_alloc.h"

#define PCP_TEST_TIMEOUT		(5 * HZ)
#define PCP_TEST_ROUNDTRIP_PAGES	128
#define PCP_TEST_DRAIN_PAGES		2048
#define PCP_TEST_HIGH_ORDER_PAGES	128
#define PCP_TEST_WORKERS		4
#define PCP_TEST_ITERATIONS		128

struct pcp_test_worker {
	struct completion done;
	atomic_t errors;
};

static unsigned int pcp_test_alloc_order0(struct page **pages,
					  unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++) {
		pages[index] = alloc_pages(GFP_KERNEL, 0);
		if (!pages[index])
			break;
	}

	return index;
}

static void pcp_test_free_order0(struct page **pages, unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++)
		__free_pages(pages[index], 0);
}

static void pcp_test_reset(void)
{
#ifdef CONFIG_RUST_PCP_PAGE_LIFECYCLE
	rust_pcp_page_test_reset();
#endif
}

static void pcp_test_expect_count_at_least(struct kunit *test,
					   unsigned int stage,
					   unsigned int minimum)
{
#ifdef CONFIG_RUST_PCP_PAGE_LIFECYCLE
	KUNIT_EXPECT_GE(test, rust_pcp_page_test_count(stage), minimum);
#endif
}

static void pcp_page_test_order_zero_roundtrip(struct kunit *test)
{
	struct page *pages[PCP_TEST_ROUNDTRIP_PAGES];
	struct page *page;
	struct zone *zone;
	unsigned int allocated;

	allocated = pcp_test_alloc_order0(pages,
					  PCP_TEST_ROUNDTRIP_PAGES);
	if (allocated != PCP_TEST_ROUNDTRIP_PAGES) {
		pcp_test_free_order0(pages, allocated);
		KUNIT_FAIL(test, "allocated %u of %u order-0 pages",
			   allocated, PCP_TEST_ROUNDTRIP_PAGES);
		return;
	}

	zone = page_zone(pages[0]);
	drain_all_pages(zone);
	pcp_test_reset();
	pcp_test_free_order0(pages, PCP_TEST_ROUNDTRIP_PAGES);
	drain_all_pages(zone);

	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_ENTRY,
				       PCP_TEST_ROUNDTRIP_PAGES);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_ADD,
				       PCP_TEST_ROUNDTRIP_PAGES);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_DECISION,
				       PCP_TEST_ROUNDTRIP_PAGES);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_DONE,
				       PCP_TEST_ROUNDTRIP_PAGES);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_BULK_ENTRY, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_BULK_PAGE,
				       PCP_TEST_ROUNDTRIP_PAGES);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_BULK_FREE, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_BULK_DONE, 1);

	pcp_test_reset();
	page = alloc_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, page);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_ENTRY, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_EMPTY, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_BATCH, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_BULK, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_POP, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_CHECK, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_DONE, 1);
	__free_pages(page, 0);
	drain_all_pages(zone);
}

static void pcp_page_test_bulk_and_reclaim_recovery(struct kunit *test)
{
	struct page **pages;
	struct zone *zone;
	bool reclaim_was_active;
	unsigned int allocated;

	pages = kunit_kcalloc(test, PCP_TEST_DRAIN_PAGES, sizeof(*pages),
			      GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pages);
	allocated = pcp_test_alloc_order0(pages, PCP_TEST_DRAIN_PAGES);
	if (allocated != PCP_TEST_DRAIN_PAGES) {
		pcp_test_free_order0(pages, allocated);
		KUNIT_FAIL(test, "allocated %u of %u drain pages",
			   allocated, PCP_TEST_DRAIN_PAGES);
		return;
	}

	zone = page_zone(pages[0]);
	drain_all_pages(zone);
	pcp_test_reset();
	reclaim_was_active = test_bit(ZONE_RECLAIM_ACTIVE, &zone->flags);
	set_bit(ZONE_RECLAIM_ACTIVE, &zone->flags);
	set_bit(ZONE_BELOW_HIGH, &zone->flags);

	pcp_test_free_order0(pages, PCP_TEST_DRAIN_PAGES);
	drain_all_pages(zone);

	if (reclaim_was_active)
		set_bit(ZONE_RECLAIM_ACTIVE, &zone->flags);
	else
		clear_bit(ZONE_RECLAIM_ACTIVE, &zone->flags);

	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_BATCH, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_BELOW_HIGH,
				       1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_RECLAIM, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_DRAIN, 1);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_BULK_LIST, 1);
	KUNIT_EXPECT_FALSE(test, test_bit(ZONE_BELOW_HIGH, &zone->flags));
}

static void pcp_page_test_high_order_roundtrip(struct kunit *test)
{
	struct page *pages[PCP_TEST_HIGH_ORDER_PAGES];
	struct page *page;
	struct zone *zone;
	unsigned int allocated = 0;
	unsigned int index;

	for (index = 0; index < PCP_TEST_HIGH_ORDER_PAGES; index++) {
		pages[index] = alloc_pages(GFP_KERNEL, 1);
		if (!pages[index])
			break;
		allocated++;
	}
	if (allocated != PCP_TEST_HIGH_ORDER_PAGES) {
		for (index = 0; index < allocated; index++)
			__free_pages(pages[index], 1);
		KUNIT_FAIL(test, "allocated %u of %u order-1 pages",
			   allocated, PCP_TEST_HIGH_ORDER_PAGES);
		return;
	}

	zone = page_zone(pages[0]);
	drain_all_pages(zone);
	pcp_test_reset();
	for (index = 0; index < PCP_TEST_HIGH_ORDER_PAGES; index++)
		__free_pages(pages[index], 1);
	drain_all_pages(zone);
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_FREE_HIGH,
				       PCP_TEST_HIGH_ORDER_PAGES);

	page = alloc_pages(GFP_KERNEL, 1);
	KUNIT_ASSERT_NOT_NULL(test, page);
	__free_pages(page, 1);
	drain_all_pages(zone);
}

#ifdef CONFIG_RUST_PCP_PAGE_LIFECYCLE
static void pcp_page_test_injected_retry(struct kunit *test)
{
	struct page *page;
	struct zone *zone;
	unsigned int failures;

	page = alloc_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, page);
	zone = page_zone(page);
	__free_pages(page, 0);
	drain_all_pages(zone);

	pcp_test_reset();
	failures = rust_pcp_page_test_failure_count();
	rust_pcp_page_test_fail_next(RUST_PCP_TEST_FAIL_CHECK);
	page = alloc_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, page);
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_pcp_page_test_failure_count());
	pcp_test_expect_count_at_least(test, RUST_PCP_STAGE_ALLOC_RETRY, 1);
	__free_pages(page, 0);
	drain_all_pages(zone);
}
#endif

static int pcp_page_test_worker(void *data)
{
	struct pcp_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < PCP_TEST_ITERATIONS; iteration++) {
		struct page *page = alloc_pages(GFP_KERNEL, 0);

		if (!page) {
			atomic_inc(&worker->errors);
			break;
		}
		__free_pages(page, 0);
		cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void pcp_page_test_concurrent(struct kunit *test)
{
	struct pcp_test_worker workers[PCP_TEST_WORKERS] = {};
	struct task_struct *tasks[PCP_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	for (index = 0; index < PCP_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(pcp_page_test_worker,
					   &workers[index], "pcp-test-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < PCP_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 PCP_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < PCP_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case pcp_page_lifecycle_test_cases[] = {
	KUNIT_CASE(pcp_page_test_order_zero_roundtrip),
	KUNIT_CASE_SLOW(pcp_page_test_bulk_and_reclaim_recovery),
	KUNIT_CASE(pcp_page_test_high_order_roundtrip),
#ifdef CONFIG_RUST_PCP_PAGE_LIFECYCLE
	KUNIT_CASE(pcp_page_test_injected_retry),
#endif
	KUNIT_CASE(pcp_page_test_concurrent),
	{}
};

static struct kunit_suite pcp_page_lifecycle_test_suite = {
	.name = "pcp_page_lifecycle",
	.test_cases = pcp_page_lifecycle_test_cases,
};

kunit_test_suite(pcp_page_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for per-CPU page lifecycle");
MODULE_LICENSE("GPL");
