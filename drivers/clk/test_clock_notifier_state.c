// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/device.h>
#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/clk-provider.h>
#include <linux/clk.h>
#include <linux/clock-notifier-state-rust.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/device.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/sched.h>

#define CLOCK_NOTIFIER_TEST_BLOCKS 4
#define CLOCK_NOTIFIER_TEST_WORKERS 4
#define CLOCK_NOTIFIER_TEST_ROUNDS 64
#define CLOCK_NOTIFIER_TEST_TIMEOUT (30 * HZ)

struct clock_notifier_test_block {
	struct notifier_block nb;
	atomic_t calls;
	atomic_t result;
	unsigned long last_action;
	unsigned long last_old_rate;
	unsigned long last_new_rate;
	bool registered;
};

struct clock_notifier_test_clock {
	struct clk_hw hw;
	unsigned long rate;
	struct clk_init_data init;
	char name[128];
	struct clock_notifier_test_block blocks[CLOCK_NOTIFIER_TEST_BLOCKS];
	bool clock_registered;
};

static atomic_t clock_notifier_test_clock_id = ATOMIC_INIT(0);

static unsigned long clock_notifier_test_recalc_rate(struct clk_hw *hw,
						     unsigned long parent_rate)
{
	struct clock_notifier_test_clock *ctx =
		container_of(hw, struct clock_notifier_test_clock, hw);

	return ctx->rate;
}

static int clock_notifier_test_determine_rate(struct clk_hw *hw,
					      struct clk_rate_request *req)
{
	return 0;
}

static int clock_notifier_test_set_rate(struct clk_hw *hw, unsigned long rate,
					unsigned long parent_rate)
{
	struct clock_notifier_test_clock *ctx =
		container_of(hw, struct clock_notifier_test_clock, hw);

	ctx->rate = rate;
	return 0;
}

static const struct clk_ops clock_notifier_test_ops = {
	.recalc_rate = clock_notifier_test_recalc_rate,
	.determine_rate = clock_notifier_test_determine_rate,
	.set_rate = clock_notifier_test_set_rate,
};

static int clock_notifier_test_callback(struct notifier_block *nb,
					unsigned long action, void *data)
{
	struct clock_notifier_test_block *block =
		container_of(nb, struct clock_notifier_test_block, nb);
	struct clk_notifier_data *notifier_data = data;

	atomic_inc(&block->calls);
	block->last_action = action;
	block->last_old_rate = notifier_data->old_rate;
	block->last_new_rate = notifier_data->new_rate;
	return atomic_read(&block->result);
}

static void
clock_notifier_test_block_init(struct clock_notifier_test_clock *ctx,
			       struct clock_notifier_test_block *block,
			       int result)
{
	memset(block, 0, sizeof(*block));
	block->nb.notifier_call = clock_notifier_test_callback;
	atomic_set(&block->calls, 0);
	atomic_set(&block->result, result);
	block->registered = false;
}

static int
clock_notifier_test_block_register(struct clock_notifier_test_clock *ctx,
				   struct clock_notifier_test_block *block)
{
	int ret;

	ret = clk_notifier_register(ctx->hw.clk, &block->nb);
	if (!ret)
		block->registered = true;
	return ret;
}

static void
clock_notifier_test_expect_duplicate(struct kunit *test,
				     struct clock_notifier_test_clock *ctx,
				     struct clock_notifier_test_block *block)
{
	int ret;

	kunit_warning_suppress(test)
	{
		ret = clk_notifier_register(ctx->hw.clk, &block->nb);
		KUNIT_EXPECT_EQ(test, -EEXIST, ret);
		KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
}

static int
clock_notifier_test_block_unregister(struct clock_notifier_test_clock *ctx,
				     struct clock_notifier_test_block *block)
{
	int ret;

