// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/sched-priority-change-state-rust.h>
#include <linux/sched.h>

#define SCHED_PRIORITY_TEST_WORKERS 4
#define SCHED_PRIORITY_TEST_ITERATIONS 8
#define SCHED_PRIORITY_TEST_TIMEOUT (30 * HZ)

#define SCHED_PRIORITY_TEST_SCALE(weight) \
	((unsigned long)(weight) << SCHED_FIXEDPOINT_SHIFT)

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
struct sched_priority_test_worker {
	struct completion started;
	struct completion finished;
	atomic_t failed;
	long nice;
};

static int sched_priority_worker(void *data)
{
	struct sched_priority_test_worker *worker = data;
	long original = task_nice(current);
	int index;

	complete(&worker->started);
	for (index = 0; index < SCHED_PRIORITY_TEST_ITERATIONS; index++) {
		long nice = index & 1 ? worker->nice : -worker->nice;

		set_user_nice(current, nice);
		if (task_nice(current) != nice)
			atomic_set(&worker->failed, 1);
		schedule_timeout_interruptible(1);
	}

	set_user_nice(current, original);
	if (task_nice(current) != original)
		atomic_set(&worker->failed, 1);
	complete(&worker->finished);
	return 0;
}
#endif

static void sched_priority_test_public_lifecycle(struct kunit *test)
{
	long original = task_nice(current);
	long first = original == 10 ? -10 : 10;

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	rust_sched_priority_test_reset();
#endif
	set_user_nice(current, first);
	KUNIT_EXPECT_EQ(test, first, task_nice(current));
	set_user_nice(current, 19);
	KUNIT_EXPECT_EQ(test, 19L, task_nice(current));
	set_user_nice(current, 20);
	KUNIT_EXPECT_EQ(test, 19L, task_nice(current));
	set_user_nice(current, -21);
	KUNIT_EXPECT_EQ(test, 19L, task_nice(current));
	set_user_nice(current, -20);
	KUNIT_EXPECT_EQ(test, -20L, task_nice(current));
	set_user_nice(current, -20);
	KUNIT_EXPECT_EQ(test, -20L, task_nice(current));
	set_user_nice(current, original);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	KUNIT_EXPECT_GT(test,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_NICE_LOCKED),
			0U);
	KUNIT_EXPECT_GT(
		test,
		rust_sched_priority_test_count(
			RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_COMPLETE),
		0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_CHANGE_END_COMPLETE),
			0U);
	KUNIT_EXPECT_GT(test,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_WEIGHT_COMPLETE),
			0U);
#endif
}

static void sched_priority_test_weight_selection(struct kunit *test)
{
	struct sched_priority_test_result result;
	struct sched_priority_test_result idle;
	long original = task_nice(current);

	sched_priority_test_weight_probe(current, SCHED_NORMAL,
					 NICE_TO_PRIO(-20), &result);
	KUNIT_EXPECT_EQ(test, SCHED_NORMAL, result.policy);
	KUNIT_EXPECT_EQ(test, NICE_TO_PRIO(-20), result.static_prio);
	KUNIT_EXPECT_EQ(test, SCHED_PRIORITY_TEST_SCALE(88761), result.weight);
	KUNIT_EXPECT_EQ(test, 48388U, result.inv_weight);
	KUNIT_EXPECT_EQ(test, result.queued_before, result.queued_ctx);
	KUNIT_EXPECT_EQ(test, result.running_before, result.running_ctx);
	KUNIT_EXPECT_EQ(test, result.queued_before, result.queued_after);
	KUNIT_EXPECT_EQ(test, result.running_before, result.running_after);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));

	sched_priority_test_weight_probe(current, SCHED_NORMAL, NICE_TO_PRIO(0),
					 &result);
	KUNIT_EXPECT_EQ(test, SCHED_PRIORITY_TEST_SCALE(1024), result.weight);
	KUNIT_EXPECT_EQ(test, 4194304U, result.inv_weight);

	sched_priority_test_weight_probe(current, SCHED_NORMAL,
					 NICE_TO_PRIO(19), &result);
	KUNIT_EXPECT_EQ(test, SCHED_PRIORITY_TEST_SCALE(15), result.weight);
	KUNIT_EXPECT_EQ(test, 286331153U, result.inv_weight);

	sched_priority_test_weight_probe(current, SCHED_IDLE, NICE_TO_PRIO(0),
					 &idle);
	KUNIT_EXPECT_EQ(test, SCHED_IDLE, idle.policy);
	KUNIT_EXPECT_EQ(test, SCHED_PRIORITY_TEST_SCALE(3), idle.weight);
	KUNIT_EXPECT_EQ(test, 1431655765U, idle.inv_weight);
	KUNIT_EXPECT_EQ(test, idle.queued_before, idle.queued_after);
	KUNIT_EXPECT_EQ(test, idle.running_before, idle.running_after);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));
}

