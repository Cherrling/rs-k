// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpuidle.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-idle-state-rust.h>

#define IDLE_WORKERS 4
#define IDLE_REPEATS 4

struct sched_idle_state_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_idle_state_worker_fn(void *data)
{
	struct sched_idle_state_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_idle_state_start_workers(struct kunit *test,
			       struct sched_idle_state_worker *workers,
			       struct task_struct **tasks, int count)
{
	int index;

	for (index = 0; index < count; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		tasks[index] = kthread_create(sched_idle_state_worker_fn,
					      &workers[index],
					      "sched-idle-worker");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < count; index++)
		wait_for_completion(&workers[index].started);
	for (index = 0; index < count; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].loops), 0);
	}
	/*
	 * kthread_stop() wakes the caller before the exiting task completes
	 * its release path.  Pace repeated lifecycles so kthreadd does not
	 * copy a new task_struct while the previous child removes its sibling
	 * entry from the shared parent task_struct.
	 */
	msleep(20);
}

static void sched_idle_state_real_task(struct kunit *test)
{
	struct sched_idle_state_worker worker;
	struct task_struct *task;

#ifdef CONFIG_RUST_SCHED_IDLE_STATE
	rust_sched_idle_state_test_reset();
#endif
	sched_idle_state_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_IDLE_STATE
	KUNIT_EXPECT_EQ(test, 0, rust_sched_idle_state_test_failure_count());
#endif
}

static void sched_idle_state_concurrent(struct kunit *test)
{
	struct sched_idle_state_worker workers[IDLE_WORKERS];
	struct task_struct *tasks[IDLE_WORKERS];

#ifdef CONFIG_RUST_SCHED_IDLE_STATE
	rust_sched_idle_state_test_reset();
#endif
	sched_idle_state_start_workers(test, workers, tasks,
				       ARRAY_SIZE(workers));
#ifdef CONFIG_RUST_SCHED_IDLE_STATE
	KUNIT_EXPECT_EQ(test, 0, rust_sched_idle_state_test_failure_count());
#endif
}

static void sched_idle_state_repeat(struct kunit *test)
{
	struct sched_idle_state_worker worker;
	struct task_struct *task;
	int round;

#ifdef CONFIG_RUST_SCHED_IDLE_STATE
	rust_sched_idle_state_test_reset();
#endif
	for (round = 0; round < IDLE_REPEATS; round++)
		sched_idle_state_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_IDLE_STATE
	KUNIT_EXPECT_EQ(test, 0, rust_sched_idle_state_test_failure_count());
#endif
}

#ifdef CONFIG_RUST_SCHED_IDLE_STATE
static u32 idle_count(u32 entry, u32 stage)
{
	return rust_sched_idle_state_test_count(entry, stage);
}

