// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/binfmts.h>
#include <linux/err.h>
#include <linux/execve-transition-rust.h>
#include <linux/fdtable.h>
#include <linux/fs.h>
#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/pagemap.h>
#include <linux/sched/task.h>
#include <linux/shmem_fs.h>
#include <linux/signal.h>

#define EXECVE_TRANSITION_TEST_WORKERS 4
#define EXECVE_TRANSITION_TEST_TIMEOUT (5 * HZ)

struct execve_transition_test_context {
	int fd;
	int retval;
};

struct execve_transition_test_runner {
	struct completion done;
	struct completion exit;
	struct execve_transition_test_context context;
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
static const u8 execve_transition_test_elf[] = {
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

static int execve_transition_test_create_fd(void)
{
	struct file *file;
	loff_t position = 0;
	ssize_t written;
	int fd;
	int retval;

	file = shmem_file_setup("[execve-transition]", PAGE_SIZE,
				EMPTY_VMA_FLAGS);
	if (IS_ERR(file))
		return PTR_ERR(file);

#ifdef CONFIG_X86_64
	written = kernel_write(file, execve_transition_test_elf,
			       sizeof(execve_transition_test_elf), &position);
	if (written != sizeof(execve_transition_test_elf)) {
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

static int execve_transition_test_exec(void *data)
{
	struct execve_transition_test_context *context = data;

	context->retval = rust_execve_transition_test_exec_fd(context->fd);
	if (context->retval)
		do_exit(0);
	return context->retval;
}

static int execve_transition_test_runner(void *data)
{
	struct execve_transition_test_runner *runner = data;
	pid_t pid;

	kernel_sigaction(SIGCHLD, SIG_DFL);
	pid = user_mode_thread(execve_transition_test_exec, &runner->context,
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
execve_transition_test_start(struct kunit *test,
			     struct execve_transition_test_runner *runner,
			     int fd)
{
	struct task_struct *task;

	runner->context.fd = fd;
	runner->context.retval = 0;
	init_completion(&runner->done);
	init_completion(&runner->exit);
	task = kthread_run(execve_transition_test_runner, runner,
			   "execve-transition-runner");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	return task;
}

static void
execve_transition_test_finish(struct kunit *test, struct task_struct *task,
			      struct execve_transition_test_runner *runner)
{
	unsigned long timeout;

	timeout = wait_for_completion_timeout(&runner->done,
					      EXECVE_TRANSITION_TEST_TIMEOUT);
	KUNIT_ASSERT_NE(test, 0, timeout);
	KUNIT_EXPECT_GT(test, runner->wait_retval, 0);
	get_task_struct(task);
	complete(&runner->exit);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
}

static void execve_transition_test_run(struct kunit *test, int fd, int *retval)
{
	struct execve_transition_test_runner runner = {};
	struct task_struct *task;

	task = execve_transition_test_start(test, &runner, fd);
	execve_transition_test_finish(test, task, &runner);
	*retval = runner.context.retval;
}

static void execve_transition_test_pending_loader(struct kunit *test)
{
	struct linux_binprm bprm = {};

	bprm.loader = (struct file *)1;
#ifdef CONFIG_RUST_EXECVE_TRANSITION
	rust_execve_transition_test_reset();
#endif
	KUNIT_EXPECT_EQ(test, -ENOEXEC, begin_new_exec(&bprm));
#ifdef CONFIG_RUST_EXECVE_TRANSITION
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(0));
#endif
}

#ifdef CONFIG_X86_64
static void execve_transition_test_success(struct kunit *test)
{
	int retval;
	int fd;

	fd = execve_transition_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
#ifdef CONFIG_RUST_EXECVE_TRANSITION
	rust_execve_transition_test_reset();
#endif
	execve_transition_test_run(test, fd, &retval);

	KUNIT_EXPECT_EQ(test, 0, retval);
#ifdef CONFIG_RUST_EXECVE_TRANSITION
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(1));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(3));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(7));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(9));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(12));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(18));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(23));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(27));
#endif
}

