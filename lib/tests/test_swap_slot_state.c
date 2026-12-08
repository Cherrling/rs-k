// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/limits.h>
#include <linux/mm.h>
#include <linux/plist.h>
#include <linux/sched.h>
#include <linux/swap.h>
#include <linux/swap-slot-state-rust.h>
#include <linux/workqueue.h>

#include "../../mm/swap.h"
#include "../../mm/swap_table.h"

#define SWAP_SLOT_TEST_WORKERS 4U
#define SWAP_SLOT_TEST_LOOPS 128U
#define SWAP_SLOT_TEST_TIMEOUT_MS 30000U

struct swap_slot_fixture {
	struct swap_info_struct si;
	struct swap_cluster_info ci;
	struct swap_table *table;
	struct swap_sequential_cluster global;
};

struct swap_slot_worker {
	struct work_struct work;
	struct completion done;
	struct swap_info_struct *si;
	unsigned long offset;
	atomic_t errors;
};

static void swap_slot_restore_nr_swap_pages(void *data)
{
	atomic_long_set(&nr_swap_pages, *(long *)data);
}

static long *swap_slot_save_nr_swap_pages(struct kunit *test)
{
	long *saved;

	saved = kunit_kzalloc(test, sizeof(*saved), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, saved);
	*saved = atomic_long_read(&nr_swap_pages);
	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, swap_slot_restore_nr_swap_pages,
					 saved));
	return saved;
}

static struct swap_slot_fixture *swap_slot_fixture_alloc(struct kunit *test)
{
	struct swap_slot_fixture *fixture;
	unsigned int index;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	fixture->table = kunit_kzalloc(test, sizeof(*fixture->table), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture->table);

	spin_lock_init(&fixture->ci.lock);
	RCU_INIT_POINTER(fixture->ci.table, (atomic_long_t *)fixture->table);
	fixture->ci.flags = CLUSTER_FLAG_FREE;

	spin_lock_init(&fixture->si.lock);
	spin_lock_init(&fixture->si.global_cluster_lock);
	INIT_LIST_HEAD(&fixture->si.free_clusters);
	INIT_LIST_HEAD(&fixture->si.full_clusters);
	INIT_LIST_HEAD(&fixture->si.discard_clusters);
	for (index = 0; index < SWAP_NR_ORDERS; index++) {
		INIT_LIST_HEAD(&fixture->si.nonfull_clusters[index]);
		INIT_LIST_HEAD(&fixture->si.frag_clusters[index]);
	}
	list_add_tail(&fixture->ci.list, &fixture->si.free_clusters);

	fixture->si.flags = SWP_WRITEOK;
	fixture->si.type = 0;
	fixture->si.max = SWAPFILE_CLUSTER;
	fixture->si.pages = UINT_MAX;
	fixture->si.cluster_info = &fixture->ci;
	fixture->si.global_cluster = &fixture->global;
	atomic_long_set(&fixture->si.inuse_pages, 0);
	plist_node_init(&fixture->si.avail_list, 0);
	return fixture;
}

static void swap_slot_reset(void)
{
#ifdef CONFIG_RUST_SWAP_SLOT_STATE
	rust_swap_slot_state_test_reset();
#endif
}

static void swap_slot_expect_count(struct kunit *test, unsigned int stage,
				   unsigned int minimum)
{
#ifdef CONFIG_RUST_SWAP_SLOT_STATE
	KUNIT_EXPECT_GE(test, rust_swap_slot_state_test_count(stage), minimum);
#else
	(void)test;
	(void)stage;
	(void)minimum;
#endif
}

static void swap_slot_test_alloc_release(struct kunit *test)
{
	struct swap_slot_fixture *fixture = swap_slot_fixture_alloc(test);
	long *saved = swap_slot_save_nr_swap_pages(test);
	unsigned long value;
	unsigned int found;

	KUNIT_ASSERT_NOT_NULL(test, saved);
	swap_slot_reset();

	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 1);
	KUNIT_EXPECT_EQ(test, 1, found);
	KUNIT_EXPECT_EQ(test, 1, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, CLUSTER_FLAG_FRAG, fixture->ci.flags);
	KUNIT_EXPECT_EQ(test, 2, fixture->global.next[0]);
	value = atomic_long_read(&fixture->table->entries[1]);
	KUNIT_EXPECT_TRUE(test, swp_tb_is_shadow(value));
	KUNIT_EXPECT_EQ(test, 1, swp_tb_get_count(value));

	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 2);
	KUNIT_EXPECT_EQ(test, 2, found);
	KUNIT_EXPECT_EQ(test, 2, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, 3, fixture->global.next[0]);

	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 3);
	KUNIT_EXPECT_EQ(test, 3, found);
	KUNIT_EXPECT_EQ(test, 3, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, 4, fixture->global.next[0]);

	swap_slot_state_test_put(&fixture->ci, 1);
	value = atomic_long_read(&fixture->table->entries[1]);
	KUNIT_EXPECT_EQ(test, 0, swp_tb_get_count(value));
	KUNIT_EXPECT_EQ(test, 3, fixture->ci.count);

	swap_slot_state_test_release(&fixture->si, &fixture->ci, 1, 1);
	KUNIT_EXPECT_EQ(test, 2, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, CLUSTER_FLAG_NONFULL, fixture->ci.flags);
	KUNIT_EXPECT_FALSE(test,
			   list_empty(&fixture->si.nonfull_clusters[0]));
	value = atomic_long_read(&fixture->table->entries[1]);
	KUNIT_EXPECT_TRUE(test, swp_tb_is_null(value));

	swap_slot_state_test_put(&fixture->ci, 2);
	swap_slot_state_test_release(&fixture->si, &fixture->ci, 2, 1);
	KUNIT_EXPECT_EQ(test, 1, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, CLUSTER_FLAG_NONFULL, fixture->ci.flags);
	KUNIT_EXPECT_EQ(test, 1,
			atomic_long_read(&fixture->si.inuse_pages));

	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_SCAN, 3);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_ALLOC, 3);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_PUT, 2);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_RELEASE, 2);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_RANGE_ALLOC, 3);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_RANGE_FREE, 2);
}