static void sched_idle_state_direct_entries(struct kunit *test)
{
	struct rust_sched_idle_inject_timer timer;
	unsigned long start, end;
	u32 count;
	int before;
	unsigned int cpu;

	rust_sched_idle_state_test_reset();

	before = rust_helper_sched_idle_force_poll_read();
	cpu_idle_poll_ctrl(true);
	KUNIT_EXPECT_EQ(test, before + 1,
			rust_helper_sched_idle_force_poll_read());
	cpu_idle_poll_ctrl(false);
	KUNIT_EXPECT_EQ(test, before, rust_helper_sched_idle_force_poll_read());

	start = rust_helper_sched_idle_cpuidle_text_start();
	end = rust_helper_sched_idle_cpuidle_text_end();
	KUNIT_EXPECT_TRUE(test, cpu_in_idle(start));
	KUNIT_EXPECT_TRUE(test, cpu_in_idle(end - 1));
	KUNIT_EXPECT_FALSE(test, cpu_in_idle(start - 1));
	KUNIT_EXPECT_FALSE(test, cpu_in_idle(end));

	cpu = rust_helper_sched_idle_task_cpu(current);
	KUNIT_EXPECT_EQ(test, (int)cpu, select_task_rq_idle(current, 0, 0));

	memset(&timer, 0, sizeof(timer));
	clear_tsk_need_resched(current);
	KUNIT_EXPECT_EQ(test, HRTIMER_NORESTART,
			idle_inject_timer_fn(&timer.timer));
	KUNIT_EXPECT_EQ(test, 1, timer.done);
	KUNIT_EXPECT_TRUE(test, test_tsk_need_resched(current));
	clear_tsk_need_resched(current);

	count = idle_count(RUST_SCHED_IDLE_ENTRY_POLL_CTRL,
			   RUST_SCHED_IDLE_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, 2, count);
	count = idle_count(RUST_SCHED_IDLE_ENTRY_CPU_IN_IDLE,
			   RUST_SCHED_IDLE_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, 4, count);
	count = idle_count(RUST_SCHED_IDLE_ENTRY_SELECT_RQ,
			   RUST_SCHED_IDLE_STAGE_COMPLETE);
	KUNIT_EXPECT_GE(test, count, 1);
	count = idle_count(RUST_SCHED_IDLE_ENTRY_INJECT_TIMER,
			   RUST_SCHED_IDLE_STAGE_COMPLETE);
	KUNIT_EXPECT_GE(test, count, 1);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_idle_state_test_failure_count());
}

static void sched_idle_state_cpuidle_plans(struct kunit *test)
{
	struct rust_sched_idle_plan plan;

	plan = rust_sched_idle_state_test_plan(true, true, true, true, 4096, 3,
					       false, 10);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_PLAN_RETURN, plan.mode);
	KUNIT_EXPECT_FALSE(test, plan.stop_tick);
	KUNIT_EXPECT_EQ(test, 0ULL, plan.max_latency_ns);

	plan = rust_sched_idle_state_test_plan(false, true, true, true, 4096, 3,
					       false, 10);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_PLAN_DEFAULT, plan.mode);
	KUNIT_EXPECT_FALSE(test, plan.stop_tick);

	plan = rust_sched_idle_state_test_plan(false, false, true, true, 4096,
					       3, false, 10);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_PLAN_S2IDLE, plan.mode);
	KUNIT_EXPECT_TRUE(test, plan.stop_tick);
	KUNIT_EXPECT_EQ(test, 10000ULL, plan.max_latency_ns);

	plan = rust_sched_idle_state_test_plan(false, false, false, true, 4096,
					       3, false, 10);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_PLAN_FORCED, plan.mode);
	KUNIT_EXPECT_TRUE(test, plan.stop_tick);
	KUNIT_EXPECT_EQ(test, 4096ULL, plan.max_latency_ns);

	plan = rust_sched_idle_state_test_plan(false, false, false, false, 0, 2,
					       false, 10);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_PLAN_GOVERNOR, plan.mode);
	KUNIT_EXPECT_TRUE(test, plan.stop_tick);

	plan = rust_sched_idle_state_test_plan(false, false, false, false, 0, 1,
					       false, 10);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_PLAN_SINGLE, plan.mode);
	KUNIT_EXPECT_FALSE(test, plan.stop_tick);

	plan = rust_sched_idle_state_test_plan(false, false, false, false, 0, 1,
					       true, 10);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_PLAN_SINGLE, plan.mode);
	KUNIT_EXPECT_TRUE(test, plan.stop_tick);
}

static void sched_idle_state_play_plan(struct kunit *test)
{
	struct rust_sched_idle_task_snapshot state = {
		.policy = SCHED_FIFO,
		.nr_cpus_allowed = 1,
		.flags = PF_KTHREAD | PF_NO_SETAFFINITY,
		.has_mm = false,
	};
	u32 violations;

	KUNIT_EXPECT_EQ(test, 0U,
			rust_sched_idle_state_test_play_plan(&state, 1));
	state.policy = SCHED_NORMAL;
	state.nr_cpus_allowed = 2;
	state.flags = 0;
	state.has_mm = true;
	violations = RUST_SCHED_IDLE_PLAY_POLICY |
		     RUST_SCHED_IDLE_PLAY_AFFINITY |
		     RUST_SCHED_IDLE_PLAY_KTHREAD |
		     RUST_SCHED_IDLE_PLAY_NO_SETAFFINITY |
		     RUST_SCHED_IDLE_PLAY_DURATION | RUST_SCHED_IDLE_PLAY_MM;
	KUNIT_EXPECT_EQ(test, violations,
			rust_sched_idle_state_test_play_plan(&state, 0));
}

