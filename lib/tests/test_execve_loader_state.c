// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/execve-loader-state-rust.h>
#include <linux/fdtable.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/sched/task.h>
#include <linux/shmem_fs.h>
#include <linux/signal.h>

#define EXECVE_LOADER_TEST_WORKERS 4
#define EXECVE_LOADER_TEST_TIMEOUT (5 * HZ)

struct execve_loader_test_context {
	int fd;
	const char __user *const __user *argv;
	int retval;
};

struct execve_loader_test_runner {
	struct completion done;
	struct completion exit;
	struct execve_loader_test_context context;
	int wait_retval;
	int status;
};

#ifdef CONFIG_X86_64
/*
 * Minimal statically linked ELF64 image:
 *   mov $60, %eax
 *   xor %edi, %edi
 *   syscall
 */
static const u8 execve_loader_test_elf[] = {
	0x7f, 0x45, 0x4c, 0x46, 0x02, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x3e, 0x00, 0x01, 0x00, 0x00, 0x00,
	0x78, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x38, 0x00, 0x01, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, 0x00,
	0x81, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x81, 0x00, 0x00, 0x00,
	0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
	0xb8, 0x3c, 0x00, 0x00, 0x00, 0x31, 0xff, 0x0f, 0x05,
};
#endif

static int execve_loader_test_create_fd(void)
{
	struct file *file;
	loff_t position = 0;
	ssize_t written;
	int fd;
	int retval;

	file = shmem_file_setup("[execve-loader]", PAGE_SIZE, EMPTY_VMA_FLAGS);
	if (IS_ERR(file))
		return PTR_ERR(file);

#ifdef CONFIG_X86_64
	written = kernel_write(file, execve_loader_test_elf,
			       sizeof(execve_loader_test_elf), &position);
	if (written != sizeof(execve_loader_test_elf)) {
		retval = written < 0 ? written : -EIO;
		fput(file);
		return retval;
	}
#else
	retval = -EOPNOTSUPP;
	fput(file);
	return retval;
#endif

	fd = get_unused_fd_flags(0);
	if (fd < 0) {
		fput(file);
		return fd;
	}
	fd_install(fd, file);
	return fd;
}

static int execve_loader_test_exec(void *data)
{
	struct execve_loader_test_context *context = data;

	context->retval =
		rust_execve_loader_test_exec_fd(context->fd, context->argv);
	if (context->retval)
		do_exit(0);
	return context->retval;
}

static int execve_loader_test_runner(void *data)
{
	struct execve_loader_test_runner *runner = data;
	pid_t pid;

	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(execve_loader_test_exec, &runner->context,
			       SIGCHLD);
	if (pid > 0)
		runner->wait_retval = kernel_wait(pid, &runner->status);
	else
		runner->wait_retval = pid;
	kernel_sigaction(SIGCHLD, SIG_IGN);

	complete(&runner->done);
	wait_for_completion(&runner->exit);
	return 0;
}

static struct task_struct *
execve_loader_test_start(struct kunit *test,
			 struct execve_loader_test_runner *runner, int fd,
			 const char __user *const __user *argv)
{
	struct task_struct *task;

	runner->context.fd = fd;
	runner->context.argv = argv;
	runner->context.retval = 0;
	init_completion(&runner->done);
	init_completion(&runner->exit);
	task = kthread_run(execve_loader_test_runner, runner,
			   "execve-loader-runner");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	return task;
}

static void execve_loader_test_finish(struct kunit *test,
				      struct task_struct *task,
				      struct execve_loader_test_runner *runner)
{
	unsigned long timeout;

	timeout = wait_for_completion_timeout(&runner->done,
					      EXECVE_LOADER_TEST_TIMEOUT);
	KUNIT_ASSERT_NE(test, 0, timeout);
	KUNIT_EXPECT_GT(test, runner->wait_retval, 0);
	get_task_struct(task);
	complete(&runner->exit);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
}

static void execve_loader_test_run(struct kunit *test, int fd,
				   const char __user *const __user *argv,
				   int *retval)
{
	struct execve_loader_test_runner runner = {};
	struct task_struct *task;

	task = execve_loader_test_start(test, &runner, fd, argv);
	execve_loader_test_finish(test, task, &runner);
	*retval = runner.context.retval;
}

static int execve_loader_test_kernel_exec(void *data)
{
	static const char *const argv[] = { "execve-loader-test", NULL };
	static const char *const envp[] = { NULL };
	struct execve_loader_test_context *context = data;

	context->retval = kernel_execve("/execve-loader-missing", argv, envp);
	do_exit(0);
	return 0;
}

static void execve_loader_test_kernel_failure(struct kunit *test)
{
	struct execve_loader_test_context context = {};
	pid_t pid;
	int status;

#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	rust_execve_loader_state_test_reset();
#endif
	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(execve_loader_test_kernel_exec, &context,
			       SIGCHLD);
	KUNIT_ASSERT_GT(test, pid, 0);
	KUNIT_ASSERT_EQ(test, pid, kernel_wait(pid, &status));
	KUNIT_EXPECT_EQ(test, 0, status);
	kernel_sigaction(SIGCHLD, SIG_IGN);

	KUNIT_EXPECT_EQ(test, -ENOENT, context.retval);
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_KERNEL_ENTRY));
#endif
}

#ifdef CONFIG_X86_64
static void execve_loader_test_fault_args(struct kunit *test)
{
	const char __user *const __user *argv =
		(const char __user *const __user *)1;
	int fd;
	int retval;

	fd = execve_loader_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	rust_execve_loader_state_test_reset();
#endif
	execve_loader_test_run(test, fd, argv, &retval);

	KUNIT_EXPECT_EQ(test, -EFAULT, retval);
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COUNT_ARGS));
	KUNIT_EXPECT_EQ(test, 0,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COMMIT_ENTRY));