	ret = clk_notifier_unregister(ctx->hw.clk, &block->nb);
	if (!ret)
		block->registered = false;
	return ret;
}

static void clock_notifier_test_context_cleanup(void *data)
{
	struct clock_notifier_test_clock *ctx = data;
	unsigned int index;

	if (!ctx->clock_registered)
		return;

	for (index = 0; index < CLOCK_NOTIFIER_TEST_BLOCKS; index++)
		if (ctx->blocks[index].registered)
			clk_notifier_unregister(ctx->hw.clk,
						&ctx->blocks[index].nb);

	clk_hw_unregister(&ctx->hw);
}

static struct clock_notifier_test_clock *
clock_notifier_test_clock_create(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	unsigned int id;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	if (!ctx)
		return ERR_PTR(-ENOMEM);

	id = atomic_inc_return(&clock_notifier_test_clock_id);
	snprintf(ctx->name, sizeof(ctx->name), "clock-notifier-%s-%u",
		 test->name, id);
	ctx->rate = 1000000;
	ctx->init.name = ctx->name;
	ctx->init.ops = &clock_notifier_test_ops;
	ctx->hw.init = &ctx->init;

	ret = kunit_add_action_or_reset(
		test, clock_notifier_test_context_cleanup, ctx);
	if (ret)
		return ERR_PTR(ret);

	ret = clk_hw_register(NULL, &ctx->hw);
	if (ret)
		return ERR_PTR(ret);

	ctx->clock_registered = true;
	return ctx;
}

static void clock_notifier_test_case_lifecycle(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *first, *second, *missing;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	first = &ctx->blocks[0];
	second = &ctx->blocks[1];
	missing = &ctx->blocks[2];
	clock_notifier_test_block_init(ctx, first, NOTIFY_OK);
	clock_notifier_test_block_init(ctx, second, NOTIFY_OK);
	clock_notifier_test_block_init(ctx, missing, NOTIFY_OK);

	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, first));
	clock_notifier_test_expect_duplicate(test, ctx, first);
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 1U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, second));
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 2U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif

	KUNIT_EXPECT_EQ(test, -ENOENT,
			clock_notifier_test_block_unregister(ctx, missing));
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, first));
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 1U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, second));
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif
	KUNIT_EXPECT_EQ(test, -ENOENT,
			clock_notifier_test_block_unregister(ctx, first));
}

static void clock_notifier_test_case_dispatch(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;
	int calls;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, block));

	calls = atomic_read(&block->calls);
	KUNIT_ASSERT_EQ(test, 0, clk_set_rate(ctx->hw.clk, 2000000));
	KUNIT_EXPECT_EQ(test, calls + 2, atomic_read(&block->calls));
	KUNIT_EXPECT_EQ(test, POST_RATE_CHANGE, block->last_action);
	KUNIT_EXPECT_EQ(test, 1000000UL, block->last_old_rate);
	KUNIT_EXPECT_EQ(test, 2000000UL, block->last_new_rate);
	KUNIT_EXPECT_EQ(test, 2000000UL, clk_hw_get_rate(&ctx->hw));

	atomic_set(&block->result, NOTIFY_STOP);
	calls = atomic_read(&block->calls);
	KUNIT_EXPECT_EQ(test, -EBUSY, clk_set_rate(ctx->hw.clk, 3000000));
	KUNIT_EXPECT_EQ(test, calls + 2, atomic_read(&block->calls));
	KUNIT_EXPECT_EQ(test, ABORT_RATE_CHANGE, block->last_action);
	KUNIT_EXPECT_EQ(test, 2000000UL, block->last_old_rate);
	KUNIT_EXPECT_EQ(test, 3000000UL, block->last_new_rate);
	KUNIT_EXPECT_EQ(test, 2000000UL, clk_hw_get_rate(&ctx->hw));

	KUNIT_EXPECT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, block));
}

static void clock_notifier_test_case_error_paths(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;
	struct device *dev;

	KUNIT_EXPECT_EQ(test, -EINVAL, clk_notifier_register(NULL, NULL));
	KUNIT_EXPECT_EQ(test, -EINVAL, clk_notifier_unregister(NULL, NULL));

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	KUNIT_EXPECT_EQ(test, -EINVAL, clk_notifier_register(NULL, &block->nb));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			clk_notifier_unregister(ctx->hw.clk, NULL));
	KUNIT_EXPECT_EQ(test, -ENOENT,
			clk_notifier_unregister(ctx->hw.clk, &block->nb));

	dev = kunit_device_register(test, "clock-notifier-errors");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_EXPECT_EQ(test, -EINVAL,
			devm_clk_notifier_register(dev, NULL, &block->nb));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			devm_clk_notifier_register(dev, ctx->hw.clk, NULL));
}

