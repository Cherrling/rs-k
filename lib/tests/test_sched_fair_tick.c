// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/processor.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

#define TEST_PLAN_ON_RQ			BIT(0)
#define TEST_PLAN_REWEIGHT		BIT(1)
#define TEST_PLAN_QUEUED_RETURN		BIT(2)
#define TEST_PLAN_NUMA			BIT(3)
#define TEST_PLAN_TAIL			BIT(4)

struct sched_fair_tick_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_fair_tick_worker_fn(void *data)
{
	struct sched_fair_tick_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		unsigned long end = jiffies + 1;

		while (time_before(jiffies, end))
			cpu_relax();
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_fair_tick_start_workers(struct kunit *test,
			      struct sched_fair_tick_worker *workers,
			      struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_fair_tick_worker_fn,
					  &workers[i], "fair-tick-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	msleep(20);
	for (i = 0; i < count; i++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_fair_tick_real_task(struct kunit *test)
{
	struct sched_fair_tick_worker worker;
	struct task_struct *task;

#ifdef CONFIG_RUST_SCHED_FAIR_TASK_TICK
	rust_sched_fair_tick_test_reset();
#endif
	sched_fair_tick_start_workers(test, &worker, &task, 1);
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
#ifdef CONFIG_RUST_SCHED_FAIR_TASK_TICK
	unsigned int count;

	count = rust_sched_fair_tick_test_count(RUST_SCHED_FAIR_TICK_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
}

static void sched_fair_tick_concurrent(struct kunit *test)
{
	struct sched_fair_tick_worker workers[4];
	struct task_struct *tasks[4];
	int i;

#ifdef CONFIG_RUST_SCHED_FAIR_TASK_TICK
	rust_sched_fair_tick_test_reset();
#endif
	sched_fair_tick_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_FAIR_TASK_TICK
	unsigned int count;

	count = rust_sched_fair_tick_test_count(RUST_SCHED_FAIR_TICK_STAGE_ENTRY);
	KUNIT_EXPECT_GE(test, count, ARRAY_SIZE(workers));
#endif
}

static void sched_fair_tick_repeat(struct kunit *test)
{
	struct sched_fair_tick_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_fair_tick_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_FAIR_TASK_TICK
static void sched_fair_tick_plan(struct kunit *test)
{
	unsigned int plan;

	plan = rust_sched_fair_tick_test_plan(false, false, false);
	KUNIT_EXPECT_EQ(test, TEST_PLAN_TAIL, plan);
	plan = rust_sched_fair_tick_test_plan(true, true, true);
	KUNIT_EXPECT_EQ(test, TEST_PLAN_ON_RQ | TEST_PLAN_REWEIGHT |
			      TEST_PLAN_QUEUED_RETURN, plan);
	plan = rust_sched_fair_tick_test_plan(false, true, true);
	KUNIT_EXPECT_EQ(test, TEST_PLAN_QUEUED_RETURN, plan);
	plan = rust_sched_fair_tick_test_plan(true, false, true);
	KUNIT_EXPECT_EQ(test, TEST_PLAN_ON_RQ | TEST_PLAN_REWEIGHT |
			      TEST_PLAN_NUMA | TEST_PLAN_TAIL, plan);
}

static void sched_fair_tick_observe_all(struct kunit *test)
{
	unsigned int stage;

	rust_sched_fair_tick_test_reset();
	rust_sched_fair_tick_test_observe_all();
	for (stage = 0; stage < RUST_SCHED_FAIR_TICK_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GE(test, rust_sched_fair_tick_test_count(stage), 1);
	stage = RUST_SCHED_FAIR_TICK_STAGE_COUNT;
	KUNIT_EXPECT_EQ(test, 0, rust_sched_fair_tick_test_count(stage));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_fair_tick_test_failure_count());
}

static void sched_fair_tick_count_bounds(struct kunit *test)
{
	rust_sched_fair_tick_test_reset();
	KUNIT_EXPECT_EQ(test, 0, rust_sched_fair_tick_test_count(UINT_MAX));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_fair_tick_test_failure_count());
}

static void sched_fair_tick_failure_injection(struct kunit *test)
{
	unsigned int count;

	rust_sched_fair_tick_test_reset();
	rust_sched_fair_tick_test_fail_next(RUST_SCHED_FAIR_TICK_STAGE_REWEIGHT);
	rust_sched_fair_tick_test_observe_all();
	KUNIT_EXPECT_EQ(test, 1, rust_sched_fair_tick_test_failure_count());
	count = rust_sched_fair_tick_test_count(RUST_SCHED_FAIR_TICK_STAGE_REWEIGHT);
	KUNIT_EXPECT_GE(test, count, 1);

	rust_sched_fair_tick_test_fail_next(RUST_SCHED_FAIR_TICK_STAGE_CORE_TICK);
	rust_sched_fair_tick_test_observe_all();
	KUNIT_EXPECT_EQ(test, 2, rust_sched_fair_tick_test_failure_count());
	rust_sched_fair_tick_test_fail_next(RUST_SCHED_FAIR_TICK_STAGE_CORE_TICK);
	rust_sched_fair_tick_test_observe_all();
	KUNIT_EXPECT_EQ(test, 3, rust_sched_fair_tick_test_failure_count());
}

static void sched_fair_tick_transition_order(struct kunit *test)
{
	unsigned int count;

	rust_sched_fair_tick_test_reset();
	rust_sched_fair_tick_test_observe_all();
	count = rust_sched_fair_tick_test_count(RUST_SCHED_FAIR_TICK_STAGE_ENTRY);
	KUNIT_EXPECT_GE(test, count, 1);
	count = rust_sched_fair_tick_test_count(RUST_SCHED_FAIR_TICK_STAGE_DONE);
	KUNIT_EXPECT_GE(test, count, 1);
	count = rust_sched_fair_tick_test_count(RUST_SCHED_FAIR_TICK_STAGE_QUEUED_RETURN);
	KUNIT_EXPECT_GE(test, count, 1);
	count = rust_sched_fair_tick_test_count(RUST_SCHED_FAIR_TICK_STAGE_CORE_TICK);
	KUNIT_EXPECT_GE(test, count, 1);
}
#endif

static struct kunit_case sched_fair_tick_cases[] = {
	KUNIT_CASE(sched_fair_tick_real_task),
	KUNIT_CASE(sched_fair_tick_concurrent),
	KUNIT_CASE(sched_fair_tick_repeat),
#ifdef CONFIG_RUST_SCHED_FAIR_TASK_TICK
	KUNIT_CASE(sched_fair_tick_plan),
	KUNIT_CASE(sched_fair_tick_observe_all),
	KUNIT_CASE(sched_fair_tick_count_bounds),
	KUNIT_CASE(sched_fair_tick_failure_injection),
	KUNIT_CASE(sched_fair_tick_transition_order),
#endif
	{}
};

static struct kunit_suite sched_fair_tick_suite = {
	.name = "sched_fair_tick",
	.test_cases = sched_fair_tick_cases,
};

kunit_test_suite(sched_fair_tick_suite);
