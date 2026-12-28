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
#include <linux/gpio/consumer.h>
#include <linux/gpio/driver.h>
#include <linux/gpio/machine.h>
#include <linux/gpio/property.h>
#include <linux/gpio-descriptor-state-rust.h>
#include <linux/property.h>
#include <linux/slab.h>
#include <linux/workqueue.h>

#define GPIO_DESCRIPTOR_TEST_NGPIO 8
#define GPIO_DESCRIPTOR_TEST_ARRAY_COUNT 4
#define GPIO_DESCRIPTOR_TEST_WORKERS 4
#define GPIO_DESCRIPTOR_TEST_ITERATIONS 64

struct gpio_descriptor_test_context {
	struct gpio_chip gc;
	struct device *provider_dev;
	struct device *consumer_dev;
	struct software_node provider_node;
	struct software_node consumer_node;
	struct property_entry provider_properties[2];
	struct property_entry consumer_properties[3];
	struct software_node_ref_args
		references[GPIO_DESCRIPTOR_TEST_ARRAY_COUNT];
	DECLARE_BITMAP(is_output, GPIO_DESCRIPTOR_TEST_NGPIO);
	atomic_t requested;
	atomic_t request_calls;
	atomic_t free_calls;
	atomic_t input_calls;
	atomic_t output_calls;
	int fail_request_offset;
	bool fail_config;
	bool chip_registered;
};

struct gpio_descriptor_test_worker {
	struct work_struct work;
	struct kunit *test;
	struct gpio_descriptor_test_context *ctx;
	struct completion done;
	int id;
	unsigned int completed;
	int error;
};

static int gpio_descriptor_test_request(struct gpio_chip *gc,
					unsigned int offset)
{
	struct gpio_descriptor_test_context *ctx = gpiochip_get_data(gc);

	atomic_inc(&ctx->request_calls);
	if (ctx->fail_request_offset == (int)offset) {
		ctx->fail_request_offset = -1;
		return -EIO;
	}
	atomic_inc(&ctx->requested);

	return 0;
}

static void gpio_descriptor_test_free(struct gpio_chip *gc, unsigned int offset)
{
	struct gpio_descriptor_test_context *ctx = gpiochip_get_data(gc);

	atomic_inc(&ctx->free_calls);
	atomic_dec(&ctx->requested);
}

static int gpio_descriptor_test_get_direction(struct gpio_chip *gc,
					      unsigned int offset)
{
	struct gpio_descriptor_test_context *ctx = gpiochip_get_data(gc);

	return test_bit(offset, ctx->is_output) ? GPIO_LINE_DIRECTION_OUT :
						  GPIO_LINE_DIRECTION_IN;
}

static int gpio_descriptor_test_direction_input(struct gpio_chip *gc,
						unsigned int offset)
{
	struct gpio_descriptor_test_context *ctx = gpiochip_get_data(gc);

	atomic_inc(&ctx->input_calls);
	clear_bit(offset, ctx->is_output);

	return 0;
}

static int gpio_descriptor_test_direction_output(struct gpio_chip *gc,
						 unsigned int offset, int value)
{
	struct gpio_descriptor_test_context *ctx = gpiochip_get_data(gc);

	(void)value;
	atomic_inc(&ctx->output_calls);
	set_bit(offset, ctx->is_output);

	return 0;
}

static int gpio_descriptor_test_get(struct gpio_chip *gc, unsigned int offset)
{
	return 0;
}

static int gpio_descriptor_test_set(struct gpio_chip *gc, unsigned int offset,
				    int value)
{
	return 0;
}

static int gpio_descriptor_test_set_config(struct gpio_chip *gc,
					   unsigned int offset,
					   unsigned long config)
{
	struct gpio_descriptor_test_context *ctx = gpiochip_get_data(gc);

	return ctx->fail_config ? -EIO : 0;
}