static void clock_notifier_test_case_final_cleanup(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;
	int calls;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, block));
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, block));
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif

	calls = atomic_read(&block->calls);
	KUNIT_EXPECT_EQ(test, 0, clk_set_rate(ctx->hw.clk, 4000000));
	KUNIT_EXPECT_EQ(test, calls, atomic_read(&block->calls));
	KUNIT_EXPECT_EQ(test, -ENOENT,
			clk_notifier_unregister(ctx->hw.clk, &block->nb));

	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, block));
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, block));
}

static void clock_notifier_test_case_devm(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;
	struct device *dev;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	dev = kunit_device_register(test, "clock-notifier-devm");
	KUNIT_ASSERT_NOT_NULL(test, dev);

	KUNIT_ASSERT_EQ(test, 0,
			devm_clk_notifier_register(dev, ctx->hw.clk,
						   &block->nb));
	block->registered = true;
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 1U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif

	kunit_device_unregister(test, dev);
	block->registered = false;
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif
	KUNIT_EXPECT_EQ(test, -ENOENT,
			clk_notifier_unregister(ctx->hw.clk, &block->nb));
}

struct clock_notifier_test_worker_set;

struct clock_notifier_test_worker {
	struct task_struct *task;
	struct completion complete;
	struct clock_notifier_test_worker_set *set;
	struct clock_notifier_test_clock *clock;
	struct clock_notifier_test_block *block;
	unsigned int index;
};

struct clock_notifier_test_worker_set {
	struct clock_notifier_test_worker workers[CLOCK_NOTIFIER_TEST_WORKERS];
	atomic_t done;
	atomic_t errors;
};

