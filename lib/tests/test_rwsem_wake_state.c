// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/rwsem-wake-rust.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>

#define RWSEM_WAKE_STATE_TIMEOUT_MS 30000
#define RWSEM_WAKE_STATE_READERS 8
#define RWSEM_WAKE_STATE_ROUNDS 16
#define RWSEM_WAKE_STATE_CONTENDERS 4
#define RWSEM_WAKE_STATE_ITERATIONS 200

#if defined(CONFIG_RUST_RWSEM_WAKE_STATE) && \
	defined(CONFIG_RWSEM_WAKE_STATE_KUNIT_TEST)
#define HAVE_RWSEM_WAKE_STATE_CONTROLS 1
#else
#define HAVE_RWSEM_WAKE_STATE_CONTROLS 0
#endif

enum rwsem_wake_state_kind {
	RWSEM_WAKE_STATE_READ,
	RWSEM_WAKE_STATE_READ_INTERRUPTIBLE,
	RWSEM_WAKE_STATE_WRITE,
};

struct rwsem_wake_state_worker {
	struct rw_semaphore *sem;
	atomic_t *ready;
	atomic_t *done;
	atomic_t *acquired_count;
	atomic_t *hold;
	atomic_t *first_done;
	atomic_t *retry_go;
	atomic_t acquired;
	int signal;
	int ret;
	int retry_ret;
	unsigned long owner_after_lock;
	enum rwsem_wake_state_kind kind;
	bool retry_after_failure;
};

struct rwsem_wake_state_reuse_worker {
	struct rw_semaphore *sem;
	atomic_t start;
	atomic_t acquired;
	atomic_t release;
	atomic_t done;
	atomic_t errors;
};

struct rwsem_wake_state_contender {
	struct rw_semaphore *sem;
	atomic_t *ready;
	atomic_t *start;
	atomic_t *done;
	atomic_t *readers;
	atomic_t *writers;
	atomic_t *max_writers;
	atomic_t *operations;
	atomic_t *errors;
	int index;
};

#if HAVE_RWSEM_WAKE_STATE_CONTROLS
#define WAKE_STAGE_READ_QUEUE RUST_RWSEM_WAKE_STATE_STAGE_READ_QUEUE
#define WAKE_STAGE_READ_COMPLETE RUST_RWSEM_WAKE_STATE_STAGE_READ_COMPLETE
#define WAKE_STAGE_WRITE_HANDOFF RUST_RWSEM_WAKE_STATE_STAGE_WRITE_HANDOFF
#define WAKE_FAILURE_AFTER_WAITER RUST_RWSEM_WAKE_STATE_FAILURE_AFTER_WAITER
#endif

static bool rwsem_wake_state_wait_for(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(RWSEM_WAKE_STATE_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cond_resched();

	return atomic_read(counter) >= target;
}

static int rwsem_wake_state_waiter_count(struct rw_semaphore *sem)
{
	struct rwsem_waiter *first;
	struct list_head *cursor;
	unsigned long flags;
	int count = 0;

	raw_spin_lock_irqsave(&sem->wait_lock, flags);
	first = sem->first_waiter;
	if (first) {
		count = 1;
		for (cursor = first->list.next; cursor != &first->list;
		     cursor = cursor->next)
			count++;
	}
	raw_spin_unlock_irqrestore(&sem->wait_lock, flags);
	return count;
}

static bool rwsem_wake_state_wait_for_waiters(struct rw_semaphore *sem,
					      int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(RWSEM_WAKE_STATE_TIMEOUT_MS);

	while (time_before(jiffies, deadline)) {
		if (rwsem_wake_state_waiter_count(sem) >= target)
			return true;
		cond_resched();
	}
	return false;
}

static bool rwsem_wake_state_wait_for_handoff(struct rw_semaphore *sem,
					      struct task_struct *waiter)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(RWSEM_WAKE_STATE_TIMEOUT_MS);

	while (time_before(jiffies, deadline)) {
		if (atomic_long_read(&sem->count) & RWSEM_FLAG_HANDOFF)
			return true;
		wake_up_process(waiter);
		cond_resched();
	}
	return false;
}

