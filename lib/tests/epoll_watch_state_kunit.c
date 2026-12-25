// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/eventpoll-watch-rust.h>
#include <linux/eventpoll.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/file-lifecycle-rust.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/pipe_fs_i.h>
#include <linux/sched.h>

#define EPOLL_WATCH_TEST_WORKERS 4
#define EPOLL_WATCH_TEST_ITERATIONS 64
#define EPOLL_WATCH_TEST_TIMEOUT (5 * HZ)

struct epoll_watch_test_pipe {
	int rfd;
	int wfd;
	struct file *rfile;
	struct file *wfile;
};

struct epoll_watch_test_worker {
	struct file *epfile;
	struct file *target;
	int target_fd;
	int iterations;
	struct completion done;
	atomic_t errors;
};

static int epoll_watch_test_close_sync(int fd)
{
	struct file *file = file_close_fd(fd);

	if (!file)
		return -EBADF;
	/*
	 * The fds used by this suite carry no flush callback. Forcing final
	 * close here lets the cases observe eventpoll's close ordering without
	 * depending on task-work delivery after the KUnit task returns.
	 */
	fput_close_sync(file);
	return 0;
}

static void epoll_watch_test_close_action(void *data)
{
	int fd = (int)(uintptr_t)data - 1;

	epoll_watch_test_close_sync(fd);
}

static void epoll_watch_test_file_put_action(void *data)
{
	fput(data);
}

static void *epoll_watch_test_fd_token(int fd)
{
	return (void *)(uintptr_t)(fd + 1);
}

static int epoll_watch_test_track_fd(struct kunit *test, int fd)
{
	return kunit_add_action_or_reset(test, epoll_watch_test_close_action,
					 epoll_watch_test_fd_token(fd));
}

static int epoll_watch_test_track_file_put(struct kunit *test,
					   struct file *file)
{
	return kunit_add_action_or_reset(test, epoll_watch_test_file_put_action,
					 file);
}

static int epoll_watch_test_close_tracked_fd(struct kunit *test, int fd)
{
	kunit_remove_action(test, epoll_watch_test_close_action,
			    epoll_watch_test_fd_token(fd));
	return epoll_watch_test_close_sync(fd);
}

static int epoll_watch_test_create_epoll(struct kunit *test)
{
	int fd;
	int ret;

	fd = epoll_watch_state_test_bridge(EPOLL_WATCH_BRIDGE_CREATE, 0, 0,
					   EPOLL_CLOEXEC);
	if (fd < 0)
		return fd;
	ret = epoll_watch_test_track_fd(test, fd);
	if (ret)
		return ret;
	return fd;
}

static int epoll_watch_test_create_pipe(struct kunit *test,
					struct epoll_watch_test_pipe *pipe)
{
	struct file *files[2];
	int ret;

	memset(pipe, 0, sizeof(*pipe));
	ret = create_pipe_files(files, O_CLOEXEC);
	if (ret)
		return ret;

	pipe->rfile = files[0];
	pipe->wfile = files[1];
	pipe->rfd = get_unused_fd_flags(O_CLOEXEC);
	if (pipe->rfd < 0) {
		ret = pipe->rfd;
		fput(files[0]);
		fput(files[1]);
		return ret;
	}
	fd_install(pipe->rfd, files[0]);
	ret = epoll_watch_test_track_fd(test, pipe->rfd);
	if (ret) {
		fput(files[1]);
		return ret;
	}

	pipe->wfd = get_unused_fd_flags(O_CLOEXEC);
	if (pipe->wfd < 0) {
		ret = pipe->wfd;
		fput(files[1]);
		return ret;
	}
	fd_install(pipe->wfd, files[1]);
	ret = epoll_watch_test_track_fd(test, pipe->wfd);
	if (ret)
		return ret;
	return 0;
}

static int epoll_watch_test_ctl(int epfd, int op, int fd, u32 events, u64 data)
{
	struct epoll_event event = {
		.events = events,
		.data = data,
	};

	return do_epoll_ctl(epfd, op, fd, &event, false);
}

