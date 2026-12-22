// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/fs.h>
#include <linux/fs_context.h>
#include <linux/kthread.h>
#include <linux/module.h>
#include <linux/rcupdate.h>
#include <linux/sched/task.h>
#include <linux/superblock-sync-state-rust.h>
#include <linux/syscalls.h>
#include <linux/wait.h>
#include <linux/workqueue.h>

#define SUPER_SYNC_WORKERS 4
#define SUPER_SYNC_REPEATS 64
#define SUPER_SYNC_TIMEOUT (30 * HZ)

static atomic_t super_sync_fs_calls;
static atomic_t super_sync_fail_nowait;

struct super_sync_target {
	struct super_block *target;
	atomic_t visits;
};

struct super_sync_worker {
	struct completion ready;
	struct completion go;
	struct completion done;
	struct file_system_type *type;
	atomic_t visits;
	int loops;
	int errors;
};

static int super_sync_test_sync_fs(struct super_block *sb, int wait)
{
	atomic_inc(&super_sync_fs_calls);
	if (!wait && atomic_read(&super_sync_fail_nowait))
		return -EIO;
	return 0;
}

static const struct super_operations super_sync_test_ops = {
	.sync_fs = super_sync_test_sync_fs,
};

static int super_sync_test_init_fs_context(struct fs_context *fc)
{
	static const struct fs_context_operations ops;

	fc->ops = &ops;
	return 0;
}

static struct file_system_type super_sync_test_fs_type = {
	.name = "superblock_sync_test",
	.init_fs_context = super_sync_test_init_fs_context,
	.kill_sb = kill_anon_super,
	.owner = THIS_MODULE,
};

static int super_sync_test_set(struct super_block *sb, struct fs_context *fc)
{
	int ret = set_anon_super_fc(sb, fc);

	if (!ret)
		sb->s_op = &super_sync_test_ops;
	return ret;
}

static void super_sync_test_mark_born(struct super_block *sb)
{
	unsigned long flags = READ_ONCE(sb->s_flags) | SB_BORN;

	smp_store_release(&sb->s_flags, flags); /* Publish the state. */
	smp_mb(); /* Order publication before the waitvar wake-up. */
	wake_up_var(&sb->s_flags);
}

static void super_sync_test_drain(void)
{
	rcu_barrier();
	flush_workqueue(system_wq);
}

static struct super_block *super_sync_test_create(struct kunit *test)
{
	struct fs_context *fc;
	struct super_block *sb;

	fc = fs_context_for_mount(&super_sync_test_fs_type, 0);
	KUNIT_ASSERT_FALSE(test, IS_ERR(fc));
	sb = sget_fc(fc, NULL, super_sync_test_set);
	KUNIT_ASSERT_FALSE(test, IS_ERR(sb));
	put_fs_context(fc);
	atomic_set(&super_sync_fs_calls, 0);
	atomic_set(&super_sync_fail_nowait, 0);
	return sb;
}

static void super_sync_test_release_locked(struct super_block *sb)
{
	deactivate_locked_super(sb);
	super_sync_test_drain();
}

static void super_sync_test_release(struct super_block *sb)
{
	deactivate_super(sb);
	super_sync_test_drain();
}

static void super_sync_count_target(struct super_block *sb, void *arg)
{
	struct super_sync_target *target = arg;

	if (sb == target->target)
		atomic_inc(&target->visits);
}

static void super_sync_count_all(struct super_block *sb, void *arg)
{
	atomic_t *visits = arg;

	atomic_inc(visits);
}

static void super_sync_test_rdonly(struct kunit *test)
{
	struct super_block *sb = super_sync_test_create(test);

	sb->s_flags |= SB_RDONLY;
	KUNIT_EXPECT_EQ(test, 0, sync_filesystem(sb));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&super_sync_fs_calls));
	super_sync_test_release_locked(sb);
}

static void super_sync_test_full(struct kunit *test)
{
	struct super_block *sb = super_sync_test_create(test);

	KUNIT_EXPECT_EQ(test, 0, sync_filesystem(sb));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&super_sync_fs_calls));
	super_sync_test_release_locked(sb);
}

