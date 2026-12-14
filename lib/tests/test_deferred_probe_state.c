// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/deferred-probe-state-rust.h>
#include <linux/device.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/limits.h>

enum deferred_probe_test_stage {
	DEFERRED_PROBE_TEST_ADD,
	DEFERRED_PROBE_TEST_DEL,
	DEFERRED_PROBE_TEST_TRIGGER,
	DEFERRED_PROBE_TEST_BLOCK,
	DEFERRED_PROBE_TEST_UNBLOCK,
	DEFERRED_PROBE_TEST_REASON,
	DEFERRED_PROBE_TEST_CHECK_STATE,
	DEFERRED_PROBE_TEST_EXTEND_TIMEOUT,
	DEFERRED_PROBE_TEST_WORK,
	DEFERRED_PROBE_TEST_TIMEOUT_WORK,
	DEFERRED_PROBE_TEST_INIT,
	DEFERRED_PROBE_TEST_RETRY,
	DEFERRED_PROBE_TEST_RETRIGGER,
	DEFERRED_PROBE_TEST_STAGE_COUNT,
};

enum deferred_probe_test_node_state {
	DEFERRED_PROBE_TEST_NODE_UNLINKED,
	DEFERRED_PROBE_TEST_NODE_PENDING,
	DEFERRED_PROBE_TEST_NODE_ACTIVE,
};

struct deferred_probe_test_ctx {
	struct device *dev;
};

static atomic_t worker_count = ATOMIC_INIT(0);
static struct completion workers_done;

static void deferred_probe_test_device_unregister(void *data)
{
	root_device_unregister(data);
}

static int deferred_probe_state_test_init(struct kunit *test)
{
	struct deferred_probe_test_ctx *ctx;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx);

	ctx->dev = root_device_register("deferred-probe-state-kunit");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->dev);
	ret = kunit_add_action_or_reset(
		test, deferred_probe_test_device_unregister, ctx->dev);
	KUNIT_ASSERT_EQ(test, ret, 0);

	test->priv = ctx;
	return 0;
}

static int deferred_probe_queue_worker(void *unused)
{
	struct kunit *test = unused;
	struct deferred_probe_test_ctx *ctx = test->priv;
	int index;

	for (index = 0; index < 64; index++) {
		driver_deferred_probe_add(ctx->dev);
		driver_deferred_probe_del(ctx->dev);
	}

	atomic_inc(&worker_count);
	complete(&workers_done);
	return 0;
}

static int deferred_probe_observe_worker(void *unused)
{
	int index;

	for (index = 0; index < 64; index++)
		rust_deferred_probe_test_observe_concurrent();

	atomic_inc(&worker_count);
	complete(&workers_done);
	return 0;
}

static void deferred_probe_state_test_check_state(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, -ENODEV,
			rust_deferred_probe_test_check_state(false, true, 10));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER,
			rust_deferred_probe_test_check_state(false, false, 10));
	KUNIT_EXPECT_EQ(test, -ETIMEDOUT,
			rust_deferred_probe_test_check_state(true, true, 0));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER,
			rust_deferred_probe_test_check_state(true, true, 10));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER,
			rust_deferred_probe_test_check_state(true, false, 0));
}

static void deferred_probe_state_test_trigger_decisions(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_deferred_probe_test_should_trigger(false));
	KUNIT_EXPECT_TRUE(test, rust_deferred_probe_test_should_trigger(true));
	KUNIT_EXPECT_FALSE(
		test, rust_deferred_probe_test_should_retrigger(4, 4, false));
	KUNIT_EXPECT_TRUE(
		test, rust_deferred_probe_test_should_retrigger(4, 5, false));
	KUNIT_EXPECT_FALSE(
		test, rust_deferred_probe_test_should_retrigger(4, 5, true));
}

static void deferred_probe_state_test_timeout_decisions(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test,
			   rust_deferred_probe_test_should_schedule_timeout(0));
	KUNIT_EXPECT_FALSE(
		test, rust_deferred_probe_test_should_schedule_timeout(-1));
	KUNIT_EXPECT_TRUE(test,
			  rust_deferred_probe_test_should_schedule_timeout(30));
	KUNIT_EXPECT_FALSE(
		test, rust_deferred_probe_test_should_extend_timeout(false));
	KUNIT_EXPECT_TRUE(test,
			  rust_deferred_probe_test_should_extend_timeout(true));
}

