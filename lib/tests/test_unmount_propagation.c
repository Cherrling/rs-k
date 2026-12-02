// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/fs.h>
#include <linux/fs_struct.h>
#include <linux/kthread.h>
#include <linux/mount.h>
#include <linux/path.h>
#include <linux/sched.h>
#include <linux/unmount-propagation-rust.h>
#include <uapi/linux/mount.h>

#include "../../fs/internal.h"
#include "../../fs/mount.h"

#define UNMOUNT_TEST_TIMEOUT (10 * HZ)
#define UNMOUNT_TEST_WORKERS 4
#define UNMOUNT_TEST_CYCLES 4

static atomic_t unmount_test_next = ATOMIC_INIT(0);

struct unmount_test_worker {
	struct completion done;
	atomic_t errors;
	unsigned int cycles;
};

static int unmount_test_mkdir(const char *path)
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

static int unmount_test_rmdir(const char *path)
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

static int unmount_test_name(char *path, size_t size, const char *suffix)
{
	int length;
	unsigned int id;

	id = atomic_inc_return(&unmount_test_next);
	length = scnprintf(path, size, "/unmount-%u%s", id, suffix);
	return length < size ? 0 : -ENAMETOOLONG;
}

static int unmount_test_mount_dir(const char *dir, struct path *mounted)
{
	struct path target;
	int ret;

	ret = unmount_test_mkdir(dir);
	if (ret && ret != -EEXIST)
		return ret;

	ret = kern_path(dir, LOOKUP_FOLLOW, &target);
	if (ret)
		return ret;
	ret = path_mount("unmount_test", &target, "tmpfs", MS_NOSUID | MS_NODEV,
			 NULL);
	path_put(&target);
	if (ret)
		return ret;

	ret = kern_path(dir, LOOKUP_FOLLOW, mounted);
	if (ret)
		return ret;
	if (!path_mounted(mounted)) {
		path_put(mounted);
		return -EINVAL;
	}
	return 0;
}

static int unmount_test_get_path(const char *path, struct path *result)
{
	int ret;

	ret = kern_path(path, LOOKUP_FOLLOW, result);
	if (ret)
		return ret;
	if (!path_mounted(result)) {
		path_put(result);
		return -EINVAL;
	}
	return 0;
}

static bool unmount_test_is_mounted(const char *path)
{
	struct path current_path;
	bool mounted;

	if (kern_path(path, LOOKUP_FOLLOW, &current_path))
		return false;
	mounted = path_mounted(&current_path);
	path_put(&current_path);
	return mounted;
}

static int unmount_test_mount(const char *dir, struct path *mounted)
{
	int ret;

	ret = unmount_test_mount_dir(dir, mounted);
	if (ret)
		unmount_test_rmdir(dir);
	return ret;
}

static void unmount_test_cleanup(const char *dir)
{
	struct path mounted;

	if (!unmount_test_get_path(dir, &mounted))
		path_umount(&mounted, MNT_DETACH);
	unmount_test_rmdir(dir);
}

static void unmount_test_basic(struct kunit *test)
{
	struct path mounted;
	char dir[64];

	KUNIT_ASSERT_EQ(test, 0, unmount_test_name(dir, sizeof(dir), ""));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(dir, &mounted));
	KUNIT_EXPECT_TRUE(test, path_mounted(&mounted));

	KUNIT_EXPECT_EQ(test, 0, path_umount(&mounted, 0));
	KUNIT_EXPECT_FALSE(test, unmount_test_is_mounted(dir));
	KUNIT_EXPECT_EQ(test, 0, unmount_test_rmdir(dir));
}

static void unmount_test_busy_and_detach(struct kunit *test)
{
	struct path mounted;
	struct path extra;
	char dir[64];

	KUNIT_ASSERT_EQ(test, 0, unmount_test_name(dir, sizeof(dir), ""));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(dir, &mounted));
	KUNIT_ASSERT_EQ(test, 0, kern_path(dir, LOOKUP_FOLLOW, &extra));

	KUNIT_EXPECT_EQ(test, -EBUSY, path_umount(&mounted, 0));
	KUNIT_EXPECT_TRUE(test, unmount_test_is_mounted(dir));
	KUNIT_EXPECT_EQ(test, 0, path_umount(&extra, MNT_DETACH));
	KUNIT_EXPECT_FALSE(test, unmount_test_is_mounted(dir));
	KUNIT_EXPECT_EQ(test, 0, unmount_test_rmdir(dir));
}

