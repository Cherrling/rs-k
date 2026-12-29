// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/cpumask.h>
#include <linux/delay.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mutex.h>
#include <linux/mutex-slowpath-rust.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>
#include <linux/spinlock.h>
#include <linux/ww_mutex.h>

#define SLOWPATH_TIMEOUT_MS 30000
#define SLOWPATH_ROUNDS 8
#define SLOWPATH_CONTENDERS 4
#define SLOWPATH_ITERATIONS 200
#define SLOWPATH_THIEF_RETRY 16

#if defined(CONFIG_RUST_MUTEX_SLOWPATH_STATE) && \
	defined(CONFIG_MUTEX_SLOWPATH_STATE_KUNIT_TEST)
#define HAVE_SLOWPATH_CONTROLS 1
#else
#define HAVE_SLOWPATH_CONTROLS 0
#endif

struct slowpath_worker {
	struct mutex *lock; /* Contended mutex. */
	atomic_t *ready;
	atomic_t *first_done;
	atomic_t *retry_go;
	atomic_t *done;
	int signal;
	int ret;
	int retry_ret;
	unsigned long owner_after;
	unsigned long retry_owner_after;
	bool interruptible;
	bool killable;
	bool uninterruptible;
	bool retry;
};

struct slowpath_thief {
	struct mutex *lock; /* Contended mutex. */
	atomic_t ready;
	atomic_t go;
	atomic_t acquired;
	atomic_t done;
};

struct slowpath_ww_worker {
	struct ww_mutex *lock;
	struct ww_mutex *held_lock;
	struct ww_class *class;
	atomic_t ready;
	atomic_t first_done;
	atomic_t retry_go;
	atomic_t done;
	int ret;
	int retry_ret;
};

struct slowpath_donor {
	struct mutex *lock; /* Contended mutex. */
	atomic_t ready;
	atomic_t done;
	int trylock_ret;
};

struct slowpath_contender {
	struct mutex *lock; /* Contended mutex. */
	atomic_t *ready;
	atomic_t *start;
	atomic_t *done;
	atomic_t *active;
	atomic_t *max_active;
	atomic_t *operations;
	atomic_t *errors;
};

struct slowpath_reuse_round {
	struct slowpath_worker worker;
	struct task_struct *task;
	atomic_t ready;
	atomic_t first_done;
	atomic_t retry_go;
	atomic_t done;
};

static DEFINE_WD_CLASS(slowpath_ww_class);

#if HAVE_SLOWPATH_CONTROLS
#define SLOWPATH_STAGE_ERROR_CLEANUP \
	RUST_MUTEX_SLOWPATH_STATE_STAGE_ERROR_CLEANUP
#define SLOWPATH_STAGE_SPIN_OWNER_WAIT \
	RUST_MUTEX_SLOWPATH_STATE_STAGE_SPIN_OWNER_WAIT
#define SLOWPATH_STAGE_UNLOCK_DONOR RUST_MUTEX_SLOWPATH_STATE_STAGE_UNLOCK_DONOR
#define SLOWPATH_STAGE_REMOVED RUST_MUTEX_SLOWPATH_STATE_STAGE_REMOVED
#define SLOWPATH_FAILURE_AFTER_WAITER \
	RUST_MUTEX_SLOWPATH_STATE_FAILURE_AFTER_WAITER
#endif

static bool slowpath_wait_for(atomic_t *counter, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(SLOWPATH_TIMEOUT_MS);

	while (atomic_read(counter) < target && time_before(jiffies, deadline))
		cond_resched();

	return atomic_read(counter) >= target;
}

static int slowpath_waiter_count(struct mutex *lock)
{
	struct mutex_waiter *first;
	struct list_head *cursor;
	unsigned long flags;
	int count = 0;

	raw_spin_lock_irqsave(&lock->wait_lock, flags);
	first = lock->first_waiter;
	if (first) {
		count = 1;
		for (cursor = first->list.next; cursor != &first->list;
		     cursor = cursor->next)
			count++;
	}
	raw_spin_unlock_irqrestore(&lock->wait_lock, flags);

	return count;
}

static struct task_struct *slowpath_waiter_at(struct mutex *lock, int index)
{
	struct mutex_waiter *waiter;
	unsigned long flags;
	int i;

	raw_spin_lock_irqsave(&lock->wait_lock, flags);
	waiter = lock->first_waiter;
	for (i = 0; waiter && i < index; i++)
		waiter = list_next_entry(waiter, list);
	raw_spin_unlock_irqrestore(&lock->wait_lock, flags);

