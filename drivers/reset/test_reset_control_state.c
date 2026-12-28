// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/device.h>
#include <kunit/fwnode.h>
#include <kunit/resource.h>
#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/cpumask.h>
#include <linux/device.h>
#include <linux/err.h>
#include <linux/fwnode.h>
#include <linux/list.h>
#include <linux/property.h>
#include <linux/reset-control-state-rust.h>
#include <linux/reset-controller.h>
#include <linux/reset.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#define RESET_TEST_WORKERS 4
#define RESET_TEST_ITERATIONS 64
#define RESET_TEST_TIMEOUT_MS 30000
#define RESET_TEST_LOG_SIZE 1024

enum reset_test_log_op {
	RESET_TEST_OP_RESET = 1,
	RESET_TEST_OP_ASSERT,
	RESET_TEST_OP_DEASSERT,
	RESET_TEST_OP_STATUS,
};

struct reset_test_context {
	struct reset_controller_dev rcdev;
	struct device *provider_dev;
	struct device *consumer_dev;
	struct fwnode_handle *provider_fwnode;
	struct fwnode_handle *consumer_fwnode;
	struct software_node provider_node;
	struct property_entry provider_properties[2];
	struct property_entry consumer_properties[3];
	struct software_node_ref_args references[2];
	atomic_t reset_calls;
	atomic_t assert_calls;
	atomic_t deassert_calls;
	atomic_t status_calls;
	atomic_t log_count;
	u8 log_op[RESET_TEST_LOG_SIZE];
	int log_id[RESET_TEST_LOG_SIZE];
	int fail_reset_id;
	int fail_assert_id;
	int fail_deassert_id;
	int status_result;
};

struct reset_test_worker {
	struct work_struct work;
	struct reset_control *rstc;
	struct completion done;
	int error;
};

static const char * const reset_test_names[] = {
	"reset-a",
	"reset-b",
};

static void reset_test_log(struct reset_test_context *ctx, u8 op,
			   unsigned long id)
{
	int index = atomic_inc_return(&ctx->log_count) - 1;

	if (index < RESET_TEST_LOG_SIZE) {
		ctx->log_op[index] = op;
		ctx->log_id[index] = id;
	}
}

static int reset_test_reset_cb(struct reset_controller_dev *rcdev,
			       unsigned long id)
{
	struct reset_test_context *ctx =
		container_of(rcdev, struct reset_test_context, rcdev);

	atomic_inc(&ctx->reset_calls);
	reset_test_log(ctx, RESET_TEST_OP_RESET, id);
	if (ctx->fail_reset_id == id)
		return -EIO;
	return 0;
}

static int reset_test_assert_cb(struct reset_controller_dev *rcdev,
				unsigned long id)
{
	struct reset_test_context *ctx =
		container_of(rcdev, struct reset_test_context, rcdev);

	atomic_inc(&ctx->assert_calls);
	reset_test_log(ctx, RESET_TEST_OP_ASSERT, id);
	if (ctx->fail_assert_id == id)
		return -EIO;
	return 0;
}

static int reset_test_deassert_cb(struct reset_controller_dev *rcdev,
				  unsigned long id)
{
	struct reset_test_context *ctx =
		container_of(rcdev, struct reset_test_context, rcdev);

	atomic_inc(&ctx->deassert_calls);
	reset_test_log(ctx, RESET_TEST_OP_DEASSERT, id);
	if (ctx->fail_deassert_id == id)
		return -EIO;
	return 0;
}

static int reset_test_status_cb(struct reset_controller_dev *rcdev,
				unsigned long id)
{
	struct reset_test_context *ctx =
		container_of(rcdev, struct reset_test_context, rcdev);

	atomic_inc(&ctx->status_calls);
	reset_test_log(ctx, RESET_TEST_OP_STATUS, id);
	return ctx->status_result;
}

static const struct reset_control_ops reset_test_ops = {
	.reset = reset_test_reset_cb,
	.assert = reset_test_assert_cb,
	.deassert = reset_test_deassert_cb,
	.status = reset_test_status_cb,
};

