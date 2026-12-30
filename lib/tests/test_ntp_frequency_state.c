// SPDX-License-Identifier: GPL-2.0

#include <kunit/test.h>

#include <linux/atomic.h>
#include <linux/completion.h>
#include <linux/errno.h>
#include <linux/irqflags.h>
#include <linux/jiffies.h>
#include <linux/kthread.h>
#include <linux/ntp-frequency-state-rust.h>
#include <linux/sched.h>
#include <linux/string.h>
#include <linux/time.h>
#include <linux/timekeeper_internal.h>
#include <linux/timex.h>

#include "../../kernel/time/ntp_internal.h"
#include "../../kernel/time/timekeeping_internal.h"

#define NTP_FREQUENCY_TEST_WORKERS 4
#define NTP_FREQUENCY_TEST_ROUNDS 128

struct ntp_frequency_test_fixture {
	struct ntp_data *data;
	time64_t seconds;
	unsigned long flags;
	bool irq_saved;
	bool real_locked;
	bool real_saved;
#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	struct ntp_frequency_state_test_context ctx;
#endif
};

static void ntp_frequency_test_reset_state(struct ntp_data *ntp)
{
	memset(ntp, 0, sizeof(*ntp));
	ntp->tick_usec = USER_TICK_USEC;
	ntp->time_state = TIME_OK;
	ntp->time_status = STA_UNSYNC;
	ntp->time_constant = 2;
	ntp->time_maxerror = NTP_PHASE_LIMIT;
	ntp->time_esterror = NTP_PHASE_LIMIT;
	ntp->ntp_next_leap_sec = TIME64_MAX;
}

static void ntp_frequency_test_finish(void *data)
{
	struct ntp_frequency_test_fixture *fixture = data;

#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	if (fixture->irq_saved) {
		ntp_frequency_state_test_clear_owner(current);
		ntp_frequency_state_test_detach(&fixture->ctx);
		rust_ntp_frequency_state_test_reset();
		local_irq_restore(fixture->flags);
		fixture->irq_saved = false;
	}
#else
	if (fixture->real_saved) {
		if (!fixture->real_locked) {
			fixture->flags = timekeeper_lock_irqsave();
			fixture->real_locked = true;
		}
		ntp_frequency_state_test_restore_real();
		timekeeper_unlock_irqrestore(fixture->flags);
		fixture->real_locked = false;
	}
#endif
}

static struct ntp_frequency_test_fixture *
ntp_frequency_test_prepare(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	ret = kunit_add_action_or_reset(test, ntp_frequency_test_finish,
					fixture);
	KUNIT_ASSERT_EQ(test, 0, ret);

#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	fixture->ctx.now.tv_sec = 100000;
	fixture->ctx.now.tv_nsec = 0;
	fixture->ctx.real_seconds = fixture->ctx.now.tv_sec;
	fixture->ctx.persistent_result = -ENODEV;
	fixture->ctx.rtc_result = -ENODEV;
	fixture->ctx.timezone_seconds = 0;
	fixture->ctx.tick_nsec = TICK_NSEC;

	local_irq_save(fixture->flags);
	fixture->irq_saved = true;
	ntp_frequency_state_test_attach(&fixture->ctx);
	ntp_frequency_state_test_add_owner(current);
	fixture->data = &fixture->ctx.data;
	fixture->seconds = fixture->ctx.real_seconds;
#else
	fixture->flags = timekeeper_lock_irqsave();
	fixture->real_locked = true;
	fixture->real_saved = true;
	ntp_frequency_state_test_save_real();
	fixture->data = ntp_frequency_state_test_data(TIMEKEEPER_CORE);
	fixture->seconds = ktime_get_ntp_seconds(TIMEKEEPER_CORE);
#endif

	ntp_frequency_test_reset_state(fixture->data);
	return fixture;
}

