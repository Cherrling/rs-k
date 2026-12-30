/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_NTP_FREQUENCY_STATE_RUST_H
#define _LINUX_NTP_FREQUENCY_STATE_RUST_H

#include <linux/audit.h>
#include <linux/hrtimer.h>
#include <linux/sched.h>
#include <linux/spinlock.h>
#include <linux/time64.h>
#include <linux/timex.h>
#include <linux/workqueue.h>

#if defined(CONFIG_RUST_NTP_FREQUENCY_STATE) || \
	defined(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST)
struct ntp_data {
	unsigned long tick_usec;
	u64 tick_length;
	int time_state;
	int time_status;
	s64 time_offset;
	s64 skew_delta;
	long time_constant;
	long time_maxerror;
	long time_esterror;
	s64 time_freq;
	time64_t time_reftime;
	long time_adjust;
	s64 time_adjust_frac;
	s64 ntp_tick_adj;
	s64 cs_tick_adj;
	time64_t ntp_next_leap_sec;
#ifdef CONFIG_NTP_PPS
	int pps_valid;
	long pps_tf[3];
	long pps_jitter;
	struct timespec64 pps_fbase;
	int pps_shift;
	int pps_intcnt;
	s64 pps_freq;
	long pps_stabil;
	long pps_calcnt;
	long pps_jitcnt;
	long pps_stbcnt;
	long pps_errcnt;
#endif
};
#endif

#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE

struct ntp_sync_state {
	struct hrtimer timer;
	struct work_struct work;
	unsigned long offset_nsec;
};

void ntp_init(void);
void ntp_clear(unsigned int tkid, s64 cs_tick_adj);
u64 ntp_tick_length(unsigned int tkid);
s64 ntp_get_skew_delta(unsigned int tkid);
s64 ntp_drain_skew(unsigned int tkid, s64 amount, unsigned int shift);
ktime_t ntp_get_next_leap(unsigned int tkid);
int second_overflow(unsigned int tkid, time64_t secs);
int ntp_adjtimex(unsigned int tkid, struct __kernel_timex *txc,
		 const struct timespec64 *ts, s32 *time_tai,
		 struct audit_ntp_data *ad);
void ntp_notify_cmos_timer(bool offset_set);
int ntp_tick_adj_setup(char *str);
void sync_hw_clock(struct work_struct *work);
enum hrtimer_restart sync_timer_callback(struct hrtimer *timer);

struct ntp_data *rust_helper_ntp_frequency_state_data(unsigned int tkid);
struct ntp_sync_state *rust_helper_ntp_frequency_state_sync(void);
void rust_helper_ntp_frequency_state_init_sync(void);
bool rust_helper_ntp_frequency_state_sync_is_queued(void);
void rust_helper_ntp_frequency_state_sync_cancel(void);
void rust_helper_ntp_frequency_state_sync_start(ktime_t expires);
bool rust_helper_ntp_frequency_state_queue_work(void);
long rust_helper_ntp_frequency_state_ntp_seconds(unsigned int tkid);
time64_t rust_helper_ntp_frequency_state_real_seconds(void);
void rust_helper_ntp_frequency_state_real_ts64(struct timespec64 *ts);
int rust_helper_ntp_frequency_state_persistent_update(struct timespec64 to_set);
int rust_helper_ntp_frequency_state_rtc_update(struct timespec64 *to_set,
					       unsigned long *offset_nsec);
bool rust_helper_ntp_frequency_state_persistent_is_local(void);
long rust_helper_ntp_frequency_state_timezone_seconds(void);
long rust_helper_ntp_frequency_state_tick_nsec(void);
void rust_helper_ntp_frequency_state_audit_old(struct audit_ntp_data *ad,
					       enum audit_ntp_type type,
					       long long value);
void rust_helper_ntp_frequency_state_audit_new(struct audit_ntp_data *ad,
					       enum audit_ntp_type type,
					       long long value);
int rust_helper_ntp_frequency_state_parse_s64(const char *str, int base,
					      s64 *res);
int rust_helper_ntp_frequency_state_core_status(void);
void rust_helper_ntp_frequency_state_log_leap_insert(void);
void rust_helper_ntp_frequency_state_log_leap_delete(void);

#endif /* CONFIG_RUST_NTP_FREQUENCY_STATE */