static long epoll_watch_test_count(int epfd)
{
	return epoll_watch_state_test_bridge(EPOLL_WATCH_BRIDGE_COUNT, epfd, 0,
					     0);
}

static long epoll_watch_test_event(int epfd, int target)
{
	return epoll_watch_state_test_bridge(EPOLL_WATCH_BRIDGE_EVENT, epfd,
					     target, 0);
}

static long epoll_watch_test_user_watches(int epfd)
{
	return epoll_watch_state_test_bridge(EPOLL_WATCH_BRIDGE_USER_WATCHES,
					     epfd, 0, 0);
}

static long epoll_watch_test_file_has_ep(int epfd, int target)
{
	return epoll_watch_state_test_bridge(EPOLL_WATCH_BRIDGE_FILE_HAS_EP,
					     epfd, target, 0);
}

static long epoll_watch_test_ready_count(int epfd)
{
	return epoll_watch_state_test_bridge(EPOLL_WATCH_BRIDGE_READY_COUNT,
					     epfd, 0, 0);
}

static long epoll_watch_test_has_pollwait(int epfd, int target)
{
	return epoll_watch_state_test_bridge(EPOLL_WATCH_BRIDGE_POLLWAIT, epfd,
					     target, 0);
}

static int epoll_watch_test_write_byte(struct file *file)
{
	loff_t pos = 0;
	char value = 'x';

	return kernel_write(file, &value, 1, &pos) == 1 ? 0 : -EIO;
}

static void epoll_watch_test_add_modify_delete(struct kunit *test)
{
	struct epoll_watch_test_pipe pipe;
	long base;
	int epfd;

	epfd = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, epfd, 0);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_create_pipe(test, &pipe));
	base = epoll_watch_test_user_watches(epfd);

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0x1234));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, EPOLLIN | EPOLLERR | EPOLLHUP,
			(u32)epoll_watch_test_event(epfd, pipe.rfd));
	KUNIT_EXPECT_EQ(test, base + 1, epoll_watch_test_user_watches(epfd));

	KUNIT_EXPECT_EQ(test, -EEXIST,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0x5678));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_MOD, pipe.rfd,
					     EPOLLOUT, 0x5678));
	KUNIT_EXPECT_EQ(test, EPOLLOUT | EPOLLERR | EPOLLHUP,
			(u32)epoll_watch_test_event(epfd, pipe.rfd));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_DEL, pipe.rfd, 0,
					     0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));

	KUNIT_EXPECT_EQ(test, -ENOENT,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_DEL, pipe.rfd, 0,
					     0));
	KUNIT_EXPECT_EQ(test, -ENOENT,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_MOD, pipe.rfd,
					     EPOLLIN, 0));
}

static void epoll_watch_test_readiness_publish(struct kunit *test)
{
	struct epoll_watch_test_pipe pipe;
	int epfd;

	epfd = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, epfd, 0);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_create_pipe(test, &pipe));

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 1));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_has_pollwait(epfd, pipe.rfd));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_ready_count(epfd));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_write_byte(pipe.wfile));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_ready_count(epfd));

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_DEL, pipe.rfd, 0,
					     0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_ready_count(epfd));

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.wfd,
					     EPOLLOUT, 2));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_ready_count(epfd));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_DEL, pipe.wfd, 0,
					     0));
}

static void epoll_watch_test_request_policy(struct kunit *test)
{
	struct epoll_watch_test_pipe pipe;
	int outer;
	int nested;
	long base;

	outer = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, outer, 0);
	nested = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, nested, 0);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_create_pipe(test, &pipe));
	base = epoll_watch_test_user_watches(outer);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			epoll_watch_test_ctl(outer, EPOLL_CTL_ADD, outer,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			epoll_watch_test_ctl(outer, 99, pipe.rfd, EPOLLIN, 0));

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(outer, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN | EPOLLEXCLUSIVE, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			epoll_watch_test_ctl(outer, EPOLL_CTL_MOD, pipe.rfd,
					     EPOLLIN | EPOLLEXCLUSIVE, 0));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			epoll_watch_test_ctl(outer, EPOLL_CTL_ADD, nested,
					     EPOLLIN | EPOLLEXCLUSIVE, 0));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(outer, EPOLL_CTL_DEL, pipe.rfd, 0,
					     0));

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(outer, EPOLL_CTL_ADD, nested,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(outer));
	KUNIT_EXPECT_EQ(test, -ELOOP,
			epoll_watch_test_ctl(nested, EPOLL_CTL_ADD, outer,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(nested));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(outer, EPOLL_CTL_DEL, nested, 0,
					     0));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(outer));
}

