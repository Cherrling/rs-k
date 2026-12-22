// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/dcache.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/inode-rust.h>
#include <linux/inode-shrink-state-rust.h>
#include <linux/kthread.h>
#include <linux/list_lru.h>
#include <linux/mm.h>
#include <linux/module.h>
#include <linux/rcupdate.h>
#include <linux/sched.h>
#include <linux/sched/task.h>
#include <linux/shrinker.h>
#include <linux/workqueue.h>

#define INODE_SHRINK_TEST_TIMEOUT (30 * HZ)
#define INODE_SHRINK_TEST_WORKERS 4
#define INODE_SHRINK_TEST_ITERATIONS 256

#define INODE_SHRINK_COUNTER_CACHED_OBJECTS 0

static atomic_t inode_shrink_cached_objects;
static atomic_t inode_shrink_free_result;
static atomic_t inode_shrink_nr_calls;
static atomic_t inode_shrink_free_calls;
static atomic_t inode_shrink_free_seen_nr;
static atomic_t inode_shrink_evict_calls;
static atomic_t inode_shrink_prune_calls;
static atomic_t inode_shrink_sequence;

struct inode_shrink_worker {
	struct completion done;
	struct super_block *sb;
	atomic_t errors;
	atomic_t iterations;
};

static void inode_shrink_test_reset_counters(void)
{
	atomic_set(&inode_shrink_cached_objects, 0);
	atomic_set(&inode_shrink_free_result, 0);
	atomic_set(&inode_shrink_nr_calls, 0);
	atomic_set(&inode_shrink_free_calls, 0);
	atomic_set(&inode_shrink_free_seen_nr, 0);
	atomic_set(&inode_shrink_evict_calls, 0);
	atomic_set(&inode_shrink_prune_calls, 0);
	atomic_set(&inode_shrink_sequence, 0);
}

static long inode_shrink_nr_cached(struct super_block *sb,
				   struct shrink_control *sc)
{
	atomic_inc(&inode_shrink_nr_calls);
	return atomic_read(&inode_shrink_cached_objects);
}

static long inode_shrink_free_cached(struct super_block *sb,
				     struct shrink_control *sc)
{
	atomic_inc(&inode_shrink_free_calls);
	atomic_inc(&inode_shrink_sequence);
	atomic_set(&inode_shrink_free_seen_nr, sc->nr_to_scan);
	return atomic_read(&inode_shrink_free_result);
}

static void inode_shrink_evict_inode(struct inode *inode)
{
	atomic_inc(&inode_shrink_evict_calls);
	atomic_inc(&inode_shrink_sequence);
	truncate_inode_pages_final(&inode->i_data);
	clear_inode(inode);
}

static const struct super_operations inode_shrink_super_ops = {
	.nr_cached_objects = inode_shrink_nr_cached,
	.free_cached_objects = inode_shrink_free_cached,
	.evict_inode = inode_shrink_evict_inode,
};

static void inode_shrink_test_dentry_prune(struct dentry *dentry)
{
	atomic_inc(&inode_shrink_prune_calls);
	atomic_inc(&inode_shrink_sequence);
}

static const struct dentry_operations inode_shrink_dentry_ops = {
	.d_prune = inode_shrink_test_dentry_prune,
};

static int inode_shrink_test_init_fs_context(struct fs_context *fc)
{
	static const struct fs_context_operations ops;

	fc->ops = &ops;
	return 0;
}

static struct file_system_type inode_shrink_test_fs_type = {
	.name = "inode_shrink_state_test",
	.init_fs_context = inode_shrink_test_init_fs_context,
	.kill_sb = kill_anon_super,
	.owner = THIS_MODULE,
};

static int inode_shrink_test_set(struct super_block *sb, struct fs_context *fc)
{
	int ret = set_anon_super_fc(sb, fc);

	if (!ret)
		sb->s_op = &inode_shrink_super_ops;
	return ret;
}

