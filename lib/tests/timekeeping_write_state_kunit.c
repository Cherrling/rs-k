// SPDX-License-Identifier: GPL-2.0-only

#include <kunit/test.h>

#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/kthread.h>
#include <linux/sched.h>
#include <linux/timekeeping-write-state-rust.h>

#define TIMEKEEPING_WRITE_TEST_WORKERS 4
#define TIMEKEEPING_WRITE_TEST_ROUNDS 128

struct timekeeping_write_test_worker {
	struct completion started;
	struct completion done;
	struct completion *go;
	int ret;
};

struct timekeeping_write_test_workers {
	struct completion go;
	struct timekeeping_write_test_worker
		worker[TIMEKEEPING_WRITE_TEST_WORKERS];
	struct task_struct *task[TIMEKEEPING_WRITE_TEST_WORKERS];
};

#ifdef CONFIG_RUST_TIMEKEEPING_WRITE_STATE
static void timekeeping_write_test_clear_active(void *data)
{
	(void)data;
	rust_timekeeping_write_test_set_active(NULL);
}

static void timekeeping_write_test_activate(struct kunit *test,
					    struct tk_data *tkd)
{
	rust_timekeeping_write_test_reset();
	timekeeping_write_test_init(tkd);
	rust_timekeeping_write_test_set_active(tkd);
	KUNIT_EXPECT_EQ(test, 0,
			kunit_add_action_or_reset(
				test, timekeeping_write_test_clear_active,
				NULL));
}
#endif

#ifdef CONFIG_RUST_TIMEKEEPING_WRITE_STATE
static void timekeeping_write_test_expect_offsets(struct kunit *test,
						  const struct timekeeper *tk)
{
	struct timespec64 tmp;
	ktime_t offs_tai;

	set_normalized_timespec64(&tmp, -tk->wall_to_monotonic.tv_sec,
				  -tk->wall_to_monotonic.tv_nsec);
	KUNIT_EXPECT_EQ(test, timespec64_to_ktime(tmp), tk->offs_real);
	offs_tai = ktime_add(tk->offs_real, ktime_set(tk->tai_offset, 0));
	KUNIT_EXPECT_EQ(test, offs_tai, tk->offs_tai);
}

static int timekeeping_write_test_trace_find(u32 code)
{
	u32 count = rust_timekeeping_write_test_trace_count();
	u32 index;

	for (index = 0; index < count && index < 128; index++)
		if (rust_timekeeping_write_test_trace_at(index) == code)
			return index;
	return -1;
}

static void timekeeping_write_test_expect_order(struct kunit *test, u32 before,
						u32 after)
{
	int first = timekeeping_write_test_trace_find(before);
	int second = timekeeping_write_test_trace_find(after);

	KUNIT_EXPECT_GE(test, first, 0);
	KUNIT_EXPECT_GE(test, second, 0);
	KUNIT_EXPECT_LT(test, first, second);
}

static void
timekeeping_write_test_timespec_from_xtime(struct timespec64 *ts,
					   const struct timekeeper *tk)
{
	ts->tv_sec = tk->xtime_sec;
	ts->tv_nsec = tk->tkr_mono.xtime_nsec >> tk->tkr_mono.shift;
}
#endif

static void timekeeping_write_state_test_validation(struct kunit *test)
{
	struct timespec64 ts;
	ktime_t before, after;

	ts.tv_sec = -1;
	ts.tv_nsec = 0;
	KUNIT_EXPECT_EQ(test, -EINVAL, do_settimeofday64(&ts));

	ts.tv_sec = 1;
	ts.tv_nsec = -1;
	KUNIT_EXPECT_EQ(test, -EINVAL, do_settimeofday64(&ts));

	ts.tv_sec = 1;
	ts.tv_nsec = NSEC_PER_SEC;
	KUNIT_EXPECT_EQ(test, -EINVAL, do_settimeofday64(&ts));

	ts.tv_sec = TIME_SETTOD_SEC_MAX;
	ts.tv_nsec = 0;
	KUNIT_EXPECT_EQ(test, -EINVAL, do_settimeofday64(&ts));

	before = ktime_get();
	ts = (struct timespec64){
		.tv_sec = 0,
		.tv_nsec = 0,
	};
	KUNIT_EXPECT_EQ(test, -EINVAL, do_settimeofday64(&ts));
	after = ktime_get();
	KUNIT_EXPECT_GE(test, after, before);
}

static void timekeeping_write_state_test_settime_roundtrip(struct kunit *test)
{
	struct timespec64 real_before, real_after;
	ktime_t mono_before, mono_after;

	mono_before = ktime_get();
	ktime_get_real_ts64(&real_before);
	real_before.tv_sec++;
	KUNIT_EXPECT_EQ(test, 0, do_settimeofday64(&real_before));
	mono_after = ktime_get();
	ktime_get_real_ts64(&real_after);

	KUNIT_EXPECT_GE(test, mono_after, mono_before);
	KUNIT_EXPECT_LE(test, real_after.tv_sec, real_before.tv_sec + 1);
	KUNIT_EXPECT_GE(test, real_after.tv_sec, real_before.tv_sec - 1);
}

