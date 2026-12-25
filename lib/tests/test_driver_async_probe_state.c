// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/device/bus.h>
#include <linux/device/driver.h>
#include <linux/device.h>
#include <linux/driver-async-probe-state-rust.h>
#include <linux/errno.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/lockdep.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/slab.h>
#include <linux/string.h>

#define DRIVER_ASYNC_PROBE_TEST_WORKERS 4
#define DRIVER_ASYNC_PROBE_TEST_ITERATIONS 64
#define DRIVER_ASYNC_PROBE_TEST_TIMEOUT_MS 10000

struct driver_async_probe_test_device {
	struct device dev;
};

struct driver_async_probe_test_probe {
	atomic_t calls;
	atomic_t result;
	atomic_t gate;
	struct completion entered;
	struct completion release;
	struct completion done;
};

static struct driver_async_probe_test_probe test_probe_state;
static atomic_t test_match_result = ATOMIC_INIT(1);
static atomic_t test_workers_done = ATOMIC_INIT(0);
static atomic_t test_worker_errors = ATOMIC_INIT(0);
static struct completion test_workers_completion;

static int driver_async_probe_test_match(struct device *dev,
					 const struct device_driver *drv)
{
	return atomic_read(&test_match_result);
}

static const struct bus_type driver_async_probe_test_bus = {
	.name = "driver-async-probe-kunit",
	.match = driver_async_probe_test_match,
};

static int driver_async_probe_test_probe(struct device *dev)
{
	int result;

	atomic_inc(&test_probe_state.calls);
	if (atomic_read(&test_probe_state.gate)) {
		complete(&test_probe_state.entered);
		wait_for_completion(&test_probe_state.release);
	}
	result = atomic_read(&test_probe_state.result);
	complete(&test_probe_state.done);
	return result;
}

static struct device_driver driver_async_probe_test_sync_driver = {
	.name = "driver-async-probe-sync",
	.bus = &driver_async_probe_test_bus,
	.probe_type = PROBE_FORCE_SYNCHRONOUS,
	.probe = driver_async_probe_test_probe,
};

static struct device_driver driver_async_probe_test_async_driver = {
	.name = "driver-async-probe-async",
	.bus = &driver_async_probe_test_bus,
	.probe_type = PROBE_PREFER_ASYNCHRONOUS,
	.probe = driver_async_probe_test_probe,
};

#ifdef CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE
static const struct device_driver driver_async_probe_test_policy_driver = {
	.name = "driver-async-probe-policy",
	.bus = &driver_async_probe_test_bus,
	.probe_type = PROBE_DEFAULT_STRATEGY,
};
#endif

static void driver_async_probe_test_reset_probe(void)
{
	atomic_set(&test_probe_state.calls, 0);
	atomic_set(&test_probe_state.result, 0);
	atomic_set(&test_probe_state.gate, 0);
	init_completion(&test_probe_state.entered);
	init_completion(&test_probe_state.release);
	init_completion(&test_probe_state.done);
}

static void driver_async_probe_test_release(struct device *dev)
{
	struct driver_async_probe_test_device *test_dev;

	test_dev =
		container_of(dev, struct driver_async_probe_test_device, dev);
	kfree(test_dev);
}

static void driver_async_probe_test_device_action(void *data)
{
	device_unregister(data);
}

static void driver_async_probe_test_driver_action(void *data)
{
	driver_unregister(data);
}

static struct device *driver_async_probe_test_device_add(struct kunit *test,
							 const char *name)
{
	struct driver_async_probe_test_device *test_dev;
	struct device *dev;
	int ret;

	test_dev = kzalloc_obj(*test_dev);
	KUNIT_ASSERT_NOT_NULL(test, test_dev);
	dev = &test_dev->dev;
	dev->bus = &driver_async_probe_test_bus;
	dev->release = driver_async_probe_test_release;
	ret = dev_set_name(dev, "%s", name);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = device_register(dev);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = kunit_add_action_or_reset(
		test, driver_async_probe_test_device_action, dev);
	KUNIT_ASSERT_EQ(test, ret, 0);
	return dev;
}