static void inode_shrink_test_mark_born(struct super_block *sb)
{
	unsigned long flags;

	sb->s_flags |= SB_ACTIVE;
	flags = READ_ONCE(sb->s_flags) | SB_BORN;
	smp_store_release(&sb->s_flags, flags); /* Publish the state. */
	smp_mb(); /* Order publication before the waitvar wake-up. */
	wake_up_var(&sb->s_flags);
}

static void inode_shrink_test_drain(void)
{
	rcu_barrier();
	flush_workqueue(system_wq);
}

static struct super_block *inode_shrink_test_create(struct kunit *test,
						    bool born, bool unlock)
{
	struct fs_context *fc;
	struct super_block *sb;

	fc = fs_context_for_mount(&inode_shrink_test_fs_type, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	sb = sget_fc(fc, NULL, inode_shrink_test_set);
	KUNIT_ASSERT_FALSE(test, IS_ERR(sb));
	put_fs_context(fc);

	sb->s_root = d_make_root(new_inode(sb));
	if (!sb->s_root) {
		KUNIT_FAIL(test, "failed to create superblock root");
		deactivate_locked_super(sb);
		return NULL;
	}

	if (born)
		inode_shrink_test_mark_born(sb);
	if (unlock) {
		KUNIT_ASSERT_TRUE(test, born);
		up_write(&sb->s_umount);
	}
	inode_shrink_test_reset_counters();
	return sb;
}

static void inode_shrink_test_release_locked(struct super_block *sb)
{
	deactivate_locked_super(sb);
	inode_shrink_test_drain();
}

static void inode_shrink_test_release(struct super_block *sb)
{
	deactivate_super(sb);
	inode_shrink_test_drain();
}

static struct inode *inode_shrink_test_lru_inode(struct super_block *sb)
{
	struct inode *inode = new_inode(sb);

	if (!inode)
		return NULL;

	spin_lock(&inode->i_lock);
	atomic_set(&inode->i_count, 0);
	inode_lru_list_add(inode);
	spin_unlock(&inode->i_lock);
	return inode;
}

static struct inode *inode_shrink_test_zero_inode(struct super_block *sb)
{
	struct inode *inode = new_inode(sb);

	if (inode)
		atomic_set(&inode->i_count, 0);
	return inode;
}

static void inode_shrink_test_rescue(struct inode *inode,
				     enum inode_state_flags_enum flags)
{
	spin_lock(&inode->i_lock);
	if (flags)
		inode_state_clear(inode, flags);
	atomic_set(&inode->i_count, 1);
	spin_unlock(&inode->i_lock);
	iput(inode);
}

static void inode_shrink_test_child_dentry(struct kunit *test,
					   struct dentry *root)
{
	struct dentry *dentry;

	dentry = d_alloc_name(root, "inode-shrink-child");
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	dentry->d_op = &inode_shrink_dentry_ops;
	dentry->d_flags |= DCACHE_OP_PRUNE;
	d_add(dentry, NULL);
	dput(dentry);
}

static void inode_shrink_test_count_unborn(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 4,
	};
	struct super_block *sb = inode_shrink_test_create(test, false, false);

	KUNIT_ASSERT_NOT_NULL(test, sb);
	KUNIT_EXPECT_EQ(test, 0UL,
			sb->s_shrink->count_objects(sb->s_shrink, &sc));
	inode_shrink_test_release_locked(sb);
}

static void inode_shrink_test_count_cached(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 16,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, true);
	struct inode *first;
	struct inode *second;
	unsigned long expected;

	KUNIT_ASSERT_NOT_NULL(test, sb);
	first = inode_shrink_test_lru_inode(sb);
	second = inode_shrink_test_lru_inode(sb);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	atomic_set(&inode_shrink_cached_objects, 3);
	expected = vfs_pressure_ratio(5);

	KUNIT_EXPECT_EQ(test, expected,
			sb->s_shrink->count_objects(sb->s_shrink, &sc));
	inode_shrink_test_release(sb);
}