static void reset_test_log_reset(struct reset_test_context *ctx)
{
	atomic_set(&ctx->reset_calls, 0);
	atomic_set(&ctx->assert_calls, 0);
	atomic_set(&ctx->deassert_calls, 0);
	atomic_set(&ctx->status_calls, 0);
	atomic_set(&ctx->log_count, 0);
	memset(ctx->log_op, 0, sizeof(ctx->log_op));
	memset(ctx->log_id, 0, sizeof(ctx->log_id));
	ctx->fail_reset_id = -1;
	ctx->fail_assert_id = -1;
	ctx->fail_deassert_id = -1;
	ctx->status_result = 0;
}

static unsigned int reset_test_handle_count(struct reset_test_context *ctx)
{
	struct reset_control *rstc;
	unsigned int count = 0;

	list_for_each_entry(rstc, &ctx->rcdev.reset_control_head, list)
		count++;

	return count;
}

static void reset_test_provider_cleanup(void *data)
{
	reset_controller_unregister(data);
}

static struct device *reset_test_add_consumer(struct kunit *test,
					      struct reset_test_context *ctx,
					      const char *name)
{
	struct device *dev;
	int ret;

	dev = kunit_device_register(test, name);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, dev);
	ret = device_create_managed_software_node(dev,
						  ctx->consumer_properties,
						  NULL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ctx->consumer_fwnode = dev_fwnode(dev);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->consumer_fwnode);
	return dev;
}

static void reset_test_context_init(struct kunit *test,
				    struct reset_test_context *ctx)
{
	int ret;

	memset(ctx, 0, sizeof(*ctx));
	reset_test_log_reset(ctx);

	ctx->provider_node.name = test->name;
	ctx->provider_properties[0] = PROPERTY_ENTRY_U32("#reset-cells", 1);
	ctx->provider_node.properties = ctx->provider_properties;
	ctx->references[0] =
		SOFTWARE_NODE_REFERENCE(&ctx->provider_node, 0);
	ctx->references[1] =
		SOFTWARE_NODE_REFERENCE(&ctx->provider_node, 1);
	ctx->consumer_properties[0] = PROPERTY_ENTRY_REF_ARRAY_LEN(
		"resets", ctx->references, ARRAY_SIZE(ctx->references));
	ctx->consumer_properties[1] = PROPERTY_ENTRY_STRING_ARRAY(
		"reset-names", reset_test_names);

	ctx->provider_fwnode =
		kunit_software_node_register(test, &ctx->provider_node);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->provider_fwnode);

	ctx->provider_dev = kunit_device_register(test,
						  "reset-control-provider");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->provider_dev);
	KUNIT_ASSERT_EQ(test, kunit_device_add_software_node(
		test, ctx->provider_dev, &ctx->provider_node), 0);

	ctx->rcdev.ops = &reset_test_ops;
	ctx->rcdev.dev = ctx->provider_dev;
	ctx->rcdev.nr_resets = 4;
	ret = reset_controller_register(&ctx->rcdev);
	KUNIT_ASSERT_EQ(test, ret, 0);
	KUNIT_ASSERT_EQ(test, kunit_add_action_or_reset(
		test, reset_test_provider_cleanup, &ctx->rcdev), 0);

	ctx->consumer_dev = reset_test_add_consumer(
		test, ctx, "reset-control-consumer");
}

static struct reset_control *
reset_test_get(struct kunit *test, struct reset_test_context *ctx,
	       unsigned int id, enum reset_control_flags flags)
{
	struct reset_control *rstc;

	rstc = reset_control_test_get_handle(&ctx->rcdev, id, flags);
	KUNIT_ASSERT_FALSE(test, IS_ERR(rstc));
	KUNIT_ASSERT_NOT_NULL(test, rstc);

	return rstc;
}

static void reset_test_unregister_consumer(struct kunit *test,
					   struct reset_test_context *ctx)
{
	KUNIT_ASSERT_NOT_NULL(test, ctx->consumer_dev);
	kunit_device_unregister(test, ctx->consumer_dev);
	ctx->consumer_dev = NULL;
	ctx->consumer_fwnode = NULL;
}

static void reset_test_expect_ops(struct kunit *test,
				  struct reset_test_context *ctx,
				  unsigned int reset, unsigned int asserted,
				  unsigned int deasserted)
{
	KUNIT_EXPECT_EQ(test, reset, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, asserted, atomic_read(&ctx->assert_calls));
	KUNIT_EXPECT_EQ(test, deasserted, atomic_read(&ctx->deassert_calls));
}