static void rwsem_wake_state_idle_until_stopped(void)
{
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
}

static unsigned long rwsem_wake_state_owner(struct rw_semaphore *sem)
{
	return atomic_long_read(&sem->owner) & ~RWSEM_OWNER_FLAGS_MASK;
}

static int rwsem_wake_state_worker_thread(void *data)
{
	struct rwsem_wake_state_worker *worker = data;

	if (worker->signal)
		allow_kernel_signal(worker->signal);

	atomic_inc(worker->ready);
	switch (worker->kind) {
	case RWSEM_WAKE_STATE_READ:
		down_read(worker->sem);
		worker->ret = 0;
		break;
	case RWSEM_WAKE_STATE_READ_INTERRUPTIBLE:
		worker->ret = down_read_interruptible(worker->sem);
		break;
	case RWSEM_WAKE_STATE_WRITE:
		down_write(worker->sem);
		worker->ret = 0;
		break;
	}

	if (worker->signal) {
		flush_signals(current);
		disallow_signal(worker->signal);
	}

	if (!worker->ret) {
		worker->owner_after_lock = rwsem_wake_state_owner(worker->sem);
		atomic_set(&worker->acquired, 1);
		if (worker->acquired_count)
			atomic_inc(worker->acquired_count);
		while (!atomic_read(worker->hold) && !kthread_should_stop())
			cond_resched();
		cond_resched();
		if (worker->kind == RWSEM_WAKE_STATE_WRITE)
			up_write(worker->sem);
		else
			up_read(worker->sem);
	} else if (worker->retry_after_failure) {
		atomic_set(worker->first_done, 1);
		while (!atomic_read(worker->retry_go) && !kthread_should_stop())
			cond_resched();
		if (!kthread_should_stop()) {
			worker->retry_ret =
				down_read_interruptible(worker->sem);
			if (!worker->retry_ret) {
				worker->owner_after_lock =
					rwsem_wake_state_owner(worker->sem);
				cond_resched();
				up_read(worker->sem);
			}
		}
	}

	atomic_inc(worker->done);
	rwsem_wake_state_idle_until_stopped();
	return 0;
}

static void rwsem_wake_state_stop_tasks(struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		if (!IS_ERR_OR_NULL(tasks[i]))
			kthread_stop(tasks[i]);
	}
}

static void rwsem_wake_state_reset_controls(void)
{
#if HAVE_RWSEM_WAKE_STATE_CONTROLS
	rust_rwsem_wake_state_test_reset();
#endif
}

#if HAVE_RWSEM_WAKE_STATE_CONTROLS
static void rwsem_wake_state_expect_stage(struct kunit *test,
					  unsigned int stage)
{
	KUNIT_EXPECT_GT(test, rust_rwsem_wake_state_test_count(stage), 0U);
}

static unsigned int rwsem_wake_state_failure_count(void)
{
	return rust_rwsem_wake_state_test_failure_count();
}

static void rwsem_wake_state_fail_next(struct rw_semaphore *sem,
				       unsigned int failure)
{
	rust_rwsem_wake_state_test_fail_next(sem, failure);
}
#endif

static void rwsem_wake_state_reader_batch(struct kunit *test)
{
	struct rwsem_wake_state_worker workers[RWSEM_WAKE_STATE_READERS] = {};
	struct task_struct *tasks[RWSEM_WAKE_STATE_READERS] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t acquired = ATOMIC_INIT(0);
	atomic_t hold = ATOMIC_INIT(0);
	struct rw_semaphore sem;
	int started = 0;
	int i;
	bool main_hold = true;

	init_rwsem(&sem);
	down_write(&sem);
	for (i = 0; i < ARRAY_SIZE(workers); i++) {
		workers[i].sem = &sem;
		workers[i].ready = &ready;
		workers[i].done = &done;
		workers[i].acquired_count = &acquired;
		workers[i].hold = &hold;
		workers[i].kind = RWSEM_WAKE_STATE_READ;
		tasks[i] = kthread_run(rwsem_wake_state_worker_thread,
				       &workers[i], "rwsem-wake-read-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			KUNIT_FAIL(test, "failed to start reader worker");
			tasks[i] = NULL;
			goto cleanup;
		}
		started++;
		if (!rwsem_wake_state_wait_for(&ready, i + 1) ||
		    !rwsem_wake_state_wait_for_waiters(&sem, i + 1)) {
			KUNIT_FAIL(test, "reader did not enter wait queue");
			goto cleanup;
		}
	}

	up_write(&sem);
	main_hold = false;
	if (!rwsem_wake_state_wait_for(&acquired, ARRAY_SIZE(workers))) {
		KUNIT_FAIL(test, "reader batch did not acquire");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_long_read(&sem.count),
			(long)(ARRAY_SIZE(workers) * RWSEM_READER_BIAS));
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_EQ(test, workers[i].ret, 0);

	atomic_set(&hold, 1);
	if (!rwsem_wake_state_wait_for(&done, ARRAY_SIZE(workers))) {
		KUNIT_FAIL(test, "reader batch did not release");
		goto cleanup;
	}

	KUNIT_EXPECT_FALSE(test, rwsem_is_locked(&sem));
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);