static void sched_idle_state_tick_policy(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_TICK_STOP,
			rust_sched_idle_state_test_tick_policy(true, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_TICK_STOP,
			rust_sched_idle_state_test_tick_policy(false, true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_IDLE_TICK_RETAIN,
			rust_sched_idle_state_test_tick_policy(false, false));
}

static void sched_idle_state_delta_bounds(struct kunit *test)
{
	struct rust_sched_idle_delta delta;

	delta = rust_sched_idle_state_test_delta(0, 100);
	KUNIT_EXPECT_FALSE(test, delta.positive);
	KUNIT_EXPECT_EQ(test, -100, delta.delta);

	delta = rust_sched_idle_state_test_delta(100, 100);
	KUNIT_EXPECT_FALSE(test, delta.positive);
	KUNIT_EXPECT_EQ(test, 0, delta.delta);

	delta = rust_sched_idle_state_test_delta(101, 100);
	KUNIT_EXPECT_TRUE(test, delta.positive);
	KUNIT_EXPECT_EQ(test, 1, delta.delta);

	delta = rust_sched_idle_state_test_delta(0, U64_MAX);
	KUNIT_EXPECT_TRUE(test, delta.positive);
	KUNIT_EXPECT_EQ(test, 1, delta.delta);
}

static void sched_idle_state_direct_rollback(struct kunit *test)
{
	struct rust_sched_idle_inject_timer timer;
	u32 count;
	int before;

	before = rust_helper_sched_idle_force_poll_read();
	rust_sched_idle_state_test_reset();
	rust_sched_idle_state_test_fail_next(RUST_SCHED_IDLE_ENTRY_POLL_CTRL,
					     RUST_SCHED_IDLE_STAGE_PROGRESS);
	cpu_idle_poll_ctrl(true);
	KUNIT_EXPECT_EQ(test, before, rust_helper_sched_idle_force_poll_read());
	KUNIT_EXPECT_EQ(test, 1, rust_sched_idle_state_test_failure_count());
	count = idle_count(RUST_SCHED_IDLE_ENTRY_POLL_CTRL,
			   RUST_SCHED_IDLE_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);
	count = idle_count(RUST_SCHED_IDLE_ENTRY_POLL_CTRL,
			   RUST_SCHED_IDLE_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, 0, count);

	rust_sched_idle_state_test_reset();
	cpu_idle_poll_ctrl(true);
	cpu_idle_poll_ctrl(false);
	KUNIT_EXPECT_EQ(test, before, rust_helper_sched_idle_force_poll_read());

	memset(&timer, 0, sizeof(timer));
	clear_tsk_need_resched(current);
	rust_sched_idle_state_test_reset();
	rust_sched_idle_state_test_fail_next(RUST_SCHED_IDLE_ENTRY_INJECT_TIMER,
					     RUST_SCHED_IDLE_STAGE_PROGRESS);
	KUNIT_EXPECT_EQ(test, HRTIMER_NORESTART,
			idle_inject_timer_fn(&timer.timer));
	KUNIT_EXPECT_EQ(test, 0, timer.done);
	KUNIT_EXPECT_FALSE(test, test_tsk_need_resched(current));
	KUNIT_EXPECT_EQ(test, 1, rust_sched_idle_state_test_failure_count());
	count = idle_count(RUST_SCHED_IDLE_ENTRY_INJECT_TIMER,
			   RUST_SCHED_IDLE_STAGE_ROLLBACK);
	KUNIT_EXPECT_GT(test, count, 0);

	rust_sched_idle_state_test_reset();
	KUNIT_EXPECT_EQ(test, HRTIMER_NORESTART,
			idle_inject_timer_fn(&timer.timer));
	KUNIT_EXPECT_EQ(test, 1, timer.done);
	KUNIT_EXPECT_TRUE(test, test_tsk_need_resched(current));
	clear_tsk_need_resched(current);
}

static void sched_idle_state_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;

	for (entry = RUST_SCHED_IDLE_ENTRY_STATE;
	     entry <= RUST_SCHED_IDLE_ENTRY_COUNT; entry++) {
		for (stage = RUST_SCHED_IDLE_STAGE_ENTRY;
		     stage <= RUST_SCHED_IDLE_STAGE_PROGRESS; stage++) {
			rust_sched_idle_state_test_reset();
			KUNIT_EXPECT_TRUE(
				test, rust_sched_idle_state_test_state_clear());
			rust_sched_idle_state_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(
				test, rust_sched_idle_state_test_state_clear());
			rust_sched_idle_state_test_exercise(entry);

			KUNIT_EXPECT_EQ(
				test, 1,
				rust_sched_idle_state_test_failure_count());
			count = idle_count(entry, RUST_SCHED_IDLE_STAGE_ENTRY);
			KUNIT_EXPECT_GT(test, count, 0);
			count = idle_count(entry,
					   RUST_SCHED_IDLE_STAGE_ROLLBACK);
			KUNIT_EXPECT_GT(test, count, 0);
			count = idle_count(entry,
					   RUST_SCHED_IDLE_STAGE_COMPLETE);
			KUNIT_EXPECT_EQ(test, 0, count);
			if (stage == RUST_SCHED_IDLE_STAGE_PROGRESS) {
				count = idle_count(
					entry, RUST_SCHED_IDLE_STAGE_PROGRESS);
				KUNIT_EXPECT_EQ(test, 1, count);
			}
		}
	}
}

