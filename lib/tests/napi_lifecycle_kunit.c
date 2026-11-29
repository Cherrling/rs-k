// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/kthread.h>
#include <linux/napi-lifecycle-rust.h>
#include <linux/netdevice.h>
#include <linux/sched.h>

#define NAPI_TEST_WORKERS	4
#define NAPI_TEST_ITERATIONS	64
#define NAPI_TEST_TIMEOUT	(5 * HZ)

struct napi_test_context {
	struct napi_struct napi;
	struct completion first_poll;
	atomic_t polls;
};

struct napi_test_worker {
	struct completion done;
	struct napi_test_context *context;
	unsigned int errors;
};

static const struct net_device_ops napi_test_ops = {};

static void napi_test_setup(struct net_device *dev)
{
	ether_setup(dev);
	dev->netdev_ops = &napi_test_ops;
}

static struct net_device *napi_test_alloc_dev(void)
{
	return alloc_netdev_mqs(0, "rna%d", NET_NAME_UNKNOWN, napi_test_setup,
				1, 1);
}

static int napi_test_poll(struct napi_struct *napi, int budget)
{
	struct napi_test_context *context =
		container_of(napi, struct napi_test_context, napi);

	atomic_inc(&context->polls);
	complete(&context->first_poll);
	napi_complete(napi);
	return 1;
}

static void napi_test_prepare(struct kunit *test,
			      struct napi_test_context *context,
			      struct net_device *dev)
{
	memset(context, 0, sizeof(*context));
	init_completion(&context->first_poll);
	atomic_set(&context->polls, 0);
	netif_napi_add(dev, &context->napi, napi_test_poll);
	KUNIT_ASSERT_EQ(test, BIT(NAPI_STATE_LISTED),
			context->napi.state & BIT(NAPI_STATE_LISTED));
}

static void napi_test_cleanup(struct napi_test_context *context)
{
	napi_disable(&context->napi);
	netif_napi_del(&context->napi);
}

static void napi_test_lifecycle(struct kunit *test)
{
	struct napi_test_context context;
	struct net_device *dev = napi_test_alloc_dev();

	KUNIT_ASSERT_NOT_NULL(test, dev);
	napi_test_prepare(test, &context, dev);
	KUNIT_EXPECT_TRUE(test, napi_is_scheduled(&context.napi));

	napi_enable(&context.napi);
	KUNIT_EXPECT_FALSE(test, napi_is_scheduled(&context.napi));
	napi_disable(&context.napi);
	KUNIT_EXPECT_TRUE(test, napi_is_scheduled(&context.napi));
	KUNIT_EXPECT_EQ(test, 0U, atomic_read(&context.polls));

	napi_enable(&context.napi);
	napi_test_cleanup(&context);
	free_netdev(dev);
}

static void napi_test_schedule_complete(struct kunit *test)
{
	struct napi_test_context context;
	struct net_device *dev = napi_test_alloc_dev();

	KUNIT_ASSERT_NOT_NULL(test, dev);
	napi_test_prepare(test, &context, dev);
	napi_enable(&context.napi);

	KUNIT_EXPECT_TRUE(test, napi_schedule(&context.napi));
	napi_synchronize(&context.napi);
	KUNIT_EXPECT_GT(test, atomic_read(&context.polls), 0);

	napi_test_cleanup(&context);
	free_netdev(dev);
}

static void napi_test_registered_device(struct kunit *test)
{
	struct napi_test_context context;
	struct net_device *dev = napi_test_alloc_dev();
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	napi_test_prepare(test, &context, dev);
	napi_enable(&context.napi);
	ret = register_netdev(dev);
	KUNIT_ASSERT_EQ(test, 0, ret);

	KUNIT_EXPECT_TRUE(test, napi_schedule(&context.napi));
	napi_synchronize(&context.napi);
	KUNIT_EXPECT_GT(test, atomic_read(&context.polls), 0);

	unregister_netdev(dev);
	napi_test_cleanup(&context);
	free_netdev(dev);
}

