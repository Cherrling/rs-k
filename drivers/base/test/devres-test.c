// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/device.h>
#include <linux/devres-resource-state-rust.h>
#include <linux/jiffies.h>
#include <linux/list.h>
#include <linux/slab.h>
#include <linux/spinlock.h>
#include <linux/workqueue.h>

#include "../base.h"

#define DEVRES_TEST_WORKERS 4
#define DEVRES_TEST_ITERATIONS 128
#define DEVRES_TEST_TIMEOUT_MS 30000

struct devres_test_worker {
	struct work_struct work;
	struct device *dev;
	struct devres_node nodes[2];
	struct completion done;
	int error;
};

struct devres_test_concurrent {
	struct device dev;
	struct devres_test_worker workers[DEVRES_TEST_WORKERS];
};

static void devres_test_node_release(struct device *dev,
				     struct devres_node *node)
{
}

static void devres_test_node_free(struct devres_node *node)
{
}

static void devres_test_init_device(struct device *dev)
{
	memset(dev, 0, sizeof(*dev));
	spin_lock_init(&dev->devres_lock);
	INIT_LIST_HEAD(&dev->devres_head);
}

static void devres_test_init_node(struct devres_node *node)
{
	devres_node_init(node, devres_test_node_release, devres_test_node_free);
}

static void devres_test_expect_order(struct kunit *test, struct device *dev,
				     struct devres_node *const *nodes,
				     unsigned int count)
{
	struct devres_node *node;
	unsigned int index = 0;

	list_for_each_entry(node, &dev->devres_head, entry) {
		KUNIT_ASSERT_LT(test, index, count);
		KUNIT_EXPECT_PTR_EQ(test, node, nodes[index]);
		index++;
	}
	KUNIT_EXPECT_EQ(test, index, count);
}

static void devres_test_list_state(struct kunit *test)
{
	struct devres_node nodes[3];
	struct devres_node foreign;
	struct devres_node *order[3];
	struct device dev;
	unsigned int index;

	devres_test_init_device(&dev);
	for (index = 0; index < ARRAY_SIZE(nodes); index++)
		devres_test_init_node(&nodes[index]);
	devres_test_init_node(&foreign);

	for (index = 0; index < ARRAY_SIZE(nodes); index++)
		devres_node_add(&dev, &nodes[index]);
	for (index = 0; index < ARRAY_SIZE(nodes); index++)
		order[index] = &nodes[index];
	devres_test_expect_order(test, &dev, order, ARRAY_SIZE(order));

	KUNIT_EXPECT_FALSE(test, devres_node_remove(&dev, &foreign));
	devres_test_expect_order(test, &dev, order, ARRAY_SIZE(order));
	KUNIT_EXPECT_TRUE(test, list_empty(&foreign.entry));

	KUNIT_EXPECT_TRUE(test, devres_node_remove(&dev, &nodes[1]));
	KUNIT_EXPECT_TRUE(test, list_empty(&nodes[1].entry));
	order[1] = &nodes[2];
	devres_test_expect_order(test, &dev, order, 2);
	KUNIT_EXPECT_FALSE(test, devres_node_remove(&dev, &nodes[1]));

	devres_node_add(&dev, &nodes[1]);
	order[2] = &nodes[1];
	devres_test_expect_order(test, &dev, order, ARRAY_SIZE(order));

	KUNIT_EXPECT_TRUE(test, devres_node_remove(&dev, &nodes[1]));
	KUNIT_EXPECT_TRUE(test, list_empty(&nodes[1].entry));
	devres_test_expect_order(test, &dev, order, 2);
	KUNIT_EXPECT_TRUE(test, devres_node_remove(&dev, &nodes[0]));
	order[0] = &nodes[2];
	devres_test_expect_order(test, &dev, order, 1);
	KUNIT_EXPECT_TRUE(test, devres_node_remove(&dev, &nodes[2]));
	KUNIT_EXPECT_TRUE(test, list_empty(&dev.devres_head));
	KUNIT_EXPECT_FALSE(test, devres_node_remove(&dev, &nodes[2]));
}