static void inode_shrink_test_scan_stop_gfp(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_ATOMIC,
		.nr_to_scan = 4,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, true);

	KUNIT_ASSERT_NOT_NULL(test, sb);
	atomic_set(&inode_shrink_cached_objects, 3);
	KUNIT_EXPECT_EQ(test, SHRINK_STOP,
			sb->s_shrink->scan_objects(sb->s_shrink, &sc));
	KUNIT_EXPECT_EQ(test, 4UL, sc.nr_to_scan);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&inode_shrink_nr_calls));
	inode_shrink_test_release(sb);
}

static void inode_shrink_test_scan_stop_lock(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 4,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, false);

	KUNIT_ASSERT_NOT_NULL(test, sb);
	atomic_set(&inode_shrink_cached_objects, 3);
	KUNIT_EXPECT_EQ(test, SHRINK_STOP,
			sb->s_shrink->scan_objects(sb->s_shrink, &sc));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&inode_shrink_nr_calls));
	inode_shrink_test_release_locked(sb);
}

static void inode_shrink_test_scan_caches(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 8,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, true);
	struct inode *inode;
	unsigned long freed;

	KUNIT_ASSERT_NOT_NULL(test, sb);
	inode = inode_shrink_test_lru_inode(sb);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	inode_shrink_test_child_dentry(test, sb->s_root);
	inode_shrink_test_reset_counters();

	freed = sb->s_shrink->scan_objects(sb->s_shrink, &sc);
	KUNIT_EXPECT_EQ(test, 2UL, freed);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_prune_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_evict_calls));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&inode_shrink_sequence));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&inode_shrink_free_calls));
	inode_shrink_test_release(sb);
}

static void inode_shrink_test_scan_fs_objects(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 16,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, true);

	KUNIT_ASSERT_NOT_NULL(test, sb);
	atomic_set(&inode_shrink_cached_objects, 4);
	atomic_set(&inode_shrink_free_result, 3);

	KUNIT_EXPECT_EQ(test, 3UL,
			sb->s_shrink->scan_objects(sb->s_shrink, &sc));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_nr_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_free_calls));
	KUNIT_EXPECT_EQ(test, 17, atomic_read(&inode_shrink_free_seen_nr));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_sequence));
	inode_shrink_test_release(sb);
}

static void inode_shrink_test_evict_filters(struct kunit *test)
{
	struct super_block *sb = inode_shrink_test_create(test, true, true);
	struct inode *eligible;
	struct inode *held;
	struct inode *new;
	struct inode *freeing;
	struct inode *will_free;

	KUNIT_ASSERT_NOT_NULL(test, sb);
	eligible = inode_shrink_test_zero_inode(sb);
	held = new_inode(sb);
	new = inode_shrink_test_zero_inode(sb);
	freeing = inode_shrink_test_zero_inode(sb);
	will_free = inode_shrink_test_zero_inode(sb);
	KUNIT_ASSERT_NOT_NULL(test, eligible);
	KUNIT_ASSERT_NOT_NULL(test, held);
	KUNIT_ASSERT_NOT_NULL(test, new);
	KUNIT_ASSERT_NOT_NULL(test, freeing);
	KUNIT_ASSERT_NOT_NULL(test, will_free);

	spin_lock(&new->i_lock);
	inode_state_set(new, I_NEW);
	spin_unlock(&new->i_lock);
	spin_lock(&freeing->i_lock);
	inode_state_set(freeing, I_FREEING);
	spin_unlock(&freeing->i_lock);
	spin_lock(&will_free->i_lock);
	inode_state_set(will_free, I_WILL_FREE);
	spin_unlock(&will_free->i_lock);

	sb->s_flags &= ~SB_ACTIVE;
	evict_inodes(sb);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_evict_calls));

	inode_shrink_test_rescue(held, 0);
	inode_shrink_test_rescue(new, I_NEW);
	inode_shrink_test_rescue(freeing, I_FREEING);
	inode_shrink_test_rescue(will_free, I_WILL_FREE);
	inode_shrink_test_release(sb);
}

