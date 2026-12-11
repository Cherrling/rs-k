// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/dcache-shrink-state-rust.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/namei.h>
#include <linux/path.h>
#include <linux/rcupdate.h>
#include <linux/sched/task.h>
#include <linux/stringhash.h>

#define DCACHE_SHRINK_TEST_TIMEOUT (10 * HZ)
#define DCACHE_SHRINK_TEST_WORKERS 4
#define DCACHE_SHRINK_TEST_LOOKUPS 2048

static atomic_t dcache_shrink_release_count;

struct dcache_shrink_reader {
	struct completion done;
	struct dentry *parent;
	const struct qstr *name;
	atomic_t errors;
	atomic_t lookups;
};

static int dcache_shrink_test_init_fs_context(struct fs_context *fc)
{
	static const struct fs_context_operations ops;

	fc->ops = &ops;
	return 0;
}

static struct file_system_type dcache_shrink_test_fs_type = {
	.name = "dcache_shrink_state_test",
	.init_fs_context = dcache_shrink_test_init_fs_context,
	.kill_sb = kill_anon_super,
	.owner = THIS_MODULE,
};

static int dcache_shrink_test_fill_super(struct super_block *sb,
					 struct fs_context *fc);

static int dcache_shrink_test_get_tree(struct fs_context *fc)
{
	return get_tree_nodev(fc, dcache_shrink_test_fill_super);
}

static int dcache_shrink_test_fill_super(struct super_block *sb,
					 struct fs_context *fc)
{
	static const struct tree_descr empty_root[] = {
		{ "" },
	};

	return simple_fill_super(sb, 0x64736872, empty_root);
}

static const struct fs_context_operations dcache_shrink_test_context_ops = {
	.get_tree = dcache_shrink_test_get_tree,
};

static void dcache_shrink_test_release(struct dentry *dentry)
{
	atomic_inc(&dcache_shrink_release_count);
}

static const struct dentry_operations dcache_shrink_test_ops = {
	.d_release = dcache_shrink_test_release,
};

static int dcache_shrink_test_root(struct path *root)
{
	return kern_path("/", LOOKUP_DIRECTORY, root);
}

static struct qstr dcache_shrink_test_name(const struct dentry *parent,
					   const char *name)
{
	struct qstr qstr;

	qstr.name = name;
	qstr.hash_len = hashlen_string(parent, name);
	return qstr;
}

static struct dentry *dcache_shrink_test_child(struct dentry *parent,
					       const char *name)
{
	struct qstr qstr = dcache_shrink_test_name(parent, name);
	struct dentry *dentry;

	dentry = d_alloc_name(parent, qstr.name);
	if (!dentry)
		return NULL;
	dentry->d_op = &dcache_shrink_test_ops;
	d_add(dentry, NULL);
	return dentry;
}

static struct vfsmount *dcache_shrink_test_mount(void)
{
	struct fs_context *fc;
	struct vfsmount *mnt;

	fc = fs_context_for_mount(&dcache_shrink_test_fs_type, SB_KERNMOUNT);
	if (IS_ERR(fc))
		return ERR_CAST(fc);
	fc->ops = &dcache_shrink_test_context_ops;

	mnt = fc_mount(fc);
	put_fs_context(fc);
	return mnt;
}

static void dcache_shrink_test_parent_collect(struct kunit *test)
{
	struct qstr name;
	struct path root;
	struct dentry *dentry;
	struct dentry *lookup;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	name = dcache_shrink_test_name(root.dentry, "shrink-parent");
	atomic_set(&dcache_shrink_release_count, 0);
	dentry = dcache_shrink_test_child(root.dentry, name.name);
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	dput(dentry);

	shrink_dcache_parent(root.dentry);
	lookup = d_lookup(root.dentry, &name);
	KUNIT_EXPECT_NULL(test, lookup);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dcache_shrink_release_count));
	path_put(&root);
}

static void dcache_shrink_test_parent_busy(struct kunit *test)
{
	struct qstr name;
	struct path root;
	struct dentry *dentry;
	struct dentry *lookup;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	atomic_set(&dcache_shrink_release_count, 0);
	name = dcache_shrink_test_name(root.dentry, "shrink-busy");
	dentry = dcache_shrink_test_child(root.dentry, name.name);
	KUNIT_ASSERT_NOT_NULL(test, dentry);

	shrink_dcache_parent(root.dentry);
	KUNIT_EXPECT_EQ(test, 1, d_count(dentry));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dcache_shrink_release_count));

	lookup = d_lookup(root.dentry, &name);
	KUNIT_ASSERT_PTR_EQ(test, dentry, lookup);
	d_drop(dentry);
	dput(lookup);
	dput(dentry);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dcache_shrink_release_count));
	path_put(&root);
}

