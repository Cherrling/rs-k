/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_TIMEKEEPING_WRITE_STATE_RUST_H
#define _LINUX_TIMEKEEPING_WRITE_STATE_RUST_H

#include <linux/cache.h>
#include <linux/seqlock.h>
#include <linux/time.h>
#include <linux/timekeeper_internal.h>
#include <linux/types.h>

#define TK_CLEAR_NTP (1u << 0)
#define TK_CLOCK_WAS_SET (1u << 1)

#define TK_UPDATE_ALL (TK_CLEAR_NTP | TK_CLOCK_WAS_SET)

enum timekeeping_adv_mode {
	/* Update timekeeper when a tick has passed */
	TK_ADV_TICK,

	/* Update timekeeper on a direct frequency change */
	TK_ADV_FREQ
};

/*
 * The most important data for readout fits into a single 64 byte
 * cache line.
 */
struct tk_data {
	seqcount_raw_spinlock_t seq;
	struct timekeeper timekeeper;
	struct timekeeper shadow_timekeeper;
	raw_spinlock_t lock;
} ____cacheline_aligned;

int do_settimeofday64(const struct timespec64 *ts);
void timekeeping_warp_clock(void);
void timekeeping_inject_sleeptime64(const struct timespec64 *delta);

#ifdef CONFIG_RUST_TIMEKEEPING_WRITE_STATE

int __timekeeping_inject_offset(struct tk_data *tkd,
				const struct timespec64 *ts);
int timekeeping_inject_offset(const struct timespec64 *ts);
void __timekeeping_set_tai_offset(struct timekeeper *tk, s32 tai_offset);
void tk_set_xtime(struct timekeeper *tk, const struct timespec64 *ts);
void tk_xtime_add(struct timekeeper *tk, const struct timespec64 *ts);
void tk_set_wall_to_mono(struct timekeeper *tk, struct timespec64 wtm);
void tk_update_sleep_time(struct timekeeper *tk, ktime_t delta);
void timekeeping_restore_shadow(struct tk_data *tkd);
void timekeeping_update_from_shadow(struct tk_data *tkd, unsigned int action);
void timekeeping_forward_now(struct timekeeper *tk);
void __timekeeping_inject_sleeptime(struct timekeeper *tk,
				    const struct timespec64 *delta);

struct tk_data *rust_helper_timekeeping_write_core(void);
unsigned long rust_helper_timekeeping_write_lock(struct tk_data *tkd);
void rust_helper_timekeeping_write_unlock(struct tk_data *tkd,
					  unsigned long flags);
void rust_helper_timekeeping_write_lock_assert(struct tk_data *tkd);
void rust_helper_timekeeping_write_seq_begin(struct tk_data *tkd);
void rust_helper_timekeeping_write_seq_end(struct tk_data *tkd);
void rust_helper_timekeeping_write_copy_timekeeper(
	struct timekeeper *dst, const struct timekeeper *src);
u64 rust_helper_timekeeping_write_clock_read(const struct timekeeper *tk);
u64 rust_helper_timekeeping_write_clock_delta(u64 now,
					      const struct timekeeper *tk);
u64 rust_helper_timekeeping_write_get_ns(const struct tk_read_base *tkr);
void rust_helper_timekeeping_write_set_normalized_timespec(
	struct timespec64 *ts, time64_t sec, s64 nsec);
ktime_t rust_helper_timekeeping_write_timespec_to_ktime(struct timespec64 ts);
struct timespec64 rust_helper_timekeeping_write_ktime_to_timespec(ktime_t kt);
void rust_helper_timekeeping_write_ntp_clear(struct timekeeper *tk);
ktime_t rust_helper_timekeeping_write_next_leap(struct timekeeper *tk);
void rust_helper_timekeeping_write_update_ns_to_cyc(struct timekeeper *shadow,
						    struct timekeeper *live);
void rust_helper_timekeeping_write_update_vsyscall(struct timekeeper *tk);
void rust_helper_timekeeping_write_update_pvclock(struct timekeeper *tk,
						  bool was_set);
void rust_helper_timekeeping_write_update_fast_mono(const struct timekeeper *tk);
void rust_helper_timekeeping_write_update_fast_raw(const struct timekeeper *tk);
void rust_helper_timekeeping_write_update_aux(struct timekeeper *tk);
bool rust_helper_timekeeping_write_is_aux(const struct timekeeper *tk);
void rust_helper_timekeeping_write_clock_was_set_wall(void);
void rust_helper_timekeeping_write_clock_was_set_wall_boot(void);
void rust_helper_timekeeping_write_audit_offset(const struct timespec64 *delta);
void rust_helper_timekeeping_write_device_randomness(
	const struct timespec64 *ts);
void rust_helper_timekeeping_write_account_sleep_time(
	const struct timespec64 *delta);
void rust_helper_timekeeping_write_warn_invalid_sleep(bool invalid);
void rust_helper_timekeeping_write_warn_offs_real(bool mismatch);
void rust_helper_timekeeping_write_set_suspend_timing_needed(bool needed);
int rust_helper_timekeeping_write_tz_minuteswest(void);
void rust_helper_timekeeping_write_set_persistent_clock_local(bool local);

#endif /* CONFIG_RUST_TIMEKEEPING_WRITE_STATE */

#ifdef CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST

#define RUST_TIMEKEEPING_WRITE_STAGE_ENTRY 0
#define RUST_TIMEKEEPING_WRITE_STAGE_PROGRESS 1
#define RUST_TIMEKEEPING_WRITE_STAGE_ROLLBACK 2
#define RUST_TIMEKEEPING_WRITE_STAGE_COMPLETE 3
#define RUST_TIMEKEEPING_WRITE_STAGE_COMMIT 4
#define RUST_TIMEKEEPING_WRITE_STAGE_COUNT 5

#define RUST_TIMEKEEPING_WRITE_ENTRY_SETTIMEOFDAY 1
#define RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_OFFSET_INTERNAL 2
#define RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_OFFSET 3
#define RUST_TIMEKEEPING_WRITE_ENTRY_WARP_CLOCK 4
#define RUST_TIMEKEEPING_WRITE_ENTRY_SET_TAI_OFFSET 5
#define RUST_TIMEKEEPING_WRITE_ENTRY_SET_XTIME 6
#define RUST_TIMEKEEPING_WRITE_ENTRY_XTIME_ADD 7
#define RUST_TIMEKEEPING_WRITE_ENTRY_SET_WALL_TO_MONO 8
#define RUST_TIMEKEEPING_WRITE_ENTRY_UPDATE_SLEEP_TIME 9
#define RUST_TIMEKEEPING_WRITE_ENTRY_FORWARD_NOW 10
#define RUST_TIMEKEEPING_WRITE_ENTRY_RESTORE_SHADOW 11
#define RUST_TIMEKEEPING_WRITE_ENTRY_UPDATE_FROM_SHADOW 12
#define RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME_INTERNAL 13
#define RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME 14
#define RUST_TIMEKEEPING_WRITE_ENTRY_COUNT 14

#define RUST_TIMEKEEPING_WRITE_TRACE_LOCK_ACQUIRE 1
#define RUST_TIMEKEEPING_WRITE_TRACE_LOCK_RELEASE 2
#define RUST_TIMEKEEPING_WRITE_TRACE_FORWARD 3
#define RUST_TIMEKEEPING_WRITE_TRACE_VALIDATE 4
#define RUST_TIMEKEEPING_WRITE_TRACE_WALL_TO_MONO 5
#define RUST_TIMEKEEPING_WRITE_TRACE_SET_XTIME 6
#define RUST_TIMEKEEPING_WRITE_TRACE_SEQ_BEGIN 7
#define RUST_TIMEKEEPING_WRITE_TRACE_NTP_CLEAR 8
#define RUST_TIMEKEEPING_WRITE_TRACE_VSYSCALL 9
#define RUST_TIMEKEEPING_WRITE_TRACE_PVCLOCK 10
#define RUST_TIMEKEEPING_WRITE_TRACE_FAST_MONO 11
#define RUST_TIMEKEEPING_WRITE_TRACE_FAST_RAW 12
#define RUST_TIMEKEEPING_WRITE_TRACE_AUX 13
#define RUST_TIMEKEEPING_WRITE_TRACE_PUBLISH_XTIME 14
#define RUST_TIMEKEEPING_WRITE_TRACE_COPY_TIMEKEEPER 15
#define RUST_TIMEKEEPING_WRITE_TRACE_SEQ_END 16
#define RUST_TIMEKEEPING_WRITE_TRACE_CLOCK_WAS_SET 17
#define RUST_TIMEKEEPING_WRITE_TRACE_AUDIT 18
#define RUST_TIMEKEEPING_WRITE_TRACE_RANDOMNESS 19
#define RUST_TIMEKEEPING_WRITE_TRACE_SLEEP_ACCOUNT 20
#define RUST_TIMEKEEPING_WRITE_TRACE_INVALID_SLEEP 21
#define RUST_TIMEKEEPING_WRITE_TRACE_WARN_OFFS 22
#define RUST_TIMEKEEPING_WRITE_TRACE_ROLLBACK 23

void timekeeping_write_test_init(struct tk_data *tkd);
bool timekeeping_write_test_lock_is_locked(struct tk_data *tkd);
unsigned int timekeeping_write_test_seq_sequence(struct tk_data *tkd);

#ifdef CONFIG_RUST_TIMEKEEPING_WRITE_STATE

void rust_timekeeping_write_test_reset(void);
void rust_timekeeping_write_test_set_active(struct tk_data *tkd);
void rust_timekeeping_write_test_fail_next(u32 entry, u32 stage);
u32 rust_timekeeping_write_test_failure_count(void);
u32 rust_timekeeping_write_test_count(u32 entry, u32 stage);
void rust_timekeeping_write_test_set_tz(s32 minuteswest);
s32 rust_timekeeping_write_test_tz(void);
s32 rust_timekeeping_write_test_persistent_local(void);
void rust_timekeeping_write_test_set_suspend_timing_needed(bool needed);
bool rust_timekeeping_write_test_suspend_timing_needed(void);
bool rust_timekeeping_write_test_observe_all(void);
u32 rust_timekeeping_write_test_trace_count(void);
u32 rust_timekeeping_write_test_trace_at(u32 index);
u32 rust_timekeeping_write_test_critical_locked(void);
u32 rust_timekeeping_write_test_critical_seq(void);
u32 rust_timekeeping_write_test_wall_after_unlock(void);

#endif /* CONFIG_RUST_TIMEKEEPING_WRITE_STATE */
#endif /* CONFIG_TIMEKEEPING_WRITE_STATE_KUNIT_TEST */

#endif /* _LINUX_TIMEKEEPING_WRITE_STATE_RUST_H */