static void inode_shrink_test_evict_resched(struct kunit *test)
{
	struct super_block *sb = inode_shrink_test_create(test, true, true);
	struct inode *first;
	struct inode *second;

	KUNIT_ASSERT_NOT_NULL(test, sb);
	first = inode_shrink_test_zero_inode(sb);
	second = inode_shrink_test_zero_inode(sb);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	sb->s_flags &= ~SB_ACTIVE;
	set_tsk_need_resched(current);
	evict_inodes(sb);
	clear_tsk_need_resched(current);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&inode_shrink_evict_calls));
	inode_shrink_test_release(sb);
}

static int inode_shrink_worker(void *data)
{
	struct inode_shrink_worker *worker = data;
	int index;

	for (index = 0; index < INODE_SHRINK_TEST_ITERATIONS; index++) {
		struct shrink_control sc = {
			.gfp_mask = GFP_KERNEL,
			.nr_to_scan = 1,
		};
		struct inode *inode;

		inode = inode_shrink_test_lru_inode(worker->sb);
		if (!inode) {
			atomic_inc(&worker->errors);
			break;
		}
		worker->sb->s_shrink->count_objects(worker->sb->s_shrink, &sc);
		worker->sb->s_shrink->scan_objects(worker->sb->s_shrink, &sc);
		atomic_inc(&worker->iterations);
		cond_resched();
	}
	complete(&worker->done);
	return 0;
}

static void inode_shrink_test_concurrent(struct kunit *test)
{
	struct inode_shrink_worker workers[INODE_SHRINK_TEST_WORKERS];
	struct task_struct *tasks[INODE_SHRINK_TEST_WORKERS];
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 4096,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, true);
	bool timed_out = false;
	int started = 0;
	int index;

	KUNIT_ASSERT_NOT_NULL(test, sb);
	for (index = 0; index < INODE_SHRINK_TEST_WORKERS; index++) {
		init_completion(&workers[index].done);
		workers[index].sb = sb;
		atomic_set(&workers[index].errors, 0);
		atomic_set(&workers[index].iterations, 0);
		tasks[index] = kthread_run(inode_shrink_worker, &workers[index],
					   "inode-shrink-%d", index);
		if (IS_ERR(tasks[index])) {
			KUNIT_FAIL(test, "failed to start worker %d", index);
			break;
		}
		get_task_struct(tasks[index]);
		started++;
	}

	for (index = 0; index < started; index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 INODE_SHRINK_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < started; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		KUNIT_EXPECT_EQ(test, INODE_SHRINK_TEST_ITERATIONS,
				atomic_read(&workers[index].iterations));
	}
	KUNIT_EXPECT_EQ(test, INODE_SHRINK_TEST_WORKERS, started);
	KUNIT_EXPECT_FALSE(test, timed_out);

	for (index = 0; index < INODE_SHRINK_TEST_WORKERS; index++)
		sb->s_shrink->scan_objects(sb->s_shrink, &sc);
	rcu_barrier();
	KUNIT_EXPECT_EQ(test, 0UL, list_lru_count(&sb->s_inode_lru));
	KUNIT_EXPECT_EQ(
		test, INODE_SHRINK_TEST_WORKERS * INODE_SHRINK_TEST_ITERATIONS,
		atomic_read(&inode_shrink_evict_calls));
	inode_shrink_test_release(sb);
}

#ifdef CONFIG_RUST_INODE_SHRINK_STATE
static unsigned int inode_shrink_test_count(unsigned int entry,
					    unsigned int stage)
{
	return rust_inode_shrink_test_count(entry, stage);
}

