// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/ptrace-stop-continue-rust.h>
#include <linux/ptrace.h>
#include <linux/sched.h>
#include <linux/sched/jobctl.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/signal-delivery-rust.h>
#include <linux/signal.h>
#include <linux/wait.h>
#include <uapi/linux/wait.h>

#define SIGNAL_DELIVERY_TEST_TIMEOUT (5 * HZ)
#define SIGNAL_DELIVERY_TEST_WORKERS 4

enum signal_delivery_test_mode {
	SIGNAL_DELIVERY_EMPTY,
	SIGNAL_DELIVERY_IGNORE,
	SIGNAL_DELIVERY_HANDLER,
	SIGNAL_DELIVERY_DEFAULT_IGNORE,
	SIGNAL_DELIVERY_BLOCKED,
	SIGNAL_DELIVERY_GROUP_STOP,
	SIGNAL_DELIVERY_PTRACE,
	SIGNAL_DELIVERY_FATAL,
};

struct signal_delivery_test_context {
	struct completion started;
	struct completion go;
	struct completion prepared;
	struct completion done;
	struct task_struct *task;
	enum signal_delivery_test_mode mode;
	struct ksignal ksig;
	struct k_sigaction saved_action;
	struct k_sigaction after_action;
	bool result;
	bool pending_after;
	bool group_terminal_before;
	bool group_exec_before;
	unsigned int group_flags_before;
	int send_result;
};

static void signal_delivery_test_handler(int sig)
{
}

static bool signal_delivery_test_is_pending(int sig)
{
	bool pending;

	spin_lock_irq(&current->sighand->siglock);
	pending = sigismember(&current->pending.signal, sig);
	spin_unlock_irq(&current->sighand->siglock);
	return pending;
}

static void signal_delivery_test_cleanup(void)
{
	flush_signals(current);
	signal_delivery_test_set_blocked(SIGUSR1, false);
	signal_delivery_test_set_blocked(SIGCHLD, false);
}

static int signal_delivery_test_worker(void *data)
{
	struct signal_delivery_test_context *context = data;
	int sig = 0;

	context->task = get_task_struct(current);
	complete(&context->started);
	wait_for_completion(&context->go);

	clear_siginfo(&context->ksig.info);
	context->ksig.sig = 0;

	switch (context->mode) {
	case SIGNAL_DELIVERY_EMPTY:
		break;
	case SIGNAL_DELIVERY_IGNORE:
		sig = SIGUSR1;
		signal_delivery_test_save_action(sig, &context->saved_action);
		signal_delivery_test_set_action(sig, SIG_IGN, 0);
		signal_delivery_test_set_blocked(sig, true);
		context->send_result = signal_delivery_test_send(sig);
		signal_delivery_test_set_blocked(sig, false);
		break;
	case SIGNAL_DELIVERY_HANDLER:
	case SIGNAL_DELIVERY_PTRACE:
		sig = SIGUSR1;
		signal_delivery_test_save_action(sig, &context->saved_action);
		signal_delivery_test_set_action(sig,
						signal_delivery_test_handler,
						SA_ONESHOT);
		signal_delivery_test_set_blocked(sig, true);
		context->send_result = signal_delivery_test_send(sig);
		signal_delivery_test_set_blocked(sig, false);
		break;
	case SIGNAL_DELIVERY_DEFAULT_IGNORE:
		sig = SIGCHLD;
		signal_delivery_test_save_action(sig, &context->saved_action);
		signal_delivery_test_set_action(sig, SIG_DFL, 0);
		signal_delivery_test_set_blocked(sig, true);
		context->send_result = signal_delivery_test_send(sig);
		signal_delivery_test_set_blocked(sig, false);
		break;
	case SIGNAL_DELIVERY_BLOCKED:
		sig = SIGUSR1;
		signal_delivery_test_save_action(sig, &context->saved_action);
		signal_delivery_test_set_action(sig,
						signal_delivery_test_handler,
						0);
		signal_delivery_test_set_blocked(sig, true);
		context->send_result = signal_delivery_test_send(sig);
		break;
	case SIGNAL_DELIVERY_GROUP_STOP:
		sig = SIGSTOP;
		signal_delivery_test_save_action(sig, &context->saved_action);
		signal_delivery_test_set_action(sig, SIG_DFL, 0);
		context->send_result = signal_delivery_test_send(sig);
		break;
	case SIGNAL_DELIVERY_FATAL:
		sig = SIGKILL;
		context->send_result =
			signal_delivery_test_set_group_exit(sig);
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
		context->group_terminal_before =
			rust_helper_signal_delivery_group_terminal();
#else
		context->group_terminal_before = true;
#endif
		context->group_flags_before = current->signal->flags;
		context->group_exec_before = current->signal->group_exec_task;
		break;
	}

	complete(&context->prepared);
	context->result = get_signal(&context->ksig);

	if (context->mode == SIGNAL_DELIVERY_HANDLER ||
	    context->mode == SIGNAL_DELIVERY_PTRACE)
		signal_delivery_test_save_action(sig, &context->after_action);
	if (context->mode == SIGNAL_DELIVERY_BLOCKED)
		context->pending_after = signal_delivery_test_is_pending(sig);

	if (context->mode != SIGNAL_DELIVERY_EMPTY &&
	    context->mode != SIGNAL_DELIVERY_FATAL)
		signal_delivery_test_restore_action(sig, &context->saved_action);

	signal_delivery_test_cleanup();
	complete(&context->done);
	do_exit(0);
	return 0;
}