cleanup:
	if (main_hold)
		up_write(&sem);
	atomic_set(&hold, 1);
	rwsem_wake_state_stop_tasks(tasks, started);
}

static void rwsem_wake_state_writer_handoff(struct kunit *test)
{
	struct rwsem_wake_state_worker workers[2] = {};
	struct task_struct *tasks[2] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t first_hold = ATOMIC_INIT(0);
	atomic_t second_hold = ATOMIC_INIT(0);
	struct rw_semaphore sem;
	int started = 0;
	int i;
	bool main_hold = true;

	init_rwsem(&sem);
	down_write(&sem);
	for (i = 0; i < ARRAY_SIZE(workers); i++) {
		workers[i].sem = &sem;
		workers[i].ready = &ready;
		workers[i].done = &done;
		workers[i].hold = i ? &second_hold : &first_hold;
		workers[i].kind = RWSEM_WAKE_STATE_WRITE;
		tasks[i] = kthread_run(rwsem_wake_state_worker_thread,
				       &workers[i], "rwsem-wake-write-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			KUNIT_FAIL(test, "failed to start writer worker");
			tasks[i] = NULL;
			goto cleanup;
		}
		started++;
		if (!rwsem_wake_state_wait_for(&ready, i + 1) ||
		    !rwsem_wake_state_wait_for_waiters(&sem, i + 1)) {
			KUNIT_FAIL(test, "writer did not enter wait queue");
			goto cleanup;
		}
	}

	up_write(&sem);
	main_hold = false;
	if (!rwsem_wake_state_wait_for(&workers[0].acquired, 1)) {
		KUNIT_FAIL(test, "first writer did not acquire");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&workers[1].acquired), 0);
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 1);
	KUNIT_EXPECT_NE(test, atomic_long_read(&sem.count) & RWSEM_WRITER_MASK,
			0L);
	KUNIT_EXPECT_PTR_EQ(test, (void *)workers[0].owner_after_lock,
			    (void *)tasks[0]);

	atomic_set(&first_hold, 1);
	if (!rwsem_wake_state_wait_for(&workers[1].acquired, 1)) {
		KUNIT_FAIL(test, "handoff writer did not acquire");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);
	KUNIT_EXPECT_PTR_EQ(test, (void *)workers[1].owner_after_lock,
			    (void *)tasks[1]);
	atomic_set(&second_hold, 1);
	if (!rwsem_wake_state_wait_for(&done, 2)) {
		KUNIT_FAIL(test, "writer handoff did not release");
		goto cleanup;
	}

	KUNIT_EXPECT_FALSE(test, rwsem_is_locked(&sem));

cleanup:
	if (main_hold)
		up_write(&sem);
	atomic_set(&first_hold, 1);
	atomic_set(&second_hold, 1);
	rwsem_wake_state_stop_tasks(tasks, started);
}

