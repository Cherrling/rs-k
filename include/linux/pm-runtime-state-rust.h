/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PM_RUNTIME_STATE_RUST_H
#define _LINUX_PM_RUNTIME_STATE_RUST_H

#include <linux/pm_runtime.h>

#ifdef CONFIG_RUST_PM_RUNTIME_STATE
int rust_pm_runtime_idle_locked(struct device *dev, int rpmflags);
int rust_pm_runtime_suspend_locked(struct device *dev, int rpmflags);
int rust_pm_runtime_resume_locked(struct device *dev, int rpmflags);

unsigned long rust_helper_pm_runtime_lock_irqsave(struct device *dev);
void rust_helper_pm_runtime_unlock_irqrestore(struct device *dev,
					      unsigned long flags);
void rust_helper_pm_runtime_unlock_irq(struct device *dev);
void rust_helper_pm_runtime_lock_irq(struct device *dev);
void rust_helper_pm_runtime_unlock(struct device *dev);
void rust_helper_pm_runtime_lock(struct device *dev);
void rust_helper_pm_runtime_relax(struct device *dev);
void rust_helper_pm_runtime_wait(struct device *dev, unsigned int wait_kind);
void rust_helper_pm_runtime_might_sleep(struct device *dev, int rpmflags);
void rust_helper_pm_runtime_might_sleep_if_inactive(struct device *dev,
						    int rpmflags);

int rust_helper_pm_runtime_error(struct device *dev);
void rust_helper_pm_runtime_set_error(struct device *dev, int error);
unsigned int rust_helper_pm_runtime_disable_depth(struct device *dev);
void rust_helper_pm_runtime_set_disable_depth(struct device *dev,
					      unsigned int depth);
int rust_helper_pm_runtime_usage_count(struct device *dev);
void rust_helper_pm_runtime_usage_inc(struct device *dev);
void rust_helper_pm_runtime_usage_dec(struct device *dev);
void rust_helper_pm_runtime_usage_put_noidle(struct device *dev);
int rust_helper_pm_runtime_usage_inc_not_zero(struct device *dev);
int rust_helper_pm_runtime_usage_sub_return_one(struct device *dev);
int rust_helper_pm_runtime_child_count(struct device *dev);
void rust_helper_pm_runtime_child_inc(struct device *dev);
void rust_helper_pm_runtime_parent_child_dec(struct device *parent);
void rust_helper_pm_runtime_parent_child_inc(struct device *parent);
int rust_helper_pm_runtime_status(struct device *dev);
int rust_helper_pm_runtime_last_status(struct device *dev);
void rust_helper_pm_runtime_set_last_status(struct device *dev, int status);
int rust_helper_pm_runtime_request(struct device *dev);
void rust_helper_pm_runtime_set_request(struct device *dev, int request);
bool rust_helper_pm_runtime_request_pending(struct device *dev);
void rust_helper_pm_runtime_set_request_pending(struct device *dev,
						bool pending);
bool rust_helper_pm_runtime_deferred_resume(struct device *dev);
void rust_helper_pm_runtime_set_deferred_resume(struct device *dev, bool set);
bool rust_helper_pm_runtime_idle_notification(struct device *dev);
void rust_helper_pm_runtime_set_idle_notification(struct device *dev, bool set);
bool rust_helper_pm_runtime_no_callbacks(struct device *dev);
void rust_helper_pm_runtime_set_no_callbacks(struct device *dev, bool set);
bool rust_helper_pm_runtime_irq_safe(struct device *dev);
void rust_helper_pm_runtime_set_irq_safe(struct device *dev, bool set);
bool rust_helper_pm_runtime_ignore_children(struct device *dev);
bool rust_helper_pm_runtime_runtime_auto(struct device *dev);
void rust_helper_pm_runtime_set_runtime_auto(struct device *dev, bool set);
bool rust_helper_pm_runtime_use_autosuspend(struct device *dev);
void rust_helper_pm_runtime_set_use_autosuspend(struct device *dev, bool set);
int rust_helper_pm_runtime_autosuspend_delay(struct device *dev);
void rust_helper_pm_runtime_set_autosuspend_delay(struct device *dev,
						  int delay);
