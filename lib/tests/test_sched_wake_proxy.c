// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/irqflags.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_wake_proxy_worker {
	struct completion started;
	atomic_t loops;
	atomic_t failures;
};

static int sched_wake_proxy_sleeping_thread(void *data)
{
	struct completion *started = data;

	set_current_state(TASK_INTERRUPTIBLE);
	complete(started);
	schedule();
	__set_current_state(TASK_RUNNING);

	return 0;
}

static int sched_wake_proxy_worker_fn(void *data)
{
	struct sched_wake_proxy_worker *worker = data;
	bool proxy = IS_ENABLED(CONFIG_SCHED_PROXY_EXEC);

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		clear_tsk_need_resched(current);
		if (test_tsk_need_resched(current))
			atomic_inc(&worker->failures);
		set_tsk_need_resched(current);
		if (!test_tsk_need_resched(current))
			atomic_inc(&worker->failures);
		clear_tsk_need_resched(current);
		if (test_tsk_need_resched(current) || !owner_on_cpu(current) ||
		    sched_proxy_exec() != proxy)
			atomic_inc(&worker->failures);
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_wake_proxy_start_workers(struct kunit *test,
			       struct sched_wake_proxy_worker *workers,
			       struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		atomic_set(&workers[i].failures, 0);
		tasks[i] = kthread_create(sched_wake_proxy_worker_fn,
					  &workers[i], "sched-wake-proxy-test");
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

static void sched_wake_proxy_current_flags(struct kunit *test)
{
	clear_tsk_need_resched(current);
	KUNIT_EXPECT_FALSE(test, test_tsk_need_resched(current));
	set_tsk_need_resched(current);
	KUNIT_EXPECT_TRUE(test, test_tsk_need_resched(current));
	set_tsk_need_resched(current);
	KUNIT_EXPECT_TRUE(test, test_tsk_need_resched(current));
	clear_tsk_need_resched(current);
	KUNIT_EXPECT_FALSE(test, test_tsk_need_resched(current));
}

static void sched_wake_proxy_set_current(struct kunit *test)
{
	unsigned long flags;
	bool set;

	clear_tsk_need_resched(current);
	local_irq_save(flags);
	set_need_resched_current();
	set = test_tsk_need_resched(current);
	clear_tsk_need_resched(current);
	local_irq_restore(flags);
	KUNIT_EXPECT_TRUE(test, set);
}

static void sched_wake_proxy_owner_on_cpu(struct kunit *test)
{
	struct task_struct *task;
	struct completion started;

	KUNIT_EXPECT_TRUE(test, owner_on_cpu(current));

	init_completion(&started);
	task = kthread_create(sched_wake_proxy_sleeping_thread, &started,
			      "sched-wake-proxy-sleep");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&started);
	KUNIT_ASSERT_GT(test, wait_task_inactive(task, TASK_INTERRUPTIBLE), 0);
	KUNIT_EXPECT_FALSE(test, owner_on_cpu(task));
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(task));
}

static void sched_wake_proxy_proxy_state(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, IS_ENABLED(CONFIG_SCHED_PROXY_EXEC),
			sched_proxy_exec());
}

static void sched_wake_proxy_concurrent(struct kunit *test)
{
	struct sched_wake_proxy_worker workers[4];
	struct task_struct *tasks[4];

	sched_wake_proxy_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
}

#ifdef CONFIG_RUST_SCHED_WAKE_PROXY_QUEUE_STATE
static void sched_wake_proxy_set_plan(struct kunit *test)
{
	struct {
		bool trace_enabled;
		bool flag_set;
		unsigned int expected;
	} cases[] = {
		{ false, false, RUST_SCHED_WAKE_PROXY_SET_FLAG },
		{ false, true, RUST_SCHED_WAKE_PROXY_SET_FLAG },
		{ true, false,
		  RUST_SCHED_WAKE_PROXY_SET_FLAG |
			  RUST_SCHED_WAKE_PROXY_SET_TRACE },
		{ true, true, RUST_SCHED_WAKE_PROXY_SET_FLAG },
	};
	int i;

	for (i = 0; i < ARRAY_SIZE(cases); i++)
		KUNIT_EXPECT_EQ(test, cases[i].expected,
				rust_sched_wake_proxy_test_set_plan(
					cases[i].trace_enabled,
					cases[i].flag_set));
}

static void sched_wake_proxy_owner_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_wake_proxy_test_owner_plan(false, false));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_wake_proxy_test_owner_plan(false, true));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_wake_proxy_test_owner_plan(true, false));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_wake_proxy_test_owner_plan(true, true));
}

static void sched_wake_proxy_proxy_plan(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_sched_wake_proxy_test_proxy_plan(false));
	KUNIT_EXPECT_TRUE(test, rust_sched_wake_proxy_test_proxy_plan(true));
}

static void sched_wake_proxy_stage_order(struct kunit *test)
{
	unsigned long flags;
	unsigned int stage;

	rust_sched_wake_proxy_test_reset();
	clear_tsk_need_resched(current);
	set_tsk_need_resched(current);
	local_irq_save(flags);
	set_need_resched_current();
	clear_tsk_need_resched(current);
	local_irq_restore(flags);
	for (stage = 0; stage < RUST_SCHED_WAKE_PROXY_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GT(test, rust_sched_wake_proxy_test_count(stage),
				0);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_wake_proxy_test_failure_count());
}

static void sched_wake_proxy_failure_injection(struct kunit *test)
{
	unsigned int count;
	unsigned int stage;
	bool pending;

	rust_sched_wake_proxy_test_reset();
	stage = RUST_SCHED_WAKE_PROXY_STAGE_SET_FLAG;
	rust_sched_wake_proxy_test_fail_next(stage);
	set_tsk_need_resched(current);
	clear_tsk_need_resched(current);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_wake_proxy_test_failure_count());
	count = rust_sched_wake_proxy_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, count);
	pending = rust_sched_wake_proxy_test_should_fail(stage);
	KUNIT_EXPECT_FALSE(test, pending);
}
#endif

static struct kunit_case sched_wake_proxy_cases[] = {
	KUNIT_CASE(sched_wake_proxy_current_flags),
	KUNIT_CASE(sched_wake_proxy_set_current),
	KUNIT_CASE(sched_wake_proxy_owner_on_cpu),
	KUNIT_CASE(sched_wake_proxy_proxy_state),
	KUNIT_CASE(sched_wake_proxy_concurrent),
#ifdef CONFIG_RUST_SCHED_WAKE_PROXY_QUEUE_STATE
	KUNIT_CASE(sched_wake_proxy_set_plan),
	KUNIT_CASE(sched_wake_proxy_owner_plan),
	KUNIT_CASE(sched_wake_proxy_proxy_plan),
	KUNIT_CASE(sched_wake_proxy_stage_order),
	KUNIT_CASE(sched_wake_proxy_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_wake_proxy_suite = {
	.name = "sched_wake_proxy_queue",
	.test_cases = sched_wake_proxy_cases,
};

kunit_test_suite(sched_wake_proxy_suite);
