/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_ALARMTIMER_STATE_RUST_H
#define _LINUX_ALARMTIMER_STATE_RUST_H

#include <linux/alarmtimer.h>
#include <linux/ktime.h>
#include <linux/time64.h>
#include <linux/types.h>

struct alarm_base;
struct k_itimer;

#ifdef CONFIG_RUST_ALARMTIMER_STATE

void alarm_init(struct alarm *alarm, enum alarmtimer_type type,
		void (*function)(struct alarm *, ktime_t));
enum hrtimer_restart alarmtimer_fired(struct hrtimer *timer);
bool alarm_start_timer(struct alarm *alarm, ktime_t expires, bool relative);
int alarm_try_to_cancel(struct alarm *alarm);
int alarm_cancel(struct alarm *alarm);
u64 alarm_forward(struct alarm *alarm, ktime_t now, ktime_t interval);
u64 alarm_forward_now(struct alarm *alarm, ktime_t interval);
ktime_t alarm_expires_remaining(const struct alarm *alarm);

int alarm_clock_getres(const clockid_t which_clock, struct timespec64 *tp);
ktime_t alarm_clock_get_ktime(clockid_t which_clock);
int alarm_clock_timespec(clockid_t which_clock, struct timespec64 *tp);
int alarm_timer_create(struct k_itimer *new_timer);
bool alarm_timer_arm(struct k_itimer *timr, ktime_t expires, bool absolute,
		     bool sigev_none);

struct alarm_base *rust_helper_alarmtimer_base(enum alarmtimer_type type);
ktime_t rust_helper_alarmtimer_base_ktime(struct alarm_base *base);
void rust_helper_alarmtimer_base_timespec(struct alarm_base *base,
					  struct timespec64 *tp);
clockid_t rust_helper_alarmtimer_base_clockid(struct alarm_base *base);
void rust_helper_alarmtimer_lock(struct alarm_base *base, unsigned long *flags);
void rust_helper_alarmtimer_unlock(struct alarm_base *base,
				   unsigned long flags);
void rust_helper_alarmtimer_assert_locked(struct alarm_base *base);

struct hrtimer *rust_helper_alarmtimer_timer(struct alarm *alarm);
void rust_helper_alarmtimer_init_node(struct alarm *alarm);
struct timerqueue_head *rust_helper_alarmtimer_queue(struct alarm_base *base);
bool rust_helper_alarmtimer_queue_add(struct alarm_base *base,
				      struct alarm *alarm);
bool rust_helper_alarmtimer_queue_del(struct alarm_base *base,
				      struct alarm *alarm);

void *rust_helper_alarmtimer_data(struct alarm *alarm);
void rust_helper_alarmtimer_set_data(struct alarm *alarm, void *data);
enum alarmtimer_type rust_helper_alarmtimer_type(struct alarm *alarm);
void rust_helper_alarmtimer_set_type(struct alarm *alarm,
				     enum alarmtimer_type type);
void rust_helper_alarmtimer_set_function(struct alarm *alarm,
					 void (*function)(struct alarm *,
							  ktime_t));
int rust_helper_alarmtimer_state(struct alarm *alarm);
void rust_helper_alarmtimer_set_state(struct alarm *alarm, int state);
ktime_t rust_helper_alarmtimer_expires(struct alarm *alarm);
void rust_helper_alarmtimer_set_expires(struct alarm *alarm, ktime_t expires);
s64 rust_helper_alarmtimer_divns(ktime_t kt, s64 div);

struct alarm *rust_helper_alarmtimer_from_timer(struct hrtimer *timer);
void rust_helper_alarmtimer_call(struct alarm *alarm, ktime_t now);
void rust_helper_alarmtimer_trace_start(struct alarm *alarm, ktime_t now);
void rust_helper_alarmtimer_trace_fired(struct alarm *alarm, ktime_t now);
void rust_helper_alarmtimer_trace_cancel(struct alarm *alarm, ktime_t now);

bool rust_helper_alarmtimer_rtc_available(void);
struct alarm *rust_helper_alarmtimer_itimer_alarm(struct k_itimer *timr);
clockid_t rust_helper_alarmtimer_itimer_clock(struct k_itimer *timr);
struct k_itimer *rust_helper_alarmtimer_posix_timer(struct alarm *alarm);
void rust_helper_alarmtimer_queue_signal(struct k_itimer *timr);

#ifdef CONFIG_ALARMTIMER_STATE_KUNIT_TEST

#define RUST_ALARMTIMER_STAGE_INIT 0
#define RUST_ALARMTIMER_STAGE_START 1
#define RUST_ALARMTIMER_STAGE_CANCEL 2
#define RUST_ALARMTIMER_STAGE_FIRED 3
#define RUST_ALARMTIMER_STAGE_FORWARD 4
#define RUST_ALARMTIMER_STAGE_REMAIN 5
#define RUST_ALARMTIMER_STAGE_CLOCK 6
#define RUST_ALARMTIMER_STAGE_CREATE 7
#define RUST_ALARMTIMER_STAGE_ARM 8
#define RUST_ALARMTIMER_STAGE_COUNT 9

struct rust_alarmtimer_arm_result {
	ktime_t expires;
	bool starts;
};

void rust_alarmtimer_state_test_reset(void);
u32 rust_alarmtimer_state_test_count(u32 stage);
u32 rust_alarmtimer_state_test_failure_count(void);
void rust_alarmtimer_state_test_fail_next(u32 stage);
int rust_alarmtimer_state_test_clock_type(clockid_t clockid);
bool rust_alarmtimer_state_test_type_valid(int type);
struct rust_alarmtimer_arm_result
rust_alarmtimer_state_test_arm(ktime_t expires, bool absolute, bool sigev_none,
			       ktime_t now);
void rust_alarmtimer_state_test_observe_all(void);

#endif /* CONFIG_ALARMTIMER_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_ALARMTIMER_STATE */

#endif /* _LINUX_ALARMTIMER_STATE_RUST_H */
