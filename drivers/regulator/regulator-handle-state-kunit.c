// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/device.h>
#include <kunit/resource.h>
#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/device.h>
#include <linux/err.h>
#include <linux/list.h>
#include <linux/regulator/consumer.h>
#include <linux/regulator/driver.h>
#include <linux/regulator/machine.h>
#include <linux/regulator-handle-state-rust.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#define REGULATOR_HANDLE_TEST_PROVIDERS 3
#define REGULATOR_HANDLE_TEST_WORKERS 4
#define REGULATOR_HANDLE_TEST_ITERATIONS 64

struct regulator_handle_test_state {
	atomic_t enabled;
	atomic_t enable_calls;
	atomic_t disable_calls;
	atomic_t load_calls;
	atomic_t last_load;
	int fail_load_at;
};

struct regulator_handle_test_provider {
	struct device *dev;
	struct regulator_desc desc;
	struct regulator_init_data init_data;
	struct regulator_dev *rdev;
	struct regulator_handle_test_state state;
};

struct regulator_handle_test_context {
	struct regulator_handle_test_provider
		providers[REGULATOR_HANDLE_TEST_PROVIDERS];
	struct device *consumer_dev;
	atomic_t active_handles;
	atomic_t maximum_handles;
};

struct regulator_handle_test_worker {
	struct work_struct work;
	struct regulator_handle_test_context *ctx;
	struct completion done;
	unsigned int completed;
	int error;
};

static int regulator_handle_test_enable(struct regulator_dev *rdev)
{
	struct regulator_handle_test_state *state = rdev_get_drvdata(rdev);

	atomic_inc(&state->enable_calls);
	atomic_set(&state->enabled, 1);
	return 0;
}

static int regulator_handle_test_disable(struct regulator_dev *rdev)
{
	struct regulator_handle_test_state *state = rdev_get_drvdata(rdev);

	atomic_inc(&state->disable_calls);
	atomic_set(&state->enabled, 0);
	return 0;
}

static int regulator_handle_test_is_enabled(struct regulator_dev *rdev)
{
	struct regulator_handle_test_state *state = rdev_get_drvdata(rdev);

	return atomic_read(&state->enabled);
}

static int regulator_handle_test_set_load(struct regulator_dev *rdev,
					  int load_uA)
{
	struct regulator_handle_test_state *state = rdev_get_drvdata(rdev);
	int call;

	call = atomic_inc_return(&state->load_calls);
	atomic_set(&state->last_load, load_uA);
	if (state->fail_load_at > 0 && call == state->fail_load_at)
		return -EIO;
	return 0;
}

static const struct regulator_ops regulator_handle_test_ops = {
	.enable = regulator_handle_test_enable,
	.disable = regulator_handle_test_disable,
	.is_enabled = regulator_handle_test_is_enabled,
	.set_load = regulator_handle_test_set_load,
};

static void regulator_handle_test_unregister(void *data)
{
	regulator_unregister(data);
}

static void regulator_handle_test_provider_init(
	struct kunit *test, struct regulator_handle_test_context *ctx,
	unsigned int index, const char *device_name, const char *regulator_name,
	const char *supply_name, bool status_allowed, bool initially_enabled)
{
	struct regulator_handle_test_provider *provider =
		&ctx->providers[index];
	struct regulator_config config = {};
	int ret;

	provider->dev = kunit_device_register(test, device_name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, provider->dev);

	atomic_set(&provider->state.enabled, initially_enabled ? 1 : 0);
	atomic_set(&provider->state.enable_calls, 0);
	atomic_set(&provider->state.disable_calls, 0);
	atomic_set(&provider->state.load_calls, 0);
	atomic_set(&provider->state.last_load, 0);
	provider->state.fail_load_at = 0;

	provider->desc.name = regulator_name;
	provider->desc.id = -1;
	provider->desc.type = REGULATOR_VOLTAGE;
	provider->desc.owner = THIS_MODULE;
	provider->desc.ops = &regulator_handle_test_ops;
	provider->desc.fixed_uV = 1000000;
	provider->desc.supply_name = supply_name;

	provider->init_data.constraints.valid_modes_mask =
		REGULATOR_MODE_NORMAL;
	provider->init_data.constraints.valid_ops_mask = 0;
	if (status_allowed)
		provider->init_data.constraints.valid_ops_mask |=
			REGULATOR_CHANGE_STATUS;

	config.dev = provider->dev;
	config.init_data = &provider->init_data;
	config.driver_data = &provider->state;
	provider->rdev =
		regulator_register(provider->dev, &provider->desc, &config);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, provider->rdev);

	ret = kunit_add_action_or_reset(test, regulator_handle_test_unregister,
					provider->rdev);
	KUNIT_ASSERT_EQ(test, ret, 0);
}