static void deferred_probe_state_test_queue_membership(struct kunit *test)
{
	struct deferred_probe_test_ctx *ctx = test->priv;

	rust_deferred_probe_test_set_can_match(ctx->dev);
	driver_deferred_probe_add(ctx->dev);
	driver_deferred_probe_add(ctx->dev);
	KUNIT_EXPECT_EQ(test, DEFERRED_PROBE_TEST_NODE_PENDING,
			rust_deferred_probe_test_node_state(ctx->dev));

	driver_deferred_probe_del(ctx->dev);
	KUNIT_EXPECT_EQ(test, DEFERRED_PROBE_TEST_NODE_UNLINKED,
			rust_deferred_probe_test_node_state(ctx->dev));
}

static void deferred_probe_state_test_nonmatching_device(struct kunit *test)
{
	struct deferred_probe_test_ctx *ctx = test->priv;

	dev_clear_can_match(ctx->dev);
	driver_deferred_probe_add(ctx->dev);
	KUNIT_EXPECT_EQ(test, DEFERRED_PROBE_TEST_NODE_UNLINKED,
			rust_deferred_probe_test_node_state(ctx->dev));
}

static void deferred_probe_state_test_reason_lifetime(struct kunit *test)
{
	struct deferred_probe_test_ctx *ctx = test->priv;

	rust_deferred_probe_test_set_can_match(ctx->dev);
	driver_deferred_probe_add(ctx->dev);
	rust_deferred_probe_test_set_reason(ctx->dev, "supplier is not ready");
	KUNIT_EXPECT_TRUE(test, rust_deferred_probe_test_reason_equal(
					ctx->dev, "supplier is not ready"));

	driver_deferred_probe_del(ctx->dev);
	KUNIT_EXPECT_FALSE(test, rust_deferred_probe_test_reason_equal(
					 ctx->dev, "supplier is not ready"));
}

static void deferred_probe_state_test_production_check(struct kunit *test)
{
	struct deferred_probe_test_ctx *ctx = test->priv;
	bool valid;
	int ret;

	ret = driver_deferred_probe_check_state(ctx->dev);
	valid = ret == -ENODEV || ret == -ETIMEDOUT || ret == -EPROBE_DEFER;
	KUNIT_EXPECT_TRUE(test, valid);
}

static void
deferred_probe_state_test_production_failure_injection(struct kunit *test)
{
	struct deferred_probe_test_ctx *ctx = test->priv;
	u32 count = 0;
	int ret;

	rust_deferred_probe_test_reset();
	rust_deferred_probe_test_set_can_match(ctx->dev);

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_ADD);
	driver_deferred_probe_add(ctx->dev);
	KUNIT_EXPECT_EQ(test, DEFERRED_PROBE_TEST_NODE_UNLINKED,
			rust_deferred_probe_test_node_state(ctx->dev));
	count++;

	driver_deferred_probe_add(ctx->dev);
	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_DEL);
	driver_deferred_probe_del(ctx->dev);
	KUNIT_EXPECT_EQ(test, DEFERRED_PROBE_TEST_NODE_PENDING,
			rust_deferred_probe_test_node_state(ctx->dev));
	driver_deferred_probe_del(ctx->dev);
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_TRIGGER);
	driver_deferred_probe_trigger();
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_BLOCK);
	device_block_probing();
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_UNBLOCK);
	device_unblock_probing();
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_REASON);
	rust_deferred_probe_test_set_reason(ctx->dev, "%s", "ignored reason");
	KUNIT_EXPECT_FALSE(test, rust_deferred_probe_test_reason_equal(
					 ctx->dev, "ignored reason"));
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_CHECK_STATE);
	ret = driver_deferred_probe_check_state(ctx->dev);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, ret);
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_EXTEND_TIMEOUT);
	deferred_probe_extend_timeout();
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_WORK);
	deferred_probe_work_func(NULL);
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_TIMEOUT_WORK);
	deferred_probe_timeout_work_func(NULL);
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_INIT);
	ret = deferred_probe_initcall();
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	count++;

	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_RETRIGGER);
	driver_deferred_probe_retrigger(0);
	count++;

	KUNIT_EXPECT_EQ(test, count, rust_deferred_probe_test_failure_count());
}

static void deferred_probe_state_test_failure_one_shot(struct kunit *test)
{
	u32 stage;

	for (stage = 0; stage < DEFERRED_PROBE_TEST_STAGE_COUNT; stage++) {
		rust_deferred_probe_test_reset();
		rust_deferred_probe_test_fail_next(stage);
		KUNIT_EXPECT_TRUE(test, rust_deferred_probe_test_stage(stage));
		KUNIT_EXPECT_FALSE(test, rust_deferred_probe_test_stage(stage));
		KUNIT_EXPECT_EQ(test, 1,
				rust_deferred_probe_test_failure_count());
	}
}