#ifdef CONFIG_RUST_EXECVE_TRANSITION
static void execve_transition_test_after_credentials(struct kunit *test)
{
	int retval;
	int fd;

	fd = execve_transition_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
	rust_execve_transition_test_reset();
	rust_execve_transition_test_fail_next(
		RUST_EXECVE_TRANSITION_TEST_FAIL_AFTER_CREDENTIALS);
	execve_transition_test_run(test, fd, &retval);

	KUNIT_EXPECT_EQ(test, -ENOMEM, retval);
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(0));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(1));
	KUNIT_EXPECT_EQ(test, 0, rust_execve_transition_test_count(3));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(29));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void execve_transition_test_after_files(struct kunit *test)
{
	int retval;
	int fd;

	fd = execve_transition_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
	rust_execve_transition_test_reset();
	rust_execve_transition_test_fail_next(
		RUST_EXECVE_TRANSITION_TEST_FAIL_AFTER_FILES);
	execve_transition_test_run(test, fd, &retval);

	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(3));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(7));
	KUNIT_EXPECT_EQ(test, 0, rust_execve_transition_test_count(9));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(29));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void execve_transition_test_after_exe_file(struct kunit *test)
{
	int retval;
	int fd;

	fd = execve_transition_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
	rust_execve_transition_test_reset();
	rust_execve_transition_test_fail_next(
		RUST_EXECVE_TRANSITION_TEST_FAIL_AFTER_EXE_FILE);
	execve_transition_test_run(test, fd, &retval);

	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(9));
	KUNIT_EXPECT_EQ(test, 0, rust_execve_transition_test_count(12));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(29));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void execve_transition_test_after_mmap(struct kunit *test)
{
	int retval;
	int fd;

	fd = execve_transition_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
	rust_execve_transition_test_reset();
	rust_execve_transition_test_fail_next(
		RUST_EXECVE_TRANSITION_TEST_FAIL_AFTER_MMAP);
	execve_transition_test_run(test, fd, &retval);

	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(12));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(28));
	KUNIT_EXPECT_EQ(test, 0, rust_execve_transition_test_count(13));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(29));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void execve_transition_test_after_complete(struct kunit *test)
{
	int retval;
	int fd;

	fd = execve_transition_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
	rust_execve_transition_test_reset();
	rust_execve_transition_test_fail_next(
		RUST_EXECVE_TRANSITION_TEST_STAGE_COMPLETE);
	execve_transition_test_run(test, fd, &retval);

	KUNIT_EXPECT_EQ(test, -ENOMEM, retval);
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(23));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(27));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(28));
	KUNIT_EXPECT_EQ(test, 1, rust_execve_transition_test_count(29));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}
#endif

static void execve_transition_test_concurrent(struct kunit *test)
{
	struct execve_transition_test_runner
		runners[EXECVE_TRANSITION_TEST_WORKERS] = {};
	struct task_struct *tasks[EXECVE_TRANSITION_TEST_WORKERS];
	int fd;
	int index;

	fd = execve_transition_test_create_fd();
	KUNIT_ASSERT_GE(test, fd, 0);
#ifdef CONFIG_RUST_EXECVE_TRANSITION
	rust_execve_transition_test_reset();
#endif
	for (index = 0; index < EXECVE_TRANSITION_TEST_WORKERS; index++) {
		tasks[index] =
			execve_transition_test_start(test, &runners[index], fd);
	}
	for (index = 0; index < EXECVE_TRANSITION_TEST_WORKERS; index++) {
		execve_transition_test_finish(test, tasks[index],
					      &runners[index]);
		KUNIT_EXPECT_EQ(test, 0, runners[index].context.retval);
	}
#ifdef CONFIG_RUST_EXECVE_TRANSITION
	KUNIT_EXPECT_GE(test, rust_execve_transition_test_count(27),
			EXECVE_TRANSITION_TEST_WORKERS);
#endif
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}
#endif

static struct kunit_case execve_transition_test_cases[] = {
	KUNIT_CASE(execve_transition_test_pending_loader),
#ifdef CONFIG_X86_64
	KUNIT_CASE(execve_transition_test_success),
#ifdef CONFIG_RUST_EXECVE_TRANSITION
	KUNIT_CASE(execve_transition_test_after_credentials),
	KUNIT_CASE(execve_transition_test_after_files),
	KUNIT_CASE(execve_transition_test_after_exe_file),
	KUNIT_CASE(execve_transition_test_after_mmap),
	KUNIT_CASE(execve_transition_test_after_complete),
#endif
	KUNIT_CASE(execve_transition_test_concurrent),
#endif
	{}
};

static struct kunit_suite execve_transition_test_suite = {
	.name = "execve_transition",
	.test_cases = execve_transition_test_cases,
};

kunit_test_suite(execve_transition_test_suite);