#ifdef CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST
void ntp_frequency_state_test_save_real(void);
void ntp_frequency_state_test_restore_real(void);
struct ntp_data *ntp_frequency_state_test_data(unsigned int tkid);
#ifndef CONFIG_RUST_NTP_FREQUENCY_STATE
int ntp_frequency_state_test_setup(char *str);
#endif
#endif

#if defined(CONFIG_NTP_FREQUENCY_STATE_KUNIT_TEST) && \
	defined(CONFIG_RUST_NTP_FREQUENCY_STATE)

struct ntp_frequency_state_test_context {
	struct ntp_data data;
	struct ntp_sync_state sync;
	struct timespec64 now;
	time64_t real_seconds;
	struct timespec64 persistent_to_set;
	struct timespec64 rtc_to_set;
	struct task_struct *owners[4];
	int persistent_result;
	int rtc_result;
	long timezone_seconds;
	long tick_nsec;
	unsigned int persistent_calls;
	unsigned int rtc_calls;
	unsigned long timer_expiry;
	unsigned int timer_queued;
	unsigned int timer_cancels;
	unsigned int timer_starts;
	unsigned int work_queues;
	bool sync_initialized;
	bool active;
	bool persistent_local;
	raw_spinlock_t lock;
};

bool ntp_frequency_state_test_active(void);
void ntp_frequency_state_test_attach(
	struct ntp_frequency_state_test_context *ctx);
void ntp_frequency_state_test_detach(
	struct ntp_frequency_state_test_context *ctx);
void ntp_frequency_state_test_add_owner(struct task_struct *task);
void ntp_frequency_state_test_clear_owner(struct task_struct *task);
void ntp_frequency_state_test_lock(struct ntp_frequency_state_test_context *ctx);
void ntp_frequency_state_test_unlock(
	struct ntp_frequency_state_test_context *ctx);
void ntp_frequency_state_test_run_sync_work(
	struct ntp_frequency_state_test_context *ctx);
enum hrtimer_restart ntp_frequency_state_test_run_sync_timer(
	struct ntp_frequency_state_test_context *ctx);

#define NTP_FREQUENCY_STATE_TEST_ENTRY_CLEAR 0
#define NTP_FREQUENCY_STATE_TEST_ENTRY_TICK_LENGTH 1
#define NTP_FREQUENCY_STATE_TEST_ENTRY_SKEW_DELTA 2
#define NTP_FREQUENCY_STATE_TEST_ENTRY_DRAIN_SKEW 3
#define NTP_FREQUENCY_STATE_TEST_ENTRY_NEXT_LEAP 4
#define NTP_FREQUENCY_STATE_TEST_ENTRY_SECOND_OVERFLOW 5
#define NTP_FREQUENCY_STATE_TEST_ENTRY_NOTIFY 6
#define NTP_FREQUENCY_STATE_TEST_ENTRY_ADJTIMEX 7
#define NTP_FREQUENCY_STATE_TEST_ENTRY_INIT 8
#define NTP_FREQUENCY_STATE_TEST_ENTRY_SETUP 9
#define NTP_FREQUENCY_STATE_TEST_ENTRY_SYNC_WORK 10
#define NTP_FREQUENCY_STATE_TEST_ENTRY_SYNC_TIMER 11
#define NTP_FREQUENCY_STATE_TEST_ENTRY_COUNT 12

#define NTP_FREQUENCY_STATE_TEST_STAGE_ENTRY 0
#define NTP_FREQUENCY_STATE_TEST_STAGE_PROGRESS 1
#define NTP_FREQUENCY_STATE_TEST_STAGE_ROLLBACK 2
#define NTP_FREQUENCY_STATE_TEST_STAGE_COMPLETE 3
#define NTP_FREQUENCY_STATE_TEST_STAGE_FAILURE_INJECTED 4
#define NTP_FREQUENCY_STATE_TEST_STAGE_COUNT 5

#define NTP_FREQUENCY_STATE_TEST_FAILURE_PARSE 0
#define NTP_FREQUENCY_STATE_TEST_FAILURE_PERSISTENT 1
#define NTP_FREQUENCY_STATE_TEST_FAILURE_RTC 2

void rust_ntp_frequency_state_test_reset(void);
void rust_ntp_frequency_state_test_fail_next(unsigned int failure);
unsigned int rust_ntp_frequency_state_test_failure_count(void);
unsigned int rust_ntp_frequency_state_test_count(unsigned int entry,
						 unsigned int stage);

#endif /* KUnit tests and native NTP frequency state */

#endif /* _LINUX_NTP_FREQUENCY_STATE_RUST_H */
