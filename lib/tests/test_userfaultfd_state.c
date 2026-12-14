// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/mman.h>
#include <linux/mm.h>
#include <linux/sched/mm.h>
#include <linux/uaccess.h>
#include <linux/userfaultfd.h>
#include <linux/userfaultfd-state-rust.h>

#define USERFAULTFD_TEST_WORKERS 4
#define USERFAULTFD_TEST_ITERATIONS 64
#define USERFAULTFD_TEST_TIMEOUT (5 * HZ)

static atomic_t workers_done;
static struct completion workers_complete;

static void userfaultfd_test_attach_mm(struct kunit *test)
{
	KUNIT_ASSERT_EQ(test, 0, kunit_attach_mm());
}

static int userfaultfd_test_create(struct kunit *test)
{
	long fd;

	fd = new_userfaultfd(O_CLOEXEC | O_NONBLOCK);
	KUNIT_ASSERT_GE(test, fd, 0);
	KUNIT_ASSERT_LT(test, fd, INT_MAX);
	return fd;
}

static struct file *userfaultfd_test_get_file(struct kunit *test, int fd)
{
	struct file *file;

	file = fget(fd);
	KUNIT_ASSERT_NOT_NULL(test, file);
	return file;
}

static void userfaultfd_test_noop(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, -EINVAL, new_userfaultfd(-1));
	userfaultfd_ctx_get(NULL);
	userfaultfd_ctx_put(NULL);
	KUNIT_EXPECT_EQ(test, 0, userfaultfd_features(NULL));
	KUNIT_EXPECT_FALSE(test, userfaultfd_is_initialized(NULL));
	KUNIT_EXPECT_FALSE(test, userfaultfd_wp_async_ctx(NULL));
	KUNIT_EXPECT_FALSE(test, userfaultfd_rwp_async_ctx(NULL));
	KUNIT_EXPECT_EQ(test, -EFAULT, userfaultfd_api(NULL, 0));
	KUNIT_EXPECT_EQ(test, EPOLLERR, userfaultfd_poll(NULL, NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL, userfaultfd_ioctl(NULL, 0, 0));
}

static void userfaultfd_test_create_poll_release(struct kunit *test)
{
	struct userfaultfd_ctx *ctx;
	struct file *file;
	int fd;

	userfaultfd_test_attach_mm(test);
	fd = userfaultfd_test_create(test);
	file = userfaultfd_test_get_file(test, fd);
	ctx = file->private_data;

	KUNIT_ASSERT_NOT_NULL(test, ctx);
	KUNIT_EXPECT_EQ(test, O_CLOEXEC | O_NONBLOCK, ctx->flags);
	KUNIT_EXPECT_EQ(test, 0, userfaultfd_features(ctx));
	KUNIT_EXPECT_FALSE(test, userfaultfd_is_initialized(ctx));
	KUNIT_EXPECT_FALSE(test, READ_ONCE(ctx->released));
	KUNIT_EXPECT_PTR_EQ(test, current->mm, ctx->mm);
	KUNIT_EXPECT_TRUE(test, file->f_mode & FMODE_NOWAIT);
	KUNIT_EXPECT_EQ(test, EPOLLERR, userfaultfd_poll(file, NULL));

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	fput(file);
	flush_delayed_fput();
}

