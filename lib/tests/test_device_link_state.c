// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/device-link-state-rust.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/limits.h>
#include <linux/pm_runtime.h>
#include <linux/sched.h>

enum device_link_test_stage {
	DEVICE_LINK_TEST_ADD,
	DEVICE_LINK_TEST_CHECK_SUPPLIERS,
	DEVICE_LINK_TEST_BOUND,
	DEVICE_LINK_TEST_NO_DRIVER,
	DEVICE_LINK_TEST_CLEANUP,
	DEVICE_LINK_TEST_BUSY,
	DEVICE_LINK_TEST_PURGE,
	DEVICE_LINK_TEST_CONCURRENT,
};

enum device_link_test_class {
	DEVICE_LINK_TEST_INVALID,
	DEVICE_LINK_TEST_STATELESS,
	DEVICE_LINK_TEST_MANAGED,
	DEVICE_LINK_TEST_SYNC_STATE_ONLY,
};

static atomic_t worker_count = ATOMIC_INIT(0);
static atomic_t worker_failures = ATOMIC_INIT(0);
static struct completion workers_done;

struct device_link_worker_args {
	struct device *consumer;
	struct device *supplier;
};

struct device_link_unregistered_device {
	struct device dev;
};

static void device_link_unregistered_release(struct device *dev)
{
	struct device_link_unregistered_device *test_dev;

	test_dev =
		container_of(dev, struct device_link_unregistered_device, dev);
	kfree(test_dev);
}

static int device_link_state_worker(void *data)
{
	struct device_link_worker_args *args = data;
	struct device_link *link;
	int index;

	for (index = 0; index < 64; index++) {
		link = device_link_add(args->consumer, args->supplier,
				       DL_FLAG_STATELESS);
		if (!link) {
			atomic_inc(&worker_failures);
			break;
		}
		device_link_del(link);
		rust_device_link_test_observe_concurrent();
	}

	atomic_inc(&worker_count);
	complete(&workers_done);
	return 0;
}

static void expect_classification(struct kunit *test, u32 flags, int expected)
{
	int actual = rust_device_link_test_classify(flags);

	KUNIT_EXPECT_EQ(test, expected, actual);
}

static void expect_initial_state(struct kunit *test, int consumer_status,
				 int supplier_status, int expected)
{
	int actual;

	actual = rust_device_link_test_initial_state(consumer_status,
						     supplier_status);
	KUNIT_EXPECT_EQ(test, expected, actual);
}

static void device_link_state_test_flag_classification(struct kunit *test)
{
	u32 valid = rust_device_link_test_managed_flags();
	u32 flags;
	bool sync;

	expect_classification(test, 0, DEVICE_LINK_TEST_MANAGED);
	expect_classification(test, DL_FLAG_STATELESS,
			      DEVICE_LINK_TEST_STATELESS);
	expect_classification(test, DL_FLAG_SYNC_STATE_ONLY,
			      DEVICE_LINK_TEST_SYNC_STATE_ONLY);
	expect_classification(test,
			      DL_FLAG_STATELESS | DL_FLAG_AUTOREMOVE_CONSUMER,
			      DEVICE_LINK_TEST_INVALID);
	flags = DL_FLAG_AUTOPROBE_CONSUMER | DL_FLAG_AUTOREMOVE_SUPPLIER;
	expect_classification(test, flags, DEVICE_LINK_TEST_INVALID);
	expect_classification(test,
			      DL_FLAG_SYNC_STATE_ONLY | DL_FLAG_RPM_ACTIVE,
			      DEVICE_LINK_TEST_INVALID);
	KUNIT_EXPECT_EQ(test, 0, valid & DL_FLAG_MANAGED);
	KUNIT_EXPECT_TRUE(test, valid & DL_FLAG_STATELESS);
	KUNIT_EXPECT_TRUE(test, valid & DL_FLAG_SYNC_STATE_ONLY);
	flags = DL_FLAG_SYNC_STATE_ONLY | DL_FLAG_MANAGED | DL_FLAG_INFERRED |
		DL_FLAG_CYCLE;
	sync = device_link_flag_is_sync_state_only(flags);
	KUNIT_EXPECT_TRUE(test, sync);
	flags = DL_FLAG_SYNC_STATE_ONLY | DL_FLAG_PM_RUNTIME;
	sync = device_link_flag_is_sync_state_only(flags);
	KUNIT_EXPECT_FALSE(test, sync);
}

