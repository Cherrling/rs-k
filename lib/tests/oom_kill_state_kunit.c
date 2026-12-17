// SPDX-License-Identifier: GPL-2.0
/*
 * Tests for the direct Rust definitions of OOM killer state.
 */

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/kthread.h>
#include <linux/oom-kill-state-rust.h>
#include <linux/sched.h>

#define OKS_WORKERS 4
#define OKS_ITERATIONS 8
#define OKS_WORK_TIMEOUT (10 * HZ)

struct oks_worker {
	unsigned int error;
	struct completion done;
};

static u32 oks_count(u32 entry, u32 stage)
{
	return rust_oom_kill_state_test_count(entry, stage);
}

static void oks_policy(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test, rust_oom_kill_state_test_policy());
	KUNIT_EXPECT_TRUE(test, rust_oom_kill_state_test_state_clear());
}

static void oks_entry_failure_matrix(struct kunit *test)
{
	static const u32 entries[] = {
		RUST_OOM_ENTRY_FIND_TASK_MM,
		RUST_OOM_ENTRY_BADNESS,
		RUST_OOM_ENTRY_EXIT_VICTIM,
		RUST_OOM_ENTRY_KILLER_ENABLE,
		RUST_OOM_ENTRY_KILLER_DISABLE,
		RUST_OOM_ENTRY_REGISTER_NOTIFIER,
		RUST_OOM_ENTRY_UNREGISTER_NOTIFIER,
		RUST_OOM_ENTRY_OUT_OF_MEMORY,
		RUST_OOM_ENTRY_PAGEFAULT,
		RUST_OOM_ENTRY_PROCESS_MRELEASE_X64,
#ifdef CONFIG_IA32_EMULATION
		RUST_OOM_ENTRY_PROCESS_MRELEASE_IA32,
#endif
	};
	unsigned int fail_before;
	unsigned int index;
	u32 before;
	s64 ret;

	rust_oom_kill_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		before = oks_count(entries[index], RUST_OOM_STAGE_ENTRY);
		fail_before = rust_oom_kill_state_test_failures();
		rust_oom_kill_state_test_fail_next(entries[index]);
		ret = rust_oom_kill_state_test_run(entries[index]);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, before + 1,
				oks_count(entries[index],
					  RUST_OOM_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, 0U,
				oks_count(entries[index],
					  RUST_OOM_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_oom_kill_state_test_failures());
		KUNIT_EXPECT_TRUE(test, rust_oom_kill_state_test_state_clear());
	}
}

