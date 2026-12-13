// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/buddy-block-selection-state-rust.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/mmzone.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/string.h>

#define BUDDY_SELECTION_TEST_TIMEOUT (30 * HZ)
#define BUDDY_SELECTION_TEST_WORKERS 4
#define BUDDY_SELECTION_TEST_ITERATIONS 256

struct buddy_selection_fixture {
	struct free_area area;
	struct list_head nodes[MIGRATE_PCPTYPES];
};

struct buddy_selection_worker {
	struct completion done;
	atomic_t errors;
	struct free_area *area;
	struct free_area *order_areas;
};

struct buddy_selection_order_fixture {
	struct free_area areas[3];
	struct list_head nodes[3][MIGRATE_TYPES];
};

static void buddy_selection_init(struct buddy_selection_fixture *fixture)
{
	int migratetype;

	memset(fixture, 0, sizeof(*fixture));
	for (migratetype = 0; migratetype < MIGRATE_PCPTYPES; migratetype++)
		INIT_LIST_HEAD(&fixture->area.free_list[migratetype]);
	for (migratetype = 0; migratetype < MIGRATE_PCPTYPES; migratetype++)
		INIT_LIST_HEAD(&fixture->nodes[migratetype]);
}

static void buddy_selection_add(struct buddy_selection_fixture *fixture,
				int migratetype)
{
	fixture->area.nr_free++;
	list_add(&fixture->nodes[migratetype],
		 &fixture->area.free_list[migratetype]);
}

static void buddy_selection_remove(struct buddy_selection_fixture *fixture,
				   int migratetype)
{
	list_del_init(&fixture->nodes[migratetype]);
	fixture->area.nr_free--;
}

static void buddy_selection_test_fallback_order(struct kunit *test)
{
	struct buddy_selection_fixture fixture;
	int migratetype = -1;

	buddy_selection_init(&fixture);
	buddy_selection_add(&fixture, MIGRATE_RECLAIMABLE);
	buddy_selection_add(&fixture, MIGRATE_MOVABLE);

	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_UNMOVABLE, false,
					       &migratetype));
	KUNIT_EXPECT_EQ(test, MIGRATE_RECLAIMABLE, migratetype);

	buddy_selection_remove(&fixture, MIGRATE_RECLAIMABLE);
	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_UNMOVABLE, false,
					       &migratetype));
	KUNIT_EXPECT_EQ(test, MIGRATE_MOVABLE, migratetype);

	buddy_selection_init(&fixture);
	buddy_selection_add(&fixture, MIGRATE_RECLAIMABLE);
	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_MOVABLE, false,
					       &migratetype));
	KUNIT_EXPECT_EQ(test, MIGRATE_RECLAIMABLE, migratetype);

	buddy_selection_init(&fixture);
	buddy_selection_add(&fixture, MIGRATE_UNMOVABLE);
	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_RECLAIMABLE, false,
					       &migratetype));
	KUNIT_EXPECT_EQ(test, MIGRATE_UNMOVABLE, migratetype);
}

static void buddy_selection_test_claimable_order(struct kunit *test)
{
	struct buddy_selection_fixture fixture;
	int migratetype = -1;

	buddy_selection_init(&fixture);
	buddy_selection_add(&fixture, MIGRATE_RECLAIMABLE);

	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, MAX_PAGE_ORDER,
					       MIGRATE_UNMOVABLE, true,
					       &migratetype));
	KUNIT_EXPECT_EQ(test, MIGRATE_RECLAIMABLE, migratetype);

	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, MAX_PAGE_ORDER,
					       MIGRATE_UNMOVABLE, true, NULL));
}

static void buddy_selection_test_empty_area(struct kunit *test)
{
	struct buddy_selection_fixture fixture;
	int migratetype = -1;

	buddy_selection_init(&fixture);
	KUNIT_EXPECT_EQ(test, FALLBACK_EMPTY,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_UNMOVABLE, false,
					       &migratetype));

	fixture.area.nr_free = 1;
	KUNIT_EXPECT_EQ(test, FALLBACK_EMPTY,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_MOVABLE, false,
					       &migratetype));
	KUNIT_EXPECT_EQ(test, -1, migratetype);
}

#ifdef CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE
static void buddy_selection_test_policy(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_buddy_block_selection_test_should_claim(
					 0, MIGRATE_MOVABLE, 10, false));
	KUNIT_EXPECT_TRUE(test, rust_buddy_block_selection_test_should_claim(
					5, MIGRATE_MOVABLE, 10, false));
	KUNIT_EXPECT_TRUE(test, rust_buddy_block_selection_test_should_claim(
					10, MIGRATE_MOVABLE, 10, false));
	KUNIT_EXPECT_TRUE(test, rust_buddy_block_selection_test_should_claim(
					0, MIGRATE_UNMOVABLE, 10, false));
	KUNIT_EXPECT_TRUE(test, rust_buddy_block_selection_test_should_claim(
					0, MIGRATE_RECLAIMABLE, 10, false));
	KUNIT_EXPECT_TRUE(test, rust_buddy_block_selection_test_should_claim(
					0, MIGRATE_MOVABLE, 10, true));
}