bool rust_helper_pm_runtime_timer_autosuspends(struct device *dev);
u64 rust_helper_pm_runtime_timer_expires(struct device *dev);
unsigned int rust_helper_pm_runtime_links_count(struct device *dev);
struct device *rust_helper_pm_runtime_parent(struct device *dev);
bool rust_helper_pm_runtime_enabled(struct device *dev);
s64 rust_helper_pm_runtime_qos_latency(struct device *dev);

void rust_helper_pm_runtime_cancel_pending(struct device *dev);
void rust_helper_pm_runtime_deactivate_timer(struct device *dev);
void rust_helper_pm_runtime_start_timer(struct device *dev, u64 expires);
void rust_helper_pm_runtime_start_autosuspend_timer(struct device *dev,
						    u64 expires);
bool rust_helper_pm_runtime_queue_request(struct device *dev, int request);
void rust_helper_pm_runtime_update_status(struct device *dev, int status);
void rust_helper_pm_runtime_wake(struct device *dev);
void rust_helper_pm_runtime_mark_last_busy(struct device *dev);
void rust_helper_pm_runtime_set_accounting_now(struct device *dev);
void rust_helper_pm_runtime_update_accounting(struct device *dev);
u64 rust_helper_pm_runtime_now_ns(void);
void rust_helper_pm_runtime_cancel_work(struct device *dev);
u64 rust_helper_pm_runtime_autosuspend_expiration(struct device *dev);

bool rust_helper_pm_runtime_has_callback(struct device *dev,
					 unsigned int callback_kind);
int rust_helper_pm_runtime_invoke_callback(struct device *dev,
					   unsigned int callback_kind);
void rust_helper_pm_runtime_trace_idle(struct device *dev, int rpmflags);
void rust_helper_pm_runtime_trace_suspend(struct device *dev, int rpmflags);
void rust_helper_pm_runtime_trace_resume(struct device *dev, int rpmflags);
void rust_helper_pm_runtime_trace_usage(struct device *dev, int rpmflags);
void rust_helper_pm_runtime_trace_return(struct device *dev, int result);
void rust_helper_pm_runtime_wake_irq_enable_check(struct device *dev,
						  bool enable);
void rust_helper_pm_runtime_wake_irq_complete(struct device *dev);
void rust_helper_pm_runtime_wake_irq_disable_check(struct device *dev,
						   bool enable);

bool rust_helper_pm_runtime_nested_parent_can_skip(struct device *parent);
int rust_helper_pm_runtime_set_active_parent(struct device *dev,
					     struct device *parent);
int rust_helper_pm_runtime_resume_parent(struct device *dev,
					 struct device *parent);
void rust_helper_pm_runtime_put_parent(struct device *dev,
				       struct device *parent);
void rust_helper_pm_runtime_request_parent_idle(struct device *parent);
int rust_helper_pm_runtime_get_suppliers(struct device *dev);
void rust_helper_pm_runtime_put_suppliers(struct device *dev);
void rust_helper_pm_runtime_suspend_suppliers(struct device *dev);
int rust_helper_pm_runtime_get_sync(struct device *dev);
void rust_helper_pm_runtime_put(struct device *dev);

void rust_helper_pm_runtime_warn_usage_underflow(struct device *dev);
void rust_helper_pm_runtime_warn_unbalanced_enable(struct device *dev);
void rust_helper_pm_runtime_warn_blocked_enable(struct device *dev);
void rust_helper_pm_runtime_warn_active_children(struct device *dev);
void rust_helper_pm_runtime_error_parent_inactive(struct device *dev,
						  struct device *parent);
void rust_helper_pm_runtime_remove_sysfs(struct device *dev);
bool rust_helper_pm_runtime_device_registered(struct device *dev);
#endif

#ifdef CONFIG_PM_RUNTIME_STATE_KUNIT_TEST
void rust_pm_runtime_test_reset(void);
u32 rust_pm_runtime_test_count(u32 stage);
void rust_pm_runtime_test_observe_concurrent(void);
#endif

#endif /* _LINUX_PM_RUNTIME_STATE_RUST_H */
