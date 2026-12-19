// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-dl-bandwidth-state-rust.h>
#include <uapi/linux/sched/types.h>

#define DL_WORKERS 4
#define DL_REPEATS 4

struct sched_dl_bw_worker {
	struct completion started;
	atomic_t loops;
};

static const struct sched_attr sched_dl_bw_attr = {
	.size = sizeof(struct sched_attr),
	.sched_policy = SCHED_DEADLINE,
	.sched_runtime = 100 * NSEC_PER_USEC,
	.sched_deadline = 10 * NSEC_PER_MSEC,
	.sched_period = 10 * NSEC_PER_MSEC,
};

static int sched_dl_bw_worker_fn(void *data)
{
	struct sched_dl_bw_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void sched_dl_bw_start_workers(struct kunit *test,
				      struct sched_dl_bw_worker *workers,
				      struct task_struct **tasks, int count)
{
	int index;

	for (index = 0; index < count; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		tasks[index] = kthread_create(sched_dl_bw_worker_fn,
					      &workers[index],
					      "sched-dl-bw-worker");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
		KUNIT_ASSERT_EQ(test, 0,
				sched_setattr_nocheck(tasks[index],
						      &sched_dl_bw_attr));
	}
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < count; index++)
		wait_for_completion(&workers[index].started);
	msleep(20);
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[index]));
	for (index = 0; index < count; index++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].loops), 0);
}

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
static u32 dl_bw_count(u32 entry, u32 stage)
{
	return rust_sched_dl_bw_test_count(entry, stage);
}
#endif

static void sched_dl_bw_real_task(struct kunit *test)
{
	struct sched_dl_bw_worker worker;
	struct task_struct *task;

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
	rust_sched_dl_bw_test_reset();
#endif
	sched_dl_bw_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
	KUNIT_EXPECT_GT(test,
			dl_bw_count(RUST_SCHED_DL_BW_ENTRY_ENQUEUE_TASK,
				    RUST_SCHED_DL_BW_STAGE_COMPLETE), 0);
	KUNIT_EXPECT_GT(test,
			dl_bw_count(RUST_SCHED_DL_BW_ENTRY_UPDATE_CURR,
				    RUST_SCHED_DL_BW_STAGE_COMPLETE), 0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_dl_bw_test_failure_count());
#endif
}

static void sched_dl_bw_concurrent(struct kunit *test)
{
	struct sched_dl_bw_worker workers[DL_WORKERS];
	struct task_struct *tasks[DL_WORKERS];

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
	rust_sched_dl_bw_test_reset();
#endif
	sched_dl_bw_start_workers(test, workers, tasks, ARRAY_SIZE(workers));
#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
	KUNIT_EXPECT_GE(test,
			dl_bw_count(RUST_SCHED_DL_BW_ENTRY_ENQUEUE_TASK,
				    RUST_SCHED_DL_BW_STAGE_COMPLETE),
			ARRAY_SIZE(workers));
	KUNIT_EXPECT_GT(test,
			dl_bw_count(RUST_SCHED_DL_BW_ENTRY_DEQUEUE_TASK,
				    RUST_SCHED_DL_BW_STAGE_COMPLETE), 0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_dl_bw_test_failure_count());
#endif
}

static void sched_dl_bw_repeat(struct kunit *test)
{
	struct sched_dl_bw_worker worker;
	struct task_struct *task;
	int round;

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
	rust_sched_dl_bw_test_reset();
#endif
	for (round = 0; round < DL_REPEATS; round++)
		sched_dl_bw_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
	KUNIT_EXPECT_GT(test,
			dl_bw_count(RUST_SCHED_DL_BW_ENTRY_ENQUEUE_TASK,
				    RUST_SCHED_DL_BW_STAGE_COMPLETE),
			DL_REPEATS - 1);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_dl_bw_test_failure_count());
#endif
}

#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
static void sched_dl_bw_bandwidth_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_overflow(true, 1000, 1000,
							  200, 200));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_overflow(false, 1000, 900,
							  100, 100));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_dl_bw_test_overflow(false, 799, 900,
							 100, 0));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_overflow(false, 800, 900,
							  100, 0));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_deactivate(false, 800, 100,
							    100, 1));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_dl_bw_test_deactivate(false, 800, 100,
							   0, 0));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_deactivate(false, 1000, 900,
							    100, 1));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_dl_bw_test_deactivate(false, 700, 900,
							   100, 1));
}

