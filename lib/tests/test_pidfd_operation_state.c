// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/err.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/limits.h>
#include <linux/pid.h>
#include <linux/pidfd-operation-state-rust.h>
#include <linux/poll.h>
#include <linux/sched/signal.h>
#include <linux/sched/task.h>
#include <linux/signal.h>
#include <linux/wait.h>

#include <uapi/linux/pidfd.h>

#include "../../kernel/exit.h"

#define PIDFD_TEST_WORKERS 4
#define PIDFD_TEST_ITERATIONS 32
#define PIDFD_TEST_POLL_RETRIES 100
#define PIDFD_TEST_WORKER_EXIT_STATUS 0x42
#define PIDFD_TEST_WORKER_EXIT_CODE (PIDFD_TEST_WORKER_EXIT_STATUS << 8)

struct pidfd_test_worker {
	pid_t child;
	int retval;
};

#ifdef CONFIG_RUST_PIDFD_OPERATION_STATE
static u32 pidfd_test_count(u32 stage)
{
	return rust_pidfd_operation_state_test_count(stage);
}

static int pidfd_test_simulate_failure(u32 stage)
{
	return rust_pidfd_operation_state_test_simulate_failure(stage);
}
#endif

static int pidfd_test_exit(void *data)
{
	struct completion *gate = data;

	if (gate)
		wait_for_completion(gate);

	do_exit(0);
	return 0;
}

static pid_t pidfd_test_start_child(struct completion *gate)
{
	kernel_sigaction(SIGCHLD, SIG_DFL);
	return user_mode_thread(pidfd_test_exit, gate, SIGCHLD);
}

static unsigned int pidfd_test_poll(struct file *file)
{
	return file->f_op->poll(file, NULL);
}

static void pidfd_test_lookup(struct kunit *test)
{
	struct task_struct *task;
	struct pid *pid;
	struct file *file;
	unsigned int flags;
	pid_t self;
	int fd;

	self = task_tgid_vnr(current);
	fd = pidfd_open(self, 0);
	KUNIT_ASSERT_GE(test, fd, 0);

	pid = pidfd_get_pid(fd, &flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(pid));
	KUNIT_EXPECT_EQ(test, 0, flags & PIDFD_NONBLOCK);
	KUNIT_EXPECT_PTR_EQ(test, task_tgid(current), pid);
	put_pid(pid);

	task = pidfd_get_task(fd, &flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));
	KUNIT_EXPECT_PTR_EQ(test, current->group_leader, task);
	KUNIT_EXPECT_EQ(test, 0, flags & PIDFD_NONBLOCK);
	put_task_struct(task);

	file = fget(fd);
	KUNIT_ASSERT_NOT_NULL(test, file);
	pid = pidfd_pid(file);
	KUNIT_ASSERT_FALSE(test, IS_ERR(pid));
	KUNIT_EXPECT_PTR_EQ(test, task_tgid(current), pid);
	KUNIT_EXPECT_EQ(test, 0, pidfd_test_poll(file));
	fput(file);

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void pidfd_test_self_selectors(struct kunit *test)
{
	struct task_struct *task;
	unsigned int flags = UINT_MAX;

	task = pidfd_get_task(PIDFD_SELF_THREAD, &flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));
	KUNIT_EXPECT_PTR_EQ(test, current, task);
	KUNIT_EXPECT_EQ(test, 0, flags);
	put_task_struct(task);

	task = pidfd_get_task(PIDFD_SELF_THREAD_GROUP, &flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));
	KUNIT_EXPECT_PTR_EQ(test, current->group_leader, task);
	KUNIT_EXPECT_EQ(test, 0, flags);
	put_task_struct(task);
}

