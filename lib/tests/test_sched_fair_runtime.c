// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_fair_runtime_worker {
	struct completion started;
	atomic_t loops;
};

#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
enum sched_fair_runtime_test_stage {
	TEST_STAGE_ENTRY = RUST_SCHED_FAIR_RUNTIME_STAGE_ENTRY,
	TEST_STAGE_RUNTIME = RUST_SCHED_FAIR_RUNTIME_STAGE_RUNTIME,
	TEST_STAGE_HIERARCHY = RUST_SCHED_FAIR_RUNTIME_STAGE_HIERARCHY,
	TEST_STAGE_HIERARCHY_RETURN =
		RUST_SCHED_FAIR_RUNTIME_STAGE_HIERARCHY_RETURN,
};
#endif

static int sched_fair_runtime_worker_fn(void *data)
{
	struct sched_fair_runtime_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_fair_runtime_start_workers(struct kunit *test,
				 struct sched_fair_runtime_worker *workers,
				 struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_fair_runtime_worker_fn,
					  &workers[i], "fair-runtime-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_fair_runtime_real_task(struct kunit *test)
{
	struct sched_fair_runtime_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
	u32 count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
	rust_sched_fair_runtime_test_reset();
#endif
	sched_fair_runtime_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
	count = rust_sched_fair_runtime_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_sched_fair_runtime_test_count(TEST_STAGE_RUNTIME);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
}

static void sched_fair_runtime_concurrent(struct kunit *test)
{
	struct sched_fair_runtime_worker workers[4];
	struct task_struct *tasks[4];
	int i;
#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
	u32 count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
	rust_sched_fair_runtime_test_reset();
#endif
	sched_fair_runtime_start_workers(test, workers, tasks,
					 ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
	count = rust_sched_fair_runtime_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 4);
	count = rust_sched_fair_runtime_test_count(TEST_STAGE_RUNTIME);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
}

static void sched_fair_runtime_repeat(struct kunit *test)
{
	struct sched_fair_runtime_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_fair_runtime_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
static void sched_fair_runtime_delta_plan(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_sched_fair_runtime_test_delta(1));
	KUNIT_EXPECT_TRUE(test, rust_sched_fair_runtime_test_delta(INT_MAX));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_runtime_test_delta(0));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_runtime_test_delta(-1));
}

static void sched_fair_runtime_post_plan(struct kunit *test)
{
	u32 plan;
	u32 task_actions;

	task_actions = RUST_SCHED_FAIR_RUNTIME_ACTION_ROOT |
		       RUST_SCHED_FAIR_RUNTIME_ACTION_VRUNTIME |
		       RUST_SCHED_FAIR_RUNTIME_ACTION_DEADLINE |
		       RUST_SCHED_FAIR_RUNTIME_ACTION_DL_SERVER |
		       RUST_SCHED_FAIR_RUNTIME_ACTION_QUEUE_CHECK;

	plan = rust_sched_fair_runtime_test_plan(false, 4, true, false);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_RUNTIME_ACTION_ACCOUNT_RUNTIME,
			plan);

	plan = rust_sched_fair_runtime_test_plan(true, 1, true, false);
	KUNIT_EXPECT_EQ(test, 0, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_RESCHED);
	KUNIT_EXPECT_EQ(test, 0, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_BUDDIES);
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_FAIR_RUNTIME_ACTION_ACCOUNT_RUNTIME |
				task_actions,
			plan);

	plan = rust_sched_fair_runtime_test_plan(true, 2, true, true);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_RESCHED);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_BUDDIES);

	plan = rust_sched_fair_runtime_test_plan(true, 2, false, false);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_RESCHED);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_BUDDIES);

	plan = rust_sched_fair_runtime_test_plan(true, 2, false, true);
	KUNIT_EXPECT_EQ(test, 0, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_RESCHED);
	KUNIT_EXPECT_EQ(test, 0, plan & RUST_SCHED_FAIR_RUNTIME_ACTION_BUDDIES);
}

static void sched_fair_runtime_failure_injection(struct kunit *test)
{
	struct sched_fair_runtime_worker worker;
	struct task_struct *task;
	u32 target = TEST_STAGE_ENTRY;
	bool consumed;

	rust_sched_fair_runtime_test_reset();
	rust_sched_fair_runtime_test_fail_next(target);
	sched_fair_runtime_start_workers(test, &worker, &task, 1);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_fair_runtime_test_failure_count());
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_runtime_test_should_fail(target));

	rust_sched_fair_runtime_test_fail_next(TEST_STAGE_HIERARCHY_RETURN);
	consumed = rust_sched_fair_runtime_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_FALSE(test, consumed);
	consumed = rust_sched_fair_runtime_test_should_fail(TEST_STAGE_HIERARCHY_RETURN);
	KUNIT_EXPECT_TRUE(test, consumed);
	consumed = rust_sched_fair_runtime_test_should_fail(TEST_STAGE_HIERARCHY_RETURN);
	KUNIT_EXPECT_FALSE(test, consumed);
}
#endif

static struct kunit_case sched_fair_runtime_cases[] = {
	KUNIT_CASE(sched_fair_runtime_real_task),
	KUNIT_CASE(sched_fair_runtime_concurrent),
	KUNIT_CASE(sched_fair_runtime_repeat),
#ifdef CONFIG_RUST_SCHED_FAIR_RUNTIME_ACCOUNTING
	KUNIT_CASE(sched_fair_runtime_delta_plan),
	KUNIT_CASE(sched_fair_runtime_post_plan),
	KUNIT_CASE(sched_fair_runtime_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_fair_runtime_suite = {
	.name = "sched_fair_runtime",
	.test_cases = sched_fair_runtime_cases,
};

kunit_test_suite(sched_fair_runtime_suite);
