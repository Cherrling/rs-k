// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/kernel.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/sched-numa-balance-state-rust.h>

#define NUMA_WORKERS 4
#define NUMA_REPEATS 4

struct sched_numa_worker {
	struct completion started;
	atomic_t loops;
};

static int sched_numa_worker_fn(void *data)
{
	struct sched_numa_worker *worker = data;

	atomic_inc(&worker->loops);
	complete(&worker->started);
	while (!kthread_should_stop()) {
		cond_resched();
		atomic_inc(&worker->loops);
	}

	return 0;
}

static void sched_numa_start_workers(struct kunit *test,
				     struct sched_numa_worker *workers,
				     struct task_struct **tasks, int count)
{
	int index;

	for (index = 0; index < count; index++) {
		init_completion(&workers[index].started);
		atomic_set(&workers[index].loops, 0);
		tasks[index] = kthread_create(sched_numa_worker_fn,
					      &workers[index],
					      "sched-numa-worker");
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, tasks[index]);
	}
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 1, wake_up_process(tasks[index]));
	for (index = 0; index < count; index++)
		wait_for_completion(&workers[index].started);
	msleep(100);
	for (index = 0; index < count; index++)
		KUNIT_ASSERT_EQ(test, 0, kthread_stop(tasks[index]));
	for (index = 0; index < count; index++)
		KUNIT_EXPECT_GT(test, atomic_read(&workers[index].loops), 0);
}

#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE
static u32 sched_numa_count(u32 entry, u32 stage)
{
	return rust_sched_numa_test_count(entry, stage);
}
#endif

static void sched_numa_real_task(struct kunit *test)
{
	struct sched_numa_worker worker;
	struct task_struct *task;

#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE
	rust_sched_numa_test_scope(false);
	rust_sched_numa_test_reset();
#endif
	sched_numa_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE
	KUNIT_EXPECT_GT(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_INIT,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_ENQUEUE,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			0);
	KUNIT_EXPECT_GT(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_DEQUEUE,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			0);
#ifdef CONFIG_NUMA_BALANCING
	KUNIT_EXPECT_GT(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_TICK,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			0);
#endif
	KUNIT_EXPECT_EQ(test, 0, rust_sched_numa_test_failure_count());
#endif
}

static void sched_numa_concurrent(struct kunit *test)
{
	struct sched_numa_worker workers[NUMA_WORKERS];
	struct task_struct *tasks[NUMA_WORKERS];

#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE
	rust_sched_numa_test_scope(false);
	rust_sched_numa_test_reset();
#endif
	sched_numa_start_workers(test, workers, tasks, ARRAY_SIZE(workers));
#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE
	KUNIT_EXPECT_GE(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_INIT,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			ARRAY_SIZE(workers));
	KUNIT_EXPECT_GE(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_ENQUEUE,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			ARRAY_SIZE(workers));
#ifdef CONFIG_NUMA_BALANCING
	KUNIT_EXPECT_GE(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_TICK,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			ARRAY_SIZE(workers));
#endif
	KUNIT_EXPECT_EQ(test, 0, rust_sched_numa_test_failure_count());
#endif
}

static void sched_numa_repeat(struct kunit *test)
{
	struct sched_numa_worker worker;
	struct task_struct *task;
	int round;

#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE
	rust_sched_numa_test_scope(false);
	rust_sched_numa_test_reset();
#endif
	for (round = 0; round < NUMA_REPEATS; round++)
		sched_numa_start_workers(test, &worker, &task, 1);
#ifdef CONFIG_RUST_SCHED_NUMA_BALANCE_STATE
	KUNIT_EXPECT_GE(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_INIT,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			NUMA_REPEATS);
	KUNIT_EXPECT_GE(test,
			sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_ENQUEUE,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE),
			NUMA_REPEATS);
	KUNIT_EXPECT_EQ(test, 0, rust_sched_numa_test_failure_count());
#endif
}

#if defined(CONFIG_RUST_SCHED_NUMA_BALANCE_STATE) && \
	defined(CONFIG_NUMA_BALANCING)
static void sched_numa_scan_window_plan(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_numa_test_scan_windows(256, 0, 12));
	KUNIT_EXPECT_EQ(test, 16U,
			rust_sched_numa_test_scan_windows(256, 1024UL * 1024UL,
							  12));
	KUNIT_EXPECT_EQ(test, 2U,
			rust_sched_numa_test_scan_windows(1, 257, 12));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_sched_numa_test_scan_windows(0, 123, 12));
	KUNIT_EXPECT_EQ(test, 2U,
			rust_sched_numa_test_scan_windows(3, 1792, 12));
	KUNIT_EXPECT_EQ(test, 4U,
			rust_sched_numa_test_scan_windows(0x01000001U, 1024,
							  12));

	KUNIT_EXPECT_EQ(test, 160U,
			rust_sched_numa_test_scaled_scan_period(100, 2, 3, 1));
	KUNIT_EXPECT_EQ(test, 100U,
			rust_sched_numa_test_scaled_scan_period(100, 2, 3, 20));
