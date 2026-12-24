// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/bits.h>
#include <linux/completion.h>
#include <linux/cpu.h>
#include <linux/device.h>
#include <linux/kmemleak.h>
#include <linux/list.h>
#include <linux/power-domain-state-rust.h>
#include <linux/pm_domain.h>
#include <linux/string.h>
#include <linux/workqueue.h>

#define POWER_DOMAIN_TEST_WORKERS 4
#define POWER_DOMAIN_TEST_ITERATIONS 8
#define POWER_DOMAIN_TEST_TIMEOUT_MS 30000

#define POWER_DOMAIN_TEST_ATTACH BIT(0)
#define POWER_DOMAIN_TEST_POWER BIT(1)
#define POWER_DOMAIN_TEST_HWMODE BIT(2)

struct power_domain_test_domain {
	struct generic_pm_domain genpd;
	atomic_t attach_calls;
	atomic_t detach_calls;
	atomic_t power_off_calls;
	atomic_t power_on_calls;
	atomic_t hwmode_calls;
	atomic_t hardware_mode;
	int attach_result;
	int power_off_result;
	int hwmode_result;
	bool system_power_down_result;
};

struct power_domain_test_device {
	struct device dev;
};

struct power_domain_test_worker {
	struct work_struct work;
	struct completion done;
	struct power_domain_test_domain domain;
	struct power_domain_test_device device;
	unsigned int index;
	int error;
};

static void power_domain_test_device_release(struct device *dev)
{
}

static struct power_domain_test_domain *
power_domain_test_to_domain(struct generic_pm_domain *genpd)
{
	return container_of(genpd, struct power_domain_test_domain, genpd);
}

static int power_domain_test_attach(struct generic_pm_domain *genpd,
				    struct device *dev)
{
	struct power_domain_test_domain *test =
		power_domain_test_to_domain(genpd);

	atomic_inc(&test->attach_calls);
	return test->attach_result;
}

static void power_domain_test_detach(struct generic_pm_domain *genpd,
				     struct device *dev)
{
	struct power_domain_test_domain *test =
		power_domain_test_to_domain(genpd);

	atomic_inc(&test->detach_calls);
}

static int power_domain_test_power_off(struct generic_pm_domain *genpd)
{
	struct power_domain_test_domain *test =
		power_domain_test_to_domain(genpd);

	atomic_inc(&test->power_off_calls);
	return test->power_off_result;
}

static int power_domain_test_power_on(struct generic_pm_domain *genpd)
{
	struct power_domain_test_domain *test =
		power_domain_test_to_domain(genpd);

	atomic_inc(&test->power_on_calls);
	return test->power_off_result;
}

static bool power_domain_test_get_hwmode(struct generic_pm_domain *genpd,
					 struct device *dev)
{
	struct power_domain_test_domain *test =
		power_domain_test_to_domain(genpd);

	return atomic_read(&test->hardware_mode);
}

static int power_domain_test_set_hwmode(struct generic_pm_domain *genpd,
					struct device *dev, bool enable)
{
	struct power_domain_test_domain *test =
		power_domain_test_to_domain(genpd);

	atomic_inc(&test->hwmode_calls);
	if (test->hwmode_result)
		return test->hwmode_result;

	atomic_set(&test->hardware_mode, enable);
	return 0;
}

static bool power_domain_test_system_power_down_ok(struct dev_pm_domain *domain)
{
	struct power_domain_test_domain *test = container_of(
		domain, struct power_domain_test_domain, genpd.domain);

	return test->system_power_down_result;
}

static const struct dev_power_governor power_domain_test_governor = {
	.system_power_down_ok = power_domain_test_system_power_down_ok,
};

static int power_domain_test_init_domain(
	struct kunit *test, struct power_domain_test_domain *domain,
	const char *name, unsigned int features, bool is_off,
	const struct dev_power_governor *governor)
{
	int ret;

	memset(domain, 0, sizeof(*domain));
	domain->genpd.name = name;
	domain->system_power_down_result = true;
	if (features & POWER_DOMAIN_TEST_ATTACH) {
		domain->genpd.attach_dev = power_domain_test_attach;
		domain->genpd.detach_dev = power_domain_test_detach;
	}
	if (features & POWER_DOMAIN_TEST_POWER) {
		domain->genpd.power_off = power_domain_test_power_off;
		domain->genpd.power_on = power_domain_test_power_on;
	}
	if (features & POWER_DOMAIN_TEST_HWMODE) {
		domain->genpd.get_hwmode_dev = power_domain_test_get_hwmode;
		domain->genpd.set_hwmode_dev = power_domain_test_set_hwmode;
	}

	ret = pm_genpd_init(&domain->genpd, (void *)governor, is_off);
	if (ret)
		KUNIT_FAIL(test, "failed to initialize PM domain %s: %d", name,
			   ret);
	return ret;
}

static int
power_domain_test_init_cpu_domain(struct kunit *test,
				  struct power_domain_test_domain *domain,
				  const char *name)
{
	int ret;

	memset(domain, 0, sizeof(*domain));
	domain->genpd.name = name;
	domain->genpd.flags = GENPD_FLAG_CPU_DOMAIN;
	ret = pm_genpd_init(&domain->genpd, NULL, false);
	if (ret)
		KUNIT_FAIL(test, "failed to initialize CPU PM domain %s: %d",
			   name, ret);
	return ret;
}

static int
power_domain_test_init_device(struct kunit *test,
			      struct power_domain_test_device *device,
			      const char *name)
{
	int ret;

	memset(device, 0, sizeof(*device));
	device->dev.release = power_domain_test_device_release;
	device_initialize(&device->dev);
	ret = dev_set_name(&device->dev, "%s", name);
	if (ret) {
		put_device(&device->dev);
		KUNIT_FAIL(test, "failed to name test device %s: %d", name,
			   ret);
	}
	return ret;
}

