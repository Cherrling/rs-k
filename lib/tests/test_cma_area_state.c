// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/bitmap.h>
#include <linux/cma-area-state-rust.h>
#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/mm.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#include "../../mm/cma.h"
#include "../../mm/internal.h"

#define CMA_TEST_WORKERS 4U
#define CMA_TEST_LOOPS 64U
#define CMA_TEST_TIMEOUT_MS 30000U

struct cma_area_test_fixture {
	struct cma cma;
	struct page *page;
	unsigned long *bitmap;
};

struct cma_area_test_worker {
	struct work_struct work;
	struct completion done;
	struct cma *cma;
	atomic_t errors;
};

static void cma_area_test_fixture_release(void *data)
{
	struct cma_area_test_fixture *fixture = data;

	bitmap_free(fixture->bitmap);
	if (fixture->page)
		__free_pages(fixture->page, pageblock_order);
}

static struct cma_area_test_fixture *
cma_area_test_fixture_alloc(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;
	struct cma_memrange *cmr;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	if (!fixture)
		return NULL;

	fixture->page = alloc_pages(GFP_KERNEL | __GFP_NOWARN, pageblock_order);
	if (!fixture->page)
		return NULL;

	fixture->bitmap = bitmap_zalloc(pageblock_nr_pages, GFP_KERNEL);
	if (!fixture->bitmap) {
		__free_pages(fixture->page, pageblock_order);
		fixture->page = NULL;
		return NULL;
	}

	cmr = &fixture->cma.ranges[0];
	cmr->base_pfn = page_to_pfn(fixture->page);
	cmr->count = pageblock_nr_pages;

	fixture->cma.count = pageblock_nr_pages;
	fixture->cma.available_count = pageblock_nr_pages;
	fixture->cma.order_per_bit = 0;
	fixture->cma.nid = NUMA_NO_NODE;
	fixture->cma.nranges = 1;
	strscpy(fixture->cma.name, "rust-test");
	spin_lock_init(&fixture->cma.lock);
	mutex_init(&fixture->cma.alloc_mutex);

	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, cma_area_test_fixture_release,
					 fixture));
	return fixture;
}

static void
cma_area_test_fixture_use_bitmap(struct cma_area_test_fixture *fixture)
{
	bitmap_zero(fixture->bitmap, pageblock_nr_pages);
	fixture->cma.ranges[0].bitmap = fixture->bitmap;
	fixture->cma.available_count = fixture->cma.count;
}

static void
cma_area_test_fixture_use_early(struct cma_area_test_fixture *fixture)
{
	fixture->cma.ranges[0].early_pfn = fixture->cma.ranges[0].base_pfn;
	fixture->cma.available_count = fixture->cma.count;
}

static void cma_area_test_intersects(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;
	unsigned long start;
	unsigned long end;

	fixture = cma_area_test_fixture_alloc(test);
	if (!fixture)
		kunit_skip(test, "pageblock allocation unavailable");

	start = PFN_PHYS(fixture->cma.ranges[0].base_pfn);
	end = start + PFN_PHYS(fixture->cma.ranges[0].count);

	KUNIT_EXPECT_FALSE(test,
			   cma_intersects(&fixture->cma, start - 2, start - 1));
	KUNIT_EXPECT_TRUE(test, cma_intersects(&fixture->cma, start, start));
	KUNIT_EXPECT_TRUE(test, cma_intersects(&fixture->cma, end - 1, end));
	KUNIT_EXPECT_FALSE(test, cma_intersects(&fixture->cma, end, end + 1));
}

static void __init cma_area_test_early_reserve(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;
	unsigned long base;
	void *result;

	fixture = cma_area_test_fixture_alloc(test);
	if (!fixture)
		kunit_skip(test, "pageblock allocation unavailable");

	cma_area_state_test_reset();
	cma_area_test_fixture_use_early(fixture);
	base = fixture->cma.ranges[0].base_pfn;
	result = cma_reserve_early(&fixture->cma, CMA_MIN_ALIGNMENT_BYTES);
	KUNIT_ASSERT_NOT_NULL(test, result);
	KUNIT_EXPECT_EQ(test, base + CMA_MIN_ALIGNMENT_PAGES,
			fixture->cma.ranges[0].early_pfn);
	KUNIT_EXPECT_EQ(test, fixture->cma.count - CMA_MIN_ALIGNMENT_PAGES,
			fixture->cma.available_count);

	set_bit(CMA_ACTIVATED, &fixture->cma.flags);
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    cma_reserve_early(&fixture->cma,
					      CMA_MIN_ALIGNMENT_BYTES));
}

