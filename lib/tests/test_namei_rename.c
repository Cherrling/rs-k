// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/namei-rename-rust.h>
#include <linux/namei.h>

#define NAMEI_RENAME_TEST_TIMEOUT (5 * HZ)
#define NAMEI_RENAME_TEST_WORKERS 4
#define NAMEI_RENAME_TEST_CYCLES 8

static atomic_t namei_rename_test_rename_count = ATOMIC_INIT(0);
static atomic_t namei_rename_test_rename_success = ATOMIC_INIT(0);
static int namei_rename_test_rename_error;

static const struct file_operations namei_rename_test_file_operations;
static const struct inode_operations namei_rename_test_dir_operations;
static const struct inode_operations namei_rename_test_no_rename_operations;

static struct inode *namei_rename_test_get_inode(struct super_block *sb,
						 umode_t mode)
{
	struct inode *inode = new_inode(sb);

	if (!inode)
		return NULL;

	inode->i_ino = get_next_ino();
	inode->i_mode = mode;
	simple_inode_init_ts(inode);
	if (S_ISDIR(mode)) {
		inode->i_op = &namei_rename_test_dir_operations;
		set_nlink(inode, 2);
	} else if (S_ISREG(mode)) {
		inode->i_fop = &namei_rename_test_file_operations;
	}
	return inode;
}

static int
namei_rename_test_rename(struct mnt_idmap *idmap, struct inode *old_dir,
			 struct dentry *old_dentry, struct inode *new_dir,
			 struct dentry *new_dentry, unsigned int flags)
{
	struct inode *target = d_inode(new_dentry);
	bool old_is_dir = d_is_dir(old_dentry);
	bool new_is_dir = d_is_dir(new_dentry);

	atomic_inc(&namei_rename_test_rename_count);
	if (namei_rename_test_rename_error)
		return namei_rename_test_rename_error;

	if (flags & RENAME_EXCHANGE) {
		if (old_dir != new_dir && old_is_dir != new_is_dir) {
			if (old_is_dir) {
				drop_nlink(old_dir);
				inc_nlink(new_dir);
			} else {
				drop_nlink(new_dir);
				inc_nlink(old_dir);
			}
		}
	} else {
		if (target) {
			drop_nlink(target);
			if (old_is_dir)
				drop_nlink(old_dir);
		} else if (old_is_dir) {
			drop_nlink(old_dir);
			inc_nlink(new_dir);
		}
	}
	simple_rename_timestamp(old_dir, old_dentry, new_dir, new_dentry);
	atomic_inc(&namei_rename_test_rename_success);
	return 0;
}

static const struct file_operations namei_rename_test_file_operations = {};

static const struct inode_operations namei_rename_test_dir_operations = {
	.lookup = simple_lookup,
	.rename = namei_rename_test_rename,
};

static const struct inode_operations namei_rename_test_no_rename_operations = {
	.lookup = simple_lookup,
};

static int namei_rename_test_fill_super(struct super_block *sb,
					struct fs_context *fc)
{
	static const struct tree_descr entries[] = {
		{ "" },
	};
	int error;

	error = simple_fill_super(sb, 0x6e637272, entries);
	if (error)
		return error;

	sb->s_root->d_inode->i_op = &namei_rename_test_dir_operations;
	sb->s_max_links = 65000;
	return 0;
}

static int namei_rename_test_get_tree(struct fs_context *fc)
{
	return get_tree_nodev(fc, namei_rename_test_fill_super);
}

static const struct fs_context_operations namei_rename_test_context_ops = {
	.get_tree = namei_rename_test_get_tree,
};

static int namei_rename_test_init_context(struct fs_context *fc)
{
	fc->ops = &namei_rename_test_context_ops;
	return 0;
}

static struct file_system_type namei_rename_test_fs_type = {
	.name = "namei_rename_kunit",
	.init_fs_context = namei_rename_test_init_context,
	.kill_sb = kill_anon_super,
	.owner = THIS_MODULE,
};

static struct vfsmount *namei_rename_test_mount(void)
{
	struct fs_context *fc;
	struct vfsmount *mnt;

	fc = fs_context_for_mount(&namei_rename_test_fs_type, SB_KERNMOUNT);
	if (IS_ERR(fc))
		return ERR_CAST(fc);

	mnt = fc_mount(fc);
	put_fs_context(fc);
	return mnt;
}

