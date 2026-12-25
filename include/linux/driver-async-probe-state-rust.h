/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DRIVER_ASYNC_PROBE_STATE_RUST_H
#define _LINUX_DRIVER_ASYNC_PROBE_STATE_RUST_H

#include <linux/async.h>
#include <linux/device.h>

struct subsys_private;

#define DRIVER_ASYNC_PROBE_NAMES_MAX_LEN 256

int __init save_async_options(char *buf);
bool driver_allows_async_probing(const struct device_driver *drv);

#ifdef CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE
int __device_attach_driver(struct device_driver *drv, void *data);
void __device_attach_async_helper(void *dev, async_cookie_t cookie);
int __device_attach(struct device *dev, bool allow_async);
void __driver_attach_async_helper(void *dev, async_cookie_t cookie);
int __driver_attach(struct device *dev, void *data);

size_t rust_helper_driver_async_probe_strlen(const char *buf);
void rust_helper_driver_async_probe_warn_too_long(void);
void rust_helper_driver_async_probe_store_names(char *buf);
bool rust_helper_driver_async_probe_parse_option(const char *name);
bool rust_helper_driver_async_probe_default(void);
void rust_helper_driver_async_probe_set_default(bool enabled);
int rust_helper_driver_async_probe_driver_probe_type(
	const struct device_driver *drv);
const char *
rust_helper_driver_async_probe_driver_name(const struct device_driver *drv);
bool rust_helper_driver_async_probe_module_requested(
	const struct device_driver *drv);

int rust_helper_driver_async_probe_match_driver(const struct device_driver *drv,
						struct device *dev);
void rust_helper_driver_async_probe_set_can_match(struct device *dev);
void rust_helper_driver_async_probe_log_match_defer(struct device *dev);
void rust_helper_driver_async_probe_log_match_error(struct device *dev,
						    int ret);
int rust_helper_driver_async_probe_iterate_drivers(
	struct device *dev, void *data,
	int (*callback)(struct device_driver *drv, void *data));
int rust_helper_driver_async_probe_iterate_devices(
	const struct device_driver *drv, void *data,
	int (*callback)(struct device *dev, void *data));
int rust_helper_driver_async_probe_probe_device(const struct device_driver *drv,
						struct device *dev);
void rust_helper_driver_async_probe_log_schedule_device(struct device *dev);
void rust_helper_driver_async_probe_log_async_completed(struct device *dev);
void rust_helper_driver_async_probe_log_driver_async(
	struct device *dev, const struct device_driver *drv);
void rust_helper_driver_async_probe_log_driver_completed(
	struct device *dev, const struct device_driver *drv, int ret);

struct subsys_private *
rust_helper_driver_async_probe_bus_subsys(struct device *dev);
bool rust_helper_driver_async_probe_subsys_autoprobe(struct subsys_private *sp);
void rust_helper_driver_async_probe_subsys_put(struct subsys_private *sp);
struct device *rust_helper_driver_async_probe_device_parent(struct device *dev);
bool rust_helper_driver_async_probe_device_is_dead(struct device *dev);
struct device_driver *
rust_helper_driver_async_probe_device_driver(struct device *dev);
void rust_helper_driver_async_probe_device_set_driver(
	struct device *dev, const struct device_driver *drv);
bool rust_helper_driver_async_probe_device_is_bound(struct device *dev);
int rust_helper_driver_async_probe_device_bind_driver(struct device *dev);
void rust_helper_driver_async_probe_device_get(struct device *dev);
void rust_helper_driver_async_probe_device_put(struct device *dev);
const struct device_driver *
rust_helper_driver_async_probe_device_async_driver(struct device *dev);
void rust_helper_driver_async_probe_device_set_async_driver(
	struct device *dev, const struct device_driver *drv);
void rust_helper_driver_async_probe_lock_device(struct device *dev);
void rust_helper_driver_async_probe_unlock_device(struct device *dev);
void rust_helper_driver_async_probe_lock_driver_pair(struct device *dev,
						     struct device *parent);
void rust_helper_driver_async_probe_unlock_driver_pair(struct device *dev,
						       struct device *parent);

void rust_helper_driver_async_probe_pm_runtime_get(struct device *dev);
void rust_helper_driver_async_probe_pm_runtime_put(struct device *dev);
void rust_helper_driver_async_probe_pm_request_idle(struct device *dev);
bool rust_helper_driver_async_probe_schedule_nocall(async_func_t func,
						    struct device *dev);
void rust_helper_driver_async_probe_schedule(async_func_t func,
					     struct device *dev);
#endif /* CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE */

#ifdef CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST
#define DRIVER_ASYNC_PROBE_BRIDGE_SET_OPTIONS 0
#define DRIVER_ASYNC_PROBE_BRIDGE_QUERY_ALLOWS 1
#define DRIVER_ASYNC_PROBE_BRIDGE_ASYNC_DRIVER 2
#define DRIVER_ASYNC_PROBE_BRIDGE_DEFERRED_NODE 3
#define DRIVER_ASYNC_PROBE_BRIDGE_SET_DEAD 4
#define DRIVER_ASYNC_PROBE_BRIDGE_FORCE_SCHEDULE_FAILURE 5

long driver_async_probe_state_test_bridge(unsigned int operation, void *object,
					  long value);

#ifdef CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE
enum {
	DRIVER_ASYNC_PROBE_TEST_SAVE_OPTIONS = 0,
	DRIVER_ASYNC_PROBE_TEST_ALLOWS_ASYNC = 1,
	DRIVER_ASYNC_PROBE_TEST_DEVICE_MATCH_DRIVER = 2,
	DRIVER_ASYNC_PROBE_TEST_DEVICE_ASYNC_HELPER = 3,
	DRIVER_ASYNC_PROBE_TEST_DEVICE_ATTACH = 4,
	DRIVER_ASYNC_PROBE_TEST_DEVICE_ATTACH_PUBLIC = 5,
	DRIVER_ASYNC_PROBE_TEST_DEVICE_INITIAL_PROBE = 6,
	DRIVER_ASYNC_PROBE_TEST_DRIVER_ASYNC_HELPER = 7,
	DRIVER_ASYNC_PROBE_TEST_DRIVER_MATCH = 8,
	DRIVER_ASYNC_PROBE_TEST_DRIVER_ATTACH_PUBLIC = 9,
	DRIVER_ASYNC_PROBE_TEST_STAGE_COUNT = 10,
};

void rust_driver_async_probe_state_test_reset(void);
void rust_driver_async_probe_state_test_scope(const void *object);
void rust_driver_async_probe_state_test_capture(bool enable);
unsigned int rust_driver_async_probe_state_test_count(unsigned int stage);
unsigned int rust_driver_async_probe_state_test_failure_count(void);
void rust_driver_async_probe_state_test_fail_next(unsigned int stage);
unsigned int rust_driver_async_probe_state_test_trace_count(void);
unsigned int rust_driver_async_probe_state_test_trace_at(unsigned int index);
#endif /* CONFIG_RUST_DRIVER_ASYNC_PROBE_STATE */
#endif /* CONFIG_DRIVER_ASYNC_PROBE_STATE_KUNIT_TEST */

#endif /* _LINUX_DRIVER_ASYNC_PROBE_STATE_RUST_H */
