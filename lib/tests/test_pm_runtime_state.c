// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>
#include <linux/completion.h>
#include <linux/delay.h>
#include <linux/device.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/pm-runtime-state-rust.h>
#include <linux/pm_runtime.h>
#include <linux/sched.h>

enum pm_runtime_test_stage {
	PM_RUNTIME_TEST_IDLE,
	PM_RUNTIME_TEST_SUSPEND,
	PM_RUNTIME_TEST_RESUME,
	PM_RUNTIME_TEST_SET_STATUS,
	PM_RUNTIME_TEST_BARRIER,
	PM_RUNTIME_TEST_DISABLE,
	PM_RUNTIME_TEST_ENABLE,
	PM_RUNTIME_TEST_SCHEDULE,
	PM_RUNTIME_TEST_CONCURRENT,
};

struct pm_runtime_test_device {
	struct device dev;
};

static atomic_t idle_calls = ATOMIC_INIT(0);
static atomic_t suspend_calls = ATOMIC_INIT(0);
static atomic_t resume_calls = ATOMIC_INIT(0);
static int idle_result;
static int suspend_result;
static int resume_result;
static atomic_t worker_count = ATOMIC_INIT(0);
static atomic_t worker_failures = ATOMIC_INIT(0);
static struct completion workers_done;

static int pm_runtime_test_idle(struct device *dev)
{
	(void)dev;
	atomic_inc(&idle_calls);
	return idle_result;
}

static int pm_runtime_test_suspend(struct device *dev)
{
	(void)dev;
	atomic_inc(&suspend_calls);
	return suspend_result;
}

static int pm_runtime_test_resume(struct device *dev)
{
	(void)dev;
	atomic_inc(&resume_calls);
	return resume_result;
}

static const struct dev_pm_ops pm_runtime_test_pm_ops = {
	.runtime_idle = pm_runtime_test_idle,
	.runtime_suspend = pm_runtime_test_suspend,
	.runtime_resume = pm_runtime_test_resume,
};

static const struct device_type pm_runtime_test_device_type = {
	.name = "pm-runtime-test",
	.pm = &pm_runtime_test_pm_ops,
};

static void pm_runtime_test_release(struct device *dev)
{
	struct pm_runtime_test_device *test_dev;

	test_dev = container_of(dev, struct pm_runtime_test_device, dev);
	kfree(test_dev);
}

static void pm_runtime_test_reset_callbacks(void)
{
	atomic_set(&idle_calls, 0);
	atomic_set(&suspend_calls, 0);
	atomic_set(&resume_calls, 0);
	idle_result = 0;
	suspend_result = 0;
	resume_result = 0;
	rust_pm_runtime_test_reset();
}

static struct device *pm_runtime_test_device_alloc(struct kunit *test,
						   const char *name)
{
	struct pm_runtime_test_device *test_dev;
	int ret;

	test_dev = kzalloc_obj(*test_dev);
	if (!test_dev)
		return NULL;

	device_initialize(&test_dev->dev);
	test_dev->dev.release = pm_runtime_test_release;
	test_dev->dev.type = &pm_runtime_test_device_type;
	ret = dev_set_name(&test_dev->dev, "%s", name);
	if (ret) {
		put_device(&test_dev->dev);
		return NULL;
	}
	return &test_dev->dev;
}

static void pm_runtime_test_device_free(struct device *dev)
{
	while (pm_runtime_enabled(dev))
		pm_runtime_disable(dev);
	put_device(dev);
}

static int pm_runtime_test_make_active(struct device *dev)
{
	int ret;

	ret = pm_runtime_set_active(dev);
	pm_runtime_enable(dev);
	return ret;
}

static int pm_runtime_test_worker(void *data)
{
	struct device *dev = data;
	int ret;
	int index;

	for (index = 0; index < 64; index++) {
		do {
			ret = pm_runtime_resume_and_get(dev);
		} while (ret == -EAGAIN || ret == -EINPROGRESS ||
			 ret == -EBUSY);
		if (ret < 0) {
			atomic_inc(&worker_failures);
			break;
		}
		rust_pm_runtime_test_observe_concurrent();
		ret = pm_runtime_put_sync(dev);
		if (ret < 0 && ret != -EAGAIN && ret != -EINPROGRESS) {
			atomic_inc(&worker_failures);
			break;
		}
	}

	atomic_inc(&worker_count);
	complete(&workers_done);
	return 0;
}