static void reset_control_test_case_handle_lifecycle(struct kunit *test)
{
	struct reset_test_context *ctx;

	struct reset_control *acquired;
	struct reset_control *released;
	struct reset_control *shared_one;
	struct reset_control *shared_two;
	struct reset_control *rstc;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	kunit_warning_suppress(test) {

	acquired = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_FALSE(test, acquired->shared);
	KUNIT_EXPECT_TRUE(test, acquired->acquired);
	KUNIT_EXPECT_EQ(test, 1, kref_read(&acquired->refcnt));
	KUNIT_EXPECT_EQ(test, 1, reset_test_handle_count(ctx));

	released = reset_test_get(test, ctx, 0,
				  RESET_CONTROL_EXCLUSIVE_RELEASED);
	KUNIT_EXPECT_PTR_NE(test, acquired, released);
	KUNIT_EXPECT_FALSE(test, released->acquired);
	KUNIT_EXPECT_EQ(test, 1, kref_read(&released->refcnt));
	KUNIT_EXPECT_EQ(test, 2, reset_test_handle_count(ctx));

	rstc = reset_control_test_get_handle(&ctx->rcdev, 0,
					     RESET_CONTROL_SHARED);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rstc));
	KUNIT_EXPECT_EQ(test, -EBUSY, PTR_ERR(rstc));

	KUNIT_EXPECT_EQ(test, -EBUSY, reset_control_acquire(released));
	KUNIT_EXPECT_FALSE(test, released->acquired);
	reset_control_release(acquired);
	KUNIT_EXPECT_EQ(test, 0, reset_control_acquire(released));
	KUNIT_EXPECT_TRUE(test, released->acquired);
	KUNIT_EXPECT_EQ(test, 0, reset_control_acquire(released));

	reset_control_put(acquired);
	KUNIT_EXPECT_EQ(test, 1, reset_test_handle_count(ctx));
	reset_control_release(released);
	reset_control_put(released);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));

	shared_one = reset_test_get(test, ctx, 0, RESET_CONTROL_SHARED);
	shared_two = reset_control_test_get_handle(
		&ctx->rcdev, 0, RESET_CONTROL_SHARED);
	KUNIT_EXPECT_PTR_EQ(test, shared_one, shared_two);
	KUNIT_EXPECT_EQ(test, 2, kref_read(&shared_one->refcnt));
	KUNIT_EXPECT_EQ(test, 1, reset_test_handle_count(ctx));

	reset_control_put(shared_one);
	KUNIT_EXPECT_EQ(test, 1, kref_read(&shared_two->refcnt));
	KUNIT_EXPECT_EQ(test, 1, reset_test_handle_count(ctx));
	reset_control_put(shared_two);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
}

static noinline_for_stack void
reset_control_test_actions_exclusive(struct kunit *test,
				     struct reset_test_context *ctx)
{
	struct reset_control *exclusive;
	struct reset_control *released;

	exclusive = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);

	KUNIT_EXPECT_EQ(test, 0, reset_control_deassert(exclusive));
	KUNIT_EXPECT_EQ(test, 0, reset_control_assert(exclusive));
	reset_test_expect_ops(test, ctx, 0, 1, 1);

	ctx->status_result = 1;
	KUNIT_EXPECT_EQ(test, 1, reset_control_status(exclusive));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->status_calls));
	ctx->status_result = 0;

	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(exclusive));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->reset_calls));
	ctx->fail_reset_id = 0;
	KUNIT_EXPECT_EQ(test, -EIO, reset_control_reset(exclusive));
	ctx->fail_reset_id = -1;
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(exclusive));
	reset_control_put(exclusive);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));

	released = reset_test_get(test, ctx, 1,
				  RESET_CONTROL_EXCLUSIVE_RELEASED);
	KUNIT_EXPECT_EQ(test, -EPERM, reset_control_rearm(released));
	KUNIT_EXPECT_EQ(test, -EPERM, reset_control_reset(released));
	KUNIT_EXPECT_EQ(test, -EPERM, reset_control_assert(released));
	KUNIT_EXPECT_EQ(test, -EPERM, reset_control_deassert(released));
	reset_control_put(released);
}