	return waiter ? waiter->task : NULL;
}

static bool slowpath_wait_for_waiters(struct mutex *lock, int target)
{
	unsigned long deadline =
		jiffies + msecs_to_jiffies(SLOWPATH_TIMEOUT_MS);

	while (time_before(jiffies, deadline)) {
		if (slowpath_waiter_count(lock) >= target)
			return true;
		cond_resched();
	}

	return false;
}

static void slowpath_idle_until_stopped(void)
{
	while (!kthread_should_stop()) {
		set_current_state(TASK_IDLE);
		if (!kthread_should_stop())
			schedule();
	}
	__set_current_state(TASK_RUNNING);
}

static int slowpath_worker_thread(void *data)
{
	struct slowpath_worker *worker = data;

	if (worker->signal)
		allow_kernel_signal(worker->signal);

	atomic_inc(worker->ready);
	if (worker->uninterruptible) {
		mutex_lock(worker->lock);
		worker->ret = 0;
	} else if (worker->killable) {
		worker->ret = mutex_lock_killable(worker->lock);
	} else {
		worker->ret = mutex_lock_interruptible(worker->lock);
	}

	if (worker->signal) {
		flush_signals(current);
		disallow_signal(worker->signal);
	}

	if (worker->ret && worker->retry) {
		atomic_inc(worker->first_done);
		while (!atomic_read(worker->retry_go) && !kthread_should_stop())
			cond_resched();
		if (kthread_should_stop())
			return 0;

		worker->retry_ret = mutex_lock_interruptible(worker->lock);
		if (!worker->retry_ret) {
			worker->retry_owner_after =
				mutex_get_owner(worker->lock);
			cond_resched();
			mutex_unlock(worker->lock);
		}
		atomic_inc(worker->done);
	} else {
		if (!worker->ret) {
			worker->owner_after = mutex_get_owner(worker->lock);
			cond_resched();
			mutex_unlock(worker->lock);
		}
		atomic_inc(worker->done);
	}

	slowpath_idle_until_stopped();
	return 0;
}

static void slowpath_reset_controls(void)
{
#if HAVE_SLOWPATH_CONTROLS
	rust_mutex_slowpath_state_test_reset();
#endif
}

static void slowpath_stop_tasks(struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		if (!IS_ERR_OR_NULL(tasks[i]))
			kthread_stop(tasks[i]);
	}
}

#if HAVE_SLOWPATH_CONTROLS
static unsigned int slowpath_stage_count(unsigned int stage)
{
	return rust_mutex_slowpath_state_test_count(stage);
}

static void slowpath_stage_present(struct kunit *test, unsigned int stage)
{
	KUNIT_EXPECT_GT(test, slowpath_stage_count(stage), 0U);
}

static unsigned int slowpath_failure_count(void)
{
	return rust_mutex_slowpath_state_test_failure_count();
}

static void slowpath_fail_next(struct mutex *lock, unsigned int failure)
{
	rust_mutex_slowpath_state_test_fail_next(lock, failure);
}
#endif

static void mutex_slowpath_state_fifo_handoff(struct kunit *test)
{
	struct slowpath_worker *workers;
	struct task_struct **tasks;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t first_done = ATOMIC_INIT(0);
	atomic_t retry_go = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	struct mutex lock; /* FIFO fixture mutex. */
	int started = 0;
	bool held = false;
	int i;

	workers = kunit_kzalloc(test, 3 * sizeof(*workers), GFP_KERNEL);
	tasks = kunit_kzalloc(test, 3 * sizeof(*tasks), GFP_KERNEL);
	if (!workers || !tasks) {
		KUNIT_FAIL(test, "configuration fixture allocation failed");
		return;
	}

	slowpath_reset_controls();
	mutex_init(&lock);
	mutex_lock(&lock);
	held = true;
	for (i = 0; i < 3; i++) {
		workers[i].lock = &lock;
		workers[i].ready = &ready;
		workers[i].first_done = &first_done;
		workers[i].retry_go = &retry_go;
		workers[i].done = &done;
		workers[i].uninterruptible = true;
		tasks[i] = kthread_run(slowpath_worker_thread, &workers[i],
				       "mutex-slowpath-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			KUNIT_FAIL(test, "failed to start FIFO worker");
			tasks[i] = NULL;
			goto cleanup;
		}
		started++;
		if (!slowpath_wait_for(&ready, i + 1) ||
		    !slowpath_wait_for_waiters(&lock, i + 1)) {
			KUNIT_FAIL(test, "FIFO worker did not queue");
			goto cleanup;
		}
	}
	for (i = 0; i < 3; i++)
		KUNIT_EXPECT_PTR_EQ(test, (void *)slowpath_waiter_at(&lock, i),
				    (void *)tasks[i]);

	mutex_unlock(&lock);
	held = false;
	if (!slowpath_wait_for(&done, 3)) {
		KUNIT_FAIL(test, "FIFO workers did not finish");
		goto cleanup;
	}

	for (i = 0; i < 3; i++) {
		KUNIT_EXPECT_EQ(test, workers[i].ret, 0);
		KUNIT_EXPECT_PTR_EQ(test, (void *)workers[i].owner_after,
				    (void *)tasks[i]);
	}
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&lock));
	KUNIT_EXPECT_EQ(test, mutex_get_owner(&lock), 0UL);