static struct ntp_frequency_test_fixture *
ntp_frequency_test_prepare_real_snapshot(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;
	int ret;

	fixture = kunit_kzalloc(test, sizeof(*fixture), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, fixture);
	ret = kunit_add_action_or_reset(test, ntp_frequency_test_finish,
					fixture);
	KUNIT_ASSERT_EQ(test, 0, ret);

	fixture->flags = timekeeper_lock_irqsave();
	fixture->real_locked = true;
	fixture->real_saved = true;
	ntp_frequency_state_test_save_real();
	fixture->data = ntp_frequency_state_test_data(TIMEKEEPER_CORE);
	fixture->seconds = ktime_get_ntp_seconds(TIMEKEEPER_CORE);
	timekeeper_unlock_irqrestore(fixture->flags);
	fixture->real_locked = false;
	return fixture;
}

static u64 ntp_frequency_test_tick_length(const struct ntp_data *ntp)
{
	u64 second_length;

	second_length = (u64)ntp->tick_usec * NSEC_PER_USEC * USER_HZ;
	second_length <<= NTP_SCALE_SHIFT;
	second_length += ntp->ntp_tick_adj;
	second_length += ntp->cs_tick_adj;
	second_length += ntp->time_freq;
	return second_length / NTP_INTERVAL_FREQ;
}

static void __init
ntp_frequency_state_test_frequency_and_drain(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;
	struct ntp_data *ntp;
	const s64 one_us_ns = (s64)NSEC_PER_USEC << NTP_SCALE_SHIFT;
	const s64 deliver = 256LL << NTP_SCALE_SHIFT;
	s64 amount;
	s64 ret;

	fixture = ntp_frequency_test_prepare(test);
	ntp = fixture->data;

	ntp->time_freq = 256;
	ntp->ntp_tick_adj = 7LL << NTP_SCALE_SHIFT;
	ntp_clear(TIMEKEEPER_CORE, 11LL << NTP_SCALE_SHIFT);
	KUNIT_EXPECT_EQ(test, 0, ntp->time_adjust);
	KUNIT_EXPECT_EQ(test, 0, ntp->time_adjust_frac);
	KUNIT_EXPECT_TRUE(test, ntp->time_status & STA_UNSYNC);
	KUNIT_EXPECT_EQ(test, NTP_PHASE_LIMIT, ntp->time_maxerror);
	KUNIT_EXPECT_EQ(test, NTP_PHASE_LIMIT, ntp->time_esterror);
	KUNIT_EXPECT_EQ(test, 0, ntp->time_offset);
	KUNIT_EXPECT_EQ(test, 0, ntp->skew_delta);
	KUNIT_EXPECT_EQ(test, TIME64_MAX, ntp->ntp_next_leap_sec);
	KUNIT_EXPECT_EQ(test, ntp_frequency_test_tick_length(ntp),
			ntp_tick_length(TIMEKEEPER_CORE));

	ntp->time_offset = 1000;
	ntp->time_adjust = 0;
	ntp->time_adjust_frac = 0;
	KUNIT_EXPECT_EQ(test, 400, ntp_drain_skew(TIMEKEEPER_CORE, 400, 0));
	KUNIT_EXPECT_EQ(test, 600, ntp->time_offset);
	KUNIT_EXPECT_EQ(test, 600, ntp_drain_skew(TIMEKEEPER_CORE, 900, 0));
	KUNIT_EXPECT_EQ(test, 0, ntp->time_offset);

	ntp->time_offset = 10000;
	ntp->time_adjust = 0;
	ntp->time_adjust_frac = 8 * one_us_ns;
	amount = deliver / NTP_INTERVAL_FREQ;
	ret = ntp_drain_skew(TIMEKEEPER_CORE, amount, 0);
	KUNIT_EXPECT_EQ(test, amount, ret);
	KUNIT_EXPECT_EQ(test, 8 * one_us_ns - amount * NTP_INTERVAL_FREQ,
			ntp->time_adjust_frac);
	KUNIT_EXPECT_EQ(test, 10000, ntp->time_offset);

	ntp->time_offset = 10000;
	ntp->time_adjust = 0;
	ntp->time_adjust_frac = 3 * one_us_ns;
	ret = ntp_drain_skew(TIMEKEEPER_CORE,
			     -(2 * one_us_ns) / NTP_INTERVAL_FREQ, 0);
	KUNIT_EXPECT_EQ(test, 0, ret);
	KUNIT_EXPECT_EQ(test, 3 * one_us_ns, ntp->time_adjust_frac);
	KUNIT_EXPECT_EQ(test, 10000, ntp->time_offset);

	ntp->skew_delta = 77;
	KUNIT_EXPECT_EQ(test, 77, ntp_get_skew_delta(TIMEKEEPER_CORE));
	ntp->time_state = TIME_INS;
	ntp->time_status |= STA_INS;
	ntp->ntp_next_leap_sec = 86400;
	KUNIT_EXPECT_EQ(test, 86400LL * NSEC_PER_SEC,
			ntp_get_next_leap(TIMEKEEPER_CORE));
	KUNIT_EXPECT_EQ(test, KTIME_MAX,
			ntp_get_next_leap(TIMEKEEPER_CORE + 1));

#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	ntp->time_adjust = -12;
	ntp->time_adjust_frac = one_us_ns;
	ntp->time_offset = 900;
	ntp->skew_delta = 80;
	ntp->ntp_next_leap_sec = 1234;
	ntp_init();
	KUNIT_EXPECT_EQ(test, 0, ntp->time_adjust);
	KUNIT_EXPECT_EQ(test, 0, ntp->time_adjust_frac);
	KUNIT_EXPECT_EQ(test, 0, ntp->time_offset);
	KUNIT_EXPECT_EQ(test, 0, ntp->skew_delta);
	KUNIT_EXPECT_EQ(test, TIME64_MAX, ntp->ntp_next_leap_sec);
	KUNIT_EXPECT_TRUE(test, fixture->ctx.sync_initialized);
#endif
	ntp_frequency_test_finish(fixture);
}

