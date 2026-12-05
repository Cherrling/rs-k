// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_rq_lock_worker {
	struct completion started;
	atomic_t loops;
	atomic_t failures;
};

static int sched_rq_lock_worker_fn(void *data)
{
	struct sched_rq_lock_worker *worker = data;
	unsigned int cpu;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		cpu = task_cpu(current);
		if (cpu >= nr_cpu_ids || !task_is_runnable(current) ||
		    !sched_task_on_rq(current) || !task_curr(current) ||
		    idle_cpu(cpu))
			atomic_inc(&worker->failures);
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void sched_rq_lock_start_workers(struct kunit *test,
					struct sched_rq_lock_worker *workers,
					struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		atomic_set(&workers[i].failures, 0);
		tasks[i] = kthread_create(sched_rq_lock_worker_fn, &workers[i],
					  "sched-rq-lock-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[i].failures));
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
	}
}

static void sched_rq_lock_current_task(struct kunit *test)
{
	unsigned int cpu = task_cpu(current);

	KUNIT_EXPECT_LT(test, cpu, nr_cpu_ids);
	KUNIT_EXPECT_EQ(test, smp_processor_id(), cpu);
	KUNIT_EXPECT_TRUE(test, task_is_runnable(current));
	KUNIT_EXPECT_TRUE(test, sched_task_on_rq(current));
	KUNIT_EXPECT_TRUE(test, task_curr(current));
	KUNIT_EXPECT_FALSE(test, idle_cpu(cpu));
}

#ifdef CONFIG_RUST_SCHED_RQ_LOCK_PREEMPTION_STATE
static void sched_rq_lock_task_state_plan(struct kunit *test)
{
	unsigned int delayed;
	unsigned int migrating;
	unsigned int queued;
	unsigned int state;

	state = rust_sched_rq_lock_test_task_state(0);
	KUNIT_EXPECT_EQ(test, 0, state);
	queued = RUST_SCHED_RQ_LOCK_TASK_ON_RQ_QUEUED;
	state = rust_sched_rq_lock_test_task_state(queued);
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_RQ_LOCK_TEST_RUNNABLE |
				RUST_SCHED_RQ_LOCK_TEST_QUEUED,
			state);
	delayed = queued | RUST_SCHED_RQ_LOCK_DELAYED_FLAG;
	state = rust_sched_rq_lock_test_task_state(delayed);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RQ_LOCK_TEST_QUEUED, state);
	migrating = RUST_SCHED_RQ_LOCK_TASK_ON_RQ_MIGRATING;
	state = rust_sched_rq_lock_test_task_state(migrating);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RQ_LOCK_TEST_RUNNABLE, state);
}

static void sched_rq_lock_idle_plan(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_sched_rq_lock_test_idle(true, 0, false));
	KUNIT_EXPECT_FALSE(test, rust_sched_rq_lock_test_idle(false, 0, false));
	KUNIT_EXPECT_FALSE(test, rust_sched_rq_lock_test_idle(true, 1, false));
	KUNIT_EXPECT_FALSE(test, rust_sched_rq_lock_test_idle(true, 0, true));
}

static unsigned int
sched_rq_lock_validation_plan(struct sched_rq_lock_state *state,
			      unsigned int new_cpu)
{
	state->state = TASK_RUNNING;
	state->task_cpu = 1;
	state->wake_cpu = 1;
	state->on_rq = RUST_SCHED_RQ_LOCK_TASK_ON_RQ_QUEUED;
	state->on_rq_migrating = true;
	state->fair_class = true;
	state->lockdep_enabled = true;
	state->lock_held = true;
	state->cpu_online = true;
	return rust_sched_rq_lock_test_plan(state, new_cpu);
}