static void
power_domain_test_put_device(struct power_domain_test_device *device,
			     bool initialized)
{
	if (initialized)
		put_device(&device->dev);
}

static int power_domain_test_remove_domain(struct generic_pm_domain *genpd)
{
	return pm_genpd_remove(genpd);
}

#ifdef CONFIG_RUST_POWER_DOMAIN_STATE

static void power_domain_test_expect_failure(struct kunit *test,
					     unsigned int expected)
{
	KUNIT_EXPECT_EQ(test, expected,
			rust_power_domain_state_test_failure_count());
}

#endif

static void power_domain_test_device_lifecycle(struct kunit *test)
{
	struct power_domain_test_domain *domain;
	struct power_domain_test_device *device;
	int ret;

	domain = kunit_kzalloc(test, sizeof(*domain), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	KUNIT_ASSERT_NOT_NULL(test, device);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, domain, "kunit-pd-device-domain",
				POWER_DOMAIN_TEST_ATTACH, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-device"));

	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_add_device(&domain->genpd, &device->dev));
	KUNIT_EXPECT_EQ(test, 1, domain->genpd.device_count);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&domain->attach_calls));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&domain->detach_calls));
	KUNIT_EXPECT_PTR_EQ(test, &domain->genpd.domain, device->dev.pm_domain);
	KUNIT_EXPECT_FALSE(test, list_empty(&domain->genpd.dev_list));
	KUNIT_EXPECT_FALSE(test, !dev_gpd_data(&device->dev));

	KUNIT_EXPECT_EQ(test, -EINVAL,
			pm_genpd_add_device(&domain->genpd, &device->dev));
	KUNIT_EXPECT_EQ(test, 1, domain->genpd.device_count);

	domain->genpd.prepared_count = 1;
	KUNIT_EXPECT_EQ(test, -EAGAIN, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 1, domain->genpd.device_count);
	KUNIT_EXPECT_PTR_EQ(test, &domain->genpd.domain, device->dev.pm_domain);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&domain->detach_calls));
	domain->genpd.prepared_count = 0;

	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 0, domain->genpd.device_count);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&domain->detach_calls));
	KUNIT_EXPECT_PTR_EQ(test, NULL, device->dev.pm_domain);
	KUNIT_EXPECT_TRUE(test, list_empty(&domain->genpd.dev_list));

	domain->attach_result = -EIO;
	ret = pm_genpd_add_device(&domain->genpd, &device->dev);
	KUNIT_EXPECT_EQ(test, -EIO, ret);
	KUNIT_EXPECT_EQ(test, 0, domain->genpd.device_count);
	KUNIT_EXPECT_PTR_EQ(test, NULL, device->dev.pm_domain);
	KUNIT_EXPECT_TRUE(test, list_empty(&domain->genpd.dev_list));

	domain->attach_result = 0;
	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_add_device(&domain->genpd, &device->dev));
	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&domain->genpd));
	KUNIT_EXPECT_EQ(test, -EINVAL, pm_genpd_remove_device(&device->dev));

	power_domain_test_put_device(device, true);
}

static void power_domain_test_wakeup_state(struct kunit *test)
{
	struct power_domain_test_domain *domain;
	struct power_domain_test_device *device;
	struct generic_pm_domain_data *data;

	domain = kunit_kzalloc(test, sizeof(*domain), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	KUNIT_ASSERT_NOT_NULL(test, device);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, domain, "kunit-pd-wakeup-domain", 0,
				false, &power_domain_test_governor));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-wakeup"));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&domain->genpd, &device->dev));

	data = dev_gpd_data(&device->dev);
	KUNIT_ASSERT_NOT_NULL(test, data);
	KUNIT_ASSERT_NOT_NULL(test, data->td);

	dev_pm_genpd_set_next_wakeup(&device->dev, 12345);
	KUNIT_EXPECT_EQ(test, 12345, data->td->next_wakeup);
	domain->genpd.gd->next_hrtimer = 54321;
	KUNIT_EXPECT_EQ(test, 54321,
			dev_pm_genpd_get_next_hrtimer(&device->dev));
	KUNIT_EXPECT_EQ(test, KTIME_MAX, dev_pm_genpd_get_next_hrtimer(NULL));
	dev_pm_genpd_set_next_wakeup(NULL, 99);

	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&domain->genpd));
	power_domain_test_put_device(device, true);
}