static int ntp_frequency_test_run_adjtimex(struct __kernel_timex *txc,
					   const struct timespec64 *timestamp,
					   s32 *time_tai)
{
	struct audit_ntp_data audit = {};

	return ntp_adjtimex(TIMEKEEPER_CORE, txc, timestamp, time_tai, &audit);
}

static void ntp_frequency_state_test_adjtimex_and_leap(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;
	struct ntp_data *ntp;
	struct __kernel_timex txc;
	struct timespec64 timestamp;
	s32 time_tai;
	s64 expected_offset;
	int ret;

	fixture = ntp_frequency_test_prepare(test);
	ntp = fixture->data;
	ntp_clear(TIMEKEEPER_CORE, 0);
	ntp->time_status = STA_UNSYNC;

	memset(&txc, 0, sizeof(txc));
	timestamp.tv_sec = fixture->seconds;
	timestamp.tv_nsec = 123456789;
	time_tai = 37;
	txc.modes = ADJ_STATUS | ADJ_NANO | ADJ_FREQUENCY | ADJ_MAXERROR |
		    ADJ_ESTERROR | ADJ_TIMECONST | ADJ_OFFSET | ADJ_TICK;
	txc.status = STA_PLL | STA_NANO;
	txc.freq = 500;
	txc.maxerror = NTP_PHASE_LIMIT + 100;
	txc.esterror = NTP_PHASE_LIMIT - 100;
	txc.constant = 2;
	txc.offset = 250000;
	txc.tick = USER_TICK_USEC;
	txc.ppsfreq = 1;
	txc.jitter = 2;
	txc.shift = 3;
	txc.stabil = 4;
	txc.jitcnt = 5;
	txc.calcnt = 6;
	txc.errcnt = 7;
	txc.stbcnt = 8;
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_OK, ret);
	KUNIT_EXPECT_EQ(test, 250000, txc.offset);
	KUNIT_EXPECT_EQ(test, NTP_PHASE_LIMIT, txc.maxerror);
	KUNIT_EXPECT_EQ(test, NTP_PHASE_LIMIT - 100, txc.esterror);
	KUNIT_EXPECT_EQ(test, 2, txc.constant);
	KUNIT_EXPECT_EQ(test, 37, txc.tai);
	KUNIT_EXPECT_EQ(test, 37, time_tai);
	KUNIT_EXPECT_EQ(test, USER_TICK_USEC, txc.tick);
	KUNIT_EXPECT_EQ(test, 0, txc.ppsfreq);
	KUNIT_EXPECT_EQ(test, 0, txc.jitter);
	KUNIT_EXPECT_EQ(test, 0, txc.shift);
	KUNIT_EXPECT_EQ(test, 0, txc.stabil);
	KUNIT_EXPECT_EQ(test, 0, txc.jitcnt);
	KUNIT_EXPECT_EQ(test, 0, txc.calcnt);
	KUNIT_EXPECT_EQ(test, 0, txc.errcnt);
	KUNIT_EXPECT_EQ(test, 0, txc.stbcnt);
	KUNIT_EXPECT_TRUE(test, txc.status & STA_PLL);
	KUNIT_EXPECT_TRUE(test, txc.status & STA_NANO);
	KUNIT_EXPECT_EQ(test, timestamp.tv_sec, txc.time.tv_sec);
	KUNIT_EXPECT_EQ(test, timestamp.tv_nsec, txc.time.tv_usec);
	KUNIT_EXPECT_EQ(test, 500, txc.freq);
	expected_offset = (250000LL << NTP_SCALE_SHIFT) / NTP_INTERVAL_FREQ;
	KUNIT_EXPECT_EQ(test, expected_offset, ntp->time_offset);
	KUNIT_EXPECT_EQ(test, ntp_frequency_test_tick_length(ntp),
			ntp_tick_length(TIMEKEEPER_CORE));

	memset(&txc, 0, sizeof(txc));
	txc.modes = ADJ_TAI;
	txc.constant = 37;
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_OK, ret);
	KUNIT_EXPECT_EQ(test, 37, time_tai);
	KUNIT_EXPECT_EQ(test, 37, txc.tai);

	memset(&txc, 0, sizeof(txc));
	txc.modes = ADJ_ADJTIME;
	txc.offset = -321;
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_OK, ret);
	KUNIT_EXPECT_EQ(test, 0, txc.offset);
	KUNIT_EXPECT_EQ(test, -321, ntp->time_adjust);
	KUNIT_EXPECT_EQ(test, 0, ntp->time_adjust_frac);

	memset(&txc, 0, sizeof(txc));
	txc.modes = ADJ_ADJTIME | ADJ_OFFSET_READONLY;
	txc.offset = 999;
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_OK, ret);
	KUNIT_EXPECT_EQ(test, -321, txc.offset);
	KUNIT_EXPECT_EQ(test, -321, ntp->time_adjust);

	ntp->time_status = STA_INS | STA_NANO;
	ntp->time_state = TIME_INS;
	ntp->ntp_next_leap_sec = 2000;
	memset(&txc, 0, sizeof(txc));
	timestamp.tv_sec = 2000;
	timestamp.tv_nsec = 123;
	time_tai = 37;
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_OOP, ret);
	KUNIT_EXPECT_EQ(test, 38, txc.tai);
	KUNIT_EXPECT_EQ(test, 1999, txc.time.tv_sec);
	KUNIT_EXPECT_EQ(test, -1, second_overflow(TIMEKEEPER_CORE, 2000));
	KUNIT_EXPECT_EQ(test, TIME_OOP, ntp->time_state);
	time_tai = 37;
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_WAIT, ret);
	KUNIT_EXPECT_EQ(test, 37, txc.tai);
	KUNIT_EXPECT_EQ(test, 2000, txc.time.tv_sec);

	ntp->time_status = STA_DEL | STA_NANO;
	ntp->time_state = TIME_DEL;
	ntp->ntp_next_leap_sec = 3000;
	memset(&txc, 0, sizeof(txc));
	timestamp.tv_sec = 3000;
	timestamp.tv_nsec = 456;
	time_tai = 37;
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_WAIT, ret);
	KUNIT_EXPECT_EQ(test, 36, txc.tai);
	KUNIT_EXPECT_EQ(test, 3001, txc.time.tv_sec);
	KUNIT_EXPECT_EQ(test, 1, second_overflow(TIMEKEEPER_CORE, 3000));
	KUNIT_EXPECT_EQ(test, TIME_WAIT, ntp->time_state);

	ntp->time_status = STA_UNSYNC | STA_NANO;
	memset(&txc, 0, sizeof(txc));
	ret = ntp_frequency_test_run_adjtimex(&txc, &timestamp, &time_tai);
	KUNIT_EXPECT_EQ(test, TIME_ERROR, ret);
	ntp_frequency_test_finish(fixture);
}

