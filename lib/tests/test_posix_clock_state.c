// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/anon_inodes.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/cred.h>
#include <linux/device.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/posix-clock-state-rust.h>
#include <linux/posix-clock.h>
#include <linux/posix-timers.h>

#define POSIX_CLOCK_TEST_WORKERS 4
#define POSIX_CLOCK_TEST_NAME "posix-clock-state"

static int posix_clock_test_call_open(struct inode *inode, struct file *file)
{
	const struct file_operations *fops = posix_clock_state_test_fops();

	return fops->open(inode, file);
}

static ssize_t posix_clock_test_call_read(struct file *file, char __user *buf,
					  size_t count, loff_t *pos)
{
	const struct file_operations *fops = posix_clock_state_test_fops();

	return fops->read(file, buf, count, pos);
}

static __poll_t posix_clock_test_call_poll(struct file *file, poll_table *wait)
{
	const struct file_operations *fops = posix_clock_state_test_fops();

	return fops->poll(file, wait);
}

static long posix_clock_test_call_ioctl(struct file *file, unsigned int cmd,
					unsigned long arg)
{
	const struct file_operations *fops = posix_clock_state_test_fops();

	return fops->unlocked_ioctl(file, cmd, arg);
}

static int posix_clock_test_call_release(struct inode *inode, struct file *file)
{
	const struct file_operations *fops = posix_clock_state_test_fops();

	return fops->release(inode, file);
}

static int posix_clock_test_call_adjtime(clockid_t id,
					 struct __kernel_timex *timex)
{
	return posix_clock_state_test_adjtime(id, timex);
}

static int posix_clock_test_call_gettime(clockid_t id,
					 struct timespec64 *timespec)
{
	return posix_clock_state_test_gettime(id, timespec);
}

static int posix_clock_test_call_getres(clockid_t id,
					struct timespec64 *timespec)
{
	return posix_clock_state_test_getres(id, timespec);
}

static int posix_clock_test_call_settime(clockid_t id,
					 const struct timespec64 *timespec)
{
	return posix_clock_state_test_settime(id, timespec);
}

struct posix_clock_test_context {
	struct posix_clock clock;
	struct device *dev;
	bool registered;
	bool device_initialized;
	atomic_t open_calls;
	atomic_t release_calls;
	atomic_t read_calls;
	atomic_t poll_calls;
	atomic_t ioctl_calls;
	atomic_t adjtime_calls;
	atomic_t gettime_calls;
	atomic_t getres_calls;
	atomic_t settime_calls;
	int open_result;
	int release_result;
};

static void posix_clock_test_device_release(struct device *dev)
{
}

static struct posix_clock_test_context *
posix_clock_test_from_clock(struct posix_clock *clock)
{
	return container_of(clock, struct posix_clock_test_context, clock);
}

static int posix_clock_test_cb_open(struct posix_clock_context *context,
				    fmode_t mode)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(context->clk);

	atomic_inc(&test->open_calls);
	return test->open_result;
}

static int posix_clock_test_cb_release(struct posix_clock_context *context)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(context->clk);

	atomic_inc(&test->release_calls);
	return test->release_result;
}

static ssize_t posix_clock_test_cb_read(struct posix_clock_context *context,
					uint flags, char __user *buf,
					size_t cnt)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(context->clk);

	atomic_inc(&test->read_calls);
	return 23;
}

static __poll_t posix_clock_test_cb_poll(struct posix_clock_context *context,
					 struct file *file, poll_table *wait)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(context->clk);

	atomic_inc(&test->poll_calls);
	return 0x55;
}

static long posix_clock_test_cb_ioctl(struct posix_clock_context *context,
				      unsigned int cmd, unsigned long arg)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(context->clk);

	atomic_inc(&test->ioctl_calls);
	return 31;
}

static int posix_clock_test_cb_adjtime(struct posix_clock *clock,
				       struct __kernel_timex *tx)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(clock);

	atomic_inc(&test->adjtime_calls);
	return 41;
}

static int posix_clock_test_cb_gettime(struct posix_clock *clock,
				       struct timespec64 *ts)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(clock);

	atomic_inc(&test->gettime_calls);
	return 42;
}

