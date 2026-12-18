/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_POSIX_TIMER_CLOCK_STATE_RUST_H
#define _LINUX_POSIX_TIMER_CLOCK_STATE_RUST_H

#include <linux/hrtimer.h>
#include <linux/posix-timers.h>
#include <linux/time.h>
#include <linux/types.h>

struct k_clock;
struct kernel_siginfo;
struct k_itimer;
struct sigqueue;

void posix_timer_set_common(struct k_itimer *timer,
			    struct itimerspec64 *new_setting);
void common_timer_get(struct k_itimer *timr, struct itimerspec64 *cur_setting);
int common_timer_set(struct k_itimer *timr, int flags,
		     struct itimerspec64 *new_setting,
		     struct itimerspec64 *old_setting);
int common_timer_del(struct k_itimer *timr);
void posix_timer_queue_signal(struct k_itimer *timr);

#ifdef CONFIG_RUST_POSIX_TIMER_CLOCK_STATE

const struct k_clock *clockid_to_kclock(const clockid_t id);
int common_timer_create(struct k_itimer *new_timer);
enum hrtimer_restart posix_timer_fn(struct hrtimer *timer);
bool __posixtimer_deliver_signal(struct kernel_siginfo *info,
				 struct k_itimer *timr);
bool posixtimer_deliver_signal(struct kernel_siginfo *info,
			       struct sigqueue *timer_sigq);
bool common_hrtimer_rearm(struct k_itimer *timr);
ktime_t common_hrtimer_remaining(struct k_itimer *timr, ktime_t now);
s64 common_hrtimer_forward(struct k_itimer *timr, ktime_t now);
bool common_hrtimer_arm(struct k_itimer *timr, ktime_t expires, bool absolute,
			bool sigev_none);
int common_hrtimer_try_to_cancel(struct k_itimer *timr);
void common_timer_wait_running(struct k_itimer *timr);
void timer_wait_running(struct k_itimer *timr);

u32 rust_helper_posix_timer_clock_count(void);
const struct k_clock *rust_helper_posix_timer_clock_table(u32 index);
const struct k_clock *rust_helper_posix_timer_clock_cpu(void);
const struct k_clock *rust_helper_posix_timer_clock_dynamic(void);
u32 rust_helper_posix_timer_clock_array_index(clockid_t id, u32 count);
const struct k_clock *rust_helper_posix_timer_clock_realtime(void);
const struct k_clock *rust_helper_posix_timer_clock_monotonic(void);
ktime_t rust_helper_posix_timer_clock_get_ktime(const struct k_clock *kc,
						clockid_t clock);
s64 rust_helper_posix_timer_clock_forward(const struct k_clock *kc,
					  struct k_itimer *timr, ktime_t now);
ktime_t rust_helper_posix_timer_clock_remaining(const struct k_clock *kc,
						struct k_itimer *timr,
						ktime_t now);
bool rust_helper_posix_timer_clock_rearm(const struct k_clock *kc,
					 struct k_itimer *timr);
int rust_helper_posix_timer_clock_try_to_cancel(const struct k_clock *kc,
						struct k_itimer *timr);
bool rust_helper_posix_timer_clock_arm(const struct k_clock *kc,
				       struct k_itimer *timr, ktime_t expires,
				       bool absolute, bool sigev_none);
void rust_helper_posix_timer_clock_wait_running(const struct k_clock *kc,
						struct k_itimer *timr);

void rust_helper_posix_timer_lock_assert(struct k_itimer *timr);
void rust_helper_posix_timer_lock(struct k_itimer *timr);
void rust_helper_posix_timer_unlock(struct k_itimer *timr);
unsigned long rust_helper_posix_timer_lock_irqsave(struct k_itimer *timr);
void rust_helper_posix_timer_unlock_irqrestore(struct k_itimer *timr,
					       unsigned long flags);
bool rust_helper_posix_timer_valid(struct k_itimer *timr);
struct hrtimer *rust_helper_posix_timer_to_hrtimer(struct k_itimer *timr);
struct k_itimer *rust_helper_posix_timer_from_hrtimer(struct hrtimer *timer);
void rust_helper_posix_timer_queue_signal(struct k_itimer *timr);
struct k_itimer *
rust_helper_posix_timer_from_sigqueue(struct sigqueue *timer_sigq);
void rust_helper_posix_timer_deliver_unlock(void);
void rust_helper_posix_timer_deliver_lock(void);
void rust_helper_posix_timer_putref(struct k_itimer *timr);

ktime_t rust_helper_posix_timer_timespec_to_ktime(const struct timespec64 *ts);
struct timespec64 rust_helper_posix_timer_ktime_to_timespec(ktime_t kt);
ktime_t rust_helper_posix_timer_timens_to_host(clockid_t clock,
					       ktime_t expires);
u64 rust_helper_posix_timer_hrtimer_remaining_adjust(bool is_rel);
void rust_helper_posix_timer_hrtimer_cancel_wait_running(struct hrtimer *timer);

void rust_helper_posix_timer_warn_invalid(void);
void rust_helper_posix_timer_warn_not_requeue(void);

#endif /* CONFIG_RUST_POSIX_TIMER_CLOCK_STATE */

#ifdef CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST

