// SPDX-License-Identifier: GPL-2.0
/*
 * Tests for the direct Rust definitions of kswapd state.
 */

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/kswapd-state-rust.h>
#include <linux/mmzone.h>
#include <linux/sched.h>
#include <linux/swap.h>
#include <linux/topology.h>

#define KS_WORKERS 4
#define KS_ITERATIONS 8
#define KS_WORK_TIMEOUT (10 * HZ)

enum ks_entry {
	KS_WAKEUP = RUST_KSWAPD_ENTRY_WAKEUP,
	KS_RUN = RUST_KSWAPD_ENTRY_RUN,
	KS_STOP = RUST_KSWAPD_ENTRY_STOP,
	KS_CLEAR = RUST_KSWAPD_ENTRY_CLEAR,
	KS_TRY_CLEAR = RUST_KSWAPD_ENTRY_TRY_CLEAR,
	KS_TEST_HOPELESS = RUST_KSWAPD_ENTRY_TEST_HOPELESS,
};

struct ks_fixture {
	int nid;
	pg_data_t *pgdat;
	struct zone *zone;
	struct zone *unmanaged;
};

struct ks_worker {
	const struct ks_fixture *fixture;
	unsigned int error;
	struct completion done;
};

static u32 ks_count(u32 entry, u32 stage)
{
	return rust_kswapd_state_test_count(entry, stage);
}

static struct ks_fixture ks_fixture(struct kunit *test)
{
	struct ks_fixture fixture;
	unsigned int index;

	fixture.nid = numa_node_id();
	fixture.pgdat = NODE_DATA(fixture.nid);
	KUNIT_ASSERT_NOT_NULL(test, fixture.pgdat);
	fixture.zone = NULL;
	fixture.unmanaged = NULL;

	for (index = 0; index < MAX_NR_ZONES; index++) {
		struct zone *zone = &fixture.pgdat->node_zones[index];

		if (!managed_zone(zone)) {
			if (!fixture.unmanaged)
				fixture.unmanaged = zone;
			continue;
		}

		if (!fixture.zone || index <= ZONE_NORMAL)
			fixture.zone = zone;
	}

	KUNIT_ASSERT_NOT_NULL(test, fixture.zone);
	return fixture;
}

static s64 ks_run(const struct ks_fixture *fixture, u32 entry,
		  struct zone *zone)
{
	return rust_kswapd_state_test_run(entry, fixture->nid, fixture->pgdat,
					  zone, 1, GFP_KERNEL, ZONE_NORMAL,
					  RUST_KSWAPD_CLEAR_OTHER);
}

static bool ks_task_state_clear(void)
{
	return rust_kswapd_state_test_task_state_clear();
}

static void ks_state_policy(struct kunit *test)
{
	struct ks_fixture fixture;
	int limit;
	int saved;

	fixture = ks_fixture(test);
	KUNIT_EXPECT_TRUE(test, rust_kswapd_state_test_policy());

	saved = atomic_read(&fixture.pgdat->kswapd_failures);
	limit = rust_helper_kswapd_max_retries();
	atomic_set(&fixture.pgdat->kswapd_failures, 0);
	KUNIT_EXPECT_FALSE(test, kswapd_test_hopeless(fixture.pgdat));
	atomic_set(&fixture.pgdat->kswapd_failures, limit);
	KUNIT_EXPECT_TRUE(test, kswapd_test_hopeless(fixture.pgdat));

	kswapd_clear_hopeless(fixture.pgdat, RUST_KSWAPD_CLEAR_OTHER);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&fixture.pgdat->kswapd_failures));
	KUNIT_EXPECT_TRUE(test, ks_task_state_clear());

	atomic_set(&fixture.pgdat->kswapd_failures, saved);
}

static void ks_entry_failure_matrix(struct kunit *test)
{
	static const u32 entries[] = {
		KS_WAKEUP, KS_RUN,	 KS_STOP,
		KS_CLEAR,  KS_TRY_CLEAR, KS_TEST_HOPELESS,
	};
	struct ks_fixture fixture;
	unsigned int fail_before;
	unsigned int index;
	u32 before;
	s64 ret;

	fixture = ks_fixture(test);
	rust_kswapd_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		before = ks_count(entries[index], RUST_KSWAPD_STAGE_ENTRY);
		fail_before = rust_kswapd_state_test_failures();
		rust_kswapd_state_test_fail_next(entries[index]);
		ret = ks_run(&fixture, entries[index], fixture.zone);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, before + 1,
				ks_count(entries[index],
					 RUST_KSWAPD_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, 0U,
				ks_count(entries[index],
					 RUST_KSWAPD_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_kswapd_state_test_failures());
		KUNIT_EXPECT_TRUE(test, ks_task_state_clear());
	}
}

