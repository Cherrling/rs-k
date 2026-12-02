// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/namei-link-symlink-rust.h>
#include <linux/namei.h>

#define NAMEI_LS_TEST_TIMEOUT (5 * HZ)
#define NAMEI_LS_TEST_WORKERS 4
#define NAMEI_LS_TEST_CYCLES 8

static atomic_t namei_ls_test_symlink_count = ATOMIC_INIT(0);
static atomic_t namei_ls_test_symlink_success = ATOMIC_INIT(0);
static atomic_t namei_ls_test_link_count = ATOMIC_INIT(0);
static atomic_t namei_ls_test_link_success = ATOMIC_INIT(0);
static int namei_ls_test_symlink_error;
static int namei_ls_test_link_error;

static const struct file_operations namei_ls_test_file_operations;
static const struct inode_operations namei_ls_test_dir_operations;
static const struct inode_operations namei_ls_test_no_callbacks_operations;

static struct inode *namei_ls_test_get_inode(struct super_block *sb,
					     umode_t mode)
{
	struct inode *inode = new_inode(sb);

	if (!inode)
		return NULL;

	inode->i_ino = get_next_ino();
	inode->i_mode = mode;
	simple_inode_init_ts(inode);
	if (S_ISREG(mode))
		inode->i_fop = &namei_ls_test_file_operations;
	return inode;
}

static int namei_ls_test_symlink(struct mnt_idmap *idmap, struct inode *dir,
				 struct dentry *dentry, const char *oldname)
{
	struct inode *inode;

	atomic_inc(&namei_ls_test_symlink_count);
	if (namei_ls_test_symlink_error)
		return namei_ls_test_symlink_error;

	inode = namei_ls_test_get_inode(dir->i_sb, S_IFLNK | 0777);
	if (!inode)
		return -ENOSPC;

	inode->i_op = &simple_symlink_inode_operations;
	inode->i_link = (char *)oldname;
	d_instantiate(dentry, inode);
	atomic_inc(&namei_ls_test_symlink_success);
	return 0;
}

static int namei_ls_test_link(struct dentry *old_dentry, struct inode *dir,
			      struct dentry *new_dentry)
{
	struct inode *inode = d_inode(old_dentry);

	atomic_inc(&namei_ls_test_link_count);
	if (namei_ls_test_link_error)
		return namei_ls_test_link_error;

	inc_nlink(inode);
	ihold(inode);
	d_instantiate(new_dentry, inode);
	atomic_inc(&namei_ls_test_link_success);
	return 0;
}

static const struct file_operations namei_ls_test_file_operations = {};

static const struct inode_operations namei_ls_test_dir_operations = {
	.lookup = simple_lookup,
	.symlink = namei_ls_test_symlink,
	.link = namei_ls_test_link,
};

static const struct inode_operations namei_ls_test_no_callbacks_operations = {
	.lookup = simple_lookup,
};

static int namei_ls_test_fill_super(struct super_block *sb,
				    struct fs_context *fc)
{
	static const struct tree_descr entries[] = {
		{ "" },
	};
	int error;

	error = simple_fill_super(sb, 0x6e636c73, entries);
	if (error)
		return error;

	sb->s_root->d_inode->i_op = &namei_ls_test_dir_operations;
	return 0;
}

static int namei_ls_test_get_tree(struct fs_context *fc)
{
	return get_tree_nodev(fc, namei_ls_test_fill_super);
}

static const struct fs_context_operations namei_ls_test_context_ops = {
	.get_tree = namei_ls_test_get_tree,
};

static int namei_ls_test_init_context(struct fs_context *fc)
{
	fc->ops = &namei_ls_test_context_ops;
	return 0;
}

static struct file_system_type namei_ls_test_fs_type = {
	.name = "namei_link_symlink_kunit",
	.init_fs_context = namei_ls_test_init_context,
	.kill_sb = kill_anon_super,
	.owner = THIS_MODULE,
};

static struct vfsmount *namei_ls_test_mount(void)
{
	struct fs_context *fc;
	struct vfsmount *mnt;

