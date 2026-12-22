// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/compat.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/mman.h>
#include <linux/pipe_fs_i.h>
#include <linux/poll.h>
#include <linux/poll-select-state-rust.h>
#include <linux/restart_block.h>
#include <linux/sched.h>
#include <linux/sched/signal.h>
#include <linux/signal.h>
#include <linux/time64.h>
#include <linux/uaccess.h>
#include <linux/wait.h>

#define POLL_SELECT_TEST_WORKERS 4
#define POLL_SELECT_TEST_ROUNDS 16
#define POLL_SELECT_TEST_TIMEOUT (5 * HZ)
#define POLL_SELECT_TEST_STACK_POLLFDS \
	((POLL_STACK_ALLOC - sizeof(struct poll_list)) / sizeof(struct pollfd))
#define POLL_SELECT_TEST_PAGE_POLLFDS \
	((PAGE_SIZE - sizeof(struct poll_list)) / sizeof(struct pollfd))
#define POLL_SELECT_TEST_CHUNK_NFDS \
	(POLL_SELECT_TEST_STACK_POLLFDS + POLL_SELECT_TEST_PAGE_POLLFDS + 7)

struct poll_select_test_pipe {
	int rfd;
	int wfd;
	struct file *rfile;
	struct file *wfile;
};

static int poll_select_test_pipe(struct poll_select_test_pipe *pipe)
{
	struct file *files[2];
	int ret;

	ret = create_pipe_files(files, O_CLOEXEC);
	if (ret)
		return ret;

	pipe->rfd = get_unused_fd_flags(O_CLOEXEC);
	if (pipe->rfd < 0) {
		ret = pipe->rfd;
		fput(files[0]);
		fput(files[1]);
		return ret;
	}
	fd_install(pipe->rfd, files[0]);

	pipe->wfd = get_unused_fd_flags(O_CLOEXEC);
	if (pipe->wfd < 0) {
		ret = pipe->wfd;
		close_fd(pipe->rfd);
		fput(files[1]);
		return ret;
	}
	fd_install(pipe->wfd, files[1]);

	pipe->rfile = files[0];
	pipe->wfile = files[1];
	return 0;
}

static void poll_select_test_close_pipe(struct poll_select_test_pipe *pipe)
{
	close_fd(pipe->wfd);
	close_fd(pipe->rfd);
}

static int poll_select_test_write_byte(struct file *file)
{
	loff_t pos = 0;
	char value = 'x';

	if (kernel_write(file, &value, 1, &pos) != 1)
		return -EIO;
	return 0;
}

