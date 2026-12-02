// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/namei-remove-rust.h>
#include <linux/namei.h>

#define NAMEI_REMOVE_TEST_TIMEOUT (5 * HZ)
#define NAMEI_REMOVE_TEST_WORKERS 4
#define NAMEI_REMOVE_TEST_CYCLES 8

static atomic_t namei_remove_test_unlink_count = ATOMIC_INIT(0);
static atomic_t namei_remove_test_unlink_success = ATOMIC_INIT(0);
static int namei_remove_test_unlink_error;

static const struct file_operations namei_remove_test_file_operations;
static const struct inode_operations namei_remove_test_dir_operations;
static const struct inode_operations namei_remove_test_no_unlink_operations;

static struct inode *namei_remove_test_get_inode(struct super_block *sb,
						 umode_t mode)
{
	struct inode *inode = new_inode(sb);

	if (!inode)
		return NULL;

	inode->i_ino = get_next_ino();
	inode->i_mode = mode;
	simple_inode_init_ts(inode);
	if (S_ISREG(mode))
		inode->i_fop = &namei_remove_test_file_operations;
	return inode;
}

static int namei_remove_test_unlink(struct inode *dir, struct dentry *dentry)
{
	atomic_inc(&namei_remove_test_unlink_count);
	if (namei_remove_test_unlink_error)
		return namei_remove_test_unlink_error;

	__simple_unlink(dir, dentry);
	atomic_inc(&namei_remove_test_unlink_success);
	return 0;
}

static const struct file_operations namei_remove_test_file_operations = {};

static const struct inode_operations namei_remove_test_dir_operations = {
	.lookup = simple_lookup,
	.unlink = namei_remove_test_unlink,
};

static const struct inode_operations namei_remove_test_no_unlink_operations = {
	.lookup = simple_lookup,
};

static int namei_remove_test_fill_super(struct super_block *sb,
					struct fs_context *fc)
{
	static const struct tree_descr entries[] = {
		{ "" },
	};
	int error;

	error = simple_fill_super(sb, 0x6e63726d, entries);
	if (error)
		return error;

	sb->s_root->d_inode->i_op = &namei_remove_test_dir_operations;
	return 0;
}

static int namei_remove_test_get_tree(struct fs_context *fc)
{
	return get_tree_nodev(fc, namei_remove_test_fill_super);
}

static const struct fs_context_operations namei_remove_test_context_ops = {
	.get_tree = namei_remove_test_get_tree,
};

static int namei_remove_test_init_context(struct fs_context *fc)
{
	fc->ops = &namei_remove_test_context_ops;
	return 0;
}

static struct file_system_type namei_remove_test_fs_type = {
	.name = "namei_remove_kunit",
	.init_fs_context = namei_remove_test_init_context,
	.kill_sb = kill_anon_super,
	.owner = THIS_MODULE,
};

static struct vfsmount *namei_remove_test_mount(void)
{
	struct fs_context *fc;
	struct vfsmount *mnt;

	fc = fs_context_for_mount(&namei_remove_test_fs_type, SB_KERNMOUNT);
	if (IS_ERR(fc))
		return ERR_CAST(fc);

	mnt = fc_mount(fc);
	put_fs_context(fc);
	return mnt;
}

static struct dentry *namei_remove_test_add(struct dentry *parent,
					    const struct qstr *name,
					    umode_t mode)
{
	struct inode *inode;
	struct dentry *dentry;

	inode = namei_remove_test_get_inode(parent->d_sb, mode);
	if (!inode)
		return ERR_PTR(-ENOMEM);

	dentry = d_alloc_name(parent, name->name);
	if (!dentry) {
		iput(inode);
		return ERR_PTR(-ENOMEM);
	}

	d_add(dentry, inode);
	return dentry;
}

static struct dentry *namei_remove_test_add_regular(struct dentry *parent,
						    const struct qstr *name)
{
	return namei_remove_test_add(parent, name, S_IFREG | 0600);
}

static void namei_remove_test_reset_fixture(void)
{
	atomic_set(&namei_remove_test_unlink_count, 0);
	atomic_set(&namei_remove_test_unlink_success, 0);
	namei_remove_test_unlink_error = 0;
#if defined(CONFIG_RUST_NAMEI_REMOVE) && defined(CONFIG_NAMEI_REMOVE_KUNIT_TEST)
	rust_namei_remove_test_reset();
#endif
}