static void driver_async_probe_test_driver_add(struct kunit *test,
					       struct device_driver *drv)
{
	int ret;

	ret = driver_register(drv);
	KUNIT_ASSERT_EQ(test, ret, 0);
	ret = kunit_add_action_or_reset(
		test, driver_async_probe_test_driver_action, drv);
	KUNIT_ASSERT_EQ(test, ret, 0);
}

static void driver_async_probe_test_reset_options_action(void *data)
{
	driver_async_probe_state_test_bridge(
		DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS, data, 0);
}

static char *driver_async_probe_test_options_install(struct kunit *test)
{
	char *options;
	int ret;

	options = kunit_kzalloc(test, DRIVER_ASYNC_PROBE_NAMES_MAX_LEN,
				GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, options);
	ret = kunit_add_action_or_reset(
		test, driver_async_probe_test_reset_options_action, options);
	KUNIT_ASSERT_EQ(test, ret, 0);
	return options;
}

static void driver_async_probe_test_reset_match_action(void *data)
{
	atomic_set(&test_match_result, 1);
}

static void driver_async_probe_test_reset_schedule_action(void *data)
{
	driver_async_probe_state_test_bridge(
		DRIVER_ASYNC_PROBE_BRIDGE_FORCE_SCHEDULE_FAILURE, NULL, 0);
}

static void driver_async_probe_test_reset_dead_action(void *data)
{
	driver_async_probe_state_test_bridge(DRIVER_ASYNC_PROBE_BRIDGE_SET_DEAD,
					     data, 0);
}

static const struct device_driver *
driver_async_probe_test_simple_driver(struct kunit *test, const char *name,
				      enum probe_type probe_type)
{
	struct device_driver *drv;

	drv = kunit_kzalloc(test, sizeof(*drv), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, drv);
	drv->name = name;
	drv->probe_type = probe_type;
	return drv;
}

static void driver_async_probe_test_policy(struct kunit *test)
{
	const struct device_driver *default_drv;
	const struct device_driver *prefer_drv;
	const struct device_driver *force_drv;
	char *options = driver_async_probe_test_options_install(test);

	default_drv = driver_async_probe_test_simple_driver(
		test, "default", PROBE_DEFAULT_STRATEGY);
	prefer_drv = driver_async_probe_test_simple_driver(
		test, "preferred", PROBE_PREFER_ASYNCHRONOUS);
	force_drv = driver_async_probe_test_simple_driver(
		test, "forced", PROBE_FORCE_SYNCHRONOUS);

	KUNIT_EXPECT_EQ(test, 1,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS, options,
				0));
	KUNIT_EXPECT_FALSE(test, driver_async_probe_state_test_bridge(
					 DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					 (void *)default_drv, 0));
	KUNIT_EXPECT_TRUE(test, driver_async_probe_state_test_bridge(
					DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					(void *)prefer_drv, 0));
	KUNIT_EXPECT_FALSE(test, driver_async_probe_state_test_bridge(
					 DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					 (void *)force_drv, 0));

	strscpy(options, "default", DRIVER_ASYNC_PROBE_NAMES_MAX_LEN);
	KUNIT_EXPECT_EQ(test, 1,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS, options,
				0));
	KUNIT_EXPECT_TRUE(test, driver_async_probe_state_test_bridge(
					DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					(void *)default_drv, 0));
	KUNIT_EXPECT_FALSE(test, driver_async_probe_state_test_bridge(
					 DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					 (void *)force_drv, 0));

	strscpy(options, "*,default", DRIVER_ASYNC_PROBE_NAMES_MAX_LEN);
	KUNIT_EXPECT_EQ(test, 1,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS, options,
				0));
	KUNIT_EXPECT_FALSE(test, driver_async_probe_state_test_bridge(
					 DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					 (void *)default_drv, 0));
	KUNIT_EXPECT_TRUE(test, driver_async_probe_state_test_bridge(
					DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					(void *)prefer_drv, 0));
	KUNIT_EXPECT_FALSE(test, driver_async_probe_state_test_bridge(
					 DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
					 (void *)force_drv, 0));

