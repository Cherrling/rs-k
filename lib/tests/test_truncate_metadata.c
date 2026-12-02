// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/file.h>
#include <linux/fs.h>
#include <linux/fs_struct.h>
#include <linux/kthread.h>
#include <linux/mount.h>
#include <linux/namei.h>
#include <linux/path.h>
#include <linux/sched.h>
#include <linux/truncate-metadata-rust.h>
#include <linux/unmount-propagation-rust.h>
#include <uapi/linux/mount.h>

#include "../../fs/internal.h"

#define TRUNCATE_TEST_TIMEOUT (10 * HZ)
#define TRUNCATE_TEST_WORKERS 4
#define TRUNCATE_TEST_CYCLES 4

static atomic_t truncate_test_next = ATOMIC_INIT(0);

struct truncate_test_context {
	char dir[64];
	struct fs_struct *old_fs;
};

struct truncate_test_worker {
	const struct truncate_test_context *ctx;
	struct completion done;
	atomic_t errors;
	unsigned int index;
	unsigned int cycles;
};

static int truncate_test_mkdir(const char *path)
{
	struct filename *name;
	int ret;

	name = getname_kernel(path);
	if (IS_ERR(name))
		return PTR_ERR(name);
	ret = filename_mkdirat(AT_FDCWD, name, 0755);
	putname(name);
	return ret;
}

static int truncate_test_rmdir(const char *path)
{
	struct filename *name;
	int ret;

	name = getname_kernel(path);
	if (IS_ERR(name))
		return PTR_ERR(name);
	ret = filename_rmdir(AT_FDCWD, name);
	putname(name);
	return ret;
}

static int truncate_test_mount(struct truncate_test_context *ctx)
{
	struct path target;
	unsigned int id;
	int ret;

	id = atomic_inc_return(&truncate_test_next);
	scnprintf(ctx->dir, sizeof(ctx->dir), "/truncate-metadata-%u", id);
	ret = truncate_test_mkdir(ctx->dir);
	if (ret)
		return ret;

	ret = kern_path(ctx->dir, LOOKUP_FOLLOW, &target);
	if (ret)
		goto out_rmdir;
	ret = path_mount("truncate_test", &target, "tmpfs",
			 MS_NOSUID | MS_NODEV, NULL);
	path_put(&target);
	if (ret)
		goto out_rmdir;
	return 0;

out_rmdir:
	truncate_test_rmdir(ctx->dir);
	return ret;
}

static void truncate_test_unmount(struct truncate_test_context *ctx)
{
	struct path mounted;

	if (!kern_path(ctx->dir, LOOKUP_FOLLOW, &mounted)) {
		if (path_mounted(&mounted))
			path_umount(&mounted, MNT_DETACH);
		else
			path_put(&mounted);
	}
	truncate_test_rmdir(ctx->dir);
}

static int truncate_test_file_path(const struct truncate_test_context *ctx,
				   char *path, size_t size)
{
	unsigned int id = atomic_inc_return(&truncate_test_next);
	int length;

	length = scnprintf(path, size, "%s/file-%u", ctx->dir, id);
	return length < size ? 0 : -ENAMETOOLONG;
}

static struct file *
truncate_test_create_file(const struct truncate_test_context *ctx)
{
	char path[96];

	if (truncate_test_file_path(ctx, path, sizeof(path)))
		return ERR_PTR(-ENAMETOOLONG);
	return filp_open(path, O_CREAT | O_RDWR, 0600);
}

static int truncate_test_change(struct file *file, struct iattr *attr)
{
	struct inode *inode = file_inode(file);
	int ret;

	inode_lock(inode);
	ret = notify_change(file_mnt_idmap(file), file->f_path.dentry, attr,
			    NULL);
	inode_unlock(inode);
	return ret;
}

static int truncate_test_set_mode(struct file *file, umode_t mode)
{
	struct iattr attr = {
		.ia_valid = ATTR_MODE,
		.ia_mode = mode,
	};

	return truncate_test_change(file, &attr);
}

static void truncate_test_basic(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;
	struct file *file;
	int ret;

	file = truncate_test_create_file(ctx);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	KUNIT_EXPECT_EQ(test, 0, i_size_read(file_inode(file)));

	ret = do_truncate(file_mnt_idmap(file), file->f_path.dentry, 4096, 0,
			  file);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 4096, i_size_read(file_inode(file)));

	ret = do_truncate(file_mnt_idmap(file), file->f_path.dentry, 1024, 0,
			  file);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1024, i_size_read(file_inode(file)));
	filp_close(file, NULL);
}

static void truncate_test_invalid_size(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;
	struct file *file;
	int ret;

	file = truncate_test_create_file(ctx);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	ret = do_truncate(file_mnt_idmap(file), file->f_path.dentry, -1, 0,
			  file);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, 0, i_size_read(file_inode(file)));
	filp_close(file, NULL);
}

static void truncate_test_metadata(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;
	struct iattr noop = {
		.ia_valid = ATTR_KILL_SUID,
	};
	struct file *file;
	int ret;

	file = truncate_test_create_file(ctx);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	KUNIT_EXPECT_EQ(test, 0, truncate_test_set_mode(file, 0640));
	KUNIT_EXPECT_EQ(test, 0640, file_inode(file)->i_mode & S_IALLUGO);

	ret = truncate_test_change(file, &noop);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0640, file_inode(file)->i_mode & S_IALLUGO);
	filp_close(file, NULL);
}