static void super_sync_test_callback_error(struct kunit *test)
{
	struct super_block *sb = super_sync_test_create(test);

	atomic_set(&super_sync_fail_nowait, 1);
	KUNIT_EXPECT_EQ(test, -EIO, sync_filesystem(sb));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&super_sync_fs_calls));
	atomic_set(&super_sync_fail_nowait, 0);
	super_sync_test_release_locked(sb);
}

static void super_sync_test_iterate_global(struct kunit *test)
{
	struct super_sync_target target;
	struct super_block *sb = super_sync_test_create(test);

	target.target = sb;
	atomic_set(&target.visits, 0);
	super_sync_test_mark_born(sb);
	up_write(&sb->s_umount);
	iterate_supers(super_sync_count_target, &target);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&target.visits));
	super_sync_test_release(sb);
}

static void super_sync_test_iterate_type(struct kunit *test)
{
	struct super_sync_target target;
	struct super_block *sb = super_sync_test_create(test);

	target.target = sb;
	atomic_set(&target.visits, 0);
	super_sync_test_mark_born(sb);
	up_write(&sb->s_umount);
	iterate_supers_type(&super_sync_test_fs_type, super_sync_count_target,
			    &target);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&target.visits));
	super_sync_test_release(sb);
}

static void super_sync_test_ksys_sync(struct kunit *test)
{
	ksys_sync();
	super_sync_test_drain();
}

static void super_sync_test_emergency_sync(struct kunit *test)
{
	emergency_sync();
	super_sync_test_drain();
}

static void super_sync_test_repeat(struct kunit *test)
{
	struct super_block *sb = super_sync_test_create(test);
	int round;

	sb->s_flags |= SB_RDONLY;
	for (round = 0; round < SUPER_SYNC_REPEATS; round++)
		KUNIT_EXPECT_EQ(test, 0, sync_filesystem(sb));
	super_sync_test_release_locked(sb);
}

static int super_sync_worker(void *data)
{
	struct super_sync_worker *worker = data;
	int round;

	complete(&worker->ready);
	wait_for_completion(&worker->go);

	for (round = 0; round < SUPER_SYNC_REPEATS; round++) {
		iterate_supers_type(worker->type, super_sync_count_all,
				    &worker->visits);
		worker->loops++;
		cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		cond_resched();
	return 0;
}

static void super_sync_test_concurrent(struct kunit *test)
{
	struct super_sync_worker *workers;
	struct task_struct *tasks[SUPER_SYNC_WORKERS] = {};
	struct super_block *sb = super_sync_test_create(test);
	unsigned long timeout;
	int started = 0;
	int i;
	int visits = 0;

	workers = kunit_kcalloc(test, SUPER_SYNC_WORKERS, sizeof(*workers),
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	super_sync_test_mark_born(sb);
	up_write(&sb->s_umount);

	for (i = 0; i < SUPER_SYNC_WORKERS; i++) {
		workers[i].type = &super_sync_test_fs_type;
		atomic_set(&workers[i].visits, 0);
		init_completion(&workers[i].ready);
		init_completion(&workers[i].go);
		init_completion(&workers[i].done);
		tasks[i] = kthread_run(super_sync_worker, &workers[i],
				       "super-sync-%d", i);
		if (IS_ERR_OR_NULL(tasks[i])) {
			tasks[i] = NULL;
			break;
		}
		started++;
	}

	KUNIT_EXPECT_EQ(test, SUPER_SYNC_WORKERS, started);
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].ready,
						      SUPER_SYNC_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
		complete(&workers[i].go);
	}
	for (i = 0; i < started; i++) {
		timeout = wait_for_completion_timeout(&workers[i].done,
						      SUPER_SYNC_TIMEOUT);
		KUNIT_EXPECT_NE(test, 0UL, timeout);
	}
	for (i = 0; i < started; i++) {
		kthread_stop(tasks[i]);
		KUNIT_EXPECT_EQ(test, 0, workers[i].errors);
		KUNIT_EXPECT_EQ(test, SUPER_SYNC_REPEATS, workers[i].loops);
		KUNIT_EXPECT_EQ(test, SUPER_SYNC_REPEATS,
				atomic_read(&workers[i].visits));
		visits += atomic_read(&workers[i].visits);
	}
	KUNIT_EXPECT_EQ(test, SUPER_SYNC_WORKERS * SUPER_SYNC_REPEATS, visits);
	super_sync_test_release(sb);
}

