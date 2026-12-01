// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_fair_wake_worker {
	struct completion started;
	atomic_t loops;
};

#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
enum sched_fair_wake_test_stage {
	TEST_STAGE_ENTRY = RUST_SCHED_FAIR_WAKE_STAGE_ENTRY,
	TEST_STAGE_WIDE_ENTRY = RUST_SCHED_FAIR_WAKE_STAGE_WIDE_ENTRY,
};
#endif

static int sched_fair_wake_worker_fn(void *data)
{
	struct sched_fair_wake_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_fair_wake_start_workers(struct kunit *test,
			      struct sched_fair_wake_worker *workers,
			      struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_fair_wake_worker_fn,
					  &workers[i], "fair-wake-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_fair_wake_real_task(struct kunit *test)
{
	struct sched_fair_wake_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
	rust_sched_fair_wake_test_reset();
#endif
	sched_fair_wake_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
	if (num_online_cpus() > 1) {
		count = rust_sched_fair_wake_test_count(TEST_STAGE_WIDE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
	}
#endif
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
}

static void sched_fair_wake_concurrent(struct kunit *test)
{
	struct sched_fair_wake_worker workers[4];
	struct task_struct *tasks[4];
	int i;
#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
	rust_sched_fair_wake_test_reset();
#endif
	sched_fair_wake_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
	if (num_online_cpus() > 1) {
		count = rust_sched_fair_wake_test_count(TEST_STAGE_WIDE_ENTRY);
		KUNIT_EXPECT_GE(test, count, ARRAY_SIZE(workers));
	}
#endif
}

static void sched_fair_wake_repeat(struct kunit *test)
{
	struct sched_fair_wake_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_fair_wake_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
static void sched_fair_wake_wide_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_wake_test_wide(8, 3, 4));
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_wake_test_wide(8, 4, 4));
	KUNIT_EXPECT_TRUE(test, rust_sched_fair_wake_test_wide(16, 4, 4));
	KUNIT_EXPECT_TRUE(test, rust_sched_fair_wake_test_wide(4, 16, 4));
}

static void sched_fair_wake_idle_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_fair_wake_test_idle(true, true, true, false,
						       false, 1, 3, 9));
	KUNIT_EXPECT_EQ(test, 1,
			rust_sched_fair_wake_test_idle(true, true, false, false,
						       false, 1, 3, 9));
	KUNIT_EXPECT_EQ(test, 1,
			rust_sched_fair_wake_test_idle(true, false, false, true,
						       true, 1, 3, 9));
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_fair_wake_test_idle(false, false, true,
						       false, false, 1, 3, 9));
	KUNIT_EXPECT_EQ(test, 9,
			rust_sched_fair_wake_test_idle(false, false, false,
						       false, false, 1, 3, 9));
}

static void sched_fair_wake_weight_plan(struct kunit *test)
{
	/* clang-format off */
	KUNIT_EXPECT_EQ(test, 9,
			rust_sched_fair_wake_test_weight(2, 4, 0, 1, 10, 10, 125,
							 false, false, 1, 9));
	KUNIT_EXPECT_EQ(test, 1,
			rust_sched_fair_wake_test_weight(2, 4, 0, 1, 10, 10, 125,
							 false, true, 1, 9));
	KUNIT_EXPECT_EQ(test, 1,
			rust_sched_fair_wake_test_weight(2, 4, 3, 1, 10, 10, 125,
							 false, true, 1, 9));
	KUNIT_EXPECT_EQ(test, 9,
			rust_sched_fair_wake_test_weight(4, 2, 0, 1, 10, 10, 125,
							 true, false, 1, 9));
	/* clang-format on */
}

static void sched_fair_wake_choice_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 1, rust_sched_fair_wake_test_choice(1, 1, 3));
	KUNIT_EXPECT_EQ(test, 3, rust_sched_fair_wake_test_choice(9, 1, 3));
	KUNIT_EXPECT_EQ(test, 3, rust_sched_fair_wake_test_choice(3, 1, 3));
}

static void sched_fair_wake_failure_injection(struct kunit *test)
{
	struct sched_fair_wake_worker worker;
	struct task_struct *task;
	unsigned int target = TEST_STAGE_WIDE_ENTRY;
	bool consumed;

	rust_sched_fair_wake_test_reset();
	rust_sched_fair_wake_test_fail_next(target);
	if (num_online_cpus() > 1)
		sched_fair_wake_start_workers(test, &worker, &task, 1);
	else
		rust_sched_fair_wake_test_record(target);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_fair_wake_test_failure_count());
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_wake_test_should_fail(target));

	rust_sched_fair_wake_test_fail_next(TEST_STAGE_ENTRY);
	consumed = rust_sched_fair_wake_test_should_fail(TEST_STAGE_WIDE_ENTRY);
	KUNIT_EXPECT_FALSE(test, consumed);
	consumed = rust_sched_fair_wake_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_TRUE(test, consumed);
	consumed = rust_sched_fair_wake_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_FALSE(test, consumed);
}
#endif

static struct kunit_case sched_fair_wake_cases[] = {
	KUNIT_CASE(sched_fair_wake_real_task),
	KUNIT_CASE(sched_fair_wake_concurrent),
	KUNIT_CASE(sched_fair_wake_repeat),
#ifdef CONFIG_RUST_SCHED_FAIR_WAKE_AFFINE
	KUNIT_CASE(sched_fair_wake_wide_plan),
	KUNIT_CASE(sched_fair_wake_idle_plan),
	KUNIT_CASE(sched_fair_wake_weight_plan),
	KUNIT_CASE(sched_fair_wake_choice_plan),
	KUNIT_CASE(sched_fair_wake_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_fair_wake_suite = {
	.name = "sched_fair_wake",
	.test_cases = sched_fair_wake_cases,
};

kunit_test_suite(sched_fair_wake_suite);