static void pidfd_test_open_flags_and_errors(struct kunit *test)
{
	struct pid *pid;
	struct file *file;
	unsigned int flags;
	pid_t self;
	pid_t thread;
	int fd;

	self = task_tgid_vnr(current);
	thread = task_pid_vnr(current);

	KUNIT_EXPECT_EQ(test, -EINVAL, pidfd_open(-1, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL, pidfd_open(0, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL, pidfd_open(self, 0x80000000));
	KUNIT_EXPECT_EQ(test, -ESRCH, pidfd_open(INT_MAX, 0));

	fd = pidfd_open(self, PIDFD_NONBLOCK);
	KUNIT_ASSERT_GE(test, fd, 0);
	file = fget(fd);
	KUNIT_ASSERT_NOT_NULL(test, file);
	pid = pidfd_get_pid(fd, &flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(pid));
	KUNIT_EXPECT_EQ(test, O_NONBLOCK, flags & O_NONBLOCK);
	KUNIT_EXPECT_TRUE(test, file->f_flags & PIDFD_NONBLOCK);
	put_pid(pid);
	fput(file);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));

	fd = pidfd_open(thread, PIDFD_THREAD);
	KUNIT_ASSERT_GE(test, fd, 0);
	file = fget(fd);
	KUNIT_ASSERT_NOT_NULL(test, file);
	pid = pidfd_get_pid(fd, &flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(pid));
	KUNIT_EXPECT_PTR_EQ(test, task_pid(current), pid);
	KUNIT_EXPECT_TRUE(test, file->f_flags & PIDFD_THREAD);
	put_pid(pid);
	fput(file);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void pidfd_test_signal(struct kunit *test)
{
	pid_t self;
	int fd;

	self = task_tgid_vnr(current);
	fd = pidfd_open(self, 0);
	KUNIT_ASSERT_GE(test, fd, 0);

	KUNIT_EXPECT_EQ(test, 0, pidfd_send_signal(fd, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 0,
			pidfd_send_signal(PIDFD_SELF_THREAD, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 0,
			pidfd_send_signal(PIDFD_SELF_THREAD_GROUP, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 0,
			pidfd_send_signal(fd, 0, NULL, PIDFD_SIGNAL_THREAD));
	KUNIT_EXPECT_EQ(test, -EINVAL, pidfd_send_signal(fd, INT_MAX, NULL, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			pidfd_send_signal(fd, 0, NULL, 0x80000000));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			pidfd_send_signal(fd, 0, NULL,
					  PIDFD_SIGNAL_THREAD |
						  PIDFD_SIGNAL_THREAD_GROUP));
	KUNIT_EXPECT_EQ(test, -EBADF, pidfd_send_signal(INT_MAX, 0, NULL, 0));

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void pidfd_test_poll_exit(struct kunit *test)
{
	struct completion gate;
	struct file *file;
	unsigned int poll_flags;
	pid_t child;
	int status;
	int fd;
	int index;

	init_completion(&gate);
	child = pidfd_test_start_child(&gate);
	KUNIT_ASSERT_GT(test, child, 0);

	fd = pidfd_open(child, 0);
	KUNIT_ASSERT_GE(test, fd, 0);
	file = fget(fd);
	KUNIT_ASSERT_NOT_NULL(test, file);

	complete(&gate);
	poll_flags = 0;
	for (index = 0; index < PIDFD_TEST_POLL_RETRIES; index++) {
		poll_flags = pidfd_test_poll(file);
		if (poll_flags & EPOLLIN)
			break;
		schedule_timeout_uninterruptible(1);
	}

	KUNIT_EXPECT_TRUE(test, poll_flags & EPOLLIN);
	KUNIT_EXPECT_TRUE(test, poll_flags & EPOLLRDNORM);
	KUNIT_EXPECT_EQ(test, child, kernel_wait(child, &status));
	KUNIT_EXPECT_EQ(test, 0, status);

	poll_flags = pidfd_test_poll(file);
	KUNIT_EXPECT_TRUE(test, poll_flags & EPOLLHUP);
	fput(file);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

#ifdef CONFIG_RUST_PIDFD_OPERATION_STATE
static void pidfd_test_failure(struct kunit *test)
{
	struct task_struct *task;
	struct pid *pid;
	struct file *file;
	unsigned int flags;
	unsigned int stage;
	pid_t self;
	int fd;

	for (stage = 0; stage < RUST_PIDFD_TEST_STAGE_COUNT; stage++) {
		u32 failures;

		rust_pidfd_operation_state_test_reset();
		rust_pidfd_operation_state_test_fail_next(stage);
		failures = rust_pidfd_operation_state_test_failure_count();
		/* clang-format off */
		KUNIT_EXPECT_EQ_MSG(test, -ENOMEM,
				    pidfd_test_simulate_failure(stage),
				    "stage %u", stage);
		KUNIT_EXPECT_GT_MSG(test,
				    rust_pidfd_operation_state_test_failure_count(),
				    failures, "stage %u", stage);
		/* clang-format on */
	}

	self = task_tgid_vnr(current);
	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_VALIDATE);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_open(self, 0));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_VALIDATE));

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_LOOKUP);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_open(self, 0));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_LOOKUP));

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_PREPARE_LOCK);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_open(self, 0));
	KUNIT_EXPECT_EQ(test, 1,
			pidfd_test_count(RUST_PIDFD_TEST_PREPARE_LOCK));

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_FD_RESERVE);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_open(self, 0));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_FD_RESERVE));

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_FILE_ALLOC);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_open(self, 0));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_FILE_ALLOC));
	fd = pidfd_open(self, 0);
	KUNIT_EXPECT_GE(test, fd, 0);
	if (fd >= 0)
		close_fd(fd);

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_INSTALL);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_open(self, 0));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_INSTALL));
	fd = pidfd_open(self, 0);
	KUNIT_EXPECT_GE(test, fd, 0);
	if (fd >= 0)
		close_fd(fd);

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_GET_DATA);
	pid = pidfd_get_pid(0, &flags);
	KUNIT_EXPECT_TRUE(test, IS_ERR(pid));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(pid));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_GET_DATA));

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_GET_TASK);
	task = pidfd_get_task(PIDFD_SELF_THREAD, &flags);
	KUNIT_EXPECT_TRUE(test, IS_ERR(task));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(task));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_GET_TASK));

	rust_pidfd_operation_state_test_reset();
	stage = RUST_PIDFD_TEST_SIGNAL_LOOKUP;
	rust_pidfd_operation_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			pidfd_send_signal(PIDFD_SELF_THREAD, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 1,
			pidfd_test_count(RUST_PIDFD_TEST_SIGNAL_LOOKUP));

	fd = pidfd_open(self, 0);
	KUNIT_ASSERT_GE(test, fd, 0);
	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_SIGNAL_INFO);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_send_signal(fd, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_SIGNAL_INFO));

	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_SIGNAL_SEND);
	KUNIT_EXPECT_EQ(test, -ENOMEM, pidfd_send_signal(fd, 0, NULL, 0));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_SIGNAL_SEND));

	file = fget(fd);
	KUNIT_ASSERT_NOT_NULL(test, file);
	rust_pidfd_operation_state_test_reset();
	rust_pidfd_operation_state_test_fail_next(RUST_PIDFD_TEST_POLL);
	KUNIT_EXPECT_EQ(test, EPOLLERR, pidfd_test_poll(file));
	KUNIT_EXPECT_EQ(test, 1, pidfd_test_count(RUST_PIDFD_TEST_POLL));
	fput(file);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}