static int posix_clock_test_cb_getres(struct posix_clock *clock,
				      struct timespec64 *ts)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(clock);

	atomic_inc(&test->getres_calls);
	return 43;
}

static int posix_clock_test_cb_settime(struct posix_clock *clock,
				       const struct timespec64 *ts)
{
	struct posix_clock_test_context *test =
		posix_clock_test_from_clock(clock);

	atomic_inc(&test->settime_calls);
	return 44;
}

static void posix_clock_test_cleanup(void *data)
{
	struct posix_clock_test_context *test = data;

	if (test->registered)
		posix_clock_unregister(&test->clock);
	else if (test->device_initialized)
		put_device(test->dev);
}

static struct posix_clock_test_context *
posix_clock_test_prepare(struct kunit *test, const char *name)
{
	struct posix_clock_test_context *ctx;
	struct posix_clock_operations *ops;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	ctx->dev = kunit_kzalloc(test, sizeof(*ctx->dev), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx->dev);

	device_initialize(ctx->dev);
	ctx->dev->release = posix_clock_test_device_release;
	KUNIT_ASSERT_EQ(test, 0, dev_set_name(ctx->dev, "%s", name));
	ctx->device_initialized = true;

	atomic_set(&ctx->open_calls, 0);
	atomic_set(&ctx->release_calls, 0);
	atomic_set(&ctx->read_calls, 0);
	atomic_set(&ctx->poll_calls, 0);
	atomic_set(&ctx->ioctl_calls, 0);
	atomic_set(&ctx->adjtime_calls, 0);
	atomic_set(&ctx->gettime_calls, 0);
	atomic_set(&ctx->getres_calls, 0);
	atomic_set(&ctx->settime_calls, 0);

	ops = &ctx->clock.ops;
	ops->owner = THIS_MODULE;
	ops->open = posix_clock_test_cb_open;
	ops->release = posix_clock_test_cb_release;
	ops->read = posix_clock_test_cb_read;
	ops->poll = posix_clock_test_cb_poll;
	ops->ioctl = posix_clock_test_cb_ioctl;
	ops->clock_adjtime = posix_clock_test_cb_adjtime;
	ops->clock_gettime = posix_clock_test_cb_gettime;
	ops->clock_getres = posix_clock_test_cb_getres;
	ops->clock_settime = posix_clock_test_cb_settime;

	KUNIT_ASSERT_EQ(test, 0,
			kunit_add_action(test, posix_clock_test_cleanup, ctx));
	return ctx;
}

static int posix_clock_test_register(struct kunit *test,
				     struct posix_clock_test_context *ctx)
{
	int ret;

	ret = posix_clock_register(&ctx->clock, ctx->dev);
	if (!ret) {
		ctx->registered = true;
		ctx->device_initialized = false;
		KUNIT_EXPECT_PTR_EQ(test, ctx->dev, ctx->clock.dev);
		KUNIT_EXPECT_PTR_EQ(test, ctx->clock.ops.owner,
				    ctx->clock.cdev.owner);
		KUNIT_EXPECT_FALSE(test, ctx->clock.zombie);
	}
	return ret;
}

static void posix_clock_test_unregister(struct kunit *test,
					struct posix_clock_test_context *ctx)
{
	KUNIT_ASSERT_TRUE(test, ctx->registered);
	posix_clock_unregister(&ctx->clock);
	ctx->registered = false;
	KUNIT_EXPECT_TRUE(test, ctx->clock.zombie);
}

static int posix_clock_test_open_file(struct kunit *test,
				      struct posix_clock_test_context *ctx,
				      struct inode *inode, struct file *file,
				      fmode_t mode)
{
	memset(inode, 0, sizeof(*inode));
	memset(file, 0, sizeof(*file));
	inode->i_cdev = &ctx->clock.cdev;
	file->f_mode = mode;
	file->f_flags = O_RDWR;
	file->f_op = posix_clock_state_test_fops();
	return posix_clock_test_call_open(inode, file);
}