static noinline_for_stack void
power_domain_test_hwmode_checks(struct kunit *test,
				struct power_domain_test_domain *domain,
				struct power_domain_test_domain *unsupported,
				struct power_domain_test_device *device,
				struct power_domain_test_device *second,
				struct generic_pm_domain_data *data)
{
	KUNIT_EXPECT_FALSE(test, dev_pm_genpd_get_hwmode(&device->dev));
	KUNIT_EXPECT_EQ(test, 0, dev_pm_genpd_set_hwmode(&device->dev, true));
	KUNIT_EXPECT_TRUE(test, dev_pm_genpd_get_hwmode(&device->dev));
	KUNIT_EXPECT_TRUE(test, atomic_read(&domain->hardware_mode));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&domain->hwmode_calls));

	KUNIT_EXPECT_EQ(test, 0, dev_pm_genpd_set_hwmode(&device->dev, true));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&domain->hwmode_calls));

	domain->hwmode_result = -EIO;
	KUNIT_EXPECT_EQ(test, -EIO,
			dev_pm_genpd_set_hwmode(&device->dev, false));
	KUNIT_EXPECT_TRUE(test, dev_pm_genpd_get_hwmode(&device->dev));
	domain->hwmode_result = 0;

	KUNIT_EXPECT_EQ(test, 0, dev_pm_genpd_set_hwmode(&device->dev, false));
	KUNIT_EXPECT_FALSE(test, dev_pm_genpd_get_hwmode(&device->dev));
	KUNIT_EXPECT_EQ(test, -EOPNOTSUPP,
			dev_pm_genpd_set_hwmode(&second->dev, true));

	KUNIT_EXPECT_EQ(test, 0,
			dev_pm_genpd_rpm_always_on(&device->dev, true));
	KUNIT_EXPECT_TRUE(test, data->rpm_always_on);
	dev_pm_genpd_synced_poweroff(&device->dev);
	KUNIT_EXPECT_TRUE(test, domain->genpd.synced_poweroff);
	KUNIT_EXPECT_TRUE(test, dev_pm_genpd_is_on(&device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			dev_pm_genpd_rpm_always_on(&device->dev, false));
	KUNIT_EXPECT_FALSE(test, data->rpm_always_on);

	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&second->dev));
	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&unsupported->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&domain->genpd));
	power_domain_test_put_device(second, true);
	power_domain_test_put_device(device, true);
}

static void power_domain_test_hardware_runtime_state(struct kunit *test)
{
	struct power_domain_test_domain *domain;
	struct power_domain_test_domain *unsupported;
	struct power_domain_test_device *device;
	struct power_domain_test_device *second;
	struct generic_pm_domain_data *data;

	domain = kunit_kzalloc(test, sizeof(*domain), GFP_KERNEL);
	unsupported = kunit_kzalloc(test, sizeof(*unsupported), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	second = kunit_kzalloc(test, sizeof(*second), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, domain);
	KUNIT_ASSERT_NOT_NULL(test, unsupported);
	KUNIT_ASSERT_NOT_NULL(test, device);
	KUNIT_ASSERT_NOT_NULL(test, second);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, domain, "kunit-pd-hwmode-domain",
				POWER_DOMAIN_TEST_HWMODE, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(test, unsupported,
						      "kunit-pd-no-hwmode", 0,
						      false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-hwmode"));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, second,
						      "kunit-pd-no-hwmode"));

	KUNIT_EXPECT_EQ(test, -ENODEV,
			dev_pm_genpd_set_hwmode(&device->dev, true));
	KUNIT_EXPECT_FALSE(test, dev_pm_genpd_is_on(&device->dev));

	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&domain->genpd, &device->dev));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&unsupported->genpd, &second->dev));
	data = dev_gpd_data(&device->dev);
	KUNIT_ASSERT_NOT_NULL(test, data);

	power_domain_test_hwmode_checks(test, domain, unsupported, device,
					second, data);
}

static void power_domain_test_subdomain_lifecycle(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	struct power_domain_test_domain *grandchild;
	struct power_domain_test_device *device;
	struct gpd_link *link;

	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
	grandchild = kunit_kzalloc(test, sizeof(*grandchild), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, grandchild);
	KUNIT_ASSERT_NOT_NULL(test, device);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(test, parent,
						      "kunit-pd-link-parent", 0,
						      false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(test, child,
						      "kunit-pd-link-child", 0,
						      false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, grandchild, "kunit-pd-link-grandchild", 0,
				false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-link-device"));

	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_add_subdomain(&parent->genpd, &child->genpd));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->genpd.sd_count));
	KUNIT_EXPECT_FALSE(test, list_empty(&parent->genpd.parent_links));
	KUNIT_EXPECT_FALSE(test, list_empty(&child->genpd.child_links));
	link = list_first_entry(&parent->genpd.parent_links, struct gpd_link,
				parent_node);
	KUNIT_EXPECT_PTR_EQ(test, &child->genpd, link->child);

	KUNIT_EXPECT_EQ(test, -EINVAL,
			pm_genpd_add_subdomain(&parent->genpd, &child->genpd));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->genpd.sd_count));

	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_add_subdomain(&child->genpd,
					       &grandchild->genpd));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			pm_genpd_remove_subdomain(&parent->genpd,
						  &child->genpd));
	KUNIT_EXPECT_FALSE(test, list_empty(&parent->genpd.parent_links));

	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&child->genpd, &device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_remove_subdomain(&child->genpd,
						  &grandchild->genpd));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			pm_genpd_remove_subdomain(&parent->genpd,
						  &child->genpd));
	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));

	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_remove_subdomain(&parent->genpd,
						  &child->genpd));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->genpd.sd_count));
	KUNIT_EXPECT_TRUE(test, list_empty(&parent->genpd.parent_links));
	KUNIT_EXPECT_TRUE(test, list_empty(&child->genpd.child_links));

	child->genpd.status = GENPD_STATE_OFF;
	parent->genpd.status = GENPD_STATE_OFF;
	grandchild->genpd.status = GENPD_STATE_ON;
	KUNIT_EXPECT_EQ(test, -EINVAL,
			pm_genpd_add_subdomain(&child->genpd,
					       &grandchild->genpd));
	KUNIT_EXPECT_TRUE(test, list_empty(&child->genpd.parent_links));
	child->genpd.status = GENPD_STATE_ON;
	parent->genpd.status = GENPD_STATE_ON;

	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&grandchild->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&child->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	power_domain_test_put_device(device, true);
}