#ifdef CONFIG_RUST_TIMEKEEPING_WRITE_STATE
static void timekeeping_write_state_test_native_settimeofday(struct kunit *test)
{
	struct tk_data *tkd;
	struct timekeeper live_before;
	struct timespec64 ts;
	u32 sequence;

	tkd = kunit_kzalloc(test, sizeof(*tkd), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tkd);
	timekeeping_write_test_activate(test, tkd);
	live_before = tkd->timekeeper;

	ts.tv_sec = 0;
	ts.tv_nsec = 0;
	KUNIT_EXPECT_EQ(test, -EINVAL, do_settimeofday64(&ts));
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, &live_before,
			       sizeof(live_before)));
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->shadow_timekeeper, &tkd->timekeeper,
			       sizeof(tkd->timekeeper)));
	KUNIT_EXPECT_GE(test,
			rust_timekeeping_write_test_count(
				RUST_TIMEKEEPING_WRITE_ENTRY_SETTIMEOFDAY,
				RUST_TIMEKEEPING_WRITE_STAGE_ROLLBACK),
			1);
	KUNIT_EXPECT_LT(test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_CLOCK_WAS_SET),
			0);

	timekeeping_write_test_activate(test, tkd);
	ts.tv_sec = tkd->timekeeper.xtime_sec + 1;
	ts.tv_nsec = 0;
	live_before = tkd->timekeeper;

	KUNIT_EXPECT_EQ(test, 0, do_settimeofday64(&ts));
	KUNIT_EXPECT_EQ(test, tkd->timekeeper.xtime_sec, ts.tv_sec);
	KUNIT_EXPECT_EQ(test, 0, tkd->timekeeper.tkr_mono.xtime_nsec);
	KUNIT_EXPECT_EQ(test, 0, tkd->timekeeper.coarse_nsec);
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, &tkd->shadow_timekeeper,
			       sizeof(tkd->timekeeper)));
	KUNIT_EXPECT_EQ(test, live_before.clock_was_set_seq + 1,
			tkd->timekeeper.clock_was_set_seq);
	timekeeping_write_test_expect_offsets(test, &tkd->timekeeper);
	KUNIT_EXPECT_FALSE(test, timekeeping_write_test_lock_is_locked(tkd));
	sequence = timekeeping_write_test_seq_sequence(tkd);
	KUNIT_EXPECT_EQ(test, 0, sequence & 1);
	KUNIT_EXPECT_GE(test, rust_timekeeping_write_test_critical_locked(), 1);
	KUNIT_EXPECT_GE(test, rust_timekeeping_write_test_critical_seq(), 1);
	KUNIT_EXPECT_EQ(test, rust_timekeeping_write_test_wall_after_unlock(),
			1);

	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_LOCK_ACQUIRE,
		RUST_TIMEKEEPING_WRITE_TRACE_FORWARD);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_FORWARD,
		RUST_TIMEKEEPING_WRITE_TRACE_VALIDATE);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_VALIDATE,
		RUST_TIMEKEEPING_WRITE_TRACE_WALL_TO_MONO);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_WALL_TO_MONO,
		RUST_TIMEKEEPING_WRITE_TRACE_SET_XTIME);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_SET_XTIME,
		RUST_TIMEKEEPING_WRITE_TRACE_SEQ_BEGIN);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_SEQ_BEGIN,
		RUST_TIMEKEEPING_WRITE_TRACE_NTP_CLEAR);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_NTP_CLEAR,
		RUST_TIMEKEEPING_WRITE_TRACE_VSYSCALL);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_VSYSCALL,
		RUST_TIMEKEEPING_WRITE_TRACE_PVCLOCK);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_PVCLOCK,
		RUST_TIMEKEEPING_WRITE_TRACE_FAST_MONO);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_FAST_MONO,
		RUST_TIMEKEEPING_WRITE_TRACE_FAST_RAW);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_FAST_RAW,
		RUST_TIMEKEEPING_WRITE_TRACE_PUBLISH_XTIME);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_PUBLISH_XTIME,
		RUST_TIMEKEEPING_WRITE_TRACE_COPY_TIMEKEEPER);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_COPY_TIMEKEEPER,
		RUST_TIMEKEEPING_WRITE_TRACE_SEQ_END);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_SEQ_END,
		RUST_TIMEKEEPING_WRITE_TRACE_LOCK_RELEASE);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_LOCK_RELEASE,
		RUST_TIMEKEEPING_WRITE_TRACE_CLOCK_WAS_SET);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_CLOCK_WAS_SET,
		RUST_TIMEKEEPING_WRITE_TRACE_AUDIT);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_AUDIT,
		RUST_TIMEKEEPING_WRITE_TRACE_RANDOMNESS);
}