#if __SIZEOF_LONG__ == 8
	KUNIT_EXPECT_EQ(test, 0xfffffff6U,
			rust_sched_numa_test_scaled_scan_period(10, ULONG_MAX,
								1, 0));
	KUNIT_EXPECT_EQ(test, 0xffffff9cU,
			rust_sched_numa_test_scaled_scan_period(
				100, 1, ULONG_MAX - 1, 1));
#endif
}

static void sched_numa_scan_period_plan(struct kunit *test)
{
	struct rust_sched_numa_test_scan_input input;
	struct rust_sched_numa_test_scan_plan plan;

	input = (struct rust_sched_numa_test_scan_input){
		.period = 1000,
		.local = 0,
		.remote = 0,
		.shared = 0,
		.private = 0,
		.failed = 0,
		.minimum = 100,
		.maximum = 60000,
		.period_maximum = 5000,
	};
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 2000U, plan.period);
	KUNIT_EXPECT_TRUE(test, plan.update_deadline);

	input.period_maximum = 1500;
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 1500U, plan.period);
	KUNIT_EXPECT_TRUE(test, plan.update_deadline);

	input.local = 1;
	input.shared = 1;
	input.failed = 2;
	input.period_maximum = 5000;
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 2000U, plan.period);
	KUNIT_EXPECT_TRUE(test, plan.update_deadline);

	input = (struct rust_sched_numa_test_scan_input){
		.period = 1000,
		.local = 1,
		.remote = 1,
		.shared = 1,
		.private = 9,
		.minimum = 100,
		.maximum = 60000,
		.period_maximum = 6000,
	};
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 1200U, plan.period);
	KUNIT_EXPECT_FALSE(test, plan.update_deadline);

	input.local = 9;
	input.remote = 1;
	input.shared = 9;
	input.private = 1;
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 1200U, plan.period);

	input.local = 2;
	input.remote = 8;
	input.shared = 8;
	input.private = 2;
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 500U, plan.period);

	input.local = 0;
	input.remote = 0;
	input.shared = 9;
	input.private = 1;
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 400U, plan.period);

	input.period = 100;
	input.local = 2;
	input.remote = 8;
	input.shared = 8;
	input.private = 2;
	input.minimum = 100;
	input.maximum = 1000;
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 100U, plan.period);

	input.period = 10000;
	input.local = 1;
	input.remote = 1;
	input.shared = 1;
	input.private = 9;
	plan = rust_sched_numa_test_scan_period(input);
	KUNIT_EXPECT_EQ(test, 1000U, plan.period);
}

static void sched_numa_account_and_weights(struct kunit *test)
{
	struct rust_sched_numa_test_account_plan plan;

	plan = rust_sched_numa_test_account_plan(0, 0, true);
	KUNIT_EXPECT_EQ(test, 1U, plan.numa);
	KUNIT_EXPECT_EQ(test, 1U, plan.preferred);

	plan = rust_sched_numa_test_account_plan(0, 1, true);
	KUNIT_EXPECT_EQ(test, 1U, plan.numa);
	KUNIT_EXPECT_EQ(test, 0U, plan.preferred);

	plan = rust_sched_numa_test_account_plan(-1, 0, true);
	KUNIT_EXPECT_EQ(test, 0U, plan.numa);
	KUNIT_EXPECT_EQ(test, 0U, plan.preferred);

	plan = rust_sched_numa_test_account_plan(0, 0, false);
	KUNIT_EXPECT_EQ(test, UINT_MAX, plan.numa);
	KUNIT_EXPECT_EQ(test, UINT_MAX, plan.preferred);

	plan = rust_sched_numa_test_account_plan(0, 1, false);
	KUNIT_EXPECT_EQ(test, UINT_MAX, plan.numa);
	KUNIT_EXPECT_EQ(test, 0U, plan.preferred);

	KUNIT_EXPECT_EQ(test, 6553UL,
			rust_sched_numa_test_scaled_cpu_faults(1000, 999, 100,
							       999));
	KUNIT_EXPECT_EQ(test, 131072UL,
			rust_sched_numa_test_scaled_cpu_faults(1, U64_MAX, 2,
							       ULONG_MAX));
}