static void
regulator_handle_test_context_init(struct kunit *test,
				   struct regulator_handle_test_context *ctx)
{
	memset(ctx, 0, sizeof(*ctx));
	atomic_set(&ctx->active_handles, 0);
	atomic_set(&ctx->maximum_handles, 0);

	ctx->consumer_dev =
		kunit_device_register(test, "regulator-handle-consumer");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->consumer_dev);
}

static void regulator_handle_test_single_provider_init(
	struct kunit *test, struct regulator_handle_test_context *ctx,
	bool status_allowed, bool initially_enabled)
{
	regulator_handle_test_context_init(test, ctx);
	regulator_handle_test_provider_init(test, ctx, 0,
					    "regulator-handle-provider",
					    test->name, NULL, status_allowed,
					    initially_enabled);
}

static void regulator_handle_test_supply_chain_init(
	struct kunit *test, struct regulator_handle_test_context *ctx,
	bool initially_enabled)
{
	regulator_handle_test_context_init(test, ctx);
	regulator_handle_test_provider_init(test, ctx, 0,
					    "regulator-handle-supply",
					    "regulator-handle-parent", NULL,
					    true, initially_enabled);
	regulator_handle_test_provider_init(test, ctx, 1,
					    "regulator-handle-child",
					    "regulator-handle-child",
					    "regulator-handle-parent", true,
					    initially_enabled);
}

static void regulator_handle_test_expect_list_empty(struct kunit *test,
						    struct regulator_dev *rdev)
{
	KUNIT_EXPECT_TRUE(test, list_empty(&rdev->consumer_list));
}

static void regulator_handle_test_case_lifecycle(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_dev *rdev;
	struct regulator *regulator;
	char *expected;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_single_provider_init(test, ctx, false, true);
	rdev = ctx->providers[0].rdev;

	regulator = regulator_get(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	KUNIT_EXPECT_PTR_EQ(test, regulator->rdev, rdev);
	KUNIT_EXPECT_PTR_EQ(test, regulator->dev, ctx->consumer_dev);
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	KUNIT_EXPECT_FALSE(test, list_empty(&rdev->consumer_list));
	KUNIT_EXPECT_TRUE(test, regulator->always_on);
	KUNIT_EXPECT_EQ(test, 0U, regulator->enable_count);

	expected = kasprintf(GFP_KERNEL, "%s-%s", dev_name(ctx->consumer_dev),
			     test->name);
	KUNIT_ASSERT_NOT_NULL(test, expected);
	KUNIT_EXPECT_STREQ(test, regulator->supply_name, expected);
	kfree(expected);

	regulator_put(regulator);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
	regulator_handle_test_expect_list_empty(test, rdev);

	regulator = regulator_get_optional(ctx->consumer_dev, "missing");
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -ENODEV, PTR_ERR(regulator));
	regulator = regulator_get_exclusive(ctx->consumer_dev, "missing");
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -ENODEV, PTR_ERR(regulator));
}

static void regulator_handle_test_case_get_variants(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_dev *rdev;
	struct regulator *exclusive;
	struct regulator *shared;
	struct regulator *regulator;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_single_provider_init(test, ctx, true, false);
	rdev = ctx->providers[0].rdev;

	regulator = regulator_get_optional(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	regulator_put(regulator);

	regulator = regulator_get(ctx->consumer_dev, NULL);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -EINVAL, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -EINVAL,
			_regulator_get_common_check(ctx->consumer_dev,
						    test->name, MAX_GET_TYPE));

	shared = regulator_get(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, shared);
	regulator = regulator_get_exclusive(ctx->consumer_dev, test->name);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -EBUSY, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	regulator_put(shared);

	exclusive = regulator_get_exclusive(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, exclusive);
	KUNIT_EXPECT_EQ(test, 1, rdev->exclusive);
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	KUNIT_EXPECT_EQ(test, 0U, exclusive->enable_count);
	regulator = regulator_get_optional(ctx->consumer_dev, test->name);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -EPERM, PTR_ERR(regulator));
	regulator_put(exclusive);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
}