static void epoll_watch_test_close_watched_file(struct kunit *test)
{
	struct epoll_watch_test_pipe pipe;
	int first;
	int second;
	long base;

	first = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, first, 0);
	second = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, second, 0);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_create_pipe(test, &pipe));
	base = epoll_watch_test_user_watches(first);

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(first, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 1));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(second, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 2));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(first));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(second));
	KUNIT_EXPECT_EQ(test, base + 2, epoll_watch_test_user_watches(first));

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_close_tracked_fd(test, pipe.rfd));
	pipe.rfd = -1;
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(first));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(second));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(first));
}

static void epoll_watch_test_close_eventpoll(struct kunit *test)
{
	struct epoll_watch_test_pipe pipe;
	int epfd;
	int observer;
	long base;

	epfd = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, epfd, 0);
	observer = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, observer, 0);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_create_pipe(test, &pipe));
	base = epoll_watch_test_user_watches(observer);

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 1));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.wfd,
					     EPOLLIN, 2));
	KUNIT_EXPECT_EQ(test, 1,
			epoll_watch_test_file_has_ep(observer, pipe.rfd));
	KUNIT_EXPECT_EQ(test, 1,
			epoll_watch_test_file_has_ep(observer, pipe.wfd));
	KUNIT_EXPECT_EQ(test, base + 2,
			epoll_watch_test_user_watches(observer));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_write_byte(pipe.wfile));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_ready_count(epfd));

	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_close_tracked_fd(test, epfd));
	epfd = -1;
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_file_has_ep(observer, pipe.rfd));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_file_has_ep(observer, pipe.wfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(observer));
}

static int epoll_watch_test_worker(void *data)
{
	struct epoll_watch_test_worker *worker = data;
	struct epoll_key key = {
		.file = worker->target,
		.fd = worker->target_fd,
	};
	int index;

	for (index = 0; index < worker->iterations; index++) {
		struct epoll_event event = {
			.events = (index & 1) ? EPOLLOUT : EPOLLIN,
			.data = index,
		};
		int ret;

		ret = do_epoll_ctl_file(worker->epfile, EPOLL_CTL_ADD, &key,
					&event, false);
		if (ret)
			atomic_inc(&worker->errors);
		event.events = (index & 1) ? EPOLLIN : EPOLLOUT;
		ret = do_epoll_ctl_file(worker->epfile, EPOLL_CTL_MOD, &key,
					&event, false);
		if (ret)
			atomic_inc(&worker->errors);
		ret = do_epoll_ctl_file(worker->epfile, EPOLL_CTL_DEL, &key,
					&event, false);
		if (ret)
			atomic_inc(&worker->errors);
	}
	complete(&worker->done);
	return 0;
}

