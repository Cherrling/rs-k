// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/etherdevice.h>
#include <linux/kthread.h>
#include <linux/netdev-lifecycle-rust.h>
#include <linux/netdevice.h>
#include <linux/rtnetlink.h>
#include <linux/sched.h>

#define NETDEV_TEST_WORKERS	4
#define NETDEV_TEST_ITERATIONS	32
#define NETDEV_TEST_TIMEOUT	(5 * HZ)

struct netdev_test_worker {
	struct completion done;
	unsigned int errors;
};

static const struct net_device_ops netdev_test_ops = {};
#ifdef CONFIG_RUST_NETDEV_LIFECYCLE
static atomic_t netdev_test_uninit_count = ATOMIC_INIT(0);

static int netdev_test_ndo_init(struct net_device *dev)
{
	return 0;
}

static void netdev_test_ndo_uninit(struct net_device *dev)
{
	atomic_inc(&netdev_test_uninit_count);
}

static const struct net_device_ops netdev_test_rollback_ops = {
	.ndo_init = netdev_test_ndo_init,
	.ndo_uninit = netdev_test_ndo_uninit,
};
#endif

static void netdev_test_setup(struct net_device *dev)
{
	ether_setup(dev);
	dev->netdev_ops = &netdev_test_ops;
}

static struct net_device *
netdev_test_alloc(const char *name, unsigned int txqs, unsigned int rxqs)
{
	return alloc_netdev_mqs(0, name, NET_NAME_UNKNOWN, netdev_test_setup,
				txqs, rxqs);
}

static void netdev_test_alloc_free(struct kunit *test)
{
	struct net_device *dev = netdev_test_alloc("rsta%d", 2, 2);

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_EXPECT_EQ(test, 2U, dev->num_tx_queues);
	KUNIT_EXPECT_EQ(test, 2U, dev->num_rx_queues);
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, dev->_tx);
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, dev->_rx);
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, dev->ethtool);
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, dev->cfg);
	KUNIT_EXPECT_NOT_ERR_OR_NULL(test, dev->napi_config);
	free_netdev(dev);
}

static void netdev_test_validation(struct kunit *test)
{
	KUNIT_EXPECT_NULL(test, netdev_test_alloc("rstv%d", 0, 1));
	KUNIT_EXPECT_NULL(test, netdev_test_alloc("rstv%d", 1, 0));
}

static void netdev_test_dummy(struct kunit *test)
{
	struct net_device *dev = alloc_netdev_dummy(0);

	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_EXPECT_EQ(test, NETREG_DUMMY, dev->reg_state);
	KUNIT_EXPECT_TRUE(test, netif_running(dev));
	free_netdev(dev);
}

static void netdev_test_register_unregister(struct kunit *test)
{
	struct net_device *dev = netdev_test_alloc("rsreg%d", 1, 1);
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	ret = register_netdev(dev);
	KUNIT_ASSERT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, NETREG_REGISTERED, dev->reg_state);
	KUNIT_EXPECT_TRUE(test, netif_device_present(dev));

	unregister_netdev(dev);
	KUNIT_EXPECT_EQ(test, NETREG_UNREGISTERED, dev->reg_state);
	free_netdev(dev);
}

static void netdev_test_duplicate_name(struct kunit *test)
{
	struct net_device *first = netdev_test_alloc("rsdup0", 1, 1);
	struct net_device *second = netdev_test_alloc("rsdup0", 1, 1);
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);
	ret = register_netdev(first);
	KUNIT_ASSERT_EQ(test, 0, ret);

	ret = register_netdev(second);
	KUNIT_EXPECT_EQ(test, -EEXIST, ret);
	KUNIT_EXPECT_EQ(test, NETREG_UNINITIALIZED, second->reg_state);
	free_netdev(second);

	unregister_netdev(first);
	free_netdev(first);
}

static void netdev_test_unregister_many(struct kunit *test)
{
	struct net_device *devices[3];
	LIST_HEAD(head);
	unsigned int index;
	int ret;

	for (index = 0; index < ARRAY_SIZE(devices); index++) {
		devices[index] = netdev_test_alloc("rstm%d", 1, 1);
		KUNIT_ASSERT_NOT_NULL(test, devices[index]);
		ret = register_netdev(devices[index]);
		KUNIT_ASSERT_EQ(test, 0, ret);
	}

	rtnl_lock();
	for (index = 0; index < ARRAY_SIZE(devices); index++)
		unregister_netdevice_queue(devices[index], &head);
	unregister_netdevice_many(&head);
	rtnl_unlock();

	for (index = 0; index < ARRAY_SIZE(devices); index++) {
		KUNIT_EXPECT_EQ(test, NETREG_UNREGISTERED,
				devices[index]->reg_state);
		free_netdev(devices[index]);
	}
}

