// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/dcache.h>
#include <linux/dentry-inode-lock-state-rust.h>
#include <linux/fs.h>
#include <linux/kthread.h>
#include <linux/processor.h>
#include <linux/rcupdate.h>
#include <linux/rwsem.h>
#include <linux/sched.h>

#define DENTRY_INODE_LOCK_WORKERS 4
#define DENTRY_INODE_LOCK_ITERATIONS 2048
#define DENTRY_INODE_LOCK_TIMEOUT_MS 5000

struct dentry_inode_lock_worker {
	struct completion done;
	struct inode *inode;
	atomic_t errors;
	atomic_t acquisitions;
};

static struct inode *dentry_inode_lock_test_inode(struct kunit *test)
{
	struct inode *inode;

	inode = kunit_kzalloc(test, sizeof(*inode), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, inode);
	init_rwsem(&inode->i_rwsem);
	return inode;
}

static void dentry_inode_lock_accessors(struct kunit *test)
{
	struct dentry *dentry;
	struct inode *inode;
	struct inode *read;

	dentry = kunit_kzalloc(test, sizeof(*dentry), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, dentry);
	inode = kunit_kzalloc(test, sizeof(*inode), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, inode);

	dentry->d_flags = DCACHE_MISS_TYPE;
	dentry->d_inode = NULL;
	KUNIT_EXPECT_TRUE(test, d_is_negative(dentry));
	KUNIT_EXPECT_FALSE(test, d_is_positive(dentry));
	KUNIT_EXPECT_PTR_EQ(test, NULL, d_inode(dentry));

	rcu_read_lock();
	read = d_inode_rcu(dentry);
	rcu_read_unlock();
	KUNIT_EXPECT_PTR_EQ(test, NULL, read);

	dentry->d_flags = DCACHE_REGULAR_TYPE;
	dentry->d_inode = inode;
	KUNIT_EXPECT_FALSE(test, d_is_negative(dentry));
	KUNIT_EXPECT_TRUE(test, d_is_positive(dentry));
	KUNIT_EXPECT_PTR_EQ(test, inode, d_inode(dentry));

	rcu_read_lock();
	read = d_inode_rcu(dentry);
	rcu_read_unlock();
	KUNIT_EXPECT_PTR_EQ(test, inode, read);

	dentry->d_flags = DCACHE_WHITEOUT_TYPE;
	dentry->d_inode = NULL;
	KUNIT_EXPECT_FALSE(test, d_is_negative(dentry));
	KUNIT_EXPECT_TRUE(test, d_is_positive(dentry));
}

static void dentry_inode_lock_roundtrip(struct kunit *test)
{
	struct inode *inode = dentry_inode_lock_test_inode(test);

	KUNIT_EXPECT_EQ(test, 0, inode_is_locked(inode));
	inode_lock(inode);
	KUNIT_EXPECT_EQ(test, 1, inode_is_locked(inode));
	KUNIT_EXPECT_EQ(test, 0, inode_trylock(inode));
	inode_unlock(inode);
	KUNIT_EXPECT_EQ(test, 0, inode_is_locked(inode));

	KUNIT_EXPECT_EQ(test, 1, inode_trylock(inode));
	KUNIT_EXPECT_EQ(test, 1, inode_is_locked(inode));
	inode_unlock(inode);
	KUNIT_EXPECT_EQ(test, 0, inode_is_locked(inode));
}

#ifdef CONFIG_RUST_DENTRY_INODE_LOCK_STATE
static void dentry_inode_lock_failure(struct kunit *test)
{
	struct inode *inode = dentry_inode_lock_test_inode(test);

	rust_dentry_inode_lock_test_reset();
	rust_dentry_inode_lock_test_fail_next(
		RUST_DENTRY_INODE_LOCK_TEST_FAIL_TRY);
	KUNIT_EXPECT_EQ(test, 0, inode_trylock(inode));
	KUNIT_ASSERT_EQ(test, 1, rust_dentry_inode_lock_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, inode_is_locked(inode));

	rust_dentry_inode_lock_test_reset();
	KUNIT_EXPECT_EQ(test, 1, inode_trylock(inode));
	inode_unlock(inode);
}
#endif

static int dentry_inode_lock_worker(void *data)
{
	struct dentry_inode_lock_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < DENTRY_INODE_LOCK_ITERATIONS;
	     iteration++) {
		if (!inode_trylock(worker->inode)) {
			cpu_relax();
			continue;
		}

		if (!inode_is_locked(worker->inode))
			atomic_inc(&worker->errors);
		atomic_inc(&worker->acquisitions);
		inode_unlock(worker->inode);
	}

	complete(&worker->done);
	return 0;
}

static void dentry_inode_lock_concurrent(struct kunit *test)
{
	struct dentry_inode_lock_worker workers[DENTRY_INODE_LOCK_WORKERS];
	struct task_struct *tasks[DENTRY_INODE_LOCK_WORKERS];
	struct inode *inode;
	unsigned int acquisitions = 0;
	unsigned int index;
	bool timed_out = false;

	if (num_online_cpus() < 2)
		kunit_skip(test, "inode-lock contention needs two online CPUs");

	inode = dentry_inode_lock_test_inode(test);
	for (index = 0; index < DENTRY_INODE_LOCK_WORKERS; index++) {
		workers[index].inode = inode;
		init_completion(&workers[index].done);
		atomic_set(&workers[index].errors, 0);
		atomic_set(&workers[index].acquisitions, 0);
		tasks[index] = kthread_run(dentry_inode_lock_worker,
					   &workers[index], "inode-lock-%u",
					   index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < DENTRY_INODE_LOCK_WORKERS; index++) {
		if (!wait_for_completion_timeout(
			    &workers[index].done,
			    msecs_to_jiffies(DENTRY_INODE_LOCK_TIMEOUT_MS)))
			timed_out = true;
	}

	for (index = 0; index < DENTRY_INODE_LOCK_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&workers[index].errors));
		acquisitions += atomic_read(&workers[index].acquisitions);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_GT(test, acquisitions, 0);
}

static struct kunit_case dentry_inode_lock_state_test_cases[] = {
	KUNIT_CASE(dentry_inode_lock_accessors),
	KUNIT_CASE(dentry_inode_lock_roundtrip),
#ifdef CONFIG_RUST_DENTRY_INODE_LOCK_STATE
	KUNIT_CASE(dentry_inode_lock_failure),
#endif
	KUNIT_CASE(dentry_inode_lock_concurrent),
	{}
};

static struct kunit_suite dentry_inode_lock_state_test_suite = {
	.name = "dentry_inode_lock_state",
	.test_cases = dentry_inode_lock_state_test_cases,
};

kunit_test_suite(dentry_inode_lock_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for dentry and inode-lock state");
MODULE_LICENSE("GPL");