static void unmount_test_expire(struct kunit *test)
{
	struct path mounted;
	char dir[64];

	KUNIT_ASSERT_EQ(test, 0, unmount_test_name(dir, sizeof(dir), ""));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(dir, &mounted));

	KUNIT_EXPECT_EQ(test, -EAGAIN, path_umount(&mounted, MNT_EXPIRE));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_get_path(dir, &mounted));
	KUNIT_EXPECT_EQ(test, 0, path_umount(&mounted, MNT_EXPIRE));
	KUNIT_EXPECT_FALSE(test, unmount_test_is_mounted(dir));
	KUNIT_EXPECT_EQ(test, 0, unmount_test_rmdir(dir));
}

static int unmount_test_shared_mount(const char *source, const char *target)
{
	struct path target_path;
	int ret;

	ret = unmount_test_mkdir(target);
	if (ret && ret != -EEXIST)
		return ret;
	ret = kern_path(target, LOOKUP_FOLLOW, &target_path);
	if (ret)
		return ret;
	ret = path_mount(source, &target_path, NULL, MS_BIND | MS_REC, NULL);
	path_put(&target_path);
	return ret;
}

static void unmount_test_propagation(struct kunit *test)
{
	struct path mounted;
	char source[64];
	char target[64];
	char source_child[96];
	char target_child[96];
	int ret;

	KUNIT_ASSERT_EQ(test, 0,
			unmount_test_name(source, sizeof(source), "a"));
	KUNIT_ASSERT_EQ(test, 0,
			unmount_test_name(target, sizeof(target), "b"));
	scnprintf(source_child, sizeof(source_child), "%s/child", source);
	scnprintf(target_child, sizeof(target_child), "%s/child", target);

	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(source, &mounted));
	KUNIT_ASSERT_EQ(test, 0,
			path_mount(NULL, &mounted, NULL, MS_SHARED, NULL));
	path_put(&mounted);

	KUNIT_ASSERT_EQ(test, 0, unmount_test_shared_mount(source, target));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mkdir(source_child));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(source_child, &mounted));
	KUNIT_ASSERT_TRUE(test, unmount_test_is_mounted(target_child));

	ret = path_umount(&mounted, MNT_DETACH);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_FALSE(test, unmount_test_is_mounted(source_child));
	KUNIT_EXPECT_FALSE(test, unmount_test_is_mounted(target_child));

	unmount_test_cleanup(target);
	unmount_test_cleanup(source);
}

static void unmount_test_rejections(struct kunit *test)
{
	struct path path;
	char dir[64];

	KUNIT_ASSERT_EQ(test, 0, unmount_test_name(dir, sizeof(dir), ""));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mkdir(dir));
	KUNIT_ASSERT_EQ(test, 0, kern_path(dir, LOOKUP_FOLLOW, &path));
	KUNIT_EXPECT_EQ(test, -EINVAL, path_umount(&path, 0));
	KUNIT_EXPECT_EQ(test, 0, unmount_test_rmdir(dir));

	KUNIT_ASSERT_EQ(test, 0, kern_path("/", LOOKUP_FOLLOW, &path));
	KUNIT_EXPECT_EQ(test, -EINVAL, path_umount(&path, MNT_EXPIRE));
}

#if defined(CONFIG_RUST_UNMOUNT_PROPAGATION) && \
	defined(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)
static int unmount_test_cleanup_injection(const char *dir)
{
	struct path mounted;

	if (unmount_test_get_path(dir, &mounted))
		return unmount_test_rmdir(dir);
	return path_umount(&mounted, MNT_DETACH);
}

