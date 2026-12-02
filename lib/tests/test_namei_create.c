// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/namei-create-rust.h>
#include <linux/namei.h>

#define NAMEI_CREATE_TEST_TIMEOUT (5 * HZ)
#define NAMEI_CREATE_TEST_WORKERS 4
#define NAMEI_CREATE_TEST_CYCLES 8

static atomic_t namei_create_test_create_count = ATOMIC_INIT(0);
static atomic_t namei_create_test_create_success = ATOMIC_INIT(0);
static int namei_create_test_create_error;
static umode_t namei_create_test_create_mode;

static const struct file_operations namei_create_test_file_operations;
static const struct inode_operations namei_create_test_no_create_operations;

static struct inode *namei_create_test_get_inode(struct super_block *sb,
						 umode_t mode)
{
	struct inode *inode = new_inode(sb);

	if (!inode)
		return NULL;

	inode->i_ino = get_next_ino();
	inode->i_mode = mode;
	simple_inode_init_ts(inode);
	if (S_ISREG(mode))
		inode->i_fop = &namei_create_test_file_operations;
	return inode;
}

static int namei_create_test_create(struct mnt_idmap *idmap, struct inode *dir,
				    struct dentry *dentry, umode_t mode)
{
	struct inode *inode;

	namei_create_test_create_mode = mode;
	if (namei_create_test_create_error)
		return namei_create_test_create_error;

	inode = namei_create_test_get_inode(dir->i_sb, mode);
	if (!inode)
		return -ENOSPC;

	d_instantiate(dentry, inode);
	atomic_inc(&namei_create_test_create_count);
	return 0;
}

static const struct file_operations namei_create_test_file_operations = {};

static const struct inode_operations namei_create_test_dir_operations = {
	.lookup = simple_lookup,
	.create = namei_create_test_create,
};

static const struct inode_operations namei_create_test_no_create_operations = {
	.lookup = simple_lookup,
};

static int namei_create_test_fill_super(struct super_block *sb,
					struct fs_context *fc)
{
	static const struct tree_descr entries[] = {
		{ "file", &namei_create_test_file_operations, 0644 },
		{ "" },
	};
	int error;

	error = simple_fill_super(sb, 0x6e637265, entries);
	if (error)
		return error;

	sb->s_root->d_inode->i_op = &namei_create_test_dir_operations;
	return 0;
}

static int namei_create_test_get_tree(struct fs_context *fc)
{
	return get_tree_nodev(fc, namei_create_test_fill_super);
}

static const struct fs_context_operations namei_create_test_context_ops = {
	.get_tree = namei_create_test_get_tree,
};

static int namei_create_test_init_context(struct fs_context *fc)
{
	fc->ops = &namei_create_test_context_ops;
	return 0;
}

static struct file_system_type namei_create_test_fs_type = {
	.name = "namei_create_kunit",
	.init_fs_context = namei_create_test_init_context,
	.kill_sb = kill_anon_super,
	.owner = THIS_MODULE,
};

static struct vfsmount *namei_create_test_mount(void)
{
	struct fs_context *fc;
	struct vfsmount *mnt;

	fc = fs_context_for_mount(&namei_create_test_fs_type, SB_KERNMOUNT);
	if (IS_ERR(fc))
		return ERR_CAST(fc);

	mnt = fc_mount(fc);
	put_fs_context(fc);
	return mnt;
}

static void namei_create_test_reset_fixture(void)
{
	atomic_set(&namei_create_test_create_count, 0);
	atomic_set(&namei_create_test_create_success, 0);
	namei_create_test_create_error = 0;
	namei_create_test_create_mode = 0;
#if defined(CONFIG_RUST_NAMEI_CREATE) && defined(CONFIG_NAMEI_CREATE_KUNIT_TEST)
	rust_namei_create_test_reset();
#endif
}

