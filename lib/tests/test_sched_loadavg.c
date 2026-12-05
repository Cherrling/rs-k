// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched/loadavg.h>
#include <linux/sched/loadavg-rust.h>
#include <linux/string.h>

#define SCHED_LOAD_WORKERS 4
#define SCHED_LOAD_WORKER_LOOPS 4
#define SCHED_LOAD_TIMEOUT_MS 30000

struct sched_load_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_load_worker_fn(void *data)
{
	struct sched_load_worker *worker = data;
	unsigned long loads[3];
	int i;

	complete(&worker->started);
	for (i = 0; i < SCHED_LOAD_WORKER_LOOPS; i++) {
		get_avenrun(loads, FIXED_1 / 200, 0);
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	while (!kthread_should_stop())
		schedule_timeout_interruptible(1);

	return 0;
}

static void sched_load_start_workers(struct kunit *test,
				     struct sched_load_worker *workers,
				     struct task_struct **tasks, int count)
{
	unsigned long timeout = msecs_to_jiffies(SCHED_LOAD_TIMEOUT_MS);
	struct completion *started;
	unsigned long wait;
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_load_worker_fn, &workers[i],
					  "sched-load-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++) {
		started = &workers[i].started;
		wait = wait_for_completion_timeout(started, timeout);
		KUNIT_ASSERT_TRUE(test, wait);
	}

	msleep(20);

	for (i = 0; i < count; i++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
		KUNIT_EXPECT_EQ(test, SCHED_LOAD_WORKER_LOOPS,
				atomic_read(&workers[i].loops));
	}
}

static void sched_load_get_avenrun(struct kunit *test)
{
	unsigned long before[3];
	unsigned long after[3];
	unsigned long loads[3];
	unsigned long update;
	unsigned long offset = FIXED_1 / 200;
	long tasks;
	int retry;

	for (retry = 0; retry < 100; retry++) {
		sched_loadavg_test_snapshot(before, &tasks, &update);
		get_avenrun(loads, offset, 0);
		sched_loadavg_test_snapshot(after, &tasks, &update);
		if (!memcmp(before, after, sizeof(before)))
			break;
	}

	KUNIT_ASSERT_LT(test, retry, 100);
	KUNIT_EXPECT_EQ(test, before[0] + offset, loads[0]);
	KUNIT_EXPECT_EQ(test, before[1] + offset, loads[1]);
	KUNIT_EXPECT_EQ(test, before[2] + offset, loads[2]);
}

static void sched_load_fold_direct(struct kunit *test)
{
	struct rq *rq;
	long delta;

	rq = sched_loadavg_test_rq_alloc(5, 2, 4, 0);
	KUNIT_ASSERT_NOT_NULL(test, rq);

	delta = calc_load_fold_active(rq, 1);
	KUNIT_EXPECT_EQ(test, 2, delta);
	KUNIT_EXPECT_EQ(test, 6, sched_loadavg_test_rq_active(rq));

	delta = calc_load_fold_active(rq, 1);
	KUNIT_EXPECT_EQ(test, 0, delta);
	KUNIT_EXPECT_EQ(test, 6, sched_loadavg_test_rq_active(rq));
	sched_loadavg_test_rq_free(rq);

	rq = sched_loadavg_test_rq_alloc(1, 0, 7, 0);
	KUNIT_ASSERT_NOT_NULL(test, rq);
	delta = calc_load_fold_active(rq, 0);
	KUNIT_EXPECT_EQ(test, -6, delta);
	KUNIT_EXPECT_EQ(test, 1, sched_loadavg_test_rq_active(rq));
	sched_loadavg_test_rq_free(rq);
}

static void sched_load_concurrent_workers(struct kunit *test)
{
	struct sched_load_worker workers[SCHED_LOAD_WORKERS];
	struct task_struct *tasks[SCHED_LOAD_WORKERS];
#ifdef CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE
	unsigned int ticks;
	unsigned int reads;
#endif

#ifdef CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE
	rust_sched_load_test_reset();
#endif
	sched_load_start_workers(test, workers, tasks, ARRAY_SIZE(workers));
#ifdef CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE
	ticks = rust_sched_load_test_count(RUST_SCHED_LOAD_STAGE_TICK_ENTRY);
	reads = rust_sched_load_test_count(RUST_SCHED_LOAD_STAGE_GET_ENTRY);
	KUNIT_EXPECT_GT(test, ticks, 0);
	KUNIT_EXPECT_GT(test, reads, 0);
#endif
}

static void sched_load_repeat_workers(struct kunit *test)
{
	struct sched_load_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_load_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE
static void sched_load_arithmetic(struct kunit *test)
{
	unsigned long load = FIXED_1;
	unsigned long exp = FIXED_1 >> 1;
	unsigned long active = FIXED_1;

	KUNIT_EXPECT_EQ(test, load,
			rust_sched_load_test_calc_load(load, FIXED_1, active));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_load_test_calc_load(0, 0, 0));
	KUNIT_EXPECT_EQ(test, active,
			rust_sched_load_test_calc_load(load, exp, active));
	KUNIT_EXPECT_EQ(test, load,
			rust_sched_load_test_calc_load_n(load, exp, active, 0));
	KUNIT_EXPECT_EQ(test, rust_sched_load_test_calc_load(load, exp, active),
			rust_sched_load_test_calc_load_n(load, exp, active, 1));

	KUNIT_EXPECT_TRUE(test, rust_sched_load_test_time_before(99, 100));
	KUNIT_EXPECT_FALSE(test, rust_sched_load_test_time_before(100, 100));
	KUNIT_EXPECT_FALSE(test, rust_sched_load_test_time_before(101, 100));
}

