// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/anon_inodes.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/dma-buf.h>
#include <linux/dma-resv.h>
#include <linux/dmabuf-buffer-lifecycle-rust.h>
#include <linux/err.h>
#include <linux/fdtable.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/task_work.h>

#define DMABUF_LIFECYCLE_TEST_WORKERS 4
#define DMABUF_LIFECYCLE_TEST_ROUNDS 64
#define DMABUF_LIFECYCLE_TEST_TIMEOUT (30 * HZ)

static atomic_t dmabuf_lifecycle_release_calls;

static struct sg_table *
dmabuf_lifecycle_test_map(struct dma_buf_attachment *attach,
			  enum dma_data_direction direction)
{
	return ERR_PTR(-EOPNOTSUPP);
}

static void dmabuf_lifecycle_test_unmap(struct dma_buf_attachment *attach,
					struct sg_table *table,
					enum dma_data_direction direction)
{
}

static int dmabuf_lifecycle_test_pin(struct dma_buf_attachment *attach)
{
	return 0;
}

static void dmabuf_lifecycle_test_unpin(struct dma_buf_attachment *attach)
{
}

static void dmabuf_lifecycle_test_release(struct dma_buf *dmabuf)
{
	atomic_inc(&dmabuf_lifecycle_release_calls);
}

static const struct dma_buf_ops dmabuf_lifecycle_test_ops = {
	.map_dma_buf = dmabuf_lifecycle_test_map,
	.unmap_dma_buf = dmabuf_lifecycle_test_unmap,
	.release = dmabuf_lifecycle_test_release,
};

static const struct file_operations dmabuf_lifecycle_test_dummy_fops = {
	.owner = THIS_MODULE,
};

static void dmabuf_lifecycle_test_reset(atomic_t *release_calls)
{
	atomic_set(&dmabuf_lifecycle_release_calls, 0);
	if (release_calls)
		atomic_set(release_calls, 0);
}

static void dmabuf_lifecycle_test_finish_fputs(void)
{
	task_work_run();
	flush_delayed_fput();
}

static void dmabuf_lifecycle_test_init_info(struct dma_buf_export_info *info,
					    size_t size, struct dma_resv *resv)
{
	memset(info, 0, sizeof(*info));
	info->exp_name = "dmabuf-buffer-lifecycle-test";
	info->owner = THIS_MODULE;
	info->ops = &dmabuf_lifecycle_test_ops;
	info->size = size;
	info->flags = O_RDONLY | O_CLOEXEC;
	info->resv = resv;
	info->priv = info;
}

static struct dma_buf *dmabuf_lifecycle_test_export(size_t size,
						    struct dma_resv *resv)
{
	struct dma_buf_export_info info;

	dmabuf_lifecycle_test_init_info(&info, size, resv);
	return dma_buf_export(&info);
}

static void dmabuf_lifecycle_test_expect_invalid_export(
	struct kunit *test, const struct dma_buf_export_info *info)
{
	struct dma_buf *dmabuf;

	kunit_warning_suppress(test)
	{
		dmabuf = dma_buf_export(info);
		KUNIT_EXPECT_TRUE(test, IS_ERR(dmabuf));
		if (IS_ERR(dmabuf))
			KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(dmabuf));
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
}

static unsigned int dmabuf_lifecycle_test_drain_iter(void)
{
	struct dma_buf *dmabuf;
	unsigned int count = 0;

	dmabuf = dma_buf_iter_begin();
	while (dmabuf) {
		count++;
		dmabuf = dma_buf_iter_next(dmabuf);
	}

	return count;
}