static void regulator_handle_test_case_exclusive_supply(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator *regulator;
	struct regulator *supply;
	struct regulator_dev *rdev;
	struct regulator_dev *supply_rdev;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_supply_chain_init(test, ctx, true);
	rdev = ctx->providers[1].rdev;
	supply_rdev = ctx->providers[0].rdev;
	KUNIT_ASSERT_NOT_NULL(test, rdev->supply);

	regulator = regulator_get_exclusive(ctx->consumer_dev,
					    ctx->providers[1].desc.name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	supply = rdev->supply;
	KUNIT_EXPECT_EQ(test, 1, rdev->exclusive);
	KUNIT_EXPECT_EQ(test, 1U, rdev->use_count);
	KUNIT_EXPECT_EQ(test, 1U, regulator->enable_count);
	KUNIT_EXPECT_EQ(test, 1U, supply_rdev->use_count);
	KUNIT_EXPECT_EQ(test, 1U, supply->enable_count);
	KUNIT_EXPECT_EQ(test, 0,
			atomic_read(&ctx->providers[0].state.enable_calls));

	KUNIT_ASSERT_EQ(test, 0, regulator_disable(regulator));
	KUNIT_EXPECT_EQ(test, 0U, regulator->enable_count);
	KUNIT_EXPECT_EQ(test, 0U, supply->enable_count);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->providers[0].state.enabled));
	regulator_put(regulator);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
	regulator_handle_test_expect_list_empty(test, rdev);
}

static void regulator_handle_test_case_bulk_rollback(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_bulk_data consumers[2] = {
		{
			.supply = NULL,
			.init_load_uA = 100,
		},
		{
			.supply = NULL,
			.init_load_uA = 200,
		},
	};
	struct regulator_dev *rdev;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_single_provider_init(test, ctx, true, false);
	rdev = ctx->providers[0].rdev;

	consumers[0].supply = ctx->providers[0].desc.name;
	consumers[1].supply = NULL;
	consumers[0].init_load_uA = 0;
	consumers[1].init_load_uA = 0;
	ret = regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				 consumers);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_NULL(test, consumers[1].consumer);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
	regulator_handle_test_expect_list_empty(test, rdev);
}

static void regulator_handle_test_case_bulk_release(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_bulk_data consumers[2] = {
		{
			.supply = NULL,
		},
		{
			.supply = NULL,
		},
	};
	struct regulator_dev *rdev;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_single_provider_init(test, ctx, true, false);
	rdev = ctx->providers[0].rdev;
	consumers[0].supply = ctx->providers[0].desc.name;
	consumers[1].supply = ctx->providers[0].desc.name;

	ret = regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				 consumers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, consumers[0].consumer);
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, consumers[1].consumer);
	KUNIT_EXPECT_PTR_EQ(test, consumers[0].consumer->rdev, rdev);
	KUNIT_EXPECT_PTR_EQ(test, consumers[1].consumer->rdev, rdev);
	KUNIT_EXPECT_EQ(test, 2U, rdev->open_count);

	regulator_bulk_free(ARRAY_SIZE(consumers), consumers);
	KUNIT_EXPECT_NULL(test, consumers[0].consumer);
	KUNIT_EXPECT_NULL(test, consumers[1].consumer);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
	regulator_handle_test_expect_list_empty(test, rdev);
}