static void sched_dl_bw_replenish_plan(struct kunit *test)
{
	struct rust_sched_dl_bw_replenish_plan plan;

	plan = rust_sched_dl_bw_test_replenish(-100, 500, 0, 1000, 2000,
					       3000, 100, false, false, false,
					       false, false);
	KUNIT_EXPECT_EQ(test, 2100ULL, plan.deadline);
	KUNIT_EXPECT_EQ(test, 1000, plan.runtime);
	KUNIT_EXPECT_TRUE(test,
			  plan.actions & RUST_SCHED_DL_BW_PLAN_TOUCH);

	plan = rust_sched_dl_bw_test_replenish(50, 5000, 4000, 1000, 2000,
					       3000, 100, true, false, false,
					       false, false);
	KUNIT_EXPECT_EQ(test, 8000ULL, plan.deadline);
	KUNIT_EXPECT_EQ(test, 1000, plan.runtime);
	KUNIT_EXPECT_FALSE(test,
			   plan.actions & RUST_SCHED_DL_BW_PLAN_LAGGED);

	plan = rust_sched_dl_bw_test_replenish(100, 50, 4000, 1000, 2000,
					       3000, 100, false, false, false,
					       false, false);
	KUNIT_EXPECT_EQ(test, 2100ULL, plan.deadline);
	KUNIT_EXPECT_EQ(test, 1000, plan.runtime);
	KUNIT_EXPECT_TRUE(test,
			  plan.actions & RUST_SCHED_DL_BW_PLAN_LAGGED);

	plan = rust_sched_dl_bw_test_replenish(100, 5000, 4000, 1000, 2000,
					       3000, 100, false, true, false,
					       false, false);
	KUNIT_EXPECT_TRUE(test,
			  plan.actions & RUST_SCHED_DL_BW_PLAN_CLEAR_ARMED);
	KUNIT_EXPECT_FALSE(test,
			   plan.actions & RUST_SCHED_DL_BW_PLAN_ARM_DEFER);

	plan = rust_sched_dl_bw_test_replenish(100, 1100, 4000, 1000, 2000,
					       3000, 100, false, false, true,
					       false, false);
	KUNIT_EXPECT_TRUE(test,
			  plan.actions & RUST_SCHED_DL_BW_PLAN_ARM_DEFER);

	plan = rust_sched_dl_bw_test_replenish(100, 1100, 4000, 1000, 2000,
					       3000, 100, false, false, true,
					       false, true);
	KUNIT_EXPECT_FALSE(test,
			   plan.actions & RUST_SCHED_DL_BW_PLAN_ARM_DEFER);
}

static void sched_dl_bw_constrained_plan(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_dl_bw_test_constrained(true, true, false,
							    true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_constrained(false, true, false,
							     true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_constrained(true, false, false,
							     true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_constrained(true, true, true,
							     true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_dl_bw_test_constrained(true, true, false,
							     false));
}

static void sched_dl_bw_enqueue_plan(struct kunit *test)
{
	u32 actions;

	actions = rust_sched_dl_bw_test_enqueue(
		0, true, false, false, false, false);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_BW_ACTION_RETURN, actions);

	actions = rust_sched_dl_bw_test_enqueue(
		RUST_SCHED_DL_BW_ENQUEUE_WAKEUP, true, false, false, false,
		false);
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_DL_BW_ACTION_RETURN |
			RUST_SCHED_DL_BW_ACTION_WAKEUP,
			actions);

	actions = rust_sched_dl_bw_test_enqueue(
		RUST_SCHED_DL_BW_ENQUEUE_WAKEUP, false, false, false, false,
		false);
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_DL_BW_ACTION_WAKEUP |
			RUST_SCHED_DL_BW_ACTION_COMMIT,
			actions);

	actions = rust_sched_dl_bw_test_enqueue(
		RUST_SCHED_DL_BW_ENQUEUE_REPLENISH, false, false, false,
		false, false);
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_DL_BW_ACTION_FILL |
			RUST_SCHED_DL_BW_ACTION_COMMIT,
			actions);

	actions = rust_sched_dl_bw_test_enqueue(
		RUST_SCHED_DL_BW_ENQUEUE_MOVE, false, false, false, true,
		false);
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_DL_BW_ACTION_RESET |
			RUST_SCHED_DL_BW_ACTION_COMMIT,
			actions);

	actions = rust_sched_dl_bw_test_enqueue(
		RUST_SCHED_DL_BW_ENQUEUE_MOVE, false, false, true, true,
		false);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_BW_ACTION_COMMIT, actions);

	actions = rust_sched_dl_bw_test_enqueue(
		RUST_SCHED_DL_BW_ENQUEUE_REPLENISH, true, true, false, false,
		true);
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_DL_BW_ACTION_FILL |
			RUST_SCHED_DL_BW_ACTION_WAIT,
			actions);
}

static void sched_dl_bw_dequeue_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_BW_DEQUEUE_SAVE |
			RUST_SCHED_DL_BW_DEQUEUE_MIGRATING,
			rust_sched_dl_bw_test_dequeue(
				RUST_SCHED_DL_BW_DEQUEUE_SAVE, true, false,
				false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_DL_BW_DEQUEUE_SLEEP,
			rust_sched_dl_bw_test_dequeue(
				RUST_SCHED_DL_BW_DEQUEUE_SLEEP, false, true,
				false));
}