static void power_domain_test_domain_removal(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	struct power_domain_test_domain *blocked;
	struct power_domain_test_device *device;

	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
	blocked = kunit_kzalloc(test, sizeof(*blocked), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, blocked);
	KUNIT_ASSERT_NOT_NULL(test, device);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(test, parent,
						      "kunit-pd-remove-parent",
						      0, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(test, child,
						      "kunit-pd-remove-child",
						      0, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(test, blocked,
						      "kunit-pd-remove-blocked",
						      0, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(
				test, device, "kunit-pd-remove-device"));

	blocked->genpd.has_provider = true;
	KUNIT_EXPECT_EQ(test, -EBUSY,
			power_domain_test_remove_domain(&blocked->genpd));
	blocked->genpd.has_provider = false;
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&blocked->genpd, &device->dev));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			power_domain_test_remove_domain(&blocked->genpd));
	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));

	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_add_subdomain(&parent->genpd, &child->genpd));
	KUNIT_EXPECT_EQ(test, -EBUSY,
			power_domain_test_remove_domain(&parent->genpd));

	/* Removing the child also cleans its upward link to the parent. */
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&child->genpd));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->genpd.sd_count));
	KUNIT_EXPECT_TRUE(test, list_empty(&parent->genpd.parent_links));

	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&blocked->genpd));
	power_domain_test_put_device(device, true);
}

static noinline_for_stack void power_domain_test_sync_transition_checks(
	struct kunit *test, struct power_domain_test_domain *grandparent,
	struct power_domain_test_domain *parent,
	struct power_domain_test_domain *child,
	struct power_domain_test_device *first)
{
	dev_pm_genpd_suspend(&first->dev);
	KUNIT_EXPECT_FALSE(test, dev_pm_genpd_is_on(&first->dev));
	KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, child->genpd.status);
	KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, parent->genpd.status);
	KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, grandparent->genpd.status);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&child->genpd.sd_count));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->genpd.sd_count));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&child->power_off_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->power_off_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&grandparent->power_off_calls));

	dev_pm_genpd_resume(&first->dev);
	KUNIT_EXPECT_TRUE(test, dev_pm_genpd_is_on(&first->dev));
	KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, child->genpd.status);
	KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, parent->genpd.status);
	KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, grandparent->genpd.status);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->genpd.sd_count));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&grandparent->genpd.sd_count));
	KUNIT_EXPECT_EQ(test, 0, child->genpd.suspended_count);
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&child->power_on_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->power_on_calls));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&grandparent->power_on_calls));
}

static noinline_for_stack void
power_domain_test_sync_partial_checks(struct kunit *test,
				      struct power_domain_test_domain *child,
				      struct power_domain_test_device *first,
				      struct power_domain_test_device *second)
{
	dev_pm_genpd_suspend(&first->dev);
	KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, child->genpd.status);
	KUNIT_EXPECT_EQ(test, 1, child->genpd.suspended_count);
	dev_pm_genpd_suspend(&second->dev);
	KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, child->genpd.status);
	KUNIT_EXPECT_EQ(test, 2, child->genpd.suspended_count);
	dev_pm_genpd_resume(&first->dev);
	KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, child->genpd.status);
	dev_pm_genpd_resume(&second->dev);
	KUNIT_EXPECT_EQ(test, 0, child->genpd.suspended_count);
	KUNIT_EXPECT_TRUE(test, dev_pm_genpd_is_on(&second->dev));
}

static void power_domain_test_synchronous_suspend_resume(struct kunit *test)
{
	struct power_domain_test_domain *grandparent;
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	struct power_domain_test_device *first;
	struct power_domain_test_device *second;

	grandparent = kunit_kzalloc(test, sizeof(*grandparent), GFP_KERNEL);
	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
	first = kunit_kzalloc(test, sizeof(*first), GFP_KERNEL);
	second = kunit_kzalloc(test, sizeof(*second), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, grandparent);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, first);
	KUNIT_ASSERT_NOT_NULL(test, second);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, grandparent, "kunit-pd-sync-grandparent",
				POWER_DOMAIN_TEST_POWER, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, parent, "kunit-pd-sync-parent",
				POWER_DOMAIN_TEST_POWER, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, child, "kunit-pd-sync-child",
				POWER_DOMAIN_TEST_POWER, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, first,
						      "kunit-pd-sync-first"));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, second,
						      "kunit-pd-sync-second"));

	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_subdomain(&parent->genpd, &child->genpd));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_subdomain(&grandparent->genpd,
					       &parent->genpd));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&child->genpd, &first->dev));
	KUNIT_EXPECT_TRUE(test, dev_pm_genpd_is_on(&first->dev));

	power_domain_test_sync_transition_checks(test, grandparent, parent,
						 child, first);

	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&child->genpd, &second->dev));
	power_domain_test_sync_partial_checks(test, child, first, second);

	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&second->dev));
	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&first->dev));
	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_remove_subdomain(&parent->genpd,
						  &child->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_remove_subdomain(&grandparent->genpd,
						  &parent->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&child->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&grandparent->genpd));
	power_domain_test_put_device(second, true);
	power_domain_test_put_device(first, true);
}

static void power_domain_test_cpu_mask_propagation(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	struct power_domain_test_device *device;
	struct device *cpu_dev;

	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, device);

	cpu_dev = get_cpu_device(0);
	KUNIT_ASSERT_NOT_NULL(test, cpu_dev);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_cpu_domain(
				test, parent, "kunit-pd-cpu-parent"));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_cpu_domain(
				test, child, "kunit-pd-cpu-child"));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-cpu-device"));

	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_subdomain(&parent->genpd, &child->genpd));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_state_test_add_device(
				&child->genpd, &device->dev, cpu_dev));
	KUNIT_EXPECT_TRUE(test, cpumask_test_cpu(0, child->genpd.cpus));
	KUNIT_EXPECT_TRUE(test, cpumask_test_cpu(0, parent->genpd.cpus));
	KUNIT_EXPECT_EQ(test, 1, child->genpd.device_count);

	KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_FALSE(test, cpumask_test_cpu(0, child->genpd.cpus));
	KUNIT_EXPECT_FALSE(test, cpumask_test_cpu(0, parent->genpd.cpus));
	KUNIT_EXPECT_EQ(test, 0, child->genpd.device_count);

	KUNIT_EXPECT_EQ(test, 0,
			pm_genpd_remove_subdomain(&parent->genpd,
						  &child->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&child->genpd));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	power_domain_test_put_device(device, true);
}