static void rwsem_wake_state_handoff_timeout(struct kunit *test)
{
	struct rwsem_wake_state_worker worker = {};
	struct task_struct *task = NULL;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t hold = ATOMIC_INIT(0);
	struct rwsem_waiter *first;
	bool first_handoff = false;
	struct rw_semaphore sem;
	unsigned long flags;

	init_rwsem(&sem);
	down_write(&sem);
	worker.sem = &sem;
	worker.ready = &ready;
	worker.done = &done;
	worker.hold = &hold;
	worker.kind = RWSEM_WAKE_STATE_WRITE;
	task = kthread_run(rwsem_wake_state_worker_thread, &worker,
			   "rwsem-wake-timeout");
	if (IS_ERR_OR_NULL(task)) {
		KUNIT_FAIL(test, "failed to start timeout writer");
		task = NULL;
		goto cleanup;
	}

	if (!rwsem_wake_state_wait_for(&ready, 1) ||
	    !rwsem_wake_state_wait_for_waiters(&sem, 1)) {
		KUNIT_FAIL(test, "timeout writer did not enter wait queue");
		goto cleanup;
	}

	msleep(20);
	if (!rwsem_wake_state_wait_for_handoff(&sem, task)) {
		KUNIT_FAIL(test, "writer timeout did not request handoff");
		goto cleanup;
	}

	raw_spin_lock_irqsave(&sem.wait_lock, flags);
	first = sem.first_waiter;
	first_handoff = first && first->handoff_set;
	raw_spin_unlock_irqrestore(&sem.wait_lock, flags);

	KUNIT_EXPECT_NOT_NULL(test, first);
	KUNIT_EXPECT_TRUE(test, first_handoff);
#if HAVE_RWSEM_WAKE_STATE_CONTROLS
	rwsem_wake_state_expect_stage(test, WAKE_STAGE_WRITE_HANDOFF);
#endif

	up_write(&sem);
	if (!rwsem_wake_state_wait_for(&worker.acquired, 1)) {
		KUNIT_FAIL(test, "timed-out writer did not acquire");
		goto cleanup;
	}
	atomic_set(&hold, 1);
	if (!rwsem_wake_state_wait_for(&done, 1)) {
		KUNIT_FAIL(test, "timed-out writer did not release");
		goto cleanup;
	}
	KUNIT_EXPECT_FALSE(test, rwsem_is_locked(&sem));

cleanup:
	if (atomic_long_read(&sem.count) == RWSEM_WRITER_LOCKED &&
	    rwsem_wake_state_owner(&sem) == (unsigned long)current)
		up_write(&sem);
	atomic_set(&hold, 1);
	rwsem_wake_state_stop_tasks(&task, 1);
}

static void rwsem_wake_state_signal_rollback(struct kunit *test)
{
	struct rwsem_wake_state_worker worker = {};
	struct task_struct *task = NULL;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t hold = ATOMIC_INIT(0);
	struct rw_semaphore sem;

	init_rwsem(&sem);
	down_write(&sem);
	worker.sem = &sem;
	worker.ready = &ready;
	worker.done = &done;
	worker.hold = &hold;
	worker.signal = SIGUSR1;
	worker.kind = RWSEM_WAKE_STATE_READ_INTERRUPTIBLE;
	task = kthread_run(rwsem_wake_state_worker_thread, &worker,
			   "rwsem-wake-signal");
	if (IS_ERR_OR_NULL(task)) {
		KUNIT_FAIL(test, "failed to start signalled reader");
		task = NULL;
		goto cleanup;
	}

	if (!rwsem_wake_state_wait_for(&ready, 1) ||
	    !rwsem_wake_state_wait_for_waiters(&sem, 1)) {
		KUNIT_FAIL(test, "signalled reader did not enter wait queue");
		goto cleanup;
	}
	if (send_sig(SIGUSR1, task, 1)) {
		KUNIT_FAIL(test, "failed to signal reader waiter");
		goto cleanup;
	}
	if (!rwsem_wake_state_wait_for(&done, 1)) {
		KUNIT_FAIL(test, "signalled reader did not roll back");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.ret, -EINTR);
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);
	KUNIT_EXPECT_EQ(test, atomic_long_read(&sem.count),
			(long)RWSEM_WRITER_LOCKED);
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_owner(&sem),
			(unsigned long)current);