static void sched_priority_test_nice_policy(struct kunit *test)
{
	struct sched_priority_test_result result;
	struct sched_priority_test_result deadline;
	unsigned long old_weight = current->se.load.weight;
	int old_prio = current->prio;
	int old_policy = current->policy;
	long original = task_nice(current);

	sched_priority_test_nice_policy_probe(current, SCHED_FIFO, 5, &result);
	KUNIT_EXPECT_EQ(test, SCHED_FIFO, result.policy);
	KUNIT_EXPECT_EQ(test, NICE_TO_PRIO(5), result.static_prio);
	KUNIT_EXPECT_EQ(test, 5, result.nice);
	KUNIT_EXPECT_EQ(test, old_weight, result.weight);
	KUNIT_EXPECT_EQ(test, old_prio, result.prio);
	KUNIT_EXPECT_EQ(test, old_policy, current->policy);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));

	sched_priority_test_nice_policy_probe(current, SCHED_DEADLINE, 6,
					      &deadline);
	KUNIT_EXPECT_EQ(test, SCHED_DEADLINE, deadline.policy);
	KUNIT_EXPECT_EQ(test, NICE_TO_PRIO(6), deadline.static_prio);
	KUNIT_EXPECT_EQ(test, 6, deadline.nice);
	KUNIT_EXPECT_EQ(test, old_weight, deadline.weight);
	KUNIT_EXPECT_EQ(test, old_prio, deadline.prio);
	KUNIT_EXPECT_EQ(test, old_policy, current->policy);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));
}

static void sched_priority_test_class_change(struct kunit *test)
{
	struct sched_priority_test_result result;
#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	unsigned int expected;
#endif

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	rust_sched_priority_test_reset();
#endif
	sched_priority_test_transition_probe(
		current, RUST_SCHED_PRIORITY_DEQUEUE_SAVE, &result);
	KUNIT_EXPECT_EQ(test, result.queued_before, result.queued_ctx);
	KUNIT_EXPECT_EQ(test, result.running_before, result.running_ctx);
	KUNIT_EXPECT_EQ(test, result.queued_before, result.queued_after);
	KUNIT_EXPECT_EQ(test, result.running_before, result.running_after);

	sched_priority_test_transition_probe(
		current, RUST_SCHED_PRIORITY_DEQUEUE_SAVE, &result);
	KUNIT_EXPECT_EQ(test, result.queued_before, result.queued_after);
	KUNIT_EXPECT_EQ(test, result.running_before, result.running_after);

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	expected = (result.queued_before ? 1U : 0U) |
		   (result.running_before ? 2U : 0U);
	KUNIT_EXPECT_EQ(test, expected,
			rust_sched_priority_test_last_transition());
	KUNIT_EXPECT_EQ(
		test, 2U,
		rust_sched_priority_test_count(
			RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_COMPLETE));
	KUNIT_EXPECT_EQ(test, 2U,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_CHANGE_END_COMPLETE));
#endif
}

static void sched_priority_test_class_transition(struct kunit *test)
{
	struct sched_param fifo = { .sched_priority = 1 };
	struct sched_param normal = {};
	long original = task_nice(current);

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	rust_sched_priority_test_reset();
#endif
	KUNIT_ASSERT_EQ(test, SCHED_NORMAL, current->policy);

	KUNIT_ASSERT_EQ(test, 0,
			sched_setscheduler_nocheck(current, SCHED_FIFO, &fifo));
	KUNIT_EXPECT_EQ(test, SCHED_FIFO, current->policy);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));

	KUNIT_ASSERT_EQ(test, 0,
			sched_setscheduler_nocheck(current, SCHED_NORMAL,
						   &normal));
	KUNIT_EXPECT_EQ(test, SCHED_NORMAL, current->policy);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	KUNIT_EXPECT_GE(test, 2U,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_CHANGE_END_CLASS));
	KUNIT_EXPECT_GE(
		test, 2U,
		rust_sched_priority_test_count(
			RUST_SCHED_PRIORITY_STAGE_CHANGE_BEGIN_COMPLETE));
#endif
}