#ifdef CONFIG_RUST_SUPERBLOCK_SYNC_STATE
static void super_sync_test_direct_entries(struct kunit *test)
{
	struct super_sync_target target;
	struct super_block *sb = super_sync_test_create(test);
	u32 entry;

	target.target = sb;
	atomic_set(&target.visits, 0);
	sb->s_flags |= SB_RDONLY;

	rust_super_sync_test_reset();
	rust_super_sync_test_scope(true);
	rust_super_sync_test_capture(true);
	KUNIT_EXPECT_EQ(test, 0, sync_filesystem(sb));

	super_sync_test_mark_born(sb);
	up_write(&sb->s_umount);
	iterate_supers(super_sync_count_target, &target);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&target.visits));
	iterate_supers_type(&super_sync_test_fs_type, super_sync_count_target,
			    &target);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&target.visits));
	ksys_sync();
	emergency_sync();
	flush_workqueue(system_wq);

	for (entry = RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM;
	     entry <= RUST_SUPERBLOCK_SYNC_TEST_ENTRY_COUNT; entry++) {
		KUNIT_EXPECT_EQ(test, 1,
				rust_super_sync_test_count(
					entry,
					RUST_SUPERBLOCK_SYNC_TEST_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(
			test, 1,
			rust_super_sync_test_count(
				entry,
				RUST_SUPERBLOCK_SYNC_TEST_STAGE_PROGRESS));
		KUNIT_EXPECT_EQ(
			test, 0,
			rust_super_sync_test_count(
				entry,
				RUST_SUPERBLOCK_SYNC_TEST_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(
			test, 1,
			rust_super_sync_test_count(
				entry,
				RUST_SUPERBLOCK_SYNC_TEST_STAGE_COMPLETE));
	}
	KUNIT_EXPECT_EQ(test, 0, rust_super_sync_test_failure_count());

	rust_super_sync_test_capture(false);
	rust_super_sync_test_reset();
	super_sync_test_release(sb);
}

static void super_sync_test_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;

	rust_super_sync_test_scope(true);
	for (entry = RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM;
	     entry <= RUST_SUPERBLOCK_SYNC_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_SUPERBLOCK_SYNC_TEST_STAGE_ENTRY;
		     stage <= RUST_SUPERBLOCK_SYNC_TEST_STAGE_PROGRESS;
		     stage++) {
			atomic_t visits = ATOMIC_INIT(0);

			rust_super_sync_test_reset();
			rust_super_sync_test_scope(true);
			rust_super_sync_test_capture(true);
			rust_super_sync_test_fail_next(entry, stage);

			switch (entry) {
			case RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM:
				KUNIT_EXPECT_EQ(test, -EIO,
						sync_filesystem(NULL));
				break;
			case RUST_SUPERBLOCK_SYNC_TEST_ENTRY_ITERATE_SUPERS:
				iterate_supers(super_sync_count_all, &visits);
				KUNIT_EXPECT_EQ(test, 0, atomic_read(&visits));
				break;
			case RUST_SUPERBLOCK_SYNC_TEST_ENTRY_ITERATE_SUPERS_TYPE:
				iterate_supers_type(NULL, super_sync_count_all,
						    &visits);
				KUNIT_EXPECT_EQ(test, 0, atomic_read(&visits));
				break;
			case RUST_SUPERBLOCK_SYNC_TEST_ENTRY_KSYS_SYNC:
				ksys_sync();
				break;
			case RUST_SUPERBLOCK_SYNC_TEST_ENTRY_EMERGENCY_SYNC:
				emergency_sync();
				break;
			}

			KUNIT_EXPECT_EQ(test, 1,
					rust_super_sync_test_failure_count());
			KUNIT_EXPECT_EQ(
				test, 1,
				rust_super_sync_test_count(
					entry,
					RUST_SUPERBLOCK_SYNC_TEST_STAGE_ENTRY));
			KUNIT_EXPECT_EQ(
				test,
				stage ==
					RUST_SUPERBLOCK_SYNC_TEST_STAGE_PROGRESS,
				rust_super_sync_test_count(
					entry,
					RUST_SUPERBLOCK_SYNC_TEST_STAGE_PROGRESS));
			KUNIT_EXPECT_EQ(
				test, 1,
				rust_super_sync_test_count(
					entry,
					RUST_SUPERBLOCK_SYNC_TEST_STAGE_ROLLBACK));
			KUNIT_EXPECT_EQ(
				test, 0,
				rust_super_sync_test_count(
					entry,
					RUST_SUPERBLOCK_SYNC_TEST_STAGE_COMPLETE));
		}
	}
	rust_super_sync_test_capture(false);
	rust_super_sync_test_reset();
}

static void super_sync_test_stage_order(struct kunit *test)
{
	struct super_block *sb = super_sync_test_create(test);

	sb->s_flags |= SB_RDONLY;
	rust_super_sync_test_reset();
	rust_super_sync_test_scope(true);
	rust_super_sync_test_capture(true);
	KUNIT_EXPECT_EQ(test, 0, sync_filesystem(sb));
	KUNIT_EXPECT_EQ(test, 1,
			rust_super_sync_test_count(
				RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM,
				RUST_SUPERBLOCK_SYNC_TEST_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1,
			rust_super_sync_test_count(
				RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM,
				RUST_SUPERBLOCK_SYNC_TEST_STAGE_PROGRESS));
	KUNIT_EXPECT_EQ(test, 0,
			rust_super_sync_test_count(
				RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM,
				RUST_SUPERBLOCK_SYNC_TEST_STAGE_ROLLBACK));
	KUNIT_EXPECT_EQ(test, 1,
			rust_super_sync_test_count(
				RUST_SUPERBLOCK_SYNC_TEST_ENTRY_SYNC_FILESYSTEM,
				RUST_SUPERBLOCK_SYNC_TEST_STAGE_COMPLETE));
	rust_super_sync_test_capture(false);
	rust_super_sync_test_reset();
	super_sync_test_release_locked(sb);
}
#endif

static struct kunit_case superblock_sync_state_cases[] = {
	KUNIT_CASE(super_sync_test_rdonly),
	KUNIT_CASE(super_sync_test_full),
	KUNIT_CASE(super_sync_test_callback_error),
	KUNIT_CASE(super_sync_test_iterate_global),
	KUNIT_CASE(super_sync_test_iterate_type),
	KUNIT_CASE(super_sync_test_ksys_sync),
	KUNIT_CASE(super_sync_test_emergency_sync),
	KUNIT_CASE(super_sync_test_repeat),
	KUNIT_CASE(super_sync_test_concurrent),
#ifdef CONFIG_RUST_SUPERBLOCK_SYNC_STATE
	KUNIT_CASE(super_sync_test_direct_entries),
	KUNIT_CASE(super_sync_test_failure_matrix),
	KUNIT_CASE(super_sync_test_stage_order),
#endif
	{}
};

static int superblock_sync_state_suite_init(struct kunit_suite *suite)
{
	INIT_HLIST_HEAD(&super_sync_test_fs_type.fs_supers);
	return register_filesystem(&super_sync_test_fs_type);
}

static void superblock_sync_state_suite_exit(struct kunit_suite *suite)
{
	super_sync_test_drain();
	unregister_filesystem(&super_sync_test_fs_type);
}

static struct kunit_suite superblock_sync_state_suite = {
	.name = "superblock_sync_state",
	.suite_init = superblock_sync_state_suite_init,
	.suite_exit = superblock_sync_state_suite_exit,
	.test_cases = superblock_sync_state_cases,
};

kunit_test_suite(superblock_sync_state_suite);

MODULE_DESCRIPTION("KUnit tests for superblock synchronization state");
MODULE_LICENSE("GPL");
