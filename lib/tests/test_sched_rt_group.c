// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>
#include <linux/sched/rt.h>

struct sched_rt_group_worker {
	struct completion started;
	struct completion progressed;
	atomic_t loops;
};

static int sched_rt_group_worker_fn(void *data)
{
	struct sched_rt_group_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
		complete(&worker->progressed);
	}

	return 0;
}

static struct task_struct *
sched_rt_group_create_worker(struct kunit *test,
			     struct sched_rt_group_worker *worker)
{
	struct task_struct *task;

	init_completion(&worker->started);
	init_completion(&worker->progressed);
	atomic_set(&worker->loops, 0);
	task = kthread_create(sched_rt_group_worker_fn, worker,
			      "sched-rt-group-test");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	sched_set_fifo(task);

	return task;
}

static void sched_rt_group_start_workers(struct kunit *test,
					 struct sched_rt_group_worker *workers,
					 struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++)
		tasks[i] = sched_rt_group_create_worker(test, &workers[i]);

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++) {
		wait_for_completion(&workers[i].progressed);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 1);
	}
}

static void sched_rt_group_real_task(struct kunit *test)
{
	struct sched_rt_group_worker worker;
	struct task_struct *task;

	sched_rt_group_start_workers(test, &worker, &task, 1);
}

static void sched_rt_group_concurrent(struct kunit *test)
{
	struct sched_rt_group_worker workers[4];
	struct task_struct *tasks[4];

	sched_rt_group_start_workers(test, workers, tasks, ARRAY_SIZE(workers));
}

static void sched_rt_group_repeat(struct kunit *test)
{
	struct sched_rt_group_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_rt_group_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_RT_GROUP_STATE
static void sched_rt_group_runtime_conversion(struct kunit *test)
{
	struct rust_rtg_runtime_us_result result;

	result = rust_rtg_test_runtime_us(-1);
	KUNIT_EXPECT_EQ(test, U64_MAX, result.runtime);
	KUNIT_EXPECT_TRUE(test, result.valid);

	result = rust_rtg_test_runtime_us(1000);
	KUNIT_EXPECT_EQ(test, 1000000, result.runtime);
	KUNIT_EXPECT_TRUE(test, result.valid);

	result = rust_rtg_test_runtime_us(-2);
	KUNIT_EXPECT_EQ(test, U64_MAX, result.runtime);
	KUNIT_EXPECT_TRUE(test, result.valid);

	result = rust_rtg_test_runtime_us(S64_MAX);
	KUNIT_EXPECT_EQ(test, 0, result.runtime);
	KUNIT_EXPECT_FALSE(test, result.valid);

	KUNIT_EXPECT_FALSE(test, rust_rtg_test_set_valid(true, 1000, 0, 1000));
	KUNIT_EXPECT_TRUE(test, rust_rtg_test_set_valid(false, 1000, 0, 1000));
	KUNIT_EXPECT_FALSE(test, rust_rtg_test_set_valid(false, 0, 0, 1000));
	KUNIT_EXPECT_FALSE(test,
			   rust_rtg_test_set_valid(false, 1000, 1001, 1000));
	KUNIT_EXPECT_TRUE(test,
			  rust_rtg_test_set_valid(false, 1000, U64_MAX, 1000));
}

static void sched_rt_group_excess_policy(struct kunit *test)
{
	u32 action;

	action = rust_rtg_test_exceeded(true, false, 100, 1000, 101, 1000);
	KUNIT_EXPECT_EQ(test, RUST_RTG_EXCEED_THROTTLE, action);
	action = rust_rtg_test_exceeded(true, true, 100, 1000, 101, 1000);
	KUNIT_EXPECT_EQ(test, RUST_RTG_EXCEED_KEEP, action);
	action = rust_rtg_test_exceeded(false, false, 100, 1000, 101, 0);
	KUNIT_EXPECT_EQ(test, RUST_RTG_EXCEED_ZERO_RUNTIME, action);
	action = rust_rtg_test_exceeded(false, false, 100, 1000, 101, 1000);
	KUNIT_EXPECT_EQ(test,
			RUST_RTG_EXCEED_THROTTLE | RUST_RTG_EXCEED_REQUEUE,
			action);
	action = rust_rtg_test_exceeded(false, false, 100, 1000, 100, 1000);
	KUNIT_EXPECT_EQ(test, RUST_RTG_EXCEED_KEEP, action);
	action = rust_rtg_test_exceeded(false, false, 1000, 1000, 1001, 1000);
	KUNIT_EXPECT_EQ(test, RUST_RTG_EXCEED_KEEP, action);
}

static void sched_rt_group_borrow_policy(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_rtg_test_balance(true, 101, 100));
	KUNIT_EXPECT_FALSE(test, rust_rtg_test_balance(false, 101, 100));
	KUNIT_EXPECT_FALSE(test, rust_rtg_test_balance(true, 100, 100));
}

static void sched_rt_group_attach_policy(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_rtg_test_can_attach(true, true, 0));
	KUNIT_EXPECT_TRUE(test, rust_rtg_test_can_attach(true, false, 0));
	KUNIT_EXPECT_TRUE(test, rust_rtg_test_can_attach(false, true, 0));
	KUNIT_EXPECT_TRUE(test, rust_rtg_test_can_attach(true, true, 1));
}

static void sched_rt_group_stage_order(struct kunit *test)
{
	unsigned int stage;

	rust_rtg_test_reset();
	rust_rtg_test_observe_all();
	for (stage = 0; stage < RUST_RTG_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GT(test, rust_rtg_test_count(stage), 0);
	KUNIT_EXPECT_EQ(test, 0, rust_rtg_test_failure_count());
}

static void sched_rt_group_failure_injection(struct kunit *test)
{
	unsigned int stage = RUST_RTG_STAGE_PERIOD_RUNTIME;
	unsigned int wrong_stage = RUST_RTG_STAGE_PERIOD_ENTRY;

	rust_rtg_test_reset();
	rust_rtg_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, 0, rust_rtg_test_failure_count());
	KUNIT_EXPECT_FALSE(test, rust_rtg_test_should_fail(wrong_stage));
	KUNIT_EXPECT_TRUE(test, rust_rtg_test_should_fail(stage));
	KUNIT_EXPECT_FALSE(test, rust_rtg_test_should_fail(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_rtg_test_failure_count());
}
#endif

static struct kunit_case sched_rt_group_cases[] = {
	KUNIT_CASE(sched_rt_group_real_task),
	KUNIT_CASE(sched_rt_group_concurrent),
	KUNIT_CASE(sched_rt_group_repeat),
#ifdef CONFIG_RUST_SCHED_RT_GROUP_STATE
	KUNIT_CASE(sched_rt_group_runtime_conversion),
	KUNIT_CASE(sched_rt_group_excess_policy),
	KUNIT_CASE(sched_rt_group_borrow_policy),
	KUNIT_CASE(sched_rt_group_attach_policy),
	KUNIT_CASE(sched_rt_group_stage_order),
	KUNIT_CASE(sched_rt_group_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_rt_group_suite = {
	.name = "sched_rt_group",
	.test_cases = sched_rt_group_cases,
};

kunit_test_suite(sched_rt_group_suite);
