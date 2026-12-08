// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/kernel-clone-state-rust.h>
#include <linux/kthread.h>
#include <linux/rcupdate.h>
#include <linux/sched/task.h>

#define KERNEL_CLONE_TEST_TIMEOUT (5 * HZ)
#define KERNEL_CLONE_TEST_WORKERS 4

struct kernel_clone_test_context {
	struct completion started;
};

static int kernel_clone_test_worker(void *data)
{
	struct kernel_clone_test_context *context = data;

	complete(&context->started);
	while (!kthread_should_stop())
		schedule();

	return 0;
}

static unsigned long kernel_clone_test_wait(struct completion *completion)
{
	return wait_for_completion_timeout(completion,
					   KERNEL_CLONE_TEST_TIMEOUT);
}

static void kernel_clone_test_clone3_args(struct kunit *test)
{
	struct kernel_clone_args args;
#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	u32 valid_count = rust_kernel_clone_state_test_valid_count();
	u32 invalid_count = rust_kernel_clone_state_test_invalid_count();
#endif

	memset(&args, 0, sizeof(args));
	KUNIT_EXPECT_TRUE(test, clone3_args_valid(&args));

	args.flags = CLONE_NEWTIME;
	KUNIT_EXPECT_TRUE(test, clone3_args_valid(&args));

	args.flags = CLONE_THREAD;
	args.exit_signal = SIGCHLD;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.flags = CLONE_PARENT;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.flags = CLONE_SIGHAND | CLONE_CLEAR_SIGHAND;
	args.exit_signal = 0;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.flags = CLONE_DETACHED;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.flags = SIGCHLD;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.flags = 1ULL << 63;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.flags = 0;
	args.stack_size = 1;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.stack = 1;
	args.stack_size = 0;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.stack = ULONG_MAX - PAGE_SIZE + 1;
	args.stack_size = PAGE_SIZE;
	KUNIT_EXPECT_FALSE(test, clone3_args_valid(&args));

	args.stack = PAGE_SIZE;
	args.stack_size = 1;
	KUNIT_EXPECT_TRUE(test, clone3_args_valid(&args));
#ifdef CONFIG_STACK_GROWSUP
	KUNIT_EXPECT_EQ(test, PAGE_SIZE, args.stack);
#else
	KUNIT_EXPECT_EQ(test, PAGE_SIZE + 1, args.stack);
#endif

#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	KUNIT_EXPECT_GT(test, rust_kernel_clone_state_test_valid_count(),
			valid_count);
	KUNIT_EXPECT_GT(test, rust_kernel_clone_state_test_invalid_count(),
			invalid_count);
#endif
}

static void kernel_clone_test_validation(struct kunit *test)
{
	struct kernel_clone_args args;
	pid_t pid;
#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	u32 failure_count = rust_kernel_clone_state_test_failure_count();
#endif

	memset(&args, 0, sizeof(args));
	args.exit_signal = CSIGNAL + 1;
	pid = kernel_clone(&args);
	KUNIT_EXPECT_EQ(test, -EINVAL, pid);

	memset(&args, 0, sizeof(args));
	args.flags = CLONE_PIDFD | CLONE_PARENT_SETTID;
	args.pidfd = (int __user *)PAGE_SIZE;
	args.parent_tid = args.pidfd;
	pid = kernel_clone(&args);
	KUNIT_EXPECT_EQ(test, -EINVAL, pid);

	memset(&args, 0, sizeof(args));
	args.flags = CLONE_EMPTY_MNTNS | CLONE_FS;
	args.exit_signal = SIGCHLD;
	pid = kernel_clone(&args);
	KUNIT_EXPECT_EQ(test, -EINVAL, pid);
	KUNIT_EXPECT_TRUE(test, args.flags & CLONE_NEWNS);

#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	KUNIT_EXPECT_EQ(test, failure_count + 3,
			rust_kernel_clone_state_test_failure_count());
#endif
}

