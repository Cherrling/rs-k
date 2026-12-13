// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mmzone.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/string.h>
#include <linux/zone-watermark-state-rust.h>

#define ZONE_WATERMARK_TEST_TIMEOUT (30 * HZ)
#define ZONE_WATERMARK_TEST_WORKERS 4
#define ZONE_WATERMARK_TEST_ITERATIONS 256

struct zone_watermark_worker {
	struct completion done;
	atomic_t errors;
	struct zone *zone;
};

static struct zone *zone_watermark_test_zone(struct kunit *test)
{
	struct zone *zone;

	zone = kunit_kzalloc(test, sizeof(*zone), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, zone);

	return zone;
}

static void zone_watermark_test_init(struct zone *zone)
{
	unsigned int order;
	int migratetype;

	memset(zone, 0, sizeof(*zone));
	for (order = 0; order < NR_PAGE_ORDERS; order++) {
		for (migratetype = 0; migratetype < MIGRATE_TYPES;
		     migratetype++)
			INIT_LIST_HEAD(
				&zone->free_area[order].free_list[migratetype]);
	}
}

static void zone_watermark_test_set_free(struct zone *zone,
					 unsigned long free_pages,
					 unsigned long cma_pages)
{
	atomic_long_set(&zone->vm_stat[NR_FREE_PAGES], free_pages);
#ifdef CONFIG_CMA
	atomic_long_set(&zone->vm_stat[NR_FREE_CMA_PAGES], cma_pages);
#else
	(void)cma_pages;
#endif
}

static void zone_watermark_test_add_area(struct zone *zone,
					 struct list_head *node,
					 unsigned int order, int migratetype)
{
	struct free_area *area = &zone->free_area[order];

	area->nr_free = 1;
	list_add(node, &area->free_list[migratetype]);
}

static void zone_watermark_test_boundary(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);

	zone_watermark_test_init(zone);
	KUNIT_EXPECT_TRUE(test, __zone_watermark_ok(zone, 0, 50, 0, 0, 51));
	KUNIT_EXPECT_FALSE(test, __zone_watermark_ok(zone, 0, 50, 0, 0, 50));

	zone->lowmem_reserve[0] = 51;
	KUNIT_EXPECT_FALSE(test, __zone_watermark_ok(zone, 0, 50, 0, 0, 101));
	KUNIT_EXPECT_TRUE(test, __zone_watermark_ok(zone, 0, 49, 0, 0, 101));
}

static void zone_watermark_test_reserve_order(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);
	unsigned int flags;

	zone_watermark_test_init(zone);

	flags = RUST_ZONE_WATERMARK_ALLOC_MIN_RESERVE;
	KUNIT_EXPECT_TRUE(test,
			  __zone_watermark_ok(zone, 0, 100, 0, flags, 51));
	KUNIT_EXPECT_FALSE(test,
			   __zone_watermark_ok(zone, 0, 100, 0, flags, 50));

	flags |= RUST_ZONE_WATERMARK_ALLOC_NON_BLOCK;
	KUNIT_EXPECT_TRUE(test,
			  __zone_watermark_ok(zone, 0, 100, 0, flags, 39));
	KUNIT_EXPECT_FALSE(test,
			   __zone_watermark_ok(zone, 0, 100, 0, flags, 38));

	KUNIT_EXPECT_TRUE(
		test, __zone_watermark_ok(zone, 0, 100, 0,
					  RUST_ZONE_WATERMARK_ALLOC_OOM, 51));
	KUNIT_EXPECT_TRUE(
		test,
		__zone_watermark_ok(zone, 0, 100, 0,
				    flags | RUST_ZONE_WATERMARK_ALLOC_OOM, 20));
	KUNIT_EXPECT_FALSE(
		test,
		__zone_watermark_ok(zone, 0, 100, 0,
				    flags | RUST_ZONE_WATERMARK_ALLOC_OOM, 19));
}

static void zone_watermark_test_suitable_order(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);
	struct list_head node;

	zone_watermark_test_init(zone);
	INIT_LIST_HEAD(&node);
	zone_watermark_test_set_free(zone, 1024, 0);

	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 1, 100, 0, 0));
	zone_watermark_test_add_area(zone, &node, 0, MIGRATE_UNMOVABLE);
	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 1, 100, 0, 0));
	list_del(&node);
	zone->free_area[0].nr_free = 0;

	zone_watermark_test_add_area(zone, &node, 1, MIGRATE_MOVABLE);
	KUNIT_EXPECT_TRUE(test, zone_watermark_ok(zone, 1, 100, 0, 0));
	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 2, 100, 0, 0));
	list_del(&node);
}

