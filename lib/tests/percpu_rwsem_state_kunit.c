// SPDX-License-Identifier: GPL-2.0-only
/*
 * Tests for the native per-CPU reader-writer semaphore state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/percpu-rwsem.h>
#include <linux/percpu-rwsem-state-rust.h>
#include <linux/sched.h>

#define PERCPU_RWSEM_TEST_TIMEOUT (20 * HZ)
#define PERCPU_RWSEM_TEST_WORKERS 4
#define PERCPU_RWSEM_TEST_ITERATIONS 4

static struct percpu_rw_semaphore test_sem;
static struct lock_class_key test_key;

static int percpu_rwsem_test_init(void)
{
	return __percpu_init_rwsem(&test_sem, "percpu-rwsem-state-test",
				   &test_key);
}

static int percpu_rwsem_test_prepare(u32 entry)
{
	int ret;

	percpu_free_rwsem(&test_sem);
	if (entry == RUST_PERCPU_RWSEM_ENTRY_INIT)
		return 0;

	ret = percpu_rwsem_test_init();
	if (ret)
		return ret;

	if (entry == RUST_PERCPU_RWSEM_ENTRY_UP_WRITE) {
		percpu_down_write(&test_sem);
	} else if (entry == RUST_PERCPU_RWSEM_ENTRY_IS_READ_LOCKED ||
		   entry == RUST_PERCPU_RWSEM_ENTRY_UP_READ) {
		bool locked;

		preempt_disable();
		locked = __percpu_down_read(&test_sem, false, false);
		preempt_enable();
		if (!locked)
			return -EAGAIN;
	}

	return 0;
}

static void percpu_rwsem_test_cleanup(void)
{
	if (READ_ONCE(test_sem.read_count)) {
		if (percpu_is_write_locked(&test_sem))
			percpu_up_write(&test_sem);
		else if (percpu_is_read_locked(&test_sem))
			percpu_up_read(&test_sem);
	}

	percpu_free_rwsem(&test_sem);
}

#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE
static void percpu_rwsem_test_cleanup_direct(void)
{
	if (READ_ONCE(test_sem.read_count)) {
		if (percpu_is_write_locked(&test_sem)) {
			percpu_up_write(&test_sem);
		} else if (percpu_is_read_locked(&test_sem)) {
			preempt_disable();
			__percpu_up_read(&test_sem);
			preempt_enable();
		}
	}

	percpu_free_rwsem(&test_sem);
}

static bool percpu_rwsem_test_failure_state(u32 entry)
{
	if (entry == RUST_PERCPU_RWSEM_ENTRY_INIT)
		return !READ_ONCE(test_sem.read_count) &&
		       !percpu_is_write_locked(&test_sem);

	switch (entry) {
	case RUST_PERCPU_RWSEM_ENTRY_FREE:
		return READ_ONCE(test_sem.read_count) &&
		       !percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_DOWN_READ:
		return !percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_IS_READ_LOCKED:
		return percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_DOWN_WRITE:
		return !percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_UP_WRITE:
		return percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_UP_READ:
		return percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	default:
		return false;
	}
}

static bool percpu_rwsem_test_retry_state(u32 entry)
{
	switch (entry) {
	case RUST_PERCPU_RWSEM_ENTRY_INIT:
		return READ_ONCE(test_sem.read_count) &&
		       !percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_FREE:
		return !READ_ONCE(test_sem.read_count);
	case RUST_PERCPU_RWSEM_ENTRY_DOWN_READ:
	case RUST_PERCPU_RWSEM_ENTRY_IS_READ_LOCKED:
		return percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_DOWN_WRITE:
		return percpu_is_write_locked(&test_sem);
	case RUST_PERCPU_RWSEM_ENTRY_UP_WRITE:
	case RUST_PERCPU_RWSEM_ENTRY_UP_READ:
		return !percpu_is_read_locked(&test_sem) &&
		       !percpu_is_write_locked(&test_sem);
	default:
		return false;
	}
}
#endif

static void percpu_rwsem_test_policy(struct kunit *test)
{
	KUNIT_ASSERT_EQ(test, 0, percpu_rwsem_test_init());
	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));
	KUNIT_EXPECT_FALSE(test, percpu_is_write_locked(&test_sem));

	percpu_down_read(&test_sem);
	KUNIT_EXPECT_TRUE(test, percpu_is_read_locked(&test_sem));
	KUNIT_EXPECT_FALSE(test, percpu_is_write_locked(&test_sem));
	percpu_up_read(&test_sem);
	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));

	percpu_down_write(&test_sem);
	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));
	KUNIT_EXPECT_TRUE(test, percpu_is_write_locked(&test_sem));
	percpu_up_write(&test_sem);
	KUNIT_EXPECT_FALSE(test, percpu_is_write_locked(&test_sem));

	percpu_rwsem_test_cleanup();
}

#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE
static void prws_reset(void)
{
	rust_percpu_rwsem_state_test_reset();
}

static void prws_fail_next(u32 entry)
{
	rust_percpu_rwsem_state_test_fail_next(entry);
}

static void prws_fail_progress(u32 entry)
{
	const u32 stage = RUST_PERCPU_RWSEM_STAGE_PROGRESS;

	rust_percpu_rwsem_state_test_fail_stage(entry, stage);
}

static u32 prws_count(u32 entry, u32 stage)
{
	return rust_percpu_rwsem_state_test_count(entry, stage);
}

static bool prws_state_clear(void)
{
	return rust_percpu_rwsem_state_test_state_clear();
}

static bool prws_observe_all(void)
{
	return rust_percpu_rwsem_state_test_observe_all();
}

static void prws_flush(void)
{
	rust_percpu_rwsem_state_test_flush();
}

static s64 prws_run_raw(u32 entry)
{
	return rust_percpu_rwsem_state_test_run(entry, &test_sem,
						"percpu-rwsem-test", &test_key);
}

static s64 prws_run(u32 entry)
{
	s64 ret;

	if (entry == RUST_PERCPU_RWSEM_ENTRY_DOWN_READ ||
	    entry == RUST_PERCPU_RWSEM_ENTRY_UP_READ) {
		preempt_disable();
		ret = prws_run_raw(entry);
		preempt_enable();
		return ret;
	}

	return prws_run_raw(entry);
}

static void percpu_rwsem_test_native_entries(struct kunit *test)
{
	s64 ret;

	ret = percpu_rwsem_test_prepare(RUST_PERCPU_RWSEM_ENTRY_INIT);
	KUNIT_EXPECT_EQ(test, 0, ret);
	prws_reset();

	ret = prws_run(RUST_PERCPU_RWSEM_ENTRY_INIT);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_TRUE(test, READ_ONCE(test_sem.read_count));
	ret = prws_run(RUST_PERCPU_RWSEM_ENTRY_FREE);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_FALSE(test, READ_ONCE(test_sem.read_count));

	KUNIT_ASSERT_EQ(test, 0, percpu_rwsem_test_init());
	ret = prws_run(RUST_PERCPU_RWSEM_ENTRY_IS_READ_LOCKED);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));

	ret = prws_run(RUST_PERCPU_RWSEM_ENTRY_DOWN_READ);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_TRUE(test, percpu_is_read_locked(&test_sem));
	ret = prws_run(RUST_PERCPU_RWSEM_ENTRY_UP_READ);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));

	ret = prws_run(RUST_PERCPU_RWSEM_ENTRY_DOWN_WRITE);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_TRUE(test, percpu_is_write_locked(&test_sem));
	ret = prws_run(RUST_PERCPU_RWSEM_ENTRY_UP_WRITE);
	KUNIT_EXPECT_EQ(test, 0LL, ret);
	KUNIT_EXPECT_FALSE(test, percpu_is_write_locked(&test_sem));

	KUNIT_EXPECT_EQ(test, 0U, rust_percpu_rwsem_state_test_failures());
	KUNIT_EXPECT_TRUE(test, prws_state_clear());
	KUNIT_EXPECT_TRUE(test, prws_observe_all());
	percpu_rwsem_test_cleanup();
}
#else
static void percpu_rwsem_test_native_entries(struct kunit *test)
{
	bool locked;
	int ret;

	ret = percpu_rwsem_test_prepare(RUST_PERCPU_RWSEM_ENTRY_INIT);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0, percpu_rwsem_test_init());

	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));
	KUNIT_EXPECT_FALSE(test, percpu_is_write_locked(&test_sem));

	preempt_disable();
	locked = __percpu_down_read(&test_sem, false, false);
	preempt_enable();
	KUNIT_EXPECT_TRUE(test, locked);
	KUNIT_EXPECT_TRUE(test, percpu_is_read_locked(&test_sem));

	preempt_disable();
	__percpu_up_read(&test_sem);
	preempt_enable();
	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));

	percpu_down_write(&test_sem);
	KUNIT_EXPECT_TRUE(test, percpu_is_write_locked(&test_sem));
	percpu_up_write(&test_sem);
	KUNIT_EXPECT_FALSE(test, percpu_is_write_locked(&test_sem));

	percpu_free_rwsem(&test_sem);
}
#endif

#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE
static void percpu_rwsem_test_failure_matrix(struct kunit *test)
{
	s64 ret;
	u32 count;
	u32 entry;

	for (entry = RUST_PERCPU_RWSEM_ENTRY_INIT;
	     entry <= RUST_PERCPU_RWSEM_ENTRY_UP_READ; entry++) {
		KUNIT_EXPECT_EQ(test, 0, percpu_rwsem_test_prepare(entry));
		prws_reset();
		prws_fail_next(entry);

		ret = prws_run(entry);
		KUNIT_EXPECT_EQ(test, -EIO, ret);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_ENTRY);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 0U, count);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 0U, count);
		KUNIT_EXPECT_EQ(test, 1U,
				rust_percpu_rwsem_state_test_failures());
		KUNIT_EXPECT_TRUE(test, prws_state_clear());
		KUNIT_EXPECT_TRUE(test, percpu_rwsem_test_failure_state(entry));

		prws_reset();
		ret = prws_run(entry);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 1U, count);
		KUNIT_EXPECT_EQ(test, 0U,
				rust_percpu_rwsem_state_test_failures());
		KUNIT_EXPECT_TRUE(test, percpu_rwsem_test_retry_state(entry));
		percpu_rwsem_test_cleanup_direct();
		prws_flush();
	}
}

static void percpu_rwsem_test_rollback_and_retry(struct kunit *test)
{
	s64 ret;
	u32 count;
	u32 entry;

	for (entry = RUST_PERCPU_RWSEM_ENTRY_INIT;
	     entry <= RUST_PERCPU_RWSEM_ENTRY_UP_READ; entry++) {
		KUNIT_EXPECT_EQ(test, 0, percpu_rwsem_test_prepare(entry));
		prws_reset();
		prws_fail_progress(entry);

		ret = prws_run(entry);
		KUNIT_EXPECT_EQ(test, -EIO, ret);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 1U, count);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 0U, count);
		KUNIT_EXPECT_EQ(test, 1U,
				rust_percpu_rwsem_state_test_failures());
		KUNIT_EXPECT_TRUE(test, prws_state_clear());
		KUNIT_EXPECT_TRUE(test, percpu_rwsem_test_failure_state(entry));

		prws_reset();
		ret = prws_run(entry);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		count = prws_count(entry, RUST_PERCPU_RWSEM_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, 1U, count);
		KUNIT_EXPECT_TRUE(test, percpu_rwsem_test_retry_state(entry));
		percpu_rwsem_test_cleanup_direct();
		prws_flush();
	}
}
#endif

struct percpu_rwsem_test_worker {
	unsigned int index;
	unsigned int error;
	struct completion done;
};

static int percpu_rwsem_test_worker(void *data)
{
	struct percpu_rwsem_test_worker *worker = data;
	unsigned int iter;

	for (iter = 0; iter < PERCPU_RWSEM_TEST_ITERATIONS; iter++) {
		percpu_down_write(&test_sem);
		percpu_up_write(&test_sem);

		preempt_disable();
		if (!__percpu_down_read(&test_sem, false, false))
			worker->error++;
		preempt_enable();

		preempt_disable();
		__percpu_up_read(&test_sem);
		preempt_enable();
	}

	complete(&worker->done);
	return 0;
}

static void percpu_rwsem_test_concurrent(struct kunit *test)
{
	struct percpu_rwsem_test_worker workers[PERCPU_RWSEM_TEST_WORKERS];
	struct task_struct *tasks[PERCPU_RWSEM_TEST_WORKERS] = {};
	struct completion *done;
	unsigned long timeout;
	const unsigned long wait_timeout = PERCPU_RWSEM_TEST_TIMEOUT;
	unsigned int created = 0;
	unsigned int index;
	int ret;
#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE
	const u32 expected =
		PERCPU_RWSEM_TEST_WORKERS * PERCPU_RWSEM_TEST_ITERATIONS;
	u32 count;
#endif

	ret = percpu_rwsem_test_prepare(RUST_PERCPU_RWSEM_ENTRY_INIT);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_EQ(test, 0, percpu_rwsem_test_init());
#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE
	prws_reset();
#endif

	for (index = 0; index < PERCPU_RWSEM_TEST_WORKERS; index++) {
		workers[index].index = index;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_create(percpu_rwsem_test_worker,
					      &workers[index],
					      "percpu-rwsem-%u", index);
		if (IS_ERR(tasks[index]))
			break;
		created++;
	}

	for (index = 0; index < created; index++)
		wake_up_process(tasks[index]);
	for (index = 0; index < created; index++) {
		done = &workers[index].done;
		timeout = wait_for_completion_timeout(done, wait_timeout);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
	}

	if (created != PERCPU_RWSEM_TEST_WORKERS) {
		percpu_rwsem_test_cleanup();
		KUNIT_FAIL(test, "could not create all per-CPU rwsem workers");
		return;
	}

	for (index = 0; index < PERCPU_RWSEM_TEST_WORKERS; index++)
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);

	KUNIT_EXPECT_FALSE(test, percpu_is_read_locked(&test_sem));
	KUNIT_EXPECT_FALSE(test, percpu_is_write_locked(&test_sem));
#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE
	for (index = RUST_PERCPU_RWSEM_ENTRY_DOWN_READ;
	     index <= RUST_PERCPU_RWSEM_ENTRY_UP_READ; index++) {
		if (index == RUST_PERCPU_RWSEM_ENTRY_IS_READ_LOCKED)
			continue;
		count = prws_count(index, RUST_PERCPU_RWSEM_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ(test, expected, count);
	}
	KUNIT_EXPECT_EQ(test, 0U, rust_percpu_rwsem_state_test_failures());
	KUNIT_EXPECT_TRUE(test, prws_state_clear());
#endif
	percpu_rwsem_test_cleanup();
	rust_percpu_rwsem_state_test_flush();
}

/* clang-format off */
static struct kunit_case percpu_rwsem_test_cases[] = {
	KUNIT_CASE(percpu_rwsem_test_policy),
	KUNIT_CASE(percpu_rwsem_test_native_entries),
#ifdef CONFIG_RUST_PERCPU_RWSEM_STATE
	KUNIT_CASE(percpu_rwsem_test_failure_matrix),
	KUNIT_CASE(percpu_rwsem_test_rollback_and_retry),
#endif
	KUNIT_CASE(percpu_rwsem_test_concurrent),
	{}
};

static struct kunit_suite percpu_rwsem_test_suite = {
	.name = "percpu-rwsem-state",
	.test_cases = percpu_rwsem_test_cases,
};

kunit_test_suite(percpu_rwsem_test_suite);
MODULE_DESCRIPTION("KUnit tests for native per-CPU rw_semaphore state");
MODULE_LICENSE("GPL");
