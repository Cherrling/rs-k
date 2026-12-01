// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-rust.h>

struct sched_fair_idle_worker {
	struct completion started;
	atomic_t loops;
};

#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
enum sched_fair_idle_test_stage {
	TEST_STAGE_ENTRY = RUST_SCHED_FAIR_IDLE_STAGE_ENTRY,
};
#endif

static int sched_fair_idle_worker_fn(void *data)
{
	struct sched_fair_idle_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		schedule_timeout_interruptible(1);
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void
sched_fair_idle_start_workers(struct kunit *test,
			      struct sched_fair_idle_worker *workers,
			      struct task_struct **tasks, int count)
{
	int i;

	for (i = 0; i < count; i++) {
		init_completion(&workers[i].started);
		atomic_set(&workers[i].loops, 0);
		tasks[i] = kthread_create(sched_fair_idle_worker_fn,
					  &workers[i], "fair-idle-test");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[i]);
	}

	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[i]));
	for (i = 0; i < count; i++)
		wait_for_completion(&workers[i].started);
	for (i = 0; i < count; i++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[i]));
}

static void sched_fair_idle_real_task(struct kunit *test)
{
	struct sched_fair_idle_worker worker;
	struct task_struct *task;
#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
	rust_sched_fair_idle_test_reset();
#endif
	sched_fair_idle_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
	if (num_online_cpus() > 1) {
		count = rust_sched_fair_idle_test_count(TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GT(test, count, 0);
	}
#endif
	KUNIT_EXPECT_GT(test, atomic_read(&worker.loops), 0);
}

static void sched_fair_idle_concurrent(struct kunit *test)
{
	struct sched_fair_idle_worker workers[4];
	struct task_struct *tasks[4];
	int i;
#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
	unsigned int count;
#endif

#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
	rust_sched_fair_idle_test_reset();
#endif
	sched_fair_idle_start_workers(test, workers, tasks, ARRAY_SIZE(tasks));
	for (i = 0; i < ARRAY_SIZE(workers); i++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[i].loops), 0);
#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
	if (num_online_cpus() > 1) {
		count = rust_sched_fair_idle_test_count(TEST_STAGE_ENTRY);
		KUNIT_EXPECT_GE(test, count, ARRAY_SIZE(workers));
	}
#endif
}

static void sched_fair_idle_repeat(struct kunit *test)
{
	struct sched_fair_idle_worker worker;
	struct task_struct *task;
	int i;

	for (i = 0; i < 4; i++)
		sched_fair_idle_start_workers(test, &worker, &task, 1);
}

#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
static void sched_fair_idle_candidate_plan(struct kunit *test)
{
	const bool stacked[] = {
		rust_sched_fair_idle_test_stack(false, true, true, true, true),
		rust_sched_fair_idle_test_stack(true, true, true, true, true),
	};

	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_IDLE_PREV_REJECT,
			rust_sched_fair_idle_test_prev(false, true, true, false,
						       false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_IDLE_PREV_RETURN,
			rust_sched_fair_idle_test_prev(true, true, true, false,
						       false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_IDLE_PREV_AFFINE,
			rust_sched_fair_idle_test_prev(true, true, true, true,
						       false));

	KUNIT_EXPECT_FALSE(test, stacked[0]);
	KUNIT_EXPECT_TRUE(test, stacked[1]);

	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_IDLE_RECENT_REJECT,
			rust_sched_fair_idle_test_recent(true, false, true,
							 true, true, true,
							 false, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_IDLE_RECENT_RETURN,
			rust_sched_fair_idle_test_recent(false, false, true,
							 true, true, true,
							 false, false));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_FAIR_IDLE_RECENT_FALLBACK,
			rust_sched_fair_idle_test_recent(false, false, true,
							 true, true, true, true,
							 false));
}

static void sched_fair_idle_capacity_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, -1, rust_sched_fair_idle_test_rank(false, -1));
	KUNIT_EXPECT_EQ(test, -4, rust_sched_fair_idle_test_rank(true, -1));
	KUNIT_EXPECT_EQ(test, 0, rust_sched_fair_idle_test_rank(false, 0));
	KUNIT_EXPECT_EQ(test, -3, rust_sched_fair_idle_test_rank(true, 0));

	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_idle_test_better(-4, 100, -3, 200));
	KUNIT_EXPECT_TRUE(test,
			  rust_sched_fair_idle_test_better(-3, 201, -3, 200));
	KUNIT_EXPECT_FALSE(test,
			   rust_sched_fair_idle_test_better(-3, 100, -3, 200));
}

