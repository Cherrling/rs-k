// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_cfs_bandwidth_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_cfs_bandwidth_worker_fn(void *data)
{
	struct sched_cfs_bandwidth_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_cfs_bandwidth_start_workers(struct kunit *test,
				  struct sched_cfs_bandwidth_worker *workers,
				  struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_cfs_bandwidth_worker_fn,
					  &workers[i], "cfs-bandwidth-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
	}
}

static void sched_cfs_bandwidth_real_task(struct kunit *test)
{
	struct sched_cfs_bandwidth_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE
	unsigned int account_count;
	unsigned int account_stage =
		RUST_SCHED_CFS_BANDWIDTH_STAGE_ACCOUNT_ENTRY;
#endif

#ifdef CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE
	rust_cfsb_test_reset();
#endif
	sched_cfs_bandwidth_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE
	account_count = rust_cfsb_test_count(account_stage);
	KUNIT_EXPECT_GT(test, account_count, 0);
#endif
}

static void sched_cfs_bandwidth_concurrent(struct kunit *test)
{
	struct sched_cfs_bandwidth_worker workers[4];
	struct task_struct *tasks[4];

	sched_cfs_bandwidth_start_workers(test, workers, tasks,
					  ARRAY_SIZE(workers));
}

static void sched_cfs_bandwidth_repeat(struct kunit *test)
{
	struct sched_cfs_bandwidth_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_cfs_bandwidth_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE
static void sched_cfs_bandwidth_refill_state(struct kunit *test)
{
	struct rust_sched_cfs_bandwidth_refill_result result;

	result = rust_cfsb_test_refill(RUST_SCHED_CFS_BANDWIDTH_RUNTIME_INF, 10,
				       20, 30, 40, 50);
	KUNIT_EXPECT_EQ(test, 10, result.runtime);
	KUNIT_EXPECT_EQ(test, 20, result.runtime_snap);
	KUNIT_EXPECT_EQ(test, 40, result.burst_time);
	KUNIT_EXPECT_EQ(test, 50, result.nr_burst);

	result = rust_cfsb_test_refill(100, 20, 120, 30, 0, 0);
	KUNIT_EXPECT_EQ(test, 120, result.runtime);
	KUNIT_EXPECT_EQ(test, 120, result.runtime_snap);
	KUNIT_EXPECT_EQ(test, 0, result.burst_time);
	KUNIT_EXPECT_EQ(test, 0, result.nr_burst);

	result = rust_cfsb_test_refill(100, 100, 500, 50, 0, 0);
	KUNIT_EXPECT_EQ(test, 150, result.runtime);
	KUNIT_EXPECT_EQ(test, 150, result.runtime_snap);
	KUNIT_EXPECT_EQ(test, 300, result.burst_time);
	KUNIT_EXPECT_EQ(test, 1, result.nr_burst);
}

static void sched_cfs_bandwidth_assign_state(struct kunit *test)
{
	struct rust_sched_cfs_bandwidth_assign_result result;
	bool consume;

	result = rust_cfsb_test_assign(100, 50, 10, -5);
	KUNIT_EXPECT_EQ(test, 35, result.runtime);
	KUNIT_EXPECT_EQ(test, 10, result.runtime_remaining);
	KUNIT_EXPECT_TRUE(test, result.actions &
					RUST_SCHED_CFS_BANDWIDTH_ASSIGN_START);
	consume = result.actions & RUST_SCHED_CFS_BANDWIDTH_ASSIGN_CONSUME;
	KUNIT_EXPECT_TRUE(test, consume);

	result = rust_cfsb_test_assign(RUST_SCHED_CFS_BANDWIDTH_RUNTIME_INF, 0,
				       20, -5);
	KUNIT_EXPECT_EQ(test, 0, result.runtime);
	KUNIT_EXPECT_EQ(test, 20, result.runtime_remaining);
	KUNIT_EXPECT_TRUE(test,
			  result.actions &
				  RUST_SCHED_CFS_BANDWIDTH_ASSIGN_INFINITE);
	KUNIT_EXPECT_FALSE(test, result.actions &
					 RUST_SCHED_CFS_BANDWIDTH_ASSIGN_START);
}

static void sched_cfs_bandwidth_account_state(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 10, rust_cfsb_test_account(20, 10, false));
	KUNIT_EXPECT_EQ(test, 0, rust_cfsb_test_account(10, 10, false));
	KUNIT_EXPECT_EQ(test, -1, rust_cfsb_test_account(10, 11, false));
	KUNIT_EXPECT_EQ(test, 0, rust_cfsb_test_account(10, 10, true));
}

