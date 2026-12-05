// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/buddy-zone-allocator-state-rust.h>
#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/sched.h>
#include <linux/string.h>

#define BUDDY_ZONE_ALLOCATOR_TEST_TIMEOUT (30 * HZ)
#define BUDDY_ZONE_ALLOCATOR_TEST_WORKERS 4
#define BUDDY_ZONE_ALLOCATOR_TEST_ITERATIONS 64

static void buddy_zone_allocator_test_get_free_pages(struct kunit *test)
{
	unsigned long addr;

	addr = __get_free_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NE(test, 0, addr);
	KUNIT_EXPECT_EQ(test, 0, addr & (PAGE_SIZE - 1));
	*(unsigned long *)addr = 0x5a5a5a5aUL;
	free_pages(addr, 0);
}

static void buddy_zone_allocator_test_get_zeroed_page(struct kunit *test)
{
	unsigned long addr;

	addr = get_zeroed_page(GFP_KERNEL);
	KUNIT_ASSERT_NE(test, 0, addr);
	KUNIT_EXPECT_EQ(test, 0, addr & (PAGE_SIZE - 1));
	KUNIT_EXPECT_PTR_EQ(test, NULL, memchr_inv((void *)addr, 0, PAGE_SIZE));
	memset((void *)addr, 0xa5, PAGE_SIZE);
	free_pages(addr, 0);
}

static void buddy_zone_allocator_test_exact_roundtrip(struct kunit *test)
{
	size_t size = 2 * PAGE_SIZE + 137;
	void *addr;

	addr = alloc_pages_exact(size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, addr);
	KUNIT_EXPECT_EQ(test, 0, (unsigned long)addr & (PAGE_SIZE - 1));
	memset(addr, 0x3c, size);
	free_pages_exact(addr, size);
	KUNIT_SUCCEED(test);
}

static void buddy_zone_allocator_test_exact_high_order(struct kunit *test)
{
	size_t size = 4 * PAGE_SIZE + 1;
	void *addr;

	addr = alloc_pages_exact(size, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, addr);
	memset(addr, 0x96, size);
	free_pages_exact(addr, size);
	KUNIT_SUCCEED(test);
}

static void buddy_zone_allocator_test_exact_zero_size(struct kunit *test)
{
	free_pages_exact(NULL, 0);
	KUNIT_SUCCEED(test);
}

#ifdef CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE
static void buddy_zone_allocator_test_request_normalization(struct kunit *test)
{
	unsigned long addr;

	rust_buddy_zone_allocator_state_test_reset();
	addr = __get_free_pages(GFP_KERNEL | __GFP_HIGHMEM | __GFP_ZERO, 1);
	KUNIT_ASSERT_NE(test, 0, addr);
	KUNIT_EXPECT_FALSE(test,
			   rust_buddy_zone_allocator_state_test_last_gfp() &
				   __GFP_HIGHMEM);
	KUNIT_EXPECT_TRUE(test,
			  rust_buddy_zone_allocator_state_test_last_gfp() &
				  __GFP_ZERO);
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_zone_allocator_state_test_last_order());
	KUNIT_EXPECT_PTR_EQ(test, NULL,
			    memchr_inv((void *)addr, 0, 2 * PAGE_SIZE));
	free_pages(addr, 1);
}

static void buddy_zone_allocator_test_stage_order(struct kunit *test)
{
	unsigned long addr;
	void *exact;
	unsigned int stage;

	rust_buddy_zone_allocator_state_test_reset();
	addr = __get_free_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NE(test, 0, addr);
	free_pages(addr, 0);

	addr = get_zeroed_page(GFP_KERNEL);
	KUNIT_ASSERT_NE(test, 0, addr);
	free_pages(addr, 0);

	exact = alloc_pages_exact(PAGE_SIZE + 1, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, exact);
	free_pages_exact(exact, PAGE_SIZE + 1);

	for (stage = 0; stage < RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_COUNT;
	     stage++)
		KUNIT_EXPECT_EQ(
			test, stage < 2 ? 3 : 1,
			rust_buddy_zone_allocator_state_test_count(stage));
	stage = RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_COUNT;
	KUNIT_EXPECT_EQ(test, 0,
			rust_buddy_zone_allocator_state_test_count(stage));
}

