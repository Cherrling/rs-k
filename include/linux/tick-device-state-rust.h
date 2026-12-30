/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_TICK_DEVICE_STATE_RUST_H
#define _LINUX_TICK_DEVICE_STATE_RUST_H

#include <linux/clockchips.h>
#include <linux/clockevent-state-rust.h>
#include <linux/cpumask.h>
#include <linux/ktime.h>
#include <linux/tick-broadcast-state-rust.h>
#include <linux/types.h>

struct module;
struct tick_device;

#ifdef CONFIG_RUST_TICK_DEVICE_STATE

struct tick_device *tick_get_device(int cpu);
int tick_is_oneshot_available(void);
void tick_handle_periodic(struct clock_event_device *dev);
void tick_setup_periodic(struct clock_event_device *dev, int broadcast);
void tick_install_replacement(struct clock_event_device *newdev);
bool tick_check_replacement(struct clock_event_device *curdev,
			    struct clock_event_device *newdev);
void tick_check_new_device(struct clock_event_device *newdev);
int tick_broadcast_oneshot_control(enum tick_broadcast_state state);

#ifdef CONFIG_HOTPLUG_CPU
int tick_cpu_dying(unsigned int dying_cpu);
void tick_shutdown(void);
#endif

void tick_suspend_local(void);
void tick_resume_local(void);
void tick_suspend(void);
void tick_resume(void);

#ifdef CONFIG_SUSPEND
void tick_freeze(void);
void tick_unfreeze(void);
#endif

int tick_program_event(ktime_t expires, int force);
void tick_resume_oneshot(void);
void tick_setup_oneshot(struct clock_event_device *newdev,
			void (*handler)(struct clock_event_device *),
			ktime_t next_event);
int tick_switch_to_oneshot(void (*handler)(struct clock_event_device *));
int tick_oneshot_mode_active(void);
#ifdef CONFIG_HIGH_RES_TIMERS
int tick_init_highres(void);
#endif

struct tick_device *rust_helper_tick_device_state_this(void);
struct tick_device *rust_helper_tick_device_state_for_cpu(int cpu);
struct clock_event_device *
rust_helper_tick_device_state_event(struct tick_device *td);
void rust_helper_tick_device_state_event_set(struct tick_device *td,
					     struct clock_event_device *dev);
unsigned int rust_helper_tick_device_state_mode(struct tick_device *td);
void rust_helper_tick_device_state_mode_set(struct tick_device *td,
					    unsigned int mode);
void (*rust_helper_tick_device_state_handler(struct clock_event_device *dev))(
	struct clock_event_device *);
void rust_helper_tick_device_state_handler_set(
	struct clock_event_device *dev,
	void (*handler)(struct clock_event_device *));
void rust_helper_tick_device_state_handler_noop_set(
	struct clock_event_device *dev);
bool rust_helper_tick_device_state_handler_is_periodic(
	const struct clock_event_device *dev);
int rust_helper_tick_device_state_rating(const struct clock_event_device *dev);
int rust_helper_tick_device_state_irq(const struct clock_event_device *dev);
bool rust_helper_tick_device_state_irq_can_set_affinity(
	const struct clock_event_device *dev);
void rust_helper_tick_device_state_irq_set_affinity(
	const struct clock_event_device *dev, const struct cpumask *mask);
bool rust_helper_tick_device_state_cpumask_equal(const struct cpumask *a,
						 const struct cpumask *b);
bool rust_helper_tick_device_state_nohz_full_cpu(int cpu);

int rust_helper_tick_device_state_do_timer_cpu(void);
void rust_helper_tick_device_state_set_do_timer_cpu(int cpu);
#ifdef CONFIG_NO_HZ_FULL
int rust_helper_tick_device_state_do_timer_boot_cpu(void);
void rust_helper_tick_device_state_set_do_timer_boot_cpu(int cpu);
#endif
ktime_t rust_helper_tick_device_state_next_period(void);
void rust_helper_tick_device_state_set_next_period(ktime_t next);
ktime_t rust_helper_tick_device_state_advance_next_period(ktime_t next);
ktime_t rust_helper_tick_device_state_now(void);
bool rust_helper_tick_device_state_timekeeping_valid_for_hres(void);
int rust_helper_tick_device_state_first_online_cpu(void);
unsigned int rust_helper_tick_device_state_num_online_cpus(void);