static void dmabuf_lifecycle_test_case_common_lifecycle(struct kunit *test)
{
	struct dma_buf_export_info info;
	struct dma_buf *dmabuf;
	struct dma_resv external_resv;

	dmabuf_lifecycle_test_reset(NULL);
	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	dmabuf = dma_buf_export(&info);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	KUNIT_EXPECT_EQ(test, 4096U, dmabuf->size);
	KUNIT_EXPECT_PTR_EQ(test, info.ops, dmabuf->ops);
	KUNIT_EXPECT_PTR_EQ(test, info.priv, dmabuf->priv);
	KUNIT_EXPECT_PTR_EQ(test, info.owner, dmabuf->owner);
	KUNIT_EXPECT_PTR_EQ(test, info.exp_name, dmabuf->exp_name);
	KUNIT_ASSERT_NOT_NULL(test, dmabuf->file);
	KUNIT_EXPECT_PTR_EQ(test, dmabuf, dmabuf->file->private_data);
	KUNIT_EXPECT_PTR_EQ(test, dmabuf,
			    dmabuf->file->f_path.dentry->d_fsdata);
	KUNIT_EXPECT_PTR_EQ(test, (struct dma_resv *)&dmabuf[1], dmabuf->resv);
	KUNIT_EXPECT_TRUE(test, list_empty(&dmabuf->attachments));
	KUNIT_EXPECT_EQ(test, 0U, dmabuf->cb_in.active);
	KUNIT_EXPECT_EQ(test, 0U, dmabuf->cb_out.active);

	KUNIT_EXPECT_GE(test, dmabuf_lifecycle_test_drain_iter(), 1U);
	dma_buf_put(dmabuf);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dmabuf_lifecycle_release_calls));

	dma_resv_init(&external_resv);
	dmabuf_lifecycle_test_init_info(&info, 8192, &external_resv);
	dmabuf = dma_buf_export(&info);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	KUNIT_EXPECT_PTR_EQ(test, &external_resv, dmabuf->resv);
	dma_buf_put(dmabuf);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&dmabuf_lifecycle_release_calls));
	dma_resv_fini(&external_resv);
}

static void
dmabuf_lifecycle_test_case_fd_reference_lifecycle(struct kunit *test)
{
	struct dma_buf *dmabuf;
	struct dma_buf *acquired;
	struct dma_buf *second;
	int reserved;
	int fd;

	dmabuf_lifecycle_test_reset(NULL);
	dmabuf = dmabuf_lifecycle_test_export(1024, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	fd = dma_buf_fd(dmabuf, O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);
	acquired = dma_buf_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(acquired));
	KUNIT_EXPECT_PTR_EQ(test, dmabuf, acquired);
	second = dma_buf_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(second));
	KUNIT_EXPECT_PTR_EQ(test, dmabuf, second);

	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dmabuf_lifecycle_release_calls));
	dma_buf_put(acquired);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dmabuf_lifecycle_release_calls));
	dma_buf_put(second);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dmabuf_lifecycle_release_calls));

	dmabuf = dmabuf_lifecycle_test_export(2048, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	reserved = get_unused_fd_flags(O_CLOEXEC);
	KUNIT_ASSERT_GE(test, reserved, 0);
	dma_buf_fd_install(dmabuf, reserved);
	acquired = dma_buf_get(reserved);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(acquired));
	KUNIT_EXPECT_PTR_EQ(test, dmabuf, acquired);
	KUNIT_EXPECT_EQ(test, 0, close_fd(reserved));
	dma_buf_put(acquired);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&dmabuf_lifecycle_release_calls));
}

