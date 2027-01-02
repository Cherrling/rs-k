// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/mutex.h>
#include <linux/sched-proxy-exec-state-rust.h>
#include <linux/sched.h>

#define SCHED_PROXY_TEST_WORKERS 4
#define SCHED_PROXY_TEST_ITERATIONS 128

struct sched_proxy_sleep_target {
	struct completion started;
	struct completion release;
};

struct sched_proxy_worker {
	struct completion started;
	struct mutex *lock; /* Worker contention mutex. */
	atomic_t loops;
};

static int sched_proxy_sleeping_target(void *data)
{
	struct sched_proxy_sleep_target *target = data;

	complete(&target->started);
	wait_for_completion(&target->release);
	while (!kthread_should_stop())
		schedule_timeout_idle(1);
	return 0;
}

static void sched_proxy_set_blocked_on(struct task_struct *task,
				       struct mutex *lock)
{
	raw_spin_lock(&task->blocked_lock);
	task->blocked_on = lock;
	raw_spin_unlock(&task->blocked_lock);
	WRITE_ONCE(task->is_blocked, 1);
}

static void sched_proxy_restore_task_state(struct task_struct *task,
					   struct mutex *old_lock,
					   bool old_blocked)
{
	raw_spin_lock(&task->blocked_lock);
	task->blocked_on = old_lock;
	raw_spin_unlock(&task->blocked_lock);
	WRITE_ONCE(task->is_blocked, old_blocked);
}

static void sched_proxy_restore_donor(struct task_struct *task,
				      struct task_struct *old_donor)
{
	raw_spin_lock(&task->blocked_lock);
	task->blocked_donor = old_donor;
	raw_spin_unlock(&task->blocked_lock);
}

static struct task_struct *
sched_proxy_start_sleeping_target(struct kunit *test,
				  struct sched_proxy_sleep_target *target,
				  const char *name)
{
	struct task_struct *task;

	init_completion(&target->started);
	init_completion(&target->release);
	task = kthread_run(sched_proxy_sleeping_target, target, "%s", name);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));
	wait_for_completion(&target->started);
	KUNIT_ASSERT_GT(test, wait_task_inactive(task, TASK_UNINTERRUPTIBLE),
			0U);
	return task;
}

static void
sched_proxy_stop_sleeping_target(struct sched_proxy_sleep_target *target,
				 struct task_struct *task)
{
	complete(&target->release);
	kthread_stop(task);
}

static void sched_proxy_test_missing_mutex(struct kunit *test)
{
	struct mutex *old_lock = current->blocked_on;
	struct task_struct *old_donor = current->blocked_donor;
	bool old_blocked = current->is_blocked;
	struct task_struct *owner;

#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	rust_sched_proxy_test_reset();
#endif
	KUNIT_ASSERT_TRUE(test, !old_lock);
	WRITE_ONCE(current->is_blocked, 1);

	owner = sched_proxy_exec_state_test_call(current);
	KUNIT_EXPECT_PTR_EQ(test, current, owner);
	KUNIT_EXPECT_FALSE(test, current->is_blocked);
	KUNIT_EXPECT_NULL(test, current->blocked_on);

	sched_proxy_restore_task_state(current, old_lock, old_blocked);
	sched_proxy_restore_donor(current, old_donor);
#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_RETURN_TASK),
		0U);
#endif
}

static void sched_proxy_test_missing_owner(struct kunit *test)
{
	struct mutex *old_lock = current->blocked_on;
	struct task_struct *old_donor = current->blocked_donor;
	bool old_blocked = current->is_blocked;
	struct task_struct *owner;
	struct mutex lock; /* Missing-owner fixture mutex. */

#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	rust_sched_proxy_test_reset();
#endif
	KUNIT_ASSERT_TRUE(test, !old_lock);
	mutex_init(&lock);
	sched_proxy_set_blocked_on(current, &lock);

	owner = sched_proxy_exec_state_test_call(current);
	KUNIT_EXPECT_PTR_EQ(test, current, owner);
	KUNIT_EXPECT_FALSE(test, current->is_blocked);
	KUNIT_EXPECT_NULL(test, current->blocked_on);

	sched_proxy_restore_task_state(current, old_lock, old_blocked);
	sched_proxy_restore_donor(current, old_donor);
	mutex_destroy(&lock);
#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_CHECKED),
		0U);
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_RETURN_TASK),
		0U);
#endif
}