static void gpio_descriptor_test_provider_cleanup(void *data)
{
	struct gpio_descriptor_test_context *ctx = data;

	if (ctx->chip_registered) {
		ctx->chip_registered = false;
		gpiochip_remove(&ctx->gc);
	}
}

static void
gpio_descriptor_test_context_init(struct kunit *test,
				  struct gpio_descriptor_test_context *ctx)
{
	struct fwnode_handle *consumer_fwnode;
	struct fwnode_handle *provider_fwnode;
	int ret;

	memset(ctx, 0, sizeof(*ctx));
	atomic_set(&ctx->requested, 0);
	atomic_set(&ctx->request_calls, 0);
	atomic_set(&ctx->free_calls, 0);
	atomic_set(&ctx->input_calls, 0);
	atomic_set(&ctx->output_calls, 0);
	ctx->fail_request_offset = -1;

	ctx->provider_node.name = test->name;
	ctx->provider_properties[0] = PROPERTY_ENTRY_U32("#gpio-cells", 2);
	ctx->provider_node.properties = ctx->provider_properties;
	provider_fwnode =
		kunit_software_node_register(test, &ctx->provider_node);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, provider_fwnode);

	ctx->provider_dev =
		kunit_device_register(test, "gpio-descriptor-provider");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->provider_dev);
	ret = kunit_device_add_software_node(test, ctx->provider_dev,
					     &ctx->provider_node);
	KUNIT_ASSERT_EQ(test, ret, 0);

	ctx->gc.base = -1;
	ctx->gc.ngpio = GPIO_DESCRIPTOR_TEST_NGPIO;
	ctx->gc.label = "gpio-descriptor-state-test";
	ctx->gc.parent = ctx->provider_dev;
	ctx->gc.owner = THIS_MODULE;
	ctx->gc.request = gpio_descriptor_test_request;
	ctx->gc.free = gpio_descriptor_test_free;
	ctx->gc.get_direction = gpio_descriptor_test_get_direction;
	ctx->gc.direction_input = gpio_descriptor_test_direction_input;
	ctx->gc.direction_output = gpio_descriptor_test_direction_output;
	ctx->gc.get = gpio_descriptor_test_get;
	ctx->gc.set = gpio_descriptor_test_set;
	ctx->gc.set_config = gpio_descriptor_test_set_config;

	bitmap_fill(ctx->is_output, GPIO_DESCRIPTOR_TEST_NGPIO);
	ret = gpiochip_add_data(&ctx->gc, ctx);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ctx->chip_registered = true;
	ret = kunit_add_action_or_reset(
		test, gpio_descriptor_test_provider_cleanup, ctx);
	KUNIT_ASSERT_EQ(test, ret, 0);

	ctx->references[0] = SOFTWARE_NODE_REFERENCE(&ctx->provider_node, 0,
						     GPIO_ACTIVE_HIGH);
	ctx->references[1] = SOFTWARE_NODE_REFERENCE(&ctx->provider_node, 1,
						     GPIO_ACTIVE_HIGH);
	ctx->references[2] = SOFTWARE_NODE_REFERENCE(&ctx->provider_node, 2,
						     GPIO_ACTIVE_LOW);
	ctx->references[3] = SOFTWARE_NODE_REFERENCE(&ctx->provider_node, 3,
						     GPIO_ACTIVE_HIGH);

	ctx->consumer_node.name = "gpio-descriptor-state-consumer-node";
	ctx->consumer_properties[0] = PROPERTY_ENTRY_REF_ARRAY_LEN(
		"foo-gpios", ctx->references, ARRAY_SIZE(ctx->references));
	ctx->consumer_properties[1] = PROPERTY_ENTRY_GPIO(
		"bar-gpios", &ctx->provider_node, 5, GPIO_ACTIVE_HIGH);
	ctx->consumer_node.properties = ctx->consumer_properties;
	consumer_fwnode =
		kunit_software_node_register(test, &ctx->consumer_node);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, consumer_fwnode);

	ctx->consumer_dev =
		kunit_device_register(test, "gpio-descriptor-consumer");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, ctx->consumer_dev);
	ret = kunit_device_add_software_node(test, ctx->consumer_dev,
					     &ctx->consumer_node);
	KUNIT_ASSERT_EQ(test, ret, 0);
}