static void pm_runtime_state_test_status_and_enable(struct kunit *test)
{
	struct device *dev;

	dev = pm_runtime_test_device_alloc(test, "pm-runtime-status");
	KUNIT_ASSERT_NOT_NULL(test, dev);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			__pm_runtime_set_status(dev, RPM_SUSPENDING));
	KUNIT_EXPECT_FALSE(test, pm_runtime_enabled(dev));
	pm_runtime_enable(dev);
	KUNIT_EXPECT_TRUE(test, pm_runtime_enabled(dev));
	pm_runtime_disable(dev);
	pm_runtime_disable(dev);
	KUNIT_EXPECT_FALSE(test, pm_runtime_enabled(dev));
	pm_runtime_enable(dev);
	KUNIT_EXPECT_FALSE(test, pm_runtime_enabled(dev));
	pm_runtime_enable(dev);
	KUNIT_EXPECT_TRUE(test, pm_runtime_enabled(dev));

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_status_transitions(struct kunit *test)
{
	struct device *dev;

	dev = pm_runtime_test_device_alloc(test, "pm-runtime-transitions");
	KUNIT_ASSERT_NOT_NULL(test, dev);

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_set_active(dev));
	KUNIT_EXPECT_EQ(test, RPM_ACTIVE, dev->power.runtime_status);
	pm_runtime_enable(dev);
	KUNIT_EXPECT_TRUE(test, pm_runtime_active(dev));

	pm_runtime_disable(dev);
	KUNIT_EXPECT_EQ(test, 0, pm_runtime_set_suspended(dev));
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	pm_runtime_enable(dev);
	KUNIT_EXPECT_TRUE(test, pm_runtime_suspended(dev));

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_conditional_references(struct kunit *test)
{
	struct device *dev;

	dev = pm_runtime_test_device_alloc(test, "pm-runtime-conditional");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, pm_runtime_test_make_active(dev));

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_get_if_in_use(dev));
	KUNIT_EXPECT_EQ(test, 1, pm_runtime_get_if_active(dev));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dev->power.usage_count));
	KUNIT_EXPECT_EQ(test, 1, pm_runtime_get_if_in_use(dev));
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&dev->power.usage_count));
	pm_runtime_put_noidle(dev);
	pm_runtime_put_noidle(dev);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dev->power.usage_count));

	pm_runtime_disable(dev);
	KUNIT_EXPECT_EQ(test, -EINVAL, pm_runtime_get_if_active(dev));
	pm_runtime_enable(dev);

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_resume_suspend_lifecycle(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-lifecycle");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	pm_runtime_enable(dev);

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_get_sync(dev));
	KUNIT_EXPECT_EQ(test, RPM_ACTIVE, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&resume_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dev->power.usage_count));

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_put_sync(dev));
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&idle_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&suspend_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dev->power.usage_count));

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_suspend_failure_recovery(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	suspend_result = -EIO;
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-suspend-fail");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, pm_runtime_test_make_active(dev));

	KUNIT_EXPECT_EQ(test, -EIO, pm_runtime_suspend(dev));
	KUNIT_EXPECT_EQ(test, RPM_ACTIVE, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, -EIO, dev->power.runtime_error);
	KUNIT_EXPECT_EQ(test, -EINVAL, pm_runtime_resume(dev));

	pm_runtime_disable(dev);
	KUNIT_EXPECT_EQ(test, 0, pm_runtime_set_suspended(dev));
	pm_runtime_enable(dev);
	KUNIT_EXPECT_EQ(test, 0, dev->power.runtime_error);

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_resume_failure(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	resume_result = -EIO;
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-resume-fail");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	pm_runtime_enable(dev);

	KUNIT_EXPECT_EQ(test, -EIO, pm_runtime_resume(dev));
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&resume_calls));

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_parent_child_status(struct kunit *test)
{
	struct device *parent;
	struct device *child;

	parent = pm_runtime_test_device_alloc(test, "pm-runtime-parent");
	KUNIT_ASSERT_NOT_NULL(test, parent);
	child = pm_runtime_test_device_alloc(test, "pm-runtime-child");
	if (!child) {
		pm_runtime_test_device_free(parent);
		KUNIT_FAIL(test, "failed to allocate child device");
	}

	get_device(parent);
	child->parent = parent;
	pm_runtime_enable(parent);
	KUNIT_EXPECT_EQ(test, -EBUSY, pm_runtime_set_active(child));
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, child->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->power.child_count));

	pm_runtime_disable(parent);
	KUNIT_EXPECT_EQ(test, 0, pm_runtime_set_active(parent));
	pm_runtime_enable(parent);
	KUNIT_EXPECT_EQ(test, 0, pm_runtime_set_active(child));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->power.child_count));

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_set_suspended(child));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->power.child_count));

	child->parent = NULL;
	pm_runtime_test_device_free(child);
	put_device(parent);
	pm_runtime_test_device_free(parent);
}