static void *poll_select_test_map(struct kunit *test, size_t length)
{
	unsigned long addr;
	unsigned long size = PAGE_ALIGN(length);

	addr = kunit_vm_mmap(test, NULL, 0, size, PROT_READ | PROT_WRITE,
			     MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_NE(test, 0UL, addr);
	return (void *)addr;
}

static noinline_for_stack void poll_select_test_wait_table(struct kunit *test)
{
	struct poll_wqueues *pwq;
	struct wait_queue_head wait = {};
	struct poll_select_test_pipe pipe = {};
	struct poll_table_page *page;
	unsigned int entries_per_page;
	unsigned int count;
	unsigned int observed;
	unsigned int pages = 0;
	unsigned int index;
	int ret;

	ret = poll_select_test_pipe(&pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	init_waitqueue_head(&wait);

	pwq = kunit_kzalloc(test, sizeof(*pwq), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pwq);
	memset(pwq, 0xa5, sizeof(*pwq));
	poll_initwait(pwq);
	KUNIT_EXPECT_NOT_NULL(test, pwq->pt._qproc);
	KUNIT_EXPECT_EQ(test, ~0U, pwq->pt._key);
	KUNIT_EXPECT_PTR_EQ(test, current, pwq->polling_task);
	KUNIT_EXPECT_NULL(test, pwq->table);
	KUNIT_EXPECT_EQ(test, 0, pwq->triggered);
	KUNIT_EXPECT_EQ(test, 0, pwq->error);
	KUNIT_EXPECT_EQ(test, 0, pwq->inline_index);

	entries_per_page =
		(PAGE_SIZE - offsetof(struct poll_table_page, entries)) /
		sizeof(struct poll_table_entry);
	count = N_INLINE_POLL_ENTRIES + 2 * entries_per_page + 3;
	pwq->pt._key = EPOLLIN;
	for (index = 0; index < count; index++) {
		pwq->pt._qproc(pipe.rfile, &wait, &pwq->pt);
		KUNIT_ASSERT_EQ(test, 0, pwq->error);
	}

	KUNIT_EXPECT_EQ(test, N_INLINE_POLL_ENTRIES, pwq->inline_index);
	KUNIT_EXPECT_EQ(test, count + 1, file_count(pipe.rfile));
	/* Each registration remains linked before the wake callback. */
	KUNIT_EXPECT_TRUE(test, waitqueue_active(&wait));

	observed = pwq->inline_index;
	for (page = pwq->table; page; page = page->next) {
		KUNIT_EXPECT_GT(test, page->entry - page->entries, 0);
		KUNIT_EXPECT_LE(test,
				(unsigned long)(page->entry - page->entries),
				entries_per_page);
		observed += page->entry - page->entries;
		pages++;
	}
	KUNIT_EXPECT_EQ(test, count, observed);
	KUNIT_EXPECT_EQ(test, 3U, pages);

	wake_up_interruptible_poll(&wait, EPOLLIN);
	KUNIT_EXPECT_EQ(test, 1, READ_ONCE(pwq->triggered));

	poll_freewait(pwq);
	/* Final release removes every linked wait entry. */
	KUNIT_EXPECT_FALSE(test, waitqueue_active(&wait));
	KUNIT_EXPECT_EQ(test, 1, file_count(pipe.rfile));
	poll_select_test_close_pipe(&pipe);
}

static noinline_for_stack void
poll_select_test_timeout_accuracy(struct kunit *test)
{
	struct timespec64 before;
	struct timespec64 after;
	struct timespec64 deadline;
	struct timespec64 timeout = {};
	u64 slack;
	u64 quiet;
	int old_nice;
	unsigned long saved_slack;
	int ret;

	ret = poll_select_set_timeout(&timeout, 0, 0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0, timeout.tv_sec);
	KUNIT_EXPECT_EQ(test, 0, timeout.tv_nsec);

	timeout.tv_sec = 11;
	timeout.tv_nsec = 22;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			poll_select_set_timeout(&timeout, -1, 0));
	KUNIT_EXPECT_EQ(test, 11, timeout.tv_sec);
	KUNIT_EXPECT_EQ(test, 22, timeout.tv_nsec);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			poll_select_set_timeout(&timeout, 0, NSEC_PER_SEC));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			poll_select_set_timeout(&timeout, 0, -1));

	ktime_get_ts64(&before);
	ret = poll_select_set_timeout(&timeout, 1, 500 * NSEC_PER_MSEC);
	ktime_get_ts64(&after);
	KUNIT_EXPECT_EQ(test, 0, ret);
	deadline = before;
	deadline.tv_sec += 1;
	deadline.tv_nsec += 500 * NSEC_PER_MSEC;
	if (deadline.tv_nsec >= NSEC_PER_SEC) {
		deadline.tv_nsec -= NSEC_PER_SEC;
		deadline.tv_sec++;
	}
	KUNIT_EXPECT_GE(test, timespec64_compare(&timeout, &deadline), 0);
	deadline = after;
	deadline.tv_sec += 1;
	deadline.tv_nsec += 500 * NSEC_PER_MSEC;
	if (deadline.tv_nsec >= NSEC_PER_SEC) {
		deadline.tv_nsec -= NSEC_PER_SEC;
		deadline.tv_sec++;
	}
	KUNIT_EXPECT_LE(test, timespec64_compare(&timeout, &deadline), 0);

	saved_slack = current->timer_slack_ns;
	old_nice = task_nice(current);
	current->timer_slack_ns = 0;
	ktime_get_ts64(&deadline);
	KUNIT_EXPECT_EQ(test, 0, select_estimate_accuracy(&deadline));

	current->timer_slack_ns = 123456;
	deadline.tv_sec -= 1;
	KUNIT_EXPECT_EQ(test, 123456, select_estimate_accuracy(&deadline));

	set_user_nice(current, 0);
	ktime_get_ts64(&deadline);
	deadline.tv_sec += 10;
	quiet = select_estimate_accuracy(&deadline);
	set_user_nice(current, 19);
	ktime_get_ts64(&deadline);
	deadline.tv_sec += 10;
	slack = select_estimate_accuracy(&deadline);
	set_user_nice(current, old_nice);
	KUNIT_EXPECT_GE(test, quiet, 9900000ULL);
	KUNIT_EXPECT_LE(test, quiet, 10000000ULL);
	KUNIT_EXPECT_GE(test, slack, 49500000ULL);
	KUNIT_EXPECT_LE(test, slack, 50000000ULL);
	KUNIT_EXPECT_GT(test, slack, quiet);

	deadline.tv_sec += 1000000;
	KUNIT_EXPECT_EQ(test, 100000000ULL,
			select_estimate_accuracy(&deadline));
	current->timer_slack_ns = saved_slack;
}