static int posix_clock_test_install_file(struct kunit *test,
					 struct posix_clock_test_context *ctx,
					 fmode_t mode)
{
	struct posix_clock_context *context;
	struct file *file;
	struct inode inode = {};
	int flags;
	int fd;
	int ret;

	if ((mode & (FMODE_READ | FMODE_WRITE)) == (FMODE_READ | FMODE_WRITE))
		flags = O_RDWR;
	else if (mode & FMODE_READ)
		flags = O_RDONLY;
	else
		flags = O_WRONLY;

	fd = get_unused_fd_flags(O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);
	file = anon_inode_getfile("[posix-clock-state]",
				  posix_clock_state_test_fops(), NULL, flags);
	if (IS_ERR(file)) {
		put_unused_fd(fd);
		KUNIT_FAIL(test, "failed to allocate test file: %ld",
			   PTR_ERR(file));
	}

	inode.i_cdev = &ctx->clock.cdev;
	file->f_mode = (file->f_mode & ~(FMODE_READ | FMODE_WRITE)) | mode;
	ret = posix_clock_test_call_open(&inode, file);
	if (ret) {
		put_unused_fd(fd);
		__fput_sync(file);
		return ret;
	}

	context = file->private_data;
	KUNIT_ASSERT_PTR_EQ(test, ctx,
			    container_of(context->clk,
					 struct posix_clock_test_context,
					 clock));
	fd_install(fd, file);
	return fd;
}

static void posix_clock_test_registration_failure(struct kunit *test)
{
	struct posix_clock_test_context *first;
	struct posix_clock_test_context *second;
	int ret;

	first = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	second = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	second->dev->parent = first->dev;

	ret = posix_clock_register(&second->clock, second->dev);
	KUNIT_EXPECT_NE(test, 0, ret);
	KUNIT_EXPECT_NULL(test, second->clock.dev);
	KUNIT_EXPECT_NULL(test, second->clock.cdev.owner);
	KUNIT_EXPECT_FALSE(test, second->clock.zombie);
}

static void posix_clock_test_lifecycle(struct kunit *test)
{
	struct posix_clock_test_context *ctx;
	struct inode inode;
	struct file file;
	int ret;

	ctx = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	KUNIT_ASSERT_EQ(test, 0, posix_clock_test_register(test, ctx));
	KUNIT_ASSERT_EQ(test, 0,
			posix_clock_test_open_file(test, ctx, &inode, &file,
						   FMODE_READ | FMODE_WRITE));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->open_calls));
	KUNIT_EXPECT_NOT_NULL(test, file.private_data);

	posix_clock_test_unregister(test, ctx);
	KUNIT_EXPECT_EQ(test, -ENODEV,
			posix_clock_test_call_open(&inode, &file));
	KUNIT_EXPECT_EQ(test, -ENODEV,
			posix_clock_test_call_read(&file, NULL, 0, NULL));
	KUNIT_EXPECT_EQ(test, EPOLLERR,
			posix_clock_test_call_poll(&file, NULL));
	KUNIT_EXPECT_EQ(test, -ENODEV,
			posix_clock_test_call_ioctl(&file, 0, 0));

	ret = posix_clock_test_call_release(NULL, &file);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->release_calls));
	KUNIT_EXPECT_NULL(test, file.private_data);
}

static void posix_clock_test_open_failure(struct kunit *test)
{
	struct posix_clock_test_context *ctx;
	struct inode inode;
	struct file file;
	int ret;

	ctx = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	ctx->open_result = -EIO;
	KUNIT_ASSERT_EQ(test, 0, posix_clock_test_register(test, ctx));

	ret = posix_clock_test_open_file(test, ctx, &inode, &file, FMODE_READ);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_NULL(test, file.private_data);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->open_calls));

	ctx->clock.ops.open = NULL;
	KUNIT_EXPECT_EQ(test, 0,
			posix_clock_test_open_file(test, ctx, &inode, &file,
						   FMODE_READ));
	KUNIT_EXPECT_EQ(test, 0, posix_clock_test_call_release(NULL, &file));
}