static void pm_runtime_state_test_barrier(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-barrier");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	pm_runtime_enable(dev);

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_get_sync(dev));
	pm_runtime_put(dev);
	pm_runtime_barrier(dev);
	KUNIT_EXPECT_TRUE(test,
			  dev->power.runtime_status == RPM_ACTIVE ||
				  dev->power.runtime_status == RPM_SUSPENDED);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dev->power.usage_count));
	KUNIT_EXPECT_FALSE(test, dev->power.request_pending);
	KUNIT_EXPECT_FALSE(test, dev->power.idle_notification);

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_schedule_suspend(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-schedule");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	KUNIT_ASSERT_EQ(test, 0, pm_runtime_test_make_active(dev));

	KUNIT_EXPECT_EQ(test, 0, pm_schedule_suspend(dev, 0));
	flush_work(&dev->power.work);
	pm_runtime_barrier(dev);
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&suspend_calls));

	pm_runtime_disable(dev);
	pm_runtime_set_active(dev);
	pm_runtime_enable(dev);
	KUNIT_EXPECT_EQ(test, 0, pm_schedule_suspend(dev, 1));
	msleep(20);
	flush_work(&dev->power.work);
	pm_runtime_barrier(dev);
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 2, atomic_read(&suspend_calls));

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_forbid_allow(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-forbid");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	pm_runtime_enable(dev);

	pm_runtime_forbid(dev);
	KUNIT_EXPECT_FALSE(test, dev->power.runtime_auto);
	KUNIT_EXPECT_EQ(test, RPM_ACTIVE, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&dev->power.usage_count));

	pm_runtime_allow(dev);
	KUNIT_EXPECT_TRUE(test, dev->power.runtime_auto);
	flush_work(&dev->power.work);
	pm_runtime_barrier(dev);
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_autosuspend(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-autosuspend");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	pm_runtime_enable(dev);
	pm_runtime_set_autosuspend_delay(dev, 10);
	pm_runtime_use_autosuspend(dev);

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_get_sync(dev));
	KUNIT_EXPECT_EQ(test, 0, pm_runtime_put_autosuspend(dev));
	msleep(30);
	pm_runtime_barrier(dev);
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&suspend_calls));
	pm_runtime_dont_use_autosuspend(dev);

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_no_callbacks(struct kunit *test)
{
	struct device *dev;

	pm_runtime_test_reset_callbacks();
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-no-callbacks");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	pm_runtime_no_callbacks(dev);
	pm_runtime_enable(dev);

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_resume(dev));
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&resume_calls));
	pm_runtime_barrier(dev);
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&suspend_calls));

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_irq_safe_parent_reference(struct kunit *test)
{
	struct device *parent;
	struct device *child;
	unsigned long flags;

	pm_runtime_test_reset_callbacks();
	parent = pm_runtime_test_device_alloc(test, "pm-runtime-irq-parent");
	KUNIT_ASSERT_NOT_NULL(test, parent);
	child = pm_runtime_test_device_alloc(test, "pm-runtime-irq-child");
	if (!child) {
		pm_runtime_test_device_free(parent);
		KUNIT_FAIL(test, "failed to allocate irq-safe child device");
	}

	get_device(parent);
	child->parent = parent;
	KUNIT_ASSERT_EQ(test, 0, pm_runtime_test_make_active(parent));
	pm_runtime_irq_safe(child);
	KUNIT_EXPECT_TRUE(test, child->power.irq_safe);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->power.usage_count));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&idle_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&suspend_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&resume_calls));

	spin_lock_irqsave(&child->power.lock, flags);
	child->power.irq_safe = 0;
	spin_unlock_irqrestore(&child->power.lock, flags);
	pm_runtime_put(parent);
	KUNIT_EXPECT_FALSE(test, child->power.irq_safe);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->power.usage_count));

	child->parent = NULL;
	pm_runtime_test_device_free(child);
	put_device(parent);
	pm_runtime_test_device_free(parent);
}

