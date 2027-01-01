// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/delay.h>
#include <linux/kthread.h>
#include <linux/sched-affinity-change-state-rust.h>
#include <linux/sched.h>

#define SCHED_AFFINITY_TEST_WORKERS 4
#define SCHED_AFFINITY_TEST_ITERATIONS 8

struct sched_affinity_test_target {
	struct completion started;
	struct completion release;
};

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
struct sched_affinity_test_worker {
	struct completion started;
	struct completion finished;
	struct task_struct *target;
	atomic_t failed;
	atomic_t failed_cpu;
	unsigned int offset;
};
#endif

static int sched_affinity_target_thread(void *data)
{
	struct sched_affinity_test_target *target = data;

	complete(&target->started);
	wait_for_completion(&target->release);
	return 0;
}

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
static int sched_affinity_worker_thread(void *data)
{
	struct sched_affinity_test_worker *worker = data;
	unsigned int index;

	complete(&worker->started);
	for (index = 0; index < SCHED_AFFINITY_TEST_ITERATIONS; index++) {
		unsigned int cpu = (worker->offset + index) %
				   cpumask_weight(cpu_online_mask);
		cpumask_t mask;
		int ret;

		cpumask_copy(&mask, cpumask_of(cpu));
		ret = set_cpus_allowed_ptr(worker->target, &mask);
		if (ret) {
			atomic_cmpxchg(&worker->failed, 0, ret);
			atomic_set(&worker->failed_cpu, cpu);
		}
		cond_resched();
	}
	complete(&worker->finished);
	return 0;
}
#endif

static unsigned int sched_affinity_other_cpu(unsigned int current_cpu)
{
	unsigned int cpu;

	for_each_online_cpu(cpu) {
		if (cpu != current_cpu)
			return cpu;
	}
	return current_cpu;
}

static int sched_affinity_restore(struct task_struct *task,
				  const cpumask_t *original)
{
	return set_cpus_allowed_ptr(task, original);
}

static void sched_affinity_test_public_lifecycle(struct kunit *test)
{
	cpumask_t original;
	cpumask_t current_only;
	unsigned int cpu = task_cpu(current);

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
	rust_sched_affinity_test_reset();
#endif
	cpumask_copy(&original, &current->cpus_mask);
	cpumask_copy(&current_only, cpumask_of(cpu));

	KUNIT_EXPECT_EQ(test, 0, set_cpus_allowed_ptr(current, &original));
	KUNIT_EXPECT_EQ(test, 0, set_cpus_allowed_ptr(current, &current_only));
	KUNIT_EXPECT_TRUE(test,
			  cpumask_equal(&current->cpus_mask, &current_only));
	KUNIT_EXPECT_EQ(test, 1, current->nr_cpus_allowed);
	KUNIT_EXPECT_TRUE(test, current->cpus_ptr == &current->cpus_mask);
	KUNIT_EXPECT_EQ(test, 0, sched_affinity_restore(current, &original));
	KUNIT_EXPECT_TRUE(test, cpumask_equal(&current->cpus_mask, &original));

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
	if (num_online_cpus() > 1) {
		KUNIT_EXPECT_GT(test,
				rust_sched_affinity_test_count(
					RUST_SCHED_AFFINITY_STAGE_PUBLISHED),
				0U);
		KUNIT_EXPECT_GT(test,
				rust_sched_affinity_test_count(
					RUST_SCHED_AFFINITY_STAGE_VALIDATED),
				0U);
	}
#endif
}

static void sched_affinity_test_validation_state(struct kunit *test)
{
	cpumask_t original;
	cpumask_t empty;
	const struct cpumask *before_ptr = current->cpus_ptr;
	int before_count = current->nr_cpus_allowed;

	cpumask_copy(&original, &current->cpus_mask);
	cpumask_clear(&empty);
	KUNIT_EXPECT_EQ(test, -EINVAL, set_cpus_allowed_ptr(current, &empty));
	KUNIT_EXPECT_TRUE(test, cpumask_equal(&current->cpus_mask, &original));
	KUNIT_EXPECT_TRUE(test, current->cpus_ptr == before_ptr);
	KUNIT_EXPECT_EQ(test, before_count, current->nr_cpus_allowed);

	KUNIT_EXPECT_EQ(test, 0, sched_affinity_restore(current, &original));
}

