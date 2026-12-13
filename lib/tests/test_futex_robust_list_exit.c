// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/futex-rust.h>
#include <linux/kthread.h>
#include <linux/sched.h>

struct futex_robust_exit_worker {
	struct completion started;
};

static int futex_robust_exit_worker_fn(void *data)
{
	struct futex_robust_exit_worker *worker = data;

	rust_futex_robust_test_exit_native(current);
#ifdef CONFIG_COMPAT
	rust_futex_robust_test_exit_compat(current);
#endif
	complete(&worker->started);
	while (!kthread_should_stop())
		schedule_timeout_interruptible(1);

	return 0;
}

static void
futex_robust_exit_run_workers(struct kunit *test,
			      struct futex_robust_exit_worker *workers,
			      struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		tasks[i] = kthread_create(futex_robust_exit_worker_fn,
					  &workers[i], "robust-exit-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_EXPECT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void futex_robust_exit_native_null(struct kunit *test)
{
	struct futex_robust_exit_worker worker;
	struct task_struct *task;

	init_completion(&worker.started);
	task = kthread_create(futex_robust_exit_worker_fn, &worker,
			      "robust-native-null");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	rust_futex_robust_test_exit_native(task);
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&worker.started);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(task));
}

static void futex_robust_exit_compat_null(struct kunit *test)
{
#ifdef CONFIG_COMPAT
	struct futex_robust_exit_worker worker;
	struct task_struct *task;

	init_completion(&worker.started);
	task = kthread_create(futex_robust_exit_worker_fn, &worker,
			      "robust-compat-null");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, task);
	rust_futex_robust_test_exit_compat(task);
	KUNIT_ASSERT_EQ(test, 1, wake_up_process(task));
	wait_for_completion(&worker.started);
	KUNIT_EXPECT_EQ(test, 0, kthread_stop(task));
#else
	kunit_skip(test, "CONFIG_COMPAT is disabled\n");
#endif
}

static void futex_robust_exit_concurrent(struct kunit *test)
{
	struct futex_robust_exit_worker workers[4];
	struct task_struct *tasks[4];

	futex_robust_exit_run_workers(test, workers, tasks, ARRAY_SIZE(tasks));
}

#ifdef CONFIG_RUST_FUTEX_ROBUST_LIST_EXIT
static void futex_robust_exit_expect_plan(struct kunit *test,
					  unsigned int limit,
					  unsigned int entries,
					  bool pending_on_list,
					  unsigned int next_fault,
					  unsigned int death_fault,
					  unsigned int expected_ret,
					  unsigned int expected_lists,
					  unsigned int expected_pending)
{
	unsigned int lists = UINT_MAX;
	unsigned int pending = UINT_MAX;
	unsigned int ret;

	ret = rust_futex_robust_test_plan(limit, entries, pending_on_list,
					  next_fault, death_fault,
					  &lists, &pending);
	KUNIT_EXPECT_EQ(test, expected_ret, ret);
	KUNIT_EXPECT_EQ(test, expected_lists, lists);
	KUNIT_EXPECT_EQ(test, expected_pending, pending);
}

static void futex_robust_exit_plan_limit(struct kunit *test)
{
	futex_robust_exit_expect_plan(test, 4, 10, false, 0, 0, 3, 4, 0);
	futex_robust_exit_expect_plan(test, 16, 3, false, 0, 0, 0, 3, 1);
	futex_robust_exit_expect_plan(test, 4, 0, false, 0, 0, 0, 0, 1);
}

static void futex_robust_exit_plan_pending(struct kunit *test)
{
	futex_robust_exit_expect_plan(test, 16, 3, true, 0, 0, 0, 2, 0);
	futex_robust_exit_expect_plan(test, 16, 3, false, 2, 0, 1, 2, 0);
	futex_robust_exit_expect_plan(test, 16, 3, false, 0, 2, 2, 2, 0);
}

static void futex_robust_exit_observe_all(struct kunit *test)
{
	unsigned int stage;
	unsigned int count;

	rust_futex_robust_test_reset();
	rust_futex_robust_test_observe_all();
	for (stage = 0; stage < RUST_FUTEX_ROBUST_STAGE_COUNT; stage++) {
		count = rust_futex_robust_test_count(stage);
		KUNIT_EXPECT_EQ(test, 1, count);
	}
	count = rust_futex_robust_test_count(RUST_FUTEX_ROBUST_STAGE_COUNT);
	KUNIT_EXPECT_EQ(test, 0, count);
	KUNIT_EXPECT_EQ(test, 0, rust_futex_robust_test_failure_count());
}

static void futex_robust_exit_failure_injection(struct kunit *test)
{
	rust_futex_robust_test_reset();
	rust_futex_robust_test_fail_next(RUST_FUTEX_ROBUST_STAGE_DEATH);
	rust_futex_robust_test_observe_all();
	KUNIT_EXPECT_EQ(test, 1, rust_futex_robust_test_failure_count());
	rust_futex_robust_test_fail_next(RUST_FUTEX_ROBUST_STAGE_LIMIT);
	rust_futex_robust_test_observe_all();
	KUNIT_EXPECT_EQ(test, 2, rust_futex_robust_test_failure_count());
}

static void futex_robust_exit_transition_order(struct kunit *test)
{
	unsigned int count;

	rust_futex_robust_test_reset();
	rust_futex_robust_test_observe_all();
	count = rust_futex_robust_test_count(RUST_FUTEX_ROBUST_STAGE_ENTRY);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = rust_futex_robust_test_count(RUST_FUTEX_ROBUST_STAGE_DONE);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = rust_futex_robust_test_count(RUST_FUTEX_ROBUST_STAGE_PENDING_DEATH);
	KUNIT_EXPECT_EQ(test, 1, count);
}
#endif

static struct kunit_case futex_robust_exit_cases[] = {
	KUNIT_CASE(futex_robust_exit_native_null),
	KUNIT_CASE(futex_robust_exit_compat_null),
	KUNIT_CASE(futex_robust_exit_concurrent),
#ifdef CONFIG_RUST_FUTEX_ROBUST_LIST_EXIT
	KUNIT_CASE(futex_robust_exit_plan_limit),
	KUNIT_CASE(futex_robust_exit_plan_pending),
	KUNIT_CASE(futex_robust_exit_observe_all),
	KUNIT_CASE(futex_robust_exit_failure_injection),
	KUNIT_CASE(futex_robust_exit_transition_order),
#endif
	{}
};

static struct kunit_suite futex_robust_exit_suite = {
	.name = "futex_robust_list_exit",
	.test_cases = futex_robust_exit_cases,
};

kunit_test_suite(futex_robust_exit_suite);
