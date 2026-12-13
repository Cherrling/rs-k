/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_TICK_BROADCAST_STATE_RUST_H
#define _LINUX_TICK_BROADCAST_STATE_RUST_H

#include <linux/clockchips.h>
#include <linux/cpumask.h>
#include <linux/ktime.h>
#include <linux/module.h>
#include <linux/spinlock.h>
#include <linux/tick.h>
#include <linux/types.h>

struct tick_device;

#ifdef CONFIG_GENERIC_CLOCKEVENTS_BROADCAST

#ifdef CONFIG_RUST_TICK_BROADCAST_STATE
void tick_install_broadcast_device(struct clock_event_device *dev, int cpu);
int tick_is_broadcast_device(struct clock_event_device *dev);
int tick_broadcast_update_freq(struct clock_event_device *dev, u32 freq);
int tick_device_uses_broadcast(struct clock_event_device *dev, int cpu);
int tick_receive_broadcast(void);
void tick_broadcast_control(enum tick_broadcast_mode mode);
void tick_set_periodic_handler(struct clock_event_device *dev, int broadcast);
#ifdef CONFIG_HOTPLUG_CPU
void tick_broadcast_offline(unsigned int cpu);
#endif
void tick_suspend_broadcast(void);
bool tick_resume_check_broadcast(void);
void tick_resume_broadcast(void);

struct clock_event_device *rust_helper_tick_broadcast_device(void);
void rust_helper_tick_broadcast_device_set(struct clock_event_device *dev);
unsigned int rust_helper_tick_broadcast_mode(void);
void rust_helper_tick_broadcast_mode_set(unsigned int mode);
bool rust_helper_tick_broadcast_forced(void);
void rust_helper_tick_broadcast_forced_set(bool forced);
void rust_helper_tick_broadcast_lock(void);
void rust_helper_tick_broadcast_unlock(void);
unsigned long rust_helper_tick_broadcast_lock_irqsave(void);
void rust_helper_tick_broadcast_unlock_irqrestore(unsigned long flags);
unsigned int rust_helper_tick_current_cpu(void);

struct tick_device *rust_helper_tick_this_device(void);
struct clock_event_device *
rust_helper_tick_device_event(struct tick_device *td);
unsigned int rust_helper_tick_device_mode(struct tick_device *td);

unsigned int rust_helper_clockevent_features(struct clock_event_device *dev);
int rust_helper_clockevent_rating(struct clock_event_device *dev);
ktime_t rust_helper_clockevent_next_event(struct clock_event_device *dev);
void rust_helper_clockevent_next_event_forced_clear(
	struct clock_event_device *dev);
int rust_helper_clockevent_bound_on(struct clock_event_device *dev);
bool rust_helper_clockevent_functional(struct clock_event_device *dev);
bool rust_helper_clockevent_has_handler(struct clock_event_device *dev);
void rust_helper_clockevent_invoke_handler(struct clock_event_device *dev);
void rust_helper_clockevent_handler_periodic(struct clock_event_device *dev);
void rust_helper_clockevent_handler_periodic_broadcast(
	struct clock_event_device *dev);
void rust_helper_clockevent_handler_noop(struct clock_event_device *dev);
void rust_helper_clockevent_setup_broadcast(struct clock_event_device *dev);

void rust_helper_clockevents_shutdown(struct clock_event_device *dev);
void rust_helper_clockevents_switch_oneshot(struct clock_event_device *dev);
void rust_helper_clockevents_switch_shutdown(struct clock_event_device *dev);
void rust_helper_clockevents_exchange(struct clock_event_device *old,
				      struct clock_event_device *new);
int rust_helper_clockevents_update_freq(struct clock_event_device *dev,
					u32 freq);
void rust_helper_clockevents_tick_resume(struct clock_event_device *dev);
int rust_helper_clockevents_program(struct clock_event_device *dev,
				    ktime_t expires, bool force);
void rust_helper_tick_broadcast_set_event(struct clock_event_device *bc,
					  int cpu, ktime_t expires);
void rust_helper_tick_broadcast_start_periodic(struct clock_event_device *bc);
void rust_helper_tick_broadcast_setup_oneshot(struct clock_event_device *bc,
					      bool from_periodic);
void rust_helper_tick_broadcast_clear_oneshot(int cpu);
void rust_helper_tick_broadcast_resume_oneshot(struct clock_event_device *bc);
void rust_helper_tick_broadcast_oneshot_offline(unsigned int cpu);
int rust_helper_tick_oneshot_wakeup_control(enum tick_broadcast_state state,
					    struct tick_device *td, int cpu);
bool rust_helper_tick_set_oneshot_wakeup_device(struct clock_event_device *dev,
						int cpu);