static int clock_notifier_test_worker(void *data)
{
	struct clock_notifier_test_worker *worker = data;
	struct clock_notifier_test_worker_set *set = worker->set;
	unsigned int round;

	for (round = 0; round < CLOCK_NOTIFIER_TEST_ROUNDS; round++) {
		int ret;

		ret = clock_notifier_test_block_register(worker->clock,
							 worker->block);
		if (ret) {
			atomic_inc(&set->errors);
			continue;
		}

		ret = clk_set_rate(worker->clock->hw.clk,
				   5000000 + worker->index * 1000 + round);
		if (ret)
			atomic_inc(&set->errors);

		ret = clock_notifier_test_block_unregister(worker->clock,
							   worker->block);
		if (ret)
			atomic_inc(&set->errors);
	}

	atomic_inc(&set->done);
	complete(&worker->complete);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void clock_notifier_test_stop_workers(void *data)
{
	struct clock_notifier_test_worker_set *set = data;
	unsigned int index;

	for (index = 0; index < CLOCK_NOTIFIER_TEST_WORKERS; index++) {
		if (!set->workers[index].task ||
		    IS_ERR(set->workers[index].task))
			continue;
		kthread_stop(set->workers[index].task);
	}
}

static void clock_notifier_test_case_concurrent(struct kunit *test)
{
	struct clock_notifier_test_worker_set *set;
	struct clock_notifier_test_clock *ctx;
	unsigned long timeout;
	unsigned int index;
	int ret;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	if (num_online_cpus() < CLOCK_NOTIFIER_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}

	set = kunit_kzalloc(test, sizeof(*set), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, set);
	for (index = 0; index < CLOCK_NOTIFIER_TEST_WORKERS; index++) {
		init_completion(&set->workers[index].complete);
		set->workers[index].set = set;
		set->workers[index].clock = ctx;
		set->workers[index].block = &ctx->blocks[index];
		set->workers[index].index = index;
		clock_notifier_test_block_init(ctx, &ctx->blocks[index],
					       NOTIFY_OK);
	}
	atomic_set(&set->done, 0);
	atomic_set(&set->errors, 0);

	ret = kunit_add_action_or_reset(test, clock_notifier_test_stop_workers,
					set);
	KUNIT_ASSERT_EQ(test, 0, ret);
	for (index = 0; index < CLOCK_NOTIFIER_TEST_WORKERS; index++) {
		set->workers[index].task = kthread_run(
			clock_notifier_test_worker, &set->workers[index],
			"clock-notifier-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(set->workers[index].task));
	}

	for (index = 0; index < CLOCK_NOTIFIER_TEST_WORKERS; index++) {
		timeout = wait_for_completion_timeout(
			&set->workers[index].complete,
			CLOCK_NOTIFIER_TEST_TIMEOUT);
		KUNIT_ASSERT_GT(test, timeout, 0);
	}

	KUNIT_EXPECT_EQ(test, CLOCK_NOTIFIER_TEST_WORKERS,
			atomic_read(&set->done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&set->errors));
	kunit_remove_action(test, clock_notifier_test_stop_workers, set);
	clock_notifier_test_stop_workers(set);
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
#endif
}

#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE

static void clock_notifier_test_case_direct_entries(struct kunit *test)
{
	static const struct {
		u32 stage;
		u32 minimum;
	} expected_stages[] = {
		{ RUST_CLOCK_NOTIFIER_STAGE_REGISTER_ENTRY, 3U },
		{ RUST_CLOCK_NOTIFIER_STAGE_REGISTER_MATCH, 1U },
		{ RUST_CLOCK_NOTIFIER_STAGE_REGISTER_ALLOC, 2U },
		{ RUST_CLOCK_NOTIFIER_STAGE_REGISTER_LINK, 2U },
		{ RUST_CLOCK_NOTIFIER_STAGE_REGISTER_CHAIN, 4U },
		{ RUST_CLOCK_NOTIFIER_STAGE_REGISTER_PUBLISHED, 3U },
		{ RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_ENTRY, 3U },
		{ RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_MATCH, 3U },
		{ RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_CHAIN, 3U },
		{ RUST_CLOCK_NOTIFIER_STAGE_UNREGISTER_FINAL, 2U },
		{ RUST_CLOCK_NOTIFIER_STAGE_DEVM_ENTRY, 1U },
		{ RUST_CLOCK_NOTIFIER_STAGE_DEVM_ALLOC, 1U },
		{ RUST_CLOCK_NOTIFIER_STAGE_DEVM_REGISTER, 1U },
		{ RUST_CLOCK_NOTIFIER_STAGE_DEVM_PUBLISHED, 1U },
		{ RUST_CLOCK_NOTIFIER_STAGE_NOTIFY_ENTRY, 2U },
		{ RUST_CLOCK_NOTIFIER_STAGE_NOTIFY_MATCH, 2U },
		{ RUST_CLOCK_NOTIFIER_STAGE_NOTIFY_CALL, 2U },
	};
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *first, *second, *managed;
	struct device *dev;
	unsigned int index;

	rust_clock_notifier_test_reset();
	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	first = &ctx->blocks[0];
	second = &ctx->blocks[1];
	managed = &ctx->blocks[2];
	clock_notifier_test_block_init(ctx, first, NOTIFY_OK);
	clock_notifier_test_block_init(ctx, second, NOTIFY_OK);
	clock_notifier_test_block_init(ctx, managed, NOTIFY_OK);

	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, first));
	clock_notifier_test_expect_duplicate(test, ctx, first);
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, second));
	KUNIT_ASSERT_EQ(test, 0, clk_set_rate(ctx->hw.clk, 6000000));
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, first));
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, second));

	dev = kunit_device_register(test, "clock-notifier-direct");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0,
			devm_clk_notifier_register(dev, ctx->hw.clk,
						   &managed->nb));
	managed->registered = true;
	kunit_device_unregister(test, dev);
	managed->registered = false;
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));

	for (index = 0; index < ARRAY_SIZE(expected_stages); index++) {
		KUNIT_EXPECT_GE(test,
				rust_clock_notifier_test_count(
					expected_stages[index].stage),
				expected_stages[index].minimum);
	}
}

static noinline void
clock_notifier_test_failure_register_alloc(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	rust_clock_notifier_test_reset();
	rust_clock_notifier_test_fail_next(
		RUST_CLOCK_NOTIFIER_FAIL_REGISTER_ALLOC);

	KUNIT_EXPECT_EQ(test, -ENOMEM,
			clock_notifier_test_block_register(ctx, block));
	KUNIT_EXPECT_EQ(test, 1U, rust_clock_notifier_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));

	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, block));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, block));
}