static void
gpio_descriptor_test_expect_requested(struct kunit *test,
				      struct gpio_descriptor_test_context *ctx,
				      unsigned int expected)
{
	KUNIT_EXPECT_EQ(test, expected,
			(unsigned int)atomic_read(&ctx->requested));
}

static void gpio_descriptor_test_case_lifecycle(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_desc *desc;
	char *label;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	desc = gpiod_get(ctx->consumer_dev, "foo", GPIOD_OUT_HIGH);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	KUNIT_EXPECT_TRUE(test, test_bit(GPIOD_FLAG_REQUESTED, &desc->flags));
	KUNIT_EXPECT_TRUE(test, test_bit(GPIOD_FLAG_IS_OUT, &desc->flags));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->requested));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->output_calls));
	KUNIT_EXPECT_EQ(test, GPIO_LINE_DIRECTION_OUT,
			gpiod_get_direction(desc));

	label = gpiochip_dup_line_label(&ctx->gc, 0);
	KUNIT_ASSERT_NOT_NULL(test, label);
	KUNIT_EXPECT_STREQ(test, label, "foo");
	kfree(label);

	ret = gpiod_request(desc, "second");
	KUNIT_EXPECT_EQ(test, -EBUSY, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->requested));

	KUNIT_EXPECT_NULL(test, gpiod_get_optional(ctx->consumer_dev, "missing",
						   GPIOD_ASIS));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->requested));

	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, desc);
	gpiod_put(desc);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->requested));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->free_calls));
	KUNIT_EXPECT_EQ(test, 0, (unsigned int)atomic_read(&ctx->requested));
}

static void gpio_descriptor_test_case_configure_rollback(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_desc *desc;
	unsigned int free_calls;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	ctx->fail_config = true;
	desc = gpiod_get_index(ctx->consumer_dev, "foo", 2, GPIOD_OUT_HIGH);
	KUNIT_EXPECT_TRUE(test, IS_ERR(desc));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(desc));
	KUNIT_EXPECT_FALSE(test, test_bit(GPIOD_FLAG_REQUESTED,
					  &ctx->gc.gpiodev->descs[2].flags));
	KUNIT_EXPECT_FALSE(test, test_bit(GPIOD_FLAG_ACTIVE_LOW,
					  &ctx->gc.gpiodev->descs[2].flags));
	gpio_descriptor_test_expect_requested(test, ctx, 0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->request_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->free_calls));

	ctx->fail_config = false;
	desc = gpiod_get_index(ctx->consumer_dev, "foo", 2, GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	free_calls = atomic_read(&ctx->free_calls);
	gpiod_put(desc);
	KUNIT_EXPECT_EQ(test, free_calls + 1, atomic_read(&ctx->free_calls));
	gpio_descriptor_test_expect_requested(test, ctx, 0);
}

static void gpio_descriptor_test_case_array_and_rollback(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_descs *descs;
	struct gpio_array *array_info;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	ctx->fail_request_offset = 2;
	descs = gpiod_get_array(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_EXPECT_TRUE(test, IS_ERR(descs));
	KUNIT_EXPECT_EQ(test, -EIO, PTR_ERR(descs));
	gpio_descriptor_test_expect_requested(test, ctx, 0);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->free_calls));

	descs = gpiod_get_array(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, descs);
	KUNIT_EXPECT_EQ(test, GPIO_DESCRIPTOR_TEST_ARRAY_COUNT, descs->ndescs);
	array_info = descs->info;
	KUNIT_ASSERT_NOT_NULL(test, array_info);
	KUNIT_EXPECT_EQ(test, GPIO_DESCRIPTOR_TEST_ARRAY_COUNT,
			array_info->size);
	KUNIT_EXPECT_PTR_EQ(test, ctx->gc.gpiodev, array_info->gdev);
	KUNIT_EXPECT_TRUE(test, test_bit(2, array_info->invert_mask));
	for (index = 0; index < GPIO_DESCRIPTOR_TEST_ARRAY_COUNT; index++)
		KUNIT_EXPECT_TRUE(test, test_bit(GPIOD_FLAG_REQUESTED,
						 &descs->desc[index]->flags));
	gpio_descriptor_test_expect_requested(test, ctx,
					      GPIO_DESCRIPTOR_TEST_ARRAY_COUNT);
	gpiod_put_array(descs);
	gpio_descriptor_test_expect_requested(test, ctx, 0);

	KUNIT_EXPECT_NULL(test,
			  gpiod_get_array_optional(ctx->consumer_dev, "missing",
						   GPIOD_ASIS));
}