static int netdev_test_worker(void *data)
{
	struct netdev_test_worker *worker = data;
	unsigned int iteration;

	for (iteration = 0; iteration < NETDEV_TEST_ITERATIONS; iteration++) {
		struct net_device *dev = netdev_test_alloc("rstw%d", 2, 2);

		if (!dev) {
			worker->errors++;
			break;
		}
		free_netdev(dev);
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

static void netdev_test_concurrent_alloc(struct kunit *test)
{
	struct netdev_test_worker workers[NETDEV_TEST_WORKERS] = {};
	struct task_struct *tasks[NETDEV_TEST_WORKERS] = {};
	bool timed_out = false;
	unsigned int index;

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		init_completion(&workers[index].done);
		tasks[index] = kthread_run(netdev_test_worker, &workers[index],
					   "netdev-kunit-%u", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR_OR_NULL(tasks[index]));
		get_task_struct(tasks[index]);
	}

	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		if (!wait_for_completion_timeout(&workers[index].done,
						 NETDEV_TEST_TIMEOUT))
			timed_out = true;
	}
	for (index = 0; index < ARRAY_SIZE(workers); index++) {
		KUNIT_EXPECT_EQ(test, 0, kthread_stop_put(tasks[index]));
		KUNIT_EXPECT_EQ(test, 0, workers[index].errors);
	}
	KUNIT_EXPECT_FALSE(test, timed_out);
}

#ifdef CONFIG_RUST_NETDEV_LIFECYCLE
static void netdev_test_registration_driver_rollback(struct kunit *test)
{
	struct net_device *dev = netdev_test_alloc("rstrb%d", 1, 1);
	int ret;

	KUNIT_ASSERT_NOT_NULL(test, dev);
	dev->netdev_ops = &netdev_test_rollback_ops;
	atomic_set(&netdev_test_uninit_count, 0);
	rust_netdev_test_reset();
	rust_netdev_test_fail_next(RUST_NETDEV_TEST_FAIL_PCPU_STATS);

	ret = register_netdev(dev);
	KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&netdev_test_uninit_count));
	KUNIT_EXPECT_EQ(test, NETREG_UNINITIALIZED, dev->reg_state);
	free_netdev(dev);
	rust_netdev_test_reset();
}

static void netdev_test_injected_allocation_failures(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_NETDEV_TEST_FAIL_ALLOC,
		RUST_NETDEV_TEST_FAIL_REFS,
		RUST_NETDEV_TEST_FAIL_ADDRS,
		RUST_NETDEV_TEST_FAIL_TXQ,
		RUST_NETDEV_TEST_FAIL_RXQ,
		RUST_NETDEV_TEST_FAIL_ETHTOOL,
		RUST_NETDEV_TEST_FAIL_CFG,
		RUST_NETDEV_TEST_FAIL_NAPI,
	};
	unsigned int index;

	rust_netdev_test_reset();
	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		unsigned int before = rust_netdev_test_failure_count();

		rust_netdev_test_fail_next(stages[index]);
		KUNIT_EXPECT_NULL(test, netdev_test_alloc("rstf%d", 2, 2));
		KUNIT_EXPECT_EQ(test, before + 1,
				rust_netdev_test_failure_count());
	}
	rust_netdev_test_reset();
}

static void netdev_test_injected_registration_failures(struct kunit *test)
{
	static const unsigned int stages[] = {
		RUST_NETDEV_TEST_FAIL_NAME_NODE,
		RUST_NETDEV_TEST_FAIL_PCPU_STATS,
		RUST_NETDEV_TEST_FAIL_INDEX,
		RUST_NETDEV_TEST_FAIL_POST_INIT,
	};
	unsigned int index;
	int ret;

	rust_netdev_test_reset();
	for (index = 0; index < ARRAY_SIZE(stages); index++) {
		struct net_device *dev = netdev_test_alloc("rstfr%d", 1, 1);
		unsigned int before = rust_netdev_test_failure_count();

		KUNIT_ASSERT_NOT_NULL(test, dev);
		rust_netdev_test_fail_next(stages[index]);
		ret = register_netdev(dev);
		KUNIT_EXPECT_EQ(test, -ENOMEM, ret);
		KUNIT_EXPECT_EQ(test, NETREG_UNINITIALIZED, dev->reg_state);
		KUNIT_EXPECT_EQ(test, before + 1,
				rust_netdev_test_failure_count());
		free_netdev(dev);
	}
	rust_netdev_test_reset();
}
#endif

static struct kunit_case netdev_lifecycle_test_cases[] = {
	KUNIT_CASE(netdev_test_alloc_free),
	KUNIT_CASE(netdev_test_validation),
	KUNIT_CASE(netdev_test_dummy),
	KUNIT_CASE(netdev_test_register_unregister),
	KUNIT_CASE(netdev_test_duplicate_name),
	KUNIT_CASE(netdev_test_unregister_many),
	KUNIT_CASE(netdev_test_concurrent_alloc),
#ifdef CONFIG_RUST_NETDEV_LIFECYCLE
	KUNIT_CASE(netdev_test_registration_driver_rollback),
	KUNIT_CASE(netdev_test_injected_allocation_failures),
	KUNIT_CASE(netdev_test_injected_registration_failures),
#endif
	{}
};

static struct kunit_suite netdev_lifecycle_test_suite = {
	.name = "netdev_lifecycle",
	.test_cases = netdev_lifecycle_test_cases,
};

kunit_test_suite(netdev_lifecycle_test_suite);

MODULE_DESCRIPTION("KUnit tests for network-device lifecycle policy");
MODULE_LICENSE("GPL");