static void sched_cfs_bandwidth_period_state(struct kunit *test)
{
	struct rust_sched_cfs_bandwidth_period_result result;

	result = rust_cfsb_test_period(RUST_SCHED_CFS_BANDWIDTH_RUNTIME_INF,
				       true, false, 2, 3, 4);
	KUNIT_EXPECT_TRUE(test,
			  result.actions &
				  RUST_SCHED_CFS_BANDWIDTH_PERIOD_DEACTIVATE);
	KUNIT_EXPECT_EQ(test, 3, result.nr_periods);

	result = rust_cfsb_test_period(100, false, false, 2, 3, 4);
	KUNIT_EXPECT_TRUE(test, result.actions &
					RUST_SCHED_CFS_BANDWIDTH_PERIOD_REFILL);
	KUNIT_EXPECT_TRUE(test, result.actions &
					RUST_SCHED_CFS_BANDWIDTH_PERIOD_IDLE);
	KUNIT_EXPECT_EQ(test, 5, result.nr_periods);
	KUNIT_EXPECT_EQ(test, 1, result.idle);

	result = rust_cfsb_test_period(100, true, true, 2, 3, 4);
	KUNIT_EXPECT_TRUE(test,
			  result.actions &
				  RUST_SCHED_CFS_BANDWIDTH_PERIOD_DISTRIBUTE);
	KUNIT_EXPECT_EQ(test, 5, result.nr_periods);
	KUNIT_EXPECT_EQ(test, 6, result.nr_throttled);
	KUNIT_EXPECT_EQ(test, 0, result.idle);

	KUNIT_EXPECT_TRUE(test, rust_cfsb_test_period_distribute(true, 1));
	KUNIT_EXPECT_FALSE(test, rust_cfsb_test_period_distribute(false, 1));
	KUNIT_EXPECT_FALSE(test, rust_cfsb_test_period_distribute(true, 0));
}

static void sched_cfs_bandwidth_slack_state(struct kunit *test)
{
	u32 action;

	KUNIT_EXPECT_EQ(test, 1,
			rust_cfsb_test_slack(100, 200, 100, true, false));
	KUNIT_EXPECT_EQ(test, 2,
			rust_cfsb_test_slack(100, 200, 100, false, false));
	KUNIT_EXPECT_EQ(test, 0,
			rust_cfsb_test_slack(100, 100, 100, false, false));
	action = rust_cfsb_test_slack(RUST_SCHED_CFS_BANDWIDTH_RUNTIME_INF, 200,
				      100, false, false);
	KUNIT_EXPECT_EQ(test, 0, action);
}

static void sched_cfs_bandwidth_return_state(struct kunit *test)
{
	struct rust_sched_cfs_bandwidth_return_result result;

	result = rust_cfsb_test_return(100, 0, 5000000, 5000000, true, false,
				       false);
	KUNIT_EXPECT_EQ(test, 4000000, result.runtime);
	KUNIT_EXPECT_EQ(test, 1000000, result.runtime_remaining);
	KUNIT_EXPECT_TRUE(test, result.actions &
					RUST_SCHED_CFS_BANDWIDTH_RETURN_BURST);
	KUNIT_EXPECT_FALSE(test, result.actions &
					 RUST_SCHED_CFS_BANDWIDTH_RETURN_SLACK);

	result = rust_cfsb_test_return(100, 0, 8000000, 5000000, false, false,
				       false);
	KUNIT_EXPECT_EQ(test, 7000000, result.runtime);
	KUNIT_EXPECT_TRUE(test, result.actions &
					RUST_SCHED_CFS_BANDWIDTH_RETURN_SLACK);

	result = rust_cfsb_test_return(100, 0, 1000000, 5000000, false, false,
				       false);
	KUNIT_EXPECT_EQ(test, 0, result.actions);
	KUNIT_EXPECT_EQ(test, 1000000, result.runtime_remaining);

	result = rust_cfsb_test_return(100, 0, 8000000, 5000000, false, true,
				       false);
	KUNIT_EXPECT_FALSE(test, result.actions &
					 RUST_SCHED_CFS_BANDWIDTH_RETURN_SLACK);

	result = rust_cfsb_test_return(100, 0, 8000000, 5000000, false, false,
				       true);
	KUNIT_EXPECT_FALSE(test, result.actions &
					 RUST_SCHED_CFS_BANDWIDTH_RETURN_SLACK);
}