static void userfaultfd_test_api_negotiation(struct kunit *test)
{
	struct uffdio_api request = {
		.api = UFFD_API,
	};
	struct uffdio_api response;
	struct userfaultfd_ctx *ctx;
	struct file *file;
	unsigned long mapped;
	int fd;

	userfaultfd_test_attach_mm(test);
	mapped = kunit_vm_mmap(test, NULL, 0, PAGE_SIZE, PROT_READ | PROT_WRITE,
			       MAP_PRIVATE | MAP_ANONYMOUS, 0);
	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)mapped, &request,
				     sizeof(request)));

	fd = userfaultfd_test_create(test);
	file = userfaultfd_test_get_file(test, fd);
	ctx = file->private_data;

	KUNIT_ASSERT_EQ(test, -EINVAL, userfaultfd_ioctl(file, UFFDIO_WAKE, 0));
	KUNIT_ASSERT_EQ(test, 0, userfaultfd_ioctl(file, UFFDIO_API, mapped));
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(&response, (void __user *)mapped,
				       sizeof(response)));
	KUNIT_EXPECT_EQ(test, UFFD_API, response.api);
	KUNIT_EXPECT_TRUE(test, response.features);
	KUNIT_EXPECT_TRUE(test, response.ioctls & UFFD_API_IOCTLS);
	KUNIT_EXPECT_TRUE(test, userfaultfd_is_initialized(ctx));
	KUNIT_EXPECT_TRUE(test, userfaultfd_features(ctx) &
					RUST_USERFAULTFD_FEATURE_INITIALIZED);
	KUNIT_EXPECT_EQ(test, 0, userfaultfd_poll(file, NULL));

	KUNIT_ASSERT_EQ(test, 0,
			copy_to_user((void __user *)mapped, &request,
				     sizeof(request)));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			userfaultfd_ioctl(file, UFFDIO_API, mapped));
	KUNIT_ASSERT_EQ(test, 0,
			copy_from_user(&response, (void __user *)mapped,
				       sizeof(response)));
	KUNIT_EXPECT_EQ(test, 0, response.api);
	KUNIT_EXPECT_EQ(test, 0, response.features);
	KUNIT_EXPECT_EQ(test, 0, response.ioctls);

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	fput(file);
	flush_delayed_fput();
}

static void userfaultfd_test_reference_hold(struct kunit *test)
{
	struct userfaultfd_ctx *ctx;
	struct file *file;
	int fd;

	userfaultfd_test_attach_mm(test);
	fd = userfaultfd_test_create(test);
	file = userfaultfd_test_get_file(test, fd);
	ctx = file->private_data;
	KUNIT_ASSERT_NOT_NULL(test, ctx);

	userfaultfd_ctx_get(ctx);
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&ctx->refcount));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	fput(file);
	flush_delayed_fput();

	KUNIT_EXPECT_EQ(test, 1, refcount_read(&ctx->refcount));
	KUNIT_EXPECT_TRUE(test, READ_ONCE(ctx->released));
	userfaultfd_ctx_put(ctx);
}