static void
timekeeping_write_state_test_native_state_primitives(struct kunit *test)
{
	struct tk_data *tkd;
	struct timekeeper *tk;
	struct timespec64 ts, wtm, boot_ts;
	unsigned long flags;

	tkd = kunit_kzalloc(test, sizeof(*tkd), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tkd);
	timekeeping_write_test_activate(test, tkd);
	tk = &tkd->shadow_timekeeper;
	tk->tkr_mono.shift = 10;
	ts.tv_sec = 123;
	ts.tv_nsec = 500000000;
	tk_set_xtime(tk, &ts);
	KUNIT_EXPECT_EQ(test, 123, tk->xtime_sec);
	KUNIT_EXPECT_EQ(test, 500000000ULL << 10, tk->tkr_mono.xtime_nsec);
	KUNIT_EXPECT_EQ(test, 500000000, tk->coarse_nsec);

	timekeeping_write_test_activate(test, tkd);
	tk = &tkd->shadow_timekeeper;
	tk->tkr_mono.shift = 10;
	tk->tkr_raw.shift = 10;
	tk->xtime_sec = 10;
	tk->tkr_mono.xtime_nsec = 900000000ULL << 10;
	tk->raw_sec = 5;
	tk->tkr_raw.xtime_nsec = 1500000000ULL << 10;
	ts.tv_sec = 1;
	ts.tv_nsec = 200000000;
	tk_xtime_add(tk, &ts);
	KUNIT_EXPECT_EQ(test, 12, tk->xtime_sec);
	KUNIT_EXPECT_EQ(test, 100000000ULL << 10, tk->tkr_mono.xtime_nsec);
	KUNIT_EXPECT_EQ(test, 6, tk->raw_sec);
	KUNIT_EXPECT_EQ(test, 500000000ULL << 10, tk->tkr_raw.xtime_nsec);
	KUNIT_EXPECT_EQ(test, 100000000, tk->coarse_nsec);

	timekeeping_write_test_activate(test, tkd);
	tk = &tkd->shadow_timekeeper;
	wtm.tv_sec = -200;
	wtm.tv_nsec = 250000000;
	tk_set_wall_to_mono(tk, wtm);
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&wtm, &tk->wall_to_monotonic, sizeof(wtm)));
	timekeeping_write_test_expect_offsets(test, tk);
	KUNIT_EXPECT_LT(test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_WARN_OFFS),
			0);
	tk->offs_real++;
	tk_set_wall_to_mono(tk, wtm);
	KUNIT_EXPECT_GE(test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_WARN_OFFS),
			0);
	timekeeping_write_test_expect_offsets(test, tk);

	timekeeping_write_test_activate(test, tkd);
	tk = &tkd->shadow_timekeeper;
	tk->offs_boot = 0;
	tk_update_sleep_time(tk, 2500000000LL);
	KUNIT_EXPECT_EQ(test, 2500000000LL, tk->offs_boot);
	boot_ts = ktime_to_timespec64(tk->offs_boot);
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&boot_ts, &tk->monotonic_to_boot,
			       sizeof(boot_ts)));

	timekeeping_write_test_activate(test, tkd);
	tk = &tkd->shadow_timekeeper;
	tk->offs_real = 123000000000LL;
	__timekeeping_set_tai_offset(tk, 37);
	KUNIT_EXPECT_EQ(test, 37, tk->tai_offset);
	KUNIT_EXPECT_EQ(test, 160000000000LL, tk->offs_tai);

	timekeeping_write_test_activate(test, tkd);
	tk = &tkd->shadow_timekeeper;
	tk->xtime_sec++;
	raw_spin_lock_irqsave(&tkd->lock, flags);
	timekeeping_restore_shadow(tkd);
	raw_spin_unlock_irqrestore(&tkd->lock, flags);
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, &tkd->shadow_timekeeper,
			       sizeof(tkd->timekeeper)));
}