static void epoll_watch_test_concurrent_updates(struct kunit *test)
{
	struct epoll_watch_test_pipe pipes[EPOLL_WATCH_TEST_WORKERS];
	struct epoll_watch_test_worker workers[EPOLL_WATCH_TEST_WORKERS] = {};
	struct task_struct *tasks[EPOLL_WATCH_TEST_WORKERS] = {};
	struct file *epfile;
	long base;
	int epfd;
	int index;
	bool timed_out = false;

	if (num_online_cpus() < EPOLL_WATCH_TEST_WORKERS)
		kunit_skip(test, "requires at least four online CPUs");

	epfd = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, epfd, 0);
	base = epoll_watch_test_user_watches(epfd);
	epfile = fget(epfd);
	KUNIT_ASSERT_NOT_NULL(test, epfile);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_track_file_put(test, epfile));

	for (index = 0; index < EPOLL_WATCH_TEST_WORKERS; index++) {
		struct file *target;

		KUNIT_ASSERT_EQ(test, 0,
				epoll_watch_test_create_pipe(test,
							     &pipes[index]));
		target = fget(pipes[index].rfd);
		KUNIT_ASSERT_NOT_NULL(test, target);
		KUNIT_ASSERT_EQ(test, 0,
				epoll_watch_test_track_file_put(test, target));
		workers[index].epfile = epfile;
		workers[index].target = target;
		workers[index].target_fd = pipes[index].rfd;
		workers[index].iterations = EPOLL_WATCH_TEST_ITERATIONS;
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		tasks[index] = kthread_run(epoll_watch_test_worker,
					   &workers[index], "epoll-watch-%d",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < EPOLL_WATCH_TEST_WORKERS; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 EPOLL_WATCH_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < EPOLL_WATCH_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));
}

#ifdef CONFIG_RUST_EPOLL_WATCH_STATE
static void epoll_watch_test_expect_stage(struct kunit *test,
					  unsigned int stage)
{
	unsigned int count;

	count = rust_epoll_watch_state_test_count(stage);
	KUNIT_EXPECT_GE(test, count, 1);
}

static void epoll_watch_test_failure_entries(struct kunit *test)
{
	struct epoll_watch_test_pipe pipe;
	struct epoll_watch_test_pipe release_pipe;
	struct eventpoll dummy = {};
	struct file *epfile;
	struct eventpoll *ep;
	unsigned int stage;
	long base;
	int epfd;

	epfd = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, epfd, 0);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_create_pipe(test, &pipe));
	KUNIT_ASSERT_EQ(test, 0,
			epoll_watch_test_create_pipe(test, &release_pipe));
	base = epoll_watch_test_user_watches(epfd);
	rust_epoll_watch_state_test_reset();

	stage = EPOLL_WATCH_TEST_STAGE_CTL;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));

	stage = EPOLL_WATCH_TEST_STAGE_CTL_FILE;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));

	stage = EPOLL_WATCH_TEST_STAGE_INSERT;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));

	{
		struct file *release_file = fget(release_pipe.wfd);

		KUNIT_ASSERT_NOT_NULL(test, release_file);
		stage = EPOLL_WATCH_TEST_STAGE_RELEASE_FILE;
		rust_epoll_watch_state_test_fail_next(stage);
		eventpoll_release_file(release_file);
		fput(release_file);
	}

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0x10));
	stage = EPOLL_WATCH_TEST_STAGE_MODIFY;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EIO,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_MOD, pipe.rfd,
					     EPOLLOUT, 0x20));
	KUNIT_EXPECT_EQ(test, EPOLLIN | EPOLLERR | EPOLLHUP,
			(u32)epoll_watch_test_event(epfd, pipe.rfd));

	stage = EPOLL_WATCH_TEST_STAGE_REMOVE;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_DEL, pipe.rfd, 0,
					     0));
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_DEL, pipe.rfd, 0,
					     0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));

	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0x30));
	epfile = fget(epfd);
	KUNIT_ASSERT_NOT_NULL(test, epfile);
	ep = epfile->private_data;
	stage = EPOLL_WATCH_TEST_STAGE_DRAIN_POLLWAITS;
	rust_epoll_watch_state_test_fail_next(stage);
	ep_drain_pollwaits(ep);
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(epfd));
	stage = EPOLL_WATCH_TEST_STAGE_DRAIN_TREE;
	rust_epoll_watch_state_test_fail_next(stage);
	ep_drain_tree(ep);
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(epfd));
	stage = EPOLL_WATCH_TEST_STAGE_CLEAR_AND_PUT;
	rust_epoll_watch_state_test_fail_next(stage);
	ep_clear_and_put(ep);
	KUNIT_EXPECT_EQ(test, 1, epoll_watch_test_count(epfd));
	fput(epfile);
	KUNIT_EXPECT_EQ(test, 0,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_DEL, pipe.rfd, 0,
					     0));

	stage = EPOLL_WATCH_TEST_STAGE_FREE;
	rust_epoll_watch_state_test_fail_next(stage);
	ep_free(&dummy);

	KUNIT_EXPECT_EQ(test, 10, rust_epoll_watch_state_test_failure_count());
	stage = EPOLL_WATCH_TEST_STAGE_CTL;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_CTL_FILE;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_RELEASE_FILE;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_INSERT;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_MODIFY;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_REMOVE;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_DRAIN_POLLWAITS;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_DRAIN_TREE;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_CLEAR_AND_PUT;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_FREE;
	epoll_watch_test_expect_stage(test, stage);
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));
}

