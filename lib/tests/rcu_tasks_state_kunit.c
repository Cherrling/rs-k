// SPDX-License-Identifier: GPL-2.0-only
/*
 * Tests for the direct Rust definitions of classic Tasks RCU state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/rcu-tasks-state-rust.h>
#include <linux/sched.h>

#define RCU_TASKS_TEST_TIMEOUT (20 * HZ)
#define RCU_TASKS_TEST_WORKERS 4
#define RCU_TASKS_TEST_ITERATIONS 4

struct rcu_tasks_test_worker {
	unsigned int error;
	struct completion done;
};

static atomic_t rcu_tasks_test_callbacks = ATOMIC_INIT(0);

static void rcu_tasks_test_callback(struct rcu_head *rhp)
{
	atomic_inc(&rcu_tasks_test_callbacks);
}

#ifdef CONFIG_RUST_RCU_TASKS_STATE
static u32 rcu_tasks_test_count(u32 entry, u32 stage)
{
	return rust_rcu_tasks_state_test_count(entry, stage);
}
#endif

static void rcu_tasks_test_policy(struct kunit *test)
{
	struct task_struct *task;
	unsigned long seq = 0;
	int flags = -1;

	rust_rcu_tasks_state_test_flush();
	task = get_rcu_tasks_gp_kthread();
	KUNIT_EXPECT_TRUE(test, task);
	KUNIT_EXPECT_FALSE(test, IS_ERR(task));

	rcu_tasks_get_gp_data(&flags, &seq);
	KUNIT_EXPECT_EQ(test, 0, flags);
	KUNIT_EXPECT_NE(test, 0UL, seq);
}

#ifndef CONFIG_RUST_RCU_TASKS_STATE
static void rcu_tasks_test_exercise_entries(struct kunit *test)
{
	struct rcu_head head;
	unsigned long seq = 0;
	int flags = -1;

	atomic_set(&rcu_tasks_test_callbacks, 0);
	rust_rcu_tasks_state_test_flush();
	call_rcu_tasks(&head, rcu_tasks_test_callback);
	rcu_barrier_tasks();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&rcu_tasks_test_callbacks));
	synchronize_rcu_tasks();
	show_rcu_tasks_classic_gp_kthread();
	rcu_tasks_torture_stats_print("", "");
	rcu_tasks_get_gp_data(&flags, &seq);
	KUNIT_EXPECT_EQ(test, 0, flags);
	KUNIT_EXPECT_NE(test, 0UL, seq);
	exit_tasks_rcu_start();
	exit_tasks_rcu_finish();
	rust_rcu_tasks_state_test_flush();
}

static void rcu_tasks_test_native_entries(struct kunit *test)
{
	rcu_tasks_test_exercise_entries(test);
}
#else
static void rcu_tasks_test_native_entries(struct kunit *test)
{
	struct rcu_head head;
	u32 count;
	s64 ret;

	rust_rcu_tasks_state_test_flush();
	rust_rcu_tasks_state_test_reset();

	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_CALL, &head,
					    rcu_tasks_test_callback);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_SYNCHRONIZE,
					    NULL, NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_BARRIER, NULL,
					    NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_SHOW, NULL,
					    NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_TORTURE, NULL,
					    NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_GET_KTHREAD,
					    NULL, NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_GET_DATA, NULL,
					    NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_EXIT_START,
					    NULL, NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	ret = rust_rcu_tasks_state_test_run(RUST_RCU_TASKS_ENTRY_EXIT_FINISH,
					    NULL, NULL);
	KUNIT_EXPECT_EQ(test, 0LL, ret);

	rust_rcu_tasks_state_test_flush();
	count = rcu_tasks_test_count(RUST_RCU_TASKS_ENTRY_EXIT_FINISH,
				     RUST_RCU_TASKS_STAGE_ENTRY);
	KUNIT_EXPECT_EQ(test, 1U, count);
	KUNIT_EXPECT_TRUE(test, rust_rcu_tasks_state_test_observe_all());
	KUNIT_EXPECT_TRUE(test, rust_rcu_tasks_state_test_state_clear());
}

static void rcu_tasks_test_failure_matrix(struct kunit *test)
{
	struct rcu_head head;
	u32 entry;
	u32 count;
	s64 ret;

	rust_rcu_tasks_state_test_flush();
	for (entry = RUST_RCU_TASKS_ENTRY_CALL;
	     entry <= RUST_RCU_TASKS_ENTRY_EXIT_FINISH; entry++) {
		rust_rcu_tasks_state_test_reset();
		rust_rcu_tasks_state_test_fail_next(entry);
		ret = rust_rcu_tasks_state_test_run(entry, &head,
						    rcu_tasks_test_callback);

		KUNIT_EXPECT_EQ_MSG(test, -EIO, (long)ret,
				    "entry %u failure result", entry);
		count = rcu_tasks_test_count(entry, RUST_RCU_TASKS_STAGE_ENTRY);
		KUNIT_EXPECT_EQ_MSG(test, 1U, count, "entry %u entry count",
				    entry);
		count = rcu_tasks_test_count(entry,
					     RUST_RCU_TASKS_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ_MSG(test, 0U, count, "entry %u complete count",
				    entry);
		count = rust_rcu_tasks_state_test_failures();
		KUNIT_EXPECT_EQ(test, 1U, count);
		KUNIT_EXPECT_TRUE(test,
				  rust_rcu_tasks_state_test_state_clear());

		if (entry == RUST_RCU_TASKS_ENTRY_EXIT_FINISH) {
			struct rcu_head *rhp = &head;
			rcu_callback_t cb = rcu_tasks_test_callback;

			ret = rust_rcu_tasks_state_test_run(entry, rhp, cb);
			KUNIT_EXPECT_EQ(test, 0LL, ret);
		}
	}
	rust_rcu_tasks_state_test_flush();
}

static void rcu_tasks_test_rollback_and_retry(struct kunit *test)
{
	struct rcu_head head;
	const u32 stage = RUST_RCU_TASKS_STAGE_PROGRESS;
	u32 entry;
	u32 count;
	s64 ret;

	rust_rcu_tasks_state_test_flush();
	for (entry = RUST_RCU_TASKS_ENTRY_CALL;
	     entry <= RUST_RCU_TASKS_ENTRY_EXIT_FINISH; entry++) {
		rust_rcu_tasks_state_test_reset();
		rust_rcu_tasks_state_test_fail_stage(entry, stage);
		ret = rust_rcu_tasks_state_test_run(entry, &head,
						    rcu_tasks_test_callback);

		KUNIT_EXPECT_EQ_MSG(test, -EIO, (long)ret,
				    "entry %u rollback result", entry);
		count = rcu_tasks_test_count(entry,
					     RUST_RCU_TASKS_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ_MSG(test, 1U, count, "entry %u progress count",
				    entry);
		count = rcu_tasks_test_count(entry,
					     RUST_RCU_TASKS_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ_MSG(test, 1U, count, "entry %u rollback count",
				    entry);
		count = rcu_tasks_test_count(entry,
					     RUST_RCU_TASKS_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ_MSG(test, 0U, count,
				    "entry %u rollback complete", entry);
		KUNIT_EXPECT_TRUE(test,
				  rust_rcu_tasks_state_test_state_clear());

		ret = rust_rcu_tasks_state_test_run(entry, &head,
						    rcu_tasks_test_callback);
		KUNIT_EXPECT_EQ_MSG(test, 0LL, ret, "entry %u retry result",
				    entry);
		count = rcu_tasks_test_count(entry,
					     RUST_RCU_TASKS_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ_MSG(test, 1U, count, "entry %u retry complete",
				    entry);
	}
	rust_rcu_tasks_state_test_flush();
}
#endif

static int rcu_tasks_test_worker(void *data)
{
	struct rcu_tasks_test_worker *worker = data;
	struct rcu_head head;
	unsigned int iteration;

	for (iteration = 0; iteration < RCU_TASKS_TEST_ITERATIONS;
	     iteration++) {
		call_rcu_tasks(&head, rcu_tasks_test_callback);
		rcu_barrier_tasks();
		synchronize_rcu_tasks();
		if (cond_resched())
			continue;
	}
	complete(&worker->done);
	return 0;
}

static void rcu_tasks_test_concurrent(struct kunit *test)
{
	struct rcu_tasks_test_worker workers[RCU_TASKS_TEST_WORKERS];
	struct task_struct *tasks[RCU_TASKS_TEST_WORKERS];
	unsigned long timeout;
	unsigned int index;
#ifdef CONFIG_RUST_RCU_TASKS_STATE
	const u32 expected = RCU_TASKS_TEST_WORKERS * RCU_TASKS_TEST_ITERATIONS;
	u32 count;
#endif

	atomic_set(&rcu_tasks_test_callbacks, 0);
	rust_rcu_tasks_state_test_flush();
#ifdef CONFIG_RUST_RCU_TASKS_STATE
	rust_rcu_tasks_state_test_reset();
#endif

	for (index = 0; index < RCU_TASKS_TEST_WORKERS; index++) {
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(rcu_tasks_test_worker,
					   &workers[index], "rcu-tasks-test-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < RCU_TASKS_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      RCU_TASKS_TEST_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}
	KUNIT_EXPECT_EQ(test,
			RCU_TASKS_TEST_WORKERS * RCU_TASKS_TEST_ITERATIONS,
			atomic_read(&rcu_tasks_test_callbacks));

#ifdef CONFIG_RUST_RCU_TASKS_STATE
	count = rcu_tasks_test_count(RUST_RCU_TASKS_ENTRY_SYNCHRONIZE,
				     RUST_RCU_TASKS_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ_MSG(test, expected, count,
			    "concurrent synchronize completions");
	count = rcu_tasks_test_count(RUST_RCU_TASKS_ENTRY_BARRIER,
				     RUST_RCU_TASKS_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ_MSG(test, expected, count,
			    "concurrent barrier completions");
	KUNIT_EXPECT_TRUE(test, rust_rcu_tasks_state_test_state_clear());
#endif
	rust_rcu_tasks_state_test_flush();
}

/* clang-format off */
static struct kunit_case rcu_tasks_test_cases[] = {
	KUNIT_CASE(rcu_tasks_test_policy),
	KUNIT_CASE(rcu_tasks_test_native_entries),
#ifdef CONFIG_RUST_RCU_TASKS_STATE
	KUNIT_CASE(rcu_tasks_test_failure_matrix),
	KUNIT_CASE(rcu_tasks_test_rollback_and_retry),
#endif
	KUNIT_CASE(rcu_tasks_test_concurrent),
	{}
};

static struct kunit_suite rcu_tasks_test_suite = {
	.name = "rcu-tasks-state",
	.test_cases = rcu_tasks_test_cases,
};

kunit_test_suite(rcu_tasks_test_suite);
MODULE_DESCRIPTION("KUnit tests for native classic Tasks RCU state");
MODULE_LICENSE("GPL");
