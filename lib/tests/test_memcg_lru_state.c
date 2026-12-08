// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/limits.h>
#include <linux/memcg-lru-state-rust.h>
#include <linux/memcontrol.h>
#include <linux/sched.h>
#include <linux/workqueue.h>

#define MEMCG_LRU_TEST_WORKERS 4U
#define MEMCG_LRU_TEST_LOOPS 256U
#define MEMCG_LRU_TEST_TIMEOUT_MS 30000U

struct memcg_lru_worker {
	struct work_struct work;
	struct completion done;
	struct lruvec *lruvec;
	atomic_t errors;
};

static void memcg_lru_free_action(void *data)
{
	rust_memcg_lru_test_lruvec_free(data);
}

static struct lruvec *memcg_lru_alloc(struct kunit *test)
{
	struct lruvec *lruvec = rust_memcg_lru_test_lruvec_alloc();

	KUNIT_ASSERT_NOT_NULL(test, lruvec);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, memcg_lru_free_action, lruvec));
	return lruvec;
}

static void memcg_lru_reset(void)
{
#ifdef CONFIG_RUST_MEMCG_LRU_STATE
	rust_memcg_lru_state_test_reset();
#endif
}

static void memcg_lru_expect_count(struct kunit *test, unsigned int stage,
				   unsigned int minimum)
{
#ifdef CONFIG_RUST_MEMCG_LRU_STATE
	KUNIT_EXPECT_GE(test, rust_memcg_lru_state_test_count(stage), minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static void memcg_lru_test_read_state(struct kunit *test)
{
	struct lruvec *lruvec = memcg_lru_alloc(test);

	memcg_lru_reset();
	rust_memcg_lru_test_set_stats(lruvec, NR_LRU_BASE, 42, 24);
	KUNIT_EXPECT_EQ(test, 42, lruvec_page_state(lruvec, NR_LRU_BASE));
	KUNIT_EXPECT_EQ(test, 42,
			lruvec_page_state_monotonic(lruvec, NR_LRU_BASE));
	KUNIT_EXPECT_EQ(test, 24, lruvec_page_state_local(lruvec, NR_LRU_BASE));

	rust_memcg_lru_test_set_stats(lruvec, NR_LRU_BASE, -7, -9);
	KUNIT_EXPECT_EQ(test, 0, lruvec_page_state(lruvec, NR_LRU_BASE));
#ifdef CONFIG_SMP
	KUNIT_EXPECT_EQ(test, (unsigned long)-7,
			lruvec_page_state_monotonic(lruvec, NR_LRU_BASE));
	KUNIT_EXPECT_EQ(test, 0, lruvec_page_state_local(lruvec, NR_LRU_BASE));
#else
	KUNIT_EXPECT_EQ(test, (unsigned long)-7,
			lruvec_page_state(lruvec, NR_LRU_BASE));
	KUNIT_EXPECT_EQ(test, (unsigned long)-9,
			lruvec_page_state_local(lruvec, NR_LRU_BASE));
#endif
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_READ, 6);
}

static void memcg_lru_test_lru_size(struct kunit *test)
{
	struct lruvec *lruvec = memcg_lru_alloc(test);
	enum lru_list lru = LRU_INACTIVE_ANON;
	int zid = ZONE_NORMAL;

	memcg_lru_reset();
	rust_memcg_lru_test_set_zone_size(lruvec, lru, zid, 10);
	mem_cgroup_update_lru_size(lruvec, lru, zid, 5);
	KUNIT_EXPECT_EQ(test, 15,
			rust_memcg_lru_test_zone_size(lruvec, lru, zid));
	mem_cgroup_update_lru_size(lruvec, lru, zid, -7);
	KUNIT_EXPECT_EQ(test, 8,
			rust_memcg_lru_test_zone_size(lruvec, lru, zid));
	mem_cgroup_update_lru_size(lruvec, lru, zid, 0);
	KUNIT_EXPECT_EQ(test, 8,
			rust_memcg_lru_test_zone_size(lruvec, lru, zid));
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_LRU_SIZE, 3);
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_LRU_SIZE_CHECK, 3);
}

static void memcg_lru_test_update(struct kunit *test)
{
	struct lruvec *lruvec;
	enum node_stat_item idx = NR_LRU_BASE + LRU_UNEVICTABLE;
	unsigned long before;
	unsigned long after;

	lruvec = rust_memcg_lru_test_root_lruvec(first_online_node);
	KUNIT_ASSERT_NOT_NULL(test, lruvec);

	memcg_lru_reset();
	rust_memcg_lru_test_flush_root();
	before = lruvec_page_state_local(lruvec, idx);

	mod_memcg_lruvec_state(lruvec, idx, 128);
	rust_memcg_lru_test_flush_root();
	after = lruvec_page_state_local(lruvec, idx);
	KUNIT_EXPECT_EQ(test, before + 128, after);

	mod_memcg_lruvec_state(lruvec, idx, -128);
	rust_memcg_lru_test_flush_root();
	KUNIT_EXPECT_EQ(test, before, lruvec_page_state_local(lruvec, idx));
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_WRITE, 2);
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_WRITE_RSTAT, 2);
}