static void swap_slot_test_range_accounting(struct kunit *test)
{
	struct swap_slot_fixture *fixture = swap_slot_fixture_alloc(test);
	long *saved = swap_slot_save_nr_swap_pages(test);
	long before;

	KUNIT_ASSERT_NOT_NULL(test, saved);
	before = *saved;
	swap_slot_reset();
	swap_slot_state_test_range_alloc(&fixture->si, 4);
	KUNIT_EXPECT_EQ(test, 4,
			atomic_long_read(&fixture->si.inuse_pages));
	KUNIT_EXPECT_EQ(test, before - 4, atomic_long_read(&nr_swap_pages));

	swap_slot_state_test_range_free(&fixture->si, 8, 4);
	KUNIT_EXPECT_EQ(test, 0,
			atomic_long_read(&fixture->si.inuse_pages));
	KUNIT_EXPECT_EQ(test, before, atomic_long_read(&nr_swap_pages));
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_RANGE_ALLOC, 1);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_RANGE_FREE, 1);
}

static void swap_slot_test_put_cluster_batch(struct kunit *test)
{
	struct swap_slot_fixture *fixture = swap_slot_fixture_alloc(test);
	long *saved = swap_slot_save_nr_swap_pages(test);
	long before;
	unsigned long value;
	unsigned int found;

	KUNIT_ASSERT_NOT_NULL(test, saved);
	before = *saved;
	swap_slot_reset();
	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 1);
	KUNIT_EXPECT_EQ(test, 1, found);
	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 2);
	KUNIT_EXPECT_EQ(test, 2, found);
	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 3);
	KUNIT_EXPECT_EQ(test, 3, found);
	KUNIT_EXPECT_EQ(test, 3, fixture->ci.count);

	swap_slot_state_test_put_cluster(&fixture->si, 1, 2);
	KUNIT_EXPECT_EQ(test, 1, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, CLUSTER_FLAG_NONFULL, fixture->ci.flags);
	value = atomic_long_read(&fixture->table->entries[1]);
	KUNIT_EXPECT_TRUE(test, swp_tb_is_null(value));
	value = atomic_long_read(&fixture->table->entries[2]);
	KUNIT_EXPECT_TRUE(test, swp_tb_is_null(value));
	value = atomic_long_read(&fixture->table->entries[3]);
	KUNIT_EXPECT_EQ(test, 1, swp_tb_get_count(value));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_long_read(&fixture->si.inuse_pages));
	KUNIT_EXPECT_EQ(test, before - 1, atomic_long_read(&nr_swap_pages));
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_PUT, 1);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_RELEASE, 1);
	swap_slot_expect_count(test, RUST_SWAP_SLOT_STAGE_RANGE_FREE, 1);
}