static void devres_test_worker(struct work_struct *work)
{
	struct devres_test_worker *worker =
		container_of(work, struct devres_test_worker, work);
	unsigned int index;

	for (index = 0; index < DEVRES_TEST_ITERATIONS; index++) {
		devres_node_add(worker->dev, &worker->nodes[0]);
		devres_node_add(worker->dev, &worker->nodes[1]);

		if (!devres_node_remove(worker->dev, &worker->nodes[0])) {
			worker->error = -ENOENT;
			break;
		}
		if (!devres_node_remove(worker->dev, &worker->nodes[1])) {
			worker->error = -EBUSY;
			break;
		}
	}

	complete(&worker->done);
}

static void devres_test_concurrent(struct kunit *test)
{
	struct devres_test_concurrent *ctx;
	unsigned int index;

	ctx = kunit_kzalloc(test, sizeof(*ctx), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, ctx);
	devres_test_init_device(&ctx->dev);

	if (!IS_ENABLED(CONFIG_SMP)) {
		kunit_skip(test, "requires SMP worker concurrency");
		return;
	}

	for (index = 0; index < DEVRES_TEST_WORKERS; index++) {
		struct devres_test_worker *worker = &ctx->workers[index];
		unsigned int node;

		worker->dev = &ctx->dev;
		worker->error = 0;
		init_completion(&worker->done);
		for (node = 0; node < ARRAY_SIZE(worker->nodes); node++)
			devres_test_init_node(&worker->nodes[node]);
		INIT_WORK(&worker->work, devres_test_worker);
	}

	for (index = 0; index < DEVRES_TEST_WORKERS; index++)
		queue_work(system_dfl_wq, &ctx->workers[index].work);

	for (index = 0; index < DEVRES_TEST_WORKERS; index++) {
		struct completion *done = &ctx->workers[index].done;
		unsigned long timeout =
			msecs_to_jiffies(DEVRES_TEST_TIMEOUT_MS);
		long completed;

		completed = wait_for_completion_timeout(done, timeout);
		KUNIT_ASSERT_TRUE(test, completed);
		KUNIT_EXPECT_EQ(test, 0, ctx->workers[index].error);
	}

	KUNIT_EXPECT_TRUE(test, list_empty(&ctx->dev.devres_head));
}

#ifdef CONFIG_RUST_DEVRES_RESOURCE_STATE
static void devres_test_failure_recovery(struct kunit *test)
{
	struct devres_node node;
	struct devres_node *order[] = { &node };
	struct device dev;
	unsigned int stage;

	devres_test_init_device(&dev);
	devres_test_init_node(&node);
	devres_node_add(&dev, &node);

	rust_devres_resource_state_test_reset();
	stage = RUST_DEVRES_RESOURCE_STATE_TEST_FAIL_REMOVE_MATCH;
	rust_devres_resource_state_test_fail_next(stage);

	KUNIT_EXPECT_FALSE(test, devres_node_remove(&dev, &node));
	KUNIT_EXPECT_FALSE(test, list_empty(&node.entry));
	devres_test_expect_order(test, &dev, order, ARRAY_SIZE(order));
	KUNIT_EXPECT_EQ(test, 1,
			rust_devres_resource_state_test_failure_count());

	KUNIT_EXPECT_TRUE(test, devres_node_remove(&dev, &node));
	KUNIT_EXPECT_TRUE(test, list_empty(&node.entry));
	KUNIT_EXPECT_TRUE(test, list_empty(&dev.devres_head));
	rust_devres_resource_state_test_reset();
}
#endif

static struct kunit_case devres_resource_state_test_cases[] = {
	KUNIT_CASE(devres_test_list_state),
	KUNIT_CASE(devres_test_concurrent),
#ifdef CONFIG_RUST_DEVRES_RESOURCE_STATE
	KUNIT_CASE(devres_test_failure_recovery),
#endif
	{}
};

static struct kunit_suite devres_resource_state_test_suite = {
	.name = "devres_resource_state",
	.test_cases = devres_resource_state_test_cases,
};

kunit_test_suite(devres_resource_state_test_suite);