static int __init ntp_frequency_test_tick_adjust_setup(char *str)
{
#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	return ntp_tick_adj_setup(str);
#else
	return ntp_frequency_state_test_setup(str);
#endif
}

static void __init
ntp_frequency_state_test_tick_adjust_recovery(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;
	struct ntp_data *ntp;
	s64 saved;
	char bad[] = "not-a-number";
	char good[] = "5";
	int ret;

	fixture = ntp_frequency_test_prepare(test);
	ntp = fixture->data;
	saved = 17LL << NTP_SCALE_SHIFT;
	ntp->ntp_tick_adj = saved;

	ret = ntp_frequency_test_tick_adjust_setup(bad);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, saved, ntp->ntp_tick_adj);

#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	rust_ntp_frequency_state_test_reset();
	rust_ntp_frequency_state_test_fail_next(
		NTP_FREQUENCY_STATE_TEST_FAILURE_PARSE);
	ret = ntp_frequency_test_tick_adjust_setup(good);
	KUNIT_EXPECT_EQ(test, -EINVAL, ret);
	KUNIT_EXPECT_EQ(test, saved, ntp->ntp_tick_adj);
	KUNIT_EXPECT_EQ(test, 1, rust_ntp_frequency_state_test_failure_count());
	KUNIT_EXPECT_EQ(test, 1,
			rust_ntp_frequency_state_test_count(
				NTP_FREQUENCY_STATE_TEST_ENTRY_SETUP,
				NTP_FREQUENCY_STATE_TEST_STAGE_ROLLBACK));