	fc = fs_context_for_mount(&namei_ls_test_fs_type, SB_KERNMOUNT);
	if (IS_ERR(fc))
		return ERR_CAST(fc);

	mnt = fc_mount(fc);
	put_fs_context(fc);
	return mnt;
}

static struct dentry *namei_ls_test_add(struct dentry *parent,
					const struct qstr *name, umode_t mode)
{
	struct inode *inode;
	struct dentry *dentry;

	inode = namei_ls_test_get_inode(parent->d_sb, mode);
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

static struct dentry *namei_ls_test_negative(struct dentry *parent,
					     const struct qstr *name)
{
	struct dentry *dentry = d_alloc_name(parent, name->name);

	if (!dentry)
		return ERR_PTR(-ENOMEM);

	d_add(dentry, NULL);
	return dentry;
}

static void namei_ls_test_reset_fixture(void)
{
	atomic_set(&namei_ls_test_symlink_count, 0);
	atomic_set(&namei_ls_test_symlink_success, 0);
	atomic_set(&namei_ls_test_link_count, 0);
	atomic_set(&namei_ls_test_link_success, 0);
	namei_ls_test_symlink_error = 0;
	namei_ls_test_link_error = 0;
#if defined(CONFIG_RUST_NAMEI_LINK_SYMLINK) && \
	defined(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)
	rust_namei_link_symlink_test_reset();
#endif
}

static int namei_ls_test_call_link(struct dentry *old_dentry,
				   struct dentry *parent,
				   struct dentry *new_dentry)
{
	int error;

	inode_lock_nested(parent->d_inode, I_MUTEX_PARENT);
	error = vfs_link(old_dentry, &nop_mnt_idmap, parent->d_inode,
			 new_dentry, NULL);
	inode_unlock(parent->d_inode);
	return error;
}

static int namei_ls_test_call_symlink(struct dentry *parent,
				      struct dentry *dentry, const char *target)
{
	int error;

	inode_lock_nested(parent->d_inode, I_MUTEX_PARENT);
	error = vfs_symlink(&nop_mnt_idmap, parent->d_inode, dentry, target,
			    NULL);
	inode_unlock(parent->d_inode);
	return error;
}

static void namei_ls_test_link_creation(struct kunit *test)
{
	struct vfsmount *root = namei_ls_test_mount();
	struct qstr source_name = QSTR_INIT("source", 6);
	struct qstr target_name = QSTR_INIT("target", 6);
	struct dentry *source;
	struct dentry *target;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_ls_test_reset_fixture();
	source =
		namei_ls_test_add(root->mnt_root, &source_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));

	error = namei_ls_test_call_link(source, root->mnt_root, target);
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_TRUE(test, d_is_positive(target));
	KUNIT_EXPECT_PTR_EQ(test, source->d_inode, target->d_inode);
	KUNIT_EXPECT_EQ(test, 2, source->d_inode->i_nlink);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_link_count));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_link_success));
	dput(target);
	dput(source);
	mntput(root);
}