static void
timekeeping_write_state_test_native_forward_update(struct kunit *test)
{
	struct tk_data *tkd;
	struct timekeeper *shadow;
	struct timespec64 wall;
	unsigned long flags;
	u64 now, old_cycle, mask, max_delta;
	u64 expected_base, expected_base_real, expected_raw_base;
	ktime_t leap, expected_leap;
	u32 sequence_before, sequence_after;

	tkd = kunit_kzalloc(test, sizeof(*tkd), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tkd);
	timekeeping_write_test_activate(test, tkd);
	shadow = &tkd->shadow_timekeeper;
	now = rust_helper_timekeeping_write_clock_read(shadow);
	mask = shadow->tkr_mono.mask;
	old_cycle = (now - 100) & mask;
	shadow->tkr_mono.cycle_last = old_cycle;
	shadow->tkr_raw.cycle_last = old_cycle;

	raw_spin_lock_irqsave(&tkd->lock, flags);
	timekeeping_forward_now(shadow);
	raw_spin_unlock_irqrestore(&tkd->lock, flags);

	max_delta = shadow->tkr_mono.clock->max_raw_delta;
	KUNIT_EXPECT_GT(test, (shadow->tkr_mono.cycle_last - old_cycle) & mask,
			0);
	KUNIT_EXPECT_LE(test, (shadow->tkr_mono.cycle_last - old_cycle) & mask,
			max_delta);
	KUNIT_EXPECT_EQ(test, shadow->tkr_mono.cycle_last,
			shadow->tkr_raw.cycle_last);
	KUNIT_EXPECT_LT(test, shadow->tkr_mono.xtime_nsec,
			(u64)NSEC_PER_SEC << shadow->tkr_mono.shift);
	KUNIT_EXPECT_LT(test, shadow->tkr_raw.xtime_nsec,
			(u64)NSEC_PER_SEC << shadow->tkr_raw.shift);
	KUNIT_EXPECT_EQ(test,
			shadow->tkr_mono.xtime_nsec >> shadow->tkr_mono.shift,
			shadow->coarse_nsec);

	timekeeping_write_test_activate(test, tkd);
	shadow = &tkd->shadow_timekeeper;
	shadow->id = TIMEKEEPER_CORE;
	shadow->xtime_sec = 1234;
	shadow->tkr_mono.xtime_nsec = 250000000ULL << shadow->tkr_mono.shift;
	shadow->raw_sec = 20;
	shadow->tkr_raw.xtime_nsec = 0;
	wall.tv_sec = -1000;
	wall.tv_nsec = 800000000;
	shadow->wall_to_monotonic = wall;
	set_normalized_timespec64(&wall, 1000, -800000000);
	shadow->offs_real = timespec64_to_ktime(wall);
	shadow->offs_tai =
		ktime_add(shadow->offs_real, ktime_set(shadow->tai_offset, 0));
	shadow->ntp_error = 77;
	shadow->clock_was_set_seq = 7;
	leap = rust_helper_timekeeping_write_next_leap(shadow);
	expected_leap = leap == KTIME_MAX ? leap : leap - shadow->offs_real;
	expected_base = 234ULL * NSEC_PER_SEC + 800000000ULL;
	expected_base_real = expected_base + shadow->offs_real;
	expected_raw_base = 20ULL * NSEC_PER_SEC;

	raw_spin_lock_irqsave(&tkd->lock, flags);
	sequence_before = timekeeping_write_test_seq_sequence(tkd);
	timekeeping_update_from_shadow(tkd, TK_UPDATE_ALL);
	sequence_after = timekeeping_write_test_seq_sequence(tkd);
	raw_spin_unlock_irqrestore(&tkd->lock, flags);

	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, shadow, sizeof(*shadow)));
	KUNIT_EXPECT_EQ(test, 1234, tkd->timekeeper.xtime_sec);
	KUNIT_EXPECT_EQ(test, 0, tkd->timekeeper.ntp_error);
	KUNIT_EXPECT_EQ(test, (ktime_t)expected_base,
			tkd->timekeeper.tkr_mono.base);
	KUNIT_EXPECT_EQ(test, expected_base_real,
			tkd->timekeeper.tkr_mono.base_real);
	KUNIT_EXPECT_EQ(test, (ktime_t)expected_raw_base,
			tkd->timekeeper.tkr_raw.base);
	KUNIT_EXPECT_EQ(test, 235, tkd->timekeeper.ktime_sec);
	KUNIT_EXPECT_EQ(test, 8, tkd->timekeeper.clock_was_set_seq);
	KUNIT_EXPECT_EQ(test, expected_leap, tkd->timekeeper.next_leap_ktime);
	KUNIT_EXPECT_EQ(test, sequence_before + 2, sequence_after);
	KUNIT_EXPECT_EQ(test, 0, sequence_after & 1);
	KUNIT_EXPECT_GE(test, rust_timekeeping_write_test_critical_locked(), 1);
	KUNIT_EXPECT_GE(test, rust_timekeeping_write_test_critical_seq(), 1);

	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_SEQ_BEGIN,
		RUST_TIMEKEEPING_WRITE_TRACE_NTP_CLEAR);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_NTP_CLEAR,
		RUST_TIMEKEEPING_WRITE_TRACE_VSYSCALL);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_VSYSCALL,
		RUST_TIMEKEEPING_WRITE_TRACE_PVCLOCK);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_PVCLOCK,
		RUST_TIMEKEEPING_WRITE_TRACE_FAST_MONO);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_FAST_MONO,
		RUST_TIMEKEEPING_WRITE_TRACE_FAST_RAW);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_FAST_RAW,
		RUST_TIMEKEEPING_WRITE_TRACE_PUBLISH_XTIME);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_PUBLISH_XTIME,
		RUST_TIMEKEEPING_WRITE_TRACE_COPY_TIMEKEEPER);
	timekeeping_write_test_expect_order(
		test, RUST_TIMEKEEPING_WRITE_TRACE_COPY_TIMEKEEPER,
		RUST_TIMEKEEPING_WRITE_TRACE_SEQ_END);
}