static void namei_create_test_lookup_entries(struct kunit *test)
{
	struct vfsmount *root = namei_create_test_mount();
	struct qstr create = QSTR_INIT("new", 3);
	struct qstr existing = QSTR_INIT("file", 4);
	struct qstr invalid = QSTR_INIT("", 0);
	struct dentry *dentry;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_create_test_reset_fixture();

	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &create);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_TRUE(test, d_is_negative(dentry));
	end_creating(dentry);

	dentry = start_creating_killable(&nop_mnt_idmap, root->mnt_root,
					 &create);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_TRUE(test, d_is_negative(dentry));
	end_creating(dentry);

	dentry = start_creating_noperm(root->mnt_root, &create);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_TRUE(test, d_is_negative(dentry));
	end_creating(dentry);

	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &existing);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_TRUE(test, d_is_positive(dentry));
	end_creating(dentry);

	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &invalid);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EACCES), dentry);

	mntput(root);
}

static void namei_create_test_dentry_validation(struct kunit *test)
{
	struct vfsmount *root = namei_create_test_mount();
	struct dentry *parent;
	struct dentry *other_parent;
	struct dentry *child;
	struct inode *inode;
	struct qstr negative = QSTR_INIT("direct-negative", 15);
	struct qstr positive = QSTR_INIT("direct-positive", 15);
	struct qstr unhashed = QSTR_INIT("direct-unhashed", 15);
	struct qstr dead = QSTR_INIT("direct-dead", 11);

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	parent = root->mnt_root;

	child = d_alloc_name(parent, negative.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	d_add(child, NULL);
	child = start_creating_dentry(parent, child);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(child), "dentry=%pe", child);
	KUNIT_EXPECT_TRUE(test, d_is_negative(child));
	end_creating(child);
	d_drop(child);
	dput(child);

	inode = namei_create_test_get_inode(parent->d_sb, S_IFREG | 0600);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	child = d_alloc_name(parent, positive.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	d_add(child, inode);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EEXIST),
			    start_creating_dentry(parent, child));
	d_drop(child);
	dput(child);

	child = d_alloc_name(parent, unhashed.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINVAL),
			    start_creating_dentry(parent, child));
	dput(child);

	other_parent = d_alloc_name(parent, "other-parent");
	KUNIT_ASSERT_NOT_NULL(test, other_parent);
	child = d_alloc_name(other_parent, negative.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINVAL),
			    start_creating_dentry(parent, child));
	dput(child);
	dput(other_parent);

	child = d_alloc_name(parent, dead.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	d_add(child, NULL);
	parent->d_inode->i_flags |= S_DEAD;
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINVAL),
			    start_creating_dentry(parent, child));
	parent->d_inode->i_flags &= ~S_DEAD;
	d_drop(child);
	dput(child);

	mntput(root);
}

static void namei_create_test_vfs_create(struct kunit *test)
{
	struct vfsmount *root = namei_create_test_mount();
	struct qstr name = QSTR_INIT("created", 7);
	struct qstr existing = QSTR_INIT("file", 4);
	struct qstr full = QSTR_INIT("full", 4);
	struct qstr no_create = QSTR_INIT("no-create", 9);
	struct dentry *dentry;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_create_test_reset_fixture();

	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &name);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	error = vfs_create(&nop_mnt_idmap, dentry, 0644, NULL);
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_TRUE(test, d_is_positive(dentry));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_create_test_create_count));
	KUNIT_EXPECT_TRUE(test, S_ISREG(namei_create_test_create_mode));
	KUNIT_EXPECT_EQ(test, 0644, namei_create_test_create_mode & S_IALLUGO);
	end_creating(dentry);

	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &existing);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_EQ(test, -EEXIST,
			vfs_create(&nop_mnt_idmap, dentry, 0644, NULL));
	end_creating(dentry);

	namei_create_test_create_error = -ENOSPC;
	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &full);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_EQ(test, -ENOSPC,
			vfs_create(&nop_mnt_idmap, dentry, 0644, NULL));
	end_creating(dentry);

	namei_create_test_create_error = 0;
	root->mnt_root->d_inode->i_op = &namei_create_test_no_create_operations;
	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &no_create);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_EQ(test, -EACCES,
			vfs_create(&nop_mnt_idmap, dentry, 0644, NULL));
	root->mnt_root->d_inode->i_op = &namei_create_test_dir_operations;
	end_creating(dentry);

	mntput(root);
}