#endif

static int pidfd_test_worker_exec(void *data)
{
	struct pidfd_test_worker *worker = data;
	struct task_struct *task;
	struct pid *pid;
	struct file *file;
	unsigned int flags;
	int fd;
	int index;

	worker->child = task_tgid_vnr(current);
	for (index = 0; index < PIDFD_TEST_ITERATIONS; index++) {
		fd = pidfd_open(worker->child, 0);
		if (fd < 0) {
			worker->retval = fd;
			break;
		}

		pid = pidfd_get_pid(fd, &flags);
		if (IS_ERR(pid)) {
			worker->retval = PTR_ERR(pid);
			close_fd(fd);
			break;
		}
		put_pid(pid);

		task = pidfd_get_task(fd, &flags);
		if (IS_ERR(task)) {
			worker->retval = PTR_ERR(task);
			close_fd(fd);
			break;
		}
		put_task_struct(task);

		file = fget(fd);
		if (!file) {
			worker->retval = -EBADF;
			close_fd(fd);
			break;
		}
		worker->retval = pidfd_test_poll(file);
		fput(file);
		close_fd(fd);
		if (worker->retval)
			break;
	}

	do_exit(worker->retval ? 1 : PIDFD_TEST_WORKER_EXIT_CODE);
	return 0;
}

static void pidfd_test_concurrent(struct kunit *test)
{
	struct pidfd_test_worker workers[PIDFD_TEST_WORKERS] = {};
	pid_t pids[PIDFD_TEST_WORKERS];
	int status;
	int index;

#ifdef CONFIG_RUST_PIDFD_OPERATION_STATE
	rust_pidfd_operation_state_test_reset();
#endif
	for (index = 0; index < PIDFD_TEST_WORKERS; index++) {
		kernel_sigaction(SIGCHLD, SIG_DFL);
		pids[index] = user_mode_thread(pidfd_test_worker_exec,
					       &workers[index], SIGCHLD);
		KUNIT_ASSERT_GT(test, pids[index], 0);
	}

	for (index = 0; index < PIDFD_TEST_WORKERS; index++) {
		status = -1;
		KUNIT_EXPECT_EQ(test, pids[index],
				kernel_wait(pids[index], &status));
		KUNIT_EXPECT_EQ(test, PIDFD_TEST_WORKER_EXIT_CODE, status);
		KUNIT_EXPECT_GT(test, workers[index].child, 0);
		KUNIT_EXPECT_EQ(test, 0, workers[index].retval);
	}

#ifdef CONFIG_RUST_PIDFD_OPERATION_STATE
	KUNIT_EXPECT_GE(test, pidfd_test_count(RUST_PIDFD_TEST_COMPLETE),
			PIDFD_TEST_WORKERS);
#endif
}

static struct kunit_case pidfd_test_cases[] = {
	KUNIT_CASE(pidfd_test_lookup),
	KUNIT_CASE(pidfd_test_self_selectors),
	KUNIT_CASE(pidfd_test_open_flags_and_errors),
	KUNIT_CASE(pidfd_test_signal),
	KUNIT_CASE(pidfd_test_poll_exit),
#ifdef CONFIG_RUST_PIDFD_OPERATION_STATE
	KUNIT_CASE(pidfd_test_failure),
#endif
	KUNIT_CASE(pidfd_test_concurrent),
	{}
};

static struct kunit_suite pidfd_test_suite = {
	.name = "pidfd_operation_state",
	.test_cases = pidfd_test_cases,
};

kunit_test_suite(pidfd_test_suite);

MODULE_DESCRIPTION("KUnit tests for native pidfd operation state");
MODULE_LICENSE("GPL");
