// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_rt_worker {
	struct completion started;
	atomic_t loops;
};

#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
enum sched_rt_test_stage {
	TEST_STAGE_ENTRY = RUST_SCHED_RT_STAGE_ENTRY,
	TEST_STAGE_WAKE_SNAPSHOT = RUST_SCHED_RT_STAGE_WAKE_SNAPSHOT,
	TEST_STAGE_WAKE_TARGET = RUST_SCHED_RT_STAGE_WAKE_TARGET,
	TEST_STAGE_PICK_ENTITY = RUST_SCHED_RT_STAGE_PICK_ENTITY,
	TEST_STAGE_PICK_TASK = RUST_SCHED_RT_STAGE_PICK_TASK,
	TEST_STAGE_COMPLETE = RUST_SCHED_RT_STAGE_COMPLETE,
};
#endif

static int sched_rt_worker_fn(void *data)
{
	struct sched_rt_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void sched_rt_start_workers(struct kunit *test,
				   struct sched_rt_worker *workers,
				   struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_rt_worker_fn, &workers[i],
					  "sched-rt-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
		sched_set_fifo(tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_rt_real_task(struct kunit *test)
{
	struct sched_rt_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
	rust_sched_rt_test_reset();
#endif
	sched_rt_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
	if (num_online_cpus() > 1) {
		count = rust_sched_rt_test_count(TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
		count = rust_sched_rt_test_count(TEST_STAGE_WAKE_SNAPSHOT);
		KUNIT_EXPECT_GT(test, count, 0);
	}
	count = rust_sched_rt_test_count(TEST_STAGE_PICK_TASK);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
}

static void sched_rt_concurrent(struct kunit *test)
{
	struct sched_rt_worker workers[4];
	struct task_struct *tasks[4];
	int i;
#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
	rust_sched_rt_test_reset();
#endif
	sched_rt_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
	if (num_online_cpus() > 1) {
		count = rust_sched_rt_test_count(TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GE(test, count, ARRAY_SIZE(workers));
	}
	count = rust_sched_rt_test_count(TEST_STAGE_PICK_TASK);
	KUNIT_EXPECT_GE(test, count, ARRAY_SIZE(workers));
#endif
}

static void sched_rt_repeat(struct kunit *test)
{
	struct sched_rt_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_rt_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
static void sched_rt_wake_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_rt_test_wake_search(false, true, true, 1,
							10, 20, false));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_rt_test_wake_search(true, false, false, 0,
							10, 20, true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_rt_test_wake_search(true, true, false, 1,
							10, 20, true));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_rt_test_wake_search(true, true, true, 1,
							10, 20, true));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_rt_test_wake_search(true, true, true, 4,
							20, 20, true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_rt_test_wake_search(true, true, true, 4,
							21, 20, true));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_rt_test_wake_search(true, false, false, 0,
							10, 20, false));
}

static void sched_rt_target_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 7,
			rust_sched_rt_test_target(false, 7, true, 20, 30, 3));
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_rt_test_target(false, 7, false, 20, 30, 3));
	KUNIT_EXPECT_EQ(test, 7,
			rust_sched_rt_test_target(true, 7, false, 20, 30, 3));
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_rt_test_target(true, 7, true, 20, 20, 3));
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_rt_test_target(true, -1, true, 20, 30, 3));
}

static void sched_rt_pick_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_PICK_IDLE,
			rust_sched_rt_test_pick_plan(false, true, true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_PICK_IDLE,
			rust_sched_rt_test_pick_plan(true, false, true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_PICK_DESCEND,
			rust_sched_rt_test_pick_plan(true, true, true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RT_PICK_TASK,
			rust_sched_rt_test_pick_plan(true, true, false));
}

static void sched_rt_failure_injection(struct kunit *test)
{
	struct sched_rt_worker worker;
	struct task_struct *task;
	bool consumed;

	rust_sched_rt_test_reset();
	rust_sched_rt_test_fail_next(TEST_STAGE_WAKE_SNAPSHOT);
	if (num_online_cpus() > 1)
		sched_rt_start_workers(test, &worker, &task, 1);
	else
		rust_sched_rt_test_record(TEST_STAGE_WAKE_SNAPSHOT);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_rt_test_failure_count());
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_rt_test_should_fail(TEST_STAGE_WAKE_SNAPSHOT));

	rust_sched_rt_test_reset();
	rust_sched_rt_test_fail_next(TEST_STAGE_PICK_ENTITY);
	sched_rt_start_workers(test, &worker, &task, 1);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_rt_test_failure_count());

	rust_sched_rt_test_fail_next(TEST_STAGE_WAKE_TARGET);
	consumed = rust_sched_rt_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_FALSE(test, consumed);
	consumed = rust_sched_rt_test_should_fail(TEST_STAGE_WAKE_TARGET);
	KUNIT_EXPECT_TRUE(test, consumed);
	consumed = rust_sched_rt_test_should_fail(TEST_STAGE_WAKE_TARGET);
	KUNIT_EXPECT_FALSE(test, consumed);
}
#endif

static struct kunit_case sched_rt_cases[] = {
	KUNIT_CASE(sched_rt_real_task),
	KUNIT_CASE(sched_rt_concurrent),
	KUNIT_CASE(sched_rt_repeat),
#ifdef CONFIG_RUST_SCHED_RT_PLACE_PICK
	KUNIT_CASE(sched_rt_wake_plan),
	KUNIT_CASE(sched_rt_target_plan),
	KUNIT_CASE(sched_rt_pick_plan),
	KUNIT_CASE(sched_rt_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_rt_suite = {
	.name = "sched_rt_place_pick",
	.test_cases = sched_rt_cases,
};

kunit_test_suite(sched_rt_suite);