static struct dentry *namei_rename_test_add(struct dentry *parent,
					    const struct qstr *name,
					    umode_t mode)
{
	struct inode *inode;
	struct dentry *dentry;

	inode = namei_rename_test_get_inode(parent->d_sb, mode);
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

static struct dentry *namei_rename_test_add_negative(struct dentry *parent,
						     const struct qstr *name)
{
	struct dentry *dentry;

	dentry = d_alloc_name(parent, name->name);
	if (!dentry)
		return ERR_PTR(-ENOMEM);

	d_add(dentry, NULL);
	return dentry;
}

static void namei_rename_test_reset_fixture(void)
{
	atomic_set(&namei_rename_test_rename_count, 0);
	atomic_set(&namei_rename_test_rename_success, 0);
	namei_rename_test_rename_error = 0;
#if defined(CONFIG_RUST_NAMEI_RENAME) && defined(CONFIG_NAMEI_RENAME_KUNIT_TEST)
	rust_namei_rename_test_reset();
#endif
}

static void namei_rename_test_init_data(struct renamedata *rd,
					struct dentry *old_parent,
					struct dentry *new_parent,
					unsigned int flags)
{
	memset(rd, 0, sizeof(*rd));
	rd->mnt_idmap = &nop_mnt_idmap;
	rd->old_parent = old_parent;
	rd->new_parent = new_parent;
	rd->flags = flags;
}

static void namei_rename_test_lookup_entries(struct kunit *test)
{
	struct vfsmount *root = namei_rename_test_mount();
	struct qstr src_name = QSTR("src");
	struct qstr dst_name = QSTR("dst");
	struct qstr old_name = QSTR("old");
	struct qstr old_two = QSTR("old-two");
	struct qstr old_three = QSTR("old-three");
	struct qstr old_four = QSTR("old-four");
	struct qstr target = QSTR("target");
	struct qstr missing = QSTR("missing");
	struct dentry *src;
	struct dentry *dst;
	struct dentry *old;
	struct dentry *old2;
	struct dentry *old3;
	struct dentry *old4;
	struct dentry *negative;
	struct dentry *positive;
	struct renamedata rd;
	int error;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	src = namei_rename_test_add(root->mnt_root, &src_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(src));
	dst = namei_rename_test_add(root->mnt_root, &dst_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(dst));
	namei_rename_test_reset_fixture();

	old = namei_rename_test_add(src, &old_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old));
	namei_rename_test_init_data(&rd, src, dst, 0);
	error = start_renaming(&rd, 0, &old_name, &target);
	KUNIT_ASSERT_EQ_MSG(test, 0, error, "error=%d", error);
	KUNIT_EXPECT_PTR_EQ(test, old, rd.old_dentry);
	KUNIT_EXPECT_FALSE(test, d_is_positive(rd.new_dentry));
	KUNIT_EXPECT_PTR_EQ(test, src, rd.old_parent);
	end_renaming(&rd);
	dput(old);

	old2 = namei_rename_test_add(src, &old_two, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old2));
	namei_rename_test_init_data(&rd, NULL, dst, 0);
	error = start_renaming_dentry(&rd, 0, old2, &target);
	KUNIT_ASSERT_EQ_MSG(test, 0, error, "error=%d", error);
	KUNIT_EXPECT_PTR_EQ(test, old2, rd.old_dentry);
	KUNIT_EXPECT_PTR_EQ(test, src, rd.old_parent);
	end_renaming(&rd);
	dput(old2);

	old3 = namei_rename_test_add(src, &old_three, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old3));
	negative = namei_rename_test_add_negative(dst, &target);
	KUNIT_ASSERT_FALSE(test, IS_ERR(negative));
	namei_rename_test_init_data(&rd, NULL, dst, 0);
	error = start_renaming_two_dentries(&rd, old3, negative);
	KUNIT_ASSERT_EQ_MSG(test, 0, error, "error=%d", error);
	KUNIT_EXPECT_PTR_EQ(test, old3, rd.old_dentry);
	KUNIT_EXPECT_PTR_EQ(test, negative, rd.new_dentry);
	end_renaming(&rd);
	d_drop(negative);
	dput(negative);
	dput(old3);

	namei_rename_test_init_data(&rd, src, dst, 0);
	error = start_renaming(&rd, 0, &missing, &target);
	KUNIT_EXPECT_EQ(test, -ENOENT, error);

	old4 = namei_rename_test_add(src, &old_four, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old4));
	positive = namei_rename_test_add(dst, &target, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(positive));
	namei_rename_test_init_data(&rd, NULL, dst, RENAME_NOREPLACE);
	error = start_renaming_two_dentries(&rd, old4, positive);
	KUNIT_EXPECT_EQ(test, -EEXIST, error);
	d_drop(positive);
	dput(positive);
	dput(old4);

	d_drop(src);
	d_drop(dst);
	dput(src);
	dput(dst);
	mntput(root);
}