cleanup:
	if (atomic_long_read(&sem.count) == RWSEM_WRITER_LOCKED &&
	    rwsem_wake_state_owner(&sem) == (unsigned long)current)
		up_write(&sem);
	atomic_set(&hold, 1);
	rwsem_wake_state_stop_tasks(&task, 1);
}

static void rwsem_wake_state_injected_failure_rollback(struct kunit *test)
{
	struct rwsem_wake_state_worker worker = {};
	struct task_struct *task = NULL;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t first_done = ATOMIC_INIT(0);
	atomic_t retry_go = ATOMIC_INIT(0);
	atomic_t hold = ATOMIC_INIT(0);
	struct rw_semaphore sem;

	rwsem_wake_state_reset_controls();
	init_rwsem(&sem);
	down_write(&sem);
#if HAVE_RWSEM_WAKE_STATE_CONTROLS
	rwsem_wake_state_fail_next(&sem, WAKE_FAILURE_AFTER_WAITER);
#endif
	worker.sem = &sem;
	worker.ready = &ready;
	worker.done = &done;
	worker.first_done = &first_done;
	worker.retry_go = &retry_go;
	worker.hold = &hold;
	worker.kind = RWSEM_WAKE_STATE_READ_INTERRUPTIBLE;
	worker.retry_after_failure = true;
#if !HAVE_RWSEM_WAKE_STATE_CONTROLS
	worker.signal = SIGUSR1;
#endif
	task = kthread_run(rwsem_wake_state_worker_thread, &worker,
			   "rwsem-wake-failure");
	if (IS_ERR_OR_NULL(task)) {
		KUNIT_FAIL(test, "failed to start rollback reader");
		task = NULL;
		goto cleanup;
	}

	if (!rwsem_wake_state_wait_for(&ready, 1)) {
		KUNIT_FAIL(test, "rollback reader did not start");
		goto cleanup;
	}
#if !HAVE_RWSEM_WAKE_STATE_CONTROLS
	if (!rwsem_wake_state_wait_for_waiters(&sem, 1) ||
	    send_sig(SIGUSR1, task, 1)) {
		KUNIT_FAIL(test, "signalled rollback reader did not queue");
		goto cleanup;
	}
#endif
	if (!rwsem_wake_state_wait_for(&first_done, 1)) {
		KUNIT_FAIL(test, "rollback reader did not return");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.ret, -EINTR);
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);
	KUNIT_EXPECT_EQ(test, atomic_long_read(&sem.count),
			(long)RWSEM_WRITER_LOCKED);
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_owner(&sem),
			(unsigned long)current);
#if HAVE_RWSEM_WAKE_STATE_CONTROLS
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_failure_count(), 1U);
	rwsem_wake_state_expect_stage(test, WAKE_STAGE_READ_QUEUE);
	rwsem_wake_state_expect_stage(test, WAKE_STAGE_READ_COMPLETE);
#endif

	up_write(&sem);
	atomic_set(&retry_go, 1);
	if (!rwsem_wake_state_wait_for(&done, 1)) {
		KUNIT_FAIL(test, "rollback reader did not recover");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.retry_ret, 0);
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);
	KUNIT_EXPECT_FALSE(test, rwsem_is_locked(&sem));

cleanup:
	if (atomic_long_read(&sem.count) == RWSEM_WRITER_LOCKED &&
	    rwsem_wake_state_owner(&sem) == (unsigned long)current)
		up_write(&sem);
	atomic_set(&retry_go, 1);
	atomic_set(&hold, 1);
	rwsem_wake_state_stop_tasks(&task, 1);
}