#if defined(CONFIG_RUST_NAMEI_CREATE) && defined(CONFIG_NAMEI_CREATE_KUNIT_TEST)
static void namei_create_test_failure_injection(struct kunit *test)
{
	static const unsigned int create_stages[] = {
		RUST_NAMEI_CREATE_TEST_MAY_CREATE,
		RUST_NAMEI_CREATE_TEST_PREPARE_MODE,
		RUST_NAMEI_CREATE_TEST_SECURITY,
		RUST_NAMEI_CREATE_TEST_DELEGATION,
		RUST_NAMEI_CREATE_TEST_FS_CREATE,
	};
	struct vfsmount *root = namei_create_test_mount();
	struct qstr lookup = QSTR_INIT("lookup-fail", 11);
	struct qstr lock = QSTR_INIT("lock-fail", 9);
	struct qstr child_lookup = QSTR_INIT("child-fail", 10);
	struct qstr direct = QSTR_INIT("direct-fail", 11);
	struct qstr after_unlock = QSTR_INIT("after-unlock", 12);
	struct dentry *dentry;
	struct qstr dynamic;
	char name[32];
	const unsigned int lookup_permission_stage =
		RUST_NAMEI_CREATE_TEST_LOOKUP_PERMISSION;
	const unsigned int parent_lock_stage =
		RUST_NAMEI_CREATE_TEST_PARENT_LOCK;
	const unsigned int lookup_child_stage =
		RUST_NAMEI_CREATE_TEST_LOOKUP_CHILD;
	const unsigned int dentry_state_stage =
		RUST_NAMEI_CREATE_TEST_DENTRY_STATE;
	int count;
	unsigned int index;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_create_test_reset_fixture();

	rust_namei_create_test_fail_next(lookup_permission_stage);
	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &lookup);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO), dentry);
	KUNIT_EXPECT_EQ(test, 0,
			rust_namei_create_test_count(parent_lock_stage));

	rust_namei_create_test_fail_next(parent_lock_stage);
	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &lock);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO), dentry);

	rust_namei_create_test_fail_next(parent_lock_stage);
	dentry = start_creating_killable(&nop_mnt_idmap, root->mnt_root, &lock);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINTR), dentry);

	rust_namei_create_test_fail_next(lookup_child_stage);
	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &child_lookup);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO), dentry);
	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &after_unlock);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	end_creating(dentry);

	dentry = d_alloc_name(root->mnt_root, direct.name);
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	d_add(dentry, NULL);
	rust_namei_create_test_fail_next(dentry_state_stage);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO),
			    start_creating_dentry(root->mnt_root, dentry));
	dput(dentry);

	KUNIT_EXPECT_EQ(test, 5, rust_namei_create_test_failure_count());
	for (index = 0; index < ARRAY_SIZE(create_stages); index++) {
		rust_namei_create_test_reset();
		snprintf(name, sizeof(name), "stage-%u", index);
		dynamic = (struct qstr)QSTR_LEN(name, strlen(name));
		dentry = start_creating(&nop_mnt_idmap, root->mnt_root,
					&dynamic);
		KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry),
				       "stage=%u dentry=%pe", index, dentry);
		rust_namei_create_test_fail_next(create_stages[index]);
		KUNIT_EXPECT_EQ_MSG(test, -EIO,
				    vfs_create(&nop_mnt_idmap, dentry, 0600,
					       NULL),
				    "stage=%u", create_stages[index]);
		count = rust_namei_create_test_count(create_stages[index]);
		KUNIT_EXPECT_EQ(test, 1, count);
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_create_test_failure_count());
		end_creating(dentry);
		count = atomic_read(&namei_create_test_create_count);
		KUNIT_EXPECT_EQ(test, 0, count);
	}

	rust_namei_create_test_reset();
	mntput(root);
}

static void namei_create_test_notification_injection(struct kunit *test)
{
	struct vfsmount *root = namei_create_test_mount();
	struct qstr name = QSTR_INIT("no-notify", 9);
	struct dentry *dentry;
	const unsigned int notify_stage = RUST_NAMEI_CREATE_TEST_NOTIFY;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_create_test_reset_fixture();
	dentry = start_creating(&nop_mnt_idmap, root->mnt_root, &name);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);

	rust_namei_create_test_fail_next(notify_stage);
	KUNIT_EXPECT_EQ(test, 0,
			vfs_create(&nop_mnt_idmap, dentry, 0600, NULL));
	KUNIT_EXPECT_EQ(test, 1, rust_namei_create_test_count(notify_stage));
	KUNIT_EXPECT_EQ(test, 1, rust_namei_create_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_create_test_create_count));
	end_creating(dentry);
	rust_namei_create_test_reset();
	mntput(root);
}
#endif