static void sched_fair_idle_budget_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, INT_MAX,
			rust_sched_fair_idle_test_budget(false, true, 5));
	KUNIT_EXPECT_EQ(test, INT_MAX,
			rust_sched_fair_idle_test_budget(true, false, 5));
	KUNIT_EXPECT_EQ(test, 6,
			rust_sched_fair_idle_test_budget(true, true, 5));
	KUNIT_EXPECT_EQ(test, INT_MIN,
			rust_sched_fair_idle_test_budget(true, true, INT_MAX));
}

static void sched_fair_idle_scan_iteration(struct kunit *test)
{
	cpumask_var_t mask;

	KUNIT_ASSERT_TRUE(test, zalloc_cpumask_var(&mask, GFP_KERNEL));
	cpumask_set_cpu(0, mask);

	KUNIT_EXPECT_EQ(test, 0,
			rust_helper_sched_fair_idle_mask_next(mask, 0));
	KUNIT_EXPECT_EQ(test, small_cpumask_bits,
			rust_helper_sched_fair_idle_mask_next(mask, 1));
	KUNIT_EXPECT_EQ(test, 0,
			rust_helper_sched_fair_idle_mask_next_wrap(mask, 0,
								   -1));
	KUNIT_EXPECT_EQ(test, small_cpumask_bits,
			rust_helper_sched_fair_idle_mask_next_wrap(mask, 0, 0));

	free_cpumask_var(mask);
}

static void sched_fair_idle_fallback_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_fair_idle_test_fallback(3, 7, 9, 8));
	KUNIT_EXPECT_EQ(test, 7,
			rust_sched_fair_idle_test_fallback(-1, 7, 9, 8));
	KUNIT_EXPECT_EQ(test, 9,
			rust_sched_fair_idle_test_fallback(-1, -1, 9, 8));
	KUNIT_EXPECT_EQ(test, 9,
			rust_sched_fair_idle_test_fallback(8, 8, 9, 8));
	KUNIT_EXPECT_EQ(test, 9,
			rust_sched_fair_idle_test_fallback(-1, 8, 9, 8));
}

static void sched_fair_idle_failure_injection(struct kunit *test)
{
	struct sched_fair_idle_worker worker;
	struct task_struct *task;
	unsigned int target = TEST_STAGE_ENTRY;
	bool consumed;

	rust_sched_fair_idle_test_reset();
	rust_sched_fair_idle_test_fail_next(target);
	if (num_online_cpus() > 1)
		sched_fair_idle_start_workers(test, &worker, &task, 1);
	else
		rust_sched_fair_idle_test_record(target);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_fair_idle_test_failure_count());
	KUNIT_EXPECT_FALSE(test, rust_sched_fair_idle_test_should_fail(target));

	rust_sched_fair_idle_test_fail_next(TEST_STAGE_ENTRY);
	consumed = rust_sched_fair_idle_test_should_fail(TEST_STAGE_ENTRY + 1);
	KUNIT_EXPECT_FALSE(test, consumed);
	consumed = rust_sched_fair_idle_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_TRUE(test, consumed);
	consumed = rust_sched_fair_idle_test_should_fail(TEST_STAGE_ENTRY);
	KUNIT_EXPECT_FALSE(test, consumed);
}
#endif

static struct kunit_case sched_fair_idle_cases[] = {
	KUNIT_CASE(sched_fair_idle_real_task),
	KUNIT_CASE(sched_fair_idle_concurrent),
	KUNIT_CASE(sched_fair_idle_repeat),
#ifdef CONFIG_RUST_SCHED_FAIR_IDLE_SIBLING
	KUNIT_CASE(sched_fair_idle_candidate_plan),
	KUNIT_CASE(sched_fair_idle_capacity_plan),
	KUNIT_CASE(sched_fair_idle_budget_plan),
	KUNIT_CASE(sched_fair_idle_scan_iteration),
	KUNIT_CASE(sched_fair_idle_fallback_plan),
	KUNIT_CASE(sched_fair_idle_failure_injection),
#endif
	{}
};

static struct kunit_suite sched_fair_idle_suite = {
	.name = "sched_fair_idle",
	.test_cases = sched_fair_idle_cases,
};

kunit_test_suite(sched_fair_idle_suite);