static void sched_rq_lock_validation_order(struct kunit *test)
{
	struct sched_rq_lock_state state = {};
	unsigned int plan;

	plan = sched_rq_lock_validation_plan(&state, 2);
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RQ_LOCK_PLAN_MIGRATE, plan);

	state.state = TASK_UNINTERRUPTIBLE;
	state.on_rq = 0;
	state.fair_class = false;
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_RQ_LOCK_WARN_BLOCKED |
				RUST_SCHED_RQ_LOCK_PLAN_MIGRATE,
			rust_sched_rq_lock_test_plan(&state, 2));

	sched_rq_lock_validation_plan(&state, 1);
	state.on_rq_migrating = false;
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RQ_LOCK_WARN_FAIR_STATE,
			rust_sched_rq_lock_test_plan(&state, 1));

	sched_rq_lock_validation_plan(&state, 1);
	state.lock_held = false;
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RQ_LOCK_WARN_LOCK,
			rust_sched_rq_lock_test_plan(&state, 1));

	sched_rq_lock_validation_plan(&state, 2);
	state.cpu_online = false;
	KUNIT_EXPECT_EQ(test,
			RUST_SCHED_RQ_LOCK_WARN_OFFLINE |
				RUST_SCHED_RQ_LOCK_PLAN_MIGRATE,
			rust_sched_rq_lock_test_plan(&state, 2));

	sched_rq_lock_validation_plan(&state, 1);
	state.migration_disabled = true;
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RQ_LOCK_WARN_MIGRATION_DISABLED,
			rust_sched_rq_lock_test_plan(&state, 1));

	sched_rq_lock_validation_plan(&state, 1);
	state.migration_disabled = true;
	state.proxy_exec = true;
	state.blocked = true;
	state.task_cpu = 0;
	state.wake_cpu = 1;
	KUNIT_EXPECT_EQ(test, RUST_SCHED_RQ_LOCK_PLAN_MIGRATE,
			rust_sched_rq_lock_test_plan(&state, 1));
}

static void sched_rq_lock_stage_order(struct kunit *test)
{
	struct sched_rq_lock_state state = {};
	unsigned int stage;

	rust_sched_rq_lock_test_reset();
	sched_rq_lock_validation_plan(&state, 2);
	sched_rq_lock_validation_plan(&state, 1);
	for (stage = 0; stage < RUST_SCHED_RQ_LOCK_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GT(test, rust_sched_rq_lock_test_count(stage), 0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_rq_lock_test_failure_count());
}

static void sched_rq_lock_failure_injection(struct kunit *test)
{
	struct sched_rq_lock_state state = {};
	unsigned int class_stage;
	unsigned int count;
	bool pending;

	rust_sched_rq_lock_test_reset();
	class_stage = RUST_SCHED_RQ_LOCK_STAGE_CLASS;
	rust_sched_rq_lock_test_fail_next(class_stage);
	sched_rq_lock_validation_plan(&state, 2);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_rq_lock_test_failure_count());
	count = rust_sched_rq_lock_test_count(class_stage);
	KUNIT_EXPECT_EQ(test, 1, count);
	pending = rust_sched_rq_lock_test_should_fail(class_stage);
	KUNIT_EXPECT_FALSE(test, pending);
}
#endif

static void sched_rq_lock_concurrent(struct kunit *test)
{
	struct sched_rq_lock_worker workers[4];
	struct task_struct *tasks[4];

	sched_rq_lock_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
}

static void sched_rq_lock_repeat(struct kunit *test)
{
	struct sched_rq_lock_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_rq_lock_start_workers(test, &worker, &task, 1);
}

static struct kunit_case sched_rq_lock_cases[] = {
	KUNIT_CASE(sched_rq_lock_current_task),
#ifdef CONFIG_RUST_SCHED_RQ_LOCK_PREEMPTION_STATE
	KUNIT_CASE(sched_rq_lock_task_state_plan),
	KUNIT_CASE(sched_rq_lock_idle_plan),
	KUNIT_CASE(sched_rq_lock_validation_order),
	KUNIT_CASE(sched_rq_lock_stage_order),
	KUNIT_CASE(sched_rq_lock_failure_injection),
#endif
	KUNIT_CASE(sched_rq_lock_concurrent),
	KUNIT_CASE(sched_rq_lock_repeat),
	{}
};

static struct kunit_suite sched_rq_lock_suite = {
	.name = "sched_rq_lock",
	.test_cases = sched_rq_lock_cases,
};

kunit_test_suite(sched_rq_lock_suite);
