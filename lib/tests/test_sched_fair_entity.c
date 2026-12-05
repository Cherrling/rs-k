// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_fair_entity_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_fair_entity_worker_fn(void *data)
{
	struct sched_fair_entity_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_fair_entity_start_workers(struct kunit *test,
				struct sched_fair_entity_worker *workers,
				struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_fair_entity_worker_fn,
					  &workers[i], "fair-entity-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 1);
	}
}

static void sched_fair_entity_real_task(struct kunit *test)
{
	struct sched_fair_entity_worker worker;
	struct task_struct *task;

#ifdef CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE
	rust_sched_fair_entity_test_reset();
#endif
	sched_fair_entity_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE
	KUNIT_EXPECT_GT(test,
			rust_sched_fair_entity_test_count(
				RUST_SCHED_FAIR_ENTITY_STAGE_AVERAGE_ENTRY),
			0);
	KUNIT_EXPECT_GT(test,
			rust_sched_fair_entity_test_count(
				RUST_SCHED_FAIR_ENTITY_STAGE_ZERO_ENTRY),
			0);
#endif
}

static void sched_fair_entity_repeat(struct kunit *test)
{
	struct sched_fair_entity_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_fair_entity_start_workers(test, &worker, &task, 1);
}

static void sched_fair_entity_concurrent(struct kunit *test)
{
	struct sched_fair_entity_worker workers[4];
	struct task_struct *tasks[4];

	sched_fair_entity_start_workers(test, workers, tasks,
					ARRAY_SIZE(workers));
}

#ifdef CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE
static void sched_fair_entity_average_state(struct kunit *test)
{
	struct rust_sched_fair_entity_average_result result;

	result = rust_sched_fair_entity_test_average_state(10, -3, false, 0,
							   0, 0, 100);
	KUNIT_EXPECT_EQ(test, -1, result.delta);
	KUNIT_EXPECT_EQ(test, 99, result.zero_vruntime);

	result = rust_sched_fair_entity_test_average_state(1, 0, true, 4, -3,
							   100, 100);
	KUNIT_EXPECT_EQ(test, -3, result.delta);
	KUNIT_EXPECT_EQ(test, 97, result.zero_vruntime);

	result = rust_sched_fair_entity_test_average_state(0, 0, true, 4, -3,
							   150, 100);
	KUNIT_EXPECT_EQ(test, 50, result.delta);
	KUNIT_EXPECT_EQ(test, 150, result.zero_vruntime);

	result = rust_sched_fair_entity_test_average_state(0, 0, false, 0, 0,
							   0, 100);
	KUNIT_EXPECT_EQ(test, 0, result.delta);
	KUNIT_EXPECT_EQ(test, 100, result.zero_vruntime);

#ifdef CONFIG_64BIT
	KUNIT_EXPECT_EQ(test, 2048,
			rust_sched_fair_entity_test_average_weight(0, 2048));
	KUNIT_EXPECT_EQ(test, 2,
			rust_sched_fair_entity_test_average_weight(10, 1024));
	KUNIT_EXPECT_EQ(test, 4,
			rust_sched_fair_entity_test_average_weight(10, 4096));
#endif
}

static void sched_fair_entity_zero_state(struct kunit *test)
{
	struct rust_sched_fair_entity_zero_result result;

	result = rust_sched_fair_entity_test_zero_state(10, 100, 50, -4);
	KUNIT_EXPECT_EQ(test, 140, result.sum_w_vruntime);
	KUNIT_EXPECT_EQ(test, 46, result.zero_vruntime);

	result = rust_sched_fair_entity_test_zero_state(3, -9, 7, 3);
	KUNIT_EXPECT_EQ(test, -18, result.sum_w_vruntime);
	KUNIT_EXPECT_EQ(test, 10, result.zero_vruntime);
}

static void sched_fair_entity_eligible_state(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_entity_test_eligible_state(5, 10, false,
								     0, 0, 102,
								     100));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_entity_test_eligible_state(5, 10, false,
								      0, 0, 103,
								      100));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_entity_test_eligible_state(5, 10, true,
								     5, 2, 101,
								     100));
#ifdef CONFIG_64BIT
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_entity_test_eligible_state(
				   5, 0, false, 0, 0, LONG_MAX, 0));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_entity_test_eligible_state(
				  2, 0, false, 0, 0,
				  (u64)LONG_MIN, 0));
#endif
}

static void sched_fair_entity_lag_state(struct kunit *test)
{
	struct rust_sched_fair_entity_lag_result result;

	result = rust_sched_fair_entity_test_lag_state(100, 50, 20, false, 0,
						       false);
	KUNIT_EXPECT_EQ(test, 20, result.vlag);
	KUNIT_EXPECT_TRUE(test, result.changed);

	result = rust_sched_fair_entity_test_lag_state(40, 50, 20, false, 0,
						       false);
	KUNIT_EXPECT_EQ(test, -10, result.vlag);
	KUNIT_EXPECT_FALSE(test, result.changed);

	result = rust_sched_fair_entity_test_lag_state(100, 50, 50, true, 70,
						       false);
	KUNIT_EXPECT_EQ(test, 70, result.vlag);
	KUNIT_EXPECT_TRUE(test, result.changed);

	result = rust_sched_fair_entity_test_lag_state(100, 50, 50, true, -10,
						       true);
	KUNIT_EXPECT_EQ(test, 0, result.vlag);
	KUNIT_EXPECT_TRUE(test, result.changed);
}

static void sched_fair_entity_stage_order(struct kunit *test)
{
	unsigned int stage;

	rust_sched_fair_entity_test_reset();
	rust_sched_fair_entity_test_observe_all();
	for (stage = 0; stage < RUST_SCHED_FAIR_ENTITY_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GT(test,
				rust_sched_fair_entity_test_count(stage), 0);
	KUNIT_EXPECT_EQ(test, 0,
			rust_sched_fair_entity_test_failure_count());
}

static void sched_fair_entity_failure_injection(struct kunit *test)
{
	unsigned int stage = RUST_SCHED_FAIR_ENTITY_STAGE_LAG_STORE;

	rust_sched_fair_entity_test_reset();
	rust_sched_fair_entity_test_fail_next(stage);
	rust_sched_fair_entity_test_observe_all();
	KUNIT_EXPECT_EQ(test, 1,
			rust_sched_fair_entity_test_failure_count());
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_entity_test_should_fail(stage));
}
#endif

static struct kunit_case sched_fair_entity_cases[] = {
	KUNIT_CASE(sched_fair_entity_real_task),
	KUNIT_CASE(sched_fair_entity_repeat),
	KUNIT_CASE(sched_fair_entity_concurrent),
#ifdef CONFIG_RUST_SCHED_FAIR_ENTITY_HIERARCHY_STATE
	KUNIT_CASE(sched_fair_entity_average_state),
	KUNIT_CASE(sched_fair_entity_zero_state),
	KUNIT_CASE(sched_fair_entity_eligible_state),
	KUNIT_CASE(sched_fair_entity_lag_state),
	KUNIT_CASE(sched_fair_entity_stage_order),
	KUNIT_CASE(sched_fair_entity_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_fair_entity_suite = {
	.name = "sched_fair_entity_hierarchy",
	.test_cases = sched_fair_entity_cases,
};

kunit_test_suite(sched_fair_entity_suite);