static void posix_clock_test_file_dispatch(struct kunit *test)
{
	struct posix_clock_test_context *ctx;
	struct inode inode;
	struct file file;

	ctx = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	KUNIT_ASSERT_EQ(test, 0, posix_clock_test_register(test, ctx));
	KUNIT_ASSERT_EQ(test, 0,
			posix_clock_test_open_file(test, ctx, &inode, &file,
						   FMODE_READ));

	KUNIT_EXPECT_EQ(test, 23,
			posix_clock_test_call_read(&file, NULL, 0, NULL));
	KUNIT_EXPECT_EQ(test, 0x55, posix_clock_test_call_poll(&file, NULL));
	KUNIT_EXPECT_EQ(test, 31, posix_clock_test_call_ioctl(&file, 17, 19));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->read_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->poll_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->ioctl_calls));

	ctx->clock.ops.read = NULL;
	ctx->clock.ops.poll = NULL;
	ctx->clock.ops.ioctl = NULL;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			posix_clock_test_call_read(&file, NULL, 0, NULL));
	KUNIT_EXPECT_EQ(test, 0, posix_clock_test_call_poll(&file, NULL));
	KUNIT_EXPECT_EQ(test, -ENOTTY,
			posix_clock_test_call_ioctl(&file, 17, 19));
	KUNIT_EXPECT_EQ(test, 0, posix_clock_test_call_release(NULL, &file));
}

