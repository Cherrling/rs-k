// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/capability.h>
#include <linux/completion.h>
#include <linux/cred.h>
#include <linux/fs_struct.h>
#include <linux/kthread.h>
#include <linux/mnt_namespace.h>
#include <linux/mount-namespace-rust.h>
#include <linux/ns_common.h>
#include <linux/nsproxy.h>
#include <linux/path.h>
#include <linux/proc_ns.h>
#include <linux/refcount.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/user_namespace.h>

#include "../../fs/mount.h"

#define MOUNT_NS_TEST_TIMEOUT (10 * HZ)
#define MOUNT_NS_TEST_WORKERS 4
#define MOUNT_NS_TEST_CYCLES 8

struct mount_ns_install_context {
	struct completion done;
	struct mnt_namespace *target;
	struct mnt_namespace *old;
	bool valid;
	int error;
};

struct mount_ns_copy_context {
	struct completion started;
	struct completion done;
	atomic_t errors;
};

static bool mount_ns_test_wait(struct completion *completion)
{
	return wait_for_completion_timeout(completion, MOUNT_NS_TEST_TIMEOUT);
}

static struct mnt_namespace *mount_ns_test_copy(u64 flags, struct fs_struct *fs)
{
	return copy_mnt_ns(flags, current->nsproxy->mnt_ns, current_user_ns(),
			   fs);
}

static void mount_ns_test_set_fs_root(struct fs_struct *fs)
{
	struct mount *root = current->nsproxy->mnt_ns->root;
	struct path path = {
		.mnt = &root->mnt,
		.dentry = root->mnt.mnt_root,
	};

	set_fs_root(fs, &path);
	set_fs_pwd(fs, &path);
}

static void mount_ns_test_reset(void)
{
#if defined(CONFIG_RUST_MOUNT_NAMESPACE) && \
	defined(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)
	rust_mount_ns_test_reset();
#endif
}

#ifdef CONFIG_RUST_MOUNT_NAMESPACE
static struct vfsmount *mount_ns_test_root_mount(struct mnt_namespace *ns)
{
	return rust_helper_mount_ns_root_mount(rust_helper_mount_ns_root(ns));
}
#endif

static int mount_ns_test_install_worker(void *data)
{
	struct mount_ns_install_context *context = data;
	struct nsproxy candidate = {};
	struct nsset nsset = {};
	struct fs_struct *fs;
	u64 target_refs;
	int ret;

	ret = unshare_fs_struct();
	if (ret) {
		context->error = ret;
		goto out;
	}

	fs = current->fs;
	context->old = current->nsproxy->mnt_ns;
	context->target =
		mount_ns_test_copy(CLONE_NEWNS | CLONE_EMPTY_MNTNS, NULL);
	if (IS_ERR(context->target)) {
		context->error = PTR_ERR(context->target);
		context->target = NULL;
		goto out;
	}
	target_refs = ns_ref_read(context->target);

	candidate.mnt_ns = mount_ns_test_copy(0, NULL);
	if (IS_ERR(candidate.mnt_ns)) {
		context->error = PTR_ERR(candidate.mnt_ns);
		candidate.mnt_ns = NULL;
		goto out_put_target;
	}

	nsset.flags = CLONE_NEWNS;
	nsset.nsproxy = &candidate;
	nsset.fs = fs;
	nsset.cred = current_cred();

	context->error =
		mntns_operations.install(&nsset, from_mnt_ns(context->target));
	context->valid = candidate.mnt_ns ==
			 (context->error ? context->old : context->target);
	if (!context->error)
		context->valid = context->valid &&
				 ns_ref_read(context->target) ==
					 target_refs + 1;
	else
		context->valid = context->valid &&
				 ns_ref_read(context->target) == target_refs;

	if (!IS_ERR_OR_NULL(candidate.mnt_ns))
		put_mnt_ns(candidate.mnt_ns);
out_put_target:
	if (!IS_ERR_OR_NULL(context->target))
		put_mnt_ns(context->target);
out:
	complete(&context->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static int mount_ns_test_run_install(struct kunit *test)
{
	struct mount_ns_install_context context = {};
	struct task_struct *task;
	bool done;

	init_completion(&context.done);
	task = kthread_run(mount_ns_test_install_worker, &context,
			   "mntns-install");
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(task));
	get_task_struct(task);

	done = mount_ns_test_wait(&context.done);
	KUNIT_EXPECT_TRUE(test, done);
	if (done)
		KUNIT_EXPECT_TRUE(test, context.valid);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(task));
	return context.error;
}

static void mount_ns_test_fast_path(struct kunit *test)
{
	struct mnt_namespace *copy;
	struct mnt_namespace *same;
	u64 refs;

	mount_ns_test_reset();
	copy = mount_ns_test_copy(CLONE_NEWNS | CLONE_EMPTY_MNTNS, NULL);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(copy));
	KUNIT_EXPECT_FALSE(test, copy == current->nsproxy->mnt_ns);

	refs = ns_ref_read(copy);
	same = copy_mnt_ns(0, copy, current_user_ns(), NULL);
	KUNIT_EXPECT_PTR_EQ(test, copy, same);
	KUNIT_EXPECT_EQ(test, refs + 1, ns_ref_read(copy));
	put_mnt_ns(same);
	KUNIT_EXPECT_EQ(test, refs, ns_ref_read(copy));
	put_mnt_ns(copy);
}