bool rust_helper_tick_module_get(struct module *module);
void rust_helper_tick_module_put(struct module *module);
int rust_helper_tick_program_event(ktime_t expires, bool force);
void rust_helper_tick_clock_notify(void);
ktime_t rust_helper_tick_broadcast_now(void);
bool rust_helper_tick_broadcast_expired(void);

bool rust_helper_tick_broadcast_mask_empty(void);
bool rust_helper_tick_broadcast_mask_test(unsigned int cpu);
void rust_helper_tick_broadcast_mask_set(unsigned int cpu);
void rust_helper_tick_broadcast_mask_clear(unsigned int cpu);
bool rust_helper_tick_broadcast_mask_test_and_set(unsigned int cpu);
bool rust_helper_tick_broadcast_mask_test_and_clear(unsigned int cpu);
bool rust_helper_tick_broadcast_on_test(unsigned int cpu);
void rust_helper_tick_broadcast_on_set(unsigned int cpu);
void rust_helper_tick_broadcast_on_clear(unsigned int cpu);

#ifdef CONFIG_TICK_ONESHOT
bool rust_helper_tick_broadcast_oneshot_mask_test(unsigned int cpu);
void rust_helper_tick_broadcast_oneshot_mask_clear(unsigned int cpu);
bool rust_helper_tick_broadcast_oneshot_mask_test_and_set(unsigned int cpu);
bool rust_helper_tick_broadcast_oneshot_mask_test_and_clear(unsigned int cpu);
void rust_helper_tick_broadcast_pending_mask_validate(unsigned int cpu);
bool rust_helper_tick_broadcast_pending_mask_test_and_clear(unsigned int cpu);
bool rust_helper_tick_broadcast_force_mask_test(unsigned int cpu);
void rust_helper_tick_broadcast_force_mask_set(unsigned int cpu);
void rust_helper_tick_broadcast_force_mask_clear(unsigned int cpu);
void tick_broadcast_switch_to_oneshot(void);
int tick_broadcast_oneshot_active(void);
void tick_check_oneshot_broadcast_this_cpu(void);
bool tick_broadcast_oneshot_available(void);
int __tick_broadcast_oneshot_control(enum tick_broadcast_state state);
#ifdef CONFIG_HOTPLUG_CPU
void hotplug_cpu__broadcast_tick_pull(int deadcpu);
#endif
#endif
#endif /* CONFIG_RUST_TICK_BROADCAST_STATE */

#endif /* CONFIG_GENERIC_CLOCKEVENTS_BROADCAST */

#ifdef CONFIG_TICK_BROADCAST_STATE_KUNIT_TEST
#define RUST_TICK_BROADCAST_STAGE_INSTALL 0
#define RUST_TICK_BROADCAST_STAGE_USES_BROADCAST 1
#define RUST_TICK_BROADCAST_STAGE_CONTROL 2
#define RUST_TICK_BROADCAST_STAGE_SUSPEND_RESUME 3
#define RUST_TICK_BROADCAST_STAGE_ONESHOT_ENTER 4
#define RUST_TICK_BROADCAST_STAGE_ONESHOT_EXIT 5
#define RUST_TICK_BROADCAST_STAGE_HOTPLUG 6
#define RUST_TICK_BROADCAST_STAGE_HANDLER 7
#define RUST_TICK_BROADCAST_STAGE_QUERY 8
#define RUST_TICK_BROADCAST_STAGE_COUNT 9

bool tick_broadcast_test_check_device(unsigned int cur_features,
				      unsigned int new_features,
				      unsigned int mode, bool has_current,
				      int cur_rating, int new_rating);
unsigned int tick_broadcast_test_control_action(enum tick_broadcast_mode mode,
						bool forced, bool in_mask,
						bool mask_test_and_set,
						bool mask_test_and_clear);
unsigned int tick_broadcast_test_enter_action(unsigned int mode, bool hrtimer,
					      bool force, bool local_earlier,
					      bool moved_to_local);
unsigned int tick_broadcast_test_exit_action(bool was_in_mask, bool pending,
					     bool next_max, bool expired);
unsigned int tick_broadcast_test_uses_broadcast_action(bool functional,
						       unsigned int features,
						       unsigned int mode,
						       bool on_mask,
						       bool hrtimer);
bool tick_broadcast_test_dead_cpu_pull(bool needs_cpu, bool expired);

#ifdef CONFIG_RUST_TICK_BROADCAST_STATE
void rust_tick_broadcast_test_reset(void);
unsigned int rust_tick_broadcast_test_count(unsigned int stage);
unsigned int rust_tick_broadcast_test_failure_count(void);
void rust_tick_broadcast_test_fail_next(unsigned int stage);
void rust_tick_broadcast_test_observe_all(void);
#endif
#endif

#endif /* _LINUX_TICK_BROADCAST_STATE_RUST_H */