static void posix_clock_test_dynamic_clock_abi(struct kunit *test)
{
	struct posix_clock_test_context *ctx;
	struct timespec64 timespec = { .tv_sec = 3, .tv_nsec = 17 };
	struct __kernel_timex timex = {};
	clockid_t clockid;
	int fd;
	int ret;

	ctx = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	KUNIT_ASSERT_EQ(test, 0, posix_clock_test_register(test, ctx));
	fd = posix_clock_test_install_file(test, ctx, FMODE_READ | FMODE_WRITE);
	KUNIT_ASSERT_GE(test, fd, 0);
	clockid = fd_to_clockid(fd);

	KUNIT_EXPECT_EQ(test, 41,
			posix_clock_test_call_adjtime(clockid, &timex));
	KUNIT_EXPECT_EQ(test, 42,
			posix_clock_test_call_gettime(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, 43,
			posix_clock_test_call_getres(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, 44,
			posix_clock_test_call_settime(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->adjtime_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->gettime_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->getres_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->settime_calls));

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	flush_delayed_fput();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->release_calls));

	fd = posix_clock_test_install_file(test, ctx, FMODE_READ);
	KUNIT_ASSERT_GE(test, fd, 0);
	clockid = fd_to_clockid(fd);
	timex.modes = ADJ_SETOFFSET;
	KUNIT_EXPECT_EQ(test, -EACCES,
			posix_clock_test_call_adjtime(clockid, &timex));
	KUNIT_EXPECT_EQ(test, -EACCES,
			posix_clock_test_call_settime(clockid, &timespec));
	timespec.tv_nsec = NSEC_PER_SEC;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			posix_clock_test_call_settime(clockid, &timespec));

	ctx->clock.ops.clock_gettime = NULL;
	ctx->clock.ops.clock_getres = NULL;
	ctx->clock.ops.clock_settime = NULL;
	timespec.tv_nsec = 0;
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			posix_clock_test_call_gettime(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			posix_clock_test_call_getres(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, -EACCES,
			posix_clock_test_call_settime(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	flush_delayed_fput();

	fd = posix_clock_test_install_file(test, ctx, FMODE_READ | FMODE_WRITE);
	KUNIT_ASSERT_GE(test, fd, 0);
	clockid = fd_to_clockid(fd);
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			posix_clock_test_call_settime(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	flush_delayed_fput();

	ret = posix_clock_test_call_gettime(~7, &timespec);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	posix_clock_test_unregister(test, ctx);
}

static void posix_clock_test_descriptor_zombie(struct kunit *test)
{
	struct posix_clock_test_context *ctx;
	struct timespec64 timespec = {};
	clockid_t clockid;
	int fd;

	ctx = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	KUNIT_ASSERT_EQ(test, 0, posix_clock_test_register(test, ctx));
	fd = posix_clock_test_install_file(test, ctx, FMODE_READ);
	KUNIT_ASSERT_GE(test, fd, 0);
	clockid = fd_to_clockid(fd);

	posix_clock_test_unregister(test, ctx);
	KUNIT_EXPECT_EQ(test, -ENODEV,
			posix_clock_test_call_gettime(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, -ENODEV,
			posix_clock_test_call_getres(clockid, &timespec));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	flush_delayed_fput();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->release_calls));
}

#if defined(CONFIG_RUST_POSIX_CLOCK_STATE) && \
	defined(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)

#define PC_STAGE_REGISTER_ADD RUST_POSIX_CLOCK_STAGE_REGISTER_ADD
#define PC_STAGE_REGISTER_FAILURE RUST_POSIX_CLOCK_STAGE_REGISTER_FAILURE
#define PC_STAGE_OPEN_GUARD_ACQUIRED RUST_POSIX_CLOCK_STAGE_OPEN_GUARD_ACQUIRED
#define PC_STAGE_OPEN_ALLOCATED RUST_POSIX_CLOCK_STAGE_OPEN_ALLOCATED
#define PC_STAGE_OPEN_CALLBACK RUST_POSIX_CLOCK_STAGE_OPEN_CALLBACK
#define PC_STAGE_OPEN_CALLBACK_FAILURE \
	RUST_POSIX_CLOCK_STAGE_OPEN_CALLBACK_FAILURE
#define PC_STAGE_OPEN_DEVICE_REF RUST_POSIX_CLOCK_STAGE_OPEN_DEVICE_REF
#define PC_STAGE_OPEN_ROLLBACK_DEVICE_REF \
	RUST_POSIX_CLOCK_STAGE_OPEN_ROLLBACK_DEVICE_REF
#define PC_STAGE_OPEN_PUBLISHED RUST_POSIX_CLOCK_STAGE_OPEN_PUBLISHED
#define PC_STAGE_DESCRIPTOR_CLOCK_GUARD \
	RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_CLOCK_GUARD
#define PC_STAGE_DESCRIPTOR_GUARD_RELEASED \
	RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_GUARD_RELEASED
#define PC_STAGE_DESCRIPTOR_FILE_RELEASED \
	RUST_POSIX_CLOCK_STAGE_DESCRIPTOR_FILE_RELEASED
#define PC_STAGE_FAILURE_INJECTED RUST_POSIX_CLOCK_STAGE_FAILURE_INJECTED

#define PC_FAILURE_REGISTER_ADD RUST_POSIX_CLOCK_FAILURE_REGISTER_ADD
#define PC_FAILURE_OPEN_ALLOC RUST_POSIX_CLOCK_FAILURE_OPEN_ALLOC
#define PC_FAILURE_OPEN_DEVICE_REF RUST_POSIX_CLOCK_FAILURE_OPEN_DEVICE_REF
#define PC_FAILURE_OPEN_PUBLISH RUST_POSIX_CLOCK_FAILURE_OPEN_PUBLISH
#define PC_FAILURE_DESCRIPTOR_LOOKUP RUST_POSIX_CLOCK_FAILURE_DESCRIPTOR_LOOKUP
#define PC_FAILURE_DESCRIPTOR_CALLBACK \
	RUST_POSIX_CLOCK_FAILURE_DESCRIPTOR_CALLBACK

static void posix_clock_test_expect_stage(struct kunit *test,
					  unsigned int stage,
					  unsigned int expected)
{
	KUNIT_EXPECT_EQ(test, expected,
			rust_posix_clock_state_test_count(stage));
}

static void posix_clock_test_failure_recovery(struct kunit *test)
{
	struct posix_clock_test_context *ctx;
	struct timespec64 timespec = {};
	struct inode inode;
	struct file file;
	clockid_t clockid;
	int fd;
	int ret;

	ctx = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	rust_posix_clock_state_test_reset();
	rust_posix_clock_state_test_fail_next(PC_FAILURE_REGISTER_ADD);
	ret = posix_clock_register(&ctx->clock, ctx->dev);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_NULL(test, ctx->clock.dev);
	posix_clock_test_expect_stage(test, PC_STAGE_REGISTER_ADD, 1);
	posix_clock_test_expect_stage(test, PC_STAGE_REGISTER_FAILURE, 1);
	KUNIT_EXPECT_EQ(test, 1, rust_posix_clock_state_test_failure_count());

	rust_posix_clock_state_test_reset();
	KUNIT_ASSERT_EQ(test, 0, posix_clock_test_register(test, ctx));
	rust_posix_clock_state_test_fail_next(PC_FAILURE_OPEN_ALLOC);
	ret = posix_clock_test_open_file(test, ctx, &inode, &file, FMODE_READ);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_NULL(test, file.private_data);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_GUARD_ACQUIRED, 1);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_ALLOCATED, 0);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_CALLBACK_FAILURE, 1);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->release_calls));

	rust_posix_clock_state_test_reset();
	rust_posix_clock_state_test_fail_next(PC_FAILURE_OPEN_DEVICE_REF);
	ret = posix_clock_test_open_file(test, ctx, &inode, &file, FMODE_READ);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_NULL(test, file.private_data);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_CALLBACK, 1);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_DEVICE_REF, 0);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_PUBLISHED, 0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->release_calls));

	rust_posix_clock_state_test_reset();
	rust_posix_clock_state_test_fail_next(PC_FAILURE_OPEN_PUBLISH);
	ret = posix_clock_test_open_file(test, ctx, &inode, &file, FMODE_READ);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_NULL(test, file.private_data);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_DEVICE_REF, 1);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_ROLLBACK_DEVICE_REF,
				      1);
	posix_clock_test_expect_stage(test, PC_STAGE_OPEN_PUBLISHED, 0);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->release_calls));

	rust_posix_clock_state_test_reset();
	fd = posix_clock_test_install_file(test, ctx, FMODE_READ);
	KUNIT_ASSERT_GE(test, fd, 0);
	clockid = fd_to_clockid(fd);
	rust_posix_clock_state_test_fail_next(PC_FAILURE_DESCRIPTOR_LOOKUP);
	ret = posix_clock_test_call_gettime(clockid, &timespec);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->gettime_calls));

	rust_posix_clock_state_test_reset();
	rust_posix_clock_state_test_fail_next(PC_FAILURE_DESCRIPTOR_CALLBACK);
	ret = posix_clock_test_call_gettime(clockid, &timespec);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->gettime_calls));
	posix_clock_test_expect_stage(test, PC_STAGE_DESCRIPTOR_CLOCK_GUARD, 1);
	posix_clock_test_expect_stage(test, PC_STAGE_DESCRIPTOR_GUARD_RELEASED,
				      1);
	posix_clock_test_expect_stage(test, PC_STAGE_DESCRIPTOR_FILE_RELEASED,
				      1);
	KUNIT_EXPECT_EQ(test, 1, rust_posix_clock_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	flush_delayed_fput();
}