static void namei_ls_test_link_rejections(struct kunit *test)
{
	struct vfsmount *root = namei_ls_test_mount();
	struct vfsmount *other = namei_ls_test_mount();
	struct qstr source_name = QSTR_INIT("source", 6);
	struct qstr target_name = QSTR_INIT("target", 6);
	struct qstr existing_name = QSTR_INIT("existing", 8);
	struct qstr directory_name = QSTR_INIT("directory", 9);
	struct dentry *source;
	struct dentry *target;
	struct inode *source_inode;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(other));
	namei_ls_test_reset_fixture();

	source =
		namei_ls_test_add(root->mnt_root, &source_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	target = namei_ls_test_add(root->mnt_root, &existing_name,
				   S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	KUNIT_EXPECT_EQ(test, -EEXIST,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	dput(target);

	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	source_inode = source->d_inode;
	source_inode->i_flags |= S_APPEND;
	KUNIT_EXPECT_EQ(test, -EPERM,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	source_inode->i_flags &= ~S_APPEND;
	source_inode->i_flags |= S_IMMUTABLE;
	KUNIT_EXPECT_EQ(test, -EPERM,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	source_inode->i_flags &= ~S_IMMUTABLE;

	clear_nlink(source_inode);
	KUNIT_EXPECT_EQ(test, -ENOENT,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	set_nlink(source_inode, 1);

	set_nlink(source_inode, 2);
	root->mnt_root->d_sb->s_max_links = 2;
	KUNIT_EXPECT_EQ(test, -EMLINK,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	root->mnt_root->d_sb->s_max_links = 0;
	set_nlink(source_inode, 1);
	dput(target);

	root->mnt_root->d_inode->i_op = &namei_ls_test_no_callbacks_operations;
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	KUNIT_EXPECT_EQ(test, -EPERM,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	root->mnt_root->d_inode->i_op = &namei_ls_test_dir_operations;
	dput(target);
	dput(source);

	source = namei_ls_test_add(root->mnt_root, &directory_name,
				   S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	KUNIT_EXPECT_EQ(test, -EPERM,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	dput(target);
	dput(source);

	source = namei_ls_test_add(other->mnt_root, &source_name,
				   S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	KUNIT_EXPECT_EQ(test, -EXDEV,
			namei_ls_test_call_link(source, root->mnt_root,
						target));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&namei_ls_test_link_count));
	dput(target);
	dput(source);
	mntput(other);
	mntput(root);
}

static void namei_ls_test_linkable_success(struct kunit *test)
{
	struct vfsmount *root = namei_ls_test_mount();
	struct qstr source_name = QSTR_INIT("tmpfile", 7);
	struct qstr target_name = QSTR_INIT("linked", 6);
	struct dentry *source;
	struct dentry *target;
	struct inode *inode;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_ls_test_reset_fixture();
	source =
		namei_ls_test_add(root->mnt_root, &source_name, S_IFREG | 0600);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	inode = source->d_inode;
	clear_nlink(inode);
	spin_lock(&inode->i_lock);
	inode_state_set(inode, I_LINKABLE);
	spin_unlock(&inode->i_lock);

	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	error = namei_ls_test_call_link(source, root->mnt_root, target);
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_EQ(test, 1, inode->i_nlink);
	KUNIT_EXPECT_FALSE(test, inode_state_read_once(inode) & I_LINKABLE);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_link_success));
	dput(target);
	dput(source);
	mntput(root);
}

static void namei_ls_test_symlink_policy(struct kunit *test)
{
	struct vfsmount *root = namei_ls_test_mount();
	struct qstr target_name = QSTR_INIT("link", 4);
	struct qstr existing_name = QSTR_INIT("existing", 8);
	struct dentry *target;
	struct dentry *existing;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_ls_test_reset_fixture();
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	error = namei_ls_test_call_symlink(root->mnt_root, target,
					   "destination");
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_TRUE(test, d_is_symlink(target));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_symlink_count));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_symlink_success));
	dput(target);

	existing = namei_ls_test_add(root->mnt_root, &existing_name,
				     S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(existing));
	KUNIT_EXPECT_EQ(test, -EEXIST,
			namei_ls_test_call_symlink(root->mnt_root, existing,
						   "destination"));
	dput(existing);

	root->mnt_root->d_inode->i_op = &namei_ls_test_no_callbacks_operations;
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	KUNIT_EXPECT_EQ(test, -EPERM,
			namei_ls_test_call_symlink(root->mnt_root, target,
						   "destination"));
	root->mnt_root->d_inode->i_op = &namei_ls_test_dir_operations;
	dput(target);
	mntput(root);
}

static void namei_ls_test_callback_failures(struct kunit *test)
{
	struct vfsmount *root = namei_ls_test_mount();
	struct qstr source_name = QSTR_INIT("source", 6);
	struct qstr target_name = QSTR_INIT("target", 6);
	struct dentry *source;
	struct dentry *target;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_ls_test_reset_fixture();
	source =
		namei_ls_test_add(root->mnt_root, &source_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	namei_ls_test_link_error = -ENOSPC;
	error = namei_ls_test_call_link(source, root->mnt_root, target);
	KUNIT_EXPECT_EQ(test, -ENOSPC, error);
	KUNIT_EXPECT_FALSE(test, d_is_positive(target));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_link_count));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&namei_ls_test_link_success));
	dput(target);
	dput(source);

	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	namei_ls_test_symlink_error = -EROFS;
	error = namei_ls_test_call_symlink(root->mnt_root, target,
					   "destination");
	KUNIT_EXPECT_EQ(test, -EROFS, error);
	KUNIT_EXPECT_FALSE(test, d_is_positive(target));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_symlink_count));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&namei_ls_test_symlink_success));
	dput(target);
	mntput(root);
}