static void namei_remove_test_lookup_entries(struct kunit *test)
{
	struct vfsmount *root = namei_remove_test_mount();
	struct qstr file_name = QSTR_INIT("file", 4);
	struct qstr absent = QSTR_INIT("absent", 6);
	struct qstr invalid = QSTR_INIT("", 0);
	struct dentry *file;
	struct dentry *dentry;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_remove_test_reset_fixture();
	file = namei_remove_test_add(root->mnt_root, &file_name,
				     S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));

	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &file_name);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_PTR_EQ(test, file, dentry);
	end_removing(dentry);

	dentry = start_removing_killable(&nop_mnt_idmap, root->mnt_root,
					 &file_name);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_PTR_EQ(test, file, dentry);
	end_removing(dentry);

	dentry = start_removing_noperm(root->mnt_root, &file_name);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_PTR_EQ(test, file, dentry);
	end_removing(dentry);

	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &absent);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-ENOENT), dentry);

	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &invalid);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EACCES), dentry);

	dput(file);
	mntput(root);
}

static void namei_remove_test_dentry_validation(struct kunit *test)
{
	struct vfsmount *root = namei_remove_test_mount();
	struct dentry *parent;
	struct dentry *other_parent;
	struct dentry *child;
	struct dentry *removed;
	struct inode *inode;
	struct qstr positive = QSTR_INIT("direct-positive", 15);
	struct qstr negative = QSTR_INIT("direct-negative", 15);
	struct qstr unhashed = QSTR_INIT("direct-unhashed", 15);
	struct qstr dead = QSTR_INIT("direct-dead", 11);
	struct qstr other_name = QSTR("other-parent");

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	parent = root->mnt_root;

	inode = namei_remove_test_get_inode(parent->d_sb, S_IFREG | 0600);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	child = d_alloc_name(parent, positive.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, parent->d_inode);
	KUNIT_ASSERT_FALSE(test, d_in_lookup(child));
	d_add(child, inode);
	removed = start_removing_dentry(parent, child);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(removed), "dentry=%pe", removed);
	end_removing(removed);
	d_drop(child);
	dput(child);

	child = d_alloc_name(parent, negative.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, parent->d_inode);
	KUNIT_ASSERT_FALSE(test, d_in_lookup(child));
	d_add(child, NULL);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-ENOENT),
			    start_removing_dentry(parent, child));
	d_drop(child);
	dput(child);

	child = d_alloc_name(parent, unhashed.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINVAL),
			    start_removing_dentry(parent, child));
	dput(child);

	other_parent =
		namei_remove_test_add(parent, &other_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(other_parent));
	child = d_alloc_name(other_parent, positive.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	inode = namei_remove_test_get_inode(parent->d_sb, S_IFREG | 0600);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	d_add(child, inode);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINVAL),
			    start_removing_dentry(parent, child));
	d_drop(child);
	dput(child);
	d_drop(other_parent);
	dput(other_parent);

	child = d_alloc_name(parent, dead.name);
	KUNIT_ASSERT_NOT_NULL(test, child);
	inode = namei_remove_test_get_inode(parent->d_sb, S_IFREG | 0600);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	d_add(child, inode);
	parent->d_inode->i_flags |= S_DEAD;
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINVAL),
			    start_removing_dentry(parent, child));
	parent->d_inode->i_flags &= ~S_DEAD;
	d_drop(child);
	dput(child);

	mntput(root);
}

