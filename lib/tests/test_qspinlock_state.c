// SPDX-License-Identifier: GPL-2.0-or-later

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/cpu.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/qspinlock-rust.h>
#include <linux/sched.h>
#include <linux/spinlock.h>

#ifdef CONFIG_X86
#include <linux/cpufeature.h>
#endif

#define QSPINLOCK_TEST_TIMEOUT_MS 30000
#define QSPINLOCK_TEST_CONTENDERS 4
#define QSPINLOCK_TEST_ITERATIONS 200

struct qspinlock_test_worker {
	raw_spinlock_t *lock;
	atomic_t *ready;
	atomic_t *start;
	atomic_t *entered;
	atomic_t *done;
	atomic_t *order_count;
	int *order;
	int index;
};

struct qspinlock_test_contender {
	raw_spinlock_t *lock;
	atomic_t *ready;
	atomic_t *start;
	atomic_t *done;
	atomic_t *owners;
	atomic_t *max_owners;
	atomic_t *operations;
	atomic_t *errors;
	int index;
};

static bool qspinlock_test_virt_spin_bypasses_qspinlock(void)
{
#ifdef CONFIG_X86
	return boot_cpu_has(X86_FEATURE_HYPERVISOR);
#else
	return false;
#endif
}

static bool qspinlock_test_wait_for(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(QSPINLOCK_TEST_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cond_resched();

	return atomic_read(counter) >= target;
}

static bool qspinlock_test_wait_for_pending(raw_spinlock_t *lock)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(QSPINLOCK_TEST_TIMEOUT_MS);

	while (time_before(jiffies, deadline)) {
		if (atomic_read(&lock->raw_lock.val) & _Q_PENDING_MASK)
			return true;
		cpu_relax();
	}

	return false;
}

static bool qspinlock_test_wait_for_tail(raw_spinlock_t *lock)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(QSPINLOCK_TEST_TIMEOUT_MS);

	while (time_before(jiffies, deadline)) {
		if (atomic_read(&lock->raw_lock.val) & _Q_TAIL_MASK)
			return true;
		cpu_relax();
	}

	return false;
}

static void qspinlock_test_idle_until_stopped(void)
{
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
}

static int qspinlock_test_worker_thread(void *data)
{
	struct qspinlock_test_worker *worker = data;
	int slot;

	atomic_inc(worker->ready);
	while (!atomic_read(worker->start) && !kthread_should_stop())
		cond_resched();
	if (kthread_should_stop())
		return 0;

	atomic_inc(worker->entered);
	raw_spin_lock(worker->lock);
	slot = atomic_inc_return(worker->order_count) - 1;
	if (slot < 2)
		worker->order[slot] = worker->index;
	raw_spin_unlock(worker->lock);

	atomic_inc(worker->done);
	qspinlock_test_idle_until_stopped();
	return 0;
}

static void qspinlock_test_stop_workers(struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		if (!IS_ERR_OR_NULL(tasks[i]))
			kthread_stop(tasks[i]);
	}
}

static void qspinlock_test_init_workers(struct qspinlock_test_worker *workers,
					int count, raw_spinlock_t *lock,
					atomic_t *ready, atomic_t *start,
					atomic_t *entered, atomic_t *done,
					atomic_t *order_count, int *order)
{
	int i;

	for (i = 0; i < count; i++) {
		workers[i].lock = lock;
		workers[i].ready = ready;
		workers[i].start = start;
		workers[i].entered = entered;
		workers[i].done = done;
		workers[i].order_count = order_count;
		workers[i].order = order;
		workers[i].index = i;
	}
}

static int qspinlock_test_start_workers(struct kunit *test,
					struct task_struct **tasks,
					struct qspinlock_test_worker *workers,
					int count)
{
	int i;

	for (i = 0; i < count; i++) {
		tasks[i] = kthread_run(qspinlock_test_worker_thread,
				       &workers[i], "qspinlock-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			KUNIT_FAIL(test, "failed to start qspinlock worker");
			tasks[i] = NULL;
			break;
		}
	}

	return i;
}

static void qspinlock_test_fast_paths(struct kunit *test)
{
	raw_spinlock_t lock;
	int i;

	raw_spin_lock_init(&lock);
	KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), 0);

	for (i = 0; i < QSPINLOCK_TEST_ITERATIONS; i++) {
		raw_spin_lock(&lock);
		KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val),
				_Q_LOCKED_VAL);
		raw_spin_unlock(&lock);
		KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), 0);
	}
}

