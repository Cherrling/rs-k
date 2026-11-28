// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/page-frag-lifecycle-rust.h>
#include <linux/page_frag_cache.h>
#include <linux/sched.h>

#define PAGE_FRAG_TEST_TIMEOUT		(5 * HZ)
#define PAGE_FRAG_TEST_WORKERS		4
#define PAGE_FRAG_TEST_ITERATIONS	64

struct page_frag_test_worker {
	struct completion done;
	unsigned int errors;
};

static void page_frag_test_alignment_and_reuse(struct kunit *test)
{
	struct page_frag_cache cache = {};
	void *first;
	void *second;

	first = page_frag_alloc_align(&cache, 64, GFP_KERNEL, 64);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_EXPECT_EQ(test, 0UL, (unsigned long)first & 63);

	second = page_frag_alloc(&cache, 32, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, second);
	KUNIT_EXPECT_EQ(test, (unsigned long)first + 64, (unsigned long)second);

	memset(first, 0x5a, 64);
	memset(second, 0xa5, 32);
	KUNIT_EXPECT_EQ(test, 0x5a, *(unsigned char *)first);
	KUNIT_EXPECT_EQ(test, 0xa5, *(unsigned char *)second);

	page_frag_free(first);
	page_frag_free(second);
	page_frag_cache_drain(&cache);
	KUNIT_EXPECT_EQ(test, 0UL, cache.encoded_page);
}

static void page_frag_test_refcount_and_release(struct kunit *test)
{
	struct page_frag_cache cache = {};
	struct page *page;
	void *fragment;
	int before;
	int after;

	fragment = page_frag_alloc_align(&cache, 128, GFP_KERNEL, 128);
	KUNIT_ASSERT_NOT_NULL(test, fragment);
	page = virt_to_page(fragment);
	KUNIT_ASSERT_NOT_NULL(test, page);
	before = page_ref_count(page);

	page_frag_free(fragment);
	after = page_ref_count(page);
	KUNIT_EXPECT_EQ(test, before - 1, after);

	page_frag_cache_drain(&cache);
	KUNIT_EXPECT_EQ(test, 0UL, cache.encoded_page);
}

static void page_frag_test_refill_and_drain(struct kunit *test)
{
	const unsigned int count = PAGE_FRAG_CACHE_MAX_SIZE / 512 + 4;
	struct page_frag_cache cache = {};
	void **fragments;
	unsigned int index;

	fragments = kunit_kzalloc(test, count * sizeof(*fragments), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fragments);

	for (index = 0; index < count; index++) {
		fragments[index] =
			page_frag_alloc_align(&cache, 512, GFP_KERNEL, 512);
		KUNIT_ASSERT_NOT_NULL(test, fragments[index]);
		memset(fragments[index], (unsigned char)index, 512);
	}

	for (index = 0; index < count; index++)
		page_frag_free(fragments[index]);

	page_frag_cache_drain(&cache);
	KUNIT_EXPECT_EQ(test, 0UL, cache.encoded_page);
}

static void page_frag_test_oversize_preserves_cache(struct kunit *test)
{
	struct page_frag_cache cache = {};
	void *fragment;
	void *oversize;

	fragment = page_frag_alloc(&cache, 32, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fragment);
	KUNIT_ASSERT_NE(test, 0UL, cache.encoded_page);

	oversize = __page_frag_alloc_align(&cache,
					   PAGE_FRAG_CACHE_MAX_SIZE + 1,
					   GFP_KERNEL, ~0U);
	KUNIT_EXPECT_NULL(test, oversize);
	KUNIT_EXPECT_NE(test, 0UL, cache.encoded_page);

	page_frag_free(fragment);
	page_frag_cache_drain(&cache);
}

#ifdef CONFIG_RUST_PAGE_FRAG_LIFECYCLE
static void page_frag_test_injected_failures(struct kunit *test)
{
	struct page_frag_cache cache = {};
	unsigned int failures;
	void *fragment;

	rust_page_frag_test_reset();
	failures = rust_page_frag_test_failure_count();
	rust_page_frag_test_fail_next(RUST_PAGE_FRAG_TEST_FAIL_ALLOC);
	KUNIT_EXPECT_NULL(test, page_frag_alloc(&cache, 32, GFP_KERNEL));
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_page_frag_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0UL, cache.encoded_page);

#if (PAGE_SIZE < PAGE_FRAG_CACHE_MAX_SIZE)
	failures = rust_page_frag_test_failure_count();
	rust_page_frag_test_fail_next(RUST_PAGE_FRAG_TEST_FAIL_HIGH_ORDER);
	fragment = page_frag_alloc(&cache, 32, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fragment);
	KUNIT_EXPECT_EQ(test, failures + 1,
			rust_page_frag_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0UL,
			cache.encoded_page & PAGE_FRAG_CACHE_ORDER_MASK);
	page_frag_free(fragment);
	page_frag_cache_drain(&cache);
#endif
	rust_page_frag_test_reset();
}
#endif

static int page_frag_test_worker(void *data)
{
	struct page_frag_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < PAGE_FRAG_TEST_ITERATIONS; iteration++) {
		struct page_frag_cache cache = {};
		void *fragment;

		fragment = page_frag_alloc_align(&cache, 64, GFP_KERNEL, 64);
		if (!fragment) {
			worker->errors++;
			break;
		}
		memset(fragment, 0x3c, 64);
		page_frag_free(fragment);
		page_frag_cache_drain(&cache);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void page_frag_test_concurrent(struct kunit *test)
{
	struct page_frag_test_worker workers[PAGE_FRAG_TEST_WORKERS] = {};
	struct task_struct *tasks[PAGE_FRAG_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	for (index = 0; index < PAGE_FRAG_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(page_frag_test_worker, &workers[index],
					   "page-frag-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < PAGE_FRAG_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 PAGE_FRAG_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < PAGE_FRAG_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case page_frag_lifecycle_test_cases[] = {
	KUNIT_CASE(page_frag_test_alignment_and_reuse),
	KUNIT_CASE(page_frag_test_refcount_and_release),
	KUNIT_CASE_SLOW(page_frag_test_refill_and_drain),
	KUNIT_CASE(page_frag_test_oversize_preserves_cache),
#ifdef CONFIG_RUST_PAGE_FRAG_LIFECYCLE
	KUNIT_CASE(page_frag_test_injected_failures),
#endif
	KUNIT_CASE(page_frag_test_concurrent),
	{}
};

static struct kunit_suite page_frag_lifecycle_test_suite = {
	.name = "page_frag_lifecycle",
	.test_cases = page_frag_lifecycle_test_cases,
};

kunit_test_suite(page_frag_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for page-fragment lifecycle policy");
MODULE_LICENSE("GPL");
