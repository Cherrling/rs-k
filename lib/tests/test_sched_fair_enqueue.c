// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_fair_enqueue_worker {
	struct completion started;
	atomic_t loops;
};

#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
enum sched_fair_enqueue_test_stage {
	TEST_STAGE_ENTRY = RUST_SCHED_FAIR_ENQUEUE_STAGE_ENTRY,
	TEST_STAGE_HIERARCHY = RUST_SCHED_FAIR_ENQUEUE_STAGE_HIERARCHY,
	TEST_STAGE_COMPLETE = RUST_SCHED_FAIR_ENQUEUE_STAGE_COMPLETE,
};
#endif

static int sched_fair_enqueue_worker_fn(void *data)
{
	struct sched_fair_enqueue_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_fair_enqueue_start_workers(struct kunit *test,
				 struct sched_fair_enqueue_worker *workers,
				 struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_fair_enqueue_worker_fn,
					  &workers[i], "fair-enqueue-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_fair_enqueue_real_task(struct kunit *test)
{
	struct sched_fair_enqueue_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
	rust_sched_fair_enqueue_test_reset();
#endif
	sched_fair_enqueue_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
	count = rust_sched_fair_enqueue_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_sched_fair_enqueue_test_count(TEST_STAGE_HIERARCHY);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_sched_fair_enqueue_test_count(TEST_STAGE_COMPLETE);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
}

static void sched_fair_enqueue_concurrent(struct kunit *test)
{
	struct sched_fair_enqueue_worker workers[4];
	struct task_struct *tasks[4];
	int i;
#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
	rust_sched_fair_enqueue_test_reset();
#endif
	sched_fair_enqueue_start_workers(test, workers, tasks,
					 ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
	count = rust_sched_fair_enqueue_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 4);
	count = rust_sched_fair_enqueue_test_count(TEST_STAGE_COMPLETE);
	KUNIT_EXPECT_GT(test, count, 4);
#endif
}

static void sched_fair_enqueue_repeat(struct kunit *test)
{
	struct sched_fair_enqueue_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_fair_enqueue_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
static void sched_fair_enqueue_throttle_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_ENQUEUE_ACTION_THROTTLED,
			rust_sched_fair_enqueue_test_start_plan(true, true,
								false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_ENQUEUE_ACTION_CONTINUE,
			rust_sched_fair_enqueue_test_start_plan(true, false,
								false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_ENQUEUE_ACTION_DELAYED,
			rust_sched_fair_enqueue_test_start_plan(false, false,
								true));
}

static void sched_fair_enqueue_delayed_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_enqueue_test_util_est(true, false));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_enqueue_test_util_est(true, true));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_enqueue_test_util_est(false, false));
}

static void sched_fair_enqueue_entity_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_ENTITY_ENQUEUE,
			rust_sched_fair_enqueue_test_entity_plan(false, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_ENTITY_UPDATE,
			rust_sched_fair_enqueue_test_entity_plan(true, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_ENTITY_REQUEUE,
			rust_sched_fair_enqueue_test_entity_plan(true, true));
}

static void sched_fair_enqueue_post_plan(struct kunit *test)
{
	unsigned int plan;

	plan = rust_sched_fair_enqueue_test_post_plan(false, 0, 1, false);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_POST_REWEIGHT);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_POST_PLACE);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_POST_ENQUEUE);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_POST_DL_SERVER);
	KUNIT_EXPECT_TRUE(test, plan & RUST_SCHED_FAIR_POST_OVERUTILIZED);

	plan = rust_sched_fair_enqueue_test_post_plan(true, 1, 1, true);
	KUNIT_EXPECT_FALSE(test, plan & RUST_SCHED_FAIR_POST_REWEIGHT);
	KUNIT_EXPECT_FALSE(test, plan & RUST_SCHED_FAIR_POST_PLACE);
	KUNIT_EXPECT_FALSE(test, plan & RUST_SCHED_FAIR_POST_ENQUEUE);
	KUNIT_EXPECT_FALSE(test, plan & RUST_SCHED_FAIR_POST_DL_SERVER);
	KUNIT_EXPECT_FALSE(test, plan & RUST_SCHED_FAIR_POST_OVERUTILIZED);
}

static void sched_fair_enqueue_failure_injection(struct kunit *test)
{
	struct sched_fair_enqueue_worker worker;
	struct task_struct *task;
	unsigned int target = TEST_STAGE_HIERARCHY;
	bool consumed;

	rust_sched_fair_enqueue_test_reset();
	rust_sched_fair_enqueue_test_fail_next(target);
	sched_fair_enqueue_start_workers(test, &worker, &task, 1);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_fair_enqueue_test_failure_count());
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_enqueue_test_should_fail(target));

	rust_sched_fair_enqueue_test_fail_next(target);
	consumed = rust_sched_fair_enqueue_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_FALSE(test, consumed);
	consumed = rust_sched_fair_enqueue_test_should_fail(target);
	KUNIT_EXPECT_TRUE(test, consumed);
	consumed = rust_sched_fair_enqueue_test_should_fail(target);
	KUNIT_EXPECT_FALSE(test, consumed);
}
#endif

static struct kunit_case sched_fair_enqueue_cases[] = {
	KUNIT_CASE(sched_fair_enqueue_real_task),
	KUNIT_CASE(sched_fair_enqueue_concurrent),
	KUNIT_CASE(sched_fair_enqueue_repeat),
#ifdef CONFIG_RUST_SCHED_FAIR_ENQUEUE
	KUNIT_CASE(sched_fair_enqueue_throttle_plan),
	KUNIT_CASE(sched_fair_enqueue_delayed_plan),
	KUNIT_CASE(sched_fair_enqueue_entity_plan),
	KUNIT_CASE(sched_fair_enqueue_post_plan),
	KUNIT_CASE(sched_fair_enqueue_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_fair_enqueue_suite = {
	.name = "sched_fair_enqueue",
	.test_cases = sched_fair_enqueue_cases,
};

kunit_test_suite(sched_fair_enqueue_suite);