static void mount_ns_test_empty_copy(struct kunit *test)
{
	struct mnt_namespace *copy;
	struct fs_struct *fs;
	struct path old_root;
	struct path old_pwd;

	mount_ns_test_reset();
	fs = copy_fs_struct(current->fs);
	KUNIT_ASSERT_NOT_NULL(test, fs);
	mount_ns_test_set_fs_root(fs);
	get_fs_root(fs, &old_root);
	get_fs_pwd(fs, &old_pwd);

	copy = mount_ns_test_copy(CLONE_NEWNS | CLONE_EMPTY_MNTNS, fs);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(copy));
	KUNIT_EXPECT_FALSE(test, copy == current->nsproxy->mnt_ns);
	KUNIT_EXPECT_FALSE(test, old_root.mnt == fs->root.mnt);
	KUNIT_EXPECT_FALSE(test, old_pwd.mnt == fs->pwd.mnt);
	KUNIT_EXPECT_PTR_EQ(test, old_root.dentry, fs->root.dentry);
	KUNIT_EXPECT_PTR_EQ(test, old_pwd.dentry, fs->pwd.dentry);
#ifdef CONFIG_RUST_MOUNT_NAMESPACE
	KUNIT_EXPECT_EQ(test, 1, rust_helper_mount_ns_nr_mounts(copy));
	KUNIT_EXPECT_FALSE(test, rust_helper_mount_ns_is_anon(copy));
	KUNIT_EXPECT_PTR_EQ(test, current_user_ns(),
			    rust_helper_mount_ns_user_ns(copy));
	KUNIT_EXPECT_PTR_EQ(test, mount_ns_test_root_mount(copy), fs->root.mnt);
	KUNIT_EXPECT_PTR_EQ(test, mount_ns_test_root_mount(copy), fs->pwd.mnt);
#endif

	path_put(&old_root);
	path_put(&old_pwd);
	free_fs_struct(fs);
	put_mnt_ns(copy);
}

static void mount_ns_test_full_copy(struct kunit *test)
{
	struct mnt_namespace *copy;
	struct fs_struct *fs;
	struct path old_root;
	struct path old_pwd;

	mount_ns_test_reset();
	fs = copy_fs_struct(current->fs);
	KUNIT_ASSERT_NOT_NULL(test, fs);
	mount_ns_test_set_fs_root(fs);
	get_fs_root(fs, &old_root);
	get_fs_pwd(fs, &old_pwd);

	copy = mount_ns_test_copy(CLONE_NEWNS, fs);
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(copy));
	KUNIT_EXPECT_FALSE(test, copy == current->nsproxy->mnt_ns);
	KUNIT_EXPECT_FALSE(test, old_root.mnt == fs->root.mnt);
	KUNIT_EXPECT_FALSE(test, old_pwd.mnt == fs->pwd.mnt);
	KUNIT_EXPECT_PTR_EQ(test, old_root.dentry, fs->root.dentry);
	KUNIT_EXPECT_PTR_EQ(test, old_pwd.dentry, fs->pwd.dentry);
#ifdef CONFIG_RUST_MOUNT_NAMESPACE
	KUNIT_EXPECT_GT(test, rust_helper_mount_ns_nr_mounts(copy), 0);
	KUNIT_EXPECT_FALSE(test, rust_helper_mount_ns_is_anon(copy));
	KUNIT_EXPECT_PTR_EQ(test, current_user_ns(),
			    rust_helper_mount_ns_user_ns(copy));
#endif

	path_put(&old_root);
	path_put(&old_pwd);
	free_fs_struct(fs);
	put_mnt_ns(copy);
}

static void mount_ns_test_install_success(struct kunit *test)
{
#if defined(CONFIG_RUST_MOUNT_NAMESPACE) && \
	defined(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)
	int capability_count;
	int commit_count;
#endif

	if (!capable(CAP_SYS_ADMIN))
		kunit_skip(test,
			   "mount namespace installation needs CAP_SYS_ADMIN");

	mount_ns_test_reset();
	KUNIT_EXPECT_EQ(test, 0, mount_ns_test_run_install(test));
#if defined(CONFIG_RUST_MOUNT_NAMESPACE) && \
	defined(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)
	capability_count =
		rust_mount_ns_test_count(RUST_MOUNT_NS_TEST_INSTALL_CAPABILITY);
	commit_count =
		rust_mount_ns_test_count(RUST_MOUNT_NS_TEST_INSTALL_COMMIT);
	KUNIT_EXPECT_EQ(test, 1, capability_count);
	KUNIT_EXPECT_EQ(test, 1, commit_count);
	KUNIT_EXPECT_EQ(test, 0, rust_mount_ns_test_failure_count());
#endif
}

#if defined(CONFIG_RUST_MOUNT_NAMESPACE) && \
	defined(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)