static void namei_remove_test_vfs_unlink(struct kunit *test)
{
	struct vfsmount *root = namei_remove_test_mount();
	struct qstr success = QSTR_INIT("success", 7);
	struct qstr failure = QSTR_INIT("failure", 7);
	struct qstr no_unlink = QSTR_INIT("no-unlink", 9);
	struct qstr directory = QSTR_INIT("directory", 9);
	struct dentry *file;
	struct dentry *dentry;
	struct inode *unlinked_inode;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_remove_test_reset_fixture();

	file = namei_remove_test_add(root->mnt_root, &success, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	unlinked_inode = file->d_inode;
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &success);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	error = vfs_unlink(&nop_mnt_idmap, root->mnt_root->d_inode, dentry,
			   NULL);
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_remove_test_unlink_count));
	KUNIT_EXPECT_EQ(test, 1,
			atomic_read(&namei_remove_test_unlink_success));
	KUNIT_EXPECT_EQ(test, 0, unlinked_inode->i_nlink);
	end_removing(dentry);
	dput(file);

	namei_remove_test_reset_fixture();
	file = namei_remove_test_add(root->mnt_root, &failure, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	namei_remove_test_unlink_error = -EIO;
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &failure);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_EQ(test, -EIO,
			vfs_unlink(&nop_mnt_idmap, root->mnt_root->d_inode,
				   dentry, NULL));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_remove_test_unlink_count));
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&namei_remove_test_unlink_success));
	KUNIT_EXPECT_TRUE(test, d_is_positive(dentry));
	end_removing(dentry);
	dput(file);

	namei_remove_test_reset_fixture();
	namei_remove_test_unlink_error = 0;
	root->mnt_root->d_inode->i_op = &namei_remove_test_no_unlink_operations;
	file = namei_remove_test_add(root->mnt_root, &no_unlink,
				     S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &no_unlink);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_EQ(test, -EPERM,
			vfs_unlink(&nop_mnt_idmap, root->mnt_root->d_inode,
				   dentry, NULL));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&namei_remove_test_unlink_count));
	end_removing(dentry);
	dput(file);
	root->mnt_root->d_inode->i_op = &namei_remove_test_dir_operations;

	file = namei_remove_test_add(root->mnt_root, &directory,
				     S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &directory);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	KUNIT_EXPECT_EQ(test, -EISDIR,
			vfs_unlink(&nop_mnt_idmap, root->mnt_root->d_inode,
				   dentry, NULL));
	end_removing(dentry);
	dput(file);

	mntput(root);
}