static void gpio_descriptor_test_case_own_and_hog(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_desc *desc;
	struct gpio_desc *duplicate;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	desc = gpiochip_request_own_desc(&ctx->gc, 4, "own", GPIO_ACTIVE_LOW,
					 GPIOD_OUT_HIGH);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	duplicate = gpiochip_request_own_desc(&ctx->gc, 4, "duplicate",
					      GPIO_LOOKUP_FLAGS_DEFAULT,
					      GPIOD_ASIS);
	KUNIT_EXPECT_TRUE(test, IS_ERR(duplicate));
	KUNIT_EXPECT_EQ(test, -EBUSY, PTR_ERR(duplicate));
	gpiochip_free_own_desc(desc);
	gpio_descriptor_test_expect_requested(test, ctx, 0);

	desc = gpio_device_get_desc(ctx->gc.gpiodev, 5);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	ret = gpiod_hog(desc, "hog", GPIO_ACTIVE_LOW | GPIO_PULL_UP, GPIOD_IN);
	KUNIT_ASSERT_EQ(test, ret, 0);
	KUNIT_EXPECT_TRUE(test, test_bit(GPIOD_FLAG_IS_HOGGED, &desc->flags));
	KUNIT_EXPECT_TRUE(test, test_bit(GPIOD_FLAG_REQUESTED, &desc->flags));
	KUNIT_EXPECT_FALSE(test, test_bit(GPIOD_FLAG_IS_OUT, &desc->flags));
	KUNIT_EXPECT_TRUE(test, test_bit(GPIOD_FLAG_PULL_UP, &desc->flags));
	KUNIT_EXPECT_EQ(test, 0,
			gpiod_hog(desc, "hog", GPIO_LOOKUP_FLAGS_DEFAULT,
				  GPIOD_IN));
	gpiochip_free_own_desc(desc);
	gpio_descriptor_test_expect_requested(test, ctx, 0);

	ctx->fail_config = true;
	desc = gpio_device_get_desc(ctx->gc.gpiodev, 6);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	ret = gpiod_hog(desc, "failed-hog", GPIO_LOOKUP_FLAGS_DEFAULT,
			GPIOD_OUT_HIGH);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_FALSE(test, test_bit(GPIOD_FLAG_IS_HOGGED, &desc->flags));
	KUNIT_EXPECT_FALSE(test, test_bit(GPIOD_FLAG_REQUESTED, &desc->flags));
	gpio_descriptor_test_expect_requested(test, ctx, 0);
}