struct namei_create_test_worker {
	struct dentry *parent;
	unsigned int worker;
	int error;
	struct completion done;
};

static int namei_create_test_worker_fn(void *data)
{
	struct namei_create_test_worker *ctx = data;
	unsigned int cycle;

	for (cycle = 0; cycle < NAMEI_CREATE_TEST_CYCLES; cycle++) {
		char text[32];
		struct qstr name;
		struct dentry *dentry;
		int length;
		int error;

		length = snprintf(text, sizeof(text), "worker-%u-%u",
				  ctx->worker, cycle);
		name = (struct qstr)QSTR_LEN(text, length);
		dentry = start_creating(&nop_mnt_idmap, ctx->parent, &name);
		if (IS_ERR(dentry)) {
			ctx->error = PTR_ERR(dentry);
			break;
		}

		error = vfs_create(&nop_mnt_idmap, dentry, 0600, NULL);
		end_creating(dentry);
		if (error) {
			ctx->error = error;
			break;
		}
		atomic_inc(&namei_create_test_create_success);
	}

	complete(&ctx->done);
	return 0;
}

static void namei_create_test_concurrent(struct kunit *test)
{
	struct namei_create_test_worker workers[NAMEI_CREATE_TEST_WORKERS];
	struct task_struct *tasks[NAMEI_CREATE_TEST_WORKERS];
	struct vfsmount *root = namei_create_test_mount();
	unsigned int started = 0;
	unsigned int index;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_create_test_reset_fixture();

	for (index = 0; index < NAMEI_CREATE_TEST_WORKERS; index++) {
		workers[index].parent = root->mnt_root;
		workers[index].worker = index;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(namei_create_test_worker_fn,
					   &workers[index], "namei-create-%u",
					   index);
		if (IS_ERR(tasks[index]) ||
		    !wait_for_completion_timeout(&workers[index].done,
						 NAMEI_CREATE_TEST_TIMEOUT)) {
			for (started = 0; started < index; started++)
				kthread_stop(tasks[started]);
			KUNIT_FAIL(test, "creator worker %u failed to finish",
				   index);
			mntput(root);
			return;
		}
		started++;
	}

	for (index = 0; index < NAMEI_CREATE_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ_MSG(test, 0, workers[index].error, "worker=%u",
				    index);
	}
	KUNIT_EXPECT_EQ(test,
			NAMEI_CREATE_TEST_WORKERS * NAMEI_CREATE_TEST_CYCLES,
			atomic_read(&namei_create_test_create_success));
	KUNIT_EXPECT_EQ(test,
			NAMEI_CREATE_TEST_WORKERS * NAMEI_CREATE_TEST_CYCLES,
			atomic_read(&namei_create_test_create_count));
	mntput(root);
}

static struct kunit_case namei_create_test_cases[] = {
	KUNIT_CASE(namei_create_test_lookup_entries),
	KUNIT_CASE(namei_create_test_dentry_validation),
	KUNIT_CASE(namei_create_test_vfs_create),
#if defined(CONFIG_RUST_NAMEI_CREATE) && defined(CONFIG_NAMEI_CREATE_KUNIT_TEST)
	KUNIT_CASE(namei_create_test_failure_injection),
	KUNIT_CASE(namei_create_test_notification_injection),
#endif
	KUNIT_CASE(namei_create_test_concurrent),
	{}
};

static int namei_create_test_suite_init(struct kunit_suite *suite)
{
	return register_filesystem(&namei_create_test_fs_type);
}

static void namei_create_test_suite_exit(struct kunit_suite *suite)
{
	unregister_filesystem(&namei_create_test_fs_type);
}

static struct kunit_suite namei_create_test_suite = {
	.name = "namei_create",
	.suite_init = namei_create_test_suite_init,
	.suite_exit = namei_create_test_suite_exit,
	.test_cases = namei_create_test_cases,
};

kunit_test_suite(namei_create_test_suite);

MODULE_DESCRIPTION("KUnit tests for native name creation orchestration");
MODULE_LICENSE("GPL");