static void regulator_handle_test_case_device_managed_single(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_dev *rdev;
	struct regulator *shared;
	struct regulator *regulator;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_single_provider_init(test, ctx, true, false);
	rdev = ctx->providers[0].rdev;

	regulator = devm_regulator_get(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	devm_regulator_put(regulator);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);

	regulator = devm_regulator_get_optional(ctx->consumer_dev, "missing");
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -ENODEV, PTR_ERR(regulator));

	shared = regulator_get(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, shared);
	regulator = devm_regulator_get_exclusive(ctx->consumer_dev, test->name);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -EBUSY, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	regulator_put(shared);

	regulator = devm_regulator_get_exclusive(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	KUNIT_EXPECT_EQ(test, 1, rdev->exclusive);
	devm_regulator_put(regulator);

	regulator = devm_regulator_get(ctx->consumer_dev, test->name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	kunit_device_unregister(test, ctx->consumer_dev);
	ctx->consumer_dev = NULL;
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
	regulator_handle_test_expect_list_empty(test, rdev);
}

static void regulator_handle_test_case_device_managed_bulk(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_bulk_data consumers[2] = {
		{
			.supply = NULL,
		},
		{
			.supply = NULL,
		},
	};
	struct regulator_bulk_data const_input[2] = {
		{
			.supply = NULL,
		},
		{
			.supply = NULL,
		},
	};
	struct regulator_bulk_data *copied = NULL;
	struct regulator_dev *rdev;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_single_provider_init(test, ctx, true, false);
	rdev = ctx->providers[0].rdev;
	consumers[0].supply = ctx->providers[0].desc.name;
	consumers[1].supply = ctx->providers[0].desc.name;

	ret = devm_regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				      consumers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, rdev->open_count);
	devm_regulator_bulk_put(consumers);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
	KUNIT_EXPECT_NULL(test, consumers[0].consumer);
	KUNIT_EXPECT_NULL(test, consumers[1].consumer);

	const_input[0].supply = ctx->providers[0].desc.name;
	const_input[1].supply = ctx->providers[0].desc.name;
	ret = devm_regulator_bulk_get_const(ctx->consumer_dev,
					    ARRAY_SIZE(const_input),
					    const_input, &copied);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_NOT_NULL(test, copied);
	KUNIT_EXPECT_TRUE(test, copied != const_input);
	KUNIT_EXPECT_EQ(test, 2U, rdev->open_count);
	devm_regulator_bulk_put(copied);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);

	consumers[0].supply = ctx->providers[0].desc.name;
	consumers[1].supply = ctx->providers[0].desc.name;
	ret = devm_regulator_bulk_get_exclusive(
		ctx->consumer_dev, ARRAY_SIZE(consumers), consumers);
	KUNIT_EXPECT_EQ(test, -EPERM, ret);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);

	consumers[0].supply = ctx->providers[0].desc.name;
	ret = devm_regulator_bulk_get_exclusive(ctx->consumer_dev, 1,
						consumers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 1U, rdev->open_count);
	KUNIT_EXPECT_EQ(test, 1, rdev->exclusive);
	devm_regulator_bulk_put(consumers);
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);

	consumers[0].supply = ctx->providers[0].desc.name;
	consumers[1].supply = ctx->providers[0].desc.name;
	ret = devm_regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				      consumers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2U, rdev->open_count);
	kunit_device_unregister(test, ctx->consumer_dev);
	ctx->consumer_dev = NULL;
	KUNIT_EXPECT_EQ(test, 0U, rdev->open_count);
}

static void regulator_handle_test_worker(struct work_struct *work)
{
	struct regulator_handle_test_worker *worker =
		container_of(work, struct regulator_handle_test_worker, work);
	struct regulator_handle_test_context *ctx = worker->ctx;
	unsigned int iteration;

	for (iteration = 0; iteration < REGULATOR_HANDLE_TEST_ITERATIONS;
	     iteration++) {
		struct regulator *regulator;
		int active;
		int old;

		regulator = regulator_get(ctx->consumer_dev,
					  ctx->providers[0].desc.name);
		if (IS_ERR(regulator)) {
			worker->error = PTR_ERR(regulator);
			break;
		}
		if (!regulator->supply_name ||
		    regulator->rdev != ctx->providers[0].rdev) {
			worker->error = -EINVAL;
			regulator_put(regulator);
			break;
		}

		active = atomic_inc_return(&ctx->active_handles);
		old = atomic_read(&ctx->maximum_handles);
		while (active > old &&
		       atomic_try_cmpxchg(&ctx->maximum_handles, &old, active))
			;
		worker->completed++;
		atomic_dec(&ctx->active_handles);
		regulator_put(regulator);
	}
	complete(&worker->done);
}