static void userfaultfd_test_failure_injection(struct kunit *test)
{
	struct file *file;
	u32 counts[RUST_USERFAULTFD_TEST_STAGE_COUNT];
	u32 stage;
	bool consumed;
	int fd;

	userfaultfd_test_attach_mm(test);
	rust_userfaultfd_test_reset();

	rust_userfaultfd_test_fail_next(RUST_USERFAULTFD_TEST_STAGE_CREATE);
	KUNIT_EXPECT_EQ(test, -ENOMEM, new_userfaultfd(O_CLOEXEC | O_NONBLOCK));

	rust_userfaultfd_test_fail_next(RUST_USERFAULTFD_TEST_STAGE_PUBLISH);
	KUNIT_EXPECT_EQ(test, -ENOMEM, new_userfaultfd(O_CLOEXEC | O_NONBLOCK));

	fd = userfaultfd_test_create(test);
	file = userfaultfd_test_get_file(test, fd);
	rust_userfaultfd_test_fail_next(RUST_USERFAULTFD_TEST_STAGE_API);
	KUNIT_EXPECT_EQ(test, -EIO, userfaultfd_ioctl(file, UFFDIO_API, 0));
	KUNIT_EXPECT_EQ(test, 3, rust_userfaultfd_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	fput(file);
	flush_delayed_fput();
	for (stage = 0; stage < RUST_USERFAULTFD_TEST_STAGE_COUNT; stage++)
		counts[stage] = rust_userfaultfd_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, counts[RUST_USERFAULTFD_TEST_STAGE_RELEASE]);
	KUNIT_EXPECT_EQ(test, 3, counts[RUST_USERFAULTFD_TEST_STAGE_CREATE]);
	KUNIT_EXPECT_EQ(test, 2, counts[RUST_USERFAULTFD_TEST_STAGE_PUBLISH]);
	KUNIT_EXPECT_EQ(test, 1, counts[RUST_USERFAULTFD_TEST_STAGE_API]);

	for (stage = 0; stage < RUST_USERFAULTFD_TEST_STAGE_COUNT; stage++) {
		consumed = rust_userfaultfd_test_stage(stage);
		KUNIT_EXPECT_FALSE(test, consumed);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_userfaultfd_test_count(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_userfaultfd_test_stage(U32_MAX));
	consumed =
		rust_userfaultfd_test_stage(RUST_USERFAULTFD_TEST_STAGE_COUNT);
	KUNIT_EXPECT_FALSE(test, consumed);

	stage = RUST_USERFAULTFD_TEST_STAGE_API;
	rust_userfaultfd_test_fail_next(stage);
	KUNIT_EXPECT_TRUE(test, rust_userfaultfd_test_stage(stage));
	KUNIT_EXPECT_FALSE(test, rust_userfaultfd_test_stage(stage));
}

static int userfaultfd_ref_worker(void *data)
{
	struct userfaultfd_ctx *ctx = data;
	int iteration;

	for (iteration = 0; iteration < USERFAULTFD_TEST_ITERATIONS;
	     iteration++) {
		userfaultfd_ctx_get(ctx);
		userfaultfd_ctx_put(ctx);
	}

	atomic_inc(&workers_done);
	complete(&workers_complete);
	return 0;
}

static void userfaultfd_test_concurrent_references(struct kunit *test)
{
	struct userfaultfd_ctx *ctx;
	struct task_struct *tasks[USERFAULTFD_TEST_WORKERS];
	struct file *file;
	unsigned long completed;
	unsigned long timeout;
	int index;
	int fd;

	if (num_online_cpus() < 2) {
		kunit_skip(test, "requires at least two online CPUs");
		return;
	}

	userfaultfd_test_attach_mm(test);
	fd = userfaultfd_test_create(test);
	file = userfaultfd_test_get_file(test, fd);
	ctx = file->private_data;
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	userfaultfd_ctx_get(ctx);

	atomic_set(&workers_done, 0);
	init_completion(&workers_complete);
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(userfaultfd_ref_worker, ctx,
					   "uffd-ref-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		timeout = USERFAULTFD_TEST_TIMEOUT;
		completed =
			wait_for_completion_timeout(&workers_complete, timeout);
		KUNIT_ASSERT_GT(test, completed, 0);
	}
	KUNIT_EXPECT_EQ(test, USERFAULTFD_TEST_WORKERS,
			atomic_read(&workers_done));
	KUNIT_EXPECT_EQ(test, 2, refcount_read(&ctx->refcount));

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	fput(file);
	flush_delayed_fput();
	KUNIT_EXPECT_EQ(test, 1, refcount_read(&ctx->refcount));
	userfaultfd_ctx_put(ctx);
}

static struct kunit_case userfaultfd_state_test_cases[] = {
	KUNIT_CASE(userfaultfd_test_noop),
	KUNIT_CASE(userfaultfd_test_create_poll_release),
	KUNIT_CASE(userfaultfd_test_api_negotiation),
	KUNIT_CASE(userfaultfd_test_reference_hold),
	KUNIT_CASE(userfaultfd_test_failure_injection),
	KUNIT_CASE(userfaultfd_test_concurrent_references),
	{}
};

static struct kunit_suite userfaultfd_state_test_suite = {
	.name = "userfaultfd-state",
	.test_cases = userfaultfd_state_test_cases,
};

kunit_test_suite(userfaultfd_state_test_suite);