#endif
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void execve_loader_test_success(struct kunit *test)
{
	int fd;
	int retval;

	fd = execve_loader_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	rust_execve_loader_state_test_reset();
#endif
	execve_loader_test_run(test, fd, NULL, &retval);

	KUNIT_EXPECT_EQ(test, 0, retval);
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COUNT_ARGS));
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COMMIT_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_LOADER_ENTRY));
	KUNIT_EXPECT_GE(test,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_SEARCH),
			1);
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COMPLETE));
#endif
}

#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
static void execve_loader_test_failure(struct kunit *test)
{
	static const u32 stages[] = {
		RUST_EXECVE_LOADER_TEST_ENTRY,
		RUST_EXECVE_LOADER_TEST_ALLOC_BPRM,
		RUST_EXECVE_LOADER_TEST_COUNT_ARGS,
		RUST_EXECVE_LOADER_TEST_COMMIT_ENTRY,
		RUST_EXECVE_LOADER_TEST_SECURITY,
		RUST_EXECVE_LOADER_TEST_LOADER_ENTRY,
		RUST_EXECVE_LOADER_TEST_SEARCH,
		RUST_EXECVE_LOADER_TEST_INTERPRETER,
		RUST_EXECVE_LOADER_TEST_EXECFD,
		RUST_EXECVE_LOADER_TEST_AUDIT,
		RUST_EXECVE_LOADER_TEST_COMPLETE,
	};
	unsigned int index;
	int fd;
	int retval;

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		u32 failure_count;
		int expected;
		int retval;

		rust_execve_loader_state_test_reset();
		rust_execve_loader_state_test_fail_next(stages[index]);
		failure_count = rust_execve_loader_state_test_failure_count();
		retval = rust_execve_loader_state_test_simulate_failure(
			stages[index]);

		if (stages[index] == RUST_EXECVE_LOADER_TEST_NPROC)
			expected = -EAGAIN;
		else if (stages[index] <= RUST_EXECVE_LOADER_TEST_COUNT_ARGS ||
			 stages[index] == RUST_EXECVE_LOADER_TEST_COMMIT_ENTRY)
			expected = -ENOMEM;
		else
			expected = -EIO;
		KUNIT_EXPECT_EQ_MSG(test, expected, retval, "stage %u",
				    stages[index]);
		KUNIT_EXPECT_GT_MSG(
			test, rust_execve_loader_state_test_failure_count(),
			failure_count, "stage %u", stages[index]);
	}

	rust_execve_loader_state_test_reset();
	rust_execve_loader_state_test_fail_next(
		RUST_EXECVE_LOADER_TEST_COUNT_ARGS);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			rust_execve_loader_state_test_simulate_failure(
				RUST_EXECVE_LOADER_TEST_COUNT_ARGS));

	fd = execve_loader_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
	rust_execve_loader_state_test_reset();
	rust_execve_loader_state_test_fail_next(
		RUST_EXECVE_LOADER_TEST_COUNT_ARGS);
	execve_loader_test_run(test, fd, NULL, &retval);
	KUNIT_EXPECT_EQ(test, -ENOMEM, retval);
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COUNT_ARGS));
	KUNIT_EXPECT_EQ(test, 0,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COMMIT_ENTRY));

	rust_execve_loader_state_test_reset();
	rust_execve_loader_state_test_fail_next(
		RUST_EXECVE_LOADER_TEST_COMMIT_ENTRY);
	execve_loader_test_run(test, fd, NULL, &retval);
	KUNIT_EXPECT_EQ(test, -ENOMEM, retval);
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COUNT_ARGS));
	KUNIT_EXPECT_EQ(test, 1,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COMMIT_ENTRY));
	KUNIT_EXPECT_EQ(test, 0,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}
#endif

static void execve_loader_test_concurrent(struct kunit *test)
{
	struct execve_loader_test_runner
		runners[EXECVE_LOADER_TEST_WORKERS] = {};
	struct task_struct *tasks[EXECVE_LOADER_TEST_WORKERS];
	int fd;
	int index;

	fd = execve_loader_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	rust_execve_loader_state_test_reset();
#endif
	for (index = 0; index < EXECVE_LOADER_TEST_WORKERS; index++)
		tasks[index] = execve_loader_test_start(test, &runners[index],
							fd, NULL);
	for (index = 0; index < EXECVE_LOADER_TEST_WORKERS; index++) {
		execve_loader_test_finish(test, tasks[index], &runners[index]);
		KUNIT_EXPECT_EQ(test, 0, runners[index].context.retval);
	}
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	KUNIT_EXPECT_GE(test,
			rust_execve_loader_state_test_count(
				RUST_EXECVE_LOADER_TEST_COMPLETE),
			EXECVE_LOADER_TEST_WORKERS);
#endif
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}
#endif

static struct kunit_case execve_loader_test_cases[] = {
	KUNIT_CASE(execve_loader_test_kernel_failure),
#ifdef CONFIG_X86_64
	KUNIT_CASE(execve_loader_test_fault_args),
	KUNIT_CASE(execve_loader_test_success),
#ifdef CONFIG_RUST_EXECVE_LOADER_STATE
	KUNIT_CASE(execve_loader_test_failure),
#endif
	KUNIT_CASE(execve_loader_test_concurrent),
#endif
	{}
};

static struct kunit_suite execve_loader_test_suite = {
	.name = "execve_loader_state",
	.test_cases = execve_loader_test_cases,
};

kunit_test_suite(execve_loader_test_suite);

MODULE_DESCRIPTION("KUnit tests for native executable loader state");
MODULE_LICENSE("GPL");