static void device_link_state_test_initial_states(struct kunit *test)
{
	expect_initial_state(test, DL_DEV_NO_DRIVER, DL_DEV_NO_DRIVER,
			     DL_STATE_DORMANT);
	expect_initial_state(test, DL_DEV_NO_DRIVER, DL_DEV_PROBING,
			     DL_STATE_DORMANT);
	expect_initial_state(test, DL_DEV_PROBING, DL_DEV_PROBING,
			     DL_STATE_CONSUMER_PROBE);
	expect_initial_state(test, DL_DEV_NO_DRIVER, DL_DEV_DRIVER_BOUND,
			     DL_STATE_AVAILABLE);
	expect_initial_state(test, DL_DEV_PROBING, DL_DEV_DRIVER_BOUND,
			     DL_STATE_CONSUMER_PROBE);
	expect_initial_state(test, DL_DEV_DRIVER_BOUND, DL_DEV_DRIVER_BOUND,
			     DL_STATE_ACTIVE);
	expect_initial_state(test, DL_DEV_DRIVER_BOUND, DL_DEV_UNBINDING,
			     DL_STATE_SUPPLIER_UNBIND);
}

static void device_link_state_test_invalid_admission(struct kunit *test)
{
	struct device_link_unregistered_device *unregistered_supplier;
	struct device *supplier;
	struct device *consumer;

	supplier = root_device_register("device-link-invalid-supplier");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, supplier);
	consumer = root_device_register("device-link-invalid-consumer");
	if (IS_ERR_OR_NULL(consumer)) {
		root_device_unregister(supplier);
		KUNIT_FAIL(test, "failed to register consumer");
	}

	KUNIT_EXPECT_NULL(test, device_link_add(NULL, supplier, 0));
	KUNIT_EXPECT_NULL(test, device_link_add(consumer, NULL, 0));
	KUNIT_EXPECT_NULL(test, device_link_add(consumer, consumer, 0));
	KUNIT_EXPECT_NULL(test,
			  device_link_add(consumer, supplier,
					  DL_FLAG_STATELESS |
						  DL_FLAG_AUTOREMOVE_CONSUMER));
	KUNIT_EXPECT_NULL(test,
			  device_link_add(consumer, supplier,
					  DL_FLAG_AUTOPROBE_CONSUMER |
						  DL_FLAG_AUTOREMOVE_SUPPLIER));
	KUNIT_EXPECT_NULL(test, device_link_add(consumer, supplier, BIT(31)));

	unregistered_supplier = kzalloc_obj(*unregistered_supplier);
	KUNIT_ASSERT_NOT_NULL(test, unregistered_supplier);
	device_initialize(&unregistered_supplier->dev);
	unregistered_supplier->dev.release = device_link_unregistered_release;
	dev_set_name(&unregistered_supplier->dev, "device-link-unregistered");
	KUNIT_EXPECT_NULL(test,
			  device_link_add(consumer, &unregistered_supplier->dev,
					  0));
	put_device(&unregistered_supplier->dev);

	root_device_unregister(consumer);
	root_device_unregister(supplier);
	device_link_wait_removal();
}