static u64 timekeeping_write_test_xtime_ns(const struct timekeeper *tk)
{
	struct timespec64 ts;

	timekeeping_write_test_timespec_from_xtime(&ts, tk);
	return timespec64_to_ns(&ts);
}

static noinline void timekeeping_write_test_invalid_offsets(struct kunit *test,
							    struct tk_data *tkd)
{
	struct timespec64 ts;

	timekeeping_write_test_activate(test, tkd);
	ts.tv_sec = 0;
	ts.tv_nsec = NSEC_PER_SEC;
	KUNIT_EXPECT_EQ(test, -EINVAL, timekeeping_inject_offset(&ts));
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, &tkd->shadow_timekeeper,
			       sizeof(tkd->timekeeper)));

	timekeeping_write_test_activate(test, tkd);
	ts.tv_sec = -(s64)tkd->timekeeper.xtime_sec - 10;
	ts.tv_nsec = 0;
	KUNIT_EXPECT_EQ(test, -EINVAL, timekeeping_inject_offset(&ts));
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, &tkd->shadow_timekeeper,
			       sizeof(tkd->timekeeper)));
	KUNIT_EXPECT_GE(test,
			rust_timekeeping_write_test_count(
				RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_OFFSET,
				RUST_TIMEKEEPING_WRITE_STAGE_ROLLBACK),
			1);
}

static noinline void timekeeping_write_test_valid_offset(struct kunit *test,
							 struct tk_data *tkd)
{
	struct timespec64 ts;
	u64 old_ns, new_ns;

	timekeeping_write_test_activate(test, tkd);
	old_ns = timekeeping_write_test_xtime_ns(&tkd->timekeeper);
	ts.tv_sec = 100;
	ts.tv_nsec = 0;
	KUNIT_EXPECT_EQ(test, 0, timekeeping_inject_offset(&ts));
	new_ns = timekeeping_write_test_xtime_ns(&tkd->timekeeper);
	KUNIT_EXPECT_GE(test, new_ns - old_ns, 100 * NSEC_PER_SEC);
	KUNIT_EXPECT_LT(test, new_ns - old_ns, 110 * NSEC_PER_SEC);
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, &tkd->shadow_timekeeper,
			       sizeof(tkd->timekeeper)));
	timekeeping_write_test_expect_offsets(test, &tkd->timekeeper);
	KUNIT_EXPECT_EQ(test, rust_timekeeping_write_test_wall_after_unlock(),
			1);
	KUNIT_EXPECT_GE(test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_CLOCK_WAS_SET),
			0);
}

static noinline void timekeeping_write_test_sleep_injection(struct kunit *test,
							    struct tk_data *tkd)
{
	struct timespec64 delta;
	struct timekeeper *tk;
	ktime_t old_offs_boot;
	u64 old_ns, new_ns;

	timekeeping_write_test_activate(test, tkd);
	rust_timekeeping_write_test_set_suspend_timing_needed(true);
	tk = &tkd->timekeeper;
	old_ns = timekeeping_write_test_xtime_ns(tk);
	old_offs_boot = tk->offs_boot;
	delta.tv_sec = 2;
	delta.tv_nsec = 0;
	timekeeping_inject_sleeptime64(&delta);
	new_ns = timekeeping_write_test_xtime_ns(&tkd->timekeeper);
	KUNIT_EXPECT_GE(test, new_ns - old_ns, 2 * NSEC_PER_SEC);
	KUNIT_EXPECT_LT(test, new_ns - old_ns, 12 * NSEC_PER_SEC);
	KUNIT_EXPECT_EQ(test, old_offs_boot + 2 * NSEC_PER_SEC,
			tkd->timekeeper.offs_boot);
	KUNIT_EXPECT_FALSE(test,
			   rust_timekeeping_write_test_suspend_timing_needed());
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd->timekeeper, &tkd->shadow_timekeeper,
			       sizeof(tkd->timekeeper)));
	timekeeping_write_test_expect_offsets(test, &tkd->timekeeper);
	KUNIT_EXPECT_EQ(test, rust_timekeeping_write_test_wall_after_unlock(),
			1);
	KUNIT_EXPECT_GE(test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_SLEEP_ACCOUNT),
			0);
}

static noinline void timekeeping_write_test_warp(struct kunit *test,
						 struct tk_data *tkd)
{
	u64 old_ns, new_ns;

