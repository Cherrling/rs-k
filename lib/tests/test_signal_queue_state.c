// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/processor.h>
#include <linux/sched.h>
#include <linux/signal-queue-state-rust.h>
#include <linux/signal.h>

#define SIGNAL_QUEUE_WORKERS 4
#define SIGNAL_QUEUE_ITERATIONS 2048
#define SIGNAL_QUEUE_TIMEOUT_MS 5000

struct signal_queue_worker {
	struct completion done;
	atomic_t errors;
	atomic_t operations;
	unsigned int index;
};

static void signal_queue_test_empty_and_fill(struct kunit *test)
{
	sigset_t set;
	int sig;

	memset(&set, 0xa5, sizeof(set));
	sigemptyset(&set);
	KUNIT_EXPECT_EQ(test, 1, sigisemptyset(&set));
	for (sig = 1; sig <= _NSIG; sig++)
		KUNIT_EXPECT_EQ(test, 0, sigismember(&set, sig));

	sigfillset(&set);
	KUNIT_EXPECT_EQ(test, 0, sigisemptyset(&set));
	for (sig = 1; sig <= _NSIG; sig++)
		KUNIT_EXPECT_EQ(test, 1, sigismember(&set, sig));
}

static void signal_queue_test_all_signals(struct kunit *test)
{
	sigset_t set;
	int sig;

	for (sig = 1; sig <= _NSIG; sig++) {
		sigemptyset(&set);
		sigaddset(&set, sig);
		KUNIT_EXPECT_EQ(test, 1, sigismember(&set, sig));
		KUNIT_EXPECT_EQ(test, 0, sigisemptyset(&set));
		sigdelset(&set, sig);
		KUNIT_EXPECT_EQ(test, 0, sigismember(&set, sig));
		KUNIT_EXPECT_EQ(test, 1, sigisemptyset(&set));
	}

	sigfillset(&set);
	for (sig = 1; sig <= _NSIG; sig++)
		sigdelset(&set, sig);
	KUNIT_EXPECT_EQ(test, 1, sigisemptyset(&set));
}

static void signal_queue_test_pending_lifecycle(struct kunit *test)
{
	struct sigpending pending;

	memset(&pending, 0xa5, sizeof(pending));
	init_sigpending(&pending);
	KUNIT_EXPECT_EQ(test, 1, sigisemptyset(&pending.signal));
	KUNIT_EXPECT_TRUE(test, list_empty(&pending.list));
	KUNIT_EXPECT_PTR_EQ(test, &pending.list, pending.list.next);
	KUNIT_EXPECT_PTR_EQ(test, &pending.list, pending.list.prev);

	sigaddset(&pending.signal, SIGUSR1);
	init_sigpending(&pending);
	KUNIT_EXPECT_EQ(test, 1, sigisemptyset(&pending.signal));
}

static void signal_queue_test_valid_signal(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 1, valid_signal(0));
	KUNIT_EXPECT_EQ(test, 1, valid_signal(1));
	KUNIT_EXPECT_EQ(test, 1, valid_signal(_NSIG));
	KUNIT_EXPECT_EQ(test, 0, valid_signal(_NSIG + 1UL));
	KUNIT_EXPECT_EQ(test, 0, valid_signal(~0UL));
}

#ifdef CONFIG_RUST_SIGNAL_QUEUE_STATE
static void signal_queue_test_failure_recovery(struct kunit *test)
{
	struct sigpending pending;
	struct list_head stale;
	const unsigned int stage = RUST_SIGNAL_QUEUE_TEST_FAIL_INIT_PENDING;

	INIT_LIST_HEAD(&stale);
	sigfillset(&pending.signal);
	INIT_LIST_HEAD(&pending.list);
	list_add(&stale, &pending.list);

	rust_signal_queue_state_test_reset();
	rust_signal_queue_state_test_fail_next(stage);
	init_sigpending(&pending);
	KUNIT_EXPECT_EQ(test, 1, sigisemptyset(&pending.signal));
	KUNIT_EXPECT_FALSE(test, list_empty(&pending.list));
	KUNIT_ASSERT_EQ(test, 1, rust_signal_queue_state_test_failure_count());

	list_del_init(&stale);
	rust_signal_queue_state_test_reset();
	init_sigpending(&pending);
	KUNIT_EXPECT_EQ(test, 1, sigisemptyset(&pending.signal));
	KUNIT_EXPECT_TRUE(test, list_empty(&pending.list));
}
#endif

static int signal_queue_worker(void *data)
{
	struct signal_queue_worker *worker = data;
	sigset_t set;
	unsigned int iteration;

	for (iteration = 0; iteration < SIGNAL_QUEUE_ITERATIONS; iteration++) {
		int sig = 1 + ((iteration + worker->index) % _NSIG);

		sigemptyset(&set);
		sigaddset(&set, sig);
		if (!sigismember(&set, sig) || sigisemptyset(&set))
			atomic_inc(&worker->errors);
		sigdelset(&set, sig);
		if (sigismember(&set, sig) || !sigisemptyset(&set))
			atomic_inc(&worker->errors);
		if (!valid_signal(sig) || valid_signal(_NSIG + 1UL))
			atomic_inc(&worker->errors);

		atomic_inc(&worker->operations);
	}

	complete(&worker->done);
	return 0;
}

static void signal_queue_test_concurrent(struct kunit *test)
{
	struct signal_queue_worker workers[SIGNAL_QUEUE_WORKERS];
	struct task_struct *tasks[SIGNAL_QUEUE_WORKERS];
	struct completion *done;
	unsigned long timeout = msecs_to_jiffies(SIGNAL_QUEUE_TIMEOUT_MS);
	unsigned int operations = 0;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test, "signal-set stress needs two online CPUs");

	for (index = 0; index < SIGNAL_QUEUE_WORKERS; index++) {
		workers[index].index = index;
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		atomic_set(&workers[index].operations, 0);
		tasks[index] = kthread_run(signal_queue_worker, &workers[index],
					   "signal-queue-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < SIGNAL_QUEUE_WORKERS; index++) {
		done = &workers[index].done;
		if (!wait_for_completion_timeout(done, timeout))
			timed_out = true;
	}

	for (index = 0; index < SIGNAL_QUEUE_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		operations += atomic_read(&workers[index].operations);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, SIGNAL_QUEUE_WORKERS * SIGNAL_QUEUE_ITERATIONS,
			operations);
}

static struct kunit_case signal_queue_state_test_cases[] = {
	KUNIT_CASE(signal_queue_test_empty_and_fill),
	KUNIT_CASE(signal_queue_test_all_signals),
	KUNIT_CASE(signal_queue_test_pending_lifecycle),
	KUNIT_CASE(signal_queue_test_valid_signal),
#ifdef CONFIG_RUST_SIGNAL_QUEUE_STATE
	KUNIT_CASE(signal_queue_test_failure_recovery),
#endif
	KUNIT_CASE(signal_queue_test_concurrent),
	{}
};

static struct kunit_suite signal_queue_state_test_suite = {
	.name = "signal_queue_state",
	.test_cases = signal_queue_state_test_cases,
};

kunit_test_suite(signal_queue_state_test_suite);
