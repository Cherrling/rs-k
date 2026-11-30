// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/kthread.h>
#include <linux/numa.h>
#include <linux/rcupdate.h>
#include <linux/sched/task.h>
#include <linux/task-fork-control-rust.h>

#define TASK_FORK_CONTROL_TIMEOUT (5 * HZ)
#define TASK_FORK_CONTROL_WORKERS 4

struct task_fork_control_context {
	struct completion started;
	struct completion exited;
	struct completion done;
};

static int task_fork_control_worker(void *data)
{
	struct task_fork_control_context *context = data;

	complete(&context->started);

	while (!kthread_should_stop())
		schedule();

	return 0;
}

static int task_fork_control_thread_worker(void *data)
{
	struct task_fork_control_context *context = data;

	complete(&context->started);
	wait_for_completion(&context->exited);
	kthread_complete_and_exit(&context->done, 0);
}

static unsigned long task_fork_control_wait(struct completion *completion)
{
	return wait_for_completion_timeout(completion,
					   TASK_FORK_CONTROL_TIMEOUT);
}

static void task_fork_control_test_invalid_flags(struct kunit *test)
{
	static const struct {
		u64 flags;
		int exit_signal;
	} cases[] = {
		{ CLONE_NEWNS | CLONE_FS, 0 },
		{ CLONE_NEWUSER | CLONE_FS, 0 },
		{ CLONE_THREAD, 0 },
		{ CLONE_SIGHAND, 0 },
		{ CLONE_PIDFD | CLONE_DETACHED, 0 },
		{ CLONE_AUTOREAP | CLONE_THREAD, 0 },
		{ CLONE_AUTOREAP | CLONE_PARENT, 0 },
		{ CLONE_AUTOREAP, SIGCHLD },
		{ CLONE_NNP | CLONE_THREAD, 0 },
		{ CLONE_PIDFD_AUTOKILL, 0 },
		{ CLONE_PIDFD | CLONE_AUTOREAP | CLONE_THREAD |
			  CLONE_PIDFD_AUTOKILL,
		  0 },
	};
	struct task_struct *task;
	int i;

	for (i = 0; i < ARRAY_SIZE(cases); i++) {
		struct kernel_clone_args args = {
			.flags = cases[i].flags,
			.exit_signal = cases[i].exit_signal,
		};

		task = copy_process(NULL, 0, NUMA_NO_NODE, &args);
		KUNIT_ASSERT_TRUE_MSG(test, IS_ERR(task), "case %d", i);
		KUNIT_EXPECT_EQ_MSG(test, -EINVAL, PTR_ERR(task), "case %d", i);
	}
}

static void task_fork_control_test_success(struct kunit *test)
{
	struct task_fork_control_context context;
	struct task_struct *task;
	unsigned long timeout;
#ifdef CONFIG_RUST_TASK_FORK_CONTROL
	u32 complete_count = rust_task_fork_control_test_complete_count();
	u32 entry_count = rust_task_fork_control_test_entry_count();
#endif

	init_completion(&context.started);
	task = kthread_run(task_fork_control_worker, &context,
			   "task-fork-control-success");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	timeout = task_fork_control_wait(&context.started);
	KUNIT_ASSERT_NE(test, 0, timeout);

	get_task_struct(task);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	rcu_barrier();

#ifdef CONFIG_RUST_TASK_FORK_CONTROL
	KUNIT_EXPECT_GT(test, rust_task_fork_control_test_entry_count(),
			entry_count);
	KUNIT_EXPECT_GT(test, rust_task_fork_control_test_complete_count(),
			complete_count);
#endif
}

static void task_fork_control_test_thread(struct kunit *test)
{
	struct task_fork_control_context context;
	struct kernel_clone_args args = {
		.flags = CLONE_VM | CLONE_FS | CLONE_FILES | CLONE_SIGHAND |
			 CLONE_THREAD | CLONE_UNTRACED,
		.fn = task_fork_control_thread_worker,
		.fn_arg = &context,
		.name = "task-fork-control-thread",
		.kthread = 1,
	};
	pid_t pid;
	unsigned long timeout;

	init_completion(&context.started);
	init_completion(&context.exited);
	init_completion(&context.done);

	pid = kernel_clone(&args);
	KUNIT_ASSERT_GT(test, pid, 0);
	timeout = task_fork_control_wait(&context.started);
	KUNIT_ASSERT_NE(test, 0, timeout);
	complete(&context.exited);
	timeout = task_fork_control_wait(&context.done);
	KUNIT_ASSERT_NE(test, 0, timeout);
	rcu_barrier();
}