	timekeeping_write_test_activate(test, tkd);
	rust_timekeeping_write_test_set_tz(60);
	old_ns = timekeeping_write_test_xtime_ns(&tkd->timekeeper);
	timekeeping_warp_clock();
	new_ns = timekeeping_write_test_xtime_ns(&tkd->timekeeper);
	KUNIT_EXPECT_EQ(test, rust_timekeeping_write_test_persistent_local(),
			1);
	KUNIT_EXPECT_EQ(test, rust_timekeeping_write_test_tz(), 60);
	KUNIT_EXPECT_GE(test, new_ns - old_ns, 3600 * NSEC_PER_SEC);
	KUNIT_EXPECT_LT(test, new_ns - old_ns, 3610 * NSEC_PER_SEC);
	timekeeping_write_test_expect_offsets(test, &tkd->timekeeper);
	KUNIT_EXPECT_EQ(test, rust_timekeeping_write_test_wall_after_unlock(),
			1);
}

static void
timekeeping_write_state_test_native_offset_sleep_warp(struct kunit *test)
{
	struct tk_data *tkd;

	tkd = kunit_kzalloc(test, sizeof(*tkd), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, tkd);
	timekeeping_write_test_invalid_offsets(test, tkd);
	timekeeping_write_test_valid_offset(test, tkd);
	timekeeping_write_test_sleep_injection(test, tkd);
	timekeeping_write_test_warp(test, tkd);
}

static int timekeeping_write_state_test_invoke(struct tk_data *tkd, u32 entry)
{
	struct timekeeper *shadow = &tkd->shadow_timekeeper;
	struct timespec64 ts = { 0 }, one = { .tv_sec = 1 };
	unsigned long flags;
	int ret = 0;

	switch (entry) {
	case RUST_TIMEKEEPING_WRITE_ENTRY_SETTIMEOFDAY:
		ts.tv_sec = tkd->timekeeper.xtime_sec + 1;
		ret = do_settimeofday64(&ts);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_OFFSET_INTERNAL:
		raw_spin_lock_irqsave(&tkd->lock, flags);
		ret = __timekeeping_inject_offset(tkd, &ts);
		raw_spin_unlock_irqrestore(&tkd->lock, flags);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_OFFSET:
		ret = timekeeping_inject_offset(&ts);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_WARP_CLOCK:
		timekeeping_warp_clock();
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_SET_TAI_OFFSET:
		__timekeeping_set_tai_offset(shadow, shadow->tai_offset);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_SET_XTIME:
		timekeeping_write_test_timespec_from_xtime(&ts, shadow);
		tk_set_xtime(shadow, &ts);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_XTIME_ADD:
		tk_xtime_add(shadow, &ts);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_SET_WALL_TO_MONO:
		tk_set_wall_to_mono(shadow, shadow->wall_to_monotonic);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_UPDATE_SLEEP_TIME:
		tk_update_sleep_time(shadow, 0);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_FORWARD_NOW:
		raw_spin_lock_irqsave(&tkd->lock, flags);
		timekeeping_forward_now(shadow);
		raw_spin_unlock_irqrestore(&tkd->lock, flags);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_RESTORE_SHADOW:
		raw_spin_lock_irqsave(&tkd->lock, flags);
		timekeeping_restore_shadow(tkd);
		raw_spin_unlock_irqrestore(&tkd->lock, flags);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_UPDATE_FROM_SHADOW:
		raw_spin_lock_irqsave(&tkd->lock, flags);
		timekeeping_update_from_shadow(tkd, TK_UPDATE_ALL);
		raw_spin_unlock_irqrestore(&tkd->lock, flags);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME_INTERNAL:
		raw_spin_lock_irqsave(&tkd->lock, flags);
		__timekeeping_inject_sleeptime(shadow, &one);
		raw_spin_unlock_irqrestore(&tkd->lock, flags);
		break;
	case RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME:
		timekeeping_inject_sleeptime64(&one);
		break;
	default:
		break;
	}

	return ret;
}