static noinline_for_stack void poll_select_test_select_state(struct kunit *test)
{
	struct poll_select_test_pipe pipe = {};
	struct timespec64 timeout = {};
	fd_set input = {};
	fd_set output = {};
	fd_set result = {};
	fd_set *sets;
	unsigned int invalid_fd;
	int was_pending;
	int ret;

	ret = poll_select_test_pipe(&pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_LT(test, pipe.rfd, __FD_SETSIZE);
	KUNIT_ASSERT_EQ(test, 0, poll_select_test_write_byte(pipe.wfile));

	sets = poll_select_test_map(test, 4 * sizeof(fd_set));
	memset(&input, 0, sizeof(input));
	set_bit(pipe.rfd, input.fds_bits);
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(sets, &input, sizeof(input)));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(sets + 1, &output, sizeof(output)));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(sets + 2, &output, sizeof(output)));

	ret = core_sys_select(pipe.rfd + 1, sets, NULL, NULL, &timeout);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_ASSERT_EQ(test, 0, copy_from_user(&result, sets, sizeof(result)));
	KUNIT_EXPECT_TRUE(test, test_bit(pipe.rfd, result.fds_bits));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			core_sys_select(-1, sets, NULL, NULL, &timeout));

	invalid_fd = get_unused_fd_flags(0);
	KUNIT_ASSERT_GE(test, invalid_fd, 0);
	put_unused_fd(invalid_fd);
	KUNIT_ASSERT_LT(test, invalid_fd, __FD_SETSIZE);
	memset(&input, 0, sizeof(input));
	set_bit(invalid_fd, input.fds_bits);
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(sets, &input, sizeof(input)));
	KUNIT_EXPECT_EQ(test, -EBADF,
			core_sys_select(invalid_fd + 1, sets, NULL, NULL,
					&timeout));

	was_pending = test_tsk_thread_flag(current, TIF_SIGPENDING);
	set_tsk_thread_flag(current, TIF_SIGPENDING);
	ret = core_sys_select(0, NULL, NULL, NULL, &timeout);
	if (!was_pending)
		clear_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, -ERESTARTNOHAND, ret);

	poll_select_test_close_pipe(&pipe);
}

struct poll_select_test_writer {
	struct completion started;
	struct file *file;
};

static int poll_select_test_writer(void *data)
{
	struct poll_select_test_writer *writer = data;
	int ret;

	wait_for_completion(&writer->started);
	msleep(30);
	ret = poll_select_test_write_byte(writer->file);
	return ret;
}

static noinline_for_stack void
poll_select_test_poll_ready_wake(struct kunit *test)
{
	struct poll_select_test_pipe pipe = {};
	struct poll_select_test_pipe timeout_pipe = {};
	struct poll_select_test_writer writer = {};
	struct timespec64 timeout = {};
	struct timespec64 deadline = {};
	struct pollfd pollfd = {
		.fd = -1,
		.events = POLLIN,
	};
	struct pollfd *upollfd;
	struct task_struct *task;
	int ret;

	ret = poll_select_test_pipe(&pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0, poll_select_test_write_byte(pipe.wfile));
	pollfd.fd = pipe.rfd;
	upollfd = poll_select_test_map(test, sizeof(*upollfd));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(upollfd, &pollfd, sizeof(pollfd)));
	ret = poll_select_kunit_do_sys_poll(upollfd, 1, &timeout);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(&pollfd, upollfd, sizeof(pollfd)));
	KUNIT_EXPECT_EQ(test, POLLIN, pollfd.revents);

	ret = poll_select_test_pipe(&timeout_pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	pollfd.fd = timeout_pipe.rfd;
	pollfd.revents = 0;
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(upollfd, &pollfd, sizeof(pollfd)));
	KUNIT_ASSERT_EQ(test, 0,
			poll_select_set_timeout(&deadline, 0,
						30 * NSEC_PER_MSEC));
	ret = poll_select_kunit_do_sys_poll(upollfd, 1, &deadline);
	KUNIT_EXPECT_EQ(test, 0, ret);

	poll_select_test_close_pipe(&timeout_pipe);

	ret = poll_select_test_pipe(&timeout_pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	pollfd.fd = timeout_pipe.rfd;
	pollfd.revents = 0;
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(upollfd, &pollfd, sizeof(pollfd)));
	KUNIT_ASSERT_EQ(test, 0, poll_select_set_timeout(&deadline, 2, 0));
	init_completion(&writer.started);
	writer.file = timeout_pipe.wfile;
	task = kthread_run(poll_select_test_writer, &writer,
			   "poll-select-writer");
	KUNIT_ASSERT_FALSE(test, IS_ERR(task));
	get_task_struct(task);
	complete(&writer.started);
	ret = poll_select_kunit_do_sys_poll(upollfd, 1, &deadline);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(&pollfd, upollfd, sizeof(pollfd)));
	KUNIT_EXPECT_EQ(test, POLLIN, pollfd.revents);

	poll_select_test_close_pipe(&timeout_pipe);
	poll_select_test_close_pipe(&pipe);
}