static void namei_rename_test_vfs_rename(struct kunit *test)
{
	struct vfsmount *root = namei_rename_test_mount();
	struct qstr src_name = QSTR("src");
	struct qstr dst_name = QSTR("dst");
	struct qstr old_name = QSTR("old");
	struct qstr fail_name = QSTR("fail");
	struct qstr victim_name = QSTR("victim");
	struct qstr left = QSTR("left");
	struct qstr right = QSTR("right");
	struct qstr target = QSTR("target");
	struct dentry *src;
	struct dentry *dst;
	struct dentry *old;
	struct dentry *fail;
	struct dentry *victim;
	struct dentry *left_dentry;
	struct dentry *right_dentry;
	struct inode *left_inode;
	struct inode *right_inode;
	struct inode *victim_inode;
	struct renamedata rd;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	src = namei_rename_test_add(root->mnt_root, &src_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(src));
	dst = namei_rename_test_add(root->mnt_root, &dst_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(dst));
	namei_rename_test_reset_fixture();

	old = namei_rename_test_add(src, &old_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old));
	namei_rename_test_init_data(&rd, src, dst, 0);
	KUNIT_ASSERT_EQ(test, 0, start_renaming(&rd, 0, &old_name, &target));
	KUNIT_EXPECT_EQ(test, 0, vfs_rename(&rd));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_rename_test_rename_count));
	KUNIT_EXPECT_PTR_EQ(test, dst, rd.old_dentry->d_parent);
	end_renaming(&rd);
	dput(old);

	namei_rename_test_reset_fixture();
	fail = namei_rename_test_add(src, &fail_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fail));
	namei_rename_test_rename_error = -EIO;
	namei_rename_test_init_data(&rd, src, dst, 0);
	KUNIT_ASSERT_EQ(test, 0, start_renaming(&rd, 0, &fail_name, &target));
	KUNIT_EXPECT_EQ(test, -EIO, vfs_rename(&rd));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_rename_test_rename_count));
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&namei_rename_test_rename_success));
	KUNIT_EXPECT_PTR_EQ(test, src, rd.old_dentry->d_parent);
	end_renaming(&rd);
	dput(fail);

	namei_rename_test_reset_fixture();
	left_dentry = namei_rename_test_add(src, &left, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(left_dentry));
	right_dentry = namei_rename_test_add(src, &right, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(right_dentry));
	left_inode = d_inode(left_dentry);
	right_inode = d_inode(right_dentry);
	namei_rename_test_init_data(&rd, src, src, RENAME_EXCHANGE);
	KUNIT_ASSERT_EQ(test, 0, start_renaming(&rd, 0, &left, &right));
	KUNIT_EXPECT_EQ(test, 0, vfs_rename(&rd));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_rename_test_rename_count));
	KUNIT_EXPECT_PTR_EQ(test, left_inode, d_inode(rd.old_dentry));
	KUNIT_EXPECT_PTR_EQ(test, right_inode, d_inode(rd.new_dentry));
	end_renaming(&rd);
	dput(left_dentry);
	dput(right_dentry);

	namei_rename_test_reset_fixture();
	old = namei_rename_test_add(src, &old_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old));
	victim = namei_rename_test_add(dst, &victim_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(victim));
	victim_inode = d_inode(victim);
	namei_rename_test_init_data(&rd, src, dst, 0);
	KUNIT_ASSERT_EQ(test, 0,
			start_renaming(&rd, 0, &old_name, &victim_name));
	KUNIT_EXPECT_EQ(test, 0, vfs_rename(&rd));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&namei_rename_test_rename_count));
	KUNIT_EXPECT_EQ(test, 0, victim_inode->i_nlink);
	end_renaming(&rd);
	dput(victim);
	dput(old);

	namei_rename_test_reset_fixture();
	old = namei_rename_test_add(src, &old_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old));
	src->d_inode->i_op = &namei_rename_test_no_rename_operations;
	namei_rename_test_init_data(&rd, src, dst, 0);
	KUNIT_ASSERT_EQ(test, 0, start_renaming(&rd, 0, &old_name, &target));
	KUNIT_EXPECT_EQ(test, -EPERM, vfs_rename(&rd));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&namei_rename_test_rename_count));
	end_renaming(&rd);
	src->d_inode->i_op = &namei_rename_test_dir_operations;
	dput(old);

	namei_rename_test_reset_fixture();
	old = namei_rename_test_add(src, &old_name, S_IFREG | 0644);
	KUNIT_ASSERT_FALSE(test, IS_ERR(old));
	namei_rename_test_init_data(&rd, src, src, 0);
	KUNIT_ASSERT_EQ(test, 0, start_renaming_two_dentries(&rd, old, old));
	KUNIT_EXPECT_EQ(test, 0, vfs_rename(&rd));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&namei_rename_test_rename_count));
	end_renaming(&rd);
	dput(old);

	d_drop(src);
	d_drop(dst);
	dput(src);
	dput(dst);
	mntput(root);
}