#ifdef CONFIG_MODULES
	{
		struct module *module;

		module = kunit_kzalloc(test, sizeof(*module), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, module);
		module->async_probe_requested = true;
		strscpy(options, "", DRIVER_ASYNC_PROBE_NAMES_MAX_LEN);
		KUNIT_EXPECT_EQ(test, 1,
				driver_async_probe_state_test_bridge(
					DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS,
					options, 0));
		((struct device_driver *)default_drv)->owner = module;
		KUNIT_EXPECT_TRUE(
			test, driver_async_probe_state_test_bridge(
				      DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
				      (void *)default_drv, 0));
		((struct device_driver *)default_drv)->owner = NULL;
	}
#else
	KUNIT_EXPECT_FALSE(test, module_requested_async_probing(NULL));
#endif
}

static void driver_async_probe_test_sync_attach(struct kunit *test)
{
	struct device *dev;
	struct device *unmatched;

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	atomic_set(&test_match_result, 1);
	KUNIT_ASSERT_EQ(
		test,
		kunit_add_action_or_reset(
			test, driver_async_probe_test_reset_match_action, NULL),
		0);

	driver_async_probe_test_driver_add(
		test, &driver_async_probe_test_sync_driver);
	dev = driver_async_probe_test_device_add(test, "async-probe-sync-dev");

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_probe_state.calls));
	KUNIT_EXPECT_PTR_EQ(test, dev->driver,
			    &driver_async_probe_test_sync_driver);
	KUNIT_EXPECT_TRUE(test, device_is_bound(dev));
	KUNIT_EXPECT_EQ(test, 1, device_attach(dev));

	atomic_set(&test_match_result, 0);
	unmatched = driver_async_probe_test_device_add(
		test, "async-probe-unmatched-dev");
	KUNIT_EXPECT_NULL(test, unmatched->driver);
	KUNIT_EXPECT_FALSE(test, device_is_bound(unmatched));
	KUNIT_EXPECT_EQ(test, 0, device_attach(unmatched));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_probe_state.calls));
}

static void driver_async_probe_test_device_two_pass(struct kunit *test)
{
	struct device *dev;
	long waited;

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	atomic_set(&test_match_result, 1);

	driver_async_probe_test_driver_add(
		test, &driver_async_probe_test_async_driver);
	dev = driver_async_probe_test_device_add(test,
						 "async-probe-device-pass");
	waited = wait_for_completion_timeout(
		&test_probe_state.done,
		msecs_to_jiffies(DRIVER_ASYNC_PROBE_TEST_TIMEOUT_MS));
	if (!waited) {
		KUNIT_FAIL(test, "device-side asynchronous probe timed out");
		return;
	}
	async_synchronize_full();

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_probe_state.calls));
	KUNIT_EXPECT_PTR_EQ(test, dev->driver,
			    &driver_async_probe_test_async_driver);
	KUNIT_EXPECT_TRUE(test, device_is_bound(dev));
	KUNIT_EXPECT_EQ(test, 0,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_ASYNC_DRIVER, dev,
				0));
}