#endif

struct posix_clock_test_worker {
	struct posix_clock_test_context *ctx;
	struct file *file;
	int cpu;
	atomic_t *errors;
	struct completion *started;
	struct completion *start;
	struct completion *done;
	atomic_t *stop;
};

static int posix_clock_test_worker_fn(void *data)
{
	struct posix_clock_test_worker *worker = data;
	ssize_t read_ret;
	__poll_t poll_ret;
	long ioctl_ret;

	if (set_cpus_allowed_ptr(current, cpumask_of(worker->cpu)))
		atomic_inc(worker->errors);
	complete(worker->started);
	wait_for_completion(worker->start);

	while (!atomic_read(worker->stop)) {
		read_ret =
			posix_clock_test_call_read(worker->file, NULL, 0, NULL);
		if (read_ret != 23 && read_ret != -ENODEV)
			atomic_inc(worker->errors);
		poll_ret = posix_clock_test_call_poll(worker->file, NULL);
		if (poll_ret != 0x55 && poll_ret != EPOLLERR)
			atomic_inc(worker->errors);
		ioctl_ret = posix_clock_test_call_ioctl(worker->file, 17, 19);
		if (ioctl_ret != 31 && ioctl_ret != -ENODEV)
			atomic_inc(worker->errors);
		cond_resched();
	}
	complete(worker->done);
	return 0;
}