#endif

	ret = ntp_frequency_test_tick_adjust_setup(good);
	KUNIT_EXPECT_EQ(test, 1, ret);
	KUNIT_EXPECT_EQ(test, 5LL << NTP_SCALE_SHIFT, ntp->ntp_tick_adj);

#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	KUNIT_EXPECT_EQ(test, 2,
			rust_ntp_frequency_state_test_count(
				NTP_FREQUENCY_STATE_TEST_ENTRY_SETUP,
				NTP_FREQUENCY_STATE_TEST_STAGE_COMPLETE));
#endif
	ntp_frequency_test_finish(fixture);
}

#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
static void
ntp_frequency_test_sync_ready(struct ntp_frequency_state_test_context *ctx)
{
	ctx->data.time_status = 0;
	ctx->sync.offset_nsec = NSEC_PER_SEC / 2;
	ctx->timer_queued = 0;
	ctx->timer_cancels = 0;
	ctx->timer_starts = 0;
	ctx->persistent_calls = 0;
	ctx->rtc_calls = 0;
	ctx->work_queues = 0;
	ctx->persistent_result = -ENODEV;
	ctx->rtc_result = -ENODEV;
	ctx->persistent_local = false;
	ctx->timezone_seconds = 0;
	ctx->tick_nsec = NSEC_PER_SEC / HZ;
}

static s64 ntp_frequency_test_ktime(time64_t seconds)
{
	return seconds * NSEC_PER_SEC;
}