static void timekeeping_write_state_test_native_failures(struct kunit *test)
{
	struct tk_data tkd;
	struct timekeeper before;
	u32 stage;
	u32 entry;

	for (stage = RUST_TIMEKEEPING_WRITE_STAGE_ENTRY;
	     stage <= RUST_TIMEKEEPING_WRITE_STAGE_PROGRESS; stage++) {
		for (entry = 1; entry <= RUST_TIMEKEEPING_WRITE_ENTRY_COUNT;
		     entry++) {
			timekeeping_write_test_activate(test, &tkd);
			before = tkd.timekeeper;
			if (entry == RUST_TIMEKEEPING_WRITE_ENTRY_WARP_CLOCK)
				rust_timekeeping_write_test_set_tz(60);
			if (entry ==
			    RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME)
				rust_timekeeping_write_test_set_suspend_timing_needed(
					true);

			rust_timekeeping_write_test_fail_next(entry, stage);
			timekeeping_write_state_test_invoke(&tkd, entry);
			KUNIT_EXPECT_EQ(
				test, 1,
				rust_timekeeping_write_test_failure_count());
			KUNIT_EXPECT_EQ(test, 1,
					rust_timekeeping_write_test_count(
						entry, stage));
			KUNIT_EXPECT_EQ(
				test, 1,
				rust_timekeeping_write_test_count(
					entry,
					RUST_TIMEKEEPING_WRITE_STAGE_ROLLBACK));
			KUNIT_EXPECT_EQ(
				test, 0,
				rust_timekeeping_write_test_count(
					entry,
					RUST_TIMEKEEPING_WRITE_STAGE_COMPLETE));
			KUNIT_EXPECT_EQ(test, 0,
					memcmp(&tkd.timekeeper, &before,
					       sizeof(before)));
			KUNIT_EXPECT_EQ(test, 0,
					memcmp(&tkd.timekeeper,
					       &tkd.shadow_timekeeper,
					       sizeof(tkd.timekeeper)));
			if (entry ==
			    RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME)
				KUNIT_EXPECT_TRUE(
					test,
					rust_timekeeping_write_test_suspend_timing_needed());
		}
	}
}

static void
timekeeping_write_state_test_native_commit_rollbacks(struct kunit *test)
{
	struct tk_data tkd;
	struct timekeeper before;
	u32 entry;

	for (entry = 1; entry <= RUST_TIMEKEEPING_WRITE_ENTRY_COUNT; entry++) {
		timekeeping_write_test_activate(test, &tkd);
		before = tkd.timekeeper;
		if (entry == RUST_TIMEKEEPING_WRITE_ENTRY_WARP_CLOCK)
			rust_timekeeping_write_test_set_tz(60);
		if (entry == RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME)
			rust_timekeeping_write_test_set_suspend_timing_needed(
				true);

		rust_timekeeping_write_test_fail_next(
			entry, RUST_TIMEKEEPING_WRITE_STAGE_COMMIT);
		timekeeping_write_state_test_invoke(&tkd, entry);

		KUNIT_EXPECT_EQ(test, 1,
				rust_timekeeping_write_test_failure_count());
		KUNIT_EXPECT_EQ(test, 1,
				rust_timekeeping_write_test_count(
					entry,
					RUST_TIMEKEEPING_WRITE_STAGE_COMMIT));
		KUNIT_EXPECT_EQ(test, 1,
				rust_timekeeping_write_test_count(
					entry,
					RUST_TIMEKEEPING_WRITE_STAGE_ROLLBACK));
		KUNIT_EXPECT_EQ(test, 0,
				rust_timekeeping_write_test_count(
					entry,
					RUST_TIMEKEEPING_WRITE_STAGE_COMPLETE));
		KUNIT_EXPECT_EQ(test, 0,
				memcmp(&tkd.timekeeper, &before,
				       sizeof(before)));
		KUNIT_EXPECT_EQ(test, 0,
				memcmp(&tkd.timekeeper, &tkd.shadow_timekeeper,
				       sizeof(tkd.timekeeper)));
		KUNIT_EXPECT_FALSE(test,
				   timekeeping_write_test_lock_is_locked(&tkd));
		KUNIT_EXPECT_EQ(test, 0,
				timekeeping_write_test_seq_sequence(&tkd) & 1);
		KUNIT_EXPECT_LT(
			test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_CLOCK_WAS_SET),
			0);
		if (entry == RUST_TIMEKEEPING_WRITE_ENTRY_INJECT_SLEEPTIME)
			KUNIT_EXPECT_TRUE(
				test,
				rust_timekeeping_write_test_suspend_timing_needed());
	}
}

