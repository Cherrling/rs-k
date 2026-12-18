/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_CLOCKEVENT_STATE_RUST_H
#define _LINUX_CLOCKEVENT_STATE_RUST_H

#include <linux/clockchips.h>

#ifdef CONFIG_GENERIC_CLOCKEVENTS

/*
 * Layout shared with the retained SMP unbind trampoline.
 */
struct ce_unbind {
	struct clock_event_device *ce;
	int res;
};

int __clockevents_try_unbind(struct clock_event_device *ced, int cpu);
void __clockevents_unbind(void *arg);
int clockevents_unbind(struct clock_event_device *ced, int cpu);

#ifdef CONFIG_RUST_CLOCKEVENT_STATE

void clockevents_switch_state(struct clock_event_device *dev,
			      enum clock_event_state state);
void clockevents_shutdown(struct clock_event_device *dev);
int clockevents_tick_resume(struct clock_event_device *dev);
int clockevents_program_event(struct clock_event_device *dev, ktime_t expires,
			      bool force);
int __clockevents_update_freq(struct clock_event_device *dev, u32 freq);
void clockevents_handle_noop(struct clock_event_device *dev);
void __clockevents_exchange_device(struct clock_event_device *old,
				   struct clock_event_device *new);
void clockevents_exchange_device(struct clock_event_device *old,
				 struct clock_event_device *new);

void tick_check_new_device(struct clock_event_device *dev);
void tick_shutdown(void);
bool tick_check_replacement(struct clock_event_device *curdev,
			    struct clock_event_device *newdev);
void tick_install_replacement(struct clock_event_device *dev);

#ifdef CONFIG_GENERIC_CLOCKEVENTS_BROADCAST
int tick_broadcast_update_freq(struct clock_event_device *dev, u32 freq);
int tick_is_broadcast_device(struct clock_event_device *dev);
#ifdef CONFIG_HOTPLUG_CPU
void tick_broadcast_offline(unsigned int cpu);
#endif
#endif
#ifdef CONFIG_HOTPLUG_CPU
void tick_offline_cpu(unsigned int cpu);
#endif

u32 rust_helper_clockevent_state_features(struct clock_event_device *dev);
int rust_helper_clockevent_state_get_state(struct clock_event_device *dev);
void rust_helper_clockevent_state_set_state(struct clock_event_device *dev,
					    int state);
u32 rust_helper_clockevent_state_mult(struct clock_event_device *dev);
void rust_helper_clockevent_state_mult_set(struct clock_event_device *dev,
					   u32 mult);
u32 rust_helper_clockevent_state_shift(struct clock_event_device *dev);
ktime_t rust_helper_clockevent_state_next_event(struct clock_event_device *dev);
void rust_helper_clockevent_state_next_event_set(struct clock_event_device *dev,
						 ktime_t next_event);
unsigned int
rust_helper_clockevent_state_next_event_forced(struct clock_event_device *dev);
void rust_helper_clockevent_state_next_event_forced_set(
	struct clock_event_device *dev, unsigned int forced);
u64 rust_helper_clockevent_state_min_delta_ns(struct clock_event_device *dev);
void rust_helper_clockevent_state_min_delta_ns_set(
	struct clock_event_device *dev, u64 delta);
u64 rust_helper_clockevent_state_max_delta_ns(struct clock_event_device *dev);
void rust_helper_clockevent_state_max_delta_ns_set(
	struct clock_event_device *dev, u64 delta);
unsigned long
rust_helper_clockevent_state_min_delta_ticks(struct clock_event_device *dev);
void rust_helper_clockevent_state_min_delta_ticks_set(
	struct clock_event_device *dev, unsigned long ticks);
unsigned long
rust_helper_clockevent_state_max_delta_ticks(struct clock_event_device *dev);
void rust_helper_clockevent_state_max_delta_ticks_set(
	struct clock_event_device *dev, unsigned long ticks);
void rust_helper_clockevent_state_retries_increment(
	struct clock_event_device *dev);

int rust_helper_clockevent_state_call_set_state_periodic(
	struct clock_event_device *dev, bool *called);
int rust_helper_clockevent_state_call_set_state_shutdown(
	struct clock_event_device *dev, bool *called);
int rust_helper_clockevent_state_call_set_state_oneshot(
	struct clock_event_device *dev, bool *called);