#if defined(CONFIG_RUST_NAMEI_RENAME) && defined(CONFIG_NAMEI_RENAME_KUNIT_TEST)
static int namei_rename_test_prepare_failure(struct dentry *src,
					     struct dentry *dst,
					     const struct qstr *old_name,
					     const struct qstr *new_name,
					     unsigned int stage)
{
	struct renamedata rd;
	int error;

	namei_rename_test_init_data(&rd, src, dst, 0);
	rust_namei_rename_test_fail_next(stage);
	error = start_renaming(&rd, 0, (struct qstr *)old_name,
			       (struct qstr *)new_name);
	if (error)
		return error;

	error = vfs_rename(&rd);
	end_renaming(&rd);
	return error;
}

static void namei_rename_test_failure_injection(struct kunit *test)
{
	static const unsigned int preparation_failures[] = {
		RUST_NAMEI_RENAME_TEST_LOOKUP_PERMISSION_OLD,
		RUST_NAMEI_RENAME_TEST_LOOKUP_PERMISSION_NEW,
		RUST_NAMEI_RENAME_TEST_RENAME_LOCK,
		RUST_NAMEI_RENAME_TEST_LOOKUP_OLD,
		RUST_NAMEI_RENAME_TEST_LOOKUP_NEW,
		RUST_NAMEI_RENAME_TEST_TRAP_CHECK,
	};
	static const unsigned int rename_failures[] = {
		RUST_NAMEI_RENAME_TEST_SOURCE_TARGET,
		RUST_NAMEI_RENAME_TEST_MAY_DELETE_OLD,
		RUST_NAMEI_RENAME_TEST_MAY_CREATE_OR_DELETE_NEW,
		RUST_NAMEI_RENAME_TEST_CALLBACK_CHECK,
		RUST_NAMEI_RENAME_TEST_CROSS_DIR_PERMISSION,
		RUST_NAMEI_RENAME_TEST_SECURITY,
		RUST_NAMEI_RENAME_TEST_SNAPSHOT,
		RUST_NAMEI_RENAME_TEST_CHILD_LOCK,
		RUST_NAMEI_RENAME_TEST_SWAPFILE,
		RUST_NAMEI_RENAME_TEST_MOUNTPOINT,
		RUST_NAMEI_RENAME_TEST_LINK_LIMIT,
		RUST_NAMEI_RENAME_TEST_SOURCE_DIR_DELEGATION,
		RUST_NAMEI_RENAME_TEST_DEST_DIR_DELEGATION,
		RUST_NAMEI_RENAME_TEST_SOURCE_DELEGATION,
		RUST_NAMEI_RENAME_TEST_TARGET_DELEGATION,
		RUST_NAMEI_RENAME_TEST_FS_RENAME,
	};
	struct vfsmount *root = namei_rename_test_mount();
	struct qstr src_name = QSTR("src");
	struct qstr dst_name = QSTR("dst");
	struct dentry *src;
	struct dentry *dst;
	unsigned int index;

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	src = namei_rename_test_add(root->mnt_root, &src_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(src));
	dst = namei_rename_test_add(root->mnt_root, &dst_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(dst));

	for (index = 0; index < ARRAY_SIZE(preparation_failures); index++) {
		char source_text[32];
		char target_text[32];
		struct qstr source_name;
		struct qstr target_name;
		struct dentry *source;
		struct renamedata rd;
		int length;
		int error;

		namei_rename_test_reset_fixture();
		length = snprintf(source_text, sizeof(source_text), "source-%u",
				  index);
		source_name = (struct qstr)QSTR_LEN(source_text, length);
		length = snprintf(target_text, sizeof(target_text), "target-%u",
				  index);
		target_name = (struct qstr)QSTR_LEN(target_text, length);
		source = namei_rename_test_add(src, &source_name,
					       S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(source));

		/* clang-format off */
		error = namei_rename_test_prepare_failure(src, dst,
							  &source_name,
							  &target_name,
							  preparation_failures[index]);
		/* clang-format on */
		KUNIT_EXPECT_EQ_MSG(test, -EIO, error, "stage=%u",
				    preparation_failures[index]);
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_rename_test_failure_count());

		namei_rename_test_init_data(&rd, src, dst, 0);
		error = start_renaming(&rd, 0, &source_name, &target_name);
		KUNIT_ASSERT_EQ_MSG(test, 0, error, "rollback stage=%u",
				    preparation_failures[index]);
		end_renaming(&rd);
		dput(source);
	}

	namei_rename_test_reset_fixture();
	{
		struct qstr name = QSTR("direct");
		struct qstr target_name = QSTR("direct-target");
		struct dentry *dentry;
		struct renamedata rd = {
			.mnt_idmap = &nop_mnt_idmap,
			.new_parent = dst,
		};
		unsigned int stage = RUST_NAMEI_RENAME_TEST_DENTRY_STATE;
		int error;

		dentry = namei_rename_test_add(src, &name, S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(dentry));
		rust_namei_rename_test_fail_next(stage);
		error = start_renaming_dentry(&rd, 0, dentry, &target_name);
		KUNIT_EXPECT_EQ(test, -EIO, error);
		error = start_renaming_dentry(&rd, 0, dentry, &target_name);
		KUNIT_ASSERT_EQ(test, 0, error);
		end_renaming(&rd);
		dput(dentry);
	}
	KUNIT_EXPECT_EQ(test, 1, rust_namei_rename_test_failure_count());

	for (index = 0; index < ARRAY_SIZE(rename_failures); index++) {
		char source_text[32];
		char target_text[32];
		struct qstr source_name;
		struct qstr target_name;
		struct dentry *source;
		struct dentry *target = NULL;
		struct renamedata rd;
		unsigned int stage = rename_failures[index];
		int length;
		int error;

		namei_rename_test_reset_fixture();
		length = snprintf(source_text, sizeof(source_text), "rename-%u",
				  index);
		source_name = (struct qstr)QSTR_LEN(source_text, length);
		length = snprintf(target_text, sizeof(target_text), "result-%u",
				  index);
		target_name = (struct qstr)QSTR_LEN(target_text, length);
		source = namei_rename_test_add(src, &source_name,
					       S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(source));
		if (stage == RUST_NAMEI_RENAME_TEST_TARGET_DELEGATION) {
			target = namei_rename_test_add(dst, &target_name,
						       S_IFREG | 0644);
			KUNIT_ASSERT_FALSE(test, IS_ERR(target));
		}

		namei_rename_test_init_data(&rd, src, dst, 0);
		error = start_renaming(&rd, 0, &source_name, &target_name);
		KUNIT_ASSERT_EQ_MSG(test, 0, error, "prepare stage=%u", stage);
		rust_namei_rename_test_fail_next(stage);
		error = vfs_rename(&rd);
		KUNIT_EXPECT_EQ_MSG(test, -EIO, error, "stage=%u", stage);
		KUNIT_EXPECT_EQ_MSG(test, 1,
				    rust_namei_rename_test_count(stage),
				    "stage=%u", stage);
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_rename_test_failure_count());
		KUNIT_EXPECT_EQ(test, 0,
				atomic_read(&namei_rename_test_rename_count));
		end_renaming(&rd);

		error = start_renaming(&rd, 0, &source_name, &target_name);
		KUNIT_ASSERT_EQ_MSG(test, 0, error, "rollback stage=%u", stage);
		end_renaming(&rd);
		if (target)
			dput(target);
		dput(source);
	}

	namei_rename_test_reset_fixture();
	rust_namei_rename_test_fail_next(RUST_NAMEI_RENAME_TEST_DETACH);
	{
		struct qstr source_name = QSTR("detach-source");
		struct qstr target_name = QSTR("detach-target");
		struct dentry *source;
		struct dentry *target;
		struct renamedata rd;
		unsigned int stage = RUST_NAMEI_RENAME_TEST_DETACH;

		source = namei_rename_test_add(src, &source_name,
					       S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(source));
		target = namei_rename_test_add(dst, &target_name,
					       S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(target));
		namei_rename_test_init_data(&rd, src, dst, 0);
		KUNIT_ASSERT_EQ(test, 0,
				start_renaming(&rd, 0, &source_name,
					       &target_name));
		KUNIT_EXPECT_EQ(test, 0, vfs_rename(&rd));
		KUNIT_EXPECT_EQ(test, 1, rust_namei_rename_test_count(stage));
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_rename_test_failure_count());
		end_renaming(&rd);
		dput(target);
		dput(source);
	}

	namei_rename_test_reset_fixture();
	rust_namei_rename_test_fail_next(RUST_NAMEI_RENAME_TEST_DENTRY_MOVE);
	{
		struct qstr source_name = QSTR("move-source");
		struct qstr target_name = QSTR("move-target");
		struct dentry *source;
		struct renamedata rd;
		unsigned int stage = RUST_NAMEI_RENAME_TEST_DENTRY_MOVE;

		source = namei_rename_test_add(src, &source_name,
					       S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(source));
		namei_rename_test_init_data(&rd, src, dst, 0);
		KUNIT_ASSERT_EQ(test, 0,
				start_renaming(&rd, 0, &source_name,
					       &target_name));
		KUNIT_EXPECT_EQ(test, 0, vfs_rename(&rd));
		KUNIT_EXPECT_EQ(test, 1, rust_namei_rename_test_count(stage));
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_rename_test_failure_count());
		end_renaming(&rd);
		dput(source);
	}

	namei_rename_test_reset_fixture();
	rust_namei_rename_test_fail_next(RUST_NAMEI_RENAME_TEST_NOTIFY);
	{
		struct qstr source_name = QSTR("notify-source");
		struct qstr target_name = QSTR("notify-target");
		struct dentry *source;
		struct renamedata rd;
		unsigned int stage = RUST_NAMEI_RENAME_TEST_NOTIFY;

		source = namei_rename_test_add(src, &source_name,
					       S_IFREG | 0644);
		KUNIT_ASSERT_FALSE(test, IS_ERR(source));
		namei_rename_test_init_data(&rd, src, dst, 0);
		KUNIT_ASSERT_EQ(test, 0,
				start_renaming(&rd, 0, &source_name,
					       &target_name));
		KUNIT_EXPECT_EQ(test, 0, vfs_rename(&rd));
		KUNIT_EXPECT_EQ(test, 1, rust_namei_rename_test_count(stage));
		KUNIT_EXPECT_EQ(test, 1,
				rust_namei_rename_test_failure_count());
		end_renaming(&rd);
		dput(source);
	}

	d_drop(src);
	d_drop(dst);
	dput(src);
	dput(dst);
	mntput(root);
}
#endif