static void napi_test_threaded_polling(struct kunit *test)
{
	struct napi_test_context context;
	struct net_device *dev = napi_test_alloc_dev();
	unsigned long completed;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	dev->threaded = NETDEV_NAPI_THREADED_ENABLED;
	napi_test_prepare(test, &context, dev);
	KUNIT_ASSERT_NOT_NULL(test, context.napi.thread);
	napi_enable(&context.napi);

	KUNIT_ASSERT_TRUE(test, napi_schedule(&context.napi));
	completed = wait_for_completion_timeout(&context.first_poll,
						NAPI_TEST_TIMEOUT);
	KUNIT_EXPECT_NE(test, 0, completed);
	napi_test_cleanup(&context);
	free_netdev(dev);
}

static int napi_test_worker(void *data)
{
	struct napi_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < NAPI_TEST_ITERATIONS; iteration++) {
		napi_schedule(&worker->context->napi);
		cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void napi_test_concurrent_schedule(struct kunit *test)
{
	struct napi_test_context context;
	struct napi_test_worker workers[NAPI_TEST_WORKERS] = {};
	struct task_struct *tasks[NAPI_TEST_WORKERS] = {};
	struct net_device *dev = napi_test_alloc_dev();
	bool timed_out = false;
	unsigned int index;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	napi_test_prepare(test, &context, dev);
	napi_enable(&context.napi);

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		workers[index].context = &context;
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(napi_test_worker, &workers[index],
					   "napi-kunit-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 NAPI_TEST_TIMEOUT))
			timed_out = true;
	}
	napi_synchronize(&context.napi);
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}

	KUNIT_EXPECT_FALSE(test, timed_out);
	KUNIT_EXPECT_GT(test, atomic_read(&context.polls), 0);
	napi_test_cleanup(&context);
	free_netdev(dev);
}

static void napi_test_config_lifecycle(struct kunit *test)
{
	struct napi_test_context context = {};
	struct net_device *dev = napi_test_alloc_dev();

	KUNIT_ASSERT_NOT_NULL(test, dev);
	atomic_set(&context.polls, 0);
	netif_napi_add_config(dev, &context.napi, napi_test_poll, 0);
	KUNIT_EXPECT_EQ(test, 0, context.napi.index);
	KUNIT_EXPECT_NOT_NULL(test, context.napi.config);

	napi_enable(&context.napi);
	napi_disable(&context.napi);
	napi_enable(&context.napi);
	napi_test_cleanup(&context);
	KUNIT_EXPECT_NULL(test, context.napi.config);
	KUNIT_EXPECT_TRUE(test, list_empty(&dev->napi_list));
	free_netdev(dev);
}

#ifdef CONFIG_RUST_NAPI_LIFECYCLE
static void napi_test_threaded_rollback(struct kunit *test)
{
	struct napi_test_context context = {};
	struct net_device *dev = napi_test_alloc_dev();
	unsigned int before;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	atomic_set(&context.polls, 0);
	rust_napi_test_reset();
	before = rust_napi_test_failure_count();
	dev->threaded = NETDEV_NAPI_THREADED_ENABLED;
	rust_napi_test_fail_next(RUST_NAPI_TEST_FAIL_THREAD);

	netif_napi_add(dev, &context.napi, napi_test_poll);
	KUNIT_EXPECT_EQ(test, NETDEV_NAPI_THREADED_DISABLED, dev->threaded);
	KUNIT_EXPECT_EQ(test, before + 1, rust_napi_test_failure_count());
	KUNIT_EXPECT_NULL(test, context.napi.thread);

	netif_napi_del(&context.napi);
	free_netdev(dev);
	rust_napi_test_reset();
}
#endif

static struct kunit_case napi_lifecycle_test_cases[] = {
	KUNIT_CASE(napi_test_lifecycle),
	KUNIT_CASE(napi_test_schedule_complete),
	KUNIT_CASE(napi_test_registered_device),
	KUNIT_CASE(napi_test_threaded_polling),
	KUNIT_CASE(napi_test_concurrent_schedule),
	KUNIT_CASE(napi_test_config_lifecycle),
#ifdef CONFIG_RUST_NAPI_LIFECYCLE
	KUNIT_CASE(napi_test_threaded_rollback),
#endif
	{}
};

static struct kunit_suite napi_lifecycle_test_suite = {
	.name = "napi_lifecycle",
	.test_cases = napi_lifecycle_test_cases,
};

kunit_test_suite(napi_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for NAPI lifecycle policy");
MODULE_LICENSE("GPL");
