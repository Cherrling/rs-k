// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/kthread.h>
#include <linux/sched/signal.h>
#include <linux/signal-task-freezer-rust.h>
#include <linux/signal.h>

#define TASK_FREEZER_WORKERS 4
#define TASK_FREEZER_ITERATIONS 2048
#define TASK_FREEZER_TIMEOUT_MS 5000

struct task_freezer_state {
	sigset_t pending;
	unsigned int flags;
	bool notify_signal;
	bool sigpending;
};

struct task_freezer_worker {
	struct completion done;
	atomic_t errors;
	atomic_t operations;
};

static void task_freezer_snapshot(struct task_freezer_state *state)
{
	state->pending = current->pending.signal;
	state->flags = current->flags;
	state->notify_signal = test_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL);
	state->sigpending = test_tsk_thread_flag(current, TIF_SIGPENDING);
}

static void task_freezer_restore(const struct task_freezer_state *state)
{
	current->pending.signal = state->pending;
	current->flags = state->flags;

	if (state->notify_signal)
		set_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL);
	else
		clear_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL);

	if (state->sigpending)
		set_tsk_thread_flag(current, TIF_SIGPENDING);
	else
		clear_tsk_thread_flag(current, TIF_SIGPENDING);
}

static void task_freezer_clear_current(void)
{
	clear_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL);
	clear_tsk_thread_flag(current, TIF_SIGPENDING);
	current->flags &= ~PF_NO_NOTIFY_SIGNAL;
	sigemptyset(&current->pending.signal);
}

static void task_freezer_test_notify_signal(struct kunit *test)
{
	struct task_freezer_state saved;

	task_freezer_snapshot(&saved);
	task_freezer_clear_current();

	KUNIT_EXPECT_FALSE(test,
			   test_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL));
	set_notify_signal(current);
	KUNIT_EXPECT_TRUE(test,
			  test_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL));
	KUNIT_EXPECT_EQ(test, 1, signal_pending(current));

	set_notify_signal(current);
	KUNIT_EXPECT_TRUE(test,
			  test_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL));
	clear_notify_signal();
	KUNIT_EXPECT_FALSE(test,
			   test_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL));

	KUNIT_EXPECT_TRUE(test, __set_notify_signal(current));
	KUNIT_EXPECT_FALSE(test, __set_notify_signal(current));
	clear_notify_signal();

	task_freezer_restore(&saved);
}

static void task_freezer_test_pending_filter(struct kunit *test)
{
	struct task_freezer_state saved;

	task_freezer_snapshot(&saved);
	task_freezer_clear_current();

	KUNIT_EXPECT_EQ(test, 0, task_sigpending(current));
	KUNIT_EXPECT_EQ(test, 0, signal_pending(current));

	set_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, 1, task_sigpending(current));
	KUNIT_EXPECT_EQ(test, 1, signal_pending(current));

	clear_tsk_thread_flag(current, TIF_SIGPENDING);
	set_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL);
	KUNIT_EXPECT_EQ(test, 0, task_sigpending(current));
	KUNIT_EXPECT_EQ(test, 1, signal_pending(current));

	current->flags |= PF_NO_NOTIFY_SIGNAL;
	KUNIT_EXPECT_EQ(test, 0, signal_pending(current));

	set_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, 1, signal_pending(current));

	task_freezer_restore(&saved);
}

static void task_freezer_test_fatal_state(struct kunit *test)
{
	struct task_freezer_state saved;

	task_freezer_snapshot(&saved);
	task_freezer_clear_current();

	KUNIT_EXPECT_EQ(test, 0, __fatal_signal_pending(current));
	KUNIT_EXPECT_EQ(test, 0, fatal_signal_pending(current));

	sigaddset(&current->pending.signal, SIGKILL);
	KUNIT_EXPECT_EQ(test, 1, __fatal_signal_pending(current));
	KUNIT_EXPECT_EQ(test, 0, fatal_signal_pending(current));

	set_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, 1, fatal_signal_pending(current));

	task_freezer_restore(&saved);
}