#if defined(CONFIG_RUST_NAMEI_REMOVE) && defined(CONFIG_NAMEI_REMOVE_KUNIT_TEST)
static void namei_remove_test_failure_injection(struct kunit *test)
{
	static const unsigned int unlink_failures[] = {
		RUST_NAMEI_REMOVE_TEST_MAY_DELETE,
		RUST_NAMEI_REMOVE_TEST_CALLBACK_CHECK,
		RUST_NAMEI_REMOVE_TEST_TARGET_LOCK,
		RUST_NAMEI_REMOVE_TEST_SWAPFILE,
		RUST_NAMEI_REMOVE_TEST_MOUNTPOINT,
		RUST_NAMEI_REMOVE_TEST_SECURITY,
		RUST_NAMEI_REMOVE_TEST_PARENT_DELEGATION,
		RUST_NAMEI_REMOVE_TEST_TARGET_DELEGATION,
		RUST_NAMEI_REMOVE_TEST_FS_UNLINK,
	};
	struct vfsmount *root = namei_remove_test_mount();
	struct qstr lookup = QSTR_INIT("lookup-fail", 11);
	struct qstr lock = QSTR_INIT("lock-fail", 9);
	struct qstr child_lookup = QSTR_INIT("child-fail", 10);
	struct qstr direct = QSTR_INIT("direct-fail", 11);
	struct qstr after_unlock = QSTR_INIT("after-unlock", 12);
	struct qstr dynamic;
	struct dentry *file;
	struct dentry *dentry;
	char name[32];
	unsigned int stage;
	unsigned int index;
	int count;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_remove_test_reset_fixture();

	file = namei_remove_test_add(root->mnt_root, &lookup, S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	stage = RUST_NAMEI_REMOVE_TEST_LOOKUP_PERMISSION;
	rust_namei_remove_test_fail_next(stage);
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &lookup);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO), dentry);
	stage = RUST_NAMEI_REMOVE_TEST_PARENT_LOCK;
	count = rust_namei_remove_test_count(stage);
	KUNIT_EXPECT_EQ(test, 0, count);
	dput(file);

	file = namei_remove_test_add(root->mnt_root, &lock, S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	rust_namei_remove_test_fail_next(RUST_NAMEI_REMOVE_TEST_PARENT_LOCK);
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &lock);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO), dentry);

	rust_namei_remove_test_fail_next(RUST_NAMEI_REMOVE_TEST_PARENT_LOCK);
	dentry = start_removing_killable(&nop_mnt_idmap, root->mnt_root, &lock);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EINTR), dentry);
	dput(file);

	file = namei_remove_test_add(root->mnt_root, &child_lookup,
				     S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	rust_namei_remove_test_fail_next(RUST_NAMEI_REMOVE_TEST_LOOKUP_CHILD);
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &child_lookup);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO), dentry);
	dput(file);
	file = namei_remove_test_add(root->mnt_root, &after_unlock,
				     S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &after_unlock);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	end_removing(dentry);
	dput(file);

	file = namei_remove_test_add(root->mnt_root, &direct, S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	rust_namei_remove_test_fail_next(RUST_NAMEI_REMOVE_TEST_DENTRY_STATE);
	KUNIT_EXPECT_PTR_EQ(test, ERR_PTR(-EIO),
			    start_removing_dentry(root->mnt_root, file));
	dput(file);

	KUNIT_EXPECT_EQ(test, 5, rust_namei_remove_test_failure_count());

	for (index = 0; index < ARRAY_SIZE(unlink_failures); index++) {
		namei_remove_test_reset_fixture();
		snprintf(name, sizeof(name), "fail-%u", index);
		dynamic = (struct qstr)QSTR_LEN(name, strlen(name));
		file = namei_remove_test_add(root->mnt_root, &dynamic,
					     S_IFREG | 0600);
		KUNIT_ASSERT_FALSE(test, IS_ERR(file));
		dentry = start_removing(&nop_mnt_idmap, root->mnt_root,
					&dynamic);
		KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry),
				       "stage=%u dentry=%pe", index, dentry);
		rust_namei_remove_test_fail_next(unlink_failures[index]);
		KUNIT_EXPECT_EQ_MSG(test, -EIO,
				    vfs_unlink(&nop_mnt_idmap,
					       root->mnt_root->d_inode, dentry,
					       NULL),
				    "stage=%u", unlink_failures[index]);
		count = rust_namei_remove_test_count(unlink_failures[index]);
		KUNIT_EXPECT_EQ(test, 1, count);
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_remove_test_failure_count());
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&namei_remove_test_unlink_count));
		end_removing(dentry);
		dput(file);

		/* A successful lookup after a locked failure proves rollback. */
		dentry = start_removing(&nop_mnt_idmap, root->mnt_root,
					&dynamic);
		KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry),
				       "rollback stage=%u dentry=%pe", index,
				       dentry);
		end_removing(dentry);
	}

	namei_remove_test_reset_fixture();
	snprintf(name, sizeof(name), "detach-success");
	dynamic = (struct qstr)QSTR_LEN(name, strlen(name));
	file = namei_remove_test_add(root->mnt_root, &dynamic, S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &dynamic);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	rust_namei_remove_test_fail_next(RUST_NAMEI_REMOVE_TEST_DETACH);
	KUNIT_EXPECT_EQ(test, 0,
			vfs_unlink(&nop_mnt_idmap, root->mnt_root->d_inode,
				   dentry, NULL));
	count = rust_namei_remove_test_count(RUST_NAMEI_REMOVE_TEST_DETACH);
	KUNIT_EXPECT_EQ(test, 1, count);
	KUNIT_EXPECT_EQ(test, 1, rust_namei_remove_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_remove_test_unlink_count));
	end_removing(dentry);
	dput(file);

	namei_remove_test_reset_fixture();
	snprintf(name, sizeof(name), "notify-success");
	dynamic = (struct qstr)QSTR_LEN(name, strlen(name));
	file = namei_remove_test_add(root->mnt_root, &dynamic, S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(file));
	dentry = start_removing(&nop_mnt_idmap, root->mnt_root, &dynamic);
	KUNIT_ASSERT_FALSE_MSG(test, IS_ERR(dentry), "dentry=%pe", dentry);
	rust_namei_remove_test_fail_next(RUST_NAMEI_REMOVE_TEST_NOTIFY);
	KUNIT_EXPECT_EQ(test, 0,
			vfs_unlink(&nop_mnt_idmap, root->mnt_root->d_inode,
				   dentry, NULL));
	count = rust_namei_remove_test_count(RUST_NAMEI_REMOVE_TEST_NOTIFY);
	KUNIT_EXPECT_EQ(test, 1, count);
	KUNIT_EXPECT_EQ(test, 1, rust_namei_remove_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_remove_test_unlink_count));
	end_removing(dentry);
	dput(file);

	mntput(root);
}
#endif

struct namei_remove_test_worker {
	struct dentry *parent;
	unsigned int worker;
	int error;
	struct completion done;
};

static int namei_remove_test_worker_fn(void *data)
{
	struct namei_remove_test_worker *ctx = data;
	unsigned int cycle;

	for (cycle = 0; cycle < NAMEI_REMOVE_TEST_CYCLES; cycle++) {
		char text[32];
		struct qstr name;
		struct dentry *dentry;
		int length;
		int error;

		length = snprintf(text, sizeof(text), "worker-%u-%u",
				  ctx->worker, cycle);
		name = (struct qstr)QSTR_LEN(text, length);
		dentry = start_removing(&nop_mnt_idmap, ctx->parent, &name);
		if (IS_ERR(dentry)) {
			ctx->error = PTR_ERR(dentry);
			break;
		}

		error = vfs_unlink(&nop_mnt_idmap, ctx->parent->d_inode, dentry,
				   NULL);
		end_removing(dentry);
		if (error) {
			ctx->error = error;
			break;
		}
	}

	complete(&ctx->done);
	return 0;
}