static void rwsem_wake_state_optimistic_owner_change(struct kunit *test)
{
	struct rwsem_wake_state_worker worker = {};
	struct task_struct *task = NULL;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t hold = ATOMIC_INIT(0);
	struct rw_semaphore sem;

	init_rwsem(&sem);
	down_write(&sem);
	worker.sem = &sem;
	worker.ready = &ready;
	worker.done = &done;
	worker.hold = &hold;
	worker.kind = RWSEM_WAKE_STATE_WRITE;
	task = kthread_run(rwsem_wake_state_worker_thread, &worker,
			   "rwsem-wake-owner");
	if (IS_ERR_OR_NULL(task)) {
		KUNIT_FAIL(test, "failed to start owner-change writer");
		task = NULL;
		goto cleanup;
	}
	if (!rwsem_wake_state_wait_for(&ready, 1)) {
		KUNIT_FAIL(test, "owner-change writer did not start");
		goto cleanup;
	}

	cond_resched();
	up_write(&sem);
	if (!rwsem_wake_state_wait_for(&worker.acquired, 1)) {
		KUNIT_FAIL(test, "owner-change writer did not acquire");
		goto cleanup;
	}

	KUNIT_EXPECT_PTR_EQ(test, (void *)worker.owner_after_lock,
			    (void *)task);
	atomic_set(&hold, 1);
	if (!rwsem_wake_state_wait_for(&done, 1)) {
		KUNIT_FAIL(test, "owner-change writer did not release");
		goto cleanup;
	}
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);
	KUNIT_EXPECT_FALSE(test, rwsem_is_locked(&sem));

cleanup:
	if (atomic_long_read(&sem.count) == RWSEM_WRITER_LOCKED &&
	    rwsem_wake_state_owner(&sem) == (unsigned long)current)
		up_write(&sem);
	atomic_set(&hold, 1);
	rwsem_wake_state_stop_tasks(&task, 1);
}

static int rwsem_wake_state_reuse_thread(void *data)
{
	struct rwsem_wake_state_reuse_worker *worker = data;
	int i;

	for (i = 1; i <= RWSEM_WAKE_STATE_ROUNDS; i++) {
		while (atomic_read(&worker->start) < i &&
		       !kthread_should_stop())
			cond_resched();
		if (kthread_should_stop())
			break;
		if (down_read_interruptible(worker->sem)) {
			atomic_inc(&worker->errors);
			break;
		}
		atomic_set(&worker->acquired, i);
		while (atomic_read(&worker->release) < i &&
		       !kthread_should_stop())
			cond_resched();
		cond_resched();
		up_read(worker->sem);
		atomic_set(&worker->done, i);
	}
	rwsem_wake_state_idle_until_stopped();
	return 0;
}

static void rwsem_wake_state_repeated_reuse(struct kunit *test)
{
	struct rwsem_wake_state_reuse_worker worker = {};
	struct task_struct *task;
	struct rw_semaphore sem;
	long count;
	int i;

	init_rwsem(&sem);
	worker.sem = &sem;
	task = kthread_run(rwsem_wake_state_reuse_thread, &worker,
			   "rwsem-wake-reuse");
	if (IS_ERR_OR_NULL(task)) {
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
		return;
	}

	for (i = 1; i <= RWSEM_WAKE_STATE_ROUNDS; i++) {
		down_write(&sem);
		atomic_set(&worker.start, i);
		if (!rwsem_wake_state_wait_for_waiters(&sem, 1)) {
			KUNIT_FAIL(test, "reuse reader did not queue");
			up_write(&sem);
			atomic_set(&worker.release, i);
			break;
		}
		up_write(&sem);
		if (!rwsem_wake_state_wait_for(&worker.acquired, i)) {
			KUNIT_FAIL(test, "reuse reader did not acquire");
			atomic_set(&worker.release, i);
			break;
		}
		count = atomic_long_read(&sem.count);
		KUNIT_EXPECT_EQ(test, count, (long)RWSEM_READER_BIAS);
		atomic_set(&worker.release, i);
		if (!rwsem_wake_state_wait_for(&worker.done, i)) {
			KUNIT_FAIL(test, "reuse reader did not release");
			break;
		}
		KUNIT_EXPECT_FALSE(test, rwsem_is_locked(&sem));
		KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&worker.errors), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&worker.done),
			RWSEM_WAKE_STATE_ROUNDS);
	atomic_set(&worker.release, RWSEM_WAKE_STATE_ROUNDS);
	rwsem_wake_state_stop_tasks(&task, 1);
}