static void sched_proxy_test_owner_chain(struct kunit *test)
{
	struct sched_proxy_sleep_target target;
	struct task_struct *old_donor = current->blocked_donor;
	struct task_struct *donor;
	struct task_struct *owner;
	struct mutex lock; /* Owner-chain fixture mutex. */

#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	rust_sched_proxy_test_reset();
#endif
	mutex_init(&lock);
	mutex_lock(&lock);
	donor = sched_proxy_start_sleeping_target(test, &target,
						  "sched-proxy-donor");
	sched_proxy_set_blocked_on(donor, &lock);

	owner = sched_proxy_exec_state_test_call(donor);
	KUNIT_EXPECT_PTR_EQ(test, current, owner);
	KUNIT_EXPECT_PTR_EQ(test, donor, current->blocked_donor);
	KUNIT_EXPECT_TRUE(test, donor->is_blocked);
	KUNIT_EXPECT_PTR_EQ(test, &lock, donor->blocked_on);

	sched_proxy_restore_donor(current, old_donor);
	sched_proxy_restore_task_state(donor, NULL, false);
	mutex_unlock(&lock);
	sched_proxy_stop_sleeping_target(&target, donor);
	mutex_destroy(&lock);
#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_CHECKED),
		0U);
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_PUBLISHED),
		0U);
#endif
}

static int sched_proxy_worker_thread(void *data)
{
	struct sched_proxy_worker *worker = data;
	unsigned int iteration;

	complete(&worker->started);
	for (iteration = 0; iteration < SCHED_PROXY_TEST_ITERATIONS;
	     iteration++) {
		mutex_lock(worker->lock);
		atomic_inc(&worker->loops);
		if (!(iteration & 15U))
			msleep(20);
		if (!(iteration & 7U))
			cond_resched();
		mutex_unlock(worker->lock);
		cond_resched();
	}

	/*
	 * kthread_stop() requires the created task pointer to stay valid until
	 * it is called. Keep the worker alive after the measured contention.
	 */
	while (!kthread_should_stop())
		schedule_timeout_idle(1);

	return 0;
}

static void sched_proxy_test_four_workers(struct kunit *test)
{
	struct sched_proxy_worker workers[SCHED_PROXY_TEST_WORKERS];
	struct task_struct *tasks[SCHED_PROXY_TEST_WORKERS];
	struct mutex lock; /* Four-worker fixture mutex. */
	unsigned int index;

	if (num_online_cpus() < SCHED_PROXY_TEST_WORKERS) {
		kunit_skip(test,
			   "proxy-execution concurrency requires four CPUs");
		return;
	}

#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	rust_sched_proxy_test_reset();
#endif
	mutex_init(&lock);
	for (index = 0; index < SCHED_PROXY_TEST_WORKERS; index++) {
		init_completion(&workers[index].started);
		workers[index].lock = &lock;
		atomic_set(&workers[index].loops, 0);
		tasks[index] = kthread_create(sched_proxy_worker_thread,
					      &workers[index],
					      "sched-proxy-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
	}
	for (index = 0; index < SCHED_PROXY_TEST_WORKERS; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < SCHED_PROXY_TEST_WORKERS; index++)
		wait_for_completion(&workers[index].started);
	for (index = 0; index < SCHED_PROXY_TEST_WORKERS; index++) {
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[index]));
		KUNIT_EXPECT_EQ(test, SCHED_PROXY_TEST_ITERATIONS,
				atomic_read(&workers[index].loops));
	}
	mutex_destroy(&lock);
#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	KUNIT_EXPECT_GT(
		test, rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_ENTRY),
		SCHED_PROXY_TEST_WORKERS);
#endif
}

#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
static void sched_proxy_test_action_plan(struct kunit *test)
{
	static const struct {
		unsigned int inputs;
		unsigned int expected;
	} cases[] = {
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ |
				RUST_SCHED_PROXY_INPUT_OWNER_QUEUED,
			RUST_SCHED_PROXY_PLAN_PUBLISH,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ |
				RUST_SCHED_PROXY_INPUT_OWNER_QUEUED |
				RUST_SCHED_PROXY_INPUT_OWNER_RACED,
			RUST_SCHED_PROXY_PLAN_RETRY,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ |
				RUST_SCHED_PROXY_INPUT_OWNER_OTHER_CPU,
			RUST_SCHED_PROXY_PLAN_MIGRATE,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ |
				RUST_SCHED_PROXY_INPUT_OWNER_OTHER_CPU |
				RUST_SCHED_PROXY_INPUT_CURRENT_IN_CHAIN,
			RUST_SCHED_PROXY_PLAN_IDLE,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ |
				RUST_SCHED_PROXY_INPUT_OWNER_QUEUED |
				RUST_SCHED_PROXY_INPUT_OWNER_SELF,
			RUST_SCHED_PROXY_PLAN_IDLE,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ,
			RUST_SCHED_PROXY_PLAN_RETRY,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_OWNER_ON_RQ |
				RUST_SCHED_PROXY_INPUT_OWNER_QUEUED |
				RUST_SCHED_PROXY_INPUT_OWNER_MIGRATING,
			RUST_SCHED_PROXY_PLAN_IDLE,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT,
			RUST_SCHED_PROXY_PLAN_CLEAR_DEACTIVATE,
		},
		{
			RUST_SCHED_PROXY_INPUT_OWNER_PRESENT |
				RUST_SCHED_PROXY_INPUT_CURRENT_IN_CHAIN,
			RUST_SCHED_PROXY_PLAN_IDLE,
		},
	};
	unsigned int index;

	KUNIT_EXPECT_EQ(test, RUST_SCHED_PROXY_PLAN_RETURN_TASK,
			rust_sched_proxy_test_ownerless_plan(true));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_PROXY_PLAN_CLEAR_DEACTIVATE,
			rust_sched_proxy_test_ownerless_plan(false));
	for (index = 0; index < ARRAY_SIZE(cases); index++)
		KUNIT_EXPECT_EQ(
			test, cases[index].expected,
			rust_sched_proxy_test_edge_plan(cases[index].inputs));
}

