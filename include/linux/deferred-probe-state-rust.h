/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_DEFERRED_PROBE_STATE_RUST_H
#define _LINUX_DEFERRED_PROBE_STATE_RUST_H

#include <linux/types.h>

struct device;
struct va_format;
struct work_struct;

#ifdef CONFIG_RUST_DEFERRED_PROBE_STATE
void driver_deferred_probe_add(struct device *dev);
void driver_deferred_probe_del(struct device *dev);
void driver_deferred_probe_trigger(void);
void driver_deferred_probe_retrigger(int trigger_count);
void device_block_probing(void);
void device_unblock_probing(void);
void device_set_deferred_probe_reason(const struct device *dev,
				      struct va_format *vaf);
int driver_deferred_probe_check_state(struct device *dev);
void deferred_probe_extend_timeout(void);
void deferred_probe_work_func(struct work_struct *work);
void deferred_probe_timeout_work_func(struct work_struct *work);
int deferred_probe_initcall(void);

void rust_helper_deferred_probe_lock(void);
void rust_helper_deferred_probe_unlock(void);
bool rust_helper_deferred_probe_enabled(void);
void rust_helper_deferred_probe_set_enabled(bool enabled);
bool rust_helper_deferred_probe_initcalls_done(void);
void rust_helper_deferred_probe_set_initcalls_done(bool done);
bool rust_helper_deferred_probe_defer_all(void);
void rust_helper_deferred_probe_set_defer_all(bool defer_all);
int rust_helper_deferred_probe_timeout(void);
void rust_helper_deferred_probe_set_timeout(int timeout);
int rust_helper_deferred_probe_trigger_count(void);
void rust_helper_deferred_probe_increment_trigger_count(void);
bool rust_helper_deferred_probe_queue_work(void);
void rust_helper_deferred_probe_flush_work(void);
bool rust_helper_deferred_probe_timeout_pending(void);
bool rust_helper_deferred_probe_reschedule_timeout(int timeout);
void rust_helper_deferred_probe_schedule_timeout(int timeout);
bool rust_helper_deferred_probe_create_debugfs(void);
void rust_helper_deferred_probe_remove_debugfs(void);
void rust_helper_deferred_probe_wait_for_probe(void);
void rust_helper_deferred_probe_fw_drivers_done(void);
void rust_helper_deferred_probe_fw_probing_done(void);

bool rust_helper_deferred_probe_can_match(struct device *dev);
bool rust_helper_deferred_probe_node_empty(struct device *dev);
void rust_helper_deferred_probe_add_node(struct device *dev);
void rust_helper_deferred_probe_del_node(struct device *dev);
void rust_helper_deferred_probe_splice_pending(void);
struct device *rust_helper_deferred_probe_take_active(void);
void *rust_helper_deferred_probe_pending_first(void);
void *rust_helper_deferred_probe_pending_next(void *private);
void rust_helper_deferred_probe_warn_pending(void *private);

char *rust_helper_deferred_probe_format_reason(const struct device *dev,
					       struct va_format *vaf);
void rust_helper_deferred_probe_set_reason(const struct device *dev,
					   char *reason);
void rust_helper_deferred_probe_clear_reason(const struct device *dev);
void rust_helper_deferred_probe_add_message(struct device *dev);
void rust_helper_deferred_probe_del_message(struct device *dev);
void rust_helper_deferred_probe_retry_message(struct device *dev);
void rust_helper_deferred_probe_retry_device(struct device *dev);
void rust_helper_deferred_probe_device_pm_move_to_tail(struct device *dev);
void rust_helper_deferred_probe_put_device(struct device *dev);
void rust_helper_deferred_probe_warn_no_modules(struct device *dev);
void rust_helper_deferred_probe_warn_timeout(struct device *dev);
void rust_helper_deferred_probe_timeout_extended(int timeout);
#endif

#ifdef CONFIG_DEFERRED_PROBE_STATE_KUNIT_TEST
void rust_deferred_probe_test_reset(void);
u32 rust_deferred_probe_test_count(u32 stage);
u32 rust_deferred_probe_test_failure_count(void);
void rust_deferred_probe_test_fail_next(u32 stage);
bool rust_deferred_probe_test_stage(u32 stage);
int rust_deferred_probe_test_check_state(bool modules, bool initcalls_done,
					 int timeout);
bool rust_deferred_probe_test_should_trigger(bool enabled);
bool rust_deferred_probe_test_should_retrigger(int before, int after,
					       bool defer_all);
bool rust_deferred_probe_test_should_schedule_timeout(int timeout);
bool rust_deferred_probe_test_should_extend_timeout(bool pending);
void rust_deferred_probe_test_observe_concurrent(void);

void rust_deferred_probe_test_set_can_match(struct device *dev);
u32 rust_deferred_probe_test_node_state(struct device *dev);
void rust_deferred_probe_test_set_reason(struct device *dev, const char *fmt,
					 ...);
bool rust_deferred_probe_test_reason_equal(struct device *dev,
					   const char *reason);
#endif

#endif /* _LINUX_DEFERRED_PROBE_STATE_RUST_H */