static void sched_numa_classify_and_load(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, RUST_SCHED_NUMA_TEST_NODE_OVERLOADED,
			rust_sched_numa_test_classify(100, 100, 0, 2, 1, 112));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_NUMA_TEST_NODE_HAS_SPARE,
			rust_sched_numa_test_classify(100, 0, 0, 0, 1, 112));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_NUMA_TEST_NODE_HAS_SPARE,
			rust_sched_numa_test_classify(100, 80, 80, 1, 1, 112));
	KUNIT_EXPECT_EQ(test, RUST_SCHED_NUMA_TEST_NODE_FULLY_BUSY,
			rust_sched_numa_test_classify(100, 90, 90, 1, 1, 112));

	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_load_too_imbalanced(
					 400, 400, 100, 100, 400, 400));
	KUNIT_EXPECT_TRUE(test, rust_sched_numa_test_load_too_imbalanced(
					400, 600, 100, 100, 500, 500));
	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_load_too_imbalanced(
					 400, 400, 100, 100, 400, 800));
	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_load_too_imbalanced(
					 800, 400, 200, 100, 800, 400));
}

static void sched_numa_budget_and_cpu_choice(struct kunit *test)
{
	struct rust_sched_numa_test_budget budget;

	budget = rust_sched_numa_test_update_scan_budget(100, 200, 30, 1);
	KUNIT_EXPECT_EQ(test, 70L, budget.pages);
	KUNIT_EXPECT_EQ(test, 170L, budget.virtual_pages);

	budget = rust_sched_numa_test_update_scan_budget(100, 200, 30, 0);
	KUNIT_EXPECT_EQ(test, 100L, budget.pages);
	KUNIT_EXPECT_EQ(test, 170L, budget.virtual_pages);

	budget = rust_sched_numa_test_update_scan_budget(100, 200, 150, 1);
	KUNIT_EXPECT_EQ(test, -50L, budget.pages);
	KUNIT_EXPECT_EQ(test, 50L, budget.virtual_pages);

	KUNIT_EXPECT_EQ(test, 5,
			rust_sched_numa_test_correct_idle_cpu(3, 5, false,
							      true));
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_numa_test_correct_idle_cpu(3, 5, true,
							      true));
	KUNIT_EXPECT_EQ(test, 3,
			rust_sched_numa_test_correct_idle_cpu(3, -1, false,
							      false));

	KUNIT_EXPECT_TRUE(test, rust_sched_numa_test_compare_stop(
					true, true, 5, true, false, 0, 0));
	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_compare_stop(
					 true, false, 5, true, false, 0, 0));
	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_compare_stop(
					 true, true, 5, false, false, 0, 0));
	KUNIT_EXPECT_TRUE(test, rust_sched_numa_test_compare_stop(
					false, false, -1, false, true, 2, 2));
	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_compare_stop(
					 false, false, -1, false, true, 3, 2));
	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_compare_stop(
					 false, false, -1, false, false, 2, 2));
}

static void sched_numa_direct_rollback(struct kunit *test)
{
	u32 count;

	rust_sched_numa_test_scope(true);
	rust_sched_numa_test_reset();
	rust_sched_numa_test_fail_next(RUST_SCHED_NUMA_TEST_ENTRY_MIGRATE,
				       RUST_SCHED_NUMA_TEST_STAGE_PROGRESS);
	rust_sched_numa_test_capture(true);
	KUNIT_EXPECT_EQ(test, -EINVAL, task_numa_migrate(NULL));
	rust_sched_numa_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_numa_test_failure_count());
	count = sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_MIGRATE,
				 RUST_SCHED_NUMA_TEST_STAGE_ROLLBACK);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_MIGRATE,
				 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE);
	KUNIT_EXPECT_EQ(test, 0, count);
	KUNIT_EXPECT_FALSE(test, rust_sched_numa_test_state_clear());

	rust_sched_numa_test_reset();
	rust_sched_numa_test_fail_next(
		RUST_SCHED_NUMA_TEST_ENTRY_SHOULD_MIGRATE,
		RUST_SCHED_NUMA_TEST_STAGE_ENTRY);
	rust_sched_numa_test_capture(true);
	KUNIT_EXPECT_TRUE(test, should_numa_migrate_memory(NULL, NULL, 0, 0));
	rust_sched_numa_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_numa_test_failure_count());
	KUNIT_EXPECT_GT(
		test,
		sched_numa_count(RUST_SCHED_NUMA_TEST_ENTRY_SHOULD_MIGRATE,
				 RUST_SCHED_NUMA_TEST_STAGE_ROLLBACK),
		0);

	rust_sched_numa_test_reset();
	rust_sched_numa_test_fail_next(RUST_SCHED_NUMA_TEST_ENTRY_GROUP_ID,
				       RUST_SCHED_NUMA_TEST_STAGE_PROGRESS);
	rust_sched_numa_test_capture(true);
	KUNIT_EXPECT_EQ(test, 0, task_numa_group_id(NULL));
	rust_sched_numa_test_capture(false);
	KUNIT_EXPECT_EQ(test, 1, rust_sched_numa_test_failure_count());
	rust_sched_numa_test_scope(false);
}