static void unmount_test_failures(struct kunit *test)
{
	static const unsigned int force_stages[] = {
		RUST_UNMOUNT_TEST_CAN_ENTRY,
		RUST_UNMOUNT_TEST_CAN_PERMISSION,
		RUST_UNMOUNT_TEST_CAN_MOUNTED,
		RUST_UNMOUNT_TEST_CAN_NAMESPACE,
		RUST_UNMOUNT_TEST_CAN_LOCKED,
		RUST_UNMOUNT_TEST_CAN_FORCE_CAPABILITY,
		RUST_UNMOUNT_TEST_DO_SECURITY,
		RUST_UNMOUNT_TEST_DO_FORCE_CALLBACK,
		RUST_UNMOUNT_TEST_DO_ROOT_CHECK,
		RUST_UNMOUNT_TEST_DO_NAMESPACE_LOCK,
		RUST_UNMOUNT_TEST_DO_NAMESPACE_CHECK,
		RUST_UNMOUNT_TEST_DO_LOCKED_CHECK,
		RUST_UNMOUNT_TEST_DO_PARENT_CHECK,
		RUST_UNMOUNT_TEST_DO_EVENT,
		RUST_UNMOUNT_TEST_DO_SHRINK,
		RUST_UNMOUNT_TEST_DO_BUSY,
		RUST_UNMOUNT_TEST_DO_SYNC,
		RUST_UNMOUNT_TEST_DO_PATH_DROP,
	};
	static const unsigned int expire_stages[] = {
		RUST_UNMOUNT_TEST_DO_EXPIRE_ROOT_FLAGS,
		RUST_UNMOUNT_TEST_DO_EXPIRE_LOCK,
		RUST_UNMOUNT_TEST_DO_EXPIRE_CHILDREN,
		RUST_UNMOUNT_TEST_DO_EXPIRE_COUNT,
		RUST_UNMOUNT_TEST_DO_EXPIRE_MARK,
	};
	struct path mounted;
	struct path root;
	char dir[64];
	unsigned int index;
	unsigned int stage;
	int ret;

	for (index = 0; index < ARRAY_SIZE(force_stages); index++) {
		stage = force_stages[index];
		KUNIT_ASSERT_EQ(test, 0,
				unmount_test_name(dir, sizeof(dir), ""));
		KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(dir, &mounted));
		rust_unmount_test_reset();
		rust_unmount_test_fail_next(stage);
		ret = path_umount(&mounted, MNT_FORCE);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, ret, "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_unmount_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1, rust_unmount_test_failure_count());
		KUNIT_EXPECT_EQ(test, 0, unmount_test_cleanup_injection(dir));
	}

	for (index = 0; index < ARRAY_SIZE(expire_stages); index++) {
		stage = expire_stages[index];
		KUNIT_ASSERT_EQ(test, 0,
				unmount_test_name(dir, sizeof(dir), ""));
		KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(dir, &mounted));
		rust_unmount_test_reset();
		rust_unmount_test_fail_next(stage);
		ret = path_umount(&mounted, MNT_EXPIRE);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, ret, "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_unmount_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1, rust_unmount_test_failure_count());
		KUNIT_EXPECT_EQ(test, 0, unmount_test_cleanup_injection(dir));
	}

	for (stage = RUST_UNMOUNT_TEST_DO_ROOT_CAPABILITY;
	     stage <= RUST_UNMOUNT_TEST_DO_ROOT_REMOUNT; stage++) {
		KUNIT_ASSERT_EQ(test, 0, kern_path("/", LOOKUP_FOLLOW, &root));
		rust_unmount_test_reset();
		rust_unmount_test_fail_next(stage);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, path_umount(&root, 0),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_unmount_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1, rust_unmount_test_failure_count());
	}

	KUNIT_ASSERT_EQ(test, 0, unmount_test_name(dir, sizeof(dir), ""));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(dir, &mounted));
	rust_unmount_test_reset();
	rust_unmount_test_fail_next(RUST_UNMOUNT_TEST_DO_DETACH);
	KUNIT_EXPECT_EQ(test, -EIO, path_umount(&mounted, MNT_DETACH));
	KUNIT_EXPECT_EQ(test, 1,
			rust_unmount_test_count(RUST_UNMOUNT_TEST_DO_DETACH));
	KUNIT_EXPECT_EQ(test, 0, unmount_test_cleanup_injection(dir));
}

