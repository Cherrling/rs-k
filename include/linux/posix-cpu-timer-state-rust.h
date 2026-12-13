/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_POSIX_CPU_TIMER_STATE_RUST_H
#define _LINUX_POSIX_CPU_TIMER_STATE_RUST_H

#include <linux/ktime.h>
#include <linux/posix-timers.h>
#include <linux/sched.h>
#include <linux/time64.h>
#include <linux/types.h>

struct k_itimer;
struct pid;
struct posix_cputimer_base;
struct posix_cputimers;
struct task_struct;
struct timespec64;

#ifdef CONFIG_RUST_POSIX_CPU_TIMER_STATE

void posix_cputimers_group_init(struct posix_cputimers *pct, u64 cpu_limit);
int update_rlimit_cpu(struct task_struct *task, unsigned long rlim_new);
void thread_group_sample_cputime(struct task_struct *tsk, u64 *samples);

int posix_cpu_clock_getres(const clockid_t which_clock, struct timespec64 *tp);
int posix_cpu_clock_set(const clockid_t clock, const struct timespec64 *tp);
int posix_cpu_clock_get(const clockid_t clock, struct timespec64 *tp);

int posix_cpu_timer_create(struct k_itimer *new_timer);
int posix_cpu_timer_set(struct k_itimer *timer, int timer_flags,
			struct itimerspec64 *new, struct itimerspec64 *old);
void posix_cpu_timer_get(struct k_itimer *timer, struct itimerspec64 *itp);
int posix_cpu_timer_del(struct k_itimer *timer);
bool posix_cpu_timer_rearm(struct k_itimer *timer);

void posix_cpu_timers_exit(struct task_struct *tsk);
void posix_cpu_timers_exit_group(struct task_struct *tsk);
void clear_posix_cputimers_work(struct task_struct *task);
void __init posix_cputimers_init_work(void);
void set_process_cpu_timer(struct task_struct *tsk, unsigned int clkid,
			   u64 *newval, u64 *oldval);

void rust_helper_posix_cpu_cputimers_init(struct posix_cputimers *pct);
bool rust_helper_posix_cpu_validate_clock(const clockid_t clock, bool gettime);
struct task_struct *rust_helper_posix_cpu_task_rcu(const clockid_t clock,
						   bool gettime);
void rust_helper_posix_cpu_rcu_unlock(void);
ktime_t rust_helper_posix_cpu_timespec_to_ktime(const struct timespec64 *ts);
u64 rust_helper_posix_cpu_sample_task(const clockid_t clkid,
				      struct task_struct *task);
u64 rust_helper_posix_cpu_sample_group(const clockid_t clkid,
				       struct task_struct *task, bool start);
long rust_helper_posix_cpu_clock_resolution(void);
void rust_helper_posix_cpu_group_sample(struct task_struct *task, u64 *samples);
struct pid *rust_helper_posix_cpu_timer_pid(const clockid_t clock);
void rust_helper_posix_cpu_timer_prepare(struct k_itimer *timer,
					 struct pid *pid);
bool rust_helper_posix_cpu_lock_task_sighand(struct task_struct *task,
					     unsigned long *flags);
void rust_helper_posix_cpu_unlock_task_sighand(struct task_struct *task,
					       unsigned long flags);
struct task_struct *rust_helper_posix_cpu_lock_sighand(struct k_itimer *timer,
						       unsigned long *flags);
struct task_struct *
rust_helper_posix_cpu_timer_task_rcu(struct k_itimer *timer);
void rust_helper_posix_cpu_unlock_sighand(struct task_struct *task,
					  unsigned long flags);
bool rust_helper_posix_cpu_timer_enqueue(struct k_itimer *timer,
					 struct posix_cputimer_base *base);
bool rust_helper_posix_cpu_timer_dequeue(struct k_itimer *timer);
bool rust_helper_posix_cpu_timer_on_expiry(struct k_itimer *timer);
void rust_helper_posix_cpu_timer_set_common(struct k_itimer *timer,
					    struct itimerspec64 *new);
void rust_helper_posix_cpu_timer_queue_signal(struct k_itimer *timer);
void rust_helper_posix_cpu_timer_wake(struct k_itimer *timer);
void rust_helper_posix_cpu_tick_dep_set(struct task_struct *task, bool thread);
void rust_helper_posix_cpu_cleanup_timerqueue(struct posix_cputimers *pct,
					      unsigned int index);
void rust_helper_posix_cpu_clear_work_entry(struct task_struct *task);
void rust_helper_posix_cpu_init_work_mutex(struct task_struct *task);
struct task_struct *rust_helper_posix_cpu_current(void);

#ifdef CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST

#define RUST_POSIX_CPU_STAGE_CLOCK 0
#define RUST_POSIX_CPU_STAGE_CREATE 1
#define RUST_POSIX_CPU_STAGE_SET 2
#define RUST_POSIX_CPU_STAGE_GET 3
#define RUST_POSIX_CPU_STAGE_DEL 4
#define RUST_POSIX_CPU_STAGE_REARM 5
#define RUST_POSIX_CPU_STAGE_EXIT 6
#define RUST_POSIX_CPU_STAGE_WORK 7
#define RUST_POSIX_CPU_STAGE_PROCESS 8
#define RUST_POSIX_CPU_STAGE_COUNT 9

struct rust_posix_cpu_timer_value {
	u64 remaining;
	s64 overrun;
};

void rust_posix_cpu_timer_state_test_reset(void);
u32 rust_posix_cpu_timer_state_test_count(u32 stage);
u32 rust_posix_cpu_timer_state_test_failure_count(void);
void rust_posix_cpu_timer_state_test_fail_next(u32 stage);
struct rust_posix_cpu_timer_value
rust_posix_cpu_timer_state_test_bump(u64 expires, u64 interval, u64 now);
void rust_posix_cpu_timer_state_test_observe_all(void);

#endif /* CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST */
#endif /* CONFIG_RUST_POSIX_CPU_TIMER_STATE */

#ifdef CONFIG_POSIX_CPU_TIMER_STATE_KUNIT_TEST
int posix_cpu_timer_test_clock_getres(const clockid_t clock,
				      struct timespec64 *tp);
int posix_cpu_timer_test_clock_set(const clockid_t clock,
				   const struct timespec64 *tp);
int posix_cpu_timer_test_clock_get(const clockid_t clock,
				   struct timespec64 *tp);
int posix_cpu_timer_test_timer_create(struct k_itimer *timer);
int posix_cpu_timer_test_timer_set(struct k_itimer *timer, int flags,
				   struct itimerspec64 *new,
				   struct itimerspec64 *old);
void posix_cpu_timer_test_timer_get(struct k_itimer *timer,
				    struct itimerspec64 *value);
int posix_cpu_timer_test_timer_del(struct k_itimer *timer);
bool posix_cpu_timer_test_timer_rearm(struct k_itimer *timer);
#endif

#endif /* _LINUX_POSIX_CPU_TIMER_STATE_RUST_H */
