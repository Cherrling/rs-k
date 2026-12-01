// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>
#include <uapi/linux/sched/types.h>

struct sched_dl_worker {
	struct completion started;
	atomic_t loops;
};

static const struct sched_attr sched_dl_attr = {
	.size = sizeof(struct sched_attr),
	.sched_policy = SCHED_DEADLINE,
	.sched_runtime = 100 * NSEC_PER_USEC,
	.sched_deadline = 10 * NSEC_PER_MSEC,
	.sched_period = 10 * NSEC_PER_MSEC,
};

#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK
enum sched_dl_test_stage {
	TEST_STAGE_ENTRY = RUST_SCHED_DL_STAGE_ENTRY,
	TEST_STAGE_ADMISSION_LOCKED = RUST_SCHED_DL_STAGE_ADMISSION_LOCKED,
	TEST_STAGE_WAKE_SNAPSHOT = RUST_SCHED_DL_STAGE_WAKE_SNAPSHOT,
	TEST_STAGE_PICK_ENTITY = RUST_SCHED_DL_STAGE_PICK_ENTITY,
	TEST_STAGE_PICK_TASK = RUST_SCHED_DL_STAGE_PICK_TASK,
};
#endif

static int sched_dl_worker_fn(void *data)
{
	struct sched_dl_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static struct task_struct *
sched_dl_create_worker(struct kunit *test, struct sched_dl_worker *worker)
{
	struct task_struct *task;

	init_completion(&worker->started);
	atomic_set(&worker->loops, 0);
	task = kthread_create(sched_dl_worker_fn, worker, "sched-dl-test");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);

	return task;
}

static void sched_dl_start_workers(struct kunit *test,
				   struct sched_dl_worker *workers,
				   struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		tasks[i] = sched_dl_create_worker(test, &workers[i]);
		KUNIT_ASSERT_EQ(test, 0,
				sched_setattr_nocheck(tasks[i],
						      &sched_dl_attr));
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_dl_real_task(struct kunit *test)
{
	struct sched_dl_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK
	unsigned int count;

	rust_sched_dl_test_reset();
#endif
	sched_dl_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK
	count = rust_sched_dl_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GT(test, count, 0);
	if (num_online_cpus() > 1) {
		count = rust_sched_dl_test_count(TEST_STAGE_WAKE_SNAPSHOT);
		KUNIT_EXPECT_GT(test, count, 0);
	}
	count = rust_sched_dl_test_count(TEST_STAGE_PICK_TASK);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
}

static void sched_dl_concurrent(struct kunit *test)
{
	struct sched_dl_worker workers[4];
	struct task_struct *tasks[4];
	int i;
#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK
	unsigned int count;

	rust_sched_dl_test_reset();
#endif
	sched_dl_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK
	count = rust_sched_dl_test_count(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_GE(test, count, ARRAY_SIZE(workers));
	count = rust_sched_dl_test_count(TEST_STAGE_PICK_TASK);
	KUNIT_EXPECT_GE(test, count, ARRAY_SIZE(workers));
#endif
}

static void sched_dl_repeat(struct kunit *test)
{
	struct sched_dl_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_dl_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK
static void sched_dl_admission_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_ADMISSION_ENTER,
			rust_sched_dl_test_admission(true, false, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_ADMISSION_CHANGE,
			rust_sched_dl_test_admission(true, true, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_ADMISSION_LEAVE,
			rust_sched_dl_test_admission(false, true, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_ADMISSION_REJECT,
			rust_sched_dl_test_admission(true, false, true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_ADMISSION_REJECT,
			rust_sched_dl_test_admission(true, true, true));
}

static void sched_dl_overflow_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_sched_dl_test_overflow(true, 0, 1000, 900,
							     100));
	KUNIT_EXPECT_FALSE(test, rust_sched_dl_test_overflow(false, 1000, 900,
							     100, 50));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_dl_test_overflow(false, 799, 900, 100, 0));
	KUNIT_EXPECT_FALSE(test, rust_sched_dl_test_overflow(false, 800, 900,
							     100, 0));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_dl_test_overflow(false, 800, 900, 0, 0));
}

static void sched_dl_wake_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_sched_dl_test_wake(false, false, true,
							 true, false, true));
	KUNIT_EXPECT_TRUE(test, rust_sched_dl_test_wake(true, true, true, true,
							false, true));
	KUNIT_EXPECT_TRUE(test, rust_sched_dl_test_wake(true, false, false,
							true, false, true));
	KUNIT_EXPECT_FALSE(test, rust_sched_dl_test_wake(true, false, true,
							 true, false, true));
	KUNIT_EXPECT_TRUE(test, rust_sched_dl_test_wake(false, false, true,
							false, true, false));
	KUNIT_EXPECT_FALSE(test, rust_sched_dl_test_wake(false, false, true,
							 false, true, true));
}

static void sched_dl_pick_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_PICK_IDLE,
			rust_sched_dl_test_pick(false, true, false, true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_PICK_IDLE,
			rust_sched_dl_test_pick(true, false, false, true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_PICK_TASK,
			rust_sched_dl_test_pick(true, true, false, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_PICK_RETRY,
			rust_sched_dl_test_pick(true, true, true, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_PICK_TASK,
			rust_sched_dl_test_pick(true, true, true, true));
}

static void sched_dl_failure_injection(struct kunit *test)
{
	struct sched_dl_worker worker;
	struct task_struct *task;

	rust_sched_dl_test_reset();
	task = sched_dl_create_worker(test, &worker);
	rust_sched_dl_test_fail_next(TEST_STAGE_ADMISSION_LOCKED);
	KUNIT_ASSERT_EQ(test, 0, sched_setattr_nocheck(task, &sched_dl_attr));
	KUNIT_EXPECT_EQ(test, 1, rust_sched_dl_test_failure_count());
	KUNIT_EXPECT_FALSE(test, rust_sched_dl_test_should_fail(
					 TEST_STAGE_ADMISSION_LOCKED));

	rust_sched_dl_test_reset();
	rust_sched_dl_test_fail_next(TEST_STAGE_PICK_ENTITY);
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&worker.started);
	KUNIT_ASSERT_EQ(test, 0, kthread_stop(task));
	KUNIT_EXPECT_GT(test, rust_sched_dl_test_failure_count(), 0);
}
#endif

static struct kunit_case sched_dl_cases[] = {
	KUNIT_CASE(sched_dl_real_task),
	KUNIT_CASE(sched_dl_concurrent),
	KUNIT_CASE(sched_dl_repeat),
#ifdef CONFIG_RUST_SCHED_DL_ADMIT_PICK
	KUNIT_CASE(sched_dl_admission_plan),
	KUNIT_CASE(sched_dl_overflow_plan),
	KUNIT_CASE(sched_dl_wake_plan),
	KUNIT_CASE(sched_dl_pick_plan),
	KUNIT_CASE(sched_dl_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_dl_suite = {
	.name = "sched_dl_admit_pick",
	.test_cases = sched_dl_cases,
};

kunit_test_suite(sched_dl_suite);