static void power_domain_test_worker(struct work_struct *work)
{
	struct power_domain_test_worker *worker =
		container_of(work, struct power_domain_test_worker, work);
	unsigned int iteration;

	for (iteration = 0; iteration < POWER_DOMAIN_TEST_ITERATIONS;
	     iteration++) {
		worker->error = pm_genpd_add_device(&worker->domain.genpd,
						    &worker->device.dev);
		if (worker->error)
			break;
		worker->error = pm_genpd_remove_device(&worker->device.dev);
		if (worker->error)
			break;
	}
	if (!worker->error)
		worker->error =
			power_domain_test_remove_domain(&worker->domain.genpd);
	complete(&worker->done);
}

static void power_domain_test_concurrent(struct kunit *test)
{
	struct power_domain_test_worker *workers;
	unsigned int index;
	unsigned long timeout;
	int ret;

	if (num_online_cpus() < POWER_DOMAIN_TEST_WORKERS) {
		kunit_skip(test, "requires at least four online CPUs");
		return;
	}

	workers = kunit_kcalloc(test, POWER_DOMAIN_TEST_WORKERS,
				sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);

	for (index = 0; index < POWER_DOMAIN_TEST_WORKERS; index++) {
		char domain_name[32];
		char device_name[32];

		snprintf(domain_name, sizeof(domain_name),
			 "kunit-pd-worker-domain-%u", index);
		snprintf(device_name, sizeof(device_name),
			 "kunit-pd-worker-device-%u", index);
		ret = power_domain_test_init_domain(test,
						    &workers[index].domain,
						    domain_name, 0, false,
						    NULL);
		if (ret)
			goto out;
		ret = power_domain_test_init_device(
			test, &workers[index].device, device_name);
		if (ret)
			goto out;
		workers[index].index = index;
		init_completion(&workers[index].done);
		INIT_WORK(&workers[index].work, power_domain_test_worker);
		queue_work(system_dfl_wq, &workers[index].work);
	}

	timeout = msecs_to_jiffies(POWER_DOMAIN_TEST_TIMEOUT_MS);
	for (index = 0; index < POWER_DOMAIN_TEST_WORKERS; index++) {
		KUNIT_ASSERT_TRUE(test, wait_for_completion_timeout(
						&workers[index].done, timeout));
		KUNIT_EXPECT_EQ(test, 0, workers[index].error);
		power_domain_test_put_device(&workers[index].device, true);
	}
	return;

out:
	KUNIT_FAIL(test, "concurrent worker setup failed for index %u: %d",
		   index, ret);
}

#ifdef CONFIG_RUST_POWER_DOMAIN_STATE

static noinline_for_stack void
power_domain_test_fail_device_stages(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_device *device;
	unsigned int stage;

	for (stage = RUST_POWER_DOMAIN_TEST_DEVICE_DATA;
	     stage <= RUST_POWER_DOMAIN_TEST_DEVICE_QOS; stage++) {
		char domain_name[48];
		char device_name[48];

		parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
		device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, parent);
		KUNIT_ASSERT_NOT_NULL(test, device);
		snprintf(domain_name, sizeof(domain_name),
			 "kunit-pd-fail-device-domain-%u", stage);
		snprintf(device_name, sizeof(device_name),
			 "kunit-pd-fail-device-%u", stage);
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_domain(
					test, parent, domain_name,
					POWER_DOMAIN_TEST_ATTACH, false, NULL));
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_device(test, device,
							      device_name));

		rust_power_domain_state_test_fail_next(stage);
		KUNIT_EXPECT_EQ(test, -EIO,
				pm_genpd_add_device(&parent->genpd,
						    &device->dev));
		KUNIT_EXPECT_EQ(test, 0, parent->genpd.device_count);
		KUNIT_EXPECT_TRUE(test, list_empty(&parent->genpd.dev_list));
		KUNIT_EXPECT_PTR_EQ(test, NULL, device->dev.pm_domain);
		power_domain_test_expect_failure(test, stage + 1);

		KUNIT_ASSERT_EQ(test, 0,
				pm_genpd_add_device(&parent->genpd,
						    &device->dev));
		KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
		KUNIT_EXPECT_EQ(
			test, 0,
			power_domain_test_remove_domain(&parent->genpd));
		power_domain_test_put_device(device, true);
	}
}