int rust_helper_clockevent_state_call_set_state_oneshot_stopped(
	struct clock_event_device *dev, bool *called);
int rust_helper_clockevent_state_call_set_next_event(
	struct clock_event_device *dev, unsigned long cycles);
int rust_helper_clockevent_state_call_set_next_ktime(
	struct clock_event_device *dev, ktime_t expires);
bool rust_helper_clockevent_state_program_coupled(
	struct clock_event_device *dev, ktime_t expires);
int rust_helper_clockevent_state_call_tick_resume(
	struct clock_event_device *dev);
bool rust_helper_clockevent_state_call_suspend(struct clock_event_device *dev);
bool rust_helper_clockevent_state_call_resume(struct clock_event_device *dev);

ktime_t rust_helper_clockevent_state_delta_from_now(ktime_t expires);
ktime_t rust_helper_clockevent_state_now_add_ns(u64 delta);
void rust_helper_clockevent_state_calc_mult_shift(
	struct clock_event_device *dev, u32 freq, u32 maxsec);

void rust_helper_clockevent_state_warn_negative_expiry(void);
void rust_helper_clockevent_state_warn_not_oneshot(int state);
void rust_helper_clockevent_state_warn_invalid_oneshot_stopped(int state);
void rust_helper_clockevent_state_warn_no_mult(void);
void rust_helper_clockevent_state_warn_multi_cpu_no_mask(void);
void rust_helper_clockevent_state_warn_all_cpumask(
	struct clock_event_device *dev);
void rust_helper_clockevent_state_warn_new_not_detached(void);
void rust_helper_clockevent_state_warn_unbind_not_detached(void);
void rust_helper_clockevent_state_log_give_up(void);
void rust_helper_clockevent_state_log_min_delta(struct clock_event_device *dev);

unsigned long rust_helper_clockevent_state_lock_irqsave(void);
void rust_helper_clockevent_state_unlock_irqrestore(unsigned long flags);
void rust_helper_clockevent_state_lock(void);
void rust_helper_clockevent_state_unlock(void);
void rust_helper_clockevent_state_mutex_lock(void);
void rust_helper_clockevent_state_mutex_unlock(void);

struct clock_event_device *rust_helper_clockevent_state_devices_first(void);
struct clock_event_device *rust_helper_clockevent_state_devices_last(void);
struct clock_event_device *
rust_helper_clockevent_state_devices_next(struct clock_event_device *dev);
struct clock_event_device *
rust_helper_clockevent_state_devices_prev(struct clock_event_device *dev);
bool rust_helper_clockevent_state_released_empty(void);
struct clock_event_device *rust_helper_clockevent_state_released_first(void);
void rust_helper_clockevent_state_list_add_devices(
	struct clock_event_device *dev);
void rust_helper_clockevent_state_list_move_devices(
	struct clock_event_device *dev);
void rust_helper_clockevent_state_list_move_released(
	struct clock_event_device *dev);
void rust_helper_clockevent_state_list_del_device(
	struct clock_event_device *dev);
void rust_helper_clockevent_state_list_del_init_device(
	struct clock_event_device *dev);

void rust_helper_clockevent_state_unbind_init(struct ce_unbind *cu,
					      struct clock_event_device *dev);
struct clock_event_device *
rust_helper_clockevent_state_unbind_device(struct ce_unbind *cu);
int rust_helper_clockevent_state_unbind_result(struct ce_unbind *cu);
void rust_helper_clockevent_state_unbind_result_set(struct ce_unbind *cu,
						    int res);
void rust_helper_clockevent_state_call_unbind_on_cpu(int cpu,
						     struct ce_unbind *cu);

u32 rust_helper_clockevent_state_num_possible_cpus(void);
u32 rust_helper_clockevent_state_current_cpu(void);
const struct cpumask *
rust_helper_clockevent_state_device_cpumask(struct clock_event_device *dev);
void rust_helper_clockevent_state_device_cpumask_set(
	struct clock_event_device *dev, const struct cpumask *mask);
const struct cpumask *rust_helper_clockevent_state_all_cpus_mask(void);
const struct cpumask *rust_helper_clockevent_state_cpumask_single(u32 cpu);
const struct cpumask *rust_helper_clockevent_state_possible_cpus_mask(void);
bool rust_helper_clockevent_state_device_cpumask_test_cpu(
	struct clock_event_device *dev, u32 cpu);