static int timekeeping_write_test_worker(void *data)
{
	struct timekeeping_write_test_worker *worker = data;
	struct timespec64 ts = { 0 };
	int round;

	complete(&worker->started);
	wait_for_completion(worker->go);

	for (round = 0; round < TIMEKEEPING_WRITE_TEST_ROUNDS; round++) {
		worker->ret = timekeeping_inject_offset(&ts);
		if (worker->ret)
			break;
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return worker->ret;
}

static void timekeeping_write_test_stop_workers(void *data)
{
	struct timekeeping_write_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < TIMEKEEPING_WRITE_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void timekeeping_write_state_test_native_concurrent(struct kunit *test)
{
	struct timekeeping_write_test_workers *workers;
	struct tk_data tkd;
	void (*stop_workers)(void *) = timekeeping_write_test_stop_workers;
	int ret;
	int i;

	timekeeping_write_test_activate(test, &tkd);
	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, stop_workers, workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (i = 0; i < TIMEKEEPING_WRITE_TEST_WORKERS; i++) {
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
		workers->worker[i].go = &workers->go;
		workers->task[i] = kthread_create(timekeeping_write_test_worker,
						  &workers->worker[i],
						  "timekeeping-write-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < TIMEKEEPING_WRITE_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);

	for (i = 0; i < TIMEKEEPING_WRITE_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		ret = kthread_stop(workers->task[i]);
		workers->task[i] = NULL;
		KUNIT_EXPECT_EQ(test, 0, ret);
		KUNIT_EXPECT_EQ(test, 0, workers->worker[i].ret);
	}
	kunit_remove_action(test, stop_workers, workers);

	KUNIT_EXPECT_EQ(test, 0, rust_timekeeping_write_test_failure_count());
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd.timekeeper, &tkd.shadow_timekeeper,
			       sizeof(tkd.timekeeper)));
	KUNIT_EXPECT_FALSE(test, timekeeping_write_test_lock_is_locked(&tkd));
	KUNIT_EXPECT_EQ(test, 0, timekeeping_write_test_seq_sequence(&tkd) & 1);
}

static void timekeeping_write_state_test_native_observe_all(struct kunit *test)
{
	struct tk_data tkd;
	u32 entry;

	timekeeping_write_test_activate(test, &tkd);
	KUNIT_EXPECT_TRUE(test, rust_timekeeping_write_test_observe_all());
	for (entry = 1; entry <= RUST_TIMEKEEPING_WRITE_ENTRY_COUNT; entry++)
		KUNIT_EXPECT_EQ(test, 1,
				rust_timekeeping_write_test_count(
					entry,
					RUST_TIMEKEEPING_WRITE_STAGE_COMPLETE));
}

#ifdef CONFIG_POSIX_AUX_CLOCKS
static void timekeeping_write_state_test_native_aux(struct kunit *test)
{
	struct tk_data tkd;
	struct timekeeper *shadow;
	struct timespec64 ts = { .tv_sec = 1 };
	unsigned long flags;
	ktime_t start = ktime_get();

	timekeeping_write_test_activate(test, &tkd);
	shadow = &tkd.shadow_timekeeper;
	shadow->id = TIMEKEEPER_AUX_FIRST;
	shadow->offs_aux = 0;
	shadow->monotonic_to_aux = (struct timespec64){ 0 };

	raw_spin_lock_irqsave(&tkd.lock, flags);
	KUNIT_EXPECT_EQ(test, 0, __timekeeping_inject_offset(&tkd, &ts));
	raw_spin_unlock_irqrestore(&tkd.lock, flags);

	KUNIT_EXPECT_EQ(test, 0,
			memcmp(&tkd.timekeeper, shadow, sizeof(*shadow)));
	KUNIT_EXPECT_GE(test, tkd.timekeeper.offs_aux, NSEC_PER_SEC);
	KUNIT_EXPECT_GE(test, tkd.timekeeper.offs_aux, ktime_get() - start);
	KUNIT_EXPECT_EQ(test, 0,
			memcmp(
				&(struct timespec64){
					.tv_sec = 1,
					.tv_nsec = 0,
				},
				&tkd.timekeeper.monotonic_to_aux,
				sizeof(struct timespec64)));
	KUNIT_EXPECT_GE(test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_AUX),
			0);
	KUNIT_EXPECT_LT(test,
			timekeeping_write_test_trace_find(
				RUST_TIMEKEEPING_WRITE_TRACE_VSYSCALL),
			0);
}
#endif
#endif /* CONFIG_RUST_TIMEKEEPING_WRITE_STATE */

static struct kunit_case timekeeping_write_state_test_cases[] = {
	KUNIT_CASE(timekeeping_write_state_test_validation),
	KUNIT_CASE(timekeeping_write_state_test_settime_roundtrip),
#ifdef CONFIG_RUST_TIMEKEEPING_WRITE_STATE
	KUNIT_CASE(timekeeping_write_state_test_native_settimeofday),
	KUNIT_CASE(timekeeping_write_state_test_native_state_primitives),
	KUNIT_CASE(timekeeping_write_state_test_native_forward_update),
	KUNIT_CASE(timekeeping_write_state_test_native_offset_sleep_warp),
	KUNIT_CASE(timekeeping_write_state_test_native_failures),
	KUNIT_CASE(timekeeping_write_state_test_native_commit_rollbacks),
	KUNIT_CASE(timekeeping_write_state_test_native_concurrent),
	KUNIT_CASE(timekeeping_write_state_test_native_observe_all),
#ifdef CONFIG_POSIX_AUX_CLOCKS
	KUNIT_CASE(timekeeping_write_state_test_native_aux),
#endif
#endif
	{}
};

static struct kunit_suite timekeeping_write_state_test_suite = {
	.name = "timekeeping-write-state",
	.test_cases = timekeeping_write_state_test_cases,
};

kunit_test_suite(timekeeping_write_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for timekeeping write state");
MODULE_LICENSE("GPL");