#ifdef CONFIG_RUST_SWAP_SLOT_STATE
static void swap_slot_test_failure_recovery(struct kunit *test)
{
	struct swap_slot_fixture *fixture = swap_slot_fixture_alloc(test);
	long *saved = swap_slot_save_nr_swap_pages(test);
	long before;
	unsigned long value;
	unsigned int found;

	KUNIT_ASSERT_NOT_NULL(test, saved);
	before = *saved;
	swap_slot_reset();
	rust_swap_slot_state_test_fail_next(RUST_SWAP_SLOT_STAGE_SCAN);
	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 1);
	KUNIT_EXPECT_EQ(test, SWAP_ENTRY_INVALID, found);
	KUNIT_EXPECT_EQ(test, 0, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, before, atomic_long_read(&nr_swap_pages));

	rust_swap_slot_state_test_fail_next(RUST_SWAP_SLOT_STAGE_ALLOC);
	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 1);
	KUNIT_EXPECT_EQ(test, SWAP_ENTRY_INVALID, found);
	KUNIT_EXPECT_EQ(test, 0, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, before, atomic_long_read(&nr_swap_pages));

	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 1);
	KUNIT_EXPECT_EQ(test, 1, found);
	KUNIT_EXPECT_EQ(test, 1, fixture->ci.count);

	rust_swap_slot_state_test_fail_next(RUST_SWAP_SLOT_STAGE_PUT);
	swap_slot_state_test_put(&fixture->ci, 1);
	value = atomic_long_read(&fixture->table->entries[1]);
	KUNIT_EXPECT_EQ(test, 1, swp_tb_get_count(value));
	swap_slot_state_test_put(&fixture->ci, 1);
	value = atomic_long_read(&fixture->table->entries[1]);
	KUNIT_EXPECT_EQ(test, 0, swp_tb_get_count(value));

	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 2);
	KUNIT_EXPECT_EQ(test, 2, found);
	rust_swap_slot_state_test_fail_next(RUST_SWAP_SLOT_STAGE_RELEASE);
	swap_slot_state_test_release(&fixture->si, &fixture->ci, 1, 1);
	KUNIT_EXPECT_EQ(test, 2, fixture->ci.count);
	swap_slot_state_test_release(&fixture->si, &fixture->ci, 1, 1);
	KUNIT_EXPECT_EQ(test, 1, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, before - 1, atomic_long_read(&nr_swap_pages));

	found = swap_slot_state_test_scan(&fixture->si, &fixture->ci, NULL, 3);
	KUNIT_EXPECT_EQ(test, 3, found);
	KUNIT_EXPECT_EQ(test, 2, fixture->ci.count);
	rust_swap_slot_state_test_fail_next(RUST_SWAP_SLOT_STAGE_PUT);
	swap_slot_state_test_put_cluster(&fixture->si, 2, 1);
	KUNIT_EXPECT_EQ(test, 2, fixture->ci.count);
	swap_slot_state_test_put_cluster(&fixture->si, 2, 1);
	KUNIT_EXPECT_EQ(test, 1, fixture->ci.count);
	KUNIT_EXPECT_EQ(test, before - 1, atomic_long_read(&nr_swap_pages));
	KUNIT_EXPECT_EQ(test, 5,
			rust_swap_slot_state_test_failure_count());
}
#endif

static void swap_slot_worker(struct work_struct *work)
{
	struct swap_slot_worker *worker =
		container_of(work, struct swap_slot_worker, work);
	unsigned int index;

	for (index = 0; index < SWAP_SLOT_TEST_LOOPS; index++) {
		swap_slot_state_test_range_alloc(worker->si, 1);
		swap_slot_state_test_range_free(worker->si, worker->offset, 1);
	}

	complete(&worker->done);
}

static void swap_slot_test_concurrent(struct kunit *test)
{
	struct swap_slot_fixture *fixture = swap_slot_fixture_alloc(test);
	struct swap_slot_worker workers[SWAP_SLOT_TEST_WORKERS] = {};
	long *saved = swap_slot_save_nr_swap_pages(test);
	long before;
	long start_pages;
	unsigned long timeout;
	unsigned int index;

	if (num_online_cpus() < 2)
		kunit_skip(test, "concurrent swap slot checks need two online CPUs");

	KUNIT_ASSERT_NOT_NULL(test, saved);
	before = *saved;
	start_pages = before + 4 * SWAP_SLOT_TEST_LOOPS;
	atomic_long_set(&nr_swap_pages, start_pages);
	swap_slot_reset();

	timeout = msecs_to_jiffies(SWAP_SLOT_TEST_TIMEOUT_MS);
	for (index = 0; index < SWAP_SLOT_TEST_WORKERS; index++) {
		workers[index].si = &fixture->si;
		workers[index].offset = index + 1;
		atomic_set(&workers[index].errors, 0);
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, swap_slot_worker);
		KUNIT_ASSERT_TRUE(test, queue_work(system_dfl_wq,
						   &workers[index].work));
	}

	for (index = 0; index < SWAP_SLOT_TEST_WORKERS; index++) {
		unsigned long remaining;

		remaining = wait_for_completion_timeout(&workers[index].done,
							timeout);
		if (!remaining)
			flush_work(&workers[index].work);
		KUNIT_EXPECT_TRUE(test, remaining);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}

	KUNIT_EXPECT_EQ(test, 0,
			atomic_long_read(&fixture->si.inuse_pages));
	KUNIT_EXPECT_EQ(test, start_pages,
			atomic_long_read(&nr_swap_pages));
}

static struct kunit_case swap_slot_state_test_cases[] = {
	KUNIT_CASE(swap_slot_test_alloc_release),
	KUNIT_CASE(swap_slot_test_range_accounting),
	KUNIT_CASE(swap_slot_test_put_cluster_batch),
#ifdef CONFIG_RUST_SWAP_SLOT_STATE
	KUNIT_CASE(swap_slot_test_failure_recovery),
#endif
	KUNIT_CASE(swap_slot_test_concurrent),
	{}
};

static struct kunit_suite swap_slot_state_test_suite = {
	.name = "swap_slot_state",
	.test_cases = swap_slot_state_test_cases,
};

kunit_test_suite(swap_slot_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for swap slot state");
MODULE_LICENSE("GPL");