static noinline_for_stack void
reset_control_test_actions_shared(struct kunit *test,
				  struct reset_test_context *ctx)
{
	struct reset_control *shared;

	reset_test_log_reset(ctx);
	shared = reset_test_get(test, ctx, 0, RESET_CONTROL_SHARED);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&shared->triggered_count));
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(shared));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&shared->triggered_count));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(shared));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, 0, reset_control_rearm(shared));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&shared->triggered_count));
	KUNIT_EXPECT_EQ(test, 0, reset_control_rearm(shared));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&shared->triggered_count));
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(shared));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&shared->triggered_count));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, 0, reset_control_rearm(shared));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&shared->triggered_count));
	KUNIT_EXPECT_EQ(test, 0, reset_control_deassert(shared));
	KUNIT_EXPECT_EQ(test, -EINVAL, reset_control_reset(shared));
	KUNIT_EXPECT_EQ(test, 0, reset_control_assert(shared));
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(shared));
	KUNIT_EXPECT_EQ(test, 0, reset_control_rearm(shared));

	reset_test_log_reset(ctx);
	ctx->fail_reset_id = 0;
	KUNIT_EXPECT_EQ(test, -EIO, reset_control_reset(shared));
	ctx->fail_reset_id = -1;
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(shared));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, 0, reset_control_rearm(shared));
	reset_control_put(shared);
}

static noinline_for_stack void
reset_control_test_actions_null(struct kunit *test)
{
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_rearm(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_assert(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_deassert(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_status(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_acquire(NULL));
}

static void reset_control_test_case_actions(struct kunit *test)
{
	struct reset_test_context *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	kunit_warning_suppress(test) {
	reset_control_test_actions_exclusive(test, ctx);
	reset_control_test_actions_shared(test, ctx);
	reset_control_test_actions_null(test);
	KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 3);
	}
}

static noinline_for_stack void
reset_control_test_bulk(struct kunit *test, struct reset_test_context *ctx)
{
	struct reset_control_bulk_data bulk[2];
	struct reset_control *first;
	struct reset_control *second;
	int ret;

	first = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);
	second = reset_test_get(test, ctx, 1, RESET_CONTROL_EXCLUSIVE);
	bulk[0].rstc = first;
	bulk[1].rstc = second;

	reset_test_log_reset(ctx);
	ret = reset_control_bulk_assert(ARRAY_SIZE(bulk), bulk);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->log_count));
	KUNIT_EXPECT_EQ(test, 0, ctx->log_id[0]);
	KUNIT_EXPECT_EQ(test, 1, ctx->log_id[1]);
	KUNIT_EXPECT_EQ(test, RESET_TEST_OP_ASSERT, ctx->log_op[0]);
	KUNIT_EXPECT_EQ(test, RESET_TEST_OP_ASSERT, ctx->log_op[1]);

	reset_test_log_reset(ctx);
	ret = reset_control_bulk_deassert(ARRAY_SIZE(bulk), bulk);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->log_count));
	KUNIT_EXPECT_EQ(test, 1, ctx->log_id[0]);
	KUNIT_EXPECT_EQ(test, 0, ctx->log_id[1]);

	reset_test_log_reset(ctx);
	ctx->fail_assert_id = 1;
	KUNIT_EXPECT_EQ(test, -EIO,
			reset_control_bulk_assert(ARRAY_SIZE(bulk), bulk));
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&ctx->log_count));
	KUNIT_EXPECT_EQ(test, RESET_TEST_OP_ASSERT, ctx->log_op[0]);
	KUNIT_EXPECT_EQ(test, 0, ctx->log_id[0]);
	KUNIT_EXPECT_EQ(test, RESET_TEST_OP_ASSERT, ctx->log_op[1]);
	KUNIT_EXPECT_EQ(test, 1, ctx->log_id[1]);
	KUNIT_EXPECT_EQ(test, RESET_TEST_OP_DEASSERT, ctx->log_op[2]);
	KUNIT_EXPECT_EQ(test, 0, ctx->log_id[2]);

	reset_control_bulk_put(ARRAY_SIZE(bulk), bulk);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
}