static void regulator_handle_test_case_smp4(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_handle_test_worker
		workers[REGULATOR_HANDLE_TEST_WORKERS];
	unsigned int index;

	if (num_online_cpus() < REGULATOR_HANDLE_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_single_provider_init(test, ctx, true, false);

	for (index = 0; index < REGULATOR_HANDLE_TEST_WORKERS; index++) {
		memset(&workers[index], 0, sizeof(workers[index]));
		workers[index].ctx = ctx;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, regulator_handle_test_worker);
		queue_work_on(index, system_percpu_wq, &workers[index].work);
	}
	for (index = 0; index < REGULATOR_HANDLE_TEST_WORKERS; index++) {
		wait_for_completion(&workers[index].done);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
		KUNIT_EXPECT_EQ(test, REGULATOR_HANDLE_TEST_ITERATIONS,
				workers[index].completed);
	}

	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->active_handles));
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[0].rdev->open_count);
	regulator_handle_test_expect_list_empty(test, ctx->providers[0].rdev);
}

#ifdef CONFIG_RUST_REGULATOR_HANDLE_STATE
static void regulator_handle_test_case_direct_entries(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_bulk_data consumers[2] = {};
	struct regulator_bulk_data const_input[1] = {};
	struct regulator_bulk_data *copied = NULL;
	struct regulator *regulator;
	unsigned int stage;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_supply_chain_init(test, ctx, true);
	regulator_handle_test_provider_init(test, ctx, 2,
					    "regulator-handle-independent",
					    "regulator-handle-independent",
					    NULL, true, false);
	rust_regulator_handle_test_reset();

	regulator = regulator_get(ctx->consumer_dev,
				  "regulator-handle-independent");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	regulator_put(regulator);
	regulator = regulator_get_optional(ctx->consumer_dev,
					   "regulator-handle-independent");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	regulator_put(regulator);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator_get_exclusive(
					ctx->consumer_dev, "missing")));

	regulator = regulator_get_exclusive(ctx->consumer_dev,
					    ctx->providers[1].desc.name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	KUNIT_ASSERT_EQ(test, 0, regulator_disable(regulator));
	regulator_put(regulator);
	regulator = regulator_get_exclusive(ctx->consumer_dev,
					    "regulator-handle-independent");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	regulator_put(regulator);

	consumers[0].supply = "regulator-handle-parent";
	consumers[1].supply = NULL;
	ret = regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				 consumers);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	consumers[0].supply = "regulator-handle-independent";
	consumers[1].supply = "regulator-handle-independent";
	consumers[1].init_load_uA = 10;
	ret = regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				 consumers);
	KUNIT_ASSERT_EQ(test, 0, ret);
	regulator_bulk_free(ARRAY_SIZE(consumers), consumers);

	regulator = devm_regulator_get(ctx->consumer_dev,
				       "regulator-handle-independent");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	devm_regulator_put(regulator);
	regulator = devm_regulator_get_optional(ctx->consumer_dev,
						"regulator-handle-independent");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	devm_regulator_put(regulator);
	regulator = devm_regulator_get_exclusive(
		ctx->consumer_dev, "regulator-handle-independent");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, regulator);
	devm_regulator_put(regulator);

	consumers[0].supply = "regulator-handle-independent";
	consumers[0].init_load_uA = 0;
	consumers[1].supply = "regulator-handle-independent";
	consumers[1].init_load_uA = 0;
	KUNIT_ASSERT_EQ(test, 0,
			devm_regulator_bulk_get(ctx->consumer_dev,
						ARRAY_SIZE(consumers),
						consumers));
	devm_regulator_bulk_put(consumers);
	KUNIT_ASSERT_EQ(test, 0,
			devm_regulator_bulk_get_exclusive(ctx->consumer_dev, 1,
							  consumers));
	devm_regulator_bulk_put(consumers);

	const_input[0].supply = "regulator-handle-independent";
	KUNIT_ASSERT_EQ(test, 0,
			devm_regulator_bulk_get_const(ctx->consumer_dev, 1,
						      const_input, &copied));
	KUNIT_ASSERT_NOT_NULL(test, copied);
	devm_regulator_bulk_put(copied);

	for (stage = 0; stage <= RUST_REGULATOR_HANDLE_STAGE_CONST_COPY;
	     stage++)
		KUNIT_EXPECT_GT(test, rust_regulator_handle_test_count(stage),
				0U);
	rust_regulator_handle_test_reset();
}