cleanup:
	if (held)
		mutex_unlock(&lock);
	slowpath_stop_tasks(tasks, started);
	mutex_destroy(&lock);
}

static void mutex_slowpath_state_signal_rollback(struct kunit *test)
{
	struct slowpath_worker worker = {};
	struct task_struct *task = NULL;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t first_done = ATOMIC_INIT(0);
	atomic_t retry_go = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	struct mutex lock; /* Signal-rollback fixture mutex. */
	bool held = false;
	bool unlocked = false;

	slowpath_reset_controls();
	mutex_init(&lock);
	mutex_lock(&lock);
	held = true;
	worker.lock = &lock;
	worker.ready = &ready;
	worker.first_done = &first_done;
	worker.retry_go = &retry_go;
	worker.done = &done;
	worker.signal = SIGUSR1;
	worker.retry = true;
	task = kthread_run(slowpath_worker_thread, &worker,
			   "mutex-slowpath-signal");
	if (IS_ERR_OR_NULL(task)) {
		task = NULL;
		KUNIT_FAIL(test, "failed to start signal worker");
		goto cleanup;
	}

	if (!slowpath_wait_for(&ready, 1) ||
	    !slowpath_wait_for_waiters(&lock, 1)) {
		KUNIT_FAIL(test, "signal worker did not queue");
		goto cleanup;
	}
	if (send_sig(SIGUSR1, task, 1)) {
		KUNIT_FAIL(test, "failed to signal mutex waiter");
		goto cleanup;
	}
	if (!slowpath_wait_for(&first_done, 1)) {
		KUNIT_FAIL(test, "signal worker did not roll back");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.ret, -EINTR);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
	KUNIT_EXPECT_EQ(test, mutex_get_owner(&lock), (unsigned long)current);
#if HAVE_SLOWPATH_CONTROLS
	slowpath_stage_present(test, SLOWPATH_STAGE_ERROR_CLEANUP);
#endif

	mutex_unlock(&lock);
	held = false;
	unlocked = true;
	atomic_set(&retry_go, 1);
	if (!slowpath_wait_for(&done, 1)) {
		KUNIT_FAIL(test, "signal worker retry did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.retry_ret, 0);
	KUNIT_EXPECT_PTR_EQ(test, (void *)worker.retry_owner_after,
			    (void *)task);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&lock));

cleanup:
	if (held && !unlocked)
		mutex_unlock(&lock);
	slowpath_stop_tasks(&task, 1);
	mutex_destroy(&lock);
}