static void namei_remove_test_concurrent(struct kunit *test)
{
	struct namei_remove_test_worker workers[NAMEI_REMOVE_TEST_WORKERS];
	struct task_struct *tasks[NAMEI_REMOVE_TEST_WORKERS];
	struct dentry
		*files[NAMEI_REMOVE_TEST_WORKERS][NAMEI_REMOVE_TEST_CYCLES];
	struct vfsmount *root = namei_remove_test_mount();
	struct dentry *parent = root->mnt_root;
	unsigned int started = 0;
	unsigned int worker;
	unsigned int cycle;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_remove_test_reset_fixture();
	memset(files, 0, sizeof(files));

	for (worker = 0; worker < NAMEI_REMOVE_TEST_WORKERS; worker++) {
		for (cycle = 0; cycle < NAMEI_REMOVE_TEST_CYCLES; cycle++) {
			char text[32];
			struct qstr name;
			struct dentry *file;
			int length;

			length = snprintf(text, sizeof(text), "worker-%u-%u",
					  worker, cycle);
			name = (struct qstr)QSTR_LEN(text, length);
			file = namei_remove_test_add_regular(parent, &name);
			files[worker][cycle] = file;
			KUNIT_ASSERT_FALSE(test, IS_ERR(files[worker][cycle]));
		}
	}

	for (worker = 0; worker < NAMEI_REMOVE_TEST_WORKERS; worker++) {
		workers[worker].parent = root->mnt_root;
		workers[worker].worker = worker;
		workers[worker].error = 0;
		init_completion(&workers[worker].done);
		tasks[worker] = kthread_run(namei_remove_test_worker_fn,
					    &workers[worker], "namei-remove-%u",
					    worker);
		if (IS_ERR(tasks[worker]) ||
		    !wait_for_completion_timeout(&workers[worker].done,
						 NAMEI_REMOVE_TEST_TIMEOUT)) {
			for (started = 0; started < worker; started++)
				kthread_stop(tasks[started]);
			KUNIT_FAIL(test, "remover worker %u failed to finish",
				   worker);
			goto out;
		}
		started++;
	}

	for (worker = 0; worker < NAMEI_REMOVE_TEST_WORKERS; worker++) {
		KUNIT_EXPECT_EQ_MSG(test, 0, workers[worker].error, "worker=%u",
				    worker);
	}
	KUNIT_EXPECT_EQ(test,
			NAMEI_REMOVE_TEST_WORKERS * NAMEI_REMOVE_TEST_CYCLES,
			atomic_read(&namei_remove_test_unlink_success));

out:
	for (worker = 0; worker < NAMEI_REMOVE_TEST_WORKERS; worker++) {
		for (cycle = 0; cycle < NAMEI_REMOVE_TEST_CYCLES; cycle++) {
			if (!IS_ERR_OR_NULL(files[worker][cycle]))
				dput(files[worker][cycle]);
		}
	}
	mntput(root);
}

static struct kunit_case namei_remove_test_cases[] = {
	KUNIT_CASE(namei_remove_test_lookup_entries),
	KUNIT_CASE(namei_remove_test_dentry_validation),
	KUNIT_CASE(namei_remove_test_vfs_unlink),
#if defined(CONFIG_RUST_NAMEI_REMOVE) && defined(CONFIG_NAMEI_REMOVE_KUNIT_TEST)
	KUNIT_CASE(namei_remove_test_failure_injection),
#endif
	KUNIT_CASE(namei_remove_test_concurrent),
	{}
};

static int namei_remove_test_suite_init(struct kunit_suite *suite)
{
	return register_filesystem(&namei_remove_test_fs_type);
}

static void namei_remove_test_suite_exit(struct kunit_suite *suite)
{
	unregister_filesystem(&namei_remove_test_fs_type);
}

static struct kunit_suite namei_remove_test_suite = {
	.name = "namei_remove",
	.suite_init = namei_remove_test_suite_init,
	.suite_exit = namei_remove_test_suite_exit,
	.test_cases = namei_remove_test_cases,
};

kunit_test_suite(namei_remove_test_suite);

MODULE_DESCRIPTION("KUnit tests for native name removal orchestration");
MODULE_LICENSE("GPL");
