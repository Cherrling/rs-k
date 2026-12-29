// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/cpumask.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/osq-lock-rust.h>
#include <linux/osq_lock.h>
#include <linux/sched.h>

#define OSQ_TEST_TIMEOUT_MS 30000
#define OSQ_TEST_REUSE_ITERATIONS 200
#define OSQ_TEST_CONTENDERS 4
#define OSQ_TEST_CONTENDER_ITERATIONS 100

struct osq_test_sync {
	atomic_t ready;
	atomic_t start;
	atomic_t cancel_done;
	atomic_t retry;
	atomic_t done;
	atomic_t acquired;
	atomic_t cancel_acquired;
	atomic_t errors;
};

struct osq_test_waiter {
	struct optimistic_spin_queue *lock;
	struct osq_test_sync *sync;
	bool cancel_attempt;
	bool inject_failure;
};

struct osq_test_contender {
	struct optimistic_spin_queue *lock;
	struct osq_test_sync *sync;
	atomic_t *owners;
	atomic_t *max_owners;
	atomic_t *operations;
};

static void osq_test_init_sync(struct osq_test_sync *sync)
{
	atomic_set(&sync->ready, 0);
	atomic_set(&sync->start, 0);
	atomic_set(&sync->cancel_done, 0);
	atomic_set(&sync->retry, 0);
	atomic_set(&sync->done, 0);
	atomic_set(&sync->acquired, 0);
	atomic_set(&sync->cancel_acquired, 0);
	atomic_set(&sync->errors, 0);
}