static void oks_rollback_and_retry(struct kunit *test)
{
	static const u32 entries[] = {
		RUST_OOM_ENTRY_FIND_TASK_MM,
		RUST_OOM_ENTRY_BADNESS,
		RUST_OOM_ENTRY_EXIT_VICTIM,
		RUST_OOM_ENTRY_KILLER_ENABLE,
		RUST_OOM_ENTRY_KILLER_DISABLE,
		RUST_OOM_ENTRY_REGISTER_NOTIFIER,
		RUST_OOM_ENTRY_UNREGISTER_NOTIFIER,
		RUST_OOM_ENTRY_OUT_OF_MEMORY,
		RUST_OOM_ENTRY_PAGEFAULT,
		RUST_OOM_ENTRY_PROCESS_MRELEASE_X64,
#ifdef CONFIG_IA32_EMULATION
		RUST_OOM_ENTRY_PROCESS_MRELEASE_IA32,
#endif
	};
	unsigned int fail_before;
	unsigned int index;
	u32 complete_before;
	u32 entry_before;
	u32 progress_before;
	u32 rollback_before;
	s64 ret;

	rust_oom_kill_state_test_reset();

	for (index = 0; index < ARRAY_SIZE(entries); index++) {
		entry_before = oks_count(entries[index], RUST_OOM_STAGE_ENTRY);
		progress_before =
			oks_count(entries[index], RUST_OOM_STAGE_PROGRESS);
		rollback_before =
			oks_count(entries[index], RUST_OOM_STAGE_ROLLBACK);
		complete_before =
			oks_count(entries[index], RUST_OOM_STAGE_COMPLETE);
		fail_before = rust_oom_kill_state_test_failures();

		rust_oom_kill_state_test_fail_stage(entries[index],
						    RUST_OOM_STAGE_PROGRESS);
		ret = rust_oom_kill_state_test_run(entries[index]);

		KUNIT_EXPECT_EQ(test, -EIO, (long)ret);
		KUNIT_EXPECT_EQ(test, entry_before + 1,
				oks_count(entries[index],
					  RUST_OOM_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, progress_before + 1,
				oks_count(entries[index],
					  RUST_OOM_STAGE_PROGRESS));
		KUNIT_EXPECT_EQ(test, rollback_before + 1,
				oks_count(entries[index],
					  RUST_OOM_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, complete_before,
				oks_count(entries[index],
					  RUST_OOM_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, fail_before + 1U,
				rust_oom_kill_state_test_failures());

		ret = rust_oom_kill_state_test_run(entries[index]);
		KUNIT_EXPECT_EQ(test, 0LL, ret);
		KUNIT_EXPECT_EQ(test, entry_before + 2,
				oks_count(entries[index],
					  RUST_OOM_STAGE_ENTRY));
		KUNIT_EXPECT_EQ(test, complete_before + 1,
				oks_count(entries[index],
					  RUST_OOM_STAGE_COMPLETE));
		KUNIT_EXPECT_TRUE(test, rust_oom_kill_state_test_state_clear());
	}
}

static int oks_worker_fn(void *data)
{
	struct oks_worker *worker = data;
	unsigned int iteration;
	s64 ret;

	for (iteration = 0; iteration < OKS_ITERATIONS; iteration++) {
		ret = rust_oom_kill_state_test_run(
			RUST_OOM_ENTRY_PROCESS_MRELEASE_X64);
		if (ret < 0) {
			worker->error = 1;
			break;
		}
		cond_resched();
	}

	complete(&worker->done);
	return 0;
}

static void oks_concurrent(struct kunit *test)
{
	struct oks_worker workers[OKS_WORKERS];
	struct task_struct *tasks[OKS_WORKERS];
	unsigned long timeout;
	unsigned int index;

	rust_oom_kill_state_test_reset();
	rust_oom_kill_state_test_schedule_bypass(OKS_WORKERS * OKS_ITERATIONS);

	for (index = 0; index < OKS_WORKERS; index++) {
		workers[index].error = 0;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(oks_worker_fn, &workers[index],
					   "oom-kill-test-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < OKS_WORKERS; index++) {
		timeout = wait_for_completion_timeout(&workers[index].done,
						      OKS_WORK_TIMEOUT);
		KUNIT_EXPECT_GT(test, timeout, 0UL);
		KUNIT_EXPECT_EQ(test, 0U, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, OKS_WORKERS * OKS_ITERATIONS,
			oks_count(RUST_OOM_ENTRY_PROCESS_MRELEASE_X64,
				  RUST_OOM_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, OKS_WORKERS * OKS_ITERATIONS,
			oks_count(RUST_OOM_ENTRY_PROCESS_MRELEASE_X64,
				  RUST_OOM_STAGE_ENTRY));
	KUNIT_EXPECT_TRUE(test, rust_oom_kill_state_test_state_clear());
}

/* clang-format off */
static struct kunit_case oks_test_cases[] = {
	KUNIT_CASE(oks_policy), KUNIT_CASE(oks_entry_failure_matrix),
	KUNIT_CASE(oks_rollback_and_retry), KUNIT_CASE(oks_concurrent),
	{}
};

/* clang-format on */

static struct kunit_suite oks_test_suite = {
	.name = "oom-kill-state",
	.test_cases = oks_test_cases,
};

kunit_test_suite(oks_test_suite);
MODULE_DESCRIPTION("KUnit tests for native OOM killer state");
MODULE_LICENSE("GPL");