static noinline_for_stack void
power_domain_test_fail_link_stages(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	unsigned int stage;

	for (stage = RUST_POWER_DOMAIN_TEST_LINK_ALLOC;
	     stage <= RUST_POWER_DOMAIN_TEST_LINK_COUNTER; stage++) {
		char parent_name[48];
		char child_name[48];

		parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
		child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, parent);
		KUNIT_ASSERT_NOT_NULL(test, child);
		snprintf(parent_name, sizeof(parent_name),
			 "kunit-pd-fail-parent-%u", stage);
		snprintf(child_name, sizeof(child_name),
			 "kunit-pd-fail-child-%u", stage);
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_domain(test, parent,
							      parent_name, 0,
							      false, NULL));
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_domain(test, child,
							      child_name, 0,
							      false, NULL));

		rust_power_domain_state_test_fail_next(stage);
		KUNIT_EXPECT_EQ(test, -EIO,
				pm_genpd_add_subdomain(&parent->genpd,
						       &child->genpd));
		KUNIT_EXPECT_TRUE(test,
				  list_empty(&parent->genpd.parent_links));
		KUNIT_EXPECT_TRUE(test, list_empty(&child->genpd.child_links));
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->genpd.sd_count));
		power_domain_test_expect_failure(test, stage + 1);

		KUNIT_ASSERT_EQ(test, 0,
				pm_genpd_add_subdomain(&parent->genpd,
						       &child->genpd));
		KUNIT_EXPECT_EQ(test, 0,
				pm_genpd_remove_subdomain(&parent->genpd,
							  &child->genpd));
		KUNIT_EXPECT_EQ(test, 0,
				power_domain_test_remove_domain(&child->genpd));
		KUNIT_EXPECT_EQ(
			test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	}
}

static noinline_for_stack void
power_domain_test_fail_remove_qos(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_device *device;

	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, device);
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, parent, "kunit-pd-fail-remove-qos", 0,
				false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(
				test, device, "kunit-pd-fail-remove-device"));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&parent->genpd, &device->dev));
	rust_power_domain_state_test_fail_next(
		RUST_POWER_DOMAIN_TEST_REMOVE_QOS);
	KUNIT_EXPECT_EQ(test, -EIO, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 1, parent->genpd.device_count);
	KUNIT_EXPECT_PTR_EQ(test, &parent->genpd.domain, device->dev.pm_domain);
	power_domain_test_expect_failure(test,
					 RUST_POWER_DOMAIN_TEST_REMOVE_QOS + 1);
	KUNIT_ASSERT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	power_domain_test_put_device(device, true);
}

static noinline_for_stack void
power_domain_test_fail_domain_cleanup(struct kunit *test)
{
	struct power_domain_test_domain *parent;

	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, parent, "kunit-pd-fail-domain-cleanup", 0,
				false, NULL));
	rust_power_domain_state_test_fail_next(
		RUST_POWER_DOMAIN_TEST_DOMAIN_CLEANUP);
	KUNIT_EXPECT_EQ(test, -EIO,
			power_domain_test_remove_domain(&parent->genpd));
	power_domain_test_expect_failure(
		test, RUST_POWER_DOMAIN_TEST_DOMAIN_CLEANUP + 1);
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
}

static noinline_for_stack void power_domain_test_fail_wakeup(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_device *device;

	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, device);
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, parent, "kunit-pd-fail-wakeup-domain", 0,
				false, &power_domain_test_governor));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-fail-wakeup"));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&parent->genpd, &device->dev));
	dev_pm_genpd_set_next_wakeup(&device->dev, 10);
	rust_power_domain_state_test_fail_next(
		RUST_POWER_DOMAIN_TEST_WAKEUP_PUBLISH);
	dev_pm_genpd_set_next_wakeup(&device->dev, 20);
	KUNIT_EXPECT_EQ(test, 10, dev_gpd_data(&device->dev)->td->next_wakeup);
	power_domain_test_expect_failure(
		test, RUST_POWER_DOMAIN_TEST_WAKEUP_PUBLISH + 1);
	dev_pm_genpd_set_next_wakeup(&device->dev, 20);
	KUNIT_EXPECT_EQ(test, 20, dev_gpd_data(&device->dev)->td->next_wakeup);
	KUNIT_ASSERT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	power_domain_test_put_device(device, true);
}

static noinline_for_stack void power_domain_test_fail_hwmode(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_device *device;

	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, device);
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, parent, "kunit-pd-fail-hwmode-domain",
				POWER_DOMAIN_TEST_HWMODE, false, NULL));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-fail-hwmode"));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&parent->genpd, &device->dev));
	rust_power_domain_state_test_fail_next(
		RUST_POWER_DOMAIN_TEST_HWMODE_CALLBACK);
	KUNIT_EXPECT_EQ(test, -EIO,
			dev_pm_genpd_set_hwmode(&device->dev, true));
	KUNIT_EXPECT_FALSE(test, dev_pm_genpd_get_hwmode(&device->dev));
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&parent->hardware_mode));
	power_domain_test_expect_failure(
		test, RUST_POWER_DOMAIN_TEST_HWMODE_CALLBACK + 1);
	KUNIT_EXPECT_EQ(test, 0, dev_pm_genpd_set_hwmode(&device->dev, true));

	rust_power_domain_state_test_fail_next(
		RUST_POWER_DOMAIN_TEST_HWMODE_PUBLISH);
	KUNIT_EXPECT_EQ(test, -EIO,
			dev_pm_genpd_set_hwmode(&device->dev, false));
	KUNIT_EXPECT_TRUE(test, dev_pm_genpd_get_hwmode(&device->dev));
	KUNIT_EXPECT_EQ(test, 1, atomic_read(&parent->hardware_mode));
	power_domain_test_expect_failure(
		test, RUST_POWER_DOMAIN_TEST_HWMODE_PUBLISH + 1);
	KUNIT_EXPECT_EQ(test, 0, dev_pm_genpd_set_hwmode(&device->dev, false));
	KUNIT_EXPECT_FALSE(test, dev_pm_genpd_get_hwmode(&device->dev));
	KUNIT_ASSERT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_EXPECT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	power_domain_test_put_device(device, true);
}