static pid_t signal_delivery_test_start(struct signal_delivery_test_context *context,
					enum signal_delivery_test_mode mode)
{
	struct kernel_clone_args args = {
		.flags = CLONE_FS | CLONE_FILES | SIGCHLD,
		.fn = signal_delivery_test_worker,
		.fn_arg = context,
		.name = "signal-delivery",
	};

	context->mode = mode;
	init_completion(&context->started);
	init_completion(&context->go);
	init_completion(&context->prepared);
	init_completion(&context->done);
	return kernel_clone(&args);
}

static unsigned long
signal_delivery_test_wait(struct completion *completion)
{
	return wait_for_completion_timeout(completion,
					   SIGNAL_DELIVERY_TEST_TIMEOUT);
}

static bool signal_delivery_test_wait_task(struct task_struct *task,
					   bool stopped, bool traced)
{
	int round;

	for (round = 0; round < SIGNAL_DELIVERY_TEST_TIMEOUT; round++) {
		if (stopped && task_is_stopped(task))
			return true;
		if (traced && task_is_traced(task))
			return true;
		schedule_timeout_interruptible(1);
	}
	return false;
}

static bool signal_delivery_test_wait_exit(struct task_struct *task)
{
	int round;

	for (round = 0; round < SIGNAL_DELIVERY_TEST_TIMEOUT; round++) {
		if (READ_ONCE(task->exit_state))
			return true;
		schedule_timeout_interruptible(1);
	}
	return false;
}

static bool signal_delivery_test_reap(pid_t pid)
{
	int round;
	long ret;

	for (round = 0; round < SIGNAL_DELIVERY_TEST_TIMEOUT; round++) {
		ret = kernel_wait4(pid, NULL, WNOHANG, NULL);
		if (ret == pid || ret == -ECHILD)
			return true;
		if (ret == -EINTR)
			ret = 0;
		schedule_timeout_interruptible(1);
	}
	return false;
}

static void signal_delivery_test_release(struct signal_delivery_test_context *context)
{
	put_task_struct(context->task);
	rcu_barrier();
}

static void signal_delivery_test_empty(struct kunit *test)
{
	struct signal_delivery_test_context context = {};
	pid_t pid;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif
	pid = signal_delivery_test_start(&context, SIGNAL_DELIVERY_EMPTY);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.started));
	complete(&context.go);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.done));

	KUNIT_EXPECT_FALSE(test, context.result);
	KUNIT_EXPECT_EQ(test, 0, context.ksig.sig);
	KUNIT_EXPECT_TRUE(test, signal_delivery_test_reap(pid));
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_initial_count());
	KUNIT_EXPECT_EQ(test, 0,
			rust_signal_delivery_test_dequeue_count());
#endif
	signal_delivery_test_release(&context);
}

