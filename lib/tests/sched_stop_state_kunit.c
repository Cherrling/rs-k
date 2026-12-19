// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-stop-state-rust.h>

#define STOP_WORKERS 4
#define STOP_REPEATS 4

struct sched_stop_worker {
	struct completion started;
	struct task_struct *owner;
	atomic_t loops;
	atomic_t selections;
	atomic_t mismatches;
	int expected_cpu;
};

static int sched_stop_worker_fn(void *data)
{
	struct sched_stop_worker *worker = data;
	int selected;

	atomic_inc(&worker->loops);
	if (worker->owner) {
		selected = select_task_rq_stop(worker->owner, -1, 0);
		atomic_inc(&worker->selections);
		if (selected != worker->expected_cpu)
			atomic_inc(&worker->mismatches);
	}
	complete(&worker->started);

	while (!kthread_should_stop()) {
		cond_resched();
		atomic_inc(&worker->loops);
		if (worker->owner) {
			selected = select_task_rq_stop(worker->owner, -1, 0);
			atomic_inc(&worker->selections);
			if (selected != worker->expected_cpu)
				atomic_inc(&worker->mismatches);
		}
	}

	return 0;
}

static void sched_stop_start_workers(struct kunit *test,
				     struct sched_stop_worker *workers,
				     struct task_struct **tasks, int count)
{
	int index;

	for (index = 0; index < count; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		atomic_set(&workers[index].selections, 0);
		atomic_set(&workers[index].mismatches, 0);
		workers[index].expected_cpu = index % num_online_cpus();
		tasks[index] = kthread_create(sched_stop_worker_fn,
					      &workers[index],
					      "sched-stop-worker");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
		workers[index].owner = tasks[index];
		kthread_bind(tasks[index], workers[index].expected_cpu);
	}
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < count; index++)
		wait_for_completion(&workers[index].started);
	msleep(20);
	for (index = 0; index < count; index++) {
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[index]));
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].loops), 0);
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].selections),
				0);
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&workers[index].mismatches));
	}
	/*
	 * kthread_stop() returns before the child completes its release path.
	 * Pace repeated lifecycles so kthreadd does not copy a new task while
	 * the previous child removes its sibling entry.
	 */
	msleep(20);
}

static void sched_stop_state_real_task(struct kunit *test)
{
	struct sched_stop_worker worker;
	struct task_struct *task;

	sched_stop_start_workers(test, &worker, &task, 1);
}

static void sched_stop_state_concurrent(struct kunit *test)
{
	struct sched_stop_worker workers[STOP_WORKERS];
	struct task_struct *tasks[STOP_WORKERS];

	sched_stop_start_workers(test, workers, tasks, ARRAY_SIZE(workers));
}

static void sched_stop_state_repeat(struct kunit *test)
{
	struct sched_stop_worker worker;
	struct task_struct *task;
	int round;

	for (round = 0; round < STOP_REPEATS; round++)
		sched_stop_start_workers(test, &worker, &task, 1);
}

static void sched_stop_state_callback_purity(struct kunit *test)
{
	/* These callbacks deliberately ignore their arguments. */
	wakeup_preempt_stop(NULL, NULL, 0);
	task_tick_stop(NULL, NULL, 0);
	update_curr_stop(NULL);
}

#ifdef CONFIG_RUST_SCHED_STOP_STATE
static u32 stop_count(u32 entry, u32 stage)
{
	return rust_sched_stop_test_count(entry, stage);
}