static noinline_for_stack void
reset_control_test_array(struct kunit *test, struct reset_test_context *ctx)
{
	struct reset_control *array;

	array = fwnode_reset_control_array_get(ctx->consumer_fwnode,
					       RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_FALSE(test, IS_ERR(array));
	KUNIT_ASSERT_NOT_NULL(test, array);
	KUNIT_EXPECT_TRUE(test, array->array);
	KUNIT_EXPECT_EQ(test, 2, reset_test_handle_count(ctx));
	KUNIT_EXPECT_EQ(test, -EINVAL, reset_control_status(array));

	reset_test_log_reset(ctx);
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(array));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, 0, reset_control_deassert(array));
	KUNIT_EXPECT_EQ(test, 0, reset_control_assert(array));

	reset_test_log_reset(ctx);
	ctx->fail_assert_id = 1;
	KUNIT_EXPECT_EQ(test, -EIO, reset_control_assert(array));
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&ctx->log_count));
	KUNIT_EXPECT_EQ(test, RESET_TEST_OP_DEASSERT, ctx->log_op[2]);
	KUNIT_EXPECT_EQ(test, 0, ctx->log_id[2]);
	ctx->fail_assert_id = -1;

	reset_control_release(array);
	KUNIT_EXPECT_EQ(test, 0, reset_control_acquire(array));
	reset_control_put(array);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
}

static void reset_control_test_case_bulk_and_array(struct kunit *test)
{
	struct reset_test_context *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	reset_control_test_bulk(test, ctx);
	reset_control_test_array(test, ctx);
}

static void reset_control_test_case_lookup_and_device_reset(
	struct kunit *test)
{
	struct reset_test_context *ctx;

	struct reset_control_bulk_data bulk[2];
	struct reset_control_bulk_data duplicate[2];
	struct reset_control *first;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	kunit_warning_suppress(test) {
	KUNIT_EXPECT_EQ(test, 2, reset_control_get_count(ctx->consumer_dev));

	bulk[0].id = "reset-a";
	bulk[1].id = "reset-b";
	ret = __reset_control_bulk_get(ctx->consumer_dev, ARRAY_SIZE(bulk),
				       bulk, RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, bulk[0].rstc);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, bulk[1].rstc);
	KUNIT_EXPECT_EQ(test, 2, reset_test_handle_count(ctx));
	KUNIT_EXPECT_EQ(test, 0, reset_control_bulk_reset(
		ARRAY_SIZE(bulk), bulk));
	reset_control_bulk_put(ARRAY_SIZE(bulk), bulk);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));

	duplicate[0].id = "reset-a";
	duplicate[1].id = "reset-a";
	ret = __reset_control_bulk_get(ctx->consumer_dev, ARRAY_SIZE(duplicate),
				       duplicate, RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
	KUNIT_EXPECT_TRUE(test, IS_ERR(duplicate[1].rstc));
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));

	reset_test_log_reset(ctx);
	KUNIT_EXPECT_EQ(test, 0, __device_reset(ctx->consumer_dev, false));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	KUNIT_EXPECT_EQ(test, 0, __device_reset(ctx->consumer_dev, true));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->reset_calls));
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));

	first = reset_control_test_get_handle(&ctx->rcdev, 0,
					      RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, first);
	reset_control_put(first);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	KUNIT_EXPECT_SUPPRESSED_WARNING_COUNT(test, 1);
	}
}

