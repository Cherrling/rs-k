// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>
#include <linux/sched/deadline.h>
#include <linux/sched/rt.h>
#include <uapi/linux/sched/types.h>

struct sched_rt_dl_worker {
	struct completion started;
	struct completion progressed;
	atomic_t loops;
};

static const struct sched_attr sched_rt_dl_attr = {
	.size = sizeof(struct sched_attr),
	.sched_policy = SCHED_DEADLINE,
	.sched_runtime = 100 * NSEC_PER_USEC,
	.sched_deadline = 10 * NSEC_PER_MSEC,
	.sched_period = 10 * NSEC_PER_MSEC,
};

static int sched_rt_dl_worker_fn(void *data)
{
	struct sched_rt_dl_worker *worker = data;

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
sched_rt_dl_create_worker(struct kunit *test, struct sched_rt_dl_worker *worker,
			  bool deadline)
{
	struct task_struct *task;
	int ret;

	init_completion(&worker->started);
	init_completion(&worker->progressed);
	atomic_set(&worker->loops, 0);
	task = kthread_create(sched_rt_dl_worker_fn, worker,
			      deadline ? "sched-dl-runtime-test" :
					 "sched-rt-runtime-test");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);

	if (deadline) {
		ret = sched_setattr_nocheck(task, &sched_rt_dl_attr);
	} else {
		sched_set_fifo(task);
		ret = 0;
	}
	KUNIT_ASSERT_EQ(test, 0, ret);

	return task;
}

static void sched_rt_dl_start_workers(struct kunit *test,
				      struct sched_rt_dl_worker *workers,
				      struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++)
		tasks[i] = sched_rt_dl_create_worker(test, &workers[i],
						     i % 2 != 0);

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

static void sched_rt_dl_priority_ranges(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rt_prio(MAX_DL_PRIO - 1));
	KUNIT_EXPECT_TRUE(test, rt_prio(MAX_DL_PRIO));
	KUNIT_EXPECT_TRUE(test, rt_prio(MAX_RT_PRIO - 1));
	KUNIT_EXPECT_FALSE(test, rt_prio(MAX_RT_PRIO));

	KUNIT_EXPECT_TRUE(test, rt_or_dl_prio(MAX_DL_PRIO - 1));
	KUNIT_EXPECT_TRUE(test, rt_or_dl_prio(MAX_DL_PRIO));
	KUNIT_EXPECT_TRUE(test, rt_or_dl_prio(MAX_RT_PRIO - 1));
	KUNIT_EXPECT_FALSE(test, rt_or_dl_prio(MAX_RT_PRIO));

	KUNIT_EXPECT_TRUE(test, dl_prio(MAX_DL_PRIO - 1));
	KUNIT_EXPECT_FALSE(test, dl_prio(MAX_DL_PRIO));
}

static void sched_rt_dl_deadline_order(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, dl_time_before(1, 2));
	KUNIT_EXPECT_FALSE(test, dl_time_before(2, 1));
	KUNIT_EXPECT_FALSE(test, dl_time_before(2, 2));
	KUNIT_EXPECT_TRUE(test, dl_time_before(U64_MAX, 0));
	KUNIT_EXPECT_FALSE(test, dl_time_before(0, U64_MAX));
}