static void sched_stop_state_direct_entries(struct kunit *test)
{
	struct sched_stop_worker worker;
	struct task_struct *task;
	int selected;

	init_completion(&worker.started);
	atomic_set(&worker.loops, 0);
	atomic_set(&worker.selections, 0);
	atomic_set(&worker.mismatches, 0);
	worker.owner = NULL;
	task = kthread_create(sched_stop_worker_fn, &worker,
			      "sched-stop-direct");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	kthread_bind(task, 0);

	rust_sched_stop_test_scope(true);
	rust_sched_stop_test_reset();
	rust_sched_stop_test_capture(true);
	selected = select_task_rq_stop(task, -1, 0);
	KUNIT_EXPECT_EQ(test, (int)task_cpu(task), selected);
	wakeup_preempt_stop(NULL, NULL, 0);
	task_tick_stop(NULL, NULL, 0);
	update_curr_stop(NULL);
	rust_sched_stop_test_capture(false);

	KUNIT_EXPECT_GT(test,
			stop_count(RUST_SCHED_STOP_TEST_ENTRY_SELECT_RQ,
				   RUST_SCHED_STOP_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			stop_count(RUST_SCHED_STOP_TEST_ENTRY_WAKE_PREEMPT,
				   RUST_SCHED_STOP_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			stop_count(RUST_SCHED_STOP_TEST_ENTRY_TASK_TICK,
				   RUST_SCHED_STOP_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			stop_count(RUST_SCHED_STOP_TEST_ENTRY_UPDATE_CURR,
				   RUST_SCHED_STOP_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_stop_test_failure_count());

	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&worker.started);
	KUNIT_ASSERT_EQ(test, 0, kthread_stop(task));
	msleep(20);
}

static void sched_stop_state_setup_plan(struct kunit *test)
{
	u32 steps[RUST_SCHED_STOP_SETUP_STEP_COUNT];

	memset(steps, 0, sizeof(steps));
	KUNIT_EXPECT_EQ(test, 5U,
			rust_sched_stop_test_setup_plan(true, true, steps));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_SCHEDULER, steps[0]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_STOP_CLASS, steps[1]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_PI_CLASS, steps[2]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_PUBLISH, steps[3]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_RT_CLASS, steps[4]);

	KUNIT_EXPECT_EQ(test, 4U,
			rust_sched_stop_test_setup_plan(true, false, steps));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_SCHEDULER, steps[0]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_STOP_CLASS, steps[1]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_PI_CLASS, steps[2]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_PUBLISH, steps[3]);

	KUNIT_EXPECT_EQ(test, 2U,
			rust_sched_stop_test_setup_plan(false, true, steps));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_PUBLISH, steps[0]);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_RT_CLASS, steps[1]);

	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_stop_test_setup_plan(false, false, steps));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_SETUP_PUBLISH, steps[0]);
}

static void sched_stop_state_runnable_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_stop_test_runnable_plan(false, false));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_stop_test_runnable_plan(false, true));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_stop_test_runnable_plan(true, false));
	KUNIT_EXPECT_TRUE(test, rust_sched_stop_test_runnable_plan(true, true));
}

static void sched_stop_state_callback_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_sched_stop_test_pick_plan(false, true));
	KUNIT_EXPECT_FALSE(test, rust_sched_stop_test_pick_plan(true, false));
	KUNIT_EXPECT_TRUE(test, rust_sched_stop_test_pick_plan(true, true));

	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_PRIO_RETURN,
			rust_sched_stop_test_prio_plan(42, 42));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_PRIO_BUG,
			rust_sched_stop_test_prio_plan(41, 42));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_STOP_PRIO_BUG,
			rust_sched_stop_test_prio_plan(UINT_MAX, UINT_MAX - 1));
}

static void sched_stop_state_account_plan(struct kunit *test)
{
	struct rust_sched_stop_account_plan plan;

	plan = rust_sched_stop_test_account_plan(false);
	KUNIT_EXPECT_EQ(test, 1, plan.delta);
	KUNIT_EXPECT_FALSE(test, plan.subtract);
	KUNIT_EXPECT_FALSE(test, plan.returns_true);

	plan = rust_sched_stop_test_account_plan(true);
	KUNIT_EXPECT_EQ(test, -1, plan.delta);
	KUNIT_EXPECT_TRUE(test, plan.subtract);
	KUNIT_EXPECT_TRUE(test, plan.returns_true);
}