struct posix_clock_test_concurrency {
	struct posix_clock_test_worker workers[POSIX_CLOCK_TEST_WORKERS];
	struct task_struct *threads[POSIX_CLOCK_TEST_WORKERS];
	struct inode inodes[POSIX_CLOCK_TEST_WORKERS];
	struct file files[POSIX_CLOCK_TEST_WORKERS];
	struct completion started[POSIX_CLOCK_TEST_WORKERS];
	struct completion done[POSIX_CLOCK_TEST_WORKERS];
};

static void posix_clock_test_concurrent_four_workers(struct kunit *test)
{
	struct posix_clock_test_context *ctx;
	struct posix_clock_test_concurrency *state;
	struct completion start;
	atomic_t errors;
	atomic_t stop;
	int cpus[POSIX_CLOCK_TEST_WORKERS];
	int cpu_count = 0;
	int cpu;
	int i;
	int ret;

	if (num_online_cpus() < 2)
		kunit_skip(test, "four-worker ordering requires multiple CPUs");

	state = kunit_kzalloc(test, sizeof(*state), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, state);
	ctx = posix_clock_test_prepare(test, POSIX_CLOCK_TEST_NAME);
	KUNIT_ASSERT_EQ(test, 0, posix_clock_test_register(test, ctx));
	atomic_set(&errors, 0);
	atomic_set(&stop, 0);
	for (i = 0; i < POSIX_CLOCK_TEST_WORKERS; i++) {
		ret = posix_clock_test_open_file(test, ctx, &state->inodes[i],
						 &state->files[i], FMODE_READ);
		KUNIT_ASSERT_EQ(test, 0, ret);
		init_completion(&state->started[i]);
		init_completion(&state->done[i]);
	}
	init_completion(&start);

	for_each_online_cpu(cpu) {
		cpus[cpu_count++] = cpu;
		if (cpu_count == POSIX_CLOCK_TEST_WORKERS)
			break;
	}
	for (i = 0; i < POSIX_CLOCK_TEST_WORKERS; i++) {
		state->workers[i].ctx = ctx;
		state->workers[i].file = &state->files[i];
		state->workers[i].cpu = cpus[i % cpu_count];
		state->workers[i].errors = &errors;
		state->workers[i].started = &state->started[i];
		state->workers[i].start = &start;
		state->workers[i].done = &state->done[i];
		state->workers[i].stop = &stop;
		state->threads[i] = kthread_run(posix_clock_test_worker_fn,
						&state->workers[i],
						"pc-state-%d", i);
		KUNIT_ASSERT_FALSE(test, IS_ERR(state->threads[i]));
	}

	for (i = 0; i < POSIX_CLOCK_TEST_WORKERS; i++)
		wait_for_completion(&state->started[i]);
	complete_all(&start);
	posix_clock_test_unregister(test, ctx);
	atomic_set(&stop, 1);
	for (i = 0; i < POSIX_CLOCK_TEST_WORKERS; i++) {
		wait_for_completion(&state->done[i]);
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(state->threads[i]));
	}
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->release_calls));

	for (i = 0; i < POSIX_CLOCK_TEST_WORKERS; i++) {
		ret = posix_clock_test_call_release(NULL, &state->files[i]);
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	KUNIT_EXPECT_EQ(test, POSIX_CLOCK_TEST_WORKERS,
			atomic_read(&ctx->release_calls));
}

static struct kunit_case posix_clock_test_cases[] = {
	KUNIT_CASE(posix_clock_test_registration_failure),
	KUNIT_CASE(posix_clock_test_lifecycle),
	KUNIT_CASE(posix_clock_test_open_failure),
	KUNIT_CASE(posix_clock_test_file_dispatch),
	KUNIT_CASE(posix_clock_test_dynamic_clock_abi),
	KUNIT_CASE(posix_clock_test_descriptor_zombie),
#if defined(CONFIG_RUST_POSIX_CLOCK_STATE) && \
	defined(CONFIG_POSIX_CLOCK_STATE_KUNIT_TEST)
	KUNIT_CASE(posix_clock_test_failure_recovery),
#endif
	KUNIT_CASE(posix_clock_test_concurrent_four_workers),
	{}
};

static struct kunit_suite posix_clock_test_suite = {
	.name = "posix_clock_state",
	.test_cases = posix_clock_test_cases,
};

kunit_test_suite(posix_clock_test_suite);