void rust_helper_tick_device_state_lock_jiffies(void);
void rust_helper_tick_device_state_unlock_jiffies(void);
void rust_helper_tick_device_state_jiffies_seq_write_begin(void);
unsigned int rust_helper_tick_device_state_jiffies_seq_begin(void);
bool rust_helper_tick_device_state_jiffies_seq_retry(unsigned int seq);
void rust_helper_tick_device_state_jiffies_seq_end(void);
bool rust_helper_tick_device_state_user_mode(void);
void rust_helper_tick_device_state_do_timer_once(void);
void rust_helper_tick_device_state_update_wall_time(void);
void rust_helper_tick_device_state_update_process_times(bool user);
void rust_helper_tick_device_state_profile_tick(void);

void rust_helper_tick_device_state_tick_oneshot_notify(void);
void rust_helper_tick_device_state_tick_sched_timer_dying(unsigned int cpu);
void rust_helper_tick_device_state_hrtimers_resume_local(void);

bool rust_helper_tick_device_state_module_get(struct clock_event_device *dev);

#ifdef CONFIG_SUSPEND
void rust_helper_tick_device_state_lock_freeze(void);
void rust_helper_tick_device_state_unlock_freeze(void);
unsigned int rust_helper_tick_device_state_freeze_depth(void);
void rust_helper_tick_device_state_freeze_depth_set(unsigned int depth);
void rust_helper_tick_device_state_trace_freeze(unsigned int cpu,
						bool entering);
void rust_helper_tick_device_state_lockdep_freeze(bool acquire);
void rust_helper_tick_device_state_timekeeping_suspend(void);
void rust_helper_tick_device_state_timekeeping_resume(void);
void rust_helper_tick_device_state_sched_clock_suspend(void);
void rust_helper_tick_device_state_sched_clock_resume(void);
void rust_helper_tick_device_state_touch_softlockup_watchdog(void);
void rust_helper_tick_device_state_set_system_state(unsigned int state);
#endif

void rust_helper_tick_device_state_report_switch_failure(void);
void rust_helper_tick_device_state_report_no_device(void);
void rust_helper_tick_device_state_report_not_functional(
	const struct clock_event_device *dev);
void rust_helper_tick_device_state_report_no_oneshot(
	const struct clock_event_device *dev);

#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST
bool tick_device_state_test_active(void);
void tick_device_state_test_clockevents_exchange(
	struct clock_event_device *olddev, struct clock_event_device *newdev);
int tick_device_state_test_device_uses_broadcast(struct clock_event_device *dev,
						 int cpu);
void tick_device_state_test_install_broadcast_device(
	struct clock_event_device *dev, int cpu);
void tick_device_state_test_suspend_broadcast(void);
bool tick_device_state_test_resume_check_broadcast(void);
void tick_device_state_test_resume_broadcast(void);
void tick_device_state_test_broadcast_switch_to_oneshot(void);
void tick_device_state_test_tick_offline_cpu(unsigned int cpu);
void tick_device_state_test_module_put(struct clock_event_device *dev);
#endif

#define RUST_TICK_DEVICE_STAGE_ENTRY 0U
#define RUST_TICK_DEVICE_STAGE_PROGRESS 1U
#define RUST_TICK_DEVICE_STAGE_ROLLBACK 2U
#define RUST_TICK_DEVICE_STAGE_COMPLETE 3U
#define RUST_TICK_DEVICE_STAGE_FAILURE_INJECTED 4U
#define RUST_TICK_DEVICE_STAGE_COUNT 5U

