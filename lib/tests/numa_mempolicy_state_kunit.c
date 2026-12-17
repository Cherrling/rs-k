// SPDX-License-Identifier: GPL-2.0
/*
 * Tests for the direct Rust definitions of NUMA memory-policy state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/numa-mempolicy-state-rust.h>
#include <linux/sched.h>

#define NMPS_WORKERS 4
#define NMPS_ITERATIONS 8
#define NMPS_WORK_TIMEOUT (10 * HZ)

enum nmps_entry {
	NMPS_GET_TASK = RUST_MEMPOLICY_ENTRY_GET_TASK,
	NMPS_GET_VMA_RAW = RUST_MEMPOLICY_ENTRY_GET_VMA_RAW,
	NMPS_GET_VMA = RUST_MEMPOLICY_ENTRY_GET_VMA,
	NMPS_REBIND_TASK = RUST_MEMPOLICY_ENTRY_REBIND_TASK,
	NMPS_REBIND_MM = RUST_MEMPOLICY_ENTRY_REBIND_MM,
	NMPS_APPLY_ZONE = RUST_MEMPOLICY_ENTRY_APPLY_ZONE,
	NMPS_OOM_DOMAIN = RUST_MEMPOLICY_ENTRY_OOM_DOMAIN,
	NMPS_INIT_NODEMASK = RUST_MEMPOLICY_ENTRY_INIT_NODEMASK,
};

struct nmps_worker {
	unsigned int error;
	struct completion done;
};

static u32 nmps_count(u32 entry, u32 stage)
{
	return rust_mempolicy_state_test_count(entry, stage);
}

static void nmps_policy(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_mempolicy_state_test_policy());
	KUNIT_EXPECT_TRUE(test, rust_mempolicy_state_test_state_clear());
}

static void nmps_entry_failure_matrix(struct kunit *test)
{
	static const u32 entries[] = {
		NMPS_GET_TASK,	  NMPS_GET_VMA_RAW,   NMPS_GET_VMA,
		NMPS_REBIND_TASK, NMPS_REBIND_MM,     NMPS_APPLY_ZONE,
		NMPS_OOM_DOMAIN,  NMPS_INIT_NODEMASK,
	};
	unsigned int fail_before;
	unsigned int index;
	u32 before;
	s64 ret;

	rust_mempolicy_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		before = nmps_count(entries[index], RUST_MEMPOLICY_STAGE_ENTRY);
		fail_before = rust_mempolicy_state_test_failures();
		rust_mempolicy_state_test_fail_next(entries[index]);
		ret = rust_mempolicy_state_test_run(entries[index]);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, before + 1,
				nmps_count(entries[index],
					   RUST_MEMPOLICY_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, 0U,
				nmps_count(entries[index],
					   RUST_MEMPOLICY_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_mempolicy_state_test_failures());
		KUNIT_EXPECT_TRUE(test,
				  rust_mempolicy_state_test_state_clear());
	}
}

static void nmps_rollback_and_retry(struct kunit *test)
{
	static const u32 entries[] = {
		NMPS_GET_TASK,	  NMPS_GET_VMA_RAW,   NMPS_GET_VMA,
		NMPS_REBIND_TASK, NMPS_REBIND_MM,     NMPS_APPLY_ZONE,
		NMPS_OOM_DOMAIN,  NMPS_INIT_NODEMASK,
	};
	unsigned int fail_before;
	unsigned int index;
	u32 complete_before;
	u32 entry_before;
	u32 rollback_before;
	s64 ret;

	rust_mempolicy_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		entry_before =
			nmps_count(entries[index], RUST_MEMPOLICY_STAGE_ENTRY);
		rollback_before = nmps_count(entries[index],
					     RUST_MEMPOLICY_STAGE_ROLLBACK);
		complete_before = nmps_count(entries[index],
					     RUST_MEMPOLICY_STAGE_COMPLETE);
		fail_before = rust_mempolicy_state_test_failures();

		rust_mempolicy_state_test_fail_stage(
			entries[index], RUST_MEMPOLICY_STAGE_PROGRESS);
		ret = rust_mempolicy_state_test_run(entries[index]);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, entry_before + 1,
				nmps_count(entries[index],
					   RUST_MEMPOLICY_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, rollback_before + 1,
				nmps_count(entries[index],
					   RUST_MEMPOLICY_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, complete_before,
				nmps_count(entries[index],
					   RUST_MEMPOLICY_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_mempolicy_state_test_failures());

		ret = rust_mempolicy_state_test_run(entries[index]);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		KUNIT_EXPECT_EQ(test, entry_before + 2,
				nmps_count(entries[index],
					   RUST_MEMPOLICY_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, complete_before + 1,
				nmps_count(entries[index],
					   RUST_MEMPOLICY_STAGE_COMPLETE));
		KUNIT_EXPECT_TRUE(test,
				  rust_mempolicy_state_test_state_clear());
	}
}

static int nmps_worker_fn(void *data)
{
	struct nmps_worker *worker = data;
	unsigned int iteration;
	s64 ret;

	for (iteration = 0; iteration < NMPS_ITERATIONS; iteration++) {
		ret = rust_mempolicy_state_test_run(
			RUST_MEMPOLICY_ENTRY_GET_VMA);
		if (ret < 0) {
			worker->error = 1;
			break;
		}
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void nmps_concurrent(struct kunit *test)
{
	struct nmps_worker workers[NMPS_WORKERS];
	struct task_struct *tasks[NMPS_WORKERS];
	unsigned long timeout;
	unsigned int index;

	rust_mempolicy_state_test_reset();
	rust_mempolicy_state_test_schedule_bypass(NMPS_WORKERS *
						  NMPS_ITERATIONS);

	for (index = 0; index < NMPS_WORKERS; index++) {
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(nmps_worker_fn, &workers[index],
					   "mpol-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < NMPS_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      NMPS_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, NMPS_WORKERS * NMPS_ITERATIONS,
			nmps_count(NMPS_GET_VMA,
				   RUST_MEMPOLICY_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, NMPS_WORKERS * NMPS_ITERATIONS,
			nmps_count(NMPS_GET_VMA, RUST_MEMPOLICY_STAGE_ENTRY));
	KUNIT_EXPECT_TRUE(test, rust_mempolicy_state_test_state_clear());
}

/* clang-format off */
static struct kunit_case nmps_test_cases[] = {
	KUNIT_CASE(nmps_policy), KUNIT_CASE(nmps_entry_failure_matrix),
	KUNIT_CASE(nmps_rollback_and_retry), KUNIT_CASE(nmps_concurrent),
	{}
};

/* clang-format on */

static struct kunit_suite nmps_test_suite = {
	.name = "numa-mempolicy-state",
	.test_cases = nmps_test_cases,
};

kunit_test_suite(nmps_test_suite);
MODULE_DESCRIPTION("KUnit tests for native NUMA memory-policy state");
MODULE_LICENSE("GPL");