static void gpio_descriptor_test_case_device_managed(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_descs *descs;
	struct gpio_desc *first;
	struct gpio_desc *second;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	first = devm_gpiod_get(ctx->consumer_dev, "foo", GPIOD_OUT_HIGH);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, first);
	second = devm_gpiod_get_index(ctx->consumer_dev, "foo", 1,
				      GPIOD_OUT_LOW);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, second);
	gpio_descriptor_test_expect_requested(test, ctx, 2);

	devm_gpiod_put(ctx->consumer_dev, first);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->requested));
	devm_gpiod_unhinge(ctx->consumer_dev, second);
	KUNIT_EXPECT_TRUE(test, test_bit(GPIOD_FLAG_REQUESTED, &second->flags));
	gpiod_put(second);
	gpio_descriptor_test_expect_requested(test, ctx, 0);

	descs = devm_gpiod_get_array(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, descs);
	gpio_descriptor_test_expect_requested(test, ctx,
					      GPIO_DESCRIPTOR_TEST_ARRAY_COUNT);
	devm_gpiod_put_array(ctx->consumer_dev, descs);
	gpio_descriptor_test_expect_requested(test, ctx, 0);

	KUNIT_EXPECT_NULL(test, devm_gpiod_get_optional(ctx->consumer_dev,
							"missing", GPIOD_ASIS));
	KUNIT_EXPECT_NULL(test, devm_gpiod_get_index_optional(ctx->consumer_dev,
							      "missing", 0,
							      GPIOD_ASIS));
	KUNIT_EXPECT_NULL(test,
			  devm_gpiod_get_array_optional(ctx->consumer_dev,
							"missing", GPIOD_ASIS));
}

static void gpio_descriptor_test_case_provider_detach(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_desc *desc;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	desc = gpiod_get(ctx->consumer_dev, "foo", GPIOD_OUT_HIGH);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->requested));

	ctx->chip_registered = false;
	gpiochip_remove(&ctx->gc);
	gpiod_put(desc);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&ctx->free_calls));
}

static void gpio_descriptor_test_worker(struct work_struct *work)
{
	struct gpio_descriptor_test_worker *worker =
		container_of(work, struct gpio_descriptor_test_worker, work);
	struct gpio_descriptor_test_context *ctx = worker->ctx;
	struct gpio_desc *desc;
	unsigned int iteration;

	for (iteration = 0; iteration < GPIO_DESCRIPTOR_TEST_ITERATIONS;
	     iteration++) {
		unsigned int offset = iteration % GPIO_DESCRIPTOR_TEST_WORKERS ?
					      worker->id :
					      0;
		int ret;

		desc = gpio_device_get_desc(ctx->gc.gpiodev, offset);
		if (IS_ERR(desc)) {
			worker->error = PTR_ERR(desc);
			break;
		}
		for (;;) {
			ret = gpiod_request(desc, "smp4");
			if (ret != -EBUSY)
				break;
			cond_resched();
		}
		if (ret) {
			worker->error = ret;
			break;
		}
		if (!test_bit(GPIOD_FLAG_REQUESTED, &desc->flags)) {
			worker->error = -EINVAL;
			gpiod_free(desc);
			break;
		}
		worker->completed++;
		gpiod_free(desc);
	}
	complete(&worker->done);
}

static void gpio_descriptor_test_case_smp4(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_descriptor_test_worker workers[GPIO_DESCRIPTOR_TEST_WORKERS];
	unsigned int index;

	if (num_online_cpus() < GPIO_DESCRIPTOR_TEST_WORKERS) {
		kunit_skip(test, "requires four online CPUs");
		return;
	}

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	for (index = 0; index < GPIO_DESCRIPTOR_TEST_WORKERS; index++) {
		workers[index].test = test;
		workers[index].ctx = ctx;
		workers[index].id = index;
		workers[index].completed = 0;
		workers[index].error = 0;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, gpio_descriptor_test_worker);
		queue_work_on(index, system_percpu_wq, &workers[index].work);
	}

	for (index = 0; index < GPIO_DESCRIPTOR_TEST_WORKERS; index++) {
		wait_for_completion(&workers[index].done);
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
		KUNIT_EXPECT_EQ(test, GPIO_DESCRIPTOR_TEST_ITERATIONS,
				workers[index].completed);
	}

	gpio_descriptor_test_expect_requested(test, ctx, 0);
	KUNIT_EXPECT_EQ(test,
			GPIO_DESCRIPTOR_TEST_WORKERS *
				GPIO_DESCRIPTOR_TEST_ITERATIONS,
			atomic_read(&ctx->request_calls));
	KUNIT_EXPECT_EQ(test,
			GPIO_DESCRIPTOR_TEST_WORKERS *
				GPIO_DESCRIPTOR_TEST_ITERATIONS,
			atomic_read(&ctx->free_calls));
}