static noinline_for_stack void
power_domain_test_fail_sync_off(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	struct power_domain_test_device *device;
	unsigned int stage;

	for (stage = RUST_POWER_DOMAIN_TEST_SYNC_OFF_GATE;
	     stage <= RUST_POWER_DOMAIN_TEST_SYNC_OFF_POWER; stage++) {
		char parent_name[48];
		char child_name[48];
		char device_name[48];

		parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
		child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
		device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, parent);
		KUNIT_ASSERT_NOT_NULL(test, child);
		KUNIT_ASSERT_NOT_NULL(test, device);
		snprintf(parent_name, sizeof(parent_name),
			 "kunit-pd-fail-sync-off-parent-%u", stage);
		snprintf(child_name, sizeof(child_name),
			 "kunit-pd-fail-sync-off-child-%u", stage);
		snprintf(device_name, sizeof(device_name),
			 "kunit-pd-fail-sync-off-device-%u", stage);
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_domain(
					test, parent, parent_name,
					POWER_DOMAIN_TEST_POWER, false, NULL));
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_domain(
					test, child, child_name,
					POWER_DOMAIN_TEST_POWER, false, NULL));
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_device(test, device,
							      device_name));
		KUNIT_ASSERT_EQ(test, 0,
				pm_genpd_add_subdomain(&parent->genpd,
						       &child->genpd));
		KUNIT_ASSERT_EQ(test, 0,
				pm_genpd_add_device(&child->genpd,
						    &device->dev));

		rust_power_domain_state_test_fail_next(stage);
		dev_pm_genpd_suspend(&device->dev);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, child->genpd.status);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, parent->genpd.status);
		KUNIT_EXPECT_EQ(test, 0, child->genpd.suspended_count);
		KUNIT_EXPECT_EQ(test, 0, atomic_read(&child->power_off_calls));
		power_domain_test_expect_failure(test, stage + 1);
		dev_pm_genpd_suspend(&device->dev);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, child->genpd.status);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, parent->genpd.status);
		dev_pm_genpd_resume(&device->dev);

		KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
		KUNIT_EXPECT_EQ(test, 0,
				pm_genpd_remove_subdomain(&parent->genpd,
							  &child->genpd));
		KUNIT_EXPECT_EQ(test, 0,
				power_domain_test_remove_domain(&child->genpd));
		KUNIT_EXPECT_EQ(
			test, 0,
			power_domain_test_remove_domain(&parent->genpd));
		power_domain_test_put_device(device, true);
	}
}

static noinline_for_stack void
power_domain_test_fail_sync_on(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	struct power_domain_test_device *device;
	unsigned int stage;

	for (stage = RUST_POWER_DOMAIN_TEST_SYNC_ON_PARENT;
	     stage <= RUST_POWER_DOMAIN_TEST_SYNC_ON_POWER; stage++) {
		char parent_name[48];
		char child_name[48];
		char device_name[48];

		parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
		child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
		device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
		KUNIT_ASSERT_NOT_NULL(test, parent);
		KUNIT_ASSERT_NOT_NULL(test, child);
		KUNIT_ASSERT_NOT_NULL(test, device);
		snprintf(parent_name, sizeof(parent_name),
			 "kunit-pd-fail-sync-on-parent-%u", stage);
		snprintf(child_name, sizeof(child_name),
			 "kunit-pd-fail-sync-on-child-%u", stage);
		snprintf(device_name, sizeof(device_name),
			 "kunit-pd-fail-sync-on-device-%u", stage);
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_domain(
					test, parent, parent_name,
					POWER_DOMAIN_TEST_POWER, false, NULL));
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_domain(
					test, child, child_name,
					POWER_DOMAIN_TEST_POWER, false, NULL));
		KUNIT_ASSERT_EQ(test, 0,
				power_domain_test_init_device(test, device,
							      device_name));
		KUNIT_ASSERT_EQ(test, 0,
				pm_genpd_add_subdomain(&parent->genpd,
						       &child->genpd));
		KUNIT_ASSERT_EQ(test, 0,
				pm_genpd_add_device(&child->genpd,
						    &device->dev));
		dev_pm_genpd_suspend(&device->dev);

		rust_power_domain_state_test_fail_next(stage);
		dev_pm_genpd_resume(&device->dev);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, child->genpd.status);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_OFF, parent->genpd.status);
		KUNIT_EXPECT_EQ(test, 1, child->genpd.suspended_count);
		power_domain_test_expect_failure(test, stage + 1);
		dev_pm_genpd_resume(&device->dev);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, child->genpd.status);
		KUNIT_EXPECT_EQ(test, GENPD_STATE_ON, parent->genpd.status);
		KUNIT_EXPECT_EQ(test, 0, child->genpd.suspended_count);

		KUNIT_EXPECT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
		KUNIT_EXPECT_EQ(test, 0,
				pm_genpd_remove_subdomain(&parent->genpd,
							  &child->genpd));
		KUNIT_EXPECT_EQ(test, 0,
				power_domain_test_remove_domain(&child->genpd));
		KUNIT_EXPECT_EQ(
			test, 0,
			power_domain_test_remove_domain(&parent->genpd));
		power_domain_test_put_device(device, true);
	}
}

static void power_domain_test_failure_recovery(struct kunit *test)
{
	rust_power_domain_state_test_reset();
	rust_power_domain_state_test_capture(false);
	power_domain_test_fail_device_stages(test);
	power_domain_test_fail_link_stages(test);
	power_domain_test_fail_remove_qos(test);
	power_domain_test_fail_domain_cleanup(test);
	power_domain_test_fail_wakeup(test);
	power_domain_test_fail_hwmode(test);
	power_domain_test_fail_sync_off(test);
	power_domain_test_fail_sync_on(test);
	KUNIT_EXPECT_EQ(test, 18, rust_power_domain_state_test_failure_count());
	rust_power_domain_state_test_reset();
}

