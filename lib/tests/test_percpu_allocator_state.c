// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mm.h>
#include <linux/mmzone.h>
#include <linux/percpu-allocator-state-rust.h>
#include <linux/sched.h>
#include <linux/spinlock.h>

#include "../mm/page_alloc.h"

#define PERCPU_TEST_TIMEOUT (30 * HZ)
#define PERCPU_TEST_WORKERS 4
#define PERCPU_TEST_ITERATIONS 256
#define PERCPU_TEST_DRAIN_PAGES 512

struct percpu_test_worker {
	struct completion done;
	atomic_t errors;
};

static unsigned int percpu_test_alloc_order0(struct page **pages,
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

static void percpu_test_free_order0(struct page **pages, unsigned int count)
{
	unsigned int index;

	for (index = 0; index < count; index++)
		__free_pages(pages[index], 0);
}

static void percpu_test_free_batch(struct list_head *batch)
{
	struct page *page;
	struct page *tmp;

	list_for_each_entry_safe(page, tmp, batch, pcp_list) {
		list_del(&page->pcp_list);
		__free_pages(page, 0);
	}
}

static void percpu_test_reset(void)
{
#ifdef CONFIG_RUST_PERCPU_ALLOCATOR_STATE
	rust_percpu_allocator_state_test_reset();
#endif
}

static void percpu_expect_count(struct kunit *test, unsigned int stage,
				unsigned int minimum)
{
#ifdef CONFIG_RUST_PERCPU_ALLOCATOR_STATE
	KUNIT_EXPECT_GE(test, rust_percpu_allocator_state_test_count(stage),
			minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static int percpu_test_bulk(struct zone *zone, unsigned long count,
			    struct list_head *batch, unsigned int flags)
{
	return percpu_allocator_state_test_bulk(zone, 0, count, batch,
						MIGRATE_MOVABLE, flags);
}

static void percpu_test_policy(struct kunit *test)
{
	struct per_cpu_pages pcp;
	struct page *page;
	struct zone *zone;

	page = alloc_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, page);
	zone = page_zone(page);

	memset(&pcp, 0, sizeof(pcp));
	spin_lock_init(&pcp.lock);
	pcp.high = 128;
	pcp.high_min = 64;
	pcp.high_max = 256;
	pcp.batch = 1;
	pcp.count = 0;

	percpu_test_reset();
	KUNIT_EXPECT_TRUE(test, decay_pcp_high(zone, &pcp));
	KUNIT_EXPECT_EQ(test, 112, pcp.high);
	KUNIT_EXPECT_EQ(test, 0, pcp.count);

	pcp.high = pcp.high_min;
	KUNIT_EXPECT_FALSE(test, decay_pcp_high(zone, &pcp));
	KUNIT_EXPECT_EQ(test, pcp.high_min, pcp.high);

#ifdef CONFIG_NUMA
	drain_zone_pages(zone, &pcp);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ZONE_ENTRY, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ZONE_DONE, 1);
#endif
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_DECAY_ENTRY, 2);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_DECAY_HIGH, 2);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_DECAY_DONE, 2);

	__free_pages(page, 0);
	drain_all_pages(zone);
}

static void percpu_test_refill(struct kunit *test)
{
	LIST_HEAD(batch);
	struct page *fixture;
	struct page *page;
	struct zone *zone;
	unsigned long flags;
	int allocated;
	int cpu;

	fixture = alloc_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	zone = page_zone(fixture);
	drain_all_pages(zone);

	percpu_test_reset();
	spin_lock_irqsave(&zone->lock, flags);
	allocated = percpu_test_bulk(zone, 1, &batch, ALLOC_NOLOCK);
	spin_unlock_irqrestore(&zone->lock, flags);
	KUNIT_EXPECT_EQ(test, 0, allocated);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_BULK_ENTRY, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_BULK_EMPTY, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_BULK_DONE, 1);

	percpu_test_reset();
	allocated = percpu_test_bulk(zone, 4, &batch, ALLOC_NOLOCK);
	KUNIT_EXPECT_EQ(test, 4, allocated);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_BULK_ALLOCATE, 4);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_BULK_ADD, 4);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_BULK_DONE, 1);
	percpu_test_free_batch(&batch);

	cpu = get_cpu();
	percpu_test_reset();
	page = percpu_allocator_state_test_acquire(zone, 0, MIGRATE_MOVABLE, 0);
	put_cpu();
	if (!page) {
		KUNIT_FAIL(test, "PCP refill returned no page on CPU %d", cpu);
		__free_pages(fixture, 0);
		return;
	}

	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ALLOC_ENTRY, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ALLOC_LOCK, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ALLOC_REFILL, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ALLOC_ACCOUNT, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ALLOC_DONE, 1);
	__free_pages(page, 0);
	__free_pages(fixture, 0);
	drain_all_pages(zone);
}

