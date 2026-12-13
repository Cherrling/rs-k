/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DEVICE_LINK_STATE_RUST_H
#define _LINUX_DEVICE_LINK_STATE_RUST_H

#include <linux/device.h>

#ifdef CONFIG_RUST_DEVICE_LINK_STATE
struct rust_device_link_sync {
	struct list_head head;
};

void device_links_purge(struct device *dev);
bool rust_device_link_sync_state_deferred(void);

void rust_helper_device_link_write_lock(void);
void rust_helper_device_link_write_unlock(void);
void rust_helper_device_link_pm_lock(void);
void rust_helper_device_link_pm_unlock(void);
bool rust_helper_device_link_supplier_initialized(struct device *supplier);
bool rust_helper_device_link_is_dependent(struct device *consumer,
					  struct device *supplier);
int rust_helper_device_link_pm_get_sync(struct device *supplier);
void rust_helper_device_link_pm_put_noidle(struct device *supplier);
void rust_helper_device_link_pm_put(struct device *supplier);
void rust_helper_device_link_pm_new_link(struct device *consumer);
void rust_helper_device_link_pm_resume(struct device *supplier);
bool rust_helper_device_link_dev_is_best_effort(struct device *dev);
bool rust_helper_device_link_dev_can_match(struct device *dev);
int rust_helper_device_link_check_fwnode(struct device *dev);
int rust_helper_device_link_defer_message(struct device *dev,
					  struct device *supplier);

int rust_helper_device_link_dev_status(struct device *dev);
void rust_helper_device_link_set_dev_status(struct device *dev, int status);
int rust_helper_device_link_status(struct device_link *link);
void rust_helper_device_link_set_status(struct device_link *link, int status);
u32 rust_helper_device_link_flags(struct device_link *link);
void rust_helper_device_link_set_flags(struct device_link *link, u32 flags);
struct device *rust_helper_device_link_supplier(struct device_link *link);
struct device *rust_helper_device_link_consumer(struct device_link *link);
void rust_helper_device_link_rpm_active_inc(struct device_link *link);
void rust_helper_device_link_kref_get(struct device_link *link);
void rust_helper_device_link_drop_kref(struct device_link *link);
void rust_helper_device_link_del_immediate(struct device_link *link);
void rust_helper_device_link_drop_managed(struct device_link *link);

struct device_link *rust_helper_device_link_create(struct device *consumer,
						   struct device *supplier,
						   u32 flags);
void rust_helper_device_link_publish(struct device_link *link);
struct device_link *rust_helper_device_link_find(struct device *supplier,
						 struct device *consumer);
struct device_link *rust_helper_device_link_first_consumer(struct device *dev);
struct device_link *
rust_helper_device_link_next_consumer(struct device_link *link);
struct device_link *rust_helper_device_link_last_consumer(struct device *dev);
struct device_link *
rust_helper_device_link_prev_consumer(struct device_link *link);
struct device_link *rust_helper_device_link_first_supplier(struct device *dev);
struct device_link *
rust_helper_device_link_next_supplier(struct device_link *link);
struct device_link *rust_helper_device_link_last_supplier(struct device *dev);
struct device_link *
rust_helper_device_link_prev_supplier(struct device_link *link);
void rust_helper_device_link_reorder(struct device *consumer);
void rust_helper_device_link_link_message(struct device_link *link);
void rust_helper_device_link_sync_message(struct device_link *link);
void rust_helper_device_link_warn(bool condition);
bool rust_helper_device_link_is_devlink(struct device *dev);

bool rust_helper_device_link_has_sync_state(struct device *dev);
bool rust_helper_device_link_state_synced(struct device *dev);
void rust_helper_device_link_mark_state_synced(struct device *dev);
bool rust_helper_device_link_defer_empty(struct device *dev);
void rust_helper_device_link_add_deferred(struct device *dev);
void rust_helper_device_link_remove_deferred(struct device *dev);
struct device *rust_helper_device_link_first_deferred(void);
struct device *rust_helper_device_link_next_deferred(struct device *dev);
void rust_helper_device_link_sync_list_init(struct rust_device_link_sync *list);
void rust_helper_device_link_queue_sync(struct device *dev,
					struct rust_device_link_sync *list);
void rust_helper_device_link_flush_sync(struct rust_device_link_sync *list,
					struct device *dont_lock_dev);
void rust_helper_device_link_bound_prepare(struct device *dev);
void rust_helper_device_link_autoprobe(struct device *consumer);
void rust_helper_device_link_wait_probe(void);
void rust_helper_device_link_release_driver(struct device *consumer);
struct device *rust_helper_device_link_get_device(struct device *dev);
void rust_helper_device_link_put_device(struct device *dev);
#endif

#ifdef CONFIG_DEVICE_LINK_STATE_KUNIT_TEST
int device_links_check_suppliers(struct device *dev);
void device_links_force_bind(struct device *dev);
void device_links_driver_bound(struct device *dev);
void device_links_driver_cleanup(struct device *dev);
bool device_links_busy(struct device *dev);
void device_links_unbind_consumers(struct device *dev);
bool device_link_flag_is_sync_state_only(u32 flags);

void rust_device_link_test_reset(void);
u32 rust_device_link_test_count(u32 stage);
int rust_device_link_test_initial_state(int consumer_status,
					int supplier_status);
int rust_device_link_test_classify(u32 flags);
u32 rust_device_link_test_managed_flags(void);
void rust_device_link_test_observe_concurrent(void);
#endif

#endif /* _LINUX_DEVICE_LINK_STATE_RUST_H */