struct namei_rename_test_worker {
	struct dentry *src;
	struct dentry *dst;
	unsigned int worker;
	int error;
	struct completion done;
};

static int namei_rename_test_worker_fn(void *data)
{
	struct namei_rename_test_worker *ctx = data;
	unsigned int cycle;

	for (cycle = 0; cycle < NAMEI_RENAME_TEST_CYCLES; cycle++) {
		char source_text[32];
		char target_text[32];
		struct qstr source_name;
		struct qstr target_name;
		struct dentry *source;
		struct renamedata rd;
		int length;
		int prepared = 0;
		int error;

		length = snprintf(source_text, sizeof(source_text),
				  "source-%u-%u", ctx->worker, cycle);
		source_name = (struct qstr)QSTR_LEN(source_text, length);
		length = snprintf(target_text, sizeof(target_text),
				  "target-%u-%u", ctx->worker, cycle);
		target_name = (struct qstr)QSTR_LEN(target_text, length);
		source = namei_rename_test_add(ctx->src, &source_name,
					       S_IFREG | 0644);
		if (IS_ERR(source)) {
			ctx->error = PTR_ERR(source);
			break;
		}

		namei_rename_test_init_data(&rd, ctx->src, ctx->dst, 0);
		error = start_renaming(&rd, 0, &source_name, &target_name);
		if (!error) {
			prepared = 1;
			error = vfs_rename(&rd);
		}
		if (prepared)
			end_renaming(&rd);
		if (error)
			ctx->error = error;
		dput(source);
		if (ctx->error)
			break;
	}

	complete(&ctx->done);
	return 0;
}