static void ntp_frequency_state_test_sync_policy(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;
	struct ntp_frequency_state_test_context *ctx;

	fixture = ntp_frequency_test_prepare(test);
	ctx = &fixture->ctx;
	ntp_frequency_test_sync_ready(ctx);

	ctx->data.time_status = STA_UNSYNC;
	ntp_notify_cmos_timer(false);
	KUNIT_EXPECT_EQ(test, 0, ctx->work_queues);
	ntp_notify_cmos_timer(true);
	KUNIT_EXPECT_EQ(test, 1, ctx->timer_cancels);
	KUNIT_EXPECT_EQ(test, 0, ctx->work_queues);

	ctx->data.time_status = 0;
	ntp_notify_cmos_timer(false);
	KUNIT_EXPECT_EQ(test, 1, ctx->work_queues);
	ctx->timer_queued = 1;
	ntp_notify_cmos_timer(false);
	KUNIT_EXPECT_EQ(test, 1, ctx->work_queues);
	ntp_notify_cmos_timer(true);
	KUNIT_EXPECT_EQ(test, 2, ctx->timer_cancels);
	KUNIT_EXPECT_EQ(test, 2, ctx->work_queues);

	KUNIT_EXPECT_EQ(test, HRTIMER_NORESTART,
			ntp_frequency_state_test_run_sync_timer(ctx));
	KUNIT_EXPECT_EQ(test, 3, ctx->work_queues);

	ntp_frequency_test_sync_ready(ctx);
	ctx->data.time_status = STA_UNSYNC;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 0, ctx->timer_starts);

	ctx->data.time_status = 0;
	ctx->timer_queued = 1;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 0, ctx->timer_starts);

	ntp_frequency_test_sync_ready(ctx);
	ctx->now.tv_sec = 1000;
	ctx->now.tv_nsec = 700000000;
	ctx->real_seconds = 1000;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 0, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->timer_starts);
	KUNIT_EXPECT_EQ(test, ntp_frequency_test_ktime(1000) + 1500000000LL,
			ctx->timer_expiry);

	ntp_frequency_test_sync_ready(ctx);
	ctx->now.tv_sec = 1000;
	ctx->now.tv_nsec = 500000000;
	ctx->real_seconds = 1000;
	ctx->persistent_local = true;
	ctx->timezone_seconds = 3 * 3600;
	ctx->persistent_result = -EAGAIN;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 1, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, -9800, ctx->persistent_to_set.tv_sec);
	KUNIT_EXPECT_EQ(test, 0, ctx->persistent_to_set.tv_nsec);
	KUNIT_EXPECT_EQ(test, ntp_frequency_test_ktime(1000) + 1500000000LL,
			ctx->timer_expiry);

	ntp_frequency_test_sync_ready(ctx);
	ctx->now.tv_sec = 1000;
	ctx->now.tv_nsec = 500000000;
	ctx->real_seconds = 1000;
	ctx->persistent_result = -ENODEV;
	ctx->rtc_result = 0;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 1, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, 1000, ctx->rtc_to_set.tv_sec);
	KUNIT_EXPECT_EQ(test, 0, ctx->rtc_to_set.tv_nsec);
	KUNIT_EXPECT_EQ(test, 1, ctx->timer_starts);
	KUNIT_EXPECT_EQ(test, ntp_frequency_test_ktime(1000) + 659500000000LL,
			ctx->timer_expiry);

	ntp_frequency_test_sync_ready(ctx);
	ctx->now.tv_sec = 1000;
	ctx->now.tv_nsec = 500000000;
	ctx->real_seconds = 1000;
	ctx->rtc_result = -ENODEV;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 1, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->timer_starts);

	ntp_frequency_test_sync_ready(ctx);
	ctx->now.tv_sec = 1000;
	ctx->now.tv_nsec = 500000000;
	ctx->real_seconds = 1000;
	ctx->persistent_result = 0;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 1, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->timer_starts);
	KUNIT_EXPECT_EQ(test, ntp_frequency_test_ktime(1000) + 659500000000LL,
			ctx->timer_expiry);
	ntp_frequency_test_finish(fixture);
}

