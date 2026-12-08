// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/sched/task.h>
#include <linux/signal.h>
#include <linux/wait-child-state-rust.h>

#include <uapi/linux/wait.h>

#include "../../kernel/exit.h"

#define WAIT_CHILD_TEST_WORKERS 4
#define WAIT_CHILD_TEST_TIMEOUT (5 * HZ)
#define WAIT_CHILD_TEST_EXIT_STATUS 0x2a
#define WAIT_CHILD_TEST_EXIT_CODE (WAIT_CHILD_TEST_EXIT_STATUS << 8)
#define WAIT_CHILD_TEST_WORKER_EXIT_STATUS 0x37
#define WAIT_CHILD_TEST_WORKER_EXIT_CODE \
	(WAIT_CHILD_TEST_WORKER_EXIT_STATUS << 8)

struct wait_child_worker {
	pid_t child;
	int retval;
	int status;
};

#ifdef CONFIG_RUST_WAIT_CHILD_STATE
static u32 wait_child_test_count(u32 stage)
{
	return rust_wait_child_state_test_count(stage);
}
#endif

static int wait_child_exit(void *data)
{
	struct completion *gate = data;

	if (gate)
		wait_for_completion(gate);

	do_exit(WAIT_CHILD_TEST_EXIT_CODE);
	return 0;
}

static pid_t wait_child_start(struct completion *gate)
{
	kernel_sigaction(SIGCHLD, SIG_DFL);
	return user_mode_thread(wait_child_exit, gate, SIGCHLD);
}