u32 rust_helper_clockevent_state_device_cpumask_weight(
	struct clock_event_device *dev);
struct clock_event_device *
rust_helper_clockevent_state_cpu_event_device(u32 cpu);

bool rust_helper_clockevent_state_module_get(struct clock_event_device *dev);
void rust_helper_clockevent_state_module_put(struct clock_event_device *dev);
unsigned long rust_helper_clockevent_state_local_irq_save(void);
void rust_helper_clockevent_state_local_irq_restore(unsigned long flags);

#endif /* CONFIG_RUST_CLOCKEVENT_STATE */

#ifdef CONFIG_CLOCKEVENT_STATE_KUNIT_TEST

#define RUST_CLOCKEVENT_STAGE_ENTRY 0
#define RUST_CLOCKEVENT_STAGE_PROGRESS 1
#define RUST_CLOCKEVENT_STAGE_ROLLBACK 2
#define RUST_CLOCKEVENT_STAGE_COMPLETE 3
#define RUST_CLOCKEVENT_STAGE_COUNT 4

#define RUST_CLOCKEVENT_ENTRY_DELTA2NS 1
#define RUST_CLOCKEVENT_ENTRY_SWITCH_STATE 2
#define RUST_CLOCKEVENT_ENTRY_SHUTDOWN 3
#define RUST_CLOCKEVENT_ENTRY_TICK_RESUME 4
#define RUST_CLOCKEVENT_ENTRY_PROGRAM_EVENT 5
#define RUST_CLOCKEVENT_ENTRY_TRY_UNBIND 6
#define RUST_CLOCKEVENT_ENTRY_UNBIND_CALLBACK 7
#define RUST_CLOCKEVENT_ENTRY_UNBIND 8
#define RUST_CLOCKEVENT_ENTRY_UNBIND_DEVICE 9
#define RUST_CLOCKEVENT_ENTRY_REGISTER_DEVICE 10
#define RUST_CLOCKEVENT_ENTRY_CONFIG_AND_REGISTER 11
#define RUST_CLOCKEVENT_ENTRY_UPDATE_FREQ_PRIVATE 12
#define RUST_CLOCKEVENT_ENTRY_UPDATE_FREQ 13
#define RUST_CLOCKEVENT_ENTRY_HANDLE_NOOP 14
#define RUST_CLOCKEVENT_ENTRY_EXCHANGE_PRIVATE 15
#define RUST_CLOCKEVENT_ENTRY_EXCHANGE_DEVICE 16
#define RUST_CLOCKEVENT_ENTRY_SUSPEND 17
#define RUST_CLOCKEVENT_ENTRY_RESUME 18
#define RUST_CLOCKEVENT_ENTRY_OFFLINE_CPU 19
#define RUST_CLOCKEVENT_ENTRY_COUNT 19

unsigned int clockevent_state_test_register_action(bool has_mask,
						   bool multiple_cpus,
						   bool mask_is_all);
int clockevent_state_test_unbind_action(bool detached, bool current_device);
unsigned int clockevent_state_test_offline_action(bool in_cpumask,
						  bool single_cpu,
						  bool broadcast,
						  bool detached);

void clockevent_state_test_set_active_device(struct clock_event_device *dev);
void clockevent_state_test_set_active_unbind(struct ce_unbind *cu);
void clockevent_state_test_set_active_global(bool active);
bool clockevent_state_test_active_device(struct clock_event_device *dev);
bool clockevent_state_test_active_unbind(struct ce_unbind *cu);
bool clockevent_state_test_active_global(void);

#ifdef CONFIG_RUST_CLOCKEVENT_STATE

void rust_clockevent_state_test_reset(void);
void rust_clockevent_state_test_fail_next(u32 entry);
void rust_clockevent_state_test_fail_stage(u32 entry, u32 stage);
u32 rust_clockevent_state_test_failures(void);
u32 rust_clockevent_state_test_count(u32 entry, u32 stage);
bool rust_clockevent_state_test_state_clear(void);
bool rust_clockevent_state_test_observe_all(void);

#endif /* CONFIG_RUST_CLOCKEVENT_STATE */
#endif /* CONFIG_CLOCKEVENT_STATE_KUNIT_TEST */

#endif /* CONFIG_GENERIC_CLOCKEVENTS */

#endif /* _LINUX_CLOCKEVENT_STATE_RUST_H */