static void zone_watermark_test_reservoirs(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);
	struct list_head node;

	zone_watermark_test_init(zone);
	INIT_LIST_HEAD(&node);
	zone_watermark_test_set_free(zone, 200, 0);
	zone->nr_free_highatomic = 150;

	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 0, 100, 0, 0));
	KUNIT_EXPECT_TRUE(
		test, zone_watermark_ok(zone, 0, 100, 0,
					RUST_ZONE_WATERMARK_ALLOC_HIGHATOMIC));

	zone_watermark_test_set_free(zone, 1024, 0);
	zone_watermark_test_add_area(zone, &node, 2, MIGRATE_HIGHATOMIC);
	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 2, 100, 0, 0));
	KUNIT_EXPECT_TRUE(
		test, zone_watermark_ok(zone, 2, 100, 0,
					RUST_ZONE_WATERMARK_ALLOC_HIGHATOMIC));
	KUNIT_EXPECT_TRUE(test,
			  zone_watermark_ok(zone, 2, 100, 0,
					    RUST_ZONE_WATERMARK_ALLOC_OOM));
	list_del(&node);
	zone->free_area[2].nr_free = 0;

#ifdef CONFIG_CMA
	zone_watermark_test_add_area(zone, &node, 3, MIGRATE_CMA);
	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 3, 100, 0, 0));
	KUNIT_EXPECT_TRUE(test,
			  zone_watermark_ok(zone, 3, 100, 0,
					    RUST_ZONE_WATERMARK_ALLOC_CMA));
	list_del(&node);
	zone->free_area[3].nr_free = 0;

	zone->nr_free_highatomic = 0;
	zone_watermark_test_set_free(zone, 200, 150);
	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 0, 100, 0, 0));
	KUNIT_EXPECT_TRUE(test,
			  zone_watermark_ok(zone, 0, 100, 0,
					    RUST_ZONE_WATERMARK_ALLOC_CMA));
#endif
}

static void zone_watermark_test_fast_clamp(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);

	zone_watermark_test_init(zone);
	zone_watermark_test_set_free(zone, 100, 0);
	zone->nr_free_highatomic = 150;
	KUNIT_EXPECT_FALSE(test, zone_watermark_fast_for_test(zone, 0, 0, 0, 0,
							      GFP_KERNEL));

	zone_watermark_test_set_free(zone, 200, 0);
	KUNIT_EXPECT_TRUE(test, zone_watermark_fast_for_test(zone, 0, 40, 0, 0,
							     GFP_KERNEL));
	KUNIT_EXPECT_FALSE(test, zone_watermark_fast_for_test(zone, 0, 50, 0, 0,
							      GFP_KERNEL));

	zone->nr_free_highatomic = 0;
	zone_watermark_test_set_free(zone, 90, 0);
	KUNIT_EXPECT_TRUE(test, zone_watermark_fast_for_test(
					zone, 0, 100, 0,
					RUST_ZONE_WATERMARK_ALLOC_MIN_RESERVE,
					GFP_KERNEL));
}

static void zone_watermark_test_boost(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);
	unsigned int flags = RUST_ZONE_WATERMARK_ALLOC_MIN_RESERVE |
			     RUST_ZONE_WATERMARK_ALLOC_WMARK_MIN;

	zone_watermark_test_init(zone);
	zone_watermark_test_set_free(zone, 50, 0);
	zone->_watermark[WMARK_MIN] = 10;

	KUNIT_EXPECT_FALSE(test, zone_watermark_fast_for_test(
					 zone, 0, 200, 0, flags, GFP_KERNEL));
	zone->watermark_boost = 1;
	KUNIT_EXPECT_TRUE(test, zone_watermark_fast_for_test(
					zone, 0, 200, 0, flags, GFP_KERNEL));
}

static void zone_watermark_test_invalid(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);

	zone_watermark_test_init(zone);
	KUNIT_EXPECT_FALSE(test, __zone_watermark_ok(zone, NR_PAGE_ORDERS, 0, 0,
						     0, 1024));
	KUNIT_EXPECT_FALSE(test, __zone_watermark_ok(zone, 0, 0, -1, 0, 1024));
	KUNIT_EXPECT_FALSE(test, __zone_watermark_ok(zone, 0, 0, MAX_NR_ZONES,
						     0, 1024));
}