static void dmabuf_lifecycle_test_case_validation(struct kunit *test)
{
	struct dma_buf_export_info info;
	struct dma_buf_ops ops;
	struct dma_buf *dmabuf;

	dmabuf_lifecycle_test_reset(NULL);
	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	info.priv = NULL;
	dmabuf_lifecycle_test_expect_invalid_export(test, &info);

	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	info.ops = NULL;
	dmabuf_lifecycle_test_expect_invalid_export(test, &info);

	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	ops = dmabuf_lifecycle_test_ops;
	ops.map_dma_buf = NULL;
	info.ops = &ops;
	dmabuf_lifecycle_test_expect_invalid_export(test, &info);

	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	ops = dmabuf_lifecycle_test_ops;
	ops.unmap_dma_buf = NULL;
	info.ops = &ops;
	dmabuf_lifecycle_test_expect_invalid_export(test, &info);

	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	ops = dmabuf_lifecycle_test_ops;
	ops.release = NULL;
	info.ops = &ops;
	dmabuf_lifecycle_test_expect_invalid_export(test, &info);

	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	ops = dmabuf_lifecycle_test_ops;
	ops.pin = dmabuf_lifecycle_test_pin;
	info.ops = &ops;
	dmabuf_lifecycle_test_expect_invalid_export(test, &info);

	dmabuf_lifecycle_test_init_info(&info, 4096, NULL);
	ops = dmabuf_lifecycle_test_ops;
	ops.unpin = dmabuf_lifecycle_test_unpin;
	info.ops = &ops;
	dmabuf_lifecycle_test_expect_invalid_export(test, &info);

#ifdef CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE
	dmabuf_lifecycle_test_expect_invalid_export(test, NULL);
#endif

	kunit_warning_suppress(test)
	{
		dma_buf_put(NULL);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}

	dmabuf = dmabuf_lifecycle_test_export(4096, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	dma_buf_put(dmabuf);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dmabuf_lifecycle_release_calls));
}

static void dmabuf_lifecycle_test_case_error_paths(struct kunit *test)
{
	struct dma_buf *dmabuf;
	int dummy_fd;

	dmabuf_lifecycle_test_reset(NULL);
	KUNIT_EXPECT_EQ(test, -EINVAL, dma_buf_fd(NULL, O_CLOEXEC));

	dmabuf = dma_buf_get(-1);
	KUNIT_EXPECT_TRUE(test, IS_ERR(dmabuf));
	if (IS_ERR(dmabuf))
		KUNIT_EXPECT_EQ(test, -EBADF, PTR_ERR(dmabuf));

	dummy_fd = anon_inode_getfd("dmabuf-lifecycle-nonbuffer",
				    &dmabuf_lifecycle_test_dummy_fops, NULL,
				    O_RDONLY | O_CLOEXEC);
	KUNIT_ASSERT_GE(test, dummy_fd, 0);
	dmabuf = dma_buf_get(dummy_fd);
	KUNIT_EXPECT_TRUE(test, IS_ERR(dmabuf));
	if (IS_ERR(dmabuf))
		KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(dmabuf));
	KUNIT_EXPECT_EQ(test, 0, close_fd(dummy_fd));
	dmabuf_lifecycle_test_finish_fputs();
}

static void dmabuf_lifecycle_test_case_iteration_removal(struct kunit *test)
{
	struct dma_buf *dmabufs[3];
	unsigned int index;

	dmabuf_lifecycle_test_reset(NULL);
	for (index = 0; index < ARRAY_SIZE(dmabufs); index++) {
		dmabufs[index] =
			dmabuf_lifecycle_test_export(4096 + index, NULL);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabufs[index]));
	}

	KUNIT_EXPECT_GE(test, dmabuf_lifecycle_test_drain_iter(),
			ARRAY_SIZE(dmabufs));
	for (index = 0; index < ARRAY_SIZE(dmabufs); index++)
		dma_buf_put(dmabufs[index]);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(dmabufs),
			atomic_read(&dmabuf_lifecycle_release_calls));

	dmabuf_lifecycle_test_drain_iter();
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(dmabufs),
			atomic_read(&dmabuf_lifecycle_release_calls));
}

struct dmabuf_lifecycle_test_worker_set;

struct dmabuf_lifecycle_test_worker {
	struct task_struct *task;
	struct completion complete;
	struct dmabuf_lifecycle_test_worker_set *set;
};

