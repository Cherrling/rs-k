/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_POWER_DOMAIN_STATE_RUST_H
#define _LINUX_POWER_DOMAIN_STATE_RUST_H

#include <linux/device.h>
#include <linux/list.h>
#include <linux/pm_domain.h>

#ifdef CONFIG_RUST_POWER_DOMAIN_STATE

/*
 * Internal entry bridges keep behavior from OF and system-power call sites
 * in the Rust state machine without adding public kernel exports.
 */
int rust_power_domain_state_add_device_locked(struct generic_pm_domain *genpd,
					      struct device *dev,
					      struct device *base_dev);
int rust_power_domain_state_remove_device(struct generic_pm_domain *genpd,
					  struct device *dev);
int rust_power_domain_state_add_subdomain_locked(
	struct generic_pm_domain *genpd, struct generic_pm_domain *subdomain);
int rust_power_domain_state_remove_subdomain_locked(
	struct generic_pm_domain *genpd, struct generic_pm_domain *subdomain);
int rust_power_domain_state_remove_domain_locked(
	struct generic_pm_domain *genpd);
int rust_power_domain_state_sync_suspend_locked(struct generic_pm_domain *genpd);
int rust_power_domain_state_sync_resume_locked(struct generic_pm_domain *genpd);

void rust_helper_power_domain_global_lock(void);
void rust_helper_power_domain_global_unlock(void);
void rust_helper_power_domain_lock(struct generic_pm_domain *genpd);
void rust_helper_power_domain_lock_nested(struct generic_pm_domain *genpd,
					  int depth);
void rust_helper_power_domain_unlock(struct generic_pm_domain *genpd);

bool rust_helper_power_domain_is_err_or_null(const void *ptr);
struct generic_pm_domain *
rust_helper_power_domain_dev_to_safe(struct device *dev);
struct generic_pm_domain_data *
rust_helper_power_domain_dev_data(struct device *dev);
bool rust_helper_power_domain_is_cpu_domain(struct generic_pm_domain *genpd);
bool rust_helper_power_domain_is_irq_safe(struct generic_pm_domain *genpd);
bool rust_helper_power_domain_is_always_on(struct generic_pm_domain *genpd);

int rust_helper_power_domain_get_cpu(struct generic_pm_domain *genpd,
				     struct device *dev);
void rust_helper_power_domain_set_cpumask(struct generic_pm_domain *genpd,
					  int cpu);
void rust_helper_power_domain_clear_cpumask(struct generic_pm_domain *genpd,
					    int cpu);

struct gpd_link *rust_helper_power_domain_link_alloc(void);
void rust_helper_power_domain_link_free(struct gpd_link *link);
void rust_helper_power_domain_list_add_tail(struct list_head *new,
					    struct list_head *head);
void rust_helper_power_domain_list_del(struct list_head *entry);
void rust_helper_power_domain_list_del_init(struct list_head *entry);
bool rust_helper_power_domain_list_empty(struct list_head *head);
struct gpd_link *
rust_helper_power_domain_parent_link_first(struct generic_pm_domain *genpd);
struct gpd_link *
rust_helper_power_domain_parent_link_next(struct gpd_link *link);
struct gpd_link *
rust_helper_power_domain_child_link_first(struct generic_pm_domain *genpd);
struct gpd_link *
rust_helper_power_domain_child_link_next(struct gpd_link *link);

int rust_helper_power_domain_sd_count_read(struct generic_pm_domain *genpd);
void rust_helper_power_domain_sd_count_inc(struct generic_pm_domain *genpd);
bool rust_helper_power_domain_sd_count_dec(struct generic_pm_domain *genpd);

int rust_helper_power_domain_alloc_dev_data(
	struct device *dev, bool has_governor,
	struct generic_pm_domain_data **gpd_data);
void rust_helper_power_domain_free_dev_data(
	struct device *dev, struct generic_pm_domain_data *gpd_data);
int rust_helper_power_domain_qos_add(struct device *dev,
				     struct generic_pm_domain_data *gpd_data);
int rust_helper_power_domain_qos_remove(
	struct device *dev, struct generic_pm_domain_data *gpd_data);
void rust_helper_power_domain_set_device_domain(
	struct device *dev, struct generic_pm_domain *genpd);

bool rust_helper_power_domain_has_attach_dev(struct generic_pm_domain *genpd);
int rust_helper_power_domain_call_attach_dev(struct generic_pm_domain *genpd,
					     struct device *dev);