static void signal_delivery_test_ignored_actions(struct kunit *test)
{
	struct signal_delivery_test_context ignored = {};
	struct signal_delivery_test_context default_ignored = {};
	pid_t ignored_pid;
	pid_t default_pid;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif
	ignored_pid = signal_delivery_test_start(&ignored,
						 SIGNAL_DELIVERY_IGNORE);
	KUNIT_ASSERT_GT(test, ignored_pid, 0);
	KUNIT_ASSERT_NE(test, 0UL,
			signal_delivery_test_wait(&ignored.started));
	complete(&ignored.go);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&ignored.done));

	default_pid = signal_delivery_test_start(&default_ignored,
						 SIGNAL_DELIVERY_DEFAULT_IGNORE);
	KUNIT_ASSERT_GT(test, default_pid, 0);
	KUNIT_ASSERT_NE(test, 0UL,
			signal_delivery_test_wait(&default_ignored.started));
	complete(&default_ignored.go);
	KUNIT_ASSERT_NE(test, 0UL,
			signal_delivery_test_wait(&default_ignored.done));

	KUNIT_EXPECT_EQ(test, 0, ignored.send_result);
	KUNIT_EXPECT_FALSE(test, ignored.result);
	KUNIT_EXPECT_EQ(test, 0, default_ignored.send_result);
	KUNIT_EXPECT_FALSE(test, default_ignored.result);
	KUNIT_EXPECT_TRUE(test, signal_delivery_test_reap(ignored_pid));
	KUNIT_EXPECT_TRUE(test, signal_delivery_test_reap(default_pid));
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_ignore_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_default_ignore_count());
#endif
	signal_delivery_test_release(&ignored);
	signal_delivery_test_release(&default_ignored);
}

static void signal_delivery_test_handler_action(struct kunit *test)
{
	struct signal_delivery_test_context context = {};
	pid_t pid;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif
	pid = signal_delivery_test_start(&context, SIGNAL_DELIVERY_HANDLER);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.started));
	complete(&context.go);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.done));

	KUNIT_EXPECT_EQ(test, 0, context.send_result);
	KUNIT_EXPECT_TRUE(test, context.result);
	KUNIT_EXPECT_EQ(test, SIGUSR1, context.ksig.sig);
	KUNIT_EXPECT_EQ(test, (unsigned long)signal_delivery_test_handler,
			(unsigned long)context.ksig.ka.sa.sa_handler);
	KUNIT_EXPECT_EQ(test, (unsigned long)SIG_DFL,
			(unsigned long)context.after_action.sa.sa_handler);
	KUNIT_EXPECT_TRUE(test, signal_delivery_test_reap(pid));
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_handler_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_delivery_count());
#endif
	signal_delivery_test_release(&context);
}

static void signal_delivery_test_blocked(struct kunit *test)
{
	struct signal_delivery_test_context context = {};
	pid_t pid;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif
	pid = signal_delivery_test_start(&context, SIGNAL_DELIVERY_BLOCKED);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.started));
	complete(&context.go);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.done));

	KUNIT_EXPECT_EQ(test, 0, context.send_result);
	KUNIT_EXPECT_FALSE(test, context.result);
	KUNIT_EXPECT_TRUE(test, context.pending_after);
	KUNIT_EXPECT_TRUE(test, signal_delivery_test_reap(pid));
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_initial_count());
	KUNIT_EXPECT_EQ(test, 0,
			rust_signal_delivery_test_dequeue_count());
#endif
	signal_delivery_test_release(&context);
}

static void signal_delivery_test_group_stop(struct kunit *test)
{
	struct signal_delivery_test_context context = {};
	pid_t pid;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif
	pid = signal_delivery_test_start(&context, SIGNAL_DELIVERY_GROUP_STOP);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.started));
	complete(&context.go);
	KUNIT_ASSERT_TRUE(test,
			  signal_delivery_test_wait_task(context.task, true, false));
	KUNIT_EXPECT_EQ(test, 0, send_sig(SIGCONT, context.task, 1));
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.done));

	KUNIT_EXPECT_EQ(test, 0, context.send_result);
	KUNIT_EXPECT_FALSE(test, context.result);
	KUNIT_EXPECT_TRUE(test, signal_delivery_test_reap(pid));
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_group_stop_count());
#endif
	signal_delivery_test_release(&context);
}

static void signal_delivery_test_ptrace(struct kunit *test)
{
	struct signal_delivery_test_context context = {};
	pid_t pid;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif
	pid = signal_delivery_test_start(&context, SIGNAL_DELIVERY_PTRACE);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.started));
	KUNIT_EXPECT_EQ(test, 0,
			ptrace_stop_continue_test_attach(context.task,
							 PTRACE_SEIZE, 0, 0));
	complete(&context.go);
	KUNIT_ASSERT_TRUE(test,
			  signal_delivery_test_wait_task(context.task, false, true));
	KUNIT_EXPECT_EQ(test, 0,
			ptrace_stop_continue_test_resume(context.task,
							 PTRACE_DETACH, 0));
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.done));

	KUNIT_EXPECT_EQ(test, 0, context.send_result);
	KUNIT_EXPECT_FALSE(test, context.result);
	KUNIT_EXPECT_EQ(test, (unsigned long)signal_delivery_test_handler,
			(unsigned long)context.after_action.sa.sa_handler);
	KUNIT_EXPECT_TRUE(test, signal_delivery_test_reap(pid));
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_ptrace_count());
	KUNIT_EXPECT_EQ(test, 0,
			rust_signal_delivery_test_handler_count());