static void driver_async_probe_test_driver_async_slot(struct kunit *test)
{
	struct device *dev;
	long waited;

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	atomic_set(&test_probe_state.gate, 1);

	dev = driver_async_probe_test_device_add(test,
						 "async-probe-driver-pass");
	driver_async_probe_test_driver_add(
		test, &driver_async_probe_test_async_driver);

	waited = wait_for_completion_timeout(
		&test_probe_state.entered,
		msecs_to_jiffies(DRIVER_ASYNC_PROBE_TEST_TIMEOUT_MS));
	if (!waited) {
		complete_all(&test_probe_state.release);
		KUNIT_FAIL(test,
			   "driver-side asynchronous probe did not enter");
		return;
	}

	KUNIT_EXPECT_EQ(test, 0,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_ASYNC_DRIVER, dev,
				0));
	complete_all(&test_probe_state.release);
	waited = wait_for_completion_timeout(
		&test_probe_state.done,
		msecs_to_jiffies(DRIVER_ASYNC_PROBE_TEST_TIMEOUT_MS));
	if (!waited) {
		KUNIT_FAIL(test,
			   "driver-side asynchronous probe did not finish");
		return;
	}
	async_synchronize_full();

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_probe_state.calls));
	KUNIT_EXPECT_PTR_EQ(test, dev->driver,
			    &driver_async_probe_test_async_driver);
	KUNIT_EXPECT_TRUE(test, device_is_bound(dev));
}

static void driver_async_probe_test_occupied_driver(struct kunit *test)
{
	struct device *dev;

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	atomic_set(&test_match_result, 1);

	driver_async_probe_test_driver_add(
		test, &driver_async_probe_test_sync_driver);
	dev = driver_async_probe_test_device_add(test,
						 "async-probe-occupied-device");
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_probe_state.calls));
	KUNIT_EXPECT_PTR_EQ(test, dev->driver,
			    &driver_async_probe_test_sync_driver);

	driver_async_probe_test_driver_add(
		test, &driver_async_probe_test_async_driver);

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_probe_state.calls));
	KUNIT_EXPECT_PTR_EQ(test, dev->driver,
			    &driver_async_probe_test_sync_driver);
	KUNIT_EXPECT_TRUE(test, device_is_bound(dev));
	KUNIT_EXPECT_EQ(test, 0,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_ASYNC_DRIVER, dev,
				0));
#ifdef CONFIG_LOCKDEP
	KUNIT_EXPECT_NE(test, lockdep_is_held(&dev->mutex), LOCK_STATE_HELD);
#else
	KUNIT_EXPECT_FALSE(test, mutex_is_locked(&dev->mutex));
#endif
}

static void driver_async_probe_test_schedule_failure_retry(struct kunit *test)
{
	struct device *dev;
	int ret;

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	ret = kunit_add_action_or_reset(
		test, driver_async_probe_test_reset_schedule_action, NULL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	KUNIT_ASSERT_EQ(
		test,
		driver_async_probe_state_test_bridge(
			DRIVER_ASYNC_PROBE_BRIDGE_FORCE_SCHEDULE_FAILURE, NULL,
			1),
		0);

	driver_async_probe_test_driver_add(
		test, &driver_async_probe_test_async_driver);
	dev = driver_async_probe_test_device_add(test,
						 "async-probe-schedule-retry");

	KUNIT_EXPECT_EQ(test, 1, atomic_read(&test_probe_state.calls));
	KUNIT_EXPECT_PTR_EQ(test, dev->driver,
			    &driver_async_probe_test_async_driver);
	KUNIT_EXPECT_TRUE(test, device_is_bound(dev));
}

static void driver_async_probe_test_match_deferral(struct kunit *test)
{
	struct device *dev;
	int ret;

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	ret = kunit_add_action_or_reset(
		test, driver_async_probe_test_reset_match_action, NULL);
	KUNIT_ASSERT_EQ(test, ret, 0);
	atomic_set(&test_match_result, -EPROBE_DEFER);

	dev = driver_async_probe_test_device_add(test,
						 "async-probe-deferred-device");
	driver_async_probe_test_driver_add(
		test, &driver_async_probe_test_sync_driver);

	KUNIT_EXPECT_NULL(test, dev->driver);
	KUNIT_EXPECT_FALSE(test, device_is_bound(dev));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&test_probe_state.calls));
	KUNIT_EXPECT_TRUE(test, driver_async_probe_state_test_bridge(
					DRIVER_ASYNC_PROBE_BRIDGE_DEFERRED_NODE,
					dev, 0));
}