#ifdef CONFIG_RUST_ZONE_WATERMARK_STATE
static void zone_watermark_test_failure_injection(struct kunit *test)
{
	struct zone *zone = zone_watermark_test_zone(test);
	unsigned int stage = RUST_ZONE_WATERMARK_STAGE_BASE_CHECK;

	zone_watermark_test_init(zone);
	zone_watermark_test_set_free(zone, 1024, 0);
	rust_zone_watermark_state_test_reset();

	KUNIT_EXPECT_TRUE(test, zone_watermark_ok(zone, 0, 100, 0, 0));
	KUNIT_EXPECT_EQ(test, 1,
			rust_zone_watermark_state_test_count(
				RUST_ZONE_WATERMARK_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_zone_watermark_state_test_count(
				RUST_ZONE_WATERMARK_STAGE_BASE_CHECK));
	KUNIT_EXPECT_EQ(test, 1,
			rust_zone_watermark_state_test_count(
				RUST_ZONE_WATERMARK_STAGE_ORDER_ZERO));

	rust_zone_watermark_state_test_fail_next(stage);
	KUNIT_EXPECT_FALSE(test, zone_watermark_ok(zone, 0, 100, 0, 0));
	KUNIT_EXPECT_EQ(test, 1,
			rust_zone_watermark_state_test_failure_count());
	KUNIT_EXPECT_TRUE(test, zone_watermark_ok(zone, 0, 100, 0, 0));
}
#endif

static int zone_watermark_worker(void *data)
{
	struct zone_watermark_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < ZONE_WATERMARK_TEST_ITERATIONS;
	     iteration++) {
		if (!__zone_watermark_ok(worker->zone, 0, 50, 0, 0, 100) ||
		    !zone_watermark_ok(worker->zone, 0, 50, 0, 0) ||
		    zone_watermark_fast_for_test(worker->zone, 0, 50, 0, 0,
						 GFP_KERNEL) == false ||
		    __zone_watermark_ok(worker->zone, 0, 100, 0, 0, 100))
			atomic_inc(&worker->errors);
	}

	complete(&worker->done);
	return 0;
}

static void zone_watermark_test_concurrent(struct kunit *test)
{
	struct zone_watermark_worker workers[ZONE_WATERMARK_TEST_WORKERS];
	struct task_struct *tasks[ZONE_WATERMARK_TEST_WORKERS];
	struct zone *zone = zone_watermark_test_zone(test);
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent watermark checks need two online CPUs");

	zone_watermark_test_init(zone);
	zone_watermark_test_set_free(zone, 100, 0);
	memset(workers, 0, sizeof(workers));
	for (index = 0; index < ZONE_WATERMARK_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].zone = zone;
		tasks[index] = kthread_run(zone_watermark_worker,
					   &workers[index], "zone-wmark-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ZONE_WATERMARK_TEST_WORKERS; index++) {
		struct completion *done = &workers[index].done;

		if (!wait_for_completion_timeout(done,
						 ZONE_WATERMARK_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < ZONE_WATERMARK_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case zone_watermark_test_cases[] = {
	KUNIT_CASE(zone_watermark_test_boundary),
	KUNIT_CASE(zone_watermark_test_reserve_order),
	KUNIT_CASE(zone_watermark_test_suitable_order),
	KUNIT_CASE(zone_watermark_test_reservoirs),
	KUNIT_CASE(zone_watermark_test_fast_clamp),
	KUNIT_CASE(zone_watermark_test_boost),
	KUNIT_CASE(zone_watermark_test_invalid),
#ifdef CONFIG_RUST_ZONE_WATERMARK_STATE
	KUNIT_CASE(zone_watermark_test_failure_injection),
#endif
	KUNIT_CASE(zone_watermark_test_concurrent),
	{}
};

static struct kunit_suite zone_watermark_test_suite = {
	.name = "zone_watermark_state",
	.test_cases = zone_watermark_test_cases,
};

kunit_test_suite(zone_watermark_test_suite);

MODULE_DESCRIPTION("KUnit tests for zone watermark state");
MODULE_LICENSE("GPL");
