// SPDX-License-Identifier: GPL-2.0-only
/*
 * Tests for the direct Rust definitions of Tree SRCU grace-period state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/srcu.h>
#include <linux/srcu-gp-state-rust.h>

#define SRCU_GP_TEST_POLL_MS 5
#define SRCU_GP_TEST_TIMEOUT (20 * HZ)
#define SRCU_GP_TEST_WORKERS 4
#define SRCU_GP_TEST_ITERATIONS 4

DEFINE_STATIC_SRCU(srcu_gp_test_ssp);

struct srcu_gp_test_worker {
	unsigned int error;
	struct completion done;
};

static bool srcu_gp_test_wait_cookie(unsigned long cookie)
{
	unsigned long deadline = jiffies + SRCU_GP_TEST_TIMEOUT;

	do {
		if (poll_state_synchronize_srcu(&srcu_gp_test_ssp, cookie))
			return true;
		msleep(SRCU_GP_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

#ifdef CONFIG_RUST_SRCU_GP_STATE
static u32 srcu_gp_test_count(u32 entry, u32 stage)
{
	return rust_srcu_gp_state_test_count(entry, stage);
}
#endif

#ifndef CONFIG_RUST_SRCU_GP_STATE
static void srcu_gp_test_exercise_entries(struct kunit *test)
{
	unsigned long cookie;

	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
	cookie = get_state_synchronize_srcu(&srcu_gp_test_ssp);
	KUNIT_EXPECT_NE(test, 0UL, cookie);

	cookie = start_poll_synchronize_srcu(&srcu_gp_test_ssp);
	KUNIT_ASSERT_TRUE(test, srcu_gp_test_wait_cookie(cookie));
	srcu_expedite_current(&srcu_gp_test_ssp);
	synchronize_srcu_expedited(&srcu_gp_test_ssp);
	synchronize_srcu(&srcu_gp_test_ssp);
	KUNIT_EXPECT_NE(test, 0UL, srcu_batches_completed(&srcu_gp_test_ssp));
	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
}
#endif

static void srcu_gp_test_policy(struct kunit *test)
{
	unsigned long completed = get_completed_synchronize_srcu();

	KUNIT_EXPECT_EQ(test, 1UL, completed);
	KUNIT_EXPECT_TRUE(test, poll_state_synchronize_srcu(&srcu_gp_test_ssp,
							    completed));
#ifdef CONFIG_RUST_SRCU_GP_STATE
	KUNIT_EXPECT_TRUE(test,
			  rust_srcu_gp_state_test_policy(&srcu_gp_test_ssp));
#endif
}

static void srcu_gp_test_native_entries(struct kunit *test)
{
#ifdef CONFIG_RUST_SRCU_GP_STATE
	const unsigned int last_entry = RUST_SRCU_GP_ENTRY_BATCHES_COMPLETED;
	unsigned int entry;
	unsigned int count;
	s64 ret;

	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
	rust_srcu_gp_state_test_reset();
	for (entry = 1; entry <= last_entry; entry++) {
		ret = rust_srcu_gp_state_test_run(entry, &srcu_gp_test_ssp);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
	}
	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);

	count = srcu_gp_test_count(last_entry, RUST_SRCU_GP_STAGE_ENTRY);
	KUNIT_EXPECT_EQ(test, 1U, count);
	KUNIT_EXPECT_TRUE(test, rust_srcu_gp_state_test_observe_all());
	KUNIT_EXPECT_TRUE(test, rust_srcu_gp_state_test_state_clear());
#else
	srcu_gp_test_exercise_entries(test);
#endif
}

#ifdef CONFIG_RUST_SRCU_GP_STATE
static void srcu_gp_test_failure_matrix(struct kunit *test)
{
	unsigned int entry;
	unsigned int count;
	s64 ret;

	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
	for (entry = RUST_SRCU_GP_ENTRY_SYNCHRONIZE_EXPEDITED;
	     entry <= RUST_SRCU_GP_ENTRY_BATCHES_COMPLETED; entry++) {
		rust_srcu_gp_state_test_reset();
		rust_srcu_gp_state_test_fail_next(entry);
		ret = rust_srcu_gp_state_test_run(entry, &srcu_gp_test_ssp);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_ENTRY);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 0U, count);
		count = rust_srcu_gp_state_test_failures();
		KUNIT_EXPECT_EQ(test, 1U, count);
		KUNIT_EXPECT_TRUE(test, rust_srcu_gp_state_test_state_clear());
	}
	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
}

static void srcu_gp_test_rollback_and_retry(struct kunit *test)
{
	unsigned int entry;
	unsigned int count;
	s64 ret;

	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
	for (entry = RUST_SRCU_GP_ENTRY_SYNCHRONIZE_EXPEDITED;
	     entry <= RUST_SRCU_GP_ENTRY_BATCHES_COMPLETED; entry++) {
		rust_srcu_gp_state_test_reset();
		rust_srcu_gp_state_test_fail_stage(entry,
						   RUST_SRCU_GP_STAGE_PROGRESS);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ_MSG(test, 0U, count,
				    "entry %u retained progress", entry);
		ret = rust_srcu_gp_state_test_run(entry, &srcu_gp_test_ssp);

		KUNIT_EXPECT_EQ_MSG(test, -EIO, (long)ret,
				    "entry %u failure result", entry);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_ENTRY);
		KUNIT_EXPECT_EQ_MSG(test, 1U, count, "entry %u entries", entry);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 0U, count);
		count = rust_srcu_gp_state_test_failures();
		KUNIT_EXPECT_EQ(test, 1U, count);
		KUNIT_EXPECT_TRUE(test, rust_srcu_gp_state_test_state_clear());

		ret = rust_srcu_gp_state_test_run(entry, &srcu_gp_test_ssp);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		count = srcu_gp_test_count(entry, RUST_SRCU_GP_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 1U, count);
	}
	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
}
#endif

static int srcu_gp_test_worker(void *data)
{
	struct srcu_gp_test_worker *worker = data;
	unsigned long cookie;
	unsigned int iteration;

	for (iteration = 0; iteration < SRCU_GP_TEST_ITERATIONS; iteration++) {
		cookie = start_poll_synchronize_srcu(&srcu_gp_test_ssp);
		if (!srcu_gp_test_wait_cookie(cookie)) {
			worker->error = 1;
			break;
		}
		srcu_expedite_current(&srcu_gp_test_ssp);
		synchronize_srcu_expedited(&srcu_gp_test_ssp);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void srcu_gp_test_concurrent(struct kunit *test)
{
	struct srcu_gp_test_worker workers[SRCU_GP_TEST_WORKERS];
	struct task_struct *tasks[SRCU_GP_TEST_WORKERS];
	unsigned long timeout;
	unsigned int index;

#ifdef CONFIG_RUST_SRCU_GP_STATE
	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);
	rust_srcu_gp_state_test_reset();
#endif

	for (index = 0; index < SRCU_GP_TEST_WORKERS; index++) {
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(srcu_gp_test_worker, &workers[index],
					   "srcu-gp-test-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < SRCU_GP_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      SRCU_GP_TEST_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}
	rust_srcu_gp_state_test_flush(&srcu_gp_test_ssp);

#ifdef CONFIG_RUST_SRCU_GP_STATE
	unsigned int count;

	count = srcu_gp_test_count(RUST_SRCU_GP_ENTRY_START_POLL,
				   RUST_SRCU_GP_STAGE_ENTRY);
	KUNIT_EXPECT_EQ(test, SRCU_GP_TEST_WORKERS * SRCU_GP_TEST_ITERATIONS,
			count);
	count = srcu_gp_test_count(RUST_SRCU_GP_ENTRY_START_POLL,
				   RUST_SRCU_GP_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, SRCU_GP_TEST_WORKERS * SRCU_GP_TEST_ITERATIONS,
			count);
	KUNIT_EXPECT_TRUE(test, rust_srcu_gp_state_test_state_clear());
#endif
}

/* clang-format off */
static struct kunit_case srcu_gp_test_cases[] = {
	KUNIT_CASE(srcu_gp_test_policy),
	KUNIT_CASE(srcu_gp_test_native_entries),
#ifdef CONFIG_RUST_SRCU_GP_STATE
	KUNIT_CASE(srcu_gp_test_failure_matrix),
	KUNIT_CASE(srcu_gp_test_rollback_and_retry),
#endif
	KUNIT_CASE(srcu_gp_test_concurrent),
	{}
};

static struct kunit_suite srcu_gp_test_suite = {
	.name = "srcu-gp-state",
	.test_cases = srcu_gp_test_cases,
};

kunit_test_suite(srcu_gp_test_suite);
MODULE_DESCRIPTION("KUnit tests for native Tree SRCU grace-period state");
MODULE_LICENSE("GPL");