static void qspinlock_test_trylocks(struct kunit *test)
{
	raw_spinlock_t lock;

	raw_spin_lock_init(&lock);
	KUNIT_EXPECT_EQ(test, raw_spin_trylock(&lock), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), _Q_LOCKED_VAL);
	KUNIT_EXPECT_EQ(test, raw_spin_trylock(&lock), 0);
	raw_spin_unlock(&lock);
	KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), 0);
}

static void qspinlock_test_contended_pending_handoff(struct kunit *test)
{
	struct qspinlock_test_worker workers[1] = {};
	struct task_struct *tasks[1] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t entered = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t order_count = ATOMIC_INIT(0);
	int order[2] = {};
	raw_spinlock_t lock;
	bool locked = false;
	const char *skip_reason =
		"contended qspinlock test requires native slow path on two CPUs";
	int started;

	if (num_online_cpus() < 2 ||
	    qspinlock_test_virt_spin_bypasses_qspinlock())
		kunit_skip(test, skip_reason);

	raw_spin_lock_init(&lock);
	qspinlock_test_init_workers(workers, ARRAY_SIZE(workers), &lock, &ready,
				    &start, &entered, &done, &order_count,
				    order);
	started = qspinlock_test_start_workers(test, tasks, workers,
					       ARRAY_SIZE(workers));
	if (started != ARRAY_SIZE(workers) ||
	    !qspinlock_test_wait_for(&ready, ARRAY_SIZE(workers)))
		goto cleanup;

	raw_spin_lock(&lock);
	locked = true;
	atomic_set(&start, 1);
	if (!qspinlock_test_wait_for_pending(&lock)) {
		KUNIT_FAIL(test, "waiter did not enter the pending path");
		goto cleanup;
	}

	raw_spin_unlock(&lock);
	locked = false;
	if (!qspinlock_test_wait_for(&done, ARRAY_SIZE(workers))) {
		KUNIT_FAIL(test, "pending qspinlock waiter did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&order_count), 1);
	KUNIT_EXPECT_EQ(test, order[0], 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), 0);

cleanup:
	if (locked)
		raw_spin_unlock(&lock);
	qspinlock_test_stop_workers(tasks, ARRAY_SIZE(tasks));
}

static void qspinlock_test_queued_handoff(struct kunit *test)
{
	struct qspinlock_test_worker workers[2] = {};
	struct task_struct *tasks[2] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start0 = ATOMIC_INIT(0);
	atomic_t start1 = ATOMIC_INIT(0);
	atomic_t entered = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t order_count = ATOMIC_INIT(0);
	int order[2] = {};
	raw_spinlock_t lock;
	bool locked = false;
	const char *skip_reason =
		"queued qspinlock test requires native slow path on three CPUs";
	int started;

	if (num_online_cpus() < 3 ||
	    qspinlock_test_virt_spin_bypasses_qspinlock())
		kunit_skip(test, skip_reason);

	raw_spin_lock_init(&lock);
	qspinlock_test_init_workers(workers, 1, &lock, &ready, &start0,
				    &entered, &done, &order_count, order);
	workers[1].lock = &lock;
	workers[1].ready = &ready;
	workers[1].start = &start1;
	workers[1].entered = &entered;
	workers[1].done = &done;
	workers[1].order_count = &order_count;
	workers[1].order = order;
	workers[1].index = 1;

	started = qspinlock_test_start_workers(test, tasks, workers,
					       ARRAY_SIZE(workers));
	if (started != ARRAY_SIZE(workers) ||
	    !qspinlock_test_wait_for(&ready, ARRAY_SIZE(workers)))
		goto cleanup;

	raw_spin_lock(&lock);
	locked = true;
	atomic_set(&start0, 1);
	if (!qspinlock_test_wait_for_pending(&lock)) {
		KUNIT_FAIL(test, "first waiter did not enter the pending path");
		goto cleanup;
	}

	atomic_set(&start1, 1);
	if (!qspinlock_test_wait_for_tail(&lock)) {
		KUNIT_FAIL(test, "second waiter did not publish a queue tail");
		goto cleanup;
	}

	raw_spin_unlock(&lock);
	locked = false;
	if (!qspinlock_test_wait_for(&done, ARRAY_SIZE(workers))) {
		KUNIT_FAIL(test, "queued qspinlock workers did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&order_count), 2);
	KUNIT_EXPECT_NE(test, order[0], order[1]);
	KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), 0);

cleanup:
	if (locked)
		raw_spin_unlock(&lock);
	qspinlock_test_stop_workers(tasks, ARRAY_SIZE(tasks));
}

#ifdef CONFIG_RUST_QSPINLOCK_SLOWPATH_STATE
static bool qspinlock_test_wait_rust_stage(raw_spinlock_t *lock,
					   unsigned int stage)
{
	unsigned long deadline = jiffies + msecs_to_jiffies(5000);

	while (!rust_qspinlock_slowpath_test_count(stage) &&
	       time_before(jiffies, deadline)) {
		if (!raw_spin_is_locked(lock))
			break;
		cpu_relax();
	}

	return rust_qspinlock_slowpath_test_count(stage) != 0;
}
#endif

static void qspinlock_test_failure_node_exhaustion(struct kunit *test)
{
#if defined(CONFIG_RUST_QSPINLOCK_SLOWPATH_STATE) && \
	defined(CONFIG_QSPINLOCK_SLOWPATH_STATE_KUNIT_TEST)
	struct qspinlock_test_worker workers[2] = {};
	struct task_struct *tasks[2] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start0 = ATOMIC_INIT(0);
	atomic_t start1 = ATOMIC_INIT(0);
	atomic_t entered = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t order_count = ATOMIC_INIT(0);
	int order[2] = {};
	raw_spinlock_t lock;
	bool locked = false;
	const char *skip_reason =
		"node-exhaustion test requires native slow path on three CPUs";
	const u32 failure_stage = RUST_QSPINLOCK_TEST_FAILURE_NODE_EXHAUSTION;
	const u32 exhaustion_stage = RUST_QSPINLOCK_TEST_STAGE_NODE_EXHAUSTION;
	const u32 direct_try_stage = RUST_QSPINLOCK_TEST_STAGE_DIRECT_TRY;
	const u32 node_released_stage = RUST_QSPINLOCK_TEST_STAGE_NODE_RELEASED;
	u32 direct_try_count;
	u32 node_released_count;
	int started;

	if (num_online_cpus() < 3 ||
	    qspinlock_test_virt_spin_bypasses_qspinlock())
		kunit_skip(test, skip_reason);

	rust_qspinlock_slowpath_test_reset();
	raw_spin_lock_init(&lock);
	qspinlock_test_init_workers(workers, 1, &lock, &ready, &start0,
				    &entered, &done, &order_count, order);
	workers[1].lock = &lock;
	workers[1].ready = &ready;
	workers[1].start = &start1;
	workers[1].entered = &entered;
	workers[1].done = &done;
	workers[1].order_count = &order_count;
	workers[1].order = order;
	workers[1].index = 1;

	started = qspinlock_test_start_workers(test, tasks, workers,
					       ARRAY_SIZE(workers));
	if (started != ARRAY_SIZE(workers) ||
	    !qspinlock_test_wait_for(&ready, ARRAY_SIZE(workers)))
		goto cleanup;

	raw_spin_lock(&lock);
	locked = true;
	atomic_set(&start0, 1);
	if (!qspinlock_test_wait_for_pending(&lock)) {
		KUNIT_FAIL(test, "first waiter did not enter the pending path");
		goto cleanup;
	}

	rust_qspinlock_slowpath_test_fail_next(failure_stage);
	atomic_set(&start1, 1);
	if (!qspinlock_test_wait_rust_stage(&lock, exhaustion_stage)) {
		KUNIT_FAIL(test, "injected node exhaustion was not consumed");
		goto cleanup;
	}

	raw_spin_unlock(&lock);
	locked = false;
	if (!qspinlock_test_wait_for(&done, ARRAY_SIZE(workers))) {
		KUNIT_FAIL(test, "node-exhaustion recovery did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&order_count), 2);
	KUNIT_EXPECT_NE(test, order[0], order[1]);
	KUNIT_EXPECT_EQ(test, rust_qspinlock_slowpath_test_failure_count(), 1);
	direct_try_count = rust_qspinlock_slowpath_test_count(direct_try_stage);
	node_released_count =
		rust_qspinlock_slowpath_test_count(node_released_stage);
	KUNIT_EXPECT_GT(test, direct_try_count, 0);
	KUNIT_EXPECT_GT(test, node_released_count, 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), 0);

cleanup:
	if (locked)
		raw_spin_unlock(&lock);
	qspinlock_test_stop_workers(tasks, ARRAY_SIZE(tasks));
#else
	kunit_skip(test,
		   "native Rust node-exhaustion failure gate unavailable");
#endif
}

static int qspinlock_test_contender_thread(void *data)
{
	struct qspinlock_test_contender *contender = data;
	int i;

	atomic_inc(contender->ready);
	while (!atomic_read(contender->start) && !kthread_should_stop())
		cond_resched();
	if (kthread_should_stop())
		return 0;

	for (i = 0; i < QSPINLOCK_TEST_ITERATIONS; i++) {
		int active;
		int max;

		raw_spin_lock(contender->lock);
		active = atomic_inc_return(contender->owners);
		max = atomic_read(contender->max_owners);
		while (active > max && atomic_cmpxchg(contender->max_owners,
						      max, active) != max)
			max = atomic_read(contender->max_owners);
		if (active != 1)
			atomic_inc(contender->errors);
		cpu_relax();
		atomic_dec(contender->owners);
		raw_spin_unlock(contender->lock);
		atomic_inc(contender->operations);
	}

	atomic_inc(contender->done);
	qspinlock_test_idle_until_stopped();
	return 0;
}

static void qspinlock_test_concurrent_four_workers(struct kunit *test)
{
	struct qspinlock_test_contender
		contenders[QSPINLOCK_TEST_CONTENDERS] = {};
	struct task_struct *tasks[QSPINLOCK_TEST_CONTENDERS] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t owners = ATOMIC_INIT(0);
	atomic_t max_owners = ATOMIC_INIT(0);
	atomic_t operations = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	raw_spinlock_t lock;
	const char *skip_reason =
		"four-worker qspinlock test requires native slow path on four CPUs";
	int started = 0;
	int i;

	if (num_online_cpus() < 4 ||
	    qspinlock_test_virt_spin_bypasses_qspinlock())
		kunit_skip(test, skip_reason);

	raw_spin_lock_init(&lock);
	for (i = 0; i < ARRAY_SIZE(contenders); i++) {
		contenders[i].lock = &lock;
		contenders[i].ready = &ready;
		contenders[i].start = &start;
		contenders[i].done = &done;
		contenders[i].owners = &owners;
		contenders[i].max_owners = &max_owners;
		contenders[i].operations = &operations;
		contenders[i].errors = &errors;
		contenders[i].index = i;
		tasks[i] = kthread_run(qspinlock_test_contender_thread,
				       &contenders[i], "qspinlock-contender-%d",
				       i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			KUNIT_FAIL(test, "failed to start qspinlock contender");
			tasks[i] = NULL;
			goto cleanup;
		}
		started++;
	}

	if (!qspinlock_test_wait_for(&ready, ARRAY_SIZE(contenders))) {
		KUNIT_FAIL(test, "qspinlock contenders did not become ready");
		goto cleanup;
	}
	atomic_set(&start, 1);
	if (!qspinlock_test_wait_for(&done, ARRAY_SIZE(contenders))) {
		KUNIT_FAIL(test, "qspinlock contenders did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&errors), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&max_owners), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&owners), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&operations),
			QSPINLOCK_TEST_CONTENDERS * QSPINLOCK_TEST_ITERATIONS);
	KUNIT_EXPECT_EQ(test, atomic_read(&lock.raw_lock.val), 0);

cleanup:
	qspinlock_test_stop_workers(tasks, started);
}

static struct kunit_case qspinlock_test_cases[] = {
	KUNIT_CASE(qspinlock_test_fast_paths),
	KUNIT_CASE(qspinlock_test_trylocks),
	KUNIT_CASE(qspinlock_test_contended_pending_handoff),
	KUNIT_CASE(qspinlock_test_queued_handoff),
	KUNIT_CASE(qspinlock_test_failure_node_exhaustion),
	KUNIT_CASE(qspinlock_test_concurrent_four_workers),
	{}
};

static struct kunit_suite qspinlock_test_suite = {
	.name = "qspinlock",
	.test_cases = qspinlock_test_cases,
};

kunit_test_suite(qspinlock_test_suite);

MODULE_DESCRIPTION("KUnit tests for queued spinlock slow-path state");
MODULE_LICENSE("GPL");