static void device_link_state_test_stateless_lifetime(struct kunit *test)
{
	struct device *supplier;
	struct device *consumer;
	struct device_link *first;
	struct device_link *second;

	supplier = root_device_register("device-link-stateless-supplier");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, supplier);
	consumer = root_device_register("device-link-stateless-consumer");
	if (IS_ERR_OR_NULL(consumer)) {
		root_device_unregister(supplier);
		KUNIT_FAIL(test, "failed to register consumer");
	}

	rust_device_link_test_reset();
	first = device_link_add(consumer, supplier, DL_FLAG_STATELESS);
	KUNIT_ASSERT_NOT_NULL(test, first);
	second = device_link_add(consumer, supplier, DL_FLAG_STATELESS);
	KUNIT_EXPECT_PTR_EQ(test, first, second);
	KUNIT_EXPECT_EQ(test, DL_STATE_NONE, first->status);
	KUNIT_EXPECT_FALSE(test, device_link_test(first, DL_FLAG_MANAGED));

	device_link_del(second);
	device_link_del(first);
	device_link_wait_removal();
	KUNIT_EXPECT_EQ(test, 2,
			rust_device_link_test_count(DEVICE_LINK_TEST_ADD));

	root_device_unregister(consumer);
	root_device_unregister(supplier);
	device_link_wait_removal();
}

static void device_link_state_test_managed_supplier_deferral(struct kunit *test)
{
	struct device *supplier;
	struct device *consumer;
	struct device_link *link;

	supplier = root_device_register("device-link-managed-supplier");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, supplier);
	consumer = root_device_register("device-link-managed-consumer");
	if (IS_ERR_OR_NULL(consumer)) {
		root_device_unregister(supplier);
		KUNIT_FAIL(test, "failed to register consumer");
	}

	link = device_link_add(consumer, supplier, 0);
	KUNIT_ASSERT_NOT_NULL(test, link);
	KUNIT_EXPECT_TRUE(test, device_link_test(link, DL_FLAG_MANAGED));
	KUNIT_EXPECT_EQ(test, DL_STATE_DORMANT, link->status);
	KUNIT_EXPECT_EQ(test, -EPROBE_DEFER,
			device_links_check_suppliers(consumer));

	root_device_unregister(consumer);
	root_device_unregister(supplier);
	device_link_wait_removal();
}

static void device_link_state_test_duplicate_promotion(struct kunit *test)
{
	struct device *supplier;
	struct device *consumer;
	struct device_link *link;

	supplier = root_device_register("device-link-promotion-supplier");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, supplier);
	consumer = root_device_register("device-link-promotion-consumer");
	if (IS_ERR_OR_NULL(consumer)) {
		root_device_unregister(supplier);
		KUNIT_FAIL(test, "failed to register consumer");
	}

	WRITE_ONCE(supplier->links.status, DL_DEV_DRIVER_BOUND);
	WRITE_ONCE(consumer->links.status, DL_DEV_NO_DRIVER);

	link = device_link_add(consumer, supplier, DL_FLAG_STATELESS);
	KUNIT_ASSERT_NOT_NULL(test, link);
	KUNIT_EXPECT_EQ(test, DL_STATE_NONE, link->status);
	KUNIT_EXPECT_FALSE(test, device_link_test(link, DL_FLAG_MANAGED));

	KUNIT_EXPECT_PTR_EQ(test, link,
			    device_link_add(consumer, supplier,
					    DL_FLAG_AUTOREMOVE_CONSUMER));
	KUNIT_EXPECT_TRUE(test, device_link_test(link, DL_FLAG_MANAGED));
	KUNIT_EXPECT_TRUE(test, device_link_test(link, DL_FLAG_STATELESS));
	KUNIT_EXPECT_FALSE(test,
			   device_link_test(link, DL_FLAG_AUTOREMOVE_CONSUMER));
	KUNIT_EXPECT_EQ(test, DL_STATE_AVAILABLE, link->status);

	device_link_del(link);
	rust_device_link_test_reset();
	root_device_unregister(consumer);
	KUNIT_EXPECT_GT(test,
			rust_device_link_test_count(DEVICE_LINK_TEST_PURGE), 0);
	root_device_unregister(supplier);
	device_link_wait_removal();
}