static void sched_affinity_test_migration_disable_state(struct kunit *test)
{
	cpumask_t original;
	cpumask_t current_only;
	unsigned int cpu = task_cpu(current);

	cpumask_copy(&original, &current->cpus_mask);
	cpumask_copy(&current_only, cpumask_of(cpu));

	migrate_disable();
	KUNIT_EXPECT_EQ(test, 0, set_cpus_allowed_ptr(current, &current_only));
	KUNIT_EXPECT_TRUE(test,
			  cpumask_equal(&current->cpus_mask, &current_only));
	KUNIT_EXPECT_TRUE(test, current->migration_disabled == 1);
	KUNIT_EXPECT_EQ(test, 0, sched_affinity_restore(current, &original));
	migrate_enable();
	KUNIT_EXPECT_TRUE(test, cpumask_equal(&current->cpus_mask, &original));
}

static void sched_affinity_test_sleeping_target_state(struct kunit *test)
{
	struct sched_affinity_test_target target;
	struct task_struct *task;
	cpumask_t original;
	cpumask_t requested;
	unsigned int other;

	init_completion(&target.started);
	init_completion(&target.release);
	task = kthread_run(sched_affinity_target_thread, &target,
			   "sched-affinity-target");
	if (IS_ERR(task)) {
		kunit_skip(test, "target thread creation failed");
		return;
	}
	wait_for_completion(&target.started);
	msleep(20);
	cpumask_copy(&original, &task->cpus_mask);
	other = sched_affinity_other_cpu(task_cpu(task));
	cpumask_copy(&requested, cpumask_of(other));

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
	rust_sched_affinity_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, 0, set_cpus_allowed_ptr(task, &requested));
	KUNIT_EXPECT_TRUE(test, cpumask_equal(&task->cpus_mask, &requested));
	KUNIT_EXPECT_EQ(test, 0, set_cpus_allowed_ptr(task, &original));
	KUNIT_EXPECT_TRUE(test, cpumask_equal(&task->cpus_mask, &original));

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
	if (num_online_cpus() > 1) {
		KUNIT_EXPECT_GT(test,
				rust_sched_affinity_test_count(
					RUST_SCHED_AFFINITY_STAGE_PENDING),
				0U);
		KUNIT_EXPECT_GT(test,
				rust_sched_affinity_test_count(
					RUST_SCHED_AFFINITY_STAGE_COMPLETE),
				0U);
		KUNIT_EXPECT_GT(test,
				rust_sched_affinity_test_count(
					RUST_SCHED_AFFINITY_STAGE_WAIT),
				0U);
		KUNIT_EXPECT_GT(test,
				rust_sched_affinity_test_count(
					RUST_SCHED_AFFINITY_STAGE_RELEASED),
				0U);
	}
	KUNIT_EXPECT_NE(test, 0U, rust_sched_affinity_test_last_plan());
#endif
	complete(&target.release);
	kthread_stop(task);
}

#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
static void sched_affinity_test_failure_rollback_check(
	struct kunit *test, unsigned int failure, const cpumask_t *requested,
	const cpumask_t *original)
{
	cpumask_t before;
	const struct cpumask *before_ptr = current->cpus_ptr;
	int before_count = current->nr_cpus_allowed;
	unsigned int before_cpu = task_cpu(current);

	cpumask_copy(&before, &current->cpus_mask);
	rust_sched_affinity_test_reset();
	rust_sched_affinity_test_fail_next(failure);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			set_cpus_allowed_ptr(current, requested));
	KUNIT_EXPECT_EQ(test, 1U, rust_sched_affinity_test_failure_count());
	KUNIT_EXPECT_TRUE(test, cpumask_equal(&current->cpus_mask, &before));
	KUNIT_EXPECT_TRUE(test, current->cpus_ptr == before_ptr);
	KUNIT_EXPECT_EQ(test, before_count, current->nr_cpus_allowed);
	KUNIT_EXPECT_EQ(test, before_cpu, task_cpu(current));

	KUNIT_EXPECT_EQ(test, 0, set_cpus_allowed_ptr(current, requested));
	KUNIT_EXPECT_TRUE(test, cpumask_equal(&current->cpus_mask, requested));
	KUNIT_EXPECT_EQ(test, 0, sched_affinity_restore(current, original));
	KUNIT_EXPECT_EQ(test,
			failure == RUST_SCHED_AFFINITY_FAIL_ADMISSION ? 0U : 1U,
			rust_sched_affinity_test_count(
				RUST_SCHED_AFFINITY_STAGE_ROLLBACK));
}

