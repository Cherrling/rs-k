// SPDX-License-Identifier: GPL-2.0
/*
 * Tests for the direct Rust definitions of memory-locking state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/mlock-state-rust.h>
#include <linux/sched.h>

#define MS_WORKERS 4
#define MS_ITERATIONS 8
#define MS_WORK_TIMEOUT (10 * HZ)

enum ms_entry {
	MS_CAN_DO = RUST_MLOCK_ENTRY_CAN_DO,
	MS_DRAIN_LOCAL = RUST_MLOCK_ENTRY_DRAIN_LOCAL,
	MS_DRAIN_REMOTE = RUST_MLOCK_ENTRY_DRAIN_REMOTE,
	MS_NEED_DRAIN = RUST_MLOCK_ENTRY_NEED_DRAIN,
	MS_MLOCK_FOLIO = RUST_MLOCK_ENTRY_MLOCK_FOLIO,
	MS_MLOCK_NEW_FOLIO = RUST_MLOCK_ENTRY_MLOCK_NEW_FOLIO,
	MS_MUNLOCK_FOLIO = RUST_MLOCK_ENTRY_MUNLOCK_FOLIO,
	MS_USER_LOCK = RUST_MLOCK_ENTRY_USER_LOCK,
	MS_USER_UNLOCK = RUST_MLOCK_ENTRY_USER_UNLOCK,
};

struct ms_worker {
	unsigned int error;
	struct completion done;
};

static u32 ms_count(u32 entry, u32 stage)
{
	return rust_mlock_state_test_count(entry, stage);
}

static void ms_policy(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_mlock_state_test_policy());
	KUNIT_EXPECT_TRUE(test, rust_mlock_state_test_state_clear());
}

static void ms_entry_failure_matrix(struct kunit *test)
{
	static const u32 entries[] = {
		MS_CAN_DO,	  MS_DRAIN_LOCAL, MS_DRAIN_REMOTE,
		MS_NEED_DRAIN,	  MS_MLOCK_FOLIO, MS_MLOCK_NEW_FOLIO,
		MS_MUNLOCK_FOLIO, MS_USER_LOCK,	  MS_USER_UNLOCK,
	};
	unsigned int fail_before;
	unsigned int index;
	u32 before;
	s64 ret;

	rust_mlock_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		before = ms_count(entries[index], RUST_MLOCK_STAGE_ENTRY);
		fail_before = rust_mlock_state_test_failures();
		rust_mlock_state_test_fail_next(entries[index]);
		ret = rust_mlock_state_test_run(entries[index]);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, before + 1,
				ms_count(entries[index],
					 RUST_MLOCK_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, 0U,
				ms_count(entries[index],
					 RUST_MLOCK_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_mlock_state_test_failures());
		KUNIT_EXPECT_TRUE(test, rust_mlock_state_test_state_clear());
	}
}

static void ms_rollback_and_retry(struct kunit *test)
{
	static const u32 entries[] = {
		MS_CAN_DO,	  MS_DRAIN_LOCAL, MS_DRAIN_REMOTE,
		MS_NEED_DRAIN,	  MS_MLOCK_FOLIO, MS_MLOCK_NEW_FOLIO,
		MS_MUNLOCK_FOLIO, MS_USER_LOCK,	  MS_USER_UNLOCK,
	};
	unsigned int fail_before;
	unsigned int index;
	u32 complete_before;
	u32 entry_before;
	u32 rollback_before;
	s64 ret;

	rust_mlock_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		entry_before = ms_count(entries[index], RUST_MLOCK_STAGE_ENTRY);
		rollback_before =
			ms_count(entries[index], RUST_MLOCK_STAGE_ROLLBACK);
		complete_before =
			ms_count(entries[index], RUST_MLOCK_STAGE_COMPLETE);
		fail_before = rust_mlock_state_test_failures();

		rust_mlock_state_test_fail_stage(entries[index],
						 RUST_MLOCK_STAGE_PROGRESS);
		ret = rust_mlock_state_test_run(entries[index]);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, entry_before + 1,
				ms_count(entries[index],
					 RUST_MLOCK_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, rollback_before + 1,
				ms_count(entries[index],
					 RUST_MLOCK_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, complete_before,
				ms_count(entries[index],
					 RUST_MLOCK_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_mlock_state_test_failures());

		ret = rust_mlock_state_test_run(entries[index]);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		KUNIT_EXPECT_EQ(test, entry_before + 2,
				ms_count(entries[index],
					 RUST_MLOCK_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, complete_before + 1,
				ms_count(entries[index],
					 RUST_MLOCK_STAGE_COMPLETE));
		KUNIT_EXPECT_TRUE(test, rust_mlock_state_test_state_clear());
	}
}

static int ms_worker_fn(void *data)
{
	struct ms_worker *worker = data;
	unsigned int iteration;
	s64 ret;

	for (iteration = 0; iteration < MS_ITERATIONS; iteration++) {
		ret = rust_mlock_state_test_run(RUST_MLOCK_ENTRY_MLOCK_FOLIO);
		if (ret < 0) {
			worker->error = 1;
			break;
		}
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void ms_concurrent(struct kunit *test)
{
	struct ms_worker workers[MS_WORKERS];
	struct task_struct *tasks[MS_WORKERS];
	unsigned long timeout;
	unsigned int index;

	rust_mlock_state_test_reset();
	rust_mlock_state_test_schedule_bypass(MS_WORKERS * MS_ITERATIONS);

	for (index = 0; index < MS_WORKERS; index++) {
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(ms_worker_fn, &workers[index],
					   "mlock-state-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < MS_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      MS_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, MS_WORKERS * MS_ITERATIONS,
			ms_count(MS_MLOCK_FOLIO, RUST_MLOCK_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, MS_WORKERS * MS_ITERATIONS,
			ms_count(MS_MLOCK_FOLIO, RUST_MLOCK_STAGE_ENTRY));
	KUNIT_EXPECT_TRUE(test, rust_mlock_state_test_state_clear());
}

/* clang-format off */
static struct kunit_case ms_test_cases[] = {
	KUNIT_CASE(ms_policy), KUNIT_CASE(ms_entry_failure_matrix),
	KUNIT_CASE(ms_rollback_and_retry), KUNIT_CASE(ms_concurrent),
	{}
};

/* clang-format on */

static struct kunit_suite ms_test_suite = {
	.name = "mlock-state",
	.test_cases = ms_test_cases,
};

kunit_test_suite(ms_test_suite);
MODULE_DESCRIPTION("KUnit tests for native memory-locking state");
MODULE_LICENSE("GPL");
