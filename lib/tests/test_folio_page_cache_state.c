// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/folio-page-cache-state-rust.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/page-flags.h>
#include <linux/pagemap.h>
#include <linux/sched.h>
#include <linux/string.h>

#define FOLIO_PAGE_CACHE_TEST_TIMEOUT (30 * HZ)
#define FOLIO_PAGE_CACHE_TEST_WORKERS 4
#define FOLIO_PAGE_CACHE_TEST_ITERATIONS 128

static struct page *folio_page_cache_test_alloc_page(void)
{
	return alloc_page(GFP_KERNEL);
}

static void folio_page_cache_test_mapping(struct kunit *test)
{
	struct address_space mapping = {};
	struct page *page = folio_page_cache_test_alloc_page();
	struct folio *folio;

	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);

	folio->mapping = &mapping;
	KUNIT_EXPECT_PTR_EQ(test, &mapping, folio_mapping(folio));

	folio->mapping = (struct address_space *)((unsigned long)&mapping |
						  FOLIO_MAPPING_ANON);
	KUNIT_EXPECT_PTR_EQ(test, NULL, folio_mapping(folio));

	folio->mapping = NULL;
	KUNIT_EXPECT_PTR_EQ(test, NULL, folio_mapping(folio));

	folio_set_swapbacked(folio);
	folio_set_swapcache(folio);
	if (IS_ENABLED(CONFIG_SWAP))
		KUNIT_EXPECT_NOT_NULL(test, folio_mapping(folio));
	else
		KUNIT_EXPECT_PTR_EQ(test, NULL, folio_mapping(folio));
	folio_clear_swapcache(folio);
	folio_clear_swapbacked(folio);

	folio->mapping = NULL;
	__free_page(page);
}

static void folio_page_cache_test_flush_mapping(struct kunit *test)
{
	struct address_space mapping = {};
	struct page *page = folio_page_cache_test_alloc_page();
	struct folio *folio;

	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);

	folio->mapping = &mapping;
	KUNIT_EXPECT_PTR_EQ(test, &mapping, folio_flush_mapping(folio));

	folio_set_swapbacked(folio);
	folio_set_swapcache(folio);
	KUNIT_EXPECT_PTR_EQ(test, NULL, folio_flush_mapping(folio));
	folio_clear_swapcache(folio);
	folio_clear_swapbacked(folio);

	folio->mapping = NULL;
	__free_page(page);
}

static void folio_page_cache_test_inode(struct kunit *test)
{
	struct address_space mapping = {};
	struct inode *inode = (struct inode *)0x1234UL;
	struct page *page = folio_page_cache_test_alloc_page();
	struct folio *folio;

	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);

	mapping.host = inode;
	folio->mapping = &mapping;
	KUNIT_EXPECT_PTR_EQ(test, inode, folio_inode(folio));

	folio->mapping = NULL;
	__free_page(page);
}

static void folio_page_cache_test_large_support(struct kunit *test)
{
	struct address_space mapping = {};

	KUNIT_EXPECT_FALSE(test, mapping_large_folio_support(&mapping));

	if (IS_ENABLED(CONFIG_TRANSPARENT_HUGEPAGE)) {
		mapping_set_folio_order_range(&mapping, 0, 2);
		KUNIT_EXPECT_TRUE(test, mapping_large_folio_support(&mapping));
	}
}

static void folio_page_cache_test_pmd_support(struct kunit *test)
{
	struct address_space mapping = {};

	KUNIT_EXPECT_FALSE(test, mapping_pmd_folio_support(&mapping));

	if (IS_ENABLED(CONFIG_TRANSPARENT_HUGEPAGE) &&
	    PMD_ORDER <= MAX_PAGECACHE_ORDER) {
		mapping_set_folio_order_range(&mapping, 0, PMD_ORDER);
		KUNIT_EXPECT_TRUE(test, mapping_pmd_folio_support(&mapping));

		if (PMD_ORDER > 0) {
			mapping_set_folio_order_range(&mapping, 0,
						      PMD_ORDER - 1);
			KUNIT_EXPECT_FALSE(test,
					   mapping_pmd_folio_support(&mapping));
		}
	}
}

static void folio_page_cache_test_max_size(struct kunit *test)
{
	struct address_space mapping = {};

	KUNIT_EXPECT_EQ(test, PAGE_SIZE, mapping_max_folio_size(&mapping));

	if (IS_ENABLED(CONFIG_TRANSPARENT_HUGEPAGE)) {
		mapping_set_folio_order_range(&mapping, 0, 3);
		KUNIT_EXPECT_EQ(test, PAGE_SIZE << 3,
				mapping_max_folio_size(&mapping));
	}
}