static void sched_affinity_test_failure_rollback(struct kunit *test)
{
	cpumask_t original;
	cpumask_t requested;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "rollback migration requires two CPUs");
		return;
	}
	cpumask_copy(&original, &current->cpus_mask);
	for (unsigned int failure = RUST_SCHED_AFFINITY_FAIL_ADMISSION;
	     failure <= RUST_SCHED_AFFINITY_FAIL_PENDING; failure++) {
		unsigned int other =
			sched_affinity_other_cpu(task_cpu(current));

		cpumask_copy(&requested, cpumask_of(other));
		sched_affinity_test_failure_rollback_check(
			test, failure, &requested, &original);
	}
}

static void sched_affinity_test_concurrent_four_workers(struct kunit *test)
{
	struct sched_affinity_test_target target;
	struct sched_affinity_test_worker workers[SCHED_AFFINITY_TEST_WORKERS];
	struct task_struct *tasks[SCHED_AFFINITY_TEST_WORKERS];
	struct task_struct *target_task;
	cpumask_t original;
	unsigned int index;

	if (num_online_cpus() < SCHED_AFFINITY_TEST_WORKERS) {
		kunit_skip(test, "four-worker affinity requires four CPUs");
		return;
	}
	init_completion(&target.started);
	init_completion(&target.release);
	target_task = kthread_run(sched_affinity_target_thread, &target,
				  "sched-affinity-concurrent-target");
	if (IS_ERR(target_task)) {
		kunit_skip(test, "target thread creation failed");
		return;
	}
	wait_for_completion(&target.started);
	msleep(20);
	cpumask_copy(&original, &target_task->cpus_mask);

	for (index = 0; index < SCHED_AFFINITY_TEST_WORKERS; index++) {
		init_completion(&workers[index].started);
		init_completion(&workers[index].finished);
		workers[index].target = target_task;
		workers[index].offset = index;
		atomic_set(&workers[index].failed, 0);
		atomic_set(&workers[index].failed_cpu, UINT_MAX);
		tasks[index] = kthread_run(sched_affinity_worker_thread,
					   &workers[index],
					   "sched-affinity-worker-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < SCHED_AFFINITY_TEST_WORKERS; index++) {
		wait_for_completion(&workers[index].started);
		wait_for_completion(&workers[index].finished);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].failed));
		KUNIT_EXPECT_EQ(test, UINT_MAX,
				atomic_read(&workers[index].failed_cpu));
		kthread_stop(tasks[index]);
	}
	KUNIT_EXPECT_EQ(test, 0,
			sched_affinity_restore(target_task, &original));
	complete(&target.release);
	kthread_stop(target_task);
}
#endif

static struct kunit_case sched_affinity_test_cases[] = {
	KUNIT_CASE(sched_affinity_test_public_lifecycle),
	KUNIT_CASE(sched_affinity_test_validation_state),
	KUNIT_CASE(sched_affinity_test_migration_disable_state),
	KUNIT_CASE(sched_affinity_test_sleeping_target_state),
#ifdef CONFIG_RUST_SCHED_AFFINITY_CHANGE_STATE
	KUNIT_CASE(sched_affinity_test_failure_rollback),
	KUNIT_CASE(sched_affinity_test_concurrent_four_workers),
#endif
	{}
};

static struct kunit_suite sched_affinity_test_suite = {
	.name = "sched-affinity-change-state",
	.test_cases = sched_affinity_test_cases,
};

kunit_test_suite(sched_affinity_test_suite);
