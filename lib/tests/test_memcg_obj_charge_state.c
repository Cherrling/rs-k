// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/limits.h>
#include <linux/memcg-obj-charge-state-rust.h>
#include <linux/memcontrol.h>
#include <linux/sched.h>
#include <linux/workqueue.h>

#define MEMCG_CHARGE_TEST_SIZE 5000U
#define MEMCG_CHARGE_TEST_WORKERS 4U
#define MEMCG_CHARGE_TEST_LOOPS 128U
#define MEMCG_CHARGE_TEST_TIMEOUT_MS 30000U

struct memcg_charge_worker {
	struct work_struct work;
	struct completion done;
	struct obj_cgroup *objcg;
	atomic_t errors;
};

static void memcg_charge_reset(void)
{
#ifdef CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE
	rust_memcg_obj_charge_state_test_reset();
#endif
}

static void memcg_charge_expect_count(struct kunit *test, unsigned int stage,
				      unsigned int minimum)
{
#ifdef CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE
	KUNIT_EXPECT_GE(test, rust_memcg_obj_charge_state_test_count(stage),
			minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static void memcg_charge_recover_stock(struct kunit *test, const char *name)
{
	struct obj_cgroup *objcg = rust_memcg_obj_charge_test_root_objcg();

	if (!objcg) {
		KUNIT_FAIL(test, "%s: root object cgroup is unavailable", name);
		return;
	}

	obj_cgroup_charge(objcg, GFP_KERNEL, MEMCG_CHARGE_TEST_SIZE);
	obj_cgroup_uncharge(objcg, MEMCG_CHARGE_TEST_SIZE);
	rust_memcg_obj_charge_test_drain_current();
}

static void memcg_charge_cleanup(void *data)
{
	rust_memcg_obj_charge_test_drain_all();
}

static void memcg_charge_test_prepare(struct kunit *test)
{
	KUNIT_ASSERT_NOT_NULL(test, rust_memcg_obj_charge_test_root_objcg());
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, memcg_charge_cleanup, NULL));
	memcg_charge_recover_stock(test, "initial stock reset");
	memcg_charge_reset();
}

static void memcg_charge_test_rounding(struct kunit *test)
{
	struct obj_cgroup *objcg = rust_memcg_obj_charge_test_root_objcg();
	unsigned int index;
	unsigned int uncharge_stage =
		RUST_MEMCG_OBJ_CHARGE_STAGE_UNCHARGE_PAGES;
	bool cached = false;

	memcg_charge_test_prepare(test);

	KUNIT_EXPECT_EQ(test, 0,
			obj_cgroup_charge(objcg, GFP_KERNEL,
					  MEMCG_CHARGE_TEST_SIZE));
	KUNIT_EXPECT_EQ(test, 0,
			obj_cgroup_charge(objcg, GFP_KERNEL,
					  MEMCG_CHARGE_TEST_SIZE));

	for (index = 0; index < RUST_MEMCG_OBJ_STOCK_SLOTS; index++) {
		if (rust_memcg_obj_charge_test_cached(index) == objcg)
			cached = true;
	}
	KUNIT_EXPECT_TRUE(test, cached);
	memcg_charge_expect_count(test, RUST_MEMCG_OBJ_CHARGE_STAGE_CONSUME, 1);
	memcg_charge_expect_count(test,
				  RUST_MEMCG_OBJ_CHARGE_STAGE_CHARGE_PAGES, 2);
	memcg_charge_expect_count(test, RUST_MEMCG_OBJ_CHARGE_STAGE_REFILL, 2);

	obj_cgroup_uncharge(objcg, MEMCG_CHARGE_TEST_SIZE);
	obj_cgroup_uncharge(objcg, MEMCG_CHARGE_TEST_SIZE);
	memcg_charge_expect_count(test, uncharge_stage, 1);

	rust_memcg_obj_charge_test_drain_all();
	memcg_charge_expect_count(test, RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN, 1);
}

static void memcg_charge_test_stock_consume(struct kunit *test)
{
	struct obj_cgroup *objcg = rust_memcg_obj_charge_test_root_objcg();

	memcg_charge_test_prepare(test);

	KUNIT_EXPECT_EQ(test, 0,
			obj_cgroup_charge(objcg, GFP_KERNEL,
					  MEMCG_CHARGE_TEST_SIZE));
	KUNIT_EXPECT_EQ(test, 0, obj_cgroup_charge(objcg, GFP_KERNEL, 2000));
	memcg_charge_expect_count(test, RUST_MEMCG_OBJ_CHARGE_STAGE_CONSUME, 1);
	memcg_charge_expect_count(test,
				  RUST_MEMCG_OBJ_CHARGE_STAGE_CHARGE_PAGES, 1);

	obj_cgroup_uncharge(objcg, MEMCG_CHARGE_TEST_SIZE);
	obj_cgroup_uncharge(objcg, 2000);
	rust_memcg_obj_charge_test_drain_current();
}

