// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/poll.h>
#include <linux/sched.h>
#include <linux/syscalls.h>
#include <linux/time.h>
#include <linux/timerfd-state-rust.h>
#include <linux/timerfd.h>
#include <linux/types.h>
#include <linux/uaccess.h>

#define TIMERFD_TEST_REPEATS 64
#define TIMERFD_TEST_WORKERS 4
#define TIMERFD_TEST_WORKER_ROUNDS 16
#define TIMERFD_TEST_EXPIRY_MS 50

struct timerfd_test_worker {
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct timerfd_test_workers {
	struct completion go;
	struct timerfd_test_worker worker[TIMERFD_TEST_WORKERS];
	struct task_struct *task[TIMERFD_TEST_WORKERS];
};

static bool timerfd_test_spec_zero(const struct itimerspec64 *value)
{
	return !value->it_value.tv_sec && !value->it_value.tv_nsec &&
	       !value->it_interval.tv_sec && !value->it_interval.tv_nsec;
}

static void timerfd_test_attach_mm(struct kunit *test)
{
	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
}

static unsigned long timerfd_test_map(struct kunit *test)
{
	unsigned long mapped;

	mapped = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			       MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_NE(test, 0, mapped);

	return mapped;
}

static void timerfd_test_invalid_create(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, -EINVAL,
			timerfd_state_test_create(CLOCK_MONOTONIC,
						  TFD_TIMER_ABSTIME));
	KUNIT_EXPECT_EQ(test, -EINVAL, timerfd_state_test_create(-1, 0));
}

static void timerfd_test_lifecycle(struct kunit *test)
{
	struct itimerspec64 value = {};
	struct itimerspec64 old = {};
	struct itimerspec64 got = {};
	long fd;

	fd = timerfd_state_test_create(CLOCK_MONOTONIC,
				       TFD_CLOEXEC | TFD_NONBLOCK);
	KUNIT_ASSERT_GE(test, fd, 0);

	value.it_value.tv_sec = 60;
	value.it_interval.tv_sec = 3;
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_state_test_settime(fd, 0, &value, &old));
	KUNIT_ASSERT_EQ(test, 0, timerfd_state_test_gettime(fd, &got));
	KUNIT_EXPECT_EQ(test, got.it_interval.tv_sec, 3);
	KUNIT_EXPECT_EQ(test, got.it_interval.tv_nsec, 0);
	KUNIT_EXPECT_GT(test, got.it_value.tv_sec, 0);
	KUNIT_EXPECT_LE(test, got.it_value.tv_sec, 60);

	value = (struct itimerspec64){};
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_state_test_settime(fd, 0, &value, &old));
	KUNIT_EXPECT_EQ(test, old.it_interval.tv_sec, 3);
	KUNIT_ASSERT_EQ(test, 0, timerfd_state_test_gettime(fd, &got));
	KUNIT_EXPECT_TRUE(test, timerfd_test_spec_zero(&got));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void timerfd_test_invalid_settime(struct kunit *test)
{
	struct itimerspec64 value = {};
	struct itimerspec64 old = {};

	value.it_value.tv_sec = 1;
	KUNIT_EXPECT_EQ(test, -EBADF,
			timerfd_state_test_settime(-1, 0, &value, &old));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			timerfd_state_test_settime(-1, 0x80, &value, &old));
	value.it_value.tv_nsec = NSEC_PER_SEC;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			timerfd_state_test_settime(-1, 0, &value, &old));
	KUNIT_EXPECT_EQ(test, -EBADF, timerfd_state_test_gettime(-1, &value));
}