static int rwsem_wake_state_contender_thread(void *data)
{
	struct rwsem_wake_state_contender *contender = data;
	int i;

	atomic_inc(contender->ready);
	while (!atomic_read(contender->start) && !kthread_should_stop())
		cond_resched();
	if (kthread_should_stop())
		return 0;

	for (i = 0; i < RWSEM_WAKE_STATE_ITERATIONS; i++) {
		if (((i + contender->index) & 1) == 0) {
			down_read(contender->sem);
			atomic_inc(contender->readers);
			if (atomic_read(contender->writers))
				atomic_inc(contender->errors);
			cond_resched();
			atomic_dec(contender->readers);
			up_read(contender->sem);
		} else {
			int writers;

			down_write(contender->sem);
			writers = atomic_inc_return(contender->writers);
			if (writers > atomic_read(contender->max_writers))
				atomic_set(contender->max_writers, writers);
			if (atomic_read(contender->readers))
				atomic_inc(contender->errors);
			cond_resched();
			atomic_dec(contender->writers);
			up_write(contender->sem);
		}
		atomic_inc(contender->operations);
		cond_resched();
	}
	atomic_inc(contender->done);
	rwsem_wake_state_idle_until_stopped();
	return 0;
}

static void rwsem_wake_state_concurrent_four_workers(struct kunit *test)
{
	struct rwsem_wake_state_contender
		contenders[RWSEM_WAKE_STATE_CONTENDERS] = {};
	struct task_struct *tasks[RWSEM_WAKE_STATE_CONTENDERS] = {};
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t readers = ATOMIC_INIT(0);
	atomic_t writers = ATOMIC_INIT(0);
	atomic_t max_writers = ATOMIC_INIT(0);
	atomic_t operations = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	struct rw_semaphore sem;
	int started = 0;
	int i;

	init_rwsem(&sem);
	for (i = 0; i < ARRAY_SIZE(contenders); i++) {
		contenders[i].sem = &sem;
		contenders[i].ready = &ready;
		contenders[i].start = &start;
		contenders[i].done = &done;
		contenders[i].readers = &readers;
		contenders[i].writers = &writers;
		contenders[i].max_writers = &max_writers;
		contenders[i].operations = &operations;
		contenders[i].errors = &errors;
		contenders[i].index = i;
		tasks[i] = kthread_run(rwsem_wake_state_contender_thread,
				       &contenders[i], "rwsem-wake-race-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			KUNIT_FAIL(test, "failed to start concurrent worker");
			tasks[i] = NULL;
			goto cleanup;
		}
		started++;
	}

	if (!rwsem_wake_state_wait_for(&ready, ARRAY_SIZE(contenders))) {
		KUNIT_FAIL(test, "concurrent workers did not become ready");
		goto cleanup;
	}
	atomic_set(&start, 1);
	if (!rwsem_wake_state_wait_for(&done, ARRAY_SIZE(contenders))) {
		KUNIT_FAIL(test, "concurrent workers did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&operations),
			RWSEM_WAKE_STATE_CONTENDERS *
				RWSEM_WAKE_STATE_ITERATIONS);
	KUNIT_EXPECT_LE(test, atomic_read(&max_writers), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&errors), 0);
	KUNIT_EXPECT_FALSE(test, rwsem_is_locked(&sem));
	KUNIT_EXPECT_EQ(test, rwsem_wake_state_waiter_count(&sem), 0);

cleanup:
	atomic_set(&start, 1);
	rwsem_wake_state_stop_tasks(tasks, started);
}

static struct kunit_case rwsem_wake_state_test_cases[] = {
	KUNIT_CASE(rwsem_wake_state_reader_batch),
	KUNIT_CASE(rwsem_wake_state_writer_handoff),
	KUNIT_CASE(rwsem_wake_state_handoff_timeout),
	KUNIT_CASE(rwsem_wake_state_signal_rollback),
	KUNIT_CASE(rwsem_wake_state_injected_failure_rollback),
	KUNIT_CASE(rwsem_wake_state_optimistic_owner_change),
	KUNIT_CASE(rwsem_wake_state_repeated_reuse),
	KUNIT_CASE(rwsem_wake_state_concurrent_four_workers),
	{}
};

static struct kunit_suite rwsem_wake_state_test_suite = {
	.name = "rwsem_wake_state",
	.test_cases = rwsem_wake_state_test_cases,
};

kunit_test_suite(rwsem_wake_state_test_suite);