static noinline_for_stack void poll_select_test_poll_chunks(struct kunit *test)
{
	struct poll_select_test_pipe pipe = {};
	struct pollfd *pollfds;
	struct pollfd *upollfds;
	struct timespec64 timeout = {};
	unsigned long nofile;
	unsigned int nfds = POLL_SELECT_TEST_CHUNK_NFDS;
	unsigned int index;
	unsigned int limit;
	int ret;
	struct pollfd __user *bad = (struct pollfd __user *)PAGE_SIZE;

	ret = poll_select_test_pipe(&pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0, poll_select_test_write_byte(pipe.wfile));
	nofile = rlimit(RLIMIT_NOFILE);
	KUNIT_ASSERT_LE(test, nfds, nofile);

	pollfds = kunit_kzalloc(test, nfds * sizeof(*pollfds), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, pollfds);
	for (index = 0; index < nfds; index++) {
		pollfds[index].fd = pipe.rfd;
		pollfds[index].events = POLLIN;
	}
	upollfds = poll_select_test_map(test, nfds * sizeof(*pollfds));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(upollfds, pollfds,
				     nfds * sizeof(*pollfds)));
	ret = poll_select_kunit_do_sys_poll(upollfds, nfds, &timeout);
	KUNIT_EXPECT_EQ(test, nfds, ret);
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(pollfds, upollfds,
				       nfds * sizeof(*pollfds)));
	for (index = 0; index < nfds; index++)
		KUNIT_EXPECT_EQ(test, POLLIN, pollfds[index].revents);

	for (index = 0; index < nfds; index++)
		pollfds[index].fd = -1;
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(upollfds, pollfds,
				     nfds * sizeof(*pollfds)));
	KUNIT_EXPECT_EQ(test, 0,
			poll_select_kunit_do_sys_poll(upollfds, nfds,
						      &timeout));

	KUNIT_EXPECT_EQ(test, 0,
			poll_select_kunit_do_sys_poll(NULL, 0, &timeout));
	ret = poll_select_kunit_do_sys_poll(bad, 1, &timeout);
	KUNIT_EXPECT_EQ(test, -EFAULT, ret);
	if (nofile < UINT_MAX) {
		limit = (unsigned int)nofile + 1;
		ret = poll_select_kunit_do_sys_poll(bad, limit, &timeout);
		KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	}

	poll_select_test_close_pipe(&pipe);
}

static noinline_for_stack void poll_select_test_restart(struct kunit *test)
{
	struct poll_select_test_pipe pipe = {};
	struct restart_block restart = {};
	struct pollfd pollfd = {
		.fd = -1,
		.events = POLLIN,
	};
	struct pollfd *upollfd;
	int was_pending;
	int ret;

	ret = poll_select_test_pipe(&pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	pollfd.fd = pipe.rfd;
	upollfd = poll_select_test_map(test, sizeof(*upollfd));
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(upollfd, &pollfd, sizeof(pollfd)));

	restart.poll.ufds = upollfd;
	restart.poll.nfds = 1;
	restart.poll.has_timeout = 1;
	restart.fn = do_no_restart_syscall;
	was_pending = test_tsk_thread_flag(current, TIF_SIGPENDING);
	set_tsk_thread_flag(current, TIF_SIGPENDING);
	ret = poll_select_kunit_restart_poll(&restart);
	if (!was_pending)
		clear_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, -ERESTART_RESTARTBLOCK, ret);
	KUNIT_EXPECT_TRUE(test, restart.fn != do_no_restart_syscall);

	restart.fn = do_no_restart_syscall;
	restart.poll.has_timeout = 1;
	ret = poll_select_kunit_restart_poll(&restart);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_TRUE(test, restart.fn == do_no_restart_syscall);

	KUNIT_ASSERT_EQ(test, 0, poll_select_test_write_byte(pipe.wfile));
	restart.poll.has_timeout = 0;
	set_tsk_thread_flag(current, TIF_SIGPENDING);
	ret = poll_select_kunit_restart_poll(&restart);
	if (!was_pending)
		clear_tsk_thread_flag(current, TIF_SIGPENDING);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_TRUE(test, restart.fn == do_no_restart_syscall);

	poll_select_test_close_pipe(&pipe);
}

#ifdef CONFIG_COMPAT
struct poll_select_test_compat_io {
	compat_ulong_t in;
	compat_ulong_t out;
	compat_ulong_t ex;
	struct old_timeval32 tv;
	struct __kernel_timespec ts64;
	struct old_timespec32 tsp32;
	compat_sigset_t sig;
	struct {
		compat_uptr_t mask;
		compat_size_t size;
	} argpack;
};