static void timerfd_test_user_copy(struct kunit *test)
{
	struct __kernel_itimerspec value = {};
	struct __kernel_itimerspec old = {};
	struct __kernel_itimerspec got = {};
	void __user *uvalue;
	void __user *uold;
	void __user *ugot;
	void __user *bad;
	unsigned long mapped;
	long ret;
	long fd;

	timerfd_test_attach_mm(test);
	mapped = timerfd_test_map(test);
	uvalue = (void __user *)mapped;
	uold = uvalue + sizeof(value);
	ugot = uold + sizeof(old);
	bad = (void __user *)(mapped + PAGE_SIZE);
	fd = timerfd_state_test_create(CLOCK_MONOTONIC, 0);
	KUNIT_ASSERT_GE(test, fd, 0);

	value.it_value.tv_sec = 60;
	value.it_interval.tv_sec = 2;
	KUNIT_ASSERT_EQ(test, 0, copy_to_user(uvalue, &value, sizeof(value)));
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_test_settime_user(fd, 0, uvalue, uold));
	KUNIT_ASSERT_EQ(test, 0, copy_from_user(&old, uold, sizeof(old)));
	KUNIT_EXPECT_TRUE(test, !old.it_value.tv_sec && !old.it_value.tv_nsec);
	KUNIT_EXPECT_TRUE(test,
			  !old.it_interval.tv_sec && !old.it_interval.tv_nsec);

	KUNIT_ASSERT_EQ(test, 0, timerfd_test_gettime_user(fd, ugot));
	KUNIT_ASSERT_EQ(test, 0, copy_from_user(&got, ugot, sizeof(got)));
	KUNIT_EXPECT_EQ(test, got.it_interval.tv_sec, 2);

	ret = timerfd_test_settime_user(fd, 0, bad, NULL);
	KUNIT_EXPECT_EQ(test, -EFAULT, ret);
	ret = timerfd_test_gettime_user(fd, bad);
	KUNIT_EXPECT_EQ(test, -EFAULT, ret);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void timerfd_test_relative_clock_base(struct kunit *test)
{
	struct itimerspec64 value = {};
	struct itimerspec64 old = {};
	int flags = TFD_TIMER_ABSTIME;
	long fd;

	fd = timerfd_state_test_create(CLOCK_REALTIME, 0);
	KUNIT_ASSERT_GE(test, fd, 0);

	value.it_value.tv_sec = 60;
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_state_test_settime(fd, 0, &value, &old));
	KUNIT_EXPECT_EQ(test, CLOCK_MONOTONIC,
			timerfd_state_test_timer_clockid(fd));

	ktime_get_real_ts64(&value.it_value);
	value.it_value.tv_sec += 60;
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_state_test_settime(fd, flags, &value, &old));
	KUNIT_EXPECT_EQ(test, CLOCK_REALTIME,
			timerfd_state_test_timer_clockid(fd));

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void timerfd_test_expiration_read(struct kunit *test)
{
	struct itimerspec64 value = {};
	struct itimerspec64 old = {};
	struct fd file;
	struct file *timerfd_file;
	unsigned long mapped;
	u64 ticks = 0;
	long fd;

	timerfd_test_attach_mm(test);
	mapped = timerfd_test_map(test);
	fd = timerfd_state_test_create(CLOCK_MONOTONIC, TFD_NONBLOCK);
	KUNIT_ASSERT_GE(test, fd, 0);

	value.it_value.tv_nsec = 1;
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_state_test_settime(fd, 0, &value, &old));
	msleep(TIMERFD_TEST_EXPIRY_MS);

	file = fdget(fd);
	KUNIT_ASSERT_FALSE(test, fd_empty(file));
	timerfd_file = fd_file(file);
	KUNIT_EXPECT_TRUE(test, vfs_poll(timerfd_file, NULL) & EPOLLIN);
	fdput(file);

	KUNIT_ASSERT_EQ(test, sizeof(ticks),
			ksys_read(fd, (char __user *)mapped, sizeof(ticks)));
	KUNIT_ASSERT_EQ(test, 0, get_user(ticks, (u64 __user *)mapped));
	KUNIT_EXPECT_GT(test, ticks, 0);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void timerfd_test_periodic_rearm(struct kunit *test)
{
	struct itimerspec64 value = {};
	struct itimerspec64 old = {};
	struct itimerspec64 got = {};
	unsigned long mapped;
	u64 ticks = 0;
	long fd;

	timerfd_test_attach_mm(test);
	mapped = timerfd_test_map(test);
	fd = timerfd_state_test_create(CLOCK_MONOTONIC, TFD_NONBLOCK);
	KUNIT_ASSERT_GE(test, fd, 0);

	value.it_value.tv_nsec = 1;
	value.it_interval.tv_nsec = 2 * NSEC_PER_MSEC;
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_state_test_settime(fd, 0, &value, &old));
	msleep(TIMERFD_TEST_EXPIRY_MS);

	KUNIT_ASSERT_EQ(test, sizeof(ticks),
			ksys_read(fd, (char __user *)mapped, sizeof(ticks)));
	KUNIT_ASSERT_EQ(test, 0, get_user(ticks, (u64 __user *)mapped));
	KUNIT_EXPECT_GT(test, ticks, 0);
	KUNIT_ASSERT_EQ(test, 0, timerfd_state_test_gettime(fd, &got));
	KUNIT_EXPECT_EQ(test, got.it_interval.tv_sec, 0);
	KUNIT_EXPECT_EQ(test, got.it_interval.tv_nsec, 2 * NSEC_PER_MSEC);
	KUNIT_EXPECT_GT(test, got.it_value.tv_sec + got.it_value.tv_nsec, 0);

	value = (struct itimerspec64){};
	KUNIT_ASSERT_EQ(test, 0,
			timerfd_state_test_settime(fd, 0, &value, &old));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static void timerfd_test_repeated_replacement(struct kunit *test)
{
	struct itimerspec64 value = {};
	struct itimerspec64 zero = {};
	struct itimerspec64 old = {};
	struct timespec64 now;
	long fd;
	int i;

	fd = timerfd_state_test_create(CLOCK_REALTIME, 0);
	KUNIT_ASSERT_GE(test, fd, 0);

	for (i = 0; i < TIMERFD_TEST_REPEATS; i++) {
		value = (struct itimerspec64){};
		if (i & 1) {
			ktime_get_real_ts64(&now);
			now.tv_sec += 60;
			value.it_value = now;
		} else {
			value.it_value.tv_sec = 60;
		}
		value.it_interval.tv_sec = 1 + i % 2;
		int flags =
			i & 1 ? TFD_TIMER_ABSTIME | TFD_TIMER_CANCEL_ON_SET : 0;

		KUNIT_ASSERT_EQ(test, 0,
				timerfd_state_test_settime(fd, flags, &value,
							   &old));
		KUNIT_ASSERT_EQ(test, 0,
				timerfd_state_test_settime(fd, 0, &zero, &old));
		if (!(i & 15))
			cond_resched();
	}

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
}