struct dmabuf_lifecycle_test_worker_set {
	struct dmabuf_lifecycle_test_worker
		workers[DMABUF_LIFECYCLE_TEST_WORKERS];
	atomic_t done;
	atomic_t errors;
};

static int dmabuf_lifecycle_test_worker(void *data)
{
	struct dmabuf_lifecycle_test_worker *worker = data;
	struct dmabuf_lifecycle_test_worker_set *set = worker->set;
	unsigned int round;

	for (round = 0; round < DMABUF_LIFECYCLE_TEST_ROUNDS; round++) {
		struct dma_buf *dmabuf;
		struct dma_buf *acquired;
		int fd;

		dmabuf = dmabuf_lifecycle_test_export(256 + round, NULL);
		if (IS_ERR_OR_NULL(dmabuf)) {
			atomic_inc(&set->errors);
			continue;
		}

		fd = dma_buf_fd(dmabuf, O_CLOEXEC);
		if (fd < 0) {
			atomic_inc(&set->errors);
			dma_buf_put(dmabuf);
			continue;
		}

		acquired = dma_buf_get(fd);
		if (IS_ERR_OR_NULL(acquired)) {
			atomic_inc(&set->errors);
			close_fd(fd);
			continue;
		}
		if (acquired != dmabuf)
			atomic_inc(&set->errors);
		if (close_fd(fd))
			atomic_inc(&set->errors);

		dmabuf_lifecycle_test_drain_iter();
		dma_buf_put(acquired);
	}

	atomic_inc(&set->done);
	complete(&worker->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void dmabuf_lifecycle_test_stop_workers(void *data)
{
	struct dmabuf_lifecycle_test_worker_set *set = data;
	unsigned int index;

	for (index = 0; index < DMABUF_LIFECYCLE_TEST_WORKERS; index++) {
		if (!set->workers[index].task ||
		    IS_ERR(set->workers[index].task))
			continue;
		kthread_stop(set->workers[index].task);
	}
}

static void dmabuf_lifecycle_test_case_concurrent(struct kunit *test)
{
	struct dmabuf_lifecycle_test_worker_set *set;
	unsigned long timeout;
	unsigned int index;
	int ret;

	if (num_online_cpus() < DMABUF_LIFECYCLE_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}

	dmabuf_lifecycle_test_reset(NULL);
	set = kunit_kzalloc(test, sizeof(*set), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, set);
	for (index = 0; index < DMABUF_LIFECYCLE_TEST_WORKERS; index++) {
		init_completion(&set->workers[index].complete);
		set->workers[index].set = set;
	}
	atomic_set(&set->done, 0);
	atomic_set(&set->errors, 0);

	ret = kunit_add_action_or_reset(
		test, dmabuf_lifecycle_test_stop_workers, set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	for (index = 0; index < DMABUF_LIFECYCLE_TEST_WORKERS; index++) {
		set->workers[index].task = kthread_run(
			dmabuf_lifecycle_test_worker, &set->workers[index],
			"dmabuf-lifecycle-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(set->workers[index].task));
	}

	for (index = 0; index < DMABUF_LIFECYCLE_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(
			&set->workers[index].complete,
			DMABUF_LIFECYCLE_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, DMABUF_LIFECYCLE_TEST_WORKERS,
			atomic_read(&set->done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&set->errors));
	kunit_remove_action(test, dmabuf_lifecycle_test_stop_workers, set);
	dmabuf_lifecycle_test_stop_workers(set);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test,
			DMABUF_LIFECYCLE_TEST_WORKERS *
				DMABUF_LIFECYCLE_TEST_ROUNDS,
			atomic_read(&dmabuf_lifecycle_release_calls));
}

#ifdef CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE

static void dmabuf_lifecycle_test_case_direct_entries(struct kunit *test)
{
	static const struct {
		u32 stage;
		u32 minimum;
	} expected_stages[] = {
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FD_ENTRY, 1U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FD_INSTALL_ENTRY, 1U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_GET_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_PUT_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_ITER_BEGIN_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_ITER_NEXT_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_LIST_ADD_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_LIST_DEL_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FILE_RELEASE_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_BUFFER_RELEASE_ENTRY, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_TRACE, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FD_TRACE, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_GET_TRACE, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_PUT_TRACE, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_EXPORT_PUBLISHED, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_FILE_RELEASE_REMOVED, 2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_BUFFER_RELEASE_CALLED,
		  2U },
		{ RUST_DMABUF_BUFFER_LIFECYCLE_STAGE_BUFFER_RELEASE_FINAL, 2U },
	};
	struct dma_buf *dmabuf;
	struct dma_buf *acquired;
	unsigned int index;
	int reserved;
	int fd;

	dmabuf_lifecycle_test_reset(NULL);
	rust_dmabuf_buffer_lifecycle_test_reset();

	dmabuf = dmabuf_lifecycle_test_export(1024, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	fd = dma_buf_fd(dmabuf, O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);
	acquired = dma_buf_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(acquired));
	KUNIT_EXPECT_GE(test, dmabuf_lifecycle_test_drain_iter(), 1U);
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	dma_buf_put(acquired);
	dmabuf_lifecycle_test_finish_fputs();

	dmabuf = dmabuf_lifecycle_test_export(2048, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	reserved = get_unused_fd_flags(O_CLOEXEC);
	KUNIT_ASSERT_GE(test, reserved, 0);
	dma_buf_fd_install(dmabuf, reserved);
	acquired = dma_buf_get(reserved);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(acquired));
	KUNIT_EXPECT_GE(test, dmabuf_lifecycle_test_drain_iter(), 1U);
	KUNIT_EXPECT_EQ(test, 0, close_fd(reserved));
	dma_buf_put(acquired);
	dmabuf_lifecycle_test_finish_fputs();

	for (index = 0; index < ARRAY_SIZE(expected_stages); index++) {
		KUNIT_EXPECT_GE(test,
				rust_dmabuf_buffer_lifecycle_test_count(
					expected_stages[index].stage),
				expected_stages[index].minimum);
	}
}

static void dmabuf_lifecycle_test_recover(struct kunit *test,
					  int expected_release)
{
	struct dma_buf *dmabuf;
	struct dma_buf *acquired;
	int fd;

	dmabuf = dmabuf_lifecycle_test_export(1024, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
	fd = dma_buf_fd(dmabuf, O_CLOEXEC);
	KUNIT_ASSERT_GE(test, fd, 0);
	acquired = dma_buf_get(fd);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(acquired));
	KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, expected_release,
			atomic_read(&dmabuf_lifecycle_release_calls));
	dma_buf_put(acquired);
	dmabuf_lifecycle_test_finish_fputs();
	KUNIT_EXPECT_EQ(test, expected_release + 1,
			atomic_read(&dmabuf_lifecycle_release_calls));
}

static void dmabuf_lifecycle_test_failure_stage(struct kunit *test, u32 failure,
						int expected_error)
{
	struct dma_buf *dmabuf;
	struct dma_buf *acquired;
	int fd;
	int expected_release = 0;

	dmabuf_lifecycle_test_reset(NULL);
	rust_dmabuf_buffer_lifecycle_test_reset();
	rust_dmabuf_buffer_lifecycle_test_fail_next(failure);

	if (failure <= RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_EXPORT_BUFFER) {
		dmabuf = dmabuf_lifecycle_test_export(1024, NULL);
		KUNIT_EXPECT_TRUE(test, IS_ERR(dmabuf));
		if (IS_ERR(dmabuf))
			KUNIT_EXPECT_EQ(test, expected_error, PTR_ERR(dmabuf));
		dmabuf_lifecycle_test_finish_fputs();
	} else if (failure == RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_FD_RESERVE) {
		dmabuf = dmabuf_lifecycle_test_export(1024, NULL);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
		fd = dma_buf_fd(dmabuf, O_CLOEXEC);
		KUNIT_EXPECT_EQ(test, expected_error, fd);
		dma_buf_put(dmabuf);
		dmabuf_lifecycle_test_finish_fputs();
		expected_release = 1;
	} else {
		dmabuf = dmabuf_lifecycle_test_export(1024, NULL);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(dmabuf));
		fd = dma_buf_fd(dmabuf, O_CLOEXEC);
		KUNIT_ASSERT_GE(test, fd, 0);
		acquired = dma_buf_get(fd);
		KUNIT_EXPECT_TRUE(test, IS_ERR(acquired));
		if (IS_ERR(acquired))
			KUNIT_EXPECT_EQ(test, expected_error,
					PTR_ERR(acquired));
		KUNIT_EXPECT_EQ(test, 0, close_fd(fd));
		dmabuf_lifecycle_test_finish_fputs();
		expected_release = 1;
	}

	KUNIT_EXPECT_EQ(test, 1U,
			rust_dmabuf_buffer_lifecycle_test_failure_count());
	KUNIT_EXPECT_EQ(test, expected_release,
			atomic_read(&dmabuf_lifecycle_release_calls));
	dmabuf_lifecycle_test_recover(test, expected_release);
	KUNIT_EXPECT_EQ(test, 1U,
			rust_dmabuf_buffer_lifecycle_test_failure_count());
}

static void dmabuf_lifecycle_test_case_failure_rollback(struct kunit *test)
{
	dmabuf_lifecycle_test_failure_stage(
		test, RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_EXPORT_MODULE, -ENOENT);
	dmabuf_lifecycle_test_failure_stage(
		test, RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_EXPORT_FILE, -ENOMEM);
	dmabuf_lifecycle_test_failure_stage(
		test, RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_EXPORT_BUFFER, -ENOMEM);
	dmabuf_lifecycle_test_failure_stage(
		test, RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_FD_RESERVE, -ENOMEM);
	dmabuf_lifecycle_test_failure_stage(
		test, RUST_DMABUF_BUFFER_LIFECYCLE_FAIL_GET_FILE, -EBADF);
}

#endif /* CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE */

static struct kunit_case dmabuf_lifecycle_test_cases[] = {
	KUNIT_CASE(dmabuf_lifecycle_test_case_common_lifecycle),
	KUNIT_CASE(dmabuf_lifecycle_test_case_fd_reference_lifecycle),
	KUNIT_CASE(dmabuf_lifecycle_test_case_validation),
	KUNIT_CASE(dmabuf_lifecycle_test_case_error_paths),
	KUNIT_CASE(dmabuf_lifecycle_test_case_iteration_removal),
	KUNIT_CASE(dmabuf_lifecycle_test_case_concurrent),
#ifdef CONFIG_RUST_DMABUF_BUFFER_LIFECYCLE_STATE
	KUNIT_CASE(dmabuf_lifecycle_test_case_direct_entries),
	KUNIT_CASE(dmabuf_lifecycle_test_case_failure_rollback),
#endif
	{}
};

static int dmabuf_lifecycle_test_suite_init(struct kunit *test)
{
	dmabuf_lifecycle_test_reset(NULL);
	dmabuf_lifecycle_test_finish_fputs();
	return 0;
}

static void dmabuf_lifecycle_test_suite_exit(struct kunit *test)
{
	dmabuf_lifecycle_test_finish_fputs();
}

static struct kunit_suite dmabuf_lifecycle_test_suite = {
	.name = "dmabuf-buffer-lifecycle-state",
	.test_cases = dmabuf_lifecycle_test_cases,
	.init = dmabuf_lifecycle_test_suite_init,
	.exit = dmabuf_lifecycle_test_suite_exit,
};

kunit_test_suite(dmabuf_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for native DMA-buf buffer lifecycle state");
MODULE_LICENSE("GPL");