static void dcache_shrink_test_persistent(struct kunit *test)
{
	struct path root;
	struct inode *inode;
	struct dentry *dentry;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	inode = new_inode(root.dentry->d_sb);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	inode->i_mode = S_IFREG;
	set_nlink(inode, 1);
	atomic_set(&dcache_shrink_release_count, 0);

	dentry = d_alloc_name(root.dentry, "shrink-persistent");
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	dentry->d_op = &dcache_shrink_test_ops;
	KUNIT_EXPECT_PTR_EQ(test, dentry, d_make_persistent(dentry, inode));
	dput(dentry);

	shrink_dcache_parent(root.dentry);
	KUNIT_EXPECT_EQ(test, 1, d_count(dentry));
	KUNIT_EXPECT_TRUE(test, dentry->d_flags & DCACHE_PERSISTENT);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dcache_shrink_release_count));

	d_make_discardable(dentry);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dcache_shrink_release_count));
	path_put(&root);
}

static void dcache_shrink_test_superblock(struct kunit *test)
{
	struct qstr first_name;
	struct qstr second_name;
	struct path root;
	struct dentry *first;
	struct dentry *second;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	first_name = dcache_shrink_test_name(root.dentry, "shrink-sb-first");
	second_name = dcache_shrink_test_name(root.dentry, "shrink-sb-second");
	atomic_set(&dcache_shrink_release_count, 0);
	first = dcache_shrink_test_child(root.dentry, first_name.name);
	second = dcache_shrink_test_child(root.dentry, second_name.name);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	dput(first);
	dput(second);

	shrink_dcache_sb(root.dentry->d_sb);
	KUNIT_EXPECT_NULL(test, d_lookup(root.dentry, &first_name));
	KUNIT_EXPECT_NULL(test, d_lookup(root.dentry, &second_name));
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&dcache_shrink_release_count));
	path_put(&root);
}

static void dcache_shrink_test_invalidate_negative(struct kunit *test)
{
	struct path root;
	struct dentry *dentry;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	atomic_set(&dcache_shrink_release_count, 0);
	dentry = dcache_shrink_test_child(root.dentry, "invalidate-negative");
	KUNIT_ASSERT_NOT_NULL(test, dentry);

	d_invalidate(dentry);
	KUNIT_EXPECT_TRUE(test, d_unhashed(dentry));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dcache_shrink_release_count));
	dput(dentry);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dcache_shrink_release_count));
	path_put(&root);
}

static void dcache_shrink_test_invalidate_positive(struct kunit *test)
{
	struct path root;
	struct inode *inode;
	struct dentry *dentry;
	struct dentry *child;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	inode = new_inode(root.dentry->d_sb);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	inode->i_mode = S_IFDIR;
	set_nlink(inode, 2);
	atomic_set(&dcache_shrink_release_count, 0);
	dentry = d_alloc_name(root.dentry, "invalidate-positive");
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	dentry->d_op = &dcache_shrink_test_ops;
	d_add(dentry, inode);

	child = dcache_shrink_test_child(dentry, "invalidate-child");
	KUNIT_ASSERT_NOT_NULL(test, child);
	dput(child);

	d_invalidate(dentry);
	KUNIT_EXPECT_TRUE(test, d_unhashed(dentry));
	dput(dentry);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&dcache_shrink_release_count));
	path_put(&root);
}

static void dcache_shrink_test_unmount(struct kunit *test)
{
	struct vfsmount *mnt;
	struct inode *inode;
	struct dentry *dentry;
	struct dentry *persistent;

	mnt = dcache_shrink_test_mount();
	KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(mnt));
	atomic_set(&dcache_shrink_release_count, 0);

	dentry = dcache_shrink_test_child(mnt->mnt_root, "unmount-child");
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	dput(dentry);

	inode = new_inode(mnt->mnt_sb);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	inode->i_mode = S_IFREG;
	set_nlink(inode, 1);
	persistent = d_alloc_name(mnt->mnt_root, "unmount-persistent");
	KUNIT_ASSERT_NOT_NULL(test, persistent);
	persistent->d_op = &dcache_shrink_test_ops;
	KUNIT_EXPECT_PTR_EQ(test, persistent,
			    d_make_persistent(persistent, inode));
	dput(persistent);

	mntput(mnt);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&dcache_shrink_release_count));
}

static int dcache_shrink_test_reader(void *data)
{
	struct dcache_shrink_reader *reader = data;
	int index;

	for (index = 0; index < DCACHE_SHRINK_TEST_LOOKUPS; index++) {
		struct dentry *dentry;

		dentry = d_lookup(reader->parent, reader->name);
		if (dentry)
			dput(dentry);
		atomic_inc(&reader->lookups);
	}
	complete(&reader->done);
	return 0;
}

