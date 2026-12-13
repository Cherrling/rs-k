/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DRIVER_PROBE_STATE_RUST_H
#define _LINUX_DRIVER_PROBE_STATE_RUST_H

#include <linux/device/driver.h>

#ifdef CONFIG_RUST_DRIVER_PROBE_STATE
int really_probe(struct device *dev, const struct device_driver *drv);

bool rust_helper_driver_probe_defer_all(void);
void rust_driver_defer(struct device *dev, const struct device_driver *drv);
int rust_helper_driver_probe_check_suppliers(struct device *dev);
void rust_helper_driver_probe_start_message(struct device *dev,
					    const struct device_driver *drv);
bool rust_helper_driver_probe_devres_empty(struct device *dev);
void rust_helper_driver_probe_devres_message(struct device *dev);
void rust_helper_driver_probe_set_driver(struct device *dev,
					 const struct device_driver *drv);
int rust_helper_driver_probe_bind_pins(struct device *dev);
int rust_helper_driver_probe_dma_configure(struct device *dev);
int rust_helper_driver_probe_sysfs_add(struct device *dev);
void rust_helper_driver_probe_sysfs_remove(struct device *dev);
int rust_helper_driver_probe_pm_activate(struct device *dev);
void rust_helper_driver_probe_pm_sync(struct device *dev);
int rust_helper_driver_probe_call(struct device *dev,
				  const struct device_driver *drv);
int rust_helper_driver_probe_add_groups(struct device *dev,
					const struct device_driver *drv);
bool rust_helper_driver_probe_has_sync_state(struct device *dev);
int rust_helper_driver_probe_add_sync_file(struct device *dev);
bool rust_helper_driver_probe_test_remove(struct device *dev,
					  const struct device_driver *drv);
void rust_helper_driver_probe_remove(struct device *dev);
void rust_helper_driver_probe_dma_cleanup(struct device *dev);
void rust_helper_driver_probe_unbind_cleanup(struct device *dev);
void rust_helper_driver_probe_links_no_driver(struct device *dev);
void rust_helper_driver_probe_notify_unbound(struct device *dev);
void rust_helper_driver_probe_pins_done(struct device *dev);
void rust_helper_driver_probe_bound(struct device *dev);
void rust_helper_driver_probe_bound_message(struct device *dev,
					    const struct device_driver *drv);
#endif

#ifdef CONFIG_DRIVER_PROBE_STATE_KUNIT_TEST
void rust_driver_probe_test_reset(void);
u32 rust_driver_probe_test_count(u32 stage);
u32 rust_driver_probe_test_failure_count(void);
void rust_driver_probe_test_fail_next(u32 stage);
bool rust_driver_probe_test_take_failure(u32 stage);
int rust_driver_probe_test_normalize(int link_ret, int probe_ret);
u32 rust_driver_probe_test_unwind(u32 failure);
void rust_driver_probe_test_observe_concurrent(void);
#endif

#endif /* _LINUX_DRIVER_PROBE_STATE_RUST_H */