static void sched_idle_state_stage_order(struct kunit *test)
{
	u32 entry;
	u32 count;

	rust_sched_idle_state_test_reset();
	rust_sched_idle_state_test_observe_all();
	for (entry = RUST_SCHED_IDLE_ENTRY_STATE;
	     entry <= RUST_SCHED_IDLE_ENTRY_COUNT; entry++) {
		count = idle_count(entry, RUST_SCHED_IDLE_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
		count = idle_count(entry, RUST_SCHED_IDLE_STAGE_PROGRESS);
		KUNIT_EXPECT_GT(test, count, 0);
		count = idle_count(entry, RUST_SCHED_IDLE_STAGE_COMPLETE);
		KUNIT_EXPECT_GT(test, count, 0);
		count = idle_count(entry, RUST_SCHED_IDLE_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 0, count);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_sched_idle_state_test_failure_count());
}
#endif

static struct kunit_case sched_idle_state_cases[] = {
	KUNIT_CASE(sched_idle_state_real_task),
	KUNIT_CASE(sched_idle_state_concurrent),
	KUNIT_CASE(sched_idle_state_repeat),
#ifdef CONFIG_RUST_SCHED_IDLE_STATE
	KUNIT_CASE(sched_idle_state_direct_entries),
	KUNIT_CASE(sched_idle_state_cpuidle_plans),
	KUNIT_CASE(sched_idle_state_play_plan),
	KUNIT_CASE(sched_idle_state_tick_policy),
	KUNIT_CASE(sched_idle_state_delta_bounds),
	KUNIT_CASE(sched_idle_state_direct_rollback),
	KUNIT_CASE(sched_idle_state_failure_matrix),
	KUNIT_CASE(sched_idle_state_stage_order),
#endif
	{}
};

static struct kunit_suite sched_idle_state_suite = {
	.name = "sched_idle_state",
	.test_cases = sched_idle_state_cases,
};

kunit_test_suite(sched_idle_state_suite);