static void percpu_test_cpu_drain(struct kunit *test)
{
	struct page **pages;
#ifdef CONFIG_NUMA
	struct per_cpu_pages *pcp;
	int before;
	int after;
#endif
	struct zone *zone;
	unsigned int allocated;
	int cpu;

	pages = kunit_kcalloc(test, PERCPU_TEST_DRAIN_PAGES, sizeof(*pages),
			      GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pages);
	allocated = percpu_test_alloc_order0(pages, PERCPU_TEST_DRAIN_PAGES);
	if (allocated != PERCPU_TEST_DRAIN_PAGES) {
		percpu_test_free_order0(pages, allocated);
		KUNIT_FAIL(test, "allocated %u of %u drain pages", allocated,
			   PERCPU_TEST_DRAIN_PAGES);
		return;
	}

	zone = page_zone(pages[0]);
	drain_all_pages(zone);
	cpu = get_cpu();
	percpu_test_free_order0(pages, allocated);

#ifdef CONFIG_NUMA
	pcp = per_cpu_ptr(zone->per_cpu_pageset, cpu);
	before = READ_ONCE(pcp->count);
	if (before <= 0) {
		put_cpu();
		KUNIT_FAIL(test, "no PCP pages to drain on CPU %d", cpu);
		drain_all_pages(zone);
		return;
	}

	percpu_test_reset();
	drain_zone_pages(zone, pcp);
	after = READ_ONCE(pcp->count);
	KUNIT_EXPECT_LT(test, after, before);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ZONE_ENTRY, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ZONE_DRAIN, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ZONE_DONE, 1);
#endif

	percpu_test_reset();
	percpu_allocator_state_test_drain_pages_zone(cpu, zone);
	put_cpu();

	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_CPU_DRAIN, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_CPU_ENTRY, 1);
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_CPU_DONE, 1);
	drain_all_pages(zone);
}

#ifdef CONFIG_RUST_PERCPU_ALLOCATOR_STATE
static void percpu_test_fail_next(unsigned int stage)
{
	rust_percpu_allocator_state_test_fail_next(stage);
}

static void percpu_test_failure_recovery(struct kunit *test)
{
	struct page *fixture;
	struct page *failed_page;
	struct page *page;
	struct zone *zone;
	int cpu;

	fixture = alloc_pages(GFP_KERNEL, 0);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	zone = page_zone(fixture);
	drain_all_pages(zone);
	cpu = get_cpu();

	percpu_test_reset();
	percpu_test_fail_next(RUST_PERCPU_ALLOC_STAGE_ALLOC_REFILL);
	failed_page = percpu_allocator_state_test_acquire(zone, 0,
							  MIGRATE_MOVABLE, 0);
	page = percpu_allocator_state_test_acquire(zone, 0, MIGRATE_MOVABLE, 0);
	put_cpu();
	KUNIT_EXPECT_NULL(test, failed_page);
	KUNIT_EXPECT_EQ(test, 1,
			rust_percpu_allocator_state_test_failure_count());
	if (!page) {
		KUNIT_FAIL(test, "PCP retry returned no page on CPU %d", cpu);
		__free_pages(fixture, 0);
		return;
	}
	percpu_expect_count(test, RUST_PERCPU_ALLOC_STAGE_ALLOC_DONE, 2);
	__free_pages(page, 0);
	__free_pages(fixture, 0);
	drain_all_pages(zone);
}
#endif

static int percpu_test_worker(void *data)
{
	struct percpu_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < PERCPU_TEST_ITERATIONS; iteration++) {
		struct page *page = alloc_pages(GFP_KERNEL, 0);

		if (!page) {
			atomic_inc(&worker->errors);
			break;
		}
		__free_pages(page, 0);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void percpu_test_concurrent(struct kunit *test)
{
	struct percpu_test_worker workers[PERCPU_TEST_WORKERS] = {};
	struct task_struct *tasks[PERCPU_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test, "concurrent PCP checks need two online CPUs");

	for (index = 0; index < PERCPU_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(percpu_test_worker, &workers[index],
					   "percpu-state-%u", index);
		if (IS_ERR_OR_NULL(tasks[index])) {
			unsigned int started = index;

			while (started) {
				int stop_result;

				started--;
				stop_result = kthread_stop_put(tasks[started]);
				KUNIT_EXPECT_EQ(test, 0, stop_result);
			}
			KUNIT_FAIL(test, "failed to start worker %u", index);
			return;
		}
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < PERCPU_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 PERCPU_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < PERCPU_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case percpu_allocator_state_test_cases[] = {
	KUNIT_CASE(percpu_test_policy),
	KUNIT_CASE(percpu_test_refill),
	KUNIT_CASE(percpu_test_cpu_drain),
#ifdef CONFIG_RUST_PERCPU_ALLOCATOR_STATE
	KUNIT_CASE(percpu_test_failure_recovery),
#endif
	KUNIT_CASE(percpu_test_concurrent),
	{}
};

static struct kunit_suite percpu_allocator_state_test_suite = {
	.name = "percpu_allocator_state",
	.test_cases = percpu_allocator_state_test_cases,
};

kunit_test_suite(percpu_allocator_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for per-CPU allocator state");
MODULE_LICENSE("GPL");