static void regulator_handle_test_case_failure_rollback(struct kunit *test)
{
	struct regulator_handle_test_context *ctx;
	struct regulator_bulk_data consumers[2] = {};
	struct regulator_bulk_data const_input[1] = {};
	struct regulator_bulk_data *copied;
	struct regulator *regulator;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	regulator_handle_test_supply_chain_init(test, ctx, true);
	regulator_handle_test_provider_init(test, ctx, 2,
					    "regulator-handle-failure",
					    "regulator-handle-failure", NULL,
					    true, false);

	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_MODULE_GET);
	regulator =
		regulator_get(ctx->consumer_dev, ctx->providers[1].desc.name);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[1].rdev->open_count);

	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_NAME_ALLOC);
	regulator =
		regulator_get(ctx->consumer_dev, ctx->providers[1].desc.name);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[1].rdev->open_count);

	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_HANDLE_ALLOC);
	regulator =
		regulator_get(ctx->consumer_dev, ctx->providers[1].desc.name);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[1].rdev->open_count);

	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_EXCLUSIVE_SUPPLY);
	regulator = regulator_get_exclusive(ctx->consumer_dev,
					    ctx->providers[1].desc.name);
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[1].rdev->open_count);
	KUNIT_EXPECT_EQ(test, 0, ctx->providers[1].rdev->exclusive);
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[1].rdev->use_count);

	consumers[0].supply = "regulator-handle-failure";
	consumers[1].supply = "regulator-handle-failure";
	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_BULK_ACQUIRE);
	ret = regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				 consumers);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, ret);
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[2].rdev->open_count);

	consumers[0].init_load_uA = 0;
	consumers[1].init_load_uA = 100;
	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_BULK_LOAD);
	ret = regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				 consumers);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, ret);
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[2].rdev->open_count);

	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_MANAGED_PUBLISH);
	regulator = devm_regulator_get(ctx->consumer_dev,
				       "regulator-handle-failure");
	KUNIT_EXPECT_TRUE(test, IS_ERR(regulator));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(regulator));
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[2].rdev->open_count);

	consumers[0].supply = "regulator-handle-failure";
	consumers[1].supply = "regulator-handle-failure";
	consumers[0].init_load_uA = 0;
	consumers[1].init_load_uA = 0;
	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_MANAGED_PUBLISH);
	ret = devm_regulator_bulk_get(ctx->consumer_dev, ARRAY_SIZE(consumers),
				      consumers);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[2].rdev->open_count);

	const_input[0].supply = "regulator-handle-failure";
	copied = NULL;
	rust_regulator_handle_test_reset();
	rust_regulator_handle_test_fail_next(
		RUST_REGULATOR_HANDLE_FAIL_CONST_COPY);
	ret = devm_regulator_bulk_get_const(ctx->consumer_dev, 1, const_input,
					    &copied);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_NULL(test, copied);
	KUNIT_EXPECT_EQ(test, 1U, rust_regulator_handle_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0U, ctx->providers[2].rdev->open_count);

	rust_regulator_handle_test_reset();
}
#endif

static struct kunit_case regulator_handle_state_test_cases[] = {
	KUNIT_CASE(regulator_handle_test_case_lifecycle),
	KUNIT_CASE(regulator_handle_test_case_get_variants),
	KUNIT_CASE(regulator_handle_test_case_exclusive_supply),
	KUNIT_CASE(regulator_handle_test_case_bulk_rollback),
	KUNIT_CASE(regulator_handle_test_case_bulk_release),
	KUNIT_CASE(regulator_handle_test_case_device_managed_single),
	KUNIT_CASE(regulator_handle_test_case_device_managed_bulk),
	KUNIT_CASE(regulator_handle_test_case_smp4),
#ifdef CONFIG_RUST_REGULATOR_HANDLE_STATE
	KUNIT_CASE(regulator_handle_test_case_direct_entries),
	KUNIT_CASE(regulator_handle_test_case_failure_rollback),
#endif
	{}
};

static struct kunit_suite regulator_handle_state_test_suite = {
	.name = "regulator-handle-state",
	.test_cases = regulator_handle_state_test_cases,
};

kunit_test_suite(regulator_handle_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native regulator consumer-handle state");
MODULE_LICENSE("GPL");