static void mutex_slowpath_state_injected_failure_rollback(struct kunit *test)
{
	struct slowpath_worker worker = {};
	struct task_struct *task = NULL;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t first_done = ATOMIC_INIT(0);
	atomic_t retry_go = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	struct mutex lock; /* Failure-injection fixture mutex. */
	bool held = false;
	bool unlocked = false;

	slowpath_reset_controls();
	mutex_init(&lock);
	mutex_lock(&lock);
	held = true;
#if HAVE_SLOWPATH_CONTROLS
	slowpath_fail_next(&lock, SLOWPATH_FAILURE_AFTER_WAITER);
#endif
	worker.lock = &lock;
	worker.ready = &ready;
	worker.first_done = &first_done;
	worker.retry_go = &retry_go;
	worker.done = &done;
	worker.interruptible = true;
	worker.retry = true;
#if !HAVE_SLOWPATH_CONTROLS
	worker.signal = SIGUSR1;
#endif
	task = kthread_run(slowpath_worker_thread, &worker,
			   "mutex-slowpath-failure");
	if (IS_ERR_OR_NULL(task)) {
		task = NULL;
		KUNIT_FAIL(test, "failed to start failure worker");
		goto cleanup;
	}

	if (!slowpath_wait_for(&ready, 1)) {
		KUNIT_FAIL(test, "failure worker did not start");
		goto cleanup;
	}
#if !HAVE_SLOWPATH_CONTROLS
	if (!slowpath_wait_for_waiters(&lock, 1) ||
	    send_sig(SIGUSR1, task, 1)) {
		KUNIT_FAIL(test, "failure worker did not queue");
		goto cleanup;
	}
#endif
	if (!slowpath_wait_for(&first_done, 1)) {
		KUNIT_FAIL(test, "failure worker did not roll back");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.ret, -EINTR);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
	KUNIT_EXPECT_EQ(test, mutex_get_owner(&lock), (unsigned long)current);
#if HAVE_SLOWPATH_CONTROLS
	KUNIT_EXPECT_EQ(test, slowpath_failure_count(), 1U);
	slowpath_stage_present(test, SLOWPATH_STAGE_ERROR_CLEANUP);
#endif

	mutex_unlock(&lock);
	held = false;
	unlocked = true;
	atomic_set(&retry_go, 1);
	if (!slowpath_wait_for(&done, 1)) {
		KUNIT_FAIL(test, "failure worker retry did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.retry_ret, 0);
	KUNIT_EXPECT_PTR_EQ(test, (void *)worker.retry_owner_after,
			    (void *)task);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&lock));

cleanup:
	if (held && !unlocked)
		mutex_unlock(&lock);
	slowpath_stop_tasks(&task, 1);
	mutex_destroy(&lock);
}

static int slowpath_thief_thread(void *data)
{
	struct slowpath_thief *thief = data;
	int i;

	atomic_inc(&thief->ready);
	while (!atomic_read(&thief->go) && !kthread_should_stop())
		cond_resched();

	for (i = 0; i < SLOWPATH_THIEF_RETRY && !kthread_should_stop(); i++) {
		if (mutex_trylock(thief->lock)) {
			atomic_set(&thief->acquired, 1);
			mdelay(20);
			mutex_unlock(thief->lock);
			break;
		}
		usleep_range(10, 20);
	}

	atomic_inc(&thief->done);
	slowpath_idle_until_stopped();
	return 0;
}