#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
static void sched_priority_test_rollback_recovery(struct kunit *test)
{
	const int policies[] = { SCHED_FIFO, SCHED_DEADLINE };
	const unsigned int redundant_failures[] = {
		RUST_SCHED_PRIORITY_FAIL_NICE_STATIC,
		RUST_SCHED_PRIORITY_FAIL_NICE_WEIGHT,
	};
	struct sched_priority_test_result policy_result;
	long original = task_nice(current);
	long target = original == 7 ? 8 : 7;
	int old_static = current->static_prio;
	unsigned long old_weight = current->se.load.weight;
	int old_prio = current->prio;
	int old_normal = current->normal_prio;
	unsigned int failure;
	unsigned int index;

	for (failure = RUST_SCHED_PRIORITY_FAIL_NICE_STATIC;
	     failure <= RUST_SCHED_PRIORITY_FAIL_NICE_EFFECTIVE; failure++) {
		rust_sched_priority_test_reset();
		rust_sched_priority_test_fail_next(failure);
		set_user_nice(current, target);
		KUNIT_EXPECT_EQ(test, original, task_nice(current));
		KUNIT_EXPECT_EQ(test, old_weight, current->se.load.weight);
		KUNIT_EXPECT_EQ(test, old_prio, current->prio);
		KUNIT_EXPECT_EQ(test, old_normal, current->normal_prio);
		KUNIT_EXPECT_EQ(test, 1U,
				rust_sched_priority_test_failure_count());
		KUNIT_EXPECT_EQ(
			test, 1U,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_NICE_ROLLBACK));

		set_user_nice(current, target);
		KUNIT_EXPECT_EQ(test, target, task_nice(current));
		set_user_nice(current, original);
	}

	for (index = 0; index < ARRAY_SIZE(policies); index++) {
		for (failure = 0; failure < ARRAY_SIZE(redundant_failures);
		     failure++) {
			sched_priority_test_nice_failure_probe(
				current, policies[index], target,
				redundant_failures[failure], &policy_result);
			KUNIT_EXPECT_EQ(test, policies[index],
					policy_result.policy);
			KUNIT_EXPECT_EQ(test, old_static,
					policy_result.static_prio);
			KUNIT_EXPECT_EQ(test, original, policy_result.nice);
			KUNIT_EXPECT_EQ(test, target, policy_result.retry_nice);
			KUNIT_EXPECT_EQ(test, old_weight, policy_result.weight);
			KUNIT_EXPECT_EQ(test, old_prio, policy_result.prio);
			KUNIT_EXPECT_EQ(test, old_normal,
					policy_result.normal_prio);
			KUNIT_EXPECT_EQ(
				test, 1U,
				rust_sched_priority_test_failure_count());
			KUNIT_EXPECT_EQ(
				test, 1U,
				rust_sched_priority_test_count(
					RUST_SCHED_PRIORITY_STAGE_NICE_ROLLBACK));
		}
	}

	rust_sched_priority_test_reset();
	rust_sched_priority_test_fail_next(
		RUST_SCHED_PRIORITY_FAIL_NICE_WEIGHT);
	set_user_nice(current, target);
	KUNIT_EXPECT_EQ(test, original, task_nice(current));
	set_user_nice(current, target);
	KUNIT_EXPECT_EQ(test, target, task_nice(current));
	set_user_nice(current, original);
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_priority_test_failure_count());
}

static void sched_priority_test_concurrent_four_workers(struct kunit *test)
{
	struct sched_priority_test_worker workers[SCHED_PRIORITY_TEST_WORKERS];
	struct task_struct *tasks[SCHED_PRIORITY_TEST_WORKERS];
	const long targets[SCHED_PRIORITY_TEST_WORKERS] = { 4, 5, 6, 7 };
	int index;

	if (num_online_cpus() < 4) {
		kunit_skip(test, "four-worker test requires SMP4");
		return;
	}

	rust_sched_priority_test_reset();
	for (index = 0; index < SCHED_PRIORITY_TEST_WORKERS; index++) {
		init_completion(&workers[index].started);
		init_completion(&workers[index].finished);
		atomic_set(&workers[index].failed, 0);
		workers[index].nice = targets[index];
		tasks[index] = kthread_create(sched_priority_worker,
					      &workers[index],
					      "sched-priority-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}

	for (index = 0; index < SCHED_PRIORITY_TEST_WORKERS; index++)
		KUNIT_EXPECT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < SCHED_PRIORITY_TEST_WORKERS; index++)
		KUNIT_EXPECT_GT(test,
				wait_for_completion_timeout(
					&workers[index].finished,
					SCHED_PRIORITY_TEST_TIMEOUT),
				0UL);
	for (index = 0; index < SCHED_PRIORITY_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].failed));
	}

	KUNIT_EXPECT_GE(test,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_NICE_ENTRY),
			4U * SCHED_PRIORITY_TEST_ITERATIONS);
	KUNIT_EXPECT_GE(test,
			rust_sched_priority_test_count(
				RUST_SCHED_PRIORITY_STAGE_CHANGE_END_COMPLETE),
			4U * SCHED_PRIORITY_TEST_ITERATIONS);
}
#endif

static struct kunit_case sched_priority_test_cases[] = {
	KUNIT_CASE(sched_priority_test_public_lifecycle),
	KUNIT_CASE(sched_priority_test_weight_selection),
	KUNIT_CASE(sched_priority_test_nice_policy),
	KUNIT_CASE(sched_priority_test_class_change),
	KUNIT_CASE(sched_priority_test_class_transition),
#ifdef CONFIG_RUST_SCHED_PRIORITY_CHANGE_STATE
	KUNIT_CASE(sched_priority_test_rollback_recovery),
	KUNIT_CASE(sched_priority_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite sched_priority_test_suite = {
	.name = "sched-priority-change-state",
	.test_cases = sched_priority_test_cases,
};

kunit_test_suite(sched_priority_test_suite);