static void sched_numa_failure_matrix(struct kunit *test)
{
	u32 entry;
	u32 stage;
	u32 count;

	rust_sched_numa_test_scope(true);
	for (entry = RUST_SCHED_NUMA_TEST_ENTRY_ENQUEUE;
	     entry <= RUST_SCHED_NUMA_TEST_ENTRY_COUNT; entry++) {
		for (stage = RUST_SCHED_NUMA_TEST_STAGE_ENTRY;
		     stage <= RUST_SCHED_NUMA_TEST_STAGE_PROGRESS; stage++) {
			rust_sched_numa_test_reset();
			KUNIT_EXPECT_TRUE(test,
					  rust_sched_numa_test_state_clear());
			rust_sched_numa_test_fail_next(entry, stage);
			KUNIT_EXPECT_FALSE(test,
					   rust_sched_numa_test_state_clear());
			rust_sched_numa_test_exercise(entry);

			KUNIT_EXPECT_EQ(test, 1,
					rust_sched_numa_test_failure_count());
			count = sched_numa_count(
				entry, RUST_SCHED_NUMA_TEST_STAGE_ENTRY);
			KUNIT_EXPECT_EQ(test, 1, count);
			count = sched_numa_count(
				entry, RUST_SCHED_NUMA_TEST_STAGE_ROLLBACK);
			KUNIT_EXPECT_EQ(test, 1, count);
			count = sched_numa_count(
				entry, RUST_SCHED_NUMA_TEST_STAGE_COMPLETE);
			KUNIT_EXPECT_EQ(test, 0, count);
			if (stage == RUST_SCHED_NUMA_TEST_STAGE_PROGRESS) {
				count = sched_numa_count(
					entry,
					RUST_SCHED_NUMA_TEST_STAGE_PROGRESS);
				KUNIT_EXPECT_EQ(test, 1, count);
			}
		}
	}
	rust_sched_numa_test_scope(false);
}

static void sched_numa_stage_order(struct kunit *test)
{
	u32 entry;
	u32 count;

	rust_sched_numa_test_scope(true);
	rust_sched_numa_test_reset();
	rust_sched_numa_test_observe_all();
	for (entry = RUST_SCHED_NUMA_TEST_ENTRY_ENQUEUE;
	     entry <= RUST_SCHED_NUMA_TEST_ENTRY_COUNT; entry++) {
		count = sched_numa_count(entry,
					 RUST_SCHED_NUMA_TEST_STAGE_ENTRY);
		KUNIT_EXPECT_EQ_MSG(test, 1, count, "entry %u stage entry",
				    entry);
		count = sched_numa_count(entry,
					 RUST_SCHED_NUMA_TEST_STAGE_PROGRESS);
		KUNIT_EXPECT_EQ_MSG(test, 1, count, "entry %u stage progress",
				    entry);
		count = sched_numa_count(entry,
					 RUST_SCHED_NUMA_TEST_STAGE_COMPLETE);
		KUNIT_EXPECT_EQ_MSG(test, 1, count, "entry %u stage complete",
				    entry);
		count = sched_numa_count(entry,
					 RUST_SCHED_NUMA_TEST_STAGE_ROLLBACK);
		KUNIT_EXPECT_EQ(test, 0, count);
	}
	KUNIT_EXPECT_EQ(test, 0, rust_sched_numa_test_failure_count());
	rust_sched_numa_test_scope(false);
}
#endif

static struct kunit_case sched_numa_cases[] = {
	KUNIT_CASE(sched_numa_real_task),
	KUNIT_CASE(sched_numa_concurrent),
	KUNIT_CASE(sched_numa_repeat),
#if defined(CONFIG_RUST_SCHED_NUMA_BALANCE_STATE) && \
	defined(CONFIG_NUMA_BALANCING)
	KUNIT_CASE(sched_numa_scan_window_plan),
	KUNIT_CASE(sched_numa_scan_period_plan),
	KUNIT_CASE(sched_numa_account_and_weights),
	KUNIT_CASE(sched_numa_classify_and_load),
	KUNIT_CASE(sched_numa_budget_and_cpu_choice),
	KUNIT_CASE(sched_numa_direct_rollback),
	KUNIT_CASE(sched_numa_failure_matrix),
	KUNIT_CASE(sched_numa_stage_order),
#endif
	{}
};

static struct kunit_suite sched_numa_suite = {
	.name = "sched_numa_balance_state",
	.test_cases = sched_numa_cases,
};

kunit_test_suite(sched_numa_suite);