static void reset_control_test_case_device_managed(struct kunit *test)
{
	struct reset_test_context *ctx;

	struct reset_control_bulk_data bulk[2];
	struct reset_control *rstc;
	struct reset_control *array;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	reset_test_log_reset(ctx);

	rstc = __devm_reset_control_get(
		ctx->consumer_dev, NULL, 0,
		RESET_CONTROL_EXCLUSIVE_DEASSERTED);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, rstc);
	KUNIT_EXPECT_TRUE(test, rstc->acquired);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->deassert_calls));
	KUNIT_EXPECT_EQ(test, 1, reset_test_handle_count(ctx));
	reset_test_unregister_consumer(test, ctx);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->assert_calls));

	ctx->consumer_dev = reset_test_add_consumer(
		test, ctx, "reset-control-devm-bulk");
	bulk[0].id = "reset-a";
	bulk[1].id = "reset-b";
	reset_test_log_reset(ctx);
	ret = __devm_reset_control_bulk_get(
		ctx->consumer_dev, ARRAY_SIZE(bulk), bulk,
		RESET_CONTROL_EXCLUSIVE_DEASSERTED);
	KUNIT_ASSERT_EQ(test, ret, 0);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, bulk[0].rstc);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, bulk[1].rstc);
	KUNIT_EXPECT_EQ(test, 2, reset_test_handle_count(ctx));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->deassert_calls));
	KUNIT_EXPECT_EQ(test, 1, ctx->log_id[0]);
	KUNIT_EXPECT_EQ(test, 0, ctx->log_id[1]);
	reset_test_unregister_consumer(test, ctx);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->assert_calls));
	KUNIT_EXPECT_EQ(test, 0, ctx->log_id[2]);
	KUNIT_EXPECT_EQ(test, 1, ctx->log_id[3]);

	ctx->consumer_dev = reset_test_add_consumer(
		test, ctx, "reset-control-devm-array");
	array = devm_reset_control_array_get(
		ctx->consumer_dev, RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, array);
	KUNIT_EXPECT_TRUE(test, array->array);
	KUNIT_EXPECT_EQ(test, 2, reset_test_handle_count(ctx));
	reset_test_unregister_consumer(test, ctx);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
}

static void reset_control_test_case_provider_detach(struct kunit *test)
{
	struct reset_test_context *ctx;

	struct reset_control *detached;
	struct reset_control *replacement;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	detached = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);

	kunit_remove_action(test, reset_test_provider_cleanup, &ctx->rcdev);
	reset_controller_unregister(&ctx->rcdev);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	KUNIT_EXPECT_NULL(test, READ_ONCE(detached->rcdev));
	KUNIT_EXPECT_EQ(test, -ENODEV, reset_control_reset(detached));
	reset_control_put(detached);

	ret = reset_controller_register(&ctx->rcdev);
	KUNIT_ASSERT_EQ(test, ret, 0);
	KUNIT_ASSERT_EQ(test, kunit_add_action_or_reset(
		test, reset_test_provider_cleanup, &ctx->rcdev), 0);
	replacement = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(replacement));
	reset_control_put(replacement);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
}

static void reset_control_test_worker(struct work_struct *work)
{
	struct reset_test_worker *worker =
		container_of(work, struct reset_test_worker, work);
	unsigned int iteration;
	int ret;

	for (iteration = 0; iteration < RESET_TEST_ITERATIONS; iteration++) {
		ret = reset_control_assert(worker->rstc);
		if (ret) {
			worker->error = ret;
			break;
		}
		ret = reset_control_deassert(worker->rstc);
		if (ret) {
			worker->error = ret;
			break;
		}
	}
	complete(&worker->done);
}

static void reset_control_test_case_smp4(struct kunit *test)
{
	struct reset_test_context *ctx;

	struct reset_test_worker workers[RESET_TEST_WORKERS];
	struct reset_control *shared;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	if (num_online_cpus() < RESET_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}

	shared = reset_test_get(test, ctx, 0, RESET_CONTROL_SHARED);
	for (index = 0; index < RESET_TEST_WORKERS; index++) {
		KUNIT_EXPECT_EQ(test, 0, reset_control_deassert(shared));
		workers[index].rstc = reset_control_test_get_handle(
			&ctx->rcdev, 0, RESET_CONTROL_SHARED);
		KUNIT_ASSERT_PTR_EQ(test, shared, workers[index].rstc);
		workers[index].error = 0;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, reset_control_test_worker);
	}

	for (index = 0; index < RESET_TEST_WORKERS; index++)
		queue_work(system_dfl_wq, &workers[index].work);
	for (index = 0; index < RESET_TEST_WORKERS; index++) {
		unsigned long completed;

		completed = wait_for_completion_timeout(
			&workers[index].done,
			msecs_to_jiffies(RESET_TEST_TIMEOUT_MS));
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
	}

	KUNIT_EXPECT_EQ(test, RESET_TEST_WORKERS,
			atomic_read(&shared->deassert_count));
	for (index = 0; index < RESET_TEST_WORKERS; index++)
		KUNIT_EXPECT_EQ(test, 0, reset_control_assert(shared));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&shared->deassert_count));

	for (index = 0; index < RESET_TEST_WORKERS; index++)
		reset_control_put(workers[index].rstc);
	reset_control_put(shared);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
}

