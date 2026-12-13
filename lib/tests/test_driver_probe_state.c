// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/driver-probe-state-rust.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/sched.h>

enum driver_probe_test_stage {
	DRIVER_PROBE_TEST_ADMISSION,
	DRIVER_PROBE_TEST_SUPPLIERS,
	DRIVER_PROBE_TEST_RESOURCES,
	DRIVER_PROBE_TEST_BIND,
	DRIVER_PROBE_TEST_PINS,
	DRIVER_PROBE_TEST_DMA,
	DRIVER_PROBE_TEST_SYSFS,
	DRIVER_PROBE_TEST_ACTIVATION,
	DRIVER_PROBE_TEST_PROBE,
	DRIVER_PROBE_TEST_GROUPS,
	DRIVER_PROBE_TEST_SYNC,
	DRIVER_PROBE_TEST_CLEANUP,
	DRIVER_PROBE_TEST_BOUND,
};

enum driver_probe_test_failure {
	DRIVER_PROBE_TEST_FAIL_PINCTRL,
	DRIVER_PROBE_TEST_FAIL_SYSFS,
	DRIVER_PROBE_TEST_FAIL_PROBE,
	DRIVER_PROBE_TEST_FAIL_GROUPS,
	DRIVER_PROBE_TEST_FAIL_SYNC,
};

static atomic_t worker_count = ATOMIC_INIT(0);
static struct completion workers_done;

static int probe_state_worker(void *unused)
{
	int index;

	for (index = 0; index < 64; index++)
		rust_driver_probe_test_observe_concurrent();

	atomic_inc(&worker_count);
	complete(&workers_done);
	return 0;
}

static void driver_probe_state_test_normalize_success(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0, rust_driver_probe_test_normalize(-EAGAIN, 0));
	KUNIT_EXPECT_EQ(test, 0, rust_driver_probe_test_normalize(0, 0));
}

static void driver_probe_state_test_normalize_defer(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, EPROBE_DEFER,
			rust_driver_probe_test_normalize(0, -EPROBE_DEFER));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER,
			rust_driver_probe_test_normalize(-EAGAIN, -ENOENT));
}

static void driver_probe_state_test_normalize_error(struct kunit *test)
{
	int ret;

	KUNIT_EXPECT_EQ(test, EIO, rust_driver_probe_test_normalize(0, -EIO));
	ret = rust_driver_probe_test_normalize(0, -ENODEV);
	KUNIT_EXPECT_EQ(test, ENODEV, ret);
}

static void driver_probe_state_test_cleanup_order(struct kunit *test)
{
	u32 count;

	count = rust_driver_probe_test_unwind(DRIVER_PROBE_TEST_FAIL_PINCTRL);
	KUNIT_EXPECT_EQ(test, 0x6, count);
	count = rust_driver_probe_test_unwind(DRIVER_PROBE_TEST_FAIL_SYSFS);
	KUNIT_EXPECT_EQ(test, 0x1e, count);
	count = rust_driver_probe_test_unwind(DRIVER_PROBE_TEST_FAIL_PROBE);
	KUNIT_EXPECT_EQ(test, 0x3e, count);
	count = rust_driver_probe_test_unwind(DRIVER_PROBE_TEST_FAIL_GROUPS);
	KUNIT_EXPECT_EQ(test, 0x7e, count);
	count = rust_driver_probe_test_unwind(DRIVER_PROBE_TEST_FAIL_SYNC);
	KUNIT_EXPECT_EQ(test, 0x7e, count);
}

static void driver_probe_state_test_failure_one_shot(struct kunit *test)
{
	bool ret;

	rust_driver_probe_test_reset();
	rust_driver_probe_test_fail_next(DRIVER_PROBE_TEST_PROBE);

	ret = rust_driver_probe_test_take_failure(DRIVER_PROBE_TEST_PROBE);
	KUNIT_EXPECT_TRUE(test, ret);
	ret = rust_driver_probe_test_take_failure(DRIVER_PROBE_TEST_PROBE);
	KUNIT_EXPECT_FALSE(test, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_driver_probe_test_failure_count());
}

static void driver_probe_state_test_stage_count(struct kunit *test)
{
	u32 count;

	rust_driver_probe_test_reset();
	rust_driver_probe_test_observe_concurrent();

	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_ADMISSION);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_PROBE);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_BOUND);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_CLEANUP);
	KUNIT_EXPECT_EQ(test, 0, count);
	count = rust_driver_probe_test_count(U32_MAX);
	KUNIT_EXPECT_EQ(test, 0, count);
}

static void driver_probe_state_test_reset_counters(struct kunit *test)
{
	bool ret;
	u32 count;

	rust_driver_probe_test_fail_next(DRIVER_PROBE_TEST_DMA);
	ret = rust_driver_probe_test_take_failure(DRIVER_PROBE_TEST_DMA);
	KUNIT_EXPECT_TRUE(test, ret);
	rust_driver_probe_test_reset();

	KUNIT_EXPECT_EQ(test, 0, rust_driver_probe_test_failure_count());
	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_DMA);
	KUNIT_EXPECT_EQ(test, 0, count);
}

static void driver_probe_state_test_concurrent_workers(struct kunit *test)
{
	struct task_struct *tasks[4];
	u32 count;
	int index;

	rust_driver_probe_test_reset();
	atomic_set(&worker_count, 0);
	init_completion(&workers_done);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(probe_state_worker, NULL,
					   "driver-probe-worker-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_done);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&worker_count));
	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_ADMISSION);
	KUNIT_EXPECT_EQ(test, 256, count);
	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_PROBE);
	KUNIT_EXPECT_EQ(test, 256, count);
	count = rust_driver_probe_test_count(DRIVER_PROBE_TEST_BOUND);
	KUNIT_EXPECT_EQ(test, 256, count);
}

static struct kunit_case driver_probe_state_test_cases[] = {
	KUNIT_CASE(driver_probe_state_test_normalize_success),
	KUNIT_CASE(driver_probe_state_test_normalize_defer),
	KUNIT_CASE(driver_probe_state_test_normalize_error),
	KUNIT_CASE(driver_probe_state_test_cleanup_order),
	KUNIT_CASE(driver_probe_state_test_failure_one_shot),
	KUNIT_CASE(driver_probe_state_test_stage_count),
	KUNIT_CASE(driver_probe_state_test_reset_counters),
	KUNIT_CASE(driver_probe_state_test_concurrent_workers),
	{}
};

static struct kunit_suite driver_probe_state_test_suite = {
	.name = "driver_probe_state",
	.test_cases = driver_probe_state_test_cases,
};

kunit_test_suite(driver_probe_state_test_suite);