static void driver_async_probe_test_dead_device(struct kunit *test)
{
	struct device *dev;
	int ret;

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	atomic_set(&test_match_result, 1);
	dev = driver_async_probe_test_device_add(test,
						 "async-probe-dead-device");
	ret = kunit_add_action_or_reset(
		test, driver_async_probe_test_reset_dead_action, dev);
	KUNIT_ASSERT_EQ(test, ret, 0);
	KUNIT_ASSERT_EQ(test,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_SET_DEAD, dev, 1),
			0);

	KUNIT_EXPECT_EQ(test, 0, device_attach(dev));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&test_probe_state.calls));
}

static int driver_async_probe_test_worker(void *data)
{
	struct device *dev = data;
	int index;

	for (index = 0; index < DRIVER_ASYNC_PROBE_TEST_ITERATIONS; index++) {
		if (device_attach(dev))
			atomic_inc(&test_worker_errors);
	}

	atomic_inc(&test_workers_done);
	complete(&test_workers_completion);
	return 0;
}

static void driver_async_probe_test_concurrent_attach(struct kunit *test)
{
	struct device *dev;
	struct task_struct *tasks[DRIVER_ASYNC_PROBE_TEST_WORKERS];
	int index;

	if (num_online_cpus() < 2)
		kunit_skip(test, "requires at least two online CPUs");

	driver_async_probe_test_reset_probe();
	driver_async_probe_test_options_install(test);
	atomic_set(&test_match_result, 1);
	dev = driver_async_probe_test_device_add(
		test, "async-probe-concurrent-device");
	atomic_set(&test_workers_done, 0);
	atomic_set(&test_worker_errors, 0);
	init_completion(&test_workers_completion);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(driver_async_probe_test_worker, dev,
					   "async-probe-worker-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}
	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&test_workers_completion);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks),
			atomic_read(&test_workers_done));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&test_worker_errors));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&test_probe_state.calls));
}

#ifdef CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE
static void driver_async_probe_test_failure_injection(struct kunit *test)
{
	long result;
	unsigned int stage;

	rust_driver_async_probe_state_test_reset();
	for (stage = 0; stage < DRIVER_ASYNC_PROBE_TEST_STAGE_COUNT; stage++) {
		rust_driver_async_probe_state_test_fail_next(stage);
		switch (stage) {
		case DRIVER_ASYNC_PROBE_TEST_SAVE_OPTIONS:
			result = driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS, "", 0);
			KUNIT_EXPECT_EQ(test, 0, result);
			break;
		case DRIVER_ASYNC_PROBE_TEST_ALLOWS_ASYNC:
			result = driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS, NULL,
				0);
			KUNIT_EXPECT_EQ(test, 0, result);
			break;
		case DRIVER_ASYNC_PROBE_TEST_DEVICE_MATCH_DRIVER:
			KUNIT_EXPECT_EQ(test, 0,
					__device_attach_driver(NULL, NULL));
			break;
		case DRIVER_ASYNC_PROBE_TEST_DEVICE_ASYNC_HELPER:
			__device_attach_async_helper(NULL, 0);
			break;
		case DRIVER_ASYNC_PROBE_TEST_DEVICE_ATTACH:
			KUNIT_EXPECT_EQ(test, 0, __device_attach(NULL, false));
			break;
		case DRIVER_ASYNC_PROBE_TEST_DEVICE_ATTACH_PUBLIC:
			KUNIT_EXPECT_EQ(test, 0, device_attach(NULL));
			break;
		case DRIVER_ASYNC_PROBE_TEST_DEVICE_INITIAL_PROBE:
			device_initial_probe(NULL);
			break;
		case DRIVER_ASYNC_PROBE_TEST_DRIVER_ASYNC_HELPER:
			__driver_attach_async_helper(NULL, 0);
			break;
		case DRIVER_ASYNC_PROBE_TEST_DRIVER_MATCH:
			KUNIT_EXPECT_EQ(test, 0, __driver_attach(NULL, NULL));
			break;
		case DRIVER_ASYNC_PROBE_TEST_DRIVER_ATTACH_PUBLIC:
			KUNIT_EXPECT_EQ(test, 0, driver_attach(NULL));
			break;
		}
	}
	KUNIT_EXPECT_EQ(test, DRIVER_ASYNC_PROBE_TEST_STAGE_COUNT,
			rust_driver_async_probe_state_test_failure_count());
}