static void mutex_slowpath_state_optimistic_handoff(struct kunit *test)
{
	struct slowpath_worker *workers;
	struct slowpath_thief *thieves;
	struct task_struct **worker_tasks;
	struct task_struct **thief_tasks;
	int rounds = num_online_cpus() > 1 && HAVE_SLOWPATH_CONTROLS ?
			     SLOWPATH_ROUNDS :
			     1;
	struct mutex lock; /* Optimistic-wait fixture mutex. */
	int completed = 0;
	int i;

	workers = kunit_kzalloc(test, rounds * sizeof(*workers), GFP_KERNEL);
	thieves = kunit_kzalloc(test, rounds * sizeof(*thieves), GFP_KERNEL);
	worker_tasks =
		kunit_kzalloc(test, rounds * sizeof(*worker_tasks), GFP_KERNEL);
	thief_tasks =
		kunit_kzalloc(test, rounds * sizeof(*thief_tasks), GFP_KERNEL);
	if (!workers || !thieves || !worker_tasks || !thief_tasks) {
		KUNIT_FAIL(test, "optimistic fixture allocation failed");
		return;
	}

	slowpath_reset_controls();
	mutex_init(&lock);
	for (i = 0; i < rounds; i++) {
		atomic_t ready = ATOMIC_INIT(0);
		atomic_t first_done = ATOMIC_INIT(0);
		atomic_t retry_go = ATOMIC_INIT(0);
		atomic_t done = ATOMIC_INIT(0);
		bool held = false;

		workers[i].lock = &lock;
		workers[i].ready = &ready;
		workers[i].first_done = &first_done;
		workers[i].retry_go = &retry_go;
		workers[i].done = &done;
		workers[i].uninterruptible = true;
		thieves[i].lock = &lock;

		mutex_lock(&lock);
		held = true;
		worker_tasks[i] = kthread_run(slowpath_worker_thread,
					      &workers[i],
					      "mutex-optimistic-worker");
		if (IS_ERR_OR_NULL(worker_tasks[i])) {
			worker_tasks[i] = NULL;
			KUNIT_FAIL(test, "failed to start waiter");
			if (held)
				mutex_unlock(&lock);
			break;
		}
		if (!slowpath_wait_for(&ready, 1) ||
		    !slowpath_wait_for_waiters(&lock, 1)) {
			KUNIT_FAIL(test, "optimistic waiter did not queue");
			if (held)
				mutex_unlock(&lock);
			slowpath_stop_tasks(&worker_tasks[i], 1);
			break;
		}

		thief_tasks[i] = kthread_run(slowpath_thief_thread, &thieves[i],
					     "mutex-optimistic-thief");
		if (IS_ERR_OR_NULL(thief_tasks[i])) {
			thief_tasks[i] = NULL;
			KUNIT_FAIL(test, "failed to start optimistic thief");
			if (held)
				mutex_unlock(&lock);
			slowpath_stop_tasks(&worker_tasks[i], 1);
			break;
		}
		if (!slowpath_wait_for(&thieves[i].ready, 1)) {
			KUNIT_FAIL(test, "optimistic thief did not start");
			if (held)
				mutex_unlock(&lock);
			slowpath_stop_tasks(&worker_tasks[i], 1);
			slowpath_stop_tasks(&thief_tasks[i], 1);
			break;
		}

		atomic_set(&thieves[i].go, 1);
		mutex_unlock(&lock);
		held = false;
		if (!slowpath_wait_for(&done, 1) ||
		    !slowpath_wait_for(&thieves[i].done, 1)) {
			KUNIT_FAIL(test, "optimistic pair did not finish");
			slowpath_stop_tasks(&worker_tasks[i], 1);
			slowpath_stop_tasks(&thief_tasks[i], 1);
			break;
		}
		slowpath_stop_tasks(&worker_tasks[i], 1);
		slowpath_stop_tasks(&thief_tasks[i], 1);

		KUNIT_EXPECT_EQ(test, workers[i].ret, 0);
		KUNIT_EXPECT_PTR_EQ(test, (void *)workers[i].owner_after,
				    (void *)worker_tasks[i]);
		KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
		KUNIT_EXPECT_FALSE(test, mutex_is_locked(&lock));
		completed++;
	}

#if HAVE_SLOWPATH_CONTROLS
	if (num_online_cpus() > 1)
		slowpath_stage_present(test, SLOWPATH_STAGE_SPIN_OWNER_WAIT);
#endif
	KUNIT_EXPECT_EQ(test, completed, rounds);
	mutex_destroy(&lock);
}

static int slowpath_ww_worker_thread(void *data)
{
	struct slowpath_ww_worker *worker = data;
	struct ww_acquire_ctx ctx;

	ww_acquire_init(&ctx, worker->class);
	worker->ret = ww_mutex_lock(worker->held_lock, &ctx);
	if (worker->ret)
		goto out;
	atomic_inc(&worker->ready);
	worker->ret = ww_mutex_lock(worker->lock, &ctx);
	if (!worker->ret) {
		ww_mutex_unlock(worker->lock);
		ww_mutex_unlock(worker->held_lock);
	} else {
		ww_mutex_unlock(worker->held_lock);
	}
	atomic_inc(&worker->first_done);
	while (worker->ret && !atomic_read(&worker->retry_go) &&
	       !kthread_should_stop())
		cond_resched();
	if (worker->ret && !kthread_should_stop()) {
		worker->retry_ret = ww_mutex_lock(worker->lock, &ctx);
		if (!worker->retry_ret)
			ww_mutex_unlock(worker->lock);
		atomic_inc(&worker->done);
	}
out:
	ww_acquire_fini(&ctx);
	slowpath_idle_until_stopped();
	return 0;
}