static void memcg_lru_worker(struct work_struct *work)
{
	struct memcg_lru_worker *worker =
		container_of(work, struct memcg_lru_worker, work);
	enum node_stat_item idx = NR_LRU_BASE + LRU_UNEVICTABLE;
	unsigned int index;

	for (index = 0; index < MEMCG_LRU_TEST_LOOPS; index++) {
		if (!worker->lruvec) {
			atomic_inc(&worker->errors);
			break;
		}

		mod_memcg_lruvec_state(worker->lruvec, idx, 1);
		mod_memcg_lruvec_state(worker->lruvec, idx, -1);
	}

	complete(&worker->done);
}

static void memcg_lru_test_concurrent(struct kunit *test)
{
	struct memcg_lru_worker workers[MEMCG_LRU_TEST_WORKERS] = {};
	struct lruvec *lruvec;
	enum node_stat_item idx = NR_LRU_BASE + LRU_UNEVICTABLE;
	unsigned long before;
	unsigned long timeout;
	unsigned int index;

	if (num_online_cpus() < 2)
		kunit_skip(test, "concurrent LRU checks need two online CPUs");

	lruvec = rust_memcg_lru_test_root_lruvec(first_online_node);
	KUNIT_ASSERT_NOT_NULL(test, lruvec);
	memcg_lru_reset();
	rust_memcg_lru_test_flush_root();
	before = lruvec_page_state_local(lruvec, idx);

	timeout = msecs_to_jiffies(MEMCG_LRU_TEST_TIMEOUT_MS);
	for (index = 0; index < MEMCG_LRU_TEST_WORKERS; index++) {
		workers[index].lruvec = lruvec;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, memcg_lru_worker);
		KUNIT_ASSERT_TRUE(test, queue_work(system_dfl_wq,
						   &workers[index].work));
	}

	for (index = 0; index < MEMCG_LRU_TEST_WORKERS; index++) {
		unsigned long remaining;

		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		if (!remaining)
			flush_work(&workers[index].work);
		KUNIT_EXPECT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}

	rust_memcg_lru_test_flush_root();
	KUNIT_EXPECT_EQ(test, before, lruvec_page_state_local(lruvec, idx));
}

#ifdef CONFIG_RUST_MEMCG_LRU_STATE
static void memcg_lru_test_failure_recovery(struct kunit *test)
{
	struct lruvec *lruvec = memcg_lru_alloc(test);
	enum lru_list lru = LRU_INACTIVE_ANON;
	int zid = ZONE_NORMAL;

	memcg_lru_reset();
	rust_memcg_lru_test_set_stats(lruvec, NR_LRU_BASE, 42, 42);
	rust_memcg_lru_state_test_fail_next(RUST_MEMCG_LRU_STAGE_READ);
	KUNIT_EXPECT_EQ(test, 0, lruvec_page_state(lruvec, NR_LRU_BASE));
	KUNIT_EXPECT_EQ(test, 1, rust_memcg_lru_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 42, lruvec_page_state(lruvec, NR_LRU_BASE));

	rust_memcg_lru_test_set_zone_size(lruvec, lru, zid, 10);
	rust_memcg_lru_state_test_fail_next(RUST_MEMCG_LRU_STAGE_LRU_SIZE);
	mem_cgroup_update_lru_size(lruvec, lru, zid, 5);
	KUNIT_EXPECT_EQ(test, 10,
			rust_memcg_lru_test_zone_size(lruvec, lru, zid));
	KUNIT_EXPECT_EQ(test, 2, rust_memcg_lru_state_test_failure_count());
	mem_cgroup_update_lru_size(lruvec, lru, zid, 5);
	KUNIT_EXPECT_EQ(test, 15,
			rust_memcg_lru_test_zone_size(lruvec, lru, zid));
	KUNIT_EXPECT_EQ(test, 1,
			rust_memcg_lru_test_normalize(NR_KERNEL_STACK_KB, 1));
	KUNIT_EXPECT_EQ(test, -1,
			rust_memcg_lru_test_normalize(NR_KERNEL_STACK_KB, -1));
	KUNIT_EXPECT_EQ(test, 2,
			rust_memcg_lru_test_normalize(NR_SLAB_RECLAIMABLE_B,
						      2 * PAGE_SIZE));
}