#define RUST_POSIX_TIMER_CLOCK_STAGE_ENTRY 0
#define RUST_POSIX_TIMER_CLOCK_STAGE_PROGRESS 1
#define RUST_POSIX_TIMER_CLOCK_STAGE_ROLLBACK 2
#define RUST_POSIX_TIMER_CLOCK_STAGE_COMPLETE 3
#define RUST_POSIX_TIMER_CLOCK_STAGE_COUNT 4

#define RUST_POSIX_TIMER_CLOCK_ENTRY_SELECT 1
#define RUST_POSIX_TIMER_CLOCK_ENTRY_CREATE 2
#define RUST_POSIX_TIMER_CLOCK_ENTRY_EXPIRE 3
#define RUST_POSIX_TIMER_CLOCK_ENTRY_QUEUE 4
#define RUST_POSIX_TIMER_CLOCK_ENTRY_DELIVER_INNER 5
#define RUST_POSIX_TIMER_CLOCK_ENTRY_DELIVER_OUTER 6
#define RUST_POSIX_TIMER_CLOCK_ENTRY_REARM 7
#define RUST_POSIX_TIMER_CLOCK_ENTRY_REMAINING 8
#define RUST_POSIX_TIMER_CLOCK_ENTRY_FORWARD 9
#define RUST_POSIX_TIMER_CLOCK_ENTRY_GET 10
#define RUST_POSIX_TIMER_CLOCK_ENTRY_ARM 11
#define RUST_POSIX_TIMER_CLOCK_ENTRY_TRY_CANCEL 12
#define RUST_POSIX_TIMER_CLOCK_ENTRY_WAIT_HRTIMER 13
#define RUST_POSIX_TIMER_CLOCK_ENTRY_WAIT_CLOCK 14
#define RUST_POSIX_TIMER_CLOCK_ENTRY_SET_COMMON 15
#define RUST_POSIX_TIMER_CLOCK_ENTRY_SET 16
#define RUST_POSIX_TIMER_CLOCK_ENTRY_DELETE 17
#define RUST_POSIX_TIMER_CLOCK_ENTRY_COUNT 17

#define RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_ACQUIRE 1
#define RUST_POSIX_TIMER_CLOCK_TRACE_LOCK_RELEASE 2
#define RUST_POSIX_TIMER_CLOCK_TRACE_SELECT 3
#define RUST_POSIX_TIMER_CLOCK_TRACE_CREATE 4
#define RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_CHECK 5
#define RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_STATUS 6
#define RUST_POSIX_TIMER_CLOCK_TRACE_QUEUE_SEND 7
#define RUST_POSIX_TIMER_CLOCK_TRACE_DELIVER_LOCK 8
#define RUST_POSIX_TIMER_CLOCK_TRACE_DELIVER_REARM 9
#define RUST_POSIX_TIMER_CLOCK_TRACE_DELIVER_PUBLISH 10
#define RUST_POSIX_TIMER_CLOCK_TRACE_RESTORE 11
#define RUST_POSIX_TIMER_CLOCK_TRACE_COMPLETE 12

#define RUST_POSIX_TIMER_CLOCK_TIMER_RETRY 1
#define RUST_POSIX_TIMER_CLOCK_DISARMED 0
#define RUST_POSIX_TIMER_CLOCK_ARMED 1
#define RUST_POSIX_TIMER_CLOCK_REQUEUE_PENDING 2

void posix_timer_clock_state_test_set_active_timer(struct k_itimer *timer);
bool posix_timer_clock_state_test_active_timer(struct k_itimer *timer);
bool posix_timer_clock_state_test_active_any(void);
void posix_timer_clock_state_test_init_timer(struct k_itimer *timer,
					     clockid_t clock, s64 interval,
					     int sigev_notify);
void posix_timer_clock_state_test_cleanup_timer(struct k_itimer *timer);
bool posix_timer_clock_state_test_lock_is_locked(struct k_itimer *timer);
void posix_timer_clock_state_test_set_valid(struct k_itimer *timer, bool valid);
const struct k_clock *posix_timer_clock_state_test_select(clockid_t clock);
const struct k_clock *posix_timer_clock_state_test_clock_cpu(void);
const struct k_clock *posix_timer_clock_state_test_clock_dynamic(void);
const struct k_clock *posix_timer_clock_state_test_clock_realtime(void);
const struct k_clock *posix_timer_clock_state_test_clock_monotonic(void);

#ifdef CONFIG_RUST_POSIX_TIMER_CLOCK_STATE

void rust_posix_timer_clock_state_test_reset(void);
void rust_posix_timer_clock_state_test_fail_next(u32 entry, u32 stage);
u32 rust_posix_timer_clock_state_test_failures(void);
u32 rust_posix_timer_clock_state_test_count(u32 entry, u32 stage);
bool rust_posix_timer_clock_state_test_state_clear(void);
bool rust_posix_timer_clock_state_test_observe_all(void);
u32 rust_posix_timer_clock_state_test_trace_count(void);
u32 rust_posix_timer_clock_state_test_trace_at(u32 index);
u32 rust_posix_timer_clock_state_test_critical_locked(void);

#endif /* CONFIG_RUST_POSIX_TIMER_CLOCK_STATE */
#endif /* CONFIG_POSIX_TIMER_CLOCK_STATE_KUNIT_TEST */

#endif /* _LINUX_POSIX_TIMER_CLOCK_STATE_RUST_H */