static void sched_load_fold_and_global_state(struct kunit *test)
{
	struct rust_sched_load_fold_result fold;
	struct rust_sched_load_global_result global;
	unsigned long loads[3] = { FIXED_1, FIXED_1, FIXED_1 };

	fold = rust_sched_load_test_fold(5, 2, 1, 4);
	KUNIT_EXPECT_EQ(test, 2, fold.delta);
	KUNIT_EXPECT_EQ(test, 6, fold.active);

	fold = rust_sched_load_test_fold(1, 0, 0, 7);
	KUNIT_EXPECT_EQ(test, -6, fold.delta);
	KUNIT_EXPECT_EQ(test, 1, fold.active);

	global = rust_sched_load_test_global(100, 2, loads);
	KUNIT_EXPECT_EQ(test, 2212, global.avenrun[0]);
	KUNIT_EXPECT_EQ(test, 2082, global.avenrun[1]);
	KUNIT_EXPECT_EQ(test, 2059, global.avenrun[2]);
	KUNIT_EXPECT_EQ(test, 100 + LOAD_FREQ, global.update);

	global = rust_sched_load_test_global(100, 0, loads);
	KUNIT_EXPECT_EQ(test, EXP_1, global.avenrun[0]);
	KUNIT_EXPECT_EQ(test, EXP_5, global.avenrun[1]);
	KUNIT_EXPECT_EQ(test, EXP_15, global.avenrun[2]);
}

static void sched_load_catchup_and_tick_state(struct kunit *test)
{
	struct rust_sched_load_catchup_result catchup;
	struct rust_sched_load_tick_result tick;
	unsigned long loads[3] = { FIXED_1, FIXED_1, FIXED_1 };
	unsigned long sample = 100;
	unsigned long now = sample + 10 + 2 * LOAD_FREQ + 5;

	catchup = rust_sched_load_test_catchup(sample, now, 2, loads);
	KUNIT_EXPECT_TRUE(test, catchup.updated);
	KUNIT_EXPECT_EQ(test, 3, catchup.periods);
	KUNIT_EXPECT_EQ(test, 2502, catchup.avenrun[0]);
	KUNIT_EXPECT_EQ(test, 2148, catchup.avenrun[1]);
	KUNIT_EXPECT_EQ(test, 2081, catchup.avenrun[2]);
	KUNIT_EXPECT_EQ(test, sample + 3 * LOAD_FREQ, catchup.update);

	catchup = rust_sched_load_test_catchup(sample, sample + 9, 2, loads);
	KUNIT_EXPECT_FALSE(test, catchup.updated);
	KUNIT_EXPECT_EQ(test, 0, catchup.periods);
	KUNIT_EXPECT_EQ(test, sample, catchup.update);

	tick = rust_sched_load_test_tick(99, 100, 5, 2, 4);
	KUNIT_EXPECT_FALSE(test, tick.due);
	KUNIT_EXPECT_EQ(test, 4, tick.active);
	KUNIT_EXPECT_EQ(test, 100, tick.update);

	tick = rust_sched_load_test_tick(100, 100, 5, 2, 4);
	KUNIT_EXPECT_TRUE(test, tick.due);
	KUNIT_EXPECT_EQ(test, 3, tick.delta);
	KUNIT_EXPECT_EQ(test, 7, tick.active);
	KUNIT_EXPECT_EQ(test, 100 + LOAD_FREQ, tick.update);
}

static void sched_load_stage_order(struct kunit *test)
{
	unsigned int stage;

	rust_sched_load_test_reset();
	for (stage = 0; stage < RUST_SCHED_LOAD_STAGE_COUNT; stage++)
		rust_sched_load_test_observe_stage(stage);

	for (stage = 0; stage < RUST_SCHED_LOAD_STAGE_COUNT; stage++)
		KUNIT_EXPECT_EQ(test, 1, rust_sched_load_test_count(stage));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_load_test_failure_count());
}

static void sched_load_failure_injection(struct kunit *test)
{
	unsigned int stage = RUST_SCHED_LOAD_STAGE_GLOBAL_CATCHUP;

	rust_sched_load_test_reset();
	rust_sched_load_test_fail_next(stage);
	KUNIT_EXPECT_FALSE(test, rust_sched_load_test_observe_stage(stage));
	KUNIT_EXPECT_EQ(test, 1, rust_sched_load_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, rust_sched_load_test_count(stage));
	KUNIT_EXPECT_FALSE(test, rust_sched_load_test_should_fail(stage));
}
#endif

static struct kunit_case sched_load_cases[] = {
	KUNIT_CASE(sched_load_get_avenrun),
	KUNIT_CASE(sched_load_fold_direct),
	KUNIT_CASE(sched_load_concurrent_workers),
	KUNIT_CASE(sched_load_repeat_workers),
#ifdef CONFIG_RUST_SCHED_LOAD_IDLE_BALANCE_STATE
	KUNIT_CASE(sched_load_arithmetic),
	KUNIT_CASE(sched_load_fold_and_global_state),
	KUNIT_CASE(sched_load_catchup_and_tick_state),
	KUNIT_CASE(sched_load_stage_order),
	KUNIT_CASE(sched_load_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_load_suite = {
	.name = "sched_loadavg",
	.test_cases = sched_load_cases,
};

kunit_test_suite(sched_load_suite);