static noinline_for_stack void poll_select_test_compat(struct kunit *test)
{
	struct poll_select_test_pipe pipe = {};
	struct poll_select_test_compat_io local = {};
	struct poll_select_test_compat_io *user;
	unsigned long address;
	unsigned int words;
	int ret;

	ret = poll_select_test_pipe(&pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_LT(test, pipe.rfd, BITS_PER_TYPE(compat_ulong_t));
	KUNIT_ASSERT_EQ(test, 0, poll_select_test_write_byte(pipe.wfile));
	/* clang-format off */
	address = kunit_vm_mmap(test, NULL, 0x10000000, PAGE_SIZE,
				PROT_READ | PROT_WRITE,
				MAP_ANONYMOUS | MAP_PRIVATE |
				MAP_FIXED_NOREPLACE, 0);
	/* clang-format on */
	user = (void *)address;
	KUNIT_ASSERT_EQ(test, 0x10000000UL, (unsigned long)user);

	local.in = BIT(pipe.rfd);
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(user, &local, sizeof(local)));
	words = pipe.rfd + 1;
	ret = poll_select_kunit_compat_select(words, &user->in, NULL, NULL,
					      &user->tv);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(&local.in, &user->in, sizeof(local.in)));
	KUNIT_EXPECT_EQ(test, BIT(pipe.rfd), local.in);

	local.tsp32.tv_nsec = NSEC_PER_SEC;
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user(&user->tsp32, &local.tsp32,
				     sizeof(user->tsp32)));
	ret = poll_select_kunit_compat_pselect(words, &user->in, NULL, NULL,
					       &user->tsp32, NULL,
					       PT_OLD_TIMESPEC);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);

	memset(&local, 0, sizeof(local));
	local.in = BIT(pipe.rfd);
	local.argpack.mask = (compat_uptr_t)(uintptr_t)&user->sig;
	local.argpack.size = sizeof(user->sig);
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(user, &local, sizeof(local)));
	ret = poll_select_kunit_compat_pselect(words, &user->in, NULL, NULL,
					       &user->ts64, &user->argpack,
					       PT_TIMESPEC);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(&local.in, &user->in, sizeof(local.in)));
	KUNIT_EXPECT_EQ(test, BIT(pipe.rfd), local.in);

	poll_select_test_close_pipe(&pipe);
}
#else
static noinline_for_stack void poll_select_test_compat(struct kunit *test)
{
	kunit_skip(test, "CONFIG_COMPAT is disabled");
}
#endif

struct poll_select_test_worker {
	struct completion done;
	atomic_t errors;
	u32 round;
	u32 stage;
	int result;
};

struct poll_select_test_workers {
	struct poll_select_test_worker workers[POLL_SELECT_TEST_WORKERS];
	struct task_struct *tasks[POLL_SELECT_TEST_WORKERS];
};

struct poll_select_test_worker_args {
	struct poll_select_test_worker *worker;
};

static noinline_for_stack int
poll_select_test_worker_round(struct poll_select_test_worker *worker)
{
	struct poll_select_test_pipe pipe = {};
	struct poll_select_fd_set fds = {};
	unsigned long storage[POLL_STACK_ALLOC / sizeof(unsigned long)] = {};
	struct poll_list *poll = (struct poll_list *)storage;
	struct timespec64 timeout = {};
	unsigned long in[BITS_TO_LONGS(__FD_SETSIZE)] = {};
	unsigned long out[BITS_TO_LONGS(__FD_SETSIZE)] = {};
	unsigned long ex[BITS_TO_LONGS(__FD_SETSIZE)] = {};
	unsigned long res_in[BITS_TO_LONGS(__FD_SETSIZE)] = {};
	unsigned long res_out[BITS_TO_LONGS(__FD_SETSIZE)] = {};
	unsigned long res_ex[BITS_TO_LONGS(__FD_SETSIZE)] = {};
	int ret;

	ret = poll_select_test_pipe(&pipe);
	if (ret) {
		worker->stage = 1;
		worker->result = ret;
		return ret;
	}
	if (pipe.rfd >= __FD_SETSIZE) {
		worker->stage = 1;
		worker->result = -EMFILE;
		poll_select_test_close_pipe(&pipe);
		return -EMFILE;
	}
	ret = poll_select_test_write_byte(pipe.wfile);
	if (ret) {
		worker->stage = 2;
		worker->result = ret;
		poll_select_test_close_pipe(&pipe);
		return ret;
	}

	set_bit(pipe.rfd, in);
	fds.in = in;
	fds.out = out;
	fds.ex = ex;
	fds.res_in = res_in;
	fds.res_out = res_out;
	fds.res_ex = res_ex;
	ret = poll_select_kunit_do_select(pipe.rfd + 1, &fds, &timeout);
	if (ret != 1) {
		worker->stage = 3;
		worker->result = ret;
		poll_select_test_close_pipe(&pipe);
		return -EIO;
	}

	poll->next = NULL;
	poll->len = 1;
	poll->entries[0].fd = pipe.rfd;
	poll->entries[0].events = POLLIN;
	ret = poll_select_kunit_do_poll(poll, &timeout);
	if (ret != 1) {
		worker->stage = 4;
		worker->result = ret;
		poll_select_test_close_pipe(&pipe);
		return -EIO;
	}
	if (poll->entries[0].revents != POLLIN) {
		worker->stage = 5;
		worker->result = poll->entries[0].revents;
		poll_select_test_close_pipe(&pipe);
		return -EIO;
	}

	poll_select_test_close_pipe(&pipe);
	return 0;
}