#ifdef CONFIG_RUST_RESET_CONTROL_STATE
static void reset_control_test_case_direct_entries(struct kunit *test)
{
	struct reset_test_context *ctx;

	struct reset_control *array;
	struct reset_control *rstc;
	struct device *array_dev;
	unsigned int stage;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	rust_reset_control_test_reset();

	KUNIT_EXPECT_EQ(test, 0, reset_control_reset(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_bulk_reset(0, NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_rearm(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_assert(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_bulk_assert(0, NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_deassert(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_bulk_deassert(0, NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_status(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_acquire(NULL));
	KUNIT_EXPECT_EQ(test, 0, reset_control_bulk_acquire(0, NULL));
	reset_control_release(NULL);
	reset_control_bulk_release(0, NULL);
	reset_control_put(NULL);
	reset_control_bulk_put(0, NULL);
	KUNIT_EXPECT_EQ(test, 0, __reset_control_bulk_get(
		ctx->consumer_dev, 0, NULL, RESET_CONTROL_EXCLUSIVE));

	KUNIT_EXPECT_EQ(test, 0, __device_reset(ctx->consumer_dev, false));
	array = fwnode_reset_control_array_get(ctx->consumer_fwnode,
					       RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, array);
	reset_control_put(array);

	rstc = __devm_reset_control_get(ctx->consumer_dev, NULL, 0,
					RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, rstc);
	KUNIT_EXPECT_EQ(test, 0, __devm_reset_control_bulk_get(
		ctx->consumer_dev, 0, NULL, RESET_CONTROL_EXCLUSIVE));
	reset_test_unregister_consumer(test, ctx);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));

	array_dev = reset_test_add_consumer(
		test, ctx, "reset-control-direct-array");
	array = devm_reset_control_array_get(
		array_dev, RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, array);
	kunit_device_unregister(test, array_dev);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));

	kunit_remove_action(test, reset_test_provider_cleanup, &ctx->rcdev);
	reset_controller_unregister(&ctx->rcdev);

	for (stage = 0;
	     stage <= RUST_RESET_CONTROL_STAGE_INTERNAL_DETACH_ENTRY;
	     stage++)
		KUNIT_EXPECT_GT(test, rust_reset_control_test_count(stage), 0);
	rust_reset_control_test_reset();
}
#endif

#ifdef CONFIG_RUST_RESET_CONTROL_STATE
static noinline_for_stack void
reset_control_test_failure_allocation(struct kunit *test,
				      struct reset_test_context *ctx)
{
	struct reset_control *rstc;

	rust_reset_control_test_fail_next(
		RUST_RESET_CONTROL_FAIL_HANDLE_ALLOC);
	rstc = reset_control_test_get_handle(&ctx->rcdev, 0,
					     RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rstc));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(rstc));
	KUNIT_EXPECT_EQ(test, 1,
			rust_reset_control_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	rstc = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);
	reset_control_put(rstc);

	rust_reset_control_test_fail_next(RUST_RESET_CONTROL_FAIL_SRCU_INIT);
	rstc = reset_control_test_get_handle(&ctx->rcdev, 0,
					     RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rstc));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(rstc));
	KUNIT_EXPECT_EQ(test, 2,
			rust_reset_control_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	rstc = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);
	reset_control_put(rstc);

	rust_reset_control_test_fail_next(RUST_RESET_CONTROL_FAIL_MODULE_GET);
	rstc = reset_control_test_get_handle(&ctx->rcdev, 0,
					     RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rstc));
	KUNIT_EXPECT_EQ(test, -ENODEV, PTR_ERR(rstc));
	KUNIT_EXPECT_EQ(test, 3,
			rust_reset_control_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	rstc = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);
	reset_control_put(rstc);
}

static noinline_for_stack void
reset_control_test_failure_devres(struct kunit *test,
				  struct reset_test_context *ctx)
{
	struct reset_control *rstc;