static void ntp_frequency_state_test_sync_failure_recovery(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;
	struct ntp_frequency_state_test_context *ctx;

	fixture = ntp_frequency_test_prepare(test);
	ctx = &fixture->ctx;
	ntp_frequency_test_sync_ready(ctx);
	ctx->now.tv_sec = 1000;
	ctx->now.tv_nsec = 500000000;
	ctx->real_seconds = 1000;
	rust_ntp_frequency_state_test_reset();
	rust_ntp_frequency_state_test_fail_next(
		NTP_FREQUENCY_STATE_TEST_FAILURE_PERSISTENT);

	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 0, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->timer_starts);
	KUNIT_EXPECT_EQ(test, 1, rust_ntp_frequency_state_test_failure_count());
	KUNIT_EXPECT_EQ(
		test, 1,
		rust_ntp_frequency_state_test_count(
			NTP_FREQUENCY_STATE_TEST_ENTRY_SYNC_WORK,
			NTP_FREQUENCY_STATE_TEST_STAGE_FAILURE_INJECTED));

	ctx->timer_queued = 0;
	ctx->persistent_result = 0;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 1, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, 2, ctx->timer_starts);

	ctx->timer_queued = 0;
	ctx->persistent_result = -ENODEV;
	ctx->rtc_result = 0;
	rust_ntp_frequency_state_test_fail_next(
		NTP_FREQUENCY_STATE_TEST_FAILURE_RTC);
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 2, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 0, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, 3, ctx->timer_starts);
	KUNIT_EXPECT_EQ(test, 2, rust_ntp_frequency_state_test_failure_count());
	KUNIT_EXPECT_EQ(
		test, 2,
		rust_ntp_frequency_state_test_count(
			NTP_FREQUENCY_STATE_TEST_ENTRY_SYNC_WORK,
			NTP_FREQUENCY_STATE_TEST_STAGE_FAILURE_INJECTED));

	ctx->timer_queued = 0;
	ntp_frequency_state_test_run_sync_work(ctx);
	KUNIT_EXPECT_EQ(test, 3, ctx->persistent_calls);
	KUNIT_EXPECT_EQ(test, 1, ctx->rtc_calls);
	KUNIT_EXPECT_EQ(test, 4, ctx->timer_starts);
	KUNIT_EXPECT_EQ(test, 2, rust_ntp_frequency_state_test_failure_count());
	ntp_frequency_test_finish(fixture);
}
#else
static void ntp_frequency_state_test_sync_policy(struct kunit *test)
{
	struct ntp_frequency_test_fixture *fixture;

	fixture = ntp_frequency_test_prepare(test);
	fixture->data->time_status = STA_UNSYNC;
	ntp_notify_cmos_timer(false);
	KUNIT_EXPECT_EQ(test, STA_UNSYNC, fixture->data->time_status);
	ntp_frequency_test_finish(fixture);
}
#endif

struct ntp_frequency_test_worker {
	struct ntp_frequency_test_fixture *fixture;
	struct completion started;
	struct completion done;
	struct completion *start;
	atomic_t *errors;
	unsigned int id;
};

static int ntp_frequency_test_worker_fn(void *data)
{
	struct ntp_frequency_test_worker *worker = data;
	unsigned long flags;
	int round;

	complete(&worker->started);
	wait_for_completion(worker->start);

	for (round = 0; round < NTP_FREQUENCY_TEST_ROUNDS; round++) {
		struct ntp_data *ntp;
		u64 tick_length;

		flags = timekeeper_lock_irqsave();

		ntp_clear(TIMEKEEPER_CORE, (s64)worker->id << 16);
		ntp = ntp_frequency_state_test_data(TIMEKEEPER_CORE);
		ntp->time_offset = 1000;
		ntp->time_adjust = 0;
		ntp->time_adjust_frac = 0;
		ntp->skew_delta = 77 + worker->id;
		tick_length = ntp_tick_length(TIMEKEEPER_CORE);
		if (tick_length != ntp_frequency_test_tick_length(ntp))
			atomic_inc(worker->errors);
		if (ntp_get_skew_delta(TIMEKEEPER_CORE) != 77 + worker->id)
			atomic_inc(worker->errors);
		if (ntp_drain_skew(TIMEKEEPER_CORE, 100, 0) != 100 ||
		    ntp->time_offset != 900)
			atomic_inc(worker->errors);

		timekeeper_unlock_irqrestore(flags);
		cond_resched();
	}

	complete(&worker->done);
	while (!kthread_should_stop())
		schedule();
	return 0;
}