static void sched_stop_state_direct_rollback(struct kunit *test)
{
	u32 count;
	int selected;
	bool dequeued;

	rust_sched_stop_test_scope(true);

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_SET_STOP,
				       RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
	rust_sched_stop_test_capture(true);
	sched_set_stop_task(0, NULL);
	rust_sched_stop_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_stop_test_failure_count());
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_SET_STOP,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_SET_STOP,
			   RUST_SCHED_STOP_TEST_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, 0, count);

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_RUNNABLE,
				       RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
	rust_sched_stop_test_capture(true);
	KUNIT_EXPECT_FALSE(test, sched_stop_runnable(NULL));
	rust_sched_stop_test_capture(false);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_RUNNABLE,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_RUNNABLE,
			   RUST_SCHED_STOP_TEST_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, 0, count);

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_SELECT_RQ,
				       RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
	rust_sched_stop_test_capture(true);
	selected = select_task_rq_stop(NULL, 73, 0);
	rust_sched_stop_test_capture(false);
	KUNIT_EXPECT_EQ(test, 73, selected);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_SELECT_RQ,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_SET_NEXT,
				       RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
	rust_sched_stop_test_capture(true);
	set_next_task_stop(NULL, NULL, false);
	rust_sched_stop_test_capture(false);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_SET_NEXT,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_ENQUEUE,
				       RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
	rust_sched_stop_test_capture(true);
	enqueue_task_stop(NULL, NULL, 0);
	rust_sched_stop_test_capture(false);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_ENQUEUE,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_DEQUEUE,
				       RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
	rust_sched_stop_test_capture(true);
	dequeued = dequeue_task_stop(NULL, NULL, 0);
	rust_sched_stop_test_capture(false);
	KUNIT_EXPECT_TRUE(test, dequeued);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_DEQUEUE,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_YIELD,
				       RUST_SCHED_STOP_TEST_STAGE_ENTRY);
	rust_sched_stop_test_capture(true);
	yield_task_stop(NULL);
	rust_sched_stop_test_capture(false);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_YIELD,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_stop_test_failure_count());

	rust_sched_stop_test_reset();
	rust_sched_stop_test_fail_next(RUST_SCHED_STOP_TEST_ENTRY_PRIO,
				       RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
	rust_sched_stop_test_capture(true);
	prio_changed_stop(NULL, NULL, 0);
	rust_sched_stop_test_capture(false);
	count = stop_count(RUST_SCHED_STOP_TEST_ENTRY_PRIO,
			   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
}

static void sched_stop_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;

	rust_sched_stop_test_scope(true);
	for (entry = RUST_SCHED_STOP_TEST_ENTRY_SET_STOP;
	     entry <= RUST_SCHED_STOP_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_SCHED_STOP_TEST_STAGE_ENTRY;
		     stage <= RUST_SCHED_STOP_TEST_STAGE_PROGRESS; stage++) {
			rust_sched_stop_test_reset();
			KUNIT_EXPECT_TRUE(test,
					  rust_sched_stop_test_state_clear());
			rust_sched_stop_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(test,
					   rust_sched_stop_test_state_clear());
			rust_sched_stop_test_exercise(entry);

			KUNIT_EXPECT_EQ(test, 1,
					rust_sched_stop_test_failure_count());
			count = stop_count(entry,
					   RUST_SCHED_STOP_TEST_STAGE_ENTRY);
			KUNIT_EXPECT_GT(test, count, 0);
			count = stop_count(entry,
					   RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
			KUNIT_EXPECT_GT(test, count, 0);
			count = stop_count(entry,
					   RUST_SCHED_STOP_TEST_STAGE_COMPLETE);
			KUNIT_EXPECT_EQ(test, 0, count);
		}
	}
}

static void sched_stop_state_stage_order(struct kunit *test)
{
	u32 entry;
	u32 count;

	rust_sched_stop_test_scope(true);
	rust_sched_stop_test_reset();
	rust_sched_stop_test_observe_all();
	for (entry = RUST_SCHED_STOP_TEST_ENTRY_SET_STOP;
	     entry <= RUST_SCHED_STOP_TEST_ENTRY_COUNT; entry++) {
		count = stop_count(entry, RUST_SCHED_STOP_TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
		count = stop_count(entry, RUST_SCHED_STOP_TEST_STAGE_PROGRESS);
		KUNIT_EXPECT_GT(test, count, 0);
		count = stop_count(entry, RUST_SCHED_STOP_TEST_STAGE_COMPLETE);
		KUNIT_EXPECT_GT(test, count, 0);
		count = stop_count(entry, RUST_SCHED_STOP_TEST_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 0, count);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_sched_stop_test_failure_count());
}
#endif

static struct kunit_case sched_stop_state_cases[] = {
	KUNIT_CASE(sched_stop_state_real_task),
	KUNIT_CASE(sched_stop_state_concurrent),
	KUNIT_CASE(sched_stop_state_repeat),
	KUNIT_CASE(sched_stop_state_callback_purity),
#ifdef CONFIG_RUST_SCHED_STOP_STATE
	KUNIT_CASE(sched_stop_state_direct_entries),
	KUNIT_CASE(sched_stop_state_setup_plan),
	KUNIT_CASE(sched_stop_state_runnable_plan),
	KUNIT_CASE(sched_stop_state_callback_plan),
	KUNIT_CASE(sched_stop_state_account_plan),
	KUNIT_CASE(sched_stop_state_direct_rollback),
	KUNIT_CASE(sched_stop_state_failure_matrix),
	KUNIT_CASE(sched_stop_state_stage_order),
#endif
	{}
};

static struct kunit_suite sched_stop_state_suite = {
	.name = "sched_stop_state",
	.test_cases = sched_stop_state_cases,
};

kunit_test_suite(sched_stop_state_suite);