static void sched_proxy_test_failure_rollback(struct kunit *test)
{
	struct sched_proxy_sleep_target target;
	struct task_struct *old_donor = current->blocked_donor;
	struct task_struct *donor;
	struct task_struct *owner;
	struct mutex lock; /* Rollback fixture mutex. */
	struct mutex *old_lock = current->blocked_on;
	bool old_blocked = current->is_blocked;

	KUNIT_EXPECT_NULL(test, old_lock);

	rust_sched_proxy_test_reset();
	rust_sched_proxy_test_fail_next(RUST_SCHED_PROXY_FAIL_ADMISSION);
	WRITE_ONCE(current->is_blocked, 1);
	owner = sched_proxy_exec_state_test_call(current);
	KUNIT_EXPECT_NULL(test, owner);
	KUNIT_EXPECT_TRUE(test, current->is_blocked);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_proxy_test_failure_count());
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_ROLLBACK),
		0U);
	owner = sched_proxy_exec_state_test_call(current);
	KUNIT_EXPECT_PTR_EQ(test, current, owner);
	KUNIT_EXPECT_FALSE(test, current->is_blocked);
	sched_proxy_restore_task_state(current, old_lock, old_blocked);
	sched_proxy_restore_donor(current, old_donor);

	rust_sched_proxy_test_reset();
	mutex_init(&lock);
	mutex_lock(&lock);
	donor = sched_proxy_start_sleeping_target(test, &target,
						  "sched-proxy-rollback");
	sched_proxy_set_blocked_on(donor, &lock);
	rust_sched_proxy_test_fail_next(RUST_SCHED_PROXY_FAIL_PUBLISH);
	owner = sched_proxy_exec_state_test_call(donor);
	KUNIT_EXPECT_NULL(test, owner);
	KUNIT_EXPECT_PTR_EQ(test, old_donor, current->blocked_donor);
	KUNIT_EXPECT_TRUE(test, donor->is_blocked);
	KUNIT_EXPECT_PTR_EQ(test, &lock, donor->blocked_on);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_proxy_test_failure_count());
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_ROLLBACK),
		0U);
	owner = sched_proxy_exec_state_test_call(donor);
	KUNIT_EXPECT_PTR_EQ(test, current, owner);
	KUNIT_EXPECT_PTR_EQ(test, donor, current->blocked_donor);
	sched_proxy_restore_donor(current, old_donor);
	sched_proxy_restore_task_state(donor, NULL, false);
	mutex_unlock(&lock);
	sched_proxy_stop_sleeping_target(&target, donor);

	rust_sched_proxy_test_reset();
	init_completion(&target.started);
	init_completion(&target.release);
	donor = kthread_run(sched_proxy_sleeping_target, &target,
			    "sched-proxy-transition-rollback");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(donor));
	wait_for_completion(&target.started);
	KUNIT_ASSERT_GT(test, wait_task_inactive(donor, TASK_UNINTERRUPTIBLE),
			0U);
	WRITE_ONCE(donor->is_blocked, 1);
	rust_sched_proxy_test_fail_next(RUST_SCHED_PROXY_FAIL_TRANSITION);
	owner = sched_proxy_exec_state_test_call(donor);
	KUNIT_EXPECT_NULL(test, owner);
	KUNIT_EXPECT_TRUE(test, donor->is_blocked);
	KUNIT_EXPECT_NULL(test, donor->blocked_on);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_proxy_test_failure_count());
	KUNIT_EXPECT_GT(
		test,
		rust_sched_proxy_test_count(RUST_SCHED_PROXY_STAGE_ROLLBACK),
		0U);
	sched_proxy_restore_task_state(donor, NULL, false);
	sched_proxy_stop_sleeping_target(&target, donor);
	mutex_destroy(&lock);
}
#endif

static struct kunit_case sched_proxy_exec_state_cases[] = {
	KUNIT_CASE(sched_proxy_test_missing_mutex),
	KUNIT_CASE(sched_proxy_test_missing_owner),
	KUNIT_CASE(sched_proxy_test_owner_chain),
	KUNIT_CASE(sched_proxy_test_four_workers),
#ifdef CONFIG_RUST_SCHED_PROXY_EXEC_STATE
	KUNIT_CASE(sched_proxy_test_action_plan),
	KUNIT_CASE(sched_proxy_test_failure_rollback),
#endif
	{}
};

static struct kunit_suite sched_proxy_exec_state_suite = {
	.name = "sched-proxy-exec-state",
	.test_cases = sched_proxy_exec_state_cases,
};

kunit_test_suite(sched_proxy_exec_state_suite);