static void wait_child_test_prepare(struct kunit *test)
{
	struct waitid_info info = {};
	struct wait_opts wo = {};

	KUNIT_EXPECT_EQ(test, -EINVAL,
			kernel_waitid_prepare(&wo, P_ALL, 0, &info, 0, NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			kernel_waitid_prepare(&wo, P_ALL, 0, &info,
					      WEXITED | 0x1000, NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			kernel_waitid_prepare(&wo, P_PID, 0, &info, WEXITED,
					      NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			kernel_waitid_prepare(&wo, P_PGID, -1, &info, WEXITED,
					      NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			kernel_waitid_prepare(&wo, P_PIDFD, -1, &info, WEXITED,
					      NULL));

	KUNIT_EXPECT_EQ(test, 0,
			kernel_waitid_prepare(&wo, P_PGID, 0, &info, WEXITED,
					      NULL));
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, wo.wo_pid);
	put_pid(wo.wo_pid);
}

static void wait_child_test_wait4(struct kunit *test)
{
	struct completion gate;
	pid_t pid;
	long retval;
#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	u32 queue, search, zombie, complete_count;
#endif

	init_completion(&gate);
#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	rust_wait_child_state_test_reset();
#endif
	pid = wait_child_start(&gate);
	KUNIT_ASSERT_GT(test, pid, 0);

	retval = kernel_wait4(pid, NULL, WNOHANG, NULL);
	KUNIT_EXPECT_EQ(test, 0, retval);

	complete(&gate);
	retval = kernel_wait4(pid, NULL, 0, NULL);
	KUNIT_EXPECT_EQ(test, pid, retval);

#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	queue = wait_child_test_count(RUST_WAIT_CHILD_TEST_QUEUE);
	search = wait_child_test_count(RUST_WAIT_CHILD_TEST_SEARCH);
	zombie = wait_child_test_count(RUST_WAIT_CHILD_TEST_ZOMBIE);
	complete_count = wait_child_test_count(RUST_WAIT_CHILD_TEST_COMPLETE);

	KUNIT_EXPECT_GE(test, queue, 2);
	KUNIT_EXPECT_GE(test, search, 2);
	KUNIT_EXPECT_GE(test, zombie, 1);
	KUNIT_EXPECT_EQ(test, 2, complete_count);
#endif
}

static void wait_child_test_kernel_wait(struct kunit *test)
{
	pid_t pid;
	int status = -1;

	pid = wait_child_start(NULL);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_EXPECT_EQ(test, pid, kernel_wait(pid, &status));
	KUNIT_EXPECT_EQ(test, WAIT_CHILD_TEST_EXIT_CODE, status);
}

#ifdef CONFIG_RUST_WAIT_CHILD_STATE
static void wait_child_test_waitid(struct kunit *test)
{
	struct completion gate;
	struct waitid_info info = {};
	pid_t pid;

	init_completion(&gate);
	pid = wait_child_start(&gate);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_EXPECT_EQ(test, 0,
			kernel_waitid(P_PID, pid, &info, WEXITED | WNOHANG,
				      NULL));

	complete(&gate);
	KUNIT_EXPECT_EQ(test, pid,
			kernel_waitid(P_PID, pid, &info, WEXITED, NULL));
	KUNIT_EXPECT_EQ(test, CLD_EXITED, info.cause);
	KUNIT_EXPECT_EQ(test, WAIT_CHILD_TEST_EXIT_STATUS, info.status);
	KUNIT_EXPECT_EQ(test, pid, info.pid);
}

static void wait_child_test_failure(struct kunit *test)
{
	unsigned int stage;
	long retval;
#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	u32 wait, queue;
#endif

	for (stage = 0; stage < RUST_WAIT_CHILD_TEST_STAGE_COUNT; stage++) {
		u32 failures;
		int expected;

		rust_wait_child_state_test_reset();
		rust_wait_child_state_test_fail_next(stage);
		failures = rust_wait_child_state_test_failure_count();
		retval = rust_wait_child_state_test_simulate_failure(stage);
		expected =
			stage == RUST_WAIT_CHILD_TEST_SEARCH ||
					stage == RUST_WAIT_CHILD_TEST_ZOMBIE ||
					stage == RUST_WAIT_CHILD_TEST_STOPPED ||
					stage ==
						RUST_WAIT_CHILD_TEST_CONTINUED ?
				-EIO :
				-ENOMEM;

		KUNIT_EXPECT_EQ_MSG(test, expected, retval, "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_wait_child_state_test_failure_count(),
				    failures, "stage %u", stage);
	}

	rust_wait_child_state_test_reset();
	rust_wait_child_state_test_fail_next(RUST_WAIT_CHILD_TEST_WAIT);
	KUNIT_EXPECT_EQ(test, -ENOMEM, kernel_wait4(-1, NULL, WNOHANG, NULL));
	wait = wait_child_test_count(RUST_WAIT_CHILD_TEST_WAIT);
	KUNIT_EXPECT_EQ(test, 1, wait);

	rust_wait_child_state_test_reset();
	rust_wait_child_state_test_fail_next(RUST_WAIT_CHILD_TEST_QUEUE);
	KUNIT_EXPECT_EQ(test, -ENOMEM, kernel_wait4(-1, NULL, WNOHANG, NULL));
	queue = wait_child_test_count(RUST_WAIT_CHILD_TEST_QUEUE);
	KUNIT_EXPECT_EQ(test, 1, queue);
}
#endif

static int wait_child_worker_exec(void *data)
{
	struct wait_child_worker *worker = data;

	worker->child = wait_child_start(NULL);
	if (worker->child < 0) {
		worker->retval = worker->child;
		do_exit(0);
	}

	worker->retval = kernel_wait(worker->child, &worker->status);
	do_exit(WAIT_CHILD_TEST_WORKER_EXIT_CODE);
	return 0;
}

static void wait_child_test_concurrent(struct kunit *test)
{
	struct wait_child_worker workers[WAIT_CHILD_TEST_WORKERS] = {};
	pid_t pids[WAIT_CHILD_TEST_WORKERS];
	int status;
	int index;
#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	u32 complete_count;
#endif

#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	rust_wait_child_state_test_reset();
#endif
	for (index = 0; index < WAIT_CHILD_TEST_WORKERS; index++) {
		kernel_sigaction(SIGCHLD, SIG_DFL);
		pids[index] = user_mode_thread(wait_child_worker_exec,
					       &workers[index], SIGCHLD);
		KUNIT_ASSERT_GT(test, pids[index], 0);
	}

	for (index = 0; index < WAIT_CHILD_TEST_WORKERS; index++) {
		status = -1;
		KUNIT_EXPECT_EQ(test, pids[index],
				kernel_wait(pids[index], &status));
		KUNIT_EXPECT_GT(test, workers[index].child, 0);
		KUNIT_EXPECT_EQ(test, workers[index].child,
				workers[index].retval);
		KUNIT_EXPECT_EQ(test, WAIT_CHILD_TEST_EXIT_CODE,
				workers[index].status);
		KUNIT_EXPECT_EQ(test, WAIT_CHILD_TEST_WORKER_EXIT_CODE, status);
	}

#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	complete_count = wait_child_test_count(RUST_WAIT_CHILD_TEST_COMPLETE);

	KUNIT_EXPECT_GE(test, complete_count, WAIT_CHILD_TEST_WORKERS);
#endif
}

static struct kunit_case wait_child_test_cases[] = {
	KUNIT_CASE(wait_child_test_prepare),
	KUNIT_CASE(wait_child_test_wait4),
	KUNIT_CASE(wait_child_test_kernel_wait),
#ifdef CONFIG_RUST_WAIT_CHILD_STATE
	KUNIT_CASE(wait_child_test_waitid),
	KUNIT_CASE(wait_child_test_failure),
#endif
	KUNIT_CASE(wait_child_test_concurrent),
	{}
};

static struct kunit_suite wait_child_test_suite = {
	.name = "wait_child_state",
	.test_cases = wait_child_test_cases,
};

kunit_test_suite(wait_child_test_suite);

MODULE_DESCRIPTION("KUnit tests for native child wait and reap state");
MODULE_LICENSE("GPL");