static void kernel_clone_test_success(struct kunit *test)
{
	struct kernel_clone_test_context context;
	struct task_struct *task;
#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	u32 entry_count = rust_kernel_clone_state_test_count(0);
	u32 complete_count = rust_kernel_clone_state_test_count(10);
	u32 validate = RUST_KERNEL_CLONE_TEST_VALIDATE;
	u32 construct = RUST_KERNEL_CLONE_TEST_CONSTRUCT;
	u32 trace = RUST_KERNEL_CLONE_TEST_TRACE_FORK;
	u32 pid_stage = RUST_KERNEL_CLONE_TEST_PID;
	u32 publish = RUST_KERNEL_CLONE_TEST_PUBLISH;
	u32 count;
#endif
	unsigned long timeout;

	init_completion(&context.started);
	task = kthread_run(kernel_clone_test_worker, &context,
			   "kernel-clone-state-success");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	timeout = kernel_clone_test_wait(&context.started);
	KUNIT_ASSERT_NE(test, 0, timeout);

	get_task_struct(task);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	rcu_barrier();

#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	count = rust_kernel_clone_state_test_count(0);
	KUNIT_EXPECT_GT(test, count, entry_count);
	count = rust_kernel_clone_state_test_count(10);
	KUNIT_EXPECT_GT(test, count, complete_count);
	count = rust_kernel_clone_state_test_count(validate);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_kernel_clone_state_test_count(construct);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_kernel_clone_state_test_count(trace);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_kernel_clone_state_test_count(pid_stage);
	KUNIT_EXPECT_GT(test, count, 0);
	count = rust_kernel_clone_state_test_count(publish);
	KUNIT_EXPECT_GT(test, count, 0);
#endif
}

#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
static void kernel_clone_test_failures(struct kunit *test)
{
	u32 failure_count = rust_kernel_clone_state_test_failure_count();
	u32 validate = RUST_KERNEL_CLONE_TEST_VALIDATE;
	u32 construct = RUST_KERNEL_CLONE_TEST_CONSTRUCT;
	pid_t pid;
	int stage;

	rust_kernel_clone_state_test_fail_next(validate);
	pid = kernel_thread(kernel_clone_test_worker, NULL,
			    "kernel-clone-state-inject-validate", 0);
	KUNIT_EXPECT_EQ(test, -EINVAL, pid);

	rust_kernel_clone_state_test_fail_next(construct);
	pid = kernel_thread(kernel_clone_test_worker, NULL,
			    "kernel-clone-state-inject-construct", 0);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pid);

	for (stage = RUST_KERNEL_CLONE_TEST_TRACE_FORK;
	     stage < RUST_KERNEL_CLONE_TEST_STAGE_COUNT; stage++) {
		int expected = stage == RUST_KERNEL_CLONE_TEST_CONSTRUCT ?
				       -ENOMEM :
				       -EIO;
		int ret;

		rust_kernel_clone_state_test_fail_next(stage);
		if (stage == RUST_KERNEL_CLONE_TEST_VALIDATE)
			expected = -EINVAL;
		ret = rust_kernel_clone_state_test_simulate_failure(stage);
		KUNIT_EXPECT_EQ_MSG(test, expected, ret, "stage %d", stage);
	}

	rust_kernel_clone_state_test_fail_next(0);
	KUNIT_EXPECT_EQ(test,
			failure_count + RUST_KERNEL_CLONE_TEST_STAGE_COUNT - 1,
			rust_kernel_clone_state_test_failure_count());
	rcu_barrier();
}
#endif

static void kernel_clone_test_concurrent(struct kunit *test)
{
	struct kernel_clone_test_context context[KERNEL_CLONE_TEST_WORKERS];
	struct task_struct *tasks[KERNEL_CLONE_TEST_WORKERS];
#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	u32 complete_count = rust_kernel_clone_state_test_count(10);
#endif
	unsigned long timeout;
	int i;

	memset(tasks, 0, sizeof(tasks));
	for (i = 0; i < KERNEL_CLONE_TEST_WORKERS; i++) {
		init_completion(&context[i].started);
		tasks[i] = kthread_run(kernel_clone_test_worker, &context[i],
				       "kernel-clone-state-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}
	for (i = 0; i < KERNEL_CLONE_TEST_WORKERS; i++) {
		timeout = kernel_clone_test_wait(&context[i].started);
		KUNIT_ASSERT_NE(test, 0, timeout);
	}
	for (i = 0; i < KERNEL_CLONE_TEST_WORKERS; i++) {
		get_task_struct(tasks[i]);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[i]));
	}
	rcu_barrier();

#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	KUNIT_EXPECT_GE(test, rust_kernel_clone_state_test_count(10),
			complete_count + KERNEL_CLONE_TEST_WORKERS);
#endif
}

static struct kunit_case kernel_clone_test_cases[] = {
	KUNIT_CASE(kernel_clone_test_clone3_args),
	KUNIT_CASE(kernel_clone_test_validation),
	KUNIT_CASE(kernel_clone_test_success),
#ifdef CONFIG_RUST_KERNEL_CLONE_STATE
	KUNIT_CASE(kernel_clone_test_failures),
#endif
	KUNIT_CASE(kernel_clone_test_concurrent),
	{}
};

static struct kunit_suite kernel_clone_test_suite = {
	.name = "kernel_clone_state",
	.test_cases = kernel_clone_test_cases,
};

kunit_test_suite(kernel_clone_test_suite);

MODULE_DESCRIPTION("KUnit tests for native process clone orchestration");
MODULE_LICENSE("GPL");