#ifdef CONFIG_RUST_FOLIO_PAGE_CACHE_STATE
static void folio_page_cache_test_stage_order(struct kunit *test)
{
	struct address_space mapping = {};
	struct page *page = folio_page_cache_test_alloc_page();
	struct folio *folio;
	unsigned int stage;

	KUNIT_ASSERT_NOT_NULL(test, page);
	folio = page_folio(page);
	mapping.host = (struct inode *)0x2345UL;
	folio->mapping = &mapping;
	rust_folio_page_cache_state_test_reset();

	folio_mapping(folio);
	folio_flush_mapping(folio);
	folio_inode(folio);
	mapping_large_folio_support(&mapping);
	mapping_pmd_folio_support(&mapping);
	mapping_max_folio_size(&mapping);

	for (stage = 0; stage < RUST_FOLIO_PAGE_CACHE_STATE_STAGE_COUNT;
	     stage++)
		KUNIT_EXPECT_EQ(
			test,
			stage == RUST_FOLIO_PAGE_CACHE_STATE_STAGE_MAPPING ? 2 :
									     1,
			rust_folio_page_cache_state_test_count(stage));
	stage = RUST_FOLIO_PAGE_CACHE_STATE_STAGE_COUNT;
	KUNIT_EXPECT_EQ(test, 0, rust_folio_page_cache_state_test_count(stage));

	folio->mapping = NULL;
	__free_page(page);
}
#endif

struct folio_page_cache_worker {
	struct completion done;
	atomic_t errors;
};

static int folio_page_cache_worker(void *data)
{
	struct folio_page_cache_worker *worker = data;
	struct inode *inode = (struct inode *)0x3456UL;
	struct address_space mapping = {};
	struct page *page;
	struct folio *folio;
	unsigned int iteration;

	page = alloc_page(GFP_KERNEL);
	if (!page) {
		atomic_inc(&worker->errors);
		complete(&worker->done);
		return 0;
	}
	folio = page_folio(page);

	mapping.host = inode;
	if (IS_ENABLED(CONFIG_TRANSPARENT_HUGEPAGE))
		mapping_set_folio_order_range(&mapping, 0, 3);
	folio->mapping = &mapping;

	for (iteration = 0; iteration < FOLIO_PAGE_CACHE_TEST_ITERATIONS;
	     iteration++) {
		if (folio_mapping(folio) != &mapping ||
		    folio_flush_mapping(folio) != &mapping ||
		    folio_inode(folio) != inode ||
		    mapping_large_folio_support(&mapping) !=
			    IS_ENABLED(CONFIG_TRANSPARENT_HUGEPAGE) ||
		    mapping_max_folio_size(&mapping) !=
			    (IS_ENABLED(CONFIG_TRANSPARENT_HUGEPAGE) ?
				     PAGE_SIZE << 3 :
				     PAGE_SIZE))
			atomic_inc(&worker->errors);
	}

	folio->mapping = NULL;
	__free_page(page);
	complete(&worker->done);
	return 0;
}

static void folio_page_cache_test_concurrent(struct kunit *test)
{
	struct folio_page_cache_worker workers[FOLIO_PAGE_CACHE_TEST_WORKERS];
	struct task_struct *tasks[FOLIO_PAGE_CACHE_TEST_WORKERS];
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent classification needs two online CPUs");

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < FOLIO_PAGE_CACHE_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(folio_page_cache_worker,
					   &workers[index], "folio-state-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < FOLIO_PAGE_CACHE_TEST_WORKERS; index++) {
		struct completion *done = &workers[index].done;

		if (!wait_for_completion_timeout(done,
						 FOLIO_PAGE_CACHE_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < FOLIO_PAGE_CACHE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case folio_page_cache_test_cases[] = {
	KUNIT_CASE(folio_page_cache_test_mapping),
	KUNIT_CASE(folio_page_cache_test_flush_mapping),
	KUNIT_CASE(folio_page_cache_test_inode),
	KUNIT_CASE(folio_page_cache_test_large_support),
	KUNIT_CASE(folio_page_cache_test_pmd_support),
	KUNIT_CASE(folio_page_cache_test_max_size),
#ifdef CONFIG_RUST_FOLIO_PAGE_CACHE_STATE
	KUNIT_CASE(folio_page_cache_test_stage_order),
#endif
	KUNIT_CASE(folio_page_cache_test_concurrent),
	{}
};

static struct kunit_suite folio_page_cache_test_suite = {
	.name = "folio_page_cache_state",
	.test_cases = folio_page_cache_test_cases,
};

kunit_test_suite(folio_page_cache_test_suite);

MODULE_DESCRIPTION("KUnit tests for folio page-cache classification state");
MODULE_LICENSE("GPL");