static void driver_async_probe_test_trace_order(struct kunit *test)
{
	const unsigned int expected[] = {
		DRIVER_ASYNC_PROBE_TEST_SAVE_OPTIONS,
		DRIVER_ASYNC_PROBE_TEST_ALLOWS_ASYNC,
		DRIVER_ASYNC_PROBE_TEST_DEVICE_ATTACH_PUBLIC,
		DRIVER_ASYNC_PROBE_TEST_DEVICE_ATTACH,
		DRIVER_ASYNC_PROBE_TEST_DEVICE_INITIAL_PROBE,
		DRIVER_ASYNC_PROBE_TEST_DEVICE_ATTACH,
		DRIVER_ASYNC_PROBE_TEST_DRIVER_ATTACH_PUBLIC,
		DRIVER_ASYNC_PROBE_TEST_DRIVER_MATCH,
	};
	struct device *dev;
	unsigned int index;

	driver_async_probe_test_options_install(test);
	driver_async_probe_test_reset_probe();
	atomic_set(&test_match_result, 1);
	dev = driver_async_probe_test_device_add(test,
						 "async-probe-trace-device");

	rust_driver_async_probe_state_test_reset();
	rust_driver_async_probe_state_test_capture(true);
	KUNIT_EXPECT_EQ(test, 1,
			driver_async_probe_state_test_bridge(
				DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS, "", 0));
	KUNIT_EXPECT_FALSE(
		test,
		driver_async_probe_state_test_bridge(
			DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS,
			(void *)&driver_async_probe_test_policy_driver, 0));
	KUNIT_EXPECT_EQ(test, 0, device_attach(dev));
	device_initial_probe(dev);

	atomic_set(&test_match_result, 0);
	KUNIT_EXPECT_EQ(test, 0,
			driver_attach(&driver_async_probe_test_policy_driver));
	atomic_set(&test_match_result, 1);
	rust_driver_async_probe_state_test_capture(false);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(expected),
			rust_driver_async_probe_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(expected); index++)
		KUNIT_EXPECT_EQ(
			test, expected[index],
			rust_driver_async_probe_state_test_trace_at(index));
}
#endif

static struct kunit_case driver_async_probe_state_test_cases[] = {
	KUNIT_CASE(driver_async_probe_test_policy),
	KUNIT_CASE(driver_async_probe_test_sync_attach),
	KUNIT_CASE(driver_async_probe_test_device_two_pass),
	KUNIT_CASE(driver_async_probe_test_driver_async_slot),
	KUNIT_CASE(driver_async_probe_test_occupied_driver),
	KUNIT_CASE(driver_async_probe_test_schedule_failure_retry),
	KUNIT_CASE(driver_async_probe_test_match_deferral),
	KUNIT_CASE(driver_async_probe_test_dead_device),
	KUNIT_CASE(driver_async_probe_test_concurrent_attach),
#ifdef CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE
	KUNIT_CASE(driver_async_probe_test_failure_injection),
	KUNIT_CASE(driver_async_probe_test_trace_order),
#endif
	{}
};

static int driver_async_probe_state_test_suite_init(struct kunit_suite *suite)
{
	return bus_register(&driver_async_probe_test_bus);
}

static void driver_async_probe_state_test_suite_exit(struct kunit_suite *suite)
{
	bus_unregister(&driver_async_probe_test_bus);
}

static struct kunit_suite driver_async_probe_state_test_suite = {
	.name = "driver-async-probe-state",
	.suite_init = driver_async_probe_state_test_suite_init,
	.suite_exit = driver_async_probe_state_test_suite_exit,
	.test_cases = driver_async_probe_state_test_cases,
};

kunit_test_suite(driver_async_probe_state_test_suite);
