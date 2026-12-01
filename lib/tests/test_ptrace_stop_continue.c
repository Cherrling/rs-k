// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/ptrace-stop-continue-rust.h>
#include <linux/ptrace.h>
#include <linux/sched.h>
#include <linux/sched/jobctl.h>
#include <linux/sched/task.h>
#include <uapi/linux/wait.h>

#define PTRACE_STOP_CONTINUE_WORKERS 4
#define PTRACE_STOP_CONTINUE_TIMEOUT (5 * HZ)

#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
struct ptrace_stop_continue_snapshot {
	u32 attach;
	u32 traceme;
	u32 check_attach;
	u32 freeze;
	u32 unlink;
	u32 stop;
	u32 resume;
	u32 detach;
};

static void
ptrace_stop_continue_snapshot(struct ptrace_stop_continue_snapshot *snapshot)
{
	snapshot->attach = rust_ptrace_stop_continue_test_attach_count();
	snapshot->traceme = rust_ptrace_stop_continue_test_traceme_count();
	snapshot->check_attach =
		rust_ptrace_stop_continue_test_check_attach_count();
	snapshot->freeze = rust_ptrace_stop_continue_test_freeze_count();
	snapshot->unlink = rust_ptrace_stop_continue_test_unlink_count();
	snapshot->stop = rust_ptrace_stop_continue_test_stop_count();
	snapshot->resume = rust_ptrace_stop_continue_test_resume_count();
	snapshot->detach = rust_ptrace_stop_continue_test_detach_count();
}
#endif

struct ptrace_stop_continue_context {
	struct completion started;
	struct completion resume_first;
	struct completion first_returned;
	struct completion resume_second;
	struct completion done;
	struct completion traceme_done;
	struct task_struct *task;
	bool use_traceme;
	int traceme_result;
	int traceme_repeat_result;
	int first_exit_code;
	int second_exit_code;
};

static int ptrace_stop_continue_kthread(void *data)
{
	struct completion *started = data;

	complete(started);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static int ptrace_stop_continue_worker(void *data)
{
	struct ptrace_stop_continue_context *context = data;

	context->task = get_task_struct(current);
	complete(&context->started);
	wait_for_completion(&context->resume_first);
	if (context->use_traceme) {
		context->traceme_result = ptrace_stop_continue_test_traceme();
		context->traceme_repeat_result =
			ptrace_stop_continue_test_traceme();
		complete(&context->traceme_done);
	}
	context->first_exit_code = ptrace_notify(SIGTRAP, 0x101);
	complete(&context->first_returned);
	wait_for_completion(&context->resume_second);
	context->second_exit_code = ptrace_notify(SIGTRAP, 0x202);
	complete(&context->done);
	do_exit(0);
	return 0;
}

static unsigned long
ptrace_stop_continue_wait(struct completion *completion)
{
	return wait_for_completion_timeout(completion,
					   PTRACE_STOP_CONTINUE_TIMEOUT);
}

static bool ptrace_stop_continue_wait_traced(struct task_struct *task)
{
	int round;

	for (round = 0; round < PTRACE_STOP_CONTINUE_TIMEOUT; round++) {
		if (task_is_traced(task))
			return true;
		schedule_timeout_interruptible(1);
	}
	return false;
}

static bool ptrace_stop_continue_reap(pid_t pid)
{
	int round;
	long reaped = 0;

	for (round = 0; round < PTRACE_STOP_CONTINUE_TIMEOUT; round++) {
		reaped = kernel_wait4(pid, NULL, WNOHANG, NULL);
		if (reaped == pid || reaped == -ECHILD)
			return true;
		if (reaped == -EINTR)
			reaped = 0;
		schedule_timeout_interruptible(1);
	}
	return false;
}

static pid_t
ptrace_stop_continue_start(struct ptrace_stop_continue_context *context)
{
	struct kernel_clone_args args = {
		.flags = CLONE_FS | CLONE_FILES | SIGCHLD,
		.fn = ptrace_stop_continue_worker,
		.fn_arg = context,
		.name = "ptrace-stop-continue",
	};

	return kernel_clone(&args);
}

static void
ptrace_stop_continue_test_attach_invalid(struct kunit *test)
{
	struct ptrace_stop_continue_context context = {};
	struct completion kthread_started;
	struct task_struct *kernel_thread;
	pid_t pid;

	init_completion(&context.started);
	init_completion(&context.resume_first);
	init_completion(&context.first_returned);
	init_completion(&context.resume_second);
	init_completion(&context.done);
	init_completion(&context.traceme_done);
	pid = ptrace_stop_continue_start(&context);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL,
			ptrace_stop_continue_wait(&context.started));

	KUNIT_EXPECT_EQ(test, -EIO,
			ptrace_stop_continue_test_attach(context.task,
							 PTRACE_SEIZE, 1, 0));
	KUNIT_EXPECT_EQ(test, -EIO,
			ptrace_stop_continue_test_attach(context.task,
							 PTRACE_SEIZE, 0, ~0UL));

	init_completion(&kthread_started);
	kernel_thread = kthread_run(ptrace_stop_continue_kthread,
				    &kthread_started, "ptrace-stop-kthread");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, kernel_thread);
	KUNIT_ASSERT_NE(test, 0UL,
			ptrace_stop_continue_wait(&kthread_started));
	KUNIT_EXPECT_EQ(test, -EPERM,
			ptrace_stop_continue_test_attach(kernel_thread,
							 PTRACE_SEIZE, 0, 0));
	get_task_struct(kernel_thread);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(kernel_thread));

	complete(&context.resume_first);
	complete(&context.resume_second);
	KUNIT_EXPECT_TRUE(test, ptrace_stop_continue_reap(pid));
	put_task_struct(context.task);
	rcu_barrier();
}