#if defined(CONFIG_RUST_NAMEI_LINK_SYMLINK) && \
	defined(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)
static void namei_ls_test_failure_injection(struct kunit *test)
{
	static const unsigned int link_stages[] = {
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_SOURCE_INODE,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_MAY_CREATE,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_SAME_SUPERBLOCK,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_INODE_FLAGS,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_IDMAP,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_CALLBACK_CHECK,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_DIRECTORY,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_SECURITY,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_TARGET_LOCK,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_COUNT,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_LIMIT,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_DIR_DELEGATION,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_INODE_DELEGATION,
		RUST_NAMEI_LINK_SYMLINK_TEST_LINK_FILESYSTEM,
	};
	static const unsigned int symlink_stages[] = {
		RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_MAY_CREATE,
		RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_CALLBACK_CHECK,
		RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_SECURITY,
		RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_DELEGATION,
		RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_FILESYSTEM,
	};
	struct vfsmount *root = namei_ls_test_mount();
	struct qstr source_name = QSTR_INIT("source", 6);
	struct qstr target_name = QSTR_INIT("target", 6);
	struct dentry *source;
	struct dentry *target;
	unsigned int index;
	unsigned int stage;
	int count;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	for (index = 0; index < ARRAY_SIZE(link_stages); index++) {
		namei_ls_test_reset_fixture();
		source = namei_ls_test_add(root->mnt_root, &source_name,
					   S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(source));
		target = namei_ls_test_negative(root->mnt_root, &target_name);
		KUNIT_ASSERT_FALSE(test, IS_ERR(target));
		rust_namei_link_symlink_test_fail_next(link_stages[index]);
		error = namei_ls_test_call_link(source, root->mnt_root, target);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, error, "link stage=%u",
				    link_stages[index]);
		count = rust_namei_link_symlink_test_count(link_stages[index]);
		KUNIT_EXPECT_EQ(test, 1, count);
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_link_symlink_test_failure_count());
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&namei_ls_test_link_count));
		KUNIT_EXPECT_EQ(test, 1, inode_trylock(source->d_inode));
		inode_unlock(source->d_inode);
		dput(target);
		dput(source);
	}

	for (index = 0; index < ARRAY_SIZE(symlink_stages); index++) {
		namei_ls_test_reset_fixture();
		target = namei_ls_test_negative(root->mnt_root, &target_name);
		KUNIT_ASSERT_FALSE(test, IS_ERR(target));
		stage = symlink_stages[index];
		rust_namei_link_symlink_test_fail_next(stage);
		error = namei_ls_test_call_symlink(root->mnt_root, target,
						   "destination");
		KUNIT_EXPECT_EQ_MSG(test, -EIO, error, "symlink stage=%u",
				    stage);
		count = rust_namei_link_symlink_test_count(stage);
		KUNIT_EXPECT_EQ(test, 1, count);
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_link_symlink_test_failure_count());
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&namei_ls_test_symlink_count));
		dput(target);
	}
	mntput(root);
}