static void namei_rename_test_concurrent(struct kunit *test)
{
	struct namei_rename_test_worker workers[NAMEI_RENAME_TEST_WORKERS];
	struct task_struct *tasks[NAMEI_RENAME_TEST_WORKERS] = {};
	struct vfsmount *root = namei_rename_test_mount();
	struct qstr src_name = QSTR("src");
	struct qstr dst_name = QSTR("dst");
	struct dentry *src;
	struct dentry *dst;
	unsigned int worker;
	bool finished[NAMEI_RENAME_TEST_WORKERS] = { false };

	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(root));
	src = namei_rename_test_add(root->mnt_root, &src_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(src));
	dst = namei_rename_test_add(root->mnt_root, &dst_name, S_IFDIR | 0755);
	KUNIT_ASSERT_FALSE(test, IS_ERR(dst));
	namei_rename_test_reset_fixture();

	for (worker = 0; worker < NAMEI_RENAME_TEST_WORKERS; worker++) {
		workers[worker].src = src;
		workers[worker].dst = dst;
		workers[worker].worker = worker;
		workers[worker].error = 0;
		init_completion(&workers[worker].done);
		tasks[worker] = kthread_run(namei_rename_test_worker_fn,
					    &workers[worker], "namei-rename-%u",
					    worker);
		if (IS_ERR(tasks[worker]))
			break;
	}

	KUNIT_ASSERT_EQ(test, NAMEI_RENAME_TEST_WORKERS, worker);
	for (worker = 0; worker < NAMEI_RENAME_TEST_WORKERS; worker++) {
		if (!wait_for_completion_timeout(&workers[worker].done,
						 NAMEI_RENAME_TEST_TIMEOUT)) {
			KUNIT_FAIL(test, "rename worker %u timed out", worker);
			break;
		}
		finished[worker] = true;
	}
	for (worker = 0; worker < NAMEI_RENAME_TEST_WORKERS; worker++) {
		if (!finished[worker] && !IS_ERR_OR_NULL(tasks[worker]))
			kthread_stop(tasks[worker]);
		KUNIT_EXPECT_EQ_MSG(test, 0, workers[worker].error, "worker=%u",
				    worker);
	}
	KUNIT_EXPECT_EQ(test,
			NAMEI_RENAME_TEST_WORKERS * NAMEI_RENAME_TEST_CYCLES,
			atomic_read(&namei_rename_test_rename_success));

	d_drop(src);
	d_drop(dst);
	dput(src);
	dput(dst);
	mntput(root);
}

static struct kunit_case namei_rename_test_cases[] = {
	KUNIT_CASE(namei_rename_test_lookup_entries),
	KUNIT_CASE(namei_rename_test_vfs_rename),
#if defined(CONFIG_RUST_NAMEI_RENAME) && defined(CONFIG_NAMEI_RENAME_KUNIT_TEST)
	KUNIT_CASE(namei_rename_test_failure_injection),
#endif
	KUNIT_CASE(namei_rename_test_concurrent),
	{}
};

static int namei_rename_test_suite_init(struct kunit_suite *suite)
{
	return register_filesystem(&namei_rename_test_fs_type);
}

static void namei_rename_test_suite_exit(struct kunit_suite *suite)
{
	unregister_filesystem(&namei_rename_test_fs_type);
}

static struct kunit_suite namei_rename_test_suite = {
	.name = "namei_rename",
	.suite_init = namei_rename_test_suite_init,
	.suite_exit = namei_rename_test_suite_exit,
	.test_cases = namei_rename_test_cases,
};

kunit_test_suite(namei_rename_test_suite);

MODULE_DESCRIPTION("KUnit tests for native name rename orchestration");
MODULE_LICENSE("GPL");