static void task_fork_control_test_pidfd_fault(struct kunit *test)
{
	struct task_fork_control_context context = {};
	struct kernel_clone_args args = {
		.flags = CLONE_PIDFD,
		.exit_signal = SIGCHLD,
		.pidfd = (int __user *)1UL,
		.fn = task_fork_control_worker,
		.fn_arg = &context,
		.name = "task-fork-control-pidfd",
		.kthread = 1,
	};
	pid_t pid;
#ifdef CONFIG_RUST_TASK_FORK_CONTROL
	u32 cleanup_count = rust_task_fork_control_test_cleanup_count();
	u32 failure_count = rust_task_fork_control_test_failure_count();
#endif

	pid = kernel_clone(&args);
	KUNIT_EXPECT_EQ(test, -EFAULT, pid);

#ifdef CONFIG_RUST_TASK_FORK_CONTROL
	KUNIT_EXPECT_EQ(test, failure_count + 1,
			rust_task_fork_control_test_failure_count());
	KUNIT_EXPECT_EQ(test, cleanup_count + 1,
			rust_task_fork_control_test_cleanup_count());
#endif
	rcu_barrier();
}

#ifdef CONFIG_RUST_TASK_FORK_CONTROL
static void task_fork_control_test_failures(struct kunit *test)
{
	static const u32 stages[] = {
		RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_TASK,
		RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_CREDENTIALS,
		RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_SCHED,
		RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_SECURITY,
		RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_MM,
		RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_NAMESPACES,
		RUST_TASK_FORK_CONTROL_TEST_FAIL_AFTER_PID,
	};
	u32 cleanup_count = rust_task_fork_control_test_cleanup_count();
	u32 failure_count = rust_task_fork_control_test_failure_count();
	u32 semundo_cleanup_count =
		rust_task_fork_control_test_semundo_cleanup_count();
	int i;

	for (i = 0; i < ARRAY_SIZE(stages); i++) {
		pid_t pid;

		rust_task_fork_control_test_fail_next(stages[i]);
		pid = kernel_thread(task_fork_control_worker, NULL,
				    "task-fork-control-fail", CLONE_FS);
		KUNIT_EXPECT_EQ(test, -EAGAIN, pid);
		KUNIT_EXPECT_EQ(test, failure_count + i + 1,
				rust_task_fork_control_test_failure_count());
		KUNIT_EXPECT_EQ(test, cleanup_count + i + 1,
				rust_task_fork_control_test_cleanup_count());
	}

	KUNIT_EXPECT_EQ(test, semundo_cleanup_count + 3,
			rust_task_fork_control_test_semundo_cleanup_count());
	rust_task_fork_control_test_fail_next(0);
	rcu_barrier();
}
#endif

static void task_fork_control_test_concurrent(struct kunit *test)
{
	struct task_fork_control_context context[TASK_FORK_CONTROL_WORKERS];
	struct task_struct *tasks[TASK_FORK_CONTROL_WORKERS];
#ifdef CONFIG_RUST_TASK_FORK_CONTROL
	u32 complete_count = rust_task_fork_control_test_complete_count();
#endif
	unsigned long timeout;
	int i;

	memset(context, 0, sizeof(context));
	memset(tasks, 0, sizeof(tasks));
	for (i = 0; i < TASK_FORK_CONTROL_WORKERS; i++) {
		init_completion(&context[i].started);
		tasks[i] = kthread_run(task_fork_control_worker, &context[i],
				       "task-fork-control-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}
	for (i = 0; i < TASK_FORK_CONTROL_WORKERS; i++) {
		timeout = task_fork_control_wait(&context[i].started);
		KUNIT_ASSERT_NE(test, 0, timeout);
	}
	for (i = 0; i < TASK_FORK_CONTROL_WORKERS; i++) {
		get_task_struct(tasks[i]);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[i]));
	}
	rcu_barrier();

#ifdef CONFIG_RUST_TASK_FORK_CONTROL
	KUNIT_EXPECT_GE(test, rust_task_fork_control_test_complete_count(),
			complete_count + TASK_FORK_CONTROL_WORKERS);
#endif
}

static struct kunit_case task_fork_control_test_cases[] = {
	KUNIT_CASE(task_fork_control_test_invalid_flags),
	KUNIT_CASE(task_fork_control_test_success),
	KUNIT_CASE(task_fork_control_test_thread),
	KUNIT_CASE(task_fork_control_test_pidfd_fault),
#ifdef CONFIG_RUST_TASK_FORK_CONTROL
	KUNIT_CASE(task_fork_control_test_failures),
#endif
	KUNIT_CASE(task_fork_control_test_concurrent),
	{}
};

static struct kunit_suite task_fork_control_test_suite = {
	.name = "task_fork_control",
	.test_cases = task_fork_control_test_cases,
};

kunit_test_suite(task_fork_control_test_suite);

MODULE_DESCRIPTION("KUnit tests for native task fork control");
MODULE_LICENSE("GPL");