static void epoll_watch_test_failure_rollback(struct kunit *test)
{
	struct epoll_watch_test_pipe pipe;
	unsigned int stage;
	long base;
	int epfd;
	int nested;

	epfd = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, epfd, 0);
	nested = epoll_watch_test_create_epoll(test);
	KUNIT_ASSERT_GE(test, nested, 0);
	KUNIT_ASSERT_EQ(test, 0, epoll_watch_test_create_pipe(test, &pipe));
	base = epoll_watch_test_user_watches(epfd);
	rust_epoll_watch_state_test_reset();

	stage = EPOLL_WATCH_TEST_STAGE_ALLOC;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));

	stage = EPOLL_WATCH_TEST_STAGE_ATTACH;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_file_has_ep(epfd, pipe.rfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));

	stage = EPOLL_WATCH_TEST_STAGE_REVERSE_PATH;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, nested,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_file_has_ep(epfd, nested));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));

	stage = EPOLL_WATCH_TEST_STAGE_WAKEUP;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN | EPOLLWAKEUP, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));

	stage = EPOLL_WATCH_TEST_STAGE_POLL_QUEUE;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_file_has_ep(epfd, pipe.rfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));

	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_write_byte(pipe.wfile));
	stage = EPOLL_WATCH_TEST_STAGE_READY_PUBLISH;
	rust_epoll_watch_state_test_fail_next(stage);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			epoll_watch_test_ctl(epfd, EPOLL_CTL_ADD, pipe.rfd,
					     EPOLLIN, 0));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_count(epfd));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_ready_count(epfd));
	KUNIT_EXPECT_EQ(test, 0, epoll_watch_test_file_has_ep(epfd, pipe.rfd));
	KUNIT_EXPECT_EQ(test, base, epoll_watch_test_user_watches(epfd));

	KUNIT_EXPECT_EQ(test, 6, rust_epoll_watch_state_test_failure_count());
	stage = EPOLL_WATCH_TEST_STAGE_ALLOC;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_ATTACH;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_REVERSE_PATH;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_WAKEUP;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_POLL_QUEUE;
	epoll_watch_test_expect_stage(test, stage);
	stage = EPOLL_WATCH_TEST_STAGE_READY_PUBLISH;
	epoll_watch_test_expect_stage(test, stage);
}
#endif

static struct kunit_case epoll_watch_state_test_cases[] = {
	KUNIT_CASE(epoll_watch_test_add_modify_delete),
	KUNIT_CASE(epoll_watch_test_readiness_publish),
	KUNIT_CASE(epoll_watch_test_request_policy),
	KUNIT_CASE(epoll_watch_test_close_watched_file),
	KUNIT_CASE(epoll_watch_test_close_eventpoll),
	KUNIT_CASE_SLOW(epoll_watch_test_concurrent_updates),
#ifdef CONFIG_RUST_EPOLL_WATCH_STATE
	KUNIT_CASE(epoll_watch_test_failure_entries),
	KUNIT_CASE(epoll_watch_test_failure_rollback),
#endif
	{}
};

static struct kunit_suite epoll_watch_state_test_suite = {
	.name = "epoll-watch-state",
	.test_cases = epoll_watch_state_test_cases,
};

kunit_test_suite(epoll_watch_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for eventpoll watch state");
MODULE_LICENSE("GPL");