static void cma_area_test_zone_validation(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;

	fixture = cma_area_test_fixture_alloc(test);
	if (!fixture)
		kunit_skip(test, "pageblock allocation unavailable");

	cma_area_state_test_reset();
	fixture->cma.flags = 0;
	cma_area_state_test_set_zone_override(0);
	KUNIT_EXPECT_TRUE(test, cma_validate_zones(&fixture->cma));
	KUNIT_EXPECT_TRUE(test, test_bit(CMA_ZONES_VALID, &fixture->cma.flags));

	cma_area_state_test_set_zone_override(1);
	KUNIT_EXPECT_TRUE(test, cma_validate_zones(&fixture->cma));

	fixture->cma.flags = 0;
	KUNIT_EXPECT_FALSE(test, cma_validate_zones(&fixture->cma));
	KUNIT_EXPECT_TRUE(test,
			  test_bit(CMA_ZONES_INVALID, &fixture->cma.flags));
}

static void cma_area_test_allocation_rollback(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;
	struct page *page;
#ifdef CONFIG_RUST_CMA_AREA_STATE
	unsigned int failures;
#endif

	fixture = cma_area_test_fixture_alloc(test);
	if (!fixture)
		kunit_skip(test, "pageblock allocation unavailable");

	cma_area_state_test_reset();
	cma_area_test_fixture_use_bitmap(fixture);
	cma_area_state_test_fail_next(RUST_CMA_STAGE_PHYSICAL_ALLOC);
	page = cma_alloc_frozen(&fixture->cma, 1, 0, true);
	KUNIT_EXPECT_PTR_EQ(test, NULL, page);
	KUNIT_EXPECT_EQ(test, fixture->cma.count, fixture->cma.available_count);
	KUNIT_EXPECT_TRUE(test,
			  bitmap_empty(fixture->bitmap, pageblock_nr_pages));
	KUNIT_EXPECT_EQ(test, 1, cma_area_state_test_failure_count());
#ifdef CONFIG_RUST_CMA_AREA_STATE
	failures = cma_area_state_test_count(RUST_CMA_STAGE_PHYSICAL_ALLOC);
	KUNIT_EXPECT_GE(test, failures, 1);
#endif
}

static void cma_area_test_release_state(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;

	fixture = cma_area_test_fixture_alloc(test);
	if (!fixture)
		kunit_skip(test, "pageblock allocation unavailable");

	cma_area_state_test_reset();
	cma_area_test_fixture_use_bitmap(fixture);
	set_bit(0, fixture->bitmap);
	fixture->cma.available_count = fixture->cma.count - 1;
	cma_area_state_test_set_release_dry_run(true);
	KUNIT_EXPECT_TRUE(test,
			  cma_release_frozen(&fixture->cma, fixture->page, 1));
	KUNIT_EXPECT_FALSE(test, test_bit(0, fixture->bitmap));
	KUNIT_EXPECT_EQ(test, fixture->cma.count, fixture->cma.available_count);
}

#ifdef CONFIG_RUST_CMA_AREA_STATE
static void cma_area_test_area_failure(struct kunit *test)
{
	unsigned int before;

	cma_area_state_test_reset();
	before = cma_area_count;
	cma_area_state_test_fail_next(RUST_CMA_STAGE_AREA);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			cma_new_area("rust-test", CMA_MIN_ALIGNMENT_BYTES, 0,
				     NULL));
	KUNIT_EXPECT_EQ(test, before, cma_area_count);
	KUNIT_EXPECT_EQ(test, 1, cma_area_state_test_failure_count());
}

static void __init cma_area_test_activation_failure(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;
	unsigned long saved_total;

	fixture = cma_area_test_fixture_alloc(test);
	if (!fixture)
		kunit_skip(test, "pageblock allocation unavailable");

	cma_area_state_test_reset();
	cma_area_test_fixture_use_early(fixture);
	fixture->cma.flags = 1U << CMA_RESERVE_PAGES_ON_ERROR;
	saved_total = totalcma_pages;
	totalcma_pages += fixture->cma.count;

	cma_area_state_test_fail_next(RUST_CMA_STAGE_BITMAP);
	cma_activate_area(&fixture->cma);

	KUNIT_EXPECT_EQ(test, saved_total, totalcma_pages);
	KUNIT_EXPECT_EQ(test, 0, fixture->cma.count);
	KUNIT_EXPECT_EQ(test, 0, fixture->cma.available_count);
	KUNIT_EXPECT_EQ(test, 1, cma_area_state_test_failure_count());
	totalcma_pages = saved_total;
}