static void
ptrace_stop_continue_test_attach_continue(struct kunit *test)
{
	struct ptrace_stop_continue_context context = {};
#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	struct ptrace_stop_continue_snapshot before;
#endif
	unsigned long timeout;
	pid_t pid;

#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	ptrace_stop_continue_snapshot(&before);
#endif
	init_completion(&context.started);
	init_completion(&context.resume_first);
	init_completion(&context.first_returned);
	init_completion(&context.resume_second);
	init_completion(&context.done);
	init_completion(&context.traceme_done);
	pid = ptrace_stop_continue_start(&context);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL,
			ptrace_stop_continue_wait(&context.started));

	KUNIT_EXPECT_EQ(test, 0,
			ptrace_stop_continue_test_attach(context.task,
							 PTRACE_SEIZE, 0, 0));
	KUNIT_EXPECT_EQ(test, -EPERM,
			ptrace_stop_continue_test_attach(context.task,
							 PTRACE_SEIZE, 0, 0));

	complete(&context.resume_first);
	KUNIT_ASSERT_TRUE(test,
			  ptrace_stop_continue_wait_traced(context.task));
	KUNIT_EXPECT_EQ(test, -EIO,
			ptrace_stop_continue_test_resume(context.task,
							 PTRACE_CONT, 256));
	KUNIT_EXPECT_EQ(test, 0,
			ptrace_stop_continue_test_resume(context.task,
							 PTRACE_CONT, 0));
	timeout = ptrace_stop_continue_wait(&context.first_returned);
	if (!timeout)
		pr_info("ptrace tracee state=%x jobctl=%lx exit_code=%x ptrace=%x\n",
			READ_ONCE(context.task->__state),
			READ_ONCE(context.task->jobctl),
			READ_ONCE(context.task->exit_code),
			READ_ONCE(context.task->ptrace));
	KUNIT_ASSERT_NE(test, 0UL, timeout);
	KUNIT_EXPECT_EQ(test, 0, context.first_exit_code);

	complete(&context.resume_second);
	KUNIT_ASSERT_TRUE(test,
			  ptrace_stop_continue_wait_traced(context.task));
	KUNIT_EXPECT_EQ(test, -EIO,
			ptrace_stop_continue_test_detach(context.task, 256));
	KUNIT_EXPECT_EQ(test, 0,
			ptrace_stop_continue_test_detach(context.task, 0));
	KUNIT_EXPECT_NE(test, 0UL,
			ptrace_stop_continue_wait(&context.done));
	KUNIT_EXPECT_EQ(test, 0, context.second_exit_code);
	KUNIT_EXPECT_TRUE(test, ptrace_stop_continue_reap(pid));
#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	KUNIT_EXPECT_GT(test, rust_ptrace_stop_continue_test_attach_count(),
			before.attach);
	KUNIT_EXPECT_GT(test,
			rust_ptrace_stop_continue_test_check_attach_count(),
			before.check_attach);
	KUNIT_EXPECT_GT(test, rust_ptrace_stop_continue_test_freeze_count(),
			before.freeze);
	KUNIT_EXPECT_GT(test, rust_ptrace_stop_continue_test_unlink_count(),
			before.unlink);
	KUNIT_EXPECT_GT(test, rust_ptrace_stop_continue_test_stop_count(),
			before.stop);
	KUNIT_EXPECT_GT(test, rust_ptrace_stop_continue_test_resume_count(),
			before.resume);
	KUNIT_EXPECT_GT(test, rust_ptrace_stop_continue_test_detach_count(),
			before.detach);
#endif
	put_task_struct(context.task);
	rcu_barrier();
}

