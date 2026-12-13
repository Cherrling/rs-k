// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/clocksource-watchdog-state-rust.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#define CLOCKSOURCE_WD_TEST_WORKERS 4
#define CLOCKSOURCE_WD_TEST_ROUNDS 256

struct clocksource_wd_test_worker {
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct clocksource_wd_test_workers {
	struct completion go;
	struct clocksource_wd_test_worker worker[CLOCKSOURCE_WD_TEST_WORKERS];
	struct task_struct *task[CLOCKSOURCE_WD_TEST_WORKERS];
};

static bool clocksource_wd_test_frequency(u64 readout, u64 wd_delta,
					  u64 cs_delta, unsigned int shift)
{
	return clocksource_watchdog_test_frequency(readout, wd_delta, cs_delta,
						   1000000, 1000000, shift);
}

static void clocksource_wd_test_frequency_limits(struct kunit *test)
{
	KUNIT_EXPECT_TRUE(test,
			  clocksource_wd_test_frequency(100, 1000, 1000, 8));
	KUNIT_EXPECT_TRUE(test,
			  clocksource_wd_test_frequency(100, 1100, 1000, 8));
	KUNIT_EXPECT_TRUE(test,
			  clocksource_wd_test_frequency(100, 1000, 1100, 8));
	KUNIT_EXPECT_FALSE(test,
			   clocksource_wd_test_frequency(50001, 1000, 1000, 8));
	KUNIT_EXPECT_FALSE(test, clocksource_wd_test_frequency(100, 2000001,
							       1000, 8));
	KUNIT_EXPECT_FALSE(test,
			   clocksource_wd_test_frequency(100, 1000, 9000, 8));
	KUNIT_EXPECT_FALSE(test,
			   clocksource_wd_test_frequency(100, 2000, 1000, 11));
}

static void clocksource_wd_test_source_state(struct kunit *test)
{
	struct clocksource cs = {
		.name = "watchdog-state-source",
		.flags = CLOCK_SOURCE_WDTEST_PERCPU,
	};
	struct list_head head;

	INIT_LIST_HEAD(&cs.wd_list);
	KUNIT_EXPECT_TRUE(test, clocksource_watchdog_test_node_empty(&cs));
	INIT_LIST_HEAD(&head);
	list_add(&cs.wd_list, &head);
	KUNIT_EXPECT_FALSE(test, clocksource_watchdog_test_node_empty(&cs));
	list_del_init(&cs.wd_list);

	KUNIT_EXPECT_EQ(test, WD_SUCCESS,
			clocksource_watchdog_test_frequency_result(&cs));
}

static void clocksource_wd_test_result_actions(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0, clocksource_watchdog_test_result(WD_SUCCESS));
	KUNIT_EXPECT_EQ(test, 1,
			clocksource_watchdog_test_result(WD_FREQ_NO_WATCHDOG));
	KUNIT_EXPECT_EQ(test, 1,
			clocksource_watchdog_test_result(WD_FREQ_RESET));
	KUNIT_EXPECT_EQ(test, 2,
			clocksource_watchdog_test_result(WD_FREQ_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 3,
			clocksource_watchdog_test_result(WD_FREQ_SKEWED));
	KUNIT_EXPECT_EQ(test, 4,
			clocksource_watchdog_test_result(WD_CPU_TIMEOUT));
	KUNIT_EXPECT_EQ(test, 3,
			clocksource_watchdog_test_result(WD_CPU_SKEWED));
}

static void clocksource_wd_test_remote_timeout(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 50000,
			clocksource_watchdog_test_remote_timeout(1, 10));
	KUNIT_EXPECT_EQ(test, 50000,
			clocksource_watchdog_test_remote_timeout(2, 10));
	KUNIT_EXPECT_EQ(test, 100000,
			clocksource_watchdog_test_remote_timeout(2, 20));
	KUNIT_EXPECT_EQ(test, 500000,
			clocksource_watchdog_test_remote_timeout(2, 200));
}