static void sched_rt_dl_task_classification(struct kunit *test)
{
	struct sched_rt_dl_worker rt_worker;
	struct sched_rt_dl_worker dl_worker;
	struct task_struct *rt_worker_task;
	struct task_struct *dl_worker_task;

	KUNIT_EXPECT_FALSE(test, rt_task(current));
	KUNIT_EXPECT_FALSE(test, rt_or_dl_task(current));
	KUNIT_EXPECT_FALSE(test, rt_or_dl_task_policy(current));
	KUNIT_EXPECT_FALSE(test, dl_task(current));

	rt_worker_task = sched_rt_dl_create_worker(test, &rt_worker, false);
	dl_worker_task = sched_rt_dl_create_worker(test, &dl_worker, true);

	KUNIT_EXPECT_TRUE(test, rt_prio(rt_worker_task->prio));
	KUNIT_EXPECT_TRUE(test, rt_task(rt_worker_task));
	KUNIT_EXPECT_TRUE(test, rt_or_dl_task(rt_worker_task));
	KUNIT_EXPECT_TRUE(test, rt_or_dl_task_policy(rt_worker_task));
	KUNIT_EXPECT_FALSE(test, dl_task(rt_worker_task));

	KUNIT_EXPECT_TRUE(test, dl_prio(dl_worker_task->prio));
	KUNIT_EXPECT_FALSE(test, rt_task(dl_worker_task));
	KUNIT_EXPECT_TRUE(test, rt_or_dl_task(dl_worker_task));
	KUNIT_EXPECT_TRUE(test, rt_or_dl_task_policy(dl_worker_task));
	KUNIT_EXPECT_TRUE(test, dl_task(dl_worker_task));

	KUNIT_ASSERT_EQ(test, 1, wake_up_process(rt_worker_task));
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(dl_worker_task));
	wait_for_completion(&rt_worker.started);
	wait_for_completion(&dl_worker.started);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(rt_worker_task));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(dl_worker_task));
}

static void sched_rt_dl_concurrent(struct kunit *test)
{
	struct sched_rt_dl_worker workers[4];
	struct task_struct *tasks[4];

	sched_rt_dl_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
}

static void sched_rt_dl_repeat(struct kunit *test)
{
	struct sched_rt_dl_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_rt_dl_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_RT_DL_RUNTIME_STATE
static void sched_rt_dl_stage_order(struct kunit *test)
{
	unsigned int stage;

	rust_sched_rt_dl_test_reset();
	rust_sched_rt_dl_test_observe_all();
	for (stage = 0; stage < RUST_SCHED_RT_DL_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GT(test, rust_sched_rt_dl_test_count(stage), 0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_rt_dl_test_failure_count());
}

static void sched_rt_dl_failure_injection(struct kunit *test)
{
	unsigned int stage = RUST_SCHED_RT_DL_STAGE_DEADLINE_COMPARE;

	rust_sched_rt_dl_test_reset();
	rust_sched_rt_dl_test_fail_next(stage);
	rust_sched_rt_dl_test_observe_all();
	KUNIT_EXPECT_EQ(test, 1, rust_sched_rt_dl_test_failure_count());
	KUNIT_EXPECT_FALSE(test, rust_sched_rt_dl_test_should_fail(stage));
}

static void sched_rt_dl_production_stage(struct kunit *test)
{
	struct sched_rt_dl_worker worker;
	struct task_struct *task;

	rust_sched_rt_dl_test_reset();
	sched_rt_dl_start_workers(test, &worker, &task, 1);
	KUNIT_EXPECT_GT(
		test, rust_sched_rt_dl_test_count(RUST_SCHED_RT_DL_STAGE_ENTRY),
		0);
	KUNIT_EXPECT_GT(
		test, rust_sched_rt_dl_test_count(RUST_SCHED_RT_DL_STAGE_RANGE),
		0);
}
#endif

static struct kunit_case sched_rt_dl_cases[] = {
	KUNIT_CASE(sched_rt_dl_priority_ranges),
	KUNIT_CASE(sched_rt_dl_deadline_order),
	KUNIT_CASE(sched_rt_dl_task_classification),
	KUNIT_CASE(sched_rt_dl_concurrent),
	KUNIT_CASE(sched_rt_dl_repeat),
#ifdef CONFIG_RUST_SCHED_RT_DL_RUNTIME_STATE
	KUNIT_CASE(sched_rt_dl_stage_order),
	KUNIT_CASE(sched_rt_dl_failure_injection),
	KUNIT_CASE(sched_rt_dl_production_stage),
#endif
	{}
};

static struct kunit_suite sched_rt_dl_suite = {
	.name = "sched_rt_dl_runtime",
	.test_cases = sched_rt_dl_cases,
};

kunit_test_suite(sched_rt_dl_suite);