static void namei_ls_test_notification_injection(struct kunit *test)
{
	struct vfsmount *root = namei_ls_test_mount();
	struct qstr source_name = QSTR_INIT("source", 6);
	struct qstr target_name = QSTR_INIT("target", 6);
	struct dentry *source;
	struct dentry *target;
	unsigned int stage;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));

	namei_ls_test_reset_fixture();
	source =
		namei_ls_test_add(root->mnt_root, &source_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(source));
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	stage = RUST_NAMEI_LINK_SYMLINK_TEST_LINK_NOTIFY;
	rust_namei_link_symlink_test_fail_next(stage);
	error = namei_ls_test_call_link(source, root->mnt_root, target);
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_link_success));
	KUNIT_EXPECT_EQ(test, 1, rust_namei_link_symlink_test_failure_count());
	dput(target);
	dput(source);

	namei_ls_test_reset_fixture();
	target = namei_ls_test_negative(root->mnt_root, &target_name);
	KUNIT_ASSERT_FALSE(test, IS_ERR(target));
	stage = RUST_NAMEI_LINK_SYMLINK_TEST_SYMLINK_NOTIFY;
	rust_namei_link_symlink_test_fail_next(stage);
	error = namei_ls_test_call_symlink(root->mnt_root, target,
					   "destination");
	KUNIT_EXPECT_EQ(test, 0, error);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_ls_test_symlink_success));
	KUNIT_EXPECT_EQ(test, 1, rust_namei_link_symlink_test_failure_count());
	dput(target);
	mntput(root);
}
#endif

struct namei_ls_test_worker {
	struct dentry *parent;
	struct dentry **sources;
	unsigned int worker;
	bool symlink;
	int error;
	struct completion done;
};

static int namei_ls_test_worker_fn(void *data)
{
	struct namei_ls_test_worker *ctx = data;
	unsigned int cycle;

	for (cycle = 0; cycle < NAMEI_LS_TEST_CYCLES; cycle++) {
		char text[32];
		struct qstr name;
		struct dentry *target;
		int length;
		int error;

		length = snprintf(text, sizeof(text), "worker-%u-%u-%s",
				  ctx->worker, cycle, ctx->symlink ? "s" : "l");
		name = (struct qstr)QSTR_LEN(text, length);
		inode_lock_nested(ctx->parent->d_inode, I_MUTEX_PARENT);
		target = d_alloc_name(ctx->parent, name.name);
		if (!target) {
			inode_unlock(ctx->parent->d_inode);
			ctx->error = -ENOMEM;
			break;
		}
		d_add(target, NULL);
		if (ctx->symlink)
			error = vfs_symlink(&nop_mnt_idmap,
					    ctx->parent->d_inode, target,
					    "destination", NULL);
		else
			error = vfs_link(ctx->sources[cycle], &nop_mnt_idmap,
					 ctx->parent->d_inode, target, NULL);
		inode_unlock(ctx->parent->d_inode);
		dput(target);
		if (error) {
			ctx->error = error;
			break;
		}
	}

	complete(&ctx->done);
	return 0;
}