static void
buddy_selection_order_init(struct buddy_selection_order_fixture *fixture)
{
	unsigned int order;
	int migratetype;

	memset(fixture, 0, sizeof(*fixture));
	for (order = 0; order < ARRAY_SIZE(fixture->areas); order++)
		for (migratetype = 0; migratetype < MIGRATE_TYPES;
		     migratetype++)
			INIT_LIST_HEAD(
				&fixture->areas[order].free_list[migratetype]);
}

static void
buddy_selection_order_add(struct buddy_selection_order_fixture *fixture,
			  unsigned int order, int migratetype)
{
	fixture->areas[order].nr_free++;
	list_add(&fixture->nodes[order][migratetype],
		 &fixture->areas[order].free_list[migratetype]);
}

static void buddy_selection_test_order_search(struct kunit *test)
{
	struct buddy_selection_order_fixture fixture;

	buddy_selection_order_init(&fixture);
	KUNIT_EXPECT_EQ(test, -1,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_UNMOVABLE));

	buddy_selection_order_add(&fixture, 2, MIGRATE_UNMOVABLE);
	KUNIT_EXPECT_EQ(test, 2,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_UNMOVABLE));
	KUNIT_EXPECT_EQ(test, -1,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 3, ARRAY_SIZE(fixture.areas),
				MIGRATE_UNMOVABLE));

	buddy_selection_order_add(&fixture, 1, MIGRATE_UNMOVABLE);
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_UNMOVABLE));

	buddy_selection_order_add(&fixture, 2, MIGRATE_HIGHATOMIC);
	KUNIT_EXPECT_EQ(test, 2,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_HIGHATOMIC));
#ifdef CONFIG_CMA
	buddy_selection_order_add(&fixture, 1, MIGRATE_CMA);
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_CMA));
#endif
	KUNIT_EXPECT_EQ(test, -1,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_TYPES));
	KUNIT_EXPECT_EQ(test, -1,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				-1));
}

static void buddy_selection_test_order_failure(struct kunit *test)
{
	struct buddy_selection_order_fixture fixture;

	buddy_selection_order_init(&fixture);
	buddy_selection_order_add(&fixture, 2, MIGRATE_UNMOVABLE);

	rust_buddy_block_selection_test_reset();
	rust_buddy_block_selection_test_fail_next(
		RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_SEARCH);
	KUNIT_EXPECT_EQ(test, -1,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_UNMOVABLE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_block_selection_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_block_selection_test_count(
				RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_SEARCH));
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_block_selection_test_count(
				RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_EMPTY));

	KUNIT_EXPECT_EQ(test, 2,
			rust_buddy_block_selection_test_find_order(
				fixture.areas, 0, ARRAY_SIZE(fixture.areas),
				MIGRATE_UNMOVABLE));
	KUNIT_EXPECT_EQ(test, 4,
			rust_buddy_block_selection_test_count(
				RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_SEARCH));
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_block_selection_test_count(
				RUST_BUDDY_BLOCK_SELECTION_STAGE_ORDER_FOUND));
}

static void buddy_selection_test_failure_injection(struct kunit *test)
{
	struct buddy_selection_fixture fixture;
	int migratetype = -1;

	buddy_selection_init(&fixture);
	buddy_selection_add(&fixture, MIGRATE_RECLAIMABLE);
	rust_buddy_block_selection_test_reset();

	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_UNMOVABLE, false,
					       &migratetype));

	rust_buddy_block_selection_test_fail_next(
		RUST_BUDDY_BLOCK_SELECTION_STAGE_CLAIM_POLICY);
	KUNIT_EXPECT_EQ(test, FALLBACK_NOCLAIM,
			find_suitable_fallback(&fixture.area, MAX_PAGE_ORDER,
					       MIGRATE_UNMOVABLE, true,
					       &migratetype));

	rust_buddy_block_selection_test_fail_next(
		RUST_BUDDY_BLOCK_SELECTION_STAGE_AREA_EMPTY);
	KUNIT_EXPECT_EQ(test, FALLBACK_EMPTY,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_UNMOVABLE, false,
					       &migratetype));

	rust_buddy_block_selection_test_fail_next(
		RUST_BUDDY_BLOCK_SELECTION_STAGE_FALLBACK_SEARCH);
	KUNIT_EXPECT_EQ(test, FALLBACK_EMPTY,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_UNMOVABLE, false,
					       &migratetype));

	KUNIT_EXPECT_EQ(test, FALLBACK_FOUND,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_UNMOVABLE, false,
					       &migratetype));
	KUNIT_EXPECT_EQ(test, 3,
			rust_buddy_block_selection_test_failure_count());
	KUNIT_EXPECT_EQ(test, 5,
			rust_buddy_block_selection_test_count(
				RUST_BUDDY_BLOCK_SELECTION_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_buddy_block_selection_test_count(
				RUST_BUDDY_BLOCK_SELECTION_STAGE_CLAIM_POLICY));
	KUNIT_EXPECT_EQ(test, 4,
			rust_buddy_block_selection_test_count(
				RUST_BUDDY_BLOCK_SELECTION_STAGE_AREA_EMPTY));
	KUNIT_EXPECT_EQ(
		test, 3,
		rust_buddy_block_selection_test_count(
			RUST_BUDDY_BLOCK_SELECTION_STAGE_FALLBACK_SEARCH));
}

