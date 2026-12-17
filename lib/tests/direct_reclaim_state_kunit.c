// SPDX-License-Identifier: GPL-2.0
/*
 * Tests for the direct Rust definitions of direct-reclaim state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/direct-reclaim-state-rust.h>
#include <linux/gfp.h>
#include <linux/kthread.h>
#include <linux/mmzone.h>
#include <linux/sched.h>
#include <linux/swap.h>
#include <linux/topology.h>

#define DR_WORKERS 4
#define DR_ITERATIONS 8
#define DR_WORK_TIMEOUT (10 * HZ)

enum dr_stage {
	DR_ENTRY = RUST_DIRECT_RECLAIM_STAGE_ENTRY,
	DR_PROGRESS = RUST_DIRECT_RECLAIM_STAGE_PROGRESS,
	DR_ROLLBACK = RUST_DIRECT_RECLAIM_STAGE_ROLLBACK,
	DR_COMPLETE = RUST_DIRECT_RECLAIM_STAGE_COMPLETE,
};

enum dr_entry {
	DR_ALLOW = RUST_DIRECT_RECLAIM_ENTRY_ALLOW,
	DR_THROTTLE = RUST_DIRECT_RECLAIM_ENTRY_THROTTLE,
	DR_SHRINK_NODE = RUST_DIRECT_RECLAIM_ENTRY_SHRINK_NODE,
	DR_SHRINK_ZONES = RUST_DIRECT_RECLAIM_ENTRY_SHRINK_ZONES,
	DR_DO_TRY = RUST_DIRECT_RECLAIM_ENTRY_DO_TRY,
	DR_TRY_TO = RUST_DIRECT_RECLAIM_ENTRY_TRY_TO,
};

struct dr_fixture {
	pg_data_t *pgdat;
	struct zonelist *zonelist;
};

struct dr_worker {
	const struct dr_fixture *fixture;
	unsigned int error;
	struct completion done;
};

static u32 dr_count(u32 entry, u32 stage)
{
	return rust_direct_reclaim_state_test_count(entry, stage);
}

static struct dr_fixture dr_fixture(struct kunit *test)
{
	struct dr_fixture fixture;
	int nid = numa_node_id();

	fixture.pgdat = NODE_DATA(nid);
	KUNIT_ASSERT_NOT_NULL(test, fixture.pgdat);
	fixture.zonelist = node_zonelist(nid, GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture.zonelist);
	return fixture;
}

static s64 dr_run(const struct dr_fixture *fixture, u32 entry,
		  unsigned long nr_to_reclaim, int priority)
{
	return rust_direct_reclaim_state_test_run(entry, fixture->zonelist,
						  fixture->pgdat, 0, GFP_KERNEL,
						  nr_to_reclaim, priority);
}

static bool dr_task_state_clear(void)
{
	return rust_direct_reclaim_state_test_task_state_clear();
}

static void dr_admission_policy(struct kunit *test)
{
	struct dr_fixture fixture;
	s64 ret;

	fixture = dr_fixture(test);
	KUNIT_ASSERT_TRUE(test, rust_direct_reclaim_state_test_policy());

	rust_direct_reclaim_state_test_reset();
	ret = throttle_direct_reclaim(GFP_KERNEL, fixture.zonelist, NULL);
	KUNIT_EXPECT_FALSE(test, ret);
	allow_direct_reclaim(fixture.pgdat);

	KUNIT_EXPECT_GE(test, dr_count(DR_ALLOW, DR_COMPLETE), 1U);
	KUNIT_EXPECT_EQ(test, 1U, dr_count(DR_THROTTLE, DR_COMPLETE));
	KUNIT_EXPECT_TRUE(test, dr_task_state_clear());

	rust_direct_reclaim_state_test_reset();
	ret = dr_run(&fixture, DR_ALLOW, 0, DEF_PRIORITY);
	KUNIT_EXPECT_GE(test, ret, 0LL);
	KUNIT_EXPECT_EQ(test, 1U, dr_count(DR_ALLOW, DR_ENTRY));
	KUNIT_EXPECT_EQ(test, 1U, dr_count(DR_ALLOW, DR_COMPLETE));
}

static void dr_entry_failure_matrix(struct kunit *test)
{
	static const u32 entries[] = {
		DR_ALLOW,	 DR_THROTTLE, DR_SHRINK_NODE,
		DR_SHRINK_ZONES, DR_DO_TRY,   DR_TRY_TO,
	};
	struct dr_fixture fixture;
	unsigned int fail_before;
	unsigned int index;
	u32 before;
	s64 ret;

	fixture = dr_fixture(test);
	rust_direct_reclaim_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		before = dr_count(entries[index], DR_ENTRY);
		fail_before = rust_direct_reclaim_state_test_failures();
		rust_direct_reclaim_state_test_fail_next(entries[index]);
		ret = dr_run(&fixture, entries[index], 0, DEF_PRIORITY);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, before + 1,
				dr_count(entries[index], DR_ENTRY));
		KUNIT_EXPECT_EQ(test, 0U,
				dr_count(entries[index], DR_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_direct_reclaim_state_test_failures());
		KUNIT_EXPECT_TRUE(test, dr_task_state_clear());
	}
}

static void dr_rollback_and_retry(struct kunit *test)
{
	static const u32 entries[] = {
		DR_ALLOW,	 DR_THROTTLE, DR_SHRINK_NODE,
		DR_SHRINK_ZONES, DR_DO_TRY,   DR_TRY_TO,
	};
	struct dr_fixture fixture;
	unsigned int fail_before;
	unsigned int index;
	u32 complete_before;
	u32 entry_before;
	u32 rollback_before;
	s64 ret;

	fixture = dr_fixture(test);
	rust_direct_reclaim_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		entry_before = dr_count(entries[index], DR_ENTRY);
		rollback_before = dr_count(entries[index], DR_ROLLBACK);
		complete_before = dr_count(entries[index], DR_COMPLETE);
		fail_before = rust_direct_reclaim_state_test_failures();

		rust_direct_reclaim_state_test_fail_stage(entries[index],
							  DR_PROGRESS);
		ret = dr_run(&fixture, entries[index], SWAP_CLUSTER_MAX,
			     DEF_PRIORITY);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, entry_before + 1,
				dr_count(entries[index], DR_ENTRY));
		KUNIT_EXPECT_EQ(test, rollback_before + 1,
				dr_count(entries[index], DR_ROLLBACK));
		KUNIT_EXPECT_EQ(test, complete_before,
				dr_count(entries[index], DR_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_direct_reclaim_state_test_failures());
		KUNIT_EXPECT_TRUE(test, dr_task_state_clear());

		ret = dr_run(&fixture, entries[index], 0, DEF_PRIORITY);
		KUNIT_EXPECT_GE(test, ret, 0LL);
		KUNIT_EXPECT_EQ(test, entry_before + 2,
				dr_count(entries[index], DR_ENTRY));
		KUNIT_EXPECT_EQ(test, complete_before + 1,
				dr_count(entries[index], DR_COMPLETE));
		KUNIT_EXPECT_TRUE(test, dr_task_state_clear());
	}
}

static void dr_scan_cycle(struct kunit *test)
{
	struct dr_fixture fixture;
	s64 ret;

	fixture = dr_fixture(test);
	rust_direct_reclaim_state_test_reset();

	ret = dr_run(&fixture, DR_SHRINK_NODE, SWAP_CLUSTER_MAX, DEF_PRIORITY);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_EQ(test, 1U, dr_count(DR_SHRINK_NODE, DR_COMPLETE));
	KUNIT_EXPECT_EQ(test, GFP_KERNEL,
			rust_direct_reclaim_state_test_last_gfp_mask());
	KUNIT_EXPECT_TRUE(test, dr_task_state_clear());

	ret = dr_run(&fixture, DR_SHRINK_ZONES, 0, DEF_PRIORITY);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_EQ(test, 1U, dr_count(DR_SHRINK_ZONES, DR_COMPLETE));
	KUNIT_EXPECT_EQ(test, GFP_KERNEL,
			rust_direct_reclaim_state_test_last_gfp_mask());

	ret = dr_run(&fixture, DR_DO_TRY, 0, DEF_PRIORITY);
	KUNIT_EXPECT_GE(test, ret, 0LL);
	KUNIT_EXPECT_EQ(test, 1U, dr_count(DR_DO_TRY, DR_COMPLETE));
	KUNIT_EXPECT_EQ(test, GFP_KERNEL,
			rust_direct_reclaim_state_test_last_gfp_mask());

	ret = dr_run(&fixture, DR_TRY_TO, 0, DEF_PRIORITY);
	KUNIT_EXPECT_GE(test, ret, 0LL);
	KUNIT_EXPECT_EQ(test, 1U, dr_count(DR_TRY_TO, DR_COMPLETE));
	KUNIT_EXPECT_TRUE(test, dr_task_state_clear());
}

static int dr_worker_fn(void *data)
{
	struct dr_worker *worker = data;
	unsigned int iteration;
	s64 ret;

	for (iteration = 0; iteration < DR_ITERATIONS; iteration++) {
		ret = dr_run(worker->fixture, DR_ALLOW, 0, DEF_PRIORITY);
		if (ret < 0) {
			worker->error = -EIO;
			break;
		}
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void dr_concurrent(struct kunit *test)
{
	struct dr_fixture fixture;
	struct dr_worker workers[DR_WORKERS];
	struct task_struct *tasks[DR_WORKERS];
	unsigned long timeout;
	unsigned int index;

	fixture = dr_fixture(test);
	rust_direct_reclaim_state_test_reset();

	for (index = 0; index < DR_WORKERS; index++) {
		workers[index].fixture = &fixture;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(dr_worker_fn, &workers[index],
					   "direct-reclaim-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < DR_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      DR_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, DR_WORKERS * DR_ITERATIONS,
			dr_count(DR_ALLOW, DR_COMPLETE));
	KUNIT_EXPECT_EQ(test, DR_WORKERS * DR_ITERATIONS,
			dr_count(DR_ALLOW, DR_ENTRY));
	KUNIT_EXPECT_TRUE(test, dr_task_state_clear());
}

static struct kunit_case dr_test_cases[] = {
	KUNIT_CASE(dr_admission_policy),   KUNIT_CASE(dr_entry_failure_matrix),
	KUNIT_CASE(dr_rollback_and_retry), KUNIT_CASE(dr_scan_cycle),
	KUNIT_CASE(dr_concurrent),	   {}
};

static struct kunit_suite dr_test_suite = {
	.name = "direct-reclaim-state",
	.test_cases = dr_test_cases,
};

kunit_test_suite(dr_test_suite);
MODULE_DESCRIPTION("KUnit tests for direct native reclaim state");
MODULE_LICENSE("GPL");