static void cma_area_test_area_lifecycle(struct kunit *test)
{
	struct cma saved;
	struct cma *result = NULL;
	unsigned int index;
	unsigned long saved_total;

	index = cma_area_count;
	KUNIT_ASSERT_LT(test, index, ARRAY_SIZE(cma_areas));
	saved = cma_areas[index];
	saved_total = totalcma_pages;

	KUNIT_ASSERT_EQ(test, 0,
			cma_new_area("rust-test", CMA_MIN_ALIGNMENT_BYTES, 0,
				     &result));
	KUNIT_EXPECT_PTR_EQ(test, &cma_areas[index], result);
	KUNIT_EXPECT_EQ(test, index + 1, cma_area_count);
	KUNIT_EXPECT_EQ(test, (unsigned long)CMA_MIN_ALIGNMENT_PAGES,
			result->count);
	KUNIT_EXPECT_EQ(test, saved_total + CMA_MIN_ALIGNMENT_PAGES,
			totalcma_pages);

	cma_drop_area(result);
	KUNIT_EXPECT_EQ(test, index, cma_area_count);
	KUNIT_EXPECT_EQ(test, saved_total, totalcma_pages);
	cma_areas[index] = saved;
}
#endif

static void cma_area_test_worker(struct work_struct *work)
{
	struct cma_area_test_worker *worker =
		container_of(work, struct cma_area_test_worker, work);
	unsigned int index;

	for (index = 0; index < CMA_TEST_LOOPS; index++) {
		struct page *page;

		page = cma_alloc_frozen(worker->cma, 1, 0, true);
		if (page)
			atomic_inc(&worker->errors);
	}

	complete(&worker->done);
}

static void cma_area_test_concurrent_rollback(struct kunit *test)
{
	struct cma_area_test_fixture *fixture;
	struct cma_area_test_worker workers[CMA_TEST_WORKERS] = {};
	unsigned long timeout;
	unsigned int index;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent CMA state checks need two online CPUs");

	fixture = cma_area_test_fixture_alloc(test);
	if (!fixture)
		kunit_skip(test, "pageblock allocation unavailable");

	cma_area_state_test_reset();
	cma_area_test_fixture_use_bitmap(fixture);
	cma_area_state_test_fail_always(RUST_CMA_STAGE_PHYSICAL_ALLOC);

	timeout = msecs_to_jiffies(CMA_TEST_TIMEOUT_MS);
	for (index = 0; index < CMA_TEST_WORKERS; index++) {
		workers[index].cma = &fixture->cma;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, cma_area_test_worker);
		KUNIT_ASSERT_TRUE(test, queue_work(system_dfl_wq,
						   &workers[index].work));
	}

	for (index = 0; index < CMA_TEST_WORKERS; index++) {
		unsigned long remaining;

		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		if (!remaining)
			flush_work(&workers[index].work);
		KUNIT_EXPECT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}

	KUNIT_EXPECT_EQ(test, fixture->cma.count, fixture->cma.available_count);
	KUNIT_EXPECT_TRUE(test,
			  bitmap_empty(fixture->bitmap, pageblock_nr_pages));
	KUNIT_EXPECT_GE(test, cma_area_state_test_failure_count(),
			CMA_TEST_WORKERS * CMA_TEST_LOOPS);
}

static struct kunit_case __refdata cma_area_state_test_cases[] = {
	KUNIT_CASE(cma_area_test_intersects),
	KUNIT_CASE(cma_area_test_early_reserve),
	KUNIT_CASE(cma_area_test_zone_validation),
	KUNIT_CASE(cma_area_test_allocation_rollback),
	KUNIT_CASE(cma_area_test_release_state),
#ifdef CONFIG_RUST_CMA_AREA_STATE
	KUNIT_CASE(cma_area_test_area_failure),
	KUNIT_CASE(cma_area_test_activation_failure),
	KUNIT_CASE(cma_area_test_area_lifecycle),
#endif
	KUNIT_CASE(cma_area_test_concurrent_rollback),
	{}
};

static struct kunit_suite cma_area_state_test_suite = {
	.name = "cma_area_state",
	.test_cases = cma_area_state_test_cases,
};

kunit_test_init_section_suite(cma_area_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for CMA area state");
MODULE_LICENSE("GPL");