static void device_link_state_test_reverse_dependency(struct kunit *test)
{
	struct device *first;
	struct device *second;

	first = root_device_register("device-link-cycle-first");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, first);
	second = root_device_register("device-link-cycle-second");
	if (IS_ERR_OR_NULL(second)) {
		root_device_unregister(first);
		KUNIT_FAIL(test, "failed to register second device");
	}

	KUNIT_ASSERT_NOT_NULL(test, device_link_add(first, second, 0));
	KUNIT_EXPECT_NULL(test, device_link_add(second, first, 0));

	root_device_unregister(second);
	root_device_unregister(first);
	device_link_wait_removal();
}

static void device_link_state_test_runtime_pm_rollback(struct kunit *test)
{
	struct device *supplier;
	struct device *consumer;
	atomic_t *usage_count;
	int baseline;

	supplier = root_device_register("device-link-pm-supplier");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, supplier);
	consumer = root_device_register("device-link-pm-consumer");
	if (IS_ERR_OR_NULL(consumer)) {
		root_device_unregister(supplier);
		KUNIT_FAIL(test, "failed to register consumer");
	}

	KUNIT_ASSERT_EQ(test, 0, pm_runtime_set_active(supplier));
	pm_runtime_enable(supplier);
	pm_runtime_get_noresume(supplier);
	usage_count = &supplier->power.usage_count;
	baseline = atomic_read(usage_count);

	KUNIT_ASSERT_NOT_NULL(test, device_link_add(consumer, supplier, 0));
	KUNIT_EXPECT_NULL(test, device_link_add(supplier, consumer,
						DL_FLAG_PM_RUNTIME |
							DL_FLAG_RPM_ACTIVE));
	KUNIT_EXPECT_EQ(test, baseline, atomic_read(usage_count));

	pm_runtime_put_noidle(supplier);
	pm_runtime_disable(supplier);
	root_device_unregister(consumer);
	root_device_unregister(supplier);
	device_link_wait_removal();
}

static void device_link_state_test_lifecycle_transitions(struct kunit *test)
{
	struct device *supplier;
	struct device *consumer;
	struct device_link *link;

	supplier = root_device_register("device-link-lifecycle-supplier");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, supplier);
	consumer = root_device_register("device-link-lifecycle-consumer");
	if (IS_ERR_OR_NULL(consumer)) {
		root_device_unregister(supplier);
		KUNIT_FAIL(test, "failed to register consumer");
	}

	WRITE_ONCE(supplier->links.status, DL_DEV_DRIVER_BOUND);
	WRITE_ONCE(consumer->links.status, DL_DEV_NO_DRIVER);
	link = device_link_add(consumer, supplier, 0);
	KUNIT_ASSERT_NOT_NULL(test, link);
	KUNIT_EXPECT_EQ(test, DL_STATE_AVAILABLE, link->status);

	device_links_force_bind(consumer);
	KUNIT_EXPECT_EQ(test, DL_STATE_CONSUMER_PROBE, link->status);
	KUNIT_EXPECT_EQ(test, DL_DEV_PROBING, consumer->links.status);

	device_links_driver_bound(consumer);
	KUNIT_EXPECT_EQ(test, DL_STATE_ACTIVE, link->status);
	KUNIT_EXPECT_EQ(test, DL_DEV_DRIVER_BOUND, consumer->links.status);

	KUNIT_EXPECT_TRUE(test, device_links_busy(supplier));
	KUNIT_EXPECT_EQ(test, DL_DEV_UNBINDING, supplier->links.status);
	device_links_unbind_consumers(supplier);
	KUNIT_EXPECT_EQ(test, DL_STATE_SUPPLIER_UNBIND, link->status);
	device_links_driver_cleanup(supplier);
	KUNIT_EXPECT_EQ(test, DL_STATE_DORMANT, link->status);

	root_device_unregister(consumer);
	root_device_unregister(supplier);
	device_link_wait_removal();
}