static void mount_ns_test_copy_failures(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_MOUNT_NS_TEST_COPY_ALLOCATE,
		RUST_MOUNT_NS_TEST_COPY_NAMESPACE_LOCK,
		RUST_MOUNT_NS_TEST_COPY_FLAGS,
		RUST_MOUNT_NS_TEST_COPY_TREE,
	};
	struct mnt_namespace *copy;
	unsigned int index;
	unsigned int stage;
	int errors = 0;

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		stage = stages[index];
		mount_ns_test_reset();
		rust_mount_ns_test_fail_next(stage);
		copy = mount_ns_test_copy(CLONE_NEWNS, NULL);
		KUNIT_EXPECT_TRUE_MSG(test, IS_ERR(copy), "stage=%u", stage);
		if (IS_ERR(copy))
			KUNIT_EXPECT_EQ_MSG(test, -EIO, PTR_ERR(copy),
					    "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_mount_ns_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1, rust_mount_ns_test_failure_count());
		errors++;
	}

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(stages), errors);
}

static void mount_ns_test_install_failures(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_MOUNT_NS_TEST_INSTALL_CAPABILITY,
		RUST_MOUNT_NS_TEST_INSTALL_ANONYMOUS,
		RUST_MOUNT_NS_TEST_INSTALL_FS_USERS,
		RUST_MOUNT_NS_TEST_INSTALL_REFERENCE,
		RUST_MOUNT_NS_TEST_INSTALL_PROXY_SWAP,
		RUST_MOUNT_NS_TEST_INSTALL_ROOT_LOOKUP,
		RUST_MOUNT_NS_TEST_INSTALL_COMMIT,
	};
	unsigned int index;
	unsigned int stage;

	if (!capable(CAP_SYS_ADMIN))
		kunit_skip(test,
			   "mount namespace installation needs CAP_SYS_ADMIN");

	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		stage = stages[index];
		mount_ns_test_reset();
		rust_mount_ns_test_fail_next(stage);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, mount_ns_test_run_install(test),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1, rust_mount_ns_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1, rust_mount_ns_test_failure_count());
	}
}
#endif

static int mount_ns_test_copy_worker(void *data)
{
	struct mount_ns_copy_context *context = data;
	unsigned int index;

	complete(&context->started);
	for (index = 0; index < MOUNT_NS_TEST_CYCLES; index++) {
		struct mnt_namespace *copy;
		struct fs_struct *fs;

		fs = copy_fs_struct(current->fs);
		if (!fs) {
			atomic_inc(&context->errors);
			break;
		}
		copy = mount_ns_test_copy(CLONE_NEWNS | CLONE_EMPTY_MNTNS, fs);
		if (IS_ERR_OR_NULL(copy)) {
			atomic_inc(&context->errors);
			free_fs_struct(fs);
			break;
		}
#ifdef CONFIG_RUST_MOUNT_NAMESPACE
		if (fs->root.mnt != mount_ns_test_root_mount(copy))
			atomic_inc(&context->errors);
#endif
		free_fs_struct(fs);
		put_mnt_ns(copy);
		cond_resched();
	}
	complete(&context->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void mount_ns_test_concurrent_copy(struct kunit *test)
{
	struct mount_ns_copy_context contexts[MOUNT_NS_TEST_WORKERS] = {};
	struct task_struct *tasks[MOUNT_NS_TEST_WORKERS] = {};
	unsigned int index;
	bool timed_out = false;

	mount_ns_test_reset();
	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		init_completion(&contexts[index].started);
		init_completion(&contexts[index].done);
		atomic_set(&contexts[index].errors, 0);
		tasks[index] = kthread_run(mount_ns_test_copy_worker,
					   &contexts[index], "mntns-copy-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(contexts); index++) {
		if (!mount_ns_test_wait(&contexts[index].started))
			timed_out = true;
		if (!mount_ns_test_wait(&contexts[index].done))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));

	KUNIT_EXPECT_FALSE(test, timed_out);
	for (index = 0; index < ARRAY_SIZE(contexts); index++)
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&contexts[index].errors));
}

static struct kunit_case mount_ns_test_cases[] = {
	KUNIT_CASE(mount_ns_test_fast_path),
	KUNIT_CASE(mount_ns_test_empty_copy),
	KUNIT_CASE(mount_ns_test_full_copy),
	KUNIT_CASE(mount_ns_test_install_success),
#if defined(CONFIG_RUST_MOUNT_NAMESPACE) && \
	defined(CONFIG_MOUNT_NAMESPACE_KUNIT_TEST)
	KUNIT_CASE(mount_ns_test_copy_failures),
	KUNIT_CASE(mount_ns_test_install_failures),
#endif
	KUNIT_CASE(mount_ns_test_concurrent_copy),
	{}
};

static struct kunit_suite mount_ns_test_suite = {
	.name = "mount_namespace",
	.test_cases = mount_ns_test_cases,
};

kunit_test_suite(mount_ns_test_suite);

MODULE_DESCRIPTION("KUnit tests for mount namespace clone and installation");
MODULE_LICENSE("GPL");