static void mutex_slowpath_state_ww_kill_rollback(struct kunit *test)
{
	struct slowpath_ww_worker *worker;
	struct task_struct *task = NULL;
	struct ww_acquire_ctx ctx;
	struct ww_mutex lock;
	struct ww_mutex held_lock;
	bool ctx_inited = false;
	bool held = false;
	bool unlocked = false;

	worker = kunit_kzalloc(test, sizeof(*worker), GFP_KERNEL);
	if (!worker) {
		KUNIT_FAIL(test, "ww fixture allocation failed");
		return;
	}

	slowpath_reset_controls();
	ww_mutex_init(&held_lock, &slowpath_ww_class);
	ww_mutex_init(&lock, &slowpath_ww_class);
	ww_acquire_init(&ctx, &slowpath_ww_class);
	ctx_inited = true;
	if (ww_mutex_lock(&lock, &ctx)) {
		KUNIT_FAIL(test, "failed to acquire initial ww mutex");
		goto cleanup;
	}
	held = true;
	worker->lock = &lock;
	worker->held_lock = &held_lock;
	worker->class = &slowpath_ww_class;
	task = kthread_run(slowpath_ww_worker_thread, worker,
			   "mutex-slowpath-ww");
	if (IS_ERR_OR_NULL(task)) {
		task = NULL;
		KUNIT_FAIL(test, "failed to start ww worker");
		goto cleanup;
	}
	if (!slowpath_wait_for(&worker->ready, 1) ||
	    !slowpath_wait_for(&worker->first_done, 1)) {
		KUNIT_FAIL(test, "ww worker did not roll back");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker->ret, -EDEADLK);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock.base), 0);
	KUNIT_EXPECT_EQ(test, mutex_get_owner(&lock.base),
			(unsigned long)current);

	ww_mutex_unlock(&lock);
	held = false;
	unlocked = true;
	atomic_set(&worker->retry_go, 1);
	if (!slowpath_wait_for(&worker->done, 1)) {
		KUNIT_FAIL(test, "ww worker retry did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker->retry_ret, 0);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock.base), 0);
	KUNIT_EXPECT_FALSE(test, ww_mutex_is_locked(&lock));

cleanup:
	if (held && !unlocked)
		ww_mutex_unlock(&lock);
	slowpath_stop_tasks(&task, 1);
	if (ctx_inited)
		ww_acquire_fini(&ctx);
	ww_mutex_destroy(&lock);
	ww_mutex_destroy(&held_lock);
}

#ifdef CONFIG_SCHED_PROXY_EXEC
static int slowpath_donor_thread(void *data)
{
	struct slowpath_donor *donor = data;

	raw_spin_lock(&current->blocked_lock);
	__set_task_blocked_on(current, donor->lock);
	raw_spin_unlock(&current->blocked_lock);

	set_current_state(TASK_UNINTERRUPTIBLE);
	atomic_inc(&donor->ready);
	schedule();
	__set_current_state(TASK_RUNNING);

	donor->trylock_ret = mutex_trylock(donor->lock);
	if (donor->trylock_ret)
		mutex_unlock(donor->lock);
	atomic_inc(&donor->done);
	slowpath_idle_until_stopped();
	return 0;
}
#endif

static void mutex_slowpath_state_proxy_donor_handoff(struct kunit *test)
{
	struct slowpath_worker worker = {};
	struct task_struct *worker_task = NULL;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t first_done = ATOMIC_INIT(0);
	atomic_t retry_go = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
#ifdef CONFIG_SCHED_PROXY_EXEC
	struct slowpath_donor donor = {};
	struct task_struct *donor_task = NULL;
#endif
	struct mutex lock; /* Proxy-donor fixture mutex. */
	bool held = false;

	slowpath_reset_controls();
	mutex_init(&lock);
	mutex_lock(&lock);
	held = true;
	worker.lock = &lock;
	worker.ready = &ready;
	worker.first_done = &first_done;
	worker.retry_go = &retry_go;
	worker.done = &done;
	worker.uninterruptible = true;
	worker_task = kthread_run(slowpath_worker_thread, &worker,
				  "mutex-proxy-waiter");
	if (IS_ERR_OR_NULL(worker_task)) {
		worker_task = NULL;
		KUNIT_FAIL(test, "failed to start proxy waiter");
		goto cleanup;
	}
	if (!slowpath_wait_for(&ready, 1) ||
	    !slowpath_wait_for_waiters(&lock, 1)) {
		KUNIT_FAIL(test, "proxy waiter did not queue");
		goto cleanup;
	}

#ifdef CONFIG_SCHED_PROXY_EXEC
	donor.lock = &lock;
	donor_task =
		kthread_run(slowpath_donor_thread, &donor, "mutex-proxy-donor");
	if (IS_ERR_OR_NULL(donor_task)) {
		donor_task = NULL;
		KUNIT_FAIL(test, "failed to start proxy donor");
		goto cleanup;
	}
	if (!slowpath_wait_for(&donor.ready, 1)) {
		KUNIT_FAIL(test, "proxy donor did not block");
		goto cleanup;
	}

	raw_spin_lock(&current->blocked_lock);
	current->blocked_donor = donor_task;
	raw_spin_unlock(&current->blocked_lock);
#endif

	mutex_unlock(&lock);
	held = false;
#ifdef CONFIG_SCHED_PROXY_EXEC
	if (!slowpath_wait_for(&donor.done, 1)) {
		KUNIT_FAIL(test, "proxy donor did not wake");
		goto cleanup;
	}
	KUNIT_EXPECT_EQ(test, donor.trylock_ret, 1);
#if HAVE_SLOWPATH_CONTROLS
	slowpath_stage_present(test, SLOWPATH_STAGE_UNLOCK_DONOR);
#endif
#endif
	if (!slowpath_wait_for(&done, 1)) {
		KUNIT_FAIL(test, "proxy waiter did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, worker.ret, 0);
	KUNIT_EXPECT_PTR_EQ(test, (void *)worker.owner_after,
			    (void *)worker_task);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&lock));

cleanup:
	if (held) {
		raw_spin_lock(&current->blocked_lock);
		current->blocked_donor = NULL;
		raw_spin_unlock(&current->blocked_lock);
		mutex_unlock(&lock);
	}
	slowpath_stop_tasks(&worker_task, 1);
#ifdef CONFIG_SCHED_PROXY_EXEC
	slowpath_stop_tasks(&donor_task, 1);
#endif
	mutex_destroy(&lock);
}

static void mutex_slowpath_state_repeated_reuse(struct kunit *test)
{
	struct slowpath_reuse_round *rounds;
	struct mutex lock; /* Repeated-reuse fixture mutex. */
	int started = 0;
	int i;
#if HAVE_SLOWPATH_CONTROLS
	unsigned int removed;
#endif

	rounds = kunit_kzalloc(test, SLOWPATH_ROUNDS * sizeof(*rounds),
			       GFP_KERNEL);
	if (!rounds) {
		KUNIT_FAIL(test, "reuse fixture allocation failed");
		return;
	}

	slowpath_reset_controls();
	mutex_init(&lock);
	for (i = 0; i < SLOWPATH_ROUNDS; i++) {
		struct slowpath_reuse_round *round = &rounds[i];
		bool held = false;

		atomic_set(&round->ready, 0);
		atomic_set(&round->first_done, 0);
		atomic_set(&round->retry_go, 0);
		atomic_set(&round->done, 0);
		round->worker.lock = &lock;
		round->worker.ready = &round->ready;
		round->worker.first_done = &round->first_done;
		round->worker.retry_go = &round->retry_go;
		round->worker.done = &round->done;
		round->worker.uninterruptible = true;

		mutex_lock(&lock);
		held = true;
		round->task = kthread_run(slowpath_worker_thread,
					  &round->worker,
					  "mutex-slowpath-reuse");
		if (IS_ERR_OR_NULL(round->task)) {
			round->task = NULL;
			KUNIT_FAIL(test, "failed to start reuse worker");
			if (held)
				mutex_unlock(&lock);
			goto cleanup;
		}
		started++;
		if (!slowpath_wait_for(&round->ready, 1) ||
		    !slowpath_wait_for_waiters(&lock, 1)) {
			KUNIT_FAIL(test, "reuse worker did not queue");
			if (held)
				mutex_unlock(&lock);
			goto cleanup;
		}
		mutex_unlock(&lock);
		held = false;
		if (!slowpath_wait_for(&round->done, 1)) {
			KUNIT_FAIL(test, "reuse worker did not finish");
			goto cleanup;
		}
		slowpath_stop_tasks(&round->task, 1);
		round->task = NULL;
		KUNIT_EXPECT_EQ(test, round->worker.ret, 0);
		KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);
		KUNIT_EXPECT_FALSE(test, mutex_is_locked(&lock));
	}

	KUNIT_EXPECT_EQ(test, started, SLOWPATH_ROUNDS);
#if HAVE_SLOWPATH_CONTROLS
	removed = slowpath_stage_count(SLOWPATH_STAGE_REMOVED);
	KUNIT_EXPECT_GE(test, removed, SLOWPATH_ROUNDS);
#endif

cleanup:
	for (i = 0; i < started; i++) {
		if (!IS_ERR_OR_NULL(rounds[i].task))
			kthread_stop(rounds[i].task);
	}
	mutex_destroy(&lock);
}