static void dcache_shrink_test_concurrent(struct kunit *test)
{
	struct dcache_shrink_reader readers[DCACHE_SHRINK_TEST_WORKERS];
	struct task_struct *tasks[DCACHE_SHRINK_TEST_WORKERS];
	struct qstr name;
	struct path root;
	struct dentry *dentry;
	bool timed_out = false;
	int started = 0;
	int index;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	name = dcache_shrink_test_name(root.dentry, "shrink-concurrent");
	atomic_set(&dcache_shrink_release_count, 0);
	dentry = dcache_shrink_test_child(root.dentry, name.name);
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	dput(dentry);

	for (index = 0; index < DCACHE_SHRINK_TEST_WORKERS; index++) {
		init_completion(&readers[index].done);
		readers[index].parent = root.dentry;
		readers[index].name = &name;
		atomic_set(&readers[index].errors, 0);
		atomic_set(&readers[index].lookups, 0);
		tasks[index] = kthread_run(dcache_shrink_test_reader,
					   &readers[index], "dcache-shrink-%d",
					   index);
		if (IS_ERR(tasks[index])) {
			KUNIT_FAIL(test, "failed to start worker %d", index);
			break;
		}
		get_task_struct(tasks[index]);
		started++;
	}

	for (index = 0; index < 64; index++)
		shrink_dcache_parent(root.dentry);

	for (index = 0; index < started; index++) {
		if (!wait_for_completion_timeout(&readers[index].done,
						 DCACHE_SHRINK_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < started; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&readers[index].errors));
		KUNIT_EXPECT_EQ(test, DCACHE_SHRINK_TEST_LOOKUPS,
				atomic_read(&readers[index].lookups));
	}
	KUNIT_EXPECT_EQ(test, DCACHE_SHRINK_TEST_WORKERS, started);
	KUNIT_EXPECT_FALSE(test, timed_out);

	shrink_dcache_parent(root.dentry);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dcache_shrink_release_count));
	path_put(&root);
}

#ifdef CONFIG_RUST_DCACHE_SHRINK_STATE
static void dcache_shrink_test_failure(struct kunit *test)
{
	struct qstr name;
	struct path root;
	struct dentry *dentry;
	struct dentry *lookup;
	u32 stage;
	u32 stage_count;

	KUNIT_ASSERT_EQ(test, 0, dcache_shrink_test_root(&root));
	name = dcache_shrink_test_name(root.dentry, "shrink-failure");
	rust_dcache_shrink_test_reset();
	atomic_set(&dcache_shrink_release_count, 0);
	dentry = dcache_shrink_test_child(root.dentry, name.name);
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	dput(dentry);

	stage = RUST_DCACHE_SHRINK_STAGE_SB_ENTRY;
	rust_dcache_shrink_test_fail_next(stage);
	shrink_dcache_sb(root.dentry->d_sb);
	lookup = d_lookup(root.dentry, &name);
	KUNIT_ASSERT_NOT_NULL(test, lookup);
	dput(lookup);
	KUNIT_EXPECT_EQ(test, 1, rust_dcache_shrink_test_failure_count());
	stage_count = rust_dcache_shrink_test_count(stage);
	KUNIT_EXPECT_EQ(test, 1, stage_count);

	shrink_dcache_sb(root.dentry->d_sb);
	KUNIT_EXPECT_NULL(test, d_lookup(root.dentry, &name));
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dcache_shrink_release_count));
	KUNIT_EXPECT_EQ(test, 1, rust_dcache_shrink_test_failure_count());
	path_put(&root);
}
#endif

static struct kunit_case dcache_shrink_test_cases[] = {
	KUNIT_CASE(dcache_shrink_test_parent_collect),
	KUNIT_CASE(dcache_shrink_test_parent_busy),
	KUNIT_CASE(dcache_shrink_test_persistent),
	KUNIT_CASE(dcache_shrink_test_superblock),
	KUNIT_CASE(dcache_shrink_test_invalidate_negative),
	KUNIT_CASE(dcache_shrink_test_invalidate_positive),
	KUNIT_CASE(dcache_shrink_test_unmount),
	KUNIT_CASE(dcache_shrink_test_concurrent),
#ifdef CONFIG_RUST_DCACHE_SHRINK_STATE
	KUNIT_CASE(dcache_shrink_test_failure),
#endif
	{}
};

static struct kunit_suite dcache_shrink_test_suite = {
	.name = "dcache_shrink_state",
	.test_cases = dcache_shrink_test_cases,
};

kunit_test_suite(dcache_shrink_test_suite);

MODULE_DESCRIPTION("KUnit tests for dcache shrink state");
MODULE_LICENSE("GPL");