#define RUST_TICK_DEVICE_ENTRY_GET_DEVICE 1U
#define RUST_TICK_DEVICE_ENTRY_IS_ONESHOT_AVAILABLE 2U
#define RUST_TICK_DEVICE_ENTRY_HANDLE_PERIODIC 3U
#define RUST_TICK_DEVICE_ENTRY_SETUP_PERIODIC 4U
#define RUST_TICK_DEVICE_ENTRY_INSTALL_REPLACEMENT 5U
#define RUST_TICK_DEVICE_ENTRY_CHECK_REPLACEMENT 6U
#define RUST_TICK_DEVICE_ENTRY_CHECK_NEW_DEVICE 7U
#define RUST_TICK_DEVICE_ENTRY_BROADCAST_ONESHOT_CONTROL 8U
#define RUST_TICK_DEVICE_ENTRY_CPU_DYING 9U
#define RUST_TICK_DEVICE_ENTRY_SHUTDOWN 10U
#define RUST_TICK_DEVICE_ENTRY_SUSPEND_LOCAL 11U
#define RUST_TICK_DEVICE_ENTRY_RESUME_LOCAL 12U
#define RUST_TICK_DEVICE_ENTRY_SUSPEND 13U
#define RUST_TICK_DEVICE_ENTRY_RESUME 14U
#define RUST_TICK_DEVICE_ENTRY_FREEZE 15U
#define RUST_TICK_DEVICE_ENTRY_UNFREEZE 16U
#define RUST_TICK_DEVICE_ENTRY_PROGRAM_EVENT 17U
#define RUST_TICK_DEVICE_ENTRY_RESUME_ONESHOT 18U
#define RUST_TICK_DEVICE_ENTRY_SETUP_ONESHOT 19U
#define RUST_TICK_DEVICE_ENTRY_SWITCH_TO_ONESHOT 20U
#define RUST_TICK_DEVICE_ENTRY_ONESHOT_MODE_ACTIVE 21U
#define RUST_TICK_DEVICE_ENTRY_INIT_HIGHRES 22U
#define RUST_TICK_DEVICE_ENTRY_COUNT 22U

#define RUST_TICK_DEVICE_FAILURE_MODULE_GET 0U
#define RUST_TICK_DEVICE_FAILURE_EXCHANGE 1U
#define RUST_TICK_DEVICE_FAILURE_PROGRAM_EVENT 2U
#define RUST_TICK_DEVICE_FAILURE_SWITCH_ONESHOT 3U

#endif /* CONFIG_RUST_TICK_DEVICE_STATE */

#ifdef CONFIG_TICK_DEVICE_STATE_KUNIT_TEST

struct tick_device_state_test_context {
	struct tick_device *td;
	unsigned int cpu;
	int do_timer_cpu;
	int boot_cpu;
	int first_online_cpu;
	unsigned int online_cpus;
	ktime_t now;
	ktime_t next_period;
	unsigned int freeze_depth;
	bool nohz_full;
	bool timekeeping_valid;
	bool user_mode;
	bool module_get_result;
	bool irq_affinity_allowed;
	bool broadcast_uses;
	bool broadcast_resume_check;
	unsigned int exchange_calls;
	struct clock_event_device *olddev;
	struct clock_event_device *newdev;
	unsigned int uses_broadcast_calls;
	unsigned int install_broadcast_calls;
	unsigned int suspend_broadcast_calls;
	unsigned int resume_check_calls;
	unsigned int resume_broadcast_calls;
	unsigned int switch_oneshot_calls;
	unsigned int offline_calls;
	unsigned int jiffies_lock_calls;
	unsigned int jiffies_unlock_calls;
	unsigned int seq_begin_calls;
	unsigned int seq_retry_calls;
	unsigned int seq_end_calls;
	unsigned int do_timer_calls;
	unsigned int wall_time_calls;
	unsigned int process_tick_calls;
	unsigned int profile_tick_calls;
	unsigned int oneshot_notify_calls;
	unsigned int sched_timer_dying_calls;
	unsigned int hrtimers_resume_calls;
	unsigned int module_get_calls;
	unsigned int module_put_calls;
	unsigned int irq_affinity_calls;
	unsigned int trace_freeze_calls;
	unsigned int lockdep_calls;
	unsigned int timekeeping_suspend_calls;
	unsigned int timekeeping_resume_calls;
	unsigned int sched_clock_suspend_calls;
	unsigned int sched_clock_resume_calls;
	unsigned int watchdog_calls;
	unsigned int system_state_calls;
};

void tick_device_state_test_set_context(
	struct tick_device_state_test_context *ctx);
void tick_device_state_test_clear_context(void);

#ifdef CONFIG_RUST_TICK_DEVICE_STATE
void rust_tick_device_state_test_reset(void);
void rust_tick_device_state_test_fail_next(unsigned int failure);
unsigned int rust_tick_device_state_test_failure_count(void);
unsigned int rust_tick_device_state_test_count(unsigned int entry,
					       unsigned int stage);
#endif

#endif /* CONFIG_TICK_DEVICE_STATE_KUNIT_TEST */

#endif /* _LINUX_TICK_DEVICE_STATE_RUST_H */