static void unmount_test_direct_tree(struct kunit *test)
{
	struct path mounted;
	struct path child_mounted;
	char dir[64];
	char child[96];
	unsigned int cover_count;
	unsigned int sync_count;

	KUNIT_ASSERT_EQ(test, 0, unmount_test_name(dir, sizeof(dir), ""));
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(dir, &mounted));
	scnprintf(child, sizeof(child), "%s/child", dir);
	KUNIT_ASSERT_EQ(test, 0, unmount_test_mount(child, &child_mounted));
	path_put(&child_mounted);
	rust_unmount_test_reset();
	rust_unmount_test_tree(real_mount(mounted.mnt), UMOUNT_COVER);
	path_put(&mounted);

	cover_count = rust_unmount_test_count(RUST_UNMOUNT_TEST_TREE_COVER);
	sync_count = rust_unmount_test_count(RUST_UNMOUNT_TEST_TREE_SYNC_FLAG);
	KUNIT_EXPECT_TRUE(test, cover_count > 0);
	KUNIT_EXPECT_EQ(test, 0U, sync_count);
	KUNIT_EXPECT_FALSE(test, unmount_test_is_mounted(dir));
	unmount_test_cleanup(dir);
}
#endif

static int unmount_test_worker(void *data)
{
	struct unmount_test_worker *worker = data;
	struct fs_struct *old_fs;
	unsigned int index;

	old_fs = __override_init_fs();
	for (index = 0; index < worker->cycles; index++) {
		struct path mounted;
		char dir[64];

		if (unmount_test_name(dir, sizeof(dir), "w") ||
		    unmount_test_mount(dir, &mounted) ||
		    path_umount(&mounted, 0) || unmount_test_rmdir(dir))
			atomic_inc(&worker->errors);
	}
	__revert_init_fs(old_fs);
	complete(&worker->done);
	return 0;
}

static void unmount_test_concurrent(struct kunit *test)
{
	struct unmount_test_worker workers[UNMOUNT_TEST_WORKERS] = {};
	struct task_struct *tasks[UNMOUNT_TEST_WORKERS] = {};
	unsigned int index;
	unsigned long timeout;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		workers[index].cycles = UNMOUNT_TEST_CYCLES;
		tasks[index] = kthread_run(unmount_test_worker, &workers[index],
					   "unmount-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      UNMOUNT_TEST_TIMEOUT);
		KUNIT_EXPECT_TRUE(test, timeout > 0);
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
	for (index = 0; index < ARRAY_SIZE(workers); index++)
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
}

static struct kunit_case unmount_test_cases[] = {
	KUNIT_CASE(unmount_test_basic),
	KUNIT_CASE(unmount_test_busy_and_detach),
	KUNIT_CASE(unmount_test_expire),
	KUNIT_CASE(unmount_test_propagation),
	KUNIT_CASE(unmount_test_rejections),
#if defined(CONFIG_RUST_UNMOUNT_PROPAGATION) && \
	defined(CONFIG_UNMOUNT_PROPAGATION_KUNIT_TEST)
	KUNIT_CASE(unmount_test_failures),
	KUNIT_CASE(unmount_test_direct_tree),
#endif
	KUNIT_CASE(unmount_test_concurrent),
	{}
};

static int unmount_test_init(struct kunit *test)
{
	test->priv = __override_init_fs();
	return 0;
}

static void unmount_test_exit(struct kunit *test)
{
	__revert_init_fs(test->priv);
}

static struct kunit_suite unmount_test_suite = {
	.name = "unmount_propagation",
	.init = unmount_test_init,
	.exit = unmount_test_exit,
	.test_cases = unmount_test_cases,
};

kunit_test_suite(unmount_test_suite);

MODULE_DESCRIPTION("KUnit tests for unmount and propagation orchestration");
MODULE_LICENSE("GPL");
