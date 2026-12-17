// SPDX-License-Identifier: GPL-2.0-only
/*
 * Tests for the direct Rust definitions of Tree RCU grace-period state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/rcu-gp-state-rust.h>
#include <linux/rcupdate.h>
#include <linux/rcutree.h>
#include <linux/sched.h>

#define RCU_GP_TEST_POLL_MS 5
#define RCU_GP_TEST_TIMEOUT (20 * HZ)
#define RCU_GP_TEST_WORKERS 4
#define RCU_GP_TEST_ITERATIONS 4

#define RCU_GP_COMPLETED 0x1
#define RCU_GP_NOT_TRACKED 0x2

struct rcu_gp_test_worker {
	unsigned int error;
	struct completion done;
};

static bool rcu_gp_test_wait_single(unsigned long oldstate)
{
	unsigned long deadline = jiffies + RCU_GP_TEST_TIMEOUT;

	do {
		if (poll_state_synchronize_rcu(oldstate))
			return true;
		msleep(RCU_GP_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

static bool rcu_gp_test_wait_full(struct rcu_gp_seq *gsp)
{
	unsigned long deadline = jiffies + RCU_GP_TEST_TIMEOUT;

	do {
		if (poll_state_synchronize_rcu_full(gsp))
			return true;
		msleep(RCU_GP_TEST_POLL_MS);
	} while (time_before(jiffies, deadline));

	return false;
}

#ifdef CONFIG_RUST_RCU_GP_STATE
static u32 rcu_gp_test_count(u32 entry, u32 stage)
{
	return rust_rcu_gp_state_test_count(entry, stage);
}
#endif

#ifndef CONFIG_RUST_RCU_GP_STATE
static void rcu_gp_test_exercise_entries(struct kunit *test)
{
	struct rcu_gp_seq gsp;
	unsigned long oldstate;

	rust_rcu_gp_state_test_flush_work();
	oldstate = get_state_synchronize_rcu();
	KUNIT_EXPECT_NE(test, 0UL, oldstate);

	get_state_synchronize_rcu_full(&gsp);
	KUNIT_EXPECT_NE(test, 0UL, gsp.norm);
	KUNIT_EXPECT_NE(test, 0UL, gsp.exp);

	oldstate = start_poll_synchronize_rcu();
	KUNIT_ASSERT_TRUE(test, rcu_gp_test_wait_single(oldstate));
	cond_synchronize_rcu(oldstate);

	start_poll_synchronize_rcu_full(&gsp);
	KUNIT_ASSERT_TRUE(test, rcu_gp_test_wait_full(&gsp));
	cond_synchronize_rcu_full(&gsp);

	synchronize_rcu();

	oldstate = start_poll_synchronize_rcu_expedited();
	KUNIT_ASSERT_TRUE(test, rcu_gp_test_wait_single(oldstate));
	cond_synchronize_rcu_expedited(oldstate);
	rust_rcu_gp_state_test_flush_work();

	start_poll_synchronize_rcu_expedited_full(&gsp);
	KUNIT_ASSERT_TRUE(test, rcu_gp_test_wait_full(&gsp));
	cond_synchronize_rcu_expedited_full(&gsp);
	rust_rcu_gp_state_test_flush_work();

	synchronize_rcu_expedited();

	get_completed_synchronize_rcu_full(&gsp);
	KUNIT_EXPECT_EQ(test, RCU_GP_COMPLETED, gsp.norm);
	KUNIT_EXPECT_EQ(test, RCU_GP_COMPLETED, gsp.exp);
}
#endif

static void rcu_gp_test_policy(struct kunit *test)
{
	struct rcu_gp_seq gsp;

	KUNIT_EXPECT_EQ(test, RCU_GP_COMPLETED,
			get_completed_synchronize_rcu());
	KUNIT_EXPECT_TRUE(test, poll_state_synchronize_rcu(RCU_GP_COMPLETED));

	get_completed_synchronize_rcu_full(&gsp);
	KUNIT_EXPECT_EQ(test, RCU_GP_COMPLETED, gsp.norm);
	KUNIT_EXPECT_EQ(test, RCU_GP_COMPLETED, gsp.exp);
	KUNIT_EXPECT_TRUE(test, poll_state_synchronize_rcu_full(&gsp));

	gsp.norm = RCU_GP_COMPLETED;
	gsp.exp = RCU_GP_NOT_TRACKED;
	KUNIT_EXPECT_TRUE(test, poll_state_synchronize_rcu_full(&gsp));

#ifdef CONFIG_RUST_RCU_GP_STATE
	KUNIT_EXPECT_TRUE(test, rust_rcu_gp_state_test_policy());
#endif
}

static void rcu_gp_test_native_entries(struct kunit *test)
{
#ifdef CONFIG_RUST_RCU_GP_STATE
	const unsigned int last_entry =
		RUST_RCU_GP_ENTRY_COND_SYNCHRONIZE_EXPEDITED_FULL;
	unsigned int entry;
	unsigned int count;
	s64 ret;

	rust_rcu_gp_state_test_flush_work();
	rust_rcu_gp_state_test_reset();
	for (entry = 1; entry <= last_entry; entry++) {
		ret = rust_rcu_gp_state_test_run(entry);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		if (entry == RUST_RCU_GP_ENTRY_START_POLL_EXPEDITED ||
		    entry == RUST_RCU_GP_ENTRY_START_POLL_EXPEDITED_FULL) {
			rust_rcu_gp_state_test_flush_work();
		}
	}

	count = rcu_gp_test_count(last_entry, RUST_RCU_GP_STAGE_ENTRY);
	KUNIT_EXPECT_EQ(test, 1U, count);
	KUNIT_EXPECT_TRUE(test, rust_rcu_gp_state_test_observe_all());
	KUNIT_EXPECT_TRUE(test, rust_rcu_gp_state_test_state_clear());
#else
	rcu_gp_test_exercise_entries(test);
#endif
}

#ifdef CONFIG_RUST_RCU_GP_STATE
static void rcu_gp_test_failure_matrix(struct kunit *test)
{
	unsigned int entry;
	unsigned int count;
	s64 ret;

	rust_rcu_gp_state_test_flush_work();
	for (entry = RUST_RCU_GP_ENTRY_SYNCHRONIZE;
	     entry <= RUST_RCU_GP_ENTRY_COND_SYNCHRONIZE_EXPEDITED_FULL;
	     entry++) {
		rust_rcu_gp_state_test_reset();
		rust_rcu_gp_state_test_fail_next(entry);
		ret = rust_rcu_gp_state_test_run(entry);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_ENTRY);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 0U, count);
		count = rust_rcu_gp_state_test_failures();
		KUNIT_EXPECT_EQ(test, 1U, count);
		KUNIT_EXPECT_TRUE(test, rust_rcu_gp_state_test_state_clear());
	}
}

static void rcu_gp_test_rollback_and_retry(struct kunit *test)
{
	unsigned int entry;
	unsigned int count;
	s64 ret;

	rust_rcu_gp_state_test_flush_work();
	for (entry = RUST_RCU_GP_ENTRY_SYNCHRONIZE;
	     entry <= RUST_RCU_GP_ENTRY_COND_SYNCHRONIZE_EXPEDITED_FULL;
	     entry++) {
		rust_rcu_gp_state_test_reset();
		rust_rcu_gp_state_test_fail_stage(entry,
						  RUST_RCU_GP_STAGE_PROGRESS);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ_MSG(test, 0U, count,
				    "entry %u retained progress", entry);
		ret = rust_rcu_gp_state_test_run(entry);

		KUNIT_EXPECT_EQ_MSG(test, -EIO, (long)ret,
				    "entry %u failure result", entry);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_ENTRY);
		KUNIT_EXPECT_EQ_MSG(test, 1U, count, "entry %u entries", entry);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 0U, count);
		count = rust_rcu_gp_state_test_failures();
		KUNIT_EXPECT_EQ(test, 1U, count);
		KUNIT_EXPECT_TRUE(test, rust_rcu_gp_state_test_state_clear());

		ret = rust_rcu_gp_state_test_run(entry);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		count = rcu_gp_test_count(entry, RUST_RCU_GP_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 1U, count);
		if (entry == RUST_RCU_GP_ENTRY_START_POLL_EXPEDITED ||
		    entry == RUST_RCU_GP_ENTRY_START_POLL_EXPEDITED_FULL) {
			rust_rcu_gp_state_test_flush_work();
		}
	}
}
#endif

static int rcu_gp_test_worker(void *data)
{
	struct rcu_gp_test_worker *worker = data;
	struct rcu_gp_seq gsp;
	unsigned long oldstate;
	unsigned int iteration;

	for (iteration = 0; iteration < RCU_GP_TEST_ITERATIONS; iteration++) {
		oldstate = start_poll_synchronize_rcu();
		if (!rcu_gp_test_wait_single(oldstate)) {
			worker->error = 1;
			break;
		}
		cond_synchronize_rcu(oldstate);

		start_poll_synchronize_rcu_expedited_full(&gsp);
		if (!rcu_gp_test_wait_full(&gsp)) {
			worker->error = 2;
			break;
		}
		cond_synchronize_rcu_expedited_full(&gsp);
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void rcu_gp_test_concurrent(struct kunit *test)
{
	struct rcu_gp_test_worker workers[RCU_GP_TEST_WORKERS];
	struct task_struct *tasks[RCU_GP_TEST_WORKERS];
	unsigned long timeout;
	unsigned int index;

#ifdef CONFIG_RUST_RCU_GP_STATE
	rust_rcu_gp_state_test_flush_work();
	rust_rcu_gp_state_test_reset();
#endif

	for (index = 0; index < RCU_GP_TEST_WORKERS; index++) {
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(rcu_gp_test_worker, &workers[index],
					   "rcu-gp-test-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < RCU_GP_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      RCU_GP_TEST_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}
	rust_rcu_gp_state_test_flush_work();

#ifdef CONFIG_RUST_RCU_GP_STATE
	unsigned int count;

	count = rcu_gp_test_count(RUST_RCU_GP_ENTRY_START_POLL,
				  RUST_RCU_GP_STAGE_ENTRY);
	KUNIT_EXPECT_EQ(test, RCU_GP_TEST_WORKERS * RCU_GP_TEST_ITERATIONS,
			count);
	count = rcu_gp_test_count(RUST_RCU_GP_ENTRY_START_POLL,
				  RUST_RCU_GP_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, RCU_GP_TEST_WORKERS * RCU_GP_TEST_ITERATIONS,
			count);
	KUNIT_EXPECT_TRUE(test, rust_rcu_gp_state_test_state_clear());
#endif
}

/* clang-format off */
static struct kunit_case rcu_gp_test_cases[] = {
	KUNIT_CASE(rcu_gp_test_policy),
	KUNIT_CASE(rcu_gp_test_native_entries),
#ifdef CONFIG_RUST_RCU_GP_STATE
	KUNIT_CASE(rcu_gp_test_failure_matrix),
	KUNIT_CASE(rcu_gp_test_rollback_and_retry),
#endif
	KUNIT_CASE(rcu_gp_test_concurrent),
	{}
};

static struct kunit_suite rcu_gp_test_suite = {
	.name = "rcu-gp-state",
	.test_cases = rcu_gp_test_cases,
};

kunit_test_suite(rcu_gp_test_suite);
MODULE_DESCRIPTION("KUnit tests for native Tree RCU grace-period state");
MODULE_LICENSE("GPL");