static void buddy_zone_allocator_test_failure_injection(struct kunit *test)
{
	unsigned long addr;
	unsigned int stage =
		RUST_BUDDY_ZONE_ALLOCATOR_STATE_STAGE_GET_FREE_RETURN;

	rust_buddy_zone_allocator_state_test_reset();
	rust_buddy_zone_allocator_state_test_fail_next(stage);
	addr = __get_free_pages(GFP_KERNEL, 1);
	KUNIT_EXPECT_EQ(test, 0, addr);
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_zone_allocator_state_test_failure_count());

	addr = __get_free_pages(GFP_KERNEL, 1);
	KUNIT_ASSERT_NE(test, 0, addr);
	free_pages(addr, 1);
}
#endif

struct buddy_zone_allocator_worker {
	struct completion done;
	atomic_t errors;
};

static int buddy_zone_allocator_worker(void *data)
{
	struct buddy_zone_allocator_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < BUDDY_ZONE_ALLOCATOR_TEST_ITERATIONS;
	     iteration++) {
		unsigned long addr;
		void *exact;
		size_t size = PAGE_SIZE + 17;

		addr = __get_free_pages(GFP_KERNEL, 0);
		if (!addr || addr & (PAGE_SIZE - 1)) {
			atomic_inc(&worker->errors);
		} else {
			memset((void *)addr, iteration, PAGE_SIZE);
			free_pages(addr, 0);
		}

		addr = get_zeroed_page(GFP_KERNEL);
		if (!addr || memchr_inv((void *)addr, 0, PAGE_SIZE)) {
			atomic_inc(&worker->errors);
		} else {
			*(unsigned long *)addr = iteration;
			free_pages(addr, 0);
		}

		exact = alloc_pages_exact(size, GFP_KERNEL);
		if (!exact) {
			atomic_inc(&worker->errors);
		} else {
			memset(exact, 0xc3, size);
			free_pages_exact(exact, size);
		}
	}

	complete(&worker->done);
	return 0;
}

static void buddy_zone_allocator_test_concurrent(struct kunit *test)
{
	struct buddy_zone_allocator_worker
		workers[BUDDY_ZONE_ALLOCATOR_TEST_WORKERS];
	struct task_struct *tasks[BUDDY_ZONE_ALLOCATOR_TEST_WORKERS];
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test, "concurrent allocation needs two online CPUs");

	memset(workers, 0, sizeof(workers));
	for (index = 0; index < BUDDY_ZONE_ALLOCATOR_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(buddy_zone_allocator_worker,
					   &workers[index], "buddy-zone-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < BUDDY_ZONE_ALLOCATOR_TEST_WORKERS; index++) {
		struct completion *done = &workers[index].done;

		if (!wait_for_completion_timeout(
			    done, BUDDY_ZONE_ALLOCATOR_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < BUDDY_ZONE_ALLOCATOR_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case buddy_zone_allocator_test_cases[] = {
	KUNIT_CASE(buddy_zone_allocator_test_get_free_pages),
	KUNIT_CASE(buddy_zone_allocator_test_get_zeroed_page),
	KUNIT_CASE(buddy_zone_allocator_test_exact_roundtrip),
	KUNIT_CASE(buddy_zone_allocator_test_exact_high_order),
	KUNIT_CASE(buddy_zone_allocator_test_exact_zero_size),
#ifdef CONFIG_RUST_BUDDY_ZONE_ALLOCATOR_STATE
	KUNIT_CASE(buddy_zone_allocator_test_request_normalization),
	KUNIT_CASE(buddy_zone_allocator_test_stage_order),
	KUNIT_CASE(buddy_zone_allocator_test_failure_injection),
#endif
	KUNIT_CASE(buddy_zone_allocator_test_concurrent),
	{}
};

static struct kunit_suite buddy_zone_allocator_test_suite = {
	.name = "buddy_zone_allocator_state",
	.test_cases = buddy_zone_allocator_test_cases,
};

kunit_test_suite(buddy_zone_allocator_test_suite);

MODULE_DESCRIPTION("KUnit tests for buddy and zone allocator state");
MODULE_LICENSE("GPL");
