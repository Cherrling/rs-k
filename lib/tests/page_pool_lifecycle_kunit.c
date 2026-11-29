// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/page-pool-lifecycle-rust.h>
#include <linux/sched.h>
#include <net/page_pool/helpers.h>

#define PAGE_POOL_TEST_TIMEOUT		(5 * HZ)
#define PAGE_POOL_TEST_WORKERS		4
#define PAGE_POOL_TEST_ITERATIONS	32
#define PAGE_POOL_TEST_BULK_PAGES	8
#define PAGE_POOL_TEST_FRAG_SIZE	128
#define PAGE_POOL_TEST_FRAG_COUNT	\
	((PAGE_SIZE / PAGE_POOL_TEST_FRAG_SIZE) * 2 + 2)

struct page_pool_test_worker {
	struct completion done;
	unsigned int errors;
};

static struct page_pool_params page_pool_test_params(unsigned int order,
						     unsigned int flags,
						     enum dma_data_direction dma_dir)
{
	struct page_pool_params params = {
		.order = order,
		.pool_size = 64,
		.nid = NUMA_NO_NODE,
		.dma_dir = dma_dir,
		.flags = flags,
	};

	return params;
}

static struct page_pool *page_pool_test_create(unsigned int order)
{
	struct page_pool_params params =
		page_pool_test_params(order, 0, DMA_NONE);

	return page_pool_create(&params);
}

static void page_pool_test_create_destroy(struct kunit *test)
{
	struct page_pool *pool = page_pool_test_create(0);
	struct page *page;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	page = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);

	page_pool_put_page(pool, page, -1, false);
	page_pool_destroy(pool);
}

static void page_pool_test_validation(struct kunit *test)
{
	struct page_pool_params params;
	struct page_pool *pool;

	params = page_pool_test_params(0, BIT(31), DMA_NONE);
	pool = page_pool_create(&params);
	KUNIT_ASSERT_TRUE(test, IS_ERR(pool));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(pool));

	params = page_pool_test_params(0, PP_FLAG_DMA_MAP, DMA_NONE);
	pool = page_pool_create(&params);
	KUNIT_ASSERT_TRUE(test, IS_ERR(pool));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(pool));

	params = page_pool_test_params(0, PP_FLAG_DMA_SYNC_DEV, DMA_NONE);
	params.max_len = 128;
	pool = page_pool_create(&params);
	KUNIT_ASSERT_TRUE(test, IS_ERR(pool));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(pool));

	params = page_pool_test_params(MAX_PAGE_ORDER + 1, 0, DMA_NONE);
	pool = page_pool_create(&params);
	KUNIT_ASSERT_TRUE(test, IS_ERR(pool));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(pool));
}

static void page_pool_test_high_order(struct kunit *test)
{
	struct page_pool *pool = page_pool_test_create(1);
	struct page *page;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	page = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	KUNIT_EXPECT_EQ(test, 1U, compound_order(page));

	page_pool_put_page(pool, page, -1, false);
	page_pool_destroy(pool);
}

static void page_pool_test_bulk_order_zero(struct kunit *test)
{
	struct page_pool *pool = page_pool_test_create(0);
	struct page *pages[PAGE_POOL_TEST_BULK_PAGES];
	unsigned int index;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	for (index = 0; index < ARRAY_SIZE(pages); index++) {
		pages[index] = page_pool_alloc_pages(pool, GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, pages[index]);
		KUNIT_EXPECT_EQ(test, 0U, compound_order(pages[index]));
	}

	for (index = 0; index < ARRAY_SIZE(pages); index++)
		page_pool_put_page(pool, pages[index], -1, false);

	page_pool_destroy(pool);
}

static void page_pool_test_ring_recycle(struct kunit *test)
{
	struct page_pool *pool = page_pool_test_create(0);
	struct page *first;
	struct page *second;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	first = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, first);
	page_pool_put_page(pool, first, -1, false);

	second = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, second);

	page_pool_put_page(pool, second, -1, false);
	page_pool_destroy(pool);
}

static void page_pool_test_direct_recycle(struct kunit *test)
{
	struct page_pool *pool = page_pool_test_create(0);
	struct page *first;
	struct page *second;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	first = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, first);
	page_pool_recycle_direct(pool, first);
	KUNIT_ASSERT_GT(test, pool->alloc.count, 0U);

	second = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, second);
	KUNIT_EXPECT_PTR_EQ(test, first, second);

	page_pool_recycle_direct(pool, second);
	page_pool_destroy(pool);
}

static void page_pool_test_fragments(struct kunit *test)
{
	struct page_pool *pool = page_pool_test_create(0);
	struct page *pages[PAGE_POOL_TEST_FRAG_COUNT];
	unsigned int offsets[PAGE_POOL_TEST_FRAG_COUNT];
	unsigned int index;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	for (index = 0; index < ARRAY_SIZE(pages); index++) {
		pages[index] = page_pool_alloc_frag(pool, &offsets[index],
						    PAGE_POOL_TEST_FRAG_SIZE,
						    GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, pages[index]);
		KUNIT_EXPECT_EQ(test, 0U, offsets[index] & 63);
	}

	KUNIT_EXPECT_PTR_EQ(test, pages[0], pages[1]);
	KUNIT_EXPECT_LT(test, offsets[0], offsets[1]);
	KUNIT_EXPECT_PTR_NE(test, pages[0], pages[ARRAY_SIZE(pages) - 1]);

	for (index = 0; index < ARRAY_SIZE(pages); index++)
		page_pool_put_page(pool, pages[index], -1, false);

	page_pool_destroy(pool);
}