#endif
	signal_delivery_test_release(&context);
}

static void signal_delivery_test_fatal(struct kunit *test)
{
	struct signal_delivery_test_context context = {};
	pid_t pid;

#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif
	pid = signal_delivery_test_start(&context, SIGNAL_DELIVERY_FATAL);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_NE(test, 0UL, signal_delivery_test_wait(&context.started));
	complete(&context.go);
	KUNIT_ASSERT_NE(test, 0UL,
			signal_delivery_test_wait(&context.prepared));
	KUNIT_ASSERT_TRUE(test, signal_delivery_test_wait_exit(context.task));
	KUNIT_ASSERT_TRUE(test, signal_delivery_test_reap(pid));

	KUNIT_EXPECT_EQ(test, 0, context.send_result);
	KUNIT_EXPECT_TRUE(test, context.group_terminal_before);
	KUNIT_EXPECT_NE(test, 0,
			context.group_flags_before & SIGNAL_GROUP_EXIT);
	KUNIT_EXPECT_FALSE(test, context.group_exec_before);
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_terminal_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_signal_delivery_test_fatal_count());
#endif
	signal_delivery_test_release(&context);
}

static void signal_delivery_test_concurrent(struct kunit *test)
{
	struct signal_delivery_test_context *contexts;
	pid_t *pids;
	int index;

	contexts = kunit_kcalloc(test, SIGNAL_DELIVERY_TEST_WORKERS,
				 sizeof(*contexts), GFP_KERNEL);
	pids = kunit_kcalloc(test, SIGNAL_DELIVERY_TEST_WORKERS,
			     sizeof(*pids), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, contexts);
	KUNIT_ASSERT_NOT_NULL(test, pids);
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	rust_signal_delivery_test_reset();
#endif

	for (index = 0; index < SIGNAL_DELIVERY_TEST_WORKERS; index++) {
		pids[index] =
			signal_delivery_test_start(&contexts[index],
						   SIGNAL_DELIVERY_HANDLER);
		KUNIT_ASSERT_GT(test, pids[index], 0);
	}
	for (index = 0; index < SIGNAL_DELIVERY_TEST_WORKERS; index++)
		KUNIT_ASSERT_NE(test, 0UL,
				signal_delivery_test_wait(&contexts[index].started));
	for (index = 0; index < SIGNAL_DELIVERY_TEST_WORKERS; index++)
		complete(&contexts[index].go);
	for (index = 0; index < SIGNAL_DELIVERY_TEST_WORKERS; index++) {
		KUNIT_ASSERT_NE(test, 0UL,
				signal_delivery_test_wait(&contexts[index].done));
		KUNIT_EXPECT_TRUE(test, contexts[index].result);
		KUNIT_EXPECT_EQ(test, SIGUSR1, contexts[index].ksig.sig);
		KUNIT_EXPECT_TRUE(test,
				  signal_delivery_test_reap(pids[index]));
	}
#ifdef CONFIG_RUST_SIGNAL_DELIVERY
	KUNIT_EXPECT_EQ(test, SIGNAL_DELIVERY_TEST_WORKERS,
			rust_signal_delivery_test_handler_count());
#endif
	for (index = 0; index < SIGNAL_DELIVERY_TEST_WORKERS; index++)
		signal_delivery_test_release(&contexts[index]);
}

static struct kunit_case signal_delivery_test_cases[] = {
	KUNIT_CASE(signal_delivery_test_empty),
	KUNIT_CASE(signal_delivery_test_ignored_actions),
	KUNIT_CASE(signal_delivery_test_handler_action),
	KUNIT_CASE(signal_delivery_test_blocked),
	KUNIT_CASE(signal_delivery_test_group_stop),
	KUNIT_CASE(signal_delivery_test_ptrace),
	KUNIT_CASE(signal_delivery_test_fatal),
	KUNIT_CASE(signal_delivery_test_concurrent),
	{}
};

static struct kunit_suite signal_delivery_test_suite = {
	.name = "signal_delivery",
	.test_cases = signal_delivery_test_cases,
};

kunit_test_suite(signal_delivery_test_suite);