static void inode_shrink_test_expect_stages(struct kunit *test,
					    unsigned int entry,
					    unsigned int entry_count,
					    unsigned int progress_count,
					    unsigned int rollback_count,
					    unsigned int complete_count)
{
	KUNIT_EXPECT_EQ(test, entry_count,
			inode_shrink_test_count(
				entry, RUST_INODE_SHRINK_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, progress_count,
			inode_shrink_test_count(
				entry, RUST_INODE_SHRINK_TEST_STAGE_PROGRESS));
	KUNIT_EXPECT_EQ(test, rollback_count,
			inode_shrink_test_count(
				entry, RUST_INODE_SHRINK_TEST_STAGE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, complete_count,
			inode_shrink_test_count(
				entry, RUST_INODE_SHRINK_TEST_STAGE_COMPLETE));
}

static void inode_shrink_test_direct_entries(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 8,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, true);

	KUNIT_ASSERT_NOT_NULL(test, sb);
	atomic_set(&inode_shrink_cached_objects, 1);
	rust_inode_shrink_test_reset();
	rust_inode_shrink_test_capture(true);

	KUNIT_EXPECT_EQ(test, vfs_pressure_ratio(1),
			super_cache_count(sb->s_shrink, &sc));
	KUNIT_EXPECT_EQ(test, 0UL, super_cache_scan(sb->s_shrink, &sc));
	evict_inodes(sb);

	inode_shrink_test_expect_stages(
		test, RUST_INODE_SHRINK_TEST_ENTRY_CACHE_COUNT, 1, 1, 0, 1);
	inode_shrink_test_expect_stages(
		test, RUST_INODE_SHRINK_TEST_ENTRY_CACHE_SCAN, 1, 1, 0, 1);
	inode_shrink_test_expect_stages(
		test, RUST_INODE_SHRINK_TEST_ENTRY_EVICT_INODES, 1, 1, 0, 1);
	KUNIT_EXPECT_EQ(test, 0, rust_inode_shrink_test_failure_count());
	rust_inode_shrink_test_capture(false);
	inode_shrink_test_release(sb);
}

static void inode_shrink_test_failure_matrix(struct kunit *test)
{
	const unsigned int stages[] = {
		RUST_INODE_SHRINK_TEST_STAGE_ENTRY,
		RUST_INODE_SHRINK_TEST_STAGE_PROGRESS,
	};
	unsigned int entry;
	unsigned int stage_index;

	for (entry = RUST_INODE_SHRINK_TEST_ENTRY_CACHE_COUNT;
	     entry <= RUST_INODE_SHRINK_TEST_ENTRY_COUNT; entry++) {
		for (stage_index = 0; stage_index < ARRAY_SIZE(stages);
		     stage_index++) {
			struct shrink_control sc = {
				.gfp_mask = GFP_KERNEL,
				.nr_to_scan = 8,
			};
			struct super_block *sb = NULL;
			struct inode *inode = NULL;
			unsigned int stage = stages[stage_index];
			unsigned long result = 0;
			unsigned int progress_count =
				stage == RUST_INODE_SHRINK_TEST_STAGE_PROGRESS;

			rust_inode_shrink_test_reset();
			rust_inode_shrink_test_capture(true);
			inode_shrink_test_reset_counters();
			rust_inode_shrink_test_fail_next(entry, stage);

			if (entry == RUST_INODE_SHRINK_TEST_ENTRY_CACHE_COUNT) {
				if (stage ==
				    RUST_INODE_SHRINK_TEST_STAGE_PROGRESS) {
					sb = inode_shrink_test_create(
						test, true, true);
					KUNIT_ASSERT_NOT_NULL(test, sb);
					atomic_set(&inode_shrink_cached_objects,
						   3);
					result = super_cache_count(sb->s_shrink,
								   &sc);
				} else {
					result = super_cache_count(NULL, NULL);
				}
				KUNIT_EXPECT_EQ(test, 0UL, result);
			} else if (entry ==
				   RUST_INODE_SHRINK_TEST_ENTRY_CACHE_SCAN) {
				if (stage ==
				    RUST_INODE_SHRINK_TEST_STAGE_PROGRESS) {
					sb = inode_shrink_test_create(
						test, true, true);
					KUNIT_ASSERT_NOT_NULL(test, sb);
					atomic_set(&inode_shrink_cached_objects,
						   3);
					result = super_cache_scan(sb->s_shrink,
								  &sc);
				} else {
					result = super_cache_scan(NULL, NULL);
				}
				KUNIT_EXPECT_EQ(test, SHRINK_STOP, result);
				KUNIT_EXPECT_EQ(
					test, 0,
					atomic_read(&inode_shrink_nr_calls));
				KUNIT_EXPECT_EQ(
					test, 0,
					atomic_read(&inode_shrink_free_calls));
			} else {
				if (stage ==
				    RUST_INODE_SHRINK_TEST_STAGE_PROGRESS) {
					sb = inode_shrink_test_create(
						test, true, true);
					KUNIT_ASSERT_NOT_NULL(test, sb);
					inode = inode_shrink_test_zero_inode(
						sb);
					KUNIT_ASSERT_NOT_NULL(test, inode);
					sb->s_flags &= ~SB_ACTIVE;
					evict_inodes(sb);
				} else {
					evict_inodes(NULL);
				}
				KUNIT_EXPECT_EQ(
					test, 0,
					atomic_read(&inode_shrink_evict_calls));
				if (inode)
					inode_shrink_test_rescue(inode, 0);
			}

			inode_shrink_test_expect_stages(test, entry, 1,
							progress_count, 1, 0);
			KUNIT_EXPECT_EQ(test, 1,
					rust_inode_shrink_test_failure_count());
			rust_inode_shrink_test_capture(false);
			if (sb)
				inode_shrink_test_release(sb);
		}
	}
}

static void inode_shrink_test_stage_order(struct kunit *test)
{
	struct shrink_control sc = {
		.gfp_mask = GFP_KERNEL,
		.nr_to_scan = 8,
	};
	struct super_block *sb = inode_shrink_test_create(test, true, true);
	struct inode *inode;

	KUNIT_ASSERT_NOT_NULL(test, sb);
	inode = inode_shrink_test_lru_inode(sb);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	inode_shrink_test_child_dentry(test, sb->s_root);
	inode_shrink_test_reset_counters();
	rust_inode_shrink_test_reset();
	rust_inode_shrink_test_capture(true);

	KUNIT_EXPECT_EQ(test, 2UL, super_cache_scan(sb->s_shrink, &sc));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_prune_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&inode_shrink_evict_calls));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&inode_shrink_sequence));
	inode_shrink_test_expect_stages(
		test, RUST_INODE_SHRINK_TEST_ENTRY_CACHE_SCAN, 1, 1, 0, 1);
	KUNIT_EXPECT_EQ(test, 0, rust_inode_shrink_test_failure_count());
	rust_inode_shrink_test_capture(false);
	inode_shrink_test_release(sb);
}
#endif

static struct kunit_case inode_shrink_state_test_cases[] = {
	KUNIT_CASE(inode_shrink_test_count_unborn),
	KUNIT_CASE(inode_shrink_test_count_cached),
	KUNIT_CASE(inode_shrink_test_scan_stop_gfp),
	KUNIT_CASE(inode_shrink_test_scan_stop_lock),
	KUNIT_CASE(inode_shrink_test_scan_caches),
	KUNIT_CASE(inode_shrink_test_scan_fs_objects),
	KUNIT_CASE(inode_shrink_test_evict_filters),
	KUNIT_CASE(inode_shrink_test_evict_resched),
	KUNIT_CASE(inode_shrink_test_concurrent),
#ifdef CONFIG_RUST_INODE_SHRINK_STATE
	KUNIT_CASE(inode_shrink_test_direct_entries),
	KUNIT_CASE(inode_shrink_test_failure_matrix),
	KUNIT_CASE(inode_shrink_test_stage_order),
#endif
	{}
};

static struct kunit_suite inode_shrink_state_test_suite = {
	.name = "inode_shrink_state",
	.test_cases = inode_shrink_state_test_cases,
};

kunit_test_suite(inode_shrink_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for inode cache shrink state");