static void ks_rollback_and_retry(struct kunit *test)
{
	static const u32 entries[] = {
		KS_WAKEUP, KS_RUN,	 KS_STOP,
		KS_CLEAR,  KS_TRY_CLEAR, KS_TEST_HOPELESS,
	};
	struct ks_fixture fixture;
	unsigned int fail_before;
	unsigned int index;
	int failures_before;
	int highest_before;
	int order_before;
	struct task_struct *task_before;
	u32 complete_before;
	u32 entry_before;
	u32 rollback_before;
	s64 ret;

	fixture = ks_fixture(test);
	rust_kswapd_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		order_before = rust_helper_kswapd_read_order(fixture.pgdat);
		highest_before = rust_helper_kswapd_read_highest(fixture.pgdat);
		failures_before = atomic_read(&fixture.pgdat->kswapd_failures);
		task_before = rust_helper_kswapd_task(fixture.pgdat);
		entry_before =
			ks_count(entries[index], RUST_KSWAPD_STAGE_ENTRY);
		rollback_before =
			ks_count(entries[index], RUST_KSWAPD_STAGE_ROLLBACK);
		complete_before =
			ks_count(entries[index], RUST_KSWAPD_STAGE_COMPLETE);
		fail_before = rust_kswapd_state_test_failures();

		rust_kswapd_state_test_fail_stage(entries[index],
						  RUST_KSWAPD_STAGE_PROGRESS);
		ret = ks_run(&fixture, entries[index], fixture.zone);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, entry_before + 1,
				ks_count(entries[index],
					 RUST_KSWAPD_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, rollback_before + 1,
				ks_count(entries[index],
					 RUST_KSWAPD_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, complete_before,
				ks_count(entries[index],
					 RUST_KSWAPD_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_kswapd_state_test_failures());
		KUNIT_EXPECT_EQ(test, order_before,
				rust_helper_kswapd_read_order(fixture.pgdat));
		KUNIT_EXPECT_EQ(test, highest_before,
				rust_helper_kswapd_read_highest(fixture.pgdat));
		KUNIT_EXPECT_EQ(test, failures_before,
				atomic_read(&fixture.pgdat->kswapd_failures));
		KUNIT_EXPECT_PTR_EQ(test, task_before,
				    rust_helper_kswapd_task(fixture.pgdat));

		if (entries[index] == KS_WAKEUP) {
			struct zone *complete_zone = fixture.unmanaged;

			if (!complete_zone)
				complete_zone = fixture.zone;
			ret = ks_run(&fixture, entries[index], complete_zone);
		} else {
			ret = ks_run(&fixture, entries[index], fixture.zone);
		}
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		KUNIT_EXPECT_EQ(test, entry_before + 2,
				ks_count(entries[index],
					 RUST_KSWAPD_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, complete_before + 1,
				ks_count(entries[index],
					 RUST_KSWAPD_STAGE_COMPLETE));
		KUNIT_EXPECT_TRUE(test, ks_task_state_clear());
		KUNIT_EXPECT_PTR_EQ(test, task_before,
				    rust_helper_kswapd_task(fixture.pgdat));
	}
}

static int ks_worker_fn(void *data)
{
	struct ks_worker *worker = data;
	unsigned int iteration;
	s64 ret;

	for (iteration = 0; iteration < KS_ITERATIONS; iteration++) {
		ret = ks_run(worker->fixture, KS_TEST_HOPELESS,
			     worker->fixture->zone);
		if (ret < 0) {
			worker->error = -EIO;
			break;
		}
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void ks_concurrent(struct kunit *test)
{
	struct ks_fixture fixture;
	struct ks_worker workers[KS_WORKERS];
	struct task_struct *tasks[KS_WORKERS];
	unsigned long timeout;
	unsigned int index;

	fixture = ks_fixture(test);
	rust_kswapd_state_test_reset();

	for (index = 0; index < KS_WORKERS; index++) {
		workers[index].fixture = &fixture;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(ks_worker_fn, &workers[index],
					   "kswapd-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < KS_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      KS_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, KS_WORKERS * KS_ITERATIONS,
			ks_count(KS_TEST_HOPELESS, RUST_KSWAPD_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, KS_WORKERS * KS_ITERATIONS,
			ks_count(KS_TEST_HOPELESS, RUST_KSWAPD_STAGE_ENTRY));
	KUNIT_EXPECT_TRUE(test, ks_task_state_clear());
}

/* clang-format off */
static struct kunit_case ks_test_cases[] = {
	KUNIT_CASE(ks_state_policy),   KUNIT_CASE(ks_entry_failure_matrix),
	KUNIT_CASE(ks_rollback_and_retry), KUNIT_CASE(ks_concurrent),
	{}
};

/* clang-format on */

static struct kunit_suite ks_test_suite = {
	.name = "kswapd-state",
	.test_cases = ks_test_cases,
};

kunit_test_suite(ks_test_suite);
MODULE_DESCRIPTION("KUnit tests for native kswapd state");
MODULE_LICENSE("GPL");