static void deferred_probe_state_test_stage_coverage(struct kunit *test)
{
	u32 stage;

	rust_deferred_probe_test_reset();
	for (stage = 0; stage < DEFERRED_PROBE_TEST_STAGE_COUNT; stage++) {
		KUNIT_EXPECT_FALSE(test, rust_deferred_probe_test_stage(stage));
		KUNIT_EXPECT_EQ(test, 1, rust_deferred_probe_test_count(stage));
	}

	KUNIT_EXPECT_EQ(test, 0, rust_deferred_probe_test_count(U32_MAX));
	KUNIT_EXPECT_FALSE(test, rust_deferred_probe_test_stage(U32_MAX));
}

static void deferred_probe_state_test_reset_counters(struct kunit *test)
{
	rust_deferred_probe_test_fail_next(DEFERRED_PROBE_TEST_WORK);
	KUNIT_EXPECT_TRUE(
		test, rust_deferred_probe_test_stage(DEFERRED_PROBE_TEST_WORK));
	rust_deferred_probe_test_reset();

	KUNIT_EXPECT_EQ(test, 0, rust_deferred_probe_test_failure_count());
	KUNIT_EXPECT_EQ(
		test, 0,
		rust_deferred_probe_test_count(DEFERRED_PROBE_TEST_WORK));
}

static void deferred_probe_state_test_concurrent_queue(struct kunit *test)
{
	struct deferred_probe_test_ctx *ctx = test->priv;
	struct task_struct *tasks[4];
	int index;

	rust_deferred_probe_test_set_can_match(ctx->dev);
	rust_deferred_probe_test_reset();
	atomic_set(&worker_count, 0);
	init_completion(&workers_done);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(deferred_probe_queue_worker, test,
					   "deferred-probe-worker-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_done);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&worker_count));
	KUNIT_EXPECT_EQ(
		test, 256,
		rust_deferred_probe_test_count(DEFERRED_PROBE_TEST_ADD));
	KUNIT_EXPECT_EQ(
		test, 256,
		rust_deferred_probe_test_count(DEFERRED_PROBE_TEST_DEL));
	KUNIT_EXPECT_EQ(test, DEFERRED_PROBE_TEST_NODE_UNLINKED,
			rust_deferred_probe_test_node_state(ctx->dev));
}

static void deferred_probe_state_test_concurrent_stage_count(struct kunit *test)
{
	struct task_struct *tasks[4];
	int index;

	rust_deferred_probe_test_reset();
	atomic_set(&worker_count, 0);
	init_completion(&workers_done);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(deferred_probe_observe_worker, test,
					   "deferred-observe-worker-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_done);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&worker_count));
	KUNIT_EXPECT_EQ(
		test, 256,
		rust_deferred_probe_test_count(DEFERRED_PROBE_TEST_ADD));
	KUNIT_EXPECT_EQ(
		test, 256,
		rust_deferred_probe_test_count(DEFERRED_PROBE_TEST_DEL));
	KUNIT_EXPECT_EQ(
		test, 256,
		rust_deferred_probe_test_count(DEFERRED_PROBE_TEST_RETRY));
}

static struct kunit_case deferred_probe_state_test_cases[] = {
	KUNIT_CASE(deferred_probe_state_test_check_state),
	KUNIT_CASE(deferred_probe_state_test_trigger_decisions),
	KUNIT_CASE(deferred_probe_state_test_timeout_decisions),
	KUNIT_CASE(deferred_probe_state_test_queue_membership),
	KUNIT_CASE(deferred_probe_state_test_nonmatching_device),
	KUNIT_CASE(deferred_probe_state_test_reason_lifetime),
	KUNIT_CASE(deferred_probe_state_test_production_check),
	KUNIT_CASE(deferred_probe_state_test_production_failure_injection),
	KUNIT_CASE(deferred_probe_state_test_failure_one_shot),
	KUNIT_CASE(deferred_probe_state_test_stage_coverage),
	KUNIT_CASE(deferred_probe_state_test_reset_counters),
	KUNIT_CASE(deferred_probe_state_test_concurrent_queue),
	KUNIT_CASE(deferred_probe_state_test_concurrent_stage_count),
	{}
};

static struct kunit_suite deferred_probe_state_test_suite = {
	.name = "deferred-probe-state",
	.init = deferred_probe_state_test_init,
	.test_cases = deferred_probe_state_test_cases,
};

kunit_test_suite(deferred_probe_state_test_suite);