static void page_pool_test_update_nid_flushes_cache(struct kunit *test)
{
	struct page_pool *pool = page_pool_test_create(0);
	struct page *page;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	page = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);
	page_pool_recycle_direct(pool, page);
	KUNIT_ASSERT_GT(test, pool->alloc.count, 0U);

	page_pool_update_nid(pool, 0);
	KUNIT_EXPECT_EQ(test, 0U, pool->alloc.count);
	page_pool_destroy(pool);
}

#ifdef CONFIG_RUST_PAGE_POOL_LIFECYCLE
static void page_pool_test_injected_failures(struct kunit *test)
{
	struct page_pool_params params;
	struct page_pool *pool;
	unsigned int failures;

	rust_page_pool_test_reset();
	failures = rust_page_pool_test_failure_count();

	rust_page_pool_test_fail_next(RUST_PAGE_POOL_TEST_FAIL_STATS);
	params = page_pool_test_params(0, 0, DMA_NONE);
	pool = page_pool_create(&params);
	KUNIT_ASSERT_TRUE(test, IS_ERR(pool));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(pool));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_page_pool_test_failure_count());

	failures = rust_page_pool_test_failure_count();
	rust_page_pool_test_fail_next(RUST_PAGE_POOL_TEST_FAIL_RING);
	pool = page_pool_create(&params);
	KUNIT_ASSERT_TRUE(test, IS_ERR(pool));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(pool));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_page_pool_test_failure_count());

	failures = rust_page_pool_test_failure_count();
	rust_page_pool_test_fail_next(RUST_PAGE_POOL_TEST_FAIL_LIST);
	pool = page_pool_create(&params);
	KUNIT_ASSERT_TRUE(test, IS_ERR(pool));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(pool));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_page_pool_test_failure_count());

	pool = page_pool_create(&params);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	failures = rust_page_pool_test_failure_count();
	rust_page_pool_test_fail_next(RUST_PAGE_POOL_TEST_FAIL_BULK_ALLOC);
	KUNIT_EXPECT_NULL(test, page_pool_alloc_pages(pool, GFP_KERNEL));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_page_pool_test_failure_count());
	page_pool_destroy(pool);

	rust_page_pool_test_reset();
}
#endif

static int page_pool_test_worker(void *data)
{
	struct page_pool_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < PAGE_POOL_TEST_ITERATIONS; iteration++) {
		struct page_pool *pool = page_pool_test_create(0);
		struct page *page;

		if (IS_ERR_OR_NULL(pool)) {
			worker->errors++;
			break;
		}

		page = page_pool_alloc_pages(pool, GFP_KERNEL);
		if (!page) {
			worker->errors++;
			page_pool_destroy(pool);
			break;
		}

		memset(page_address(page), 0x5a, PAGE_SIZE);
		page_pool_recycle_direct(pool, page);
		page_pool_destroy(pool);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void page_pool_test_concurrent_pools(struct kunit *test)
{
	struct page_pool_test_worker workers[PAGE_POOL_TEST_WORKERS] = {};
	struct task_struct *tasks[PAGE_POOL_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(page_pool_test_worker,
					   &workers[index],
					   "page-pool-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 PAGE_POOL_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static void page_pool_test_delayed_destroy(struct kunit *test)
{
	unsigned int before = rust_page_pool_test_destroy_count();
	struct page_pool *pool = page_pool_test_create(0);
	struct page *page;
	unsigned int wait;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(pool));
	page = page_pool_alloc_pages(pool, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, page);

	page_pool_destroy(pool);
	page_pool_put_page(pool, page, -1, false);

	for (wait = 0; wait < 100; wait++) {
		if (rust_page_pool_test_destroy_count() > before)
			break;
		msleep(20);
	}

	KUNIT_EXPECT_EQ(test, before + 1,
			rust_page_pool_test_destroy_count());
}

static struct kunit_case page_pool_lifecycle_test_cases[] = {
	KUNIT_CASE(page_pool_test_create_destroy),
	KUNIT_CASE(page_pool_test_validation),
	KUNIT_CASE(page_pool_test_high_order),
	KUNIT_CASE(page_pool_test_bulk_order_zero),
	KUNIT_CASE(page_pool_test_ring_recycle),
	KUNIT_CASE(page_pool_test_direct_recycle),
	KUNIT_CASE_SLOW(page_pool_test_fragments),
	KUNIT_CASE(page_pool_test_update_nid_flushes_cache),
#ifdef CONFIG_RUST_PAGE_POOL_LIFECYCLE
	KUNIT_CASE(page_pool_test_injected_failures),
#endif
	KUNIT_CASE(page_pool_test_concurrent_pools),
	KUNIT_CASE_SLOW(page_pool_test_delayed_destroy),
	{}
};

static struct kunit_suite page_pool_lifecycle_test_suite = {
	.name = "page_pool_lifecycle",
	.test_cases = page_pool_lifecycle_test_cases,
};

kunit_test_suite(page_pool_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for page-pool lifecycle policy");
MODULE_LICENSE("GPL");