static void namei_ls_test_concurrent(struct kunit *test)
{
	struct namei_ls_test_worker workers[NAMEI_LS_TEST_WORKERS];
	struct task_struct *tasks[NAMEI_LS_TEST_WORKERS] = {};
	struct dentry *sources[NAMEI_LS_TEST_WORKERS][NAMEI_LS_TEST_CYCLES] = {};
	struct vfsmount *root = namei_ls_test_mount();
	bool finished[NAMEI_LS_TEST_WORKERS] = {};
	unsigned int started = 0;
	unsigned int worker;
	unsigned int cycle;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	namei_ls_test_reset_fixture();

	for (worker = 0; worker < NAMEI_LS_TEST_WORKERS; worker++) {
		if (worker >= NAMEI_LS_TEST_WORKERS / 2)
			continue;
		for (cycle = 0; cycle < NAMEI_LS_TEST_CYCLES; cycle++) {
			char text[32];
			struct qstr name;
			struct dentry *source;
			int length;

			length = snprintf(text, sizeof(text), "source-%u-%u",
					  worker, cycle);
			name = (struct qstr)QSTR_LEN(text, length);
			source = namei_ls_test_add(root->mnt_root, &name,
						   S_IFREG | 0644);
			sources[worker][cycle] = source;
			KUNIT_ASSERT_FALSE(test, IS_ERR(source));
		}
	}

	for (worker = 0; worker < NAMEI_LS_TEST_WORKERS; worker++) {
		workers[worker].parent = root->mnt_root;
		workers[worker].sources = sources[worker];
		workers[worker].worker = worker;
		workers[worker].symlink = worker >= NAMEI_LS_TEST_WORKERS / 2;
		workers[worker].error = 0;
		init_completion(&workers[worker].done);
		tasks[worker] = kthread_run(namei_ls_test_worker_fn,
					    &workers[worker], "namei-ls-%u",
					    worker);
		if (IS_ERR(tasks[worker])) {
			KUNIT_FAIL(test, "failed to start worker %u", worker);
			goto out;
		}
		started++;
	}

	for (worker = 0; worker < NAMEI_LS_TEST_WORKERS; worker++) {
		if (!wait_for_completion_timeout(&workers[worker].done,
						 NAMEI_LS_TEST_TIMEOUT)) {
			KUNIT_FAIL(test, "worker %u did not finish", worker);
			goto out;
		}
		finished[worker] = true;
	}

	for (worker = 0; worker < NAMEI_LS_TEST_WORKERS; worker++)
		KUNIT_EXPECT_EQ_MSG(test, 0, workers[worker].error, "worker=%u",
				    worker);
	KUNIT_EXPECT_EQ(test,
			(NAMEI_LS_TEST_WORKERS / 2) * NAMEI_LS_TEST_CYCLES,
			atomic_read(&namei_ls_test_link_success));
	KUNIT_EXPECT_EQ(test,
			(NAMEI_LS_TEST_WORKERS / 2) * NAMEI_LS_TEST_CYCLES,
			atomic_read(&namei_ls_test_symlink_success));

out:
	for (worker = 0; worker < started; worker++) {
		if (!finished[worker] && !IS_ERR_OR_NULL(tasks[worker]))
			kthread_stop(tasks[worker]);
	}
	for (worker = 0; worker < NAMEI_LS_TEST_WORKERS; worker++) {
		for (cycle = 0; cycle < NAMEI_LS_TEST_CYCLES; cycle++) {
			if (!IS_ERR_OR_NULL(sources[worker][cycle]))
				dput(sources[worker][cycle]);
		}
	}
	mntput(root);
}

static struct kunit_case namei_ls_test_cases[] = {
	KUNIT_CASE(namei_ls_test_link_creation),
	KUNIT_CASE(namei_ls_test_link_rejections),
	KUNIT_CASE(namei_ls_test_linkable_success),
	KUNIT_CASE(namei_ls_test_symlink_policy),
	KUNIT_CASE(namei_ls_test_callback_failures),
#if defined(CONFIG_RUST_NAMEI_LINK_SYMLINK) && \
	defined(CONFIG_NAMEI_LINK_SYMLINK_KUNIT_TEST)
	KUNIT_CASE(namei_ls_test_failure_injection),
	KUNIT_CASE(namei_ls_test_notification_injection),
#endif
	KUNIT_CASE(namei_ls_test_concurrent),
	{}
};

static int namei_ls_test_suite_init(struct kunit_suite *suite)
{
	return register_filesystem(&namei_ls_test_fs_type);
}

static void namei_ls_test_suite_exit(struct kunit_suite *suite)
{
	unregister_filesystem(&namei_ls_test_fs_type);
}

static struct kunit_suite namei_ls_test_suite = {
	.name = "namei_link_symlink",
	.suite_init = namei_ls_test_suite_init,
	.suite_exit = namei_ls_test_suite_exit,
	.test_cases = namei_ls_test_cases,
};

kunit_test_suite(namei_ls_test_suite);

MODULE_DESCRIPTION("KUnit tests for native hard-link and symlink orchestration");
MODULE_LICENSE("GPL");