static void sched_cfs_bandwidth_start_and_leaf_state(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_cfsb_test_start(false));
	KUNIT_EXPECT_FALSE(test, rust_cfsb_test_start(true));
	KUNIT_EXPECT_EQ(test, 1, rust_cfsb_test_leaf(true, false));
	KUNIT_EXPECT_EQ(test, 0, rust_cfsb_test_leaf(true, true));
	KUNIT_EXPECT_EQ(test, 2, rust_cfsb_test_leaf(false, false));
}

static void sched_cfs_bandwidth_stage_order(struct kunit *test)
{
	unsigned int stage;

	rust_cfsb_test_reset();
	rust_cfsb_test_observe_all();
	for (stage = 0; stage < RUST_SCHED_CFS_BANDWIDTH_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GT(test, rust_cfsb_test_count(stage), 0);
	KUNIT_EXPECT_EQ(test, 0, rust_cfsb_test_failure_count());
}

static void sched_cfs_bandwidth_failure_injection(struct kunit *test)
{
	unsigned int stage = RUST_SCHED_CFS_BANDWIDTH_STAGE_PERIOD_DISTRIBUTE;
	unsigned int wrong_stage = RUST_SCHED_CFS_BANDWIDTH_STAGE_PERIOD_ENTRY;
	bool consumed;

	rust_cfsb_test_reset();
	rust_cfsb_test_fail_next(stage);
	consumed = rust_cfsb_test_should_fail(wrong_stage);
	KUNIT_EXPECT_FALSE(test, consumed);
	consumed = rust_cfsb_test_should_fail(stage);
	KUNIT_EXPECT_TRUE(test, consumed);
	consumed = rust_cfsb_test_should_fail(stage);
	KUNIT_EXPECT_FALSE(test, consumed);
	KUNIT_EXPECT_EQ(test, 1, rust_cfsb_test_failure_count());
}
#endif

static struct kunit_case sched_cfs_bandwidth_cases[] = {
	KUNIT_CASE(sched_cfs_bandwidth_real_task),
	KUNIT_CASE(sched_cfs_bandwidth_concurrent),
	KUNIT_CASE(sched_cfs_bandwidth_repeat),
#ifdef CONFIG_RUST_SCHED_CFS_BANDWIDTH_STATE
	KUNIT_CASE(sched_cfs_bandwidth_refill_state),
	KUNIT_CASE(sched_cfs_bandwidth_assign_state),
	KUNIT_CASE(sched_cfs_bandwidth_account_state),
	KUNIT_CASE(sched_cfs_bandwidth_period_state),
	KUNIT_CASE(sched_cfs_bandwidth_slack_state),
	KUNIT_CASE(sched_cfs_bandwidth_return_state),
	KUNIT_CASE(sched_cfs_bandwidth_start_and_leaf_state),
	KUNIT_CASE(sched_cfs_bandwidth_stage_order),
	KUNIT_CASE(sched_cfs_bandwidth_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_cfs_bandwidth_suite = {
	.name = "sched_cfs_bandwidth",
	.test_cases = sched_cfs_bandwidth_cases,
};

kunit_test_suite(sched_cfs_bandwidth_suite);