static bool osq_test_wait_for(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(OSQ_TEST_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cond_resched();

	return atomic_read(counter) >= target;
}

static bool osq_test_wait_for_spin(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(OSQ_TEST_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cpu_relax();

	return atomic_read(counter) >= target;
}

static bool osq_test_wait_for_tail(struct optimistic_spin_queue *lock,
				   int expected)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(OSQ_TEST_TIMEOUT_MS);

	while (atomic_read(&lock->tail) != expected &&
	       time_before(jiffies, deadline))
		cpu_relax();

	return atomic_read(&lock->tail) == expected;
}

static void osq_test_idle_until_stopped(void)
{
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
}

static void osq_test_stop_worker(struct task_struct *task)
{
	if (!IS_ERR_OR_NULL(task))
		kthread_stop(task);
}

static int osq_test_other_cpu(void)
{
	unsigned int cpu =
		cpumask_any_but(cpu_online_mask, raw_smp_processor_id());

	return cpu == nr_cpu_ids ? -1 : cpu;
}

static int osq_test_waiter_thread(void *data)
{
	struct osq_test_waiter *waiter = data;
	struct osq_test_sync *sync = waiter->sync;
	bool acquired;

	atomic_inc(&sync->ready);
	while (!atomic_read(&sync->start) && !kthread_should_stop())
		cond_resched();
	if (kthread_should_stop())
		return 0;

	if (waiter->cancel_attempt) {
		preempt_disable();
		if (waiter->inject_failure) {
#if defined(CONFIG_RUST_OSQ_WAIT_QUEUE_STATE) && \
	defined(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)
			const u32 failure = RUST_OSQ_TEST_FAILURE_CANCEL_WAIT;

			rust_osq_wait_queue_test_fail_next(failure);
#else
			atomic_inc(&sync->errors);
#endif
		} else {
			set_tsk_need_resched(current);
		}

		acquired = osq_lock(waiter->lock);
		if (!waiter->inject_failure)
			clear_tsk_need_resched(current);
		if (acquired) {
			atomic_inc(&sync->cancel_acquired);
			osq_unlock(waiter->lock);
		}
		preempt_enable();
		atomic_inc(&sync->cancel_done);

		while (!atomic_read(&sync->retry) && !kthread_should_stop())
			cond_resched();
		if (kthread_should_stop())
			return 0;
	}

	for (;;) {
		preempt_disable();
		acquired = osq_lock(waiter->lock);
		if (acquired) {
			atomic_inc(&sync->acquired);
			osq_unlock(waiter->lock);
			preempt_enable();
			break;
		}
		preempt_enable();
		cond_resched();
		if (kthread_should_stop())
			return 0;
	}

	atomic_inc(&sync->done);
	osq_test_idle_until_stopped();
	return 0;
}

static int osq_test_contender_thread(void *data)
{
	struct osq_test_contender *contender = data;
	struct osq_test_sync *sync = contender->sync;
	int completed = 0;

	atomic_inc(&sync->ready);
	while (!atomic_read(&sync->start) && !kthread_should_stop())
		cond_resched();
	if (kthread_should_stop())
		return 0;

	while (completed < OSQ_TEST_CONTENDER_ITERATIONS) {
		int active;
		int max;

		preempt_disable();
		if (!osq_lock(contender->lock)) {
			preempt_enable();
			cond_resched();
			if (kthread_should_stop())
				return 0;
			continue;
		}

		active = atomic_inc_return(contender->owners);
		max = atomic_read(contender->max_owners);
		while (active > max && atomic_cmpxchg(contender->max_owners,
						      max, active) != max)
			max = atomic_read(contender->max_owners);
		if (active != 1)
			atomic_inc(&sync->errors);
		cpu_relax();
		atomic_dec(contender->owners);
		osq_unlock(contender->lock);
		preempt_enable();

		atomic_inc(contender->operations);
		completed++;
	}

	atomic_inc(&sync->done);
	osq_test_idle_until_stopped();
	return 0;
}

static struct task_struct *
osq_test_create_worker(struct kunit *test, struct osq_test_waiter *waiter,
		       unsigned int cpu, const char *name)
{
	struct task_struct *task;

	task = kthread_create_on_cpu(osq_test_waiter_thread, waiter, cpu, name);
	if (IS_ERR_OR_NULL(task)) {
		KUNIT_FAIL(test, "failed to create OSQ waiter on CPU %u", cpu);
		return NULL;
	}
	if (wake_up_process(task) != 1) {
		KUNIT_FAIL(test, "failed to wake OSQ waiter on CPU %u", cpu);
		kthread_stop(task);
		return NULL;
	}

	return task;
}

static void osq_test_uncontended(struct kunit *test)
{
	struct optimistic_spin_queue lock;
	int cpu = raw_smp_processor_id();

	osq_lock_init(&lock);
	KUNIT_EXPECT_EQ(test, OSQ_UNLOCKED_VAL, atomic_read(&lock.tail));

	preempt_disable();
	KUNIT_EXPECT_TRUE(test, osq_lock(&lock));
	KUNIT_EXPECT_EQ(test, cpu + 1, atomic_read(&lock.tail));
	osq_unlock(&lock);
	preempt_enable();

	KUNIT_EXPECT_EQ(test, OSQ_UNLOCKED_VAL, atomic_read(&lock.tail));
	KUNIT_EXPECT_FALSE(test, osq_is_locked(&lock));
}

static void osq_test_repeated_reuse(struct kunit *test)
{
	struct optimistic_spin_queue lock;
	int cpu = raw_smp_processor_id();
	int i;

	osq_lock_init(&lock);
	for (i = 0; i < OSQ_TEST_REUSE_ITERATIONS; i++) {
		preempt_disable();
		KUNIT_EXPECT_TRUE(test, osq_lock(&lock));
		KUNIT_EXPECT_EQ(test, cpu + 1, atomic_read(&lock.tail));
		osq_unlock(&lock);
		preempt_enable();
		KUNIT_EXPECT_EQ(test, OSQ_UNLOCKED_VAL,
				atomic_read(&lock.tail));
	}
}

static void osq_test_two_cpu_handoff(struct kunit *test)
{
	struct osq_test_sync sync;
	struct osq_test_waiter waiter = {};
	struct optimistic_spin_queue lock;
	struct task_struct *task = NULL;
	int waiter_cpu;
	bool locked = false;
	bool migration_disabled = false;

	if (num_online_cpus() < 2)
		kunit_skip(test, "OSQ handoff test requires two online CPUs");

	migrate_disable();
	migration_disabled = true;
	waiter_cpu = osq_test_other_cpu();
	if (waiter_cpu < 0) {
		migrate_enable();
		migration_disabled = false;
		kunit_skip(test,
			   "no online CPU is available for the OSQ waiter");
	}

	osq_test_init_sync(&sync);
	osq_lock_init(&lock);
	waiter.lock = &lock;
	waiter.sync = &sync;
	task = osq_test_create_worker(test, &waiter, waiter_cpu,
				      "osq-handoff-%u");
	if (!task || !osq_test_wait_for(&sync.ready, 1))
		goto cleanup;

	preempt_disable();
	locked = osq_lock(&lock);
	if (!locked) {
		preempt_enable();
		KUNIT_FAIL(test,
			   "initial OSQ acquisition unexpectedly cancelled");
		goto cleanup;
	}

	atomic_set(&sync.start, 1);
	if (!osq_test_wait_for_tail(&lock, waiter_cpu + 1)) {
		KUNIT_FAIL(test, "OSQ waiter did not publish the handoff tail");
		osq_unlock(&lock);
		locked = false;
		preempt_enable();
		goto cleanup;
	}

	osq_unlock(&lock);
	locked = false;
	preempt_enable();
	if (!osq_test_wait_for(&sync.done, 1)) {
		KUNIT_FAIL(test, "OSQ handoff waiter did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&sync.acquired));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sync.errors));
	KUNIT_EXPECT_EQ(test, OSQ_UNLOCKED_VAL, atomic_read(&lock.tail));

cleanup:
	if (locked)
		osq_unlock(&lock);
	if (locked)
		preempt_enable();
	if (migration_disabled)
		migrate_enable();
	osq_test_stop_worker(task);
}

static void osq_test_run_cancel_case(struct kunit *test, bool inject_failure)
{
	struct osq_test_sync sync;
	struct osq_test_waiter waiter = {};
	struct optimistic_spin_queue lock;
	struct task_struct *task = NULL;
	int cpu;
	int waiter_cpu;
	bool locked = false;
	bool migration_disabled = false;

	if (num_online_cpus() < 3)
		kunit_skip(test,
			   "OSQ cancellation test requires three online CPUs");

	migrate_disable();
	migration_disabled = true;
	cpu = raw_smp_processor_id();
	waiter_cpu = osq_test_other_cpu();
	if (waiter_cpu < 0) {
		migrate_enable();
		migration_disabled = false;
		kunit_skip(test,
			   "no online CPU is available for the OSQ waiter");
	}

	osq_test_init_sync(&sync);
	osq_lock_init(&lock);
	waiter.lock = &lock;
	waiter.sync = &sync;
	waiter.cancel_attempt = true;
	waiter.inject_failure = inject_failure;
	task = osq_test_create_worker(test, &waiter, waiter_cpu,
				      "osq-cancel-%u");
	if (!task || !osq_test_wait_for(&sync.ready, 1))
		goto cleanup;

	preempt_disable();
	locked = osq_lock(&lock);
	if (!locked) {
		preempt_enable();
		KUNIT_FAIL(test,
			   "initial OSQ acquisition unexpectedly cancelled");
		goto cleanup;
	}

	atomic_set(&sync.start, 1);
	if (!osq_test_wait_for_spin(&sync.cancel_done, 1)) {
		KUNIT_FAIL(test, "OSQ cancellation attempt did not complete");
		osq_unlock(&lock);
		locked = false;
		preempt_enable();
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sync.cancel_acquired));
	KUNIT_EXPECT_EQ(test, cpu + 1, atomic_read(&lock.tail));

	if (inject_failure) {
#if defined(CONFIG_RUST_OSQ_WAIT_QUEUE_STATE) && \
	defined(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)
		const u32 cancel_start_stage = RUST_OSQ_TEST_STAGE_CANCEL_START;
		const u32 cancel_stabilized_stage =
			RUST_OSQ_TEST_STAGE_CANCEL_STABILIZED;
		const u32 wait_tail_claim_stage =
			RUST_OSQ_TEST_STAGE_WAIT_TAIL_CLAIM;
		const u32 cancel_tail_moved_stage =
			RUST_OSQ_TEST_STAGE_CANCEL_TAIL_MOVED;
		const u32 cancel_unlinked_stage =
			RUST_OSQ_TEST_STAGE_CANCEL_UNLINKED;
		u32 failure_count = rust_osq_wait_queue_test_failure_count();
		u32 cancel_start =
			rust_osq_wait_queue_test_count(cancel_start_stage);
		u32 cancel_stabilized =
			rust_osq_wait_queue_test_count(cancel_stabilized_stage);
		u32 wait_tail_claim =
			rust_osq_wait_queue_test_count(wait_tail_claim_stage);
		u32 cancel_tail_moved =
			rust_osq_wait_queue_test_count(cancel_tail_moved_stage);
		u32 cancel_unlinked =
			rust_osq_wait_queue_test_count(cancel_unlinked_stage);

		KUNIT_EXPECT_EQ(test, 1, failure_count);
		KUNIT_EXPECT_GT(test, cancel_start, 0);
		KUNIT_EXPECT_GT(test, cancel_stabilized, 0);
		KUNIT_EXPECT_GT(test, wait_tail_claim, 0);
		KUNIT_EXPECT_GT(test, cancel_tail_moved, 0);
		KUNIT_EXPECT_EQ(test, 0, cancel_unlinked);
#endif
	}

	atomic_set(&sync.retry, 1);
	if (!osq_test_wait_for_tail(&lock, waiter_cpu + 1)) {
		KUNIT_FAIL(test,
			   "OSQ retry waiter did not publish a queue tail");
		osq_unlock(&lock);
		locked = false;
		preempt_enable();
		goto cleanup;
	}

	osq_unlock(&lock);
	locked = false;
	preempt_enable();
	if (!osq_test_wait_for(&sync.done, 1)) {
		KUNIT_FAIL(test, "OSQ retry waiter did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&sync.acquired));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sync.errors));
	KUNIT_EXPECT_EQ(test, OSQ_UNLOCKED_VAL, atomic_read(&lock.tail));

cleanup:
	if (locked)
		osq_unlock(&lock);
	if (locked)
		preempt_enable();
	if (migration_disabled)
		migrate_enable();
	osq_test_stop_worker(task);
}

static void osq_test_cancel_rollback_retry(struct kunit *test)
{
	osq_test_run_cancel_case(test, false);
}

static void osq_test_failure_cancel_recovery(struct kunit *test)
{
#if defined(CONFIG_RUST_OSQ_WAIT_QUEUE_STATE) && \
	defined(CONFIG_OSQ_WAIT_QUEUE_STATE_KUNIT_TEST)
	rust_osq_wait_queue_test_reset();
	osq_test_run_cancel_case(test, true);
#else
	kunit_skip(test,
		   "native Rust cancellation failure injection unavailable");
#endif
}

static void osq_test_concurrent_four_workers(struct kunit *test)
{
	struct osq_test_sync sync;
	struct osq_test_contender contenders[OSQ_TEST_CONTENDERS] = {};
	struct task_struct *tasks[OSQ_TEST_CONTENDERS] = {};
	struct optimistic_spin_queue lock;
	atomic_t owners = ATOMIC_INIT(0);
	atomic_t max_owners = ATOMIC_INIT(0);
	atomic_t operations = ATOMIC_INIT(0);
	int i;

	if (num_online_cpus() < OSQ_TEST_CONTENDERS)
		kunit_skip(test,
			   "OSQ concurrency test requires four online CPUs");

	osq_test_init_sync(&sync);
	osq_lock_init(&lock);
	for (i = 0; i < OSQ_TEST_CONTENDERS; i++) {
		unsigned int cpu = cpumask_nth(i, cpu_online_mask);

		contenders[i].lock = &lock;
		contenders[i].sync = &sync;
		contenders[i].owners = &owners;
		contenders[i].max_owners = &max_owners;
		contenders[i].operations = &operations;
		tasks[i] = kthread_create_on_cpu(osq_test_contender_thread,
						 &contenders[i], cpu,
						 "osq-contender-%u");
		if (IS_ERR_OR_NULL(tasks[i])) {
			KUNIT_FAIL(test,
				   "failed to create OSQ contender on CPU %u",
				   cpu);
			tasks[i] = NULL;
			goto cleanup;
		}
		if (wake_up_process(tasks[i]) != 1) {
			KUNIT_FAIL(test,
				   "failed to wake OSQ contender on CPU %u",
				   cpu);
			goto cleanup;
		}
	}

	if (!osq_test_wait_for(&sync.ready, OSQ_TEST_CONTENDERS)) {
		KUNIT_FAIL(test, "OSQ contenders did not become ready");
		goto cleanup;
	}
	atomic_set(&sync.start, 1);
	if (!osq_test_wait_for(&sync.done, OSQ_TEST_CONTENDERS)) {
		KUNIT_FAIL(test, "OSQ contenders did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, 0, atomic_read(&sync.errors));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&max_owners));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&owners));
	KUNIT_EXPECT_EQ(test,
			OSQ_TEST_CONTENDERS * OSQ_TEST_CONTENDER_ITERATIONS,
			atomic_read(&operations));
	KUNIT_EXPECT_EQ(test, OSQ_UNLOCKED_VAL, atomic_read(&lock.tail));

cleanup:
	for (i = 0; i < ARRAY_SIZE(tasks); i++)
		if (!IS_ERR_OR_NULL(tasks[i]))
			kthread_stop(tasks[i]);
}

static struct kunit_case osq_test_cases[] = {
	KUNIT_CASE(osq_test_uncontended),
	KUNIT_CASE(osq_test_repeated_reuse),
	KUNIT_CASE(osq_test_two_cpu_handoff),
	KUNIT_CASE(osq_test_cancel_rollback_retry),
	KUNIT_CASE(osq_test_failure_cancel_recovery),
	KUNIT_CASE(osq_test_concurrent_four_workers),
	{}
};

static struct kunit_suite osq_test_suite = {
	.name = "osq",
	.test_cases = osq_test_cases,
};

kunit_test_suite(osq_test_suite);

MODULE_DESCRIPTION("KUnit tests for optimistic-spin wait queue state");
MODULE_LICENSE("GPL");