static const unsigned int power_domain_test_expected_trace[] = {
	RUST_POWER_DOMAIN_TEST_DEVICE_DATA,
	RUST_POWER_DOMAIN_TEST_DEVICE_ATTACH,
	RUST_POWER_DOMAIN_TEST_DEVICE_CPUMASK,
	RUST_POWER_DOMAIN_TEST_DEVICE_PUBLISH,
	RUST_POWER_DOMAIN_TEST_DEVICE_QOS,
	RUST_POWER_DOMAIN_TEST_LINK_ALLOC,
	RUST_POWER_DOMAIN_TEST_LINK_ADMISSION,
	RUST_POWER_DOMAIN_TEST_LINK_PUBLISH,
	RUST_POWER_DOMAIN_TEST_LINK_COUNTER,
	RUST_POWER_DOMAIN_TEST_WAKEUP_PUBLISH,
	RUST_POWER_DOMAIN_TEST_HWMODE_CALLBACK,
	RUST_POWER_DOMAIN_TEST_HWMODE_PUBLISH,
	RUST_POWER_DOMAIN_TEST_SYNC_OFF_GATE,
	RUST_POWER_DOMAIN_TEST_SYNC_OFF_POWER,
	RUST_POWER_DOMAIN_TEST_SYNC_ON_PARENT,
	RUST_POWER_DOMAIN_TEST_SYNC_ON_POWER,
	RUST_POWER_DOMAIN_TEST_REMOVE_QOS,
	RUST_POWER_DOMAIN_TEST_DOMAIN_CLEANUP,
	RUST_POWER_DOMAIN_TEST_DOMAIN_CLEANUP,
};

static const unsigned int
	power_domain_test_expected_counts[RUST_POWER_DOMAIN_TEST_SYNC_ON_POWER +
					  1] = {
		1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1,
	};

static void power_domain_test_trace(struct kunit *test)
{
	struct power_domain_test_domain *parent;
	struct power_domain_test_domain *child;
	struct power_domain_test_device *device;
	unsigned int index;

	rust_power_domain_state_test_reset();
	rust_power_domain_state_test_capture(true);
	parent = kunit_kzalloc(test, sizeof(*parent), GFP_KERNEL);
	child = kunit_kzalloc(test, sizeof(*child), GFP_KERNEL);
	device = kunit_kzalloc(test, sizeof(*device), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, parent);
	KUNIT_ASSERT_NOT_NULL(test, child);
	KUNIT_ASSERT_NOT_NULL(test, device);

	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, parent, "kunit-pd-trace-parent",
				POWER_DOMAIN_TEST_POWER, false,
				&power_domain_test_governor));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_domain(
				test, child, "kunit-pd-trace-child",
				POWER_DOMAIN_TEST_POWER |
					POWER_DOMAIN_TEST_HWMODE,
				false, &power_domain_test_governor));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_init_device(test, device,
						      "kunit-pd-trace-device"));

	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_device(&child->genpd, &device->dev));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_add_subdomain(&parent->genpd, &child->genpd));
	dev_pm_genpd_set_next_wakeup(&device->dev, 10);
	KUNIT_ASSERT_EQ(test, 0, dev_pm_genpd_set_hwmode(&device->dev, true));
	dev_pm_genpd_suspend(&device->dev);
	dev_pm_genpd_resume(&device->dev);
	KUNIT_ASSERT_EQ(test, 0, pm_genpd_remove_device(&device->dev));
	KUNIT_ASSERT_EQ(test, 0,
			pm_genpd_remove_subdomain(&parent->genpd,
						  &child->genpd));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_remove_domain(&child->genpd));
	KUNIT_ASSERT_EQ(test, 0,
			power_domain_test_remove_domain(&parent->genpd));
	power_domain_test_put_device(device, true);

	KUNIT_EXPECT_EQ(test, ARRAY_SIZE(power_domain_test_expected_trace),
			rust_power_domain_state_test_trace_count());
	for (index = 0; index < ARRAY_SIZE(power_domain_test_expected_trace);
	     index++)
		KUNIT_EXPECT_EQ(test, power_domain_test_expected_trace[index],
				rust_power_domain_state_test_trace_at(index));
	for (index = 0; index < ARRAY_SIZE(power_domain_test_expected_counts);
	     index++)
		KUNIT_EXPECT_EQ(test, power_domain_test_expected_counts[index],
				rust_power_domain_state_test_count(index));
	rust_power_domain_state_test_reset();
}

#endif

static struct kunit_case power_domain_state_test_cases[] = {
	KUNIT_CASE(power_domain_test_device_lifecycle),
	KUNIT_CASE(power_domain_test_wakeup_state),
	KUNIT_CASE(power_domain_test_hardware_runtime_state),
	KUNIT_CASE(power_domain_test_subdomain_lifecycle),
	KUNIT_CASE(power_domain_test_domain_removal),
	KUNIT_CASE(power_domain_test_synchronous_suspend_resume),
	KUNIT_CASE(power_domain_test_cpu_mask_propagation),
	KUNIT_CASE(power_domain_test_concurrent),
#ifdef CONFIG_RUST_POWER_DOMAIN_STATE
	KUNIT_CASE(power_domain_test_failure_recovery),
	KUNIT_CASE(power_domain_test_trace),
#endif
	{}
};

static struct kunit_suite power_domain_state_test_suite = {
	.name = "power_domain_state",
	.test_cases = power_domain_state_test_cases,
};

kunit_test_suite(power_domain_state_test_suite);