static void sched_dl_bw_direct_rollback(struct kunit *test)
{
	u32 count;

	rust_sched_dl_bw_test_reset();
	rust_sched_dl_bw_test_fail_next(RUST_SCHED_DL_BW_ENTRY_RUNTIME_EXCEEDED,
					RUST_SCHED_DL_BW_STAGE_PROGRESS);
	KUNIT_EXPECT_EQ(test, 0, dl_runtime_exceeded(NULL));
	KUNIT_EXPECT_EQ(test, 1, rust_sched_dl_bw_test_failure_count());
	KUNIT_EXPECT_GT(test,
			dl_bw_count(RUST_SCHED_DL_BW_ENTRY_RUNTIME_EXCEEDED,
				    RUST_SCHED_DL_BW_STAGE_ROLLBACK), 0);
	KUNIT_EXPECT_EQ(test,
			dl_bw_count(RUST_SCHED_DL_BW_ENTRY_RUNTIME_EXCEEDED,
				    RUST_SCHED_DL_BW_STAGE_COMPLETE), 0);

	rust_sched_dl_bw_test_reset();
	rust_sched_dl_bw_test_fail_next(RUST_SCHED_DL_BW_ENTRY_ENQUEUE_TASK,
					RUST_SCHED_DL_BW_STAGE_ENTRY);
	enqueue_task_dl(NULL, NULL, 0);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_dl_bw_test_failure_count());
	count = dl_bw_count(RUST_SCHED_DL_BW_ENTRY_ENQUEUE_TASK,
			    RUST_SCHED_DL_BW_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
}

static void sched_dl_bw_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;

	for (entry = RUST_SCHED_DL_BW_ENTRY_VISITED;
	     entry <= RUST_SCHED_DL_BW_ENTRY_COUNT; entry++) {
		for (stage = RUST_SCHED_DL_BW_STAGE_ENTRY;
		     stage <= RUST_SCHED_DL_BW_STAGE_PROGRESS; stage++) {
			rust_sched_dl_bw_test_reset();
			KUNIT_EXPECT_TRUE(
				test, rust_sched_dl_bw_test_state_clear());
			rust_sched_dl_bw_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(
				test, rust_sched_dl_bw_test_state_clear());
			rust_sched_dl_bw_test_exercise(entry);

			KUNIT_EXPECT_EQ(
				test, 1,
				rust_sched_dl_bw_test_failure_count());
			count = dl_bw_count(entry,
					    RUST_SCHED_DL_BW_STAGE_ENTRY);
			KUNIT_EXPECT_GT(test, count, 0);
			count = dl_bw_count(entry,
					    RUST_SCHED_DL_BW_STAGE_ROLLBACK);
			KUNIT_EXPECT_GT(test, count, 0);
			count = dl_bw_count(entry,
					    RUST_SCHED_DL_BW_STAGE_COMPLETE);
			KUNIT_EXPECT_EQ(test, 0, count);
			if (stage == RUST_SCHED_DL_BW_STAGE_PROGRESS) {
				count = dl_bw_count(
					entry,
					RUST_SCHED_DL_BW_STAGE_PROGRESS);
				KUNIT_EXPECT_EQ(test, 1, count);
			}
		}
	}
}

static void sched_dl_bw_stage_order(struct kunit *test)
{
	u32 entry;
	u32 count;

	rust_sched_dl_bw_test_reset();
	rust_sched_dl_bw_test_observe_all();
	for (entry = RUST_SCHED_DL_BW_ENTRY_VISITED;
	     entry <= RUST_SCHED_DL_BW_ENTRY_COUNT; entry++) {
		count = dl_bw_count(entry, RUST_SCHED_DL_BW_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
		count = dl_bw_count(entry, RUST_SCHED_DL_BW_STAGE_PROGRESS);
		KUNIT_EXPECT_GT(test, count, 0);
		count = dl_bw_count(entry, RUST_SCHED_DL_BW_STAGE_COMPLETE);
		KUNIT_EXPECT_GT(test, count, 0);
		count = dl_bw_count(entry, RUST_SCHED_DL_BW_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 0, count);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_sched_dl_bw_test_failure_count());
}
#endif

static struct kunit_case sched_dl_bw_cases[] = {
	KUNIT_CASE(sched_dl_bw_real_task),
	KUNIT_CASE(sched_dl_bw_concurrent),
	KUNIT_CASE(sched_dl_bw_repeat),
#ifdef CONFIG_RUST_SCHED_DL_BANDWIDTH_STATE
	KUNIT_CASE(sched_dl_bw_bandwidth_plan),
	KUNIT_CASE(sched_dl_bw_replenish_plan),
	KUNIT_CASE(sched_dl_bw_constrained_plan),
	KUNIT_CASE(sched_dl_bw_enqueue_plan),
	KUNIT_CASE(sched_dl_bw_dequeue_plan),
	KUNIT_CASE(sched_dl_bw_direct_rollback),
	KUNIT_CASE(sched_dl_bw_failure_matrix),
	KUNIT_CASE(sched_dl_bw_stage_order),
#endif
	{}
};

static struct kunit_suite sched_dl_bw_suite = {
	.name = "sched_dl_bandwidth_state",
	.test_cases = sched_dl_bw_cases,
};

kunit_test_suite(sched_dl_bw_suite);
