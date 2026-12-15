// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/list.h>
#include <linux/mm.h>
#include <linux/mm-teardown-state-rust.h>
#include <linux/sched/mm.h>
#include <linux/workqueue.h>

#define MM_TEARDOWN_WORKERS 4
#define MM_TEARDOWN_ITERATIONS 16
#define MM_TEARDOWN_STAGE_ENTRY RUST_MM_TEARDOWN_STATE_STAGE_ENTRY
#define MM_TEARDOWN_STAGE_COMPLETE RUST_MM_TEARDOWN_STATE_STAGE_COMPLETE

struct mm_teardown_worker_state {
	struct completion done;
	atomic_t completed;
	int error;
};

static u32 mm_teardown_count(u32 stage)
{
	return rust_mm_teardown_state_test_count(stage);
}

static void mm_teardown_fail_next(u32 stage)
{
	rust_mm_teardown_state_test_fail_next(stage);
}

static void mm_teardown_state_test_direct_entry(struct kunit *test)
{
	LIST_HEAD(mmlist);
	struct mm_struct *mm;

	mm = mm_alloc();
	KUNIT_ASSERT_NOT_NULL(test, mm);

	atomic_set(&mm->mm_users, 0);
	list_add_tail(&mm->mmlist, &mmlist);
	rust_mm_teardown_state_test_reset();

	__mmput(mm);

	KUNIT_EXPECT_TRUE(test, list_empty(&mmlist));
	KUNIT_EXPECT_EQ(test, 1, mm_teardown_count(MM_TEARDOWN_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1, mm_teardown_count(MM_TEARDOWN_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0, rust_mm_teardown_state_test_failures());
}

static void mm_teardown_state_test_failure_retry(struct kunit *test)
{
	struct mm_struct *mm;

	mm = mm_alloc();
	KUNIT_ASSERT_NOT_NULL(test, mm);

	atomic_set(&mm->mm_users, 0);
	rust_mm_teardown_state_test_reset();
	mm_teardown_fail_next(MM_TEARDOWN_STAGE_ENTRY);

	__mmput(mm);

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&mm->mm_count));
	KUNIT_EXPECT_EQ(test, 1, mm_teardown_count(MM_TEARDOWN_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 0, mm_teardown_count(MM_TEARDOWN_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, rust_mm_teardown_state_test_failures());

	__mmput(mm);

	KUNIT_EXPECT_EQ(test, 2, mm_teardown_count(MM_TEARDOWN_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1, mm_teardown_count(MM_TEARDOWN_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 1, rust_mm_teardown_state_test_failures());
}

static void mm_teardown_state_test_async_entry(struct kunit *test)
{
	struct mm_struct *mm;

	mm = mm_alloc();
	KUNIT_ASSERT_NOT_NULL(test, mm);

	rust_mm_teardown_state_test_reset();
	mmgrab(mm);
	mmput_async(mm);
	flush_work(&mm->async_put_work);
	mmdrop(mm);

	KUNIT_EXPECT_EQ(test, 1, mm_teardown_count(MM_TEARDOWN_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, 1, mm_teardown_count(MM_TEARDOWN_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0, rust_mm_teardown_state_test_failures());
}

static int mm_teardown_worker(void *data)
{
	struct mm_teardown_worker_state *state = data;
	struct mm_struct *mm;
	int i;

	for (i = 0; i < MM_TEARDOWN_ITERATIONS; i++) {
		mm = mm_alloc();
		if (!mm) {
			WRITE_ONCE(state->error, -ENOMEM);
			break;
		}

		if (i & 1) {
			mmgrab(mm);
			mmput_async(mm);
			flush_work(&mm->async_put_work);
			mmdrop(mm);
		} else {
			mmput(mm);
		}
		atomic_inc(&state->completed);
	}

	complete(&state->done);
	return 0;
}

static void mm_teardown_state_test_concurrent(struct kunit *test)
{
	struct mm_teardown_worker_state states[MM_TEARDOWN_WORKERS];
	struct task_struct *task;
	int launched = 0;
	int expected = MM_TEARDOWN_WORKERS * MM_TEARDOWN_ITERATIONS;
	int i;

	rust_mm_teardown_state_test_reset();
	for (i = 0; i < MM_TEARDOWN_WORKERS; i++) {
		init_completion(&states[i].done);
		atomic_set(&states[i].completed, 0);
		states[i].error = 0;

		task = kthread_run(mm_teardown_worker, &states[i],
				   "mm-teardown-%d", i);
		if (IS_ERR(task))
			break;
		launched++;
	}

	for (i = 0; i < launched; i++)
		wait_for_completion(&states[i].done);

	KUNIT_EXPECT_EQ(test, MM_TEARDOWN_WORKERS, launched);
	for (i = 0; i < launched; i++) {
		KUNIT_EXPECT_EQ(test, 0, states[i].error);
		KUNIT_EXPECT_EQ(test, MM_TEARDOWN_ITERATIONS,
				atomic_read(&states[i].completed));
	}

	KUNIT_EXPECT_EQ(test, expected,
			mm_teardown_count(MM_TEARDOWN_STAGE_ENTRY));
	KUNIT_EXPECT_EQ(test, expected,
			mm_teardown_count(MM_TEARDOWN_STAGE_COMPLETE));
	KUNIT_EXPECT_EQ(test, 0, rust_mm_teardown_state_test_failures());
}

static struct kunit_case mm_teardown_state_test_cases[] = {
	KUNIT_CASE(mm_teardown_state_test_direct_entry),
	KUNIT_CASE(mm_teardown_state_test_failure_retry),
	KUNIT_CASE(mm_teardown_state_test_async_entry),
	KUNIT_CASE(mm_teardown_state_test_concurrent),
	{}
};

static struct kunit_suite mm_teardown_state_test_suite = {
	.name = "mm-teardown-state",
	.test_cases = mm_teardown_state_test_cases,
};

kunit_test_suite(mm_teardown_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for direct native address-space teardown");
MODULE_LICENSE("GPL");