bool rust_helper_power_domain_has_detach_dev(struct generic_pm_domain *genpd);
void rust_helper_power_domain_call_detach_dev(struct generic_pm_domain *genpd,
					      struct device *dev);

bool rust_helper_power_domain_has_get_hwmode_dev(
	struct generic_pm_domain *genpd);
bool rust_helper_power_domain_call_get_hwmode_dev(
	struct generic_pm_domain *genpd, struct device *dev);
bool rust_helper_power_domain_has_set_hwmode_dev(
	struct generic_pm_domain *genpd);
int rust_helper_power_domain_call_set_hwmode_dev(
	struct generic_pm_domain *genpd, struct device *dev, bool enable);

bool rust_helper_power_domain_has_system_power_down_ok(
	struct generic_pm_domain *genpd);
bool rust_helper_power_domain_call_system_power_down_ok(
	struct generic_pm_domain *genpd);
int rust_helper_power_domain_power_off(struct generic_pm_domain *genpd);
int rust_helper_power_domain_power_on(struct generic_pm_domain *genpd);

void rust_helper_power_domain_debug_remove(struct generic_pm_domain *genpd);
void rust_helper_power_domain_cancel_work(struct generic_pm_domain *genpd);
void rust_helper_power_domain_free_domain_data(struct generic_pm_domain *genpd);

void rust_helper_power_domain_warn(bool condition);
void rust_helper_power_domain_log_add_device(struct device *dev);
void rust_helper_power_domain_log_remove_device(struct device *dev);
void rust_helper_power_domain_log_subdomain_irq(
	struct generic_pm_domain *genpd, struct generic_pm_domain *subdomain);
void rust_helper_power_domain_log_subdomain_busy(
	struct generic_pm_domain *genpd, struct generic_pm_domain *subdomain);
void rust_helper_power_domain_log_domain_provider(
	struct generic_pm_domain *genpd);
void rust_helper_power_domain_log_domain_busy(struct generic_pm_domain *genpd);
void rust_helper_power_domain_log_domain_removed(
	struct generic_pm_domain *genpd);
#endif

#ifdef CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST
int power_domain_state_test_add_device(struct generic_pm_domain *genpd,
				       struct device *dev,
				       struct device *base_dev);

#define RUST_POWER_DOMAIN_TEST_DEVICE_DATA 0
#define RUST_POWER_DOMAIN_TEST_DEVICE_ATTACH 1
#define RUST_POWER_DOMAIN_TEST_DEVICE_CPUMASK 2
#define RUST_POWER_DOMAIN_TEST_DEVICE_PUBLISH 3
#define RUST_POWER_DOMAIN_TEST_DEVICE_QOS 4
#define RUST_POWER_DOMAIN_TEST_LINK_ALLOC 5
#define RUST_POWER_DOMAIN_TEST_LINK_ADMISSION 6
#define RUST_POWER_DOMAIN_TEST_LINK_PUBLISH 7
#define RUST_POWER_DOMAIN_TEST_LINK_COUNTER 8
#define RUST_POWER_DOMAIN_TEST_REMOVE_QOS 9
#define RUST_POWER_DOMAIN_TEST_DOMAIN_CLEANUP 10
#define RUST_POWER_DOMAIN_TEST_WAKEUP_PUBLISH 11
#define RUST_POWER_DOMAIN_TEST_HWMODE_CALLBACK 12
#define RUST_POWER_DOMAIN_TEST_HWMODE_PUBLISH 13
#define RUST_POWER_DOMAIN_TEST_SYNC_OFF_GATE 14
#define RUST_POWER_DOMAIN_TEST_SYNC_OFF_POWER 15
#define RUST_POWER_DOMAIN_TEST_SYNC_ON_PARENT 16
#define RUST_POWER_DOMAIN_TEST_SYNC_ON_POWER 17

void rust_power_domain_state_test_reset(void);
void rust_power_domain_state_test_capture(bool enable);
unsigned int rust_power_domain_state_test_count(unsigned int stage);
unsigned int rust_power_domain_state_test_failure_count(void);
void rust_power_domain_state_test_fail_next(unsigned int stage);
unsigned int rust_power_domain_state_test_trace_count(void);
unsigned int rust_power_domain_state_test_trace_at(unsigned int index);
#endif /* CONFIG_POWER_DOMAIN_STATE_KUNIT_TEST */

#endif /* _LINUX_POWER_DOMAIN_STATE_RUST_H */