#ifdef CONFIG_RUST_GPIO_DESCRIPTOR_STATE
static void gpio_descriptor_test_direct_entries(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_descs *descs;
	struct gpio_desc *desc;
	unsigned int stage;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);
	rust_gpio_descriptor_test_reset();

	desc = gpiod_get(ctx->consumer_dev, "foo", GPIOD_OUT_HIGH);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	gpiod_put(desc);

	desc = gpiod_get_index(ctx->consumer_dev, "foo", 1, GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	gpiod_put(desc);

	KUNIT_EXPECT_NULL(test, gpiod_get_optional(ctx->consumer_dev, "missing",
						   GPIOD_ASIS));
	KUNIT_EXPECT_NULL(test,
			  gpiod_get_index_optional(ctx->consumer_dev, "missing",
						   0, GPIOD_ASIS));

	descs = gpiod_get_array(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, descs);
	gpiod_put_array(descs);
	KUNIT_EXPECT_NULL(test,
			  gpiod_get_array_optional(ctx->consumer_dev, "missing",
						   GPIOD_ASIS));

	desc = fwnode_gpiod_get_index(dev_fwnode(ctx->consumer_dev), "foo", 2,
				      GPIOD_ASIS, "fwnode");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	gpiod_put(desc);

	desc = gpiochip_request_own_desc(&ctx->gc, 4, "own",
					 GPIO_LOOKUP_FLAGS_DEFAULT, GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	gpiochip_free_own_desc(desc);

	desc = devm_gpiod_get(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	devm_gpiod_put(ctx->consumer_dev, desc);

	desc = devm_gpiod_get_index(ctx->consumer_dev, "foo", 1, GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	devm_gpiod_put(ctx->consumer_dev, desc);

	KUNIT_EXPECT_NULL(test, devm_gpiod_get_optional(ctx->consumer_dev,
							"missing", GPIOD_ASIS));
	KUNIT_EXPECT_NULL(test, devm_gpiod_get_index_optional(ctx->consumer_dev,
							      "missing", 0,
							      GPIOD_ASIS));

	desc = devm_fwnode_gpiod_get_index(ctx->consumer_dev,
					   dev_fwnode(ctx->consumer_dev), "foo",
					   3, GPIOD_ASIS, "fwnode");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	devm_gpiod_unhinge(ctx->consumer_dev, desc);
	gpiod_put(desc);

	descs = devm_gpiod_get_array(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, descs);
	devm_gpiod_put_array(ctx->consumer_dev, descs);

	KUNIT_EXPECT_NULL(test,
			  devm_gpiod_get_array_optional(ctx->consumer_dev,
							"missing", GPIOD_ASIS));

	desc = gpio_device_get_desc(ctx->gc.gpiodev, 5);
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, desc);
	KUNIT_ASSERT_EQ(test, 0,
			gpiod_hog(desc, "hog", GPIO_LOOKUP_FLAGS_DEFAULT,
				  GPIOD_ASIS));
	gpiochip_free_own_desc(desc);

	for (stage = 0; stage < RUST_GPIO_DESCRIPTOR_STAGE_HOG_ENTRY + 1;
	     stage++)
		KUNIT_EXPECT_GT(test, rust_gpio_descriptor_test_count(stage),
				0);
	gpio_descriptor_test_expect_requested(test, ctx, 0);
	rust_gpio_descriptor_test_reset();
}

static void gpio_descriptor_test_case_failure_rollback(struct kunit *test)
{
	struct gpio_descriptor_test_context *ctx;
	struct gpio_descs *descs;
	struct gpio_desc *desc;
	int ret;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	gpio_descriptor_test_context_init(test, ctx);

	rust_gpio_descriptor_test_reset();
	rust_gpio_descriptor_test_fail_next(
		RUST_GPIO_DESCRIPTOR_FAIL_MODULE_GET);
	desc = gpiod_get(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_EXPECT_TRUE(test, IS_ERR(desc));
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER, PTR_ERR(desc));
	KUNIT_EXPECT_EQ(test, 1, rust_gpio_descriptor_test_failure_count());
	gpio_descriptor_test_expect_requested(test, ctx, 0);

	rust_gpio_descriptor_test_reset();
	rust_gpio_descriptor_test_fail_next(
		RUST_GPIO_DESCRIPTOR_FAIL_LABEL_ALLOC);
	desc = gpio_device_get_desc(ctx->gc.gpiodev, 0);
	ret = gpiod_request(desc, "label-failure");
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, rust_gpio_descriptor_test_failure_count());
	gpio_descriptor_test_expect_requested(test, ctx, 0);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&ctx->free_calls));

	rust_gpio_descriptor_test_reset();
	rust_gpio_descriptor_test_fail_next(
		RUST_GPIO_DESCRIPTOR_FAIL_ARRAY_ALLOC);
	descs = gpiod_get_array(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_EXPECT_TRUE(test, IS_ERR(descs));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(descs));
	KUNIT_EXPECT_EQ(test, 1, rust_gpio_descriptor_test_failure_count());
	gpio_descriptor_test_expect_requested(test, ctx, 0);

	rust_gpio_descriptor_test_reset();
	rust_gpio_descriptor_test_fail_next(
		RUST_GPIO_DESCRIPTOR_FAIL_ARRAY_GROW);
	descs = gpiod_get_array(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_EXPECT_TRUE(test, IS_ERR(descs));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(descs));
	KUNIT_EXPECT_EQ(test, 1, rust_gpio_descriptor_test_failure_count());
	gpio_descriptor_test_expect_requested(test, ctx, 0);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&ctx->free_calls));

	rust_gpio_descriptor_test_reset();
	rust_gpio_descriptor_test_fail_next(RUST_GPIO_DESCRIPTOR_FAIL_DEVM_ADD);
	desc = devm_gpiod_get(ctx->consumer_dev, "foo", GPIOD_ASIS);
	KUNIT_EXPECT_TRUE(test, IS_ERR(desc));
	KUNIT_EXPECT_EQ(test, -ENOMEM, PTR_ERR(desc));
	KUNIT_EXPECT_EQ(test, 1, rust_gpio_descriptor_test_failure_count());
	gpio_descriptor_test_expect_requested(test, ctx, 0);
	KUNIT_EXPECT_EQ(test, 3, atomic_read(&ctx->free_calls));

	rust_gpio_descriptor_test_reset();
}
#endif

static struct kunit_case gpio_descriptor_state_test_cases[] = {
	KUNIT_CASE(gpio_descriptor_test_case_lifecycle),
	KUNIT_CASE(gpio_descriptor_test_case_configure_rollback),
	KUNIT_CASE(gpio_descriptor_test_case_array_and_rollback),
	KUNIT_CASE(gpio_descriptor_test_case_own_and_hog),
	KUNIT_CASE(gpio_descriptor_test_case_device_managed),
	KUNIT_CASE(gpio_descriptor_test_case_provider_detach),
	KUNIT_CASE(gpio_descriptor_test_case_smp4),
#ifdef CONFIG_RUST_GPIO_DESCRIPTOR_STATE
	KUNIT_CASE(gpio_descriptor_test_direct_entries),
	KUNIT_CASE(gpio_descriptor_test_case_failure_rollback),
#endif
	{}
};

static struct kunit_suite gpio_descriptor_state_test_suite = {
	.name = "gpio-descriptor-state",
	.test_cases = gpio_descriptor_state_test_cases,
};

kunit_test_suite(gpio_descriptor_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for native GPIO descriptor state");
MODULE_LICENSE("GPL");
