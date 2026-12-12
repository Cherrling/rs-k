// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>
#include <linux/sched/rt.h>

struct sched_uclamp_worker {
	struct completion started;
	struct completion progressed;
	atomic_t loops;
};

static int sched_uclamp_worker_fn(void *data)
{
	struct sched_uclamp_worker *worker = data;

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
sched_uclamp_create_worker(struct kunit *test,
			   struct sched_uclamp_worker *worker, bool rt)
{
	struct task_struct *task;

	init_completion(&worker->started);
	init_completion(&worker->progressed);
	atomic_set(&worker->loops, 0);
	task = kthread_create(sched_uclamp_worker_fn, worker,
			      "sched-uclamp-test");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	if (rt)
		sched_set_fifo(task);

	return task;
}

static void sched_uclamp_start_workers(struct kunit *test,
				       struct sched_uclamp_worker *workers,
				       struct task_struct **tasks,
				       const bool *rt, int count)
{
	int i;

	for (i = 0; i < count; i++)
		tasks[i] = sched_uclamp_create_worker(test, &workers[i], rt[i]);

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

static void sched_uclamp_real_fair_task(struct kunit *test)
{
	struct sched_uclamp_worker worker;
	struct task_struct *task;
	const bool rt[] = { false };

#ifdef CONFIG_RUST_SCHED_UCLAMP_STATE
	rust_uclamp_test_enable();
	rust_uclamp_test_reset_counters();
#endif
	sched_uclamp_start_workers(test, &worker, &task, rt, 1);
#ifdef CONFIG_RUST_SCHED_UCLAMP_STATE
	KUNIT_EXPECT_GT(test,
			rust_uclamp_test_count(RUST_UCLAMP_STAGE_RQ_INC_ENTRY),
			0);
	KUNIT_EXPECT_GT(test,
			rust_uclamp_test_count(RUST_UCLAMP_STAGE_RQ_DEC_ENTRY),
			0);
#endif
}

static void sched_uclamp_real_rt_task(struct kunit *test)
{
	struct sched_uclamp_worker worker;
	struct task_struct *task;
	const bool rt[] = { true };

	sched_uclamp_start_workers(test, &worker, &task, rt, 1);
}

static void sched_uclamp_concurrent(struct kunit *test)
{
	struct sched_uclamp_worker workers[4];
	struct task_struct *tasks[4];
	const bool rt[] = { false, true, false, true };

	sched_uclamp_start_workers(test, workers, tasks, rt,
				   ARRAY_SIZE(workers));
}

static void sched_uclamp_repeat(struct kunit *test)
{
	struct sched_uclamp_worker worker;
	struct task_struct *task;
	const bool rt[] = { false };
	int i;

	for (i = 0; i < 4; i++)
		sched_uclamp_start_workers(test, &worker, &task, rt, 1);
}

#ifdef CONFIG_RUST_SCHED_UCLAMP_STATE
static void sched_uclamp_request_state(struct kunit *test)
{
	int ret;
	unsigned int value;

	KUNIT_EXPECT_EQ(test, rust_uclamp_test_validate(0, 1024, 0, 0, 0), 0);
	ret = rust_uclamp_test_validate(0, 1024, SCHED_FLAG_UTIL_CLAMP_MIN,
					1025, 0);
	KUNIT_EXPECT_EQ(test, ret, -EINVAL);
	ret = rust_uclamp_test_validate(500, 600, SCHED_FLAG_UTIL_CLAMP, 700,
					650);
	KUNIT_EXPECT_EQ(test, ret, -EINVAL);
	ret = rust_uclamp_test_validate(0, 1024, SCHED_FLAG_UTIL_CLAMP_MIN, -1,
					0);
	KUNIT_EXPECT_EQ(test, ret, 0);

	KUNIT_EXPECT_TRUE(test,
			  rust_uclamp_test_reset(0, UCLAMP_MIN, false, 0));
	KUNIT_EXPECT_FALSE(test,
			   rust_uclamp_test_reset(0, UCLAMP_MIN, true, 0));
	KUNIT_EXPECT_TRUE(test,
			  rust_uclamp_test_reset(SCHED_FLAG_UTIL_CLAMP_MIN,
						 UCLAMP_MIN, true, -1));
	KUNIT_EXPECT_FALSE(test,
			   rust_uclamp_test_reset(SCHED_FLAG_UTIL_CLAMP_MAX,
						  UCLAMP_MIN, true, -1));

	value = rust_uclamp_test_request(UCLAMP_MIN, true, true, 10, -1);
	KUNIT_EXPECT_EQ(test, value, 1024);
	value = rust_uclamp_test_request(UCLAMP_MIN, false, true, 10, -1);
	KUNIT_EXPECT_EQ(test, value, 0);
	value = rust_uclamp_test_request(UCLAMP_MAX, false, false, 10, 700);
	KUNIT_EXPECT_EQ(test, value, 700);
	value = rust_uclamp_test_request(UCLAMP_MAX, false, false, 10, -1);
	KUNIT_EXPECT_EQ(test, value, 10);
}

static void sched_uclamp_effective_state(struct kunit *test)
{
	struct rust_uclamp_effective_result result;

	result = rust_uclamp_test_effective(500, true, false, 300, 800, 1024);
	KUNIT_EXPECT_EQ(test, 500, result.value);
	KUNIT_EXPECT_TRUE(test, result.user_defined);

	result = rust_uclamp_test_effective(100, true, true, 300, 800, 1024);
	KUNIT_EXPECT_EQ(test, 300, result.value);
	KUNIT_EXPECT_FALSE(test, result.user_defined);

	result = rust_uclamp_test_effective(900, true, true, 300, 800, 1024);
	KUNIT_EXPECT_EQ(test, 800, result.value);
	KUNIT_EXPECT_FALSE(test, result.user_defined);

	result = rust_uclamp_test_effective(1100, true, false, 300, 800, 1024);
	KUNIT_EXPECT_EQ(test, 1024, result.value);
	KUNIT_EXPECT_FALSE(test, result.user_defined);
}

static void sched_uclamp_bucket_state(struct kunit *test)
{
	struct rust_uclamp_bucket_result result;

	result = rust_uclamp_test_bucket_add(UCLAMP_MAX, true, 0, 0, 1024, 500);
	KUNIT_EXPECT_EQ(test, 500, result.value);
	KUNIT_EXPECT_EQ(test, 1, result.bucket_tasks);
	KUNIT_EXPECT_EQ(test, 500, result.bucket_value);
	KUNIT_EXPECT_FALSE(test, result.idle);

	result = rust_uclamp_test_bucket_add(UCLAMP_MAX, false, 1, 500, 500,
					     700);
	KUNIT_EXPECT_EQ(test, 700, result.value);
	KUNIT_EXPECT_EQ(test, 2, result.bucket_tasks);
	KUNIT_EXPECT_EQ(test, 700, result.bucket_value);

	result = rust_uclamp_test_bucket_remove(UCLAMP_MAX, 2, 700, 700, 600, 1,
						600);
	KUNIT_EXPECT_EQ(test, 1, result.bucket_tasks);
	KUNIT_EXPECT_EQ(test, 700, result.value);

	result = rust_uclamp_test_bucket_remove(UCLAMP_MAX, 1, 700, 700, 700, 1,
						500);
	KUNIT_EXPECT_EQ(test, 0, result.bucket_tasks);
	KUNIT_EXPECT_EQ(test, 500, result.value);

	result = rust_uclamp_test_bucket_remove(UCLAMP_MAX, 1, 700, 700, 700, 0,
						0);
	KUNIT_EXPECT_EQ(test, 700, result.value);
	KUNIT_EXPECT_TRUE(test, result.idle);

	result = rust_uclamp_test_bucket_remove(UCLAMP_MIN, 1, 700, 700, 700, 0,
						0);
	KUNIT_EXPECT_EQ(test, 0, result.value);
	KUNIT_EXPECT_FALSE(test, result.idle);
}

static void sched_uclamp_stage_state(struct kunit *test)
{
	unsigned int stage;

	rust_uclamp_test_reset_counters();
	rust_uclamp_test_observe_all();
	for (stage = 0; stage < RUST_UCLAMP_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GT(test, rust_uclamp_test_count(stage), 0);
	KUNIT_EXPECT_EQ(test, 0, rust_uclamp_test_failure_count());
}

static void sched_uclamp_failure_injection(struct kunit *test)
{
	unsigned int stage = RUST_UCLAMP_STAGE_RQ_INC_AGGREGATE;
	unsigned int wrong = RUST_UCLAMP_STAGE_RQ_INC_ENTRY;

	rust_uclamp_test_reset_counters();
	rust_uclamp_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, 0, rust_uclamp_test_failure_count());
	KUNIT_EXPECT_FALSE(test, rust_uclamp_test_should_fail(wrong));
	KUNIT_EXPECT_TRUE(test, rust_uclamp_test_should_fail(stage));
	KUNIT_EXPECT_FALSE(test, rust_uclamp_test_should_fail(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_uclamp_test_failure_count());
}
#endif

static struct kunit_case sched_uclamp_cases[] = {
	KUNIT_CASE(sched_uclamp_real_fair_task),
	KUNIT_CASE(sched_uclamp_real_rt_task),
	KUNIT_CASE(sched_uclamp_concurrent),
	KUNIT_CASE(sched_uclamp_repeat),
#ifdef CONFIG_RUST_SCHED_UCLAMP_STATE
	KUNIT_CASE(sched_uclamp_request_state),
	KUNIT_CASE(sched_uclamp_effective_state),
	KUNIT_CASE(sched_uclamp_bucket_state),
	KUNIT_CASE(sched_uclamp_stage_state),
	KUNIT_CASE(sched_uclamp_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_uclamp_suite = {
	.name = "sched_uclamp",
	.test_cases = sched_uclamp_cases,
};

kunit_test_suite(sched_uclamp_suite);