struct ntp_frequency_test_workers {
	struct ntp_frequency_test_fixture *fixture;
	struct ntp_frequency_test_worker worker[NTP_FREQUENCY_TEST_WORKERS];
	struct task_struct *task[NTP_FREQUENCY_TEST_WORKERS];
	struct completion go;
};

static void ntp_frequency_test_stop_workers(void *data)
{
	struct ntp_frequency_test_workers *workers = data;
	int i;

	complete_all(&workers->go);
	for (i = 0; i < NTP_FREQUENCY_TEST_WORKERS; i++) {
		if (workers->task[i]) {
			kthread_stop(workers->task[i]);
			workers->task[i] = NULL;
		}
	}
}

static void ntp_frequency_state_test_concurrent_four_workers(struct kunit *test)
{
	struct ntp_frequency_test_workers *workers;
	struct ntp_frequency_test_fixture *fixture;
	atomic_t errors;
	int i;
	int ret;

	if (num_online_cpus() < 2)
		kunit_skip(test, "four-worker ordering requires multiple CPUs");

	fixture = ntp_frequency_test_prepare_real_snapshot(test);
	workers = kunit_kzalloc(test, sizeof(*workers), GFP_KERNEL);
	KUNIT_ASSERT_NOT_NULL(test, workers);
	workers->fixture = fixture;
	atomic_set(&errors, 0);
	init_completion(&workers->go);
	ret = kunit_add_action_or_reset(test, ntp_frequency_test_stop_workers,
					workers);
	KUNIT_ASSERT_EQ(test, 0, ret);

	for (i = 0; i < NTP_FREQUENCY_TEST_WORKERS; i++) {
		workers->worker[i].fixture = fixture;
		workers->worker[i].start = &workers->go;
		workers->worker[i].errors = &errors;
		workers->worker[i].id = i;
		init_completion(&workers->worker[i].started);
		init_completion(&workers->worker[i].done);
		workers->task[i] = kthread_create(ntp_frequency_test_worker_fn,
						  &workers->worker[i],
						  "ntp-frequency-state-%d", i);
		KUNIT_ASSERT_NOT_ERR_OR_NULL(test, workers->task[i]);
		wake_up_process(workers->task[i]);
	}

	for (i = 0; i < NTP_FREQUENCY_TEST_WORKERS; i++)
		wait_for_completion(&workers->worker[i].started);
	complete_all(&workers->go);
	for (i = 0; i < NTP_FREQUENCY_TEST_WORKERS; i++) {
		wait_for_completion(&workers->worker[i].done);
		ret = kthread_stop(workers->task[i]);
		KUNIT_EXPECT_EQ(test, 0, ret);
		workers->task[i] = NULL;
	}
	kunit_remove_action(test, ntp_frequency_test_stop_workers, workers);
	KUNIT_EXPECT_EQ(test, 0, atomic_read(&errors));
	ntp_frequency_test_finish(fixture);
}

static struct kunit_case __refdata ntp_frequency_state_test_cases[] = {
	KUNIT_CASE(ntp_frequency_state_test_frequency_and_drain),
	KUNIT_CASE(ntp_frequency_state_test_adjtimex_and_leap),
	KUNIT_CASE(ntp_frequency_state_test_tick_adjust_recovery),
	KUNIT_CASE(ntp_frequency_state_test_sync_policy),
#ifdef CONFIG_RUST_NTP_FREQUENCY_STATE
	KUNIT_CASE(ntp_frequency_state_test_sync_failure_recovery),
#endif
	KUNIT_CASE(ntp_frequency_state_test_concurrent_four_workers),
	{}
};

static struct kunit_suite ntp_frequency_state_test_suite = {
	.name = "ntp_frequency_state",
	.test_cases = ntp_frequency_state_test_cases,
};

kunit_test_init_section_suite(ntp_frequency_state_test_suite);

MODULE_DESCRIPTION("KUnit tests for NTP frequency and phase state");
MODULE_LICENSE("GPL");