static int slowpath_contender_thread(void *data)
{
	struct slowpath_contender *contender = data;
	int i;

	atomic_inc(contender->ready);
	while (!atomic_read(contender->start) && !kthread_should_stop())
		cond_resched();
	if (kthread_should_stop())
		return 0;

	for (i = 0; i < SLOWPATH_ITERATIONS; i++) {
		int active;
		int max;

		if (mutex_lock_interruptible(contender->lock)) {
			atomic_inc(contender->errors);
			break;
		}

		active = atomic_inc_return(contender->active);
		max = atomic_read(contender->max_active);
		while (active > max && atomic_cmpxchg(contender->max_active,
						      max, active) != max)
			max = atomic_read(contender->max_active);
		cond_resched();
		atomic_dec(contender->active);
		atomic_inc(contender->operations);
		mutex_unlock(contender->lock);
	}

	atomic_inc(contender->done);
	slowpath_idle_until_stopped();
	return 0;
}

static void mutex_slowpath_state_concurrent_four_workers(struct kunit *test)
{
	struct slowpath_contender *contenders;
	struct task_struct **tasks;
	size_t contenders_size;
	atomic_t ready = ATOMIC_INIT(0);
	atomic_t start = ATOMIC_INIT(0);
	atomic_t done = ATOMIC_INIT(0);
	atomic_t active = ATOMIC_INIT(0);
	atomic_t max_active = ATOMIC_INIT(0);
	atomic_t operations = ATOMIC_INIT(0);
	atomic_t errors = ATOMIC_INIT(0);
	struct mutex lock; /* Four-worker fixture mutex. */
	int started = 0;
	bool held = false;
	int i;

	contenders_size = SLOWPATH_CONTENDERS * sizeof(*contenders);
	contenders = kunit_kzalloc(test, contenders_size, GFP_KERNEL);
	tasks = kunit_kzalloc(test, SLOWPATH_CONTENDERS * sizeof(*tasks),
			      GFP_KERNEL);
	if (!contenders || !tasks) {
		KUNIT_FAIL(test, "concurrency fixture allocation failed");
		return;
	}

	slowpath_reset_controls();
	mutex_init(&lock);
	mutex_lock(&lock);
	held = true;
	for (i = 0; i < SLOWPATH_CONTENDERS; i++) {
		contenders[i].lock = &lock;
		contenders[i].ready = &ready;
		contenders[i].start = &start;
		contenders[i].done = &done;
		contenders[i].active = &active;
		contenders[i].max_active = &max_active;
		contenders[i].operations = &operations;
		contenders[i].errors = &errors;
		tasks[i] = kthread_run(slowpath_contender_thread,
				       &contenders[i],
				       "mutex-slowpath-contend-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			KUNIT_FAIL(test, "failed to start contender");
			goto cleanup;
		}
		started++;
	}
	if (!slowpath_wait_for(&ready, SLOWPATH_CONTENDERS)) {
		KUNIT_FAIL(test, "contenders did not become ready");
		goto cleanup;
	}
	atomic_set(&start, 1);
	if (!slowpath_wait_for_waiters(&lock, SLOWPATH_CONTENDERS)) {
		KUNIT_FAIL(test, "contenders did not all queue");
		goto cleanup;
	}
	mutex_unlock(&lock);
	held = false;
	if (!slowpath_wait_for(&done, SLOWPATH_CONTENDERS)) {
		KUNIT_FAIL(test, "contenders did not finish");
		goto cleanup;
	}

	KUNIT_EXPECT_EQ(test, atomic_read(&errors), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&max_active), 1);
	KUNIT_EXPECT_EQ(test, atomic_read(&active), 0);
	KUNIT_EXPECT_EQ(test, atomic_read(&operations),
			SLOWPATH_CONTENDERS * SLOWPATH_ITERATIONS);
	KUNIT_EXPECT_EQ(test, slowpath_waiter_count(&lock), 0);

cleanup:
	if (held)
		mutex_unlock(&lock);
	slowpath_stop_tasks(tasks, started);
	mutex_destroy(&lock);
}

static struct kunit_case mutex_slowpath_state_test_cases[] = {
	KUNIT_CASE(mutex_slowpath_state_fifo_handoff),
	KUNIT_CASE(mutex_slowpath_state_signal_rollback),
	KUNIT_CASE(mutex_slowpath_state_injected_failure_rollback),
	KUNIT_CASE(mutex_slowpath_state_optimistic_handoff),
	KUNIT_CASE(mutex_slowpath_state_ww_kill_rollback),
	KUNIT_CASE(mutex_slowpath_state_proxy_donor_handoff),
	KUNIT_CASE(mutex_slowpath_state_repeated_reuse),
	KUNIT_CASE(mutex_slowpath_state_concurrent_four_workers),
	{}
};

static struct kunit_suite mutex_slowpath_state_test_suite = {
	.name = "mutex_slowpath_state",
	.test_cases = mutex_slowpath_state_test_cases,
};

kunit_test_suite(mutex_slowpath_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for mutex slow-path state");
MODULE_LICENSE("GPL");