static int poll_select_test_worker(void *data)
{
	struct poll_select_test_worker_args *args = data;
	struct poll_select_test_worker *worker = args->worker;
	unsigned int round;

	for (round = 0; round < POLL_SELECT_TEST_ROUNDS; round++) {
		if (poll_select_test_worker_round(worker)) {
			atomic_inc(&worker->errors);
			worker->round = round;
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule_timeout_uninterruptible(1);
	return 0;
}

static noinline_for_stack void poll_select_test_concurrent(struct kunit *test)
{
	struct poll_select_test_workers workers = {};
	struct poll_select_test_worker_args args[POLL_SELECT_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	for (index = 0; index < POLL_SELECT_TEST_WORKERS; index++) {
		init_completion(&workers.workers[index].done);
		atomic_set(&workers.workers[index].errors, 0);
		args[index].worker = &workers.workers[index];
		workers.tasks[index] =
			kthread_run(poll_select_test_worker, &args[index],
				    "poll-select-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(workers.tasks[index]));
		get_task_struct(workers.tasks[index]);
	}

	for (index = 0; index < POLL_SELECT_TEST_WORKERS; index++)
		if (!wait_for_completion_timeout(&workers.workers[index].done,
						 POLL_SELECT_TEST_TIMEOUT))
			timed_out = true;

	for (index = 0; index < POLL_SELECT_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0,
				kthread_stop_put(workers.tasks[index]));
		KUNIT_EXPECT_EQ_MSG(test, 0,
				    atomic_read(&workers.workers[index].errors),
				    "worker=%u round=%u stage=%u result=%d",
				    index, workers.workers[index].round,
				    workers.workers[index].stage,
				    workers.workers[index].result);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_POLL_SELECT_STATE

static void poll_select_test_expect_count(struct kunit *test, u32 entry,
					  u32 entry_count, u32 progress_count,
					  u32 rollback_count,
					  u32 complete_count)
{
	static const u32 stages[] = {
		RUST_POLL_SELECT_TEST_STAGE_ENTRY,
		RUST_POLL_SELECT_TEST_STAGE_PROGRESS,
		RUST_POLL_SELECT_TEST_STAGE_ROLLBACK,
		RUST_POLL_SELECT_TEST_STAGE_COMPLETE,
	};
	const u32 expected[] = {
		entry_count,
		progress_count,
		rollback_count,
		complete_count,
	};
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(stages); index++)
		KUNIT_EXPECT_EQ(test, expected[index],
				rust_poll_select_test_count(entry,
							    stages[index]));
}

static void poll_select_test_arm(u32 entry, bool inject, u32 stage)
{
	rust_poll_select_test_scope(true);
	rust_poll_select_test_reset();
	if (inject)
		rust_poll_select_test_fail_next(entry, stage);
	rust_poll_select_test_capture(true);
}

static noinline_for_stack void
poll_select_test_native_accuracy(struct kunit *test, bool inject, u32 stage)
{
	struct timespec64 deadline;
	unsigned long saved_slack = current->timer_slack_ns;
	u64 result;

	current->timer_slack_ns = 0;
	ktime_get_ts64(&deadline);
	poll_select_test_arm(RUST_POLL_SELECT_TEST_ENTRY_ACCURACY, inject,
			     stage);
	result = select_estimate_accuracy(&deadline);
	current->timer_slack_ns = saved_slack;
	KUNIT_EXPECT_EQ(test, 0ULL, result);
}

static noinline_for_stack void
poll_select_test_native_init(struct kunit *test, bool inject, u32 stage)
{
	struct poll_wqueues pwq;

	memset(&pwq, 0xa5, sizeof(pwq));
	poll_select_test_arm(RUST_POLL_SELECT_TEST_ENTRY_INIT, inject, stage);
	poll_initwait(&pwq);
	if (inject) {
		KUNIT_EXPECT_EQ(test, 0xa5, *(unsigned char *)&pwq);
	} else {
		KUNIT_EXPECT_NOT_NULL(test, pwq.pt._qproc);
		KUNIT_EXPECT_EQ(test, 0, pwq.error);
		KUNIT_EXPECT_NULL(test, pwq.table);
	}
}

static noinline_for_stack void
poll_select_test_native_free(struct kunit *test, bool inject, u32 stage)
{
	struct poll_wqueues pwq = {};

	poll_initwait(&pwq);
	poll_select_test_arm(RUST_POLL_SELECT_TEST_ENTRY_FREE, inject, stage);
	poll_freewait(&pwq);
}

static noinline_for_stack void
poll_select_test_native_timeout(struct kunit *test, bool inject, u32 stage)
{
	struct timespec64 deadline = {
		.tv_sec = 11,
		.tv_nsec = 22,
	};
	int ret;

	poll_select_test_arm(RUST_POLL_SELECT_TEST_ENTRY_TIMEOUT, inject,
			     stage);
	ret = poll_select_set_timeout(&deadline, 0, 0);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
	if (inject) {
		KUNIT_EXPECT_EQ(test, 11, deadline.tv_sec);
		KUNIT_EXPECT_EQ(test, 22, deadline.tv_nsec);
	} else {
		KUNIT_EXPECT_EQ(test, 0, deadline.tv_sec);
		KUNIT_EXPECT_EQ(test, 0, deadline.tv_nsec);
	}
}

static noinline_for_stack void
poll_select_test_native_select(struct kunit *test, bool inject, u32 stage)
{
	struct timespec64 deadline = {};
	int ret;

	poll_select_test_arm(RUST_POLL_SELECT_TEST_ENTRY_SELECT, inject, stage);
	ret = core_sys_select(0, NULL, NULL, NULL, &deadline);
	KUNIT_EXPECT_EQ(test, inject ? -ENOMEM : 0, ret);
}

static noinline_for_stack void poll_select_test_native_done(struct kunit *test,
							    u32 entry,
							    bool inject,
							    u32 stage)
{
	u32 progress = 1;

	if (inject && stage == RUST_POLL_SELECT_TEST_STAGE_ENTRY)
		progress = 0;
	rust_poll_select_test_capture(false);
	poll_select_test_expect_count(test, entry, 1, progress, inject,
				      !inject);
	KUNIT_EXPECT_EQ(test, inject ? 1U : 0U,
			rust_poll_select_test_failure_count());
}

static noinline_for_stack void poll_select_test_native_call(struct kunit *test,
							    u32 entry,
							    bool inject,
							    u32 stage)
{
	switch (entry) {
	case RUST_POLL_SELECT_TEST_ENTRY_ACCURACY:
		poll_select_test_native_accuracy(test, inject, stage);
		break;
	case RUST_POLL_SELECT_TEST_ENTRY_INIT:
		poll_select_test_native_init(test, inject, stage);
		break;
	case RUST_POLL_SELECT_TEST_ENTRY_FREE:
		poll_select_test_native_free(test, inject, stage);
		break;
	case RUST_POLL_SELECT_TEST_ENTRY_TIMEOUT:
		poll_select_test_native_timeout(test, inject, stage);
		break;
	case RUST_POLL_SELECT_TEST_ENTRY_SELECT:
		poll_select_test_native_select(test, inject, stage);
		break;
	default:
		KUNIT_FAIL(test, "unknown direct entry %u", entry);
		return;
	}

	poll_select_test_native_done(test, entry, inject, stage);
}

static noinline_for_stack void
poll_select_test_native_entries(struct kunit *test)
{
	u32 entry;

	for (entry = 1; entry <= RUST_POLL_SELECT_TEST_ENTRY_COUNT; entry++)
		poll_select_test_native_call(test, entry, false, 0);
}

static noinline_for_stack void
poll_select_test_native_failures(struct kunit *test)
{
	u32 entry;
	u32 stage;

	for (entry = 1; entry <= RUST_POLL_SELECT_TEST_ENTRY_COUNT; entry++)
		for (stage = RUST_POLL_SELECT_TEST_STAGE_ENTRY;
		     stage <= RUST_POLL_SELECT_TEST_STAGE_PROGRESS; stage++)
			poll_select_test_native_call(test, entry, true, stage);
}

static noinline_for_stack void poll_select_test_native_order(struct kunit *test)
{
	static const u32 expected_trace[] = {
		RUST_POLL_SELECT_TEST_TRACE_TIMEOUT,
		RUST_POLL_SELECT_TEST_TRACE_SELECT_INIT,
		RUST_POLL_SELECT_TEST_TRACE_TIME,
		RUST_POLL_SELECT_TEST_TRACE_SELECT_POLL,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_ALLOC,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_FILE,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_ADD,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_REMOVE,
		RUST_POLL_SELECT_TEST_TRACE_SELECT_FREE,
		RUST_POLL_SELECT_TEST_TRACE_SELECT_INIT,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_ALLOC,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_FILE,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_ADD,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_WAKE,
		RUST_POLL_SELECT_TEST_TRACE_WAIT_REMOVE,
		RUST_POLL_SELECT_TEST_TRACE_SELECT_FREE,
		RUST_POLL_SELECT_TEST_TRACE_TIMEOUT,
		RUST_POLL_SELECT_TEST_TRACE_SELECT_INIT,
		RUST_POLL_SELECT_TEST_TRACE_SELECT_FREE,
		RUST_POLL_SELECT_TEST_TRACE_FINISH,
	};
	struct poll_select_test_pipe pipe = {};
	struct wait_queue_head wait = {};
	struct poll_wqueues pwq = {};
	struct timespec64 deadline = {};
	struct __kernel_old_timeval tv = {};
	struct __kernel_old_timeval *utv;
	fd_set input = {};
	fd_set *sets;
	u32 count;
	unsigned int index;
	unsigned long saved_slack = current->timer_slack_ns;
	int ret;

	ret = poll_select_test_pipe(&pipe);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0, poll_select_test_write_byte(pipe.wfile));
	KUNIT_ASSERT_LT(test, pipe.rfd, __FD_SETSIZE);
	sets = poll_select_test_map(test, sizeof(fd_set));
	utv = poll_select_test_map(test, sizeof(*utv));
	memset(&input, 0, sizeof(input));
	set_bit(pipe.rfd, input.fds_bits);
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(sets, &input, sizeof(input)));
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(utv, &tv, sizeof(tv)));
	init_waitqueue_head(&wait);
	current->timer_slack_ns = 0;

	rust_poll_select_test_scope(true);
	rust_poll_select_test_reset();
	rust_poll_select_test_capture(true);
	KUNIT_ASSERT_EQ(test, 0, poll_select_set_timeout(&deadline, 1, 0));
	KUNIT_ASSERT_EQ(test, 1,
			core_sys_select(pipe.rfd + 1, sets, NULL, NULL,
					&deadline));

	poll_initwait(&pwq);
	pwq.pt._key = EPOLLIN;
	pwq.pt._qproc(pipe.rfile, &wait, &pwq.pt);
	wake_up_interruptible_poll(&wait, EPOLLIN);
	poll_freewait(&pwq);

	KUNIT_ASSERT_EQ(test, 0,
			rust_poll_select_kern_select(0, NULL, NULL, NULL, utv));
	rust_poll_select_test_capture(false);
	current->timer_slack_ns = saved_slack;

	count = rust_poll_select_test_trace_count();
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected_trace), count);
	for (index = 0; index < min_t(u32, count, ARRAY_SIZE(expected_trace));
	     index++)
		KUNIT_EXPECT_EQ_MSG(test, expected_trace[index],
				    rust_poll_select_test_trace_at(index),
				    "trace[%u]", index);
	poll_select_test_expect_count(test, RUST_POLL_SELECT_TEST_ENTRY_TIMEOUT,
				      1, 1, 0, 1);
	poll_select_test_expect_count(test, RUST_POLL_SELECT_TEST_ENTRY_INIT, 1,
				      1, 0, 1);
	poll_select_test_expect_count(test, RUST_POLL_SELECT_TEST_ENTRY_FREE, 1,
				      1, 0, 1);
	poll_select_test_expect_count(test, RUST_POLL_SELECT_TEST_ENTRY_SELECT,
				      1, 1, 0, 1);
	poll_select_test_close_pipe(&pipe);
}

#endif

static struct kunit_case poll_select_test_cases[] = {
	KUNIT_CASE(poll_select_test_wait_table),
	KUNIT_CASE(poll_select_test_timeout_accuracy),
	KUNIT_CASE(poll_select_test_select_state),
	KUNIT_CASE(poll_select_test_poll_ready_wake),
	KUNIT_CASE(poll_select_test_poll_chunks),
	KUNIT_CASE(poll_select_test_restart),
	KUNIT_CASE(poll_select_test_compat),
	KUNIT_CASE(poll_select_test_concurrent),
#ifdef CONFIG_RUST_POLL_SELECT_STATE
	KUNIT_CASE(poll_select_test_native_entries),
	KUNIT_CASE(poll_select_test_native_failures),
	KUNIT_CASE(poll_select_test_native_order),
#endif
	{}
};

static struct kunit_suite poll_select_test_suite = {
	.name = "poll_select_state",
	.test_cases = poll_select_test_cases,
};

kunit_test_suite(poll_select_test_suite);