static void pm_runtime_state_test_resume_with_active_parent(struct kunit *test)
{
	struct device *parent;
	struct device *child;

	pm_runtime_test_reset_callbacks();
	parent = pm_runtime_test_device_alloc(test, "pm-runtime-resume-parent");
	KUNIT_ASSERT_NOT_NULL(test, parent);
	child = pm_runtime_test_device_alloc(test, "pm-runtime-resume-child");
	if (!child) {
		pm_runtime_test_device_free(parent);
		KUNIT_FAIL(test, "failed to allocate resume child device");
	}

	get_device(parent);
	child->parent = parent;
	KUNIT_ASSERT_EQ(test, 0, pm_runtime_test_make_active(parent));
	pm_runtime_get_noresume(parent);
	KUNIT_ASSERT_EQ(test, 0, pm_runtime_set_active(child));
	pm_runtime_enable(child);

	pm_runtime_get_noresume(child);
	KUNIT_EXPECT_EQ(test, 0, pm_runtime_put_sync(child));
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, child->power.runtime_status);
	KUNIT_EXPECT_EQ(test, RPM_ACTIVE, parent->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&suspend_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->power.child_count));

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_get_sync(child));
	KUNIT_EXPECT_EQ(test, RPM_ACTIVE, child->power.runtime_status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&resume_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->power.child_count));

	KUNIT_EXPECT_EQ(test, 0, pm_runtime_put_sync(child));
	child->parent = NULL;
	pm_runtime_test_device_free(child);
	pm_runtime_put_sync(parent);
	put_device(parent);
	pm_runtime_test_device_free(parent);
}

static void pm_runtime_state_test_concurrent_workers(struct kunit *test)
{
	struct device *dev;
	struct task_struct *tasks[4];
	u32 count;
	int index;
	int ret;

	pm_runtime_test_reset_callbacks();
	dev = pm_runtime_test_device_alloc(test, "pm-runtime-concurrent");
	KUNIT_ASSERT_NOT_NULL(test, dev);
	pm_runtime_enable(dev);
	atomic_set(&worker_count, 0);
	atomic_set(&worker_failures, 0);
	init_completion(&workers_done);

	for (index = 0; index < ARRAY_SIZE(tasks); index++) {
		tasks[index] = kthread_run(pm_runtime_test_worker, dev,
					   "runtime-pm-worker-%d", index);
		KUNIT_ASSERT_FALSE(test, IS_ERR(tasks[index]));
	}

	for (index = 0; index < ARRAY_SIZE(tasks); index++)
		wait_for_completion(&workers_done);
	ret = atomic_read(&worker_failures);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(tasks), atomic_read(&worker_count));
	pm_runtime_barrier(dev);
	KUNIT_EXPECT_EQ(test, RPM_SUSPENDED, dev->power.runtime_status);
	count = rust_pm_runtime_test_count(PM_RUNTIME_TEST_RESUME);
	KUNIT_EXPECT_GE(test, count, 256);
	count = rust_pm_runtime_test_count(PM_RUNTIME_TEST_CONCURRENT);
	KUNIT_EXPECT_EQ(test, 256, count);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&dev->power.usage_count));

	pm_runtime_test_device_free(dev);
}

static void pm_runtime_state_test_stage_bounds(struct kunit *test)
{
	u32 count;

	rust_pm_runtime_test_reset();
	count = rust_pm_runtime_test_count(PM_RUNTIME_TEST_IDLE);
	KUNIT_EXPECT_EQ(test, 0, count);
	count = rust_pm_runtime_test_count(U32_MAX);
	KUNIT_EXPECT_EQ(test, 0, count);
	rust_pm_runtime_test_observe_concurrent();
	count = rust_pm_runtime_test_count(PM_RUNTIME_TEST_CONCURRENT);
	KUNIT_EXPECT_EQ(test, 1, count);
}

static struct kunit_case pm_runtime_state_test_cases[] = {
	KUNIT_CASE(pm_runtime_state_test_status_and_enable),
	KUNIT_CASE(pm_runtime_state_test_status_transitions),
	KUNIT_CASE(pm_runtime_state_test_conditional_references),
	KUNIT_CASE(pm_runtime_state_test_resume_suspend_lifecycle),
	KUNIT_CASE(pm_runtime_state_test_suspend_failure_recovery),
	KUNIT_CASE(pm_runtime_state_test_resume_failure),
	KUNIT_CASE(pm_runtime_state_test_parent_child_status),
	KUNIT_CASE(pm_runtime_state_test_barrier),
	KUNIT_CASE(pm_runtime_state_test_schedule_suspend),
	KUNIT_CASE(pm_runtime_state_test_forbid_allow),
	KUNIT_CASE(pm_runtime_state_test_autosuspend),
	KUNIT_CASE(pm_runtime_state_test_no_callbacks),
	KUNIT_CASE(pm_runtime_state_test_irq_safe_parent_reference),
	KUNIT_CASE(pm_runtime_state_test_resume_with_active_parent),
	KUNIT_CASE(pm_runtime_state_test_concurrent_workers),
	KUNIT_CASE(pm_runtime_state_test_stage_bounds),
	{}
};

static struct kunit_suite pm_runtime_state_test_suite = {
	.name = "pm_runtime_state",
	.test_cases = pm_runtime_state_test_cases,
};

kunit_test_suite(pm_runtime_state_test_suite);