static void memcg_lru_test_reparent_pair(struct kunit *test)
{
	struct lruvec *child = memcg_lru_alloc(test);
	struct lruvec *parent = memcg_lru_alloc(test);

	memcg_lru_reset();
	rust_memcg_lru_test_set_stats(child, NR_LRU_BASE, 0, 123);
	rust_memcg_lru_test_set_stats(parent, NR_LRU_BASE, 0, 7);
	rust_memcg_lru_test_reparent_pair(child, parent, NR_LRU_BASE);

	KUNIT_EXPECT_EQ(test, 0, lruvec_page_state_local(child, NR_LRU_BASE));
	KUNIT_EXPECT_EQ(test, 130,
			lruvec_page_state_local(parent, NR_LRU_BASE));
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_REPARENT_STATE, 1);
}

#ifdef CONFIG_LRU_GEN
static void memcg_lru_test_mglru_reparent(struct kunit *test)
{
	struct lruvec *child = memcg_lru_alloc(test);
	struct lruvec *parent = memcg_lru_alloc(test);
	enum lru_list child_lru = LRU_INACTIVE_ANON;
	enum lru_list parent_lru = LRU_ACTIVE_ANON;
	struct list_head marker = LIST_HEAD_INIT(marker);
	int zid = ZONE_NORMAL;

	memcg_lru_reset();
	rust_memcg_lru_test_lrugen(child, 5, 2, 2);
	rust_memcg_lru_test_lrugen(parent, 6, 3, 3);
	rust_memcg_lru_test_set_gen_pages(child, 2, 0, zid, 10);
	rust_memcg_lru_test_set_gen_pages(parent, 2, 0, zid, 5);
	rust_memcg_lru_test_set_active_size(child, child_lru, zid, 10);
	rust_memcg_lru_test_set_active_size(parent, parent_lru, zid, 0);
	rust_memcg_lru_test_add_marker(child, 2, 0, zid, &marker);

	rust_memcg_lru_test_reparent_generation(child, parent, zid, 0);
	KUNIT_EXPECT_EQ(test, 0,
			rust_memcg_lru_test_gen_pages(child, 2, 0, zid));
	KUNIT_EXPECT_EQ(test, 15,
			rust_memcg_lru_test_gen_pages(parent, 2, 0, zid));
	KUNIT_EXPECT_EQ(test, 0,
			rust_memcg_lru_test_active_size(child, child_lru, zid));
	KUNIT_EXPECT_EQ(test, 10,
			rust_memcg_lru_test_active_size(parent, parent_lru,
							zid));
	KUNIT_EXPECT_TRUE(test, rust_memcg_lru_test_marker_moved(parent, 2, 0,
								 zid, &marker));
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_MGLRU_GENERATION, 1);
}

static void memcg_lru_test_mglru_release(struct kunit *test)
{
	struct lruvec *lruvec = memcg_lru_alloc(test);
	struct pglist_data *pgdat;
	int before;

	pgdat = kunit_kzalloc(test, sizeof(*pgdat), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pgdat);

	memcg_lru_reset();
	rust_memcg_lru_test_release_init(pgdat, lruvec);
	before = rust_memcg_lru_test_seq(pgdat);
	rust_memcg_lru_test_release_one(pgdat, lruvec);

	KUNIT_EXPECT_TRUE(test, rust_memcg_lru_test_unhashed(lruvec));
	KUNIT_EXPECT_EQ(test, 0, rust_memcg_lru_test_release_count(pgdat, 1));
	KUNIT_EXPECT_EQ(test, before + 1, rust_memcg_lru_test_seq(pgdat));
	memcg_lru_expect_count(test, RUST_MEMCG_LRU_STAGE_MGLRU_RELEASE, 1);
}
#endif
#endif

static struct kunit_case memcg_lru_state_test_cases[] = {
	KUNIT_CASE(memcg_lru_test_read_state),
	KUNIT_CASE(memcg_lru_test_lru_size),
	KUNIT_CASE(memcg_lru_test_update),
#ifdef CONFIG_RUST_MEMCG_LRU_STATE
	KUNIT_CASE(memcg_lru_test_failure_recovery),
	KUNIT_CASE(memcg_lru_test_reparent_pair),
#ifdef CONFIG_LRU_GEN
	KUNIT_CASE(memcg_lru_test_mglru_reparent),
	KUNIT_CASE(memcg_lru_test_mglru_release),
#endif
#endif
	KUNIT_CASE(memcg_lru_test_concurrent),
	{}
};

static struct kunit_suite memcg_lru_state_test_suite = {
	.name = "memcg_lru_state",
	.test_cases = memcg_lru_state_test_cases,
};

kunit_test_suite(memcg_lru_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for memory-cgroup LRU state");
MODULE_LICENSE("GPL");