static void memcg_charge_test_drain_selection(struct kunit *test)
{
	struct obj_cgroup *objcg = rust_memcg_obj_charge_test_root_objcg();

	memcg_charge_test_prepare(test);

	KUNIT_EXPECT_EQ(test, 0,
			obj_cgroup_charge(objcg, GFP_KERNEL,
					  MEMCG_CHARGE_TEST_SIZE));
	rust_memcg_obj_charge_test_drain_all();
	memcg_charge_expect_count(test, RUST_MEMCG_OBJ_CHARGE_STAGE_FLUSH_CHECK,
				  1);
	memcg_charge_expect_count(test, RUST_MEMCG_OBJ_CHARGE_STAGE_DRAIN, 1);

	obj_cgroup_uncharge(objcg, MEMCG_CHARGE_TEST_SIZE);
	rust_memcg_obj_charge_test_drain_all();
}

#ifdef CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE
static void memcg_charge_fake_slots_cleanup(void *data)
{
	rust_memcg_obj_charge_test_clear_fake_slots();
}

static void memcg_charge_check_stats(struct kunit *test, int expected_index,
				     int expected_node,
				     int expected_reclaimable,
				     int expected_unreclaimable)
{
	struct memcg_obj_charge_test_stats stats;
	bool available;

	available = rust_memcg_obj_charge_test_stats(&stats);
	KUNIT_ASSERT_TRUE(test, available);
	KUNIT_EXPECT_EQ(test, expected_index, stats.index);
	KUNIT_EXPECT_EQ(test, expected_node, stats.node_id);
	KUNIT_EXPECT_EQ(test, expected_reclaimable, stats.reclaimable);
	KUNIT_EXPECT_EQ(test, expected_unreclaimable, stats.unreclaimable);
}

static void memcg_charge_account(struct kunit *test, struct obj_cgroup *objcg,
				 int nr, struct pglist_data *pgdat,
				 enum node_stat_item idx)
{
	bool available;

	available = rust_memcg_obj_charge_test_account(objcg, nr, pgdat, idx);
	KUNIT_ASSERT_TRUE(test, available);
}

static void memcg_charge_install_slot(struct kunit *test, unsigned int slot,
				      struct obj_cgroup *objcg)
{
	bool installed;

	installed = rust_memcg_obj_charge_test_install_fake_slot(slot, objcg);
	KUNIT_ASSERT_TRUE(test, installed);
}

static void memcg_charge_test_stats_fold(struct kunit *test)
{
	struct obj_cgroup *first;
	struct obj_cgroup *second;
	struct pglist_data *pgdat;
	int node;

	memcg_charge_recover_stock(test, "statistics stock reset");
	memcg_charge_reset();

	first = kunit_kzalloc(test, sizeof(*first), GFP_KERNEL);
	second = kunit_kzalloc(test, sizeof(*second), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	first->memcg = rust_memcg_obj_charge_test_root_memcg();
	second->memcg = first->memcg;
	KUNIT_ASSERT_NOT_NULL(test, first->memcg);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, memcg_charge_fake_slots_cleanup,
					 NULL));
	memcg_charge_install_slot(test, 0, first);
	memcg_charge_install_slot(test, 1, second);

	node = first_online_node;
	pgdat = rust_helper_memcg_obj_node_data(node);
	KUNIT_ASSERT_NOT_NULL(test, pgdat);

	memcg_charge_account(test, first, 128, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, 128, 0);
	memcg_charge_account(test, first, 128, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, 256, 0);

	memcg_charge_account(test, second, 64, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 1, node, 64, 0);
	memcg_charge_account(test, first, -256, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, -256, 0);
	memcg_charge_account(test, second, -64, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 1, node, -64, 0);
	memcg_charge_account(test, first, 0, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, 0, 0);

	memcg_charge_account(test, first, PAGE_SIZE + 1, pgdat,
			     NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, PAGE_SIZE + 1, 0);
	memcg_charge_account(test, first, 1, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, 0, 0);
	memcg_charge_account(test, first, -(int)(PAGE_SIZE + 2), pgdat,
			     NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, -(int)(PAGE_SIZE + 2), 0);
	memcg_charge_account(test, second, 0, pgdat, NR_SLAB_RECLAIMABLE_B);
	memcg_charge_check_stats(test, 1, node, 0, 0);

	memcg_charge_account(test, first, S16_MAX, pgdat,
			     NR_SLAB_UNRECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, 0, S16_MAX);
	memcg_charge_account(test, first, 1, pgdat, NR_SLAB_UNRECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, 0, 0);
	memcg_charge_account(test, first, -S16_MAX, pgdat,
			     NR_SLAB_UNRECLAIMABLE_B);
	memcg_charge_check_stats(test, 0, node, 0, -S16_MAX);
	memcg_charge_account(test, second, 0, pgdat, NR_SLAB_UNRECLAIMABLE_B);
	memcg_charge_check_stats(test, 1, node, 0, 0);
}
#endif