static void
ptrace_stop_continue_test_traceme_flow(struct kunit *test)
{
	struct ptrace_stop_continue_context context = {
		.use_traceme = true,
	};
#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	struct ptrace_stop_continue_snapshot before;
#endif
	pid_t pid;

#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	ptrace_stop_continue_snapshot(&before);
#endif
	init_completion(&context.started);
	init_completion(&context.resume_first);
	init_completion(&context.first_returned);
	init_completion(&context.resume_second);
	init_completion(&context.done);
	init_completion(&context.traceme_done);
	pid = ptrace_stop_continue_start(&context);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL,
			ptrace_stop_continue_wait(&context.started));

	complete(&context.resume_first);
	KUNIT_ASSERT_NE(test, 0UL,
			ptrace_stop_continue_wait(&context.traceme_done));
	KUNIT_EXPECT_EQ(test, 0, context.traceme_result);
	KUNIT_EXPECT_EQ(test, -EPERM, context.traceme_repeat_result);
	KUNIT_ASSERT_TRUE(test,
			  ptrace_stop_continue_wait_traced(context.task));
	KUNIT_EXPECT_EQ(test, 0,
			ptrace_stop_continue_test_resume(context.task,
							 PTRACE_CONT, 0));
	KUNIT_ASSERT_NE(test, 0UL,
			ptrace_stop_continue_wait(&context.first_returned));
	complete(&context.resume_second);
	KUNIT_ASSERT_TRUE(test,
			  ptrace_stop_continue_wait_traced(context.task));
	KUNIT_EXPECT_EQ(test, 0,
			ptrace_stop_continue_test_detach(context.task, 0));
	KUNIT_EXPECT_NE(test, 0UL,
			ptrace_stop_continue_wait(&context.done));
	KUNIT_EXPECT_TRUE(test, ptrace_stop_continue_reap(pid));
#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	KUNIT_EXPECT_GE(test, rust_ptrace_stop_continue_test_traceme_count(),
			before.traceme + 2);
#endif
	put_task_struct(context.task);
	rcu_barrier();
}

static void
ptrace_stop_continue_test_concurrent(struct kunit *test)
{
	struct ptrace_stop_continue_context *context;
#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	struct ptrace_stop_continue_snapshot before;
#endif
	pid_t pid[PTRACE_STOP_CONTINUE_WORKERS];
	int i;

	context = kunit_kcalloc(test, PTRACE_STOP_CONTINUE_WORKERS,
			       sizeof(*context), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, context);
#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	ptrace_stop_continue_snapshot(&before);
#endif
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++) {
		memset(&context[i], 0, sizeof(context[i]));
		init_completion(&context[i].started);
		init_completion(&context[i].resume_first);
		init_completion(&context[i].first_returned);
		init_completion(&context[i].resume_second);
		init_completion(&context[i].done);
		init_completion(&context[i].traceme_done);
		pid[i] = ptrace_stop_continue_start(&context[i]);
		KUNIT_ASSERT_GT(test, pid[i], 0);
	}
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_NE(test, 0UL,
				ptrace_stop_continue_wait(&context[i].started));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_EQ(test, 0,
				ptrace_stop_continue_test_attach(
					context[i].task, PTRACE_SEIZE, 0, 0));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		complete(&context[i].resume_first);
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_TRUE(
			test, ptrace_stop_continue_wait_traced(context[i].task));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_EQ(test, 0,
				ptrace_stop_continue_test_resume(
					context[i].task, PTRACE_CONT, 0));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_NE(
			test, 0UL,
			ptrace_stop_continue_wait(&context[i].first_returned));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		complete(&context[i].resume_second);
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_TRUE(
			test, ptrace_stop_continue_wait_traced(context[i].task));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_EQ(test, 0,
				ptrace_stop_continue_test_detach(
					context[i].task, 0));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++)
		KUNIT_ASSERT_NE(
			test, 0UL,
			ptrace_stop_continue_wait(&context[i].done));
	for (i = 0; i < PTRACE_STOP_CONTINUE_WORKERS; i++) {
		KUNIT_EXPECT_EQ(test, 0, context[i].first_exit_code);
		KUNIT_EXPECT_EQ(test, 0, context[i].second_exit_code);
		KUNIT_EXPECT_TRUE(test, ptrace_stop_continue_reap(pid[i]));
		put_task_struct(context[i].task);
	}
#ifdef CONFIG_RUST_PTRACE_STOP_CONTINUE
	KUNIT_EXPECT_GE(test, rust_ptrace_stop_continue_test_attach_count(),
			before.attach + PTRACE_STOP_CONTINUE_WORKERS);
	KUNIT_EXPECT_GE(test, rust_ptrace_stop_continue_test_stop_count(),
			before.stop + 2 * PTRACE_STOP_CONTINUE_WORKERS);
	KUNIT_EXPECT_GE(test, rust_ptrace_stop_continue_test_resume_count(),
			before.resume + PTRACE_STOP_CONTINUE_WORKERS);
	KUNIT_EXPECT_GE(test, rust_ptrace_stop_continue_test_detach_count(),
			before.detach + PTRACE_STOP_CONTINUE_WORKERS);
#endif
	rcu_barrier();
}

static struct kunit_case ptrace_stop_continue_test_cases[] = {
	KUNIT_CASE(ptrace_stop_continue_test_attach_invalid),
	KUNIT_CASE(ptrace_stop_continue_test_attach_continue),
	KUNIT_CASE(ptrace_stop_continue_test_traceme_flow),
	KUNIT_CASE(ptrace_stop_continue_test_concurrent),
	{}
};

static struct kunit_suite ptrace_stop_continue_test_suite = {
	.name = "ptrace_stop_continue",
	.test_cases = ptrace_stop_continue_test_cases,
};

kunit_test_suite(ptrace_stop_continue_test_suite);

MODULE_DESCRIPTION("KUnit tests for native ptrace stop and continue state");
MODULE_LICENSE("GPL");