static void device_link_state_test_sync_state_pause(struct kunit *test)
{
	KUNIT_EXPECT_FALSE(test, rust_device_link_sync_state_deferred());
	device_links_supplier_sync_state_pause();
	KUNIT_EXPECT_TRUE(test, rust_device_link_sync_state_deferred());
	device_links_supplier_sync_state_pause();
	KUNIT_EXPECT_TRUE(test, rust_device_link_sync_state_deferred());
	device_links_supplier_sync_state_resume();
	KUNIT_EXPECT_TRUE(test, rust_device_link_sync_state_deferred());
	device_links_supplier_sync_state_resume();
	KUNIT_EXPECT_FALSE(test, rust_device_link_sync_state_deferred());
}

static void device_link_state_test_stage_counters(struct kunit *test)
{
	u32 count;

	rust_device_link_test_reset();
	count = rust_device_link_test_count(DEVICE_LINK_TEST_ADD);
	KUNIT_EXPECT_EQ(test, 0, count);
	count = rust_device_link_test_count(DEVICE_LINK_TEST_CONCURRENT);
	KUNIT_EXPECT_EQ(test, 0, count);

	rust_device_link_test_observe_concurrent();
	count = rust_device_link_test_count(DEVICE_LINK_TEST_CONCURRENT);
	KUNIT_EXPECT_EQ(test, 1, count);
	count = rust_device_link_test_count(U32_MAX);
	KUNIT_EXPECT_EQ(test, 0, count);
}

static void device_link_state_test_concurrent_workers(struct kunit *test)
{
	struct device *supplier;
	struct device *consumer;
	struct device_link_worker_args args[4];
	struct task_struct *tasks[4];
	u32 count;
	int index;

	supplier = root_device_register("device-link-concurrent-supplier");
	KUNIT_ASSERT_NOT_ERR_OR_NULL(test, supplier);
	consumer = root_device_register("device-link-concurrent-consumer");
	if (IS_ERR_OR_NULL(consumer)) {
		root_device_unregister(supplier);
		KUNIT_FAIL(test, "failed to register consumer");
	}

	rust_device_link_test_reset();
	atomic_set(&worker_count, 0);
	atomic_set(&worker_failures, 0);
	init_completion(&workers_done);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		args[index].consumer = consumer;
		args[index].supplier = supplier;
		tasks[index] = kthread_run(device_link_state_worker,
					   &args[index],
					   "device-link-worker-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_done);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&worker_count));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&worker_failures));
	count = rust_device_link_test_count(DEVICE_LINK_TEST_ADD);
	KUNIT_EXPECT_EQ(test, 256, count);
	count = rust_device_link_test_count(DEVICE_LINK_TEST_CONCURRENT);
	KUNIT_EXPECT_EQ(test, 256, count);

	root_device_unregister(consumer);
	root_device_unregister(supplier);
	device_link_wait_removal();
}

static struct kunit_case device_link_state_test_cases[] = {
	KUNIT_CASE(device_link_state_test_flag_classification),
	KUNIT_CASE(device_link_state_test_initial_states),
	KUNIT_CASE(device_link_state_test_invalid_admission),
	KUNIT_CASE(device_link_state_test_stateless_lifetime),
	KUNIT_CASE(device_link_state_test_managed_supplier_deferral),
	KUNIT_CASE(device_link_state_test_duplicate_promotion),
	KUNIT_CASE(device_link_state_test_reverse_dependency),
	KUNIT_CASE(device_link_state_test_runtime_pm_rollback),
	KUNIT_CASE(device_link_state_test_lifecycle_transitions),
	KUNIT_CASE(device_link_state_test_sync_state_pause),
	KUNIT_CASE(device_link_state_test_stage_counters),
	KUNIT_CASE(device_link_state_test_concurrent_workers),
	{}
};

static struct kunit_suite device_link_state_test_suite = {
	.name = "device_link_state",
	.test_cases = device_link_state_test_cases,
};

kunit_test_suite(device_link_state_test_suite);