#ifdef CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE
static void memcg_charge_test_failure_recovery(struct kunit *test)
{
	struct obj_cgroup *objcg = rust_memcg_obj_charge_test_root_objcg();
	unsigned int stage = RUST_MEMCG_OBJ_CHARGE_STAGE_CHARGE_PAGES;

	memcg_charge_test_prepare(test);
	rust_memcg_obj_charge_state_test_fail_next(stage);

	KUNIT_EXPECT_EQ(test, -EAGAIN,
			obj_cgroup_charge(objcg, GFP_KERNEL,
					  MEMCG_CHARGE_TEST_SIZE));
	KUNIT_EXPECT_EQ(test, 1,
			rust_memcg_obj_charge_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			obj_cgroup_charge(objcg, GFP_KERNEL,
					  MEMCG_CHARGE_TEST_SIZE));
	obj_cgroup_uncharge(objcg, MEMCG_CHARGE_TEST_SIZE);
	rust_memcg_obj_charge_test_drain_all();
}
#endif

static void memcg_charge_worker(struct work_struct *work)
{
	struct memcg_charge_worker *worker =
		container_of(work, struct memcg_charge_worker, work);
	unsigned int index;

	for (index = 0; index < MEMCG_CHARGE_TEST_LOOPS; index++) {
		size_t size = 1024 + (index % 7) * 997 - (index % 3) * 211;
		int ret;

		ret = obj_cgroup_charge(worker->objcg, GFP_KERNEL, size);
		if (ret) {
			atomic_inc(&worker->errors);
			break;
		}
		obj_cgroup_uncharge(worker->objcg, size);
	}

	complete(&worker->done);
}

static void memcg_charge_test_concurrent(struct kunit *test)
{
	struct memcg_charge_worker workers[MEMCG_CHARGE_TEST_WORKERS] = {};
	struct obj_cgroup *objcg = rust_memcg_obj_charge_test_root_objcg();
	unsigned int index;
	unsigned long timeout;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "concurrent charge checks need two online CPUs");

	memcg_charge_test_prepare(test);
	timeout = msecs_to_jiffies(MEMCG_CHARGE_TEST_TIMEOUT_MS);
	for (index = 0; index < MEMCG_CHARGE_TEST_WORKERS; index++) {
		workers[index].objcg = objcg;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, memcg_charge_worker);
		KUNIT_ASSERT_TRUE(test, queue_work(system_dfl_wq,
						   &workers[index].work));
	}

	for (index = 0; index < MEMCG_CHARGE_TEST_WORKERS; index++) {
		unsigned long remaining;

		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		if (!remaining)
			flush_work(&workers[index].work);
		KUNIT_EXPECT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}

	rust_memcg_obj_charge_test_drain_all();
}

static struct kunit_case memcg_obj_charge_state_test_cases[] = {
	KUNIT_CASE(memcg_charge_test_rounding),
	KUNIT_CASE(memcg_charge_test_stock_consume),
	KUNIT_CASE(memcg_charge_test_drain_selection),
#ifdef CONFIG_RUST_MEMCG_OBJ_CHARGE_STATE
	KUNIT_CASE(memcg_charge_test_stats_fold),
	KUNIT_CASE(memcg_charge_test_failure_recovery),
#endif
	KUNIT_CASE(memcg_charge_test_concurrent),
	{}
};

static struct kunit_suite memcg_obj_charge_state_test_suite = {
	.name = "memcg_obj_charge_state",
	.test_cases = memcg_obj_charge_state_test_cases,
};

kunit_test_suite(memcg_obj_charge_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for memory-cgroup object charge state");
MODULE_LICENSE("GPL");