static noinline void
clock_notifier_test_failure_register_chain(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	rust_clock_notifier_test_reset();
	rust_clock_notifier_test_fail_next(
		RUST_CLOCK_NOTIFIER_FAIL_REGISTER_CHAIN);

	KUNIT_EXPECT_EQ(test, -EIO,
			clock_notifier_test_block_register(ctx, block));
	KUNIT_EXPECT_EQ(test, 1U, rust_clock_notifier_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));

	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, block));
	KUNIT_EXPECT_EQ(test, 1U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, block));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
}

static noinline void
clock_notifier_test_failure_unregister_chain(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	rust_clock_notifier_test_reset();
	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_register(ctx, block));
	rust_clock_notifier_test_fail_next(
		RUST_CLOCK_NOTIFIER_FAIL_UNREGISTER_CHAIN);

	KUNIT_EXPECT_EQ(test, -EIO,
			clock_notifier_test_block_unregister(ctx, block));
	KUNIT_EXPECT_EQ(test, 1U, rust_clock_notifier_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));

	KUNIT_ASSERT_EQ(test, 0,
			clock_notifier_test_block_unregister(ctx, block));
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
}

static noinline void
clock_notifier_test_failure_devres_alloc(struct kunit *test)
{
	struct clock_notifier_test_clock *ctx;
	struct clock_notifier_test_block *block;
	struct device *dev;

	ctx = clock_notifier_test_clock_create(test);
	KUNIT_ASSERT_FALSE(test, IS_ERR(ctx));
	block = &ctx->blocks[0];
	clock_notifier_test_block_init(ctx, block, NOTIFY_OK);
	dev = kunit_device_register(test, "clock-notifier-devm-failure");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	rust_clock_notifier_test_reset();
	rust_clock_notifier_test_fail_next(RUST_CLOCK_NOTIFIER_FAIL_DEVM_ALLOC);

	KUNIT_EXPECT_EQ(test, -ENOMEM,
			devm_clk_notifier_register(dev, ctx->hw.clk,
						   &block->nb));
	KUNIT_EXPECT_EQ(test, 1U, rust_clock_notifier_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));

	KUNIT_ASSERT_EQ(test, 0,
			devm_clk_notifier_register(dev, ctx->hw.clk,
						   &block->nb));
	block->registered = true;
	KUNIT_EXPECT_EQ(test, 1U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
	kunit_device_unregister(test, dev);
	block->registered = false;
	KUNIT_EXPECT_EQ(test, 0U,
			rust_clock_notifier_test_notifier_count(ctx->hw.clk));
}

static void clock_notifier_test_case_failure_rollback(struct kunit *test)
{
	clock_notifier_test_failure_register_alloc(test);
	clock_notifier_test_failure_register_chain(test);
	clock_notifier_test_failure_unregister_chain(test);
	clock_notifier_test_failure_devres_alloc(test);
}

#endif /* CONFIG_RUST_CLOCK_NOTIFIER_STATE */

static struct kunit_case clock_notifier_test_cases[] = {
	KUNIT_CASE(clock_notifier_test_case_lifecycle),
	KUNIT_CASE(clock_notifier_test_case_dispatch),
	KUNIT_CASE(clock_notifier_test_case_error_paths),
	KUNIT_CASE(clock_notifier_test_case_final_cleanup),
	KUNIT_CASE(clock_notifier_test_case_devm),
	KUNIT_CASE(clock_notifier_test_case_concurrent),
#ifdef CONFIG_RUST_CLOCK_NOTIFIER_STATE
	KUNIT_CASE(clock_notifier_test_case_direct_entries),
	KUNIT_CASE(clock_notifier_test_case_failure_rollback),
#endif
	{}
};

static struct kunit_suite clock_notifier_test_suite = {
	.name = "clock-notifier-state",
	.test_cases = clock_notifier_test_cases,
};

kunit_test_suite(clock_notifier_test_suite);

MODULE_DESCRIPTION("KUnit tests for native common-clock notifier state");
MODULE_LICENSE("GPL");