static void task_freezer_test_pending_state(struct kunit *test)
{
	struct task_freezer_state saved;

	task_freezer_snapshot(&saved);
	task_freezer_clear_current();

	KUNIT_EXPECT_EQ(test, 0,
			signal_pending_state(TASK_UNINTERRUPTIBLE, current));
	KUNIT_EXPECT_EQ(test, 0,
			signal_pending_state(TASK_INTERRUPTIBLE, current));

	set_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, 1,
			signal_pending_state(TASK_INTERRUPTIBLE, current));
	KUNIT_EXPECT_EQ(test, 1,
			signal_pending_state(TASK_INTERRUPTIBLE | TASK_WAKEKILL,
					     current));

	clear_tsk_thread_flag(current, TIF_SIGPENDING);
	sigaddset(&current->pending.signal, SIGKILL);
	KUNIT_EXPECT_EQ(test, 0, signal_pending_state(TASK_WAKEKILL, current));
	set_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, 1, signal_pending_state(TASK_WAKEKILL, current));
	KUNIT_EXPECT_EQ(test, 1,
			signal_pending_state(
				TASK_UNINTERRUPTIBLE | TASK_WAKEKILL, current));

	task_freezer_restore(&saved);
}

#ifdef CONFIG_RUST_SIGNAL_TASK_FREEZER_STATE
static void task_freezer_test_failure_recovery(struct kunit *test)
{
	struct task_freezer_state saved;
	const unsigned int stage =
		RUST_SIGNAL_TASK_FREEZER_TEST_FAIL_PENDING_STATE;

	task_freezer_snapshot(&saved);
	task_freezer_clear_current();
	set_tsk_thread_flag(current, TIF_SIGPENDING);

	rust_signal_task_freezer_test_reset();
	rust_signal_task_freezer_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, 0,
			signal_pending_state(TASK_INTERRUPTIBLE, current));
	KUNIT_ASSERT_EQ(test, 1, rust_signal_task_freezer_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			signal_pending_state(TASK_INTERRUPTIBLE, current));

	rust_signal_task_freezer_test_reset();
	task_freezer_restore(&saved);
}
#endif

static int task_freezer_worker(void *data)
{
	struct task_freezer_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < TASK_FREEZER_ITERATIONS; iteration++) {
		task_freezer_clear_current();
		set_tsk_thread_flag(current, TIF_NOTIFY_SIGNAL);
		if (task_sigpending(current) || !signal_pending(current))
			atomic_inc(&worker->errors);

		clear_notify_signal();
		set_tsk_thread_flag(current, TIF_SIGPENDING);
		if (!task_sigpending(current) || !signal_pending(current))
			atomic_inc(&worker->errors);

		sigaddset(&current->pending.signal, SIGKILL);
		if (!__fatal_signal_pending(current) ||
		    !fatal_signal_pending(current) ||
		    !signal_pending_state(TASK_WAKEKILL, current))
			atomic_inc(&worker->errors);

		atomic_inc(&worker->operations);
	}

	complete(&worker->done);
	return 0;
}

static void task_freezer_test_concurrent(struct kunit *test)
{
	struct task_freezer_worker workers[TASK_FREEZER_WORKERS];
	struct task_struct *tasks[TASK_FREEZER_WORKERS];
	struct completion *done;
	unsigned long timeout = msecs_to_jiffies(TASK_FREEZER_TIMEOUT_MS);
	unsigned int operations = 0;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test,
			   "signal task state stress needs two online CPUs");

	for (index = 0; index < TASK_FREEZER_WORKERS; index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		atomic_set(&workers[index].operations, 0);
		tasks[index] = kthread_run(task_freezer_worker, &workers[index],
					   "task-freezer-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < TASK_FREEZER_WORKERS; index++) {
		done = &workers[index].done;
		if (!wait_for_completion_timeout(done, timeout))
			timed_out = true;
	}

	for (index = 0; index < TASK_FREEZER_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		operations += atomic_read(&workers[index].operations);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, TASK_FREEZER_WORKERS * TASK_FREEZER_ITERATIONS,
			operations);
}

static struct kunit_case signal_task_freezer_state_test_cases[] = {
	KUNIT_CASE(task_freezer_test_notify_signal),
	KUNIT_CASE(task_freezer_test_pending_filter),
	KUNIT_CASE(task_freezer_test_fatal_state),
	KUNIT_CASE(task_freezer_test_pending_state),
#ifdef CONFIG_RUST_SIGNAL_TASK_FREEZER_STATE
	KUNIT_CASE(task_freezer_test_failure_recovery),
#endif
	KUNIT_CASE(task_freezer_test_concurrent),
	{}
};

static struct kunit_suite signal_task_freezer_state_test_suite = {
	.name = "signal_task_freezer_state",
	.test_cases = signal_task_freezer_state_test_cases,
};

kunit_test_suite(signal_task_freezer_state_test_suite);