static int timerfd_test_worker(void *data)
{
	struct timerfd_test_worker *worker = data;
	struct itimerspec64 value = {};
	struct itimerspec64 got;
	struct itimerspec64 old = {};
	long fd;
	int round;

	complete(&worker->started);
	wait_for_completion(worker->go);

	for (round = 0; round < TIMERFD_TEST_WORKER_ROUNDS; round++) {
		int clockid = round & 1 ? CLOCK_REALTIME : CLOCK_MONOTONIC;

		fd = timerfd_state_test_create(clockid, 0);
		if (fd < 0) {
			worker->ret = fd;
			goto out;
		}

		value = (struct itimerspec64){};
		value.it_value.tv_sec = 60;
		value.it_interval.tv_sec = 1;
		if (timerfd_state_test_settime(fd, 0, &value, &old) ||
		    timerfd_state_test_gettime(fd, &got)) {
			close_fd(fd);
			worker->ret = -EIO;
			goto out;
		}

		value = (struct itimerspec64){};
		if (timerfd_state_test_settime(fd, 0, &value, &old)) {
			close_fd(fd);
			worker->ret = -EIO;
			goto out;
		}
		close_fd(fd);
	}

out:
	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();

	return worker->ret;
}

static void timerfd_test_stop_workers(void *data)
{
	struct timerfd_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < TIMERFD_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void timerfd_test_concurrent_workers(struct kunit *test)
{
	struct timerfd_test_workers *workers;
	int action_ret;
	int i;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	init_completion(&workers->go);
	for (i = 0; i < TIMERFD_TEST_WORKERS; i++) {
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
	}
	action_ret = kunit_add_action_or_reset(test, timerfd_test_stop_workers,
					       workers);
	KUNIT_ASSERT_EQ(test, action_ret, 0);

	for (i = 0; i < TIMERFD_TEST_WORKERS; i++) {
		workers->worker[i].go = &workers->go;
		workers->task[i] = kthread_create(timerfd_test_worker,
						  &workers->worker[i],
						  "timerfd-test-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < TIMERFD_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);

	for (i = 0; i < TIMERFD_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(workers->task[i]));
		workers->task[i] = NULL;
	}
	kunit_remove_action(test, timerfd_test_stop_workers, workers);
}

#ifdef CONFIG_RUST_TIMERFD_STATE
static void timerfd_test_native_create(struct kunit *test)
{
	int flags = TFD_TIMER_ABSTIME;
	int ret;

	rust_timerfd_state_test_reset();
	KUNIT_EXPECT_EQ(test, 0,
			rust_timerfd_state_test_create(CLOCK_MONOTONIC, 0,
						       false));
	ret = rust_timerfd_state_test_create(CLOCK_MONOTONIC, flags, false);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, -EPERM,
			rust_timerfd_state_test_create(CLOCK_REALTIME_ALARM, 0,
						       false));
	rust_timerfd_state_test_fail_next(RUST_TIMERFD_STAGE_CREATE);
	KUNIT_EXPECT_EQ(test, -ENOMEM,
			rust_timerfd_state_test_create(CLOCK_MONOTONIC, 0,
						       false));
	KUNIT_EXPECT_EQ(test, 1, rust_timerfd_state_test_failure_count());
}

static void timerfd_test_native_cancel(struct kunit *test)
{
	struct rust_timerfd_cancel_result result;
	bool canceled;
	int flags;

	flags = TFD_TIMER_ABSTIME | TFD_TIMER_CANCEL_ON_SET;
	KUNIT_EXPECT_TRUE(test, rust_timerfd_state_test_cancel(CLOCK_REALTIME,
							       flags));
	canceled = rust_timerfd_state_test_cancel(CLOCK_MONOTONIC, flags);
	KUNIT_EXPECT_FALSE(test, canceled);
	flags = TFD_TIMER_ABSTIME;
	canceled = rust_timerfd_state_test_cancel(CLOCK_REALTIME, flags);
	KUNIT_EXPECT_FALSE(test, canceled);

	result = rust_timerfd_state_test_cancel_state(false, KTIME_MAX, 7);
	KUNIT_EXPECT_FALSE(test, result.canceled);
	KUNIT_EXPECT_EQ(test, result.moffs, KTIME_MAX);
	result = rust_timerfd_state_test_cancel_state(true, KTIME_MAX, 7);
	KUNIT_EXPECT_TRUE(test, result.canceled);
	KUNIT_EXPECT_EQ(test, result.moffs, 7);
	result = rust_timerfd_state_test_cancel_state(true, 9, 7);
	KUNIT_EXPECT_FALSE(test, result.canceled);
	KUNIT_EXPECT_EQ(test, result.moffs, 9);
}

static void timerfd_test_native_read(struct kunit *test)
{
	struct rust_timerfd_read_result result;

	result = rust_timerfd_state_test_read(7, false, 1, 0, 0);
	KUNIT_EXPECT_EQ(test, result.ret, -EINVAL);
	result = rust_timerfd_state_test_read(8, true, 1, 0, 0);
	KUNIT_EXPECT_EQ(test, result.ret, -EAGAIN);
	result = rust_timerfd_state_test_read(8, false, 0, 0, 0);
	KUNIT_EXPECT_EQ(test, result.ret, 0);
	result = rust_timerfd_state_test_read(8, false, 5, 0, NSEC_PER_MSEC);
	KUNIT_EXPECT_EQ(test, result.ret, 5);
	KUNIT_EXPECT_FALSE(test, result.restart);
	result = rust_timerfd_state_test_read(8, false, 5, 1, 0);
	KUNIT_EXPECT_EQ(test, result.ret, 5);
	KUNIT_EXPECT_FALSE(test, result.restart);
	result = rust_timerfd_state_test_read(8, false, 5, 1, NSEC_PER_MSEC);
	KUNIT_EXPECT_EQ(test, result.ret, 5);
	KUNIT_EXPECT_TRUE(test, result.restart);
	KUNIT_EXPECT_EQ(test, result.ticks, 5);
	KUNIT_EXPECT_EQ(test, result.expired, 0);
}

static void timerfd_test_native_stages(struct kunit *test)
{
	u32 stage;

	rust_timerfd_state_test_reset();
	rust_timerfd_state_test_observe_all();
	for (stage = 0; stage < RUST_TIMERFD_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GE(test, rust_timerfd_state_test_count(stage), 1);
}
#endif

static struct kunit_case timerfd_test_cases[] = {
	KUNIT_CASE(timerfd_test_invalid_create),
	KUNIT_CASE(timerfd_test_lifecycle),
	KUNIT_CASE(timerfd_test_invalid_settime),
	KUNIT_CASE(timerfd_test_user_copy),
	KUNIT_CASE(timerfd_test_relative_clock_base),
	KUNIT_CASE(timerfd_test_expiration_read),
	KUNIT_CASE(timerfd_test_periodic_rearm),
	KUNIT_CASE(timerfd_test_repeated_replacement),
	KUNIT_CASE(timerfd_test_concurrent_workers),
#ifdef CONFIG_RUST_TIMERFD_STATE
	KUNIT_CASE(timerfd_test_native_create),
	KUNIT_CASE(timerfd_test_native_cancel),
	KUNIT_CASE(timerfd_test_native_read),
	KUNIT_CASE(timerfd_test_native_stages),
#endif
	{}
};

static struct kunit_suite timerfd_test_suite = {
	.name = "timerfd_state",
	.test_cases = timerfd_test_cases,
};

kunit_test_suite(timerfd_test_suite);

MODULE_DESCRIPTION("KUnit tests for timerfd state");
MODULE_LICENSE("GPL");