#endif

static void buddy_selection_test_invalid(struct kunit *test)
{
	struct buddy_selection_fixture fixture;
	int migratetype = -1;

	buddy_selection_init(&fixture);
	fixture.area.nr_free = 1;
	KUNIT_EXPECT_EQ(test, FALLBACK_EMPTY,
			find_suitable_fallback(NULL, 0, MIGRATE_UNMOVABLE,
					       false, &migratetype));
	KUNIT_EXPECT_EQ(test, FALLBACK_EMPTY,
			find_suitable_fallback(&fixture.area, 0,
					       MIGRATE_PCPTYPES, false,
					       &migratetype));
}

static int buddy_selection_worker(void *data)
{
	struct buddy_selection_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < BUDDY_SELECTION_TEST_ITERATIONS;
	     iteration++) {
		int migratetype = -1;
		int result;

		result = find_suitable_fallback(worker->area, 0,
						MIGRATE_UNMOVABLE, false,
						&migratetype);
		if (result != FALLBACK_FOUND ||
		    migratetype != MIGRATE_RECLAIMABLE)
			atomic_inc(&worker->errors);
#ifdef CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE
		result = rust_buddy_block_selection_test_find_order(
			worker->order_areas, 0, 3, MIGRATE_UNMOVABLE);
		if (result != 1)
			atomic_inc(&worker->errors);
#endif
	}

	complete(&worker->done);
	return 0;
}

static void buddy_selection_test_concurrent(struct kunit *test)
{
	struct buddy_selection_worker workers[BUDDY_SELECTION_TEST_WORKERS];
	struct task_struct *tasks[BUDDY_SELECTION_TEST_WORKERS];
	struct buddy_selection_fixture fixture;
#ifdef CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE
	struct buddy_selection_order_fixture order_fixture;
#endif
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent fallback checks need two online CPUs");

	buddy_selection_init(&fixture);
	buddy_selection_add(&fixture, MIGRATE_RECLAIMABLE);
#ifdef CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE
	buddy_selection_order_init(&order_fixture);
	buddy_selection_order_add(&order_fixture, 1, MIGRATE_UNMOVABLE);
#endif
	memset(workers, 0, sizeof(workers));
	for (index = 0; index < BUDDY_SELECTION_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].area = &fixture.area;
#ifdef CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE
		workers[index].order_areas = order_fixture.areas;
#endif
		tasks[index] = kthread_run(buddy_selection_worker,
					   &workers[index], "buddy-select-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < BUDDY_SELECTION_TEST_WORKERS; index++) {
		struct completion *done = &workers[index].done;

		if (!wait_for_completion_timeout(done,
						 BUDDY_SELECTION_TEST_TIMEOUT))
			timed_out = true;
	}

	for (index = 0; index < BUDDY_SELECTION_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

static struct kunit_case buddy_selection_test_cases[] = {
	KUNIT_CASE(buddy_selection_test_fallback_order),
	KUNIT_CASE(buddy_selection_test_claimable_order),
	KUNIT_CASE(buddy_selection_test_empty_area),
#ifdef CONFIG_RUST_BUDDY_BLOCK_SELECTION_STATE
	KUNIT_CASE(buddy_selection_test_policy),
	KUNIT_CASE(buddy_selection_test_order_search),
	KUNIT_CASE(buddy_selection_test_order_failure),
	KUNIT_CASE(buddy_selection_test_failure_injection),
#endif
	KUNIT_CASE(buddy_selection_test_invalid),
	KUNIT_CASE(buddy_selection_test_concurrent),
	{}
};

static struct kunit_suite buddy_selection_test_suite = {
	.name = "buddy_block_selection_state",
	.test_cases = buddy_selection_test_cases,
};

kunit_test_suite(buddy_selection_test_suite);

MODULE_DESCRIPTION("KUnit tests for buddy block selection state");
MODULE_LICENSE("GPL");