	rust_reset_control_test_fail_next(RUST_RESET_CONTROL_FAIL_DEVRES_ALLOC);
	rstc = __devm_reset_control_get(ctx->consumer_dev, NULL, 0,
					RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_TRUE(test, IS_ERR(rstc));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(rstc));
	KUNIT_EXPECT_EQ(test, 4,
			rust_reset_control_test_failure_count());
	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->consumer_dev->devres_head));
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	rstc = __devm_reset_control_get(ctx->consumer_dev, NULL, 0,
					RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, rstc);
	reset_test_unregister_consumer(test, ctx);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	ctx->consumer_dev = reset_test_add_consumer(
		test, ctx, "reset-control-failure-array");
}

static noinline_for_stack void
reset_control_test_failure_array(struct kunit *test,
				 struct reset_test_context *ctx)
{
	struct reset_control *array;

	rust_reset_control_test_fail_next(RUST_RESET_CONTROL_FAIL_ARRAY_ALLOC);
	array = fwnode_reset_control_array_get(ctx->consumer_fwnode,
					       RESET_CONTROL_EXCLUSIVE);
	KUNIT_EXPECT_TRUE(test, IS_ERR(array));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(array));
	KUNIT_EXPECT_EQ(test, 5,
			rust_reset_control_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	array = fwnode_reset_control_array_get(ctx->consumer_fwnode,
					       RESET_CONTROL_EXCLUSIVE);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, array);
	reset_control_put(array);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
	reset_test_unregister_consumer(test, ctx);
}

static noinline_for_stack void
reset_control_test_failure_bulk(struct kunit *test,
				struct reset_test_context *ctx)
{
	struct reset_control_bulk_data bulk[2];
	struct reset_control *first;
	struct reset_control *second;
	int ret;

	first = reset_test_get(test, ctx, 0, RESET_CONTROL_EXCLUSIVE);
	second = reset_test_get(test, ctx, 1, RESET_CONTROL_EXCLUSIVE);
	reset_control_release(first);
	reset_control_release(second);
	bulk[0].rstc = first;
	bulk[1].rstc = second;
	rust_reset_control_test_fail_next(RUST_RESET_CONTROL_FAIL_BULK_ACTION);
	ret = reset_control_bulk_acquire(ARRAY_SIZE(bulk), bulk);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 6,
			rust_reset_control_test_failure_count());
	KUNIT_EXPECT_FALSE(test, first->acquired);
	KUNIT_EXPECT_FALSE(test, second->acquired);
	KUNIT_EXPECT_EQ(test, 0,
			reset_control_bulk_acquire(ARRAY_SIZE(bulk), bulk));
	KUNIT_EXPECT_TRUE(test, first->acquired);
	KUNIT_EXPECT_TRUE(test, second->acquired);
	reset_control_bulk_release(ARRAY_SIZE(bulk), bulk);
	reset_control_bulk_put(ARRAY_SIZE(bulk), bulk);
	KUNIT_EXPECT_EQ(test, 0, reset_test_handle_count(ctx));
}

static void reset_control_test_case_failure_rollback(struct kunit *test)
{
	struct reset_test_context *ctx;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	reset_test_context_init(test, ctx);
	rust_reset_control_test_reset();
	reset_control_test_failure_allocation(test, ctx);
	reset_control_test_failure_devres(test, ctx);
	reset_control_test_failure_array(test, ctx);
	reset_control_test_failure_bulk(test, ctx);
	rust_reset_control_test_reset();
}
#endif

static struct kunit_case reset_control_state_test_cases[] = {
	KUNIT_CASE(reset_control_test_case_handle_lifecycle),
	KUNIT_CASE(reset_control_test_case_actions),
	KUNIT_CASE(reset_control_test_case_bulk_and_array),
	KUNIT_CASE(reset_control_test_case_lookup_and_device_reset),
	KUNIT_CASE(reset_control_test_case_device_managed),
	KUNIT_CASE(reset_control_test_case_provider_detach),
	KUNIT_CASE(reset_control_test_case_smp4),
#ifdef CONFIG_RUST_RESET_CONTROL_STATE
	KUNIT_CASE(reset_control_test_case_direct_entries),
	KUNIT_CASE(reset_control_test_case_failure_rollback),
#endif
	{}
};

static struct kunit_suite reset_control_state_test_suite = {
	.name = "reset-control-state",
	.test_cases = reset_control_state_test_cases,
};

kunit_test_suite(reset_control_state_test_suite);
