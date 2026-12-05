// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_fair_dequeue_worker {
	struct completion started;
	atomic_t loops;
};

#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
enum sched_fair_dequeue_test_stage {
	TEST_STAGE_ENTRY = RUST_SCHED_FAIR_DEQUEUE_STAGE_ENTRY,
	TEST_STAGE_HIERARCHY = RUST_SCHED_FAIR_DEQUEUE_STAGE_HIERARCHY,
	TEST_STAGE_RETURN = RUST_SCHED_FAIR_DEQUEUE_STAGE_RETURN,
};
#endif

static int sched_fair_dequeue_worker_fn(void *data)
{
	struct sched_fair_dequeue_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_fair_dequeue_start_workers(struct kunit *test,
				 struct sched_fair_dequeue_worker *workers,
				 struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_fair_dequeue_worker_fn,
					  &workers[i], "fair-dequeue-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_fair_dequeue_real_task(struct kunit *test)
{
	struct sched_fair_dequeue_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
	rust_sched_fair_dequeue_test_reset();
#endif
	sched_fair_dequeue_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
	count = rust_sched_fair_dequeue_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_sched_fair_dequeue_test_count(TEST_STAGE_RETURN);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
}

static void sched_fair_dequeue_concurrent(struct kunit *test)
{
	struct sched_fair_dequeue_worker workers[4];
	struct task_struct *tasks[4];
	int i;
#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
	rust_sched_fair_dequeue_test_reset();
#endif
	sched_fair_dequeue_start_workers(test, workers, tasks,
					 ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
	count = rust_sched_fair_dequeue_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 4);
	count = rust_sched_fair_dequeue_test_count(TEST_STAGE_RETURN);
	KUNIT_EXPECT_GT(test, count, 4);
#endif
}

static void sched_fair_dequeue_repeat(struct kunit *test)
{
	struct sched_fair_dequeue_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_fair_dequeue_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
static void sched_fair_dequeue_delay_candidate(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_dequeue_test_candidate(true, false));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_dequeue_test_candidate(true, true));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_dequeue_test_candidate(false,
									false));
}

static void sched_fair_dequeue_delay_plan(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_sched_fair_dequeue_test_delay(true, true,
								   false));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_dequeue_test_delay(true, true,
								    true));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_dequeue_test_delay(false, true,
								    false));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_dequeue_test_delay(true, false,
								    false));
}

static void sched_fair_dequeue_hierarchy_plan(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_dequeue_test_hierarchy(true, false));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_dequeue_test_hierarchy(true, true));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_dequeue_test_hierarchy(false,
									false));
}

static void sched_fair_dequeue_post_plan(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_sched_fair_dequeue_test_rel(true, false));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_dequeue_test_rel(true, true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_dequeue_test_rel(false, false));

	KUNIT_EXPECT_TRUE(test, rust_sched_fair_dequeue_test_idle(false, true));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_dequeue_test_idle(true, true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_dequeue_test_idle(false, false));
}

static void sched_fair_dequeue_failure_injection(struct kunit *test)
{
	struct sched_fair_dequeue_worker worker;
	struct task_struct *task;
	unsigned int target = TEST_STAGE_ENTRY;
	unsigned int miss_stage = RUST_SCHED_FAIR_DEQUEUE_STAGE_COUNT;
	bool consumed;

	rust_sched_fair_dequeue_test_reset();
	rust_sched_fair_dequeue_test_fail_next(target);
	sched_fair_dequeue_start_workers(test, &worker, &task, 1);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_fair_dequeue_test_failure_count());
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_dequeue_test_should_fail(target));

	rust_sched_fair_dequeue_test_fail_next(miss_stage);
	consumed = rust_sched_fair_dequeue_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_FALSE(test, consumed);
	consumed = rust_sched_fair_dequeue_test_should_fail(miss_stage);
	KUNIT_EXPECT_TRUE(test, consumed);
	consumed = rust_sched_fair_dequeue_test_should_fail(miss_stage);
	KUNIT_EXPECT_FALSE(test, consumed);
}
#endif

static struct kunit_case sched_fair_dequeue_cases[] = {
	KUNIT_CASE(sched_fair_dequeue_real_task),
	KUNIT_CASE(sched_fair_dequeue_concurrent),
	KUNIT_CASE(sched_fair_dequeue_repeat),
#ifdef CONFIG_RUST_SCHED_FAIR_DEQUEUE
	KUNIT_CASE(sched_fair_dequeue_delay_candidate),
	KUNIT_CASE(sched_fair_dequeue_delay_plan),
	KUNIT_CASE(sched_fair_dequeue_hierarchy_plan),
	KUNIT_CASE(sched_fair_dequeue_post_plan),
	KUNIT_CASE(sched_fair_dequeue_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_fair_dequeue_suite = {
	.name = "sched_fair_dequeue",
	.test_cases = sched_fair_dequeue_cases,
};

kunit_test_suite(sched_fair_dequeue_suite);