static void truncate_test_setid_cleanup(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;
	struct iattr kill_suid = {
		.ia_valid = ATTR_KILL_SUID,
	};
	struct iattr kill_sgid = {
		.ia_valid = ATTR_KILL_SGID,
	};
	struct file *file;
	int ret;

	file = truncate_test_create_file(ctx);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));

	KUNIT_ASSERT_EQ(test, 0, truncate_test_set_mode(file, 04755));
	ret = truncate_test_change(file, &kill_suid);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0755, file_inode(file)->i_mode & S_IALLUGO);

	KUNIT_ASSERT_EQ(test, 0, truncate_test_set_mode(file, 02755));
	ret = truncate_test_change(file, &kill_sgid);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 0755, file_inode(file)->i_mode & S_IALLUGO);
	filp_close(file, NULL);
}

static void truncate_test_timestamps(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;
	struct timespec64 atime = {
		.tv_sec = 123,
	};
	struct timespec64 mtime = {
		.tv_sec = 456,
	};
	struct iattr attr = {
		.ia_valid = ATTR_ATIME_SET | ATTR_MTIME_SET,
		.ia_atime = atime,
		.ia_mtime = mtime,
	};
	struct inode *inode;
	struct file *file;
	int ret;

	file = truncate_test_create_file(ctx);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
	inode = file_inode(file);
	ret = truncate_test_change(file, &attr);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, atime.tv_sec, inode_get_atime(inode).tv_sec);
	KUNIT_EXPECT_EQ(test, mtime.tv_sec, inode_get_mtime(inode).tv_sec);
	filp_close(file, NULL);
}

#if defined(CONFIG_RUST_TRUNCATE_METADATA) && \
	defined(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)
static void truncate_test_failures(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;
	unsigned int stage;
	struct file *file;
	int ret;

	for (stage = RUST_TRUNCATE_TEST_DO_ENTRY;
	     stage <= RUST_TRUNCATE_TEST_NOTIFY_SETATTR; stage++) {
		file = truncate_test_create_file(ctx);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(file));
		rust_truncate_test_reset();
		rust_truncate_test_fail_next(stage);
		ret = do_truncate(file_mnt_idmap(file), file->f_path.dentry,
				  4096, 0, file);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, ret, "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_truncate_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1, rust_truncate_test_failure_count());
		filp_close(file, NULL);
	}
}
#endif

static int truncate_test_worker(void *data)
{
	struct truncate_test_worker *worker = data;
	struct fs_struct *old_fs;
	unsigned int index;

	old_fs = __override_init_fs();
	for (index = 0; index < worker->cycles; index++) {
		struct file *file;

		file = truncate_test_create_file(worker->ctx);
		if (IS_ERR_OR_NULL(file) ||
		    do_truncate(file_mnt_idmap(file), file->f_path.dentry,
				index % 2 ? 4096 : 1024, 0, file) ||
		    i_size_read(file_inode(file)) != (index % 2 ? 4096 : 1024))
			atomic_inc(&worker->errors);
		if (!IS_ERR_OR_NULL(file))
			filp_close(file, NULL);
	}
	__revert_init_fs(old_fs);
	complete(&worker->done);
	return 0;
}

static void truncate_test_concurrent(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;
	struct truncate_test_worker workers[TRUNCATE_TEST_WORKERS] = {};
	struct task_struct *tasks[TRUNCATE_TEST_WORKERS] = {};
	unsigned int index;
	unsigned long timeout;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].ctx = ctx;
		workers[index].index = index;
		workers[index].cycles = TRUNCATE_TEST_CYCLES;
		tasks[index] = kthread_run(truncate_test_worker,
					   &workers[index], "truncate-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      TRUNCATE_TEST_TIMEOUT);
		KUNIT_EXPECT_TRUE(test, timeout > 0);
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
	for (index = 0; index < ARRAY_SIZE(workers); index++)
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
}

static struct kunit_case truncate_test_cases[] = {
	KUNIT_CASE(truncate_test_basic),
	KUNIT_CASE(truncate_test_invalid_size),
	KUNIT_CASE(truncate_test_metadata),
	KUNIT_CASE(truncate_test_setid_cleanup),
	KUNIT_CASE(truncate_test_timestamps),
#if defined(CONFIG_RUST_TRUNCATE_METADATA) && \
	defined(CONFIG_TRUNCATE_METADATA_KUNIT_TEST)
	KUNIT_CASE(truncate_test_failures),
#endif
	KUNIT_CASE(truncate_test_concurrent),
	{}
};

static int truncate_test_init(struct kunit *test)
{
	struct truncate_test_context *ctx;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	if (!ctx)
		return -ENOMEM;
	test->priv = ctx;
	ctx->old_fs = __override_init_fs();
	ret = truncate_test_mount(ctx);
	if (!ret)
		return 0;
	__revert_init_fs(ctx->old_fs);
	return ret;
}

static void truncate_test_exit(struct kunit *test)
{
	struct truncate_test_context *ctx = test->priv;

	truncate_test_unmount(ctx);
	__revert_init_fs(ctx->old_fs);
}

static struct kunit_suite truncate_test_suite = {
	.name = "truncate_metadata",
	.init = truncate_test_init,
	.exit = truncate_test_exit,
	.test_cases = truncate_test_cases,
};

kunit_test_suite(truncate_test_suite);

MODULE_DESCRIPTION("KUnit tests for truncate and metadata commit");
MODULE_LICENSE("GPL");