static void clocksource_wd_test_unstable_idempotent(struct kunit *test)
{
	struct clocksource cs = {
		.name = "watchdog-kunit",
	};

	INIT_LIST_HEAD(&cs.list);
	INIT_LIST_HEAD(&cs.wd_list);
	cs.rating = 10;
	cs.flags = CLOCK_SOURCE_IS_CONTINUOUS | CLOCK_SOURCE_MUST_VERIFY |
		   CLOCK_SOURCE_VALID_FOR_HRES | CLOCK_SOURCE_WATCHDOG;

	clocksource_mark_unstable(&cs);
	KUNIT_EXPECT_TRUE(test, cs.flags & CLOCK_SOURCE_UNSTABLE);
	KUNIT_EXPECT_FALSE(test, cs.flags & CLOCK_SOURCE_VALID_FOR_HRES);
	KUNIT_EXPECT_FALSE(test, cs.flags & CLOCK_SOURCE_WATCHDOG);
	KUNIT_EXPECT_EQ(test, 0, cs.rating);

	clocksource_mark_unstable(&cs);
	KUNIT_EXPECT_TRUE(test, cs.flags & CLOCK_SOURCE_UNSTABLE);
	KUNIT_EXPECT_EQ(test, 0, cs.rating);
}

static int clocksource_wd_test_worker(void *data)
{
	struct clocksource_wd_test_worker *worker = data;
	int round;

	complete(&worker->started);
	wait_for_completion(worker->go);

	for (round = 0; round < CLOCKSOURCE_WD_TEST_ROUNDS; round++) {
		if (!clocksource_wd_test_frequency(100, round * 100,
						   round * 100,
						   (round & 1) ? 8 : 11)) {
			worker->ret = -EINVAL;
			break;
		}
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return worker->ret;
}

static void clocksource_wd_test_stop_workers(void *data)
{
	struct clocksource_wd_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < CLOCKSOURCE_WD_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void clocksource_wd_test_concurrent_policy(struct kunit *test)
{
	struct clocksource_wd_test_workers *workers;
	int ret;
	int i;

	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, clocksource_wd_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (i = 0; i < CLOCKSOURCE_WD_TEST_WORKERS; i++) {
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
		workers->worker[i].go = &workers->go;
		workers->task[i] = kthread_create(clocksource_wd_test_worker,
						  &workers->worker[i],
						  "clocksource-wd-test-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < CLOCKSOURCE_WD_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);

	for (i = 0; i < CLOCKSOURCE_WD_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		ret = kthread_stop(workers->task[i]);
		workers->task[i] = NULL;
		KUNIT_EXPECT_EQ(test, 0, ret);
	}
	kunit_remove_action(test, clocksource_wd_test_stop_workers, workers);
}

#ifdef CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE
static void clocksource_wd_test_native_failures(struct kunit *test)
{
	unsigned int stage;

	rust_clocksource_wd_test_reset();
	for (stage = 0; stage < RUST_CLOCKSOURCE_WD_STAGE_COUNT; stage++) {
		rust_clocksource_wd_test_fail_next(stage);
		KUNIT_EXPECT_TRUE(test,
				  rust_clocksource_wd_test_take_failure(stage));
	}
	KUNIT_EXPECT_EQ(test, RUST_CLOCKSOURCE_WD_STAGE_COUNT,
			rust_clocksource_wd_test_failure_count());
}

static void clocksource_wd_test_native_stages(struct kunit *test)
{
	unsigned int stage;

	rust_clocksource_wd_test_reset();
	rust_clocksource_wd_test_observe_all();
	for (stage = 0; stage < RUST_CLOCKSOURCE_WD_STAGE_COUNT; stage++)
		KUNIT_EXPECT_GE(test, rust_clocksource_wd_test_count(stage), 1);
}
#endif

static struct kunit_case clocksource_wd_test_cases[] = {
	KUNIT_CASE(clocksource_wd_test_frequency_limits),
	KUNIT_CASE(clocksource_wd_test_source_state),
	KUNIT_CASE(clocksource_wd_test_result_actions),
	KUNIT_CASE(clocksource_wd_test_remote_timeout),
	KUNIT_CASE(clocksource_wd_test_unstable_idempotent),
	KUNIT_CASE(clocksource_wd_test_concurrent_policy),
#ifdef CONFIG_RUST_CLOCKSOURCE_WATCHDOG_STATE
	KUNIT_CASE(clocksource_wd_test_native_failures),
	KUNIT_CASE(clocksource_wd_test_native_stages),
#endif
	{}
};

static struct kunit_suite clocksource_wd_test_suite = {
	.name = "clocksource_watchdog_state",
	.test_cases = clocksource_wd_test_cases,
};

kunit_test_suite(clocksource_wd_test_suite);

MODULE_DESCRIPTION("KUnit tests for clocksource watchdog state");
MODULE_LICENSE("GPL");
